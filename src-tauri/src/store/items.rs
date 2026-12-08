use std::collections::HashMap;
use std::io::Cursor;

use image::RgbaImage;
use rusqlite::{Connection, OptionalExtension, params};
use sha2::{Digest, Sha256};

use super::{Store, StoreError};
use crate::frecency;
use crate::imaging;
use crate::model::{ItemDetail, ItemKind, ItemSummary, OcrWordBox, Payload, SecretKind};

pub const MAX_TEXT_BYTES: usize = 1_048_576;
pub const TRUNCATION_MARKER: &str = "\n… [truncated by Hikae]";
const THUMB_SIDE: u32 = 320;
const PREVIEW_CHARS: usize = 500;
const IMAGE_PREVIEW_CHARS: usize = 200;
const URL_SCAN_CHARS: usize = 2048;
const DAY_MS: i64 = 24 * 3600 * 1000;

pub struct NewItem {
    pub kind: ItemKind,
    pub payload: Payload,
    pub color: Option<String>,
    pub source_app: Option<String>,
    /// A secret text: its kind and the unix-ms time it is deleted (`None` = never). A secret
    /// gets an empty search body, so nothing of it is searchable.
    pub secret: Option<(SecretKind, Option<i64>)>,
}

pub struct InsertOutcome {
    pub id: i64,
    pub is_new: bool,
}

fn kind_str(k: ItemKind) -> &'static str {
    match k {
        ItemKind::Text => "text",
        ItemKind::Link => "link",
        ItemKind::Color => "color",
        ItemKind::Json => "json",
        ItemKind::Code => "code",
        ItemKind::Image => "image",
    }
}

fn parse_kind(s: &str) -> ItemKind {
    match s {
        "link" => ItemKind::Link,
        "color" => ItemKind::Color,
        "json" => ItemKind::Json,
        "code" => ItemKind::Code,
        "image" => ItemKind::Image,
        _ => ItemKind::Text,
    }
}

/// A [`NewItem`] with its content hash and thumbnail already computed, so the insert
/// holds the store lock only for the database work.
pub struct PreparedItem {
    item: NewItem,
    hash: [u8; 32],
    thumb: Option<Vec<u8>>,
    /// A link stored without its tracking parameters: the URL as copied and how many were removed.
    origin: Option<(String, u32)>,
}

impl PreparedItem {
    /// Records that this link text is the cleaned form of `original` (`cleaned` parameters removed).
    pub fn with_origin(mut self, original: String, cleaned: u32) -> Self {
        self.origin = Some((original, cleaned));
        self
    }

    pub fn kind(&self) -> ItemKind {
        self.item.kind
    }

    pub fn is_secret(&self) -> bool {
        self.item.secret.is_some()
    }

    /// The text this item stores, `None` for an image.
    pub fn text(&self) -> Option<&str> {
        match &self.item.payload {
            Payload::Text(t) => Some(t),
            Payload::Image { .. } => None,
        }
    }
}

impl NewItem {
    /// Computes the hash and (for images) the thumbnail, decoding an image's PNG once.
    /// Runs without the store lock.
    pub fn prepare(self) -> PreparedItem {
        let (hash, thumb) = match &self.payload {
            Payload::Text(t) => (text_hash(t), None),
            Payload::Image { png, .. } => match imaging::decode_png(png) {
                Some(rgba) => (image_hash(&rgba), make_thumb(&rgba)),
                // Undecodable PNG: hash the raw bytes, no thumbnail.
                None => (sha256(&[b"I", png]), None),
            },
        };
        PreparedItem { item: self, hash, thumb, origin: None }
    }

    /// [`NewItem::prepare`] for an image whose decoded pixels the caller already holds
    /// (the capture path): nothing is decoded. `rgba` must be the payload's image.
    pub fn prepare_with_rgba(self, rgba: &RgbaImage) -> PreparedItem {
        PreparedItem { hash: image_hash(rgba), thumb: make_thumb(rgba), item: self, origin: None }
    }
}

