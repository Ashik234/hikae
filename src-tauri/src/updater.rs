//! Auto-update against GitHub Releases (spec section 8). A background thread checks at
//! startup and every 6 hours, and installs a found update silently (the NSIS installer runs
//! with `/S`, see `plugins.updater.windows.installMode` in `tauri.conf.json`, and relaunches
//! the app). Also the `check_update` / `install_update` commands and the tray's check.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::settings::SettingsState;
use crate::tray;

/// Placeholder in `tauri.conf.json` until the owner generates the signing key (see
/// docs/RELEASING.md). Updates are reported as "not configured" while it is present.
pub const PUBKEY_PLACEHOLDER: &str = "REPLACE_WITH_OWNER_PUBKEY";
pub const NOT_CONFIGURED: &str = "Updates are not configured in this build.";

const MINUTE_MS: i64 = 60 * 1000;
const HOUR_MS: i64 = 60 * MINUTE_MS;
const CHECK_INTERVAL_MS: i64 = 6 * HOUR_MS;
/// The scheduler never sleeps longer than this in one go: Windows wait timeouts may not
/// count time the PC spends asleep, so it re-reads the wall clock hourly.
const MAX_WAKE_MS: i64 = HOUR_MS;
/// Nor shorter than this (spec section 9: no timer more often than once a minute).
const MIN_WAKE_MS: i64 = MINUTE_MS;
/// How long a silent install waits while the popup is open before trying again.
const DEFER_MS: i64 = 10 * MINUTE_MS;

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
    /// Downloading and installing; the app exits and the installer relaunches it.
    Installing { version: String },
    /// An install failed; the update is still pending, so About offers "Install and restart" again.
    InstallFailed { version: String, message: String },
    NotConfigured { message: String },
    Error { message: String },
}

const INSTALL_FAILED: &str = "The update could not be installed. Try again later.";
const INSTALL_BUSY: &str = "The update is already being downloaded. Try again in a minute.";

/// What About shows after a failed install (no detail from the error, which may name paths).
fn install_failed_result(version: &str) -> UpdateResult {
    UpdateResult::InstallFailed { version: version.to_string(), message: INSTALL_FAILED.to_string() }
}

/// What a failed automatic download or install publishes, so About shows it.
fn background_failure_result(version: &str) -> UpdateResult {
    install_failed_result(version)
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
    /// Set while an update downloads or installs, so the scheduler and a manual install never
    /// overlap. Held through [`InstallGuard`].
    installing: AtomicBool,
    /// When the scheduler's silent install last failed (ms since the epoch); the scheduler's
    /// in-between retries wait for the next check cycle after it. Cleared by a new version.
    install_failed_at: Mutex<Option<i64>>,
}

impl UpdateState {
    pub fn record_install_failure(&self, now_ms: i64) {
        *self.install_failed_at.lock().unwrap() = Some(now_ms);
    }

    pub fn install_failure(&self) -> Option<i64> {
        *self.install_failed_at.lock().unwrap()
    }

    /// Forgets the install failure when a different version than before was found. After a failed
    /// check (`found` None) the stored update is gone, so finding the same version again counts as
    /// different and clears the stamp too; harmless, because due checks install anyway.
    pub fn note_found(&self, previous: Option<&str>, found: Option<&str>) {
        if found.is_some() && found != previous {
            *self.install_failed_at.lock().unwrap() = None;
        }
    }

    pub fn set_result(&self, r: UpdateResult) {
        *self.result.lock().unwrap() = r;
    }

    pub fn last_result(&self) -> UpdateResult {
        self.result.lock().unwrap().clone()
    }

    /// Claims the install slot; `None` while another download or install holds it. The slot
    /// is released when the guard drops, also on an early return or a panic.
    pub fn begin_install(&self) -> Option<InstallGuard<'_>> {
        (!self.installing.swap(true, Ordering::SeqCst)).then_some(InstallGuard(&self.installing))
    }

    pub fn is_installing(&self) -> bool {
        self.installing.load(Ordering::SeqCst)
    }
}

