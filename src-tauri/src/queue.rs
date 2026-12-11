//! Paste queue (P1): several items pasted one per Ctrl+V, in any app, through delayed
//! clipboard rendering.
//!
//! The pure state machine ([`step`]) decides. A message-only window on its own thread,
//! alive only while a queue runs, owns the clipboard: it announces the current item's
//! formats without data, learns from WM_RENDERFORMAT that an app pastes, and after a short
//! settle window arms the next item. Never logs content: ids and counts only.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter};
use windows::Win32::Foundation::{ERROR_CLASS_ALREADY_EXISTS, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::DataExchange::GetClipboardOwner;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, HWND_MESSAGE, KillTimer, MSG,
    PostMessageW, PostQuitMessage, RegisterClassW, SetTimer, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP,
    WM_DESTROYCLIPBOARD, WM_RENDERALLFORMATS, WM_RENDERFORMAT, WM_TIMER, WNDCLASSW,
};
use windows::core::w;

use crate::clipboard;
use crate::model::Payload;
use crate::snippet::Fill;
use crate::store::Store;

/// Fewest and most items a queue takes.
pub const MIN_ITEMS: usize = 2;
pub const MAX_ITEMS: usize = 50;
/// One paste may ask for several formats (CF_UNICODETEXT then CF_TEXT, PNG then CF_DIB):
/// renders within this window after the first belong to the same paste.
const SETTLE_MS: u32 = 300;
/// The queue stops after this long without a paste.
const IDLE_STOP_MS: u32 = 10 * 60 * 1000;
/// How often a re-arm that found the clipboard busy (an app still reading it) is retried,
/// one settle window apart, before the queue ends.
const MAX_ARM_RETRIES: u8 = 3;
const SETTLE_TIMER: usize = 1;
const IDLE_TIMER: usize = 2;
const RETRY_TIMER: usize = 3;
/// Posted to the queue window to stop it; wParam 1 = Hikae is quitting.
const WM_QUEUE_STOP: u32 = WM_APP + 1;
/// How long quitting, or starting a new queue, waits for a running one to end.
const END_WAIT: Duration = Duration::from_secs(2);
/// Cancel reason when another app (or another Hikae write) took the clipboard.
const LOST: &str = "clipboard taken";

