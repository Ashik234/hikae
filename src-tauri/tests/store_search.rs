mod common;

use common::{TempStore, temp_store};
use hikae_lib::model::{Filter, ItemKind, ItemSummary, Payload};
use hikae_lib::store::*;

const DAY: i64 = 24 * 3600 * 1000;

fn item(kind: ItemKind, s: &str) -> NewItem {
    NewItem { kind, payload: Payload::Text(s.into()), color: None, source_app: None, secret: None }
}

fn text(s: &str) -> NewItem {
    item(ItemKind::Text, s)
}

fn q(s: &str) -> SearchQuery {
    SearchQuery { text: s.into(), filter: Filter::All, board_id: None, limit: 50 }
}

fn previews(v: &[ItemSummary]) -> Vec<&str> {
    v.iter().map(|i| i.preview.as_str()).collect()
}

fn png(w: u32, h: u32) -> Payload {
    let img = image::RgbaImage::from_pixel(w, h, image::Rgba([1, 2, 3, 255]));
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).unwrap();
    Payload::Image { png: out.into_inner(), width: w, height: h }
}

fn found(t: &TempStore, text_q: &str, id: i64) -> bool {
    t.store.search(&q(text_q), 10).unwrap().iter().any(|i| i.id == id)
}

#[test]
fn search_finds_substring_in_text_title_and_ocr() {
    let t = temp_store();
    let s = &t.store;
    let a = s.insert_or_bump(text("learn about tauri apps"), 1).unwrap().id;
    let l = s.insert_or_bump(item(ItemKind::Link, "https://github.com/x/y"), 2).unwrap().id;
    let i = s
        .insert_or_bump(NewItem { kind: ItemKind::Image, payload: png(4, 4), color: None, source_app: None, secret: None }, 3)
        .unwrap()
        .id;
    s.set_link_meta(
        l,
        LinkMetaRow { title: Some("GitHub – Tauri".into()), favicon_png: Some(vec![1]), status: "ok".into() },
        4,
    )
    .unwrap();
    s.set_ocr(i, OcrRow { text: "Invoice #42".into(), lang: "en".into(), status: "ok".into(), words: None }, 5)
        .unwrap();
    assert!(found(&t, "tauri", a));
    assert!(found(&t, "tauri", l));
    assert!(found(&t, "invoice", i));
    assert!(found(&t, "#42", i));
    // summaries carry the new metadata
    let r = s.search(&q("invoice"), 10).unwrap();
    assert_eq!(r[0].preview, "Invoice #42");
    let d = s.item_detail(l).unwrap().unwrap();
    assert_eq!(d.summary.title.as_deref(), Some("GitHub – Tauri"));
    assert!(d.summary.has_favicon);
    let d = s.item_detail(i).unwrap().unwrap();
    assert_eq!(d.ocr_text.as_deref(), Some("Invoice #42"));
    assert_eq!(d.ocr_status.as_deref(), Some("ok"));
}

#[test]
fn search_treats_fts_syntax_literally() {
    let t = temp_store();
    let s = &t.store;
    for q_ in ["\"", "a*", "-x", "col:val", "(paren", "AND", "NEAR", "🙂", "控え"] {
        s.search(&q(q_), 0).unwrap();
    }
    s.insert_or_bump(text("key:value pair"), 1).unwrap();
    assert_eq!(s.search(&q("key:value"), 2).unwrap().len(), 1);
    assert_eq!(s.search(&q("\"key"), 2).unwrap().len(), 0);
}

#[test]
fn search_short_query_uses_like() {
    let t = temp_store();
    let s = &t.store;
    s.insert_or_bump(text("ab cd"), 1).unwrap();
    s.insert_or_bump(text("100% sure"), 2).unwrap();
    assert_eq!(s.search(&q("ab"), 3).unwrap().len(), 1);
    assert!(s.search(&q("zz"), 3).unwrap().is_empty());
    // LIKE wildcards are literal
    assert_eq!(previews(&s.search(&q("%"), 3).unwrap()), ["100% sure"]);
    assert!(s.search(&q("_"), 3).unwrap().is_empty());
}

#[test]
fn search_japanese_substring() {
    let t = temp_store();
    let s = &t.store;
    s.insert_or_bump(text("控えを取る"), 1).unwrap();
    assert_eq!(s.search(&q("控え"), 2).unwrap().len(), 1);
    assert_eq!(s.search(&q("控えを"), 2).unwrap().len(), 1);
}