/// Holds [`UpdateState`]'s install slot until dropped.
pub struct InstallGuard<'a>(&'a AtomicBool);

impl Drop for InstallGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// True when no install failed yet, or the failure is at least one check interval old (or
/// stamped in the future). Only the scheduler's in-between retries ask; explicit installs and
/// due checks do not.
pub fn retry_install_allowed(failed_at_ms: Option<i64>, now_ms: i64) -> bool {
    should_check(failed_at_ms, now_ms)
}

/// What the scheduler does with a found update.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Action {
    /// No signing public key in this build: never check or install.
    NotConfigured,
    /// No update found.
    Nothing,
    /// An update is ready but a Hikae window is open: try again in 10 minutes.
    Defer,
    /// Install the update now (the app exits and the installer relaunches it).
    Install,
}

/// `busy`: a Hikae window is visible (see [`is_busy`]). Asked once more right before the
/// installer starts, after the download.
pub fn next_action(configured: bool, busy: bool, found: bool) -> Action {
    match (configured, found, busy) {
        (false, _, _) => Action::NotConfigured,
        (true, false, _) => Action::Nothing,
        (true, true, true) => Action::Defer,
        (true, true, false) => Action::Install,
    }
}

/// [`next_action`] for the scheduler's own install, which also needs automatic installs
/// still on: turning the setting off drops a waiting install (the update stays pending).
/// Explicit installs (tray item, About, manual check) use [`install`] and ignore the setting.
pub fn scheduled_action(configured: bool, auto: bool, busy: bool, found: bool) -> Action {
    next_action(configured, busy, found && auto)
}

/// What to do with the result of a check, given the "Install updates automatically"
/// setting and whether the user asked for the check.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum AfterCheck {
    /// No update found.
    Nothing,
    /// Only record it: the tray, tooltip and About show it and the user installs it.
    Notify,
    /// Download now, install once no Hikae window is open.
    InstallWhenIdle,
    /// Install right away (the user asked for the check).
    InstallNow,
}

pub fn after_check(auto: bool, manual: bool, found: bool) -> AfterCheck {
    match (found, auto, manual) {
        (false, _, _) => AfterCheck::Nothing,
        (true, false, _) => AfterCheck::Notify,
        (true, true, false) => AfterCheck::InstallWhenIdle,
        (true, true, true) => AfterCheck::InstallNow,
    }
}

/// Busy while any Hikae window (popup, Settings, Welcome) is visible: a relaunch would drop
/// what the user is doing there. [`app_busy`] also counts a running paste queue.
pub fn is_busy(window_visible: impl IntoIterator<Item = bool>) -> bool {
    window_visible.into_iter().any(|v| v)
}

fn app_busy(app: &AppHandle) -> bool {
    crate::queue::status().active
        || is_busy(app.webview_windows().values().map(|w| w.is_visible().unwrap_or(false)))
}

/// A background check is due: automatic checks are on and [`should_check`] says so.
pub fn background_check_due(auto_check: bool, last: Option<i64>, now_ms: i64) -> bool {
    auto_check && should_check(last, now_ms)
}

fn auto_check(app: &AppHandle) -> bool {
    app.state::<SettingsState>().settings.read().unwrap().auto_check_updates
}

/// True when never checked, the last check was at least 6 hours ago, or its stamp lies in
/// the future (the clock was set back).
pub fn should_check(last: Option<i64>, now_ms: i64) -> bool {
    last.is_none_or(|t| t > now_ms || now_ms - t >= CHECK_INTERVAL_MS)
}

/// How long the scheduler sleeps before looking again: until the next check is due, at
/// most an hour and at least a minute.
pub fn wake_after_ms(last: Option<i64>, now_ms: i64) -> i64 {
    let remaining = match last {
        Some(t) if !should_check(last, now_ms) => t + CHECK_INTERVAL_MS - now_ms,
        _ => 0,
    };
    remaining.clamp(MIN_WAKE_MS, MAX_WAKE_MS)
}

