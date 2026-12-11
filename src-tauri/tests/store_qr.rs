//! QR text read from images: stored per image, searchable unless secret, kept across OCR
//! re-scans, and listed for the QR backfill.

mod common;

use common::temp_store;
use hikae_lib::model::{Filter, ItemKind, Payload, QrInfo};
use hikae_lib::store::*;

const WIFI: &str = "WIFI:T:WPA;S:home;P:hunter22;;";

fn png(w: u32) -> Vec<u8> {
    let img = image::RgbaImage::from_pixel(w, 3, image::Rgba([10, 20, 30, 255]));
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

/// An image item (`w` makes each one distinct) copied at `at`.
fn image_at(s: &Store, w: u32, at: i64) -> i64 {
    let item = NewItem {
        kind: ItemKind::Image,
        payload: Payload::Image { png: png(w), width: w, height: 3 },
        color: None,
        source_app: None,
        secret: None,
    };
    s.insert_or_bump(item, at).unwrap().id
}

fn ocr(text: &str) -> OcrRow {
    OcrRow { text: text.into(), lang: "en".into(), status: "ok".into(), words: None }
}

fn search(s: &Store, text: &str) -> Vec<i64> {
    let q = SearchQuery { text: text.into(), filter: Filter::All, board_id: None, limit: 50 };
    s.search(&q, 100).unwrap().into_iter().map(|i| i.id).collect()
}

#[test]
fn qr_text_is_searchable() {
    let t = temp_store();
    let s = &t.store;
    let id = image_at(s, 4, 10);
    s.set_ocr(id, ocr("invoice 42"), 11).unwrap();
    s.set_qr(id, "https://qr.example/abc").unwrap();
    assert_eq!(search(s, "qr.example"), vec![id]);
    assert_eq!(search(s, "invoice"), vec![id]);
    assert_eq!(
        s.item_detail(id).unwrap().unwrap().qr,
        Some(QrInfo { text: Some("https://qr.example/abc".into()), secret: false })
    );
}

/// Review Focus 4: no OCR re-scan (new text, or an empty re-read) drops the QR text.
#[test]
fn ocr_rescan_keeps_qr_text() {
    let t = temp_store();
    let s = &t.store;
    let id = image_at(s, 4, 10);
    s.set_ocr(id, ocr("invoice 42"), 11).unwrap();
    s.set_qr(id, "https://qr.example/abc").unwrap();

    s.set_ocr(id, ocr("receipt 7"), 12).unwrap();
    assert_eq!(search(s, "qr.example"), vec![id]);
    assert_eq!(search(s, "receipt"), vec![id]);
    assert!(search(s, "invoice").is_empty());

    s.set_ocr(id, ocr(""), 13).unwrap();
    assert_eq!(search(s, "qr.example"), vec![id]);
    assert_eq!(search(s, "receipt"), vec![id], "an empty re-read keeps the old text");
    assert_eq!(s.qr_text(id).unwrap().as_deref(), Some("https://qr.example/abc"));
}

/// The QR scan can land before OCR (a new copy) or without it (OCR unavailable).
#[test]
fn qr_before_ocr_row() {
    let t = temp_store();
    let s = &t.store;
    let id = image_at(s, 4, 10);
    s.set_qr(id, "https://qr.example/abc").unwrap();
    assert_eq!(s.pending_ocr(10).unwrap(), vec![id], "a QR-only row still awaits OCR");
    assert_eq!(s.item_detail(id).unwrap().unwrap().ocr_status, None);
    assert_eq!(search(s, "qr.example"), vec![id]);

    s.set_ocr(id, ocr("invoice 42"), 11).unwrap();
    assert!(s.pending_ocr(10).unwrap().is_empty());
    let d = s.item_detail(id).unwrap().unwrap();
    assert_eq!(d.ocr_status.as_deref(), Some("ok"));
    assert_eq!(d.ocr_text.as_deref(), Some("invoice 42"));
    assert_eq!(s.qr_text(id).unwrap().as_deref(), Some("https://qr.example/abc"));
    assert_eq!(search(s, "qr.example"), vec![id]);
    assert_eq!(search(s, "invoice"), vec![id]);
}

#[test]
fn secret_qr_is_hidden() {
    let t = temp_store();
    let s = &t.store;
    let id = image_at(s, 4, 10);
    s.set_ocr(id, ocr("router label"), 11).unwrap();
    s.set_qr(id, WIFI).unwrap();
    assert!(search(s, "hunter22").is_empty());
    assert!(search(s, "WIFI").is_empty());
    assert_eq!(search(s, "router"), vec![id]);

    // An OCR re-scan rebuilds the search entry: it must not add the secret either.
    s.set_ocr(id, ocr("router label 2"), 12).unwrap();
    assert!(search(s, "hunter22").is_empty());

    let d = s.item_detail(id).unwrap().unwrap();
    assert_eq!(d.qr, Some(QrInfo { text: None, secret: true }));
    assert_eq!(s.qr_text(id).unwrap().as_deref(), Some(WIFI));
    // The image itself is not a secret and does not expire.
    assert_eq!(d.summary.secret, None);
    assert_eq!(d.summary.expires_at, None);
}

/// Terms under 3 characters take the LIKE path: it matches non-secret QR text, never a secret.
#[test]
fn short_search_matches_qr_text_but_never_a_secret() {
    let t = temp_store();
    let s = &t.store;
    let open = image_at(s, 4, 10);
    let secret = image_at(s, 5, 20);
    s.set_qr(open, "https://qr.example/zq").unwrap();
    s.set_qr(secret, "WIFI:T:WPA;S:home;P:xjv81q;;").unwrap();
    assert_eq!(search(s, "zq"), vec![open]);
    assert!(search(s, "xj").is_empty());
    assert!(search(s, "81").is_empty());
}

#[test]
fn pending_qr_lists_unscanned_images() {
    let t = temp_store();
    let s = &t.store;
    let a = image_at(s, 4, 10);
    let b = image_at(s, 5, 20);
    let c = image_at(s, 6, 30);
    let text = NewItem {
        kind: ItemKind::Text,
        payload: Payload::Text("plain".into()),
        color: None,
        source_app: None,
        secret: None,
    };
    s.insert_or_bump(text, 40).unwrap();
    s.set_ocr(b, ocr("b"), 21).unwrap();
    s.set_qr(c, "").unwrap();
    assert_eq!(s.pending_qr(10).unwrap(), vec![b, a]);
    assert_eq!(s.pending_qr(1).unwrap(), vec![b]);
}

/// A scan that never completes (the app aborted inside the decoder) leaves the mark: the image
/// is not listed again, and its OCR row and search entry are kept.
#[test]
fn begin_qr_scan_takes_the_image_off_pending_qr() {
    let t = temp_store();
    let s = &t.store;
    let fresh = image_at(s, 4, 10);
    let ocrd = image_at(s, 5, 20);
    s.set_ocr(ocrd, ocr("invoice 42"), 21).unwrap();
    s.begin_qr_scan(fresh).unwrap();
    s.begin_qr_scan(ocrd).unwrap();
    assert!(s.pending_qr(10).unwrap().is_empty());
    assert_eq!(s.qr_text(fresh).unwrap().as_deref(), Some(""));
    assert_eq!(s.pending_ocr(10).unwrap(), vec![fresh], "the mark is not an OCR result");
    assert_eq!(search(s, "invoice"), vec![ocrd]);
    assert_eq!(s.item_detail(ocrd).unwrap().unwrap().qr, None);
}

#[test]
fn empty_qr_reads_as_none() {
    let t = temp_store();
    let s = &t.store;
    let id = image_at(s, 4, 10);
    assert_eq!(s.item_detail(id).unwrap().unwrap().qr, None, "not scanned");
    assert_eq!(s.qr_text(id).unwrap(), None);
    s.set_qr(id, "").unwrap();
    assert_eq!(s.item_detail(id).unwrap().unwrap().qr, None, "scanned, none found");
    assert_eq!(s.qr_text(id).unwrap().as_deref(), Some(""));
    assert!(s.pending_qr(10).unwrap().is_empty());
}
