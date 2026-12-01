//! Which app put the content on the clipboard.

use windows::Win32::Foundation::{CloseHandle, HWND};
use windows::Win32::System::DataExchange::GetClipboardOwner;
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
use windows::core::PWSTR;

/// Lowercase executable file name of the clipboard owner's process, falling back to the
/// foreground window's process (owners may be NULL or already gone).
pub fn owner_exe() -> Option<String> {
    // SAFETY: plain Win32 query.
    exe_from_owner(unsafe { GetClipboardOwner() }.ok())
}

/// `owner_exe` for an owner window captured earlier (e.g. while the clipboard was open).
pub(super) fn exe_from_owner(owner: Option<HWND>) -> Option<String> {
    // SAFETY: plain Win32 query.
    owner
        .and_then(exe_of_window)
        .or_else(|| exe_of_window(unsafe { GetForegroundWindow() }))
}

fn exe_of_window(hwnd: HWND) -> Option<String> {
    if hwnd.is_invalid() {
        return None;
    }
    let mut pid = 0u32;
    // SAFETY: `pid` outlives the call; the process handle is closed before returning.
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return None;
        }
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let r = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(process);
        r.ok()?;
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        Some(
            path.rsplit(['\\', '/'])
                .next()
                .unwrap_or(&path)
                .to_lowercase(),
        )
    }
}
