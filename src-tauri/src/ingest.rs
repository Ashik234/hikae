//! Clipboard snapshot -> privacy filter -> detection -> store. Never logs content.

use std::io::Cursor;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::Sender;

use crate::clipboard::{ClipHeader, RawClip};
use crate::collect::{self, Collect, CollectAction, CollectState};
use crate::detect::detect_text;
use crate::imaging;
use crate::linkclean::clean_url;
use crate::model::{ItemKind, Payload};
use crate::privacy::{Decision, SkipReason, decide};
use crate::settings::Settings;
use crate::store::{Appended, NewItem, PreparedItem, SecretRule, Store, StoreError};

/// Largest image stored, measured as the encoded PNG (spec 6.1). Decoding is separately
/// capped at [`imaging::MAX_DECODED_RGBA_BYTES`] of RGBA.
pub const MAX_IMAGE_PNG_BYTES: usize = 25 * 1024 * 1024;

/// Why a clipboard change is not read at all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Gate {
    /// Hikae's own write (a paste): pasting does not reorder history.
    SelfWrite,
    Skip(SkipReason),
}

/// Decides, from what is known before any content is copied, whether the capture path
/// reads this clipboard change: not Hikae's own write (`last_self_write`), then the
/// privacy rules (pause, clipboard flags, ignored apps).
pub fn gate(h: &ClipHeader, last_self_write: u32, ignore_apps: &[String], paused: bool) -> Result<(), Gate> {
    if h.sequence == last_self_write {
        return Err(Gate::SelfWrite);
    }
    match decide(h.flags, h.source_exe, ignore_apps, paused) {
        Decision::Record => Ok(()),
        Decision::Skip(reason) => Err(Gate::Skip(reason)),
    }
}

const IMAGE_EXTS: [&str; 6] = [".png", ".jpg", ".jpeg", ".gif", ".bmp", ".webp"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IngestOutcome {
    /// `secret`: the item is marked as a secret (never sent to the link-title fetcher).
    /// `rewrite`: the clean URL to put back on the clipboard (a link whose trackers were
    /// removed, with both link settings on).
    Stored { id: i64, is_new: bool, kind: ItemKind, secret: bool, rewrite: Option<String> },
    Skipped(SkipReason),
    /// Empty or oversized.
    Ignored,
}

/// Paused-until timestamp in ms; `i64::MAX` = until resumed.
/// The second field is a generation counter bumped on every pause/resume, so an expiry
/// waiter can tell its pause was superseded.
#[derive(Default)]
pub struct PauseState(pub Mutex<Option<i64>>, pub AtomicU64);

impl PauseState {
    pub fn current_gen(&self) -> u64 {
        self.1.load(Ordering::SeqCst)
    }

    pub fn is_paused(&self, now_ms: i64) -> bool {
        let g = self.0.lock().unwrap();
        matches!(*g, Some(until) if now_ms < until)
    }

    /// Returns the new generation.
    pub fn pause_for(&self, ms: Option<i64>, now_ms: i64) -> u64 {
        let mut g = self.0.lock().unwrap();
        *g = Some(match ms {
            Some(ms) => now_ms.saturating_add(ms),
            None => i64::MAX,
        });
        self.1.fetch_add(1, Ordering::SeqCst) + 1
    }

    /// Resumes only if no pause/resume happened since generation `expected`; returns the
    /// new generation, or `None` (state untouched) if the caller's pause is stale.
    pub fn resume_if_gen(&self, expected: u64) -> Option<u64> {
        let mut g = self.0.lock().unwrap();
        if self.current_gen() != expected {
            return None;
        }
        *g = None;
        Some(self.1.fetch_add(1, Ordering::SeqCst) + 1)
    }

    /// Returns the new generation.
    pub fn resume(&self) -> u64 {
        let mut g = self.0.lock().unwrap();
        *g = None;
        self.1.fetch_add(1, Ordering::SeqCst) + 1
    }
}

/// Senders for the background workers (receivers are taken by the OCR / link tasks).
pub struct Workers {
    pub ocr_tx: Sender<i64>,
    pub link_tx: Sender<i64>,
}

/// Whether a stored item's link title and icon are fetched: links only, never a secret.
pub fn should_fetch_meta(kind: ItemKind, secret: bool) -> bool {
    kind == ItemKind::Link && !secret
}

/// When a secret captured at `now_ms` is deleted; `None` = never.
pub fn secret_expires_at(now_ms: i64, ttl_minutes: Option<u32>) -> Option<i64> {
    ttl_minutes.map(|m| now_ms.saturating_add(i64::from(m) * 60_000))
}

fn looks_like_image_file(text: &str) -> bool {
    let t = text.trim();
    if t.is_empty() || t.chars().any(char::is_whitespace) {
        return false;
    }
    let lower = t.to_lowercase();
    IMAGE_EXTS.iter().any(|e| lower.ends_with(e))
}

pub fn ingest(
    store: &Store,
    clip: RawClip,
    settings: &Settings,
    paused: bool,
    now_ms: i64,
) -> Result<IngestOutcome, StoreError> {
    ingest_capped(store, clip, settings, paused, now_ms, MAX_IMAGE_PNG_BYTES, None)
}

/// [`ingest`] with Collect mode: while `collect` is on, a text copy (cleaned, and not a
/// secret) is appended to the collected item instead of making a new one.
pub fn ingest_collecting(
    store: &Store,
    clip: RawClip,
    settings: &Settings,
    paused: bool,
    now_ms: i64,
    collect: &Collect,
) -> Result<IngestOutcome, StoreError> {
    ingest_capped(store, clip, settings, paused, now_ms, MAX_IMAGE_PNG_BYTES, Some(collect))
}

/// Saves text that did not come from a clipboard copy (for example grabbed from the
/// screen) like a captured text copy: pause, empty-text, detection, size and dedupe all
/// apply. The ignored-apps rule does not (there is no source process).
pub fn ingest_text(
    store: &Store,
    text: &str,
    source_app: &str,
    settings: &Settings,
    paused: bool,
    now_ms: i64,
) -> Result<IngestOutcome, StoreError> {
    let clip = RawClip {
        text: Some(text.to_string()),
        image: None,
        files: None,
        flags: crate::privacy::PrivacyFlags::default(),
        // A bare name has no path separators, so it is kept as the source app as is.
        source_exe: Some(source_app.to_string()),
        sequence: 0,
    };
    let no_ignores = Settings { ignore_apps: Vec::new(), ..settings.clone() };
    ingest(store, clip, &no_ignores, paused, now_ms)
}

/// The image item for `img`: encoded as PNG, at most `max_png` bytes, hashed and
/// thumbnailed from the pixels already in hand (no decode). `None` if it is too large.
fn image_item(img: &image::RgbaImage, source_app: Option<String>, max_png: usize) -> Option<PreparedItem> {
    let (width, height) = img.dimensions();
    if !imaging::rgba_size_ok(width, height) {
        return None;
    }
    let mut png = Vec::new();
    img.write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png).ok()?;
    if png.len() > max_png {
        return None;
    }
    let item = NewItem { kind: ItemKind::Image, payload: Payload::Image { png, width, height }, color: None, source_app, secret: None };
    Some(item.prepare_with_rgba(img))
}