#[derive(Serialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct QueueStatus {
    pub active: bool,
    /// 1-based: the item the next Ctrl+V pastes.
    pub next: u32,
    pub total: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QueueEvent {
    /// An app asked for a format of the armed item.
    Rendered,
    SettleElapsed,
    /// WM_DESTROYCLIPBOARD: the clipboard was emptied by someone.
    ClipboardLost,
    IdleTimeout,
    Stop,
    /// Arming the current item found the clipboard held open by another app.
    ArmBusy,
    /// The current item is gone (deleted, or an expired secret) before its turn.
    ItemMissing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QueueAction {
    None,
    StartSettle,
    /// Arm the item at this 0-based index.
    ArmNext(usize),
    /// Try arming this item again after a settle window.
    RetryArm(usize),
    Finish,
    Cancel,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct QueueState {
    pub total: usize,
    /// 0-based index of the armed item (the one the next paste gets).
    pub current: usize,
    /// A paste was seen and the settle window is open.
    pub settling: bool,
    /// Set by the window thread while it re-arms: its own `EmptyClipboard` sends
    /// WM_DESTROYCLIPBOARD, and a render then is for the outgoing item.
    pub arming: bool,
    /// Busy retries used for the current item.
    pub retries: u8,
}

impl QueueState {
    pub fn new(total: usize) -> Self {
        QueueState { total, ..QueueState::default() }
    }

    pub fn status(&self) -> QueueStatus {
        QueueStatus { active: true, next: (self.current + 1) as u32, total: self.total as u32 }
    }
}

pub fn step(state: &mut QueueState, ev: QueueEvent) -> QueueAction {
    match ev {
        QueueEvent::Rendered if state.arming || state.settling => QueueAction::None,
        QueueEvent::Rendered => {
            state.settling = true;
            QueueAction::StartSettle
        }
        QueueEvent::SettleElapsed if !state.settling => QueueAction::None,
        QueueEvent::SettleElapsed => {
            state.settling = false;
            advance(state)
        }
        // Skipped: the next item is armed, still counted against the original picks.
        QueueEvent::ItemMissing => advance(state),
        QueueEvent::ClipboardLost if state.arming => QueueAction::None,
        QueueEvent::ClipboardLost | QueueEvent::IdleTimeout | QueueEvent::Stop => QueueAction::Cancel,
        // Still arming while it waits: a render then is for the outgoing item.
        QueueEvent::ArmBusy if state.retries < MAX_ARM_RETRIES => {
            state.retries += 1;
            state.arming = true;
            QueueAction::RetryArm(state.current)
        }
        QueueEvent::ArmBusy => QueueAction::Cancel,
    }
}

/// The event a render of `fmt` gives while `armed` (the armed item's delayed formats) is on
/// the clipboard: [`QueueEvent::Rendered`] only when it means an app is pasting the item (a
/// file item: CF_HDROP only); `None` for a side format that some reader merely inspects.
fn render_event(fmt: u32, armed: &[(u32, Vec<u8>)]) -> Option<QueueEvent> {
    clipboard::counts_as_paste(fmt, armed).then_some(QueueEvent::Rendered)
}

/// Moves on to the next item, or finishes after the last.
fn advance(state: &mut QueueState) -> QueueAction {
    if state.current + 1 < state.total {
        state.current += 1;
        state.retries = 0;
        QueueAction::ArmNext(state.current)
    } else {
        QueueAction::Finish
    }
}

/// `Err` unless a queue of `n` items is allowed.
pub fn check_size(n: usize) -> Result<(), String> {
    if (MIN_ITEMS..=MAX_ITEMS).contains(&n) {
        Ok(())
    } else {
        Err(format!("Paste one by one takes {MIN_ITEMS} to {MAX_ITEMS} items"))
    }
}

/// What the queue thread calls out to, on the queue thread. `on_status` and `on_pasted`
/// must return quickly (they run while an app may be waiting on a render). `load` reads the
/// store and is followed by the PNG decode and DIB build for an image, so it can take a
/// while; it runs only while arming, outside any render, when the cost is a later arm.
pub struct QueueHooks {
    /// The item's content; `Ok(None)` if it is gone (skipped), `Err` if the store failed
    /// (ends the queue).
    pub load: Box<dyn Fn(i64) -> Result<Option<Payload>, String> + Send>,
    /// Every status change, the end (inactive) included.
    pub on_status: Box<dyn Fn(QueueStatus) + Send>,
    /// An item was pasted (an app asked for its first format).
    pub on_pasted: Box<dyn Fn(i64) + Send>,
}

impl QueueHooks {
    /// The app's hooks: items come from the store, a snippet's placeholders filled from
    /// `fill` (captured when the queue started), each paste is recorded for frecency (off
    /// the queue thread), and status changes reach the tray and every window as
    /// `queue-changed`.
    pub fn for_app(app: &AppHandle, store: Arc<Store>, fill: Fill) -> Self {
        let status_app = app.clone();
        QueueHooks {
            load: crate::paste::snippet_loader(store.clone(), fill),
            on_status: Box::new(move |status| {
                let app = status_app.clone();
                // Posted, never waited on: the tray is updated on the main thread.
                let posted = status_app.run_on_main_thread(move || {
                    crate::tray::refresh_tooltip(&app);
                    let _ = app.emit("queue-changed", status);
                });
                if let Err(e) = posted {
                    log::warn!("queue: status update failed: {e}");
                }
            }),
            on_pasted: Box::new(move |id| {
                let store = store.clone();
                std::thread::spawn(move || {
                    if let Err(e) = store.record_paste(id, crate::now_ms()) {
                        log::warn!("queue: recording use of id={id} failed: {e}");
                    }
                });
            }),
        }
    }
}

static CURRENT: Mutex<Current> = Mutex::new(Current::IDLE);
/// Numbers the queue runs, from 1.
static NEXT_RUN: AtomicU64 = AtomicU64::new(1);
static RUNNING: Mutex<Option<Running>> = Mutex::new(None);

struct Running {
    run: u64,
    hwnd: isize,
    /// Receives once the queue thread has ended.
    done: mpsc::Receiver<()>,
}

/// Which run is the queue now, its window and status. A run that ended late (its stop
/// timed out while a new queue started) must not clear a newer run's entry.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Current {
    run: u64,
    /// The queue window, or 0 once the run has ended.
    owner: isize,
    status: QueueStatus,
}

impl Current {
    const IDLE: Current = Current { run: 0, owner: 0, status: QueueStatus { active: false, next: 0, total: 0 } };

    /// Run `run`, with window `owner`, is the queue from now on.
    fn claim(&mut self, run: u64, owner: isize) {
        *self = Current { run, owner, status: QueueStatus::default() };
    }

    /// Records `status` if `run` is still the queue.
    fn set_status(&mut self, run: u64, status: QueueStatus) -> bool {
        let current = self.run == run && self.owner != 0;
        if current {
            self.status = status;
        }
        current
    }

    /// Ends `run`: false, and nothing changes, if a newer run has taken over.
    fn release(&mut self, run: u64) -> bool {
        let current = self.run == run && self.owner != 0;
        if current {
            self.owner = 0;
            self.status = QueueStatus::default();
        }
        current
    }
}


fn current() -> std::sync::MutexGuard<'static, Current> {
    CURRENT.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn status() -> QueueStatus {
    current().status
}

/// True while the queue window owns the clipboard: the watcher ignores those changes.
pub fn owns_clipboard() -> bool {
    let owner = current().owner;
    // SAFETY: plain Win32 query.
    owner != 0 && unsafe { GetClipboardOwner() }.is_ok_and(|h| h.0 as isize == owner)
}

/// Asks the running queue, if any, to stop; does not wait. The clipboard keeps the armed
/// item, fully rendered.
pub fn stop() {
    let running = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(r) = running.as_ref() {
        post_stop(r.hwnd, false);
    }
}

/// Stops the running queue, if any, and waits (bounded) until it has rendered the armed
/// item and ended, so quitting never leaves the clipboard empty.
pub fn end_for_quit() {
    end_running(true);
}

fn end_running(quit: bool) {
    let running = RUNNING.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(r) = running {
        post_stop(r.hwnd, quit);
        if let Err(RecvTimeoutError::Timeout) = r.done.recv_timeout(END_WAIT) {
            log::warn!("queue: did not end in time");
        }
    }
}

fn post_stop(hwnd: isize, quit: bool) {
    // SAFETY: posting to a window that may already be gone fails harmlessly.
    let _ = unsafe {
        PostMessageW(Some(HWND(hwnd as *mut _)), WM_QUEUE_STOP, WPARAM(usize::from(quit)), LPARAM(0))
    };
}

/// Starts a queue of `ids` (2 to 50): the first item is armed before this returns, so the
/// caller's Ctrl+V pastes it. A running queue is stopped first.
pub fn start(ids: Vec<i64>, hooks: QueueHooks) -> Result<QueueStatus, String> {
    check_size(ids.len())?;
    end_running(false);
    let mut running = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
    let (ready_tx, ready_rx) = mpsc::channel();
    let (done_tx, done_rx) = mpsc::channel();
    let run_id = NEXT_RUN.fetch_add(1, Ordering::SeqCst);
    std::thread::Builder::new()
        .name("paste-queue".into())
        .spawn(move || run(run_id, ids, hooks, ready_tx, done_tx))
        .map_err(|e| format!("starting the paste queue failed: {e}"))?;
    let hwnd = ready_rx.recv().map_err(|_| "the paste queue could not start".to_string())??;
    *running = Some(Running { run: run_id, hwnd, done: done_rx });
    Ok(status())
}

/// The queue thread: creates the owner window, arms the first item, runs the message loop
/// until the queue ends, then tears everything down.
fn run(run_id: u64, ids: Vec<i64>, hooks: QueueHooks, ready: Sender<Result<isize, String>>, done: Sender<()>) {
    let hwnd = match create_owner_window() {
        Ok(h) => h,
        Err(e) => {
            log::warn!("queue: creating the owner window failed: {e}");
            let _ = ready.send(Err("the paste queue could not start".to_string()));
            return;
        }
    };
    let key = hwnd.0 as isize;
    let total = ids.len();
    let ctx = Rc::new(Ctx {
        run: run_id,
        hwnd,
        ids,
        hooks,
        state: Cell::new(QueueState::new(total)),
        formats: RefCell::new(Vec::new()),
        rendered: RefCell::new(Vec::new()),
        ended: Cell::new(false),
        armed: Cell::new(false),
    });
    CTX.with(|c| *c.borrow_mut() = Some(ctx.clone()));
    current().claim(run_id, key);
    let started = ctx.arm_first();
    match &started {
        Ok(()) => {
            let _ = ready.send(Ok(key));
            // SAFETY: standard message loop on the thread that owns `hwnd`.
            unsafe {
                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                    DispatchMessageW(&msg);
                }
            }
        }
        Err(e) => {
            let why = e.reason();
            log::warn!("queue: cancelled ({why})");
            let _ = ready.send(Err(format!("the paste queue could not start ({why})")));
        }
    }
    // Still the owner with unrendered formats (a failed render): DestroyWindow sends
    // WM_RENDERALLFORMATS first, which the window procedure answers.
    // SAFETY: the window belongs to this thread.
    unsafe {
        let _ = DestroyWindow(hwnd);
    }
    CTX.with(|c| *c.borrow_mut() = None);
    // Only this run's entries: if its stop timed out, a newer queue may run already.
    let released = current().release(run_id);
    {
        let mut running = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
        if running.as_ref().is_some_and(|r| r.run == run_id) {
            *running = None;
        }
    }
    if started.is_ok() && released {
        (ctx.hooks.on_status)(QueueStatus::default());
    }
    let _ = done.send(());
}

