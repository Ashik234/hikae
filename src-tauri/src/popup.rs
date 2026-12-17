//! The popup window (spec section 6.3): global hotkey, placement near the caret or
//! cursor, show/hide, and the Mica/Acrylic backdrop.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewWindow, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutEvent, ShortcutState};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL, ICoreWebView2_19,
};
use window_vibrancy::{apply_acrylic, apply_mica};
use windows_core_wv2::Interface;
use windows::UI::Color;
use windows::UI::ViewManagement::{UIColorType, UISettings};
use windows::Win32::Foundation::{ERROR_SUCCESS, HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    ClientToScreen, EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFO,
    MONITORINFOEXW, MonitorFromPoint,
};
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VIRTUAL_KEY, VK_LBUTTON, VK_RBUTTON};
use windows::Win32::UI::WindowsAndMessaging::{
    GUITHREADINFO, GetClassNameW, GetCursorPos, GetForegroundWindow, GetGUIThreadInfo, GetSystemMetrics, GetWindowThreadProcessId,
    SM_SWAPBUTTON,
};
use windows::core::w;

use crate::settings::{FALLBACK_HOTKEY, PopupPlacement, SavedPos, SettingsState, Theme};

pub const LABEL: &str = "popup";
const LOGICAL_SIZE: (f64, f64) = (640.0, 480.0);
const GAP: i32 = 8;
const DEFAULT_ACCENT: &str = "#0078d4";
const WIN11_FIRST_BUILD: u32 = 22000;
/// How long a blur waits for the foreground switch to settle before checking it.
const BLUR_SETTLE: Duration = Duration::from_millis(50);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// Top-left of a popup of `size` shown `gap` below `anchor`, or above it when it would
/// overflow the bottom, then clamped into `work` (left/top edges win when it cannot fit).
/// All values are physical pixels.
pub fn place_popup(anchor: (i32, i32), size: (i32, i32), work: Rect, gap: i32) -> (i32, i32) {
    let (w, h) = size;
    let mut y = anchor.1 + gap;
    if y + h > work.bottom {
        y = anchor.1 - gap - h;
    }
    let x = anchor.0.min(work.right - w).max(work.left);
    let y = y.min(work.bottom - h).max(work.top);
    (x, y)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HotkeyStatus {
    pub active: Option<String>,
    pub fell_back: bool,
    /// The grab-text shortcut when it is registered.
    pub grab_active: Option<String>,
    /// Quick-paste shortcuts that could not be registered (taken by another app or equal to
    /// the popup or grab shortcut).
    pub quick_taken: Vec<String>,
}

/// Whether `hwnd` (of a window of class `class_name` owned by process `window_pid`) may
/// be remembered as the paste target: a real window of another process that is not the
/// taskbar.
pub fn is_foreign_target(hwnd: isize, own_pid: u32, class_name: &str, window_pid: u32) -> bool {
    hwnd != 0 && window_pid != own_pid && !SHELL_CLASSES.contains(&class_name)
}

const SHELL_CLASSES: [&str; 4] = ["Shell_TrayWnd", "Shell_SecondaryTrayWnd", "Progman", "WorkerW"];

/// The window the popup was summoned over; paste returns focus to it.
pub struct PasteTarget(pub Mutex<Option<isize /*HWND*/>>);

/// The popup's normal frame: outer position and inner size, in physical pixels.
type NormalRect = (PhysicalPosition<i32>, PhysicalSize<u32>);

/// The normal rect remembered by [`set_viewer_mode`]; `Some` while the popup is in viewer
/// mode.
pub struct ViewerState(pub Mutex<Option<NormalRect>>);

/// Takes the remembered normal rect, leaving the state in normal mode.
fn take_restore(state: &ViewerState) -> Option<NormalRect> {
    state.0.lock().unwrap_or_else(|e| e.into_inner()).take()
}

/// The viewer's visible rect: 80% × 80% of `work`, centred (integer maths rounded down).
pub(crate) fn viewer_rect(work: Rect) -> Rect {
    let (w, h) = (work.right - work.left, work.bottom - work.top);
    let (vw, vh) = (w * 4 / 5, h * 4 / 5);
    let left = work.left + (w - vw) / 2;
    let top = work.top + (h - vh) / 2;
    Rect { left, top, right: left + vw, bottom: top + vh }
}

/// Where a popup of `size` opens for a remembered spot: the saved origin clamped so the
/// whole popup fits in the work area of the saved monitor (left/top win when it cannot
/// fit), or `None` when that monitor is no longer connected. `monitors` holds each
/// connected monitor's device name and work area.
pub(crate) fn remembered_origin(
    saved: &SavedPos,
    monitors: &[(String, Rect)],
    size: (i32, i32),
) -> Option<(i32, i32)> {
    let (_, work) = monitors.iter().find(|(name, _)| *name == saved.monitor)?;
    let x = saved.x.min(work.right - size.0).max(work.left);
    let y = saved.y.min(work.bottom - size.1).max(work.top);
    Some((x, y))
}

/// How long the popup must stay still, with the mouse button up, before a drag counts as
/// finished.
const DRAG_SETTLE: Duration = Duration::from_millis(350);

/// Where a user drag of the popup's top bar stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DragState {
    Idle,
    /// The frontend saw a press on the drag region; no move yet.
    Armed,
    /// The window has moved since the press.
    Dragging,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DragEvent {
    /// Mouse pressed on the drag region.
    Begin,
    /// The window moved.
    Moved,
    /// The settle delay ran out.
    Settle,
    /// The popup lost focus. Windows activates another window on mouse-down, so the
    /// button may already be held for the click that took focus away.
    Blur,
    /// A programmatic `hide()`.
    Hide,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DragAction {
    None,
    /// (Re)start the settle delay.
    StartSettle,
    Save,
}

/// The drag-end decision. Only moves that follow a press count (and the first one must
/// come with the primary button down, else it was a programmatic move after a click); the
/// position is saved once the window has been still with the button released.
pub(crate) fn drag_event(state: DragState, event: DragEvent, button_down: bool) -> (DragState, DragAction) {
    use {DragAction as A, DragEvent as E, DragState as S};
    match (state, event) {
        // A press or a click-away cannot happen during the user's own native drag, so a
        // drag still pending here has already been dropped: save it.
        (S::Dragging, E::Begin) => (S::Armed, A::Save),
        (S::Dragging, E::Blur) => (S::Idle, A::Save),
        (S::Dragging, E::Hide) if !button_down => (S::Idle, A::Save),
        (_, E::Begin) => (S::Armed, A::None),
        (_, E::Blur | E::Hide) => (S::Idle, A::None),
        (S::Idle, _) => (S::Idle, A::None),
        (S::Armed, E::Moved) if !button_down => (S::Idle, A::None),
        (S::Armed | S::Dragging, E::Moved) => (S::Dragging, A::StartSettle),
        (S::Dragging, E::Settle) if button_down => (S::Dragging, A::StartSettle),
        (S::Dragging, E::Settle) => (S::Idle, A::Save),
        (S::Armed, E::Settle) => (S::Armed, A::None),
    }
}

#[derive(Debug)]
struct Drag {
    state: DragState,
    last_move: Instant,
    /// Bumped whenever the drag is armed or cancelled, retiring any settle thread.
    generation: u64,
    settling: bool,
}

/// Drag tracking for the popup (see [`drag_event`]).
pub struct DragTracker(Mutex<Drag>);

impl DragTracker {
    fn new() -> Self {
        Self(Mutex::new(Drag { state: DragState::Idle, last_move: Instant::now(), generation: 0, settling: false }))
    }
}

/// The mouse button that drags: the physical right one when the buttons are swapped.
fn primary_button(swapped: bool) -> VIRTUAL_KEY {
    if swapped { VK_RBUTTON } else { VK_LBUTTON }
}

fn primary_button_down() -> bool {
    // SAFETY: plain Win32 queries.
    unsafe {
        let key = primary_button(GetSystemMetrics(SM_SWAPBUTTON) != 0);
        GetAsyncKeyState(i32::from(key.0)) as u16 & 0x8000 != 0
    }
}

/// Feeds `event` to the tracker and starts the settle thread when asked to.
fn drag_input(app: &AppHandle, event: DragEvent) {
    let Some(tracker) = app.try_state::<DragTracker>() else {
        return;
    };
    let mut d = tracker.0.lock().unwrap_or_else(|e| e.into_inner());
    if matches!(event, DragEvent::Begin | DragEvent::Blur | DragEvent::Hide) {
        d.generation += 1;
        d.settling = false;
    }
    let (state, action) = drag_event(d.state, event, primary_button_down());
    d.state = state;
    match action {
        DragAction::StartSettle => {
            d.last_move = Instant::now();
            if !d.settling {
                d.settling = true;
                let generation = d.generation;
                let app = app.clone();
                std::thread::spawn(move || settle_drag(&app, generation));
            }
        }
        DragAction::Save => {
            // Not under the lock: reading the window may wait for the main thread, which
            // may be waiting for this lock.
            drop(d);
            save_dropped(app);
        }
        DragAction::None => {}
    }
}

/// Saves a finished drop right away: the position is read now (before the caller moves
/// the window again), the disk write happens off this thread.
fn save_dropped(app: &AppHandle) {
    match capture_position(app) {
        Ok(true) => {
            let app = app.clone();
            std::thread::spawn(move || persist_position(&app));
        }
        Ok(false) => {}
        Err(e) => log::warn!("saving the popup position failed: {e}"),
    }
}

/// Waits for the popup to stop moving, then saves its position once the button is up.
/// One thread per drag; it exits as soon as the drag is cancelled or re-armed.
fn settle_drag(app: &AppHandle, generation: u64) {
    loop {
        let wait = {
            let tracker = app.state::<DragTracker>();
            let mut d = tracker.0.lock().unwrap_or_else(|e| e.into_inner());
            if d.generation != generation {
                return;
            }
            let quiet = d.last_move.elapsed();
            if quiet >= DRAG_SETTLE {
                let (state, action) = drag_event(d.state, DragEvent::Settle, primary_button_down());
                d.state = state;
                match action {
                    DragAction::StartSettle => d.last_move = Instant::now(),
                    DragAction::Save => {
                        d.generation += 1;
                        d.settling = false;
                        drop(d);
                        if let Err(e) = save_position(app) {
                            log::warn!("saving the popup position failed: {e}");
                        }
                        return;
                    }
                    DragAction::None => {
                        d.settling = false;
                        return;
                    }
                }
                DRAG_SETTLE
            } else {
                DRAG_SETTLE - quiet
            }
        };
        std::thread::sleep(wait);
    }
}

/// The popup saw a press on its drag region: start watching for a user drag.
pub fn drag_begin(app: &AppHandle) {
    drag_input(app, DragEvent::Begin);
}

/// What the UI needs to know about the popup's environment (read by `ui_info`).
pub struct UiStatus {
    pub hotkey: Mutex<HotkeyStatus>,
    pub backdrop: &'static str,
}

/// Wires the popup window at startup: hide on focus loss, backdrop, hotkey, state.
pub fn init(app: &AppHandle) {
    app.manage(PasteTarget(Mutex::new(None)));
    app.manage(ViewerState(Mutex::new(None)));
    app.manage(DragTracker::new());
    let backdrop = match app.get_webview_window(LABEL) {
        Some(win) => {
            let handle = app.clone();
            let own = win.hwnd().ok().map(|h| h.0 as isize);
            win.on_window_event(move |e| {
                match e {
                    WindowEvent::Focused(false) => {
                        drag_input(&handle, DragEvent::Blur);
                        on_blur(&handle, own);
                    }
                    WindowEvent::Moved(_) => drag_input(&handle, DragEvent::Moved),
                    _ => {}
                }
            });
            // The popup starts hidden.
            set_memory_target(&win, false);
            apply_backdrop(&win)
        }
        None => {
            log::warn!("popup window missing");
            "solid"
        }
    };
    log::info!("popup backdrop: {backdrop}");
    let preferred = app.state::<SettingsState>().settings.read().unwrap().hotkey.clone();
    let grab = app.state::<SettingsState>().settings.read().unwrap().grab_hotkey.clone();
    let quick = {
        let s = app.state::<SettingsState>();
        let s = s.settings.read().unwrap();
        s.quick_keys()
    };
    let hotkey = register_hotkeys(app, &preferred, &grab, crate::grab::start, quick);
    app.manage(UiStatus { hotkey: Mutex::new(hotkey), backdrop });
}

/// Whether the popup has really lost the foreground: `own` is not the foreground window
/// (an unknown own handle counts as lost).
fn lost_foreground(foreground: isize, own: Option<isize>) -> bool {
    own.is_none_or(|own| foreground != own)
}

fn popup_lost_foreground(own: Option<isize>) -> bool {
    lost_foreground(unsafe { GetForegroundWindow() }.0 as isize, own)
}

/// A blur only means the webview lost keyboard focus (e.g. to its own parent HWND during
/// show or WebView2 start-up), and it arrives before the foreground switch settles. So
/// re-check the real foreground window after a short delay and hide only if it moved
/// to another window while the popup is still visible.
fn on_blur(app: &AppHandle, own: Option<isize>) {
    let lost_now = popup_lost_foreground(own);
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(BLUR_SETTLE);
        let lost = popup_lost_foreground(own);
        let visible = app
            .get_webview_window(LABEL)
            .and_then(|w| w.is_visible().ok())
            .unwrap_or(false);
        log::debug!("popup blur: lost foreground at blur={lost_now}, after settle={lost}, visible={visible}");
        if visible && lost {
            hide(&app);
        }
    });
}

