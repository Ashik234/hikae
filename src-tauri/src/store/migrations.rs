use rusqlite::Connection;

pub const LATEST_VERSION: i64 = 5;

/// Forward-only migrations; index `n` upgrades version `n` to `n + 1`.
const MIGRATIONS: [&str; 5] = [V1, V2, V3, V4, V5];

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

/// Rebuilds `items` with `text` and the image blobs last. SQLite reads a row's columns in
/// order, so in the V1 layout every column after `image` and `thumb` (last_copied_at,
/// frecency, meta_json, ...) sat behind the blobs' overflow pages, and reading it walked and
/// decrypted all of them: about 70 ms per search at 10k items with screenshots.
/// The standard table rebuild; it needs foreign keys off, see [`migrate_to`].
const V2: &str = "
CREATE TABLE items_v2(
  id INTEGER PRIMARY KEY,
  kind TEXT NOT NULL,
  hash BLOB NOT NULL UNIQUE,
  byte_size INTEGER NOT NULL DEFAULT 0,
  source_app TEXT NULL,
  created_at INTEGER NOT NULL,
  last_copied_at INTEGER NOT NULL,
  last_used_at INTEGER NULL,
  use_count INTEGER NOT NULL DEFAULT 0,
  frecency REAL NOT NULL DEFAULT 0,
  frecency_updated_at INTEGER NULL,
  meta_json TEXT NULL,
  text TEXT NULL,
  thumb BLOB NULL,
  image BLOB NULL
);
INSERT INTO items_v2(id, kind, hash, byte_size, source_app, created_at, last_copied_at, last_used_at,
                     use_count, frecency, frecency_updated_at, meta_json, text, thumb, image)
  SELECT id, kind, hash, byte_size, source_app, created_at, last_copied_at, last_used_at,
         use_count, frecency, frecency_updated_at, meta_json, text, thumb, image FROM items;
DROP TABLE items;
ALTER TABLE items_v2 RENAME TO items;
CREATE INDEX idx_items_last_copied_at ON items(last_copied_at);
CREATE INDEX idx_items_frecency ON items(frecency);
-- Builds before this one inserted every item at frecency 1.0 and bumped it on each copy, so
-- every old item would count as boosted (outside the search candidate bound, ranked up).
-- Only pastes raise frecency now; reset the items that were never pasted.
UPDATE items SET frecency = 0, frecency_updated_at = NULL WHERE use_count = 0;
";

/// Word boxes of the OCR text, as JSON; NULL until a row is (re)scanned. Add-column only.
const V3: &str = "ALTER TABLE ocr ADD COLUMN words_json TEXT NULL;";

/// `items.copy_count INTEGER NOT NULL DEFAULT 1`: how many times an item was copied (a
/// duplicate copy adds 1; pastes are `use_count`). Every existing item reads 1. Added by the
/// V2 rebuild, not `ADD COLUMN`: an added column goes last, behind the image blobs, and every
/// list row reads it (see [`V2`]). Also a small key/value table for one-time jobs (the
/// duplicate cleanup records `dedupe_v1` there).
const V4: &str = "
CREATE TABLE items_v4(
  id INTEGER PRIMARY KEY,
  kind TEXT NOT NULL,
  hash BLOB NOT NULL UNIQUE,
  byte_size INTEGER NOT NULL DEFAULT 0,
  source_app TEXT NULL,
  created_at INTEGER NOT NULL,
  last_copied_at INTEGER NOT NULL,
  last_used_at INTEGER NULL,
  use_count INTEGER NOT NULL DEFAULT 0,
  copy_count INTEGER NOT NULL DEFAULT 1,
  frecency REAL NOT NULL DEFAULT 0,
  frecency_updated_at INTEGER NULL,
  meta_json TEXT NULL,
  text TEXT NULL,
  thumb BLOB NULL,
  image BLOB NULL
);
INSERT INTO items_v4(id, kind, hash, byte_size, source_app, created_at, last_copied_at, last_used_at,
                     use_count, frecency, frecency_updated_at, meta_json, text, thumb, image)
  SELECT id, kind, hash, byte_size, source_app, created_at, last_copied_at, last_used_at,
         use_count, frecency, frecency_updated_at, meta_json, text, thumb, image FROM items;
