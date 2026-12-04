# Image Viewer (A1) + Pause/Settings Fixes → v0.1.1 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Space on a screenshot opens a large viewer with zoom/pan, ←/→ flipping with a thumbnail strip, search hits boxed on the image and an info line; the timed pause expires on its own; unsavable settings tell the user; release as v0.1.1.

**Architecture:**
- The popup window resizes itself into viewer mode through a new `viewer_mode` command; the frontend swaps the list for an `ImageViewer`.
- OCR keeps each word's bounding box in a new `ocr.words_json` column (migration v3). A capped background pass backfills old screenshots.
- The fixes are small Rust changes plus a Settings notice.

**Tech Stack:** Tauri 2, Rust (rusqlite/SQLCipher, windows OCR), React + TypeScript + Zustand, Vitest.

**Spec:** `docs/superpowers/specs/2026-12-04-image-viewer-design.md`. Its parent spec is `docs/superpowers/specs/2026-12-01-hikae-design.md`.

## Global Constraints

- Windows 10 (19045) and 11, x64. No clipboard polling, and no timer more often than once a minute while idle.
- Clipboard content is never logged, including OCR words and box coordinates.
- Builds and tests run from **PowerShell**. Clipboard-touching tests are `#[ignore]` and run with `-- --ignored --test-threads=1`. Save the owner's clipboard text first; if it can't be saved, skip those tests.
- Any app launch uses an absolute temp `HIKAE_PROFILE_DIR`. Never touch `%APPDATA%\Hikae`, `%LOCALAPPDATA%\Hikae` or HKCU Run. Never open the welcome window.
- Release perf or smoke builds use the env `CARGO_PROFILE_RELEASE_LTO=false`, `CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16`. The shipped profile is thin LTO.
- CSP is unchanged. Images load only from `http://img.localhost/{thumb|full|favicon}/{id}`.
- Budgets:
  - popup ≤ 100 ms after hotkey;
  - viewer paint ≤ 150 ms for images up to 4K (8K: window resizes immediately, image shows when loaded);
  - search ≤ 50 ms at 10k items.
- Viewer window: 80% × 80% of the work area of the monitor containing the popup's centre, centred. Leaving restores the remembered position and size.
- Zoom: opens at "fit" (never above 100%). Range is fit to 800%, step ×1.25. Wheel zooms around the cursor, with no Ctrl needed. `+`/`−` zoom around the centre, `0` returns to fit, `1` is 100%, and double-click toggles fit/100% at the click point. Drag pans. With reduce-motion, zoom changes apply instantly.
- Viewer keys:
  - ←/→ previous/next image in the current list, skipping non-images; Home/End first/last image.
  - Enter pastes the image; Shift+Enter pastes its OCR text plain.
  - `T` toggles the OCR text panel, which is hidden by default.
  - Esc or Space closes the viewer back to the list, with the viewed image selected.
- Search-hit matching:
  - Terms are the query split on whitespace, with tokens starting with `#` dropped.
  - A word is a hit when its text contains any term, ignoring case (substring, not fuzzy).
  - An empty query means no boxes.
- OCR backfill: only the 500 most recent images with `status = 'ok'` and `words_json IS NULL`. It runs only while the popup is hidden, one image at a time with a 2 s gap. A run that finds no words stores `[]`.
- Commits: Conventional Commits with a `Co-Authored-By: Claude <model> <noreply@anthropic.com>` trailer naming the model that wrote the code. Never push. Stage files explicitly.

## Review Focus

1. **8K screenshot opened in the viewer.** The window resizes at once and a "loading" state shows. No freeze, and keys still work. Task 4 test: `viewer_shows_loading_until_image_loads`.
2. **Viewer open, then the popup hides on blur or paste.** The next summon opens the list at normal size and position. Task 1 test: `hide_resets_viewer_mode`.
3. **Screenshot with OCR unavailable, failed, or no words.** No boxes and no errors; the panel says "No text found". Task 5 test: `no_words_means_no_boxes_and_no_error`.
4. **A query of only `#board`, or with regex-special characters like `a+(b`.** No crash and no boxes. Task 5 test: `special_and_board_only_queries_are_safe`.
5. **Flip edge cases:** one image only, non-images between images, and the viewed item deleted while open (the viewer closes back to the list). Task 4 tests: `flip_skips_non_images_and_stops_at_ends`, `viewer_closes_when_item_disappears`.