fn on_hotkey(app: &AppHandle, _shortcut: &Shortcut, event: ShortcutEvent) {
    if event.state == ShortcutState::Pressed {
        toggle(app);
    }
}

/// The grab shortcut to register: none when it is off (empty) or equals the popup key
/// that is actually active (compared by meaning).
pub fn grab_to_register<'a>(grab: &'a str, popup_active: Option<&str>) -> Option<&'a str> {
    if grab.is_empty() || popup_active.is_some_and(|p| crate::settings::same_shortcut(p, grab)) {
        return None;
    }
    Some(grab)
}

/// Registers the popup shortcut (`popup`, else [`FALLBACK_HOTKEY`], else nothing) and then
/// the grab shortcut `grab` when [`grab_to_register`] allows. Replaces any earlier
/// registrations. `on_grab` runs when the grab shortcut is pressed.
/// When `quick` is `Some`, the nine quick-paste shortcuts follow; any that clash with the
/// active popup or grab shortcut, or that another app holds, land in `quick_taken`.
pub fn register_hotkeys(
    app: &AppHandle,
    popup: &str,
    grab: &str,
    on_grab: fn(&AppHandle),
    quick: Option<crate::settings::QuickPasteKeys>,
) -> HotkeyStatus {
    let shortcuts = app.global_shortcut();
    if let Err(e) = shortcuts.unregister_all() {
        log::warn!("unregistering hotkeys failed: {e}");
    }
    let try_register = |hotkey: &str, grab_key: bool| {
        let res = if grab_key {
            shortcuts.on_shortcut(hotkey, move |app, _, event| {
                if event.state == ShortcutState::Pressed {
                    on_grab(app);
                }
            })
        } else {
            shortcuts.on_shortcut(hotkey, on_hotkey)
        };
        match res {
            Ok(()) => {
                log::info!("hotkey registered: {hotkey}");
                true
            }
            Err(e) => {
                log::warn!("hotkey {hotkey} could not be registered: {e}");
                false
            }
        }
    };
    let mut status = HotkeyStatus::default();
    if try_register(popup, false) {
        status.active = Some(popup.to_string());
    } else if popup != FALLBACK_HOTKEY && try_register(FALLBACK_HOTKEY, false) {
        status.active = Some(FALLBACK_HOTKEY.to_string());
        status.fell_back = true;
    } else {
        log::warn!("no hotkey registered");
    }
    if let Some(g) = grab_to_register(grab, status.active.as_deref())
        && try_register(g, true)
    {
        status.grab_active = Some(g.to_string());
    }
    if let Some(keys) = quick {
        for (i, acc) in crate::quickpaste::accelerators(keys).into_iter().enumerate() {
            let clash = [status.active.as_deref(), status.grab_active.as_deref()]
                .into_iter()
                .flatten()
                .any(|k| crate::settings::same_shortcut(k, &acc));
            let n = i + 1;
            let ok = !clash
                && match shortcuts.on_shortcut(acc.as_str(), move |app, _, event| {
                    if event.state == ShortcutState::Pressed {
                        crate::quickpaste::paste_slot(app, n);
                    }
                }) {
                    Ok(()) => true,
                    Err(e) => {
                        log::warn!("quick paste hotkey {acc} could not be registered: {e}");
                        false
                    }
                };
            if !ok {
                status.quick_taken.push(acc);
            }
        }
    }
    status
}

