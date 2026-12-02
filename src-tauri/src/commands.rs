//! Tauri command surface and the `img` protocol (thumbnails, full images, favicons).

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tauri::{AppHandle, State};

use crate::clipboard;
use crate::ingest::PauseState;
use crate::model::{Board, Filter, ItemDetail, ItemSummary, Payload};
use crate::ocr;
use crate::paste::{self, PasteOutcome};
use crate::popup::{self, UiStatus};
use crate::settings::{self, Settings, SettingsState};
use crate::store::{SearchQuery, Store};

const SEARCH_LIMIT: u32 = 200;
const FREQUENT_LIMIT: u32 = 8;

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Maps `/thumb/{id}`, `/full/{id}`, `/favicon/{id}` to a PNG body; anything else is a 404.
pub fn img_response(store: &Store, path: &str) -> (u16, Vec<u8>) {
    let not_found = (404, Vec::new());
    let mut parts = path.trim_start_matches('/').split('/');
    let (Some(kind), Some(id), None) = (parts.next(), parts.next(), parts.next()) else {
        return not_found;
    };
    let Ok(id) = id.parse::<i64>() else {
        return not_found;
    };
    let png = match kind {
        "thumb" => store.thumb_png(id).ok().flatten(),
        "favicon" => store.favicon_png(id).ok().flatten(),
        "full" => match store.payload(id) {
            Ok(Some(Payload::Image { png, .. })) => Some(png),
            _ => None,
        },
        _ => None,
    };
    match png {
        Some(bytes) => (200, bytes),
        None => not_found,
    }
}

