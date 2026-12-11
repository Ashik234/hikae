//! T4: the one-time cleanup of duplicates that the whitespace-insensitive key reveals in
//! history stored with the old key (`sha256("t" + text with CRLF folded to LF)`).

mod common;

use common::{TempStore, temp_store};
use hikae_lib::store::*;
use sha2::{Digest, Sha256};

const PLAIN_META: &str = r#"{"color":null,"w":null,"h":null,"truncated":false}"#;

fn raw_conn(t: &TempStore) -> rusqlite::Connection {
    let conn = rusqlite::Connection::open(t.dir.path().join("hikae.db")).unwrap();
    conn.execute_batch(&format!("PRAGMA key = \"x'{}'\";", "07".repeat(32))).unwrap();
    conn
}

/// The hash a text item got before T4.
fn old_hash(text: &str) -> Vec<u8> {
    Sha256::digest(format!("t{}", text.replace("\r\n", "\n")).as_bytes()).to_vec()
}

/// A text item written directly, as an older version stored it: old-style hash, one copy,
/// created when it was copied, searchable by its text.
fn seed(t: &TempStore, text: &str, copied: i64) -> i64 {
    seed_meta(t, text, copied, PLAIN_META)
}

fn seed_meta(t: &TempStore, text: &str, copied: i64, meta: &str) -> i64 {
    let conn = raw_conn(t);
    conn.execute(
        "INSERT INTO items(kind, text, hash, byte_size, created_at, last_copied_at, meta_json)
         VALUES ('text', ?1, ?2, ?3, ?4, ?4, ?5)",
        rusqlite::params![text, old_hash(text), text.len() as i64, copied, meta],
    )
    .unwrap();
    let id = conn.last_insert_rowid();
    let secret = meta.contains("\"secret\"");
    let body = if secret { "" } else { text };
    conn.execute("INSERT INTO items_fts(rowid, body, title, ocr) VALUES (?1, ?2, '', '')", rusqlite::params![id, body])
        .unwrap();
    id
}

fn secret_meta(expires_at: Option<i64>) -> String {
    let mut v: serde_json::Value = serde_json::from_str(PLAIN_META).unwrap();
    v["secret"] = serde_json::json!("apiKey");
    if let Some(ms) = expires_at {
        v["expires_at"] = serde_json::json!(ms);
    }
    v.to_string()
}

fn set(t: &TempStore, id: i64, assignment: &str) {
    raw_conn(t).execute(&format!("UPDATE items SET {assignment} WHERE id = ?1"), [id]).unwrap();
}

fn ids(t: &TempStore) -> Vec<i64> {
    let conn = raw_conn(t);
    let mut stmt = conn.prepare("SELECT id FROM items ORDER BY id").unwrap();
    stmt.query_map([], |r| r.get(0)).unwrap().collect::<Result<_, _>>().unwrap()
}

fn hash_of(t: &TempStore, id: i64) -> Vec<u8> {
    raw_conn(t).query_row("SELECT hash FROM items WHERE id = ?1", [id], |r| r.get(0)).unwrap()
}

