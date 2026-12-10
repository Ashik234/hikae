mod boards;
mod dedupe;
mod items;
mod migrations;
mod search;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use rusqlite::{Connection, ErrorCode};

use crate::crypto::{self, CryptoError};
pub use boards::*;
pub use dedupe::*;
pub use items::*;
pub use search::*;
pub use migrations::LATEST_VERSION;

pub struct Store {
    pub(crate) conn: Mutex<Connection>,
}

#[derive(thiserror::Error, Debug)]
pub enum StoreError {
    #[error("wrong key or not a database")]
    BadKey,
    #[error(transparent)]
    Sql(#[from] rusqlite::Error),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Invalid(String),
    #[error("database schema v{found} is newer than the supported v{supported}")]
    NewerSchema { found: i64, supported: i64 },
}

impl StoreError {
    /// True for constraint violations, e.g. writing worker results for an item deleted meanwhile.
    pub fn is_constraint(&self) -> bool {
        matches!(self, StoreError::Sql(rusqlite::Error::SqliteFailure(f, _)) if f.code == ErrorCode::ConstraintViolation)
    }
}

const DB_FILE: &str = "hikae.db";
const KEY_FILE: &str = "db.key";

fn is_not_a_db(e: &rusqlite::Error) -> bool {
    match e {
        rusqlite::Error::SqliteFailure(f, msg) => {
            f.code == ErrorCode::NotADatabase
                || msg.as_deref().is_some_and(|m| m.contains("file is not a database"))
        }
        _ => false,
    }
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut s: OsString = path.as_os_str().to_owned();
    s.push(suffix);
    PathBuf::from(s)
}

impl Store {
    pub fn open(path: &Path, key: &[u8; 32]) -> Result<Store, StoreError> {
        let conn = Connection::open(path)?;
        // Before the first query, so a briefly locked database waits instead of failing.
        conn.execute_batch("PRAGMA busy_timeout = 2000;")?;
        conn.execute_batch(&format!("PRAGMA key = \"x'{}'\";", crypto::key_hex(key)))?;
        conn.query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get::<_, i64>(0))
            .map_err(|e| if is_not_a_db(&e) { StoreError::BadKey } else { e.into() })?;
        // Before any write (WAL switch, migration, backup): never touch a newer database.
        let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version > LATEST_VERSION {
            return Err(StoreError::NewerSchema { found: version, supported: LATEST_VERSION });
        }
        conn.query_row("PRAGMA journal_mode = WAL", [], |r| r.get::<_, String>(0))?;
        conn.execute_batch(
            "PRAGMA foreign_keys = ON; PRAGMA temp_store = MEMORY; PRAGMA cache_size = -8192; \
             PRAGMA secure_delete = ON;",
        )?;

        if version < LATEST_VERSION {
            if version > 0 {
                conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
                std::fs::copy(path, with_suffix(path, &format!(".bak-v{version}")))?;
            }
            migrations::migrate(&conn, version)?;
        }
        Ok(Store { conn: Mutex::new(conn) })
    }

    pub fn schema_version(&self) -> Result<i64, StoreError> {
        let conn = self.conn.lock().unwrap();
        Ok(conn.query_row("PRAGMA user_version", [], |r| r.get(0))?)
    }
}

fn set_aside(path: &Path, now_ms: i64) -> std::io::Result<()> {
    if path.exists() {
        std::fs::rename(path, with_suffix(path, &format!(".unreadable-{now_ms}")))?;
    }
    Ok(())
}

