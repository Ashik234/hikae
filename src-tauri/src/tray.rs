//! Tray icon and menu (spec section 6.11), recording pause, and the lazily created
//! Settings and Welcome windows (spec sections 6.10, 6.12).

use std::sync::Mutex;

use serde::Serialize;
use tauri::image::Image;
use tauri::menu::{CheckMenuItem, Menu, MenuBuilder, MenuEvent};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::core::w;

use crate::collect::Collect;
use crate::ingest::PauseState;
use crate::popup::{self, UiStatus};
use crate::queue::QueueStatus;
use crate::settings::{SettingsState, Theme};

pub const TRAY_ID: &str = "main";
pub const SETTINGS_LABEL: &str = "settings";
pub const WELCOME_LABEL: &str = "welcome";

/// Every id the tray menu can carry (the paused and running menus differ in one slot).
pub const MENU_IDS: [&str; 12] = [
    "open",
    "grab_text",
    "collect",
    "stop_queue",
    "pause_5",
    "pause_60",
    "pause_forever",
    "resume",
    "settings",
    "check_updates",
    "install_update",
    "quit",
];

const ICON_LIGHT: &[u8] = include_bytes!("../icons/tray/tray-light.png");
const ICON_DARK: &[u8] = include_bytes!("../icons/tray/tray-dark.png");
const ICON_PAUSED_LIGHT: &[u8] = include_bytes!("../icons/tray/tray-paused-light.png");
const ICON_PAUSED_DARK: &[u8] = include_bytes!("../icons/tray/tray-paused-dark.png");

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TrayAction {
    Open,
    GrabText,
    /// Turns Collect mode on or off.
    ToggleCollect,
    /// Ends the running paste queue.
    StopQueue,
    /// `None` = until resumed.
    Pause(Option<u32>),
    Resume,
    Settings,
    CheckUpdates,
    InstallUpdate,
    Quit,
}

pub fn action_for(id: &str) -> Option<TrayAction> {
    Some(match id {
        "open" => TrayAction::Open,
        "grab_text" => TrayAction::GrabText,
        "collect" => TrayAction::ToggleCollect,
        "stop_queue" => TrayAction::StopQueue,
        "pause_5" => TrayAction::Pause(Some(5)),
        "pause_60" => TrayAction::Pause(Some(60)),
        "pause_forever" => TrayAction::Pause(None),
        "resume" => TrayAction::Resume,
        "settings" => TrayAction::Settings,
        "check_updates" => TrayAction::CheckUpdates,
        "install_update" => TrayAction::InstallUpdate,
        "quit" => TrayAction::Quit,
        _ => return None,
    })
}

