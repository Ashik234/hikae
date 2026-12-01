//! User settings: load/save with defaults (spec section 6.10).

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

use serde::{Deserialize, Serialize};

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
        }
    }
}

pub struct SettingsState(pub RwLock<Settings>, pub PathBuf);

/// Loads settings. A missing file yields defaults (nothing is created); an
/// unparseable file is renamed to `settings.json.invalid` and defaults returned.
pub fn load(path: &Path) -> Settings {
    let Ok(bytes) = fs::read(path) else {
        return Settings::default();
    };
    serde_json::from_slice(&bytes).unwrap_or_else(|_| {
        let invalid = sibling_with_suffix(path, ".invalid");
        let _ = fs::remove_file(&invalid);
        let _ = fs::rename(path, &invalid);
        Settings::default()
    })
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
        assert_eq!(load(&path), s);
        assert!(!dir.path().join("sub").join("settings.json.tmp").exists());
        let raw = fs::read_to_string(&path).unwrap();
        assert!(raw.contains("\"maxItems\"") && raw.contains("\"dark\""));
    }

    #[test]
    fn missing_fields_get_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        fs::write(&path, r#"{"hotkey":"Alt+V"}"#).unwrap();
        let s = load(&path);
        assert_eq!(s.hotkey, "Alt+V");
        assert_eq!(
            s,
            Settings {
                hotkey: "Alt+V".into(),
                ..Settings::default()
            }
        );
    }

    #[test]
    fn missing_file_returns_defaults_without_creating() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        assert_eq!(load(&path), Settings::default());
        assert!(!path.exists());
    }

    #[test]
    fn invalid_json_falls_back_and_renames() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let invalid = dir.path().join("settings.json.invalid");
        fs::write(&invalid, "older").unwrap();
        fs::write(&path, "{not json").unwrap();
        assert_eq!(load(&path), Settings::default());
        assert!(!path.exists());
        assert_eq!(fs::read_to_string(&invalid).unwrap(), "{not json");
    }
}