fn ingest_capped(
    store: &Store,
    clip: RawClip,
    settings: &Settings,
    paused: bool,
    now_ms: i64,
    max_png: usize,
    collect: Option<&Collect>,
) -> Result<IngestOutcome, StoreError> {
    if let Decision::Skip(reason) =
        decide(&clip.flags, clip.source_exe.as_deref(), &settings.ignore_apps, paused)
    {
        return Ok(IngestOutcome::Skipped(reason));
    }

    let text_ok = clip.text.as_deref().is_some_and(|t| !t.trim().is_empty());
    let use_image = clip.image.is_some()
        && (!text_ok || clip.text.as_deref().is_some_and(looks_like_image_file));

    let source_app = clip
        .source_exe
        .as_deref()
        .map(|p| p.rsplit(['\\', '/']).next().unwrap_or(p).to_string());

    // Hash and thumbnail are computed here, before the store lock is taken.
    let image = if use_image {
        clip.image.as_ref().and_then(|img| image_item(img, source_app.clone(), max_png))
    } else {
        None
    };
    // How a copy, and a collected item's combined text, is checked for secrets.
    let rule = SecretRule { hide: settings.hide_secrets, expires_at: secret_expires_at(now_ms, settings.secret_ttl_minutes) };
    // An image that is too large falls back to the text, if there is any.
    let mut rewrite = None;
    let combined_source = source_app.clone();
    let prepared = match image {
        Some(item) => item,
        None if text_ok => {
            let text = clip.text.expect("checked above");
            // A link is one line of address: a trailing newline must not make a second item.
            let mut d = detect_text(&text);
            let text = if d.kind == ItemKind::Link { text.trim().to_string() } else { text };
            // A link is stored without its tracking parameters, unless it turns out to be a
            // secret: that is stored exactly as copied, so the dirty URL never sits in meta.
            let cleaned = if settings.clean_links && d.kind == ItemKind::Link { clean_url(&text) } else { None };
            let detect = |t: &str| rule.detect(t);
            // A secret in the copied text (even inside a removed parameter) or in the clean
            // text means the link is stored as copied, never with an `original`.
            let cleaned = cleaned.filter(|c| detect(&text).is_none() && detect(&c.url).is_none());
            let (stored, origin, secret) = match cleaned {
                Some(c) => {
                    d = detect_text(&c.url);
                    if settings.clean_clipboard_links && d.kind == ItemKind::Link {
                        rewrite = Some(c.url.clone());
                    }
                    (c.url, Some((text.trim().to_string(), c.removed)), None)
                }
                None => {
                    let secret = detect(&text);
                    (text, None, secret)
                }
            };
            let item = NewItem { kind: d.kind, payload: Payload::Text(stored), color: d.color, source_app, secret };
            match origin {
                Some((original, removed)) => item.prepare().with_origin(original, removed),
                None => item.prepare(),
            }
        }
        // Files only when there is no text and no image: a browser's image copy carries a
        // temp-file drop next to the bitmap. Paths are never checked for secrets.
        None if clip.image.is_none() => {
            let paths: Vec<String> = clip
                .files
                .unwrap_or_default()
                .iter()
                .map(|p| p.to_string_lossy().into_owned())
                .collect();
            let (kept, dropped) = crate::files::cap_paths(paths);
            if kept.is_empty() {
                return Ok(IngestOutcome::Ignored);
            }
            if dropped > 0 {
                log::info!("files: kept {} paths, dropped {dropped}", kept.len());
            }
            let payload = Payload::Files(kept.into_iter().map(Into::into).collect());
            let item = NewItem { kind: ItemKind::File, payload, color: None, source_app, secret: None };
            item.prepare().with_dropped_files(dropped)
        }
        None => return Ok(IngestOutcome::Ignored),
    };
    let kind = prepared.kind();
    let secret = prepared.is_secret();
    // Held from the decision to the bookkeeping, so the state always matches the database.
    let mut collecting = collect.map(|c| c.0.lock().unwrap());
    let mut starting = false;
    if let Some(state) = collecting.as_deref_mut()
        && state.on
    {
        let piece_len = prepared.text().map_or(0, str::len);
        match collect::decide(true, kind, secret, state.item_id, state.len, piece_len) {
            CollectAction::Append(id) if state.owned => {
                let piece = prepared.text().expect("a text kind has text");
                match store.append_text(id, piece, now_ms, rule)? {
                    Appended::Done { len, secret: false } => {
                        state.track(id, len, state.pieces + 1, true);
                        log::info!("collect: appended to id={id} pieces={}", state.pieces);
                        return Ok(IngestOutcome::Stored { id, is_new: false, kind, secret, rewrite });
                    }
                    Appended::Done { secret: true, .. } => {
                        // The pieces together are a secret, now masked like a captured one.
                        // Nothing more is added to it: the next piece starts a new item.
                        state.forget();
                        log::info!("collect: appended to id={id}, now a secret; next piece starts a new item");
                        return Ok(IngestOutcome::Stored { id, is_new: false, kind, secret: true, rewrite });
                    }
                    // The collected item was deleted meanwhile, or is a secret: this copy
                    // starts a new one.
                    Appended::Refused => starting = true,
                }
            }
            CollectAction::Append(id) => {
                // The session started from an existing board item, which is never changed: a
                // new item holds its text plus this piece (and dedupes like any copy).
                if let Some((seed, _)) = store.text_and_board_flag(id)? {
                    let piece = prepared.text().expect("a text kind has text");
                    let combined = format!("{seed}\r\n{piece}");
                    let combined_secret = rule.detect(&combined);
                    let item = NewItem {
                        kind: ItemKind::Text,
                        payload: Payload::Text(combined),
                        color: None,
                        source_app: combined_source,
                        secret: combined_secret,
                    };
                    let pieces = state.pieces + 1;
                    let out = store.insert_prepared(item.prepare(), now_ms)?;
                    if combined_secret.is_some() {
                        // As when appending: masked, and the next piece starts a new item.
                        state.forget();
                        log::info!("collect: combined into id={}, a secret; next piece starts a new item", out.id);
                        return Ok(IngestOutcome::Stored { id: out.id, is_new: out.is_new, kind: ItemKind::Text, secret: true, rewrite });
                    }
                    adopt(store, state, out.id, out.is_new, pieces)?;
                    log::info!("collect: combined into id={} pieces={pieces}", out.id);
                    return Ok(IngestOutcome::Stored { id: out.id, is_new: out.is_new, kind: ItemKind::Text, secret: false, rewrite });
                }
                starting = true;
            }
            CollectAction::Start => starting = true,
            CollectAction::Normal => {}
        }
    }
    let out = store.insert_prepared(prepared, now_ms)?;
    if starting && let Some(state) = collecting.as_deref_mut() {
        adopt(store, state, out.id, out.is_new, 1)?;
        log::info!("collect: started id={} pieces=1", out.id);
    }
    Ok(IngestOutcome::Stored { id: out.id, is_new: out.is_new, kind, secret, rewrite })
}