---

### Task 1: Viewer window mode (Rust) — spike first

**Files:**
- Modify: `src-tauri/src/popup.rs` (add viewer-mode state and the rect math; `hide()` resets it).
- Modify: `src-tauri/src/commands.rs` (new command) and `src-tauri/src/lib.rs` (register it).
- Modify: `src/api.ts`.
- Test: unit tests in `popup.rs`.

**Interfaces:**
- Produces:
  - `#[tauri::command] pub fn viewer_mode(app: AppHandle, on: bool) -> Result<(), String>`. It returns `Err` when the window can't be resized; the frontend then falls back.
  - `pub(crate) fn viewer_rect(work: Rect) -> Rect`: 80% × 80% of `work`, centred, with the integer maths rounded down.
  - `pub struct ViewerState(Mutex<Option<(PhysicalPosition<i32>, PhysicalSize<u32>)>>)`: the remembered normal rect, with `Some` while in viewer mode.
  - TS: `export const viewerMode = (on: boolean) => invoke<void>('viewer_mode', { on });`.

- [ ] **Step 1: Write the failing tests in `popup.rs`.**
  - `viewer_rect_is_80_percent_centred`: `work = Rect{left:0, top:0, right:1920, bottom:1040}` gives `Rect{left:192, top:104, right:1728, bottom:936}`.
  - `viewer_rect_respects_offset_monitor`: `work = Rect{left:1920, top:0, right:4480, bottom:1400}` gives `Rect{left:2176, top:140, right:4224, bottom:1260}`.
  - `hide_resets_viewer_mode`: extract a pure `fn take_restore(state: &ViewerState) -> Option<(PhysicalPosition<i32>, PhysicalSize<u32>)>`. It returns the rect once, then `None`.
- [ ] **Step 2: Run them and see them fail.**
  `cargo test --manifest-path src-tauri/Cargo.toml --lib popup::` should fail because `viewer_rect` is not defined.
- [ ] **Step 3: Implement.**
  - `viewer_mode(true)`: remember the current outer position and size, find the monitor containing the window centre (`MonitorFromWindow`), then `set_position` and `set_size` to `viewer_rect(rcWork)`.
  - `viewer_mode(false)`: restore the remembered rect.
  - `hide()`: restore the remembered rect before hiding, if one is set. Log at warn on failure; never log content.
- [ ] **Step 4: Run the tests and see them pass.** Run the full `cargo test` and clippy.
- [ ] **Step 5: Spike check.**
  - Build: `npm run tauri build -- --no-bundle` with the R7 env.
  - Launch the release exe on a seeded temp profile (`cargo run --manifest-path src-tauri/Cargo.toml --example seed -- <empty dir>`).
  - Summon with a second launch. Call `viewer_mode(true/false)` from the devtools-free path: add a temporary `HIKAE_DEBUG_VIEWER=1` env hook that toggles viewer mode 2 s after the summon, then remove it before committing.
  - Screenshot both states into the scratchpad. Confirm the backdrop, blur-hide and restore all work.
  - Report the results. If resizing visibly fails, report BLOCKED with the screenshots.
- [ ] **Step 6: Commit.** `feat(popup): viewer mode grows the popup to 80% of its monitor`

### Task 2: OCR word boxes (Rust) — schema v3, worker, detail API

**Files:**
- Modify: `src-tauri/src/store/migrations.rs` (V3; `LATEST_VERSION = 3`).
- Modify: `src-tauri/src/store/` (`OcrRow` and `set_ocr`, plus the `item_detail` query; locate them with `grep -rn "struct OcrRow\|fn set_ocr\|fn item_detail" src-tauri/src/store`).
- Modify: `src-tauri/src/ocr.rs`, `src-tauri/src/model.rs` and `src/types.ts`.
- Test: `src-tauri/tests/store_open.rs` and `src-tauri/tests/store_items.rs`, plus unit tests in `ocr.rs` and `migrations.rs`.

