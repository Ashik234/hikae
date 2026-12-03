#![allow(dead_code)]
use hikae_lib::store::Store;
use tempfile::TempDir;

/// Holds the temp dir alive for as long as the store is used.
pub struct TempStore {
    pub dir: TempDir,
    pub store: Store,
}

pub fn temp_store() -> TempStore {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("hikae.db"), &[7; 32]).unwrap();
    TempStore { dir, store }
}

pub mod seed_corpus;
