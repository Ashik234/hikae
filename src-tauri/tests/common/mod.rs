#![allow(dead_code)]
use hikae_lib::store::{Store, StoreError};
use std::time::Duration;
use tempfile::TempDir;

/// Holds the temp dir alive for as long as the store is used.
pub struct TempStore {
    pub dir: TempDir,
    pub store: Store,
}

pub fn temp_store() -> TempStore {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("hikae.db");
    // Opening can hit a transient I/O error (antivirus, indexer): retry up to 3 times.
    let mut attempt = 1;
    let store = loop {
        match Store::open(&path, &[7; 32]) {
            Ok(s) => break s,
            Err(StoreError::Io(_)) if attempt < 3 => {
                attempt += 1;
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(e) => panic!("Store::open failed after {attempt} attempt(s): {e}"),
        }
    };
    TempStore { dir, store }
}

pub mod seed_corpus;