**Interfaces:**
- Produces:
  - `#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)] pub struct OcrWordBox { pub t: String, pub x: f32, pub y: f32, pub w: f32, pub h: f32 }` in `model.rs`. Coordinates are in original image pixels.
  - `OcrRow` gains `pub words: Option<Vec<OcrWordBox>>`. `None` means don't touch the column; `Some(vec![])` means OCR ran and found no words.
  - `ItemDetail` gains `pub ocr_words: Option<Vec<OcrWordBox>>`, serialized as `ocrWords`.
  - TS: `export interface OcrWordBox { t: string; x: number; y: number; w: number; h: number }`, and `ItemDetail.ocrWords: OcrWordBox[] | null`.
  - `OcrOutcome::Text { text, lang, words: Vec<OcrWordBox> }`.
  - `pub(crate) fn scale_words(words: Vec<OcrWordBox>, factor: f32) -> Vec<OcrWordBox>`.

- [ ] **Step 1: Write the failing tests.**
  - `migrations::v2_to_v3_adds_words_json_and_keeps_rows`: a v2 DB with one `ocr` row. After `migrate_to(conn, 2, 3)` the row is unchanged, `words_json IS NULL`, and `user_version = 3`.
  - Extend `store_open`'s encrypted-file migration test so a v1 file migrates to 3.
  - `ocr::scale_words_maps_back_to_original`: `[{t:"a", x:10, y:20, w:30, h:40}]` with factor `2.0` gives `[{t:"a", x:20, y:40, w:60, h:80}]`.
  - `store_items::ocr_words_round_trip_in_detail`: `set_ocr` with `words: Some(vec![box])`, then `item_detail(id).ocr_words == Some(vec![box])`. `words: Some(vec![])` gives `Some(vec![])`. Older rows give `None`.
  - `model::item_detail_serializes_ocr_words_camel_case`: the JSON contains the key `"ocrWords"`.
- [ ] **Step 2: Run them and see them fail.** Run `cargo test` on the touched test targets.
- [ ] **Step 3: Implement.**
  - V3 is `ALTER TABLE ocr ADD COLUMN words_json TEXT NULL;`.
  - In `recognize`, iterate `result.Lines()?` → `line.Words()?` → `word.Text()` and `word.BoundingRect()`. Rect coordinates are in the OCR input bitmap; confirm this against the Windows docs and note the URL in the report.
  - Scale by `original_width / ocr_input_width` from `downscale_to_fit`.
  - `set_ocr` writes `words_json` with serde_json only when `words` is `Some`.
  - Never log words.
- [ ] **Step 4: Run all tests, clippy and tsc, and see them pass.**
- [ ] **Step 5: Commit.** `feat(ocr): store word boxes (schema v3) and expose them in item detail`

### Task 3: OCR word-box backfill for existing screenshots (Rust)

**Files:**
- Modify: the store module that holds `pending_ocr` (find it with grep).
- Modify: `src-tauri/src/ocr.rs` (worker) and `src-tauri/src/popup.rs` (reuse `is_visible`).
- Test: `src-tauri/tests/store_items.rs` and unit tests in `ocr.rs`.

**Interfaces:**
- Consumes: Task 2's `OcrRow.words` and `OcrWordBox`.
- Produces:
  - `pub fn pending_word_backfill(&self, cap: u32, batch: u32) -> Result<Vec<i64>, StoreError>`. It returns ids of image items with `ocr.status='ok' AND ocr.words_json IS NULL`, limited to the `cap` most recent by `last_copied_at`, with at most `batch` returned.
  - `pub const BACKFILL_CAP: u32 = 500;` and `pub const BACKFILL_GAP_MS: u64 = 2000;` in `ocr.rs`.
  - `pub(crate) fn backfill_step(store, ocr_fn, popup_visible: &dyn Fn() -> bool) -> BackfillStep`, with `BackfillStep { Done, Waited, Processed(i64) }`.

- [ ] **Step 1: Write the failing tests.**
  - `store_items::backfill_selects_recent_ok_images_without_words`: 3 images with `ok` and NULL words, one with `ok` and `[]`, one `failed`, and one text item. It returns exactly the 3 ids, ordered by `last_copied_at` DESC.
  - `store_items::backfill_respects_cap`: 5 eligible images with `cap = 2` return the 2 most recent.
  - `ocr::backfill_waits_while_popup_visible`: `popup_visible = || true` gives `Waited`, and `ocr_fn` is never called.
  - `ocr::backfill_stores_empty_words_when_none_found`: `ocr_fn` returns no words, so `words_json = '[]'` and the item no longer selects.
