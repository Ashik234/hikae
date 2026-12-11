mod common;

use common::temp_store;
use hikae_lib::model::{ItemKind, Payload};
use hikae_lib::store::*;

const DAY: i64 = 24 * 3600 * 1000;

fn text(s: &str) -> NewItem {
    NewItem {
        kind: ItemKind::Text,
        payload: Payload::Text(s.into()),
        color: None,
        source_app: Some("notepad.exe".into()),
        secret: None,
    }
}

fn pinned_id(s: &Store) -> i64 {
    s.list_boards().unwrap().into_iter().find(|b| b.is_system && !b.is_snippets).unwrap().id
}

fn fts_count(t: &common::TempStore, needle: &str) -> i64 {
    let conn = rusqlite::Connection::open(t.dir.path().join("hikae.db")).unwrap();
    conn.execute_batch(&format!("PRAGMA key = \"x'{}'\";", "07".repeat(32))).unwrap();
    conn.query_row("SELECT count(*) FROM items_fts WHERE items_fts MATCH ?1", [needle], |r| r.get(0))
        .unwrap()
}

fn frecency_of(t: &common::TempStore, id: i64) -> (f64, Option<i64>) {
    let conn = rusqlite::Connection::open(t.dir.path().join("hikae.db")).unwrap();
    conn.execute_batch(&format!("PRAGMA key = \"x'{}'\";", "07".repeat(32))).unwrap();
    conn.query_row("SELECT frecency, frecency_updated_at FROM items WHERE id = ?1", [id], |r| {
        Ok((r.get(0)?, r.get(1)?))
    })
    .unwrap()
}

// Spec 6.7: only pastes from Hikae count towards frecency; copies never change it.

#[test]
fn new_item_frecency_is_zero() {
    let t = temp_store();
    let id = t.store.insert_or_bump(text("fresh"), 1).unwrap().id;
    assert_eq!(frecency_of(&t, id), (0.0, None));
    assert_eq!(t.store.item_detail(id).unwrap().unwrap().summary.use_count, 0);
}

#[test]
fn dedup_copy_does_not_change_frecency() {
    let t = temp_store();
    let s = &t.store;
    let id = s.insert_or_bump(text("copied twice"), 1).unwrap().id;
    let again = s.insert_or_bump(text("copied twice"), 2).unwrap();
    assert_eq!((again.id, again.is_new), (id, false));
    assert_eq!(frecency_of(&t, id), (0.0, None), "frecency stays 0");
    let summary = s.item_detail(id).unwrap().unwrap().summary;
    assert_eq!(summary.last_copied_at, 2, "last_copied_at moves");
    assert_eq!(summary.use_count, 0, "use_count unchanged");

    // A copy after a paste keeps the paste's score and count.
    s.record_paste(id, 3).unwrap();
    s.insert_or_bump(text("copied twice"), 4).unwrap();
    assert_eq!(frecency_of(&t, id), (1.0, Some(3)));
    let summary = s.item_detail(id).unwrap().unwrap().summary;
    assert_eq!((summary.last_copied_at, summary.use_count), (4, 1));
}

#[test]
fn paste_still_bumps_frecency() {
    let t = temp_store();
    let s = &t.store;
    let id = s.insert_or_bump(text("pasted"), 1).unwrap().id;
    s.record_paste(id, 5).unwrap();
    assert_eq!(frecency_of(&t, id), (1.0, Some(5)));
    assert_eq!(s.item_detail(id).unwrap().unwrap().summary.use_count, 1);
}

#[test]
fn image_prepared_from_pixels_dedups_with_png_payload() {
    let t = temp_store();
    let s = &t.store;
    let rgba = image::RgbaImage::from_pixel(600, 300, image::Rgba([10, 20, 30, 255]));
    let item = |png: Vec<u8>| NewItem {
        kind: ItemKind::Image,
        payload: Payload::Image { png, width: 600, height: 300 },
        color: None,
        source_app: None,
        secret: None,
    };
    let from_pixels = s.insert_prepared(item(png(600, 300)).prepare_with_rgba(&rgba), 1).unwrap();
    assert!(from_pixels.is_new);
    let thumb = image::load_from_memory(&s.thumb_png(from_pixels.id).unwrap().unwrap()).unwrap();
    assert_eq!((thumb.width(), thumb.height()), (320, 160));
    let from_png = s.insert_or_bump(item(png(600, 300)), 2).unwrap();
    assert_eq!(from_png.id, from_pixels.id, "same pixels, same hash");
    assert!(!from_png.is_new);
}

#[test]
fn insert_then_dedup_bumps() {
    let t = temp_store();
    let s = &t.store;
    let a = s.insert_or_bump(text("hello"), 1).unwrap();
    let b = s.insert_or_bump(text("hello"), 2).unwrap();
    assert!(a.is_new);
    assert!(!b.is_new);
    assert_eq!(a.id, b.id);
    assert_eq!(s.item_detail(a.id).unwrap().unwrap().summary.last_copied_at, 2);
}

#[test]
fn crlf_and_lf_dedup() {
    let t = temp_store();
    let s = &t.store;
    let a = s.insert_or_bump(text("a\r\nb"), 1).unwrap();
    let b = s.insert_or_bump(text("a\nb"), 2).unwrap();
    assert_eq!(a.id, b.id);
}

#[test]
fn truncates_text_over_1mb() {
    let t = temp_store();
    let s = &t.store;
    let big = "é".repeat(MAX_TEXT_BYTES);
    let id = s.insert_or_bump(text(&big), 1).unwrap().id;
    let d = s.item_detail(id).unwrap().unwrap();
    let t = d.text.unwrap();
    assert!(t.ends_with(TRUNCATION_MARKER));
    assert!(t.len() <= MAX_TEXT_BYTES + TRUNCATION_MARKER.len());
}

