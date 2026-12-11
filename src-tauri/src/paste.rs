//! Paste into the previous app (spec section 6.4): put the item on the clipboard, hide
//! the popup, give the foreground back to the window the popup was summoned over and
//! send it Ctrl+V. Never logs content.

use std::borrow::Cow;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Manager};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP,
    SendInput, VIRTUAL_KEY, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT, VK_V,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId, IsWindow, SetForegroundWindow};

use crate::clipboard;
use crate::model::Payload;
use crate::popup::{self, PasteTarget};
use crate::queue::{self, QueueHooks};
use crate::store::Store;

/// Keys the hotkey (Win+Alt+V) or the popup's Shift+Enter may still be holding; Ctrl+V
/// is sent only once they are up, else the target would get e.g. Ctrl+Shift+V.
const MODIFIERS: [VIRTUAL_KEY; 5] = [VK_LWIN, VK_RWIN, VK_MENU, VK_CONTROL, VK_SHIFT];
const MODIFIER_TIMEOUT: Duration = Duration::from_millis(500);
/// Quick paste fires while the user still holds the shortcut's modifiers.
const QUICK_MODIFIER_TIMEOUT: Duration = Duration::from_millis(1500);
const MODIFIER_POLL: Duration = Duration::from_millis(10);
/// Pause between restoring the target and sending Ctrl+V, so it is ready for input.
const PASTE_DELAY: Duration = Duration::from_millis(50);
/// Upper bound on waiting for the main thread to hide the popup.
const HIDE_TIMEOUT: Duration = Duration::from_millis(500);

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum PasteOutcome {
    /// Ctrl+V was sent to the previous window.
    Pasted,
    /// The item is on the clipboard, but no keystroke was sent.
    ClipboardOnly,
    /// Every file of a file item was missing, so its paths went on the clipboard as text
    /// (whether Ctrl+V was sent is not reported). The popup says so on its next open.
    PastedPaths,
}

fn key(vk: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 } },
    }
}

/// Ctrl down, V down, V up, Ctrl up.
pub fn ctrl_v_inputs() -> [INPUT; 4] {
    let down = KEYBD_EVENT_FLAGS(0);
    [
        key(VK_CONTROL, down),
        key(VK_V, down),
        key(VK_V, KEYEVENTF_KEYUP),
        key(VK_CONTROL, KEYEVENTF_KEYUP),
    ]
}

fn any_modifier_down() -> bool {
    // SAFETY: plain Win32 query; a negative value means the key is down.
    MODIFIERS.iter().any(|vk| unsafe { GetAsyncKeyState(i32::from(vk.0)) } < 0)
}

/// Polls until none of [`MODIFIERS`] is held; `false` if some still are after `timeout`.
pub fn wait_modifiers_released(timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
        if !any_modifier_down() {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(MODIFIER_POLL);
    }
}

/// Brings `target` to the foreground and sends it Ctrl+V. A missing, stale or invalid
/// target, a refused foreground switch, modifiers still held after the timeout, or a
/// rejected `SendInput` leave the item on the clipboard only. Blocks for 50 ms or more:
/// never call it on the UI thread.
pub fn send_paste(target: Option<isize>, modifier_timeout: Duration) -> PasteOutcome {
    let Some(hwnd) = target.filter(|&h| h != 0).map(|h| HWND(h as *mut c_void)) else {
        log::info!("paste: no target window");
        return PasteOutcome::ClipboardOnly;
    };
    // SAFETY: plain Win32 calls; IsWindow tolerates any handle value.
    unsafe {
        if !IsWindow(Some(hwnd)).as_bool() {
            log::info!("paste: target window is gone");
            return PasteOutcome::ClipboardOnly;
        }
        // SetForegroundWindow may refuse although the target already has the foreground.
        if !SetForegroundWindow(hwnd).as_bool() && GetForegroundWindow() != hwnd {
            log::warn!("paste: target window could not be brought to the foreground");
            return PasteOutcome::ClipboardOnly;
        }
    }
    if !wait_modifiers_released(modifier_timeout) {
        log::warn!("paste: modifier keys still held; Ctrl+V not sent");
        return PasteOutcome::ClipboardOnly;
    }
    std::thread::sleep(PASTE_DELAY);
    let inputs = ctrl_v_inputs();
    // SAFETY: `inputs` is a valid INPUT slice and cbsize is the size of one INPUT.
    let sent = unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
    if sent as usize != inputs.len() {
        log::warn!("paste: SendInput inserted {sent} of {} events", inputs.len());
        return PasteOutcome::ClipboardOnly;
    }
    PasteOutcome::Pasted
}

