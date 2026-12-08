//! Collect mode: while on, text copies are appended into one item instead of making many.
//! Never logs content.

use std::sync::Mutex;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::model::ItemKind;

/// The most text one collected item holds, the same cap as any text item.
const MAX_COLLECTED_BYTES: usize = crate::store::MAX_TEXT_BYTES;
/// What is put between two pieces.
const SEPARATOR_LEN: usize = 2;

#[derive(Serialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CollectStatus {
    pub on: bool,
    /// The item being collected into; `None` until the first piece is copied.
    pub item_id: Option<i64>,
    pub pieces: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CollectAction {
    /// Stored like any copy (collecting is off, or the copy is an image or a secret).
    Normal,
    /// Stored as a new item that becomes the collected one.
    Start,
    /// Appended to this item.
    Append(i64),
}

/// What to do with a copy: `current_len` is the collected item's size in bytes and
/// `piece_len` the new text's.
pub fn decide(
    on: bool,
    kind: ItemKind,
    secret: bool,
    current: Option<i64>,
    current_len: usize,
    piece_len: usize,
) -> CollectAction {
    if !on || secret || kind == ItemKind::Image {
        return CollectAction::Normal;
    }
    match current {
        Some(id) if current_len + SEPARATOR_LEN + piece_len <= MAX_COLLECTED_BYTES => CollectAction::Append(id),
        _ => CollectAction::Start,
    }
}

#[derive(Default)]
pub struct CollectState {
    pub on: bool,
    pub item_id: Option<i64>,
    pub pieces: u32,
    /// Size in bytes of the collected item's text.
    pub len: usize,
}

impl CollectState {
    pub fn status(&self) -> CollectStatus {
        CollectStatus { on: self.on, item_id: self.item_id, pieces: self.pieces }
    }

    /// The collected item is `id`, holding `len` bytes from `pieces` pieces.
    pub fn track(&mut self, id: i64, len: usize, pieces: u32) {
        self.item_id = Some(id);
        self.len = len;
        self.pieces = pieces;
    }
}

/// Managed state; off at startup.
#[derive(Default)]
pub struct Collect(pub Mutex<CollectState>);

impl Collect {
    pub fn status(&self) -> CollectStatus {
        self.0.lock().unwrap().status()
    }

    /// Turns collecting on or off; either way the next copy starts a new item.
    pub fn set(&self, on: bool) -> CollectStatus {
        let mut g = self.0.lock().unwrap();
        *g = CollectState { on, ..CollectState::default() };
        g.status()
    }
}

/// Turns collecting on or off, then tells the tray and every window.
pub fn set_and_notify(app: &AppHandle, on: bool) -> CollectStatus {
    let status = app.state::<Collect>().set(on);
    log::info!("collect: on={on}");
    notify(app, status);
    status
}

/// Pushes a status change to the tray and the frontend.
pub fn notify(app: &AppHandle, status: CollectStatus) {
    crate::tray::refresh_tooltip(app);
    let _ = app.emit("collect-changed", status);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decide_table() {
        use CollectAction::*;
        let text = ItemKind::Text;
        assert_eq!(decide(false, text, false, Some(1), 5, 5), Normal);
        assert_eq!(decide(true, ItemKind::Image, false, Some(1), 5, 5), Normal);
        assert_eq!(decide(true, text, true, Some(1), 5, 5), Normal);
        assert_eq!(decide(true, text, false, None, 0, 5), Start);
        assert_eq!(decide(true, ItemKind::Link, false, Some(1), 5, 5), Append(1));
        assert_eq!(decide(true, text, false, Some(1), 5, 5), Append(1));
        // Exactly at the cap still fits; one byte more starts a new item.
        assert_eq!(decide(true, text, false, Some(1), 1_048_576 - 7, 5), Append(1));
        assert_eq!(decide(true, text, false, Some(1), 1_048_576 - 6, 5), Start);
    }

    #[test]
    fn set_resets_and_status_serialises_camel_case() {
        let c = Collect::default();
        assert_eq!(c.status(), CollectStatus::default());
        c.0.lock().unwrap().track(4, 10, 3);
        assert_eq!(c.set(true), CollectStatus { on: true, item_id: None, pieces: 0 });
        c.0.lock().unwrap().track(4, 10, 3);
        assert_eq!(c.set(false), CollectStatus::default());
        let v = serde_json::to_value(CollectStatus { on: true, item_id: Some(2), pieces: 3 }).unwrap();
        assert_eq!(v, serde_json::json!({ "on": true, "itemId": 2, "pieces": 3 }));
    }
}
