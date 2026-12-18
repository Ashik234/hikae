//! User settings: load/save with defaults (spec section 6.10).

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::RwLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri_plugin_global_shortcut::{Code, Modifiers, Shortcut};

use crate::privacy;

pub const FALLBACK_HOTKEY: &str = "Control+Alt+V";

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

/// Where the popup opens.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum PopupPlacement {
    /// Near the text cursor (or the mouse cursor).
    #[default]
    Cursor,
    /// Where the user last dragged it.
    Remembered,
}

/// Modifier keys of the quick-paste shortcuts (plus the digits 1-9).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum QuickPasteKeys {
    #[default]
    CtrlAlt,
    CtrlShift,
    AltShift,
}

/// A remembered popup spot: physical top-left plus the monitor's device name.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SavedPos {
    pub x: i32,
    pub y: i32,
    pub monitor: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub hotkey: String,
    pub autostart: bool,
    pub theme: Theme,
    pub fetch_link_meta: bool,
    pub ignore_apps: Vec<String>,
    /// `None` = unlimited.
    pub max_items: Option<u32>,
    pub max_age_days: Option<u32>,
    pub welcome_done: bool,
    pub last_update_check: Option<i64>,
    pub last_vacuum: Option<i64>,
    pub popup_placement: PopupPlacement,
    pub popup_pos: Option<SavedPos>,
    /// Install a found update by itself when no Hikae window is open.
    pub auto_install_updates: bool,
    /// Ask GitHub for the latest version in the background, every 6 hours. Off: only the
    /// Check for updates button and tray item check.
    pub auto_check_updates: bool,
    /// Shortcut that grabs text from the screen. Empty = off.
    #[serde(default = "default_grab_hotkey")]
    pub grab_hotkey: String,
    /// Mark likely secrets when copied: hidden in the list, kept out of search, deleted later.
    pub hide_secrets: bool,
    /// Minutes until a secret is deleted. `None` = never.
    pub secret_ttl_minutes: Option<u32>,
    /// Strip tracking parameters from links.
    pub clean_links: bool,
    /// Also rewrite a copied link on the clipboard right away.
    pub clean_clipboard_links: bool,
    /// The one-time pass that marks secrets copied before v0.1.4 has run. Backend-owned.
    pub secrets_marked: bool,
    /// Ctrl+Alt+1-9 (or another modifier set) pastes the Nth item of a board.
    pub quick_paste: bool,
    /// Board the quick-paste keys read from. `None` or a deleted board = Pinned.
    pub quick_paste_board: Option<i64>,
    pub quick_paste_keys: QuickPasteKeys,
    /// Width in px of the viewer's text panel as last dragged. `None` = the default.
    /// Backend-owned: only `set_viewer_panel_width` changes it.
    pub viewer_panel_width: Option<u32>,
    /// The first-run tour was finished or skipped. Backend-owned: only `set_tour_seen` changes it.
    pub tour_seen: bool,
    /// Newest What's new notes the user closed. Backend-owned: only `set_whats_new_seen`
    /// changes it. A file from before this setting loads it as 0.1.4; a new install starts
    /// at the running version, so it never shows old notes.
    #[serde(default = "legacy_whats_new_seen")]
    pub whats_new_seen: String,
}

/// Smallest and largest stored viewer panel width, in px.
const PANEL_WIDTH_RANGE: std::ops::RangeInclusive<u32> = 260..=4000;

/// Keeps a stored panel width sane; the viewer re-clamps to its own window when it opens.
pub fn clamp_stored_panel_width(px: u32) -> u32 {
    px.clamp(*PANEL_WIDTH_RANGE.start(), *PANEL_WIDTH_RANGE.end())
}

impl Settings {
    /// The quick-paste modifier set to register, or `None` when quick paste is off.
    pub fn quick_keys(&self) -> Option<QuickPasteKeys> {
        self.quick_paste.then_some(self.quick_paste_keys)
    }
}

fn legacy_whats_new_seen() -> String {
    "0.1.4".to_string()
}