/// What goes on the clipboard: for a plain paste of an image, its OCR text if it has
/// any; for a plain paste of files, their paths one per line; otherwise the payload
/// itself (text is always written as CF_UNICODETEXT only).
fn clip_content(payload: Payload, plain: bool, ocr_text: Option<String>) -> Payload {
    match (payload, ocr_text) {
        (Payload::Image { .. }, Some(text)) if plain && !text.is_empty() => Payload::Text(text),
        (Payload::Files(paths), _) if plain => Payload::Text(paths_text(&paths)),
        (payload, _) => payload,
    }
}

/// The paths one per line, joined with `"\r\n"`.
fn paths_text(paths: &[PathBuf]) -> String {
    paths.iter().map(|p| p.to_string_lossy()).collect::<Vec<_>>().join("\r\n")
}

/// Files to paste: the files themselves if any of `paths` exists (the target skips the
/// missing ones), else their paths as text. The flag is `true` when it fell back to text.
pub(crate) fn files_payload(paths: &[PathBuf], exists: impl Fn(&Path) -> bool) -> (Payload, bool) {
    if paths.iter().any(|p| exists(p)) {
        (Payload::Files(paths.to_vec()), false)
    } else {
        (Payload::Text(paths_text(paths)), true)
    }
}

/// [`files_payload`] for a file payload, checked against the disk; any other payload is
/// returned unchanged.
fn with_files_checked(payload: Payload) -> (Payload, bool) {
    match payload {
        Payload::Files(paths) => files_payload(&paths, |p| p.exists()),
        other => (other, false),
    }
}

/// The texts joined with `"\r\n"`, in order, a file item giving its paths one per line
/// (W4); `None` if any payload is an image.
pub fn join_texts(payloads: &[Payload]) -> Option<String> {
    payloads
        .iter()
        .map(|p| match p {
            Payload::Text(s) => Some(Cow::Borrowed(s.as_str())),
            Payload::Files(paths) => Some(Cow::Owned(paths_text(paths))),
            Payload::Image { .. } => None,
        })
        .collect::<Option<Vec<_>>>()
        .map(|texts| texts.join("\r\n"))
}

/// The error "Paste all" gives when a selected item is an image.
pub const PASTE_ALL_TEXT_ONLY: &str = "Paste all works with text only";

/// Hides the popup on the main thread and waits (bounded) until it is hidden, so the
/// foreground switch that follows happens with the popup already gone. Its focus-loss
/// handler then finds it invisible and does nothing.
fn hide_popup_now(app: &AppHandle) {
    let (tx, rx) = mpsc::channel();
    let handle = app.clone();
    let queued = app.run_on_main_thread(move || {
        popup::hide(&handle);
        let _ = tx.send(());
    });
    match queued {
        Ok(()) if rx.recv_timeout(HIDE_TIMEOUT).is_err() => log::warn!("paste: popup hide timed out"),
        Ok(()) => {}
        Err(e) => log::warn!("paste: hiding popup failed: {e}"),
    }
}

/// Writes item `id` to the clipboard (Hikae's own write, which the watcher ignores),
/// hides the popup and pastes into the window the popup was summoned over. Records the
/// use for frecency whatever the outcome. Blocking: run it off the UI thread.
pub fn paste_item(
    app: &AppHandle,
    store: &Store,
    id: i64,
    plain: bool,
    now_ms: i64,
) -> Result<PasteOutcome, String> {
    let payload = store
        .payload(id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("item {id} not found"))?;
    let ocr_text = if plain && matches!(payload, Payload::Image { .. }) {
        store.item_detail(id).map_err(|e| e.to_string())?.and_then(|d| d.ocr_text)
    } else {
        None
    };
    let (content, fell_back) = with_files_checked(clip_content(payload, plain, ocr_text));
    clipboard::write_payload(&content).map_err(|e| e.to_string())?;
    let outcome = finish_paste(app, store, id, now_ms, plain)?;
    if fell_back {
        log::info!("paste id={id}: files missing, pasted their paths");
        return Ok(PasteOutcome::PastedPaths);
    }
    Ok(outcome)
}

/// Pastes `text` (already transformed) as plain text through the same hide, target,
/// focus and frecency flow as [`paste_item`]. The stored item is not modified; `id` only
/// receives the frecency bump. Blocking: run it off the UI thread.
pub fn paste_text(app: &AppHandle, store: &Store, id: i64, text: String, now_ms: i64) -> Result<PasteOutcome, String> {
    clipboard::write_payload(&Payload::Text(text)).map_err(|e| e.to_string())?;
    finish_paste(app, store, id, now_ms, true)
}