#[test]
fn filter_code_includes_json() {
    let t = temp_store();
    let s = &t.store;
    s.insert_or_bump(item(ItemKind::Code, "fn main() {}"), 1).unwrap();
    s.insert_or_bump(item(ItemKind::Json, "{\"a\": 1}"), 2).unwrap();
    s.insert_or_bump(text("plain"), 3).unwrap();
    let r = s.search(&SearchQuery { filter: Filter::Code, ..q("") }, 4).unwrap();
    assert_eq!(r.len(), 2);
    let r = s.search(&SearchQuery { filter: Filter::Links, ..q("") }, 4).unwrap();
    assert!(r.is_empty());
}

#[test]
fn board_name_matches_items() {
    let t = temp_store();
    let s = &t.store;
    let foo = s.insert_or_bump(text("foo"), 1).unwrap().id;
    s.insert_or_bump(text("bar"), 2).unwrap();
    let b = s.create_board("Work").unwrap();
    s.add_to_board(foo, b.id).unwrap();
    assert_eq!(previews(&s.search(&q("work"), 3).unwrap()), ["foo"]);
    // board scope
    let r = s.search(&SearchQuery { board_id: Some(b.id), ..q("") }, 3).unwrap();
    assert_eq!(previews(&r), ["foo"]);
}

#[test]
fn empty_query_is_recency_ordered() {
    let t = temp_store();
    let s = &t.store;
    s.insert_or_bump(text("old"), 1).unwrap();
    s.insert_or_bump(text("new"), 3).unwrap();
    s.insert_or_bump(text("mid"), 2).unwrap();
    assert_eq!(previews(&s.search(&q("  "), 4).unwrap()), ["new", "mid", "old"]);
    assert_eq!(s.search(&SearchQuery { limit: 2, ..q("") }, 4).unwrap().len(), 2);
}

#[test]
fn frecency_and_recency_break_ties() {
    let t = temp_store();
    let s = &t.store;
    let a = s.insert_or_bump(text("report alpha"), 1).unwrap().id;
    s.insert_or_bump(text("report beta"), 2).unwrap();
    for n in 0..4 {
        s.record_paste(a, 3 + n).unwrap();
    }
    // identical bm25 shape; the frequently pasted one wins
    assert_eq!(s.search(&q("report"), 10).unwrap()[0].id, a);
}

#[test]
fn board_membership_boosts_rank() {
    let t = temp_store();
    let s = &t.store;
    // Identical text apart from a digit, so bm25 and frecency tie; recency favours the newer one.
    let on_board = s.insert_or_bump(text("quarterly report 1"), 1).unwrap().id;
    s.insert_or_bump(text("quarterly report 2"), 2).unwrap();
    let pinned = s.list_boards().unwrap().into_iter().find(|b| b.is_system && !b.is_snippets).unwrap().id;
    s.add_to_board(on_board, pinned).unwrap();
    // The board name does not match the query, so only membership can explain the order.
    let r = s.search(&q("quarterly"), 10).unwrap();
    assert_eq!(r[0].id, on_board);
}

#[test]
fn scope_is_applied_before_candidate_cap() {
    let t = temp_store();
    let s = &t.store;
    let pad = "padding words to lower the bm25 rank ".repeat(20);
    // Oldest, lowest-ranked matches: plain links, on no board and never pasted, so only the
    // filter inside the capped queries can surface them.
    let mut links = Vec::new();
    for n in 0..3 {
        links.push(
            s.insert_or_bump(item(ItemKind::Link, &format!("https://example.com/needle/{n} {pad}")), n)
                .unwrap()
                .id,
        );
    }
    // More short, better-ranked matches than the candidate cap.
    for n in 0..5100i64 {
        s.insert_or_bump(text(&format!("needle {n}")), 100 + n).unwrap();
    }
    for query in ["needle", "ne"] {
        let by_filter = s.search(&SearchQuery { filter: Filter::Links, ..q(query) }, 20_000).unwrap();
        let mut ids: Vec<i64> = by_filter.iter().map(|i| i.id).collect();
        ids.sort();
        assert_eq!(ids, links, "filter, query {query:?}");
    }
    let capped = s.search(&SearchQuery { limit: 7, ..q("needle") }, 20_000).unwrap();
    assert_eq!(capped.len(), 7);
}