#[derive(Clone, Debug, PartialEq)]
enum Entry {
    Item(&'static str, String),
    /// A checkable item: id, label, checked.
    Check(&'static str, String, bool),
    Separator,
}

/// The update item as `(menu id, label)`: "Install Hikae X.Y.Z" (id `install_update`) while an
/// update waits and automatic installs are off, else "Check for updates" (id `check_updates`).
/// The id is fixed when the menu is built, so a click does what the label said.
fn update_item(pending: Option<&str>, auto: bool) -> (&'static str, String) {
    match pending {
        Some(v) if !auto => ("install_update", format!("Install Hikae {v}")),
        _ => ("check_updates", "Check for updates".to_string()),
    }
}

fn auto_install(app: &AppHandle) -> bool {
    app.state::<SettingsState>().settings.read().unwrap().auto_install_updates
}

/// The menu layout: while paused, "Pause until resumed" becomes "Resume recording".
/// "Stop paste queue" follows "Collect copies" while a queue runs.
fn menu_entries(paused: bool, collecting: bool, queue_active: bool, update_item: (&'static str, String)) -> Vec<Entry> {
    use Entry::{Check, Item, Separator};
    let item = |id, label: &str| Item(id, label.to_string());
    let mut entries = vec![
        item("open", "Open Hikae"),
        item("grab_text", "Grab text from screen"),
        Check("collect", "Collect copies".to_string(), collecting),
    ];
    if queue_active {
        entries.push(item("stop_queue", "Stop paste queue"));
    }
    entries.extend([
        Separator,
        item("pause_5", "Pause 5 min"),
        item("pause_60", "Pause 1 hour"),
        if paused { item("resume", "Resume recording") } else { item("pause_forever", "Pause until resumed") },
        Separator,
        item("settings", "Settings"),
        Item(update_item.0, update_item.1),
        Separator,
        item("quit", "Quit Hikae"),
    ]);
    entries
}

#[cfg(test)]
fn menu_ids(paused: bool, install: bool) -> Vec<&'static str> {
    menu_ids_with(paused, install, false)
}

#[cfg(test)]
fn menu_ids_with(paused: bool, install: bool, queue: bool) -> Vec<&'static str> {
    menu_entries(paused, false, queue, update_item(install.then_some("0.2.0"), false))
        .into_iter()
        .filter_map(|e| match e {
            Entry::Item(id, _) | Entry::Check(id, ..) => Some(id),
            Entry::Separator => None,
        })
        .collect()
}

/// `Super+Alt+V` → `Win+Alt+V`, `Control` → `Ctrl`.
pub fn display_hotkey(accel: &str) -> String {
    accel
        .split('+')
        .map(|part| match part {
            "Super" => "Win",
            "Control" | "CommandOrControl" => "Ctrl",
            other => other,
        })
        .collect::<Vec<_>>()
        .join("+")
}

fn tooltip_text(hotkey: Option<&str>, paused: bool, collecting: bool, queue: QueueStatus, update: Option<&str>) -> String {
    let mut text = String::from("Hikae");
    match hotkey {
        Some(h) => text.push_str(&format!("\nShortcut: {}", display_hotkey(h))),
        None => text.push_str("\nNo shortcut: choose one in Settings"),
    }
    if paused {
        text.push_str("\nRecording paused");
    }
    if collecting {
        text.push_str("\nCollecting copies");
    }
    if queue.active {
        text.push_str(&format!("\nPaste queue {} of {}", queue.next, queue.total));
    }
    if let Some(v) = update {
        text.push_str(&format!("\nHikae {v} is available"));
    }
    text
}

/// Icon for the paused state and taskbar theme (`light` = light taskbar, dark glyph).
fn icon_bytes(paused: bool, light: bool) -> &'static [u8] {
    match (paused, light) {
        (false, true) => ICON_LIGHT,
        (false, false) => ICON_DARK,
        (true, true) => ICON_PAUSED_LIGHT,
        (true, false) => ICON_PAUSED_DARK,
    }
}

/// `SystemUsesLightTheme` (the taskbar's theme); a missing value means the dark default.
fn taskbar_is_light() -> bool {
    let mut value = 0u32;
    let mut size = size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("SystemUsesLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&mut value as *mut u32).cast()),
            Some(&mut size),
        )
    };
    status == ERROR_SUCCESS && value == 1
}

/// What the tray currently shows: (paused, light taskbar).
pub struct TrayShown(Mutex<Option<(bool, bool)>>);

#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PauseInfo {
    pub paused: bool,
    /// Unix ms; `None` while paused until resumed (or not paused).
    pub until: Option<i64>,
}

pub fn pause_info(app: &AppHandle) -> PauseInfo {
    let until = *app.state::<PauseState>().0.lock().unwrap();
    pause_info_at(until, crate::now_ms())
}

fn pause_info_at(until: Option<i64>, now_ms: i64) -> PauseInfo {
    match until {
        Some(t) if now_ms < t => PauseInfo { paused: true, until: (t != i64::MAX).then_some(t) },
        _ => PauseInfo { paused: false, until: None },
    }
}

fn active_hotkey(app: &AppHandle) -> Option<String> {
    app.try_state::<UiStatus>().and_then(|s| s.hotkey.lock().unwrap().active.clone())
}

fn collecting(app: &AppHandle) -> bool {
    app.try_state::<Collect>().is_some_and(|c| c.status().on)
}

/// The tooltip for the app's current hotkey, collect, queue and update state.
fn current_tooltip(app: &AppHandle, paused: bool) -> String {
    let update = crate::updater::pending_version(app);
    tooltip_text(active_hotkey(app).as_deref(), paused, collecting(app), crate::queue::status(), update.as_deref())
}