thread_local! {
    /// The running queue, on its own thread (the window procedure reaches it from here).
    static CTX: RefCell<Option<Rc<Ctx>>> = const { RefCell::new(None) };
}

fn current_ctx() -> Option<Rc<Ctx>> {
    CTX.with(|c| c.borrow().clone())
}

/// Why arming an item did not happen.
enum ArmError {
    /// The clipboard is held open by another app (it may still be reading): retried.
    Busy,
    /// The item is gone (deleted, or an expired secret): skipped.
    Missing,
    /// Ends the queue for this reason.
    Failed(&'static str),
}

impl ArmError {
    fn reason(&self) -> &'static str {
        match self {
            ArmError::Busy => "clipboard busy",
            ArmError::Missing => "items missing",
            ArmError::Failed(why) => why,
        }
    }
}

/// The first arm: skips missing items and retries a busy clipboard (waiting one settle
/// window between tries) through the same state machine as a later re-arm.
fn arm_first_with(
    len: usize,
    mut arm: impl FnMut(usize) -> Result<(), ArmError>,
    mut wait: impl FnMut(),
    mut step_ev: impl FnMut(QueueEvent) -> QueueAction,
) -> Result<(), ArmError> {
    let mut i = 0;
    loop {
        match arm(i) {
            Err(ArmError::Missing) => {
                log::info!("queue: item {} of {} is gone, skipped", i + 1, len);
                match step_ev(QueueEvent::ItemMissing) {
                    QueueAction::ArmNext(next) => i = next,
                    _ => return Err(ArmError::Missing),
                }
            }
            Err(ArmError::Busy) => match step_ev(QueueEvent::ArmBusy) {
                QueueAction::RetryArm(_) => wait(),
                _ => return Err(ArmError::Busy),
            },
            other => return other,
        }
    }
}

