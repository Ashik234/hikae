# Bug-fix backlog (from the v1 final review)

The whole-branch review of v1 (2026-12-02) found no critical issues. It verdicted the branch "ready to merge with fixes". These fixes are planned for a separate bug-fix branch. Tick each item when it is fixed, tested and reviewed. Delete this file when everything under "Must fix" is ticked.

## Starting point

- Branch `fix/final-review-wip` (commit 93a8e93) holds an **interrupted, unreviewed** first attempt at B1, B5, B6 and B7:
  - Header-first image size guard and a single decode (new `src-tauri/src/imaging.rs`).
  - Self-write recheck at ingest.
  - Privacy decision made before copying.
  - Checked arithmetic in `decode_dib`.

  Lib tests were green when it stopped. The ignored Win32 tests were half-written. Either branch from it and finish it, or start clean from the v1 branch and use it as reference.
- The spec `docs/superpowers/specs/2026-12-01-hikae-design.md` is binding.
- Build with cargo from PowerShell, never Git Bash (see README).
- For any app launch, use an absolute temp `HIKAE_PROFILE_DIR`. Do not open the welcome window while testing: closing it writes the real `HKCU\...\Run\Hikae` startup entry.

## Must fix

### Clipboard and ingest

- [ ] **B1. Capture 4K/8K screenshots.** Today the 25 MB limit is checked on decoded RGBA, so every 4K screenshot (33 MB) is silently skipped. Screenshots are a primary use case.
  - Read width and height from the PNG IHDR or DIB header **before** copying the clipboard block.
  - Reject only when RGBA would exceed 256 MiB, and fall back to text if text is present. 8K (133 MB) is accepted.
  - Set `image::Limits` explicitly on every decode: `clipboard/read.rs`, `clipboard/write.rs`, `store/items.rs`, `ocr.rs`.
  - Decode once. Compute the content hash and the thumbnail from the RGBA ingest already holds, outside the store lock (see B3). Today one image is decoded three times, about 400–500 MB transient at 8K.
  - Apply the 25 MB cap to the **encoded PNG**.
  - Use usize/checked arithmetic in `encode_dib` (`write.rs:83` is u32 today).
  - Tests:
    - A 4K image is stored.
    - The size helper rejects images over 256 MiB from dimensions alone.
    - An encoded PNG over 25 MB is skipped.
  - Update spec §6.1, `docs/QA.md` and the README wording.
- [ ] **B5. Hikae's own paste is re-ingested when ingest lags.** The watcher compares sequence numbers when it receives the message; ingest reads the clipboard later. A paste from Hikae during a slow screenshot encode is stored as a new copy and reorders history. The spec says "Pasting does not reorder history".
  - Fix: skip in the ingest loop when `clip.sequence == LAST_SELF_WRITE_SEQ` (`lib.rs:65-79`, `read.rs:30/48`).
  - Also record the self-write sequence when a write fails part-way: add a drop guard in `write_formats`.
- [ ] **B6. Skipped or paused content is still copied into memory.** Call the privacy `decide()` with the flags, the owner process and the pause state **while the clipboard is open, before** copying text or image bytes (`read.rs:26-46`, `lib.rs:66-79`).
- [ ] **B7. `decode_dib` uses unchecked arithmetic on untrusted clipboard data** (`read.rs:96-104`). Debug builds panic and release builds wrap. Release is `panic = "abort"`, so any panic kills the app. Use checked ops and add hostile-header tests: huge or zero dimensions, bit-count mismatch, truncated buffer.

### Store, search and commands

- [ ] **B2. Search ≤ 50 ms p95 at 10k items (release).**
  - Measured today:
    - 113–120 ms for terms found in about 20% of items.
    - 60–68 ms for 1–2 character queries.
    - At the default 1000 items, every query takes ≤ 12 ms.
  - FTS path (`store/search.rs:127-175`): `ORDER BY bm25 LIMIT 5000` matches and sorts every hit, then runs a second query with a per-id `EXISTS`.
    - Try `ORDER BY rowid DESC LIMIT ~500–1000`; FTS5 walks that order lazily.
    - Add a small second MATCH restricted to boosted items: board items, and pasted items (frecency > 0 after B4).
  - LIKE path: run `LIKE` on `items.text` with LEFT JOINs to `link_meta.title` and `ocr.text`, ordered by `last_copied_at DESC LIMIT n`. Merge boosted items in from a separate query.
  - Measure each phase first.
  - Add an ignored release perf test with a skewed vocabulary plus 1–2 character queries.
  - Make release-only perf tests skip under `debug_assertions`, so the README's `-- --ignored --test-threads=1` command passes.
  - Update the `docs/QA.md` §9 verdict with the real post-fix numbers, without softening them.
