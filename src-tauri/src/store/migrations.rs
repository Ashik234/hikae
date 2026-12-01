use rusqlite::Connection;

pub const LATEST_VERSION: i64 = 1;

/// Forward-only migrations; index `n` upgrades version `n` to `n + 1`.
const MIGRATIONS: [&str; 1] = [V1];

const V1: &str = "
CREATE TABLE items(
  id INTEGER PRIMARY KEY,
  kind TEXT NOT NULL,
  text TEXT NULL,
  image BLOB NULL,
  thumb BLOB NULL,
  hash BLOB NOT NULL UNIQUE,
  byte_size INTEGER NOT NULL DEFAULT 0,
  source_app TEXT NULL,
  created_at INTEGER NOT NULL,
  last_copied_at INTEGER NOT NULL,
  last_used_at INTEGER NULL,
  use_count INTEGER NOT NULL DEFAULT 0,
  frecency REAL NOT NULL DEFAULT 0,
  frecency_updated_at INTEGER NULL,
  meta_json TEXT NULL
);
CREATE INDEX idx_items_last_copied_at ON items(last_copied_at);
CREATE INDEX idx_items_frecency ON items(frecency);
CREATE TABLE link_meta(
  item_id INTEGER PRIMARY KEY REFERENCES items(id) ON DELETE CASCADE,
  title TEXT NULL,
  favicon BLOB NULL,
  fetched_at INTEGER NULL,
  status TEXT NOT NULL
);
CREATE TABLE ocr(
  item_id INTEGER PRIMARY KEY REFERENCES items(id) ON DELETE CASCADE,
  text TEXT NULL,
  lang TEXT NULL,
  done_at INTEGER NULL,
  status TEXT NOT NULL
);
CREATE TABLE boards(
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL UNIQUE,
  position INTEGER NOT NULL,
  is_system INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE board_items(
  board_id INTEGER NOT NULL REFERENCES boards(id) ON DELETE CASCADE,
  item_id INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE,
  position INTEGER NOT NULL,
  PRIMARY KEY(board_id, item_id)
);
CREATE INDEX idx_board_items_item_id ON board_items(item_id);
CREATE VIRTUAL TABLE items_fts USING fts5(body, title, ocr, tokenize='trigram');
INSERT INTO boards(name, position, is_system) VALUES ('Pinned', 0, 1);
";

pub fn migrate(conn: &Connection, from: i64) -> rusqlite::Result<()> {
    for v in from..LATEST_VERSION {
        let tx = conn.unchecked_transaction()?;
        tx.execute_batch(MIGRATIONS[v as usize])?;
        tx.execute_batch(&format!("PRAGMA user_version = {}", v + 1))?;
        tx.commit()?;
    }
    Ok(())
}
