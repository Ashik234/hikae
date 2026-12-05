//! Grab text from the screen: snapshot every monitor in memory (GDI), crop the dragged box,
//! read it with the offline OCR, copy the text and save it to history.
//!
//! The snapshot lives only in [`GrabSession`] (never written to disk, never logged) and is
//! dropped by whoever closes the overlays. Recognized text is never logged.

use std::mem::size_of;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use image::RgbaImage;
use image::imageops::{self, FilterType};
use serde_json::json;
use tauri::webview::PageLoadEvent;
use tauri::window::Color;
use tauri::{
    AppHandle, Emitter, Manager, PhysicalSize, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
};
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CAPTUREBLT, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
    DeleteDC, DeleteObject, EnumDisplayMonitors, GetDC, HDC, HGDIOBJ, HMONITOR, ReleaseDC, SRCCOPY, SelectObject,
};
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, GetForegroundWindow, GetWindowThreadProcessId, SetForegroundWindow,
};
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

/// Managed state: the snapshots of the open grab, `None` when no grab is open. While the
/// screens are being captured it holds an empty list, so a second start is ignored.
#[derive(Default)]
pub struct GrabSession(pub Mutex<Option<Vec<MonitorShot>>>);

impl GrabSession {
    /// The session, even if a thread panicked while holding it.
    pub fn lock(&self) -> MutexGuard<'_, Option<Vec<MonitorShot>>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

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
    // SAFETY: plain query on a monitor handle from EnumDisplayMonitors.
    let _ = unsafe { GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) };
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
/// Blocks on OCR; call off the main thread.
pub fn finish(app: &AppHandle, monitor: u32, a: (f64, f64), b: (f64, f64)) -> GrabNote {
    let crop = {
        let session = app.state::<GrabSession>();
        let guard = session.lock();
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

// ---- Overlay windows ----------------------------------------------------------------

/// Overlay window labels are `grab-{monitor id}`.
pub const LABEL_PREFIX: &str = "grab-";
/// How long a hidden Hikae window is given to leave the screen before the capture.
const HIDE_SETTLE: Duration = Duration::from_millis(80);
/// How long a blur waits for the foreground switch to settle before checking it.
const FOCUS_SETTLE: Duration = Duration::from_millis(100);
/// How long the overlays may take to load before the grab is given up.
const SHOW_TIMEOUT: Duration = Duration::from_secs(5);
/// The overlay's colour before its page paints (no white flash).
const OVERLAY_BG: Color = Color(0, 0, 0, 255);

/// Bumped by every start and close, so a late capture or blur check from an earlier grab
/// never touches the current one.
static GENERATION: AtomicU64 = AtomicU64::new(0);

/// A new grab starts only when none is open (or being captured).
pub fn should_start(session_open: bool) -> bool {
    !session_open
}

/// `/grab/{monitor}` to that monitor id, only when it is one of the open grab's monitors.
pub fn route_grab(path: &str, open_ids: &[u32]) -> Option<u32> {
    let id = path.strip_prefix("/grab/")?.parse::<u32>().ok()?;
    open_ids.contains(&id).then_some(id)
}

/// One snapshot slice as an uncompressed, top-down 32-bit BMP. Much faster than PNG for a
/// 4K screen and decoded natively by the webview; it only ever lives in memory.
pub fn slice_bmp(img: &RgbaImage) -> Vec<u8> {
    const FILE_HEADER: u32 = 14;
    const INFO_HEADER: u32 = 40;
    let (w, h) = img.dimensions();
    let data_len = w * h * 4;
    let offset = FILE_HEADER + INFO_HEADER;
    let mut out = Vec::with_capacity((offset + data_len) as usize);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&(offset + data_len).to_le_bytes());
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&offset.to_le_bytes());
    out.extend_from_slice(&INFO_HEADER.to_le_bytes());
    out.extend_from_slice(&(w as i32).to_le_bytes());
    // Negative height: rows run top-down, as stored.
    out.extend_from_slice(&(-(h as i32)).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&[0; 4]); // BI_RGB
    out.extend_from_slice(&data_len.to_le_bytes());
    out.extend_from_slice(&[0; 16]); // resolution and palette fields
    for px in img.as_raw().as_chunks::<4>().0 {
        out.extend_from_slice(&[px[2], px[1], px[0], 255]);
    }
    out
}

/// The `img` protocol's `/grab/{monitor}` route: `(status, body)`, a 404 when no grab is
/// open or the monitor is not one of its screens.
pub fn slice_response(app: &AppHandle, path: &str) -> (u16, Vec<u8>) {
    let Some(session) = app.try_state::<GrabSession>() else {
        return (404, Vec::new());
    };
    let guard = session.lock();
    let shots = guard.as_deref().unwrap_or(&[]);
    let ids: Vec<u32> = shots.iter().map(|s| s.id).collect();
    match route_grab(path, &ids).and_then(|id| shots.iter().find(|s| s.id == id)) {
        Some(shot) => (200, slice_bmp(&shot.pixels)),
        None => (404, Vec::new()),
    }
}