/// True while the popup window is shown.
pub fn is_visible(app: &AppHandle) -> bool {
    app.get_webview_window(LABEL)
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(false)
}

/// Shows the popup if hidden, hides it if visible.
pub fn toggle(app: &AppHandle) {
    if is_visible(app) { hide(app) } else { show(app) }
}

/// Records the foreground window as the paste target, places the popup near the caret
/// (or cursor), shows and focuses it, and emits `popup-shown`.
pub fn show(app: &AppHandle) {
    let Some(win) = app.get_webview_window(LABEL) else {
        return;
    };
    let own = win.hwnd().ok().map(|h| h.0 as isize);
    let foreground = unsafe { GetForegroundWindow() };
    if let Some(target) = app.try_state::<PasteTarget>() {
        // Never keep an earlier summon's target: a stale one could paste into the wrong app.
        *target.0.lock().unwrap_or_else(|e| e.into_inner()) = foreign_target(foreground).filter(|&h| Some(h) != own);
    }
    // A viewer_mode(true) that raced a hide must not leave a stale normal rect behind;
    // `position` sets the normal rect anew.
    if let Some(state) = app.try_state::<ViewerState>() {
        take_restore(&state);
    }
    position(app, &win);
    set_memory_target(&win, true);
    if let Err(e) = win.show() {
        log::warn!("showing popup failed: {e}");
    }
    if let Err(e) = win.set_focus() {
        log::warn!("focusing popup failed: {e}");
    }
    log::debug!("popup shown: foreground={}", !popup_lost_foreground(own));
    // A timed pause may have run out since the last check.
    crate::tray::sync_pause(app);
    if let Err(e) = win.emit_to(LABEL, "popup-shown", ()) {
        log::warn!("emitting popup-shown failed: {e}");
    }
}

