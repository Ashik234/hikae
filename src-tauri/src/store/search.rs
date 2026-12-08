use std::collections::HashMap;

use rusqlite::types::Value;
use rusqlite::{Connection, params_from_iter};

use super::items::load_summaries;
use super::{Store, StoreError};
use crate::frecency;
use crate::model::{Filter, ItemSummary};

/// FTS candidates per bounded set before Rust-side re-ranking: the newest matches by rowid
/// (FTS5 walks rowid order lazily, so only these rows are read and scored) and the matches
/// among this many most recently copied items (a re-copied old item has an old rowid).
/// Boosted matches are added on top, unbounded.
const CANDIDATE_LIMIT: u32 = 1000;
/// Upper bound on the newest LIKE matches pulled for short queries (normally `limit` is lower).
const LIKE_SCAN_LIMIT: u32 = 1000;
const BOARD_BOOST: f64 = 1.0;
const FRECENCY_CAP: f64 = 5.0;
const FRECENCY_WEIGHT: f64 = 0.2;
const SHELF_MIN_USES: i64 = 3;

pub struct SearchQuery {
    pub text: String,
    pub filter: Filter,
    pub board_id: Option<i64>,
    pub limit: u32,
}

struct Cand {
    id: i64,
    bm25: f64,
    last_copied_at: i64,
    frecency: f64,
    frecency_at: Option<i64>,
    in_board: bool,
}

/// Items that can outrank newer matches: those on any board, and pasted ones (frecency > 0;
/// copies never raise it). Matches among them are fetched outside the candidate caps.
/// Without `INDEXED BY`, SQLite scanned the whole items table here (to feed a UNION merge in
/// rowid order) instead of seeking the few pasted items.
const BOOSTED_IDS: &str = "SELECT item_id FROM board_items
    UNION ALL SELECT id FROM items INDEXED BY idx_items_frecency WHERE frecency > 0";

/// Candidate columns; membership of any board is what earns the rank boost.
const COLS: &str = "i.id, 0.0, i.last_copied_at, i.frecency, i.frecency_updated_at,
    EXISTS(SELECT 1 FROM board_items bi WHERE bi.item_id = i.id)";

fn like_pattern(term: &str) -> String {
    let mut p = String::from("%");
    for c in term.chars() {
        if matches!(c, '%' | '_' | '\\') {
            p.push('\\');
        }
        p.push(c);
    }
    p.push('%');
    p
}

/// Comma-separated integer list for an `IN (...)` clause (ids are i64, so inlining is safe;
/// `IN (SELECT ... json_each)` was measured to scan the whole items table instead of seeking).
pub(crate) fn id_list(ids: impl Iterator<Item = i64>) -> String {
    ids.map(|i| i.to_string()).collect::<Vec<_>>().join(",")
}

fn fts_phrase(term: &str) -> String {
    format!("\"{}\"", term.replace('"', "\"\""))
}

/// SQL conditions (on alias `i`) for the filter and optional board scope.
fn scope_sql(filter: Filter, board_id: Option<i64>) -> String {
    let mut s = String::new();
    match filter {
        Filter::All => {}
        Filter::Links => s.push_str(" AND i.kind = 'link'"),
        Filter::Images => s.push_str(" AND i.kind = 'image'"),
        Filter::Code => s.push_str(" AND i.kind IN ('code', 'json')"),
        Filter::Colors => s.push_str(" AND i.kind = 'color'"),
    }
    if let Some(b) = board_id {
        s.push_str(&format!(" AND i.id IN (SELECT item_id FROM board_items WHERE board_id = {b})"));
    }
    s
}

fn collect(
    conn: &Connection,
    sql: &str,
    params: Vec<Value>,
    out: &mut HashMap<i64, Cand>,
) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map(params_from_iter(params), |r| {
        Ok(Cand {
            id: r.get(0)?,
            bm25: r.get(1)?,
            last_copied_at: r.get(2)?,
            frecency: r.get(3)?,
            frecency_at: r.get(4)?,
            in_board: r.get(5)?,
        })
    })?;
    for c in rows {
        let c = c?;
        match out.get_mut(&c.id) {
            Some(prev) => {
                prev.in_board |= c.in_board;
                prev.bm25 = prev.bm25.min(c.bm25);
            }
            None => {
                out.insert(c.id, c);
            }
        }
    }
    Ok(())
}