/// Quick paste: writes item `id` and pastes it into whatever window has the foreground now
/// (the popup is not involved and is not hidden). Waits up to 1.5 s for the shortcut's
/// modifiers to be released. Records the use. Blocking: run it off the UI thread.
pub fn paste_item_to_foreground(
    _app: &AppHandle,
    store: &Store,
    id: i64,
    now_ms: i64,
) -> Result<PasteOutcome, String> {
    // SAFETY: plain Win32 queries; a null foreground window yields pid 0.
    let foreground = unsafe { GetForegroundWindow() };
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(foreground, Some(&mut pid)) };
    if pid == std::process::id() {
        log::info!("quick paste skipped: hikae foreground (id={id})");
        return Ok(PasteOutcome::ClipboardOnly);
    }
    let payload = store
        .payload(id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("item {id} not found"))?;
    // No popup to tell about a fallback to paths: the outcome stays the keystroke's.
    let (payload, fell_back) = with_files_checked(payload);
    clipboard::write_payload(&payload).map_err(|e| e.to_string())?;
    let target = Some(foreground.0 as isize);
    let outcome = send_paste(target, QUICK_MODIFIER_TIMEOUT);
    record_use(store, id, now_ms);
    log::info!("quick paste id={id} outcome={outcome:?} pasted_paths={fell_back}");
    Ok(outcome)
}

/// "Paste all": the items `ids` as text (a file item gives its paths), joined with line
/// breaks in this order, pasted once as plain text through the same flow as [`paste_text`].
/// Fails with [`PASTE_ALL_TEXT_ONLY`] if any is an image. Each item gets its frecency bump.
/// Blocking: run it off the UI thread.
pub fn paste_all(app: &AppHandle, store: &Store, ids: &[i64], now_ms: i64) -> Result<PasteOutcome, String> {
    if ids.is_empty() {
        return Err("nothing to paste".to_string());
    }
    let payloads = ids
        .iter()
        .map(|&id| store.payload(id).map_err(|e| e.to_string())?.ok_or_else(|| format!("item {id} not found")))
        .collect::<Result<Vec<_>, String>>()?;
    let text = join_texts(&payloads).ok_or_else(|| PASTE_ALL_TEXT_ONLY.to_string())?;
    clipboard::write_payload(&Payload::Text(text)).map_err(|e| e.to_string())?;
    let outcome = paste_into_target(app);
    for &id in ids {
        record_use(store, id, now_ms);
    }
    log::info!("paste all count={} outcome={outcome:?}", ids.len());
    Ok(outcome)
}

/// "Paste one by one": arms a paste queue of `ids` (2 to 50) with the first item, then
/// pastes it into the target like any paste; each later Ctrl+V, in any app, pastes the
/// next. Uses are recorded as items are pasted. Blocking: run it off the UI thread.
pub fn start_queue(app: &AppHandle, store: &Arc<Store>, ids: Vec<i64>) -> Result<PasteOutcome, String> {
    queue::start(ids, QueueHooks::for_app(app, store.clone()))?;
    let outcome = paste_into_target(app);
    log::info!("paste queue outcome={outcome:?}");
    Ok(outcome)
}

/// Hides the popup, restores the target window and sends it Ctrl+V.
fn paste_into_target(app: &AppHandle) -> PasteOutcome {
    hide_popup_now(app);
    let target = app
        .try_state::<PasteTarget>()
        .and_then(|t| *t.0.lock().unwrap_or_else(|e| e.into_inner()));
    send_paste(target, MODIFIER_TIMEOUT)
}

fn record_use(store: &Store, id: i64, now_ms: i64) {
    if let Err(e) = store.record_paste(id, now_ms) {
        log::warn!("paste: recording use of id={id} failed: {e}");
    }
}

