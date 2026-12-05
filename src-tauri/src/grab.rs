//! Grab text from the screen: snapshot every monitor in memory (GDI), crop the dragged box,
//! read it with the offline OCR, copy the text and save it to history.
//!
//! The snapshot lives only in [`GrabSession`] (never written to disk, never logged) and is
//! dropped by whoever closes the overlays. Recognized text is never logged.

use std::mem::size_of;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use image::RgbaImage;
use image::imageops::{self, FilterType};
use tauri::{AppHandle, Manager};
use windows::Win32::Foundation::{LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CAPTUREBLT, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
    DeleteDC, DeleteObject, EnumDisplayMonitors, GetDC, GetMonitorInfoW, HDC, HGDIOBJ, HMONITOR, MONITORINFO,
    ReleaseDC, SRCCOPY, SelectObject,
};
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::core::BOOL;

use crate::ingest::{self, IngestOutcome, PauseState};
use crate::ocr::{self, OcrOutcome};
use crate::settings::SettingsState;
use crate::store::Store;

/// A rectangle in physical pixels (virtual-screen coordinates for a monitor, monitor-local
/// for a crop).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PhysRect {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

/// One monitor's pixels, captured once when the grab starts.
pub struct MonitorShot {
    pub id: u32,
    pub rect: PhysRect,
    pub scale: f64,
    pub pixels: RgbaImage,
}

/// Managed state: the snapshots of the open grab, `None` when no grab is open.
#[derive(Default)]
pub struct GrabSession(pub Mutex<Option<Vec<MonitorShot>>>);

pub enum GrabNote {
    Copied(usize),
    NoText,
    Unavailable,
}

/// Smallest box (in snapshot pixels) that counts as a drag rather than a click.
const MIN_BOX: u32 = 6;
/// Crops shorter than this are upscaled so small UI text reads better.
const UPSCALE_BELOW_H: u32 = 40;

/// Overlay page CSS pixels (monitor-local) to pixels of that monitor's snapshot slice.
pub fn to_snapshot_px(shot_scale: f64, css_point: (f64, f64)) -> (u32, u32) {
    let f = |v: f64| (v * shot_scale).round().max(0.0) as u32;
    (f(css_point.0), f(css_point.1))
}

/// The box between `a` and `b` (any drag direction), clamped to `w` x `h`;
/// `None` if either side is under 6 px.
pub fn crop_rect(a: (u32, u32), b: (u32, u32), w: u32, h: u32) -> Option<PhysRect> {
    let x0 = a.0.min(b.0).min(w);
    let x1 = a.0.max(b.0).min(w);
    let y0 = a.1.min(b.1).min(h);
    let y1 = a.1.max(b.1).min(h);
    let (rw, rh) = (x1 - x0, y1 - y0);
    if rw < MIN_BOX || rh < MIN_BOX {
        return None;
    }
    Some(PhysRect { x: x0 as i32, y: y0 as i32, w: rw, h: rh })
}

pub fn note_text(n: &GrabNote) -> String {
    match n {
        GrabNote::Copied(1) => "✓ Copied 1 word".to_string(),
        GrabNote::Copied(c) => format!("✓ Copied {c} words"),
        GrabNote::NoText => "No text found".to_string(),
        GrabNote::Unavailable => "Text reading isn’t available on this PC".to_string(),
    }
}

/// `(write to clipboard, save to history)`. The clipboard write is decided before the
/// pause check: a paused grab still copies, it just leaves no history item.
pub fn grab_actions(text_found: bool, paused: bool) -> (bool, bool) {
    (text_found, text_found && !paused)
}

unsafe extern "system" fn collect_monitor(m: HMONITOR, _: HDC, r: *mut RECT, data: LPARAM) -> BOOL {
    // SAFETY: `data` is the `&mut Vec` passed by `capture_monitors`; `r` is valid for the call.
    let v = unsafe { &mut *(data.0 as *mut Vec<(HMONITOR, RECT)>) };
    v.push((m, unsafe { *r }));
    BOOL(1)
}