- [ ] **Step 2: Run them and see them fail.**
- [ ] **Step 3: Implement.**
  - After the normal `drain` empties, the worker loops on `backfill_step`, sleeping `BACKFILL_GAP_MS` between steps and 60 s while `Waited`.
  - When `Done`, it returns to `rx.recv()`. It never re-scans on a timer.
  - A new copy (a message on `rx`) is drained first, using `try_recv` between steps.
  - Keep the thread at below-normal priority.
- [ ] **Step 4: Run all tests and clippy, and see them pass.**
- [ ] **Step 5: Commit.** `feat(ocr): backfill word boxes for recent screenshots`

### Task 4: Image viewer shell — open/close, flip, strip, info line, panel, paste (frontend)

**Files:**
- Create: `src/popup/viewer/ImageViewer.tsx` and `src/popup/viewer/ThumbStrip.tsx`.
- Create: `src/styles/viewer.css` (imported where the other popup styles are).
- Modify:
  - `src/store.ts`: add `viewerOpen: boolean` and `viewerItemId: number | null`.
  - `src/popup/useKeyboard.ts`: Space on an image goes to the viewer.
  - `src/popup/Popup.tsx`: render the viewer instead of the list when it is open.
  - `src/popup/Preview.tsx`: unchanged for non-images.
- Test: `src/popup/viewer/ImageViewer.test.tsx`.

**Interfaces:**
- Consumes: Task 1's `viewerMode(on)`; Task 2's `ItemDetail.ocrWords` (pass it through only; Task 5 draws it); and the existing `itemDetail`, `pasteItem(id, plain)`, `imgUrl`, `copyOcrText`.
- Produces (for Task 5):
  - `<ImageViewer>` renders a `<ZoomLayer item detail query />` slot. Task 4 ships a placeholder `ZoomLayer` that shows the image at fit.
  - Store actions `openViewer(id)`, `closeViewer()`, `flipViewer(delta: 1 | -1 | 'first' | 'last')`.
  - Pure `export function nextImageId(items: ItemSummary[], currentId: number, delta: 1 | -1 | 'first' | 'last'): number | null`.

- [ ] **Step 1: Write the failing tests (Vitest with mockIPC).**
  - `space_on_image_opens_viewer_and_calls_viewer_mode`: `viewer_mode` is called with `{ on: true }` and the viewer is rendered.
  - `space_on_text_keeps_old_preview`.
  - `esc_and_space_close_viewer_and_restore`: `viewer_mode` gets `{ on: false }`, the list shows, and the selection is the viewed id.
  - `flip_skips_non_images_and_stops_at_ends`: `nextImageId` over `[img1, text, img2]` gives `→` from img1 = img2, `→` from img2 = null (stays), and `'first'`/`'last'` work. With one image, ←/→ are no-ops.
  - `enter_pastes_viewed_image_shift_enter_pastes_text`: `paste_item` gets `{ id: viewedId, plain: false }` and `{ id, plain: true }`.
  - `info_line_shows_size_bytes_app_and_age`: for `imageSize [3840, 2160]`, the size and app text render.
  - `t_toggles_ocr_panel_hidden_by_default`.
  - `viewer_closes_when_item_disappears`: after a refresh without the viewed id, the viewer closes.
  - `viewer_falls_back_when_viewer_mode_fails`: when `viewer_mode` rejects, the viewer still renders (in-popup) and no error is thrown.
  - `viewer_shows_loading_until_image_loads`: shows the loading indicator until the `<img>` fires `load`.
- [ ] **Step 2: Run them and see them fail.** `npm test -- src/popup/viewer`
- [ ] **Step 3: Implement.**
  - Layout is per the spec sketch. The strip lists the image items in `items`, highlights the current one, scrolls it into view, uses `loading="lazy"`, and jumps on click.
  - Pre-load the neighbouring `full` URLs with `new Image()`.
  - The info line uses the existing relative-time formatter, and file size comes from `itemDetail`. If `byteSize` isn't exposed yet, add `byteSize: number` to `ItemSummary` on both sides and say so in the report.