#[test]
fn boosted_old_items_are_found_beyond_the_match_cap() {
    let t = temp_store();
    let s = &t.store;
    let on_board = s.insert_or_bump(text("needle on a board"), 1).unwrap().id;
    let pinned = s.list_boards().unwrap().into_iter().find(|b| b.is_system && !b.is_snippets).unwrap().id;
    s.add_to_board(on_board, pinned).unwrap();
    let pasted = s.insert_or_bump(text("needle that was pasted"), 2).unwrap().id;
    s.record_paste(pasted, 3).unwrap();
    // More newer, never re-copied matches than either bounded candidate set holds.
    for n in 0..1100i64 {
        s.insert_or_bump(text(&format!("needle plain {n:04}")), 100 + n).unwrap();
    }
    for query in ["needle", "ne"] {
        let ids: Vec<i64> = s.search(&SearchQuery { limit: 5000, ..q(query) }, 5000).unwrap().iter().map(|i| i.id).collect();
        assert!(ids.contains(&on_board), "board item, query {query:?}");
        assert!(ids.contains(&pasted), "pasted item, query {query:?}");
    }
}

#[test]
fn recopied_old_item_beats_candidate_cap() {
    let t = temp_store();
    let s = &t.store;
    // Same length and shape as the newer matches, so bm25 ties and recency decides the order.
    let old = s.insert_or_bump(text("needle 0000"), 1).unwrap().id;
    for n in 1..=1100i64 {
        s.insert_or_bump(text(&format!("needle {n:04}")), 1 + n).unwrap();
    }
    // Copying it again moves it to the top of history; its rowid stays the oldest.
    assert_eq!(s.insert_or_bump(text("needle 0000"), 5000).unwrap().id, old);
    for query in ["needle", "ne"] {
        let r = s.search(&q(query), 6000).unwrap();
        assert_eq!(r[0].id, old, "query {query:?}");
        assert_eq!(r.len(), 50, "query {query:?}");
    }
}

fn paste_n(s: &Store, id: i64, n: i64, at: i64) {
    for k in 0..n {
        s.record_paste(id, at + k).unwrap();
    }
}

#[test]
fn frequent_requires_three_pastes_and_excludes_board_items() {
    let t = temp_store();
    let s = &t.store;
    let a = s.insert_or_bump(text("a"), 1).unwrap().id;
    let b = s.insert_or_bump(text("b"), 1).unwrap().id;
    let c = s.insert_or_bump(text("c"), 1).unwrap().id;
    paste_n(s, a, 3, 10);
    paste_n(s, b, 5, 10);
    paste_n(s, c, 2, 10);
    let pinned = s.list_boards().unwrap().into_iter().find(|b| b.is_system && !b.is_snippets).unwrap().id;
    s.add_to_board(b, pinned).unwrap();
    let f = s.frequent(8, 100).unwrap();
    assert_eq!(f.iter().map(|i| i.id).collect::<Vec<_>>(), vec![a]);
}

#[test]
fn frequent_decays_old_usage() {
    let t = temp_store();
    let s = &t.store;
    let x = s.insert_or_bump(text("x"), 0).unwrap().id;
    paste_n(s, x, 5, 1);
    let now = 60 * DAY;
    let y = s.insert_or_bump(text("y"), now).unwrap().id;
    paste_n(s, y, 3, now);
    let f = s.frequent(8, now + 10).unwrap();
    assert_eq!(f.iter().map(|i| i.id).collect::<Vec<_>>(), vec![y, x]);
    assert_eq!(s.frequent(1, now + 10).unwrap().len(), 1);
}

#[test]
fn set_link_meta_and_ocr_replace_search_text() {
    let t = temp_store();
    let s = &t.store;
    let l = s.insert_or_bump(item(ItemKind::Link, "https://example.com"), 1).unwrap().id;
    let meta = |title: &str| LinkMetaRow { title: Some(title.into()), favicon_png: None, status: "ok".into() };
    s.set_link_meta(l, meta("First Title"), 2).unwrap();
    s.set_link_meta(l, meta("Second Title"), 3).unwrap();
    assert!(!found(&t, "first title", l));
    assert!(found(&t, "second title", l));
}