/// Snapshots every monitor with GDI. Pixels stay in memory.
pub fn capture_monitors() -> Result<Vec<MonitorShot>, String> {
    let mut found: Vec<(HMONITOR, RECT)> = Vec::new();
    // SAFETY: the callback only runs during this call and `found` outlives it.
    let ok = unsafe {
        EnumDisplayMonitors(None, None, Some(collect_monitor), LPARAM(&mut found as *mut _ as isize))
    };
    if !ok.as_bool() || found.is_empty() {
        return Err("no monitors found".into());
    }
    let mut shots = Vec::with_capacity(found.len());
    for (i, (hmon, r)) in found.into_iter().enumerate() {
        let rect = PhysRect {
            x: r.left,
            y: r.top,
            w: (r.right - r.left).max(0) as u32,
            h: (r.bottom - r.top).max(0) as u32,
        };
        let pixels = capture_rect(&rect)?;
        shots.push(MonitorShot { id: i as u32, rect, scale: monitor_scale(hmon), pixels });
    }
    Ok(shots)
}

fn monitor_scale(m: HMONITOR) -> f64 {
    let (mut dx, mut dy) = (96u32, 96u32);
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    // SAFETY: plain queries on a monitor handle from EnumDisplayMonitors.
    unsafe {
        let _ = GetMonitorInfoW(m, &mut info);
        let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
    }
    f64::from(dx) / 96.0
}

