//! Win32 clipboard platform layer: read, write, change watcher and owner lookup.
//! Never logs clipboard content.

mod formats;
mod owner;
mod read;
mod watcher;
mod write;

use std::marker::PhantomData;
use std::sync::atomic::AtomicU32;
use std::sync::{Mutex, MutexGuard, TryLockError};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::HWND;
use windows::Win32::System::DataExchange::{CloseClipboard, OpenClipboard};
use windows::Win32::UI::WindowsAndMessaging::{
    MSG, MsgWaitForMultipleObjects, PM_NOREMOVE, PM_QS_SENDMESSAGE, PeekMessageW, QS_SENDMESSAGE,
};

pub use owner::owner_exe;
pub use read::{ClipHeader, RawClip, ReadOutcome, read_clipboard, read_clipboard_gated, read_text_unless_private};
pub use watcher::spawn_watcher;
pub use write::{write_file_drop, write_payload, write_text, write_text_if_unchanged};
pub(crate) use write::{
    counts_as_paste, payload_formats, render_all_delayed, render_delayed, split_immediate, write_delayed,
};

#[derive(thiserror::Error, Debug)]
pub enum ClipError {
    #[error("clipboard busy")]
    Busy,
    #[error("win32: {0}")]
    Win32(#[from] windows::core::Error),
}

/// Clipboard sequence number right after Hikae's most recent write; the watcher skips it.
pub static LAST_SELF_WRITE_SEQ: AtomicU32 = AtomicU32::new(0);

/// Sleeps between `OpenClipboard` attempts (another app may hold the clipboard briefly).
const OPEN_BACKOFF_MS: [u64; 5] = [10, 20, 40, 80, 160];

/// Serializes Hikae's own clipboard access: Windows lets a second NULL-owner
/// `OpenClipboard` succeed while another thread of the same process has it open.
/// Writers also hold it until `LAST_SELF_WRITE_SEQ` is recorded (see the watcher).
static IN_PROCESS: Mutex<()> = Mutex::new(());

type ClipLock = MutexGuard<'static, ()>;

fn lock_clipboard() -> ClipLock {
    IN_PROCESS.lock().unwrap_or_else(|e| e.into_inner())
}

/// [`lock_clipboard`] for the paste queue's owner thread. While another Hikae thread holds
/// the lock it may be inside `EmptyClipboard`, which sends WM_DESTROYCLIPBOARD to the owner
/// window and waits for it; a plain blocking lock would deadlock, so this waits while
/// answering sent messages.
fn lock_clipboard_pumping() -> ClipLock {
    loop {
        match IN_PROCESS.try_lock() {
            Ok(guard) => return guard,
            Err(TryLockError::Poisoned(e)) => return e.into_inner(),
            Err(TryLockError::WouldBlock) => wait_pumping(Duration::from_millis(2)),
        }
    }
}

/// Sleeps for `d` while delivering messages other threads and processes send to this
/// thread's windows (WM_RENDERFORMAT, WM_DESTROYCLIPBOARD); posted messages stay queued.
fn wait_pumping(d: Duration) {
    let deadline = Instant::now() + d;
    loop {
        let mut msg = MSG::default();
        // SAFETY: `msg` outlives the call; PM_NOREMOVE | PM_QS_SENDMESSAGE only delivers
        // sent messages and removes nothing from the queue.
        unsafe {
            let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE | PM_QS_SENDMESSAGE);
        }
        let now = Instant::now();
        if now >= deadline {
            return;
        }
        let ms = (deadline - now).as_millis().clamp(1, u128::from(u32::MAX)) as u32;
        // SAFETY: no handles; wakes early when a message is sent to this thread.
        unsafe {
            MsgWaitForMultipleObjects(None, false, ms, QS_SENDMESSAGE);
        }
    }
}

/// An open clipboard; closed on drop. Borrowing the lock guarantees the clipboard is
/// closed before the in-process lock is released.
struct OpenGuard<'a> {
    _lock: PhantomData<&'a ClipLock>,
}

impl<'a> OpenGuard<'a> {
    /// Opens the clipboard as `owner` (the paste queue's window, on this thread), retrying
    /// like [`OpenGuard::open`] but answering sent messages while it waits: the app that
    /// holds the clipboard open may be waiting on this window for a WM_RENDERFORMAT.
    fn open_owned(_lock: &'a ClipLock, owner: HWND) -> Result<Self, ClipError> {
        // SAFETY: plain Win32 call; the guard closes what it opened.
        if unsafe { OpenClipboard(Some(owner)) }.is_ok() {
            return Ok(OpenGuard { _lock: PhantomData });
        }
        for ms in OPEN_BACKOFF_MS {
            wait_pumping(Duration::from_millis(ms));
            if unsafe { OpenClipboard(Some(owner)) }.is_ok() {
                return Ok(OpenGuard { _lock: PhantomData });
            }
        }
        Err(ClipError::Busy)
    }

    /// Opens the clipboard (no owner window), retrying 5× with backoff, then `Busy`.
    fn open(_lock: &'a ClipLock) -> Result<Self, ClipError> {
        // SAFETY: plain Win32 call; the guard closes what it opened.
        if unsafe { OpenClipboard(None) }.is_ok() {
            return Ok(OpenGuard { _lock: PhantomData });
        }
        for ms in OPEN_BACKOFF_MS {
            std::thread::sleep(Duration::from_millis(ms));
            if unsafe { OpenClipboard(None) }.is_ok() {
                return Ok(OpenGuard { _lock: PhantomData });
            }
        }
        Err(ClipError::Busy)
    }
}

impl Drop for OpenGuard<'_> {
    fn drop(&mut self) {
        // SAFETY: this thread opened the clipboard in `OpenGuard::open`.
        let _ = unsafe { CloseClipboard() };
    }
}
