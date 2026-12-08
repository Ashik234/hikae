//! Background worker that fetches link titles and favicons (spec sections 6.6, 6.12).
//!
//! Never logs URLs or titles; only item ids and statuses.

pub mod fetch;
pub mod parse;
pub mod rules;

use std::collections::HashSet;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender};
use std::thread::JoinHandle;

use serde_json::json;
use tauri::{AppHandle, Emitter, Manager};
use url::Url;

pub use fetch::{FetchPolicy, fetch_meta};
pub use parse::{PageMeta, parse_page};
pub use rules::{ip_is_public, url_allowed};

use crate::settings::{Settings, SettingsState};
use crate::store::{LinkMetaRow, Store};

const BATCH: u32 = 20;

/// What the worker does with pending links under the current settings.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Mode {
    /// Welcome window not acknowledged yet: leave links queued (spec section 6.12).
    Wait,
    /// Fetching is off: mark pending links `skipped` so they are never fetched later.
    Skip,
    Fetch,
}

fn mode_of(s: &Settings) -> Mode {
    match (s.welcome_done, s.fetch_link_meta) {
        (false, _) => Mode::Wait,
        (true, false) => Mode::Skip,
        (true, true) => Mode::Fetch,
    }
}

/// Starts the link worker. Any message (an item id, or 0 from [`kick`]) makes it re-scan
/// the pending links. Before the welcome window is acknowledged it waits; afterwards it
/// fetches, or marks links `skipped` while fetching is off. Failures from earlier app runs
/// are retried once.
pub fn spawn_worker(store: Arc<Store>, rx: Receiver<i64>, app: AppHandle) -> JoinHandle<()> {
    std::thread::spawn(move || {
        let started_ms = crate::now_ms();
        let policy = FetchPolicy::default();
        let mode = || mode_of(&app.state::<SettingsState>().settings.read().unwrap());
        // Items whose result could not be stored: not fetched again in this session.
        let mut attempted = HashSet::new();
        while rx.recv().is_ok() {
            while rx.try_recv().is_ok() {}
            drain(&store, started_ms, &mut attempted, &mode, &|u| fetch_meta(u, &policy), &mut |id| {
                let _ = app.emit("history-changed", json!({ "id": id, "isNew": false }));
            });
        }
    })
}

/// Asks the worker to re-scan pending links (e.g. at startup or after the welcome window).
pub fn kick(link_tx: &Sender<i64>) {
    let _ = link_tx.send(0);
}

fn not_attempted(rows: Vec<(i64, String)>, attempted: &HashSet<i64>) -> Vec<(i64, String)> {
    rows.into_iter().filter(|(id, _)| !attempted.contains(id)).collect()
}