/// Shared tail: hide the popup, restore the target, send Ctrl+V, record the use.
fn finish_paste(app: &AppHandle, store: &Store, id: i64, now_ms: i64, plain: bool) -> Result<PasteOutcome, String> {
    let outcome = paste_into_target(app);
    record_use(store, id, now_ms);
    log::info!("paste id={id} plain={plain} outcome={outcome:?}");
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ctrl_v_sequence_is_correct() {
        let keys: Vec<(VIRTUAL_KEY, KEYBD_EVENT_FLAGS)> = ctrl_v_inputs()
            .iter()
            .map(|i| {
                assert_eq!(i.r#type, INPUT_KEYBOARD);
                // SAFETY: `ki` is the active member for INPUT_KEYBOARD.
                let ki = unsafe { i.Anonymous.ki };
                assert_eq!((ki.wScan, ki.time, ki.dwExtraInfo), (0, 0, 0));
                (ki.wVk, ki.dwFlags)
            })
            .collect();
        let down = KEYBD_EVENT_FLAGS(0);
        assert_eq!(
            keys,
            [(VK_CONTROL, down), (VK_V, down), (VK_V, KEYEVENTF_KEYUP), (VK_CONTROL, KEYEVENTF_KEYUP)]
        );
    }

    #[test]
    fn send_paste_to_invalid_window_returns_clipboard_only() {
        assert_eq!(send_paste(Some(0x1234_5678), MODIFIER_TIMEOUT), PasteOutcome::ClipboardOnly);
        assert_eq!(send_paste(Some(0), MODIFIER_TIMEOUT), PasteOutcome::ClipboardOnly);
        assert_eq!(send_paste(None, MODIFIER_TIMEOUT), PasteOutcome::ClipboardOnly);
    }

    #[test]
    fn paste_modifier_wait_is_bounded() {
        let start = Instant::now();
        wait_modifiers_released(Duration::from_millis(50));
        assert!(start.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn paste_outcome_matches_ts_shape() {
        assert_eq!(serde_json::to_value(PasteOutcome::Pasted).unwrap(), "pasted");
        assert_eq!(serde_json::to_value(PasteOutcome::ClipboardOnly).unwrap(), "clipboardOnly");
        assert_eq!(serde_json::to_value(PasteOutcome::PastedPaths).unwrap(), "pastedPaths");
    }

    fn image() -> Payload {
        Payload::Image { png: vec![1, 2, 3], width: 1, height: 1 }
    }

    #[test]
    fn paste_plain_image_writes_ocr_text() {
        let got = clip_content(image(), true, Some("scanned".into()));
        assert_eq!(got, Payload::Text("scanned".into()));
    }

    #[test]
    fn paste_plain_image_without_ocr_text_writes_image() {
        assert_eq!(clip_content(image(), true, None), image());
        assert_eq!(clip_content(image(), true, Some(String::new())), image());
    }

    #[test]
    fn join_texts_joins_with_crlf_and_rejects_images() {
        let texts = [Payload::Text("a".into()), Payload::Text("b c".into()), Payload::Text(String::new())];
        assert_eq!(join_texts(&texts).as_deref(), Some("a\r\nb c\r\n"));
        assert_eq!(join_texts(&texts[..1]).as_deref(), Some("a"));
        assert_eq!(join_texts(&[Payload::Text("a".into()), image()]), None);
        assert_eq!(join_texts(&[image()]), None);
    }

    fn two_files() -> Payload {
        Payload::Files(vec![PathBuf::from(r"C:\x.txt"), PathBuf::from(r"D:\y z.pdf")])
    }

    #[test]
    fn join_texts_takes_file_paths_as_lines() {
        let got = join_texts(&[Payload::Text("a".into()), two_files()]);
        assert_eq!(got.as_deref(), Some("a\r\nC:\\x.txt\r\nD:\\y z.pdf"));
        assert_eq!(join_texts(&[two_files()]).as_deref(), Some("C:\\x.txt\r\nD:\\y z.pdf"));
        assert_eq!(join_texts(&[Payload::Text("a".into()), two_files(), image()]), None);
    }

    #[test]
    fn plain_file_paste_is_paths_as_text() {
        assert_eq!(clip_content(two_files(), true, None), Payload::Text("C:\\x.txt\r\nD:\\y z.pdf".into()));
        assert_eq!(clip_content(two_files(), false, None), two_files());
    }

    #[test]
    fn files_payload_falls_back_only_when_all_missing() {
        let paths = [PathBuf::from(r"C:\x.txt"), PathBuf::from(r"D:\y z.pdf")];
        let only_second = |p: &Path| p == Path::new(r"D:\y z.pdf");
        assert_eq!(files_payload(&paths, only_second), (Payload::Files(paths.to_vec()), false));
        assert_eq!(files_payload(&paths, |_| true), (Payload::Files(paths.to_vec()), false));
        assert_eq!(files_payload(&paths, |_| false), (Payload::Text("C:\\x.txt\r\nD:\\y z.pdf".into()), true));
        assert_eq!(files_payload(&paths[..1], |_| false), (Payload::Text("C:\\x.txt".into()), true));
    }

    #[test]
    fn paste_rich_image_and_text_write_payload() {
        assert_eq!(clip_content(image(), false, Some("scanned".into())), image());
        let text = Payload::Text("hello".into());
        assert_eq!(clip_content(text.clone(), true, None), text);
        assert_eq!(clip_content(text.clone(), false, None), text);
    }
}