/// Hides the popup, first leaving viewer mode so the next summon opens at normal size, and
/// emits `popup-hidden` (the page re-masks any revealed secret before it can be shown again).
pub fn hide(app: &AppHandle) {
    drag_input(app, DragEvent::Hide);
    if let Some(win) = app.get_webview_window(LABEL) {
        if let Err(e) = win.emit_to(LABEL, "popup-hidden", ()) {
            log::warn!("emitting popup-hidden failed: {e}");
        }
        if let Some(normal) = app.try_state::<ViewerState>().and_then(|s| take_restore(&s))
            && let Err(e) = restore(&win, normal)
        {
            log::warn!("restoring the popup size failed: {e}");
        }
        if let Err(e) = win.hide() {
            log::warn!("hiding popup failed: {e}");
        }
        set_memory_target(&win, false);
    }
}

/// WebView2 memory target: `Low` while the window is hidden (WebView2 trims its working
/// set and caches), `Normal` while it is shown.
fn memory_target(visible: bool) -> COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL {
    if visible { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL } else { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW }
}

/// Applies [`memory_target`] to `win`'s WebView2 (needs runtime 1.0.1661+; older runtimes
/// just keep the default level).
pub fn set_memory_target(win: &WebviewWindow, visible: bool) {
    let level = memory_target(visible);
    let result = win.with_webview(move |wv| {
        let applied = unsafe {
            wv.controller()
                .CoreWebView2()
                .and_then(|core| core.cast::<ICoreWebView2_19>())
                .and_then(|core| core.SetMemoryUsageTargetLevel(level))
        };
        if let Err(e) = applied {
            log::warn!("setting WebView2 memory target failed: {e}");
        }
    });
    if let Err(e) = result {
        log::warn!("reaching the webview failed: {e}");
    }
}

/// `hwnd` as a handle value if it passes [`is_foreign_target`].
fn foreign_target(hwnd: HWND) -> Option<isize> {
    let mut buf = [0u16; 256];
    // SAFETY: plain Win32 queries; both tolerate any handle value.
    let (len, pid) = unsafe {
        let len = GetClassNameW(hwnd, &mut buf).max(0) as usize;
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        (len, pid)
    };
    let class = String::from_utf16_lossy(&buf[..len]);
    let value = hwnd.0 as isize;
    is_foreign_target(value, std::process::id(), &class, pid).then_some(value)
}

/// Caret bottom-left in screen pixels plus the caret height, if the foreground thread
/// exposes a caret.
fn caret_anchor() -> Option<((i32, i32), i32)> {
    unsafe {
        let thread = GetWindowThreadProcessId(GetForegroundWindow(), None);
        if thread == 0 {
            return None;
        }
        let mut info = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
        GetGUIThreadInfo(thread, &mut info).ok()?;
        let rc = info.rcCaret;
        if info.hwndCaret.is_invalid() || rc.bottom <= rc.top {
            return None;
        }
        let mut pt = POINT { x: rc.left, y: rc.bottom };
        ClientToScreen(info.hwndCaret, &mut pt).ok().ok()?;
        Some(((pt.x, pt.y), rc.bottom - rc.top))
    }
}

fn cursor_anchor() -> (i32, i32) {
    let mut pt = POINT::default();
    let _ = unsafe { GetCursorPos(&mut pt) };
    (pt.x, pt.y)
}