#[tauri::command]
pub fn search_items(
    store: State<'_, Arc<Store>>,
    query: String,
    filter: Filter,
    board_id: Option<i64>,
) -> Result<Vec<ItemSummary>, String> {
    let q = SearchQuery { text: query, filter, board_id, limit: SEARCH_LIMIT };
    store.search(&q, now_ms()).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn frequent_items(store: State<'_, Arc<Store>>) -> Result<Vec<ItemSummary>, String> {
    store.frequent(FREQUENT_LIMIT, now_ms()).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn item_detail(store: State<'_, Arc<Store>>, id: i64) -> Result<Option<ItemDetail>, String> {
    store.item_detail(id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn list_boards(store: State<'_, Arc<Store>>) -> Result<Vec<Board>, String> {
    store.list_boards().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn create_board(store: State<'_, Arc<Store>>, name: String) -> Result<Board, String> {
    store.create_board(&name).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn rename_board(store: State<'_, Arc<Store>>, id: i64, name: String) -> Result<(), String> {
    store.rename_board(id, &name).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn delete_board(store: State<'_, Arc<Store>>, id: i64) -> Result<(), String> {
    store.delete_board(id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn reorder_boards(store: State<'_, Arc<Store>>, ids: Vec<i64>) -> Result<(), String> {
    store.reorder_boards(&ids).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn add_to_board(store: State<'_, Arc<Store>>, item_id: i64, board_id: i64) -> Result<(), String> {
    store.add_to_board(item_id, board_id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn remove_from_board(store: State<'_, Arc<Store>>, item_id: i64, board_id: i64) -> Result<(), String> {
    store.remove_from_board(item_id, board_id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn delete_item(store: State<'_, Arc<Store>>, id: i64) -> Result<(), String> {
    store.delete_item(id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn copy_ocr_text(store: State<'_, Arc<Store>>, id: i64) -> Result<(), String> {
    let detail = store.item_detail(id).map_err(|e| e.to_string())?;
    match detail.and_then(|d| d.ocr_text).filter(|t| !t.is_empty()) {
        Some(text) => clipboard::write_text(&text).map(|_| ()).map_err(|e| e.to_string()),
        None => Err("no OCR text".to_string()),
    }
}

#[tauri::command]
pub fn get_settings(state: State<'_, SettingsState>) -> Result<Settings, String> {
    Ok(state.0.read().map_err(|e| e.to_string())?.clone())
}

/// Persists and stores the new settings; side effects (hotkey, autostart, ...) come later.
#[tauri::command]
pub fn update_settings(state: State<'_, SettingsState>, settings: Settings) -> Result<Settings, String> {
    let mut g = state.0.write().map_err(|e| e.to_string())?;
    settings::save(&state.1, &settings).map_err(|e| e.to_string())?;
    *g = settings;
    Ok(g.clone())
}

#[tauri::command]
pub fn clear_history(store: State<'_, Arc<Store>>) -> Result<usize, String> {
    store.clear_history().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_pause(pause: State<'_, PauseState>, minutes: Option<u32>) -> Result<(), String> {
    match minutes {
        None => pause.pause_for(None, now_ms()),
        Some(0) => pause.resume(),
        Some(n) => pause.pause_for(Some(i64::from(n) * 60_000), now_ms()),
    }
    Ok(())
}

/// Async and on a blocking thread: the modifier wait and paste delay must not freeze the
/// UI (sync commands run on the main thread).
#[tauri::command]
pub async fn paste_item(
    app: AppHandle,
    store: State<'_, Arc<Store>>,
    id: i64,
    plain: bool,
) -> Result<PasteOutcome, String> {
    let store = store.inner().clone();
    tauri::async_runtime::spawn_blocking(move || paste::paste_item(&app, &store, id, plain, now_ms()))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn hide_popup(app: AppHandle) {
    popup::hide(&app);
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct UiInfo {
    /// `#rrggbb`
    pub accent: String,
    /// `mica` | `acrylic` | `solid`
    pub backdrop: String,
    pub hotkey: Option<String>,
    pub hotkey_fell_back: bool,
    pub ocr_available: bool,
}

#[tauri::command]
pub fn ui_info(status: State<'_, UiStatus>) -> Result<UiInfo, String> {
    let hotkey = status.hotkey.lock().map_err(|e| e.to_string())?.clone();
    Ok(UiInfo {
        accent: popup::accent_hex(),
        backdrop: status.backdrop.to_string(),
        hotkey: hotkey.active,
        hotkey_fell_back: hotkey.fell_back,
        ocr_available: ocr::ocr_available(),
    })
}

#[cfg(test)]
mod tests {
    use super::{UiInfo, img_response};
    use crate::model::{ItemKind, Payload};
    use crate::store::{NewItem, Store};

    fn png() -> Vec<u8> {
        let img = image::RgbaImage::from_pixel(4, 4, image::Rgba([255, 0, 0, 255]));
        let mut out = std::io::Cursor::new(Vec::new());
        img.write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    fn store_with_image() -> (tempfile::TempDir, Store, i64) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("hikae.db"), &[7; 32]).unwrap();
        let id = store
            .insert_or_bump(
                NewItem {
                    kind: ItemKind::Image,
                    payload: Payload::Image { png: png(), width: 4, height: 4 },
                    color: None,
                    source_app: None,
                },
                1,
            )
            .unwrap()
            .id;
        (dir, store, id)
    }

    #[test]
    fn thumb_found_returns_png() {
        let (_d, store, id) = store_with_image();
        let (status, body) = img_response(&store, &format!("/thumb/{id}"));
        assert_eq!(status, 200);
        assert_eq!(&body[..4], b"\x89PNG");
        let (status, body) = img_response(&store, &format!("/full/{id}"));
        assert_eq!(status, 200);
        assert_eq!(body, png());
    }

    #[test]
    fn unknown_id_404() {
        let (_d, store, _) = store_with_image();
        assert_eq!(img_response(&store, "/thumb/9999").0, 404);
        assert_eq!(img_response(&store, "/favicon/9999").0, 404);
    }

    #[test]
    fn bad_path_404() {
        let (_d, store, _) = store_with_image();
        for p in ["/thumb/abc", "/../x", "/thumb", "/thumb/1/2", "/other/1", ""] {
            assert_eq!(img_response(&store, p).0, 404, "{p}");
        }
    }

    #[test]
    fn ui_info_matches_ts_shape() {
        let info = UiInfo {
            accent: "#0078d4".into(),
            backdrop: "acrylic".into(),
            hotkey: Some("Super+Alt+V".into()),
            hotkey_fell_back: false,
            ocr_available: true,
        };
        assert_eq!(
            serde_json::to_value(info).unwrap(),
            serde_json::json!({
                "accent": "#0078d4",
                "backdrop": "acrylic",
                "hotkey": "Super+Alt+V",
                "hotkeyFellBack": false,
                "ocrAvailable": true
            })
        );
    }
}