fn build_menu(app: &AppHandle, paused: bool) -> tauri::Result<Menu<tauri::Wry>> {
    let item = update_item(crate::updater::pending_version(app).as_deref(), auto_install(app));
    let mut builder = MenuBuilder::new(app);
    for entry in menu_entries(paused, collecting(app), crate::queue::status().active, item) {
        builder = match entry {
            Entry::Item(id, label) => builder.text(id, label),
            Entry::Check(id, label, checked) => {
                builder.item(&CheckMenuItem::with_id(app, id, label, true, checked, None::<&str>)?)
            }
            Entry::Separator => builder.separator(),
        };
    }
    builder.build()
}

pub fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let paused = pause_info(app).paused;
    let light = taskbar_is_light();
    app.manage(TrayShown(Mutex::new(Some((paused, light)))));
    TrayIconBuilder::with_id(TRAY_ID)
        .icon(Image::from_bytes(icon_bytes(paused, light))?)
        .tooltip(current_tooltip(app, paused))
        .menu(&build_menu(app, paused)?)
        .show_menu_on_left_click(false)
        .on_menu_event(on_menu_event)
        .on_tray_icon_event(|tray, e| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                popup::show(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

fn on_menu_event(app: &AppHandle, event: MenuEvent) {
    match action_for(event.id().as_ref()) {
        Some(TrayAction::Open) => popup::show(app),
        Some(TrayAction::GrabText) => crate::grab::start(app),
        Some(TrayAction::ToggleCollect) => {
            crate::collect::toggle_and_notify(app);
        }
        Some(TrayAction::StopQueue) => crate::queue::stop(),
        Some(TrayAction::Pause(minutes)) => apply_pause(app, minutes),
        Some(TrayAction::Resume) => apply_pause(app, Some(0)),
        Some(TrayAction::Settings) => open_settings(app),
        Some(TrayAction::CheckUpdates) => crate::updater::check_from_tray(app),
        Some(TrayAction::InstallUpdate) => crate::updater::install_from_tray(app),
        Some(TrayAction::Quit) => app.exit(0),
        None => {}
    }
}

/// Swaps the icon, menu and tooltip to the paused (or running) state.
pub fn set_tray_paused(app: &AppHandle, paused: bool) {
    let light = taskbar_is_light();
    if let Some(shown) = app.try_state::<TrayShown>() {
        *shown.0.lock().unwrap() = Some((paused, light));
    }
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };
    let result = Image::from_bytes(icon_bytes(paused, light))
        .and_then(|icon| tray.set_icon(Some(icon)))
        .and_then(|_| build_menu(app, paused))
        .and_then(|menu| tray.set_menu(Some(menu)))
        .and_then(|_| tray.set_tooltip(Some(current_tooltip(app, paused))));
    if let Err(e) = result {
        log::warn!("updating tray failed: {e}");
    }
}

/// Re-reads the hotkey and pending update into the tooltip and the update menu item (after a
/// hotkey change, or when an update is found or cleared).
pub fn refresh_tooltip(app: &AppHandle) {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let paused = pause_info(app).paused;
        match build_menu(app, paused) {
            Ok(menu) => {
                if let Err(e) = tray.set_menu(Some(menu)) {
                    log::warn!("updating tray menu failed: {e}");
                }
            }
            Err(e) => log::warn!("building tray menu failed: {e}"),
        }
        if let Err(e) = tray.set_tooltip(Some(current_tooltip(app, paused))) {
            log::warn!("updating tray tooltip failed: {e}");
        }
    }
}

/// `None` = pause until resumed; `Some(0)` = resume; `Some(n)` = pause for n minutes.
pub fn apply_pause(app: &AppHandle, minutes: Option<u32>) {
    let pause = app.state::<PauseState>();
    let generation = match minutes {
        None => pause.pause_for(None, crate::now_ms()),
        Some(0) => pause.resume(),
        Some(n) => pause.pause_for(Some(i64::from(n) * 60_000), crate::now_ms()),
    };
    log::info!("recording pause changed (minutes={minutes:?})");
    let info = refresh_pause_ui(app);
    if let Some(until) = info.until {
        spawn_pause_expiry(app, until, generation);
    }
}

