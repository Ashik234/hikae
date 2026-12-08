//! Event-driven clipboard change watcher: a message-only window registered with
//! `AddClipboardFormatListener` on a dedicated thread (no polling).

use std::cell::RefCell;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, Sender};
use std::thread::JoinHandle;

use windows::Win32::Foundation::{ERROR_CLASS_ALREADY_EXISTS, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::DataExchange::{
    AddClipboardFormatListener, GetClipboardSequenceNumber, RemoveClipboardFormatListener,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, HWND_MESSAGE,
    MSG, PostQuitMessage, RegisterClassW, WINDOW_EX_STYLE, WINDOW_STYLE, WM_CLIPBOARDUPDATE,
    WNDCLASSW,
};
use windows::core::w;

use super::{LAST_SELF_WRITE_SEQ, lock_clipboard};

thread_local! {
    /// The watcher thread's sender, used by its window procedure.
    static TX: RefCell<Option<Sender<u32>>> = const { RefCell::new(None) };
}

/// Starts the watcher thread and returns once it is listening. Each clipboard change not
/// made by Hikae sends the new clipboard sequence number on `tx`. The thread ends on the
/// first change after the receiver is dropped.
pub fn spawn_watcher(tx: Sender<u32>) -> JoinHandle<()> {
    let (ready_tx, ready_rx) = mpsc::channel();
    let handle = std::thread::Builder::new()
        .name("clipboard-watcher".into())
        .spawn(move || {
            TX.with(|t| *t.borrow_mut() = Some(tx));
            let hwnd = match create_listener_window() {
                Ok(hwnd) => hwnd,
                Err(e) => {
                    log::error!("clipboard watcher failed to start: {e}");
                    let _ = ready_tx.send(());
                    return;
                }
            };
            let _ = ready_tx.send(());
            // SAFETY: standard message loop on the thread that owns `hwnd`.
            unsafe {
                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                    DispatchMessageW(&msg);
                }
                let _ = RemoveClipboardFormatListener(hwnd);
                let _ = DestroyWindow(hwnd);
            }
        })
        .expect("spawn clipboard watcher thread");
    let _ = ready_rx.recv();
    handle
}

fn create_listener_window() -> windows::core::Result<HWND> {
    // SAFETY: the class name and window procedure are 'static; the window is message-only.
    unsafe {
        let instance = GetModuleHandleW(None)?.into();
        let class = w!("HikaeClipboardWatcher");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: instance,
            lpszClassName: class,
            ..Default::default()
        };
        if RegisterClassW(&wc) == 0 {
            let e = windows::core::Error::from_thread();
            if e.code() != ERROR_CLASS_ALREADY_EXISTS.to_hresult() {
                return Err(e);
            }
        }
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            class,
            w!(""),
            WINDOW_STYLE::default(),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(instance),
            None,
        )?;
        if let Err(e) = AddClipboardFormatListener(hwnd) {
            let _ = DestroyWindow(hwnd);
            return Err(e);
        }
        Ok(hwnd)
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_CLIPBOARDUPDATE {
        // The paste queue's own writes and renders: never history.
        if crate::queue::owns_clipboard() {
            return LRESULT(0);
        }
        // WM_CLIPBOARDUPDATE is posted, not sent, so no writer is blocked on us here. A
        // Hikae write holds this lock until it has recorded its sequence, so waiting for it
        // makes the comparison below race-free.
        let seq = {
            let _lock = lock_clipboard();
            // SAFETY: plain Win32 query.
            unsafe { GetClipboardSequenceNumber() }
        };
        if seq != LAST_SELF_WRITE_SEQ.load(Ordering::SeqCst) {
            let delivered = TX.with(|t| t.borrow().as_ref().is_some_and(|tx| tx.send(seq).is_ok()));
            if !delivered {
                // SAFETY: called on the watcher thread; ends its message loop.
                unsafe { PostQuitMessage(0) };
            }
        }
        return LRESULT(0);
    }
    // SAFETY: default handling for every other message.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}