DROP TABLE items;
ALTER TABLE items_v4 RENAME TO items;
CREATE INDEX idx_items_last_copied_at ON items(last_copied_at);
CREATE INDEX idx_items_frecency ON items(frecency);
CREATE TABLE app_state (key TEXT PRIMARY KEY, value TEXT NOT NULL);
";

/// `ocr.qr`: the text of a QR code found in an image, NULL until scanned. Add-column only.
///
/// The Snippets system board. `app_state.snippets_board` holds its id; code finds it through
/// that key, never by name. A user board already named "Snippets" (any case; the lowest id if
/// there are several) is adopted as it is: it keeps its name, position and items and becomes a
/// system board. Otherwise a new board goes last, named the first of "Snippets",
/// "Snippets 2", "Snippets 3", ... that no board has (the user may have renamed Pinned to
/// "Snippets"; `boards.name` is UNIQUE). Among count(boards) + 1 names one is always free.
///
/// Each statement is a no-op when its work is done: a key left for a board that no longer
/// exists is dropped first, an existing key is never replaced.
const V5: &str = "
ALTER TABLE ocr ADD COLUMN qr TEXT NULL;
DELETE FROM app_state WHERE key = 'snippets_board'
  AND CAST(value AS INTEGER) NOT IN (SELECT id FROM boards);
INSERT INTO app_state(key, value)
  SELECT 'snippets_board', min(id) FROM boards
  WHERE is_system = 0 AND name = 'Snippets' COLLATE NOCASE
    AND NOT EXISTS (SELECT 1 FROM app_state WHERE key = 'snippets_board')
  HAVING count(*) > 0;
INSERT INTO boards(name, position, is_system)
  SELECT (WITH RECURSIVE n(i) AS (
              SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i <= (SELECT count(*) FROM boards)
            ), names(i, name) AS (
              SELECT i, CASE i WHEN 1 THEN 'Snippets' ELSE 'Snippets ' || i END FROM n
            )
          SELECT name FROM names WHERE name NOT IN (SELECT name FROM boards) ORDER BY i LIMIT 1),
         (SELECT COALESCE(MAX(position) + 1, 0) FROM boards), 1
  WHERE NOT EXISTS (SELECT 1 FROM app_state WHERE key = 'snippets_board');
INSERT OR IGNORE INTO app_state(key, value) VALUES ('snippets_board', last_insert_rowid());
UPDATE boards SET is_system = 1
  WHERE id = (SELECT CAST(value AS INTEGER) FROM app_state WHERE key = 'snippets_board');
";

pub fn migrate(conn: &Connection, from: i64) -> rusqlite::Result<()> {
    migrate_to(conn, from, LATEST_VERSION)
}