/// One running queue. Win32 calls made from here can re-enter the window procedure (our
/// own `EmptyClipboard` sends WM_DESTROYCLIPBOARD; waits answer sent messages), so state
/// sits in cells and no borrow is held across a call that may re-enter mutably.
struct Ctx {
    run: u64,
    hwnd: HWND,
    ids: Vec<i64>,
    hooks: QueueHooks,
    state: Cell<QueueState>,
    /// The armed item's formats and bytes, prepared when it was armed.
    formats: RefCell<Vec<(u32, Vec<u8>)>>,
    /// Which of them have been handed to the clipboard.
    rendered: RefCell<Vec<u32>>,
    ended: Cell<bool>,
    /// An item has been armed: from then on the queue owns the clipboard, and a re-arm goes
    /// ahead only while it still does (the first armed item may not be item 1, if it was gone).
    armed: Cell<bool>,
}

impl Ctx {
    fn update<R>(&self, f: impl FnOnce(&mut QueueState) -> R) -> R {
        let mut s = self.state.get();
        let r = f(&mut s);
        self.state.set(s);
        r
    }

    fn handle(&self, ev: QueueEvent, reason: &'static str) {
        if self.ended.get() {
            return;
        }
        match self.update(|s| step(s, ev)) {
            QueueAction::None => {}
            QueueAction::StartSettle => {
                self.set_timer(SETTLE_TIMER, SETTLE_MS);
                (self.hooks.on_pasted)(self.ids[self.state.get().current]);
            }
            QueueAction::ArmNext(i) => self.try_arm(i),
            QueueAction::RetryArm(_) => self.set_timer(RETRY_TIMER, SETTLE_MS),
            QueueAction::Finish => self.end(None),
            QueueAction::Cancel => self.end(Some(reason)),
        }
    }

