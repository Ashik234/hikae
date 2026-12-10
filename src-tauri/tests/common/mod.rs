#![allow(dead_code)]
use hikae_lib::store::Store;
use std::time::Duration;
use tempfile::TempDir;

/// Holds the temp dir alive for as long as the store is used.
pub struct TempStore {
    pub dir: TempDir,
    pub store: Store,
}

pub fn temp_store() -> TempStore {
    // Opening can hit a transient error (antivirus, indexer): retry up to 3 times, each on
    // a fresh directory.
    let mut attempt = 1;
    loop {
        let dir = tempfile::tempdir().unwrap();
        match Store::open(&dir.path().join("hikae.db"), &[7; 32]) {
            Ok(store) => return TempStore { dir, store },
            Err(_) if attempt < 3 => {
                attempt += 1;
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(e) => panic!("Store::open failed after {attempt} attempt(s): {e}"),
        }
    }
}

pub mod seed_corpus;