/// A plain dotted version: 1 to 4 parts of 1 to 5 digits each.
pub fn is_version(s: &str) -> bool {
    let parts: Vec<&str> = s.split('.').collect();
    (1..=4).contains(&parts.len())
        && parts.iter().all(|p| (1..=5).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit()))
}

fn default_grab_hotkey() -> String {
    "Super+Shift+X".to_string()
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            hotkey: "Super+Alt+V".to_string(),
            autostart: true,
            theme: Theme::System,
            fetch_link_meta: true,
            ignore_apps: privacy::DEFAULT_IGNORE_APPS
                .iter()
                .map(|s| s.to_string())
                .collect(),
            max_items: Some(1000),
            max_age_days: Some(30),
            welcome_done: false,
            last_update_check: None,
            last_vacuum: None,
            popup_placement: PopupPlacement::Cursor,
            popup_pos: None,
            auto_install_updates: true,
            auto_check_updates: true,
            grab_hotkey: default_grab_hotkey(),
            hide_secrets: true,
            secret_ttl_minutes: Some(10),
            clean_links: true,
            clean_clipboard_links: false,
            secrets_marked: false,
            quick_paste: false,
            quick_paste_board: None,
            quick_paste_keys: QuickPasteKeys::CtrlAlt,
            viewer_panel_width: None,
            tour_seen: false,
            whats_new_seen: env!("CARGO_PKG_VERSION").to_string(),
        }
    }
}

/// Current settings, the settings file path, and whether saving is allowed
/// (false when the existing file could not be read; see [`load`]).
pub struct SettingsState {
    pub settings: RwLock<Settings>,
    pub path: PathBuf,
    pub can_save: bool,
}

impl SettingsState {
    /// Saves unless the existing file was unreadable at start-up.
    pub fn persist(&self, s: &Settings) -> std::io::Result<()> {
        if !self.can_save {
            return Ok(());
        }
        save(&self.path, s)
    }
}

/// A global shortcut must parse and use Ctrl, Alt or Win (Shift alone would swallow
/// ordinary typing in every app); Tab and Escape are never the key.
pub fn validate_hotkey(hotkey: &str) -> Result<(), String> {
    let shortcut: Shortcut = hotkey.parse().map_err(|_| format!("“{hotkey}” is not a valid shortcut."))?;
    if !shortcut.mods.intersects(Modifiers::CONTROL | Modifiers::ALT | Modifiers::SUPER) {
        return Err("A shortcut needs Ctrl, Alt or Win.".to_string());
    }
    if matches!(shortcut.key, Code::Tab | Code::Escape) {
        return Err("Tab and Esc can't be used in a shortcut.".to_string());
    }
    Ok(())
}

/// Whether two shortcut strings mean the same keys (modifier order and case don't matter).
/// Strings that don't parse are compared as text, ignoring case.
pub fn same_shortcut(a: &str, b: &str) -> bool {
    match (a.parse::<Shortcut>(), b.parse::<Shortcut>()) {
        (Ok(x), Ok(y)) => x.mods == y.mods && x.key == y.key,
        _ => a.eq_ignore_ascii_case(b),
    }
}

/// An old file may hold the same shortcut for both actions; the grab shortcut then goes off.
fn normalise(mut s: Settings) -> Settings {
    if !s.grab_hotkey.is_empty() && same_shortcut(&s.grab_hotkey, &s.hotkey) {
        s.grab_hotkey = String::new();
    }
    s
}

/// Checks settings coming from a window before they are applied: a changed hotkey must
/// be valid, limits must not be 0 (that would delete everything), and blank ignore-list
/// entries are dropped. An unchanged hotkey is not re-checked, so a hand-edited file
/// can't block other changes.
pub fn sanitize(old: &Settings, mut new: Settings) -> Result<Settings, String> {
    if new.hotkey != old.hotkey {
        validate_hotkey(&new.hotkey)?;
    }
    if new.grab_hotkey != old.grab_hotkey && !new.grab_hotkey.is_empty() {
        validate_hotkey(&new.grab_hotkey)?;
    }
    // Only a change can introduce a clash; an unchanged pair (e.g. from an old file) never
    // blocks other changes.
    if !new.grab_hotkey.is_empty() && same_shortcut(&new.grab_hotkey, &new.hotkey) {
        if new.grab_hotkey != old.grab_hotkey {
            return Err("That shortcut already opens Hikae.".to_string());
        }
        if new.hotkey != old.hotkey {
            return Err("That shortcut is used for grab text.".to_string());
        }
    }
    if new.max_items == Some(0) {
        return Err("Keep at least one item, or choose No limit.".to_string());
    }
    if new.max_age_days == Some(0) {
        return Err("Keep items at least one day, or choose Forever.".to_string());
    }
    new.ignore_apps = new
        .ignore_apps
        .iter()
        .map(|a| a.trim())
        .filter(|a| !a.is_empty())
        .map(str::to_string)
        .collect();
    Ok(new)
}

