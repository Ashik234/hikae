//! Clipboard format IDs (standard and registered) and the privacy-flag reader.

use std::sync::OnceLock;

use windows::Win32::Foundation::HGLOBAL;
use windows::Win32::System::DataExchange::{
    GetClipboardData, IsClipboardFormatAvailable, RegisterClipboardFormatW,
};
use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows::core::HSTRING;

use crate::privacy::PrivacyFlags;

pub const CF_UNICODETEXT: u32 = 13;
pub const CF_DIB: u32 = 8;
pub const CF_DIBV5: u32 = 17;

/// Registered (named) clipboard format IDs, registered once per process.
pub struct Registered {
    pub exclude_monitor: u32,
    pub can_include_history: u32,
    pub can_upload_cloud: u32,
    pub viewer_ignore: u32,
    pub png: u32,
}

pub fn registered() -> &'static Registered {
    static IDS: OnceLock<Registered> = OnceLock::new();
    IDS.get_or_init(|| Registered {
        exclude_monitor: register("ExcludeClipboardContentFromMonitorProcessing"),
        can_include_history: register("CanIncludeInClipboardHistory"),
        can_upload_cloud: register("CanUploadToCloudClipboard"),
        viewer_ignore: register("Clipboard Viewer Ignore"),
        png: register("PNG"),
    })
}

fn register(name: &str) -> u32 {
    // SAFETY: passes a valid NUL-terminated wide string.
    unsafe { RegisterClipboardFormatW(&HSTRING::from(name)) }
}

/// True if `fmt` is on the clipboard. A format ID of 0 (failed registration) is never present.
pub fn has_format(fmt: u32) -> bool {
    // SAFETY: plain Win32 query.
    fmt != 0 && unsafe { IsClipboardFormatAvailable(fmt) }.is_ok()
}

/// Copies the global-memory data of `fmt` out of the clipboard. Call while the clipboard is open.
/// `None` if the format is absent, not an HGLOBAL, or empty.
pub fn global_bytes(fmt: u32) -> Option<Vec<u8>> {
    with_global(fmt, <[u8]>::to_vec)
}

/// Runs `f` on the global-memory data of `fmt` in place (nothing is copied unless `f`
/// copies it), so a caller can inspect a header before deciding to copy the block. Call
/// while the clipboard is open. `None` if the format is absent, not an HGLOBAL, or empty.
pub fn with_global<R>(fmt: u32, f: impl FnOnce(&[u8]) -> R) -> Option<R> {
    if !has_format(fmt) {
        return None;
    }
    // SAFETY: the clipboard is open (caller contract); the handle stays owned by the
    // clipboard, we only lock it, let `f` read `GlobalSize` bytes and unlock it. The slice
    // does not outlive the lock.
    unsafe {
        let h = HGLOBAL(GetClipboardData(fmt).ok()?.0);
        let size = GlobalSize(h);
        if size == 0 {
            return None;
        }
        let p = GlobalLock(h) as *const u8;
        if p.is_null() {
            return None;
        }
        let out = f(std::slice::from_raw_parts(p, size));
        let _ = GlobalUnlock(h);
        Some(out)
    }
}

/// DWORD value of `fmt`: `None` if absent or shorter than 4 bytes.
fn read_dword(fmt: u32) -> Option<u32> {
    let b = global_bytes(fmt)?;
    Some(u32::from_le_bytes(b.get(..4)?.try_into().ok()?))
}

/// Reads the four privacy formats. Call while the clipboard is open.
pub fn read_flags() -> PrivacyFlags {
    let ids = registered();
    PrivacyFlags {
        exclude_monitor: has_format(ids.exclude_monitor),
        can_include_history: read_dword(ids.can_include_history),
        can_upload_cloud: read_dword(ids.can_upload_cloud),
        viewer_ignore: has_format(ids.viewer_ignore),
    }
}