fn sha256(parts: &[&[u8]]) -> [u8; 32] {
    let mut h = Sha256::new();
    for p in parts {
        h.update(p);
    }
    h.finalize().into()
}

/// sha256("t" + text with CRLF folded to LF).
pub fn text_hash(t: &str) -> [u8; 32] {
    sha256(&[b"t", t.replace("\r\n", "\n").as_bytes()])
}

/// sha256("i" + w + h + RGBA pixels).
fn image_hash(rgba: &RgbaImage) -> [u8; 32] {
    sha256(&[b"i", &rgba.width().to_le_bytes(), &rgba.height().to_le_bytes(), rgba.as_raw()])
}

/// `meta_json` contract: always the four keys `color`, `w`, `h` and `truncated`, plus
/// `secret` (and `expires_at` unless it never expires) for a secret.
fn meta_json(
    color: Option<&str>,
    size: Option<(u32, u32)>,
    truncated: bool,
    secret: Option<(SecretKind, Option<i64>)>,
) -> String {
    let mut v = serde_json::json!({
        "color": color,
        "w": size.map(|s| s.0),
        "h": size.map(|s| s.1),
        "truncated": truncated,
    });
    if let Some((kind, expires_at)) = secret {
        v["secret"] = serde_json::json!(kind);
        if let Some(ms) = expires_at {
            v["expires_at"] = serde_json::json!(ms);
        }
    }
    v.to_string()
}

/// Who marked an item as a secret.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SecretSource {
    /// Detected when it was copied.
    Capture,
    /// The one-time upgrade pass over older history: tagged `"secret_src": "upgrade"` so a
    /// later, better detector can unmark what this one got wrong.
    Upgrade,
}

/// Marks an existing item as a secret: sets `meta_json.secret`, refreshes `expires_at`
/// unless the item is on a board (pinned or not; a board item never expires), and empties
/// its search body and page title. A capture-time mark drops an earlier upgrade-pass tag.
fn mark_existing_secret(
    conn: &Connection,
    id: i64,
    kind: SecretKind,
    expires_at: Option<i64>,
    source: SecretSource,
) -> rusqlite::Result<()> {
    let meta: Option<String> = conn.query_row("SELECT meta_json FROM items WHERE id = ?1", [id], |r| r.get(0))?;
    let mut v = meta
        .and_then(|m| serde_json::from_str::<serde_json::Value>(&m).ok())
        .filter(serde_json::Value::is_object)
        .unwrap_or_else(|| serde_json::json!({}));
    let on_board: bool =
        conn.query_row("SELECT EXISTS(SELECT 1 FROM board_items WHERE item_id = ?1)", [id], |r| r.get(0))?;
    let obj = v.as_object_mut().expect("an object");
    obj.insert("secret".into(), serde_json::json!(kind));
    match source {
        SecretSource::Upgrade => obj.insert("secret_src".into(), serde_json::json!("upgrade")),
        SecretSource::Capture => obj.remove("secret_src"),
    };
    if !on_board {
        match expires_at {
            Some(ms) => obj.insert("expires_at".into(), serde_json::json!(ms)),
            None => obj.remove("expires_at"),
        };
    }
    conn.execute("UPDATE items SET meta_json = ?1 WHERE id = ?2", params![v.to_string(), id])?;
    conn.execute("UPDATE items_fts SET body = '', title = '' WHERE rowid = ?1", [id])?;
    Ok(())
}

/// An item's secret mark, read from its `meta_json`: kind, `expires_at` and who marked it.
fn secret_of(meta: Option<&str>) -> Option<(SecretKind, Option<i64>, SecretSource)> {
    let v: serde_json::Value = serde_json::from_str(meta?).ok()?;
    let kind = serde_json::from_value::<SecretKind>(v.get("secret")?.clone()).ok()?;
    let source = if v.get("secret_src").and_then(serde_json::Value::as_str) == Some("upgrade") {
        SecretSource::Upgrade
    } else {
        SecretSource::Capture
    };
    Some((kind, v.get("expires_at").and_then(serde_json::Value::as_i64), source))
}