/// Pushes the current pause state to the tray (icon, menu, tooltip) and the frontend.
fn refresh_pause_ui(app: &AppHandle) -> PauseInfo {
    let info = pause_info(app);
    set_tray_paused(app, info.paused);
    let _ = app.emit("pause-changed", info);
    info
}

/// Longest single sleep of the expiry waiter (one chunk).
const MAX_PAUSE_SLEEP_MS: i64 = 3_600_000;

/// How long to sleep before re-checking a pause ending at `until`; `None` = until resumed.
pub(crate) fn pause_wait_ms(until: i64, now_ms: i64) -> Option<u64> {
    if until == i64::MAX {
        return None;
    }
    Some(until.saturating_sub(now_ms).clamp(0, MAX_PAUSE_SLEEP_MS) as u64)
}

/// One thread per timed pause: sleeps (in chunks of at most an hour) until the pause ends,
/// then resumes through the same path as the tray's Resume entry. Exits if the pause was
/// changed or cleared in the meantime.
fn spawn_pause_expiry(app: &AppHandle, until: i64, generation: u64) {
    let app = app.clone();
    let spawned = std::thread::Builder::new().name("pause-expiry".into()).spawn(move || loop {
        let Some(ms) = pause_wait_ms(until, crate::now_ms()) else {
            return;
        };
        std::thread::sleep(std::time::Duration::from_millis(ms));
        if app.state::<PauseState>().current_gen() != generation {
            return;
        }
        if crate::now_ms() >= until {
            if app.state::<PauseState>().resume_if_gen(generation).is_some() {
                log::info!("timed pause expired");
                refresh_pause_ui(&app);
            }
            return;
        }
    });
    if let Err(e) = spawned {
        log::warn!("starting pause expiry thread failed: {e}");
    }
}

/// Backstop for pause expiry and the taskbar theme (called when the popup is shown and on
/// each ingest; the expiry thread normally ends a pause first) and resyncs the tray if either changed.
pub fn sync_pause(app: &AppHandle) {
    let Some(shown) = app.try_state::<TrayShown>() else {
        return;
    };
    let info = pause_info(app);
    let current = Some((info.paused, taskbar_is_light()));
    let previous = *shown.0.lock().unwrap();
    if previous == current {
        return;
    }
    set_tray_paused(app, info.paused);
    if previous.map(|(p, _)| p) != Some(info.paused) {
        let _ = app.emit("pause-changed", info);
    }
}

fn window_theme(app: &AppHandle) -> Option<tauri::Theme> {
    match app.state::<SettingsState>().settings.read().unwrap().theme {
        Theme::System => None,
        Theme::Light => Some(tauri::Theme::Light),
        Theme::Dark => Some(tauri::Theme::Dark),
    }
}

/// Applies the theme override to the title bars of the Settings and Welcome windows.
pub fn apply_window_theme(app: &AppHandle) {
    let theme = window_theme(app);
    for label in [SETTINGS_LABEL, WELCOME_LABEL] {
        if let Some(win) = app.get_webview_window(label)
            && let Err(e) = win.set_theme(theme)
        {
            log::warn!("setting {label} theme failed: {e}");
        }
    }
}

fn focus(win: &WebviewWindow) {
    let _ = win.unminimize();
    let _ = win.show();
    let _ = win.set_focus();
}

pub fn open_settings(app: &AppHandle) {
    open_settings_at(app, None);
}

/// Shows the Settings window (720×520, created on first use), optionally on `section`.
pub fn open_settings_at(app: &AppHandle, section: Option<&str>) {
    if let Some(win) = app.get_webview_window(SETTINGS_LABEL) {
        focus(&win);
        if let Some(s) = section {
            let _ = win.emit_to(SETTINGS_LABEL, "settings-section", s);
        }
        return;
    }
    let url = match section {
        Some(s) => format!("index.html#{s}"),
        None => "index.html".to_string(),
    };
    let built = WebviewWindowBuilder::new(app, SETTINGS_LABEL, WebviewUrl::App(url.into()))
        .title("Hikae Settings")
        .inner_size(720.0, 520.0)
        .resizable(false)
        .maximizable(false)
        .decorations(true)
        .theme(window_theme(app))
        .center()
        .build();
    match built {
        Ok(win) => focus(&win),
        Err(e) => log::warn!("opening settings failed: {e}"),
    }
}

