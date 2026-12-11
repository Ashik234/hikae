//! Quick paste: global shortcuts (modifiers + 1-9) that paste the Nth item of a board
//! into the foreground window. Never logs content.

use std::sync::{Arc, Mutex};

use tauri::{AppHandle, Manager};

use crate::model::Board;
use crate::paste;
use crate::settings::{QuickPasteKeys, SettingsState};
use crate::store::Store;

/// The nine accelerators for a modifier choice, slot 1 first.
pub fn accelerators(keys: QuickPasteKeys) -> [String; 9] {
    let prefix = match keys {
        QuickPasteKeys::CtrlAlt => "Control+Alt",
        QuickPasteKeys::CtrlShift => "Control+Shift",
        QuickPasteKeys::AltShift => "Alt+Shift",
    };
    std::array::from_fn(|i| format!("{prefix}+{}", i + 1))
}

/// The chosen board if it still exists, else Pinned: the system board with the lowest id
/// (V1 created it; Snippets came later), wherever it sits in the order.
pub fn board_for(setting: Option<i64>, boards: &[Board]) -> Option<i64> {
    setting
        .filter(|id| boards.iter().any(|b| b.id == *id))
        .or_else(|| boards.iter().filter(|b| b.is_system).min_by_key(|b| b.id).map(|b| b.id))
}

/// Quick pastes run one at a time: two fast presses must not interleave the clipboard
/// write and Ctrl+V.
static PASTE_LOCK: Mutex<()> = Mutex::new(());

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Pastes the `n`th (1-based) item of the chosen board into the foreground window. Runs
/// the work on a worker thread: the shortcut callback must not block.
pub fn paste_slot(app: &AppHandle, n: usize) {
    let setting = match app.state::<SettingsState>().settings.read() {
        Ok(s) => s.quick_paste_board,
        Err(_) => return,
    };
    let app = app.clone();
    std::thread::spawn(move || {
        let _guard = PASTE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let store = app.state::<Arc<Store>>();
        let ids = store
            .list_boards()
            .map(|boards| board_for(setting, &boards))
            .and_then(|board| match board {
                Some(b) => store.board_item_ids(b),
                None => Ok(Vec::new()),
            });
        let ids = match ids {
            Ok(ids) => ids,
            Err(e) => {
                log::warn!("quick paste: reading the board failed ({})", crate::dedupe::error_kind(&e));
                return;
            }
        };
        let Some(&id) = n.checked_sub(1).and_then(|i| ids.get(i)) else {
            log::info!("quick paste: slot {n} empty");
            return;
        };
        // The error text may hold a store message: only the slot is logged.
        if paste::paste_item_to_foreground(&app, &store, id, now_ms()).is_err() {
            log::warn!("quick paste: slot {n} failed");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board(id: i64, is_system: bool) -> Board {
        Board { id, name: format!("b{id}"), position: id, is_system, is_snippets: false, item_count: 0 }
    }

    #[test]
    fn accelerators_for_each_keys_choice() {
        for (keys, prefix) in [
            (QuickPasteKeys::CtrlAlt, "Control+Alt"),
            (QuickPasteKeys::CtrlShift, "Control+Shift"),
            (QuickPasteKeys::AltShift, "Alt+Shift"),
        ] {
            let a = accelerators(keys);
            for (i, acc) in a.iter().enumerate() {
                assert_eq!(*acc, format!("{prefix}+{}", i + 1));
                assert!(crate::settings::validate_hotkey(acc).is_ok(), "{acc}");
            }
        }
    }

    #[test]
    fn board_for_falls_back_to_pinned() {
        let boards = [board(1, true), board(2, false)];
        assert_eq!(board_for(Some(2), &boards), Some(2));
        assert_eq!(board_for(Some(99), &boards), Some(1));
        assert_eq!(board_for(None, &boards), Some(1));
        assert_eq!(board_for(None, &[]), None);
    }

    #[test]
    fn board_for_falls_back_to_pinned_by_lowest_id() {
        let b = |id, is_system, is_snippets, position| Board {
            id,
            name: format!("b{id}"),
            position,
            is_system,
            is_snippets,
            item_count: 0,
        };
        let boards = [b(7, true, true, 0), b(1, true, false, 3), b(4, false, false, 1)];
        assert_eq!(board_for(None, &boards), Some(1));
        assert_eq!(board_for(Some(99), &boards), Some(1));
        assert_eq!(board_for(Some(4), &boards), Some(4));
    }
}
