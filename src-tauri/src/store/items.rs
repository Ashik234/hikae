use std::io::Cursor;

use rusqlite::{Connection, OptionalExtension, params};
use sha2::{Digest, Sha256};

use super::{Store, StoreError};
use crate::frecency;
use crate::model::{ItemDetail, ItemKind, ItemSummary, Payload};

pub const MAX_TEXT_BYTES: usize = 1_048_576;
pub const TRUNCATION_MARKER: &str = "\n… [truncated by Hikae]";
const THUMB_SIDE: u32 = 320;
const PREVIEW_CHARS: usize = 500;
const DAY_MS: i64 = 24 * 3600 * 1000;

pub struct NewItem {
    pub kind: ItemKind,
    pub payload: Payload,
    pub color: Option<String>,
    pub source_app: Option<String>,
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

/// text: sha256("t" + text with CRLF folded to LF); image: sha256("i" + w + h + decoded RGBA).
pub fn content_hash(payload: &Payload) -> [u8; 32] {
    let mut h = Sha256::new();
    match payload {
        Payload::Text(t) => {
            h.update(b"t");
            h.update(t.replace("\r\n", "\n").as_bytes());
        }
        Payload::Image { png, .. } => {
            match image::load_from_memory_with_format(png, image::ImageFormat::Png) {
                Ok(img) => {
                    let rgba = img.to_rgba8();
                    h.update(b"i");
                    h.update(rgba.width().to_le_bytes());
                    h.update(rgba.height().to_le_bytes());
                    h.update(rgba.as_raw());
                }
                Err(_) => {
                    // Undecodable PNG: fall back to hashing the raw bytes.
                    h.update(b"I");
                    h.update(png);
                }
            }
        }
    }
    h.finalize().into()
}

/// `meta_json` contract: always all four keys.
fn meta_json(color: Option<&str>, size: Option<(u32, u32)>, truncated: bool) -> String {
    serde_json::json!({
        "color": color,
        "w": size.map(|s| s.0),
        "h": size.map(|s| s.1),
        "truncated": truncated,
    })
    .to_string()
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

fn make_thumb(png: &[u8]) -> Option<Vec<u8>> {
    let img = image::load_from_memory_with_format(png, image::ImageFormat::Png).ok()?;
    let (w, h) = (img.width(), img.height());
    if w == 0 || h == 0 {
        return None;
    }
    // Longest side becomes THUMB_SIDE (aspect preserved).
    let scale = f64::from(THUMB_SIDE) / f64::from(w.max(h));
    let tw = ((f64::from(w) * scale).round() as u32).max(1);
    let th = ((f64::from(h) * scale).round() as u32).max(1);
    let thumb = image::imageops::thumbnail(&img.to_rgba8(), tw, th);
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

const NOT_ON_BOARD: &str = "id NOT IN (SELECT item_id FROM board_items)";

impl Store {
    pub fn insert_or_bump(&self, item: NewItem, now_ms: i64) -> Result<InsertOutcome, StoreError> {
        let hash = content_hash(&item.payload);
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        let existing: Option<(i64, f64, Option<i64>)> = tx
            .query_row(
                "SELECT id, frecency, frecency_updated_at FROM items WHERE hash = ?1",
                [&hash[..]],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        if let Some((id, score, at)) = existing {
            tx.execute(
                "UPDATE items SET last_copied_at = ?1, frecency = ?2, frecency_updated_at = ?1 WHERE id = ?3",
                params![now_ms, frecency::bump(score, at, now_ms), id],
            )?;
            tx.commit()?;
            return Ok(InsertOutcome { id, is_new: false });
        }

        let (text, image, thumb, byte_size, meta, body) = match &item.payload {
            Payload::Text(t) => {
                let (stored, truncated) = truncate_text(t);
                let meta = meta_json(item.color.as_deref(), None, truncated);
                let size = stored.len() as i64;
                (Some(stored.clone()), None, None, size, Some(meta), stored)
            }
            Payload::Image { png, width, height } => {
                let meta = meta_json(item.color.as_deref(), Some((*width, *height)), false);
                (None, Some(png.clone()), make_thumb(png), png.len() as i64, Some(meta), String::new())
            }
        };
        tx.execute(
            "INSERT INTO items(kind, text, image, thumb, hash, byte_size, source_app, created_at,
                               last_copied_at, frecency, frecency_updated_at, meta_json)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8, ?9, ?8, ?10)",
            params![
                kind_str(item.kind),
                text,
                image,
                thumb,
                &hash[..],
                byte_size,
                item.source_app,
                now_ms,
                frecency::bump(0.0, None, now_ms),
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

    pub fn item_detail(&self, id: i64) -> Result<Option<ItemDetail>, StoreError> {
        let conn = self.conn.lock().unwrap();
        type Row = (String, Option<String>, Option<String>, Option<String>, i64, i64, Option<String>);
        let row: Option<Row> = conn
            .query_row(
                "SELECT kind, text, source_app, meta_json, last_copied_at, use_count,
                        (SELECT title FROM link_meta WHERE item_id = items.id)
                 FROM items WHERE id = ?1",
                [id],
                |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?))
                },
            )
            .optional()?;
        let Some((kind, text, source_app, meta, last_copied_at, use_count, title)) = row else {
            return Ok(None);
        };
        let kind = parse_kind(&kind);
        let meta_value = meta.as_deref().and_then(|m| serde_json::from_str::<serde_json::Value>(m).ok());
        let image_size = meta_value
            .as_ref()
            .and_then(|v| Some((v.get("w")?.as_u64()? as u32, v.get("h")?.as_u64()? as u32)));
        let link_text = if kind == ItemKind::Link { text.as_deref() } else { None };
        let domain = link_text
            .and_then(|t| url::Url::parse(t.trim()).ok())
            .and_then(|u| u.host_str().map(str::to_string));
        let has_favicon: bool = conn
            .query_row(
                "SELECT favicon IS NOT NULL FROM link_meta WHERE item_id = ?1",
                [id],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or(false);
        let board_ids = ids_of(
            &conn,
            "SELECT board_id FROM board_items WHERE item_id = ?1 ORDER BY board_id",
            [id],
        )?;
        let color = meta_value
            .as_ref()
            .and_then(|v| v.get("color")?.as_str().map(str::to_string));
        let preview = text.as_deref().unwrap_or("").chars().take(PREVIEW_CHARS).collect();
        Ok(Some(ItemDetail {
            summary: ItemSummary {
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
                board_ids,
            },
            text,
            ocr_text: None,
            ocr_status: None,
        }))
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
