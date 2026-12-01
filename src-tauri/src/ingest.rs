//! Clipboard snapshot -> privacy filter -> detection -> store. Never logs content.

use std::io::Cursor;
use std::sync::Mutex;
use std::sync::mpsc::Sender;

use crate::clipboard::RawClip;
use crate::detect::detect_text;
use crate::model::{ItemKind, Payload};
use crate::privacy::{Decision, SkipReason, decide};
use crate::settings::Settings;
use crate::store::{NewItem, Store, StoreError};

pub const MAX_IMAGE_RGBA_BYTES: usize = 25 * 1024 * 1024;

const IMAGE_EXTS: [&str; 6] = [".png", ".jpg", ".jpeg", ".gif", ".bmp", ".webp"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IngestOutcome {
    Stored { id: i64, is_new: bool, kind: ItemKind },
    Skipped(SkipReason),
    /// Empty or oversized.
    Ignored,
}

/// Paused-until timestamp in ms; `i64::MAX` = until resumed.
pub struct PauseState(pub Mutex<Option<i64>>);

impl PauseState {
    pub fn is_paused(&self, now_ms: i64) -> bool {
        let g = self.0.lock().unwrap();
        matches!(*g, Some(until) if now_ms < until)
    }

    pub fn pause_for(&self, ms: Option<i64>, now_ms: i64) {
        *self.0.lock().unwrap() = Some(match ms {
            Some(ms) => now_ms.saturating_add(ms),
            None => i64::MAX,
        });
    }

    pub fn resume(&self) {
        *self.0.lock().unwrap() = None;
    }
}

/// Senders for the background workers (receivers are taken by the OCR / link tasks).
pub struct Workers {
    pub ocr_tx: Sender<i64>,
    pub link_tx: Sender<i64>,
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

    let (kind, payload, color) = if use_image {
        let img = clip.image.as_ref().expect("checked above");
        let (w, h) = img.dimensions();
        if (w as usize).saturating_mul(h as usize).saturating_mul(4) > MAX_IMAGE_RGBA_BYTES {
            return Ok(IngestOutcome::Ignored);
        }
        let mut png = Vec::new();
        if img.write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png).is_err() {
            return Ok(IngestOutcome::Ignored);
        }
        (ItemKind::Image, Payload::Image { png, width: w, height: h }, None)
    } else if text_ok {
        let text = clip.text.expect("checked above");
        let d = detect_text(&text);
        (d.kind, Payload::Text(text), d.color)
    } else {
        return Ok(IngestOutcome::Ignored);
    };

    let out = store.insert_or_bump(NewItem { kind, payload, color, source_app }, now_ms)?;
    Ok(IngestOutcome::Stored { id: out.id, is_new: out.is_new, kind })
}

#[cfg(test)]
mod tests {
    use super::*;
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
    fn ignores_whitespace_only() {
        let (_d, s) = store();
        let out = ingest(&s, text_clip(" \n\t "), &Settings::default(), false, 10).unwrap();
        assert_eq!(out, IngestOutcome::Ignored);
    }

    #[test]
    fn skips_image_over_25mb() {
        let (_d, s) = store();
        let mut c = text_clip("");
        c.text = None;
        c.image = Some(img(3000, 2200));
        let out = ingest(&s, c, &Settings::default(), false, 10).unwrap();
        assert_eq!(out, IngestOutcome::Ignored);
    }

    #[test]
    fn pause_state_expires() {
        let p = PauseState(Mutex::new(None));
        p.pause_for(Some(1000), 0);
        assert!(p.is_paused(999));
        assert!(!p.is_paused(1000));
        p.pause_for(None, 0);
        assert!(p.is_paused(i64::MAX - 1));
        p.resume();
        assert!(!p.is_paused(0));
    }
}