- [ ] **B3. The UI thread blocks on the store lock.** Non-async Tauri commands run on the main thread. Meanwhile, background work holds the store mutex for a long time:
  - thumbnail creation inside the insert transaction
  - the weekly VACUUM
  - `clear_history`
  - slow searches

  While the main thread waits, all windows, the tray and the hotkey freeze, for example when you copy a screenshot and open the popup straight away.
  - Make the store-touching commands async (`#[tauri::command(async)]`): `search_items`, `frequent_items`, `item_detail`, `list_boards`, the board commands, `delete_item`, `clear_history` and `copy_ocr_text`.
  - Create thumbnails and hashes before `conn.lock()`.
- [ ] **B4. Copies change frecency; the spec says only pastes count** (spec §6.7). `items.rs:236-240` bumps frecency on a dedup copy, and new items start at 1.0.
  - Insert new items with `frecency = 0` and `frecency_updated_at = NULL`.
  - A dedup copy updates only `last_copied_at`.
  - Add tests.
- [ ] **B12. Schema downgrade guard.** When `user_version > LATEST`, refuse to open: show a clear error and make no writes (`store/mod.rs:71`). This must ship in the first public release.
- [ ] **B13. Settings must fall back to defaults only on NotFound** (`settings.rs:101-104`). Any other read error keeps the file and must not save over it. Today a transient lock silently resets the user's ignore list.

### Popup (frontend)

- [ ] **B9. Enter and Ctrl+1–9 act on stale results.** `setQuery` resets the selection immediately, but the list updates only after the debounce, the IPC call and the search. Typing "inv" and pressing Enter quickly pastes the previous top item.
  - The same happens on summon: `reset()` keeps the previous session's list.
  - Add a stale/pending flag. Enter and Ctrl+N should flush the debounce and await the latest refresh. `reset()` should clear the list or mark it stale.
  - Files: `store.ts:58-84`, `useKeyboard.ts:84-90,125-134`, `App.tsx:47-51`.
  - Add Vitest tests for both races.
- [ ] **B10. The preview syntax-highlights everything, with no size cap, on every render** (`Preview.tsx:17-23,57`). Pressing Space on a large log freezes the popup for seconds.
  - Render `text` as a plain `<pre>`.
  - Highlight only `code`/`json`, capped at about 100 KB or 2000 lines.
  - Wrap the highlighting in `useMemo`.

### Link previews

- [ ] **B11. Link secret rules miss tokens** (`linkmeta/rules.rs:30-37,50-55`). JWT-style path segments containing dots, and long opaque query values such as `?t=<40 chars>`, are still fetched. Fetching can consume magic-login or verification links.
  - Allow `.` in opaque segments of 32 characters or more.
  - Apply the opaque test to query values.
  - Test that normal links (GitHub, YouTube `?v=`) still fetch.

### Paste

- [ ] **B8. Paste is withheld when `SetForegroundWindow` fails but the target is already in the foreground** (`paste.rs:94-97`). Treat `GetForegroundWindow() == hwnd` as success.

### Hardening

- [ ] **B14. Content Security Policy.** `tauri.conf.json` has `csp: null`.
  - Add a strict CSP: `default-src 'self'`, the img protocol origin, IPC in `connect-src`, and styles as React needs them.
  - Smoke-launch the app to confirm the popup, thumbnails, settings and IPC still work.
- [ ] **B15. Set `busy_timeout` before the first query** (`store/mod.rs:64-68`). Today a locked DB fails at once.
- [ ] **B16. Panic hook.** Release is `panic = "abort"`. Add a hook that logs a content-free message (location and thread, never the payload).
- [ ] **B17. Paste target.** Record only foreign, non-shell windows: not Hikae's own windows and not the taskbar. When the foreground window is 0, set `None` instead of keeping the previous summon's target (`popup.rs:180-185`).

## Nice to have (deferred)

- [ ] The tray icon stays "paused" after a timed pause ends, until the next copy or summon. Fix with a one-shot thread that sleeps until the end time.
- [ ] The hidden popup refreshes on every copy (3 IPC calls). Refreshing on `popup-shown` is enough once B9 lands.
- [ ] Key recovery runs on any DPAPI failure, transient ones included, and runs automatically; the spec says Hikae "offers" a fresh start. Retry once first.
- [ ] Set `PRAGMA secure_delete = ON`.
- [ ] The img protocol spawns one OS thread per request; use `spawn_blocking`.
- [ ] Reject a relative or invalid `HIKAE_PROFILE_DIR` (when launched from autostart, the working directory is System32).
- [ ] Log the WebView2 memory-target warning once, not on every show/hide, on runtimes without `ICoreWebView2_19`.
- [ ] Blur-path race can leave the visible popup at the Low memory target (performance hint only).
- [ ] Replace the `profile_paths(Some(d), d, d)` dummy-argument call with an `override_paths(dir)` helper.
- [ ] Add "capture → stored ≤ 50 ms" (spec §9) to the QA measurements.