pub struct LoadedSettings {
    pub settings: Settings,
    /// False when the file exists but could not be read: it must not be overwritten.
    pub can_save: bool,
    /// File name the unparseable settings file was renamed to. Loading runs before the
    /// logger may be up, so the caller logs this.
    pub set_aside: Option<String>,
}

/// Loads settings. A missing file yields defaults (nothing is created). A leading UTF-8
/// byte order mark is ignored. An unparseable file is renamed to a unique
/// `settings.json.bad-<unix_ms>` (earlier copies are kept) and defaults returned. Any
/// other read error (e.g. a transient lock) yields defaults with `can_save = false`,
/// leaving the file alone.
pub fn load(path: &Path) -> LoadedSettings {
    load_with(path, |p| fs::read(p), std::thread::sleep)
}

const READ_RETRIES: u32 = 3;
const READ_RETRY_GAP: Duration = Duration::from_millis(100);

/// [`load`] with the reader and the sleep injected. A read error other than NotFound is
/// retried [`READ_RETRIES`] times, [`READ_RETRY_GAP`] apart (a transient lock, e.g. a
/// virus scanner), before giving up with `can_save = false`.
fn load_with(
    path: &Path,
    read: impl Fn(&Path) -> std::io::Result<Vec<u8>>,
    sleep: impl Fn(Duration),
) -> LoadedSettings {
    let defaults = |can_save| LoadedSettings { settings: Settings::default(), can_save, set_aside: None };
    let mut retries = 0;
    let bytes = loop {
        match read(path) {
            Ok(b) => break b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return defaults(true),
            Err(e) if retries < READ_RETRIES => {
                log::debug!("reading settings failed ({e}); retrying");
                retries += 1;
                sleep(READ_RETRY_GAP);
            }
            Err(e) => {
                log::warn!("reading settings failed ({e}); using defaults and not saving");
                return defaults(false);
            }
        }
    };
    // Notepad and PowerShell's `Out-File` save UTF-8 with a byte order mark; serde rejects it.
    let body = bytes.strip_prefix(UTF8_BOM).unwrap_or(&bytes);
    match serde_json::from_slice(body) {
        Ok(settings) => LoadedSettings { settings: normalise(settings), can_save: true, set_aside: None },
        Err(_) => {
            let bad = set_aside_path(path);
            if let Err(e) = fs::rename(path, &bad) {
                log::warn!("setting aside the invalid settings file failed: {e}");
                return defaults(false);
            }
            let name = bad.file_name().map(|n| n.to_string_lossy().into_owned());
            LoadedSettings { set_aside: name, ..defaults(true) }
        }
    }
}

const UTF8_BOM: &[u8] = b"\xEF\xBB\xBF";

/// A name no earlier set-aside copy has: `settings.json.bad-<unix_ms>`, plus `-<n>` when
/// that is taken (two bad files within one millisecond).
fn set_aside_path(path: &Path) -> PathBuf {
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let base = sibling_with_suffix(path, &format!(".bad-{ms}"));
    let mut candidate = base.clone();
    let mut n = 1;
    while candidate.exists() {
        candidate = sibling_with_suffix(&base, &format!("-{n}"));
        n += 1;
    }
    candidate
}

