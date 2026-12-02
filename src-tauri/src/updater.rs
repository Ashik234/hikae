//! Auto-update against GitHub Releases (spec section 8): a daily background check, the
//! `check_update` / `install_update` commands, and the "update available" notice.

use std::sync::Mutex;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::settings::{self, SettingsState};
use crate::tray;

/// Placeholder in `tauri.conf.json` until the owner generates the signing key (see
/// docs/RELEASING.md). Updates are reported as "not configured" while it is present.
pub const PUBKEY_PLACEHOLDER: &str = "REPLACE_WITH_OWNER_PUBKEY";
pub const NOT_CONFIGURED: &str = "Updates are not configured in this build.";

const CHECK_INTERVAL_MS: i64 = 24 * 3600 * 1000;

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct UpdateInfo {
    pub version: String,
    pub notes: String,
}

/// Outcome of the latest update check, kept so Settings > About can show it even when it
/// opens after the check finished.
#[derive(Serialize, Clone, Debug, PartialEq, Default)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum UpdateResult {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available { version: String },
    NotConfigured { message: String },
    Error { message: String },
}

impl UpdateResult {
    fn from_check(r: &Result<Option<UpdateInfo>, String>) -> Self {
        match r {
            Ok(Some(i)) => Self::Available { version: i.version.clone() },
            Ok(None) => Self::UpToDate,
            Err(m) if m == NOT_CONFIGURED => Self::NotConfigured { message: m.clone() },
            Err(m) => Self::Error { message: m.clone() },
        }
    }
}

/// The update found by the latest check (kept so Install does not need a second lookup).
#[derive(Default)]
pub struct UpdateState {
    pub found: Mutex<Option<(UpdateInfo, Update)>>,
    pub result: Mutex<UpdateResult>,
}

impl UpdateState {
    pub fn set_result(&self, r: UpdateResult) {
        *self.result.lock().unwrap() = r;
    }

    pub fn last_result(&self) -> UpdateResult {
        self.result.lock().unwrap().clone()
    }
}

/// True when never checked, or the last check was at least 24 hours ago.
pub fn should_check(last: Option<i64>, now_ms: i64) -> bool {
    last.is_none_or(|t| now_ms - t >= CHECK_INTERVAL_MS)
}

pub fn pending_version(app: &AppHandle) -> Option<String> {
    let state = app.try_state::<UpdateState>()?;
    let found = state.found.lock().ok()?;
    found.as_ref().map(|(i, _)| i.version.clone())
}

fn is_configured(app: &AppHandle) -> bool {
    app.config()
        .plugins
        .0
        .get("updater")
        .and_then(|v| v.get("pubkey"))
        .and_then(|v| v.as_str())
        .is_some_and(|k| !k.is_empty() && k != PUBKEY_PLACEHOLDER)
}

/// Looks for a newer release; remembers the outcome, refreshes the tray tooltip and tells
/// open windows (`update-checked`).
pub async fn check(app: &AppHandle) -> Result<Option<UpdateInfo>, String> {
    if let Some(state) = app.try_state::<UpdateState>() {
        state.set_result(UpdateResult::Checking);
    }
    let outcome = check_inner(app).await;
    let result = UpdateResult::from_check(&outcome);
    if let Some(state) = app.try_state::<UpdateState>() {
        state.set_result(result.clone());
    }
    let _ = app.emit("update-checked", result);
    outcome
}

async fn check_inner(app: &AppHandle) -> Result<Option<UpdateInfo>, String> {
    if !is_configured(app) {
        log::warn!("update check skipped: no signing public key configured");
        return Err(NOT_CONFIGURED.to_string());
    }
    let updater = app.updater().map_err(|e| {
        log::warn!("updater unavailable: {e}");
        NOT_CONFIGURED.to_string()
    })?;
    let result = updater.check().await.map_err(|e| {
        log::warn!("update check failed: {e}");
        "Couldn't check for updates. Try again later.".to_string()
    })?;
    let info = result.as_ref().map(|u| UpdateInfo {
        version: u.version.clone(),
        notes: u.body.clone().unwrap_or_default(),
    });
    if let Some(state) = app.try_state::<UpdateState>() {
        *state.found.lock().unwrap() = info.clone().zip(result);
    }
    tray::refresh_tooltip(app);
    let _ = app.emit("update-available", info.as_ref().map(|i| i.version.clone()));
    Ok(info)
}