/// Work area and DPI scale of `monitor`.
fn monitor_info(monitor: HMONITOR) -> Option<(Rect, f64)> {
    // SAFETY: plain Win32 queries on a monitor handle from MonitorFrom*.
    unsafe {
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return None;
        }
        let (mut dpi_x, mut dpi_y) = (96u32, 96u32);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y);
        let r = info.rcWork;
        Some((Rect { left: r.left, top: r.top, right: r.right, bottom: r.bottom }, f64::from(dpi_x) / 96.0))
    }
}

/// Work area and DPI scale of the monitor containing (or nearest to) `pt`.
fn monitor_at(pt: (i32, i32)) -> Option<(Rect, f64)> {
    monitor_info(unsafe { MonitorFromPoint(POINT { x: pt.0, y: pt.1 }, MONITOR_DEFAULTTONEAREST) })
}

/// Moves and sizes `win` so its visible client area is `size` at (x, y).
pub(crate) fn place_window(win: &WebviewWindow, (x, y): (i32, i32), size: PhysicalSize<u32>) -> tauri::Result<()> {
    // Move first so a DPI change on the new monitor cannot rescale the size set after it.
    win.set_position(PhysicalPosition::new(x, y))?;
    win.set_size(size)?;
    // `set_position` moves the outer frame, which has invisible borders around the
    // client area; offset by them so the visible window lands at (x, y).
    let (dx, dy) = match (win.outer_position(), win.inner_position()) {
        (Ok(outer), Ok(inner)) => (inner.x - outer.x, inner.y - outer.y),
        _ => (0, 0),
    };
    win.set_position(PhysicalPosition::new(x - dx, y - dy))
}

/// Device name, work area and DPI scale of every connected monitor.
fn all_monitors() -> Vec<(String, Rect, f64)> {
    unsafe extern "system" fn collect(monitor: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> windows::core::BOOL {
        // SAFETY: `data` is the `Vec` passed to `EnumDisplayMonitors` below.
        let out = unsafe { &mut *(data.0 as *mut Vec<(String, Rect, f64)>) };
        if let (Some(name), Some((work, scale))) = (monitor_name(monitor), monitor_info(monitor)) {
            out.push((name, work, scale));
        }
        true.into()
    }
    let mut out: Vec<(String, Rect, f64)> = Vec::new();
    // SAFETY: the callback only runs during this call and `out` outlives it.
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(collect), LPARAM(&mut out as *mut _ as isize)) };
    out
}

/// The monitor's device name (for example `\\.\DISPLAY1`).
fn monitor_name(monitor: HMONITOR) -> Option<String> {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    // SAFETY: `info` is a properly sized MONITORINFOEXW (cbSize set above).
    if !unsafe { GetMonitorInfoW(monitor, (&mut info as *mut MONITORINFOEXW).cast()) }.as_bool() {
        return None;
    }
    let len = info.szDevice.iter().position(|&c| c == 0).unwrap_or(info.szDevice.len());
    Some(String::from_utf16_lossy(&info.szDevice[..len]))
}

/// The remembered spot for the popup, if the user chose it and its monitor is connected.
/// Returns the origin and the popup's physical size on that monitor.
fn remembered_placement(app: &AppHandle) -> Option<((i32, i32), (i32, i32))> {
    let (placement, saved) = {
        let s = app.try_state::<SettingsState>()?;
        let g = s.settings.read().ok()?;
        (g.popup_placement, g.popup_pos.clone())
    };
    if placement != PopupPlacement::Remembered {
        return None;
    }
    let saved = saved?;
    let monitors = all_monitors();
    let scale = monitors.iter().find(|(n, ..)| *n == saved.monitor)?.2;
    let size = ((LOGICAL_SIZE.0 * scale).round() as i32, (LOGICAL_SIZE.1 * scale).round() as i32);
    let list: Vec<(String, Rect)> = monitors.into_iter().map(|(n, r, _)| (n, r)).collect();
    remembered_origin(&saved, &list, size).map(|o| (o, size))
}

/// Records the popup's current visible origin and monitor as the remembered spot and
/// switches to remembered placement. Does nothing in viewer mode. A settings file that
/// can't be saved only logs.
pub fn save_position(app: &AppHandle) -> Result<(), String> {
    if capture_position(app)? {
        persist_position(app);
    }
    Ok(())
}

/// Stores the popup's position in the in-memory settings (memory only; see
/// [`persist_position`]). `false` in viewer mode, where nothing is stored.
fn capture_position(app: &AppHandle) -> Result<bool, String> {
    if app.state::<ViewerState>().0.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
        return Ok(false);
    }
    let win = app.get_webview_window(LABEL).ok_or("popup window missing")?;
    // The visible client origin: `remembered_origin` feeds `place_window`, which
    // positions the visible area.
    let inner = win.inner_position().map_err(|e| e.to_string())?;
    let size = win.inner_size().map_err(|e| e.to_string())?;
    let centre = (inner.x + size.width as i32 / 2, inner.y + size.height as i32 / 2);
    // SAFETY: plain Win32 query.
    let monitor = unsafe { MonitorFromPoint(POINT { x: centre.0, y: centre.1 }, MONITOR_DEFAULTTONEAREST) };
    let name = monitor_name(monitor).ok_or("monitor info unavailable")?;
    let state = app.state::<SettingsState>();
    let mut g = state.settings.write().map_err(|e| e.to_string())?;
    Ok(store_captured(&app.state::<ViewerState>(), &mut g, SavedPos { x: inner.x, y: inner.y, monitor: name }))
}

