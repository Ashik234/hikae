mod common;

use hikae_lib::store::*;
use rusqlite::Connection;

#[test]
fn fresh_db_is_latest_with_pinned_board() {
    let t = common::temp_store();
    let s = &t.store;
    assert_eq!(s.schema_version().unwrap(), LATEST_VERSION);
    let boards = s.list_boards().unwrap();
    assert_eq!(boards[0].name, "Pinned");
    assert!(boards[0].is_system);
}

#[test]
fn fresh_db_has_pinned_then_snippets() {
    let t = common::temp_store();
    let s = &t.store;
    let boards = s.list_boards().unwrap();
    assert_eq!(boards.len(), 2);
    assert_eq!(boards[0].name, "Pinned");
    assert!(boards[0].is_system && !boards[0].is_snippets);
    assert_eq!(boards[0].position, 0);
    assert_eq!(boards[1].name, "Snippets");
    assert!(boards[1].is_system && boards[1].is_snippets);
    assert_eq!(boards[1].position, 1);
    assert_eq!(s.snippets_board_id().unwrap(), Some(boards[1].id));
}

#[test]
fn wrong_key_is_bad_key() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("hikae.db");
    drop(Store::open(&p, &[1; 32]).unwrap());
    assert!(matches!(Store::open(&p, &[2; 32]), Err(StoreError::BadKey)));
}

#[test]
fn file_is_not_plaintext_sqlite() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("hikae.db");
    drop(Store::open(&p, &[1; 32]).unwrap());
    let head = std::fs::read(&p).unwrap();
    assert!(!head.starts_with(b"SQLite format 3"));
}

#[test]
fn recovers_from_unreadable_key() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("db.key"), b"garbage").unwrap();
    std::fs::write(d.path().join("hikae.db"), b"old").unwrap();
    let (_s, recovered) = open_or_recover(d.path(), 123).unwrap();
    assert!(recovered);
    assert!(d.path().join("hikae.db.unreadable-123").exists());
    assert!(d.path().join("db.key.unreadable-123").exists());
}

fn db_with_user_version(dir: &std::path::Path, key: &[u8; 32], version: i64) {
    let p = dir.join("hikae.db");
    drop(Store::open(&p, key).unwrap());
    let conn = Connection::open(&p).unwrap();
    let hex: String = key.iter().map(|b| format!("{b:02x}")).collect();
    conn.execute_batch(&format!("PRAGMA key = \"x'{hex}'\"; PRAGMA user_version = {version};")).unwrap();
}

#[test]
fn refuses_newer_schema() {
    let d = tempfile::tempdir().unwrap();
    db_with_user_version(d.path(), &[1; 32], LATEST_VERSION + 1);
    let p = d.path().join("hikae.db");
    let before = std::fs::read(&p).unwrap();
    let err = Store::open(&p, &[1; 32]).err().unwrap();
    assert!(matches!(
        err,
        StoreError::NewerSchema { found, supported } if found == LATEST_VERSION + 1 && supported == LATEST_VERSION
    ));
    assert_eq!(std::fs::read(&p).unwrap(), before);
}

#[test]
fn recover_does_not_set_aside_newer_schema() {
    let d = tempfile::tempdir().unwrap();
    // Create the key via open_or_recover, then bump the version with that key.
    drop(open_or_recover(d.path(), 1).unwrap());
    let key = hikae_lib::crypto::load_or_create_key(d.path()).unwrap();
    let conn = Connection::open(d.path().join("hikae.db")).unwrap();
    let hex: String = key.iter().map(|b| format!("{b:02x}")).collect();
    conn.execute_batch(&format!("PRAGMA key = \"x'{hex}'\"; PRAGMA user_version = {};", LATEST_VERSION + 1)).unwrap();
    drop(conn);
    let err = open_or_recover(d.path(), 2).err().unwrap();
    assert!(matches!(err, StoreError::NewerSchema { .. }));
    assert!(d.path().join("hikae.db").exists());
    assert!(d.path().join("db.key").exists());
    let names: Vec<_> = std::fs::read_dir(d.path()).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    assert!(!names.iter().any(|n| n.contains("unreadable")), "{names:?}");
}

