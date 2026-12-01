//! Background worker that fetches link titles and favicons (spec sections 6.6, 6.12).
//!
//! Never logs URLs or titles; only item ids and statuses.

pub mod fetch;
pub mod parse;
pub mod rules;

use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender};
use std::thread::JoinHandle;

use rusqlite::ErrorCode;
use serde_json::json;
use tauri::{AppHandle, Emitter, Manager};
use url::Url;

pub use fetch::{FetchPolicy, fetch_meta};
pub use parse::{PageMeta, parse_page};
pub use rules::{ip_is_public, url_allowed};

use crate::settings::SettingsState;
use crate::store::{LinkMetaRow, Store, StoreError};

const BATCH: u32 = 20;

/// Starts the link worker. Any message (an item id, or 0 from [`kick`]) makes it re-scan
/// the pending links; it only fetches once the welcome window is acknowledged and the
/// setting is on. Failures from earlier app runs are retried once.
pub fn spawn_worker(store: Arc<Store>, rx: Receiver<i64>, app: AppHandle) -> JoinHandle<()> {
    std::thread::spawn(move || {
        let started_ms = crate::now_ms();
        let policy = FetchPolicy::default();
        let enabled = || {
            let s = app.state::<SettingsState>();
            let s = s.0.read().unwrap();
            s.welcome_done && s.fetch_link_meta
        };
        while rx.recv().is_ok() {
            while rx.try_recv().is_ok() {}
            drain(&store, started_ms, &enabled, &|u| fetch_meta(u, &policy), &mut |id| {
                let _ = app.emit("history-changed", json!({ "id": id, "isNew": false }));
            });
        }
    })
}

/// Asks the worker to re-scan pending links (e.g. at startup or after the welcome window).
pub fn kick(link_tx: &Sender<i64>) {
    let _ = link_tx.send(0);
}

/// Processes pending links, then failures older than `retry_before_ms`, until none are left,
/// the feature is disabled, or the store stops making progress.
fn drain(
    store: &Store,
    retry_before_ms: i64,
    enabled: &dyn Fn() -> bool,
    fetch: &dyn Fn(&Url) -> LinkMetaRow,
    on_update: &mut dyn FnMut(i64),
) {
    loop {
        if !enabled() {
            return;
        }
        let scan = store.pending_links(BATCH).and_then(|b| {
            if b.is_empty() {
                store.failed_links_before(retry_before_ms, BATCH).map(|r| (r, true))
            } else {
                Ok((b, false))
            }
        });
        let (batch, retry) = match scan {
            Ok(x) => x,
            Err(e) => {
                log::warn!("link scan failed: {e}");
                return;
            }
        };
        if batch.is_empty() {
            return;
        }
        let mut progressed = false;
        for (id, text) in batch {
            if !enabled() {
                return;
            }
            let mut row = match Url::parse(text.trim()) {
                Ok(url) => fetch(&url),
                Err(_) => LinkMetaRow { title: None, favicon_png: None, status: "skipped".into() },
            };
            if retry && row.status == "failed" {
                row.status = "failed-final".into();
            }
            let status = row.status.clone();
            match store.set_link_meta(id, row, crate::now_ms()) {
                Ok(()) => {
                    log::info!("link meta id={id} status={status}");
                    progressed = true;
                    on_update(id);
                }
                Err(e) if is_constraint(&e) => {
                    // The item was deleted while its page was being fetched.
                    log::debug!("link meta dropped id={id}: item gone");
                    progressed = true;
                }
                Err(e) => log::warn!("storing link meta failed id={id}: {e}"),
            }
        }
        if !progressed {
            return;
        }
    }
}

fn is_constraint(e: &StoreError) -> bool {
    matches!(e, StoreError::Sql(rusqlite::Error::SqliteFailure(f, _)) if f.code == ErrorCode::ConstraintViolation)
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use super::*;
    use crate::model::{ItemKind, Payload};
    use crate::store::NewItem;

    fn link(s: &Store, url: &str, at: i64) -> i64 {
        let item = NewItem { kind: ItemKind::Link, payload: Payload::Text(url.into()), color: None, source_app: None };
        s.insert_or_bump(item, at).unwrap().id
    }

    fn row(status: &str) -> LinkMetaRow {
        LinkMetaRow { title: None, favicon_png: None, status: status.into() }
    }

    fn open() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("hikae.db"), &[7; 32]).unwrap();
        (dir, store)
    }

    #[test]
    fn retries_earlier_failures_once() {
        let (_dir, s) = open();
        let fresh = link(&s, "https://example.com/new", 2);
        let old = link(&s, "https://example.com/old", 1);
        s.set_link_meta(old, row("failed"), 4).unwrap();

        let calls = Cell::new(0);
        let updated = RefCell::new(Vec::new());
        let fail = |_: &Url| {
            calls.set(calls.get() + 1);
            row("failed")
        };
        // This run started at t=100: the fresh link is fetched, the old failure retried.
        drain(&s, 100, &|| true, &fail, &mut |id| updated.borrow_mut().push(id));
        assert_eq!(calls.get(), 2);
        assert_eq!(*updated.borrow(), vec![fresh, old]);
        // Nothing more in this run.
        drain(&s, 100, &|| true, &fail, &mut |_| {});
        assert_eq!(calls.get(), 2);
        // Next run: only the failure from the previous run is retried; `old` is final.
        drain(&s, i64::MAX, &|| true, &fail, &mut |_| {});
        assert_eq!(calls.get(), 3);
        drain(&s, i64::MAX, &|| true, &fail, &mut |_| {});
        assert_eq!(calls.get(), 3);
    }

    #[test]
    fn does_nothing_while_disabled() {
        let (_dir, s) = open();
        link(&s, "https://example.com/", 1);
        drain(&s, 0, &|| false, &|_| panic!("fetched while disabled"), &mut |_| {});
        assert_eq!(s.pending_links(10).unwrap().len(), 1);
    }

    #[test]
    fn item_deleted_during_fetch_is_a_no_op() {
        let (_dir, s) = open();
        let id = link(&s, "https://example.com/", 1);
        let mut updates = 0;
        drain(
            &s,
            0,
            &|| true,
            &|_| {
                s.delete_item(id).unwrap();
                row("ok")
            },
            &mut |_| updates += 1,
        );
        assert_eq!(updates, 0);
        assert!(s.pending_links(10).unwrap().is_empty());
    }
}