/// BitBlt of one screen rectangle into a top-down 32-bit DIB, converted to RGBA.
fn capture_rect(rect: &PhysRect) -> Result<RgbaImage, String> {
    let (w, h) = (rect.w as i32, rect.h as i32);
    if w <= 0 || h <= 0 {
        return Err("empty monitor".into());
    }
    // SAFETY: every GDI object created here is released on all paths below; the DIB bits
    // pointer is valid for w*h*4 bytes while the bitmap lives.
    unsafe {
        let screen = GetDC(None);
        if screen.is_invalid() {
            return Err("screen DC unavailable".into());
        }
        let mem = CreateCompatibleDC(Some(screen));
        let result = (|| {
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let bmp = CreateDIBSection(Some(mem), &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
                .map_err(|e| format!("DIB section failed: {e}"))?;
            let old = SelectObject(mem, HGDIOBJ(bmp.0));
            let blt = BitBlt(mem, 0, 0, w, h, Some(screen), rect.x, rect.y, SRCCOPY | CAPTUREBLT);
            let out = if blt.is_ok() && !bits.is_null() {
                let src = std::slice::from_raw_parts(bits as *const u8, (w as usize) * (h as usize) * 4);
                let mut rgba = Vec::with_capacity(src.len());
                for px in src.as_chunks::<4>().0 {
                    rgba.extend_from_slice(&[px[2], px[1], px[0], 255]);
                }
                RgbaImage::from_raw(rect.w, rect.h, rgba).ok_or_else(|| "bad snapshot size".to_string())
            } else {
                Err("screen copy failed".to_string())
            };
            SelectObject(mem, old);
            let _ = DeleteObject(HGDIOBJ(bmp.0));
            out
        })();
        let _ = DeleteDC(mem);
        ReleaseDC(None, screen);
        result
    }
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// Crops the dragged box (overlay CSS pixels on `monitor`) from the snapshot, reads it,
/// copies the text and saves it to history. The popup refresh event is the caller's job.
pub fn finish(app: &AppHandle, monitor: u32, a: (f64, f64), b: (f64, f64)) -> GrabNote {
    let crop = {
        let session = app.state::<GrabSession>();
        let guard = session.0.lock().unwrap();
        let Some(shot) = guard.as_ref().and_then(|v| v.iter().find(|s| s.id == monitor)) else {
            return GrabNote::NoText;
        };
        let (iw, ih) = shot.pixels.dimensions();
        let Some(r) = crop_rect(to_snapshot_px(shot.scale, a), to_snapshot_px(shot.scale, b), iw, ih) else {
            return GrabNote::NoText;
        };
        imageops::crop_imm(&shot.pixels, r.x as u32, r.y as u32, r.w, r.h).to_image()
    };
    let crop = if crop.height() < UPSCALE_BELOW_H {
        imageops::resize(&crop, crop.width() * 2, crop.height() * 2, FilterType::CatmullRom)
    } else {
        crop
    };

    // SAFETY: plain WinRT init for this thread; an already-initialised thread just errors.
    let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
    let (text, words) = match ocr::recognize(&crop) {
        Ok(OcrOutcome::Text { text, words, .. }) => (text, words.len()),
        Ok(OcrOutcome::Unavailable) => return GrabNote::Unavailable,
        Err(e) => {
            log::warn!("grab ocr failed: {e}");
            return GrabNote::NoText;
        }
    };
    let text = text.trim().to_string();
    if text.is_empty() {
        return GrabNote::NoText;
    }
    let words = if words == 0 { text.split_whitespace().count() } else { words };

    let now = now_ms();
    let paused = app.state::<PauseState>().is_paused(now);
    let (write, save) = grab_actions(true, paused);
    if write && let Err(e) = crate::clipboard::write_text(&text) {
        log::warn!("grab clipboard write failed: {e}");
    }
    if save {
        let store = app.state::<Arc<Store>>();
        let snapshot = app.state::<SettingsState>().settings.read().unwrap().clone();
        match ingest::ingest_text(&store, &text, "Hikae", &snapshot, paused, now) {
            Ok(IngestOutcome::Stored { id, is_new, .. }) => {
                log::info!("grab stored id={id} new={is_new}");
                if is_new && let Err(e) = store.prune(snapshot.max_items, snapshot.max_age_days, now) {
                    log::warn!("prune failed: {e}");
                }
            }
            Ok(other) => log::info!("grab not saved: {other:?}"),
            Err(e) => log::warn!("grab save failed: {e}"),
        }
    }
    GrabNote::Copied(words)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_point_at_100_and_150_percent() {
        assert_eq!(to_snapshot_px(1.5, (100.0, 40.0)), (150, 60));
        assert_eq!(to_snapshot_px(1.0, (100.0, 40.0)), (100, 40));
    }

    #[test]
    fn maps_point_on_negative_origin_monitor() {
        // Slices are monitor-local: the monitor's own origin never enters the mapping.
        let shot_rect = PhysRect { x: -1920, y: 0, w: 1920, h: 1080 };
        assert!(shot_rect.x < 0);
        assert_eq!(to_snapshot_px(1.25, (10.0, 10.0)), (13, 13));
    }

    #[test]
    fn crop_rect_normalises_clamps_and_rejects_tiny() {
        assert_eq!(crop_rect((50, 40), (10, 10), 100, 100), Some(PhysRect { x: 10, y: 10, w: 40, h: 30 }));
        assert_eq!(crop_rect((90, 90), (500, 500), 100, 100), Some(PhysRect { x: 90, y: 90, w: 10, h: 10 }));
        assert_eq!(crop_rect((0, 0), (5, 20), 100, 100), None);
        assert!(crop_rect((0, 0), (6, 6), 100, 100).is_some());
    }

    #[test]
    fn note_text_copy() {
        assert_eq!(note_text(&GrabNote::Copied(1)), "✓ Copied 1 word");
        assert_eq!(note_text(&GrabNote::Copied(8)), "✓ Copied 8 words");
        assert_eq!(note_text(&GrabNote::NoText), "No text found");
        assert_eq!(note_text(&GrabNote::Unavailable), "Text reading isn’t available on this PC");
    }

    #[test]
    fn grab_while_paused_copies_but_does_not_save() {
        assert_eq!(grab_actions(true, false), (true, true));
        assert_eq!(grab_actions(true, true), (true, false));
        assert_eq!(grab_actions(false, false), (false, false));
    }
}