/// Makes `id`, just stored, the collected item. A new item is owned; one that already existed
/// (the copy deduped into it) is owned only if it is plain history, not on a board. Its
/// length is read from the stored text.
fn adopt(store: &Store, state: &mut CollectState, id: i64, is_new: bool, pieces: u32) -> Result<(), StoreError> {
    let (len, owned) = match store.text_and_board_flag(id)? {
        Some((text, on_board)) => (text.len(), is_new || !on_board),
        None => (0, true),
    };
    state.track(id, len, pieces, owned);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detect::detect_secret;
    use crate::model::SecretKind;
    use crate::privacy::PrivacyFlags;

    fn store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let (s, _) = crate::store::open_or_recover(dir.path(), 0).unwrap();
        (dir, s)
    }

    fn text_clip(t: &str) -> RawClip {
        RawClip {
            text: Some(t.to_string()),
            image: None,
            files: None,
            flags: PrivacyFlags::default(),
            source_exe: Some("C:\\Windows\\notepad.exe".into()),
            sequence: 1,
        }
    }

    fn img(w: u32, h: u32) -> image::RgbaImage {
        image::RgbaImage::new(w, h)
    }

    #[test]
    fn stores_text() {
        let (_d, s) = store();
        let out = ingest(&s, text_clip("hello world"), &Settings::default(), false, 10).unwrap();
        assert!(matches!(out, IngestOutcome::Stored { is_new: true, kind: ItemKind::Text, .. }));
    }

    #[test]
    fn stores_link_with_kind_link() {
        let (_d, s) = store();
        let out =
            ingest(&s, text_clip("https://example.com/a"), &Settings::default(), false, 10).unwrap();
        assert!(matches!(out, IngestOutcome::Stored { kind: ItemKind::Link, .. }));
    }

    #[test]
    fn skips_flagged_clip() {
        let (_d, s) = store();
        let mut c = text_clip("secret");
        c.flags.exclude_monitor = true;
        let out = ingest(&s, c, &Settings::default(), false, 10).unwrap();
        assert_eq!(out, IngestOutcome::Skipped(SkipReason::ExcludeMonitor));
    }

    #[test]
    fn skips_when_paused() {
        let (_d, s) = store();
        let out = ingest(&s, text_clip("x y"), &Settings::default(), true, 10).unwrap();
        assert_eq!(out, IngestOutcome::Skipped(SkipReason::Paused));
    }

    #[test]
    fn skips_ignored_app() {
        let (_d, s) = store();
        let mut c = text_clip("pw");
        c.source_exe = Some("C:\\Program Files\\KeePass\\KeePass.exe".into());
        let out = ingest(&s, c, &Settings::default(), false, 10).unwrap();
        assert_eq!(out, IngestOutcome::Skipped(SkipReason::IgnoredApp));
    }

    #[test]
    fn prefers_image_over_filename_text() {
        let (_d, s) = store();
        let mut c = text_clip("shot.PNG");
        c.image = Some(img(4, 4));
        let out = ingest(&s, c, &Settings::default(), false, 10).unwrap();
        assert!(matches!(out, IngestOutcome::Stored { kind: ItemKind::Image, .. }));
    }

    #[test]
    fn prefers_text_over_image_when_text_is_prose() {
        let (_d, s) = store();
        let mut c = text_clip("a cat picture.png in prose");
        c.image = Some(img(4, 4));
        let out = ingest(&s, c, &Settings::default(), false, 10).unwrap();
        assert!(matches!(out, IngestOutcome::Stored { kind: ItemKind::Text, .. }));
    }

    #[test]
    fn ingest_text_saves_one_item_with_source() {
        use crate::model::Filter;
        use crate::store::SearchQuery;
        let (_d, s) = store();
        let out = ingest_text(&s, "quarterly invoice total", "Hikae", &Settings::default(), false, 10).unwrap();
        assert!(matches!(out, IngestOutcome::Stored { is_new: true, kind: ItemKind::Text, .. }), "{out:?}");
        let q = SearchQuery { text: "invoice".into(), filter: Filter::All, board_id: None, limit: 10 };
        let found = s.search(&q, 20).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].source_app.as_deref(), Some("Hikae"));
    }

    #[test]
    fn ingest_text_while_paused_saves_nothing() {
        let (_d, s) = store();
        let out = ingest_text(&s, "paused grab", "Hikae", &Settings::default(), true, 10).unwrap();
        assert_eq!(out, IngestOutcome::Skipped(SkipReason::Paused));
        let q = crate::store::SearchQuery {
            text: "paused".into(),
            filter: crate::model::Filter::All,
            board_id: None,
            limit: 10,
        };
        assert!(s.search(&q, 20).unwrap().is_empty());
    }

    #[test]
    fn ingest_text_dedupes_like_a_copy() {
        let (_d, s) = store();
        let a = ingest_text(&s, "same words here", "Hikae", &Settings::default(), false, 10).unwrap();
        let b = ingest_text(&s, "same words here", "Hikae", &Settings::default(), false, 20).unwrap();
        let (IngestOutcome::Stored { id: ia, is_new: true, .. }, IngestOutcome::Stored { id: ib, is_new: false, .. }) =
            (a, b)
        else {
            panic!("expected new then bumped")
        };
        assert_eq!(ia, ib);
    }

    #[test]
    fn ingest_text_ignores_blank() {
        let (_d, s) = store();
        let out = ingest_text(&s, "  
 ", "Hikae", &Settings::default(), false, 10).unwrap();
        assert_eq!(out, IngestOutcome::Ignored);
    }

    #[test]
    fn ignores_whitespace_only() {
        let (_d, s) = store();
        let out = ingest(&s, text_clip(" \n\t "), &Settings::default(), false, 10).unwrap();
        assert_eq!(out, IngestOutcome::Ignored);
    }

    #[test]
    fn stores_4k_screenshot() {
        // 3840x2160 is 33 MB of RGBA but a small PNG: the cap is on the encoded PNG.
        let (_d, s) = store();
        let mut c = text_clip("");
        c.text = None;
        c.image = Some(img(3840, 2160));
        let out = ingest(&s, c, &Settings::default(), false, 10).unwrap();
        let IngestOutcome::Stored { id, kind: ItemKind::Image, .. } = out else { panic!("{out:?}") };
        let thumb = imaging::decode_png(&s.thumb_png(id).unwrap().unwrap()).unwrap();
        assert_eq!((thumb.width(), thumb.height()), (320, 180));
    }

    /// Pixels that do not compress, so the PNG is about as large as the RGBA.
    fn noise(w: u32, h: u32) -> image::RgbaImage {
        let mut seed = 0x9E37_79B9_7F4A_7C15u64;
        image::RgbaImage::from_fn(w, h, |_, _| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            image::Rgba(((seed >> 32) as u32).to_le_bytes())
        })
    }

    #[test]
    fn skips_image_whose_png_is_over_the_cap() {
        let (_d, s) = store();
        let mut c = text_clip("");
        c.text = None;
        c.image = Some(noise(64, 64)); // ~16 KB of PNG
        let out = ingest_capped(&s, c.clone(), &Settings::default(), false, 10, 8 * 1024, None).unwrap();
        assert_eq!(out, IngestOutcome::Ignored);
        let out = ingest_capped(&s, c, &Settings::default(), false, 10, 64 * 1024, None).unwrap();
        assert!(matches!(out, IngestOutcome::Stored { kind: ItemKind::Image, .. }), "{out:?}");
    }

    #[test]
    fn image_over_the_cap_falls_back_to_its_text() {
        let (_d, s) = store();
        let mut c = text_clip("shot.png");
        c.image = Some(noise(64, 64));
        let out = ingest_capped(&s, c, &Settings::default(), false, 10, 8 * 1024, None).unwrap();
        assert!(matches!(out, IngestOutcome::Stored { kind: ItemKind::Text, .. }), "{out:?}");
    }

    /// Built at runtime so no realistic token literal sits in the source.
    fn fake_token() -> String {
        format!("ghp_{}", "aB3".repeat(12))
    }

    fn summary_of(s: &Store, id: i64) -> crate::model::ItemSummary {
        s.item_detail(id).unwrap().unwrap().summary
    }

    fn stored_id(out: IngestOutcome) -> i64 {
        let IngestOutcome::Stored { id, .. } = out else { panic!("{out:?}") };
        id
    }

    fn with_ttl(ttl: Option<u32>) -> Settings {
        Settings { secret_ttl_minutes: ttl, ..Settings::default() }
    }

    #[test]
    fn secret_expires_at_adds_the_ttl() {
        assert_eq!(secret_expires_at(1000, Some(10)), Some(601_000));
        assert_eq!(secret_expires_at(1000, None), None);
    }

    #[test]
    fn capture_marks_secret_with_expiry() {
        let (_d, s) = store();
        let now = 5_000;
        let out = ingest(&s, text_clip(&fake_token()), &Settings::default(), false, now).unwrap();
        assert!(matches!(out, IngestOutcome::Stored { secret: true, .. }), "{out:?}");
        let sum = summary_of(&s, stored_id(out));
        assert_eq!(sum.secret, Some(SecretKind::ApiKey));
        assert_eq!(sum.expires_at, Some(now + 600_000));
        assert_eq!((sum.original, sum.cleaned), (None, None));
    }

    #[test]
    fn never_ttl_marks_secret_without_expiry() {
        let (_d, s) = store();
        let id = stored_id(ingest(&s, text_clip(&fake_token()), &with_ttl(None), false, 5_000).unwrap());
        let sum = summary_of(&s, id);
        assert_eq!(sum.secret, Some(SecretKind::ApiKey));
        assert_eq!(sum.expires_at, None);
    }

    #[test]
    fn capture_does_not_mark_when_setting_off() {
        let (_d, s) = store();
        let off = Settings { hide_secrets: false, ..Settings::default() };
        let out = ingest(&s, text_clip(&fake_token()), &off, false, 5_000).unwrap();
        assert!(matches!(out, IngestOutcome::Stored { secret: false, .. }), "{out:?}");
        let sum = summary_of(&s, stored_id(out));
        assert_eq!((sum.secret, sum.expires_at), (None, None));
    }

    #[test]
    fn ordinary_text_and_images_are_not_marked() {
        let (_d, s) = store();
        let id = stored_id(ingest(&s, text_clip("hello world"), &Settings::default(), false, 1).unwrap());
        assert_eq!(summary_of(&s, id).secret, None);
        let mut c = text_clip("");
        c.text = None;
        c.image = Some(img(4, 4));
        let id = stored_id(ingest(&s, c, &Settings::default(), false, 2).unwrap());
        assert_eq!(summary_of(&s, id).secret, None);
    }

    #[test]
    fn secret_is_not_searchable() {
        use crate::model::Filter;
        use crate::store::SearchQuery;
        let (_d, s) = store();
        let token = fake_token();
        stored_id(ingest(&s, text_clip(&token), &Settings::default(), false, 10).unwrap());
        let chars: Vec<char> = token.chars().collect();
        for len in [1, 2, 3, 4, 8, 20, chars.len()] {
            for start in 0..=(chars.len() - len) {
                let term: String = chars[start..start + len].iter().collect();
                let q = SearchQuery { text: term.clone(), filter: Filter::All, board_id: None, limit: 10 };
                assert!(s.search(&q, 20).unwrap().is_empty(), "found by {term:?}");
            }
        }
        // The same text with the setting off stays searchable.
        let off = Settings { hide_secrets: false, ..Settings::default() };
        let plain = format!("note {}", token);
        stored_id(ingest(&s, text_clip(&plain), &off, false, 11).unwrap());
        let q = SearchQuery { text: "ghp_aB3aB3".into(), filter: Filter::All, board_id: None, limit: 10 };
        assert_eq!(s.search(&q, 20).unwrap().len(), 1);
    }

    #[test]
    fn secret_link_is_not_fetched() {
        assert!(should_fetch_meta(ItemKind::Link, false));
        assert!(!should_fetch_meta(ItemKind::Link, true));
        assert!(!should_fetch_meta(ItemKind::Text, false));
        assert!(!should_fetch_meta(ItemKind::Image, false));

        // A link carrying a token is a secret link, and the backlog never offers it either.
        let (_d, s) = store();
        let url = format!("https://example.com/cb?key={}", fake_token());
        let out = ingest(&s, text_clip(&url), &Settings::default(), false, 10).unwrap();
        assert!(matches!(out, IngestOutcome::Stored { kind: ItemKind::Link, secret: true, .. }), "{out:?}");
        assert!(s.pending_links(10).unwrap().is_empty());
        ingest(&s, text_clip("https://example.com/plain"), &Settings::default(), false, 11).unwrap();
        assert_eq!(s.pending_links(10).unwrap().len(), 1);
    }

    #[test]
    fn frequent_excludes_secrets() {
        let (_d, s) = store();
        let secret = stored_id(ingest(&s, text_clip(&fake_token()), &Settings::default(), false, 10).unwrap());
        let plain = stored_id(ingest(&s, text_clip("plain words"), &Settings::default(), false, 11).unwrap());
        for t in 0..3 {
            s.record_paste(secret, 20 + t).unwrap();
            s.record_paste(plain, 20 + t).unwrap();
        }
        let ids: Vec<i64> = s.frequent(10, 30).unwrap().iter().map(|i| i.id).collect();
        assert_eq!(ids, vec![plain]);
    }

    #[test]
    fn repeated_secret_bumps_and_refreshes_expiry() {
        let (_d, s) = store();
        let a = stored_id(ingest(&s, text_clip(&fake_token()), &Settings::default(), false, 1_000).unwrap());
        let out = ingest(&s, text_clip(&fake_token()), &Settings::default(), false, 90_000).unwrap();
        assert!(matches!(out, IngestOutcome::Stored { is_new: false, secret: true, .. }), "{out:?}");
        assert_eq!(stored_id(out), a);
        let sum = summary_of(&s, a);
        assert_eq!(sum.last_copied_at, 90_000);
        assert_eq!(sum.expires_at, Some(90_000 + 600_000));
    }

    #[test]
    fn repeated_secret_on_a_board_stays_without_an_expiry() {
        let (_d, s) = store();
        let a = stored_id(ingest(&s, text_clip(&fake_token()), &Settings::default(), false, 1_000).unwrap());
        let board = s.create_board("keep").unwrap();
        s.add_to_board(a, board.id).unwrap();
        ingest(&s, text_clip(&fake_token()), &Settings::default(), false, 90_000).unwrap();
        let sum = summary_of(&s, a);
        assert_eq!(sum.secret, Some(SecretKind::ApiKey));
        assert_eq!(sum.expires_at, None, "adding to a board cleared it; a re-copy does not bring it back");
    }

    #[test]
    fn copying_an_old_item_as_a_secret_marks_it_and_clears_its_search_text() {
        use crate::model::Filter;
        use crate::store::SearchQuery;
        let (_d, s) = store();
        let off = Settings { hide_secrets: false, ..Settings::default() };
        let a = stored_id(ingest(&s, text_clip(&fake_token()), &off, false, 1_000).unwrap());
        assert_eq!(summary_of(&s, a).secret, None);
        ingest(&s, text_clip(&fake_token()), &Settings::default(), false, 2_000).unwrap();
        assert_eq!(summary_of(&s, a).secret, Some(SecretKind::ApiKey));
        let q = SearchQuery { text: "ghp_aB3aB3".into(), filter: Filter::All, board_id: None, limit: 10 };
        assert!(s.search(&q, 20).unwrap().is_empty());
    }

    const DIRTY: &str = "https://example.com/a?utm_source=x&id=5&fbclid=z";
    const CLEAN: &str = "https://example.com/a?id=5";

    fn text_of(s: &Store, id: i64) -> String {
        s.item_detail(id).unwrap().unwrap().text.unwrap()
    }

    #[test]
    fn dirty_link_is_stored_clean_with_its_original() {
        let (_d, s) = store();
        let out = ingest(&s, text_clip(DIRTY), &Settings::default(), false, 10).unwrap();
        assert!(matches!(out, IngestOutcome::Stored { kind: ItemKind::Link, rewrite: None, .. }), "{out:?}");
        let id = stored_id(out);
        assert_eq!(text_of(&s, id), CLEAN);
        let sum = summary_of(&s, id);
        assert_eq!((sum.original.as_deref(), sum.cleaned), (Some(DIRTY), Some(2)));
    }

    #[test]
    fn dirty_and_clean_copies_dedupe() {
        let (_d, s) = store();
        let a = stored_id(ingest(&s, text_clip(DIRTY), &Settings::default(), false, 10).unwrap());
        let out = ingest(&s, text_clip(CLEAN), &Settings::default(), false, 20).unwrap();
        assert!(matches!(out, IngestOutcome::Stored { is_new: false, .. }), "{out:?}");
        assert_eq!(stored_id(out), a);
        let sum = summary_of(&s, a);
        assert_eq!(sum.last_copied_at, 20);
        assert_eq!((sum.original.as_deref(), sum.cleaned), (Some(DIRTY), Some(2)));
        // A later dirty copy refreshes the original.
        let dirty2 = "https://example.com/a?id=5&gclid=1";
        ingest(&s, text_clip(dirty2), &Settings::default(), false, 30).unwrap();
        let sum = summary_of(&s, a);
        assert_eq!((sum.original.as_deref(), sum.cleaned), (Some(dirty2), Some(1)));
    }

    #[test]
    fn setting_off_stores_as_copied() {
        let (_d, s) = store();
        let off = Settings { clean_links: false, ..Settings::default() };
        let id = stored_id(ingest(&s, text_clip(DIRTY), &off, false, 10).unwrap());
        assert_eq!(text_of(&s, id), DIRTY);
        let sum = summary_of(&s, id);
        assert_eq!((sum.original, sum.cleaned), (None, None));
    }

    #[test]
    fn clean_link_has_no_original() {
        let (_d, s) = store();
        let id = stored_id(ingest(&s, text_clip(CLEAN), &Settings::default(), false, 10).unwrap());
        let sum = summary_of(&s, id);
        assert_eq!((sum.original, sum.cleaned), (None, None));
    }

    #[test]
    fn cleaned_link_is_searchable_by_clean_text_only() {
        use crate::model::Filter;
        use crate::store::SearchQuery;
        let (_d, s) = store();
        stored_id(ingest(&s, text_clip("https://example.com/zebrapath?utm_source=qqq"), &Settings::default(), false, 10).unwrap());
        let find = |t: &str| {
            let q = SearchQuery { text: t.into(), filter: Filter::All, board_id: None, limit: 10 };
            s.search(&q, 20).unwrap().len()
        };
        assert_eq!(find("zebrapath"), 1);
        assert_eq!(find("qqq"), 0);
    }

    #[test]
    fn link_with_trailing_newline_dedupes() {
        for clean_links in [true, false] {
            let (_d, s) = store();
            let st = Settings { clean_links, ..Settings::default() };
            let first = ingest(&s, text_clip("https://example.com/a\n"), &st, false, 10).unwrap();
            let second = ingest(&s, text_clip("https://example.com/a"), &st, false, 11).unwrap();
            assert!(matches!(first, IngestOutcome::Stored { is_new: true, .. }), "{first:?}");
            assert!(matches!(second, IngestOutcome::Stored { is_new: false, .. }), "{second:?}");
            let (a, b) = (stored_id(first), stored_id(second));
            assert_eq!(a, b, "clean_links={clean_links}");
            assert_eq!(text_of(&s, a), "https://example.com/a");
        }
    }

    #[test]
    fn non_link_text_keeps_its_whitespace() {
        let (_d, s) = store();
        let id = stored_id(ingest(&s, text_clip("hello\n"), &Settings::default(), false, 10).unwrap());
        assert_eq!(text_of(&s, id), "hello\n");
    }

    #[test]
    fn secret_link_is_not_cleaned() {
        let (_d, s) = store();
        let url = format!("https://example.com/cb?utm_source=x&key={}", fake_token());
        let out = ingest(&s, text_clip(&url), &Settings::default(), false, 10).unwrap();
        assert!(matches!(out, IngestOutcome::Stored { secret: true, rewrite: None, .. }), "{out:?}");
        let id = stored_id(out);
        assert_eq!(text_of(&s, id), url);
        let sum = summary_of(&s, id);
        assert_eq!((sum.original, sum.cleaned), (None, None));
    }

    #[test]
    fn secret_in_a_removed_tracker_is_not_kept_as_original() {
        let (_d, s) = store();
        let on = Settings { clean_clipboard_links: true, ..Settings::default() };
        let url = format!("https://example.com/p?utm_content={}", fake_token());
        let out = ingest(&s, text_clip(&url), &on, false, 10).unwrap();
        assert!(matches!(out, IngestOutcome::Stored { secret: true, rewrite: None, .. }), "{out:?}");
        let id = stored_id(out);
        assert_eq!(text_of(&s, id), url);
        let sum = summary_of(&s, id);
        assert_eq!((sum.original, sum.cleaned), (None, None));
        assert_eq!(sum.secret, Some(SecretKind::ApiKey));
    }

    #[test]
    fn clipboard_rewrite_only_with_both_settings_and_a_change() {
        let (_d, s) = store();
        let on = Settings { clean_clipboard_links: true, ..Settings::default() };
        let out = ingest(&s, text_clip(DIRTY), &on, false, 10).unwrap();
        assert!(matches!(&out, IngestOutcome::Stored { rewrite: Some(u), .. } if u == CLEAN), "{out:?}");
        let out = ingest(&s, text_clip("https://example.com/other"), &on, false, 11).unwrap();
        assert!(matches!(out, IngestOutcome::Stored { rewrite: None, .. }), "{out:?}");
        let both_off = Settings { clean_links: false, clean_clipboard_links: true, ..Settings::default() };
        let out = ingest(&s, text_clip(DIRTY), &both_off, false, 12).unwrap();
        assert!(matches!(out, IngestOutcome::Stored { rewrite: None, .. }), "{out:?}");
    }

    fn collecting(s: &Store, c: RawClip, collect: &Collect, now: i64) -> IngestOutcome {
        ingest_collecting(s, c, &Settings::default(), false, now, collect).unwrap()
    }

    #[test]
    fn collect_appends_pieces_and_skips_secret() {
        let (_d, s) = store();
        let collect = Collect::default();
        collect.set(true);
        let a = stored_id(collecting(&s, text_clip("a"), &collect, 1));
        assert_eq!(collect.status(), crate::collect::CollectStatus { on: true, item_id: Some(a), pieces: 1 });
        let out = collecting(&s, text_clip("b"), &collect, 2);
        assert!(matches!(out, IngestOutcome::Stored { is_new: false, .. }), "{out:?}");
        assert_eq!(stored_id(out), a);
        assert_eq!(text_of(&s, a), "a\r\nb");
        assert_eq!(collect.status().pieces, 2);
        // A secret is its own item and the collected one is untouched.
        let out = collecting(&s, text_clip(&fake_token()), &collect, 3);
        assert!(matches!(out, IngestOutcome::Stored { is_new: true, secret: true, .. }), "{out:?}");
        assert_ne!(stored_id(out), a);
        // So is an image.
        let mut c = text_clip("");
        c.text = None;
        c.image = Some(img(4, 4));
        let out = collecting(&s, c, &collect, 4);
        assert!(matches!(out, IngestOutcome::Stored { is_new: true, kind: ItemKind::Image, .. }), "{out:?}");
        assert_eq!(text_of(&s, a), "a\r\nb");
        // The next text still goes to the collected item.
        assert_eq!(stored_id(collecting(&s, text_clip("c"), &collect, 5)), a);
        assert_eq!(text_of(&s, a), "a\r\nb\r\nc");
        assert_eq!(collect.status().pieces, 3);
    }

    #[test]
    fn collect_off_stores_normally_and_a_deleted_item_restarts() {
        let (_d, s) = store();
        let collect = Collect::default();
        let a = stored_id(collecting(&s, text_clip("one"), &collect, 1));
        let b = stored_id(collecting(&s, text_clip("two"), &collect, 2));
        assert_ne!(a, b);
        assert_eq!(collect.status(), crate::collect::CollectStatus::default());
        collect.set(true);
        let c = stored_id(collecting(&s, text_clip("three"), &collect, 3));
        s.delete_item(c).unwrap();
        let d = stored_id(collecting(&s, text_clip("four"), &collect, 4));
        // (A freed row id may be reused, so the text is what shows it is a new item.)
        assert_eq!(text_of(&s, d), "four");
        assert_eq!(collect.status(), crate::collect::CollectStatus { on: true, item_id: Some(d), pieces: 1 });
    }

    #[test]
    fn collect_cleans_links_before_appending() {
        let (_d, s) = store();
        let collect = Collect::default();
        collect.set(true);
        let a = stored_id(collecting(&s, text_clip("intro"), &collect, 1));
        collecting(&s, text_clip(DIRTY), &collect, 2);
        assert_eq!(text_of(&s, a), format!("intro\r\n{CLEAN}"));
    }

    #[test]
    fn collect_never_changes_a_board_item_it_started_from() {
        let (_d, s) = store();
        let seed = stored_id(ingest(&s, text_clip("seed"), &Settings::default(), false, 1).unwrap());
        s.add_to_board(seed, s.create_board("keep").unwrap().id).unwrap();
        let collect = Collect::default();
        collect.set(true);
        // The first piece dedupes into the board item: tracked, but not owned.
        let out = collecting(&s, text_clip("seed"), &collect, 2);
        assert!(matches!(out, IngestOutcome::Stored { is_new: false, .. }), "{out:?}");
        assert_eq!(stored_id(out), seed);
        assert!(!collect.0.lock().unwrap().owned);
        // The second makes a new item holding both; the board item is unchanged.
        let out = collecting(&s, text_clip("more"), &collect, 3);
        let combined = stored_id(out);
        assert_ne!(combined, seed);
        assert_eq!(text_of(&s, seed), "seed");
        assert_eq!(text_of(&s, combined), "seed\r\nmore");
        let status = collect.status();
        assert_eq!((status.item_id, status.pieces), (Some(combined), 2));
        assert!(collect.0.lock().unwrap().owned);
        // From here it appends in place.
        assert_eq!(stored_id(collecting(&s, text_clip("end"), &collect, 4)), combined);
        assert_eq!(text_of(&s, combined), "seed\r\nmore\r\nend");
        assert_eq!(text_of(&s, seed), "seed");
    }

    #[test]
    fn collect_adopts_a_plain_history_item_and_appends_to_it() {
        let (_d, s) = store();
        let old = stored_id(ingest(&s, text_clip("seed"), &Settings::default(), false, 1).unwrap());
        let collect = Collect::default();
        collect.set(true);
        assert_eq!(stored_id(collecting(&s, text_clip("seed"), &collect, 2)), old);
        assert_eq!(collect.0.lock().unwrap().len, 4);
        assert_eq!(stored_id(collecting(&s, text_clip("x"), &collect, 3)), old);
        assert_eq!(text_of(&s, old), "seed\r\nx");
    }

    #[test]
    fn collect_status_forgets_a_deleted_item() {
        let (_d, s) = store();
        let collect = Collect::default();
        collect.set(true);
        let a = stored_id(collecting(&s, text_clip("a"), &collect, 1));
        collecting(&s, text_clip("b"), &collect, 2);
        let (status, reset) = collect.verified_status(&s);
        assert_eq!((status.item_id, status.pieces, reset), (Some(a), 2, false));
        s.delete_item(a).unwrap();
        let (status, reset) = collect.verified_status(&s);
        assert_eq!(status, crate::collect::CollectStatus { on: true, item_id: None, pieces: 0 });
        assert!(reset);
        // The next copy starts a fresh item.
        let b = stored_id(collecting(&s, text_clip("c"), &collect, 3));
        assert_eq!(collect.status().item_id, Some(b));
    }

    /// A private key copied in two halves, neither a secret alone: the first holds the BEGIN
    /// line (not at the start, in over 50 lines), the second the END line (no header). Built
    /// at runtime so no key-like literal sits in the source.
    fn split_key() -> (String, String) {
        let label = concat!("RSA PRIVATE ", "KEY");
        let body = "MIIEowIBAAKCAQEAu1SU1LfVLPHCozMxH2Mo4lgOEePzNm0tRgeLezV6ffAt0gun\n".repeat(60);
        let first = format!("server key:\n-----BEGIN {label}-----\n{body}");
        let second = format!("{body}-----END {label}-----");
        (first, second)
    }

    fn found(s: &Store, text: &str) -> usize {
        let q = crate::store::SearchQuery { text: text.into(), filter: crate::model::Filter::All, board_id: None, limit: 10 };
        s.search(&q, 20).unwrap().len()
    }

    #[test]
    fn split_key_halves_are_not_secrets_alone() {
        let (first, second) = split_key();
        assert_eq!(detect_secret(&first), None);
        assert_eq!(detect_secret(&second), None);
        assert_eq!(detect_secret(&format!("{first}\r\n{second}")), Some(SecretKind::PrivateKey));
    }

    #[test]
    fn collect_masks_a_key_copied_in_two_halves_then_starts_a_new_item() {
        let (_d, s) = store();
        let collect = Collect::default();
        collect.set(true);
        let (first, second) = split_key();
        let a = stored_id(collecting(&s, text_clip(&first), &collect, 1_000));
        assert_eq!(summary_of(&s, a).secret, None);
        let out = collecting(&s, text_clip(&second), &collect, 2_000);
        assert!(matches!(out, IngestOutcome::Stored { is_new: false, secret: true, .. }), "{out:?}");
        assert_eq!(stored_id(out), a);
        assert_eq!(text_of(&s, a), format!("{first}\r\n{second}"));
        let sum = summary_of(&s, a);
        assert_eq!(sum.secret, Some(SecretKind::PrivateKey));
        assert_eq!(sum.expires_at, Some(2_000 + 600_000), "the expiry of a fresh capture");
        assert_eq!(found(&s, "server"), 0);
        assert_eq!(found(&s, "MIIEowIBAAKCAQEA"), 0);
        // Nothing more is added to it: the next piece starts a new collect item.
        assert_eq!(collect.status(), crate::collect::CollectStatus { on: true, item_id: None, pieces: 0 });
        let b = stored_id(collecting(&s, text_clip("after"), &collect, 3_000));
        assert_ne!(b, a);
        assert_eq!(text_of(&s, b), "after");
        assert_eq!(text_of(&s, a), format!("{first}\r\n{second}"));
        assert_eq!(collect.status().item_id, Some(b));
    }

    #[test]
    fn collect_with_hiding_off_appends_a_split_key_unmasked() {
        let (_d, s) = store();
        let collect = Collect::default();
        collect.set(true);
        let off = Settings { hide_secrets: false, ..Settings::default() };
        let (first, second) = split_key();
        let a = stored_id(ingest_collecting(&s, text_clip(&first), &off, false, 1, &collect).unwrap());
        ingest_collecting(&s, text_clip(&second), &off, false, 2, &collect).unwrap();
        assert_eq!(summary_of(&s, a).secret, None);
        assert_eq!(found(&s, "server"), 1);
        assert_eq!(collect.status().pieces, 2);
    }

    #[test]
    fn collect_never_appends_to_an_item_marked_secret() {
        let (_d, s) = store();
        let collect = Collect::default();
        collect.set(true);
        // Copied with hiding off, the token starts the collect item unmarked...
        let off = Settings { hide_secrets: false, ..Settings::default() };
        let a = stored_id(ingest_collecting(&s, text_clip(&fake_token()), &off, false, 1, &collect).unwrap());
        assert_eq!(collect.status().item_id, Some(a));
        // ...then a copy with hiding on marks it.
        collecting(&s, text_clip(&fake_token()), &collect, 2);
        assert_eq!(summary_of(&s, a).secret, Some(SecretKind::ApiKey));
        let b = stored_id(collecting(&s, text_clip("more"), &collect, 3));
        assert_ne!(b, a);
        assert_eq!(text_of(&s, a), fake_token());
        assert_eq!(text_of(&s, b), "more");
        assert_eq!(collect.status(), crate::collect::CollectStatus { on: true, item_id: Some(b), pieces: 1 });
    }

    #[test]
    fn collect_keeps_an_absorbed_secret_masked() {
        let (_d, s) = store();
        // An item already marked secret holds what the collect item is about to become.
        let marked = NewItem {
            kind: ItemKind::Text,
            payload: Payload::Text("alpha\r\nbeta".into()),
            color: None,
            source_app: None,
            secret: Some((SecretKind::Token, Some(900_000))),
        };
        let dup = s.insert_or_bump(marked, 1).unwrap().id;
        // Even with hiding off, the result stays masked.
        let off = Settings { hide_secrets: false, ..Settings::default() };
        let collect = Collect::default();
        collect.set(true);
        let a = stored_id(ingest_collecting(&s, text_clip("alpha"), &off, false, 2, &collect).unwrap());
        assert_ne!(a, dup);
        let out = ingest_collecting(&s, text_clip("beta"), &off, false, 3, &collect).unwrap();
        assert!(matches!(out, IngestOutcome::Stored { secret: true, .. }), "{out:?}");
        assert_eq!(stored_id(out), a);
        assert!(s.item_detail(dup).unwrap().is_none(), "the duplicate is absorbed");
        let sum = summary_of(&s, a);
        // Marked, but the plain collect item never expired: the merged one does not either.
        assert_eq!((sum.secret, sum.expires_at), (Some(SecretKind::Token), None));
        assert_eq!(found(&s, "alpha"), 0);
        assert_eq!(collect.status(), crate::collect::CollectStatus { on: true, item_id: None, pieces: 0 });
    }

    #[test]
    fn collect_masks_a_combined_seed_that_makes_a_key() {
        let (_d, s) = store();
        let (first, second) = split_key();
        let seed = stored_id(ingest(&s, text_clip(&first), &Settings::default(), false, 1).unwrap());
        s.add_to_board(seed, s.create_board("keep").unwrap().id).unwrap();
        let collect = Collect::default();
        collect.set(true);
        assert_eq!(stored_id(collecting(&s, text_clip(&first), &collect, 2)), seed);
        let out = collecting(&s, text_clip(&second), &collect, 3_000);
        assert!(matches!(out, IngestOutcome::Stored { is_new: true, secret: true, .. }), "{out:?}");
        let combined = stored_id(out);
        assert_ne!(combined, seed);
        assert_eq!(text_of(&s, combined), format!("{first}\r\n{second}"));
        let sum = summary_of(&s, combined);
        assert_eq!((sum.secret, sum.expires_at), (Some(SecretKind::PrivateKey), Some(3_000 + 600_000)));
        assert_eq!(text_of(&s, seed), first, "the board item is never changed");
        // Only the unmasked board seed is still found.
        assert_eq!(found(&s, "server"), 1);
        assert_eq!(collect.status(), crate::collect::CollectStatus { on: true, item_id: None, pieces: 0 });
        let next = stored_id(collecting(&s, text_clip("after"), &collect, 4_000));
        assert_ne!(next, combined);
        assert_eq!(text_of(&s, next), "after");
    }

    fn files_clip(paths: &[&str]) -> RawClip {
        let mut c = text_clip("");
        c.text = None;
        c.source_exe = Some("C:\\Windows\\explorer.exe".into());
        c.files = Some(paths.iter().map(std::path::PathBuf::from).collect());
        c
    }

    #[test]
    fn files_only_make_a_file_item() {
        let (_d, s) = store();
        let out = ingest(&s, files_clip(&[r"C:\Docs\report.pdf", r"D:\データ\写真 1.png"]), &Settings::default(), false, 10)
            .unwrap();
        assert!(matches!(out, IngestOutcome::Stored { is_new: true, kind: ItemKind::File, secret: false, .. }), "{out:?}");
        let id = stored_id(out);
        assert_eq!(text_of(&s, id), "C:\\Docs\\report.pdf\nD:\\データ\\写真 1.png");
        assert_eq!(summary_of(&s, id).source_app.as_deref(), Some("explorer.exe"));
    }

    #[test]
    fn text_wins_over_files() {
        let (_d, s) = store();
        let mut c = files_clip(&[r"C:\Docs\report.pdf"]);
        c.text = Some("hello there".into());
        let out = ingest(&s, c, &Settings::default(), false, 10).unwrap();
        assert!(matches!(out, IngestOutcome::Stored { kind: ItemKind::Text, .. }), "{out:?}");
    }

    #[test]
    fn image_wins_over_files() {
        // A browser's image copy carries a temp-file drop next to the bitmap.
        let (_d, s) = store();
        let mut c = files_clip(&[r"C:\Users\me\AppData\Local\Temp\image.png"]);
        c.image = Some(img(4, 4));
        let out = ingest(&s, c, &Settings::default(), false, 10).unwrap();
        assert!(matches!(out, IngestOutcome::Stored { kind: ItemKind::Image, .. }), "{out:?}");
    }

    #[test]
    fn image_filename_text_with_files_stays_text() {
        let (_d, s) = store();
        let mut c = files_clip(&[r"C:\shots\shot.png"]);
        c.text = Some("shot.png".into());
        let out = ingest(&s, c, &Settings::default(), false, 10).unwrap();
        assert!(matches!(out, IngestOutcome::Stored { kind: ItemKind::Text, .. }), "{out:?}");
        assert_eq!(text_of(&s, stored_id(out)), "shot.png");
    }

    #[test]
    fn empty_drop_list_is_ignored() {
        let (_d, s) = store();
        assert_eq!(ingest(&s, files_clip(&[]), &Settings::default(), false, 10).unwrap(), IngestOutcome::Ignored);
    }

    #[test]
    fn flagged_files_are_skipped() {
        let (_d, s) = store();
        let mut c = files_clip(&[r"C:\Docs\report.pdf"]);
        c.flags.exclude_monitor = true;
        let out = ingest(&s, c, &Settings::default(), false, 10).unwrap();
        assert_eq!(out, IngestOutcome::Skipped(SkipReason::ExcludeMonitor));
    }

    #[test]
    fn file_paths_are_never_secret() {
        let (_d, s) = store();
        let path = concat!("C:\\keys\\", "gh", "p_", "aB3aB3aB3aB3aB3aB3aB3aB3aB3aB3aB3aB3");
        assert!(detect_secret(path).is_some(), "the path itself looks like a secret");
        let out = ingest(&s, files_clip(&[path]), &Settings::default(), false, 10).unwrap();
        assert!(matches!(out, IngestOutcome::Stored { kind: ItemKind::File, secret: false, .. }), "{out:?}");
        let sum = summary_of(&s, stored_id(out));
        assert_eq!((sum.secret, sum.expires_at), (None, None));
    }

    #[test]
    fn collect_never_appends_files() {
        let (_d, s) = store();
        let collect = Collect::default();
        collect.set(true);
        let a = stored_id(collecting(&s, text_clip("a"), &collect, 1));
        let out = collecting(&s, files_clip(&[r"C:\Docs\report.pdf"]), &collect, 2);
        assert!(matches!(out, IngestOutcome::Stored { is_new: true, kind: ItemKind::File, .. }), "{out:?}");
        assert_ne!(stored_id(out), a);
        assert_eq!(text_of(&s, a), "a");
        assert_eq!(collect.status(), crate::collect::CollectStatus { on: true, item_id: Some(a), pieces: 1 });
        assert_eq!(stored_id(collecting(&s, text_clip("b"), &collect, 3)), a);
        assert_eq!(text_of(&s, a), "a\r\nb");
    }

    fn header<'a>(seq: u32, flags: &'a PrivacyFlags, exe: Option<&'a str>) -> ClipHeader<'a> {
        ClipHeader { sequence: seq, flags, source_exe: exe }
    }

    #[test]
    fn gate_skips_own_writes_then_applies_privacy_rules() {
        let plain = PrivacyFlags::default();
        let private = PrivacyFlags { exclude_monitor: true, ..PrivacyFlags::default() };
        let ignore = Settings::default().ignore_apps;
        let keepass = Some("keepassxc.exe");
        // An external copy is read.
        assert_eq!(gate(&header(7, &plain, Some("notepad.exe")), 6, &ignore, false), Ok(()));
        // Own write first: it wins even over private, ignored-app and paused content.
        assert_eq!(gate(&header(7, &plain, Some("notepad.exe")), 7, &ignore, false), Err(Gate::SelfWrite));
        assert_eq!(gate(&header(7, &private, keepass), 7, &ignore, true), Err(Gate::SelfWrite));
        // Then the privacy flags,
        assert_eq!(
            gate(&header(7, &private, None), 6, &ignore, false),
            Err(Gate::Skip(SkipReason::ExcludeMonitor))
        );
        let no_history = PrivacyFlags { can_include_history: Some(0), ..PrivacyFlags::default() };
        assert_eq!(
            gate(&header(7, &no_history, None), 6, &ignore, false),
            Err(Gate::Skip(SkipReason::HistoryDisallowed))
        );
        // the ignored apps,
        assert_eq!(gate(&header(7, &plain, keepass), 6, &ignore, false), Err(Gate::Skip(SkipReason::IgnoredApp)));
        // and the pause.
        assert_eq!(gate(&header(7, &plain, None), 6, &ignore, true), Err(Gate::Skip(SkipReason::Paused)));
    }

    #[test]
    fn pause_state_expires() {
        let p = PauseState::default();
        p.pause_for(Some(1000), 0);
        assert!(p.is_paused(999));
        assert!(!p.is_paused(1000));
        p.pause_for(None, 0);
        assert!(p.is_paused(i64::MAX - 1));
        p.resume();
        assert!(!p.is_paused(0));
    }

    #[test]
    fn stale_generation_does_not_resume() {
        let p = PauseState::default();
        let g1 = p.pause_for(Some(1000), 0);
        let g2 = p.pause_for(Some(5000), 0);
        assert_eq!(p.resume_if_gen(g1), None);
        assert!(p.is_paused(4999));
        assert_eq!(p.current_gen(), g2);
        assert!(p.resume_if_gen(g2).is_some());
        assert!(!p.is_paused(0));
    }

    #[test]
    fn generation_bumps_on_pause_and_resume() {
        let p = PauseState::default();
        let g1 = p.pause_for(Some(1000), 0);
        assert_eq!(p.current_gen(), g1);
        let g2 = p.resume();
        assert!(g2 > g1);
        let g3 = p.pause_for(None, 0);
        assert!(g3 > g2);
    }
}
