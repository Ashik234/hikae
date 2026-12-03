# Hikae v1 Bug Fixes Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Clear every "Must fix" item (B1–B17) in `docs/BUGFIX-BACKLOG.md` on branch `fix/v1-bugfixes`.

**Architecture:** Fixes stay inside the existing module layout. Image work is decoded once, in ingest and outside the store lock (`imaging.rs` + `PreparedItem`). Store-touching Tauri commands become async so they never run on the main thread. Search gets bounded candidate queries. The frontend gets a pending-refresh guard so keyboard actions use fresh results.

**Tech Stack:** Tauri 2, Rust (rusqlite/SQLCipher, image, windows), React + TypeScript + Zustand, Vitest.

**Spec:** `docs/superpowers/specs/2026-12-01-hikae-design.md` (binding). Item details: `docs/BUGFIX-BACKLOG.md`.

**Starting point:** commit `03cc23f` (the cherry-picked WIP) already contains **unreviewed** work:
- `src-tauri/src/imaging.rs`: `MAX_DECODED_RGBA_BYTES`, `rgba_size_ok`, `decode_limited`, `decode_png`, `png_dimensions`, `dib_dimensions`.
- `clipboard/read.rs`: `ClipHeader`, `ReadOutcome`, `read_clipboard_gated`, plus hostile-DIB tests.
- `ingest.rs`: `gate()`, `MAX_IMAGE_PNG_BYTES`, `image_item`, `ingest_capped`.
- `store/items.rs`: `PreparedItem`, `NewItem::prepare` / `prepare_with_rgba`, `Store::insert_prepared`. Frecency now starts at 0 and copies only touch `last_copied_at`.
- `clipboard/write.rs`: a drop guard that records the sequence on a partial write.

Rust tests were green at `03cc23f`. Task 1 finishes and proves this work; it does not rewrite it.

## Global Constraints

