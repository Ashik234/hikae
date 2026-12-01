mod common;

use hikae_lib::store::*;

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