/// How text that did not come in as one copy (collect mode) is checked for secrets: the
/// same rule as a capture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SecretRule {
    /// The "hide secrets" setting.
    pub hide: bool,
    /// When a secret captured now is deleted; `None` = never.
    pub expires_at: Option<i64>,
}

impl SecretRule {
    /// The secret in `text` and its expiry, as a capture marks it; `None` when hiding is off.
    pub fn detect(&self, text: &str) -> Option<(SecretKind, Option<i64>)> {
        if self.hide { crate::detect::detect_secret(text).map(|k| (k, self.expires_at)) } else { None }
    }
}

/// What [`Store::append_text`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Appended {
    /// Appended: the text's new length in bytes, and whether the item is now a secret.
    Done { len: usize, secret: bool },
    /// Nothing changed: the item is gone, holds no text, or is a secret.
    Refused,
}

/// Sets `original` and `cleaned` on an existing item's meta (the latest dirty copy wins).
fn set_existing_origin(conn: &Connection, id: i64, original: &str, cleaned: u32) -> rusqlite::Result<()> {
    let meta: Option<String> = conn.query_row("SELECT meta_json FROM items WHERE id = ?1", [id], |r| r.get(0))?;
    let mut v = meta
        .and_then(|m| serde_json::from_str::<serde_json::Value>(&m).ok())
        .filter(serde_json::Value::is_object)
        .unwrap_or_else(|| serde_json::json!({}));
    let obj = v.as_object_mut().expect("an object");
    obj.insert("original".into(), serde_json::json!(original));
    obj.insert("cleaned".into(), serde_json::json!(cleaned));
    conn.execute("UPDATE items SET meta_json = ?1 WHERE id = ?2", params![v.to_string(), id])?;
    Ok(())
}

fn truncate_text(t: &str) -> (String, bool) {
    if t.len() <= MAX_TEXT_BYTES {
        return (t.to_string(), false);
    }
    let mut end = MAX_TEXT_BYTES;
    while !t.is_char_boundary(end) {
        end -= 1;
    }
    (format!("{}{}", &t[..end], TRUNCATION_MARKER), true)
}

