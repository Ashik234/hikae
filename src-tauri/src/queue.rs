//! Paste queue (P1): several items pasted one per Ctrl+V, in any app, through delayed
//! clipboard rendering.
//!
//! The pure state machine ([`step`]) decides. A message-only window on its own thread,
//! alive only while a queue runs, owns the clipboard: it announces the current item's
//! formats without data, learns from WM_RENDERFORMAT that an app pastes, and after a short
//! settle window arms the next item. Never logs content: ids and counts only.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicIsize, Ordering};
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
use crate::store::Store;

/// Fewest and most items a queue takes.
pub const MIN_ITEMS: usize = 2;
pub const MAX_ITEMS: usize = 50;
/// One paste may ask for several formats (CF_UNICODETEXT then CF_TEXT, PNG then CF_DIB):
/// renders within this window after the first belong to the same paste.
const SETTLE_MS: u32 = 300;
/// The queue stops after this long without a paste.
const IDLE_STOP_MS: u32 = 10 * 60 * 1000;
const SETTLE_TIMER: usize = 1;
const IDLE_TIMER: usize = 2;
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
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QueueAction {
    None,
    StartSettle,
    /// Arm the item at this 0-based index.
    ArmNext(usize),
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
            if state.current + 1 < state.total {
                state.current += 1;
                QueueAction::ArmNext(state.current)
            } else {
                QueueAction::Finish
            }
        }
        QueueEvent::ClipboardLost if state.arming => QueueAction::None,
        QueueEvent::ClipboardLost | QueueEvent::IdleTimeout | QueueEvent::Stop => QueueAction::Cancel,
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

/// What the queue thread calls out to. Called on the queue thread: none may block.
pub struct QueueHooks {
    /// The item's content; `None` if it is gone.
    pub load: Box<dyn Fn(i64) -> Option<Payload> + Send>,
    /// Every status change, the end (inactive) included.
    pub on_status: Box<dyn Fn(QueueStatus) + Send>,
    /// An item was pasted (an app asked for its first format).
    pub on_pasted: Box<dyn Fn(i64) + Send>,
}