/// Atomically writes settings: temp file, flush + fsync, rename over target.
pub fn save(path: &Path, s: &Settings) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = sibling_with_suffix(path, ".tmp");
    let json = serde_json::to_vec_pretty(s).map_err(std::io::Error::other)?;
    let mut f = File::create(&tmp)?;
    f.write_all(&json)?;
    f.flush()?;
    f.sync_all()?;
    drop(f);
    fs::rename(&tmp, path)
}

fn sibling_with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_spec() {
        let s = Settings::default();
        assert_eq!(s.hotkey, "Super+Alt+V");
        assert!(s.autostart);
        assert_eq!(s.theme, Theme::System);
        assert!(s.fetch_link_meta);
        let expected: Vec<String> = privacy::DEFAULT_IGNORE_APPS
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(s.ignore_apps, expected);
        assert_eq!(s.max_items, Some(1000));
        assert_eq!(s.max_age_days, Some(30));
        assert!(!s.welcome_done);
        assert_eq!(s.last_update_check, None);
        assert_eq!(s.last_vacuum, None);
        assert_eq!(FALLBACK_HOTKEY, "Control+Alt+V");
        assert!(!s.tour_seen);
    }

    #[test]
    fn settings_without_tour_seen_load_as_not_seen() {
        let s: Settings = serde_json::from_str(r#"{"hotkey":"Alt+V","welcomeDone":true}"#).unwrap();
        assert!(!s.tour_seen);
    }

    #[test]
    fn settings_without_whats_new_seen_load_as_0_1_4() {
        let s: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(s.whats_new_seen, "0.1.4");
    }

    #[test]
    fn new_settings_have_seen_the_running_version() {
        assert_eq!(Settings::default().whats_new_seen, env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn is_version_accepts_only_dotted_numbers() {
        for ok in ["0.1.5", "0.1.10", "1", "10.20.30.40"] {
            assert!(is_version(ok), "{ok}");
        }
        for bad in ["", "1..2", "v0.1.5", "0.1.5-beta", "1.2.3.4.5", "123456.1", " 0.1"] {
            assert!(!is_version(bad), "{bad}");
        }
    }

    #[test]
    fn auto_check_updates_defaults_on() {
        assert!(Settings::default().auto_check_updates);
        let old: Settings = serde_json::from_str("{}").unwrap();
        assert!(old.auto_check_updates);
        let off: Settings = serde_json::from_str(r#"{"autoCheckUpdates":false}"#).unwrap();
        assert!(!off.auto_check_updates);
    }

    #[test]
    fn settings_without_auto_install_load_as_on() {
        let s: Settings = serde_json::from_str(r#"{"hotkey":"Alt+V"}"#).unwrap();
        assert!(s.auto_install_updates);
        assert!(Settings::default().auto_install_updates);
        let off: Settings = serde_json::from_str(r#"{"autoInstallUpdates":false}"#).unwrap();
        assert!(!off.auto_install_updates);
    }

    #[test]
    fn settings_load_secret_and_link_defaults() {
        let s: Settings = serde_json::from_str(r#"{"hotkey":"Alt+V"}"#).unwrap();
        assert!(s.hide_secrets);
        assert_eq!(s.secret_ttl_minutes, Some(10));
        assert!(s.clean_links);
        assert!(!s.clean_clipboard_links);
        assert_eq!(
            s,
            Settings { hotkey: "Alt+V".into(), whats_new_seen: legacy_whats_new_seen(), ..Settings::default() }
        );
        let never: Settings = serde_json::from_str(r#"{"secretTtlMinutes":null}"#).unwrap();
        assert_eq!(never.secret_ttl_minutes, None);
    }

    #[test]
    fn settings_without_grab_hotkey_load_default() {
        let s: Settings = serde_json::from_str(r#"{"hotkey":"Alt+V"}"#).unwrap();
        assert_eq!(s.grab_hotkey, "Super+Shift+X");
        assert_eq!(Settings::default().grab_hotkey, "Super+Shift+X");
        let off: Settings = serde_json::from_str(r#"{"grabHotkey":""}"#).unwrap();
        assert_eq!(off.grab_hotkey, "");
    }

    #[test]
    fn rejects_grab_equal_to_popup() {
        let old = Settings::default();
        let same = Settings { grab_hotkey: "super+alt+v".into(), ..old.clone() };
        assert_eq!(sanitize(&old, same), Err("That shortcut already opens Hikae.".to_string()));
        let ok = Settings { grab_hotkey: "Control+Alt+G".into(), ..old.clone() };
        assert!(sanitize(&old, ok).is_ok());
        let off = Settings { grab_hotkey: String::new(), ..old.clone() };
        assert!(sanitize(&old, off).is_ok());
        let bad = Settings { grab_hotkey: "Shift+A".into(), ..old.clone() };
        assert!(sanitize(&old, bad).is_err());
    }

    #[test]
    fn unchanged_conflicting_pair_does_not_block_other_changes() {
        let old = Settings { hotkey: "Super+Shift+X".into(), ..Settings::default() };
        assert_eq!(old.hotkey, old.grab_hotkey);
        assert!(sanitize(&old, Settings { autostart: false, ..old.clone() }).is_ok());
    }

    #[test]
    fn clash_message_follows_the_key_that_changed() {
        let old = Settings::default();
        let grab = Settings { grab_hotkey: "Super+Alt+V".into(), ..old.clone() };
        assert_eq!(sanitize(&old, grab), Err("That shortcut already opens Hikae.".to_string()));
        let popup = Settings { hotkey: "Super+Shift+X".into(), ..old.clone() };
        assert_eq!(sanitize(&old, popup), Err("That shortcut is used for grab text.".to_string()));
    }

    #[test]
    fn clash_ignores_modifier_order() {
        assert!(same_shortcut("Shift+Super+X", "Super+Shift+X"));
        assert!(same_shortcut("super+shift+x", "Super+Shift+X"));
        assert!(!same_shortcut("Super+Shift+X", "Super+Alt+X"));
        let old = Settings::default();
        let new = Settings { grab_hotkey: "Alt+Super+V".into(), ..old.clone() };
        assert!(sanitize(&old, new).is_err());
    }

    #[test]
    fn load_turns_grab_off_when_it_equals_the_popup_key() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        fs::write(&path, r#"{"hotkey":"Shift+Super+X"}"#).unwrap();
        let s = load(&path).settings;
        assert_eq!(s.hotkey, "Shift+Super+X");
        assert_eq!(s.grab_hotkey, "");
    }

    #[test]
    fn settings_without_placement_fields_load_as_cursor() {
        let s: Settings = serde_json::from_str(r#"{"hotkey":"Alt+V","theme":"dark"}"#).unwrap();
        assert_eq!(s.popup_placement, PopupPlacement::Cursor);
        assert_eq!(s.popup_pos, None);
        let json = serde_json::to_string(&Settings {
            popup_placement: PopupPlacement::Remembered,
            popup_pos: Some(SavedPos { x: 1, y: 2, monitor: "M".into() }),
            ..Settings::default()
        })
        .unwrap();
        assert!(json.contains(r#""popupPlacement":"remembered""#), "{json}");
        assert!(json.contains(r#""popupPos":{"x":1,"y":2,"monitor":"M"}"#), "{json}");
    }

    #[test]
    fn viewer_panel_width_defaults_to_none() {
        let s: Settings = serde_json::from_str(r#"{"hotkey":"Alt+V"}"#).unwrap();
        assert_eq!(s.viewer_panel_width, None);
    }

    #[test]
    fn viewer_panel_width_round_trips() {
        let json = serde_json::to_string(&Settings { viewer_panel_width: Some(420), ..Settings::default() }).unwrap();
        assert!(json.contains(r#""viewerPanelWidth":420"#), "{json}");
        let back: Settings = serde_json::from_str(&json).unwrap();
        assert_eq!(back.viewer_panel_width, Some(420));
    }

    #[test]
    fn clamp_stored_panel_width_limits() {
        assert_eq!(clamp_stored_panel_width(100), 260);
        assert_eq!(clamp_stored_panel_width(420), 420);
        assert_eq!(clamp_stored_panel_width(9000), 4000);
    }

    #[test]
    fn round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sub").join("settings.json");
        let s = Settings {
            hotkey: "Alt+V".into(),
            theme: Theme::Dark,
            max_items: None,
            last_vacuum: Some(42),
            ignore_apps: vec!["a.exe".into()],
            ..Settings::default()
        };
        save(&path, &s).unwrap();
        assert_eq!(load(&path).settings, s);
        assert!(!dir.path().join("sub").join("settings.json.tmp").exists());
        let raw = fs::read_to_string(&path).unwrap();
        assert!(raw.contains("\"maxItems\"") && raw.contains("\"dark\""));
    }

    #[test]
    fn missing_fields_get_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        fs::write(&path, r#"{"hotkey":"Alt+V"}"#).unwrap();
        let s = load(&path).settings;
        assert_eq!(s.hotkey, "Alt+V");
        assert_eq!(
            s,
            Settings {
                hotkey: "Alt+V".into(),
                whats_new_seen: legacy_whats_new_seen(),
                ..Settings::default()
            }
        );
    }

    #[test]
    fn missing_file_returns_defaults_without_creating() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        assert_eq!(load(&path).settings, Settings::default());
        assert!(!path.exists());
    }

    #[test]
    fn hotkey_needs_ctrl_alt_or_win() {
        for ok in ["Super+Alt+V", "Control+Alt+K", "Alt+Shift+1", "Control+F5"] {
            assert_eq!(validate_hotkey(ok), Ok(()), "{ok}");
        }
        for bad in ["Shift+A", "Shift+Tab", "A", "Control+Tab", "Alt+Escape", "Control+Alt+Nope", ""] {
            assert!(validate_hotkey(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn sanitize_rejects_bad_values_and_trims_ignore_list() {
        let old = Settings::default();
        let new = Settings { ignore_apps: vec![" slack.exe ".into(), "".into(), "   ".into()], ..old.clone() };
        assert_eq!(sanitize(&old, new).unwrap().ignore_apps, vec!["slack.exe".to_string()]);

        assert!(sanitize(&old, Settings { hotkey: "Shift+Tab".into(), ..old.clone() }).is_err());
        assert!(sanitize(&old, Settings { max_items: Some(0), ..old.clone() }).is_err());
        assert!(sanitize(&old, Settings { max_age_days: Some(0), ..old.clone() }).is_err());
        assert!(sanitize(&old, Settings { max_items: None, max_age_days: None, ..old.clone() }).is_ok());

        // An unchanged (e.g. hand-edited) hotkey does not block other changes.
        let legacy = Settings { hotkey: "Shift+A".into(), ..old.clone() };
        assert!(sanitize(&legacy, Settings { autostart: false, ..legacy.clone() }).is_ok());
    }

    #[test]
    fn quick_paste_defaults() {
        let s: Settings = serde_json::from_str("{}").unwrap();
        assert!(!s.quick_paste);
        assert_eq!(s.quick_paste_board, None);
        assert_eq!(s.quick_paste_keys, QuickPasteKeys::CtrlAlt);
        let s: Settings = serde_json::from_str(r#"{"quickPasteKeys":"ctrlShift","quickPasteBoard":3}"#).unwrap();
        assert_eq!(s.quick_paste_keys, QuickPasteKeys::CtrlShift);
        assert_eq!(s.quick_paste_board, Some(3));
        assert_eq!(serde_json::to_value(QuickPasteKeys::AltShift).unwrap(), "altShift");
    }

    #[test]
    fn missing_file_gives_defaults_and_can_save() {
        let dir = tempfile::tempdir().unwrap();
        let l = load(&dir.path().join("settings.json"));
        assert_eq!(l.settings, Settings::default());
        assert!(l.can_save);
    }

    #[test]
    fn unreadable_file_keeps_file_and_cannot_save() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        fs::write(&path, r#"{"hotkey":"Alt+V"}"#).unwrap();
        let lock = fs::OpenOptions::new().read(true).write(true).share_mode(0).open(&path).unwrap();
        let l = load(&path);
        assert!(!l.can_save);
        assert_eq!(l.settings, Settings::default());
        drop(lock);
        assert_eq!(fs::read_to_string(&path).unwrap(), r#"{"hotkey":"Alt+V"}"#);
        assert!(set_aside_files(dir.path()).is_empty());
    }

    /// Names of the set-aside copies (`settings.json.bad-<unix_ms>`) in `dir`.
    fn set_aside_files(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with("settings.json.bad-"))
            .collect();
        names.sort();
        names
    }

    #[test]
    fn corrupt_json_is_set_aside_under_a_unique_name_and_defaults_used() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let older = dir.path().join("settings.json.bad");
        fs::write(&older, "older").unwrap();
        fs::write(&path, "{not json").unwrap();
        let l = load(&path);
        assert_eq!(l.settings, Settings::default());
        assert!(l.can_save);
        assert!(!path.exists());
        assert_eq!(fs::read_to_string(&older).unwrap(), "older", "an earlier bad copy is kept");
        let names = set_aside_files(dir.path());
        assert_eq!(names.len(), 1, "{names:?}");
        let suffix = names[0].trim_start_matches("settings.json.bad-");
        assert!(suffix.parse::<u64>().is_ok(), "{}", names[0]);
        assert_eq!(fs::read_to_string(dir.path().join(&names[0])).unwrap(), "{not json");
        assert_eq!(l.set_aside.as_deref(), Some(names[0].as_str()));

        // A second bad file in the same run never replaces the first copy.
        fs::write(&path, "{still not json").unwrap();
        let l2 = load(&path);
        let names2 = set_aside_files(dir.path());
        assert_eq!(names2.len(), 2, "{names2:?}");
        assert!(names2.contains(&names[0]));
        assert_eq!(fs::read_to_string(dir.path().join(&names[0])).unwrap(), "{not json");
        assert!(l2.set_aside.is_some_and(|n| n != names[0]));
    }

    #[test]
    fn bom_prefixed_settings_load_normally() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let mut bytes = b"\xEF\xBB\xBF".to_vec();
        bytes.extend_from_slice(br#"{"hotkey":"Alt+V","theme":"dark"}"#);
        fs::write(&path, &bytes).unwrap();
        let l = load(&path);
        assert!(l.can_save);
        assert_eq!(l.settings.hotkey, "Alt+V");
        assert_eq!(l.settings.theme, Theme::Dark);
        assert_eq!(l.set_aside, None);
        assert!(path.exists());
        assert!(set_aside_files(dir.path()).is_empty());
        assert!(!dir.path().join("settings.json.bad").exists());
    }

    #[test]
    fn readable_file_is_not_set_aside() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        fs::write(&path, r#"{"hotkey":"Alt+V"}"#).unwrap();
        assert_eq!(load(&path).set_aside, None);
        assert_eq!(load(&dir.path().join("missing.json")).set_aside, None);
    }

    #[test]
    fn persist_is_skipped_when_saving_is_disallowed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let st = SettingsState { settings: RwLock::new(Settings::default()), path: path.clone(), can_save: false };
        st.persist(&Settings::default()).unwrap();
        assert!(!path.exists());
    }

    #[test]
    fn read_is_retried_before_giving_up() {
        use std::cell::{Cell, RefCell};
        let calls = Cell::new(0);
        let sleeps = RefCell::new(Vec::new());
        let l = load_with(
            Path::new("settings.json"),
            |_| {
                calls.set(calls.get() + 1);
                if calls.get() <= 2 {
                    Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied))
                } else {
                    Ok(br#"{"hotkey":"Alt+V"}"#.to_vec())
                }
            },
            |d| sleeps.borrow_mut().push(d),
        );
        assert!(l.can_save);
        assert_eq!(l.settings.hotkey, "Alt+V");
        assert_eq!(calls.get(), 3);
        assert_eq!(*sleeps.borrow(), vec![Duration::from_millis(100); 2]);
    }

    #[test]
    fn read_gives_up_after_three_retries() {
        use std::cell::Cell;
        let calls = Cell::new(0);
        let l = load_with(
            Path::new("settings.json"),
            |_| {
                calls.set(calls.get() + 1);
                Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied))
            },
            |_| {},
        );
        assert!(!l.can_save);
        assert_eq!(l.settings, Settings::default());
        assert_eq!(calls.get(), 4);
    }
}
