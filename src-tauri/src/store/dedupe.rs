//! The one-time cleanup of duplicates revealed by the whitespace-insensitive text key (T4),
//! and the small key/value table that records one-time jobs.

use std::collections::HashMap;

use rusqlite::{OptionalExtension, Transaction, params};

use super::items::{absorb_into, text_hash};
use super::{Store, StoreError};

/// What [`Store::dedupe_pass`] did: expired secrets deleted first, items merged into another
/// (and deleted), and items whose stored hash was rewritten to the new key.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DedupeReport {
    pub expired: usize,
    pub merged: usize,
    pub rehashed: usize,
}

/// Text bytes read under one store lock; a batch ends after the row that reaches it.
const READ_BYTE_BUDGET: usize = 8 * 1024 * 1024;

/// A text item as read at the start of the pass.
struct Read {
    id: i64,
    old: Vec<u8>,
    new: [u8; 32],
}

impl Store {
    pub fn app_state_get(&self, key: &str) -> Result<Option<String>, StoreError> {
        let conn = self.conn.lock().unwrap();
        Ok(conn.query_row("SELECT value FROM app_state WHERE key = ?1", [key], |r| r.get(0)).optional()?)
    }

    pub fn app_state_set(&self, key: &str, value: &str) -> Result<(), StoreError> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO app_state(key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    /// First deletes the secrets already due at `now_ms` ([`Store::delete_expired_secrets`]):
    /// merged with a plain copy, one would become a secret that never expires. Then
    /// recomputes the hash of every text item with [`text_hash`] and merges the items that
    /// now share one into the newest (by `last_copied_at`, then id), which keeps its own
    /// text ([`absorb_into`]). All merges happen before any hash is rewritten, so the UNIQUE
    /// hash never collides. Works in `batch`-sized steps (rows read, groups merged, hashes
    /// rewritten), one transaction each, so the store lock is never held for long.
    ///
    /// Images are skipped (their key is unchanged), and so are truncated texts: their hash is
    /// of the whole copy, not of the stored text. Capture runs meanwhile, so every step
    /// re-checks the row: an item whose hash changed since it was read (collect grew it) is
    /// left alone, and one that another item reached the new hash first is merged with it.
    /// Idempotent: a second run reports nothing.
    pub fn dedupe_pass(&self, batch: usize, now_ms: i64) -> Result<DedupeReport, StoreError> {
        let batch = batch.max(1);
        let expired = self.delete_expired_secrets(now_ms)?.len();
        let mut report = DedupeReport { expired, ..DedupeReport::default() };
        let (items, _) = self.read_text_items(batch, READ_BYTE_BUDGET)?;
        let mut groups: HashMap<[u8; 32], Vec<usize>> = HashMap::new();
        for (i, item) in items.iter().enumerate() {
            groups.entry(item.new).or_default().push(i);
        }
        let mut groups: Vec<Vec<usize>> = groups.into_values().filter(|g| g.len() > 1).collect();
        groups.sort_unstable_by_key(|g| items[g[0]].id);

        for chunk in groups.chunks(batch) {
            let mut conn = self.conn.lock().unwrap();
            let tx = conn.transaction()?;
            for group in chunk {
                let mut members = Vec::with_capacity(group.len());
                for &i in group {
                    let Read { id, old, .. } = &items[i];
                    if let Some((copied, hash)) = copied_and_hash(&tx, *id)?
                        && hash == *old
                    {
                        members.push((*id, copied));
                    }
                }
                report.merged += merge_newest(&tx, &members)?.1;
            }
            tx.commit()?;
        }

        let changed: Vec<&Read> = items.iter().filter(|r| r.old[..] != r.new[..]).collect();
        for chunk in changed.chunks(batch) {
            let mut conn = self.conn.lock().unwrap();
            let tx = conn.transaction()?;
            for Read { id, old, new } in chunk.iter().copied() {
                // Merged away, deleted, or changed since it was read.
                let Some((copied, hash)) = copied_and_hash(&tx, *id)? else { continue };
                if hash != *old {
                    continue;
                }
                let holder: Option<(i64, i64)> = tx
                    .query_row("SELECT id, last_copied_at FROM items WHERE hash = ?1", [&new[..]], |r| {
                        Ok((r.get(0)?, r.get(1)?))
                    })
                    .optional()?;
                if let Some(holder) = holder {
                    let (survivor, merged) = merge_newest(&tx, &[(*id, copied), holder])?;
                    report.merged += merged;
                    if survivor != *id {
                        continue;
                    }
                }
                tx.execute("UPDATE items SET hash = ?1 WHERE id = ?2", params![&new[..], id])?;
                report.rehashed += 1;
            }
            tx.commit()?;
        }
        Ok(report)
    }

    /// Every text item that is not truncated, at most `batch` rows and about `byte_budget`
    /// bytes of text per lock (a batch ends after the row that reaches the budget, so every
    /// batch reads at least one row). Each text is hashed as it is read, so only one is held
    /// at a time (a text can be 1 MB). Returns the items and how many batches read rows.
    fn read_text_items(&self, batch: usize, byte_budget: usize) -> Result<(Vec<Read>, usize), StoreError> {
        let mut out: Vec<Read> = Vec::new();
        let mut after = 0i64;
        let mut batches = 0;
        loop {
            let conn = self.conn.lock().unwrap();
            let mut stmt = conn.prepare(
                "SELECT id, text, hash FROM items
                 WHERE id > ?1 AND kind NOT IN ('image', 'file') AND text IS NOT NULL
                   AND json_extract(meta_json, '$.truncated') IS NOT 1
                 ORDER BY id LIMIT ?2",
            )?;
            let mut rows = stmt.query(params![after, batch as i64])?;
            let mut bytes = 0usize;
            let mut read = 0usize;
            while let Some(r) = rows.next()? {
                let text: String = r.get(1)?;
                bytes = bytes.saturating_add(text.len());
                let item = Read { id: r.get(0)?, new: text_hash(&text), old: r.get(2)? };
                after = item.id;
                out.push(item);
                read += 1;
                if bytes >= byte_budget {
                    break;
                }
            }
            if read == 0 {
                break;
            }
            batches += 1;
        }
        Ok((out, batches))
    }
}

fn copied_and_hash(tx: &Transaction, id: i64) -> rusqlite::Result<Option<(i64, Vec<u8>)>> {
    tx.query_row("SELECT last_copied_at, hash FROM items WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()
}

/// Merges `(id, last_copied_at)` items into the newest of them (ties: the higher id).
/// Returns the survivor and how many were merged into it.
fn merge_newest(tx: &Transaction, members: &[(i64, i64)]) -> Result<(i64, usize), StoreError> {
    let Some(&(survivor, _)) = members.iter().max_by_key(|&&(id, copied)| (copied, id)) else {
        return Ok((0, 0));
    };
    let mut merged = 0;
    for &(id, _) in members {
        if id != survivor {
            absorb_into(tx, survivor, id)?;
            merged += 1;
        }
    }
    Ok((survivor, merged))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ItemKind, Payload};
    use crate::store::items::NewItem;

    fn store_with(texts: &[&str]) -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let s = Store::open(&dir.path().join("hikae.db"), &[7; 32]).unwrap();
        for (i, t) in texts.iter().enumerate() {
            let item = NewItem { kind: ItemKind::Text, payload: Payload::Text((*t).into()), color: None, source_app: None, secret: None };
            s.insert_or_bump(item, i as i64 + 1).unwrap();
        }
        (dir, s)
    }

    #[test]
    fn read_stops_a_batch_at_the_byte_budget() {
        let (_d, s) = store_with(&["aaaa", "bbbb", "cccc", "dddd", "eeee"]);
        let (items, batches) = s.read_text_items(500, 8).unwrap();
        assert_eq!((items.len(), batches), (5, 3));
    }

    #[test]
    fn a_row_over_the_budget_is_read_alone() {
        let (_d, s) = store_with(&["aaaa", "bbbb", "cccc"]);
        let (items, batches) = s.read_text_items(500, 1).unwrap();
        assert_eq!((items.len(), batches), (3, 3));
    }

    #[test]
    fn row_cap_still_applies() {
        let (_d, s) = store_with(&["aaaa", "bbbb", "cccc", "dddd", "eeee"]);
        let (items, batches) = s.read_text_items(2, usize::MAX).unwrap();
        assert_eq!((items.len(), batches), (5, 3));
    }
}