- [ ] **Step 4: Run them and see them pass.** Then run the full `npm test` and `npx tsc --noEmit`.
- [ ] **Step 5: Commit.** `feat(viewer): open screenshots in a large viewer with flip, strip and info`

### Task 5: Zoom/pan and search-hit boxes (frontend)

**Files:**
- Create: `src/popup/viewer/zoom.ts` (pure maths), `src/popup/viewer/hits.ts` (pure matching) and `src/popup/viewer/ZoomLayer.tsx`, which replaces Task 4's placeholder.
- Test: `src/popup/viewer/zoom.test.ts`, `src/popup/viewer/hits.test.ts` and `src/popup/viewer/ZoomLayer.test.tsx`.

**Interfaces:**
- Consumes: Task 4's `ZoomLayer` slot props `{ item: ItemSummary; detail: ItemDetail | null; query: string }`.
- Produces:
  - `export interface View { scale: number; tx: number; ty: number }`
  - `export function fitScale(img: {w:number,h:number}, box: {w:number,h:number}): number`: `min(box.w/img.w, box.h/img.h, 1)`.
  - `export function zoomAt(v: View, factor: number, at: {x:number,y:number}, minScale: number, maxScale = 8): View`: keeps the point under `at` fixed and clamps the scale to `[minScale, maxScale]`.
  - `export const ZOOM_STEP = 1.25`
  - `export function searchTerms(query: string): string[]`: lowercase, split on whitespace, drop empties and tokens starting with `#`.
  - `export function hitBoxes(words: OcrWordBox[] | null, terms: string[]): OcrWordBox[]`

- [ ] **Step 1: Write the failing tests.**
  - `fitScale_never_upscales`: `fitScale({w:100,h:100},{w:500,h:500}) === 1` and `fitScale({w:3840,h:2160},{w:1536,h:832}) ≈ 0.385`.
  - `zoomAt_keeps_point_fixed`: the image point under `at` has the same screen position before and after.
  - `zoomAt_clamps`: zooming beyond 8 stays at 8; zooming below fit stays at fit.
  - `searchTerms_drops_board_tokens`: `searchTerms('#work Invoice  total') → ['invoice','total']`.
  - `special_and_board_only_queries_are_safe`: `searchTerms('#board')` is `[]`, so `hitBoxes(words, [])` is `[]`. `hitBoxes(words, ['a+(b'])` doesn't throw (plain substring, no RegExp).
  - `hitBoxes_case_insensitive_substring`: words `Invoice`, `TOTAL`, `x` with terms `['voice','tot']` give 2 boxes.
  - `no_words_means_no_boxes_and_no_error`: `hitBoxes(null, ['a'])` is `[]`. ZoomLayer renders without boxes, and the panel shows "No text found" when `ocrText` is empty.
  - ZoomLayer tests:
    - `wheel_zooms_and_0_resets_to_fit`;
    - `double_click_toggles_fit_and_100`;
    - `boxes_render_inside_transform_layer`: the box elements are children of the transformed element;
    - `reduce_motion_disables_transition`.
- [ ] **Step 2: Run them and see them fail.** `npm test -- src/popup/viewer`
- [ ] **Step 3: Implement.**
  - A CSS `transform: translate(tx,ty) scale(s)` on a wrapper that holds the `<img>` and the absolutely positioned boxes (coordinates in image pixels).
  - Wheel: `deltaY < 0` → `ZOOM_STEP`, otherwise `1/ZOOM_STEP`, throttled to one step per animation frame.
  - Drag pans with pointer events while `scale > fitScale`.
  - Keys `+`, `-`, `0` and `1` are handled in the viewer's key handler. ←/→ stay with flipping.
  - The OCR panel highlights terms with the same `searchTerms` output.
- [ ] **Step 4: Run them and see them pass.** Then run the full `npm test` and tsc.
- [ ] **Step 5: Commit.** `feat(viewer): zoom, pan and boxed search hits`

### Task 6: Timed pause expires on its own (Rust)

**Files:**
- Modify: `src-tauri/src/ingest.rs` (`PauseState`) and `src-tauri/src/tray.rs` (`apply_pause`, plus a waiter).
- Test: unit tests in `ingest.rs` and `tray.rs`.

