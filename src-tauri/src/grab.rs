//! Grab text from the screen: snapshot every monitor in memory (GDI), crop the dragged box,
//! read it with the offline OCR, copy the text and save it to history.
//!
//! The snapshot lives only in [`GrabSession`] (never written to disk, never logged) and is
//! dropped by whoever closes the overlays. Recognized text is never logged.

use std::mem::size_of;
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};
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
    DeleteDC, DeleteObject, EnumDisplayMonitors, GdiFlush, GetDC, HDC, HGDIOBJ, HMONITOR, ReleaseDC, SRCCOPY, SelectObject,
};
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, GetForegroundWindow, GetWindowThreadProcessId, SetForegroundWindow,
};
use windows::core::BOOL;

use crate::ingest::{self, IngestOutcome, PauseState, Workers};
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

#[derive(Debug, PartialEq, Eq)]
pub enum GrabNote {
    Copied(usize),
    NoText,
    Unavailable,
    CopyFailed,
}

/// Smallest box (in snapshot pixels) that counts as a drag rather than a click.
const MIN_BOX: u32 = 6;
/// Crops shorter than this are upscaled so small UI text reads better.
const UPSCALE_BELOW_H: u32 = 40;

/// Overlay page CSS pixels (monitor-local) to pixels of that monitor's snapshot slice.
/// `inner` is the page's own `innerWidth`/`innerHeight`, so the mapping follows what the
/// page really laid out (whatever the OS-reported scale says) and always spans the slice.
pub fn css_to_px(css: (f64, f64), inner: (f64, f64), px_size: (u32, u32)) -> (u32, u32) {
    let f = |v: f64, inner: f64, px: u32| {
        let r = (v / inner * f64::from(px)).round();
        if r.is_finite() { r.clamp(0.0, f64::from(px)) as u32 } else { 0 }
    };
    (f(css.0, inner.0, px_size.0), f(css.1, inner.1, px_size.1))
}

/// The page's reported inner size when usable, else the slice size divided by the monitor scale.
fn usable_inner(inner: (f64, f64), px_size: (u32, u32), scale: f64) -> (f64, f64) {
    let ok = |v: f64| v.is_finite() && v > 0.0;
    let fallback = |px: u32| f64::from(px) / if ok(scale) { scale } else { 1.0 };
    (
        if ok(inner.0) { inner.0 } else { fallback(px_size.0) },
        if ok(inner.1) { inner.1 } else { fallback(px_size.1) },
    )
}

/// Reveal gate: an overlay is shown only once its page has loaded AND it has been placed.
/// `mark_*` returns true for exactly the call that completes the pair.
#[derive(Default)]
pub struct RevealGate(AtomicU8);

impl RevealGate {
    const LOADED: u8 = 1;
    const PLACED: u8 = 2;
    fn mark(&self, bit: u8) -> bool {
        let prev = self.0.fetch_or(bit, Ordering::SeqCst);
        prev & bit == 0 && prev | bit == Self::LOADED | Self::PLACED
    }
    pub fn mark_loaded(&self) -> bool {
        self.mark(Self::LOADED)
    }
    pub fn mark_placed(&self) -> bool {
        self.mark(Self::PLACED)
    }
}

/// What a late (or failed) overlay build may clean up: the whole session only if this run
/// still owns it, otherwise just the windows it built itself.
#[derive(Debug, PartialEq, Eq)]
pub enum Cleanup {
    Session,
    OwnWindows,
}

pub fn cleanup_scope(still_current: bool) -> Cleanup {
    if still_current { Cleanup::Session } else { Cleanup::OwnWindows }
}

/// A finished OCR is used only if its grab is still the current one (Esc cancels).
pub fn result_wanted(started: u64, now: u64) -> bool {
    started == now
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
        GrabNote::CopyFailed => "Couldn’t copy the text".to_string(),
    }
}