    /// Re-arms item `i`: a busy clipboard (an app still reading it) is retried through
    /// [`QueueEvent::ArmBusy`], a missing item is skipped through [`QueueEvent::ItemMissing`]
    /// (the next one is armed, or the queue finishes); anything else ends the queue.
    fn try_arm(&self, i: usize) {
        match self.arm(i) {
            Ok(()) => {}
            Err(ArmError::Busy) => self.handle(QueueEvent::ArmBusy, "clipboard busy"),
            Err(ArmError::Missing) => {
                log::info!("queue: item {} of {} is gone, skipped", i + 1, self.ids.len());
                self.handle(QueueEvent::ItemMissing, "");
            }
            Err(ArmError::Failed(why)) => self.end(Some(why)),
        }
    }

    /// Arms the first item that still exists, from item 1, before the queue reports ready.
    /// Fails if none is left, or as arming fails.
    fn arm_first(&self) -> Result<(), ArmError> {
        arm_first_with(
            self.ids.len(),
            |i| self.arm(i),
            || std::thread::sleep(Duration::from_millis(SETTLE_MS.into())),
            |ev| self.update(|s| step(s, ev)),
        )
    }

    /// RETRY_TIMER: arms the current item again.
    fn retry_arm(&self) {
        if !self.ended.get() {
            self.try_arm(self.state.get().current);
        }
    }

    /// Prepares item `i`'s bytes and takes the clipboard for it (delayed formats plus the
    /// markers). A re-arm goes ahead only while the queue still owns the clipboard. On
    /// `Busy` the state stays `arming` (the outgoing item is still on the clipboard).
    fn arm(&self, i: usize) -> Result<(), ArmError> {
        let payload = match (self.hooks.load)(self.ids[i]) {
            Ok(Some(payload)) => payload,
            Ok(None) => return Err(ArmError::Missing),
            Err(e) => {
                log::warn!("queue: reading item {} failed: {e}", i + 1);
                return Err(ArmError::Failed("store error"));
            }
        };
        let formats = clipboard::payload_formats(&payload).map_err(|_| ArmError::Failed("item unreadable"))?;
        // Flags go on with their data; only the content is rendered on request.
        let (immediate, delayed) = clipboard::split_immediate(formats);
        let fmts: Vec<u32> = delayed.iter().map(|(f, _)| *f).collect();
        let immediate: Vec<(u32, &[u8])> = immediate.iter().map(|(f, d)| (*f, d.as_slice())).collect();
        let mut prepared = Some(delayed);
        self.update(|s| s.arming = true);
        let written = clipboard::write_delayed(self.hwnd, &fmts, &immediate, self.armed.get(), || {
            *self.formats.borrow_mut() = prepared.take().unwrap_or_default();
            self.rendered.borrow_mut().clear();
        });
        match written {
            Ok(Some(_)) => self.armed.set(true),
            Ok(None) => return Err(ArmError::Failed(LOST)),
            Err(clipboard::ClipError::Busy) => {
                log::info!("queue: clipboard busy arming item {}", i + 1);
                return Err(ArmError::Busy);
            }
            Err(e) => {
                log::warn!("queue: arming item {} failed: {e}", i + 1);
                return Err(ArmError::Failed("arm failed"));
            }
        }
        self.update(|s| s.arming = false);
        // Restarted on every arm: ten minutes without a paste ends the queue.
        self.set_timer(IDLE_TIMER, IDLE_STOP_MS);
        let status = self.state.get().status();
        if current().set_status(self.run, status) {
            log::info!("queue: armed {}/{}", status.next, status.total);
            (self.hooks.on_status)(status);
        }
        Ok(())
    }

    /// WM_RENDERFORMAT: an app has the clipboard open and waits for `fmt`. Only a render
    /// that means a paste (see [`render_event`]) moves the queue on.
    fn render_one(&self, fmt: u32) {
        let (ok, event) = {
            let formats = self.formats.borrow();
            let event = render_event(fmt, &formats);
            let ok = match formats.iter().find(|(f, _)| *f == fmt) {
                Some((_, data)) => match clipboard::render_delayed(fmt, data) {
                    Ok(()) => true,
                    Err(e) => {
                        log::warn!("queue: render failed: {e}");
                        false
                    }
                },
                None => false,
            };
            (ok, event)
        };
        if ok {
            self.rendered.borrow_mut().push(fmt);
            if let Some(ev) = event {
                self.handle(ev, "");
            }
        }
    }