pub fn pending_version(app: &AppHandle) -> Option<String> {
    let state = app.try_state::<UpdateState>()?;
    let found = state.found.lock().ok()?;
    found.as_ref().map(|(i, _)| i.version.clone())
}

fn auto_install(app: &AppHandle) -> bool {
    app.state::<SettingsState>().settings.read().unwrap().auto_install_updates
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

/// Stores `r` and tells open windows (`update-checked`).
fn publish(app: &AppHandle, r: UpdateResult) {
    if let Some(state) = app.try_state::<UpdateState>() {
        state.set_result(r.clone());
    }
    let _ = app.emit("update-checked", r);
}

fn installing(app: &AppHandle) -> bool {
    app.try_state::<UpdateState>().is_some_and(|s| s.is_installing())
}

/// Looks for a newer release; remembers the outcome, refreshes the tray tooltip and tells
/// open windows (`update-checked`), except while an install runs, whose status it keeps.
/// A failed check forgets any update found earlier, so nothing stale gets installed.
pub async fn check(app: &AppHandle) -> Result<Option<UpdateInfo>, String> {
    if !installing(app) {
        publish(app, UpdateResult::Checking);
    }
    let outcome = check_inner(app).await;
    if outcome.is_err() {
        set_found(app, None);
    }
    if !installing(app) {
        publish(app, UpdateResult::from_check(&outcome));
    }
    outcome
}

/// Stores the found update, refreshes the tray tooltip and emits `update-available`.
fn set_found(app: &AppHandle, found: Option<(UpdateInfo, Update)>) {
    let version = found.as_ref().map(|(i, _)| i.version.clone());
    if let Some(state) = app.try_state::<UpdateState>() {
        let mut slot = state.found.lock().unwrap();
        let previous = slot.as_ref().map(|(i, _)| i.version.clone());
        state.note_found(previous.as_deref(), version.as_deref());
        *slot = found;
    }
    tray::refresh_tooltip(app);
    let _ = app.emit("update-available", version);
}

async fn check_inner(app: &AppHandle) -> Result<Option<UpdateInfo>, String> {
    if !is_configured(app) {
        log::warn!("update check skipped: no signing public key configured");
        return Err(NOT_CONFIGURED.to_string());
    }
    let handle = app.clone();
    let updater = app
        .updater_builder()
        // On Windows the install starts the installer and calls `std::process::exit`
        // itself, so `RunEvent::Exit` never fires: a running paste queue renders its armed
        // item here instead. Replaces the plugin's own hook, so it runs that cleanup too.
        .on_before_exit(move || {
            crate::queue::end_for_quit();
            handle.cleanup_before_exit();
        })
        .build()
        .map_err(|e| {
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
    set_found(app, info.clone().zip(result));
    Ok(info)
}

/// Records the check time (kept even when the check failed, so a broken network waits for
/// the next cycle instead of retrying on every start).
fn stamp_check(app: &AppHandle) {
    let s = app.state::<SettingsState>();
    let mut g = s.settings.write().unwrap();
    g.last_update_check = Some(crate::now_ms());
    if let Err(e) = s.persist(&g) {
        log::warn!("saving settings failed: {e}");
    }
}

fn last_check(app: &AppHandle) -> Option<i64> {
    app.state::<SettingsState>().settings.read().unwrap().last_update_check
}

fn sleep_ms(ms: i64) {
    std::thread::sleep(Duration::from_millis(ms.max(0) as u64));
}

/// The pending update, if a check found one.
fn pending(app: &AppHandle) -> Option<(String, Update)> {
    let state = app.try_state::<UpdateState>()?;
    let found = state.found.lock().unwrap();
    found.as_ref().map(|(i, u)| (i.version.clone(), u.clone()))
}

/// Silent install: downloads the found update in the background, then installs it once no
/// Hikae window is visible. That is asked right before the installer starts (the install
/// exits the app), so a window opened during the download is never closed under the user;
/// while one is open it waits 10 minutes and asks again. Returns when there is nothing to
/// install, another install holds the slot, the update was superseded or forgotten by a
/// later check, automatic installs were turned off while it waited (the update stays
/// pending), or the download or install failed (retried at the next cycle). A
/// successful install does not return on Windows: the installer relaunches the app.
fn install_when_idle(app: &AppHandle) {
    if !auto_install(app) {
        return;
    }
    let state = app.state::<UpdateState>();
    let Some((version, update)) = pending(app) else {
        return;
    };
    let bytes = {
        let Some(_slot) = state.begin_install() else {
            return;
        };
        match tauri::async_runtime::block_on(update.download(|_, _| {}, || {})) {
            Ok(bytes) => bytes,
            Err(e) => {
                log::warn!("downloading update failed: {e}; retrying at the next cycle");
                state.record_install_failure(crate::now_ms());
                publish(app, background_failure_result(&version));
                return;
            }
        }
    };
    loop {
        let still_pending = pending_version(app).as_deref() == Some(version.as_str());
        match scheduled_action(is_configured(app), auto_install(app), app_busy(app), still_pending) {
            Action::NotConfigured | Action::Nothing => return,
            Action::Defer => {
                log::info!("update downloaded but a Hikae window is open; trying again in 10 minutes");
                sleep_ms(DEFER_MS);
            }
            Action::Install => {
                let Some(_slot) = state.begin_install() else {
                    return;
                };
                publish(app, UpdateResult::Installing { version: version.clone() });
                if let Err(e) = update.install(&bytes) {
                    log::warn!("installing update failed: {e}; retrying at the next cycle");
                    state.record_install_failure(crate::now_ms());
                    publish(app, background_failure_result(&version));
                }
                return;
            }
        }
    }
}

/// Background updates: checks at startup when due (the persisted `last_update_check` gate
/// spans restarts), then every 6 hours, and installs what it finds. No checks while Check for
/// updates automatically is off; the setting is read on every look, so no restart is needed. Sleeps between looks
/// (at most an hour, at least a minute). Does nothing in a build without a signing key.
pub fn spawn_scheduler(app: AppHandle) {
    if !is_configured(&app) {
        return;
    }
    let spawned = std::thread::Builder::new().name("updater".into()).spawn(move || {
        loop {
            if background_check_due(auto_check(&app), last_check(&app), crate::now_ms()) {
                stamp_check(&app);
                match tauri::async_runtime::block_on(check(&app)) {
                    Ok(Some(info)) => {
                        log::info!("update {} is available", info.version);
                        match after_check(auto_install(&app), false, true) {
                            AfterCheck::InstallWhenIdle => install_when_idle(&app),
                            _ => log::info!("automatic installs are off; leaving it for the user"),
                        }
                    }
                    Ok(None) => log::info!("no update available"),
                    Err(_) => log::warn!("update check failed; retrying at the next cycle"),
                }
            } else if auto_install(&app)
                && pending_version(&app).is_some()
                && retry_install_allowed(app.state::<UpdateState>().install_failure(), crate::now_ms())
            {
                // The setting was turned on while an update waited, or a failed install is
                // due a retry (not before the next check cycle).
                install_when_idle(&app);
            }
            sleep_ms(wake_after_ms(last_check(&app), crate::now_ms()));
        }
    });
    if let Err(e) = spawned {
        log::warn!("starting the update scheduler failed: {e}");
    }
}

/// Tray "Check for updates": opens Settings > About, runs a check and, with automatic
/// installs on, installs a found update right away (off: it only shows it). About shows
/// the stored result (on load, and live through `update-checked`).
pub fn check_from_tray(app: &AppHandle) {
    tray::open_settings_at(app, Some("about"));
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        stamp_check(&app);
        if let Ok(Some(_)) = check(&app).await
            && after_check(auto_install(&app), true, true) == AfterCheck::InstallNow
            && install(&app).await.is_err()
        {
            log::warn!("update from the tray failed");
        }
    });
}

/// Tray "Install Hikae X.Y.Z" (automatic installs off): installs the pending update now.
pub fn install_from_tray(app: &AppHandle) {
    tray::open_settings_at(app, Some("about"));
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if install(&app).await.is_err() {
            log::warn!("update from the tray failed");
        }
    });
}