#[test]
#[ignore]
fn search_10k_under_50ms() {
    if cfg!(debug_assertions) {
        eprintln!("release-only perf test; skipped in debug");
        return;
    }
    let t = temp_store();
    let s = &t.store;
    // Varied pseudo-text: ~3000 distinct words from syllables, 12 words per item.
    let syl = ["ka", "to", "mi", "re", "su", "no", "la", "vi", "pe", "dar", "mon", "sel", "tin", "gor", "ax"];
    let mut seed = 12345u64;
    let mut next = move |m: usize| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((seed >> 33) as usize) % m
    };
    let word = |k: &mut dyn FnMut(usize) -> usize| {
        let n = 2 + k(2);
        (0..n).map(|_| syl[k(syl.len())]).collect::<String>()
    };
    for n in 0..10_000usize {
        let body: Vec<String> = (0..12).map(|_| word(&mut next)).collect();
        s.insert_or_bump(text(&format!("{} #{n}", body.join(" "))), n as i64).unwrap();
    }
    let queries = ["a", "ka", "kat", "tomi", "resu no", "dar", "xyz", "e", "mon", "#99", "ax", "selgor"];
    let mut times = Vec::new();
    for i in 0..20 {
        let query = SearchQuery { limit: 200, ..q(queries[i % queries.len()]) };
        let start = std::time::Instant::now();
        s.search(&query, 20_000).unwrap();
        times.push(start.elapsed().as_secs_f64() * 1000.0);
    }
    times.sort_by(|a, b| a.total_cmp(b));
    let p95 = times[(times.len() * 95 / 100).min(times.len() - 1)];
    eprintln!("search p95 = {p95:.1} ms (all: {times:?})");
    assert!(p95 < 50.0, "p95 {p95} ms");
}

/// Deterministic pseudo-random generator for the perf corpora.
fn lcg(mut seed: u64) -> impl FnMut(usize) -> usize {
    move |m: usize| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((seed >> 33) as usize) % m
    }
}

/// 10k text items with a skewed vocabulary: "invoice" is in 20% of the items, "co" in about
/// 14%, "receipt" in 9%, "github" in 10% (link titles) and "zephyrine" in three. 100 items sit
/// on a board and 200 were pasted (the boosted set), and 1000 are links with a title.
fn skewed_10k() -> TempStore {
    let t = temp_store();
    let s = &t.store;
    let syl = ["ka", "to", "mi", "re", "su", "no", "la", "vi", "pe", "dar", "mon", "sel", "tin", "gor", "ax"];
    let mut next = lcg(424242);
    let work = s.create_board("Work").unwrap();
    for n in 0..10_000usize {
        let mut words: Vec<String> =
            (0..12).map(|_| (0..2 + next(2)).map(|_| syl[next(syl.len())]).collect()).collect();
        if n % 5 == 0 {
            let at = next(words.len());
            words.insert(at, "invoice".into());
        }
        if n % 7 == 3 {
            words.push("commit config".into());
        }
        if n % 11 == 5 {
            words.push("receipt".into());
        }
        if n % 3333 == 1 {
            words.push("zephyrine".into());
        }
        let kind = if n % 10 == 9 { ItemKind::Link } else { ItemKind::Text };
        let id = s.insert_or_bump(item(kind, &format!("{} #{n}", words.join(" "))), n as i64).unwrap().id;
        if kind == ItemKind::Link {
            let title = LinkMetaRow { title: Some(format!("GitHub page {n} invoice")), favicon_png: None, status: "ok".into() };
            s.set_link_meta(id, title, n as i64).unwrap();
        }
        if n % 100 == 0 {
            s.add_to_board(id, work.id).unwrap();
        }
        if n % 50 == 25 {
            s.record_paste(id, n as i64).unwrap();
        }
    }
    t
}

fn percentile(sorted: &[f64], p: usize) -> f64 {
    sorted[(sorted.len() * p / 100).min(sorted.len() - 1)]
}

/// Times each query `rounds` times (interleaved), returning (query, p50, p95) in ms.
fn time_queries(s: &Store, queries: &[&str], rounds: usize, now_ms: i64) -> Vec<(String, f64, f64)> {
    let mut times: Vec<Vec<f64>> = vec![Vec::new(); queries.len()];
    for _ in 0..rounds {
        for (k, text_q) in queries.iter().enumerate() {
            let query = SearchQuery { limit: 200, ..q(text_q) };
            let start = std::time::Instant::now();
            let r = s.search(&query, now_ms).unwrap();
            times[k].push(start.elapsed().as_secs_f64() * 1000.0);
            assert!(!r.is_empty(), "query {text_q:?} found nothing");
        }
    }
    queries
        .iter()
        .zip(times)
        .map(|(text_q, mut v)| {
            v.sort_by(|a, b| a.total_cmp(b));
            (text_q.to_string(), percentile(&v, 50), percentile(&v, 95))
        })
        .collect()
}