    /// Hands every not yet rendered format of the armed item to the clipboard, if the queue
    /// still owns it (WM_RENDERALLFORMATS, and whenever the queue ends while owning it).
    fn render_all(&self) {
        let formats = self.formats.borrow();
        let pending: Vec<(u32, &[u8])> = {
            let rendered = self.rendered.borrow();
            formats
                .iter()
                .filter(|(f, _)| !rendered.contains(f))
                .map(|(f, d)| (*f, d.as_slice()))
                .collect()
        };
        if pending.is_empty() {
            return;
        }
        match clipboard::render_all_delayed(self.hwnd, &pending) {
            Ok(true) => self.rendered.borrow_mut().extend(pending.iter().map(|(f, _)| *f)),
            Ok(false) => {}
            Err(e) => log::warn!("queue: rendering the armed item failed: {e}"),
        }
    }

    /// Ends the queue once: `None` = finished, else cancelled for `reason`. Unless another
    /// app took the clipboard, the armed item is fully rendered first, so the clipboard
    /// behaves normally afterwards.
    fn end(&self, reason: Option<&'static str>) {
        if self.ended.replace(true) {
            return;
        }
        self.kill_timer(SETTLE_TIMER);
        self.kill_timer(IDLE_TIMER);
        self.kill_timer(RETRY_TIMER);
        if reason != Some(LOST) {
            self.render_all();
        }
        match reason {
            None => log::info!("queue: finished"),
            Some(r) => log::info!("queue: cancelled ({r})"),
        }
        // SAFETY: ends this thread's message loop.
        unsafe { PostQuitMessage(0) };
    }

    fn set_timer(&self, id: usize, ms: u32) {
        // SAFETY: the window belongs to this thread; the same id replaces a running timer.
        unsafe { SetTimer(Some(self.hwnd), id, ms, None) };
    }

    fn kill_timer(&self, id: usize) {
        // SAFETY: killing a timer that is not running fails harmlessly.
        let _ = unsafe { KillTimer(Some(self.hwnd), id) };
    }
}

