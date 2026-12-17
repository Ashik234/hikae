//! Tauri command surface and the `img` protocol (thumbnails, full images, favicons).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use serde_json::json;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_autostart::ManagerExt;

use crate::clipboard;
use crate::export;
use crate::ingest::Workers;
use crate::linkmeta;
use crate::model::{Board, Filter, ItemDetail, ItemKind, ItemSummary, Payload};
use crate::ocr;
use crate::paste::{self, PasteOutcome};
use crate::popup::{self, HotkeyStatus, UiStatus};
use crate::queue::{self, QueueStatus};
use crate::settings::{self, FALLBACK_HOTKEY, Settings, SettingsState};
use crate::snippet::Fill;
use crate::store::{SearchQuery, Store};
use crate::transform::Transform;
use crate::collect::{self, CollectStatus};
use crate::tray::{self, PauseInfo};
use crate::RecoveredFlag;

const SEARCH_LIMIT: u32 = 200;
const FREQUENT_LIMIT: u32 = 8;

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Maps `/thumb/{id}`, `/full/{id}`, `/favicon/{id}` to a PNG body; anything else is a 404.
pub fn img_response(store: &Store, path: &str) -> (u16, Vec<u8>) {
    let not_found = (404, Vec::new());
    let mut parts = path.trim_start_matches('/').split('/');
    let (Some(kind), Some(id), None) = (parts.next(), parts.next(), parts.next()) else {
        return not_found;
    };
    let Ok(id) = id.parse::<i64>() else {
        return not_found;
    };
    let png = match kind {
        "thumb" => store.thumb_png(id).ok().flatten(),
        "favicon" => store.favicon_png(id).ok().flatten(),
        "full" => match store.payload(id) {
            Ok(Some(Payload::Image { png, .. })) => Some(png),
            _ => None,
        },
        _ => None,
    };
    match png {
        Some(bytes) => (200, bytes),
        None => not_found,
    }
}