fn make_thumb(img: &RgbaImage) -> Option<Vec<u8>> {
    let (w, h) = (img.width(), img.height());
    if w == 0 || h == 0 {
        return None;
    }
    // Longest side becomes THUMB_SIDE (aspect preserved).
    let scale = f64::from(THUMB_SIDE) / f64::from(w.max(h));
    let tw = ((f64::from(w) * scale).round() as u32).max(1);
    let th = ((f64::from(h) * scale).round() as u32).max(1);
    let thumb = image::imageops::thumbnail(img, tw, th);
    let mut out = Cursor::new(Vec::new());
    thumb.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

fn delete_ids(conn: &Connection, ids: &[i64]) -> rusqlite::Result<()> {
    for id in ids {
        conn.execute("DELETE FROM items_fts WHERE rowid = ?1", [id])?;
        conn.execute("DELETE FROM items WHERE id = ?1", [id])?;
    }
    Ok(())
}

fn ids_of(conn: &Connection, sql: &str, p: impl rusqlite::Params) -> rusqlite::Result<Vec<i64>> {
    conn.prepare(sql)?.query_map(p, |r| r.get(0))?.collect()
}

/// Builds list-row views for `ids` (text preview, link title/domain/favicon, image OCR
/// snippet, board membership) in two queries, in the order of `ids`; unknown ids are
/// skipped. Shared by detail, search and the shelf.
pub(crate) fn load_summaries(conn: &Connection, ids: &[i64]) -> rusqlite::Result<Vec<ItemSummary>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let id_in = super::search::id_list(ids.iter().copied());
    let mut boards: HashMap<i64, Vec<i64>> = HashMap::new();
    {
        let mut stmt = conn.prepare(&format!(
            "SELECT item_id, board_id FROM board_items WHERE item_id IN ({id_in}) ORDER BY board_id"
        ))?;
        for r in stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))? {
            let (item, board) = r?;
            boards.entry(item).or_default().push(board);
        }
    }
    let mut by_id: HashMap<i64, ItemSummary> = HashMap::new();
    let mut stmt = conn.prepare(&format!(
        "SELECT i.id, i.kind, substr(i.text, 1, ?1), i.source_app, i.meta_json, i.last_copied_at,
                i.use_count, lm.title, COALESCE(lm.favicon IS NOT NULL, 0), substr(o.text, 1, ?2),
                i.byte_size
         FROM items i
         LEFT JOIN link_meta lm ON lm.item_id = i.id
         LEFT JOIN ocr o ON o.item_id = i.id
         WHERE i.id IN ({id_in})"
    ))?;
    let rows = stmt.query_map(
        params![URL_SCAN_CHARS as i64, IMAGE_PREVIEW_CHARS as i64],
        |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<String>>(2)?,
                r.get::<_, Option<String>>(3)?,
                r.get::<_, Option<String>>(4)?,
                r.get::<_, i64>(5)?,
                r.get::<_, i64>(6)?,
                r.get::<_, Option<String>>(7)?,
                r.get::<_, bool>(8)?,
                r.get::<_, Option<String>>(9)?,
                r.get::<_, i64>(10)?,
            ))
        },
    )?;
    for row in rows {
        let (
            id,
            kind,
            text,
            source_app,
            meta,
            last_copied_at,
            use_count,
            title,
            has_favicon,
            ocr_text,
            byte_size,
        ) = row?;
        let kind = parse_kind(&kind);
        let meta_value =
            meta.as_deref().and_then(|m| serde_json::from_str::<serde_json::Value>(m).ok());
        let image_size = meta_value
            .as_ref()
            .and_then(|v| Some((v.get("w")?.as_u64()? as u32, v.get("h")?.as_u64()? as u32)));
        let color = meta_value.as_ref().and_then(|v| v.get("color")?.as_str().map(str::to_string));
        let secret =
            meta_value.as_ref().and_then(|v| serde_json::from_value::<SecretKind>(v.get("secret")?.clone()).ok());
        let expires_at = meta_value.as_ref().and_then(|v| v.get("expires_at")?.as_i64());
        let domain = if kind == ItemKind::Link {
            text.as_deref()
                .and_then(|t| url::Url::parse(t.trim()).ok())
                .and_then(|u| u.host_str().map(str::to_string))
        } else {
            None
        };
        let preview = if kind == ItemKind::Image {
            ocr_text.unwrap_or_default()
        } else {
            text.as_deref().unwrap_or("").chars().take(PREVIEW_CHARS).collect()
        };
        by_id.insert(
            id,
            ItemSummary {
                id,
                kind,
                preview,
                title,
                domain,
                has_favicon,
                color,
                image_size,
                source_app,
                last_copied_at,
                use_count,
                board_ids: boards.remove(&id).unwrap_or_default(),
                byte_size,
                secret,
                expires_at,
                original: meta_value.as_ref().and_then(|v| v.get("original")?.as_str().map(str::to_string)),
                cleaned: meta_value.as_ref().and_then(|v| u32::try_from(v.get("cleaned")?.as_u64()?).ok()),
            },
        );
    }
    Ok(ids.iter().filter_map(|id| by_id.remove(id)).collect())
}

pub(crate) fn load_summary(conn: &Connection, id: i64) -> rusqlite::Result<Option<ItemSummary>> {
    Ok(load_summaries(conn, &[id])?.pop())
}

const NOT_ON_BOARD: &str = "id NOT IN (SELECT item_id FROM board_items)";