/// Stores `spot` as the remembered popup spot unless viewer mode came on since the window
/// position was read (a drop followed quickly by Space would save the viewer's rect).
/// Called with the settings write lock held; the viewer lock is only taken briefly here
/// and never held while the settings lock is taken, so the order can't deadlock.
fn store_captured(viewer: &ViewerState, g: &mut crate::settings::Settings, spot: SavedPos) -> bool {
    if viewer.0.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
        return false;
    }
    g.popup_placement = PopupPlacement::Remembered;
    g.popup_pos = Some(spot);
    true
}

/// Writes the current settings; a failure (or `can_save = false`) only logs.
fn persist_position(app: &AppHandle) {
    let state = app.state::<SettingsState>();
    // Like every other writer: persist the current settings under the write lock, so
    // writers never interleave on the temp file or overwrite newer values.
    let current = {
        let Ok(g) = state.settings.write() else {
            return;
        };
        if let Err(e) = state.persist(&g) {
            log::warn!("saving the popup position failed: {e}");
        }
        g.clone()
    };
    let _ = app.emit("settings-changed", &current);
}

/// Sizes the popup for the anchor's monitor DPI and moves it next to the anchor, or to
/// its remembered spot when the user chose that and the monitor is still connected.
fn position(app: &AppHandle, win: &WebviewWindow) {
    if let Some((origin, size)) = remembered_placement(app) {
        match place_window(win, origin, PhysicalSize::new(size.0 as u32, size.1 as u32)) {
            Ok(()) => return,
            Err(e) => log::warn!("placing popup at its remembered spot failed: {e}"),
        }
    }
    let (anchor, caret_height) = caret_anchor().unwrap_or((cursor_anchor(), 0));
    let Some((work, scale)) = monitor_at(anchor) else {
        log::warn!("monitor info unavailable; popup not moved");
        return;
    };
    let size = ((LOGICAL_SIZE.0 * scale).round() as i32, (LOGICAL_SIZE.1 * scale).round() as i32);
    let (x, mut y) = place_popup(anchor, size, work, GAP);
    if y < anchor.1 {
        // Placed above: keep the caret line itself uncovered.
        y = (y - caret_height).max(work.top);
    }
    if let Err(e) = place_window(win, (x, y), PhysicalSize::new(size.0 as u32, size.1 as u32)) {
        log::warn!("placing popup failed: {e}");
    }
}

/// Puts the popup back at its remembered normal rect.
fn restore(win: &WebviewWindow, (pos, size): NormalRect) -> tauri::Result<()> {
    win.set_position(pos)?;
    win.set_size(size)
}

/// Viewer mode on: remembers the popup's normal rect and grows it to [`viewer_rect`] of
/// the work area of the monitor containing its centre. Off: restores the remembered rect.
/// `Err` when the window can't be resized (the UI then falls back to the in-popup preview).
pub fn set_viewer_mode(app: &AppHandle, on: bool) -> Result<(), String> {
    let win = app.get_webview_window(LABEL).ok_or("popup window missing")?;
    let state = app.state::<ViewerState>();
    if !on {
        if let Some(normal) = take_restore(&state) {
            restore(&win, normal).map_err(|e| {
                log::warn!("restoring the popup size failed: {e}");
                e.to_string()
            })?;
        }
        return Ok(());
    }
    let grow = || -> Result<(), String> {
        let pos = win.outer_position().map_err(|e| e.to_string())?;
        let outer = win.outer_size().map_err(|e| e.to_string())?;
        let size = win.inner_size().map_err(|e| e.to_string())?;
        // Entering twice keeps the first, normal rect.
        state.0.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert((pos, size));
        let centre = (pos.x + outer.width as i32 / 2, pos.y + outer.height as i32 / 2);
        let (work, _) = monitor_at(centre).ok_or("monitor info unavailable")?;
        let r = viewer_rect(work);
        let size = PhysicalSize::new((r.right - r.left) as u32, (r.bottom - r.top) as u32);
        place_window(&win, (r.left, r.top), size).map_err(|e| e.to_string())
    };
    grow().inspect_err(|e| {
        log::warn!("growing the popup for the viewer failed: {e}");
        if let Some(normal) = take_restore(&state)
            && let Err(e) = restore(&win, normal)
        {
            log::warn!("restoring the popup size failed: {e}");
        }
    })
}

fn ui_color(kind: UIColorType) -> Option<Color> {
    UISettings::new().and_then(|s| s.GetColorValue(kind)).ok()
}

/// Windows accent color as `#rrggbb`.
pub fn accent_hex() -> String {
    ui_color(UIColorType::Accent)
        .map(|c| format!("#{:02x}{:02x}{:02x}", c.R, c.G, c.B))
        .unwrap_or_else(|| DEFAULT_ACCENT.to_string())
}

fn system_is_dark() -> bool {
    ui_color(UIColorType::Background).is_some_and(|c| u16::from(c.R) + u16::from(c.G) + u16::from(c.B) < 384)
}

/// "Windows 11 (build N)", "Windows 10 (build N)", or "Windows" when the build is unknown.
pub(crate) fn windows_label(build: Option<u32>) -> String {
    match build {
        Some(b) if b >= WIN11_FIRST_BUILD => format!("Windows 11 (build {b})"),
        Some(b) => format!("Windows 10 (build {b})"),
        None => "Windows".to_string(),
    }
}

/// `CurrentBuildNumber` from the registry (`GetVersionEx` lies to unmanifested apps).
pub(crate) fn windows_build() -> Option<u32> {
    let mut buf = [0u16; 32];
    let mut bytes = size_of_val(&buf) as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion"),
            w!("CurrentBuildNumber"),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
    };
    if status != ERROR_SUCCESS {
        return None;
    }
    let len = (bytes as usize / 2).min(buf.len());
    String::from_utf16_lossy(&buf[..len]).trim_end_matches('\0').parse().ok()
}