/// Manual install (About, tray): downloads and installs the pending update right away,
/// then relaunches. The user asked for it, so open windows do not hold it back. On Windows
/// the plugin starts the installer and exits the process itself (the installer relaunches
/// the app), so this only returns on failure there.
pub async fn install(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<UpdateState>();
    let Some((version, update)) = pending(app) else {
        return Err("No update is available.".to_string());
    };
    let Some(_slot) = state.begin_install() else {
        return Err(INSTALL_BUSY.to_string());
    };
    publish(app, UpdateResult::Installing { version: version.clone() });
    let installed = update.download_and_install(|_, _| {}, || {}).await;
    if let Err(e) = installed {
        log::warn!("installing update failed: {e}");
        publish(app, install_failed_result(&version));
        return Err(INSTALL_FAILED.to_string());
    }
    app.restart()
}

#[cfg(test)]
mod tests {
    use super::{
        Action, AfterCheck, NOT_CONFIGURED, after_check, scheduled_action, UpdateInfo, UpdateResult, UpdateState, is_busy, next_action, should_check,
        wake_after_ms, retry_install_allowed, install_failed_result, INSTALL_FAILED, background_failure_result,
    };

    #[test]
    fn background_failure_is_published_as_install_failed() {
        assert_eq!(
            background_failure_result("0.2.0"),
            UpdateResult::InstallFailed { version: "0.2.0".into(), message: INSTALL_FAILED.into() }
        );
    }