#[test]
fn migration_v4_adds_copy_count() {
    use hikae_lib::model::{ItemKind, Payload};
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("hikae.db");
    let key = [3u8; 32];
    let hex: String = key.iter().map(|b| format!("{b:02x}")).collect();
    let note = |s: &str| NewItem {
        kind: ItemKind::Text,
        payload: Payload::Text(s.into()),
        color: None,
        source_app: None,
        secret: None,
    };
    let s = Store::open(&p, &key).unwrap();
    let a = s.insert_or_bump(note("first note"), 1).unwrap().id;
    let b = s.insert_or_bump(note("second note"), 2).unwrap().id;
    drop(s);
    // Take the file back to the V3 layout: no copy_count column, no app_state table.
    let conn = Connection::open(&p).unwrap();
    conn.execute_batch(&format!(
        "PRAGMA key = \"x'{hex}'\";
         ALTER TABLE items DROP COLUMN copy_count;
         DELETE FROM boards WHERE id = (SELECT CAST(value AS INTEGER) FROM app_state WHERE key = 'snippets_board');
         DROP TABLE app_state;
         ALTER TABLE ocr DROP COLUMN qr;
         PRAGMA user_version = 3;"
    ))
    .unwrap();
    drop(conn);

    let s = Store::open(&p, &key).unwrap();
    assert_eq!(s.schema_version().unwrap(), LATEST_VERSION);
    for id in [a, b] {
        assert_eq!(s.item_detail(id).unwrap().unwrap().summary.copy_count, 1);
    }
    drop(s);
    let conn = Connection::open(&p).unwrap();
    conn.execute_batch(&format!("PRAGMA key = \"x'{hex}'\";")).unwrap();
    let tables: i64 = conn
        .query_row("SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = 'app_state'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(tables, 1);
    conn.execute("INSERT INTO app_state(key, value) VALUES ('k', 'v')", []).unwrap();
    assert!(conn.execute("INSERT INTO app_state(key, value) VALUES ('k', 'w')", []).is_err(), "key is unique");
}

#[test]
fn migration_v5_from_a_v4_file_takes_a_backup() {
    use hikae_lib::model::{ItemKind, Payload};
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("hikae.db");
    let key = [4u8; 32];
    let hex: String = key.iter().map(|b| format!("{b:02x}")).collect();
    let s = Store::open(&p, &key).unwrap();
    let note = NewItem {
        kind: ItemKind::Text,
        payload: Payload::Text("board note".into()),
        color: None,
        source_app: None,
        secret: None,
    };
    let id = s.insert_or_bump(note, 1).unwrap().id;
    let work = s.create_board("Work").unwrap().id;
    s.add_to_board(id, work).unwrap();
    drop(s);
    // Take the file back to the V4 layout: no ocr.qr column, no Snippets board or key.
    let conn = Connection::open(&p).unwrap();
    conn.execute_batch(&format!(
        "PRAGMA key = \"x'{hex}'\";
         ALTER TABLE ocr DROP COLUMN qr;
         DELETE FROM boards WHERE id = (SELECT CAST(value AS INTEGER) FROM app_state WHERE key = 'snippets_board');
         DELETE FROM app_state WHERE key = 'snippets_board';
         PRAGMA user_version = 4;"
    ))
    .unwrap();
    drop(conn);
    assert!(!d.path().join("hikae.db.bak-v4").exists());

    let s = Store::open(&p, &key).unwrap();
    assert_eq!(s.schema_version().unwrap(), 5);
    assert!(d.path().join("hikae.db.bak-v4").exists());
    let boards = s.list_boards().unwrap();
    let snippets: Vec<_> = boards.iter().filter(|b| b.is_snippets).collect();
    assert_eq!(snippets.len(), 1);
    assert_eq!(snippets[0].name, "Snippets");
    assert!(snippets[0].is_system);
    assert_eq!(s.snippets_board_id().unwrap(), Some(snippets[0].id));
    assert_eq!(s.board_item_ids(work).unwrap(), vec![id]);
    assert_eq!(s.item_detail(id).unwrap().unwrap().summary.board_ids, vec![work]);
}