fn fts_row(t: &TempStore, id: i64) -> (String, String) {
    raw_conn(t)
        .query_row("SELECT body, title FROM items_fts WHERE rowid = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
}

fn pinned_id(s: &Store) -> i64 {
    s.list_boards().unwrap().into_iter().find(|b| b.is_system && !b.is_snippets).unwrap().id
}

/// Everything the pass may touch, as text, for comparing two stores or two runs.
fn dump(t: &TempStore) -> Vec<String> {
    let conn = raw_conn(t);
    let mut out = Vec::new();
    let mut stmt = conn
        .prepare(
            "SELECT id, kind, text, hex(hash), copy_count, use_count, last_used_at, created_at,
                    last_copied_at, meta_json, frecency
             FROM items ORDER BY id",
        )
        .unwrap();
    let rows = stmt
        .query_map([], |r| {
            Ok(format!(
                "{:?}",
                (
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<String>>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, i64>(4)?,
                    r.get::<_, i64>(5)?,
                    r.get::<_, Option<i64>>(6)?,
                    r.get::<_, i64>(7)?,
                    r.get::<_, i64>(8)?,
                    r.get::<_, Option<String>>(9)?,
                    r.get::<_, f64>(10)?,
                )
            ))
        })
        .unwrap();
    out.extend(rows.map(Result::unwrap));
    let mut stmt = conn.prepare("SELECT board_id, item_id FROM board_items ORDER BY board_id, item_id").unwrap();
    let rows = stmt.query_map([], |r| Ok(format!("board {:?}", (r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))).unwrap();
    out.extend(rows.map(Result::unwrap));
    let mut stmt = conn.prepare("SELECT rowid, body, title FROM items_fts ORDER BY rowid").unwrap();
    let rows = stmt
        .query_map([], |r| {
            Ok(format!("fts {:?}", (r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))
        })
        .unwrap();
    out.extend(rows.map(Result::unwrap));
    out
}

#[test]
fn merges_whitespace_duplicates() {
    let t = temp_store();
    let s = &t.store;
    let a = seed(&t, "a", 10);
    let newest = seed(&t, "a\n", 30);
    let c = seed(&t, " a ", 20);
    let other = seed(&t, "b", 15);
    set(&t, a, "copy_count = 2, use_count = 1, last_used_at = 50, created_at = 5");
    set(&t, newest, "copy_count = 1, use_count = 2, last_used_at = NULL, created_at = 25");
    set(&t, c, "copy_count = 4, use_count = 3, last_used_at = 40, created_at = 15");

    let report = s.dedupe_pass(500, 0).unwrap();

    assert_eq!(report.merged, 2);
    assert_eq!(ids(&t), vec![newest, other]);
    let d = s.item_detail(newest).unwrap().unwrap();
    assert_eq!(d.text.as_deref(), Some("a\n"), "the newest keeps its own text");
    assert_eq!(d.summary.copy_count, 7);
    assert_eq!(d.summary.use_count, 6);
    assert_eq!(d.summary.last_copied_at, 30);
    let (last_used, created): (Option<i64>, i64) = raw_conn(&t)
        .query_row("SELECT last_used_at, created_at FROM items WHERE id = ?1", [newest], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap();
    assert_eq!((last_used, created), (Some(50), 5));
    assert_eq!(hash_of(&t, newest), text_hash("a\n").to_vec());
    assert_eq!(fts_row(&t, newest).0, "a\n");
    // A new copy of any variant now lands on the survivor.
    let hit = s
        .insert_or_bump(
            NewItem {
                kind: hikae_lib::model::ItemKind::Text,
                payload: hikae_lib::model::Payload::Text("  a".into()),
                color: None,
                source_app: None,
                secret: None,
            },
            40,
        )
        .unwrap();
    assert_eq!((hit.id, hit.is_new), (newest, false));
}

#[test]
fn merge_moves_boards() {
    let t = temp_store();
    let s = &t.store;
    let a = seed(&t, "x", 1);
    let b = seed(&t, "x\n", 2);
    let survivor = seed(&t, "x ", 3);
    let work = s.create_board("Work").unwrap().id;
    let pinned = pinned_id(s);
    s.add_to_board(a, work).unwrap();
    s.add_to_board(b, work).unwrap();
    s.add_to_board(a, pinned).unwrap();

    assert_eq!(s.dedupe_pass(500, 0).unwrap().merged, 2);

    assert_eq!(ids(&t), vec![survivor]);
    assert_eq!(s.board_item_ids(work).unwrap(), vec![survivor]);
    assert_eq!(s.board_item_ids(pinned).unwrap(), vec![survivor]);
    let memberships: i64 = raw_conn(&t)
        .query_row("SELECT count(*) FROM board_items WHERE item_id = ?1", [survivor], |r| r.get(0))
        .unwrap();
    assert_eq!(memberships, 2, "one membership per board, no duplicates");
}

#[test]
fn merge_keeps_secret() {
    let t = temp_store();
    let s = &t.store;
    // A merged secret that never expires: the plain survivor becomes that secret, unsearchable.
    let kept = seed_meta(&t, "alpha note", 1, &secret_meta(None));
    let survivor = seed(&t, "alpha note\n", 2);
    // Only secrets with expiries: the latest expiry is kept.
    let e1 = seed_meta(&t, " beta note", 1, &secret_meta(Some(100)));
    let e2 = seed_meta(&t, "beta note", 2, &secret_meta(Some(300)));
    let e3 = seed_meta(&t, "beta note\n", 3, &secret_meta(Some(200)));
    // A secret with an expiry merged into a plain item: a plain item never expires.
    let g1 = seed_meta(&t, "gamma note", 1, &secret_meta(Some(100)));
    let g2 = seed(&t, "gamma note ", 2);

    assert_eq!(s.dedupe_pass(500, 0).unwrap().merged, 1 + 2 + 1);

    assert_eq!(ids(&t), vec![survivor, e3, g2]);
    let sum = s.item_detail(survivor).unwrap().unwrap().summary;
    assert!(sum.secret.is_some());
    assert_eq!(sum.expires_at, None);
    assert_eq!(fts_row(&t, survivor), (String::new(), String::new()));
    let sum = s.item_detail(e3).unwrap().unwrap().summary;
    assert!(sum.secret.is_some());
    assert_eq!(sum.expires_at, Some(300));
    let sum = s.item_detail(g2).unwrap().unwrap().summary;
    assert!(sum.secret.is_some());
    assert_eq!(sum.expires_at, None);
    assert_eq!(fts_row(&t, g2), (String::new(), String::new()));
    for gone in [kept, e1, e2, g1] {
        assert!(s.item_detail(gone).unwrap().is_none());
    }
}

#[test]
fn rehashes_non_colliding() {
    let t = temp_store();
    let s = &t.store;
    let b = seed(&t, "b\n", 1);
    let c = seed(&t, "c", 2);
    let report = s.dedupe_pass(500, 0).unwrap();
    assert_eq!(report, DedupeReport { expired: 0, merged: 0, rehashed: 1 });
    assert_eq!(hash_of(&t, b), text_hash("b\n").to_vec());
    assert_eq!(hash_of(&t, c), text_hash("c").to_vec(), "already the new key");
    assert_eq!(s.item_detail(b).unwrap().unwrap().text.as_deref(), Some("b\n"), "text unchanged");
}

#[test]
fn images_untouched() {
    let t = temp_store();
    let s = &t.store;
    let conn = raw_conn(&t);
    conn.execute(
        "INSERT INTO items(kind, text, image, hash, byte_size, created_at, last_copied_at, meta_json)
         VALUES ('image', NULL, x'89504e47', x'a1b2c3', 4, 1, 1, ?1)",
        [PLAIN_META],
    )
    .unwrap();
    let img = conn.last_insert_rowid();
    conn.execute("INSERT INTO items_fts(rowid, body, title, ocr) VALUES (?1, '', '', '')", [img]).unwrap();
    drop(conn);
    assert_eq!(s.dedupe_pass(500, 0).unwrap(), DedupeReport { expired: 0, merged: 0, rehashed: 0 });
    assert_eq!(hash_of(&t, img), vec![0xa1, 0xb2, 0xc3]);
}

/// A truncated item's stored text is not what its hash was computed from (the hash is of the
/// whole copy), so its key cannot be recomputed: it is left as it is.
#[test]
fn truncated_untouched() {
    let t = temp_store();
    let s = &t.store;
    let truncated = r#"{"color":null,"w":null,"h":null,"truncated":true}"#;
    let big = seed_meta(&t, "big\n", 1, truncated);
    let plain = seed(&t, "big", 2);
    assert_eq!(s.dedupe_pass(500, 0).unwrap(), DedupeReport { expired: 0, merged: 0, rehashed: 0 });
    assert_eq!(ids(&t), vec![big, plain]);
    assert_eq!(hash_of(&t, big), old_hash("big\n"));
}

/// The new hash is already held by an item the pass did not read (here a truncated row; in
/// use, a copy captured while the pass runs): merged into the newer one, never a UNIQUE error.
#[test]
fn rehash_onto_a_held_hash_merges() {
    let t = temp_store();
    let s = &t.store;
    let truncated = r#"{"color":null,"w":null,"h":null,"truncated":true}"#;
    let holder = seed_meta(&t, "zeta", 5, truncated);
    set(&t, holder, &format!("hash = x'{}'", hex(&text_hash("zeta note"))));
    let older = seed(&t, "zeta note\n", 1);
    let work = s.create_board("Work").unwrap().id;
    s.add_to_board(older, work).unwrap();
    assert_eq!(s.dedupe_pass(500, 0).unwrap(), DedupeReport { expired: 0, merged: 1, rehashed: 0 });
    assert_eq!(ids(&t), vec![holder]);
    assert_eq!(s.board_item_ids(work).unwrap(), vec![holder]);
    assert_eq!(s.item_detail(holder).unwrap().unwrap().summary.copy_count, 2);

    // The other way round: the pass's item is the newer one, so it survives with the new hash.
    let t = temp_store();
    let s = &t.store;
    let holder = seed_meta(&t, "eta", 1, truncated);
    set(&t, holder, &format!("hash = x'{}'", hex(&text_hash("eta note"))));
    let newer = seed(&t, "eta note\n", 5);
    assert_eq!(s.dedupe_pass(500, 0).unwrap(), DedupeReport { expired: 0, merged: 1, rehashed: 1 });
    assert_eq!(ids(&t), vec![newer]);
    assert_eq!(hash_of(&t, newer), text_hash("eta note").to_vec());
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn seed_mix(t: &TempStore) {
    let s = &t.store;
    let work = s.create_board("Work").unwrap().id;
    let mut at = 0;
    for g in 0..7 {
        let base = format!("group {g}");
        for (i, variant) in [format!("{base}\n"), format!(" {base}"), format!("{base}\r\n\r\n"), base.clone()]
            .into_iter()
            .enumerate()
            .take(2 + g % 3)
        {
            at += 1;
            // Out of id order on purpose: the newest is not always the last inserted.
            let copied = if i == 0 { 1000 + at } else { at };
            let id = seed(t, &variant, copied);
            set(t, id, &format!("use_count = {i}, copy_count = {}", g + 1));
            if i == 1 {
                s.add_to_board(id, work).unwrap();
            }
        }
        at += 1;
        seed(t, &format!("single {g}\n"), at);
    }
    let conn = raw_conn(t);
    conn.execute(
        "INSERT INTO items(kind, text, image, hash, byte_size, created_at, last_copied_at, meta_json)
         VALUES ('image', NULL, x'00', x'ee', 1, 1, 1, ?1)",
        [PLAIN_META],
    )
    .unwrap();
    let img = conn.last_insert_rowid();
    conn.execute("INSERT INTO items_fts(rowid, body, title, ocr) VALUES (?1, '', '', '')", [img]).unwrap();
}

#[test]
fn idempotent() {
    let t = temp_store();
    seed_mix(&t);
    let first = t.store.dedupe_pass(500, 0).unwrap();
    assert!(first.merged > 0 && first.rehashed > 0);
    let after_first = dump(&t);
    assert_eq!(t.store.dedupe_pass(500, 0).unwrap(), DedupeReport { expired: 0, merged: 0, rehashed: 0 });
    assert_eq!(dump(&t), after_first);
}

#[test]
fn batches_small() {
    let small = temp_store();
    let large = temp_store();
    seed_mix(&small);
    seed_mix(&large);
    let small_report = small.store.dedupe_pass(2, 0).unwrap();
    let large_report = large.store.dedupe_pass(500, 0).unwrap();
    assert_eq!(small_report, large_report);
    // 7 groups of 2, 3, 4, 2, 3, 4, 2 items.
    assert_eq!(small_report.merged, 1 + 2 + 3 + 1 + 2 + 3 + 1);
    assert_eq!(dump(&small), dump(&large));
}

#[test]
fn app_state_roundtrip() {
    let t = temp_store();
    let s = &t.store;
    assert_eq!(s.app_state_get("dedupe_v1").unwrap(), None);
    s.app_state_set("dedupe_v1", "done").unwrap();
    assert_eq!(s.app_state_get("dedupe_v1").unwrap().as_deref(), Some("done"));
    s.app_state_set("dedupe_v1", "again").unwrap();
    assert_eq!(s.app_state_get("dedupe_v1").unwrap().as_deref(), Some("again"));
}

/// An expired secret is deleted before anything is merged: merged with a plain copy it would
/// become a secret that never expires (a plain item counts as never expiring).
#[test]
fn expired_secret_is_swept_before_the_merge() {
    let t = temp_store();
    let s = &t.store;
    let expired = seed_meta(&t, "delta note", 1, &secret_meta(Some(100)));
    let plain = seed(&t, "delta note\n", 2);
    let plain_before = dump(&t).into_iter().find(|r| r.starts_with(&format!("({plain},"))).unwrap();

    let report = s.dedupe_pass(500, 1000).unwrap();

    assert_eq!(report, DedupeReport { expired: 1, merged: 0, rehashed: 1 }, "nothing left to merge with");
    assert_eq!(ids(&t), vec![plain]);
    assert!(s.item_detail(expired).unwrap().is_none());
    let sum = s.item_detail(plain).unwrap().unwrap().summary;
    assert_eq!((sum.secret.is_some(), sum.expires_at, sum.copy_count), (false, None, 1));
    assert_eq!(fts_row(&t, plain).0, "delta note\n", "still searchable");
    // Only its hash moved to the new key.
    assert_eq!(hash_of(&t, plain), text_hash("delta note\n").to_vec());
    let plain_after = dump(&t).into_iter().find(|r| r.starts_with(&format!("({plain},"))).unwrap();
    assert_eq!(plain_after.replace(&hex(&text_hash("delta note\n")).to_uppercase(), "H"),
               plain_before.replace(&hex(&old_hash("delta note\n")).to_uppercase(), "H"));
}

/// A pass cut short (quit, error) and run again ends exactly where one clean run does.
#[test]
fn rerun_after_a_cut_short_pass_matches_a_clean_run() {
    let clean = temp_store();
    seed_mix(&clean);
    clean.store.dedupe_pass(500, 0).unwrap();
    let want = dump(&clean);

    // Cut in the merge phase: group 0 merged (its chunk committed), the other groups not,
    // and no hash rewritten. The pass is made to see only group 0 by hiding every other text
    // row behind the truncated flag it skips, which is then put back.
    let cut = temp_store();
    seed_mix(&cut);
    let hidden = r#"{"color":null,"w":null,"h":null,"truncated":true}"#;
    let conn = raw_conn(&cut);
    conn.execute("UPDATE items SET meta_json = ?1 WHERE kind = 'text' AND text NOT LIKE '%group 0%'", [hidden])
        .unwrap();
    assert!(cut.store.dedupe_pass(500, 0).unwrap().merged > 0);
    conn.execute("UPDATE items SET meta_json = ?1 WHERE meta_json = ?2", [PLAIN_META, hidden]).unwrap();
    let mut stmt = conn.prepare("SELECT id, text FROM items WHERE text LIKE '%group 0%'").unwrap();
    let group0: Vec<(i64, String)> =
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().collect::<Result<_, _>>().unwrap();
    assert_eq!(group0.len(), 1, "group 0 merged into one survivor");
    // ...whose hash was not rewritten yet.
    set(&cut, group0[0].0, &format!("hash = x'{}'", hex(&old_hash(&group0[0].1))));
    drop(stmt);
    drop(conn);
    assert_ne!(dump(&cut), want);
    cut.store.dedupe_pass(500, 0).unwrap();
    assert_eq!(dump(&cut), want, "cut in the merge phase");

    // Cut in the rehash phase: every group merged, only some hashes rewritten.
    let cut = temp_store();
    seed_mix(&cut);
    cut.store.dedupe_pass(500, 0).unwrap();
    let conn = raw_conn(&cut);
    let mut stmt = conn.prepare("SELECT id, text FROM items WHERE kind = 'text' ORDER BY id").unwrap();
    let texts: Vec<(i64, String)> =
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().collect::<Result<_, _>>().unwrap();
    let reverted: Vec<&(i64, String)> =
        texts.iter().filter(|(_, text)| old_hash(text) != text_hash(text).to_vec()).step_by(2).collect();
    assert!(reverted.len() > 1);
    for (id, text) in reverted {
        set(&cut, *id, &format!("hash = x'{}'", hex(&old_hash(text))));
    }
    drop(stmt);
    drop(conn);
    assert_ne!(dump(&cut), want);
    cut.store.dedupe_pass(500, 0).unwrap();
    assert_eq!(dump(&cut), want, "cut in the rehash phase");
}

#[test]
fn file_items_untouched() {
    let t = temp_store();
    let s = &t.store;
    let list = vec![std::path::PathBuf::from(r"C:\Docs\a.txt"), std::path::PathBuf::from(r"C:\Docs\b.txt")];
    let item = NewItem {
        kind: hikae_lib::model::ItemKind::File,
        payload: hikae_lib::model::Payload::Files(list),
        color: None,
        source_app: None,
        secret: None,
    };
    let id = s.insert_or_bump(item, 1).unwrap().id;
    let before = hash_of(&t, id);
    assert_eq!(s.dedupe_pass(500, 0).unwrap(), DedupeReport { expired: 0, merged: 0, rehashed: 0 });
    assert_eq!(hash_of(&t, id), before);
}