#[tauri::command(async)]
pub fn search_items(
    store: State<'_, Arc<Store>>,
    query: String,
    filter: Filter,
    board_id: Option<i64>,
) -> Result<Vec<ItemSummary>, String> {
    let q = SearchQuery { text: query, filter, board_id, limit: SEARCH_LIMIT };
    store.search(&q, now_ms()).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn frequent_items(store: State<'_, Arc<Store>>) -> Result<Vec<ItemSummary>, String> {
    store.frequent(FREQUENT_LIMIT, now_ms()).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn item_detail(store: State<'_, Arc<Store>>, id: i64) -> Result<Option<ItemDetail>, String> {
    store.item_detail(id).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn list_boards(store: State<'_, Arc<Store>>) -> Result<Vec<Board>, String> {
    store.list_boards().map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn create_board(store: State<'_, Arc<Store>>, name: String) -> Result<Board, String> {
    store.create_board(&name).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn rename_board(store: State<'_, Arc<Store>>, id: i64, name: String) -> Result<(), String> {
    store.rename_board(id, &name).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn delete_board(store: State<'_, Arc<Store>>, id: i64) -> Result<(), String> {
    store.delete_board(id).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn reorder_boards(store: State<'_, Arc<Store>>, ids: Vec<i64>) -> Result<(), String> {
    store.reorder_boards(&ids).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn add_to_board(store: State<'_, Arc<Store>>, item_id: i64, board_id: i64) -> Result<(), String> {
    store.add_to_board(item_id, board_id).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn remove_from_board(store: State<'_, Arc<Store>>, item_id: i64, board_id: i64) -> Result<(), String> {
    store.remove_from_board(item_id, board_id).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn delete_item(app: AppHandle, store: State<'_, Arc<Store>>, id: i64) -> Result<(), String> {
    store.delete_item(id).map_err(|e| e.to_string())?;
    collect::refresh_after_delete(&app, &store);
    Ok(())
}

#[tauri::command(async)]
pub fn copy_ocr_text(store: State<'_, Arc<Store>>, id: i64) -> Result<(), String> {
    let detail = store.item_detail(id).map_err(|e| e.to_string())?;
    match detail.and_then(|d| d.ocr_text).filter(|t| !t.is_empty()) {
        Some(text) => clipboard::write_text(&text).map(|_| ()).map_err(|e| e.to_string()),
        None => Err("no OCR text".to_string()),
    }
}

/// The item's PNG bytes, or an error when it is not an image.
fn image_png(store: &Store, id: i64) -> Result<Vec<u8>, String> {
    match store.payload(id) {
        Ok(Some(Payload::Image { png, .. })) => Ok(png),
        Ok(_) => Err("not an image".to_string()),
        Err(e) => Err(e.to_string()),
    }
}

/// Writes the item's PNG into `dir` under a fresh `Hikae-….png` name; returns the path.
fn write_png_unique(dir: &std::path::Path, png: &[u8]) -> Result<std::path::PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    export::write_unique(dir, &export::file_name(export::local_now()), png).map_err(|e| e.to_string())
}

/// Saves an image item to the Downloads folder, with no dialog; returns the file name.
#[tauri::command(async)]
pub fn save_image_to_downloads(store: State<'_, Arc<Store>>, id: i64) -> Result<String, String> {
    let png = image_png(&store, id)?;
    let path = write_png_unique(&export::downloads_dir()?, &png)?;
    Ok(path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default())
}

/// Writes an image item to `%TEMP%\Hikae` and puts that file on the clipboard (not recorded as history).
#[tauri::command(async)]
pub fn copy_image_as_file(store: State<'_, Arc<Store>>, id: i64) -> Result<(), String> {
    let png = image_png(&store, id)?;
    let path = write_png_unique(&export::temp_dir(), &png)?;
    clipboard::write_file_drop(&path).map(|_| ()).map_err(|e| e.to_string())
}

/// The error "Show in Explorer" gives when none of a file item's paths exists.
pub const FILES_NOT_FOUND: &str = "Files not found";

/// `explorer.exe`'s argument that opens the folder of `path` with it selected. Passed with
/// `raw_arg`: `arg` would escape the inner quotes.
pub fn explorer_select_arg(path: &Path) -> String {
    format!("/select,\"{}\"", path.display())
}

/// `explorer.exe` in the Windows folder `dir`, or in `C:\Windows` when it is unknown.
fn explorer_in(dir: Option<PathBuf>) -> PathBuf {
    dir.unwrap_or_else(|| PathBuf::from(r"C:\Windows")).join("explorer.exe")
}

/// `%WINDIR%\explorer.exe` by absolute path (from `GetWindowsDirectoryW`), so no PATH or
/// current-folder search can pick up another `explorer.exe`.
fn explorer_exe() -> PathBuf {
    use std::os::windows::ffi::OsStringExt;
    use windows::Win32::System::SystemInformation::GetWindowsDirectoryW;
    let mut buf = [0u16; 260];
    // SAFETY: the buffer is valid for writes of its whole length.
    let n = unsafe { GetWindowsDirectoryW(Some(&mut buf)) } as usize;
    // 0 is a failure; a value past the buffer is the size it would need.
    let dir = (n > 0 && n < buf.len()).then(|| PathBuf::from(std::ffi::OsString::from_wide(&buf[..n])));
    explorer_in(dir)
}

/// The path "Show in Explorer" opens for `payload`: a file item's first existing path.
fn explorer_target(payload: Option<Payload>, exists: impl Fn(&Path) -> bool) -> Result<PathBuf, String> {
    match payload {
        Some(Payload::Files(paths)) => {
            paths.into_iter().find(|p| exists(p)).ok_or_else(|| FILES_NOT_FOUND.to_string())
        }
        Some(_) => Err("not a file item".to_string()),
        None => Err("item not found".to_string()),
    }
}

/// "Show in Explorer": opens Explorer with the file item's first existing path selected.
/// Only an existing path reaches Explorer, so it cannot hold a quote (Windows forbids it in
/// names) to break out of `/select,"…"`; no shell is involved. The path is never logged.
#[tauri::command(async)]
pub fn show_in_explorer(store: State<'_, Arc<Store>>, id: i64) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let payload = store.payload(id).map_err(|e| e.to_string())?;
    let path = explorer_target(payload, |p| p.exists())?;
    std::process::Command::new(explorer_exe())
        .raw_arg(explorer_select_arg(&path))
        .spawn()
        .map(|_| ())
        .map_err(|e| {
            log::warn!("show in explorer id={id}: launch failed ({:?})", e.kind());
            "Explorer could not be opened".to_string()
        })
}

/// The text a QR code encodes for an item: its stored text (a link trimmed); none for images and files.
fn qr_text_for(detail: &ItemDetail) -> Result<String, String> {
    match (detail.summary.kind, detail.text.as_deref()) {
        (ItemKind::Image | ItemKind::File, _) | (_, None) => Err("no text".to_string()),
        (ItemKind::Link, Some(t)) => Ok(t.trim().to_string()),
        (_, Some(t)) => Ok(t.to_string()),
    }
}

/// An SVG QR code of an item's text; `Err("too long")` when it does not fit in one.
#[tauri::command(async)]
pub fn qr_svg(store: State<'_, Arc<Store>>, id: i64) -> Result<String, String> {
    let detail = store.item_detail(id).map_err(|e| e.to_string())?.ok_or_else(|| "no text".to_string())?;
    let text = qr_text_for(&detail)?;
    crate::qr::svg_for(&text).map_err(str::to_string)
}

/// The link a QR line's "Open" opens: the first line of the QR text, if it is an `http` or
/// `https` URL. A line holding a control character, whitespace, `\` or `,` is refused even when
/// it parses: the link comes from an image anyone could have made, and none of those should
/// reach the shell (a comma is legal in a URL, so such a link only loses Open; Copy still works).
pub fn qr_link(qr: &str) -> Option<String> {
    let line = qr.lines().next()?.trim();
    if line.chars().any(|c| c.is_control() || c.is_whitespace() || c == '\\' || c == ',') {
        return None;
    }
    let url = url::Url::parse(line).ok()?;
    matches!(url.scheme(), "http" | "https").then(|| url.to_string())
}

/// The QR text of an image item, secret or not; `None` when it has none. The preview's "Show"
/// asks for it after the user clicks.
#[tauri::command(async)]
pub fn reveal_qr(store: State<'_, Arc<Store>>, id: i64) -> Result<Option<String>, String> {
    Ok(store.qr_text(id).map_err(|e| e.to_string())?.filter(|t| !t.is_empty()))
}

/// Opens the link in an image's QR code in the default browser, with `ShellExecuteW` "open" on
/// the checked http(s) URL alone: no command line is built, so nothing in it can be split off
/// as another argument. The link is never logged.
#[tauri::command(async)]
pub fn open_qr_link(store: State<'_, Arc<Store>>, id: i64) -> Result<(), String> {
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::{HSTRING, PCWSTR, w};
    let qr = store.qr_text(id).map_err(|e| e.to_string())?.unwrap_or_default();
    let url = qr_link(&qr).ok_or_else(|| "no link".to_string())?;
    // SAFETY: valid null-terminated strings that outlive the call; null parameters and directory.
    let result = unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(url), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) };
    // Values above 32 mean success (documented ShellExecute contract).
    let code = result.0 as usize;
    if code > 32 {
        Ok(())
    } else {
        log::warn!("open qr link id={id}: launch failed (code {code})");
        Err("the link could not be opened".to_string())
    }
}

/// The text to copy, or None when there is nothing worth putting on the clipboard.
fn copy_payload(text: &str) -> Option<&str> {
    if text.trim().is_empty() { None } else { Some(text) }
}

/// Copies text the viewer's selection produced. Written with `write_text`, so it is not recorded as history.
#[tauri::command(async)]
pub fn copy_text(text: String) -> Result<(), String> {
    match copy_payload(&text) {
        Some(t) => clipboard::write_text(t).map(|_| ()).map_err(|e| e.to_string()),
        None => Err("nothing to copy".to_string()),
    }
}

#[tauri::command]
pub fn get_settings(state: State<'_, SettingsState>) -> Result<Settings, String> {
    Ok(state.settings.read().map_err(|e| e.to_string())?.clone())
}

/// Side effects a settings change needs.
#[derive(Debug, Default, PartialEq)]
pub struct SettingsEffects {
    pub hotkey: bool,
    /// `Some(on)` when autostart must be enabled / disabled.
    pub autostart: Option<bool>,
    pub prune: bool,
    pub kick_links: bool,
    pub theme: bool,
    /// Pending secret deletions are dropped: "Hide and delete secrets" was turned off, or
    /// "Delete after" became Never. Another finite delay keeps existing expiries.
    pub clear_expiries: bool,
}

pub fn settings_effects(old: &Settings, new: &Settings) -> SettingsEffects {
    SettingsEffects {
        // The board is read when a key is pressed, so changing it needs no re-register.
        hotkey: old.hotkey != new.hotkey
            || old.grab_hotkey != new.grab_hotkey
            || old.quick_paste != new.quick_paste
            || old.quick_paste_keys != new.quick_paste_keys,
        autostart: (old.autostart != new.autostart).then_some(new.autostart),
        prune: old.max_items != new.max_items || old.max_age_days != new.max_age_days,
        kick_links: !old.fetch_link_meta && new.fetch_link_meta,
        theme: old.theme != new.theme,
        clear_expiries: (old.hide_secrets && !new.hide_secrets)
            || (old.secret_ttl_minutes.is_some() && new.secret_ttl_minutes.is_none()),
    }
}

/// Whether this process may write the start-up entry (`HKCU\...\Run\Hikae`). A test
/// profile (`HIKAE_PROFILE_DIR`) shares the registry with the real install, and a debug
/// build's exe path would replace the installed one, so neither ever writes it.
pub fn registry_writes_allowed(profile_override: bool, debug: bool) -> bool {
    !profile_override && !debug
}

/// [`registry_writes_allowed`] for this process, decided once at start-up (managed state).
pub struct RegistryWrites(pub bool);

/// Calls `write` only when registry writes are allowed. `Ok(false)` = skipped.
fn write_autostart_if_allowed(
    allowed: bool,
    on: bool,
    write: impl FnOnce(bool) -> Result<(), String>,
) -> Result<bool, String> {
    if !allowed {
        log::info!("autostart change not applied (test profile or debug build)");
        return Ok(false);
    }
    write(on).map_err(|e| format!("Couldn't change the start-up setting: {e}"))?;
    Ok(true)
}

/// Enables or disables the start-up entry; every caller goes through here, so test
/// profiles and debug builds never write it (the `autostart` setting is still kept).
/// `Ok(false)` when the write was skipped.
fn apply_autostart(app: &AppHandle, on: bool) -> Result<bool, String> {
    let allowed = app.try_state::<RegistryWrites>().is_some_and(|w| w.0);
    write_autostart_if_allowed(allowed, on, |on| {
        let launcher = app.autolaunch();
        let result = if on { launcher.enable() } else { launcher.disable() };
        result.map_err(|e| e.to_string())
    })
}

/// What the start-up registry entry must become, or `None` to leave it alone.
/// `registered` is `None` when the current state could not be read. A wanted entry that
/// already exists is rewritten so a stale path (an older install location) is refreshed.
pub(crate) fn autostart_fix(wanted: bool, registered: Option<bool>) -> Option<bool> {
    match (wanted, registered?) {
        (true, _) => Some(true),
        (false, true) => Some(false),
        (false, false) => None,
    }
}

/// Brings the Run entry in line with the `autostart` setting. Callers must skip this
/// before the welcome screen is done (it decides the entry then).
pub fn reconcile_autostart(app: &AppHandle) {
    let wanted = app.state::<SettingsState>().settings.read().unwrap().autostart;
    let registered = app.autolaunch().is_enabled().ok();
    let Some(target) = autostart_fix(wanted, registered) else {
        return;
    };
    match apply_autostart(app, target) {
        Ok(true) => log::info!("autostart reconciled: {}", if target { "on" } else { "off" }),
        Ok(false) => {}
        Err(e) => log::warn!("{e}"),
    }
}

/// The popup and grab shortcuts a settings value asks for.
fn hotkeys_for(s: &Settings) -> (String, String) {
    (s.hotkey.clone(), s.grab_hotkey.clone())
}

fn set_hotkey_status(app: &AppHandle, status: HotkeyStatus) {
    *app.state::<UiStatus>().hotkey.lock().unwrap() = status;
}

/// Error text of `update_settings` when the change took effect but could not be saved.
pub const NOT_SAVED: &str = "not-saved";

/// Copies the fields the backend owns from `current` into `new`, which comes from a
/// (possibly stale) window copy: `welcome_done`, `last_update_check`, `last_vacuum`,
/// `secrets_marked`, the viewer panel width, `tour_seen`, `whats_new_seen` and the saved
/// popup spot. The spot
/// is set by dragging; choosing "near the text cursor" clears it.
fn adopt_backend_fields(current: &Settings, new: &mut Settings) {
    new.welcome_done = current.welcome_done;
    new.last_update_check = current.last_update_check;
    new.last_vacuum = current.last_vacuum;
    new.secrets_marked = current.secrets_marked;
    new.viewer_panel_width = current.viewer_panel_width;
    new.tour_seen = current.tour_seen;
    new.whats_new_seen = current.whats_new_seen.clone();
    new.popup_pos = match new.popup_placement {
        settings::PopupPlacement::Cursor => None,
        settings::PopupPlacement::Remembered => current.popup_pos.clone(),
    };
}

fn update_settings_blocking(app: &AppHandle, mut new: Settings) -> Result<Settings, String> {
    let state = app.state::<SettingsState>();
    let old = state.settings.read().map_err(|e| e.to_string())?.clone();
    adopt_backend_fields(&old, &mut new);
    // Rejects before any side effect, so nothing changes on error.
    let mut new = settings::sanitize(&old, new)?;
    let fx = settings_effects(&old, &new);

    if fx.hotkey {
        let (popup_key, grab_key) = hotkeys_for(&new);
        let status = popup::register_hotkeys(app, &popup_key, &grab_key, crate::grab::start, new.quick_keys());
        if status.active.is_none() {
            let (old_popup, old_grab) = hotkeys_for(&old);
            set_hotkey_status(
                app,
                popup::register_hotkeys(app, &old_popup, &old_grab, crate::grab::start, old.quick_keys()),
            );
            return Err(format!(
                "{} and the fallback {} are both in use by other apps. Pick another shortcut.",
                tray::display_hotkey(&new.hotkey),
                tray::display_hotkey(FALLBACK_HOTKEY)
            ));
        }
        set_hotkey_status(app, status);
        tray::refresh_tooltip(app);
    }
    if let Some(on) = fx.autostart {
        apply_autostart(app, on)?;
    }
    {
        let mut g = state.settings.write().map_err(|e| e.to_string())?;
        // A drag save, update check or vacuum may have landed since the snapshot above.
        adopt_backend_fields(&g, &mut new);
        state.persist(&new).map_err(|e| e.to_string())?;
        *g = new.clone();
    }
    if fx.clear_expiries {
        // Turning it back on, or a finite delay again, does not retro-expire anything.
        match app.state::<Arc<Store>>().clear_secret_expiries() {
            Ok(n) if n > 0 => {
                let _ = app.emit("history-changed", json!({ "id": 0, "isNew": false }));
            }
            Ok(_) => {}
            Err(e) => log::warn!("clearing secret expiries failed: {e}"),
        }
    }
    crate::secrets::arm(app);
    if fx.prune {
        match app.state::<Arc<Store>>().prune(new.max_items, new.max_age_days, now_ms()) {
            Ok(n) if n > 0 => {
                let _ = app.emit("history-changed", json!({ "id": 0, "isNew": false }));
            }
            Ok(_) => {}
            Err(e) => log::warn!("prune failed: {e}"),
        }
    }
    if old.auto_install_updates != new.auto_install_updates {
        // The tray's update item reads "Install Hikae X.Y.Z" only while installs are manual.
        tray::refresh_tooltip(app);
    }
    if fx.kick_links {
        linkmeta::kick(&app.state::<Workers>().link_tx);
    }
    if fx.theme {
        if let Some(win) = app.get_webview_window(popup::LABEL) {
            popup::apply_backdrop(&win);
        }
        tray::apply_window_theme(app);
    }
    let _ = app.emit("settings-changed", &new);
    if !state.can_save {
        // Applied in memory above, but the file could not be written (or was never read).
        return Err(NOT_SAVED.to_string());
    }
    Ok(new)
}

/// Persists the settings and applies them: hotkey (an error if neither it nor the
/// fallback can be registered; the old one then stays active), autostart, retention
/// (prunes now), link fetching (fetches pending links), theme. Emits `settings-changed`.
/// When saving is disallowed (the settings file was unreadable at start-up) the change is
/// still applied in memory and the call returns `Err("not-saved")`.
#[tauri::command]
pub async fn update_settings(app: AppHandle, settings: Settings) -> Result<Settings, String> {
    tauri::async_runtime::spawn_blocking(move || update_settings_blocking(&app, settings))
        .await
        .map_err(|e| e.to_string())?
}

fn set_viewer_panel_width_blocking(app: &AppHandle, px: u32) -> Result<(), String> {
    let state = app.state::<SettingsState>();
    let current = {
        let mut g = state.settings.write().map_err(|e| e.to_string())?;
        g.viewer_panel_width = Some(settings::clamp_stored_panel_width(px));
        if let Err(e) = state.persist(&g) {
            log::warn!("saving the viewer panel width failed: {e}");
        }
        g.clone()
    };
    let _ = app.emit("settings-changed", &current);
    Ok(())
}

/// Remembers the viewer text panel width (clamped). A dedicated command so a drag never
/// races the Settings window's whole-struct `update_settings`.
#[tauri::command]
pub async fn set_viewer_panel_width(app: AppHandle, px: u32) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || set_viewer_panel_width_blocking(&app, px))
        .await
        .map_err(|e| e.to_string())?
}

fn set_tour_seen_blocking(app: &AppHandle, seen: bool) -> Result<(), String> {
    let state = app.state::<SettingsState>();
    let current = {
        let mut g = state.settings.write().map_err(|e| e.to_string())?;
        g.tour_seen = seen;
        if let Err(e) = state.persist(&g) {
            log::warn!("saving the tour state failed: {e}");
        }
        g.clone()
    };
    let _ = app.emit("settings-changed", &current);
    Ok(())
}

/// Records that the first-run tour was finished or skipped. A dedicated command so it never
/// races the Settings window's whole-struct `update_settings`.
#[tauri::command]
pub async fn set_tour_seen(app: AppHandle, seen: bool) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || set_tour_seen_blocking(&app, seen))
        .await
        .map_err(|e| e.to_string())?
}

fn set_whats_new_seen_blocking(app: &AppHandle, version: String) -> Result<(), String> {
    if !settings::is_version(&version) {
        return Err("Not a version.".into());
    }
    let state = app.state::<SettingsState>();
    let current = {
        let mut g = state.settings.write().map_err(|e| e.to_string())?;
        g.whats_new_seen = version;
        if let Err(e) = state.persist(&g) {
            log::warn!("saving the What's new state failed: {e}");
        }
        g.clone()
    };
    let _ = app.emit("settings-changed", &current);
    Ok(())
}

/// Records the newest What's new notes the user closed. A dedicated command so it never
/// races the Settings window's whole-struct `update_settings`.
#[tauri::command]
pub async fn set_whats_new_seen(app: AppHandle, version: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || set_whats_new_seen_blocking(&app, version))
        .await
        .map_err(|e| e.to_string())?
}

/// Records the first-run choices (spec section 6.12); link fetching starts only now.
pub fn acknowledge(app: &AppHandle, fetch_link_meta: bool, autostart: bool) {
    let state = app.state::<SettingsState>();
    let snapshot = {
        let mut g = state.settings.write().unwrap();
        g.welcome_done = true;
        g.fetch_link_meta = fetch_link_meta;
        g.autostart = autostart;
        if let Err(e) = state.persist(&g) {
            log::warn!("saving settings failed: {e}");
        }
        g.clone()
    };
    // Always applied (where registry writes are allowed): on a first run the Run entry
    // does not exist yet.
    if let Err(e) = apply_autostart(app, autostart) {
        log::warn!("{e}");
    }
    log::info!("welcome acknowledged: fetch_link_meta={fetch_link_meta} autostart={autostart}");
    let _ = app.emit("settings-changed", &snapshot);
    linkmeta::kick(&app.state::<Workers>().link_tx);
}

#[tauri::command]
pub async fn acknowledge_welcome(app: AppHandle, fetch_link_meta: bool, autostart: bool) -> Result<(), String> {
    acknowledge(&app, fetch_link_meta, autostart);
    if let Some(win) = app.get_webview_window(tray::WELCOME_LABEL) {
        win.destroy().map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Async: creating a window from a sync command can deadlock on Windows.
#[tauri::command]
pub async fn open_settings(app: AppHandle) {
    tray::open_settings(&app);
}

pub const LICENSES_URL: &str = "https://github.com/Ashik234/hikae/blob/main/THIRD_PARTY_NOTICES.md";
pub const PRIVACY_URL: &str = "https://github.com/Ashik234/hikae/blob/main/PRIVACY.md";

/// Opens one of the fixed pages above in the default browser. Only constants reach it.
fn open_fixed_url(url: &'static str) -> Result<(), String> {
    std::process::Command::new(explorer_exe())
        .arg(url)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Opens the third-party licenses page in the default browser (a fixed URL only).
#[tauri::command]
pub fn open_licenses() -> Result<(), String> {
    open_fixed_url(LICENSES_URL)
}

/// Opens the privacy page (`PRIVACY.md` on GitHub) in the default browser.
#[tauri::command]
pub fn open_privacy() -> Result<(), String> {
    open_fixed_url(PRIVACY_URL)
}

pub const FEEDBACK_URL: &str = "https://github.com/Ashik234/hikae/issues/new";

/// The new-issue link for `kind` ("bug" or "idea"), with the Hikae and Windows versions as
/// query parameters GitHub fills into the issue form's matching fields.
pub fn feedback_url(kind: &str, hikae: &str, windows: &str) -> Result<String, String> {
    let template = match kind {
        "bug" => "bug_report.yml",
        "idea" => "idea.yml",
        _ => return Err("Unknown feedback kind.".to_string()),
    };
    url::Url::parse_with_params(FEEDBACK_URL, [("template", template), ("hikae", hikae), ("windows", windows)])
        .map(|u| u.to_string())
        .map_err(|e| e.to_string())
}

/// Opens a GitHub issue form in the default browser. The URL is built here from a fixed base;
/// the webview passes only the kind. Nothing from the history is read or sent. Opened with
/// `ShellExecuteW` "open" like `open_qr_link`, so no command line is built.
#[tauri::command(async)]
pub fn open_feedback(app: AppHandle, kind: String) -> Result<(), String> {
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::{HSTRING, PCWSTR, w};
    let windows = crate::popup::windows_label(crate::popup::windows_build());
    let url = feedback_url(&kind, &app.package_info().version.to_string(), &windows)?;
    // SAFETY: valid null-terminated strings that outlive the call; null parameters and directory.
    let result = unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(url), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) };
    // Values above 32 mean success (documented ShellExecute contract).
    let code = result.0 as usize;
    if code > 32 {
        Ok(())
    } else {
        log::warn!("open feedback kind={kind}: launch failed (code {code})");
        Err("Couldn't open the browser.".to_string())
    }
}

#[tauri::command(async)]
pub fn clear_history(app: AppHandle, store: State<'_, Arc<Store>>) -> Result<usize, String> {
    let removed = store.clear_history().map_err(|e| e.to_string())?;
    collect::refresh_after_delete(&app, &store);
    Ok(removed)
}

/// `None` = paused until resumed; `Some(0)` = resume; `Some(n)` = pause for n minutes.
/// Also updates the tray and emits `pause-changed`.
#[tauri::command]
pub fn set_pause(app: AppHandle, minutes: Option<u32>) {
    tray::apply_pause(&app, minutes);
}

#[tauri::command]
pub fn pause_status(app: AppHandle) -> PauseInfo {
    tray::pause_info(&app)
}

/// Turns Collect mode on or off (the next copy starts a new collected item); also updates the
/// tray and emits `collect-changed`. Off the main thread: it waits on the Collect lock, which
/// the capture path holds across store writes.
#[tauri::command(async)]
pub fn set_collect(app: AppHandle, on: bool) -> CollectStatus {
    collect::set_and_notify(&app, on)
}

/// Off the main thread: it reads the store (does the collected item still exist?).
#[tauri::command(async)]
pub fn collect_status(
    app: AppHandle,
    collect: State<'_, collect::Collect>,
    store: State<'_, Arc<Store>>,
) -> CollectStatus {
    let (status, reset) = collect.verified_status(&store);
    if reset {
        collect::notify(&app, status);
    }
    status
}

/// Async and on a blocking thread: the modifier wait and paste delay must not freeze the
/// UI (sync commands run on the main thread).
#[tauri::command]
pub async fn paste_item(
    app: AppHandle,
    store: State<'_, Arc<Store>>,
    id: i64,
    plain: bool,
) -> Result<PasteOutcome, String> {
    let store = store.inner().clone();
    tauri::async_runtime::spawn_blocking(move || paste::paste_item(&app, &store, id, plain, now_ms()))
        .await
        .map_err(|e| e.to_string())?
}

/// "Paste as…": pastes the item's text transformed by `transform`, as plain text. `Plain`
/// takes the existing plain paste. A snippet is filled first, then transformed;
/// `NoPlaceholders` pastes it as stored. The stored item is never modified.
#[tauri::command]
pub async fn paste_item_as(
    app: AppHandle,
    store: State<'_, Arc<Store>>,
    id: i64,
    transform: Transform,
) -> Result<PasteOutcome, String> {
    let store = store.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        if transform == Transform::Plain {
            // A snippet is filled and its `{cursor}` applies, as with Shift+Enter.
            return paste::paste_item(&app, &store, id, true, now_ms());
        }
        // Captured before the write. Without placeholders needs no values (and no clipboard
        // read); any other transform gets a filled snippet, its `{cursor}` ignored.
        let fill = if transform == Transform::NoPlaceholders {
            Fill::capture(false)
        } else {
            paste::fill_for(&store, &[id])?
        };
        let out = paste::text_for_paste_as(&store, id, transform, &fill)?;
        paste::paste_text(&app, &store, id, out, now_ms())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// "Paste original link": pastes the link as copied, before its tracking parameters were
/// removed. An error when the item has no original. The stored item is never modified.
#[tauri::command]
pub async fn paste_original_link(
    app: AppHandle,
    store: State<'_, Arc<Store>>,
    id: i64,
) -> Result<PasteOutcome, String> {
    let store = store.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let detail = store
            .item_detail(id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| format!("item {id} not found"))?;
        let original = detail.summary.original.ok_or_else(|| format!("item {id} has no original link"))?;
        paste::paste_text(&app, &store, id, original, now_ms())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// "Paste all": the items' texts (a file item's paths) joined with line breaks, pasted
/// once. Fails with "Paste all works with text only" if any item is an image.
#[tauri::command]
pub async fn paste_all(app: AppHandle, store: State<'_, Arc<Store>>, ids: Vec<i64>) -> Result<PasteOutcome, String> {
    let store = store.inner().clone();
    tauri::async_runtime::spawn_blocking(move || paste::paste_all(&app, &store, &ids, now_ms()))
        .await
        .map_err(|e| e.to_string())?
}

/// "Paste one by one": pastes the first of `ids` (2 to 50) now; each later Ctrl+V pastes
/// the next. Emits `queue-changed` on every change.
#[tauri::command]
pub async fn start_paste_queue(
    app: AppHandle,
    store: State<'_, Arc<Store>>,
    ids: Vec<i64>,
) -> Result<PasteOutcome, String> {
    let store = store.inner().clone();
    tauri::async_runtime::spawn_blocking(move || paste::start_queue(&app, &store, ids))
        .await
        .map_err(|e| e.to_string())?
}

/// Ends the running paste queue (the clipboard keeps the next item); does not wait.
#[tauri::command]
pub fn stop_paste_queue() {
    queue::stop();
}

#[tauri::command]
pub fn queue_status() -> QueueStatus {
    queue::status()
}

#[tauri::command]
pub fn hide_popup(app: AppHandle) {
    popup::hide(&app);
}

/// Grows the popup to the image viewer's size (`on`) or restores its normal size. `Err`
/// when the window can't be resized; the UI then falls back to the in-popup preview.
#[tauri::command]
pub fn viewer_mode(app: AppHandle, on: bool) -> Result<(), String> {
    popup::set_viewer_mode(&app, on)
}

/// The popup saw a press on its top bar; the backend watches for the drag and saves where
/// it ends.
#[tauri::command]
pub fn popup_drag_begin(app: AppHandle) {
    popup::drag_begin(&app);
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct UiInfo {
    /// `#rrggbb`
    pub accent: String,
    /// `mica` | `acrylic` | `solid`
    pub backdrop: String,
    pub hotkey: Option<String>,
    pub hotkey_fell_back: bool,
    /// The active grab-text shortcut; `None` when off or taken by another app.
    pub grab_hotkey: Option<String>,
    pub ocr_available: bool,
    /// The database was unreadable at startup and a new one was started.
    pub store_recovered: bool,
    /// False when the settings file couldn't be read at startup: changes apply until restart.
    pub can_save: bool,
    /// Version of an update found by the latest check, if any.
    pub update_version: Option<String>,
    /// Quick-paste shortcuts that could not be registered.
    pub quick_paste_taken: Vec<String>,
}

#[tauri::command]
pub fn ui_info(
    app: AppHandle,
    status: State<'_, UiStatus>,
    recovered: State<'_, RecoveredFlag>,
    settings: State<'_, SettingsState>,
) -> Result<UiInfo, String> {
    let hotkey = status.hotkey.lock().map_err(|e| e.to_string())?.clone();
    Ok(UiInfo {
        accent: popup::accent_hex(),
        backdrop: status.backdrop.to_string(),
        hotkey: hotkey.active,
        hotkey_fell_back: hotkey.fell_back,
        grab_hotkey: hotkey.grab_active,
        ocr_available: ocr::ocr_available(),
        store_recovered: recovered.0,
        can_save: settings.can_save,
        update_version: crate::updater::pending_version(&app),
        quick_paste_taken: hotkey.quick_taken,
    })
}

#[tauri::command]
pub async fn check_update(app: AppHandle) -> Result<Option<crate::updater::UpdateInfo>, String> {
    crate::updater::check(&app).await
}

#[tauri::command]
pub fn last_update_result(state: State<'_, crate::updater::UpdateState>) -> crate::updater::UpdateResult {
    state.last_result()
}

#[tauri::command]
pub async fn install_update(app: AppHandle) -> Result<(), String> {
    crate::updater::install(&app).await
}

#[cfg(test)]
mod tests {
    use super::{
        SettingsEffects, copy_payload, UiInfo, adopt_backend_fields, autostart_fix, img_response, registry_writes_allowed,
        settings_effects, write_autostart_if_allowed, hotkeys_for, explorer_select_arg, explorer_target,
        FILES_NOT_FOUND,
    };
    use std::path::{Path, PathBuf};
    use crate::popup;
    use crate::settings::{Settings, Theme};
    use crate::model::{ItemKind, Payload};
    use crate::store::{NewItem, Store};

    #[test]
    fn copy_payload_rejects_blank() {
        assert_eq!(copy_payload(""), None);
        assert_eq!(copy_payload("  \n"), None);
        assert_eq!(copy_payload("x"), Some("x"));
    }

    #[test]
    fn update_settings_keeps_stored_panel_width() {
        let old = Settings { viewer_panel_width: Some(500), ..Settings::default() };
        let mut new = Settings { viewer_panel_width: Some(300), ..Settings::default() };
        adopt_backend_fields(&old, &mut new);
        assert_eq!(new.viewer_panel_width, Some(500));
    }

    #[test]
    fn update_settings_keeps_stored_tour_seen() {
        let old = Settings { tour_seen: true, ..Settings::default() };
        let mut new = Settings { tour_seen: false, ..Settings::default() };
        adopt_backend_fields(&old, &mut new);
        assert!(new.tour_seen);
    }

    #[test]
    fn update_settings_keeps_stored_whats_new_seen() {
        let old = Settings { whats_new_seen: "0.1.5".into(), ..Settings::default() };
        let mut new = Settings { whats_new_seen: "0.0.1".into(), ..Settings::default() };
        adopt_backend_fields(&old, &mut new);
        assert_eq!(new.whats_new_seen, "0.1.5");
    }

    #[test]
    fn popup_pos_rule_follows_placement() {
        use crate::settings::{PopupPlacement, SavedPos};
        let pos = |x| Some(SavedPos { x, y: 0, monitor: "M".into() });
        let old = Settings { popup_placement: PopupPlacement::Remembered, popup_pos: pos(1), ..Settings::default() };
        let mut cursor = Settings { popup_placement: PopupPlacement::Cursor, popup_pos: pos(2), ..old.clone() };
        adopt_backend_fields(&old, &mut cursor);
        assert_eq!(cursor.popup_pos, None);
        let mut remembered = Settings { popup_pos: pos(2), ..old.clone() };
        adopt_backend_fields(&old, &mut remembered);
        assert_eq!(remembered.popup_pos, pos(1), "the incoming value is ignored");
    }

    /// A drag save, update check, vacuum or welcome acknowledgement that lands while
    /// `update_settings` runs must survive: the final write takes these from the current
    /// settings, not from the snapshot taken at the start.
    #[test]
    fn backend_fields_come_from_the_current_settings() {
        use crate::settings::{PopupPlacement, SavedPos};
        let pos = |x| Some(SavedPos { x, y: 0, monitor: "M".into() });
        let snapshot = Settings { popup_placement: PopupPlacement::Remembered, popup_pos: pos(1), ..Settings::default() };
        let mut incoming = Settings { theme: Theme::Dark, ..snapshot.clone() };
        adopt_backend_fields(&snapshot, &mut incoming);
        let current = Settings {
            popup_pos: pos(7),
            last_update_check: Some(11),
            last_vacuum: Some(22),
            welcome_done: true,
            ..snapshot.clone()
        };
        adopt_backend_fields(&current, &mut incoming);
        assert_eq!(incoming.popup_pos, pos(7));
        assert_eq!(incoming.last_update_check, Some(11));
        assert_eq!(incoming.last_vacuum, Some(22));
        assert!(incoming.welcome_done);
        assert_eq!(incoming.theme, Theme::Dark, "the window's own fields are kept");
        assert_eq!(incoming.popup_placement, PopupPlacement::Remembered);
    }

    #[test]
    fn registry_writes_only_from_a_release_build_on_the_real_profile() {
        assert!(registry_writes_allowed(false, false));
        assert!(!registry_writes_allowed(true, false), "test profile");
        assert!(!registry_writes_allowed(false, true), "debug build");
        assert!(!registry_writes_allowed(true, true));
    }

    #[test]
    fn autostart_never_writes_the_registry_from_a_test_profile_or_debug_build() {
        use std::cell::Cell;
        for (profile_override, debug) in [(true, false), (false, true), (true, true)] {
            for on in [true, false] {
                let writes = Cell::new(0);
                let allowed = registry_writes_allowed(profile_override, debug);
                let result = write_autostart_if_allowed(allowed, on, |_| {
                    writes.set(writes.get() + 1);
                    Ok(())
                });
                assert_eq!(result, Ok(false), "override={profile_override} debug={debug} on={on}");
                assert_eq!(writes.get(), 0, "override={profile_override} debug={debug} on={on}");
            }
        }
        let written = Cell::new(None);
        let allowed = registry_writes_allowed(false, false);
        assert_eq!(write_autostart_if_allowed(allowed, true, |on| { written.set(Some(on)); Ok(()) }), Ok(true));
        assert_eq!(written.get(), Some(true));
        let err = write_autostart_if_allowed(true, false, |_| Err("denied".into())).unwrap_err();
        assert!(err.contains("denied"), "{err}");
    }

    #[test]
    fn autostart_fix_cases() {
        assert_eq!(autostart_fix(true, Some(false)), Some(true));
        assert_eq!(autostart_fix(false, Some(true)), Some(false));
        assert_eq!(autostart_fix(true, Some(true)), Some(true));
        assert_eq!(autostart_fix(false, Some(false)), None);
        assert_eq!(autostart_fix(true, None), None);
    }

    fn png() -> Vec<u8> {
        let img = image::RgbaImage::from_pixel(4, 4, image::Rgba([255, 0, 0, 255]));
        let mut out = std::io::Cursor::new(Vec::new());
        img.write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    fn store_with_image() -> (tempfile::TempDir, Store, i64) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("hikae.db"), &[7; 32]).unwrap();
        let id = store
            .insert_or_bump(
                NewItem {
                    kind: ItemKind::Image,
                    payload: Payload::Image { png: png(), width: 4, height: 4 },
                    color: None,
                    source_app: None,
                    secret: None,
                },
                1,
            )
            .unwrap()
            .id;
        (dir, store, id)
    }

    #[test]
    fn thumb_found_returns_png() {
        let (_d, store, id) = store_with_image();
        let (status, body) = img_response(&store, &format!("/thumb/{id}"));
        assert_eq!(status, 200);
        assert_eq!(&body[..4], b"\x89PNG");
        let (status, body) = img_response(&store, &format!("/full/{id}"));
        assert_eq!(status, 200);
        assert_eq!(body, png());
    }

    #[test]
    fn unknown_id_404() {
        let (_d, store, _) = store_with_image();
        assert_eq!(img_response(&store, "/thumb/9999").0, 404);
        assert_eq!(img_response(&store, "/favicon/9999").0, 404);
    }

    #[test]
    fn bad_path_404() {
        let (_d, store, _) = store_with_image();
        for p in ["/thumb/abc", "/../x", "/thumb", "/thumb/1/2", "/other/1", ""] {
            assert_eq!(img_response(&store, p).0, 404, "{p}");
        }
    }

    #[test]
    fn ui_info_matches_ts_shape() {
        let info = UiInfo {
            accent: "#0078d4".into(),
            backdrop: "acrylic".into(),
            hotkey: Some("Super+Alt+V".into()),
            hotkey_fell_back: false,
            grab_hotkey: Some("Super+Shift+X".into()),
            ocr_available: true,
            store_recovered: false,
            can_save: true,
            update_version: None,
            quick_paste_taken: vec!["Control+Alt+3".into()],
        };
        assert_eq!(
            serde_json::to_value(info).unwrap(),
            serde_json::json!({
                "accent": "#0078d4",
                "backdrop": "acrylic",
                "hotkey": "Super+Alt+V",
                "hotkeyFellBack": false,
                "grabHotkey": "Super+Shift+X",
                "ocrAvailable": true,
                "storeRecovered": false,
                "canSave": true,
                "updateVersion": null,
                "quickPasteTaken": ["Control+Alt+3"]
            })
        );
    }

    #[test]
    fn changing_popup_hotkey_keeps_grab_registered() {
        let s = Settings { hotkey: "Control+Alt+K".into(), ..Settings::default() };
        let (popup, grab) = hotkeys_for(&s);
        assert_eq!((popup.as_str(), grab.as_str()), ("Control+Alt+K", "Super+Shift+X"));
        assert_eq!(popup::grab_to_register(&grab, Some(&popup)), Some("Super+Shift+X"));
        let off = Settings { grab_hotkey: String::new(), ..s };
        assert_eq!(popup::grab_to_register(&hotkeys_for(&off).1, Some("Control+Alt+K")), None);
    }

    #[test]
    fn settings_effects_rehotkeys_on_quick_paste_change() {
        let old = Settings::default();
        let on = Settings { quick_paste: true, ..old.clone() };
        assert!(settings_effects(&old, &on).hotkey, "toggle");
        let keys = Settings { quick_paste_keys: crate::settings::QuickPasteKeys::AltShift, ..on.clone() };
        assert!(settings_effects(&on, &keys).hotkey, "keys");
        let board = Settings { quick_paste_board: Some(2), ..on.clone() };
        assert!(!settings_effects(&on, &board).hotkey, "board is read at press time");
    }

    #[test]
    fn settings_effects_follow_changes() {
        let old = Settings::default();
        assert_eq!(settings_effects(&old, &old), SettingsEffects::default());
        let grab = Settings { grab_hotkey: "Control+Alt+G".into(), ..old.clone() };
        assert!(settings_effects(&old, &grab).hotkey, "a new grab key re-registers the shortcuts");

        let new = Settings {
            hotkey: "Control+Alt+K".into(),
            autostart: false,
            max_items: None,
            theme: Theme::Dark,
            ..old.clone()
        };
        assert_eq!(
            settings_effects(&old, &new),
            SettingsEffects {
                hotkey: true,
                autostart: Some(false),
                prune: true,
                kick_links: false,
                theme: true,
                clear_expiries: false,
            }
        );

        let off = Settings { fetch_link_meta: false, ..old.clone() };
        assert!(!settings_effects(&old, &off).kick_links, "turning fetching off needs no kick");
        assert!(settings_effects(&off, &old).kick_links, "turning fetching on fetches pending links");
        let age = Settings { max_age_days: None, ..old.clone() };
        assert!(settings_effects(&old, &age).prune);
        let ignore = Settings { ignore_apps: vec![], ..old.clone() };
        assert_eq!(settings_effects(&old, &ignore), SettingsEffects::default());
    }

    #[test]
    fn settings_effects_clear_expiries_on_off_or_never() {
        let old = Settings::default(); // hide on, 10 minutes
        let never = Settings { secret_ttl_minutes: None, ..old.clone() };
        assert!(settings_effects(&old, &never).clear_expiries, "10 min -> Never");
        let off = Settings { hide_secrets: false, ..old.clone() };
        assert!(settings_effects(&old, &off).clear_expiries, "hiding turned off");
        let five = Settings { secret_ttl_minutes: Some(5), ..old.clone() };
        assert!(!settings_effects(&old, &five).clear_expiries, "no retro-recompute");
        assert!(!settings_effects(&never, &old).clear_expiries, "Never -> 10 min");
        assert!(!settings_effects(&off, &old).clear_expiries, "turning it back on");
        assert!(!settings_effects(&never, &never).clear_expiries);
    }

    fn qr_detail(kind: ItemKind, text: Option<&str>) -> crate::model::ItemDetail {
        use crate::model::{ItemDetail, ItemSummary};
        let summary = ItemSummary {
            id: 1, kind, preview: String::new(), title: None, domain: None, has_favicon: false, color: None,
            image_size: None, source_app: None, last_copied_at: 0, use_count: 0, copy_count: 1, board_ids: vec![],
            byte_size: 0, secret: None, expires_at: None, original: None, cleaned: None, files: None,
        };
        ItemDetail { summary, text: text.map(str::to_string), ocr_text: None, ocr_status: None, ocr_words: None, files: None, qr: None }
    }

    #[test]
    fn qr_text_is_the_stored_text() {
        use super::qr_text_for;
        let link = qr_detail(ItemKind::Link, Some(" https://x.example/a \n"));
        assert_eq!(qr_text_for(&link), Ok("https://x.example/a".to_string()));
        let text = qr_detail(ItemKind::Text, Some(" a b \n"));
        assert_eq!(qr_text_for(&text), Ok(" a b \n".to_string()));
        for kind in [ItemKind::Image, ItemKind::File] {
            assert_eq!(qr_text_for(&qr_detail(kind, Some("x"))), Err("no text".to_string()));
        }
    }

    #[test]
    fn qr_link_is_the_first_line_when_it_is_a_web_link() {
        use super::qr_link;
        assert_eq!(qr_link("https://a.example/x\nfoo"), Some("https://a.example/x".to_string()));
        assert_eq!(qr_link("http://a.example/x"), Some("http://a.example/x".to_string()));
        for not_a_link in ["javascript:alert(1)", "ftp://x", "WIFI:T:nopass;S:cafe;;", "foo\nhttps://a.example/x", ""] {
            assert_eq!(qr_link(not_a_link), None, "{not_a_link:?}");
        }
    }

    #[test]
    fn feedback_url_builds_the_issue_form_link() {
        use super::feedback_url;
        assert_eq!(
            feedback_url("bug", "0.1.5", "Windows 11 (build 22631)").unwrap(),
            "https://github.com/Ashik234/hikae/issues/new?template=bug_report.yml&hikae=0.1.5&windows=Windows+11+%28build+22631%29"
        );
        assert_eq!(
            feedback_url("idea", "0.1.5", "Windows").unwrap(),
            "https://github.com/Ashik234/hikae/issues/new?template=idea.yml&hikae=0.1.5&windows=Windows"
        );
    }

    #[test]
    fn feedback_url_rejects_other_kinds() {
        use super::feedback_url;
        for kind in ["", "Bug", "IDEA", "bug_report.yml", "bug ", "question"] {
            assert!(feedback_url(kind, "0.1.5", "Windows").is_err(), "{kind:?}");
        }
    }

    #[test]
    fn feedback_url_encodes_values() {
        use super::feedback_url;
        let url = feedback_url("bug", "0.1.5-beta+1", "a&b=c d").unwrap();
        assert!(url.ends_with("&hikae=0.1.5-beta%2B1&windows=a%26b%3Dc+d"), "{url}");
    }

    /// GitHub prefills only fields whose id matches a query parameter of `feedback_url`.
    #[test]
    fn feedback_templates_exist_with_version_fields() {
        for yml in [
            include_str!("../../.github/ISSUE_TEMPLATE/bug_report.yml"),
            include_str!("../../.github/ISSUE_TEMPLATE/idea.yml"),
        ] {
            assert!(yml.contains("id: hikae"));
            assert!(yml.contains("id: windows"));
        }
    }

    #[test]
    fn privacy_url_is_the_repo_page() {
        assert_eq!(super::PRIVACY_URL, "https://github.com/Ashik234/hikae/blob/main/PRIVACY.md");
    }

    /// Every control the privacy page sends people to is named the same on the page and in
    /// Settings.
    #[test]
    fn privacy_page_names_the_real_switches() {
        let page = include_str!("../../PRIVACY.md");
        let ui = [
            include_str!("../../src/settings/About.tsx"),
            include_str!("../../src/settings/General.tsx"),
            include_str!("../../src/settings/Privacy.tsx"),
        ]
        .concat();
        for name in [
            "Fetch link titles and icons",
            "Check for updates automatically",
            "Install updates automatically",
            "Check for updates",
            "Clear history",
            "Keep at most",
            "Keep items for",
            "Ignored apps",
            "Pause recording",
            "Hide and delete secrets",
            "Report a bug",
        ] {
            assert!(page.contains(name), "page lacks {name}");
            assert!(ui.contains(name), "Settings lacks {name}");
        }
    }

    /// PRIVACY.md and the README describe what the code does.
    #[test]
    fn privacy_page_matches_the_code() {
        let page = include_str!("../../PRIVACY.md");
        assert!(page.contains(crate::linkmeta::fetch::UA), "names the link-preview User-Agent");
        assert!(!page.contains("generic User-Agent"));
        assert!(page.contains("may be on another site"), "the icon request can go to another host");
        assert!(page.contains("retried once"), "a failed fetch is retried");
        assert!(page.contains("Delete the application data"), "says what the uninstaller option removes");
        assert!(page.contains("only for new links"), "turning titles off keeps fetched ones");
        assert!(page.contains("how often you paste it"), "usage data is listed");
        assert!(page.contains("never their content"), "logs list item activity");
        let readme = include_str!("../../README.md");
        assert!(readme.contains("Check for updates automatically"));
        assert!(!readme.contains("Hikae still checks"));
    }

    #[test]
    fn windows_label_names_the_version() {
        use crate::popup::windows_label;
        assert_eq!(windows_label(Some(22631)), "Windows 11 (build 22631)");
        assert_eq!(windows_label(Some(22000)), "Windows 11 (build 22000)");
        assert_eq!(windows_label(Some(21999)), "Windows 10 (build 21999)");
        assert_eq!(windows_label(Some(19045)), "Windows 10 (build 19045)");
        assert_eq!(windows_label(None), "Windows");
    }

    /// The link reaches ShellExecuteW: anything a command line could split on or smuggle a path
    /// through is refused (Copy still offers the text).
    #[test]
    fn qr_link_refuses_commas_backslashes_spaces_and_control_characters() {
        use super::qr_link;
        for risky in [
            r"https://a.example/?,\\host\share\x.exe",
            "https://a.example/a,b",
            r"https://a.example\x",
            "https://a.example/a b",
            "https://a.example/a\tb",
            "https://a.example/a\u{7}b",
            "https://a.example/a\u{a0}b",
        ] {
            assert_eq!(qr_link(risky), None, "{risky:?}");
        }
        // Surrounding spaces on the line are trimmed, as before.
        assert_eq!(qr_link("  https://a.example/x  "), Some("https://a.example/x".to_string()));
    }

    #[test]
    fn explorer_select_arg_quotes_the_path() {
        assert_eq!(explorer_select_arg(Path::new(r"C:\a b\c.txt")), r#"/select,"C:\a b\c.txt""#);
    }

    #[test]
    fn explorer_target_is_the_first_existing_path() {
        let paths = vec![PathBuf::from(r"C:\gone.txt"), PathBuf::from(r"D:\b.txt"), PathBuf::from(r"E:\c.txt")];
        let exists = |p: &Path| p != Path::new(r"C:\gone.txt");
        let files = Some(Payload::Files(paths.clone()));
        assert_eq!(explorer_target(files.clone(), exists), Ok(PathBuf::from(r"D:\b.txt")));
        assert_eq!(explorer_target(files, |_| false), Err(FILES_NOT_FOUND.to_string()));
        assert_eq!(FILES_NOT_FOUND, "Files not found");
        assert!(explorer_target(Some(Payload::Text("C:\\b.txt".into())), |_| true).is_err());
        assert!(explorer_target(None, |_| true).is_err());
    }

    #[test]
    fn explorer_is_launched_by_absolute_path() {
        use super::{explorer_exe, explorer_in};
        assert_eq!(explorer_in(None), PathBuf::from(r"C:\Windows\explorer.exe"));
        assert_eq!(explorer_in(Some(PathBuf::from(r"D:\Win"))), PathBuf::from(r"D:\Win\explorer.exe"));
        let exe = explorer_exe();
        assert!(exe.is_absolute() && exe.ends_with("explorer.exe") && exe.is_file(), "{exe:?}");
    }

    /// A sync command runs on the main (UI) thread. These wait on the Collect lock, which the
    /// capture path holds across store writes, or read the store: they must be async.
    #[test]
    fn collect_commands_run_off_the_main_thread() {
        let src = include_str!("commands.rs");
        for name in ["set_collect", "collect_status"] {
            let at = src.find(&format!("pub fn {name}(")).unwrap_or_else(|| panic!("{name} not found"));
            let attr = src[..at].trim_end().lines().last().unwrap_or_default();
            assert_eq!(attr, "#[tauri::command(async)]", "{name}");
        }
    }
}
