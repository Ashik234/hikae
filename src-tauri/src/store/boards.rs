use rusqlite::{OptionalExtension, params};

use super::{Store, StoreError};
use crate::model::{Board, OcrWordBox};

impl Store {
    pub fn list_boards(&self) -> Result<Vec<Board>, StoreError> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT b.id, b.name, b.position, b.is_system,
                    (SELECT count(*) FROM board_items bi WHERE bi.board_id = b.id),
                    b.id IS (SELECT CAST(value AS INTEGER) FROM app_state WHERE key = 'snippets_board')
             FROM boards b ORDER BY b.position, b.id",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(Board {
                id: r.get(0)?,
                name: r.get(1)?,
                position: r.get(2)?,
                is_system: r.get::<_, i64>(3)? != 0,
                is_snippets: r.get::<_, i64>(5)? != 0,
                item_count: r.get(4)?,
            })
        })?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// Ids of a board's items in the order the popup shows them (most recently copied first).
    pub fn board_item_ids(&self, board_id: i64) -> Result<Vec<i64>, StoreError> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT bi.item_id FROM board_items bi JOIN items i ON i.id = bi.item_id
             WHERE bi.board_id = ?1 ORDER BY i.last_copied_at DESC, i.id DESC",
        )?;
        let rows = stmt.query_map([board_id], |r| r.get(0))?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// Adds an item to a board at the end; no-op if already there.
    pub fn add_to_board(&self, item_id: i64, board_id: i64) -> Result<(), StoreError> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT OR IGNORE INTO board_items(board_id, item_id, position)
             VALUES (?1, ?2, (SELECT COALESCE(MAX(position) + 1, 0) FROM board_items WHERE board_id = ?1))",
            [board_id, item_id],
        )?;
        // A board item never expires (pinning is adding to the pinned board).
        super::items::clear_expiry(&conn, item_id)?;
        Ok(())
    }

    /// The Snippets system board, found through `app_state.snippets_board` (never by name).
    pub fn snippets_board_id(&self) -> Result<Option<i64>, StoreError> {
        let conn = self.conn.lock().unwrap();
        Ok(conn
            .query_row(
                "SELECT CAST(value AS INTEGER) FROM app_state WHERE key = 'snippets_board'",
                [],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// Whether item `id` is a snippet: on the Snippets board and of a text kind (text, link,
    /// color, json or code). Images and files are not; a missing id is not.
    pub fn is_snippet(&self, id: i64) -> Result<bool, StoreError> {
        let conn = self.conn.lock().unwrap();
        Ok(conn.query_row(
            "SELECT EXISTS (
                 SELECT 1 FROM board_items bi JOIN items i ON i.id = bi.item_id
                 WHERE bi.item_id = ?1
                   AND bi.board_id = (SELECT CAST(value AS INTEGER) FROM app_state WHERE key = 'snippets_board')
                   AND i.kind IN ('text', 'link', 'color', 'json', 'code'))",
            [id],
            |r| r.get(0),
        )?)
    }
}

pub struct LinkMetaRow {
    pub title: Option<String>,
    pub favicon_png: Option<Vec<u8>>,
    /// "ok" | "failed" | "skipped" | "failed-final" (failed again on the one retry)
    pub status: String,
}

pub struct OcrRow {
    pub text: String,
    pub lang: String,
    /// "ok" | "unavailable" | "failed"
    pub status: String,
    /// Word boxes in original image pixels. `None` leaves the stored column untouched;
    /// `Some(vec![])` records that OCR ran and found no words.
    pub words: Option<Vec<OcrWordBox>>,
}

/// The search entry (`items_fts.ocr`) of an image: its OCR text, plus a line break and its QR
/// text unless that is empty or a secret. `set_ocr` and `set_qr` both write it through here, so
/// neither drops what the other stored.
fn fts_ocr_column(ocr: &str, qr: Option<&str>) -> String {
    match qr.filter(|q| !q.is_empty() && !crate::detect::is_secret_qr(q)) {
        Some(q) if ocr.is_empty() => q.to_string(),
        Some(q) => format!("{ocr}\n{q}"),
        None => ocr.to_string(),
    }
}

fn clean_name(name: &str) -> Result<&str, StoreError> {
    let n = name.trim();
    if n.is_empty() {
        return Err(StoreError::Invalid("board name is empty".into()));
    }
    Ok(n)
}

fn map_name_err(e: rusqlite::Error) -> StoreError {
    match &e {
        rusqlite::Error::SqliteFailure(f, _) if f.code == rusqlite::ErrorCode::ConstraintViolation => {
            StoreError::Invalid("a board with that name already exists".into())
        }
        _ => e.into(),
    }
}

impl Store {
    pub fn create_board(&self, name: &str) -> Result<Board, StoreError> {
        let name = clean_name(name)?;
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO boards(name, position, is_system)
             VALUES (?1, (SELECT COALESCE(MAX(position) + 1, 0) FROM boards), 0)",
            [name],
        )
        .map_err(map_name_err)?;
        let id = conn.last_insert_rowid();
        let position = conn.query_row("SELECT position FROM boards WHERE id = ?1", [id], |r| r.get(0))?;
        Ok(Board { id, name: name.to_string(), position, is_system: false, is_snippets: false, item_count: 0 })
    }

    /// Renames a user board. The built-in boards (Pinned, Snippets) cannot be renamed.
    pub fn rename_board(&self, id: i64, name: &str) -> Result<(), StoreError> {
        let name = clean_name(name)?;
        let conn = self.conn.lock().unwrap();
        let system: Option<bool> = conn
            .query_row("SELECT is_system FROM boards WHERE id = ?1", [id], |r| r.get(0))
            .optional()?;
        if system == Some(true) {
            return Err(StoreError::Invalid("a built-in board cannot be renamed".into()));
        }
        conn.execute("UPDATE boards SET name = ?1 WHERE id = ?2", params![name, id])
            .map_err(map_name_err)?;
        Ok(())
    }

    /// Deletes a board but never its items. The built-in boards (Pinned, Snippets) cannot be
    /// deleted.
    pub fn delete_board(&self, id: i64) -> Result<(), StoreError> {
        let conn = self.conn.lock().unwrap();
        let system: Option<bool> = conn
            .query_row("SELECT is_system FROM boards WHERE id = ?1", [id], |r| r.get(0))
            .optional()?;
        match system {
            Some(true) => Err(StoreError::Invalid("a built-in board cannot be deleted".into())),
            Some(false) => {
                conn.execute("DELETE FROM boards WHERE id = ?1", [id])?;
                Ok(())
            }
            None => Ok(()),
        }
    }

    pub fn reorder_boards(&self, ids_in_order: &[i64]) -> Result<(), StoreError> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        for (pos, id) in ids_in_order.iter().enumerate() {
            tx.execute("UPDATE boards SET position = ?1 WHERE id = ?2", params![pos as i64, id])?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn remove_from_board(&self, item_id: i64, board_id: i64) -> Result<(), StoreError> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "DELETE FROM board_items WHERE board_id = ?1 AND item_id = ?2",
            [board_id, item_id],
        )?;
        Ok(())
    }

    pub fn set_link_meta(&self, id: i64, m: LinkMetaRow, now_ms: i64) -> Result<(), StoreError> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        // Nothing is stored for an item that is no longer a link: a newer copy changed its kind
        // (and deleted its link meta) while the page was fetched. A deleted item still fails
        // the foreign key below, as the worker expects.
        let kind: Option<String> =
            tx.query_row("SELECT kind FROM items WHERE id = ?1", [id], |r| r.get(0)).optional()?;
        if kind.is_some_and(|k| k != "link") {
            return Ok(());
        }
        tx.execute(
            "INSERT INTO link_meta(item_id, title, favicon, fetched_at, status) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(item_id) DO UPDATE SET title = excluded.title, favicon = excluded.favicon,
                 fetched_at = excluded.fetched_at, status = excluded.status",
            params![id, m.title, m.favicon_png, now_ms, m.status],
        )?;
        tx.execute(
            "UPDATE items_fts SET title = ?1 WHERE rowid = ?2
               AND (SELECT json_extract(meta_json, '$.secret') FROM items WHERE id = ?2) IS NULL
               AND (SELECT kind FROM items WHERE id = ?2) = 'link'",
            params![m.title.as_deref().unwrap_or(""), id],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Link items that have no `link_meta` row yet, newest first, with their URL text.
    pub fn pending_links(&self, limit: u32) -> Result<Vec<(i64, String)>, StoreError> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, COALESCE(text, '') FROM items
             WHERE kind = 'link' AND id NOT IN (SELECT item_id FROM link_meta)
               AND json_extract(meta_json, '$.secret') IS NULL
             ORDER BY last_copied_at DESC, id DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map([limit], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// Link items whose fetch `failed` before `before_ms` (an earlier app run), newest first,
    /// with their URL text. The worker retries each once and stores `failed-final` on a
    /// second failure, so they are not returned again.
    pub fn failed_links_before(&self, before_ms: i64, limit: u32) -> Result<Vec<(i64, String)>, StoreError> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT i.id, COALESCE(i.text, '') FROM items i JOIN link_meta lm ON lm.item_id = i.id
             WHERE i.kind = 'link' AND lm.status = 'failed' AND lm.fetched_at < ?1
               AND json_extract(i.meta_json, '$.secret') IS NULL
             ORDER BY i.last_copied_at DESC, i.id DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![before_ms, limit], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    pub fn set_ocr(&self, id: i64, r: OcrRow, now_ms: i64) -> Result<(), StoreError> {
        let words_json = match &r.words {
            Some(w) => Some(serde_json::to_string(w).map_err(|e| StoreError::Invalid(e.to_string()))?),
            None => None,
        };
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        // A re-scan that finds no text keeps the old text (and its search entry); the first
        // scan has no old text, so an empty result is still stored as empty.
        type Old = (Option<String>, Option<String>);
        let (old, qr): Old = tx
            .query_row("SELECT text, qr FROM ocr WHERE item_id = ?1", [id], |row| Ok((row.get(0)?, row.get(1)?)))
            .optional()?
            .unwrap_or_default();
        let text = match old {
            Some(o) if r.text.is_empty() && !o.is_empty() => o,
            _ => r.text.clone(),
        };
        tx.execute(
            "INSERT INTO ocr(item_id, text, lang, done_at, status, words_json) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(item_id) DO UPDATE SET text = excluded.text, lang = excluded.lang,
                 done_at = excluded.done_at, status = excluded.status,
                 words_json = COALESCE(excluded.words_json, ocr.words_json)",
            params![id, text, r.lang, now_ms, r.status, words_json],
        )?;
        // A QR scan stored before this one (or before an OCR re-scan) stays searchable.
        tx.execute(
            "UPDATE items_fts SET ocr = ?1 WHERE rowid = ?2",
            params![fts_ocr_column(&text, qr.as_deref()), id],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// The stored OCR text of `id`, `None` when it has no `ocr` row (or no text).
    pub fn ocr_text(&self, id: i64) -> Result<Option<String>, StoreError> {
        let conn = self.conn.lock().unwrap();
        let text: Option<Option<String>> =
            conn.query_row("SELECT text FROM ocr WHERE item_id = ?1", [id], |r| r.get(0)).optional()?;
        Ok(text.flatten())
    }

    /// Stores the QR codes read from image `id`, joined with `\n` (`""`: scanned, none found).
    /// With no `ocr` row yet (the scan ran before OCR, or OCR is unavailable), a row with
    /// status `'qr-only'` is made; OCR still treats the image as pending. A deleted item fails
    /// the foreign key, as the worker expects.
    pub fn set_qr(&self, id: i64, qr: &str) -> Result<(), StoreError> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        tx.execute(
            "INSERT INTO ocr(item_id, status, qr) VALUES (?1, 'qr-only', ?2)
             ON CONFLICT(item_id) DO UPDATE SET qr = excluded.qr",
            params![id, qr],
        )?;
        let text: Option<String> = tx.query_row("SELECT text FROM ocr WHERE item_id = ?1", [id], |r| r.get(0))?;
        tx.execute(
            "UPDATE items_fts SET ocr = ?1 WHERE rowid = ?2",
            params![fts_ocr_column(text.as_deref().unwrap_or(""), Some(qr)), id],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Marks image `id` as scanned with no codes found, before the scan runs. A panic in the
    /// decoder aborts the app (release builds abort on panic); with the mark stored first, the
    /// image costs only its QR text and is never picked again at the next start.
    pub fn begin_qr_scan(&self, id: i64) -> Result<(), StoreError> {
        self.set_qr(id, "")
    }

    /// The stored QR text of `id`: `None` when not scanned yet, `""` when none was found.
    /// It may be a secret: callers never log it.
    pub fn qr_text(&self, id: i64) -> Result<Option<String>, StoreError> {
        let conn = self.conn.lock().unwrap();
        let qr: Option<Option<String>> =
            conn.query_row("SELECT qr FROM ocr WHERE item_id = ?1", [id], |r| r.get(0)).optional()?;
        Ok(qr.flatten())
    }

    /// Image items not scanned for QR codes yet (no `ocr` row, or `qr` NULL), newest first.
    pub fn pending_qr(&self, limit: u32) -> Result<Vec<i64>, StoreError> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT i.id FROM items i LEFT JOIN ocr o ON o.item_id = i.id
             WHERE i.kind = 'image' AND o.qr IS NULL
             ORDER BY i.last_copied_at DESC, i.id DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map([limit], |r| r.get(0))?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// Image items not OCR'd yet (no `ocr` row, or only a QR scan), newest first.
    pub fn pending_ocr(&self, limit: u32) -> Result<Vec<i64>, StoreError> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id FROM items
             WHERE kind = 'image' AND id NOT IN (SELECT item_id FROM ocr WHERE status != 'qr-only')
             ORDER BY last_copied_at DESC, id DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map([limit], |r| r.get(0))?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// Image items whose OCR succeeded before word boxes were stored (`words_json` NULL), among
    /// the `cap` most recent images by `last_copied_at`, newest first, at most `batch` of them.
    pub fn pending_word_backfill(&self, cap: u32, batch: u32) -> Result<Vec<i64>, StoreError> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id FROM (
                 SELECT i.id AS id, i.last_copied_at AS at, o.status AS status, o.words_json AS words
                 FROM items i LEFT JOIN ocr o ON o.item_id = i.id
                 WHERE i.kind = 'image'
                 ORDER BY i.last_copied_at DESC, i.id DESC LIMIT ?1
             ) WHERE status = 'ok' AND words IS NULL
             ORDER BY at DESC, id DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![cap, batch], |r| r.get(0))?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    /// Records that word boxes were attempted for `id` without finding any, so the backfill
    /// does not retry it. Leaves text, status and existing boxes untouched.
    pub fn mark_words_attempted(&self, id: i64) -> Result<(), StoreError> {
        let conn = self.conn.lock().unwrap();
        conn.execute("UPDATE ocr SET words_json = '[]' WHERE item_id = ?1 AND words_json IS NULL", [id])?;
        Ok(())
    }
}
