//! Background worker that makes copied images searchable with the built-in offline
//! Windows OCR (spec section 6.8).
//!
//! It also reads the QR codes in each image (`crate::qr::scan`), with or without OCR.
//!
//! Never logs recognized or QR text; only item ids, statuses and counts.

use std::borrow::Cow;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, OnceLock};
use std::thread::JoinHandle;

use image::RgbaImage;
use image::imageops::{self, FilterType};
use serde_json::json;
use tauri::{AppHandle, Emitter};
use windows::Globalization::Language;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;
use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows::core::HSTRING;

use crate::model::{OcrWordBox, Payload};
use crate::store::{OcrRow, Store, StoreError};

const BATCH: u32 = 16;

/// Only the most recent this-many images are re-scanned for word boxes.
pub const BACKFILL_CAP: u32 = 500;
/// Pause between backfill images, so the CPU stays mostly idle.
pub const BACKFILL_GAP_MS: u64 = 2000;
/// Pause while the popup is open.
const BACKFILL_WAIT_MS: u64 = 60_000;

pub enum OcrOutcome {
    Text { text: String, lang: String, words: Vec<OcrWordBox> },
    /// No OCR recognizer is installed for the user's languages or English.
    Unavailable,
}

/// The user's profile languages first, then English; `None` if no recognizer is installed.
fn engine() -> Option<OcrEngine> {
    OcrEngine::TryCreateFromUserProfileLanguages().ok().or_else(|| {
        let en = Language::CreateLanguage(&HSTRING::from("en-US")).ok()?;
        OcrEngine::TryCreateFromLanguage(&en).ok()
    })
}

/// Whether an OCR recognizer is installed. Checked once per process.
pub fn ocr_available() -> bool {
    static AVAILABLE: OnceLock<bool> = OnceLock::new();
    *AVAILABLE.get_or_init(|| engine().is_some())
}

/// Recognizes the text in `img`, lines joined with `\n`.
pub fn recognize(img: &RgbaImage) -> windows::core::Result<OcrOutcome> {
    let Some(engine) = engine() else {
        return Ok(OcrOutcome::Unavailable);
    };
    let (original_width, original_height) = img.dimensions();
    let img = downscale_to_fit(img, OcrEngine::MaxImageDimension()?);
    let (w, h) = img.dimensions();

    // RGBA -> premultiplied BGRA8, the layout SoftwareBitmap::CreateCopyFromBuffer expects.
    let mut bgra = Vec::with_capacity(img.as_raw().len());
    for p in img.pixels() {
        let [r, g, b, a] = p.0;
        let pm = |c: u8| ((c as u16 * a as u16 + 127) / 255) as u8;
        bgra.extend_from_slice(&[pm(b), pm(g), pm(r), a]);
    }
    let writer = DataWriter::new()?;
    writer.WriteBytes(&bgra)?;
    let buffer = writer.DetachBuffer()?;
    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(&buffer, BitmapPixelFormat::Bgra8, w as i32, h as i32)?;

    let result = engine.RecognizeAsync(&bitmap)?.join()?;
    let mut lines = Vec::new();
    let mut words = Vec::new();
    for line in result.Lines()? {
        lines.push(line.Text()?.to_string_lossy());
        for word in line.Words()? {
            // BoundingRect is in pixels of the bitmap handed to the engine (the downscaled one).
            let r = word.BoundingRect()?;
            words.push(OcrWordBox { t: word.Text()?.to_string_lossy(), x: r.X, y: r.Y, w: r.Width, h: r.Height });
        }
    }
    let words = scale_words(words, original_width as f32 / w as f32, original_height as f32 / h as f32);
    let lang = engine.RecognizerLanguage()?.LanguageTag()?.to_string_lossy();
    Ok(OcrOutcome::Text { text: lines.join("\n"), lang, words })
}

/// Maps boxes from the OCR input bitmap back to the original image: x and w by `fx`
/// (original width / OCR input width), y and h by `fy` (the same for heights), since the
/// downscale rounds each side separately.
pub(crate) fn scale_words(mut words: Vec<OcrWordBox>, fx: f32, fy: f32) -> Vec<OcrWordBox> {
    if fx != 1.0 || fy != 1.0 {
        for b in &mut words {
            b.x *= fx;
            b.y *= fy;
            b.w *= fx;
            b.h *= fy;
        }
    }
    words
}