/// Runs migrations `from..to`, each in its own transaction. Foreign keys are off meanwhile:
/// a table rebuild drops the old `items`, and with them on that would cascade-delete every
/// board entry, link title and OCR text. Each migration checks them before it commits, and
/// they are back on afterwards.
pub(super) fn migrate_to(conn: &Connection, from: i64, to: i64) -> rusqlite::Result<()> {
    conn.execute_batch("PRAGMA foreign_keys = OFF")?;
    let result = (from..to).try_for_each(|v| {
        let tx = conn.unchecked_transaction()?;
        tx.execute_batch(MIGRATIONS[v as usize])?;
        let broken: i64 = tx.query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |r| r.get(0))?;
        if broken > 0 {
            return Err(rusqlite::Error::SqliteFailure(
                rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CONSTRAINT_FOREIGNKEY),
                Some(format!("migration to version {} broke {broken} foreign keys", v + 1)),
            ));
        }
        tx.execute_batch(&format!("PRAGMA user_version = {}", v + 1))?;
        tx.commit()
    });
    conn.execute_batch("PRAGMA foreign_keys = ON")?;
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn columns(conn: &Connection) -> Vec<String> {
        let mut st = conn.prepare("SELECT name FROM pragma_table_info('items') ORDER BY cid").unwrap();
        st.query_map([], |r| r.get(0)).unwrap().collect::<Result<_, _>>().unwrap()
    }

    fn count(conn: &Connection, sql: &str) -> i64 {
        conn.query_row(sql, [], |r| r.get(0)).unwrap()
    }

    #[test]
    fn v2_moves_text_and_blobs_to_the_end_and_keeps_everything() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        migrate_to(&conn, 0, 1).unwrap();
        conn.execute_batch(
            "INSERT INTO items(id, kind, text, image, thumb, hash, byte_size, source_app, created_at,
                               last_copied_at, last_used_at, use_count, frecency, frecency_updated_at, meta_json)
             VALUES (5, 'image', NULL, x'0102', x'03', x'aa', 2, 'app.exe', 10, 20, 30, 4, 1.5, 40, '{}'),
                    (9, 'link', 'https://x.y', NULL, NULL, x'bb', 11, NULL, 11, 21, NULL, 0, 0, NULL, NULL),
                    (10, 'text', 'stale', NULL, NULL, x'cc', 5, NULL, 12, 22, NULL, 0, 1.0, 22, NULL);
             INSERT INTO items_fts(rowid, body, title, ocr) VALUES (5, '', '', 'invoice'), (9, 'https://x.y', 'Title', '');
             INSERT INTO link_meta(item_id, title, status) VALUES (9, 'Title', 'ok');
             INSERT INTO ocr(item_id, text, status) VALUES (5, 'invoice', 'ok');
             INSERT INTO board_items(board_id, item_id, position) VALUES (1, 5, 0);",
        )
        .unwrap();
        let before: Vec<String> = {
            let mut st = conn.prepare("SELECT quote(id) || quote(kind) || quote(text) || quote(image) || quote(thumb) || quote(hash) || quote(byte_size) || quote(source_app) || quote(created_at) || quote(last_copied_at) || quote(last_used_at) || quote(use_count) || quote(frecency) || quote(frecency_updated_at) || quote(meta_json) FROM items WHERE id != 10 ORDER BY id").unwrap();
            st.query_map([], |r| r.get(0)).unwrap().collect::<Result<_, _>>().unwrap()
        };

        migrate(&conn, 1).unwrap();

        assert_eq!(count(&conn, "PRAGMA user_version"), LATEST_VERSION);
        let cols = columns(&conn);
        assert_eq!(cols[cols.len() - 3..], ["text", "thumb", "image"]);
        let after: Vec<String> = {
            let mut st = conn.prepare("SELECT quote(id) || quote(kind) || quote(text) || quote(image) || quote(thumb) || quote(hash) || quote(byte_size) || quote(source_app) || quote(created_at) || quote(last_copied_at) || quote(last_used_at) || quote(use_count) || quote(frecency) || quote(frecency_updated_at) || quote(meta_json) FROM items WHERE id != 10 ORDER BY id").unwrap();
            st.query_map([], |r| r.get(0)).unwrap().collect::<Result<_, _>>().unwrap()
        };
        assert_eq!(after, before);
        // Stale frecency of never-pasted items is reset; pasted items keep theirs.
        let stale: (f64, Option<i64>) =
            conn.query_row("SELECT frecency, frecency_updated_at FROM items WHERE id = 10", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!(stale, (0.0, None));
        assert_eq!(count(&conn, "SELECT count(*) FROM items WHERE frecency > 0"), 1);
        // Children survived the rebuild, the indexes are back, and foreign keys are on again.
        assert_eq!(count(&conn, "SELECT count(*) FROM link_meta") + count(&conn, "SELECT count(*) FROM ocr"), 2);
        assert_eq!(count(&conn, "SELECT count(*) FROM board_items"), 1);
        assert_eq!(count(&conn, "SELECT count(*) FROM pragma_foreign_key_check"), 0);
        assert_eq!(count(&conn, "PRAGMA foreign_keys"), 1);
        for idx in ["idx_items_last_copied_at", "idx_items_frecency"] {
            assert_eq!(count(&conn, &format!("SELECT count(*) FROM sqlite_master WHERE name = '{idx}'")), 1, "{idx}");
        }
        assert_eq!(count(&conn, "SELECT count(*) FROM items_fts WHERE items_fts MATCH '\"invoice\"'"), 1);
        // The unique hash constraint and the cascades still hold.
        assert!(conn.execute("INSERT INTO items(kind, hash, created_at, last_copied_at) VALUES ('text', x'aa', 1, 1)", []).is_err());
        conn.execute("DELETE FROM items WHERE id IN (5, 9)", []).unwrap();
        assert_eq!(count(&conn, "SELECT count(*) FROM link_meta") + count(&conn, "SELECT count(*) FROM ocr"), 0);
        assert_eq!(count(&conn, "SELECT count(*) FROM board_items"), 0);
    }

    #[test]
    fn v2_to_v3_adds_words_json_and_keeps_rows() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        migrate_to(&conn, 0, 2).unwrap();
        conn.execute_batch(
            "INSERT INTO items(id, kind, hash, created_at, last_copied_at) VALUES (5, 'image', x'aa', 1, 1);
             INSERT INTO ocr(item_id, text, lang, done_at, status) VALUES (5, 'invoice', 'en-US', 7, 'ok');",
        )
        .unwrap();

        migrate_to(&conn, 2, 3).unwrap();

        assert_eq!(count(&conn, "PRAGMA user_version"), 3);
        let row: (String, String, i64, String, Option<String>) = conn
            .query_row("SELECT text, lang, done_at, status, words_json FROM ocr WHERE item_id = 5", [], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
            })
            .unwrap();
        assert_eq!(row, ("invoice".into(), "en-US".into(), 7, "ok".into(), None));
        assert_eq!(count(&conn, "SELECT count(*) FROM pragma_foreign_key_check"), 0);
    }

    #[test]
    fn v3_to_v4_adds_copy_count_before_the_blobs_and_keeps_everything() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        migrate_to(&conn, 0, 3).unwrap();
        conn.execute_batch(
            "INSERT INTO items(id, kind, text, image, thumb, hash, byte_size, source_app, created_at,
                               last_copied_at, last_used_at, use_count, frecency, frecency_updated_at, meta_json)
             VALUES (5, 'image', NULL, x'0102', x'03', x'aa', 2, 'app.exe', 10, 20, 30, 4, 1.5, 40, '{}'),
                    (9, 'link', 'https://x.y', NULL, NULL, x'bb', 11, NULL, 11, 21, NULL, 0, 0, NULL, NULL);
             INSERT INTO items_fts(rowid, body, title, ocr) VALUES (5, '', '', 'invoice'), (9, 'https://x.y', 'Title', '');
             INSERT INTO link_meta(item_id, title, status) VALUES (9, 'Title', 'ok');
             INSERT INTO ocr(item_id, text, status, words_json) VALUES (5, 'invoice', 'ok', '[]');
             INSERT INTO board_items(board_id, item_id, position) VALUES (1, 5, 0);",
        )
        .unwrap();
        let all = "SELECT quote(id) || quote(kind) || quote(text) || quote(image) || quote(thumb) || quote(hash) || quote(byte_size) || quote(source_app) || quote(created_at) || quote(last_copied_at) || quote(last_used_at) || quote(use_count) || quote(frecency) || quote(frecency_updated_at) || quote(meta_json) FROM items ORDER BY id";
        let rows = |conn: &Connection| -> Vec<String> {
            let mut st = conn.prepare(all).unwrap();
            st.query_map([], |r| r.get(0)).unwrap().collect::<Result<_, _>>().unwrap()
        };
        let before = rows(&conn);

        migrate_to(&conn, 3, 4).unwrap();

        assert_eq!(count(&conn, "PRAGMA user_version"), 4);
        assert_eq!(rows(&conn), before);
        assert_eq!(count(&conn, "SELECT count(*) FROM items WHERE copy_count = 1"), 2);
        let cols = columns(&conn);
        assert_eq!(cols[cols.len() - 3..], ["text", "thumb", "image"]);
        assert!(cols.iter().any(|c| c == "copy_count"));
        assert_eq!(count(&conn, "SELECT count(*) FROM link_meta") + count(&conn, "SELECT count(*) FROM ocr"), 2);
        assert_eq!(count(&conn, "SELECT count(*) FROM board_items"), 1);
        assert_eq!(count(&conn, "SELECT count(*) FROM pragma_foreign_key_check"), 0);
        assert_eq!(count(&conn, "PRAGMA foreign_keys"), 1);
        for idx in ["idx_items_last_copied_at", "idx_items_frecency"] {
            assert_eq!(count(&conn, &format!("SELECT count(*) FROM sqlite_master WHERE name = '{idx}'")), 1, "{idx}");
        }
        assert_eq!(count(&conn, "SELECT count(*) FROM items_fts WHERE items_fts MATCH '\"invoice\"'"), 1);
        assert!(conn.execute("INSERT INTO items(kind, hash, created_at, last_copied_at) VALUES ('text', x'aa', 1, 1)", []).is_err());
        conn.execute("INSERT INTO app_state(key, value) VALUES ('dedupe_v1', 'done')", []).unwrap();
        assert!(conn.execute("INSERT INTO app_state(key, value) VALUES ('dedupe_v1', 'again')", []).is_err());
        conn.execute("DELETE FROM items WHERE id IN (5, 9)", []).unwrap();
        assert_eq!(count(&conn, "SELECT count(*) FROM link_meta") + count(&conn, "SELECT count(*) FROM ocr"), 0);
        assert_eq!(count(&conn, "SELECT count(*) FROM board_items"), 0);
    }

    fn board(conn: &Connection, id: i64) -> (String, i64, i64) {
        conn.query_row("SELECT name, position, is_system FROM boards WHERE id = ?1", [id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })
        .unwrap()
    }

    fn snippets_key(conn: &Connection) -> i64 {
        count(conn, "SELECT CAST(value AS INTEGER) FROM app_state WHERE key = 'snippets_board'")
    }

    #[test]
    fn v4_to_v5_adds_snippets_board_and_qr_column() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        migrate_to(&conn, 0, 4).unwrap();
        conn.execute_batch(
            "INSERT INTO boards(id, name, position) VALUES (2, 'Work', 1);
             INSERT INTO items(id, kind, hash, created_at, last_copied_at) VALUES (5, 'image', x'aa', 1, 1);
             INSERT INTO ocr(item_id, text, lang, done_at, status, words_json) VALUES (5, 'invoice', 'en-US', 7, 'ok', '[]');",
        )
        .unwrap();

        migrate_to(&conn, 4, 5).unwrap();

        assert_eq!(count(&conn, "PRAGMA user_version"), 5);
        let id = count(&conn, "SELECT id FROM boards WHERE name = 'Snippets'");
        assert_eq!(board(&conn, id), ("Snippets".into(), 2, 1));
        assert_eq!(snippets_key(&conn), id);
        assert_eq!(count(&conn, "SELECT count(*) FROM ocr WHERE item_id = 5 AND qr IS NULL AND text = 'invoice'"), 1);
        assert_eq!(board(&conn, 2), ("Work".into(), 1, 0));
        assert_eq!(board(&conn, 1), ("Pinned".into(), 0, 1));
        assert_eq!(count(&conn, "SELECT count(*) FROM boards"), 3);
        assert_eq!(count(&conn, "SELECT count(*) FROM pragma_foreign_key_check"), 0);
        assert_eq!(count(&conn, "PRAGMA foreign_keys"), 1);
    }

    #[test]
    fn v5_adopts_user_snippets_board() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        migrate_to(&conn, 0, 4).unwrap();
        conn.execute_batch(
            "INSERT INTO boards(id, name, position) VALUES (2, 'Work', 1), (3, 'snippets', 2), (4, 'SNIPPETS', 3);
             INSERT INTO items(id, kind, text, hash, created_at, last_copied_at) VALUES (5, 'text', 'hi', x'aa', 1, 1);
             INSERT INTO board_items(board_id, item_id, position) VALUES (3, 5, 0);",
        )
        .unwrap();

        migrate_to(&conn, 4, 5).unwrap();

        assert_eq!(board(&conn, 3), ("snippets".into(), 2, 1));
        assert_eq!(count(&conn, "SELECT count(*) FROM board_items WHERE board_id = 3 AND item_id = 5"), 1);
        assert_eq!(snippets_key(&conn), 3);
        assert_eq!(board(&conn, 4), ("SNIPPETS".into(), 3, 0));
        assert_eq!(count(&conn, "SELECT count(*) FROM boards"), 4);
        assert_eq!(count(&conn, "SELECT count(*) FROM pragma_foreign_key_check"), 0);
    }

    #[test]
    fn v5_with_pinned_renamed_to_snippets_adds_snippets_2() {
        let conn = Connection::open_in_memory().unwrap();
        migrate_to(&conn, 0, 4).unwrap();
        conn.execute_batch("UPDATE boards SET name = 'Snippets' WHERE id = 1;").unwrap();

        migrate_to(&conn, 4, 5).unwrap();

        assert_eq!(count(&conn, "PRAGMA user_version"), 5);
        assert_eq!(board(&conn, 1), ("Snippets".into(), 0, 1));
        let id = snippets_key(&conn);
        assert_ne!(id, 1);
        assert_eq!(board(&conn, id), ("Snippets 2".into(), 1, 1));
        assert_eq!(count(&conn, "SELECT count(*) FROM boards"), 2);
    }

    /// The new board takes the first free name; a user board named "Snippets 2" is not adopted.
    #[test]
    fn v5_skips_every_taken_snippets_name() {
        let conn = Connection::open_in_memory().unwrap();
        migrate_to(&conn, 0, 4).unwrap();
        conn.execute_batch(
            "UPDATE boards SET name = 'Snippets' WHERE id = 1;
             INSERT INTO boards(id, name, position) VALUES (2, 'Snippets 2', 1);",
        )
        .unwrap();

        migrate_to(&conn, 4, 5).unwrap();

        let id = snippets_key(&conn);
        assert!(id != 1 && id != 2);
        assert_eq!(board(&conn, id), ("Snippets 3".into(), 2, 1));
        assert_eq!(board(&conn, 2), ("Snippets 2".into(), 1, 0));
        assert_eq!(count(&conn, "SELECT count(*) FROM boards"), 3);
    }

    /// A key left behind for a board that no longer exists is replaced, not trusted.
    #[test]
    fn v5_replaces_a_stale_snippets_key() {
        let conn = Connection::open_in_memory().unwrap();
        migrate_to(&conn, 0, 4).unwrap();
        conn.execute_batch("INSERT INTO app_state(key, value) VALUES ('snippets_board', '42');").unwrap();

        migrate_to(&conn, 4, 5).unwrap();

        let id = snippets_key(&conn);
        assert_ne!(id, 42);
        assert_eq!(board(&conn, id), ("Snippets".into(), 1, 1));
    }
}