fn overlay_windows(app: &AppHandle) -> Vec<WebviewWindow> {
    app.webview_windows()
        .into_iter()
        .filter(|(label, _)| label.starts_with(LABEL_PREFIX))
        .map(|(_, w)| w)
        .collect()
}

fn hwnd_of(win: &WebviewWindow) -> Option<isize> {
    win.hwnd().ok().map(|h| h.0 as isize)
}

/// Hides every Hikae window that would otherwise be in the snapshot: the popup and any
/// overlay still on screen. True if one was showing.
fn hide_own_windows(app: &AppHandle) -> bool {
    let mut hid = false;
    if crate::popup::is_visible(app) {
        crate::popup::hide(app);
        hid = true;
    }
    for win in overlay_windows(app) {
        if win.is_visible().unwrap_or(false) {
            let _ = win.hide();
            hid = true;
        }
    }
    hid
}

/// Starts a grab: hides the popup, snapshots every monitor and opens one overlay per
/// monitor. Ignored while a grab is open.
pub fn start(app: &AppHandle) {
    {
        let state = app.state::<GrabSession>();
        let mut session = state.lock();
        if !should_start(session.is_some()) {
            return;
        }
        // Reserved while capturing: a second press in the meantime is ignored too.
        *session = Some(Vec::new());
    }
    let generation = GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    let hid = hide_own_windows(app);
    let handle = app.clone();
    let spawned = std::thread::Builder::new().name("grab-start".into()).spawn(move || {
        if hid {
            std::thread::sleep(HIDE_SETTLE);
        }
        open_overlays(&handle, generation);
    });
    if let Err(e) = spawned {
        log::warn!("starting grab failed: {e}");
        close(app);
    }
}

fn current(generation: u64) -> bool {
    GENERATION.load(Ordering::SeqCst) == generation
}

/// Captures, stores the shots and builds the overlay windows. Any failure closes the grab,
/// so the pixels never outlive it.
fn open_overlays(app: &AppHandle, generation: u64) {
    let shots = match capture_monitors() {
        Ok(s) => s,
        Err(e) => {
            log::warn!("grab capture failed: {e}");
            if current(generation) {
                close(app);
            }
            return;
        }
    };
    let rects: Vec<(u32, PhysRect)> = shots.iter().map(|s| (s.id, s.rect)).collect();
    {
        let state = app.state::<GrabSession>();
        let mut session = state.lock();
        // Closed meanwhile: drop the pixels here.
        if !current(generation) || session.is_none() {
            return;
        }
        *session = Some(shots);
    }
    log::info!("grab started on {} monitor(s)", rects.len());
    for (i, (id, rect)) in rects.into_iter().enumerate() {
        if !current(generation) {
            break;
        }
        if let Err(e) = open_overlay(app, id, rect, i == 0) {
            log::warn!("opening grab overlay {id} failed: {e}");
            close(app);
            return;
        }
    }
    // A close that raced the window builds may have missed the newest windows.
    if !current(generation) {
        close(app);
        return;
    }
    // One-shot safety net: if no overlay ever loaded, nothing on screen could cancel the
    // grab and it would block the next one.
    std::thread::sleep(SHOW_TIMEOUT);
    if current(generation) && !overlay_windows(app).iter().any(|w| w.is_visible().unwrap_or(false)) {
        log::warn!("grab overlays never showed; closing");
        close(app);
    }
}

/// One borderless, always-on-top overlay covering `rect` (physical pixels) exactly. It is
/// created hidden on a black background and shown once its page (and snapshot) has loaded.
fn open_overlay(app: &AppHandle, id: u32, rect: PhysRect, take_focus: bool) -> tauri::Result<()> {
    let label = format!("{LABEL_PREFIX}{id}");
    let url = WebviewUrl::App(format!("grab.html?m={id}").into());
    let win = WebviewWindowBuilder::new(app, &label, url)
        .title("Hikae grab text")
        .visible(false)
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .shadow(false)
        .focused(take_focus)
        .background_color(OVERLAY_BG)
        .on_page_load(move |win, payload| {
            if payload.event() == PageLoadEvent::Finished {
                reveal(&win, take_focus);
            }
        })
        .build()?;
    // Physical pixels: moved first (a move onto a monitor with another scale rescales the
    // window), then sized, then offset by any invisible frame so the page covers `rect`.
    crate::popup::place_window(&win, (rect.x, rect.y), PhysicalSize::new(rect.w, rect.h))
}

