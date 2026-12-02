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

use hikae_lib::detect::detect_text;
use hikae_lib::model::{Filter, ItemKind, Payload};
use hikae_lib::settings::{self, Settings};
use hikae_lib::store::{LinkMetaRow, NewItem, OcrRow, SearchQuery, open_or_recover};

const SITES: [(&str, &str); 10] = [
    ("github.com", "tauri-apps/tauri: Build smaller, faster, and more secure apps"),
    ("developer.mozilla.org", "Array.prototype.map() - JavaScript | MDN"),
    ("stackoverflow.com", "How do I return a value from an async function?"),
    ("www.youtube.com", "Rust in 100 Seconds - YouTube"),
    ("en.wikipedia.org", "Clipboard (computing) - Wikipedia"),
    ("docs.rs", "rusqlite - Rust"),
    ("www.figma.com", "Design system – Figma"),
    ("news.ycombinator.com", "Show HN: a clipboard manager | Hacker News"),
    ("learn.microsoft.com", "WebView2 memory usage target level"),
    ("www.notion.so", "Sprint planning notes"),
];
const WORDS: [&str; 16] = [
    "invoice", "meeting", "address", "deploy", "review", "budget", "release", "kanji", "控え", "東京",
    "quarterly", "password-less", "draft", "receipt", "schedule", "feedback",
];

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

fn word(i: usize) -> &'static str {
    WORDS[i % WORDS.len()]
}

/// The text of item `i` (cycles through links, prose, code, JSON and colors).
fn text_for(i: usize) -> String {
    match i % 9 {
        0..=2 => {
            let (host, _) = SITES[i % SITES.len()];
            format!("https://{host}/{}/{i}", word(i))
        }
        3 => format!("{} {} for the {} — note #{i}\nSecond line about {}.", word(i), word(i + 3), word(i + 7), word(i + 5)),
        4 => format!(
            "function handle{i}(event) {{\n  const value = event.target.value;\n  if (!value) {{\n    return null;\n  }}\n  return value.trim();\n}}"
        ),
        5 => format!("{{\n  \"id\": {i},\n  \"name\": \"{}\",\n  \"tags\": [\"{}\", \"{}\"],\n  \"active\": true\n}}", word(i), word(i + 1), word(i + 2)),
        6 => format!("#{:06x}", (i * 2654435761) & 0xff_ffff),
        7 => format!("Short {} {i}", word(i)),
        _ => format!("{} {} {} {} {} {} {}", word(i), word(i + 1), word(i + 2), word(i + 3), word(i + 4), word(i + 5), i),
    }
}

/// A small, unique screenshot-like PNG for item `i`.
fn png_for(i: usize) -> (Vec<u8>, u32, u32) {
    let (w, h) = (320u32, 200u32);
    let img = image::RgbaImage::from_fn(w, h, |x, y| {
        let band = ((y / 20) as usize + i) % 3;
        let v = ((x + y + i as u32) % 255) as u8;
        match band {
            0 => image::Rgba([v, 40, 200, 255]),
            1 => image::Rgba([240, 240, 240, 255]),
            _ => image::Rgba([30, v, (i % 255) as u8, 255]),
        }
    });
    let mut png = Vec::new();
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .expect("encode png");
    (png, w, h)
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
    let mut ids = Vec::with_capacity(count);
    let t = Instant::now();
    for i in 0..count {
        let at = start + i as i64 * 60_000;
        let id = if i % 9 == 8 && i % 2 == 0 {
            let (png, width, height) = png_for(i);
            let item = NewItem {
                kind: ItemKind::Image,
                payload: Payload::Image { png, width, height },
                color: None,
                source_app: Some("SnippingTool.exe".into()),
            };
            let id = store.insert_or_bump(item, at).expect("insert image").id;
            let ocr = OcrRow { text: format!("Invoice #{i} total {} {}", word(i), word(i + 2)), lang: "en-US".into(), status: "ok".into() };
            store.set_ocr(id, ocr, at).expect("ocr");
            id
        } else {
            let text = text_for(i);
            let detected = detect_text(&text);
            let item = NewItem {
                kind: detected.kind,
                payload: Payload::Text(text),
                color: detected.color,
                source_app: Some(["chrome.exe", "Code.exe", "notepad.exe"][i % 3].into()),
            };
            let id = store.insert_or_bump(item, at).expect("insert text").id;
            if detected.kind == ItemKind::Link {
                // Titles already fetched, so the app makes no requests on start.
                let meta = LinkMetaRow { title: Some(SITES[i % SITES.len()].1.into()), favicon_png: None, status: "ok".into() };
                store.set_link_meta(id, meta, at).expect("link meta");
            }
            id
        };
        ids.push(id);
    }
    println!("seeded {count} items in {:?}", t.elapsed());

    let pinned = store.list_boards().expect("boards")[0].id;
    let work = store.create_board("Work").expect("board").id;
    store.create_board("Personal").expect("board");
    for id in ids.iter().rev().step_by(37).take(12) {
        store.add_to_board(*id, if id % 2 == 0 { pinned } else { work }).expect("add to board");
    }
    for id in ids.iter().rev().skip(3).step_by(53).take(10) {
        for _ in 0..4 {
            store.record_paste(*id, now_ms()).expect("paste");
        }
    }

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