/// Records the check time (kept even when the check failed, so a broken network does not
/// retry on every start).
fn stamp_check(app: &AppHandle) {
    let s = app.state::<SettingsState>();
    let mut g = s.0.write().unwrap();
    g.last_update_check = Some(crate::now_ms());
    if let Err(e) = settings::save(&s.1, &g) {
        log::warn!("saving settings failed: {e}");
    }
}

/// Background startup check, at most once per 24 hours.
pub fn spawn_startup_check(app: AppHandle) {
    let due = {
        let s = app.state::<SettingsState>();
        should_check(s.0.read().unwrap().last_update_check, crate::now_ms())
    };
    if !due || !is_configured(&app) {
        return;
    }
    tauri::async_runtime::spawn(async move {
        stamp_check(&app);
        match check(&app).await {
            Ok(Some(info)) => log::info!("update {} is available", info.version),
            Ok(None) => log::info!("no update available"),
            Err(e) => log::info!("startup update check: {e}"),
        }
    });
}

/// Tray "Check for updates": opens Settings > About and runs a check; About shows the
/// stored result (on load, and live through `update-checked`).
pub fn check_from_tray(app: &AppHandle) {
    tray::open_settings_at(app, Some("about"));
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        stamp_check(&app);
        let _ = check(&app).await;
    });
}

/// Downloads and installs the pending update, then restarts.
pub async fn install(app: &AppHandle) -> Result<(), String> {
    let update = {
        let state = app.state::<UpdateState>();
        let found = state.found.lock().unwrap();
        found.as_ref().map(|(_, u)| u.clone())
    };
    let Some(update) = update else {
        return Err("No update is available.".to_string());
    };
    update.download_and_install(|_, _| {}, || {}).await.map_err(|e| {
        log::warn!("installing update failed: {e}");
        "The update could not be installed. Try again later.".to_string()
    })?;
    app.restart()
}

#[cfg(test)]
mod tests {
    use super::{NOT_CONFIGURED, UpdateInfo, UpdateResult, UpdateState, should_check};

    const DAY: i64 = 24 * 3600 * 1000;

    #[test]
    fn should_check_when_never_checked() {
        assert!(should_check(None, 1_000));
    }

    #[test]
    fn should_not_check_within_24h() {
        assert!(!should_check(Some(1_000), 1_000 + DAY - 1));
    }

    #[test]
    fn should_check_after_24h() {
        assert!(should_check(Some(1_000), 1_000 + DAY));
    }

    #[test]
    fn stored_result_starts_idle_and_keeps_the_last_outcome() {
        let state = UpdateState::default();
        assert_eq!(state.last_result(), UpdateResult::Idle);
        state.set_result(UpdateResult::UpToDate);
        assert_eq!(state.last_result(), UpdateResult::UpToDate);
    }

    #[test]
    fn check_outcomes_map_to_results() {
        let info = UpdateInfo { version: "0.2.0".into(), notes: String::new() };
        assert_eq!(UpdateResult::from_check(&Ok(None)), UpdateResult::UpToDate);
        assert_eq!(
            UpdateResult::from_check(&Ok(Some(info))),
            UpdateResult::Available { version: "0.2.0".into() }
        );
        assert_eq!(
            UpdateResult::from_check(&Err(NOT_CONFIGURED.to_string())),
            UpdateResult::NotConfigured { message: NOT_CONFIGURED.into() }
        );
        assert_eq!(
            UpdateResult::from_check(&Err("boom".into())),
            UpdateResult::Error { message: "boom".into() }
        );
    }

    #[test]
    fn result_serializes_with_a_kind_tag() {
        assert_eq!(
            serde_json::to_value(UpdateResult::Available { version: "0.2.0".into() }).unwrap(),
            serde_json::json!({ "kind": "available", "version": "0.2.0" })
        );
        assert_eq!(serde_json::to_value(UpdateResult::UpToDate).unwrap(), serde_json::json!({ "kind": "upToDate" }));
    }
}
