# Bug-fix backlog (from the v1 final review)

The v1 must-fix items B1–B17 were cleared on `fix/v1-bugfixes`; what remains below is deferred.

## Nice to have (deferred)

- [ ] The hidden popup refreshes on every copy (3 IPC calls). Refreshing on `popup-shown` is enough once B9 lands.
- [ ] Key recovery runs on any DPAPI failure, transient ones included, and runs automatically; the spec says Hikae "offers" a fresh start. Retry once first.
- [x] Set `PRAGMA secure_delete = ON` (tools batch, Z3).
- [ ] The img protocol spawns one OS thread per request; use `spawn_blocking`.
- [x] Reject a relative or invalid `HIKAE_PROFILE_DIR` (when launched from autostart, the working directory is System32).
- [x] Updater: a failed install retries hourly with a full re-download (no backoff).
- [x] Background update download/install failure is now shown in About (v0.1.3).
- [x] Tray: "Install Hikae X.Y.Z" gives no visible feedback during the download or on failure. Consider opening About.
- [ ] `refresh_tooltip` now also rebuilds the menu on every check and hotkey change. Rename it, or only call `set_menu` when the label changes.
- [ ] The `open_settings` command never returns Err when the Settings window can't be built, so the popup hides anyway (Ruling R2 covers only IPC failure).
- [ ] v0.1.2 T2 minors: the gear's tile background vs the flat chips (fixed in v0.1.3); no test for `openSettings` rejecting; the viewer Ctrl+, test asserts only `viewerOpen`; footer fit with 4 hints at minimum width is unmeasured.
- [ ] Log the WebView2 memory-target warning once, not on every show/hide, on runtimes without `ICoreWebView2_19`.
- [ ] Blur-path race can leave the visible popup at the Low memory target (performance hint only).
- [ ] Replace the `profile_paths(Some(d), d, d)` dummy-argument call with an `override_paths(dir)` helper.
- [ ] Add "capture → stored ≤ 50 ms" (spec §9) to the QA measurements.
- [x] `png_dimensions` returns `Some((0, N))`, so `TooLarge` blocks the DIB fallback next to a malformed PNG (`imaging.rs`, `check_block` in `clipboard/read.rs`). Make zero sizes `None`.
- [ ] The gate precedence test checks rules one at a time; `privacy::decide` checks pause first (gate test in `ingest.rs`). Add a test with several rules matching at once.
- [ ] The `clipboard_win` huge-header tests cannot tell header rejection from decode failure (`tests/clipboard_win.rs`).
- [ ] `read_dword` copies the whole privacy-flag block (`clipboard/formats.rs`); read 4 bytes in place.
- [ ] The DIB-only 8K path peaks at about 3 copies (DIB + BMP + RGBA) in `decode_dib`.
- [ ] The startup prune thread is unnamed and its `JoinHandle` is dropped (`lib.rs`).
- [ ] Search: the report wording should read "nothing dropped at 1000"; the `search.rs` comment says 0.5-1.9 s (measured 0.42-1.9 s); the skewed perf corpus has no OCR rows; ranking above 1000 matches is approximate by design (R8).
- [ ] Migration: a restore error masks the migration error (`store/migrations.rs`); migrating is untimed on large histories and needs about 4x transient disk (add `wal_checkpoint(TRUNCATE)` after migrating); `INDEXED BY idx_items_frecency` hard-fails if a future migration drops the index (`store/search.rs`).
- [ ] Link rules: standard base64 tokens containing `+` or `/` slip past the opaque-token check (`detect.rs`).
- [ ] Panic hook: `log::error!` inside the hook could block on the logger lock, and panics before the logger exists go unrecorded (`lib.rs`).
- [x] Paste target: the desktop windows `Progman` / `WorkerW` are still accepted (`paste.rs`).
- [ ] Popup: no tests for Enter / Ctrl+N with empty fresh results or N > rows; typing after Enter during the settle uses the Enter-time query; `fresh = true` default parameter in `useKeyboard`; no timeout on `settle()`; a blank list (no message) after a failed refresh; Ctrl+1-9 waits `setTimeout(0)` for row hints (assumes passive effects have flushed).
- [ ] Preview: the `large_code_renders_plain` inputs assertion is weak; no test for over-cap or malformed JSON.
- [ ] Search tests: no test asserts a board-scoped *text* search excludes non-board items (the scope test was reworked to unboosted links; only the empty-query board case remains at `store_search.rs:126`).
- [ ] Settings: `can_save = false` lasts the whole session (the file is not re-read once a lock clears), and `SettingsState::persist` returns `Ok` while saving is blocked, so only `update_settings` reports it; the drag spot, welcome choices, `last_vacuum` and `last_update_check` are dropped silently (`settings.rs:94`).
- [x] Flaky test (fixed in v0.1.4, X3): `store_open::fresh_db_is_latest_with_pinned_board` failed once (2026-12-05) at `tests/common/mod.rs:13` (`Store::open(...).unwrap()` on a fresh temp dir), then passed on every re-run. Probably a transient Windows file lock (antivirus or indexer) on the new db file; capture the error text next time it fails.
- [x] Grab (fixed in v0.1.4, X1): `close` bumps `GENERATION` before taking the session lock, so a `finish` that grabs the lock in between could still copy after Esc; `finish_cleanup`'s `current()` check and `close()` aren't atomic either. Microsecond windows. Fix: bump the generation and take the session under one lock guard (`grab.rs` `close`).

## From the v0.1.1 image-viewer review (deferred)