    const MINUTE: i64 = 60 * 1000;
    const HOUR: i64 = 3600 * 1000;

    #[test]
    fn background_check_due_follows_the_switch() {
        use super::background_check_due;
        assert!(background_check_due(true, None, 1_000));
        assert!(!background_check_due(false, None, 1_000));
        assert!(!background_check_due(false, Some(1_000), 1_000 + 7 * HOUR));
        // Turned back on: a check that came due while it was off runs at once.
        assert!(background_check_due(true, Some(1_000), 1_000 + 7 * HOUR));
        assert!(!background_check_due(true, Some(1_000), 1_000 + HOUR));
    }

    #[test]
    fn retry_after_failed_install_waits_for_next_check() {
        let t = 5_000;
        assert!(retry_install_allowed(None, t));
        assert!(!retry_install_allowed(Some(t), t + HOUR));
        assert!(retry_install_allowed(Some(t), t + 6 * HOUR));
    }

    #[test]
    fn new_version_clears_install_failure() {
        let s = UpdateState::default();
        s.record_install_failure(7);
        s.note_found(Some("0.1.3"), Some("0.1.3"));
        assert_eq!(s.install_failure(), Some(7));
        s.note_found(Some("0.1.3"), Some("0.1.4"));
        assert_eq!(s.install_failure(), None);
    }

    #[test]
    fn should_check_when_never_checked() {
        assert!(should_check(None, 1_000));
    }

    #[test]
    fn should_not_check_within_6h() {
        assert!(!should_check(Some(1_000), 1_000 + 6 * HOUR - 1));
    }

    #[test]
    fn should_check_after_6h() {
        assert!(should_check(Some(1_000), 1_000 + 6 * HOUR));
    }

    #[test]
    fn should_check_when_the_clock_went_back() {
        // A stamp in the future (clock set back since) must not block checks for days.
        assert!(should_check(Some(10 * HOUR), HOUR));
    }

    #[test]
    fn next_action_covers_every_case() {
        // (configured, busy, found) -> action
        let table = [
            (false, false, false, Action::NotConfigured),
            (false, true, true, Action::NotConfigured),
            (true, false, false, Action::Nothing),
            (true, true, false, Action::Nothing),
            (true, true, true, Action::Defer),
            (true, false, true, Action::Install),
        ];
        for (configured, busy, found, want) in table {
            assert_eq!(next_action(configured, busy, found), want, "{configured} {busy} {found}");
        }
    }

