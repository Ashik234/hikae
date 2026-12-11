//! The one-time cleanup of duplicates in history from before the whitespace-insensitive
//! text key (T4). Runs once in the background at startup; a DB flag records that it is done.

use std::sync::Arc;

use serde_json::json;
use tauri::{AppHandle, Emitter, Manager};

use crate::store::{Store, StoreError};

/// The `app_state` key written once the pass has finished.
const FLAG: &str = "dedupe_v1";
/// Groups merged, or hashes rewritten, per transaction.
const BATCH: usize = 500;

/// Starts the cleanup on its own thread unless it has already run. Call after the secrets
/// upgrade pass, so a secret it marks is merged with its mark. A pass cut short (quit, error)
/// leaves the flag unset and runs again from the start next time; every step is idempotent.
pub fn startup_pass(app: &AppHandle, store: &Store) {
    match store.app_state_get(FLAG) {
        Ok(Some(v)) if v == "done" => return,
        Ok(_) => {}
        Err(e) => {
            log::warn!("reading the duplicate cleanup flag failed ({}); trying next start", error_kind(&e));
            return;
        }
    }
    let handle = app.clone();
    let spawned = std::thread::Builder::new().name("dedupe-pass".into()).spawn(move || {
        let store = Arc::clone(&*handle.state::<Arc<Store>>());
        // Expired secrets go first, so none is merged into a copy that never expires.
        match store.dedupe_pass(BATCH, crate::secrets::now_ms()) {
            Ok(report) => {
                log::info!(
                    "duplicate cleanup: expired {}, merged {}, rehashed {}",
                    report.expired,
                    report.merged,
                    report.rehashed
                );
                if let Err(e) = store.app_state_set(FLAG, "done") {
                    log::warn!("recording the duplicate cleanup failed ({})", error_kind(&e));
                }
                if report.merged > 0 || report.expired > 0 {
                    // A merge can clear or move a secret's expiry; the sweep deleted some.
                    crate::secrets::arm(&handle);
                    let _ = handle.emit("history-changed", json!({ "id": 0, "isNew": false }));
                }
            }
            Err(e) => log::warn!("duplicate cleanup failed ({}); trying next start", error_kind(&e)),
        }
    });
    if let Err(e) = spawned {
        log::warn!("starting the duplicate cleanup failed: {e}");
    }
}

/// The kind of a store error, never its message (which could quote stored text).
pub(crate) fn error_kind(e: &StoreError) -> String {
    match e {
        StoreError::Sql(rusqlite::Error::SqliteFailure(f, _)) => format!("sqlite {:?}", f.code),
        StoreError::Sql(_) => "sql".into(),
        StoreError::Io(io) => format!("io {:?}", io.kind()),
        StoreError::BadKey => "bad key".into(),
        StoreError::Invalid(_) => "invalid".into(),
        StoreError::NewerSchema { .. } => "newer schema".into(),
    }
}