**Interfaces:**
- Produces:
  - `PauseState` gains a generation counter. `pause_for` and `resume` bump it and return the new generation (`u64`).
  - `pub fn current_gen(&self) -> u64`
  - `pub(crate) fn pause_wait_ms(until: i64, now_ms: i64) -> Option<u64>`: `None` when `until == i64::MAX` (until resumed); `Some(0)` when already past; otherwise `min(until - now, 3_600_000)`.

- [ ] **Step 1: Write the failing tests.**
  - `pause_wait_ms_cases`:
    - `(i64::MAX, 0) → None`;
    - `(100, 200) → Some(0)`;
    - `(1_000, 0) → Some(1_000)`;
    - `(10_000_000, 0) → Some(3_600_000)`.
  - `generation_bumps_on_pause_and_resume`: pause gives g1, resume gives g2 > g1, pause again gives g3 > g2.
- [ ] **Step 2: Run them and see them fail.**
- [ ] **Step 3: Implement.**
  - On a timed pause, `apply_pause` spawns one thread named "pause-expiry". It loops: `sleep(pause_wait_ms)`; if the generation changed, exit; if `now >= until`, call the existing resume path (icon, menu, tooltip and the `pause-changed` emit) and exit; otherwise loop again for the next chunk.
  - No thread is spawned for "until resumed".
- [ ] **Step 4: Run them and see them pass.** Run the full `cargo test` and clippy.
- [ ] **Step 5: Commit.** `fix(tray): end timed pauses on time`

### Task 7: Settings that can't be saved say so (Rust + frontend)

**Files:**
- Modify: `src-tauri/src/settings.rs` (`SettingsState` named fields; read retry), `src-tauri/src/commands.rs` (`update_settings`, `ui_info`), `src/types.ts`, and the Settings UI that calls `updateSettings` (find it with `grep -rn "updateSettings" src/settings`).
- Test: unit tests in `settings.rs` and `src/settings/Settings.test.tsx`.

**Interfaces:**
- Produces:
  - `pub struct SettingsState { pub settings: RwLock<Settings>, pub path: PathBuf, pub can_save: bool }`. Update every `.0`, `.1` and `.2` use; find them with grep.
  - `update_settings` applies the change in memory, then returns `Err("not-saved".into())` when `!can_save`.
  - `UiInfo` gains `can_save: bool`, serialized as `canSave`.
  - `load` retries a non-NotFound read error 3 times, 100 ms apart, before returning `can_save: false`.
  - Notice copy (exact): "Settings couldn't be saved. Your changes apply until Hikae restarts."

- [ ] **Step 1: Write the failing tests.**
  - `settings::read_is_retried_before_giving_up`: inject a reader closure (extract `fn load_with(path, read: impl Fn(&Path) -> io::Result<Vec<u8>>, sleep: impl Fn(Duration))`) that fails twice, then succeeds. Expect `can_save: true`, 3 calls, and 2 sleeps of 100 ms.
  - `settings::read_gives_up_after_three_retries`: always failing gives `can_save: false` and 4 calls.
  - `Settings.test.tsx`:
    - `shows_not_saved_notice_on_open_when_cannot_save`: `ui_info` returns `canSave: false`, so the notice text renders.
    - `shows_notice_when_save_returns_not_saved_and_keeps_value`: `update_settings` rejects with `'not-saved'`, so the notice renders and the toggled value stays toggled.
- [ ] **Step 2: Run them and see them fail.**
- [ ] **Step 3: Implement** to the interfaces above.
- [ ] **Step 4: Run them and see them pass.** Run the full `cargo test`, clippy, `npm test` and tsc.
- [ ] **Step 5: Commit.** `fix(settings): retry reads and tell the user when changes can't be saved`

### Task 8: Start-with-Windows entry kept in sync at startup (Rust)

**Why (found 2026-12-04):** the owner's installed copy does not start at boot.
- `settings.json` has `autostart: true` and `welcomeDone: true`, carried over from development.
- `StartupApproved\Run\Hikae` is enabled (`02…`).
- But `HKCU\...\Run` has no `Hikae` value.