/// Processes pending links, then (when fetching) failures older than `retry_before_ms`,
/// until none are left or the worker has to wait. Every item handled either leaves the
/// queue (stored or deleted) or joins `attempted`, so this always terminates.
fn drain(
    store: &Store,
    retry_before_ms: i64,
    attempted: &mut HashSet<i64>,
    mode: &dyn Fn() -> Mode,
    fetch: &dyn Fn(&Url) -> LinkMetaRow,
    on_update: &mut dyn FnMut(i64),
) {
    loop {
        let m = mode();
        if m == Mode::Wait {
            return;
        }
        let limit = BATCH.saturating_add(u32::try_from(attempted.len()).unwrap_or(u32::MAX));
        let scan = store.pending_links(limit).and_then(|b| {
            let b = not_attempted(b, attempted);
            if b.is_empty() && m == Mode::Fetch {
                store.failed_links_before(retry_before_ms, limit).map(|r| (not_attempted(r, attempted), true))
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
        for (id, text) in batch {
            if mode() != m {
                break; // settings changed: re-scan under the new mode
            }
            let mut row = match (m, Url::parse(text.trim())) {
                (Mode::Fetch, Ok(url)) => fetch(&url),
                _ => LinkMetaRow { title: None, favicon_png: None, status: "skipped".into() },
            };
            if retry && row.status == "failed" {
                row.status = "failed-final".into();
            }
            let status = row.status.clone();
            match store.set_link_meta(id, row, crate::now_ms()) {
                Ok(()) => {
                    log::info!("link meta id={id} status={status}");
                    on_update(id);
                }
                Err(e) if e.is_constraint() => {
                    // The item was deleted while its page was being fetched.
                    log::debug!("link meta dropped id={id}: item gone");
                }
                Err(e) => {
                    log::warn!("storing link meta failed id={id}: {e}");
                    attempted.insert(id);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use super::*;
    use crate::model::{ItemKind, Payload};
    use crate::store::NewItem;

    fn link(s: &Store, url: &str, at: i64) -> i64 {
        let item = NewItem { kind: ItemKind::Link, payload: Payload::Text(url.into()), color: None, source_app: None, secret: None };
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

    fn status(s: &Store, id: i64) -> Option<String> {
        let conn = s.conn.lock().unwrap();
        conn.query_row("SELECT status FROM link_meta WHERE item_id = ?1", [id], |r| r.get(0)).ok()
    }

    fn settings(welcome_done: bool, fetch_link_meta: bool) -> Settings {
        Settings { welcome_done, fetch_link_meta, ..Settings::default() }
    }

    #[test]
    fn mode_follows_welcome_and_setting() {
        assert_eq!(mode_of(&settings(false, true)), Mode::Wait);
        assert_eq!(mode_of(&settings(false, false)), Mode::Wait);
        assert_eq!(mode_of(&settings(true, false)), Mode::Skip);
        assert_eq!(mode_of(&settings(true, true)), Mode::Fetch);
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
        let fetching = || Mode::Fetch;
        let mut attempted = HashSet::new();
        // This run started at t=100: the fresh link is fetched, the old failure retried.
        drain(&s, 100, &mut attempted, &fetching, &fail, &mut |id| updated.borrow_mut().push(id));
        assert_eq!(calls.get(), 2);
        assert_eq!(*updated.borrow(), vec![fresh, old]);
        assert_eq!(status(&s, old).as_deref(), Some("failed-final"));
        // Nothing more in this run.
        drain(&s, 100, &mut attempted, &fetching, &fail, &mut |_| {});
        assert_eq!(calls.get(), 2);
        // Next run: only the failure from the previous run is retried; `old` is final.
        drain(&s, i64::MAX, &mut HashSet::new(), &fetching, &fail, &mut |_| {});
        assert_eq!(calls.get(), 3);
        drain(&s, i64::MAX, &mut HashSet::new(), &fetching, &fail, &mut |_| {});
        assert_eq!(calls.get(), 3);
    }

    #[test]
    fn waits_until_welcome_is_acknowledged() {
        let (_dir, s) = open();
        link(&s, "https://example.com/", 1);
        drain(&s, 0, &mut HashSet::new(), &|| Mode::Wait, &|_| panic!("fetched before welcome"), &mut |_| {});
        assert_eq!(s.pending_links(10).unwrap().len(), 1);
    }

    #[test]
    fn fetch_off_marks_pending_links_skipped_for_good() {
        let (_dir, s) = open();
        let id = link(&s, "https://example.com/", 1);
        let mut updates = 0;
        drain(&s, 0, &mut HashSet::new(), &|| Mode::Skip, &|_| panic!("fetched while off"), &mut |_| updates += 1);
        assert_eq!(updates, 1);
        assert_eq!(status(&s, id).as_deref(), Some("skipped"));
        // Turning fetching back on later does not fetch it.
        drain(&s, i64::MAX, &mut HashSet::new(), &|| Mode::Fetch, &|_| panic!("fetched a skipped link"), &mut |_| {});
        assert_eq!(status(&s, id).as_deref(), Some("skipped"));
    }

    #[test]
    fn unstorable_result_is_not_refetched_this_session() {
        let (_dir, s) = open();
        let id = link(&s, "https://example.com/", 1);
        // Make set_link_meta fail with a non-constraint error.
        s.conn.lock().unwrap().execute_batch("DROP TABLE items_fts").unwrap();
        let calls = Cell::new(0);
        let fetch = |_: &Url| {
            calls.set(calls.get() + 1);
            row("ok")
        };
        let mut attempted = HashSet::new();
        drain(&s, 0, &mut attempted, &|| Mode::Fetch, &fetch, &mut |_| {});
        drain(&s, 0, &mut attempted, &|| Mode::Fetch, &fetch, &mut |_| {});
        assert_eq!(calls.get(), 1);
        assert!(attempted.contains(&id));
        assert_eq!(status(&s, id), None);
    }

    #[test]
    fn item_deleted_during_fetch_is_a_no_op() {
        let (_dir, s) = open();
        let id = link(&s, "https://example.com/", 1);
        let mut updates = 0;
        let mut attempted = HashSet::new();
        let fetch = |_: &Url| {
            s.delete_item(id).unwrap();
            row("ok")
        };
        drain(&s, 0, &mut attempted, &|| Mode::Fetch, &fetch, &mut |_| updates += 1);
        assert_eq!(updates, 0);
        assert!(attempted.is_empty());
        assert!(s.pending_links(10).unwrap().is_empty());
    }
}