/// Shrinks `img` so neither side exceeds `max_dim`, keeping the aspect ratio.
/// Images that already fit are returned borrowed.
pub fn downscale_to_fit(img: &RgbaImage, max_dim: u32) -> Cow<'_, RgbaImage> {
    let (w, h) = img.dimensions();
    let longest = w.max(h);
    if longest <= max_dim {
        return Cow::Borrowed(img);
    }
    let scale = |side: u32| {
        let s = (side as u64 * max_dim as u64 + longest as u64 / 2) / longest as u64;
        (s as u32).clamp(1, max_dim)
    };
    Cow::Owned(imageops::resize(img, scale(w), scale(h), FilterType::Triangle))
}

/// Starts the OCR worker on a below-normal-priority thread. It first processes images left
/// pending by earlier runs, then re-scans the pending images whenever an id arrives on `rx`,
/// one image at a time.
pub fn spawn_worker(store: Arc<Store>, rx: Receiver<i64>, app: AppHandle) -> JoinHandle<()> {
    std::thread::spawn(move || {
        // SAFETY: plain Win32/WinRT calls on the current thread with valid arguments.
        unsafe {
            if let Err(e) = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) {
                log::warn!("lowering ocr thread priority failed: {e}");
            }
            if let Err(e) = RoInitialize(RO_INIT_MULTITHREADED) {
                log::warn!("ocr thread RoInitialize failed: {e}");
            }
        }
        let mut emit = |id: i64| {
            let _ = app.emit("history-changed", json!({ "id": id, "isNew": false }));
        };
        drain(&store, &ocr_png, &qr_png, &mut emit);
        let popup_visible = || crate::popup::is_visible(&app);
        // After the pending images are done, re-OCR old screenshots one at a time, then scan
        // the images not yet read for QR codes (that one runs even without OCR). A new copy
        // always preempts both. Once one reports Done it is not run again until the next copy.
        let mut backfilling = ocr_available();
        let mut qr_backfilling = true;
        loop {
            let step = if backfilling {
                Some((backfill_step(&store, &ocr_png, &popup_visible), &mut backfilling))
            } else if qr_backfilling {
                Some((qr_backfill_step(&store, &qr_png, &popup_visible), &mut qr_backfilling))
            } else {
                None
            };
            let wait = if let Some((step, running)) = step {
                match step {
                    BackfillStep::Done => {
                        *running = false;
                        continue;
                    }
                    BackfillStep::Waited => BACKFILL_WAIT_MS,
                    BackfillStep::Processed { id, text_changed } => {
                        if text_changed {
                            emit(id);
                        }
                        BACKFILL_GAP_MS
                    }
                }
            } else {
                match rx.recv() {
                    Ok(_) => 0,
                    Err(_) => return,
                }
            };
            if wait > 0 {
                match rx.recv_timeout(std::time::Duration::from_millis(wait)) {
                    Ok(_) => {}
                    Err(RecvTimeoutError::Timeout) => continue,
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
            while rx.try_recv().is_ok() {}
            drain(&store, &ocr_png, &qr_png, &mut emit);
            backfilling = ocr_available();
            qr_backfilling = true;
        }
    })
}

fn row(status: &str) -> OcrRow {
    OcrRow { text: String::new(), lang: String::new(), status: status.into(), words: None }
}

fn ocr_png(png: &[u8]) -> OcrRow {
    let Some(img) = crate::imaging::decode_png(png) else {
        log::warn!("ocr: decoding image failed");
        return row("failed");
    };
    match recognize(&img) {
        Ok(OcrOutcome::Text { text, lang, words }) => OcrRow { text, lang, status: "ok".into(), words: Some(words) },
        Ok(OcrOutcome::Unavailable) => row("unavailable"),
        Err(e) => {
            log::warn!("ocr: recognition failed: {e}");
            row("failed")
        }
    }
}

/// The QR codes in a PNG; an image that cannot be decoded has none (stored as `""`, so it is
/// not scanned again).
fn qr_png(png: &[u8]) -> Vec<String> {
    match crate::imaging::decode_png(png) {
        Some(img) => crate::qr::scan(&img),
        None => {
            log::warn!("qr: decoding image failed");
            Vec::new()
        }
    }
}

/// Runs `ocr` on every pending image until none are left or the store stops making progress.
fn drain(
    store: &Store,
    ocr: &dyn Fn(&[u8]) -> OcrRow,
    qr: &dyn Fn(&[u8]) -> Vec<String>,
    on_update: &mut dyn FnMut(i64),
) {
    loop {
        let batch = match store.pending_ocr(BATCH) {
            Ok(b) => b,
            Err(e) => {
                log::warn!("ocr scan failed ({})", crate::dedupe::error_kind(&e));
                return;
            }
        };
        if batch.is_empty() {
            return;
        }
        let mut progressed = false;
        for id in batch {
            let png = match store.payload(id) {
                Ok(Some(Payload::Image { png, .. })) => Some(png),
                // Not an image: marked failed, and never scanned for QR codes.
                Ok(Some(Payload::Text(_) | Payload::Files(_))) => None,
                Ok(None) => {
                    // Deleted since the scan; no longer pending.
                    progressed = true;
                    continue;
                }
                Err(e) => {
                    log::warn!("loading image failed id={id} ({})", crate::dedupe::error_kind(&e));
                    continue;
                }
            };
            let r = png.as_deref().map_or_else(|| row("failed"), ocr);
            let status = r.status.clone();
            match store.set_ocr(id, r, crate::now_ms()) {
                Ok(()) => {
                    log::info!("ocr id={id} status={status}");
                    progressed = true;
                    // Whatever OCR found (or if it is unavailable), the QR scan runs too, and the
                    // list refreshes once for both.
                    // An image the QR backfill already read is not scanned again. A failure is
                    // logged; the QR backfill retries an image left unscanned.
                    if let Some(png) = &png
                        && matches!(store.qr_text(id), Ok(None))
                    {
                        let _ = scan_and_store_qr(store, id, png, qr);
                    }
                    on_update(id);
                }
                Err(e) if e.is_constraint() => {
                    log::debug!("ocr dropped id={id}: item gone");
                    progressed = true;
                }
                Err(e) => log::warn!("storing ocr failed id={id} ({})", crate::dedupe::error_kind(&e)),
            }
        }
        if !progressed {
            return;
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum BackfillStep {
    /// Nothing left to backfill (or no recognizer installed).
    Done,
    /// The popup is open; try again later.
    Waited,
    /// One image was re-scanned (or skipped as broken). `text_changed`: its OCR text
    /// differs from before, so the list needs a refresh; new boxes alone don't.
    Processed { id: i64, text_changed: bool },
}

/// Re-OCRs the next recent screenshot that has no word boxes yet.
pub(crate) fn backfill_step(
    store: &Store,
    ocr: &dyn Fn(&[u8]) -> OcrRow,
    popup_visible: &dyn Fn() -> bool,
) -> BackfillStep {
    backfill_step_with(store, ocr, popup_visible, &|id| store.payload(id))
}

/// `backfill_step` with the payload loader injectable. A per-item failure marks the item as
/// attempted and moves on, so one broken image never blocks or starves the older ones.
fn backfill_step_with(
    store: &Store,
    ocr: &dyn Fn(&[u8]) -> OcrRow,
    popup_visible: &dyn Fn() -> bool,
    load: &dyn Fn(i64) -> Result<Option<Payload>, crate::store::StoreError>,
) -> BackfillStep {
    let id = match store.pending_word_backfill(BACKFILL_CAP, 1) {
        Ok(ids) => match ids.first() {
            Some(&id) => id,
            None => return BackfillStep::Done,
        },
        Err(e) => {
            // A persistent database error won't clear by waiting; the next copy re-arms us.
            log::warn!("ocr backfill scan failed ({})", crate::dedupe::error_kind(&e));
            return BackfillStep::Done;
        }
    };
    if popup_visible() {
        return BackfillStep::Waited;
    }
    let give_up = |why: &str| {
        if let Err(e) = store.mark_words_attempted(id) {
            log::warn!("ocr backfill: marking id={id} failed ({})", crate::dedupe::error_kind(&e));
        }
        log::warn!("ocr backfill skipped id={id}: {why}");
        BackfillStep::Processed { id, text_changed: false }
    };
    let r = match load(id) {
        Ok(Some(Payload::Image { png, .. })) => ocr(&png),
        Ok(Some(Payload::Text(_) | Payload::Files(_))) => return give_up("not an image"),
        // Deleted meanwhile; the deletion refreshed the list itself.
        Ok(None) => return BackfillStep::Processed { id, text_changed: false },
        Err(e) => return give_up(&format!("loading image failed ({})", crate::dedupe::error_kind(&e))),
    };
    if r.status == "unavailable" {
        return BackfillStep::Done;
    }
    let status = r.status.clone();
    // Only new text needs a list refresh (search hits, previews); new boxes alone don't.
    // An unreadable old text counts as changed, so the list is never left stale.
    // An empty re-scan keeps the old text (see `set_ocr`), so it changes nothing visible.
    let text_changed = r.words.is_some()
        && store.ocr_text(id).map_or(true, |old| match old.as_deref() {
            Some(o) if r.text.is_empty() && !o.is_empty() => false,
            o => o != Some(&r.text),
        });
    let stored = if r.words.is_some() { store.set_ocr(id, r, crate::now_ms()) } else { store.mark_words_attempted(id) };
    match stored {
        Ok(()) => log::info!("ocr backfill id={id} status={status}"),
        Err(e) if e.is_constraint() => {
            log::debug!("ocr backfill dropped id={id}: item gone");
            return BackfillStep::Processed { id, text_changed: false };
        }
        Err(e) => return give_up(&format!("storing failed ({})", crate::dedupe::error_kind(&e))),
    }
    BackfillStep::Processed { id, text_changed }
}

/// Logs a failed QR store call by the error's kind (never its message, never QR text).
fn log_qr_store_error(what: &str, id: i64, e: &StoreError) {
    if e.is_constraint() {
        log::debug!("qr dropped id={id}: item gone");
    } else {
        log::warn!("{what} failed id={id} ({})", crate::dedupe::error_kind(e));
    }
}

/// Stores the QR codes found in image `id`, joined with line breaks (none: `""`). Logs the id
/// and the count, never the text.
fn store_qr(store: &Store, id: i64, codes: Vec<String>) -> Result<(), StoreError> {
    let count = codes.len();
    let stored = store.set_qr(id, &codes.join("\n"));
    match &stored {
        Ok(()) => log::info!("qr id={id} codes={count}"),
        Err(e) => log_qr_store_error("storing qr", id, e),
    }
    stored
}

/// Scans image `id` for QR codes and stores them; returns how many were found. The image is
/// marked as scanned (nothing found) first: the decoder can panic on crafted input and release
/// builds abort on panic, so a crash costs only this image's QR text and the image is never
/// picked again at the next start. No scan runs when the mark cannot be stored.
fn scan_and_store_qr(store: &Store, id: i64, png: &[u8], qr: &dyn Fn(&[u8]) -> Vec<String>) -> Result<usize, StoreError> {
    store.begin_qr_scan(id).inspect_err(|e| log_qr_store_error("marking qr scan", id, e))?;
    let codes = qr(png);
    let count = codes.len();
    store_qr(store, id, codes)?;
    Ok(count)
}

/// Scans the next image not yet scanned for QR codes (the newest first). Runs whether or not
/// OCR is available. `text_changed`: codes were found, so search hits and the QR line change.
pub(crate) fn qr_backfill_step(
    store: &Store,
    qr: &dyn Fn(&[u8]) -> Vec<String>,
    popup_visible: &dyn Fn() -> bool,
) -> BackfillStep {
    let id = match store.pending_qr(1) {
        Ok(ids) => match ids.first() {
            Some(&id) => id,
            None => return BackfillStep::Done,
        },
        Err(e) => {
            // A persistent database error won't clear by waiting; the next copy re-arms us.
            log::warn!("qr backfill scan failed ({})", crate::dedupe::error_kind(&e));
            return BackfillStep::Done;
        }
    };
    if popup_visible() {
        return BackfillStep::Waited;
    }
    let stored = match store.payload(id) {
        Ok(Some(Payload::Image { png, .. })) => scan_and_store_qr(store, id, &png, qr),
        // Deleted meanwhile; the deletion refreshed the list itself.
        Ok(None) => return BackfillStep::Processed { id, text_changed: false },
        // Stored as "none found", so one broken item never blocks the older ones.
        Ok(Some(Payload::Text(_) | Payload::Files(_))) => store_qr(store, id, Vec::new()).map(|()| 0),
        Err(e) => {
            log::warn!("qr backfill: loading image failed id={id} ({})", crate::dedupe::error_kind(&e));
            store_qr(store, id, Vec::new()).map(|()| 0)
        }
    };
    match stored {
        Ok(found) => BackfillStep::Processed { id, text_changed: found > 0 },
        Err(e) if e.is_constraint() => BackfillStep::Processed { id, text_changed: false },
        // Retrying the same image every few seconds would not help; the next copy re-arms us.
        Err(_) => BackfillStep::Done,
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::io::Cursor;

    use super::*;
    use crate::model::{Filter, ItemKind};
    use crate::store::{NewItem, SearchQuery};

    fn open() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("hikae.db"), &[7; 32]).unwrap();
        (dir, store)
    }

    fn image_item(s: &Store, shade: u8, at: i64) -> i64 {
        let img = RgbaImage::from_pixel(4, 3, image::Rgba([shade, shade, shade, 255]));
        let mut png = Vec::new();
        img.write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let item = NewItem {
            kind: ItemKind::Image,
            payload: Payload::Image { png, width: 4, height: 3 },
            color: None,
            source_app: None,
            secret: None,
        };
        s.insert_or_bump(item, at).unwrap().id
    }

    fn no_qr(_: &[u8]) -> Vec<String> {
        Vec::new()
    }

    fn search(s: &Store, text: &str) -> Vec<i64> {
        let q = SearchQuery { text: text.into(), filter: Filter::All, board_id: None, limit: 10 };
        s.search(&q, 10).unwrap().into_iter().map(|i| i.id).collect()
    }

    #[test]
    fn downscale_respects_max_dimension() {
        let big = RgbaImage::new(5000, 1000);
        let out = downscale_to_fit(&big, 2600);
        assert!(matches!(out, Cow::Owned(_)));
        assert_eq!(out.dimensions(), (2600, 520));

        let small = RgbaImage::new(800, 600);
        let out = downscale_to_fit(&small, 2600);
        assert!(matches!(out, Cow::Borrowed(_)));
        assert_eq!(out.dimensions(), (800, 600));
    }

    #[test]
    fn scale_words_maps_back_to_original() {
        let b = |x, y, w, h| OcrWordBox { t: "a".into(), x, y, w, h };
        assert_eq!(scale_words(vec![b(10.0, 20.0, 30.0, 40.0)], 2.0, 2.0), vec![b(20.0, 40.0, 60.0, 80.0)]);
        assert_eq!(scale_words(vec![b(1.0, 2.0, 3.0, 4.0)], 1.0, 1.0), vec![b(1.0, 2.0, 3.0, 4.0)]);
    }

    #[test]
    fn scale_words_uses_separate_axes() {
        let b = |x, y, w, h| OcrWordBox { t: "a".into(), x, y, w, h };
        assert_eq!(scale_words(vec![b(10.0, 10.0, 10.0, 10.0)], 2.0, 3.0), vec![b(20.0, 30.0, 20.0, 30.0)]);
    }

    #[test]
    fn drain_processes_each_pending_image_once_and_indexes_text() {
        let (_dir, s) = open();
        let a = image_item(&s, 10, 1);
        let b = image_item(&s, 200, 2);
        let calls = Cell::new(0);
        let ocr = |_: &[u8]| {
            calls.set(calls.get() + 1);
            OcrRow { text: "invoice number".into(), lang: "en-US".into(), status: "ok".into(), words: None }
        };
        let updated = RefCell::new(Vec::new());
        drain(&s, &ocr, &no_qr, &mut |id| updated.borrow_mut().push(id));

        assert_eq!(calls.get(), 2);
        assert_eq!(*updated.borrow(), vec![b, a]);
        assert!(s.pending_ocr(10).unwrap().is_empty());
        let mut found = search(&s, "invoice");
        found.sort();
        assert_eq!(found, vec![a, b]);

        drain(&s, &ocr, &no_qr, &mut |_| panic!("nothing left to process"));
        assert_eq!(calls.get(), 2);
    }

    #[test]
    fn drain_ignores_items_deleted_during_recognition() {
        let (_dir, s) = open();
        let id = image_item(&s, 10, 1);
        let ocr = |_: &[u8]| {
            s.delete_item(id).unwrap();
            OcrRow { text: "gone".into(), lang: "en-US".into(), status: "ok".into(), words: None }
        };
        drain(&s, &ocr, &no_qr, &mut |_| panic!("deleted item must not be reported"));
        assert!(s.pending_ocr(10).unwrap().is_empty());
    }

    fn ok_no_words(s: &Store, id: i64) {
        s.set_ocr(id, OcrRow { text: "old".into(), lang: "en".into(), status: "ok".into(), words: None }, 1).unwrap();
    }

    #[test]
    fn backfill_waits_while_popup_visible() {
        let (_dir, s) = open();
        let id = image_item(&s, 10, 1);
        ok_no_words(&s, id);
        let ocr = |_: &[u8]| -> OcrRow { panic!("must not run while the popup is visible") };
        assert_eq!(backfill_step(&s, &ocr, &|| true), BackfillStep::Waited);
        assert_eq!(s.pending_word_backfill(10, 10).unwrap(), vec![id]);
    }

    #[test]
    fn backfill_stores_empty_words_when_none_found() {
        let (_dir, s) = open();
        let id = image_item(&s, 10, 1);
        ok_no_words(&s, id);
        let ocr = |_: &[u8]| OcrRow { text: String::new(), lang: "en".into(), status: "ok".into(), words: Some(vec![]) };
        assert_eq!(backfill_step(&s, &ocr, &|| false), BackfillStep::Processed { id, text_changed: false });
        assert_eq!(s.item_detail(id).unwrap().unwrap().ocr_words, Some(vec![]));
        assert!(s.pending_word_backfill(10, 10).unwrap().is_empty());
        assert_eq!(backfill_step(&s, &ocr, &|| false), BackfillStep::Done);
    }

    #[test]
    fn rescan_with_no_text_keeps_old_text() {
        let (_dir, s) = open();
        let id = image_item(&s, 10, 1);
        s.set_ocr(id, OcrRow { text: "hello".into(), lang: "en".into(), status: "ok".into(), words: None }, 1).unwrap();
        let ocr = |_: &[u8]| OcrRow { text: String::new(), lang: "en".into(), status: "ok".into(), words: Some(vec![]) };
        backfill_step(&s, &ocr, &|| false);
        let d = s.item_detail(id).unwrap().unwrap();
        assert_eq!(d.ocr_text.as_deref(), Some("hello"));
        assert_eq!(d.ocr_words, Some(vec![]));
        assert_eq!(search(&s, "hello"), vec![id]);
        assert!(s.pending_word_backfill(10, 10).unwrap().is_empty());
    }

    #[test]
    fn backfill_marks_failed_attempt_so_it_is_not_retried() {
        let (_dir, s) = open();
        let id = image_item(&s, 10, 1);
        ok_no_words(&s, id);
        let ocr = |_: &[u8]| row("failed");
        assert_eq!(backfill_step(&s, &ocr, &|| false), BackfillStep::Processed { id, text_changed: false });
        assert!(s.pending_word_backfill(10, 10).unwrap().is_empty());
    }

    #[test]
    fn backfill_refreshes_the_list_only_when_the_text_changed() {
        let (_dir, s) = open();
        let same = image_item(&s, 10, 1);
        let changed = image_item(&s, 200, 2);
        ok_no_words(&s, same);
        ok_no_words(&s, changed);
        let word = OcrWordBox { t: "old".into(), x: 1.0, y: 2.0, w: 3.0, h: 4.0 };
        // Newest first: `changed` gets new text, then `same` only gains boxes.
        let texts = RefCell::new(vec!["old", "new"]);
        let ocr = |_: &[u8]| OcrRow {
            text: texts.borrow_mut().pop().unwrap().into(),
            lang: "en".into(),
            status: "ok".into(),
            words: Some(vec![word.clone()]),
        };
        assert_eq!(backfill_step(&s, &ocr, &|| false), BackfillStep::Processed { id: changed, text_changed: true });
        assert_eq!(backfill_step(&s, &ocr, &|| false), BackfillStep::Processed { id: same, text_changed: false });
        assert_eq!(s.item_detail(same).unwrap().unwrap().ocr_words, Some(vec![word.clone()]));
        assert_eq!(s.item_detail(changed).unwrap().unwrap().ocr_text.as_deref(), Some("new"));
    }

    #[test]
    fn backfill_does_not_refresh_for_an_item_deleted_meanwhile() {
        let (_dir, s) = open();
        let id = image_item(&s, 10, 1);
        ok_no_words(&s, id);
        let ocr = |_: &[u8]| -> OcrRow { panic!("nothing to recognize") };
        let load = |_: i64| Ok(None);
        assert_eq!(backfill_step_with(&s, &ocr, &|| false, &load), BackfillStep::Processed { id, text_changed: false });
    }

    #[test]
    fn backfill_moves_past_an_item_whose_payload_cannot_load() {
        let (_dir, s) = open();
        let older = image_item(&s, 10, 1);
        let broken = image_item(&s, 200, 2);
        ok_no_words(&s, older);
        ok_no_words(&s, broken);
        let load = |id: i64| {
            if id == broken { Err(crate::store::StoreError::Invalid("boom".into())) } else { s.payload(id) }
        };
        let ocr = |_: &[u8]| OcrRow { text: "new".into(), lang: "en".into(), status: "ok".into(), words: Some(vec![]) };
        assert_eq!(backfill_step_with(&s, &ocr, &|| false, &load), BackfillStep::Processed { id: broken, text_changed: false });
        assert_eq!(s.pending_word_backfill(10, 10).unwrap(), vec![older]);
        assert_eq!(backfill_step_with(&s, &ocr, &|| false, &load), BackfillStep::Processed { id: older, text_changed: true });
        assert_eq!(backfill_step_with(&s, &ocr, &|| false, &load), BackfillStep::Done);
    }

    #[test]
    fn drain_scans_qr_after_ocr_and_updates_once() {
        let (_dir, s) = open();
        let a = image_item(&s, 10, 1);
        let b = image_item(&s, 200, 2);
        let ocr = |_: &[u8]| OcrRow { text: "invoice number".into(), lang: "en".into(), status: "ok".into(), words: None };
        let scans = Cell::new(0);
        let qr = |_: &[u8]| {
            scans.set(scans.get() + 1);
            vec!["https://qr.example/a".to_string(), "second".to_string()]
        };
        let updated = RefCell::new(Vec::new());
        drain(&s, &ocr, &qr, &mut |id| updated.borrow_mut().push(id));

        assert_eq!(*updated.borrow(), vec![b, a], "one update per image");
        assert_eq!(scans.get(), 2);
        for id in [a, b] {
            assert_eq!(s.ocr_text(id).unwrap().as_deref(), Some("invoice number"));
            assert_eq!(s.qr_text(id).unwrap().as_deref(), Some(["https://qr.example/a", "second"].join("\n").as_str()));
        }
        let mut found = search(&s, "qr.example");
        found.sort();
        assert_eq!(found, vec![a, b]);
        assert!(s.pending_qr(10).unwrap().is_empty());
    }

    #[test]
    fn drain_runs_qr_when_ocr_is_unavailable() {
        let (_dir, s) = open();
        let id = image_item(&s, 10, 1);
        let qr = |_: &[u8]| vec!["https://qr.example/a".to_string()];
        drain(&s, &|_: &[u8]| row("unavailable"), &qr, &mut |_| {});
        assert_eq!(s.qr_text(id).unwrap().as_deref(), Some("https://qr.example/a"));
        assert_eq!(search(&s, "qr.example"), vec![id]);
    }

    #[test]
    fn qr_backfill_scans_one_image_then_is_done() {
        let (_dir, s) = open();
        let id = image_item(&s, 10, 1);
        ok_no_words(&s, id);
        let qr = |_: &[u8]| vec!["https://qr.example/a".to_string()];
        assert_eq!(qr_backfill_step(&s, &qr, &|| false), BackfillStep::Processed { id, text_changed: true });
        assert_eq!(s.qr_text(id).unwrap().as_deref(), Some("https://qr.example/a"));
        assert_eq!(qr_backfill_step(&s, &qr, &|| false), BackfillStep::Done);
    }

    #[test]
    fn qr_backfill_stores_none_found_without_a_refresh() {
        let (_dir, s) = open();
        let id = image_item(&s, 10, 1);
        assert_eq!(qr_backfill_step(&s, &no_qr, &|| false), BackfillStep::Processed { id, text_changed: false });
        assert_eq!(s.qr_text(id).unwrap().as_deref(), Some(""));
        assert_eq!(qr_backfill_step(&s, &no_qr, &|| false), BackfillStep::Done);
    }

    #[test]
    fn qr_backfill_waits_while_popup_visible() {
        let (_dir, s) = open();
        let id = image_item(&s, 10, 1);
        let qr = |_: &[u8]| -> Vec<String> { panic!("must not run while the popup is visible") };
        assert_eq!(qr_backfill_step(&s, &qr, &|| true), BackfillStep::Waited);
        assert_eq!(s.pending_qr(10).unwrap(), vec![id]);
    }

    /// The decoder can panic on crafted input, and release builds abort on panic: the image is
    /// marked as scanned before the scan starts, in the drain and in the backfill.
    #[test]
    fn drain_marks_the_image_before_scanning() {
        let (_dir, s) = open();
        let id = image_item(&s, 10, 1);
        let ocr = |_: &[u8]| row("unavailable");
        let qr = |_: &[u8]| {
            assert_eq!(s.qr_text(id).unwrap().as_deref(), Some(""), "marked before the scan");
            vec!["https://qr.example/a".to_string()]
        };
        drain(&s, &ocr, &qr, &mut |_| {});
        assert_eq!(s.qr_text(id).unwrap().as_deref(), Some("https://qr.example/a"));
    }

    #[test]
    fn qr_backfill_marks_the_image_before_scanning() {
        let (_dir, s) = open();
        let id = image_item(&s, 10, 1);
        let qr = |_: &[u8]| {
            assert_eq!(s.qr_text(id).unwrap().as_deref(), Some(""), "marked before the scan");
            vec!["https://qr.example/a".to_string()]
        };
        assert_eq!(qr_backfill_step(&s, &qr, &|| false), BackfillStep::Processed { id, text_changed: true });
        assert_eq!(s.qr_text(id).unwrap().as_deref(), Some("https://qr.example/a"));
    }

    /// Stands in for an abort inside the decoder: the step never returns.
    fn crash(_: &[u8]) -> Vec<String> {
        panic!("decoder crashed (test)")
    }

    #[test]
    fn an_interrupted_qr_backfill_scan_is_not_picked_again() {
        let (_dir, s) = open();
        let id = image_item(&s, 10, 1);
        let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| qr_backfill_step(&s, &crash, &|| false)));
        assert!(run.is_err());
        assert!(s.pending_qr(10).unwrap().is_empty());
        assert_eq!(s.qr_text(id).unwrap().as_deref(), Some(""));
        assert_eq!(qr_backfill_step(&s, &crash, &|| false), BackfillStep::Done);
    }

    #[test]
    fn an_interrupted_drain_scan_is_not_picked_again() {
        let (_dir, s) = open();
        let id = image_item(&s, 10, 1);
        let ocr = |_: &[u8]| OcrRow { text: "invoice".into(), lang: "en".into(), status: "ok".into(), words: None };
        let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| drain(&s, &ocr, &crash, &mut |_| {})));
        assert!(run.is_err());
        assert!(s.pending_qr(10).unwrap().is_empty());
        assert_eq!(qr_backfill_step(&s, &crash, &|| false), BackfillStep::Done);
        assert_eq!(search(&s, "invoice"), vec![id], "the OCR result is kept");
    }

    #[test]
    fn drain_does_not_rescan_an_image_already_scanned_for_qr() {
        let (_dir, s) = open();
        let id = image_item(&s, 10, 1);
        s.set_qr(id, "https://qr.example/a").unwrap();
        let ocr = |_: &[u8]| row("unavailable");
        drain(&s, &ocr, &crash, &mut |_| {});
        assert_eq!(s.qr_text(id).unwrap().as_deref(), Some("https://qr.example/a"));
    }

    #[test]
    fn qr_png_of_an_undecodable_image_finds_nothing() {
        assert!(qr_png(b"not a png").is_empty());
    }
}
