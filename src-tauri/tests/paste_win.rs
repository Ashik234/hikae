//! Paste round trip into a real Notepad. It overwrites the clipboard and sends Ctrl+V to
//! the desktop, so it is `#[ignore]`d; run with `--ignored --test-threads=1` and leave
//! the keyboard alone while it runs.

use std::process::{Child, Command};
use std::time::{Duration, Instant};

use hikae_lib::clipboard::write_text;
use hikae_lib::model::Payload;
use hikae_lib::paste::{PasteOutcome, send_paste};
use hikae_lib::queue::{self, QueueHooks};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::DataExchange::{
    CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_MOVE, MOUSEINPUT, SendInput,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, GetWindowThreadProcessId, IsWindowVisible, SendMessageW, WM_GETTEXT,
};
use windows::core::w;

/// Kills Notepad even when an assertion fails.
struct Notepad(Child);

impl Drop for Notepad {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn wait_for<T>(timeout: Duration, mut f: impl FnMut() -> Option<T>) -> Option<T> {
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(v) = f() {
            return Some(v);
        }
        if Instant::now() >= deadline {
            return None;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The visible top-level Notepad window owned by process `pid`.
fn notepad_window(pid: u32) -> Option<HWND> {
    let mut after = None;
    loop {
        let hwnd = unsafe { FindWindowExW(None, after, w!("Notepad"), None) }.ok()?;
        let mut owner = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut owner)) };
        if owner == pid && unsafe { IsWindowVisible(hwnd) }.as_bool() {
            return Some(hwnd);
        }
        after = Some(hwnd);
    }
}

fn window_text(hwnd: HWND) -> String {
    let mut buf = [0u16; 512];
    let len = unsafe {
        SendMessageW(hwnd, WM_GETTEXT, Some(WPARAM(buf.len())), Some(LPARAM(buf.as_mut_ptr() as isize)))
    };
    String::from_utf16_lossy(&buf[..len.0 as usize])
}

/// In the app, Hikae owns the foreground (the popup took the Enter key), which is what
/// lets `SetForegroundWindow` succeed. A test process is in the background, so it
/// injects a zero-distance mouse move to become the source of the last input event.
fn take_last_input() {
    let input = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 { mi: MOUSEINPUT { dwFlags: MOUSEEVENTF_MOVE, ..Default::default() } },
    };
    unsafe { SendInput(&[input], size_of::<INPUT>() as i32) };
}

#[test]
#[ignore]
fn paste_round_trip_into_notepad() {
    let notepad = Notepad(Command::new("notepad.exe").spawn().expect("notepad starts"));
    let top = wait_for(Duration::from_secs(5), || notepad_window(notepad.0.id())).expect("notepad window");
    // The top window is findable while it is still creating its edit control.
    let edit = wait_for(Duration::from_secs(5), || unsafe { FindWindowExW(Some(top), None, w!("Edit"), None) }.ok())
        .expect("notepad edit control");

    write_text("hikae paste test").unwrap();
    take_last_input();
    assert_eq!(send_paste(Some(top.0 as isize), Duration::from_millis(500)), PasteOutcome::Pasted);

    let pasted = wait_for(Duration::from_secs(2), || {
        Some(window_text(edit)).filter(|t| !t.is_empty())
    });
    assert_eq!(pasted.as_deref(), Some("hikae paste test"));
}

/// CF_HDROP.
const CF_HDROP: u32 = 15;

/// Ends the queue even when an assertion fails.
struct StopQueue;

impl Drop for StopQueue {
    fn drop(&mut self) {
        queue::stop();
    }
}

/// The queue renders a file item with the same formats as a direct paste, so it pastes as
/// files: once armed, the clipboard offers CF_HDROP. Reading "Preferred DropEffect", as
/// Explorer's shell views do on every clipboard change, must not count as a paste.
#[test]
#[ignore]
fn queue_arms_a_file_item_as_hdrop() {
    let file = std::env::current_exe().expect("test binary path");
    let hooks = QueueHooks {
        load: Box::new(move |id| {
            Ok(Some(match id {
                1 => Payload::Files(vec![file.clone()]),
                _ => Payload::Text("hikae queue test".into()),
            }))
        }),
        on_status: Box::new(|_| {}),
        on_pasted: Box::new(|_| {}),
    };
    let status = queue::start(vec![1, 2], hooks).expect("queue starts");
    let _stop = StopQueue;
    assert!(status.active);
    // SAFETY: plain Win32 query; it does not open the clipboard or ask for a render.
    assert!(unsafe { IsClipboardFormatAvailable(CF_HDROP) }.is_ok(), "CF_HDROP is offered");

    // SAFETY: the clipboard is opened, read and closed on this thread.
    let effect_read = unsafe {
        let effect = RegisterClipboardFormatW(w!("Preferred DropEffect"));
        OpenClipboard(None).expect("open clipboard");
        let data = GetClipboardData(effect);
        let _ = CloseClipboard();
        data.is_ok()
    };
    assert!(effect_read, "Preferred DropEffect is set");
    // Longer than the queue's 300 ms settle window: a counted render would have moved on.
    std::thread::sleep(Duration::from_millis(600));
    assert_eq!(queue::status().next, 1, "still on the file item");
}
