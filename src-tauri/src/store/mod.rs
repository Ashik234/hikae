mod boards;
mod items;
mod migrations;
mod search;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use rusqlite::{Connection, ErrorCode};

use crate::crypto::{self, CryptoError};
pub use boards::*;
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
            "PRAGMA foreign_keys = ON; PRAGMA temp_store = MEMORY; PRAGMA cache_size = -8192;",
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