/// Shows a loaded overlay; the first one also takes the foreground so Esc reaches it.
fn reveal(win: &WebviewWindow, take_focus: bool) {
    if let Err(e) = win.show() {
        log::warn!("showing grab overlay failed: {e}");
    }
    if take_focus {
        if let Err(e) = win.set_focus() {
            log::warn!("focusing grab overlay failed: {e}");
        }
        if let Some(h) = hwnd_of(win) {
            force_foreground(HWND(h as _));
        }
    }
}

/// Safety net when Windows refuses the foreground switch: attach to the foreground
/// window's input queue for the call (the standard `AttachThreadInput` technique).
fn force_foreground(hwnd: HWND) {
    // SAFETY: plain Win32 calls on window handles; the attach is undone before returning.
    unsafe {
        let fg = GetForegroundWindow();
        if fg == hwnd {
            return;
        }
        let me = GetCurrentThreadId();
        let theirs = GetWindowThreadProcessId(fg, None);
        let attached = theirs != 0 && theirs != me && AttachThreadInput(me, theirs, true).as_bool();
        let _ = BringWindowToTop(hwnd);
        let _ = SetForegroundWindow(hwnd);
        if attached {
            let _ = AttachThreadInput(me, theirs, false);
        }
    }
}

/// Closes every overlay and drops the snapshot.
pub fn close(app: &AppHandle) {
    GENERATION.fetch_add(1, Ordering::SeqCst);
    let shots = app.state::<GrabSession>().lock().take();
    drop(shots);
    for win in overlay_windows(app) {
        if let Err(e) = win.destroy() {
            log::warn!("closing grab overlay failed: {e}");
        }
    }
}

/// Reads the dragged box and returns the note to show. OCR runs on a blocking thread.
#[tauri::command]
pub async fn grab_finish(app: AppHandle, monitor: u32, a: (f64, f64), b: (f64, f64)) -> String {
    let handle = app.clone();
    let note = tauri::async_runtime::spawn_blocking(move || finish(&handle, monitor, a, b))
        .await
        .unwrap_or(GrabNote::NoText);
    if let GrabNote::Copied(_) = note {
        let _ = app.emit("history-changed", json!({ "id": 0, "isNew": false }));
    }
    note_text(&note)
}

/// Esc, right-click, a click without a box, or the note's end.
#[tauri::command(async)]
pub fn grab_cancel(app: AppHandle) {
    close(&app);
}

/// An overlay lost focus: after the switch settles, close unless another overlay has the
/// foreground (dragging onto a second monitor is not a cancel).
#[tauri::command]
pub fn grab_focus_lost(app: AppHandle) {
    let generation = GENERATION.load(Ordering::SeqCst);
    let spawned = std::thread::Builder::new().name("grab-blur".into()).spawn(move || {
        std::thread::sleep(FOCUS_SETTLE);
        if !current(generation) {
            return;
        }
        // SAFETY: plain query.
        let fg = unsafe { GetForegroundWindow() }.0 as isize;
        let ours: Vec<isize> = overlay_windows(&app).iter().filter_map(hwnd_of).collect();
        if !ours.contains(&fg) {
            close(&app);
        }
    });
    if let Err(e) = spawned {
        log::warn!("grab blur check failed to start: {e}");
    }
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
    fn second_grab_while_open_is_ignored() {
        assert!(!should_start(true));
        assert!(should_start(false));
    }

    #[test]
    fn grab_route_serves_only_open_monitors() {
        assert_eq!(route_grab("/grab/1", &[1, 2]), Some(1));
        assert_eq!(route_grab("/grab/3", &[1, 2]), None);
        assert_eq!(route_grab("/grab/x", &[1, 2]), None);
        assert_eq!(route_grab("/grab/1/2", &[1, 2]), None);
        assert_eq!(route_grab("/thumb/1", &[1, 2]), None);
        assert_eq!(route_grab("/grab/1", &[]), None);
    }

    #[test]
    fn slice_bmp_round_trips_top_down() {
        // Snapshots are always opaque.
        let mut img = RgbaImage::from_pixel(3, 2, image::Rgba([1, 2, 3, 255]));
        img.put_pixel(0, 0, image::Rgba([255, 0, 0, 255]));
        img.put_pixel(2, 1, image::Rgba([0, 0, 255, 255]));
        img.put_pixel(1, 1, image::Rgba([10, 20, 30, 255]));
        let bytes = slice_bmp(&img);
        assert_eq!(&bytes[..2], b"BM");
        let back = image::load_from_memory_with_format(&bytes, image::ImageFormat::Bmp).unwrap().to_rgba8();
        assert_eq!(back.dimensions(), (3, 2));
        assert_eq!(back.as_raw(), img.as_raw());
    }

    #[test]
    fn grab_while_paused_copies_but_does_not_save() {
        assert_eq!(grab_actions(true, false), (true, true));
        assert_eq!(grab_actions(true, true), (true, false));
        assert_eq!(grab_actions(false, false), (false, false));
    }
}
