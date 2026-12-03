//! Seeds a test profile for the performance measurements in docs/QA.md.
//!
//! ```text
//! cargo run --release --manifest-path src-tauri/Cargo.toml --example seed -- <profile-dir> [count]
//! ```
//!
//! Writes `count` (default 1000) varied items — links with titles, text, code, JSON,
//! colors, screenshots with OCR text — plus boards and a few pasted items into
//! `<profile-dir>/hikae.db`, and a `settings.json` with the welcome done and autostart off,
//! then prints store-level search timings. Run the app on it with
//! `HIKAE_PROFILE_DIR=<profile-dir>`. It never touches the real profile: the directory is
//! required and must not exist yet or be empty.

use std::path::PathBuf;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use hikae_lib::model::Filter;
use hikae_lib::settings::{self, Settings};
use hikae_lib::store::{SearchQuery, open_or_recover};

#[path = "../tests/common/seed_corpus.rs"]
mod seed_corpus;

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

fn main() {
    let mut args = std::env::args().skip(1);
    let dir = PathBuf::from(args.next().expect("usage: seed <profile-dir> [count]"));
    let count: usize = args.next().map(|c| c.parse().expect("count")).unwrap_or(1000);
    if dir.exists() && std::fs::read_dir(&dir).expect("read dir").next().is_some() {
        panic!("{} is not empty; seed only into a new, empty directory", dir.display());
    }
    std::fs::create_dir_all(&dir).expect("create dir");

    let settings = Settings {
        welcome_done: true,
        autostart: false,
        // Keep every seeded item (the default keeps 1000) and stop the app re-pruning by age.
        max_items: if count > 1000 { None } else { Some(1000) },
        ..Settings::default()
    };
    settings::save(&dir.join("settings.json"), &settings).expect("write settings");

    let (store, _) = open_or_recover(&dir, now_ms()).expect("open store");
    let start = now_ms() - count as i64 * 60_000;
    let t = Instant::now();
    let ids = seed_corpus::seed_items(&store, count, start);
    println!("seeded {count} items in {:?}", t.elapsed());
    seed_corpus::seed_boards_and_pastes(&store, &ids, now_ms());

    for text in ["", "in", "invoice", "github", "東京", "function handle", "#3b", "receipt total"] {
        let q = SearchQuery { text: text.into(), filter: Filter::All, board_id: None, limit: 200 };
        let runs = 20;
        let t = Instant::now();
        let mut hits = 0;
        for _ in 0..runs {
            hits = store.search(&q, now_ms()).expect("search").len();
        }
        println!("search {text:?}: {hits} hits, {:.2} ms avg", t.elapsed().as_secs_f64() * 1000.0 / runs as f64);
    }
}