/// Shows the first-run Welcome window (480×420). Closing it acknowledges with the values
/// it shows (the toggles there save as they change).
pub fn open_welcome(app: &AppHandle) {
    if let Some(win) = app.get_webview_window(WELCOME_LABEL) {
        focus(&win);
        return;
    }
    let built = WebviewWindowBuilder::new(app, WELCOME_LABEL, WebviewUrl::App("index.html".into()))
        .title("Welcome to Hikae")
        .inner_size(480.0, 420.0)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .decorations(true)
        .theme(window_theme(app))
        .center()
        .build();
    match built {
        Ok(win) => {
            let handle = app.clone();
            win.on_window_event(move |e| {
                if let WindowEvent::CloseRequested { .. } = e {
                    let s = handle.state::<SettingsState>().settings.read().unwrap().clone();
                    if !s.welcome_done {
                        crate::commands::acknowledge(&handle, s.fetch_link_meta, s.autostart);
                    }
                }
            });
            focus(&win);
        }
        Err(e) => log::warn!("opening welcome failed: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn tray_menu_ids_are_unique() {
        let mut seen_all = HashSet::new();
        for (paused, install) in [(false, false), (true, false), (false, true), (true, true)] {
            for queue in [false, true] {
                let ids = menu_ids_with(paused, install, queue);
                let unique: HashSet<_> = ids.iter().copied().collect();
                assert_eq!(unique.len(), ids.len(), "duplicate id (paused={paused}): {ids:?}");
                seen_all.extend(unique);
            }
        }
        let expected: HashSet<_> = MENU_IDS.iter().copied().collect();
        assert_eq!(expected.len(), MENU_IDS.len(), "MENU_IDS has duplicates");
        assert_eq!(seen_all, expected);
        for id in MENU_IDS {
            assert!(action_for(id).is_some(), "{id} has no action");
        }
        assert!(action_for("nope").is_none());
    }

    #[test]
    fn tray_grab_text_follows_open() {
        assert_eq!(&MENU_IDS[..2], &["open", "grab_text"]);
        for (paused, install) in [(false, false), (true, true)] {
            assert_eq!(&menu_ids(paused, install)[..2], &["open", "grab_text"]);
        }
        assert_eq!(action_for("grab_text"), Some(TrayAction::GrabText));
        let label = menu_entries(false, false, false, update_item(None, false)).into_iter().find_map(|e| match e {
            Entry::Item("grab_text", label) => Some(label),
            _ => None,
        });
        assert_eq!(label.as_deref(), Some("Grab text from screen"));
    }

    #[test]
    fn menu_has_collect_item() {
        for (paused, install) in [(false, false), (true, true)] {
            assert!(menu_ids(paused, install).contains(&"collect"));
        }
        assert_eq!(action_for("collect"), Some(TrayAction::ToggleCollect));
        for on in [false, true] {
            let entry = menu_entries(false, on, false, update_item(None, false))
                .into_iter()
                .find(|e| matches!(e, Entry::Check("collect", ..)));
            assert_eq!(entry, Some(Entry::Check("collect", "Collect copies".to_string(), on)));
        }
    }

    #[test]
    fn stop_queue_item_only_while_active() {
        assert!(!menu_ids_with(false, false, false).contains(&"stop_queue"));
        let with_queue = menu_ids_with(true, true, true);
        let at = with_queue.iter().position(|id| *id == "stop_queue").expect("stop_queue shown");
        assert_eq!(with_queue[at - 1], "collect", "follows Collect copies");
        let label = menu_entries(false, false, true, update_item(None, false)).into_iter().find_map(|e| match e {
            Entry::Item("stop_queue", label) => Some(label),
            _ => None,
        });
        assert_eq!(label.as_deref(), Some("Stop paste queue"));
        assert_eq!(action_for("stop_queue"), Some(TrayAction::StopQueue));
    }

    #[test]
    fn tooltip_shows_queue_position() {
        let queue = QueueStatus { active: true, next: 2, total: 5 };
        assert_eq!(
            tooltip_text(Some("Super+Alt+V"), false, false, queue, None),
            "Hikae\nShortcut: Win+Alt+V\nPaste queue 2 of 5"
        );
        assert_eq!(
            tooltip_text(Some("Super+Alt+V"), false, true, queue, None),
            "Hikae\nShortcut: Win+Alt+V\nCollecting copies\nPaste queue 2 of 5"
        );
        let idle = QueueStatus { active: false, next: 2, total: 5 };
        assert!(!tooltip_text(Some("Super+Alt+V"), false, false, idle, None).contains("Paste queue"));
    }

    #[test]
    fn tooltip_mentions_collecting() {
        let on = tooltip_text(Some("Super+Alt+V"), false, true, QueueStatus::default(), None);
        assert_eq!(on, "Hikae\nShortcut: Win+Alt+V\nCollecting copies");
        assert!(!tooltip_text(Some("Super+Alt+V"), false, false, QueueStatus::default(), None).contains("Collecting"));
    }

    #[test]
    fn update_item_id_and_label_move_together() {
        let check = ("check_updates", "Check for updates".to_string());
        assert_eq!(update_item(None, false), check);
        assert_eq!(update_item(None, true), check);
        assert_eq!(update_item(Some("0.2.0"), true), check);
        assert_eq!(update_item(Some("0.2.0"), false), ("install_update", "Install Hikae 0.2.0".to_string()));
        assert_eq!(action_for("install_update"), Some(TrayAction::InstallUpdate));
        assert_eq!(action_for("check_updates"), Some(TrayAction::CheckUpdates));
        assert!(menu_ids(false, true).contains(&"install_update") && !menu_ids(false, true).contains(&"check_updates"));
        assert!(menu_ids(false, false).contains(&"check_updates") && !menu_ids(false, false).contains(&"install_update"));
    }

    #[test]
    fn tray_menu_swaps_pause_forever_for_resume() {
        assert!(menu_ids(false, false).contains(&"pause_forever") && !menu_ids(false, false).contains(&"resume"));
        assert!(menu_ids(true, false).contains(&"resume") && !menu_ids(true, false).contains(&"pause_forever"));
    }

    #[test]
    fn tray_icons_are_distinct_pngs() {
        let all = [icon_bytes(false, true), icon_bytes(false, false), icon_bytes(true, true), icon_bytes(true, false)];
        for (i, a) in all.iter().enumerate() {
            assert_eq!(&a[..4], b"\x89PNG");
            assert!(Image::from_bytes(a).is_ok_and(|img| img.width() == 32 && img.height() == 32));
            for b in &all[i + 1..] {
                assert_ne!(a, b);
            }
        }
    }

    #[test]
    fn tray_tooltip_names_hotkey_and_pause() {
        assert_eq!(tooltip_text(Some("Super+Alt+V"), false, false, QueueStatus::default(), None), "Hikae\nShortcut: Win+Alt+V");
        assert_eq!(
            tooltip_text(None, true, false, QueueStatus::default(), None),
            "Hikae\nNo shortcut: choose one in Settings\nRecording paused"
        );
        assert_eq!(display_hotkey("Control+Alt+V"), "Ctrl+Alt+V");
    }

    #[test]
    fn pause_wait_ms_cases() {
        assert_eq!(pause_wait_ms(i64::MAX, 0), None);
        assert_eq!(pause_wait_ms(100, 200), Some(0));
        assert_eq!(pause_wait_ms(1_000, 0), Some(1_000));
        assert_eq!(pause_wait_ms(10_000_000, 0), Some(3_600_000));
    }

    #[test]
    fn pause_info_reports_expiry() {
        assert_eq!(pause_info_at(None, 5), PauseInfo { paused: false, until: None });
        assert_eq!(pause_info_at(Some(10), 5), PauseInfo { paused: true, until: Some(10) });
        assert_eq!(pause_info_at(Some(10), 10), PauseInfo { paused: false, until: None });
        assert_eq!(pause_info_at(Some(i64::MAX), 5), PauseInfo { paused: true, until: None });
    }
}