The Run value is written only by the welcome screen or by toggling the setting. The installed copy never showed the welcome screen, and the old development entry had been removed. Nothing reconciles the registry with the setting.

**Files:**
- Modify: `src-tauri/src/commands.rs` (next to `apply_autostart`) and `src-tauri/src/lib.rs` (call it in setup after the settings load).
- Test: unit tests in `commands.rs`.

**Interfaces:**
- Produces:
  - `pub(crate) fn autostart_fix(wanted: bool, registered: Option<bool>, release_build: bool) -> Option<bool>`. It returns `Some(target)` when the registry must change, otherwise `None`. `registered` is `None` when `is_enabled()` failed.
  - `pub fn reconcile_autostart(app: &AppHandle)`: reads the setting and `app.autolaunch().is_enabled()`, then applies `autostart_fix` through the existing `apply_autostart`.
  - In release builds, a wanted autostart that is already registered is re-enabled anyway, so a stale path (an older install location) is rewritten. Do this only when cheap and idempotent; the plugin's `enable()` overwrites the value.

- [ ] **Step 1: Write the failing test.** `autostart_fix_cases`:
  - `(true, Some(false), true) → Some(true)`
  - `(false, Some(true), true) → Some(false)`
  - `(true, Some(true), true) → Some(true)` (refresh the path)
  - `(false, Some(false), true) → None`
  - `(true, None, true) → None` (unknown state, leave it alone)
  - `(true, Some(false), false) → None` (debug or dev builds never touch the registry)
- [ ] **Step 2: Run it and see it fail.**
- [ ] **Step 3: Implement.**
  - `release_build` is `!cfg!(debug_assertions)`.
  - Call `reconcile_autostart` once in setup, after settings are managed and only when `welcome_done` is true. Before that, the welcome screen decides.
  - Never write the registry when `HIKAE_PROFILE_DIR` is set, so test profiles can't touch the owner's Run key.
  - Log `autostart reconciled: on` or `off` at info level.
- [ ] **Step 4: Run it and see it pass.** Run the full `cargo test` and clippy. Do NOT launch a release build against the real profile.
- [ ] **Step 5: Commit.** `fix(autostart): keep the startup entry in sync with the setting`

### Task 9: Movable popup that remembers its spot (Rust + frontend)

Spec §7b. This was added after the plan was approved, at the owner's request (choice A).

**Files:**
- Modify: `src-tauri/src/settings.rs`, which gains these fields:
  - `popup_placement: PopupPlacement`, an enum with `Cursor` (the default) and `Remembered`, serialized as `"cursor"`/`"remembered"`;
  - `popup_pos: Option<SavedPos>`.
  Both use `#[serde(default)]`, so old settings files still load.
- Modify: `src-tauri/src/popup.rs` (placement on show) and `src-tauri/src/commands.rs` (new command, registered in `lib.rs`).
- Modify: `src/popup/SearchBar.tsx` (or whichever element is the top bar) to add the drag region and call the save command when a drag ends.
- Modify: `src/settings/General.tsx` and `src/types.ts`.
- Modify: `src-tauri/capabilities/*.json` to allow window dragging (`core:window:allow-start-dragging`).
- Test: unit tests in `popup.rs` and `settings.rs`, and Vitest in `src/settings/Settings.test.tsx`.

**Interfaces:**
- Produces:
  - `#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)] pub struct SavedPos { pub x: i32, pub y: i32, pub monitor: String }`: physical top-left plus the monitor device name (`MONITORINFOEXW.szDevice`).
  - `pub(crate) fn remembered_origin(saved: &SavedPos, monitors: &[(String, Rect)], size: (i32, i32)) -> Option<(i32, i32)>`. `monitors` holds each monitor's name and work area. It returns `None` when the monitor is missing; otherwise the saved origin, clamped so the whole popup fits inside that work area.
  - `#[tauri::command(async)] pub fn save_popup_position(app: AppHandle) -> Result<(), String>`. It reads the popup's current outer position and its monitor, stores `popup_pos`, sets `popup_placement = Remembered`, and persists through `SettingsState`. It does nothing while viewer mode is on.
  - TS: `PopupPlacement = 'cursor' | 'remembered'`; `Settings.popupPlacement` and `Settings.popupPos`; `export const savePopupPosition = () => invoke<void>('save_popup_position');`.
  - Settings copy (exact): the label is "Popup opens". The options are "Near the text cursor" and "Where I last moved it".

