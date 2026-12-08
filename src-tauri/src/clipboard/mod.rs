//! Win32 clipboard platform layer: read, write, change watcher and owner lookup.
//! Never logs clipboard content.

mod formats;
mod owner;
mod read;
mod watcher;
mod write;

use std::marker::PhantomData;
use std::sync::atomic::AtomicU32;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use windows::Win32::System::DataExchange::{CloseClipboard, OpenClipboard};

pub use owner::owner_exe;
pub use read::{ClipHeader, RawClip, ReadOutcome, read_clipboard, read_clipboard_gated};
pub use watcher::spawn_watcher;
pub use write::{write_file_drop, write_payload, write_text, write_text_if_unchanged};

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

/// An open clipboard; closed on drop. Borrowing the lock guarantees the clipboard is
/// closed before the in-process lock is released.
struct OpenGuard<'a> {
    _lock: PhantomData<&'a ClipLock>,
}

impl<'a> OpenGuard<'a> {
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
