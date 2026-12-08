//! The `seed` example's corpus, shared with the search performance tests
//! (`examples/seed.rs` includes this file with `#[path]`).
//!
//! Items cycle through links with fetched titles, prose, code, JSON, colors and screenshots
//! with OCR text, over a 16-word vocabulary, so a word like "invoice" is in about a fifth of
//! all items. A few items go on boards and a few are pasted.

use hikae_lib::detect::detect_text;
use hikae_lib::model::{ItemKind, Payload};
use hikae_lib::store::{LinkMetaRow, NewItem, OcrRow, Store};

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

/// Inserts `count` items copied one minute apart from `start_ms`; returns their ids in order.
pub fn seed_items(store: &Store, count: usize, start_ms: i64) -> Vec<i64> {
    let mut ids = Vec::with_capacity(count);
    for i in 0..count {
        let at = start_ms + i as i64 * 60_000;
        let id = if i % 9 == 8 && i % 2 == 0 {
            let (png, width, height) = png_for(i);
            let item = NewItem {
                kind: ItemKind::Image,
                payload: Payload::Image { png, width, height },
                color: None,
                source_app: Some("SnippingTool.exe".into()),
                secret: None,
            };
            let id = store.insert_or_bump(item, at).expect("insert image").id;
            let ocr = OcrRow { text: format!("Invoice #{i} total {} {}", word(i), word(i + 2)), lang: "en-US".into(), status: "ok".into(), words: None };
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
                secret: None,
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
    ids
}

/// Puts 12 of `ids` on the Pinned and Work boards (and creates an empty Personal board), and
/// pastes 10 others four times each at `now_ms`.
pub fn seed_boards_and_pastes(store: &Store, ids: &[i64], now_ms: i64) {
    let pinned = store.list_boards().expect("boards")[0].id;
    let work = store.create_board("Work").expect("board").id;
    store.create_board("Personal").expect("board");
    for id in ids.iter().rev().step_by(37).take(12) {
        store.add_to_board(*id, if id % 2 == 0 { pinned } else { work }).expect("add to board");
    }
    for id in ids.iter().rev().skip(3).step_by(53).take(10) {
        for _ in 0..4 {
            store.record_paste(*id, now_ms).expect("paste");
        }
    }
}