#[test]
#[ignore]
fn search_10k_skewed_under_50ms() {
    if cfg!(debug_assertions) {
        eprintln!("release-only perf test; skipped in debug");
        return;
    }
    let t = skewed_10k();
    assert_search_budget(&t.store, &["invoice", "github", "receipt", "a", "co", "zephyrine"], 20_000);
}

/// Prints p50/p95 per query over 40 interleaved runs (limit 200, as in the app) and asserts
/// p95 ≤ 50 ms (spec §9) for each.
fn assert_search_budget(s: &Store, queries: &[&str], now_ms: i64) {
    let results = time_queries(s, queries, 40, now_ms);
    for (text_q, p50, p95) in &results {
        eprintln!("{text_q:>10}: p50 {p50:.1} ms, p95 {p95:.1} ms");
    }
    for (text_q, _, p95) in &results {
        assert!(*p95 <= 50.0, "query {text_q:?}: p95 {p95:.1} ms");
    }
}

/// The `seed` example's corpus at 10k items: screenshots with OCR text (each one matches
/// "invoice"), titled links, code, JSON and colors over a 16-word vocabulary.
#[test]
#[ignore]
fn search_10k_seed_corpus_under_50ms() {
    if cfg!(debug_assertions) {
        eprintln!("release-only perf test; skipped in debug");
        return;
    }
    let t = temp_store();
    let now = 10_000 * 60_000;
    let ids = common::seed_corpus::seed_items(&t.store, 10_000, 0);
    common::seed_corpus::seed_boards_and_pastes(&t.store, &ids, now);
    // "handle4324" is in exactly one item.
    assert_search_budget(&t.store, &["invoice", "github", "receipt", "a", "co", "handle4324"], now + 1);
}

fn app_item(kind: ItemKind, s: &str, app: Option<&str>) -> NewItem {
    NewItem { source_app: app.map(String::from), ..item(kind, s) }
}

/// chrome x2 (one a link), WindowsTerminal, Code, codex, my_app, and one with no source app.
fn app_store() -> TempStore {
    let t = temp_store();
    let s = &t.store;
    s.insert_or_bump(app_item(ItemKind::Text, "chrome note invoice", Some("chrome.exe")), 1).unwrap();
    s.insert_or_bump(app_item(ItemKind::Link, "https://a.test/invoice", Some("chrome.exe")), 2).unwrap();
    s.insert_or_bump(app_item(ItemKind::Text, "terminal invoice", Some("WindowsTerminal.exe")), 3).unwrap();
    s.insert_or_bump(app_item(ItemKind::Text, "vscode invoice", Some("Code.exe")), 4).unwrap();
    s.insert_or_bump(app_item(ItemKind::Text, "codex invoice", Some("codex.exe")), 5).unwrap();
    s.insert_or_bump(app_item(ItemKind::Text, "special invoice", Some("my_app.exe")), 6).unwrap();
    s.insert_or_bump(app_item(ItemKind::Text, "orphan invoice", None), 7).unwrap();
    t
}

fn run(t: &TempStore, text_q: &str) -> Vec<String> {
    t.store.search(&q(text_q), 10).unwrap().iter().map(|i| i.preview.clone()).collect()
}

fn sorted(mut v: Vec<String>) -> Vec<String> {
    v.sort();
    v
}

#[test]
fn app_prefix_filters_by_source_app() {
    let t = app_store();
    let want = vec!["chrome note invoice".to_string(), "https://a.test/invoice".to_string()];
    assert_eq!(sorted(run(&t, "app:chrome")), sorted(want.clone()));
    assert_eq!(sorted(run(&t, "app:CHROME")), sorted(want));
}

#[test]
fn app_prefix_is_a_prefix_match() {
    let t = app_store();
    assert_eq!(run(&t, "app:windowst"), vec!["terminal invoice"]);
    assert_eq!(sorted(run(&t, "app:code")), vec!["codex invoice", "vscode invoice"]);
}

#[test]
fn app_terms_are_ored() {
    let t = app_store();
    assert_eq!(run(&t, "app:chrome app:code").len(), 4);
}