- [x] Viewer: flipping while zoomed paints the new image at the old zoom and pan for a frame, then animates to fit; the reset is a `useEffect` on `item.id` (`viewer/ZoomLayer.tsx:48`). Reset in a layout effect or key the view by item.
- [x] Viewer: panning is unclamped, so a zoomed image can be dragged fully out of view (`viewer/ZoomLayer.tsx:111`).
- [ ] Popup drag: a drop followed by Space within the 350 ms settle is not saved at all, since viewer mode wins (`popup.rs:119` `DRAG_SETTLE`, `store_captured`).
- [ ] Pause: a superseded timed-pause thread sleeps out its current chunk (up to an hour) before it notices the newer generation and exits (`tray.rs:278-287`).
- [ ] Capabilities: `core:window:allow-start-dragging` is granted to every window, Settings and Welcome included, through the shared default capability (`capabilities/default.json`). Give the popup its own capability.
- [x] OCR: word boxes are scaled back with the width ratio only, so the y axis can be off by the downscale rounding (`ocr.rs:87`). Scale x/w and y/h separately.
- [x] OCR backfill: a re-scan that finds no text overwrites the old OCR text with an empty one, removing it from search (`ocr.rs` `backfill_step_with`, `store/boards.rs:173` `set_ocr`). Keep the old text when the new one is empty.
- [ ] v0.1.3 part 2 minors (deferred): a secondary overlay that never loads isn't caught by the watchdog; `focus_lost` from a closing page could hit a new session; `isClick` is measured in CSS px; no tests for the generation, watchdog or blur paths; the `CreateCompatibleDC` result is unchecked; the negative-origin test only documents behaviour; an OCR error maps to "No text found"; "Copied N words" still shows when the clipboard write failed (fixed in v0.1.4, X2); missing tests for the image-note paths.

## From v0.1.5 (Y1–Y5 done in v0.1.5)

- [x] Y1 trailing-newline link dedupe, Y2 stray `&` after cleaning, Y3 PGP private key detection, Y4 viewer text panel by keyboard, Y5 secret links findable by page title: all fixed in v0.1.5.

## From the v0.1.5 final review (fixed in v0.1.5)

- [x] Collect: pieces that together make a secret (a private key copied in two halves) are now masked like a captured secret, and the next piece starts a new collect item; a secret item is never appended to; an absorbed secret duplicate keeps its mark; the combined-seed item is checked the same way.
- [x] `collect_status` and `set_collect` run off the UI thread.
- [x] Queue: an item deleted (or an expired secret) before its turn is skipped, and "N of M" still counts the original picks.
- [x] Collect UI: the singular-piece test now waits for the mount-time status.

## Deferred from v0.1.5

- [ ] FTS MATCH search path has no explicit secret filter (harmless today: every secret's FTS columns are empty).
- [x] Viewer text list: Home/End jump to the first/last row (tools batch, Z2).
- [x] Viewer text list: the per-line copy buttons are mouse-only.
- [ ] Quick paste: the skip when Hikae is in front returns a ClipboardOnly outcome.
- [ ] Collect:
  - an adopted item added to a board mid-session keeps being appended to;
  - a copied board position may tie;
  - a combined seed item keeps no link or colour metadata.
- [ ] Collect UI: no collect indicator inside the image viewer.
- [ ] Queue:
  - a second Ctrl+V during a re-arm can repeat an item;
  - [x] a busy clipboard on the very first arm fails the start (tools batch, Z1: retried like a re-arm);
  - no test for the `start_paste_queue` failure note.
- [ ] Multi-select: Ctrl+Space is swallowed in every zone.
- [x] Multi-select: no `file` kind exists for the Paste all check (share batch, W4: file items paste their paths in Paste all; the queue pastes them as files).
- [ ] Y1–Y3 test gaps: no `pgp(201)` or mid-document PGP tests; no test for a fragment-only removal combined with `&&`.
- [x] `store_open` test flake (seen once in v0.1.5): `fresh_db_is_latest_with_pinned_board` failed with a SQLCipher "PRAGMA key" error on a fresh temp DB. Fixed in the tools batch (Z4): `temp_store()` retries any error, on a fresh dir each time.
- [ ] `stop_paste_queue` can block briefly while a re-arm is running (bounded).
- [x] Dedupe cleanup pass holds the store lock while hashing a batch (up to 500 texts × 1 MB); add a byte budget per batch.

## Deferred from the share batch
- [ ] Files: a queue whose file items are all missing arms CF_HDROP with no path fallback; Explorer reports the error.
- [ ] Files: Show in Explorer and paste still check UNC paths (user clicks); the "missing" check of a removable drive calls GetDriveTypeW on an empty drive.
- [ ] Files: reject control characters (U+0000–001F) in CF_HDROP names.
- [ ] Files: `qr_svg` and `copy_ocr_text` use the probing `item_detail` (local paths only; the UI never offers them for files).
- [ ] QR: rqrr's grid detection has no time bound on finder-like screenshots (it runs in the background, once per image).
- [ ] QR: the viewer's QR button has no `aria-pressed`; the QR line's 200-character cut can split a surrogate pair.
- [ ] QR: no test that Ctrl+Q is refused on a masked secret.
- [ ] Snippets: `{clipboard}` repeated in a snippet with a multi-MB clipboard has no output cap (cap at `MAX_TEXT_BYTES`).
- [ ] Snippets: a snippet's payload is decrypted twice when it uses `{clipboard}`; every paste formats the date and time even when unused.
- [ ] Snippets: `paste_item` reads the paste target after `finish_paste` (the foreground check before the presses still guards it).
- [ ] Logs: older lines still print Win32/tauri error text (`ocr.rs` image read, `paste.rs` `record_use`, `hide_popup_now`); `Preview.tsx` logs the raw `itemDetail` error.
- [ ] Viewer: arrow keys while a line's copy button is focused can flip images.
- [ ] Tidy: the `'snippets_board'` key is a repeated literal; the V5 comment overstates idempotency.
