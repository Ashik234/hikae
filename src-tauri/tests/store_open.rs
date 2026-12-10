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
         DROP TABLE app_state;
         PRAGMA user_version = 3;"
    ))
    .unwrap();
    drop(conn);

    let s = Store::open(&p, &key).unwrap();
    assert_eq!(s.schema_version().unwrap(), 4);
    assert_eq!(LATEST_VERSION, 4);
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