/// What a finished OCR amounts to: the note to show (`None` means success, the caller
/// supplies `Copied(words)`) and whether to save the text to history.
#[derive(Debug, PartialEq, Eq)]
pub struct Outcome {
    pub note: Option<GrabNote>,
    pub save: bool,
}

/// `write_ok` is `None` when no write was attempted (no text found, or the result is not
/// wanted any more). Nothing is saved unless the text was found, wanted and really copied.
pub fn after_ocr(text_found: bool, wanted: bool, write_ok: Option<bool>) -> Outcome {
    if !wanted || !text_found {
        return Outcome { note: Some(GrabNote::NoText), save: false };
    }
    match write_ok {
        Some(true) => Outcome { note: None, save: true },
        _ => Outcome { note: Some(GrabNote::CopyFailed), save: false },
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
            // Make sure the batched blit has landed in the DIB before its bits are read.
            let _ = GdiFlush();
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
pub fn finish(app: &AppHandle, monitor: u32, a: (f64, f64), b: (f64, f64), inner: (f64, f64)) -> GrabNote {
    let (crop, started) = {
        let session = app.state::<GrabSession>();
        let guard = session.lock();
        let Some(shot) = guard.as_ref().and_then(|v| v.iter().find(|s| s.id == monitor)) else {
            return GrabNote::NoText;
        };
        let (iw, ih) = shot.pixels.dimensions();
        let inner = usable_inner(inner, (iw, ih), shot.scale);
        let Some(r) = crop_rect(css_to_px(a, inner, (iw, ih)), css_to_px(b, inner, (iw, ih)), iw, ih) else {
            return GrabNote::NoText;
        };
        // Read while the session lock is held, so a close after this point is seen as newer.
        let crop = imageops::crop_imm(&shot.pixels, r.x as u32, r.y as u32, r.w, r.h).to_image();
        (crop, GENERATION.load(Ordering::SeqCst))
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
    let wanted = result_wanted(started, GENERATION.load(Ordering::SeqCst));
    let text = text.trim().to_string();
    let text_found = !text.is_empty();
    // Cancelled while reading (not wanted) or nothing read: no clipboard, no history.
    if !wanted || !text_found {
        return after_ocr(text_found, wanted, None).note.unwrap_or(GrabNote::NoText);
    }
    let words = if words == 0 { text.split_whitespace().count() } else { words };

    let now = now_ms();
    let paused = app.state::<PauseState>().is_paused(now);
    let (_, may_save) = grab_actions(true, paused);
    let write_ok = match crate::clipboard::write_text(&text) {
        Ok(_) => true,
        Err(e) => {
            log::warn!("grab clipboard write failed: {e}");
            false
        }
    };
    let outcome = after_ocr(true, wanted, Some(write_ok));
    if let Some(note) = outcome.note {
        return note;
    }
    if outcome.save && may_save {
        let store = app.state::<Arc<Store>>();
        let snapshot = app.state::<SettingsState>().settings.read().unwrap().clone();
        match ingest::ingest_text(&store, &text, "Hikae", &snapshot, paused, now) {
            Ok(IngestOutcome::Stored { id, is_new, kind, secret, .. }) => {
                log::info!("grab stored id={id} new={is_new}");
                if secret {
                    crate::secrets::arm(app);
                }
                if is_new && ingest::should_fetch_meta(kind, secret) {
                    let _ = app.state::<Workers>().link_tx.send(id);
                }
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
    let mut built: Vec<WebviewWindow> = Vec::new();
    for (i, (id, rect)) in rects.into_iter().enumerate() {
        if !current(generation) {
            break;
        }
        match open_overlay(app, id, rect, i == 0) {
            Ok(win) => built.push(win),
            Err(e) => {
                log::warn!("opening grab overlay {id} failed: {e}");
                finish_cleanup(app, generation, &built);
                return;
            }
        }
    }
    // A close that raced the window builds may have missed the newest windows.
    if !current(generation) {
        finish_cleanup(app, generation, &built);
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

/// Cleans up after a failed or late build: the whole session if this grab is still current,
/// otherwise only the windows this run built (a newer grab's session and windows stay).
fn finish_cleanup(app: &AppHandle, generation: u64, built: &[WebviewWindow]) {
    // The currency check and the close share one guard, so a newer grab can't slip in between.
    let scope = {
        let state = app.state::<GrabSession>();
        let mut session = state.lock();
        cleanup_under_guard(&mut session, generation)
    };
    match scope {
        Cleanup::Session => destroy_overlays(app),
        Cleanup::OwnWindows => {
            for win in built {
                let _ = win.destroy();
            }
        }
    }
}

/// With the session lock held: if `generation` is still current, closes the session (bump and
/// take together); otherwise leaves it alone.
fn cleanup_under_guard(session: &mut Option<Vec<MonitorShot>>, generation: u64) -> Cleanup {
    let scope = cleanup_scope(current(generation));
    if scope == Cleanup::Session {
        drop(bump_and_take(session));
    }
    scope
}

/// With the session lock held: bumps the generation and takes the snapshots in one step, so a
/// `finish` can never see the session of a grab that was already cancelled.
fn bump_and_take(session: &mut Option<Vec<MonitorShot>>) -> Option<Vec<MonitorShot>> {
    GENERATION.fetch_add(1, Ordering::SeqCst);
    session.take()
}

/// One borderless, always-on-top overlay covering `rect` (physical pixels) exactly. It is
/// created hidden on a black background and shown once its page (and snapshot) has loaded.
fn open_overlay(app: &AppHandle, id: u32, rect: PhysRect, take_focus: bool) -> tauri::Result<WebviewWindow> {
    let label = format!("{LABEL_PREFIX}{id}");
    let url = WebviewUrl::App(format!("grab.html?m={id}").into());
    let gate = Arc::new(RevealGate::default());
    let page_gate = gate.clone();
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
            if payload.event() == PageLoadEvent::Finished && page_gate.mark_loaded() {
                reveal(&win, take_focus);
            }
        })
        .build()?;
    // Physical pixels: moved first (a move onto a monitor with another scale rescales the
    // window), then sized, then offset by any invisible frame so the page covers `rect`.
    if let Err(e) = crate::popup::place_window(&win, (rect.x, rect.y), PhysicalSize::new(rect.w, rect.h)) {
        let _ = win.destroy();
        return Err(e);
    }
    // Shown only now if the page already loaded; otherwise the page load shows it.
    if gate.mark_placed() {
        reveal(&win, take_focus);
    }
    Ok(win)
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
    let shots = {
        let state = app.state::<GrabSession>();
        let mut session = state.lock();
        bump_and_take(&mut session)
    };
    drop(shots);
    destroy_overlays(app);
}

fn destroy_overlays(app: &AppHandle) {
    for win in overlay_windows(app) {
        if let Err(e) = win.destroy() {
            log::warn!("closing grab overlay failed: {e}");
        }
    }
}

/// Reads the dragged box and returns the note to show. OCR runs on a blocking thread.
#[tauri::command]
pub async fn grab_finish(
    app: AppHandle,
    monitor: u32,
    a: (f64, f64),
    b: (f64, f64),
    inner: (f64, f64),
) -> String {
    let handle = app.clone();
    let note = tauri::async_runtime::spawn_blocking(move || finish(&handle, monitor, a, b, inner))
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
        // 1920x1080 slice at 100%, and 2880x1620 at 150% (page is 1920x1080 CSS px).
        assert_eq!(css_to_px((100.0, 40.0), (1920.0, 1080.0), (1920, 1080)), (100, 40));
        assert_eq!(css_to_px((100.0, 40.0), (1920.0, 1080.0), (2880, 1620)), (150, 60));
    }

    #[test]
    fn mapping_follows_inner_size_not_scale() {
        // The OS says 150% but the page laid out at 2560 CSS px over 2880 px (112.5%).
        assert_eq!(css_to_px((1280.0, 720.0), (2560.0, 1440.0), (2880, 1620)), (1440, 810));
        // The far edge always lands on the slice's last pixel edge, and never past it.
        assert_eq!(css_to_px((2560.0, 1440.0), (2560.0, 1440.0), (2880, 1620)), (2880, 1620));
        assert_eq!(css_to_px((9999.0, -5.0), (2560.0, 1440.0), (2880, 1620)), (2880, 0));
    }

    #[test]
    fn unusable_inner_falls_back_to_scale() {
        assert_eq!(usable_inner((0.0, f64::NAN), (2880, 1620), 1.5), (1920.0, 1080.0));
        assert_eq!(usable_inner((1000.0, 500.0), (2880, 1620), 1.5), (1000.0, 500.0));
    }

    #[test]
    fn maps_point_on_negative_origin_monitor() {
        // Slices are monitor-local: the monitor's own origin never enters the mapping.
        let shot_rect = PhysRect { x: -1920, y: 0, w: 1920, h: 1080 };
        assert!(shot_rect.x < 0);
        assert_eq!(css_to_px((10.0, 10.0), (1536.0, 864.0), (1920, 1080)), (13, 13));
    }

    #[test]
    fn reveal_needs_both_loaded_and_placed() {
        let g = RevealGate::default();
        assert!(!g.mark_loaded());
        assert!(g.mark_placed());
        let g = RevealGate::default();
        assert!(!g.mark_placed());
        assert!(g.mark_loaded());
        // Only one caller ever completes the pair.
        assert!(!g.mark_loaded());
        assert!(!g.mark_placed());
    }

    #[test]
    fn cancelled_grab_result_is_dropped() {
        assert!(result_wanted(4, 4));
        assert!(!result_wanted(4, 5));
    }

    #[test]
    fn late_cleanup_leaves_a_newer_session_alone() {
        assert_eq!(cleanup_scope(true), Cleanup::Session);
        assert_eq!(cleanup_scope(false), Cleanup::OwnWindows);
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
    fn copy_failure_is_reported_and_not_saved() {
        assert_eq!(after_ocr(true, true, Some(false)), Outcome { note: Some(GrabNote::CopyFailed), save: false });
        assert_eq!(after_ocr(true, true, Some(true)), Outcome { note: None, save: true });
        assert_eq!(after_ocr(false, true, None), Outcome { note: Some(GrabNote::NoText), save: false });
        assert_eq!(after_ocr(true, false, None), Outcome { note: Some(GrabNote::NoText), save: false });
        assert_eq!(note_text(&GrabNote::CopyFailed), "Couldn’t copy the text");
    }

    #[test]
    fn close_and_generation_are_atomic() {
        let mut session = Some(vec![]);
        let started = GENERATION.load(Ordering::SeqCst);
        assert!(result_wanted(started, GENERATION.load(Ordering::SeqCst)));
        drop(bump_and_take(&mut session));
        // After the close, a finish that carries the old generation is rejected, and no
        // session is left for a new finish to crop.
        assert!(session.is_none());
        assert!(!result_wanted(started, GENERATION.load(Ordering::SeqCst)));
        // A late cleanup of the same (now stale) generation leaves the session alone.
        let mut newer = Some(vec![]);
        assert_eq!(cleanup_under_guard(&mut newer, started), Cleanup::OwnWindows);
        assert!(newer.is_some());
        let now = GENERATION.load(Ordering::SeqCst);
        assert_eq!(cleanup_under_guard(&mut newer, now), Cleanup::Session);
        assert!(newer.is_none());
    }

    #[test]
    fn grab_while_paused_copies_but_does_not_save() {
        assert_eq!(grab_actions(true, false), (true, true));
        assert_eq!(grab_actions(true, true), (true, false));
        assert_eq!(grab_actions(false, false), (false, false));
    }
}
