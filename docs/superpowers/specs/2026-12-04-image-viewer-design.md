# Image viewer (Block A1) + two fixes → v0.1.1 — design

Status: draft for owner approval. Parent spec: `docs/superpowers/specs/2026-12-01-hikae-design.md` (binding where not changed here). Roadmap entry: `docs/FUTURE-FEATURES.md`, Block A1.

## Intent

Screenshots are the owner's second most common clipboard use, after links. Before pasting one, the owner wants to check it properly: read the small text in it, pick the right one among several similar screenshots, and see why a search matched it.

The Windows 10/11 clipboard history (Win+V) only shows tiny thumbnails. A real viewer is one of Hikae's clearest advantages over it.

This release also carries two small fixes the owner would notice, and it is the first real test of silent auto-update (v0.1.0 → v0.1.1).

## Goals

1. **Big viewer.** Space on an image item turns the popup into a large viewer, about 80% of the current monitor, centred. Esc (or Space again) returns to the list. Enter pastes the image.
2. **Zoom and pan.**
3. **Flip** between images with ←/→, with a thumbnail strip.
4. **Search hits boxed on the image.** When the current search matched words in the screenshot's OCR text, draw a box over each of those words.
5. **Info line:** pixel size, file size, source app, when it was copied.
6. **Fix: tray stays "paused" after a timed pause ends.** The icon, menu and tooltip should switch back when the pause expires, without waiting for the next copy or summon.
7. **Fix: settings that can't be saved show success.** The user should be told when a change won't survive a restart.
8. **Ship as v0.1.1** through the release workflow. The installed v0.1.0 should update itself silently.

## Non-goals

- Editing images (crop, blur, paste smaller): that is Block A2.
- A separate, movable viewer window.
- Changing the preview for non-image items (text, code, JSON, links). Space keeps today's preview for them.
- Any other backlog items.

## Anti-goals (failure even if it "works")

- Opening the viewer must not break the paste flow. Enter still pastes into the app the user came from.
- No clipboard content in logs, including OCR words and box coordinates.
- No new polling and no timers more often than once a minute while idle (parent spec §9).
- The viewer must not make the popup slower to open or the list slower to use.

## Approaches considered

| Approach | Description | Trade-off | Decision |
|---|---|---|---|
| **A. Big viewer inside the popup window** | The popup window grows to about 80% of its monitor's work area, centred, then shrinks back. | Room to read small text; keyboard flow unchanged. It covers the target app while open. | **Chosen by the owner** |
| B. Zoom inside today's preview area | Zoom and pan inside the existing in-popup preview. | Simplest, but too cramped to read small text. | Rejected |
| C. Separate window | A normal, movable window, which can go on another monitor. | Focus and paste get complicated: Enter must hand focus back to the target app. | Rejected |

## Design

### 1. Viewer window (popup.rs + frontend)

- **Entering.** Space on an image row opens the viewer.
  - The frontend calls a new command, `viewer_mode(on: bool)`.
  - Rust remembers the popup's current position and size.
  - It then resizes and centres the window to 80% × 80% of the work area of the monitor the popup is on, using the same DPI-aware code path as `position()`.
  - `viewer_mode(false)` restores the remembered position and size.
- **Leaving.** Esc or Space closes the viewer. The list keeps the viewed image selected.
- **Hiding.** The popup still hides on blur (clicking elsewhere) and on paste. Hiding while in the viewer resets to normal mode, so the next summon opens the list at normal size.
- **Text items.** Space on a non-image item keeps today's in-popup preview.
- **Viewer layout** (text sketch):

```
┌───────────────────────────────────────────────────────────────┐
│ 3840 × 2160 · 1.8 MB · chrome.exe · 2 min ago      [T] text ✕ │  info line
├───────────────────────────────────────────────────────────────┤
│                                                               │
│                 image (fit by default)                        │
│              ┌──────┐  search-hit box                         │
│              │invoice│                                         │
│              └──────┘                                         │
│                                                               │
├───────────────────────────────────────────────────────────────┤
│ ◀ [▢][▢][▣][▢][▢] ▶   thumbnail strip (images in current list)│
├───────────────────────────────────────────────────────────────┤
│ ↵ paste  ⇧↵ paste text  ←/→ next  +/− zoom  0 fit  1 100%  Esc │
└───────────────────────────────────────────────────────────────┘
```

### 2. Zoom and pan (frontend only)

- **Opening state.** The viewer opens at "fit": the whole image visible, never scaled above 100%.
- **Zoom controls:**
  - Mouse wheel zooms around the cursor. No Ctrl is needed, because the viewer has no other scrolling.
  - `+` / `−` zoom around the centre.
  - `0` returns to fit. `1` shows 100% (actual pixels).
  - Double-click toggles between fit and 100% at the click point.
- **Range.** From fit to 800%, in steps of ×1.25. With reduce-motion set, zoom changes apply instantly.
- **Pan.** Drag pans when the image is larger than the view. Arrow keys flip images (§3) and are not used for panning.
- **Implementation.** A CSS transform (translate + scale) on the `<img>`. The image is loaded once from `http://img.localhost/full/{id}`, which the CSP already allows.