fn create_owner_window() -> windows::core::Result<HWND> {
    // SAFETY: the class name and window procedure are 'static; the window is message-only.
    unsafe {
        let instance = GetModuleHandleW(None)?.into();
        let class = w!("HikaePasteQueue");
        let wc = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: instance, lpszClassName: class, ..Default::default() };
        if RegisterClassW(&wc) == 0 {
            let e = windows::core::Error::from_thread();
            if e.code() != ERROR_CLASS_ALREADY_EXISTS.to_hresult() {
                return Err(e);
            }
        }
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            class,
            w!(""),
            WINDOW_STYLE::default(),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(instance),
            None,
        )
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let ours = matches!(msg, WM_RENDERFORMAT | WM_RENDERALLFORMATS | WM_DESTROYCLIPBOARD | WM_TIMER | WM_QUEUE_STOP);
    let Some(ctx) = current_ctx().filter(|c| ours && c.hwnd == hwnd) else {
        // SAFETY: default handling for every other message.
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    };
    match msg {
        WM_RENDERFORMAT => ctx.render_one(wparam.0 as u32),
        WM_RENDERALLFORMATS => ctx.render_all(),
        WM_DESTROYCLIPBOARD => ctx.handle(QueueEvent::ClipboardLost, LOST),
        WM_TIMER if wparam.0 == SETTLE_TIMER => {
            ctx.kill_timer(SETTLE_TIMER);
            ctx.handle(QueueEvent::SettleElapsed, "");
        }
        WM_TIMER if wparam.0 == IDLE_TIMER => ctx.handle(QueueEvent::IdleTimeout, "idle"),
        WM_TIMER if wparam.0 == RETRY_TIMER => {
            ctx.kill_timer(RETRY_TIMER);
            ctx.retry_arm();
        }
        WM_QUEUE_STOP => ctx.handle(QueueEvent::Stop, if wparam.0 == 1 { "quit" } else { "stopped" }),
        // SAFETY: default handling (other timers).
        _ => return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
    LRESULT(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(total: usize, current: usize) -> QueueState {
        QueueState { total, current, ..QueueState::default() }
    }

    /// What the window procedure does for a WM_RENDERFORMAT of `fmt`, minus the clipboard.
    fn render(s: &mut QueueState, fmt: u32, armed: &[(u32, Vec<u8>)]) -> QueueAction {
        render_event(fmt, armed).map_or(QueueAction::None, |ev| step(s, ev))
    }

    /// Explorer's shell views read side formats on every clipboard change; only a CF_HDROP
    /// render (a real paste) moves a queue past a file item.
    #[test]
    fn a_side_format_render_does_not_advance_past_a_file_item() {
        let files = Payload::Files(vec![std::path::PathBuf::from(r"C:\a b.txt")]);
        let all = clipboard::payload_formats(&files).unwrap();
        let (immediate, delayed) = clipboard::split_immediate(all.clone());
        let (hdrop, effect) = (delayed[0].0, immediate[0].0);
        let fresh = QueueState::new(2);
        for armed in [&delayed, &all] {
            let mut s = fresh;
            for fmt in [effect, 1 /* CF_TEXT */, 13 /* CF_UNICODETEXT */, 0xC0FF] {
                assert_eq!(render(&mut s, fmt, armed), QueueAction::None, "format {fmt}");
                assert_eq!(s, fresh, "format {fmt} left the state alone");
            }
            assert_eq!(render(&mut s, hdrop, armed), QueueAction::StartSettle);
            assert_eq!(step(&mut s, QueueEvent::SettleElapsed), QueueAction::ArmNext(1));
        }

        // A text item: its format still counts, as before.
        let text = clipboard::payload_formats(&Payload::Text("x".into())).unwrap();
        let mut s = QueueState::new(2);
        assert_eq!(render(&mut s, 13, &text), QueueAction::StartSettle);
    }

    #[test]
    fn step_table() {
        use QueueAction as A;
        use QueueEvent as E;

        // The first format of a paste starts the settle window.
        let mut s = state(3, 0);
        assert_eq!(step(&mut s, E::Rendered), A::StartSettle);
        assert!(s.settling);
        // More formats of the same paste: nothing more.
        assert_eq!(step(&mut s, E::Rendered), A::None);
        assert_eq!(step(&mut s, E::Rendered), A::None);
        // Settle elapsed: the next item is armed.
        assert_eq!(step(&mut s, E::SettleElapsed), A::ArmNext(1));
        assert_eq!(s, state(3, 1));
        assert_eq!(step(&mut s, E::Rendered), A::StartSettle);
        assert_eq!(step(&mut s, E::SettleElapsed), A::ArmNext(2));
        // After the last item: finished.
        assert_eq!(step(&mut s, E::Rendered), A::StartSettle);
        assert_eq!(step(&mut s, E::SettleElapsed), A::Finish);

        // A settle timer with no paste pending does nothing.
        assert_eq!(step(&mut state(3, 0), E::SettleElapsed), A::None);

        // Another app took the clipboard, the idle timer ran out, or Stop: cancelled.
        assert_eq!(step(&mut state(3, 1), E::ClipboardLost), A::Cancel);
        let mut settling = QueueState { settling: true, ..state(3, 1) };
        assert_eq!(step(&mut settling, E::ClipboardLost), A::Cancel);
        assert_eq!(step(&mut state(3, 1), E::IdleTimeout), A::Cancel);
        assert_eq!(step(&mut state(3, 1), E::Stop), A::Cancel);

        // Hikae's own EmptyClipboard while re-arming is not a loss, and a render then is
        // for the outgoing item.
        let mut arming = QueueState { arming: true, ..state(3, 1) };
        assert_eq!(step(&mut arming, E::ClipboardLost), A::None);
        assert_eq!(step(&mut arming, E::Rendered), A::None);
        assert_eq!(arming, QueueState { arming: true, ..state(3, 1) });
        // Stop still works while arming.
        assert_eq!(step(&mut arming, E::Stop), A::Cancel);
    }

    #[test]
    fn busy_rearm_is_retried_three_times_then_cancels() {
        use QueueAction as A;
        use QueueEvent as E;

        let mut s = state(3, 0);
        step(&mut s, E::Rendered);
        assert_eq!(step(&mut s, E::SettleElapsed), A::ArmNext(1));
        for n in 1..=3 {
            assert_eq!(step(&mut s, E::ArmBusy), A::RetryArm(1), "retry {n}");
            assert!(s.arming, "a render while waiting is for the outgoing item");
            assert_eq!(step(&mut s, E::Rendered), A::None);
        }
        assert_eq!(s.retries, 3);
        assert_eq!(step(&mut s, E::ArmBusy), A::Cancel);

        // A retry that succeeds: the next item starts with a fresh allowance.
        let mut s = state(3, 0);
        step(&mut s, E::Rendered);
        step(&mut s, E::SettleElapsed);
        assert_eq!(step(&mut s, E::ArmBusy), A::RetryArm(1));
        s.arming = false; // armed on the retry
        step(&mut s, E::Rendered);
        assert_eq!(step(&mut s, E::SettleElapsed), A::ArmNext(2));
        assert_eq!(s.retries, 0);
    }

    /// Runs `arm_first_with` over a fake arm that answers from `script` (then `Ok`), counting waits.
    fn run_first_arm(script: Vec<ArmError>) -> (Result<(), ArmError>, usize) {
        let mut script = script.into_iter();
        let mut s = state(3, 0);
        let mut waits = 0;
        let r = arm_first_with(
            3,
            |_| script.next().map_or(Ok(()), Err),
            || waits += 1,
            |ev| step(&mut s, ev),
        );
        (r, waits)
    }

    #[test]
    fn first_arm_retries_busy_then_starts() {
        let (r, waits) = run_first_arm(vec![ArmError::Busy, ArmError::Busy]);
        assert!(r.is_ok());
        assert_eq!(waits, 2);
    }

    #[test]
    fn first_arm_gives_up_after_three_busy() {
        let (r, waits) = run_first_arm(vec![ArmError::Busy, ArmError::Busy, ArmError::Busy, ArmError::Busy]);
        assert!(matches!(r, Err(ArmError::Busy)));
        assert_eq!(waits, 3);
    }

    #[test]
    fn a_missing_item_is_skipped_and_the_count_keeps_the_original_picks() {
        use QueueAction as A;
        use QueueEvent as E;

        // Item 2 of 4 was deleted (or its secret expired) before its turn: item 3 is armed.
        let mut s = state(4, 0);
        step(&mut s, E::Rendered);
        assert_eq!(step(&mut s, E::SettleElapsed), A::ArmNext(1));
        assert_eq!(step(&mut s, E::ItemMissing), A::ArmNext(2));
        assert_eq!(s.status(), QueueStatus { active: true, next: 3, total: 4 });
        // Several in a row are skipped one after another.
        assert_eq!(step(&mut s, E::ItemMissing), A::ArmNext(3));
        // The last one missing: the queue ends normally.
        assert_eq!(step(&mut s, E::ItemMissing), A::Finish);

        // A skip starts the next item with a fresh busy allowance.
        let mut s = QueueState { retries: 2, arming: true, ..state(3, 1) };
        assert_eq!(step(&mut s, E::ItemMissing), A::ArmNext(2));
        assert_eq!(s.retries, 0);

        // The first item missing at the start: the second is armed instead.
        let mut s = state(2, 0);
        assert_eq!(step(&mut s, E::ItemMissing), A::ArmNext(1));
    }

    #[test]
    fn status_is_one_based_and_camel_case() {
        assert_eq!(state(5, 1).status(), QueueStatus { active: true, next: 2, total: 5 });
        let v = serde_json::to_value(QueueStatus { active: true, next: 2, total: 5 }).unwrap();
        assert_eq!(v, serde_json::json!({ "active": true, "next": 2, "total": 5 }));
    }

    #[test]
    fn a_late_teardown_never_clears_a_newer_run() {
        let active = QueueStatus { active: true, next: 1, total: 2 };
        let mut c = Current::IDLE;
        c.claim(1, 0x10);
        assert!(c.set_status(1, active));
        // Run 1's stop timed out; run 2 starts.
        c.claim(2, 0x20);
        assert!(c.set_status(2, active));
        // Run 1 finally tears down: run 2 keeps its window and status.
        assert!(!c.release(1));
        assert!(!c.set_status(1, QueueStatus::default()));
        assert_eq!((c.run, c.owner, c.status), (2, 0x20, active));
        // Run 2 ends: cleared, once.
        assert!(c.release(2));
        assert_eq!((c.owner, c.status), (0, QueueStatus::default()));
        assert!(!c.release(2));
        assert!(!c.set_status(2, active));
    }

    fn silent_hooks() -> QueueHooks {
        QueueHooks { load: Box::new(|_| Ok(None)), on_status: Box::new(|_| {}), on_pasted: Box::new(|_| {}) }
    }

    /// Rejected before anything touches the clipboard.
    #[test]
    fn start_rejects_wrong_sizes() {
        assert!(start(vec![1], silent_hooks()).is_err());
        assert!(start(Vec::new(), silent_hooks()).is_err());
        assert!(start((1..=51).collect(), silent_hooks()).is_err());
    }
}