fn png(w: u32, h: u32) -> Vec<u8> {
    let img = image::RgbaImage::from_pixel(w, h, image::Rgba([10, 20, 30, 255]));
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

#[test]
fn summary_exposes_byte_size() {
    let t = temp_store();
    let s = &t.store;
    let bytes = png(40, 20);
    let len = bytes.len() as i64;
    let item = NewItem {
        kind: ItemKind::Image,
        payload: Payload::Image { png: bytes, width: 40, height: 20 },
        color: None,
        source_app: None,
        secret: None,
    };
    let img = s.insert_or_bump(item, 1).unwrap().id;
    let txt = s.insert_or_bump(text("hello"), 2).unwrap().id;
    assert_eq!(s.item_detail(img).unwrap().unwrap().summary.byte_size, len);
    assert_eq!(s.item_detail(txt).unwrap().unwrap().summary.byte_size, 5);
}

#[test]
fn image_gets_thumbnail() {
    let t = temp_store();
    let s = &t.store;
    let item = NewItem {
        kind: ItemKind::Image,
        payload: Payload::Image { png: png(1000, 500), width: 1000, height: 500 },
        color: None,
        source_app: None,
        secret: None,
    };
    let id = s.insert_or_bump(item, 1).unwrap().id;
    let thumb = s.thumb_png(id).unwrap().unwrap();
    let img = image::load_from_memory(&thumb).unwrap();
    assert_eq!((img.width(), img.height()), (320, 160));
    assert_eq!(s.item_detail(id).unwrap().unwrap().summary.image_size, Some((1000, 500)));
    assert!(matches!(s.payload(id).unwrap(), Some(Payload::Image { width: 1000, height: 500, .. })));
}

#[test]
fn record_paste_updates_counts() {
    let t = temp_store();
    let s = &t.store;
    let id = s.insert_or_bump(text("x"), 0).unwrap().id;
    s.record_paste(id, 10).unwrap();
    s.record_paste(id, 20).unwrap();
    assert_eq!(s.item_detail(id).unwrap().unwrap().summary.use_count, 2);
}

#[test]
fn color_item_keeps_color_from_meta() {
    let t = temp_store();
    let s = &t.store;
    let item = NewItem {
        kind: ItemKind::Color,
        payload: Payload::Text("rgb(59, 130, 246)".into()),
        color: Some("#3b82f6".into()),
        source_app: None,
        secret: None,
    };
    let id = s.insert_or_bump(item, 1).unwrap().id;
    let d = s.item_detail(id).unwrap().unwrap();
    assert_eq!(d.summary.color.as_deref(), Some("#3b82f6"));
    let plain = s.insert_or_bump(text("no color"), 2).unwrap().id;
    assert_eq!(s.item_detail(plain).unwrap().unwrap().summary.color, None);
}

#[test]
fn prune_by_age_removes_old_non_board_items_only() {
    let t = temp_store();
    let s = &t.store;
    // days 0..=5; item 0 (oldest) is pinned; now = 10 days, max age 7 -> cutoff day 3
    let ids: Vec<i64> =
        (0..6).map(|i| s.insert_or_bump(text(&format!("age{i}")), i * DAY).unwrap().id).collect();
    s.add_to_board(ids[0], pinned_id(s)).unwrap();
    let removed = s.prune(None, Some(7), 10 * DAY).unwrap();
    assert_eq!(removed, 2);
    let alive: Vec<bool> = ids.iter().map(|&i| s.item_detail(i).unwrap().is_some()).collect();
    assert_eq!(alive, vec![true, false, false, true, true, true]);
}

#[test]
fn prune_by_count_keeps_newest_and_board_items() {
    let t = temp_store();
    let s = &t.store;
    let ids: Vec<i64> =
        (0..5).map(|i| s.insert_or_bump(text(&format!("cnt{i}")), i * DAY).unwrap().id).collect();
    s.add_to_board(ids[0], pinned_id(s)).unwrap();
    let removed = s.prune(Some(2), None, 4 * DAY).unwrap();
    assert_eq!(removed, 2);
    let alive: Vec<bool> = ids.iter().map(|&i| s.item_detail(i).unwrap().is_some()).collect();
    assert_eq!(alive, vec![true, false, false, true, true]);
}

#[test]
fn prune_keeps_board_items_and_applies_limits() {
    let t = temp_store();
    let s = &t.store;
    let ids: Vec<i64> =
        (0..5).map(|i| s.insert_or_bump(text(&format!("item{i}")), i * DAY).unwrap().id).collect();
    s.add_to_board(ids[0], pinned_id(s)).unwrap();
    let removed = s.prune(Some(2), Some(3), 4 * DAY).unwrap();
    assert_eq!(removed, 2);
    let alive: Vec<bool> = ids.iter().map(|&i| s.item_detail(i).unwrap().is_some()).collect();
    assert_eq!(alive, vec![true, false, false, true, true]);
}

#[test]
fn clear_history_keeps_board_items() {
    let t = temp_store();
    let s = &t.store;
    let ids: Vec<i64> =
        (0..3).map(|i| s.insert_or_bump(text(&format!("c{i}")), i).unwrap().id).collect();
    s.add_to_board(ids[1], pinned_id(s)).unwrap();
    assert_eq!(s.clear_history().unwrap(), 2);
    assert!(s.item_detail(ids[1]).unwrap().is_some());
    assert!(s.item_detail(ids[0]).unwrap().is_none());
    assert!(s.item_detail(ids[2]).unwrap().is_none());
}

#[test]
fn delete_removes_fts_row() {
    let t = temp_store();
    let s = &t.store;
    let id = s.insert_or_bump(text("findme"), 1).unwrap().id;
    assert_eq!(fts_count(&t, "findme"), 1);
    s.delete_item(id).unwrap();
    assert_eq!(fts_count(&t, "findme"), 0);
    assert!(s.item_detail(id).unwrap().is_none());
}

#[test]
fn ocr_words_round_trip_in_detail() {
    use hikae_lib::model::OcrWordBox;
    let t = temp_store();
    let s = &t.store;
    let id = s.insert_or_bump(text("not an image but fine"), 1).unwrap().id;
    let row = |words| OcrRow { text: "hi".into(), lang: "en".into(), status: "ok".into(), words };

    assert_eq!(s.item_detail(id).unwrap().unwrap().ocr_words, None);

    // OCR text without word boxes (older rows) reads as None.
    s.set_ocr(id, row(None), 2).unwrap();
    assert_eq!(s.item_detail(id).unwrap().unwrap().ocr_words, None);

    let b = OcrWordBox { t: "hi".into(), x: 1.5, y: 2.0, w: 30.0, h: 12.25 };
    s.set_ocr(id, row(Some(vec![b.clone()])), 3).unwrap();
    assert_eq!(s.item_detail(id).unwrap().unwrap().ocr_words, Some(vec![b.clone()]));

    // None leaves stored boxes alone.
    s.set_ocr(id, row(None), 4).unwrap();
    assert_eq!(s.item_detail(id).unwrap().unwrap().ocr_words, Some(vec![b]));

    s.set_ocr(id, row(Some(vec![])), 5).unwrap();
    assert_eq!(s.item_detail(id).unwrap().unwrap().ocr_words, Some(vec![]));
}

fn image_at(s: &Store, w: u32, at: i64) -> i64 {
    let item = NewItem {
        kind: ItemKind::Image,
        payload: Payload::Image { png: png(w, 3), width: w, height: 3 },
        color: None,
        source_app: None,
        secret: None,
    };
    s.insert_or_bump(item, at).unwrap().id
}

fn ocr_row(status: &str, words: Option<Vec<hikae_lib::model::OcrWordBox>>) -> OcrRow {
    OcrRow { text: "t".into(), lang: "en".into(), status: status.into(), words }
}

#[test]
fn backfill_selects_recent_ok_images_without_words() {
    let t = temp_store();
    let s = &t.store;
    let a = image_at(s, 4, 10);
    let b = image_at(s, 5, 30);
    let c = image_at(s, 6, 20);
    let with_empty = image_at(s, 7, 40);
    let failed = image_at(s, 8, 50);
    let txt = s.insert_or_bump(text("plain"), 60).unwrap().id;
    for id in [a, b, c] {
        s.set_ocr(id, ocr_row("ok", None), 1).unwrap();
    }
    s.set_ocr(with_empty, ocr_row("ok", Some(vec![])), 1).unwrap();
    s.set_ocr(failed, ocr_row("failed", None), 1).unwrap();
    let _ = txt;
    assert_eq!(s.pending_word_backfill(500, 10).unwrap(), vec![b, c, a]);
    assert_eq!(s.pending_word_backfill(500, 1).unwrap(), vec![b]);
}

#[test]
fn backfill_respects_cap() {
    let t = temp_store();
    let s = &t.store;
    let ids: Vec<i64> = (0..5).map(|i| image_at(s, 4 + i, 10 + i as i64)).collect();
    for id in &ids {
        s.set_ocr(*id, ocr_row("ok", None), 1).unwrap();
    }
    assert_eq!(s.pending_word_backfill(2, 10).unwrap(), vec![ids[4], ids[3]]);
}

#[test]
fn backfill_cap_applies_before_eligibility() {
    let t = temp_store();
    let s = &t.store;
    let old_eligible = image_at(s, 4, 10);
    let newer_empty = image_at(s, 5, 20);
    let newest_failed = image_at(s, 6, 30);
    s.set_ocr(old_eligible, ocr_row("ok", None), 1).unwrap();
    s.set_ocr(newer_empty, ocr_row("ok", Some(vec![])), 1).unwrap();
    s.set_ocr(newest_failed, ocr_row("failed", None), 1).unwrap();
    assert!(s.pending_word_backfill(2, 10).unwrap().is_empty());
    assert_eq!(s.pending_word_backfill(3, 10).unwrap(), vec![old_eligible]);
}

// v0.1.4 secrets: expiry, boards, the upgrade pass. Fixtures are built at runtime.

fn secret_text() -> String {
    format!("ghp_{}", "aB3".repeat(12))
}

fn secret_item(s: &str, expires_at: Option<i64>) -> NewItem {
    NewItem { secret: Some((hikae_lib::model::SecretKind::ApiKey, expires_at)), ..text(s) }
}

fn expiry_of(s: &Store, id: i64) -> Option<i64> {
    s.item_detail(id).unwrap().unwrap().summary.expires_at
}

#[test]
fn secrets_delete_expired_secrets_removes_only_due_secrets() {
    let t = temp_store();
    let s = &t.store;
    let due = s.insert_or_bump(secret_item(&format!("{}a", secret_text()), Some(100)), 1).unwrap().id;
    let later = s.insert_or_bump(secret_item(&format!("{}b", secret_text()), Some(900)), 1).unwrap().id;
    let plain = s.insert_or_bump(text("plain"), 1).unwrap().id;
    assert_eq!(s.next_secret_expiry().unwrap(), Some(100));
    assert_eq!(s.delete_expired_secrets(500).unwrap(), vec![due]);
    assert!(s.item_detail(due).unwrap().is_none());
    assert!(s.item_detail(later).unwrap().is_some());
    assert!(s.item_detail(plain).unwrap().is_some());
    assert_eq!(s.next_secret_expiry().unwrap(), Some(900));
}

#[test]
fn secrets_board_secret_never_expires() {
    let t = temp_store();
    let s = &t.store;
    let id = s.insert_or_bump(secret_item(&secret_text(), Some(100)), 1).unwrap().id;
    let board = s.create_board("Keep").unwrap().id;
    s.add_to_board(id, board).unwrap();
    assert_eq!(expiry_of(s, id), None);
    assert!(s.delete_expired_secrets(i64::MAX).unwrap().is_empty());
    assert_eq!(s.next_secret_expiry().unwrap(), None);
    // Pinning is adding to the pinned board.
    let id2 = s.insert_or_bump(secret_item(&format!("{}2", secret_text()), Some(100)), 1).unwrap().id;
    s.add_to_board(id2, pinned_id(s)).unwrap();
    assert_eq!(expiry_of(s, id2), None);
    assert!(s.item_detail(id2).unwrap().is_some());
}

#[test]
fn secrets_delete_expired_skips_board_items_even_with_an_expiry() {
    let t = temp_store();
    let s = &t.store;
    let id = s.insert_or_bump(secret_item(&secret_text(), Some(100)), 1).unwrap().id;
    // Force the inconsistent state directly: on a board but still carrying expires_at.
    let conn = rusqlite::Connection::open(t.dir.path().join("hikae.db")).unwrap();
    conn.execute_batch(&format!("PRAGMA key = \"x'{}'\";", "07".repeat(32))).unwrap();
    conn.execute("INSERT INTO board_items(board_id, item_id, position) VALUES (?1, ?2, 0)", [pinned_id(s), id])
        .unwrap();
    assert!(s.delete_expired_secrets(i64::MAX).unwrap().is_empty());
}

#[test]
fn secrets_upgrade_pass_marks_but_never_expires() {
    let t = temp_store();
    let s = &t.store;
    // A ghp_ token is exactly 36 characters after the prefix (was secret_text() + "zz").
    let body = concat!("gh", "p_BZPy8EpXkskflfK1ujlmOXl7Gk0pw7BwcLRS");
    let id = s.insert_or_bump(text(body), 1).unwrap().id;
    let other = s.insert_or_bump(text("just notes"), 1).unwrap().id;
    assert_eq!(fts_count(&t, body), 1);
    assert_eq!(s.mark_existing_secrets().unwrap(), 1);
    let sum = s.item_detail(id).unwrap().unwrap().summary;
    assert!(sum.secret.is_some());
    assert_eq!(sum.expires_at, None);
    assert!(s.item_detail(other).unwrap().unwrap().summary.secret.is_none());
    assert_eq!(fts_count(&t, body), 0);
    assert!(s.delete_expired_secrets(i64::MAX).unwrap().is_empty());
    assert_eq!(s.mark_existing_secrets().unwrap(), 0, "idempotent");
}

#[test]
fn secrets_turning_off_clears_expiries() {
    let t = temp_store();
    let s = &t.store;
    let a = s.insert_or_bump(secret_item(&secret_text(), Some(100)), 1).unwrap().id;
    s.insert_or_bump(text("plain"), 1).unwrap();
    assert_eq!(s.clear_secret_expiries().unwrap(), 1);
    assert_eq!(expiry_of(s, a), None);
    assert!(s.item_detail(a).unwrap().unwrap().summary.secret.is_some(), "still marked");
    assert_eq!(s.next_secret_expiry().unwrap(), None);
    assert!(s.delete_expired_secrets(i64::MAX).unwrap().is_empty());
}

fn meta_of(t: &common::TempStore, id: i64) -> serde_json::Value {
    let conn = rusqlite::Connection::open(t.dir.path().join("hikae.db")).unwrap();
    conn.execute_batch(&format!("PRAGMA key = \"x'{}'\";", "07".repeat(32))).unwrap();
    let m: String = conn.query_row("SELECT meta_json FROM items WHERE id = ?1", [id], |r| r.get(0)).unwrap();
    serde_json::from_str(&m).unwrap()
}

#[test]
fn secrets_upgrade_marks_carry_their_source_capture_marks_do_not() {
    let t = temp_store();
    let s = &t.store;
    let upgraded = s.insert_or_bump(text(&secret_text()), 1).unwrap().id;
    let captured = s.insert_or_bump(secret_item(concat!("gh", "p_OvdPPK30tl5uzyfr8qzy3MpgTWjVMC8c3Rdp"), Some(100)), 1).unwrap().id;
    assert_eq!(s.mark_existing_secrets().unwrap(), 1);
    assert_eq!(meta_of(&t, upgraded)["secret_src"], "upgrade");
    assert!(meta_of(&t, captured).get("secret_src").is_none());
    // Copying an upgrade-marked secret again marks it at capture time: the source goes.
    s.insert_or_bump(secret_item(&secret_text(), Some(100)), 2).unwrap();
    assert!(meta_of(&t, upgraded).get("secret_src").is_none());
    assert_eq!(meta_of(&t, upgraded)["secret"], "apiKey");
}

#[test]
fn secrets_upgrade_pass_marks_only_real_secrets() {
    let t = temp_store();
    let s = &t.store;
    let everyday = [
        "2026-12-08-v0.1.4-design.md",
        "report-2024-final-v3.docx",
        "invoice_2024_03_customer.pdf",
        "IMG_20241208_153045_HDR.jpg",
        "feat/add-login-page-2024-v2",
        "ID-16012-fix-dashboard-crash",
        "ABC-1234-fix-login-redirect",
        "useEffectHookForUser42Data",
        "MyComponent.test.tsx:42:13",
        "Hikae_0.1.4_x64-setup.exe",
        "getUserProfileById2AndCacheTheResultForLater",
        "example.com/products/sk-hynix-platinum-p41-2tb",
        "npm_config_cache_directory_override_path",
        "1733650000008",
        "490154203237518",
    ];
    let positives = [
        concat!("gh", "p_BZPy8EpXkskflfK1ujlmOXl7Gk0pw7BwcLRS"),
        "dHnEiTvf2SeCXuLTQjdlblvnUj0mf2kbAqpa8rPu",
        "5555 5555 5555 4444",
        "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.dozjgNryP4J3jVmNHl0w5N_XgL0n3I9PlFUP0THsR8U",
    ];
    let plain: Vec<i64> = everyday.iter().map(|e| s.insert_or_bump(text(e), 1).unwrap().id).collect();
    let secret: Vec<i64> = positives.iter().map(|p| s.insert_or_bump(text(p), 1).unwrap().id).collect();
    assert_eq!(s.mark_existing_secrets().unwrap(), positives.len());
    for (id, e) in plain.iter().zip(everyday) {
        assert!(s.item_detail(*id).unwrap().unwrap().summary.secret.is_none(), "case: {e}");
    }
    for id in secret {
        assert!(s.item_detail(id).unwrap().unwrap().summary.secret.is_some());
        assert_eq!(meta_of(&t, id)["secret_src"], "upgrade");
    }
}

// v0.1.5 Y5: a secret link must not stay findable by its page title.

fn link(s: &str) -> NewItem {
    NewItem { kind: ItemKind::Link, ..text(s) }
}

fn titled(title: &str) -> LinkMetaRow {
    LinkMetaRow { title: Some(title.into()), favicon_png: None, status: "ok".into() }
}

fn link_url() -> String {
    format!("https://example.com/?t={}", secret_text())
}

#[test]
fn marking_secret_clears_fts_title() {
    let t = temp_store();
    let s = &t.store;
    let url = link_url();
    let id = s.insert_or_bump(link(&url), 1).unwrap().id;
    s.set_link_meta(id, titled("Quarterly report"), 2).unwrap();
    assert_eq!(fts_count(&t, "Quarterly"), 1);
    // Copying it again, now detected as a secret, takes the dedupe path.
    let out = s.insert_or_bump(NewItem { secret: Some((hikae_lib::model::SecretKind::ApiKey, None)), ..link(&url) }, 3).unwrap();
    assert_eq!(out.id, id);
    assert_eq!(fts_count(&t, "Quarterly"), 0);
}

#[test]
fn upgrade_pass_clears_fts_title() {
    let t = temp_store();
    let s = &t.store;
    let id = s.insert_or_bump(link(&link_url()), 1).unwrap().id;
    s.set_link_meta(id, titled("Quarterly report"), 2).unwrap();
    assert_eq!(fts_count(&t, "Quarterly"), 1);
    assert_eq!(s.mark_existing_secrets().unwrap(), 1);
    assert_eq!(fts_count(&t, "Quarterly"), 0);
}

#[test]
fn set_link_meta_skips_secret_items() {
    let t = temp_store();
    let s = &t.store;
    let id = s.insert_or_bump(NewItem { secret: Some((hikae_lib::model::SecretKind::ApiKey, None)), ..link(&link_url()) }, 1).unwrap().id;
    s.set_link_meta(id, titled("Quarterly report"), 2).unwrap();
    assert_eq!(fts_count(&t, "Quarterly"), 0);
}

fn hash_of(t: &common::TempStore, id: i64) -> Vec<u8> {
    let conn = rusqlite::Connection::open(t.dir.path().join("hikae.db")).unwrap();
    conn.execute_batch(&format!("PRAGMA key = \"x'{}'\";", "07".repeat(32))).unwrap();
    conn.query_row("SELECT hash FROM items WHERE id = ?1", [id], |r| r.get(0)).unwrap()
}

fn row_count(t: &common::TempStore) -> i64 {
    let conn = rusqlite::Connection::open(t.dir.path().join("hikae.db")).unwrap();
    conn.execute_batch(&format!("PRAGMA key = \"x'{}'\";", "07".repeat(32))).unwrap();
    conn.query_row("SELECT count(*) FROM items", [], |r| r.get(0)).unwrap()
}

/// The capture defaults: hide secrets, delete them at 600_000.
const HIDE: SecretRule = SecretRule { hide: true, expires_at: Some(600_000) };

/// A fake token, built at runtime so no realistic literal sits in the source.
fn fake_token() -> String {
    format!("ghp_{}", "aB3".repeat(12))
}

#[test]
fn append_text_updates_text_hash_and_search() {
    let t = temp_store();
    let s = &t.store;
    let id = s.insert_or_bump(text("a"), 1).unwrap().id;
    assert_eq!(s.append_text(id, "b", 5, HIDE).unwrap(), Appended::Done { len: 4, secret: false });
    assert_eq!(s.append_text(id, "cheese", 9, HIDE).unwrap(), Appended::Done { len: 12, secret: false });
    let detail = s.item_detail(id).unwrap().unwrap();
    assert_eq!(detail.text.as_deref(), Some("a\r\nb\r\ncheese"));
    assert_eq!(detail.summary.last_copied_at, 9);
    assert_eq!(hash_of(&t, id), text_hash("a\r\nb\r\ncheese").to_vec());
    assert_eq!(fts_count(&t, "cheese"), 1);
}

#[test]
fn append_text_missing_item_is_refused() {
    let t = temp_store();
    assert_eq!(t.store.append_text(999, "x", 1, HIDE).unwrap(), Appended::Refused);
}

#[test]
fn append_text_moves_the_duplicates_boards_to_the_collected_item() {
    let t = temp_store();
    let s = &t.store;
    let dup = s.insert_or_bump(text("a\r\nb"), 1).unwrap().id;
    let id = s.insert_or_bump(text("a"), 2).unwrap().id;
    let board = s.create_board("keep").unwrap().id;
    s.add_to_board(dup, board).unwrap();
    s.add_to_board(dup, pinned_id(s)).unwrap();
    s.append_text(id, "b", 3, HIDE).unwrap();
    assert!(s.item_detail(dup).unwrap().is_none());
    assert_eq!(s.board_item_ids(board).unwrap(), vec![id]);
    assert_eq!(s.board_item_ids(pinned_id(s)).unwrap(), vec![id]);
}

#[test]
fn appending_to_a_link_makes_it_text_without_a_title() {
    let t = temp_store();
    let s = &t.store;
    let id = s.insert_or_bump(link("https://example.com/zebrapath"), 1).unwrap().id;
    s.set_link_meta(id, titled("Quarterly report"), 2).unwrap();
    assert_eq!(fts_count(&t, "Quarterly"), 1);
    s.append_text(id, "more", 3, HIDE).unwrap();
    assert_eq!(fts_count(&t, "Quarterly"), 0);
    assert!(s.favicon_png(id).unwrap().is_none());
    // A late title fetch for it no longer reaches the search index.
    s.set_link_meta(id, titled("Late title"), 4).unwrap();
    assert_eq!(fts_count(&t, "Late"), 0);
    assert_eq!(fts_count(&t, "more"), 1);
}

#[test]
fn text_and_board_flag_and_item_exists() {
    let t = temp_store();
    let s = &t.store;
    let id = s.insert_or_bump(text("seed"), 1).unwrap().id;
    assert_eq!(s.text_and_board_flag(id).unwrap(), Some(("seed".to_string(), false)));
    s.add_to_board(id, pinned_id(s)).unwrap();
    assert_eq!(s.text_and_board_flag(id).unwrap(), Some(("seed".to_string(), true)));
    assert!(s.item_exists(id).unwrap());
    s.delete_item(id).unwrap();
    assert!(!s.item_exists(id).unwrap());
    assert_eq!(s.text_and_board_flag(id).unwrap(), None);
}

#[test]
fn append_text_absorbs_duplicate() {
    let t = temp_store();
    let s = &t.store;
    let dup = s.insert_or_bump(text("a\r\nb"), 1).unwrap().id;
    let id = s.insert_or_bump(text("a"), 2).unwrap().id;
    assert_eq!(s.append_text(id, "b", 3, HIDE).unwrap(), Appended::Done { len: 4, secret: false });
    assert_eq!(row_count(&t), 1);
    assert!(s.item_detail(dup).unwrap().is_none());
    assert!(s.item_detail(id).unwrap().is_some());
}

#[test]
fn append_text_marks_a_combined_secret_and_clears_its_search_text() {
    let t = temp_store();
    let s = &t.store;
    let id = s.insert_or_bump(link("https://example.com/zebrapath"), 1).unwrap().id;
    s.set_link_meta(id, titled("Quarterly report"), 2).unwrap();
    let token = fake_token();
    // The combined text holds a token: masked like a fresh capture.
    assert_eq!(s.append_text(id, &token, 4, HIDE).unwrap(), Appended::Done {
        len: format!("https://example.com/zebrapath\r\n{token}").len(),
        secret: true,
    });
    let sum = s.item_detail(id).unwrap().unwrap().summary;
    assert_eq!(sum.secret, Some(hikae_lib::model::SecretKind::ApiKey));
    assert_eq!(sum.expires_at, Some(600_000));
    assert_eq!(fts_count(&t, "zebrapath"), 0);
    assert_eq!(fts_count(&t, "Quarterly"), 0);
    // A secret is never appended to.
    assert_eq!(s.append_text(id, "more", 5, HIDE).unwrap(), Appended::Refused);
    assert!(!s.item_detail(id).unwrap().unwrap().text.unwrap().ends_with("more"));
}

#[test]
fn append_text_with_hiding_off_keeps_the_text_searchable() {
    let t = temp_store();
    let s = &t.store;
    let id = s.insert_or_bump(text("intro words"), 1).unwrap().id;
    let off = SecretRule { hide: false, expires_at: None };
    assert_eq!(s.append_text(id, &fake_token(), 2, off).unwrap(), Appended::Done {
        len: "intro words\r\n".len() + fake_token().len(),
        secret: false,
    });
    assert_eq!(fts_count(&t, "intro"), 1);
}

// T4: duplicates by a whitespace-insensitive key, the newest copy wins, copies are counted.

fn raw_conn(t: &common::TempStore) -> rusqlite::Connection {
    let conn = rusqlite::Connection::open(t.dir.path().join("hikae.db")).unwrap();
    conn.execute_batch(&format!("PRAGMA key = \"x'{}'\";", "07".repeat(32))).unwrap();
    conn
}

/// The search row of `id`: (body, title).
fn fts_row(t: &common::TempStore, id: i64) -> (String, String) {
    raw_conn(t)
        .query_row("SELECT body, title FROM items_fts WHERE rowid = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
}

fn copy_count_of(s: &Store, id: i64) -> i64 {
    s.item_detail(id).unwrap().unwrap().summary.copy_count
}

fn all_items(s: &Store) -> Vec<i64> {
    let q = SearchQuery { text: String::new(), filter: hikae_lib::model::Filter::All, board_id: None, limit: 50 };
    s.search(&q, 100).unwrap().iter().map(|i| i.id).collect()
}

#[test]
fn text_key_normalises_edges_and_line_ends() {
    assert_eq!(text_key("  a  \r\n\tb\t \n\n"), "a\n\tb");
    assert_eq!(text_key("a  b"), "a  b");
    assert_eq!(text_hash("hello\n"), text_hash("  hello  "));
    assert_ne!(text_hash("a  b"), text_hash("a b"));
}

#[test]
fn whitespace_variants_are_one_item() {
    let t = temp_store();
    let s = &t.store;
    let a = s.insert_or_bump(text("hello\n"), 1).unwrap();
    let b = s.insert_or_bump(text("hello"), 2).unwrap();
    let other = s.insert_or_bump(text("other"), 3).unwrap().id;
    let c = s.insert_or_bump(text("  hello  "), 4).unwrap();
    assert!(a.is_new);
    assert_eq!((b.id, b.is_new), (a.id, false));
    assert_eq!((c.id, c.is_new), (a.id, false));
    assert_eq!(row_count(&t), 2);
    let d = s.item_detail(a.id).unwrap().unwrap();
    assert_eq!(d.text.as_deref(), Some("  hello  "), "the newest copy wins");
    assert_eq!(d.summary.byte_size, "  hello  ".len() as i64);
    assert_eq!(d.summary.copy_count, 3);
    assert_eq!(d.summary.last_copied_at, 4);
    assert_eq!(all_items(s), vec![a.id, other], "first by last_copied_at");
    assert_eq!(copy_count_of(s, other), 1);
}

#[test]
fn newest_copy_updates_search() {
    let t = temp_store();
    let s = &t.store;
    let id = s.insert_or_bump(text("report v1 "), 1).unwrap().id;
    assert_eq!(s.insert_or_bump(text("report v1"), 2).unwrap().id, id);
    let q = SearchQuery { text: "report".into(), filter: hikae_lib::model::Filter::All, board_id: None, limit: 50 };
    assert_eq!(s.search(&q, 100).unwrap().iter().map(|i| i.id).collect::<Vec<_>>(), vec![id]);
    assert_eq!(s.item_detail(id).unwrap().unwrap().text.as_deref(), Some("report v1"));
    assert_eq!(fts_row(&t, id).0, "report v1");
}

#[test]
fn duplicate_meta_rules() {
    let t = temp_store();
    let s = &t.store;
    // Same kind (link): the page title and its search entry stay.
    let l = s.insert_or_bump(link("https://example.com/zebrapath"), 1).unwrap().id;
    s.set_link_meta(l, titled("Quarterly report"), 2).unwrap();
    assert_eq!(s.insert_or_bump(link(" https://example.com/zebrapath\n"), 3).unwrap().id, l);
    let sum = s.item_detail(l).unwrap().unwrap().summary;
    assert_eq!((sum.kind, sum.title.as_deref()), (ItemKind::Link, Some("Quarterly report")));
    assert_eq!(fts_row(&t, l), (" https://example.com/zebrapath\n".to_string(), "Quarterly report".to_string()));

    // Same kind (colour): still a colour, `meta.color` from the new copy.
    let color = |s: &str| NewItem { kind: ItemKind::Color, color: Some(s.trim().into()), ..text(s) };
    let c = s.insert_or_bump(color("#fff"), 4).unwrap().id;
    // A stale value written directly, so only the new copy can set "#fff".
    raw_conn(&t)
        .execute("UPDATE items SET meta_json = json_set(meta_json, '$.color', '#000000') WHERE id = ?1", [c])
        .unwrap();
    assert_eq!(meta_of(&t, c)["color"], "#000000");
    assert_eq!(s.insert_or_bump(color("#fff\n"), 5).unwrap().id, c);
    let sum = s.item_detail(c).unwrap().unwrap().summary;
    assert_eq!((sum.kind, sum.color.as_deref()), (ItemKind::Color, Some("#fff")));
    assert_eq!(meta_of(&t, c)["color"], "#fff");

    // Different kind: kind and meta replaced, any link meta deleted.
    let j = s.insert_or_bump(text("{\"a\":1}"), 6).unwrap().id;
    // A link meta row written directly (set_link_meta only writes one for a link).
    raw_conn(&t)
        .execute("INSERT INTO link_meta(item_id, title, status) VALUES (?1, 'Stale title', 'ok')", [j])
        .unwrap();
    let json = NewItem { kind: ItemKind::Json, ..text("{\"a\":1}\n") };
    assert_eq!(s.insert_or_bump(json, 8).unwrap().id, j);
    let d = s.item_detail(j).unwrap().unwrap();
    assert_eq!(d.summary.kind, ItemKind::Json);
    assert_eq!(d.summary.title, None);
    assert_eq!(d.text.as_deref(), Some("{\"a\":1}\n"));
    let meta = meta_of(&t, j);
    assert_eq!(meta, serde_json::json!({ "color": null, "w": null, "h": null, "truncated": false }));
    let link_rows: i64 =
        raw_conn(&t).query_row("SELECT count(*) FROM link_meta WHERE item_id = ?1", [j], |r| r.get(0)).unwrap();
    assert_eq!(link_rows, 0);
    assert_eq!(fts_row(&t, j), ("{\"a\":1}\n".to_string(), String::new()));
}

#[test]
fn duplicate_of_another_kind_drops_link_origin_and_keeps_a_secret_mark() {
    let t = temp_store();
    let s = &t.store;
    // A cleaned link carries `original`/`cleaned`; a copy of another kind drops them.
    let id = s
        .insert_prepared(link("https://example.com/zebrapath").prepare().with_origin("https://example.com/zebrapath?utm_source=x".into(), 1), 1)
        .unwrap()
        .id;
    assert_eq!(meta_of(&t, id)["cleaned"], 1);
    assert_eq!(s.insert_or_bump(text("https://example.com/zebrapath "), 2).unwrap().id, id);
    let sum = s.item_detail(id).unwrap().unwrap().summary;
    assert_eq!((sum.kind, sum.original, sum.cleaned), (ItemKind::Text, None, None));

    // A secret's mark survives a kind change when the new copy is not detected as one.
    let sec = s.insert_or_bump(secret_item(&secret_text(), Some(100)), 3).unwrap().id;
    let as_code = NewItem { kind: ItemKind::Code, ..text(&format!("{}\n", secret_text())) };
    assert_eq!(s.insert_or_bump(as_code, 4).unwrap().id, sec);
    let sum = s.item_detail(sec).unwrap().unwrap().summary;
    assert_eq!((sum.kind, sum.secret.is_some(), sum.expires_at), (ItemKind::Code, true, Some(100)));
    assert_eq!(fts_row(&t, sec), (String::new(), String::new()));
}

#[test]
fn secret_on_board_duplicate_stays_masked() {
    let t = temp_store();
    let s = &t.store;
    let id = s.insert_or_bump(secret_item(&secret_text(), Some(100)), 1).unwrap().id;
    let board = s.create_board("Keep").unwrap().id;
    s.add_to_board(id, board).unwrap();
    assert_eq!(expiry_of(s, id), None);
    // Copied again with surrounding blank space; the capture rule marks it with an expiry.
    let again = format!("  {}\r\n", secret_text());
    let out = s.insert_or_bump(secret_item(&again, Some(5_000)), 2).unwrap();
    assert_eq!((out.id, out.is_new), (id, false));
    let d = s.item_detail(id).unwrap().unwrap();
    assert_eq!(d.text.as_deref(), Some(again.as_str()), "the newest text replaces the old");
    assert_eq!(d.summary.board_ids, vec![board]);
    assert!(d.summary.secret.is_some());
    assert_eq!(d.summary.expires_at, None, "a board item never expires");
    assert_eq!(d.summary.copy_count, 2);
    assert_eq!(fts_row(&t, id), (String::new(), String::new()));
    assert!(s.delete_expired_secrets(i64::MAX).unwrap().is_empty());
}

#[test]
fn non_secret_duplicate_of_secret_keeps_mark() {
    let t = temp_store();
    let s = &t.store;
    let id = s.insert_or_bump(secret_item(&secret_text(), Some(100)), 1).unwrap().id;
    // Copied again with hiding off: not detected, so nothing about the mark changes.
    let again = format!("{}\n", secret_text());
    assert_eq!(s.insert_or_bump(text(&again), 2).unwrap().id, id);
    let d = s.item_detail(id).unwrap().unwrap();
    assert_eq!(d.text.as_deref(), Some(again.as_str()));
    assert_eq!((d.summary.secret, d.summary.expires_at), (Some(hikae_lib::model::SecretKind::ApiKey), Some(100)));
    assert_eq!(fts_row(&t, id), (String::new(), String::new()));
}

#[test]
fn image_duplicate_counts() {
    let t = temp_store();
    let s = &t.store;
    let a = image_at(s, 9, 1);
    let b = image_at(s, 9, 2);
    assert_eq!(a, b);
    assert_eq!(copy_count_of(s, a), 2);
    assert_eq!(s.item_detail(a).unwrap().unwrap().summary.last_copied_at, 2);
}

#[test]
fn whitespace_only_is_not_stored() {
    use hikae_lib::ingest::{IngestOutcome, ingest_text};
    use hikae_lib::settings::Settings;
    let t = temp_store();
    let s = &t.store;
    let settings = Settings::default();
    let empty = ingest_text(s, "", "notepad.exe", &settings, false, 1).unwrap();
    let blank = ingest_text(s, "  \n\t ", "notepad.exe", &settings, false, 2).unwrap();
    assert_eq!(empty, IngestOutcome::Ignored);
    assert_eq!(blank, IngestOutcome::Ignored, "same outcome as empty text");
    assert_eq!(text_key("  \n\t "), "");
    assert_eq!(row_count(&t), 0);
}

#[test]
fn append_text_collision_absorbs() {
    let t = temp_store();
    let s = &t.store;
    // The other item: copied twice (its key is "a\nb"), pasted once, on a board.
    let dup = s.insert_or_bump(text("a\nb  "), 1).unwrap().id;
    assert_eq!(s.insert_or_bump(text("a\nb"), 2).unwrap().id, dup);
    s.record_paste(dup, 50).unwrap();
    let board = s.create_board("keep").unwrap().id;
    s.add_to_board(dup, board).unwrap();
    let id = s.insert_or_bump(text("a"), 3).unwrap().id;
    s.record_paste(id, 40).unwrap();
    // The grown text "a\r\nb" has the same key: the collect item absorbs the other one.
    assert_eq!(s.append_text(id, "b", 4, HIDE).unwrap(), Appended::Done { len: 4, secret: false });
    assert_eq!(row_count(&t), 1);
    assert!(s.item_detail(dup).unwrap().is_none());
    let d = s.item_detail(id).unwrap().unwrap();
    assert_eq!(d.text.as_deref(), Some("a\r\nb"));
    assert_eq!(d.summary.board_ids, vec![board]);
    assert_eq!(d.summary.copy_count, 3, "1 + 2");
    assert_eq!(d.summary.use_count, 2, "1 + 1");
    let (created, last_used): (i64, Option<i64>) = raw_conn(&t)
        .query_row("SELECT created_at, last_used_at FROM items WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap();
    assert_eq!((created, last_used), (1, Some(50)), "earliest created, latest used");
    assert_eq!(hash_of(&t, id), text_hash("a\nb").to_vec());
}

#[test]
fn late_link_title_is_not_stored_after_a_duplicate_changed_the_kind() {
    let t = temp_store();
    let s = &t.store;
    let id = s.insert_or_bump(link("https://example.com/zebrapath"), 1).unwrap().id;
    // A copy of the same key, detected as another kind, before the title fetch returns.
    let as_text = NewItem { kind: ItemKind::Text, ..text("https://example.com/zebrapath  ") };
    assert_eq!(s.insert_or_bump(as_text, 2).unwrap().id, id);
    s.set_link_meta(id, titled("Late title"), 3).unwrap();
    let link_rows: i64 =
        raw_conn(&t).query_row("SELECT count(*) FROM link_meta WHERE item_id = ?1", [id], |r| r.get(0)).unwrap();
    assert_eq!(link_rows, 0, "no link meta for an item that is no longer a link");
    assert_eq!(s.item_detail(id).unwrap().unwrap().summary.title, None);
    assert_eq!(fts_row(&t, id).1, "");
    // A link still gets its title.
    let other = s.insert_or_bump(link("https://example.com/other"), 4).unwrap().id;
    s.set_link_meta(other, titled("Quarterly report"), 5).unwrap();
    assert_eq!(s.item_detail(other).unwrap().unwrap().summary.title.as_deref(), Some("Quarterly report"));
}

fn files(paths: &[std::path::PathBuf]) -> NewItem {
    NewItem {
        kind: ItemKind::File,
        payload: Payload::Files(paths.to_vec()),
        color: None,
        source_app: Some("explorer.exe".into()),
        secret: None,
    }
}

fn paths(p: &[&str]) -> Vec<std::path::PathBuf> {
    p.iter().map(std::path::PathBuf::from).collect()
}

#[test]
fn same_files_bump_one_item() {
    let t = temp_store();
    let s = &t.store;
    let list = paths(&[r"C:\Docs\a.txt", r"C:\Docs\b.txt"]);
    let first = s.insert_or_bump(files(&list), 1).unwrap();
    let again = s.insert_or_bump(files(&list), 2).unwrap();
    assert!(first.is_new && !again.is_new);
    assert_eq!(first.id, again.id);
    let sum = s.item_detail(first.id).unwrap().unwrap().summary;
    assert_eq!((sum.copy_count, sum.last_copied_at), (2, 2));
    let reversed: Vec<_> = list.iter().rev().cloned().collect();
    let other = s.insert_or_bump(files(&reversed), 3).unwrap();
    assert!(other.is_new, "another order is another item");
    // The same paths copied as text are a text item, not the file item.
    let as_text = s.insert_or_bump(text(concat!(r"C:\Docs\a.txt", "\n", r"C:\Docs\b.txt")), 4).unwrap();
    assert!(as_text.is_new);
}

#[test]
fn file_item_summary_and_detail() {
    let t = temp_store();
    let s = &t.store;
    let real = t.dir.path().join("real file.txt");
    std::fs::write(&real, b"x").unwrap();
    let gone = t.dir.path().join("gone.txt");
    let list = vec![std::path::PathBuf::from(r"C:\Docs\report.pdf"), real.clone(), gone.clone()];
    let id = s.insert_or_bump(files(&list), 1).unwrap().id;
    let d = s.item_detail(id).unwrap().unwrap();
    assert_eq!(d.summary.kind, ItemKind::File);
    assert_eq!(
        d.summary.files,
        Some(hikae_lib::model::FileSummary {
            first_name: "report.pdf".into(),
            first_folder: r"C:\Docs".into(),
            count: 3,
            dropped: 0,
        })
    );
    let entries = d.files.expect("a file item lists its files");
    let got: Vec<&str> = entries.iter().map(|e| e.path.as_str()).collect();
    let want: Vec<String> = list.iter().map(|p| p.to_string_lossy().into_owned()).collect();
    assert_eq!(got, want);
    assert_eq!((entries[1].name.as_str(), entries[1].exists), ("real file.txt", true));
    assert_eq!(entries[1].folder, t.dir.path().to_string_lossy());
    assert_eq!((entries[2].name.as_str(), entries[2].exists), ("gone.txt", false));
    // Other kinds carry no file fields.
    let note = s.insert_or_bump(text("a note"), 2).unwrap().id;
    let d = s.item_detail(note).unwrap().unwrap();
    assert_eq!((d.summary.files, d.files), (None, None));
}

#[test]
fn file_detail_never_probes_a_network_path() {
    let t = temp_store();
    let s = &t.store;
    let unc = paths(&[r"\\nonexistent.invalid\share\a.txt", r"\\?\UNC\nonexistent.invalid\share\b.txt"]);
    let id = s.insert_or_bump(files(&unc), 1).unwrap().id;
    let entries = s.item_detail(id).unwrap().unwrap().files.unwrap();
    // Unknown counts as present: never shown as missing.
    assert!(entries.iter().all(|e| e.exists));
}

#[test]
fn file_detail_probes_at_most_50_paths() {
    let t = temp_store();
    let s = &t.store;
    let gone: Vec<std::path::PathBuf> = (0..60).map(|n| t.dir.path().join(format!("gone {n}.txt"))).collect();
    let id = s.insert_or_bump(files(&gone), 1).unwrap().id;
    let exists: Vec<bool> = s.item_detail(id).unwrap().unwrap().files.unwrap().iter().map(|e| e.exists).collect();
    // The first 50 are checked; the rest are unknown, so they count as present.
    assert_eq!(exists, [vec![false; 50], vec![true; 10]].concat());
}

#[test]
fn file_drop_over_the_cap_records_dropped() {
    let t = temp_store();
    let s = &t.store;
    let all: Vec<String> = (0..1001).map(|n| format!(r"C:\many\{n}.txt")).collect();
    let (kept, dropped) = hikae_lib::files::cap_paths(all.clone());
    let kept: Vec<std::path::PathBuf> = kept.into_iter().map(Into::into).collect();
    let id = s.insert_prepared(files(&kept).prepare().with_dropped_files(dropped), 1).unwrap().id;
    let sum = s.item_detail(id).unwrap().unwrap().summary;
    let f = sum.files.unwrap();
    assert_eq!((f.count, f.dropped, f.first_name.as_str()), (1000, 1, "0.txt"));
    let Some(Payload::Files(back)) = s.payload(id).unwrap() else { panic!("not files") };
    assert_eq!(back.len(), 1000);
    assert_eq!(back.last().unwrap(), &std::path::PathBuf::from(&all[999]));
}

#[test]
fn file_payload_round_trips() {
    let t = temp_store();
    let s = &t.store;
    let list = paths(&[r"C:\My Docs\report 2026.pdf", r"D:\データ\写真 1.png", r"\\srv\share\a b\c.txt", r"C:\x 👍🏽\y.txt"]);
    let id = s.insert_or_bump(files(&list), 1).unwrap().id;
    assert_eq!(s.payload(id).unwrap(), Some(Payload::Files(list)));
}

#[test]
fn upgrade_secret_pass_skips_files() {
    let t = temp_store();
    let s = &t.store;
    let path = concat!(r"C:\keys\", "gh", "p_", "aB3aB3aB3aB3aB3aB3aB3aB3aB3aB3aB3aB3");
    assert!(hikae_lib::detect::detect_secret(path).is_some());
    let id = s.insert_or_bump(files(&paths(&[path])), 1).unwrap().id;
    assert_eq!(s.mark_existing_secrets().unwrap(), 0);
    assert_eq!(s.item_detail(id).unwrap().unwrap().summary.secret, None);
    assert_eq!(fts_count(&t, "keys"), 1, "still searchable");
}