### 3. Flip and thumbnail strip

- **Order.** ←/→ move to the previous or next *image* item in the current list order, so they respect the active search and filter. Non-image items are skipped. Home/End jump to the first or last image.
- **Each flip:**
  - resets zoom to fit;
  - updates the list selection, so Esc lands on the last image viewed;
  - pre-loads the neighbouring images' full files.
- **Thumbnail strip.** The bottom strip shows the image items of the current list, using `img.localhost/thumb/{id}`, with the current one highlighted. It keeps the current image in view and is horizontally scrollable. Clicking a thumbnail jumps to it.
- **Paste.** Enter pastes the image being viewed, using the existing paste path. Shift+Enter pastes its OCR text as plain text, as it already does.

### 4. Search hits boxed on the image (backend + frontend)

- **Storage.** Migration v3 adds a nullable column: `ALTER TABLE ocr ADD COLUMN words_json TEXT NULL`. This is a plain column add with no table rebuild. `LATEST_VERSION` becomes 3, and the existing backup-before-migrate (`.bak-v2`) applies.
- **OCR worker (`ocr.rs`).**
  - Besides the line text, it collects every `OcrWord`'s `Text()` and `BoundingRect()`.
  - The image may have been shrunk before OCR (`downscale_to_fit`), so the rectangles are scaled back to the original image's pixel coordinates.
  - They are stored as a JSON array `[{"t":"invoice","x":..,"y":..,"w":..,"h":..}, …]`.
  - Never logged.
- **Existing images.** Older screenshots were OCR'd before this column existed.
  - After startup, a low-priority background pass re-runs OCR, one image at a time. It covers images with `status = 'ok'` and `words_json IS NULL`.
  - It runs in the existing OCR worker queue after any new copies. It is not a timer: it runs once, then stops.
  - Images whose OCR found no words store `[]`, so they are not retried.
- **API.** `ItemDetail` gains `ocr_words: Option<Vec<OcrWordBox>>`, shown as `ocrWords` in TypeScript. `OcrWordBox` is `{ t: String, x: f32, y: f32, w: f32, h: f32 }`.
- **Matching (frontend).**
  - Split the current search query on whitespace into terms.
  - A word is a hit when its text contains any term, ignoring case.
  - Each hit gets a semi-transparent accent box drawn over the image. The boxes go in the same transform layer, so they zoom and pan with it.
  - With an empty query there are no boxes.
  - The OCR text panel highlights the same terms.
- **OCR text panel.** It is hidden by default and toggled with `T` or the "text" button. It shows the OCR text with "Copy text". It is the existing content, moved beside the image in viewer mode.

### 5. Info line

The info line shows:
- pixel size, from `meta_json` `w`/`h`;
- file size, from `byte_size`, as human KB/MB;
- source app, from `source_app`;
- relative copy time, from `last_copied_at`, using the same formatter as the list;
- OCR status, only when it is not "ok" (for example "reading text…").

Nothing new is needed from the backend for this except what §4 adds.

### 6. Fix: timed pause expiry (tray.rs / ingest.rs)

- **On a timed pause.** Spawn one thread that sleeps until the end time. It is a single wait, not a polling loop.
- **On waking.** If the pause still holds the same generation number (a counter bumped on every pause or resume), it calls the existing "resumed" path. That refreshes the icon, menu and tooltip, and emits the existing pause event.
- **Stale threads.** Resuming early, or pausing again, bumps the generation, so an older thread just exits.
- **Long pauses.** For waits over an hour, sleep in hour-long chunks and re-check the generation, so a sleeping PC can't stretch the pause.

### 7. Fix: settings that can't be saved

- **Startup.** `settings::load` retries a failed read 3 times, 100 ms apart, before giving up with `can_save = false`. NotFound still means defaults with no retry.
- **Saving.** `update_settings` returns an error while `can_save` is false. Settings then shows a non-blocking notice: "Settings couldn't be saved. Your changes apply until Hikae restarts." The change still applies in memory.
- **Naming.** `SettingsState`'s bare `.2` bool becomes a named field.

### 7b. Movable popup that remembers its spot (added 2026-12-04, owner's choice A)

- **Dragging.** The popup can be dragged by its top bar (the search-bar row). Text inputs inside it stay clickable.
- **Remembering.** When a user drag ends, Hikae saves the popup's position. It saves the top-left corner plus the monitor's device name, in a new setting.
- **New setting.** `popup_placement`: `"cursor"` or `"remembered"`.
  - Default `"cursor"`, which is today's behaviour.
  - The first drag switches it to `"remembered"`.
  - Settings → General gets "Popup opens: Near the text cursor / Where I last moved it". Choosing "Near the text cursor" clears the saved spot.
- **When it opens** (mode `"remembered"`):
  - If the saved monitor is still connected, the popup opens at the saved spot, clamped so it stays fully inside that monitor's work area.
  - Otherwise it falls back to placing near the text cursor.