- [ ] **Step 1: Write the failing tests.**
  - `remembered_origin_inside_monitor_is_kept`: saved `(100,100,"\\.\DISPLAY1")`, monitor `DISPLAY1` with work area `Rect{0,0,1920,1040}`, size `(600,500)` → `Some((100,100))`.
  - `remembered_origin_is_clamped_into_work_area`: saved `(1800,900)` → `Some((1320,540))`.
  - `remembered_origin_missing_monitor_falls_back`: saved monitor `DISPLAY2` with only `DISPLAY1` connected → `None`.
  - `settings_without_placement_fields_load_as_cursor`: old JSON without the fields deserializes to `Cursor` and `None`.
  - Vitest `choosing_near_cursor_clears_saved_spot`: selecting "Near the text cursor" sends `update_settings` with `popupPlacement: 'cursor', popupPos: null`.
- [ ] **Step 2: Run the tests and watch them fail.**
- [ ] **Step 3: Implement.**
  - `show()`: when the placement is `Remembered` and `remembered_origin` returns `Some`, place the popup there. Otherwise keep today's caret placement.
  - The top bar gets `data-tauri-drag-region`. Inputs and buttons inside it must keep working.
  - Call `savePopupPosition()` when a user drag ends. Use the end of `getCurrentWindow().startDragging()`, or a debounced `onMoved` that fires only after a drag started by the user. Hikae's own `set_position` calls must never save.
  - Viewer-mode restore returns to the remembered rect, as Task 1 already does.
- [ ] **Step 4: Run the tests and watch them pass.** Then run full `cargo test`, clippy, `npm test` and tsc.
- [ ] **Step 5: Commit.** Message: `feat(popup): drag the popup and remember where it opens`

### Task 10: v0.1.1 — version bump, docs, release smoke

**Files:**
- Modify: `package.json`, `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json` (version `0.1.1`), plus `Cargo.lock` via one build.
- Modify: `docs/QA.md`, `README.md` and `docs/FUTURE-FEATURES.md` (mark A1 as done, in v0.1.1).
- Modify: `docs/BUGFIX-BACKLOG.md` (remove the two fixed items: timed pause, and settings `can_save`).

- [ ] **Step 1: Bump the version** to `0.1.1` in all three files, then run `cargo build --manifest-path src-tauri/Cargo.toml` to update `Cargo.lock`.
- [ ] **Step 2: Update the docs.**
  - `QA.md`: add a "v0.1.1" section with these checks:
    - the installed v0.1.0 updates itself silently within about 6 h or at next start, with no Hikae window open, and relaunches on 0.1.1 with history intact;
    - viewer checks on a real 4K and 8K screenshot;
    - search-hit boxes line up with the words;
    - the backfill finishes on existing screenshots;
    - a 2-minute timed pause flips the tray icon back on time;
    - the settings notice appears;
    - after updating to v0.1.1, `HKCU\...\Run\Hikae` exists, points at `%LOCALAPPDATA%\Hikae\hikae.exe`, and Hikae starts after a reboot;
    - dragging the popup by its top bar makes it reopen at that spot; "Near the text cursor" restores the old behaviour; unplugging the saved monitor falls back to the cursor.
  - README: add the viewer keys to the keyboard section.
- [ ] **Step 3: Smoke-test the release.**
  - Build with the R7 env: `npm run tauri build -- --no-bundle`.
  - Launch on a seeded temp profile with screenshots (extend the `seed` example to include 3 images with OCR text if it lacks them).
  - Summon, Space on an image, zoom, flip, Esc. Screenshot each state into the scratchpad.
  - Check `Hikae.log` for the backfill and that there are no CSP or other errors.
  - Stop every process.
- [ ] **Step 4: Run the full suites.** `cargo test`, clippy, `npm test`, tsc.
- [ ] **Step 5: Commit.** `chore(release): v0.1.1`

**Owner, after merge:** push `main`, then publish release `v0.1.1` from the GitHub UI (tag `v0.1.1`, target `main`, latest, not a pre-release).