- Windows 10 (19045) and Windows 11, x64. No clipboard polling. No idle timer more often than once a minute.
- Clipboard content is never logged, and never sent to the network except link URLs under spec §6.6.
- Never copy code from Ditto, CopyQ, Cubby (GPL) or Recopy (PolyForm Noncommercial).
- Builds and tests run from **PowerShell** (Git Bash's msys perl breaks the vendored OpenSSL build).
- Tests that touch the clipboard are `#[ignore]` and run with `-- --ignored --test-threads=1`. Before running them, save the owner's clipboard text; restore it afterwards.
- Any app launch uses an absolute temp `HIKAE_PROFILE_DIR`. Never touch `%APPDATA%\Hikae`, `%LOCALAPPDATA%\Hikae` or `HKCU\...\Run`. Never open the welcome window (closing it writes the real Run key).
- Commits: Conventional Commits, ending with a `Co-Authored-By: Claude <model> <noreply@anthropic.com>` trailer naming the model that wrote the code. Never push. Git identity is set repo-locally (`Ashik234`); do not change it.
- New code is clippy-clean: `cargo clippy --manifest-path src-tauri/Cargo.toml`.
- Budgets (spec §9):
  - Popup ≤ 100 ms after the hotkey.
  - Search ≤ 50 ms per keystroke at 10k items.
  - Idle CPU ≈ 0%; idle memory ≤ 150 MB.
- Image limits (Ruling R29):
  - Encoded PNG ≤ 25 MB (26 214 400 bytes).
  - Decoded RGBA ≤ 256 MiB (268 435 456 bytes), checked from header dimensions before any copy or decode.
- Frecency (spec §6.7): 7-day half-life. Only pastes from Hikae count; copies never change it.

## Review Focus

1. **Lying image header.** An app puts a PNG whose IHDR claims 100 000 × 100 000 on the clipboard. Expected: rejected from the header, no large allocation, no panic (Task 1).
2. **Paste during a slow ingest.** The user pastes a Hikae item while a 4K screenshot is still being ingested. Expected: history order is unchanged and the paste is not stored as a new copy (Task 1).
3. **Settings file briefly locked** by antivirus or a sync client at start-up. Expected: the user's ignore list is not reset or overwritten (Task 2).
4. **Database written by a newer Hikae** opened by an older one, for example after a rollback. Expected: it refuses to open, the database file stays untouched, and recovery does **not** set the file aside (Task 2).
5. **Type and press Enter within 50 ms** at 10k items. Expected: the item pasted is the top result for the typed query, never the previous list's top (Task 7).

---

### Task 1: Finish and prove the clipboard/ingest fixes (B1, B4, B5, B6, B7)

**Files:**
- Modify (finish/verify):
  - `src-tauri/src/imaging.rs`
  - `src-tauri/src/clipboard/{read,write,formats,mod}.rs`
  - `src-tauri/src/ingest.rs`
  - `src-tauri/src/lib.rs`
  - `src-tauri/src/ocr.rs`
  - `src-tauri/src/store/items.rs`
- Test:
  - `src-tauri/tests/clipboard_win.rs`
  - `src-tauri/tests/store_items.rs`
  - unit tests in the files above
- Docs:
  - spec §6.1 (image limit wording)
  - `docs/QA.md` (image items, 4K/8K check)
  - `README.md` (screenshot wording and limits)

**Interfaces:**
- Produces, for later tasks:
  - `NewItem::prepare(self) -> PreparedItem` and `NewItem::prepare_with_rgba(self, &RgbaImage) -> PreparedItem`. Both do the hash and thumbnail work without the lock.
  - `Store::insert_prepared(&self, PreparedItem, now_ms: i64) -> Result<InsertOutcome, StoreError>`.
  - `imaging::decode_limited(&[u8], ImageFormat) -> Option<RgbaImage>`. Every decode in the crate goes through `imaging`.

- [ ] **Step 1: Read the WIP diff (`git show 03cc23f`).** List each backlog acceptance point for B1, B4, B5, B6 and B7 as covered or missing in your report.
- [ ] **Step 2: Fill the test gaps.** Each of these tests must exist and pass (add the missing ones):
  - `imaging::size_guard_uses_dimensions_only`: `rgba_size_ok(8193, 8192)` is false; `rgba_size_ok(8192, 8192)` (exactly 256 MiB) and `rgba_size_ok(7680, 4320)` are true.
  - `ingest::stores_4k_screenshot`: 3840×2160 → `Stored { kind: Image }`.
  - `ingest::skips_image_whose_png_is_over_the_cap`: with a small cap passed to `ingest_capped`, noise → not stored.
  - `ingest::gate_skips_own_writes_then_applies_privacy_rules`: sequence == last self-write → `Gate::SelfWrite`; then the privacy flags, ignored app and pause apply, in that order.
  - `store_items::dedup_copy_does_not_change_frecency`: insert, insert the same content again → frecency stays 0, `last_copied_at` moves, `use_count` unchanged.
  - `store_items::new_item_frecency_is_zero`.
  - `store_items::paste_still_bumps_frecency`: `record_paste` → frecency 1.0.
  - `read::hostile_dib_headers_are_rejected_without_panicking`, covering: width/height `i32::MIN`, 0, 100 000; bit-count 32 with a 24-bit buffer; truncated pixels; `clr_used` overflow.
  - Ignored Win32 `clipboard_win::skipped_clip_is_not_copied`: set text together with `ExcludeClipboardContentFromMonitorProcessing` → `read_clipboard_gated` returns the skip outcome without ever producing text.
  - Ignored Win32 `clipboard_win::huge_png_header_rejected_before_copy`: a PNG whose IHDR claims 20 000 × 20 000 → no image in the result.
  - Ignored `write::partial_write_still_records_the_sequence`.
- [ ] **Step 3: Make every image decode go through `imaging`.** Check with `grep -rn "image::load_from_memory\|ImageReader" src-tauri/src`: no hits outside `imaging.rs`. Also check that `encode_dib` uses checked usize arithmetic.
- [ ] **Step 4: Run the suites.**
  - `cargo test --manifest-path src-tauri/Cargo.toml` passes.
  - `cargo test --manifest-path src-tauri/Cargo.toml -- --ignored --test-threads=1` passes, except the release-only perf test (Task 4 makes that one skip in debug).
  - Clippy is clean.
- [ ] **Step 5: Update the docs.**
  - Spec §6.1: "images over 25 MB as encoded PNG are skipped; images whose decoded size would exceed 256 MiB are rejected from their header".
  - `docs/QA.md` and `README.md`: screenshots including 4K and 8K are captured; state both limits.
- [ ] **Step 6: Commit.** `fix(ingest): capture 4K/8K screenshots, gate before copy, keep copies out of frecency`. Use explicit `git add` of the touched files.

### Task 2: Store and settings robustness (B12, B13, B15)

**Files:**
- Modify:
  - `src-tauri/src/store/mod.rs:61-97`
  - `src-tauri/src/settings.rs:101-120`
  - the callers of `settings::load` in `src-tauri/src/lib.rs` and `src-tauri/src/commands.rs`
- Test: `src-tauri/tests/store_open.rs`, unit tests in `settings.rs`

**Interfaces:**
- Produces:
  - `StoreError::NewerSchema { found: i64, supported: i64 }`.
  - `pub struct LoadedSettings { pub settings: Settings, pub can_save: bool }`.
  - `pub fn load(path: &Path) -> LoadedSettings`.

- [ ] **Step 1: Write the failing tests.**
  - `store_open::refuses_newer_schema`: create a DB, set `PRAGMA user_version = LATEST_VERSION + 1`, reopen → `Err(StoreError::NewerSchema { found: LATEST_VERSION + 1, supported: LATEST_VERSION })`. The file bytes are unchanged afterwards.
  - `store_open::recover_does_not_set_aside_newer_schema`: `open_or_recover` on that dir → the error propagates; `hikae.db` is still present and not renamed.
  - `settings::missing_file_gives_defaults_and_can_save`: `can_save == true`.
  - `settings::unreadable_file_keeps_file_and_cannot_save`. Simulate with a directory at the settings path, or a file held open with share mode 0 via `std::os::windows::fs::OpenOptionsExt::share_mode(0)`. Expect `can_save == false` and the original content still present after a load.
  - `settings::corrupt_json_is_renamed_to_bad_and_defaults_used`: `settings.json.bad` exists with the old bytes; `can_save == true`.
- [ ] **Step 2: Run them; they fail.** `cargo test --manifest-path src-tauri/Cargo.toml --test store_open` and `cargo test ... settings::`.
- [ ] **Step 3: Implement.**
  - `Store::open`: set `busy_timeout` in a `PRAGMA` **before** the first query. Check `user_version > LATEST_VERSION` → `NewerSchema`, before any migration or backup.
  - `open_or_recover`: only a wrong key or a corrupt file triggers set-aside; `NewerSchema` returns `Err`.
  - Start-up on `NewerSchema`: log at error level (no content), then show a native message box: "This history was created by a newer version of Hikae. Update Hikae to open it." Then exit.
  - `settings::load`:
    - NotFound → defaults, `can_save = true`.
    - Parse error → rename to `settings.json.bad`, defaults, `can_save = true`.
    - Any other IO error → defaults, `can_save = false`, warn log.
  - Callers skip `save` while `can_save` is false.
- [ ] **Step 4: Run the tests; they pass.** Full `cargo test`.
- [ ] **Step 5: Commit.** `fix(store): refuse newer schema, keep unreadable settings, set busy_timeout first`.

### Task 3: Store commands off the main thread (B3)

**Files:**
- Modify: `src-tauri/src/commands.rs:58-126, 277-280`, `src-tauri/src/lib.rs` (the vacuum and prune call sites, if they run on the main thread)
- Test: unit test in `commands.rs`

**Interfaces:**
- Produces: the same command names, arguments and return types (`src/api.ts` unchanged). The commands become `#[tauri::command(async)]`:
  - `search_items`, `frequent_items`, `item_detail`
  - `list_boards`, `create_board`, `rename_board`, `delete_board`, `reorder_boards`
  - `add_to_board`, `remove_from_board`
  - `delete_item`, `copy_ocr_text`, `clear_history`

- [ ] **Step 1: No new unit test.** The change is attribute-only, and the existing command and IPC tests stay the contract. Step 3 is the proof.
- [ ] **Step 2: Implement.**
  - Add `(async)` to each listed command. State stays `State<'_, Arc<Store>>`.
  - If a command needs main-thread work (for example the clipboard write in `copy_ocr_text`), keep that part on the existing clipboard path.
  - Check that `VACUUM` and prune run on a worker thread, never inside a command or the main thread.
- [ ] **Step 3: Check.**
  - `cargo test` and `npm test` pass.
  - Run the release exe on a temp profile seeded with `cargo run --example seed`. Copy a 4K image (from a script), then immediately run a search command through the popup. The popup must stay responsive; log timing, never content.
- [ ] **Step 4: Commit.** `fix(commands): run store commands off the main thread`.

### Task 4: Search ≤ 50 ms at 10k items (B2)

**Files:**
- Modify: `src-tauri/src/store/search.rs:12-14, 111-210`
- Test: `src-tauri/tests/store_search.rs`
- Docs: `docs/QA.md` (§9 verdict), `README.md` (test command)

**Interfaces:**
- Consumes: frecency is 0 for never-pasted items (Task 1). "Boosted" means a board item or `frecency > 0`.
- Produces: `Store::search(&self, q: &SearchQuery, now_ms: i64) -> Result<Vec<ItemSummary>, StoreError>`, with the signature unchanged.

- [ ] **Step 1: Measure.** Instrument the FTS and LIKE paths per phase (candidate query, rank query) in an ignored release test. Record the baseline in the report.
- [ ] **Step 2: Write the failing perf test.** `store_search::search_10k_skewed_under_50ms` (ignored), on a 10k corpus where one word is in 20% of items:
  - p95 ≤ 50 ms for that word;
  - p95 ≤ 50 ms for the 1-char and 2-char queries `"a"` and `"co"`;
  - p95 ≤ 50 ms for a rare word.

  Both perf tests start with `if cfg!(debug_assertions) { eprintln!("release-only perf test; skipped in debug"); return; }`.
- [ ] **Step 3: Run it in release; it fails.** `cargo test --manifest-path src-tauri/Cargo.toml --release --test store_search -- --ignored search_10k_skewed`.
- [ ] **Step 4: Implement.**
  - FTS path:
    - `SELECT rowid FROM items_fts WHERE items_fts MATCH ?1 ORDER BY rowid DESC LIMIT 1000`.
    - Plus the boosted rowids that match: `MATCH ?1 AND rowid IN (board items ∪ frecency>0)`.
    - Then compute bm25, recency and boost ranking on that union only.
  - LIKE path (query < 3 chars):
    - `items.text LIKE` with LEFT JOINs to `link_meta.title` and `ocr.text`, `ORDER BY last_copied_at DESC LIMIT limit`.
    - Union with the boosted items that match.
  - Lower `CANDIDATE_LIMIT` and `LIKE_SCAN_LIMIT` to match.
  - All existing `store_search` ranking and scope tests stay green. They are the contract for result order.
- [ ] **Step 5: Run the perf tests in release; they pass.** Then run the full `cargo test` (debug) and the ignored suite in debug: the perf tests print "skipped".
- [ ] **Step 6: Update the docs.**
  - `docs/QA.md` §9 verdict: the real measured numbers at 10k, unsoftened.
  - README: the `--ignored` command note, and that the perf tests need `--release`.
- [ ] **Step 7: Commit.** `perf(search): bounded candidates keep 10k searches under 50 ms`.

### Task 5: Link secret rules (B11)

**Files:**
- Modify: `src-tauri/src/linkmeta/rules.rs:30-55`
- Test: unit tests in `rules.rs`

**Interfaces:**
- Produces: `url_allowed` keeps its signature.

- [ ] **Step 1: Write the failing tests.**
  - Not allowed:
    - `https://example.com/verify/eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.dozjgNryP4J3jVmNHl0w5N_XgL0n3I9PlFUP0THsR8U`
    - `https://example.com/login?t=Zm9vYmFyYmF6cXV4cXV1eHF1dXhxdXV4cXV1eHF1dXg` (40+ chars, opaque)
  - Allowed:
    - `https://github.com/tauri-apps/tauri`
    - `https://www.youtube.com/watch?v=dQw4w9WgXcQ`
    - `https://en.wikipedia.org/wiki/Clipboard_(computing)`
    - `https://example.com/blog/2026/12/my-post-title.html`
- [ ] **Step 2: Run them; they fail.** `cargo test --manifest-path src-tauri/Cargo.toml rules::`.
- [ ] **Step 3: Implement.**
  - `is_opaque_segment` accepts `.` for segments ≥ 32 chars, and still requires a mix of letters and digits with no word separators.
  - Apply `is_opaque_segment` to every query value.
- [ ] **Step 4: Run them; they pass.**
- [ ] **Step 5: Commit.** `fix(linkmeta): skip dotted tokens and opaque query values`.

### Task 6: Paste and crash hardening (B8, B16, B17)

**Files:**
- Modify:
  - `src-tauri/src/paste.rs:94-97`
  - `src-tauri/src/popup.rs:180-185`
  - `src-tauri/src/lib.rs` (panic hook at the start of `run()`)
- Test: unit tests in `popup.rs` and `lib.rs`

**Interfaces:**
- Produces: `pub fn is_foreign_target(hwnd: isize, own_pid: u32, class_name: &str, window_pid: u32) -> bool` in `popup.rs`. It is a pure function and is tested.

- [ ] **Step 1: Write the failing tests.**
  - `popup::rejects_shell_and_own_windows`:
    - class `Shell_TrayWnd` → false
    - class `Shell_SecondaryTrayWnd` → false
    - `window_pid == own_pid` → false
    - hwnd 0 → false
    - a normal class from another pid → true
  - `lib::panic_message_has_no_payload`: `format_panic(&PanicHookInfo)`, tested via a helper that takes location and thread name, gives `"panic at src/x.rs:1 on thread ingest"` and never contains the payload string.
- [ ] **Step 2: Run them; they fail.**
- [ ] **Step 3: Implement.**
  - Summon records the target only when `is_foreign_target` holds; otherwise it stores `None`.
  - `paste.rs`: success when `SetForegroundWindow(hwnd)` succeeds **or** `GetForegroundWindow() == hwnd`.
  - `std::panic::set_hook` logs `format_panic` at error level. Release stays `panic = "abort"`.
- [ ] **Step 4: Run them; they pass.** Then run the ignored `paste_win` test.
- [ ] **Step 5: Commit.** `fix(paste): foreign-only paste target, foreground fallback, content-free panic log`.

### Task 7: Keyboard actions wait for fresh results (B9)

**Files:**
- Modify:
  - `src/store.ts:52-100`
  - `src/popup/useKeyboard.ts:84-90, 125-134`
  - `src/App.tsx:47-51`
- Test: `src/popup/__tests__/` (alongside the existing popup tests)

**Interfaces:**
- Produces, on `PopupState`:
  - `pending: boolean`
  - `settle(): Promise<void>`: flushes the debounce timer and awaits the latest refresh.
  - `reset()` clears `items` and sets `pending = true` until the summon refresh lands.

- [ ] **Step 1: Write the failing tests** with fake timers and a deferred `mockIPC` search.
  - `enter_after_fast_typing_pastes_fresh_top`: list `[A, B]`; type "inv"; press Enter before the debounce. The search for "inv" resolves `[C]` → `paste_item` called with C's id, never A's.
  - `ctrl_digit_waits_for_refresh`: same race with Ctrl+1 → C.
  - `summon_does_not_paste_previous_session_result`: `reset()`, then Enter before the refresh resolves → paste waits and uses the new top.
  - `stale_refresh_is_ignored`: two overlapping refreshes, the older one resolving last → state shows the newer one's results.
- [ ] **Step 2: Run them; they fail.** `npm test -- src/popup`.
- [ ] **Step 3: Implement.** Enter and Ctrl+N call `await settle()`, then resolve the target from the current `items` and `selected`.
- [ ] **Step 4: Run them; they pass.** Then the full `npm test`.
- [ ] **Step 5: Commit.** `fix(popup): resolve Enter and Ctrl+N against fresh results`.

### Task 8: Preview highlighting bounded (B10)

**Files:**
- Modify: `src/popup/Preview.tsx:17-60`, `src/lib/highlight.ts`
- Test: `src/popup/__tests__/` preview tests

**Interfaces:**
- Produces: `export const HIGHLIGHT_MAX_BYTES = 100 * 1024; export const HIGHLIGHT_MAX_LINES = 2000;` in `src/lib/highlight.ts`.

- [ ] **Step 1: Write the failing tests.**
  - `text_item_renders_plain_pre`: a `text` item → `<pre>` with no `hljs` class spans.
  - `large_code_renders_plain`: a `code` item over `HIGHLIGHT_MAX_BYTES` → no `hljs` spans.
  - `small_code_is_highlighted`.
  - `highlight_not_rerun_for_same_text`: spy on the highlight function; re-render with a new item object but identical text → called once.
- [ ] **Step 2: Run them; they fail.**
- [ ] **Step 3: Implement.** Highlight only `code` and `json` under both caps, memoized on `[kind, text]`.
- [ ] **Step 4: Run them; they pass.** Then the full `npm test`.
- [ ] **Step 5: Commit.** `fix(preview): highlight only code/json, capped and memoized`.

### Task 9: Content Security Policy, smoke test, backlog cleared (B14)

**Files:**
- Modify:
  - `src-tauri/tauri.conf.json:30`
  - `docs/BUGFIX-BACKLOG.md`
  - `docs/QA.md` (add the "capture → stored" measurement line)

**Interfaces:** none.

- [ ] **Step 1: Find the image protocol's real origin on Windows.** Check how the frontend builds thumbnail URLs (`grep -rn "img.localhost\|convertFileSrc\|img://" src`).
- [ ] **Step 2: Set the CSP.**
  - `default-src 'self'`
  - `img-src 'self' <img origin> data:`
  - `style-src 'self' 'unsafe-inline'` (React style attributes)
  - `connect-src 'self' ipc: http://ipc.localhost`
  - `script-src 'self'`
- [ ] **Step 3: Smoke-test the release build.**
  - Build: `npm run tauri build -- --no-bundle`.
  - Launch with an absolute temp `HIKAE_PROFILE_DIR` seeded by `cargo run --example seed`.
  - Summon the popup by sending the hotkey from a script, or via the second-launch path.
  - Confirm thumbnails, link favicons, search and preview render, and that Settings opens. Take screenshots into scratch, not the repo.
  - Check `Hikae.log` and the WebView2 console (if reachable) for CSP violations.
  - Stop every process you started.
- [ ] **Step 4: Clear the backlog.** In `docs/BUGFIX-BACKLOG.md`:
  - Delete the "Starting point" and "Must fix" sections.
  - Keep only the "Nice to have (deferred)" list.
  - Rewrite the intro to one line: v1 must-fix items B1–B17 were cleared on `fix/v1-bugfixes`; what remains is deferred.
- [ ] **Step 5: Commit.** `fix(security): add strict CSP; docs: clear v1 bug-fix backlog`.