impl Store {
    pub fn search(&self, q: &SearchQuery, now_ms: i64) -> Result<Vec<ItemSummary>, StoreError> {
        let conn = self.conn.lock().unwrap();
        let scope = scope_sql(q.filter, q.board_id);
        let terms: Vec<&str> = q.text.split_whitespace().collect();

        if terms.is_empty() {
            let mut stmt = conn.prepare(&format!(
                "SELECT i.id FROM items i WHERE 1 = 1{scope}
                 ORDER BY i.last_copied_at DESC, i.id DESC LIMIT ?1"
            ))?;
            let ids = stmt.query_map([q.limit], |r| r.get::<_, i64>(0))?.collect::<Result<Vec<_>, _>>()?;
            return Ok(load_summaries(&conn, &ids)?);
        }

        let mut cands: HashMap<i64, Cand> = HashMap::new();

        if terms.iter().all(|t| t.chars().count() >= 3) {
            let query = terms.iter().map(|t| fts_phrase(t)).collect::<Vec<_>>().join(" ");
            // Joining items_fts to items inside the MATCH query is ~4x slower than fetching
            // (rowid, bm25) alone and attaching item columns in a second pass. The scope
            // (filter / board) is applied inside the capped query so the cap never hides
            // in-scope matches. bm25 does not depend on which rows a query returns, so scoring
            // the candidate sets separately ranks them as one.
            // `+rowid` keeps the id filters away from FTS5: handed `rowid IN (...)` as an index
            // constraint, it re-runs the MATCH once per id (0.5-1.9 s at 10k items). As plain
            // filters, the matches stream once and bm25 is computed only for rows that pass.
            let scoped = if scope.is_empty() {
                String::new()
            } else {
                format!(" AND +rowid IN (SELECT i.id FROM items i WHERE 1 = 1{scope})")
            };
            let fts = "SELECT rowid, bm25(items_fts) FROM items_fts WHERE items_fts MATCH ?1";
            let recent = format!(
                "SELECT i.id FROM items i WHERE 1 = 1{scope}
                 ORDER BY i.last_copied_at DESC, i.id DESC LIMIT {CANDIDATE_LIMIT}"
            );
            let mut bm: HashMap<i64, f64> = HashMap::new();
            for sql in [
                format!("{fts}{scoped} ORDER BY rowid DESC LIMIT {CANDIDATE_LIMIT}"),
                format!("{fts}{scoped} AND (+rowid IN ({BOOSTED_IDS}) OR +rowid IN ({recent}))"),
            ] {
                let mut stmt = conn.prepare(&sql)?;
                for hit in stmt.query_map([&query], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, f64>(1)?)))? {
                    let (id, score) = hit?;
                    bm.insert(id, score);
                }
            }
            let sql = format!("SELECT {COLS} FROM items i WHERE i.id IN ({})", id_list(bm.keys().copied()));
            let mut found = HashMap::new();
            collect(&conn, &sql, Vec::new(), &mut found)?;
            for (id, mut c) in found {
                c.bm25 = bm[&id];
                cands.insert(id, c);
            }
        } else {
            let mut params = Vec::new();
            let mut conds = String::new();
            for t in &terms {
                params.push(Value::Text(like_pattern(t)));
                conds.push_str(&format!(
                    " AND (i.text LIKE ?{a} ESCAPE '\\' OR lm.title LIKE ?{a} ESCAPE '\\' OR o.text LIKE ?{a} ESCAPE '\\')",
                    a = params.len()
                ));
            }
            let matching = format!(
                "SELECT {COLS} FROM items i
                 LEFT JOIN link_meta lm ON lm.item_id = i.id LEFT JOIN ocr o ON o.item_id = i.id
                 WHERE 1 = 1{conds}{scope} AND json_extract(i.meta_json, '$.secret') IS NULL"
            );
            // Unboosted LIKE matches all score alike (no bm25, boost or frecency), so ranking
            // orders them by recency: the newest `limit` in scope are exactly the ones that can
            // make the cut. Boosted matches can rank higher at any age, so they come separately.
            let newest = q.limit.min(LIKE_SCAN_LIMIT);
            let sql = format!("{matching} ORDER BY i.last_copied_at DESC, i.id DESC LIMIT {newest}");
            collect(&conn, &sql, params.clone(), &mut cands)?;
            collect(&conn, &format!("{matching} AND i.id IN ({BOOSTED_IDS})"), params, &mut cands)?;
        }

        // Items on boards whose name contains any term.
        let mut params = Vec::new();
        let mut any = Vec::new();
        for t in &terms {
            params.push(Value::Text(like_pattern(t)));
            any.push(format!("b.name LIKE ?{} ESCAPE '\\'", params.len()));
        }
        let sql = format!(
            "SELECT DISTINCT {COLS} FROM boards b
             JOIN board_items bi ON bi.board_id = b.id JOIN items i ON i.id = bi.item_id
             WHERE ({}){scope}",
            any.join(" OR ")
        );
        collect(&conn, &sql, params, &mut cands)?;

        let mut ranked: Vec<(f64, Cand)> = cands
            .into_values()
            .map(|c| {
                let f = frecency::decayed(c.frecency, c.frecency_at, now_ms).min(FRECENCY_CAP);
                let boost = if c.in_board { BOARD_BOOST } else { 0.0 };
                (c.bm25 - boost - f * FRECENCY_WEIGHT, c)
            })
            .collect();
        ranked.sort_by(|a, b| {
            a.0.total_cmp(&b.0)
                .then(b.1.last_copied_at.cmp(&a.1.last_copied_at))
                .then(b.1.id.cmp(&a.1.id))
        });
        ranked.truncate(q.limit as usize);
        let ids: Vec<i64> = ranked.into_iter().map(|(_, c)| c.id).collect();
        Ok(load_summaries(&conn, &ids)?)
    }

    /// Top items by decayed frecency that were pasted at least 3 times and are on no board.
    pub fn frequent(&self, limit: u32, now_ms: i64) -> Result<Vec<ItemSummary>, StoreError> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, frecency, frecency_updated_at FROM items
             WHERE use_count >= ?1 AND id NOT IN (SELECT item_id FROM board_items)
               AND json_extract(meta_json, '$.secret') IS NULL",
        )?;
        let mut scored = stmt
            .query_map([SHELF_MIN_USES], |r| {
                let at: Option<i64> = r.get(2)?;
                Ok((r.get::<_, i64>(0)?, frecency::decayed(r.get(1)?, at, now_ms)))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        scored.sort_by(|a, b| b.1.total_cmp(&a.1).then(b.0.cmp(&a.0)));
        scored.truncate(limit as usize);
        let ids: Vec<i64> = scored.into_iter().map(|(id, _)| id).collect();
        Ok(load_summaries(&conn, &ids)?)
    }
}