    #[test]
    fn after_check_table() {
        // (auto, manual, found) -> result
        let table = [
            (true, false, false, AfterCheck::Nothing),
            (false, true, false, AfterCheck::Nothing),
            (false, false, true, AfterCheck::Notify),
            (false, true, true, AfterCheck::Notify),
            (true, false, true, AfterCheck::InstallWhenIdle),
            (true, true, true, AfterCheck::InstallNow),
        ];
        for (auto, manual, found, want) in table {
            assert_eq!(after_check(auto, manual, found), want, "{auto} {manual} {found}");
        }
    }

    #[test]
    fn scheduled_install_aborts_when_auto_turns_off() {
        // A downloaded update waiting for the windows to close is dropped (kept pending) once
        // automatic installs are off, whether or not a window is open.
        assert_eq!(scheduled_action(true, true, true, true), Action::Defer);
        assert_eq!(scheduled_action(true, true, false, true), Action::Install);
        assert_eq!(scheduled_action(true, false, true, true), Action::Nothing);
        assert_eq!(scheduled_action(true, false, false, true), Action::Nothing);
        // Explicit installs (tray item, About, manual check) call `install`, not this decision,
        // so the setting never blocks them; `next_action` itself ignores the setting.
        assert_eq!(super::next_action(true, false, true), Action::Install);
    }

    #[test]
    fn auto_off_never_installs() {
        // Covers the manual entry points too (tray, About): they decide through after_check.
        assert_eq!(after_check(false, false, true), AfterCheck::Notify);
        assert_eq!(after_check(false, true, true), AfterCheck::Notify);
    }

    #[test]
    fn busy_while_any_hikae_window_is_visible() {
        // Popup, Settings and Welcome all count: a relaunch would drop their state.
        assert!(!is_busy([]));
        assert!(!is_busy([false, false, false]));
        assert!(is_busy([false, true, false]));
        assert!(is_busy([true]));
    }

    #[test]
    fn one_install_at_a_time_and_the_flag_clears_on_drop() {
        let state = UpdateState::default();
        let guard = state.begin_install().expect("first install starts");
        assert!(state.is_installing());
        assert!(state.begin_install().is_none(), "a second install must not start");
        drop(guard);
        assert!(!state.is_installing());
        assert!(state.begin_install().is_some());
    }

    #[test]
    fn scheduler_sleeps_until_due_but_at_most_an_hour_and_at_least_a_minute() {
        // Just checked: 6 h to go, capped at an hour.
        assert_eq!(wake_after_ms(Some(0), 0), HOUR);
        // 30 minutes to go.
        assert_eq!(wake_after_ms(Some(0), 6 * HOUR - 30 * MINUTE), 30 * MINUTE);
        // Due now (or never checked): never spin, wait a minute.
        assert_eq!(wake_after_ms(Some(0), 6 * HOUR - 1), MINUTE);
        assert_eq!(wake_after_ms(Some(0), 7 * HOUR), MINUTE);
        assert_eq!(wake_after_ms(None, 0), MINUTE);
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
    fn failed_install_is_published_with_its_message() {
        assert_eq!(
            install_failed_result("0.2.0"),
            UpdateResult::InstallFailed { version: "0.2.0".into(), message: INSTALL_FAILED.into() }
        );
        assert_eq!(
            serde_json::to_value(install_failed_result("0.2.0")).unwrap(),
            serde_json::json!({ "kind": "installFailed", "version": "0.2.0", "message": INSTALL_FAILED })
        );
    }

    #[test]
    fn result_serializes_with_a_kind_tag() {
        assert_eq!(
            serde_json::to_value(UpdateResult::Available { version: "0.2.0".into() }).unwrap(),
            serde_json::json!({ "kind": "available", "version": "0.2.0" })
        );
        assert_eq!(serde_json::to_value(UpdateResult::UpToDate).unwrap(), serde_json::json!({ "kind": "upToDate" }));
        assert_eq!(
            serde_json::to_value(UpdateResult::Installing { version: "0.2.0".into() }).unwrap(),
            serde_json::json!({ "kind": "installing", "version": "0.2.0" })
        );
    }
}