impl QueueHooks {
    /// The app's hooks: items come from the store, each paste is recorded for frecency (off
    /// the queue thread), and status changes reach the tray and every window as
    /// `queue-changed`.
    pub fn for_app(app: &AppHandle, store: Arc<Store>) -> Self {
        let load_store = store.clone();
        let status_app = app.clone();
        QueueHooks {
            load: Box::new(move |id| load_store.payload(id).ok().flatten()),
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

/// The queue window while one runs, else 0.
static OWNER: AtomicIsize = AtomicIsize::new(0);
static STATUS: Mutex<QueueStatus> = Mutex::new(QueueStatus { active: false, next: 0, total: 0 });
static RUNNING: Mutex<Option<Running>> = Mutex::new(None);

struct Running {
    hwnd: isize,
    /// Receives once the queue thread has ended.
    done: mpsc::Receiver<()>,
}

pub fn status() -> QueueStatus {
    *STATUS.lock().unwrap_or_else(|e| e.into_inner())
}

fn set_status(status: QueueStatus) {
    *STATUS.lock().unwrap_or_else(|e| e.into_inner()) = status;
}

/// True while the queue window owns the clipboard: the watcher ignores those changes.
pub fn owns_clipboard() -> bool {
    let owner = OWNER.load(Ordering::SeqCst);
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
    std::thread::Builder::new()
        .name("paste-queue".into())
        .spawn(move || run(ids, hooks, ready_tx, done_tx))
        .map_err(|e| format!("starting the paste queue failed: {e}"))?;
    let hwnd = ready_rx.recv().map_err(|_| "the paste queue could not start".to_string())??;
    *running = Some(Running { hwnd, done: done_rx });
    Ok(status())
}

/// The queue thread: creates the owner window, arms the first item, runs the message loop
/// until the queue ends, then tears everything down.
fn run(ids: Vec<i64>, hooks: QueueHooks, ready: Sender<Result<isize, String>>, done: Sender<()>) {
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
        hwnd,
        ids,
        hooks,
        state: Cell::new(QueueState::new(total)),
        formats: RefCell::new(Vec::new()),
        rendered: RefCell::new(Vec::new()),
        ended: Cell::new(false),
    });
    CTX.with(|c| *c.borrow_mut() = Some(ctx.clone()));
    OWNER.store(key, Ordering::SeqCst);
    let started = ctx.arm(0);
    match started {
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
        Err(why) => {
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
    OWNER.store(0, Ordering::SeqCst);
    {
        let mut running = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
        if running.as_ref().is_some_and(|r| r.hwnd == key) {
            *running = None;
        }
    }
    if started.is_ok() {
        set_status(QueueStatus::default());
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

/// One running queue. Win32 calls made from here can re-enter the window procedure (our
/// own `EmptyClipboard` sends WM_DESTROYCLIPBOARD; waits answer sent messages), so state
/// sits in cells and no borrow is held across a call that may re-enter mutably.
struct Ctx {
    hwnd: HWND,
    ids: Vec<i64>,
    hooks: QueueHooks,
    state: Cell<QueueState>,
    /// The armed item's formats and bytes, prepared when it was armed.
    formats: RefCell<Vec<(u32, Vec<u8>)>>,
    /// Which of them have been handed to the clipboard.
    rendered: RefCell<Vec<u32>>,
    ended: Cell<bool>,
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
            QueueAction::ArmNext(i) => {
                if let Err(why) = self.arm(i) {
                    self.end(Some(why));
                }
            }
            QueueAction::Finish => self.end(None),
            QueueAction::Cancel => self.end(Some(reason)),
        }
    }

    /// Prepares item `i`'s bytes and takes the clipboard for it (delayed formats plus the
    /// markers). A re-arm goes ahead only while the queue still owns the clipboard.
    fn arm(&self, i: usize) -> Result<(), &'static str> {
        let payload = (self.hooks.load)(self.ids[i]).ok_or("item missing")?;
        let formats = clipboard::payload_formats(&payload).map_err(|_| "item unreadable")?;
        let fmts: Vec<u32> = formats.iter().map(|(f, _)| *f).collect();
        let mut prepared = Some(formats);
        self.update(|s| s.arming = true);
        let written = clipboard::write_delayed(self.hwnd, &fmts, i > 0, || {
            *self.formats.borrow_mut() = prepared.take().unwrap_or_default();
            self.rendered.borrow_mut().clear();
        });
        self.update(|s| s.arming = false);
        match written {
            Ok(Some(_)) => {}
            Ok(None) => return Err(LOST),
            Err(e) => {
                log::warn!("queue: arming item {} failed: {e}", i + 1);
                return Err("clipboard busy");
            }
        }
        // Restarted on every arm: ten minutes without a paste ends the queue.
        self.set_timer(IDLE_TIMER, IDLE_STOP_MS);
        let status = self.state.get().status();
        set_status(status);
        log::info!("queue: armed {}/{}", status.next, status.total);
        (self.hooks.on_status)(status);
        Ok(())
    }

    /// WM_RENDERFORMAT: an app has the clipboard open and waits for `fmt`.
    fn render_one(&self, fmt: u32) {
        let ok = {
            let formats = self.formats.borrow();
            match formats.iter().find(|(f, _)| *f == fmt) {
                Some((_, data)) => match clipboard::render_delayed(fmt, data) {
                    Ok(()) => true,
                    Err(e) => {
                        log::warn!("queue: render failed: {e}");
                        false
                    }
                },
                None => false,
            }
        };
        if ok {
            self.rendered.borrow_mut().push(fmt);
            self.handle(QueueEvent::Rendered, "");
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
        QueueState { total, current, settling: false, arming: false }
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
    fn status_is_one_based_and_camel_case() {
        assert_eq!(state(5, 1).status(), QueueStatus { active: true, next: 2, total: 5 });
        let v = serde_json::to_value(QueueStatus { active: true, next: 2, total: 5 }).unwrap();
        assert_eq!(v, serde_json::json!({ "active": true, "next": 2, "total": 5 }));
    }

    fn silent_hooks() -> QueueHooks {
        QueueHooks { load: Box::new(|_| None), on_status: Box::new(|_| {}), on_pasted: Box::new(|_| {}) }
    }

    /// Rejected before anything touches the clipboard.
    #[test]
    fn start_rejects_wrong_sizes() {
        assert!(start(vec![1], silent_hooks()).is_err());
        assert!(start(Vec::new(), silent_hooks()).is_err());
        assert!(start((1..=51).collect(), silent_hooks()).is_err());
    }
}