- **What doesn't save.** Only a user drag saves a position. Hikae's own moves never do: placement on summon, viewer mode, restore.
- **Viewer mode.** It still centres on the popup's monitor (§1). Leaving it restores the popup to where it was.

### 8. Release v0.1.1

- **Version.** Bump to 0.1.1 in `package.json`, `src-tauri/Cargo.toml` and `src-tauri/tauri.conf.json`. Commit and merge to main.
- **Publish.** The owner pushes `main` and publishes release `v0.1.1` from the GitHub UI, as for v0.1.0.
- **Expected result.** The installed v0.1.0 updates itself silently, within about 6 hours or at next start, while no Hikae window is open.
- **QA.** Add a "v0.1.1 update" check to `docs/QA.md`.

## Constraints

- Parent spec budgets: the popup opens in ≤ 100 ms, and idle CPU is about 0%.
  - Viewer target: entering it paints within 150 ms for images up to 4K. 8K may take longer, but the window must resize immediately and show the image when it has loaded.
- The CSP stays as it is. Everything loads from `img.localhost` or `'self'`.
- Builds and tests run from PowerShell. Clipboard-touching tests are `#[ignore]` and run with `--test-threads=1`. App launches use a temp `HIKAE_PROFILE_DIR`. Never touch the owner's real profile or the HKCU Run key.
- The migration must be safe on the owner's real v2 database. It is an add-column only, and the backup is written first.

## Left to the builder

- Exact component split (for example `ImageViewer.tsx`, `useZoomPan.ts`, `ThumbStrip.tsx`) and CSS.
- How the remembered popup rectangle is stored in Rust (state struct or mutex).
- Throttling for wheel zoom.
- Strip virtualization: not needed under 200 thumbnails; use lazy `<img loading="lazy">`.

## Answers to the builder check

1. **Update key continuity: verified.**
   - The installed v0.1.0 at `%LOCALAPPDATA%\Hikae\hikae.exe`, dated 2026-12-03 17:35, contains the rotated public key (commit dd7e5ab), not the old one. So the installed copy will accept v0.1.1 signed by the current CI secret.
   - The owner deleted and re-published v0.1.0 after the rotation. The local `v0.1.0` tag is stale (0b317bd); `git fetch --tags --force` refreshes it.
   - No key-continuity step is needed.
2. **Popup resizing.**
   - Today the popup is a fixed logical size (`LOGICAL_SIZE` in `popup.rs`), scaled to the DPI of the monitor it is shown on and moved with `set_size`/`set_position` on every summon. Programmatic resize is already proven.
   - Hide-on-blur and paste behaviour are unchanged by size.
   - If `viewer_mode(true)` fails to resize, it logs a warning and the frontend falls back to the in-popup preview with zoom. Flicker during the resize is accepted.
   - Spike first: plan task 1 proves the resize and restore round-trip on the owner's setup before any UI work.
3. **OCR boxes.**
   - The builder must confirm that `BoundingRect` is in the OCR input bitmap's pixel coordinates (expected), then scale by `original / downscaled`.
   - Re-OCR backfill is limited to the 500 most recent images. It runs only while the popup is hidden, one image at a time, with a 2 s pause between images. It resumes on the next start, because it selects by `words_json IS NULL`.
4. **Flip and strip list.**
   - They use the list as loaded: the current results, capped at the app's search limit of 200. That is fine, because the viewer is a "check before paste" tool, not a gallery.
   - If the list refreshes while the viewer is open, the viewer keeps the current item by id. If that item is gone, the viewer closes back to the list.
5. **Query for boxes.**
   - The viewer uses the query that was in the search box when Space was pressed. The query cannot change inside the viewer, because the viewer has no search box.
   - Before matching, drop tokens that start with `#` (board prefix). Matching is case-insensitive substring per term, the same as how search matches. It is not fuzzy.
6. **Pause expiry.**
   - Pause state is in memory only (`PauseState`) and not persisted, so a restart is never paused.
   - If the end time has already passed when the wait thread wakes (for example after sleep), it resumes immediately.
7. **Viewer monitor.**
   - Use the monitor that contains the popup window's centre.
   - Work-area changes while the viewer is open are ignored until the next open. Restore puts the popup back at its remembered rectangle.
8. **Settings notice.**
   - The Rust command applies the change in memory first, then returns `Err("not-saved")`. The frontend keeps the new value and shows the notice.
   - `get_settings`/`ui_info` also exposes `can_save`, so Settings shows the notice as soon as it opens when saving is already blocked.

## Calls the controller made (owner can override)

- The viewer applies to image items only; text items keep today's preview.
- Wheel zooms without Ctrl; arrows flip rather than pan.
- Zoom range is fit to 800%.
- The OCR panel is hidden by default and toggled with `T`.
- Old screenshots get their word boxes from a one-time background re-OCR.
- Both fixes ship in the same v0.1.1 release.