impl Store {
    /// [`NewItem::prepare`] (outside the lock), then [`Store::insert_prepared`].
    pub fn insert_or_bump(&self, item: NewItem, now_ms: i64) -> Result<InsertOutcome, StoreError> {
        self.insert_prepared(item.prepare(), now_ms)
    }

    /// Inserts a new item, or moves an existing one with the same content to the top
    /// (`last_copied_at`). Copies never change frecency (spec 6.7: only pastes count).
    pub fn insert_prepared(&self, prepared: PreparedItem, now_ms: i64) -> Result<InsertOutcome, StoreError> {
        let PreparedItem { item, hash, thumb, origin } = prepared;
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        let existing: Option<i64> = tx
            .query_row("SELECT id FROM items WHERE hash = ?1", [&hash[..]], |r| r.get(0))
            .optional()?;
        if let Some(id) = existing {
            tx.execute("UPDATE items SET last_copied_at = ?1 WHERE id = ?2", params![now_ms, id])?;
            if let Some((kind, expires_at)) = item.secret {
                mark_existing_secret(&tx, id, kind, expires_at, SecretSource::Capture)?;
            }
            if let Some((original, cleaned)) = &origin {
                set_existing_origin(&tx, id, original, *cleaned)?;
            }
            tx.commit()?;
            return Ok(InsertOutcome { id, is_new: false });
        }

        let (text, image, thumb, byte_size, meta, body) = match item.payload {
            Payload::Text(t) => {
                let (stored, truncated) = truncate_text(&t);
                let mut meta = meta_json(item.color.as_deref(), None, truncated, item.secret);
                if let Some((original, cleaned)) = &origin {
                    let mut v: serde_json::Value = serde_json::from_str(&meta).expect("our own json");
                    v["original"] = serde_json::json!(original);
                    v["cleaned"] = serde_json::json!(cleaned);
                    meta = v.to_string();
                }
                let size = stored.len() as i64;
                let body = if item.secret.is_some() { String::new() } else { stored.clone() };
                (Some(stored), None, None, size, Some(meta), body)
            }
            Payload::Image { png, width, height } => {
                let meta = meta_json(item.color.as_deref(), Some((width, height)), false, None);
                let size = png.len() as i64;
                (None, Some(png), thumb, size, Some(meta), String::new())
            }
        };
        tx.execute(
            "INSERT INTO items(kind, text, image, thumb, hash, byte_size, source_app, created_at,
                               last_copied_at, frecency, frecency_updated_at, meta_json)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8, 0, NULL, ?9)",
            params![
                kind_str(item.kind),
                text,
                image,
                thumb,
                &hash[..],
                byte_size,
                item.source_app,
                now_ms,
                meta,
            ],
        )?;
        let id = tx.last_insert_rowid();
        tx.execute(
            "INSERT INTO items_fts(rowid, body, title, ocr) VALUES (?1, ?2, '', '')",
            params![id, body],
        )?;
        tx.commit()?;
        Ok(InsertOutcome { id, is_new: true })
    }

    /// Collect mode: appends `"\r\n" + piece` to the text item `id` in one transaction
    /// (text, size, hash, search body, `last_copied_at`). Refused, with nothing changed, when
    /// the item no longer exists, holds no text or is a secret. Another item with the new hash
    /// is deleted first: the collected item absorbs the duplicate. A link, colour or JSON item
    /// becomes plain text, as it is no longer one line of that kind.
    ///
    /// The combined text is checked with `rule` like a fresh capture; if it is a secret, or an
    /// absorbed duplicate was one, the item is marked as a secret (empty search body and title).
    pub fn append_text(&self, id: i64, piece: &str, now_ms: i64, rule: SecretRule) -> Result<Appended, StoreError> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        type Row = (Option<String>, String, Option<String>);
        let old: Option<Row> = tx
            .query_row("SELECT text, kind, meta_json FROM items WHERE id = ?1", [id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .optional()?;
        let Some((Some(old), old_kind, meta)) = old else {
            return Ok(Appended::Refused);
        };
        if secret_of(meta.as_deref()).is_some() {
            return Ok(Appended::Refused);
        }
        let text = format!("{old}\r\n{piece}");
        let hash = text_hash(&text);
        let dups = ids_of(&tx, "SELECT id FROM items WHERE hash = ?1 AND id != ?2", params![&hash[..], id])?;
        let mut absorbed_secret = None;
        for dup in &dups {
            let meta: Option<String> =
                tx.query_row("SELECT meta_json FROM items WHERE id = ?1", [dup], |r| r.get(0))?;
            absorbed_secret = absorbed_secret.or(secret_of(meta.as_deref()));
            // The absorbed item's boards (Pinned included) now hold the collected item.
            tx.execute(
                "INSERT OR IGNORE INTO board_items(board_id, item_id, position)
                 SELECT board_id, ?1, position FROM board_items WHERE item_id = ?2",
                params![id, dup],
            )?;
        }
        delete_ids(&tx, &dups)?;
        if old_kind == "link" {
            // No longer a link: its page title and icon do not describe this text.
            tx.execute("DELETE FROM link_meta WHERE item_id = ?1", [id])?;
            tx.execute("UPDATE items_fts SET title = '' WHERE rowid = ?1", [id])?;
        }
        tx.execute(
            "UPDATE items SET text = ?1, byte_size = ?2, hash = ?3, last_copied_at = ?4,
                              kind = CASE WHEN kind IN ('link', 'color', 'json') THEN 'text' ELSE kind END
             WHERE id = ?5",
            params![text, text.len() as i64, &hash[..], now_ms, id],
        )?;
        // Detected now: marked like a fresh capture. Else an absorbed secret keeps its mark.
        let secret = rule
            .detect(&text)
            .map(|(kind, expires_at)| (kind, expires_at, SecretSource::Capture))
            .or(absorbed_secret);
        match secret {
            Some((kind, expires_at, source)) => mark_existing_secret(&tx, id, kind, expires_at, source)?,
            None => {
                tx.execute("UPDATE items_fts SET body = ?1 WHERE rowid = ?2", params![text, id])?;
            }
        }
        tx.commit()?;
        Ok(Appended::Done { len: text.len(), secret: secret.is_some() })
    }

    /// Whether item `id` still exists.
    pub fn item_exists(&self, id: i64) -> Result<bool, StoreError> {
        let conn = self.conn.lock().unwrap();
        Ok(conn.query_row("SELECT EXISTS(SELECT 1 FROM items WHERE id = ?1)", [id], |r| r.get(0))?)
    }

    /// A text item's text and whether it is on any board; `None` if it is gone or has no text.
    pub fn text_and_board_flag(&self, id: i64) -> Result<Option<(String, bool)>, StoreError> {
        let conn = self.conn.lock().unwrap();
        let row: Option<(Option<String>, bool)> = conn
            .query_row(
                "SELECT text, EXISTS(SELECT 1 FROM board_items WHERE item_id = ?1) FROM items WHERE id = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        Ok(row.and_then(|(t, on_board)| t.map(|t| (t, on_board))))
    }

    pub fn item_detail(&self, id: i64) -> Result<Option<ItemDetail>, StoreError> {
        let conn = self.conn.lock().unwrap();
        let Some(summary) = load_summary(&conn, id)? else {
            return Ok(None);
        };
        let text: Option<String> =
            conn.query_row("SELECT text FROM items WHERE id = ?1", [id], |r| r.get(0))?;
        type OcrCols = (Option<String>, String, Option<String>);
        let ocr: Option<OcrCols> = conn
            .query_row("SELECT text, status, words_json FROM ocr WHERE item_id = ?1", [id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .optional()?;
        let (ocr_text, ocr_status, ocr_words) = match ocr {
            Some((t, s, w)) => {
                // An unreadable column reads as "not scanned" here (no boxes are drawn). The
                // backfill only selects `words_json IS NULL`, so it does not redo such a row.
                (t, Some(s), w.and_then(|j| serde_json::from_str::<Vec<OcrWordBox>>(&j).ok()))
            }
            None => (None, None, None),
        };
        Ok(Some(ItemDetail { summary, text, ocr_text, ocr_status, ocr_words }))
    }

    pub fn payload(&self, id: i64) -> Result<Option<Payload>, StoreError> {
        let conn = self.conn.lock().unwrap();
        type Row = (Option<String>, Option<Vec<u8>>, Option<String>);
        let row: Option<Row> = conn
            .query_row("SELECT text, image, meta_json FROM items WHERE id = ?1", [id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .optional()?;
        Ok(row.and_then(|(text, image, meta)| match (text, image) {
            (Some(t), _) => Some(Payload::Text(t)),
            (None, Some(png)) => {
                let v: serde_json::Value = serde_json::from_str(meta.as_deref()?).ok()?;
                Some(Payload::Image {
                    png,
                    width: v.get("w")?.as_u64()? as u32,
                    height: v.get("h")?.as_u64()? as u32,
                })
            }
            _ => None,
        }))
    }

    pub fn thumb_png(&self, id: i64) -> Result<Option<Vec<u8>>, StoreError> {
        let conn = self.conn.lock().unwrap();
        let v: Option<Option<Vec<u8>>> = conn
            .query_row("SELECT thumb FROM items WHERE id = ?1", [id], |r| r.get(0))
            .optional()?;
        Ok(v.flatten())
    }

    pub fn favicon_png(&self, id: i64) -> Result<Option<Vec<u8>>, StoreError> {
        let conn = self.conn.lock().unwrap();
        let v: Option<Option<Vec<u8>>> = conn
            .query_row("SELECT favicon FROM link_meta WHERE item_id = ?1", [id], |r| r.get(0))
            .optional()?;
        Ok(v.flatten())
    }

    pub fn record_paste(&self, id: i64, now_ms: i64) -> Result<(), StoreError> {
        let conn = self.conn.lock().unwrap();
        let cur: Option<(f64, Option<i64>)> = conn
            .query_row("SELECT frecency, frecency_updated_at FROM items WHERE id = ?1", [id], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()?;
        let Some((score, at)) = cur else { return Ok(()) };
        conn.execute(
            "UPDATE items SET use_count = use_count + 1, last_used_at = ?1,
                              frecency = ?2, frecency_updated_at = ?1 WHERE id = ?3",
            params![now_ms, frecency::bump(score, at, now_ms), id],
        )?;
        Ok(())
    }

    pub fn delete_item(&self, id: i64) -> Result<(), StoreError> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        delete_ids(&tx, &[id])?;
        tx.commit()?;
        Ok(())
    }

    /// Deletes every item that is not on a board; returns how many were removed.
    pub fn clear_history(&self) -> Result<usize, StoreError> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        let ids = ids_of(&tx, &format!("SELECT id FROM items WHERE {NOT_ON_BOARD}"), [])?;
        delete_ids(&tx, &ids)?;
        tx.commit()?;
        Ok(ids.len())
    }

    /// Retention: drops non-board items older than `max_age_days`, then keeps only the
    /// newest `max_items` non-board items. Board items are never pruned.
    pub fn prune(
        &self,
        max_items: Option<u32>,
        max_age_days: Option<u32>,
        now_ms: i64,
    ) -> Result<usize, StoreError> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        let mut removed = 0;
        if let Some(days) = max_age_days {
            let cutoff = now_ms - i64::from(days) * DAY_MS;
            let ids = ids_of(
                &tx,
                &format!("SELECT id FROM items WHERE last_copied_at < ?1 AND {NOT_ON_BOARD}"),
                [cutoff],
            )?;
            delete_ids(&tx, &ids)?;
            removed += ids.len();
        }
        if let Some(max) = max_items {
            let ids = ids_of(
                &tx,
                &format!(
                    "SELECT id FROM items WHERE {NOT_ON_BOARD}
                     ORDER BY last_copied_at DESC, id DESC LIMIT -1 OFFSET ?1"
                ),
                [i64::from(max)],
            )?;
            delete_ids(&tx, &ids)?;
            removed += ids.len();
        }
        tx.commit()?;
        Ok(removed)
    }
}

const HAS_EXPIRY: &str = "json_extract(meta_json, '$.expires_at') IS NOT NULL";

/// Drops `expires_at` from an item (a board item never expires).
pub(super) fn clear_expiry(conn: &Connection, id: i64) -> rusqlite::Result<()> {
    conn.execute(
        &format!("UPDATE items SET meta_json = json_remove(meta_json, '$.expires_at') WHERE id = ?1 AND {HAS_EXPIRY}"),
        [id],
    )?;
    Ok(())
}

impl Store {
    /// The earliest `expires_at` among secrets that are on no board, if any.
    pub fn next_secret_expiry(&self) -> Result<Option<i64>, StoreError> {
        let conn = self.conn.lock().unwrap();
        Ok(conn.query_row(
            &format!(
                "SELECT MIN(json_extract(meta_json, '$.expires_at')) FROM items
                 WHERE json_extract(meta_json, '$.secret') IS NOT NULL AND {HAS_EXPIRY} AND {NOT_ON_BOARD}"
            ),
            [],
            |r| r.get(0),
        )?)
    }

    /// Deletes secrets that are due (`expires_at <= now_ms`) and on no board, exactly as a
    /// normal delete does; returns their ids.
    pub fn delete_expired_secrets(&self, now_ms: i64) -> Result<Vec<i64>, StoreError> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        let ids = ids_of(
            &tx,
            &format!(
                "SELECT id FROM items
                 WHERE json_extract(meta_json, '$.secret') IS NOT NULL
                   AND json_extract(meta_json, '$.expires_at') <= ?1 AND {NOT_ON_BOARD}"
            ),
            [now_ms],
        )?;
        delete_ids(&tx, &ids)?;
        tx.commit()?;
        Ok(ids)
    }

    /// Removes every `expires_at` (the setting was turned off); returns how many items had one.
    pub fn clear_secret_expiries(&self) -> Result<usize, StoreError> {
        let conn = self.conn.lock().unwrap();
        Ok(conn.execute(
            &format!("UPDATE items SET meta_json = json_remove(meta_json, '$.expires_at') WHERE {HAS_EXPIRY}"),
            [],
        )?)
    }

    /// The one-time pass over history from before secrets were detected: marks text that
    /// looks like a secret (`secret` and `"secret_src": "upgrade"`, never `expires_at`) and
    /// empties its search body.
    /// Skips rows already marked, so it is idempotent. Returns how many were marked.
    pub fn mark_existing_secrets(&self) -> Result<usize, StoreError> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        let rows: Vec<(i64, String)> = tx
            .prepare(
                "SELECT id, text FROM items
                 WHERE kind != 'image' AND text IS NOT NULL
                   AND json_extract(meta_json, '$.secret') IS NULL",
            )?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        let mut marked = 0;
        for (id, text) in rows {
            if let Some(kind) = crate::detect::detect_secret(&text) {
                mark_existing_secret(&tx, id, kind, None, SecretSource::Upgrade)?;
                marked += 1;
            }
        }
        tx.commit()?;
        Ok(marked)
    }
}

impl Store {
    /// Compacts the database file (run rarely, off the hot path).
    pub fn vacuum(&self) -> Result<(), StoreError> {
        let conn = self.conn.lock().unwrap();
        conn.execute_batch("VACUUM")?;
        Ok(())
    }
}