/// Opens the store in `dir`; if the key cannot be recovered, keeps the old files
/// renamed and starts a fresh database and key. Returns whether that happened.
/// Only a wrong key or a corrupt file sets files aside; a newer-schema database
/// (`NewerSchema`) and every other error propagate with the files untouched.
pub fn open_or_recover(dir: &Path, now_ms: i64) -> Result<(Store, bool), StoreError> {
    let db_path = dir.join(DB_FILE);
    let attempt = match crypto::load_or_create_key(dir) {
        Ok(key) => Store::open(&db_path, &key).map(|s| (s, false)),
        Err(CryptoError::KeyUnavailable) => Err(StoreError::BadKey),
        Err(CryptoError::Io(e)) => Err(StoreError::Io(e)),
        Err(CryptoError::Dpapi(m)) => Err(StoreError::Io(std::io::Error::other(m))),
    };
    match attempt {
        Err(StoreError::BadKey) => {
            set_aside(&db_path, now_ms)?;
            set_aside(&with_suffix(&db_path, "-wal"), now_ms)?;
            set_aside(&with_suffix(&db_path, "-shm"), now_ms)?;
            set_aside(&dir.join(KEY_FILE), now_ms)?;
            let key = crypto::load_or_create_key(dir)
                .map_err(|e| StoreError::Io(std::io::Error::other(e.to_string())))?;
            Ok((Store::open(&db_path, &key)?, true))
        }
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Filter;

    /// Deleted rows are overwritten, not left in free pages. (A unit test: the pragma is
    /// per connection and only the store's own connection can be asked.)
    #[test]
    fn secure_delete_is_on() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join(DB_FILE), &[7u8; 32]).unwrap();
        let on: i64 = store.conn.lock().unwrap().query_row("PRAGMA secure_delete", [], |r| r.get(0)).unwrap();
        assert_eq!(on, 1);
    }

    /// Spec testing section: create → migrate → verify against a temp encrypted DB file.
    #[test]
    fn v1_encrypted_file_migrates_on_open_and_keeps_everything() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(DB_FILE);
        let key = [7u8; 32];
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(&format!("PRAGMA key = \"x'{}'\";", crypto::key_hex(&key))).unwrap();
            conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
            migrations::migrate_to(&conn, 0, 1).unwrap();
            conn.execute_batch(
                "INSERT INTO items(id, kind, text, image, thumb, hash, byte_size, created_at, last_copied_at, use_count, frecency, frecency_updated_at)
                 VALUES (11, 'image', NULL, x'89504e470d0a1a0a', x'0102', x'a1', 8, 10, 20, 0, 1.0, 20),
                        (12, 'text', 'plain note', NULL, NULL, x'a2', 10, 11, 21, 0, 1.0, 21),
                        (13, 'link', 'https://example.org/page', NULL, NULL, x'a3', 24, 12, 22, 2, 1.5, 22);
                 INSERT INTO items_fts(rowid, body, title, ocr) VALUES
                        (11, '', '', 'invoice 42'), (12, 'plain note', '', ''), (13, 'https://example.org/page', 'Quarterly Gizmo', '');
                 INSERT INTO link_meta(item_id, title, favicon, status) VALUES (13, 'Quarterly Gizmo', x'ff00', 'ok');
                 INSERT INTO ocr(item_id, text, lang, status) VALUES (11, 'invoice 42', 'en', 'ok');
                 INSERT INTO boards(id, name, position) VALUES (5, 'Work', 1);
                 INSERT INTO board_items(board_id, item_id, position) VALUES (5, 12, 0);
                 PRAGMA user_version = 1;",
            )
            .unwrap();
        }

        let store = Store::open(&path, &key).unwrap();

        assert_eq!(store.schema_version().unwrap(), LATEST_VERSION);
        assert!(with_suffix(&path, ".bak-v1").exists());
        let conn = store.conn.lock().unwrap();
        let one = |sql: &str| -> i64 { conn.query_row(sql, [], |r| r.get(0)).unwrap() };
        assert_eq!(one("SELECT count(*) FROM items"), 3);
        assert_eq!(one("SELECT count(*) FROM items WHERE id IN (11, 12, 13)"), 3);
        assert_eq!(one("SELECT count(*) FROM items WHERE id = 11 AND image = x'89504e470d0a1a0a' AND thumb = x'0102'"), 1);
        assert_eq!(one("SELECT count(*) FROM items WHERE id = 12 AND text = 'plain note'"), 1);
        assert_eq!(one("SELECT count(*) FROM link_meta WHERE item_id = 13 AND title = 'Quarterly Gizmo' AND favicon = x'ff00'"), 1);
        assert_eq!(one("SELECT count(*) FROM ocr WHERE item_id = 11 AND text = 'invoice 42'"), 1);
        assert_eq!(one("SELECT count(*) FROM ocr WHERE item_id = 11 AND words_json IS NULL"), 1);
        assert_eq!(one("SELECT count(*) FROM board_items WHERE board_id = 5 AND item_id = 12"), 1);
        // F3: never-pasted items lose the stale frecency, the pasted one keeps it.
        assert_eq!(one("SELECT count(*) FROM items WHERE frecency = 0 AND frecency_updated_at IS NULL AND id IN (11, 12)"), 2);
        assert_eq!(one("SELECT count(*) FROM items WHERE id = 13 AND frecency = 1.5"), 1);
        drop(conn);

        let search = |text: &str| {
            let q = SearchQuery { text: text.into(), filter: Filter::All, board_id: None, limit: 50 };
            store.search(&q, 100).unwrap().iter().map(|i| i.id).collect::<Vec<_>>()
        };
        assert_eq!(search("invoice"), vec![11]);
        assert_eq!(search("gizmo"), vec![13]);
    }
}