#[test]
fn app_prefix_combines_with_text_and_filter() {
    let t = app_store();
    let mut query = q("app:chrome invoice");
    query.filter = Filter::Links;
    let r = t.store.search(&query, 10).unwrap();
    assert_eq!(previews(&r), vec!["https://a.test/invoice"]);
    query.text = "app:chrome in".into();
    let r = t.store.search(&query, 10).unwrap();
    assert_eq!(previews(&r), vec!["https://a.test/invoice"]);
    assert_eq!(run(&t, "app:chrome note"), vec!["chrome note invoice"]);
}

#[test]
fn app_prefix_alone_lists_newest_first() {
    let t = app_store();
    assert_eq!(run(&t, "app:chrome"), vec!["https://a.test/invoice", "chrome note invoice"]);
}

#[test]
fn empty_app_prefix_is_ignored() {
    let t = app_store();
    assert_eq!(run(&t, "app:"), run(&t, ""));
    assert_eq!(run(&t, "app: app:").len(), 7);
}

#[test]
fn app_prefix_special_chars_are_literal() {
    let t = app_store();
    for term in ["app:%", "app:_", "app:'", "app:\\", "app:x')--"] {
        assert!(run(&t, term).is_empty(), "{term}");
    }
    assert_eq!(run(&t, "app:my_"), vec!["special invoice"]);
    assert!(run(&t, "app:my%").is_empty());
}

#[test]
fn no_source_app_never_matches() {
    let t = app_store();
    for term in ["app:orphan", "app:%", "app:n", "app:null", "app:chrome app:null"] {
        assert!(!run(&t, term).contains(&"orphan invoice".to_string()), "{term}");
    }
}

#[test]
fn app_prefix_with_several_fts_terms() {
    let t = app_store();
    assert_eq!(run(&t, "app:chrome chrome invoice"), vec!["chrome note invoice"]);
    assert_eq!(run(&t, "app:chrome invoice https test"), vec!["https://a.test/invoice"]);
    assert_eq!(run(&t, "app:chrome invoice https terminal"), Vec::<String>::new());
    assert_eq!(run(&t, "app:chrome https://a.test/invoice invoice"), vec!["https://a.test/invoice"]);
    assert_eq!(sorted(run(&t, "app:code app:chrome terminal invoice")), Vec::<String>::new());
    assert_eq!(run(&t, "app:windowst terminal invoice"), vec!["terminal invoice"]);
}

#[test]
fn app_prefix_with_board_name_match() {
    let t = app_store();
    let b = t.store.create_board("Taxes").unwrap();
    let chrome = t.store.search(&q("app:chrome note"), 10).unwrap()[0].id;
    let term = t.store.search(&q("app:windowst"), 10).unwrap()[0].id;
    t.store.add_to_board(chrome, b.id).unwrap();
    t.store.add_to_board(term, b.id).unwrap();
    assert_eq!(run(&t, "app:chrome taxes"), vec!["chrome note invoice"]);
    assert_eq!(run(&t, "app:chrome taxes note"), vec!["chrome note invoice"]);
    assert_eq!(run(&t, "app:chrome taxes ta"), vec!["chrome note invoice"]);
    assert_eq!(run(&t, "app:windowst taxes"), vec!["terminal invoice"]);
}

#[test]
fn files_filter_and_path_search() {
    let t = temp_store();
    let s = &t.store;
    let note = s.insert_or_bump(text("a report about cats"), 1).unwrap().id;
    let list = vec![std::path::PathBuf::from(r"C:\Docs\report.pdf"), std::path::PathBuf::from(r"C:\Docs\notes.txt")];
    let file = s
        .insert_or_bump(
            NewItem { kind: ItemKind::File, payload: Payload::Files(list), color: None, source_app: None, secret: None },
            2,
        )
        .unwrap()
        .id;
    let ids = |r: Vec<ItemSummary>| r.into_iter().map(|i| i.id).collect::<Vec<_>>();
    assert_eq!(ids(s.search(&SearchQuery { filter: Filter::Files, ..q("") }, 3).unwrap()), vec![file]);
    assert_eq!(ids(s.search(&SearchQuery { filter: Filter::Files, ..q("report") }, 3).unwrap()), vec![file]);
    assert_eq!(ids(s.search(&SearchQuery { filter: Filter::Files, ..q("cats") }, 3).unwrap()), Vec::<i64>::new());
    let all = ids(s.search(&q("report"), 3).unwrap());
    assert!(all.contains(&file) && all.contains(&note), "{all:?}");
    assert!(found(&t, "notes.txt", file), "the second path is searchable too");
}
