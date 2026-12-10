//! Deletes secrets when they expire. One dedicated thread, armed for the next
//! `expires_at`: with nothing pending it parks with no timeout (not a timer), with a
//! pending expiry it parks until then, at most a minute at a time (a park does not count
//! time the PC spends asleep, so a long one could overshoot by hours).

use std::sync::Arc;
use std::thread::Thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::json;
use tauri::{AppHandle, Emitter, Manager};

use crate::settings::SettingsState;
use crate::store::Store;

/// Never wake sooner than this, so a due or just-past expiry cannot spin the thread.
const MIN_WAIT_MS: u64 = 1000;
/// While a secret is pending, wake at least this often to re-read the wall clock.
const MAX_WAIT_MS: u64 = 60_000;
/// After a store error, retry no sooner than once a minute.
const ERROR_WAIT: Duration = Duration::from_secs(60);

/// Handle to the expiry thread; `arm` wakes it to recompute its wait.
pub struct SecretTimer(Thread);

pub(crate) fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// How long to wait for the next expiry: `None` when nothing is pending, otherwise the
/// time left, clamped to between one second and one minute.
pub fn wait_ms(next: Option<i64>, now: i64) -> Option<u64> {
    next.map(|t| u64::try_from(t.saturating_sub(now)).unwrap_or(0).clamp(MIN_WAIT_MS, MAX_WAIT_MS))
}

/// Starts the expiry thread (its first pass is the startup sweep) and registers it.
pub fn start(app: &AppHandle) {
    let handle = app.clone();
    let thread = std::thread::spawn(move || run(handle));
    app.manage(SecretTimer(thread.thread().clone()));
}

/// Makes the timer recompute: call after anything that may change the next expiry.
pub fn arm(app: &AppHandle) {
    if let Some(t) = app.try_state::<SecretTimer>() {
        t.0.unpark();
    }
}

fn run(app: AppHandle) {
    let store = Arc::clone(&*app.state::<Arc<Store>>());
    loop {
        let wait = match store.delete_expired_secrets(now_ms()) {
            Ok(ids) => {
                if !ids.is_empty() {
                    log::info!("deleted {} expired secret(s)", ids.len());
                    let _ = app.emit("history-changed", json!({ "id": 0, "isNew": false }));
                }
                match store.next_secret_expiry() {
                    Ok(next) => wait_ms(next, now_ms()).map(Duration::from_millis),
                    Err(e) => {
                        log::warn!("reading the next secret expiry failed: {e}");
                        Some(ERROR_WAIT)
                    }
                }
            }
            Err(e) => {
                log::warn!("deleting expired secrets failed: {e}");
                Some(ERROR_WAIT)
            }
        };
        match wait {
            Some(d) => std::thread::park_timeout(d),
            None => std::thread::park(),
        }
    }
}

/// One-time pass at start-up: marks secrets copied before v0.1.4. Runs only while
/// `hide_secrets` is on and has not run yet; skipped otherwise (it runs on a later start).
pub fn upgrade_pass(app: &AppHandle, store: &Store) {
    let state = app.state::<SettingsState>();
    {
        let s = state.settings.read().unwrap();
        if !s.hide_secrets || s.secrets_marked {
            return;
        }
    }
    match store.mark_existing_secrets() {
        Ok(n) => {
            log::info!("marked {n} existing secret(s)");
            let mut g = state.settings.write().unwrap();
            g.secrets_marked = true;
            if let Err(e) = state.persist(&g) {
                log::warn!("saving settings failed: {e}");
            }
        }
        Err(e) => log::warn!("marking existing secrets failed: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wait_ms_none_when_nothing_pending() {
        assert_eq!(wait_ms(None, 1_000_000), None);
    }

    #[test]
    fn wait_ms_is_time_left() {
        let t = 1_000_000;
        assert_eq!(wait_ms(Some(t + 5000), t), Some(5000));
    }

    #[test]
    fn wait_ms_caps_at_one_minute_while_pending() {
        let t = 1_000_000;
        assert_eq!(wait_ms(Some(t + 60_000), t), Some(60_000));
        assert_eq!(wait_ms(Some(t + 10 * 60_000), t), Some(60_000));
        assert_eq!(wait_ms(Some(i64::MAX), t), Some(60_000));
    }

    #[test]
    fn wait_ms_clamps_to_one_second() {
        let t = 1_000_000;
        assert_eq!(wait_ms(Some(t - 5), t), Some(1000));
        assert_eq!(wait_ms(Some(t + 10), t), Some(1000));
    }
}