/// Mica on Windows 11, tinted Acrylic on Windows 10, `"solid"` (the page paints its own
/// background) if neither applies.
pub fn apply_backdrop(win: &WebviewWindow) -> &'static str {
    let theme = win
        .app_handle()
        .try_state::<SettingsState>()
        .map(|s| s.settings.read().unwrap().theme)
        .unwrap_or_default();
    let dark = match theme {
        Theme::Light => false,
        Theme::Dark => true,
        Theme::System => system_is_dark(),
    };
    let result = if windows_build().is_some_and(|b| b >= WIN11_FIRST_BUILD) {
        let mica_dark = (theme != Theme::System).then_some(dark);
        apply_mica(win, mica_dark).map(|_| "mica")
    } else {
        let tint = if dark { (32, 32, 32, 200) } else { (243, 243, 243, 200) };
        apply_acrylic(win, Some(tint)).map(|_| "acrylic")
    };
    result.unwrap_or_else(|e| {
        log::warn!("backdrop unavailable: {e}");
        "solid"
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_is_not_a_paste_target() {
        assert!(!is_foreign_target(1, 10, "Progman", 20));
        assert!(!is_foreign_target(1, 10, "WorkerW", 20));
    }

    #[test]
    fn grab_off_when_equal_to_active_popup_hotkey() {
        assert_eq!(grab_to_register("Super+Shift+X", Some("super+shift+x")), None);
    }

    #[test]
    fn grab_comparison_ignores_modifier_order() {
        assert_eq!(grab_to_register("Shift+Super+X", Some("Super+Shift+X")), None);
    }

    #[test]
    fn grab_registers_when_different_and_off_when_empty() {
        assert_eq!(grab_to_register("Super+Shift+X", Some("Super+Alt+V")), Some("Super+Shift+X"));
        assert_eq!(grab_to_register("Super+Shift+X", None), Some("Super+Shift+X"));
        assert_eq!(grab_to_register("", Some("Super+Alt+V")), None);
    }

    #[test]
    fn rejects_shell_and_own_windows() {
        assert!(!is_foreign_target(0, 1, "Notepad", 2), "no window");
        assert!(!is_foreign_target(5, 1, "Shell_TrayWnd", 2), "taskbar");
        assert!(!is_foreign_target(5, 1, "Shell_SecondaryTrayWnd", 2), "secondary taskbar");
        assert!(!is_foreign_target(5, 1, "Notepad", 1), "own window");
        assert!(is_foreign_target(5, 1, "Notepad", 2), "another app's window");
    }

    const W: Rect = Rect { left: 0, top: 0, right: 1920, bottom: 1040 };

    #[test]
    fn place_popup_below_anchor() {
        assert_eq!(place_popup((100, 100), (640, 480), W, 8), (100, 108));
    }

    #[test]
    fn place_popup_flips_above_near_bottom() {
        assert_eq!(place_popup((100, 900), (640, 480), W, 8), (100, 412));
    }

    #[test]
    fn place_popup_clamps_right_edge() {
        assert_eq!(place_popup((1800, 100), (640, 480), W, 8).0, 1280);
    }

    #[test]
    fn place_popup_negative_monitor() {
        let left = Rect { left: -2560, top: -200, right: 0, bottom: 1240 };
        let (x, y) = place_popup((-50, 1200), (960, 720), left, 8);
        assert!(x >= -2560 && x + 960 <= 0 && y >= -200 && y + 720 <= 1240);
    }

    #[test]
    fn place_popup_taller_than_work_area_pins_top() {
        let small = Rect { left: 0, top: 0, right: 800, bottom: 400 };
        assert_eq!(place_popup((10, 10), (640, 480), small, 8).1, 0);
    }

    #[test]
    fn viewer_rect_is_80_percent_centred() {
        let work = Rect { left: 0, top: 0, right: 1920, bottom: 1040 };
        assert_eq!(viewer_rect(work), Rect { left: 192, top: 104, right: 1728, bottom: 936 });
    }

    #[test]
    fn viewer_rect_respects_offset_monitor() {
        let work = Rect { left: 1920, top: 0, right: 4480, bottom: 1400 };
        assert_eq!(viewer_rect(work), Rect { left: 2176, top: 140, right: 4224, bottom: 1260 });
    }

    fn saved(x: i32, y: i32, monitor: &str) -> SavedPos {
        SavedPos { x, y, monitor: monitor.into() }
    }

    fn display1() -> Vec<(String, Rect)> {
        vec![(r"\\.\DISPLAY1".to_string(), W)]
    }

    #[test]
    fn remembered_origin_inside_monitor_is_kept() {
        let s = saved(100, 100, r"\\.\DISPLAY1");
        assert_eq!(remembered_origin(&s, &display1(), (600, 500)), Some((100, 100)));
    }

    #[test]
    fn remembered_origin_is_clamped_into_work_area() {
        let s = saved(1800, 900, r"\\.\DISPLAY1");
        assert_eq!(remembered_origin(&s, &display1(), (600, 500)), Some((1320, 540)));
    }

    #[test]
    fn remembered_origin_missing_monitor_falls_back() {
        let s = saved(100, 100, r"\\.\DISPLAY2");
        assert_eq!(remembered_origin(&s, &display1(), (600, 500)), None);
    }

    #[test]
    fn enumerates_monitors_with_device_names() {
        let monitors = all_monitors();
        assert!(!monitors.is_empty());
        assert!(monitors.iter().all(|(n, r, s)| n.starts_with(r"\\.\") && r.right > r.left && *s > 0.0));
    }

    use DragAction as A;
    use DragEvent as E;
    use DragState as S;

    #[test]
    fn drag_first_move_with_button_down_starts_settling() {
        assert_eq!(drag_event(S::Armed, E::Moved, true), (S::Dragging, A::StartSettle));
        assert_eq!(drag_event(S::Dragging, E::Moved, true), (S::Dragging, A::StartSettle));
        assert_eq!(drag_event(S::Dragging, E::Moved, false), (S::Dragging, A::StartSettle));
    }

    #[test]
    fn drag_first_move_without_button_disarms() {
        assert_eq!(drag_event(S::Armed, E::Moved, false), (S::Idle, A::None));
    }

    #[test]
    fn drag_moves_without_a_press_are_ignored() {
        for button in [false, true] {
            assert_eq!(drag_event(S::Idle, E::Moved, button), (S::Idle, A::None));
            assert_eq!(drag_event(S::Idle, E::Settle, button), (S::Idle, A::None));
        }
    }

    #[test]
    fn drag_settle_waits_for_the_button_then_saves() {
        assert_eq!(drag_event(S::Dragging, E::Settle, true), (S::Dragging, A::StartSettle));
        assert_eq!(drag_event(S::Dragging, E::Settle, false), (S::Idle, A::Save));
        // A click that never moved the window saves nothing.
        assert_eq!(drag_event(S::Armed, E::Settle, false), (S::Armed, A::None));
    }

    #[test]
    fn drag_blur_while_dragging_saves_even_if_held() {
        for button in [false, true] {
            assert_eq!(drag_event(S::Dragging, E::Blur, button), (S::Idle, A::Save));
        }
    }

    #[test]
    fn drag_blur_while_armed_or_idle_discards() {
        for button in [false, true] {
            assert_eq!(drag_event(S::Armed, E::Blur, button), (S::Idle, A::None));
            assert_eq!(drag_event(S::Idle, E::Blur, button), (S::Idle, A::None));
        }
    }

    #[test]
    fn drag_hide_while_held_discards() {
        assert_eq!(drag_event(S::Dragging, E::Hide, true), (S::Idle, A::None));
    }

    #[test]
    fn drag_hide_after_release_saves() {
        assert_eq!(drag_event(S::Dragging, E::Hide, false), (S::Idle, A::Save));
    }

    #[test]
    fn drag_hide_while_armed_discards() {
        for button in [false, true] {
            assert_eq!(drag_event(S::Armed, E::Hide, button), (S::Idle, A::None));
            assert_eq!(drag_event(S::Idle, E::Hide, button), (S::Idle, A::None));
        }
    }

    #[test]
    fn drag_begin_while_dragging_saves_then_arms() {
        for button in [false, true] {
            assert_eq!(drag_event(S::Dragging, E::Begin, button), (S::Armed, A::Save));
            assert_eq!(drag_event(S::Idle, E::Begin, button), (S::Armed, A::None));
            assert_eq!(drag_event(S::Armed, E::Begin, button), (S::Armed, A::None));
        }
    }

    #[test]
    fn primary_button_follows_swap_setting() {
        assert_eq!(primary_button(false), VK_LBUTTON);
        assert_eq!(primary_button(true), VK_RBUTTON);
    }

    #[test]
    fn captured_spot_is_not_stored_once_viewer_mode_is_on() {
        let spot = SavedPos { x: 5, y: 6, monitor: "M".into() };
        let normal = (PhysicalPosition::new(100, 200), PhysicalSize::new(640u32, 480u32));

        // The viewer opened after the window position was read: nothing is stored.
        let viewer = ViewerState(Mutex::new(Some(normal)));
        let mut s = crate::settings::Settings::default();
        assert!(!store_captured(&viewer, &mut s, spot.clone()));
        assert_eq!(s.popup_pos, None);
        assert_eq!(s.popup_placement, PopupPlacement::Cursor);

        let normal_mode = ViewerState(Mutex::new(None));
        assert!(store_captured(&normal_mode, &mut s, spot.clone()));
        assert_eq!(s.popup_pos, Some(spot));
        assert_eq!(s.popup_placement, PopupPlacement::Remembered);
    }

    #[test]
    fn hide_resets_viewer_mode() {
        let normal = (PhysicalPosition::new(100, 200), PhysicalSize::new(640u32, 480u32));
        let state = ViewerState(Mutex::new(Some(normal)));
        assert_eq!(take_restore(&state), Some(normal));
        assert_eq!(take_restore(&state), None);
    }

    #[test]
    fn popup_blur_hides_only_when_foreground_moved() {
        assert!(!lost_foreground(42, Some(42)), "popup still foreground");
        assert!(lost_foreground(7, Some(42)), "another window is foreground");
        assert!(lost_foreground(0, Some(42)), "no foreground window");
        assert!(lost_foreground(42, None), "own handle unknown");
    }

    #[test]
    fn popup_accent_is_rrggbb() {
        let hex = accent_hex();
        assert_eq!(hex.len(), 7, "{hex}");
        assert!(hex.starts_with('#') && hex[1..].chars().all(|c| c.is_ascii_hexdigit()), "{hex}");
    }

    #[test]
    fn popup_memory_target_is_low_only_while_hidden() {
        assert_eq!(memory_target(false), COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW);
        assert_eq!(memory_target(true), COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL);
    }

    #[test]
    fn popup_reads_windows_build() {
        assert!(windows_build().is_some_and(|b| b > 10000));
    }
}
