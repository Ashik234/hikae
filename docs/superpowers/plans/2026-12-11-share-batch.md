# Share batch Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add copied files (I17), QR codes shown and read (I9), snippets with placeholders (I5), and backlog fixes W1–W4 to Hikae.

**Architecture:** Rust owns everything that touches the clipboard, the store and keystrokes. It adds four small modules: `files.rs` (path-list helpers), `qr.rs` (make and scan QR codes), `snippet.rs` (placeholder expansion, locale date and time), plus a V5 migration (the `ocr.qr` column and the Snippets system board, recorded in `app_state`). `Payload::Files` is matched wherever `Payload` is. The queue and plain writes share `payload_formats`. React/TS gets a Files chip and card, file and QR previews, the QR toggle, placeholder highlighting, and board helpers that tell Pinned and Snippets apart.

**Tech Stack:** Tauri 2, Rust (rusqlite/SQLCipher, `windows` 0.101), React 18 + TS + zustand, Vitest. New crates: `qrcode`, `rqrr`, `unicode-segmentation`.

**Spec:** `docs/superpowers/specs/2026-12-11-share-batch-design.md`. Its section "Details settled after the builder check" overrides anything earlier in it.

## Global Constraints

Copied verbatim from the spec:
- Do NOT copy code from Ditto or CopyQ (GPL) or Recopy (PolyForm Noncommercial). New crates must be MIT and/or Apache-2.0.
- Privacy rules unchanged: skip content flagged `ExcludeClipboardContentFromMonitorProcessing`, `CanIncludeInClipboardHistory=0` or "Clipboard Viewer Ignore"; never log clipboard content, paths, QR text or snippet text (counts and kinds only).
- No real-format fake tokens in source (build with `concat!`/`format!`).
- No version bump.
- Windows 10/11.

New crates and their licences. Before committing a task that adds a crate, read `license` in `~/.cargo/registry/src/*/<crate>-<version>/Cargo.toml`. Stop if it is not MIT and/or Apache-2.0.
- `unicode-segmentation = "1.13.3"`: already in `Cargo.lock` as a transitive dependency. **Checked:** its registry `Cargo.toml` says `license = "MIT OR Apache-2.0"`.
- `qrcode`: newest 0.14.x, `default-features = false, features = ["svg"]`. **Must be checked:** it is not in the local registry. Its crates.io licence is expected to be MIT OR Apache-2.0.
- `rqrr`: newest 0.x, `default-features = false` (drops its `image` integration). Use `PreparedImage::prepare_from_greyscale`. **Must be checked:** it is not in the local registry. Its licence is expected to be MIT OR Apache-2.0.
- The `windows` crate gains the feature `Win32_Globalization` (`GetDateFormatEx`, `GetTimeFormatEx`, `MultiByteToWideChar`). This is a feature, not a new crate.

Repo rules:
- Build and test from **PowerShell**, never Git Bash:
  - Rust, in `src-tauri`: `cargo test --no-fail-fast [filter | --test <file>]` and `cargo clippy --all-targets -- -D warnings`.
  - TS, in the repo root: `npx vitest run <files>`, `npm test` and `npx tsc --noEmit`.
- **Never run `#[ignore]`d tests** (no `--ignored`, no `--include-ignored`): they overwrite the real clipboard. A new test that touches the real clipboard or sends keys must be `#[ignore]` and listed in the QA section "Share batch owner checks" (Task 9).
- Never launch the app. Never touch `%APPDATA%\Hikae`, `%LOCALAPPDATA%\Hikae` or HKCU Run.
- Never write source files with PowerShell `Set-Content`/`Out-File`; use the editor tools.
- Version files (`package.json`, `package-lock.json`, `src-tauri/Cargo.toml` `version`, `tauri.conf.json`) keep their version.
- Commit at the end of every task, and never push. Every commit message ends with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Logs carry ids, counts, kinds and statuses only: never a path, QR text, snippet text or clipboard text. That also rules out logging a `StoreError` message on the new paths; log its kind (see `dedupe.rs` `error_kind`).

## Review Focus

1. **A copied file list with spaces, non-ASCII, emoji or UNC paths** (`C:\My Docs\report 2026.pdf`, `D:\データ\写真 1.png`, `\\srv\share\a b\c.txt`, `C:\x 👍🏽\y.txt`) comes back identical through CF_HDROP write → parse. Test in Task 3.
2. **`{cursor}` before emoji, combining marks or CRLF** (`x{cursor}é👍🏽\r\nb`) moves the caret by user-perceived characters: CRLF and a skin-toned emoji count as one each. Test in Task 8.
3. **Braces in a JSON snippet**: only `{{name}}` with a known name is an escape, so JSON such as `{"a":{"b":1}}` and `{"when": "{date}"}` keeps every brace (the date fills). Test in Task 8.
4. **An OCR rescan (new copy, backfill, or an empty re-read) after the QR text is stored** keeps the QR text searchable. Test in Task 7.
5. **V5 on a history that already has a user board called "snippets" (any case), or where Pinned was renamed "Snippets"**: the user board is adopted with its items and position, and the migration never fails on the UNIQUE name. Test in Task 2.

---

### Task 1: Fixes W1–W3

**Files:**
- Modify: `src-tauri/src/store/dedupe.rs` (`read_text_items` ~line 118, `dedupe_pass` ~line 56; add a `#[cfg(test)] mod tests`)
- Modify: `src-tauri/src/lib.rs` (`profile_override` ~line 232, `setup` ~line 245, `run` ~line 390, tests ~line 493)
- Modify: `src/popup/viewer/ImageViewer.tsx` (text list ~lines 186–240), `src/popup/useKeyboard.ts` (`handleViewerKey` Tab case ~line 213), `src/styles/viewer.css` (~line 184)
- Test: `src/popup/viewer/ImageViewer.test.tsx`
- Modify: `docs/BUGFIX-BACKLOG.md` (lines 11, 66, 81)

**Interfaces:**
- Produces: `const READ_BYTE_BUDGET: usize = 8 * 1024 * 1024` and `fn read_text_items(&self, batch: usize, byte_budget: usize) -> Result<(Vec<Read>, usize), StoreError>` (the items, and how many locked batches read rows). `dedupe_pass(batch, now_ms)` keeps its signature.
- Produces: `pub enum ProfileDir { Default, Override(PathBuf), Rejected(&'static str) }` and `pub fn check_profile_dir(raw: Option<OsString>) -> ProfileDir` in `lib.rs`.

- [ ] **Step 1 (W1): failing unit tests** in `store/dedupe.rs`. Seed with `insert_or_bump`.
  - `read_stops_a_batch_at_the_byte_budget`: 5 items of 4 bytes, `read_text_items(500, 8)` returns 5 items in 3 batches.
  - `a_row_over_the_budget_is_read_alone`: 3 items, budget 1, gives 3 batches. Every batch reads at least one row.
  - `row_cap_still_applies`: 5 items, `batch = 2`, budget `usize::MAX`, gives 3 batches.
- [ ] **Step 2:** run `cargo test --no-fail-fast store::dedupe` → FAIL.
- [ ] **Step 3:** implement:
  - Count the text bytes read before each hash.
  - End the batch after the row that brings the total to ≥ `byte_budget`. The next batch continues from that id (the keyset paging already there).
  - `dedupe_pass` passes `READ_BYTE_BUDGET`.
  - Run → PASS, and `cargo test --no-fail-fast --test store_dedupe` → PASS, unchanged.
- [ ] **Step 4 (W3): failing tests** in `lib.rs` tests (use `tempfile`):
  - `None` or an empty value → `Default`.
  - `"prof"` (relative) → `Rejected("not an absolute path")`.
  - An existing file → `Rejected("not a directory")`.
  - `<file>\sub` → `Rejected("cannot be created")`.
  - `<tempdir>\new\sub` → `Override(that path)`, and the directory now exists.
- [ ] **Step 5:** implement:
  - `run()` calls `check_profile_dir(std::env::var_os(PROFILE_DIR_ENV))`. Only `Override` feeds `profile_paths` and `WEBVIEW2_USER_DATA_FOLDER`.
  - `setup` logs `"{PROFILE_DIR_ENV} ignored ({reason}); using the normal profile"` as a warning once the logger exists, without the path.
  - Registry writes stay off whenever the variable was set, whether `Override` or `Rejected`: pass `!matches!(dir, ProfileDir::Default)` to `registry_writes_allowed`.
  - Run `cargo test --no-fail-fast profile` → PASS.
- [ ] **Step 6 (W2): failing tests** in `ImageViewer.test.tsx`. Open the viewer, press T, Tab into the list.
  - `tab_from_text_list_focuses_the_active_line_copy_button`: a second Tab focuses `.viewer-row.active .viewer-row-copy`.
  - `enter_on_line_copy_button_copies_the_line`: `copy_text` is invoked with that line's text, `paste_item` is not invoked, and the button reads "Copied".
  - `space_on_line_copy_button_copies_the_line`: same as Enter.
  - `shift_tab_from_copy_button_returns_to_the_list`.
  - `tab_from_copy_button_leaves_the_panel`: nothing in the panel has focus afterwards.
- [ ] **Step 7:** implement:
  - The copy buttons get `tabIndex={-1}`; focus is moved by the viewer's Tab handler.
  - Tab order is list → active line's copy button → out. Shift+Tab goes back.
  - The button's `onKeyDown` handles Enter and Space: `preventDefault`, `stopPropagation`, then copy.
  - `onListKey` returns early when `e.target !== e.currentTarget`.
  - CSS: `.viewer-row-copy:focus-visible { outline: 2px solid var(--accent); outline-offset: 1px; }`. The button stays visible (`opacity: 1`) while focused.
  - Run `npx vitest run src/popup/viewer` → PASS.
- [ ] **Step 8:** tick backlog lines 11 (profile dir), 66 (copy buttons) and 81 (dedupe byte budget). Run clippy, `npx tsc --noEmit`, the full `cargo test --no-fail-fast` and `npm test` → all clean. Commit `fix: byte budget for the dedupe pass, keyboard line copy in the viewer, reject a bad HIKAE_PROFILE_DIR`.

### Task 2: V5 migration, the Snippets board, `board_for`, and the Pinned audit — **judgment-heavy (migration)**

**Files:**
- Modify: `src-tauri/src/store/migrations.rs` (`LATEST_VERSION` line 3, `MIGRATIONS` line 6, add `V5`, tests)
- Modify: `src-tauri/src/model.rs` (`Board` ~line 91), `src-tauri/src/store/boards.rs` (`list_boards` 7–24, `create_board` 86–98, `rename_board` 100–106, `delete_board` 109–122), `src-tauri/src/quickpaste.rs` (`board_for` 23–28, tests 79–106)
- Test: `src-tauri/tests/store_open.rs`, `src-tauri/tests/store_boards.rs`
- Create: `src/lib/boards.ts`, `src/lib/boards.test.ts`
- Modify: `src/types.ts` (`Board`), `src/popup/BoardsRow.tsx` (5–6), `src/popup/ContextMenu.tsx` (57–58), `src/popup/useKeyboard.ts` (`pinToBoard` 114–125), `src/settings/General.tsx` (111–117), `src/settings/Boards.tsx` (Rename button 78–86)
- Test: `src/popup/ContextMenu.test.tsx`, `src/settings/Settings.test.tsx`

**Interfaces:**
- Produces V5, below. `app_state` key `snippets_board` holds the Snippets board id. Code always finds the board through this key, never by name.
- Produces: `Board.is_snippets: bool`, serialised `isSnippets`.
- Produces: `impl Store { pub fn snippets_board_id(&self) -> Result<Option<i64>, StoreError>; pub fn is_snippet(&self, id: i64) -> Result<bool, StoreError> }`. `is_snippet` is true only when the item is on the Snippets board and its kind is text, link, color, json or code. Images and files return false. A missing id returns false.
- Produces: `rename_board` refuses any system board with `StoreError::Invalid("a built-in board cannot be renamed")`. The `delete_board` message becomes `"a built-in board cannot be deleted"`.
- Produces (TS, `src/lib/boards.ts`):
  - `pinnedBoard(boards: Board[]): Board | undefined`: the system board with the lowest id.
  - `snippetsBoard(boards: Board[]): Board | undefined`: the board with `isSnippets`.
  - `orderedBoards(boards: Board[]): Board[]`: Pinned first, then everything else by `position`, then `id`.
  - `isSnippetItem(item: ItemSummary, boards: Board[]): boolean`: the item is on `snippetsBoard` and its kind is not `image` or `file`.

V5 (no table rebuild). Its logic is not determined by the tests alone, so here it is in full:
```sql
ALTER TABLE ocr ADD COLUMN qr TEXT NULL;
INSERT INTO app_state(key, value)
  SELECT 'snippets_board', min(id) FROM boards WHERE is_system = 0 AND name = 'Snippets' COLLATE NOCASE
  HAVING count(*) > 0;
INSERT INTO boards(name, position, is_system)
  SELECT CASE WHEN EXISTS (SELECT 1 FROM boards WHERE name = 'Snippets') THEN 'Snippets 2' ELSE 'Snippets' END,
         (SELECT COALESCE(MAX(position) + 1, 0) FROM boards), 1
  WHERE NOT EXISTS (SELECT 1 FROM app_state WHERE key = 'snippets_board');
INSERT OR IGNORE INTO app_state(key, value) VALUES ('snippets_board', last_insert_rowid());
UPDATE boards SET is_system = 1 WHERE id = (SELECT CAST(value AS INTEGER) FROM app_state WHERE key = 'snippets_board');
```
The `'Snippets 2'` branch exists because a Pinned board the user renamed to exactly "Snippets" would otherwise break the UNIQUE name. An adopted board keeps its own name and casing.

- [ ] **Step 1: failing Rust tests:**
  - `migrations.rs` `v4_to_v5_adds_snippets_board_and_qr_column`:
    - Setup: `migrate_to(0, 4)`, a user board Work at position 1, an `ocr` row.
    - After `migrate_to(4, 5)`: `user_version` 5; a new board "Snippets" with `is_system = 1` at position 2; `app_state.snippets_board` holds its id; the `ocr` row reads `qr IS NULL`; Work is unchanged; the foreign-key check is clean.
  - `v5_adopts_user_snippets_board` (Review Focus 5):
    - Setup: user boards `snippets` (id 3, position 2, holding one item) and `SNIPPETS` (id 4, position 3).
    - After V5: board 3 has `is_system = 1`, keeps the name `snippets`, position 2 and its item; `app_state` holds 3; board 4 is still a user board; there are 4 boards in total.
  - `v5_with_pinned_renamed_to_snippets_adds_snippets_2`: Pinned renamed to `Snippets` before V5 → the migration succeeds and the new system board is named `Snippets 2`.
  - `store_open.rs`:
    - `fresh_db_has_pinned_then_snippets`: `boards[0]` is Pinned (system, not snippets, position 0); `boards[1]` is Snippets (system, `is_snippets`, position 1).
    - `migration_v5_from_a_v4_file_takes_a_backup`:
      - Setup: `Store::open`, put an item on a user board, then take the file back to V4 with `ALTER TABLE ocr DROP COLUMN qr`, deleting the Snippets board and the `app_state` key, and `PRAGMA user_version = 4`.
      - Reopening gives version 5, `hikae.db.bak-v4` exists, a Snippets board exists, and the board item is intact.
    - Update `migration_v4_adds_copy_count`, which asserts version 4 and `LATEST_VERSION == 4`: assert `LATEST_VERSION` instead.
  - `store_boards.rs`:
    - `snippets_cannot_be_deleted_or_renamed`.
    - `pinned_cannot_be_renamed`.
    - `user_board_rename_still_works`.
    - `is_snippet_only_for_text_kinds_on_the_board`: a text item on Snippets → true; the same item only on Work → false; an image on Snippets → false; id 999 → false.
    - `pinned_id` finds `is_system && !is_snippets`.
  - `quickpaste.rs` `board_for_falls_back_to_pinned_by_lowest_id`:
    - Setup: boards `[Board { id: 7, is_system: true, is_snippets: true, position: 0 }, Board { id: 1, is_system: true, is_snippets: false, position: 3 }, Board { id: 4, is_system: false, position: 1 }]`.
    - `board_for(None, …) == Some(1)`, `board_for(Some(99), …) == Some(1)` and `board_for(Some(4), …) == Some(4)`.
- [ ] **Step 2:** run `cargo test --no-fail-fast migrations quickpaste` plus `--test store_open --test store_boards` → FAIL.
- [ ] **Step 3:** implement:
  - V5, and `LATEST_VERSION = 5`. The backup is the existing `.bak-v{version}` path in `Store::open`; no change is needed there.
  - `list_boards` reads `is_snippets` by comparing each id with `app_state.snippets_board`.
  - `board_for` falls back to `boards.iter().filter(|b| b.is_system).min_by_key(|b| b.id)`.
  - Fix the other tests that assume a single built-in board (board counts, `find(|b| b.is_system)`).
- [ ] **Step 4:** run → PASS; then the full `cargo test --no-fail-fast` and clippy → clean.
- [ ] **Step 5: failing TS tests:**
  - `boards.test.ts`: with Pinned (id 1, position 3), Snippets (id 2, position 0, `isSnippets`), Work (id 3, position 1) and Home (id 4, position 2):
    - `pinnedBoard` → id 1;
    - `snippetsBoard` → id 2;
    - `orderedBoards` ids → `[1, 2, 3, 4]`;
    - `isSnippetItem` is true for a text item with `boardIds: [2]` and false for an image with `boardIds: [2]`.
  - `ContextMenu.test.tsx` `pin_uses_pinned_not_snippets`: boards Snippets (id 2, position 0) and Pinned (id 1); an item on board 2 only shows "Pin"; choosing it calls `add_to_board` with `{ itemId, boardId: 1 }`.
  - `Settings.test.tsx`: the Boards section shows neither Rename nor Delete for Pinned and Snippets, and shows both for Work. The quick-paste board select defaults to Pinned when `quickPasteBoard` is null.
- [ ] **Step 6:** implement. This is the full audit of `isSystem` and "Pinned" in `src/`; these are the only uses:
  - `BoardsRow.tsx:6`: re-export `orderedBoards` from `lib/boards`, so `useKeyboard.ts:4` keeps working.
  - `ContextMenu.tsx:57` and `useKeyboard.ts:117`: use `pinnedBoard`.
  - `General.tsx:111–113`: `pinnedBoard` and `orderedBoards`.
  - `Boards.tsx:78–86`: hide Rename when `b.isSystem`. Delete is already hidden at line 105.
  - `types.ts`: add `isSnippets: boolean` to `Board`, plus every Board test fixture.
- [ ] **Step 7:** run `npx vitest run src/lib src/popup src/settings` → PASS; `npx tsc --noEmit` → clean.
- [ ] **Step 8:** commit `feat(boards): V5 migration with the Snippets system board and the ocr.qr column; quick paste and Pin keep using Pinned`.

### Task 3: Copied files — capture, model and store — **judgment-heavy (clipboard format, data)**

**Files:**
- Create: `src-tauri/src/files.rs` (register it in `lib.rs`)
- Modify: `src-tauri/src/clipboard/formats.rs` (`Registered` 19–36), `src-tauri/src/clipboard/read.rs` (`RawClip` 14–20, `read_clipboard_gated` 66–95), `src-tauri/src/clipboard/write.rs` (`payload_formats` 33–38, `write_file_drop` 72–78, `drop_files_bytes` 84–94)
- Modify: `src-tauri/src/model.rs` (`ItemKind`, `Filter`, `ItemSummary`, `ItemDetail`, `Payload`)
- Modify: `src-tauri/src/store/items.rs` (`kind_str`/`parse_kind` 36–56, `PreparedItem::text` 84–89, `prepare` 95–105, `load_summaries` 429–535, `insert_prepared` 551–621, `item_detail` 700–722, `payload` 724–744, `mark_existing_secrets` 891–911), `src-tauri/src/store/dedupe.rs` (`read_text_items` query), `src-tauri/src/store/search.rs` (`scope_sql` 102–111)
- Modify: `src-tauri/src/ingest.rs` (`ingest_text` 160–167, `ingest_capped` 188–257, test `text_clip`), `src-tauri/src/collect.rs` (`decide` ~line 46), `src-tauri/src/paste.rs` and `src-tauri/src/ocr.rs` (compile-only arms)
- Test: `src-tauri/tests/store_items.rs`, `src-tauri/tests/store_search.rs`, `src-tauri/tests/store_dedupe.rs`, `src-tauri/tests/clipboard_win.rs` (one `#[ignore]` test)

**Interfaces:**
- Produces (model):
  - `ItemKind::File` (`"file"`), `Filter::Files` (`"files"`) and `Payload::Files(Vec<PathBuf>)`.
  - `pub struct FileSummary { pub first_name: String, pub first_folder: String, pub count: u32, pub dropped: u32 }` (camelCase), carried as `ItemSummary.files: Option<FileSummary>`.
  - `pub struct FileEntry { pub path: String, pub name: String, pub folder: String, pub exists: bool }`, carried as `ItemDetail.files: Option<Vec<FileEntry>>`.
- Produces (`files.rs`):
  - `pub const MAX_FILES: usize = 1000`.
  - `pub fn split_path(p: &str) -> (String, String)`: returns (name, folder).
  - `pub fn cap_paths(paths: Vec<String>) -> (Vec<String>, u32)`: keeps whole paths from the start while count ≤ 1000 and the `\n`-joined length ≤ `MAX_TEXT_BYTES`; returns the kept paths and the dropped count.
- Produces (clipboard):
  - `RawClip.files: Option<Vec<PathBuf>>`.
  - `pub(super) fn parse_drop_files(b: &[u8]) -> Option<Vec<PathBuf>>` in `read.rs`.
  - `fn drop_files_bytes(paths: &[PathBuf]) -> Vec<u8>` in `write.rs`.
  - `Registered.preferred_drop_effect: u32`.
  - `payload_formats(&Payload::Files(p))` returns `[(CF_HDROP, drop_files_bytes(p)), (preferred_drop_effect, 1u32.to_le_bytes())]`.
- Produces (store):
  - A file item has `text` = the paths joined by `\n`, and the FTS body = the same text.
  - Hash = `sha256("f" + joined)`.
  - `meta_json` = the usual four keys plus `"files": N, "dropped": D`.
  - `PreparedItem::with_dropped_files(self, dropped: u32) -> Self`.
  - `payload()` returns `Payload::Files` for `kind = 'file'`.
- Consumes: Task 2's V5 (none of this needs a schema change).

- [ ] **Step 1: failing unit tests:**
  - `files.rs` `split_path`:
    - `C:\Users\me\a b.txt` → `("a b.txt", "C:\Users\me")`;
    - `C:\a.txt` → `("a.txt", "C:\")`;
    - `\\srv\share\x.pdf` → `("x.pdf", "\\srv\share")`;
    - `D:\` → `("D:\", "")`;
    - `C:\Users\me\folder` → `("folder", "C:\Users\me")`.
  - `files.rs` `cap_paths`:
    - 1001 short paths → 1000 kept, 1 dropped;
    - three paths of 400 000 bytes → 2 kept, 1 dropped;
    - an empty list → `([], 0)`.
  - `read.rs` `drop_files_round_trip_keeps_spaces_and_non_ascii` (Review Focus 1): `parse_drop_files(&drop_files_bytes(&paths)) == Some(paths)` for the four Review Focus paths.
  - `read.rs` `ansi_drop_list_parses`: `fWide = 0` with `C:\a.txt\0\0` → `["C:\a.txt"]` (decoded with `MultiByteToWideChar(CP_ACP)`).
  - `read.rs` `hostile_drop_lists`:
    - `pFiles` beyond the buffer → `None`;
    - an empty list (`\0\0`) → `Some(vec![])`;
    - an unterminated last name is dropped;
    - shorter than 20 bytes → `None`.
  - `write.rs` `payload_formats_for_files_is_hdrop_plus_copy_effect`; the existing `drop_files_layout` still passes through `write_file_drop`.
- [ ] **Step 2:** run `cargo test --no-fail-fast files clipboard` → FAIL.
- [ ] **Step 3:** implement the helpers, the parser and the writer.
  - Move `CF_HDROP` from `write.rs` to `formats.rs` next to the other `CF_*` constants.
  - Register "Preferred DropEffect" in `Registered`; `write_file_drop` uses it.
  - In `read_clipboard_gated`, after the gate: `files = with_global(CF_HDROP, parse_drop_files).flatten()`. The image block is read first; `files` is used only when there is no text and no image.
  - Run → PASS.
- [ ] **Step 4: failing store and ingest tests.** Build a `RawClip` with `files: Some(...)`; every other `RawClip` literal gets `files: None`.
  - `ingest.rs`:
    - `files_only_make_a_file_item`;
    - `text_wins_over_files`;
    - `image_wins_over_files` (a browser image copy with a temp-file drop stays an image);
    - `image_filename_text_with_files_stays_text`;
    - `empty_drop_list_is_ignored` (`IngestOutcome::Ignored`);
    - `flagged_files_are_skipped` (`exclude_monitor` → `Skipped(ExcludeMonitor)`);
    - `file_paths_are_never_secret`: a path built with `concat!` that `detect_secret` flags → `secret: false`;
    - `collect_never_appends_files`: collect on, a file copy → its own item, and the collected item is unchanged.
  - `store_items.rs`:
    - `same_files_bump_one_item`: copying the same list twice gives one item with `copy_count == 2`; the reversed order gives a second item.
    - `file_item_summary_and_detail`: three paths → `files == Some(FileSummary { first_name: "report.pdf", first_folder: "C:\Docs", count: 3, dropped: 0 })`; `item_detail(id).files` lists all three in order, with `exists` true for a real temp file and false for a made-up path.
    - `file_drop_over_the_cap_records_dropped`: 1001 paths → `count == 1000`, `dropped == 1`, `payload` has 1000 paths.
    - `file_payload_round_trips`: `payload(id) == Some(Payload::Files(paths))`.
  - `store_search.rs` `files_filter_and_path_search`: `Filter::Files` returns only file items; the query `report` finds the file item through its path; `Filter::All` includes it.
  - `store_dedupe.rs` `file_items_untouched`: a file item keeps its hash, and the report shows no rehash.
  - `store_items.rs` `upgrade_secret_pass_skips_files`: `mark_existing_secrets` never marks a file item.
- [ ] **Step 5:** run `cargo test --no-fail-fast ingest` plus `--test store_items --test store_search --test store_dedupe` → FAIL.
- [ ] **Step 6:** implement the capture order "text, then image, then files" in `ingest_capped`.
  - Paths become `String` with `to_string_lossy`, then `cap_paths`, then `NewItem { kind: File, payload: Files(kept), secret: None, .. }.prepare().with_dropped_files(d)`.
  - `collect::decide` returns `Normal` for `ItemKind::File`, as for `Image`.
  - `insert_prepared`: a duplicate bumps like an image.
  - `load_summaries` builds `FileSummary` from the first line of the text prefix (`split_path`) and from the meta `files`/`dropped`.
  - `item_detail` builds `FileEntry`s, and checks `Path::exists` **after** releasing the store lock.
  - `read_text_items` and `mark_existing_secrets` use `kind NOT IN ('image', 'file')`.
  - `scope_sql`: `Filter::Files` → `AND i.kind = 'file'`.
  - Compile-only arms, which Task 4 replaces: `join_texts` treats `Files` like `Image` (returns `None`); `clip_content` returns the payload; the OCR `drain` and `backfill_step_with` treat `Files` like `Text`.
- [ ] **Step 7: `#[ignore]` test** `clipboard_win.rs` `file_drop_round_trip`: `write_payload(&Payload::Files(paths))`, then `read_clipboard().files == Some(paths)` (paths with spaces and non-ASCII). Do not run it.
- [ ] **Step 8:** run the full `cargo test --no-fail-fast` and clippy → clean. Commit `feat(files): capture copied files as file items (paths only), Files filter, file summaries`.

### Task 4: Files paste, Show in Explorer, the queue and W4 — **judgment-heavy (clipboard formats)**

**Files:**
- Modify: `src-tauri/src/clipboard/write.rs` (`write_payload` 24–29), `src-tauri/src/paste.rs` (`PasteOutcome` 36–43, `clip_content` 120–125, `join_texts` 128–137, `paste_item` 162–180, `paste_item_to_foreground` 193–217), `src-tauri/src/transform.rs` (enum 6–21, `apply` 24–59), `src-tauri/src/commands.rs` (new command), `src-tauri/src/lib.rs` (`generate_handler!` 437–476)
- Modify: `docs/BUGFIX-BACKLOG.md` (line 77)
- Test: unit tests in those files; `src-tauri/tests/paste_win.rs` (one `#[ignore]` test)

**Interfaces:**
- Consumes: Task 3's `Payload::Files`, `payload_formats`, `ItemDetail.files`.
- Produces:
  - `PasteOutcome::PastedPaths` (`"pastedPaths"`).
  - `pub(crate) fn files_payload(paths: &[PathBuf], exists: impl Fn(&Path) -> bool) -> (Payload, bool)`: returns `(Files, false)` if any path exists, else `(Text(paths joined by "\r\n"), true)`.
  - `pub fn explorer_select_arg(path: &Path) -> String` → `/select,"<path>"`.
  - `#[tauri::command(async)] pub fn show_in_explorer(store, id: i64) -> Result<(), String>`.
  - `Transform::FileNames` (`"fileNames"`) and `Transform::FilePathsQuoted` (`"filePathsQuoted"`).

- [ ] **Step 1: failing tests:**
  - `paste.rs`:
    - `join_texts_takes_file_paths_as_lines` (W4): `[Text("a"), Files([C:\x.txt, D:\y z.pdf])]` → `"a\r\nC:\x.txt\r\nD:\y z.pdf"`; with an image still `None`.
    - `plain_file_paste_is_paths_as_text`: `clip_content(Files(..), true, None) == Text("C:\x.txt\r\nD:\y z.pdf")`; non-plain keeps `Files`.
    - `files_payload_falls_back_only_when_all_missing`.
    - `paste_outcome_matches_ts_shape` gains `"pastedPaths"`.
  - `write.rs` `write_payload_and_payload_formats_agree`: `write_payload` is `write_formats(&payload_formats(p)?)` for every variant; assert by construction that no other match on `Payload` remains in `write.rs`.
  - `commands.rs` `explorer_select_arg_quotes_the_path`: `C:\a b\c.txt` → `/select,"C:\a b\c.txt"`.
  - `transform.rs`:
    - `apply(FileNames, "C:\a\x.txt\nD:\y z.pdf", None) == "x.txt\r\ny z.pdf"`;
    - `apply(FilePathsQuoted, same, None) == "\"C:\a\x.txt\" \"D:\y z.pdf\""`;
    - serde names `fileNames` and `filePathsQuoted`.
- [ ] **Step 2:** run `cargo test --no-fail-fast paste transform clipboard commands` → FAIL.
- [ ] **Step 3:** implement.
  - **Paste paths.** `paste_item` and `paste_item_to_foreground` run `Files` through `files_payload(&paths, |p| p.exists())`. When it falls back, `paste_item` returns `PastedPaths` whatever the keystroke outcome.
  - **Queue.** It already arms through `payload_formats`, so a file item pastes as files; no queue change.
  - **Paste all.** `paste_all` keeps `PASTE_ALL_TEXT_ONLY` for images only.
  - **Show in Explorer.**
    - `show_in_explorer` takes the first path that exists. When none exists it returns `Err("Files not found")`.
    - It spawns `explorer.exe` with `std::os::windows::process::CommandExt::raw_arg(explorer_select_arg(p))`. `raw_arg` matters: `.arg` would escape the inner quotes.
    - Register the command.
- [ ] **Step 4:** run → PASS; the full Rust suite and clippy → clean.
- [ ] **Step 5: `#[ignore]` test** `paste_win.rs` `queue_arms_a_file_item_as_hdrop`: start a queue of a file item and a text item; `IsClipboardFormatAvailable(CF_HDROP)` is true. Do not run it.
- [ ] **Step 6:** in `BUGFIX-BACKLOG.md` line 77, split the line. Tick "no `file` kind exists for the Paste all check" and keep "Ctrl+Space is swallowed in every zone" open as its own line. Commit `feat(files): paste files as files (paths when all are missing), Show in Explorer, file Paste as, Paste all takes paths`.

### Task 5: Files in the popup

**Files:**
- Create: `src/popup/cards/FileCard.tsx`
- Modify: `src/types.ts`, `src/api.ts` (`PasteTransform` 45–57, new `showInExplorer`), `src/test-utils.ts` (item factory), `src/popup/FilterChips.tsx` (4–10), `src/popup/icons.tsx` (`FileIcon`), `src/popup/ItemRow.tsx` (`CARDS` 14–21), `src/popup/Preview.tsx` (`PreviewBody` 73–117), `src/popup/ContextMenu.tsx` (`PASTE_AS_BY_KIND` 32–43, entries 78–101), `src/popup/useKeyboard.ts` (`pasteResolved` 87–105), `src/store.ts` (state, `reset` 277–282), `src/styles/preview.css`
- Test: `src/popup/cards/cards.test.tsx`, `src/popup/Popup.test.tsx`, `src/popup/Preview.test.tsx`, `src/popup/ContextMenu.test.tsx`, `src/popup/multiselect.test.tsx`, `src/store.test.ts`

**Interfaces:**
- Consumes: Task 3's `files` fields; Task 4's `pastedPaths`, `show_in_explorer`, `fileNames`, `filePathsQuoted`.
- Produces (TS types):
  - `ItemKind` adds `'file'`; `Filter` adds `'files'`.
  - `FileSummary { firstName: string; firstFolder: string; count: number; dropped: number }`, as `ItemSummary.files: FileSummary | null`.
  - `FileEntry { path: string; name: string; folder: string; exists: boolean }`, as `ItemDetail.files: FileEntry[] | null`.
  - `PasteOutcome` adds `'pastedPaths'`.
- Produces (TS functions):
  - `fileLabel(f: FileSummary): string` (`report.pdf`, or `report.pdf + 2 more`) in `FileCard.tsx`.
  - Store: `pendingNote: string | null`, kept through `reset`, and `noteOnNextShow(text: string): void`. `reset()` turns a pending note into `note`.

- [ ] **Step 1: failing tests:**
  - `cards.test.tsx` `file_row_shows_first_name_count_and_folder`: `{ firstName: 'report.pdf', firstFolder: 'C:\\Docs', count: 3 }` → "report.pdf + 2 more" and "C:\\Docs"; `count: 1` → "report.pdf" with no "more".
  - `Popup.test.tsx` `files_chip_after_colors`: the chip labels in order are `All, Links, Images, Code, Colors, Files`; clicking Files calls `search_items` with `filter: 'files'`.
  - `Preview.test.tsx` `file_preview_lists_paths_and_missing`: detail with two entries (the second `exists: false`) → both names, both folders, and exactly one "missing"; `files.dropped = 5` → "+5 more not kept".
  - `ContextMenu.test.tsx`:
    - `file_paste_as_entries`: Paste as for a file item lists exactly `Paths, Names, Paths in quotes`. Paths → `paste_item { plain: true }`; Names → `paste_item_as { transform: 'fileNames' }`; Paths in quotes → `'filePathsQuoted'`.
    - `show_in_explorer_entry`: "Show in Explorer" sits right after "Preview". It is enabled once `item_detail` reports an existing path, and calls `show_in_explorer`. It is disabled when every entry is missing.
  - `multiselect.test.tsx` `paste_all_takes_file_items`: picking a text and a file item, then Enter, calls `paste_all`. A picked image still blocks it.
  - `store.test.ts` `pasted_paths_note_shows_on_next_open`: `paste_item` resolving `'pastedPaths'` sets `pendingNote`; after `reset()`, `note.text === 'Files not found — pasted their paths'` and `pendingNote` is null.
- [ ] **Step 2:** run `npx vitest run src/popup src/store.test.ts` → FAIL.
- [ ] **Step 3:** implement. Details the tests leave open:
  - `FileCard` follows `LinkCard`'s layout: `card-lead` tile with `FileIcon`; the primary line is the label; the secondary line is the folder.
  - The preview row is a bold name, a dimmed folder, and a `missing` tag in theme tokens.
  - Before the detail loads, the file preview shows `fileLabel`.
  - The menu fetches `item_detail` once for a file item and treats "not loaded yet" as disabled.
  - A failed `show_in_explorer` shows the note "Files not found".
  - Add `files: null` to every `ItemSummary`/`ItemDetail` fixture.
- [ ] **Step 4:** run → PASS; `npm test` and `npx tsc --noEmit` → clean.
- [ ] **Step 5:** commit `feat(popup): Files chip, file rows and preview, file Paste as and Show in Explorer`.

### Task 6: Show a QR code

**Files:**
- Modify: `src-tauri/Cargo.toml` (`qrcode`), create `src-tauri/src/qr.rs` (register it in `lib.rs`), `src-tauri/src/commands.rs`, `src-tauri/src/lib.rs` (handler list)
- Modify: `src/api.ts`, `src/store.ts` (`qrShown`), `src/popup/Preview.tsx`, `src/popup/useKeyboard.ts` (`handleKeyDown`, `onEscape` 148–157), `src/styles/preview.css`
- Test: `src/popup/Preview.test.tsx`, `src/popup/keyboard.test.tsx`

**Interfaces:**
- Produces:
  - `pub const TOO_LONG: &str = "too long"`.
  - `pub fn svg_for(text: &str) -> Result<String, &'static str>` in `qr.rs`. It uses error correction M, quiet zone 4, module size 1 (so the `viewBox` side equals the module count), dark `#000`, light `#fff`.
  - `fn qr_text_for(detail: &ItemDetail) -> Result<String, String>` in `commands.rs`: the stored text (a link trimmed), or `Err("no text")` for image and file items.
  - `#[tauri::command(async)] pub fn qr_svg(store, id: i64) -> Result<String, String>`.
- Produces (TS):
  - `qrSvg(id: number): Promise<string>`.
  - Store `qrShown: boolean` and `toggleQr(): void`. It is cleared when the preview closes or the selection moves.
- Ctrl+Q is free: nothing in `src/` binds it (checked: `useKeyboard.ts`, `ContextMenu.tsx`, `ImageViewer.tsx`), and WebView2 has no default action for it.

- [ ] **Step 1: failing Rust tests** in `qr.rs`:
  - `svg_for("hello")` is `Ok` and contains `viewBox="0 0 29 29"` (version 1 plus a quiet zone of 4).
  - `svg_for("abcdefghijklmno")` (15 bytes) contains `viewBox="0 0 33 33"`. Level M needs version 2 here, where level L would fit version 1, so this pins the error-correction level.
  - `svg_for(&"a".repeat(2400)) == Err(TOO_LONG)`; `svg_for(&"a".repeat(2000))` is `Ok`.
  - `commands.rs` `qr_text_for`: a link `" https://x.example/a \n"` → `"https://x.example/a"`; image and file kinds → `Err("no text")`.
- [ ] **Step 2:** add `qrcode` (check its licence first, see Global Constraints). Run `cargo test --no-fail-fast qr` → FAIL. Implement it, and register `qr_svg`. Run → PASS; clippy → clean.
- [ ] **Step 3: failing TS tests:**
  - `Preview.test.tsx`:
    - `qr_button_swaps_body_for_the_code`: with `qr_svg` mocked to `'<svg viewBox="0 0 29 29"></svg>'`, clicking "QR" shows an `img` with alt "QR code" whose `src` starts with `data:image/svg+xml`, and hides the text.
    - `qr_too_long`: `qr_svg` rejects with `"too long"` → "Too long for a QR code".
    - `no_qr_button_for_image_file_or_masked_secret`.
    - `revealed_secret_has_qr_button`.
  - `keyboard.test.tsx`:
    - `ctrl_q_opens_the_preview_in_qr_mode`: on a text row, Ctrl+Q opens the preview showing the QR; a second Ctrl+Q shows the text again.
    - `esc_closes_the_qr_first`: Esc goes from QR to the text preview, and a second Esc closes the preview.
    - `ctrl_q_on_image_row_does_nothing`.
- [ ] **Step 4:** implement.
  - Eligible kinds: text, link, color, json, code, when not masked.
  - The QR sits on a white box with dark modules in every theme. Use `<img src={'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(svg)}>` (no `dangerouslySetInnerHTML`) with `image-rendering: pixelated`.
  - Size: modules come from the `viewBox`. Pixels per module = `max(4, floor(min(boxW, boxH) / modules))`; the box scrolls if 4 px/module does not fit.
  - `onEscape` checks `qrShown` before `previewOpen`.
  - Run `npx vitest run src/popup` → PASS; `npx tsc --noEmit` → clean.
- [ ] **Step 5:** commit `feat(qr): show any text item as a QR code (button and Ctrl+Q)`.

### Task 7: Read QR codes in screenshots — **judgment-heavy (data, FTS, worker)**

**Files:**
- Modify: `src-tauri/Cargo.toml` (`rqrr`), `src-tauri/src/qr.rs`, `src-tauri/src/detect.rs`, `src-tauri/src/model.rs` (`ItemDetail`)
- Modify: `src-tauri/src/store/boards.rs` (`set_ocr` 198–225, `pending_ocr` 236–245, new fns), `src-tauri/src/store/items.rs` (`item_detail` 700–722)
- Modify: `src-tauri/src/ocr.rs` (`spawn_worker` 125–177, `drain` 199–244, add `qr_backfill_step`), `src-tauri/src/commands.rs`, `src-tauri/src/lib.rs` (handler list)
- Create: `src/popup/QrLine.tsx`
- Modify: `src/types.ts`, `src/api.ts`, `src/popup/Preview.tsx` (image case), `src/popup/viewer/ImageViewer.tsx` (`InfoLine` 31–80, text panel)
- Test: `src-tauri/tests/store_items.rs` (or a new `tests/store_qr.rs`), unit tests in `qr.rs`, `detect.rs`, `ocr.rs`, `commands.rs`; `src/popup/Preview.test.tsx`, `src/popup/viewer/ImageViewer.test.tsx`

**Interfaces:**
- Consumes: Task 2's `ocr.qr` column; Task 6's `qr.rs` and `qrcode`, which the tests use to draw codes.
- Produces (`qr.rs`):
  - `pub const SCAN_MAX_SIDE: u32 = 2560`, `pub const MAX_CODES: usize = 4`, `pub const MAX_CODE_CHARS: usize = 4096`.
  - `pub fn scan(img: &RgbaImage) -> Vec<String>`: grey, downscaled only above 2560 px with `ocr::downscale_to_fit`, then `rqrr`, then `cap_codes`.
  - `pub fn cap_codes(codes: Vec<String>) -> Vec<String>`: drops empty codes, keeps the first 4, cuts each to 4096 chars.
- Produces (`detect.rs`): `pub fn is_secret_qr(text: &str) -> bool`. It is true when any line passes `detect_secret`, or a line starts with `WIFI:` and has a `P:` field. It applies whatever the "hide secrets" setting says, because the QR is not the item.
- Produces (store):
  - `pub fn set_qr(&self, id: i64, qr: &str) -> Result<(), StoreError>`: `qr` is the codes joined by `\n`, and `""` means scanned, none found. With no `ocr` row it inserts one with `status = 'qr-only'`.
  - `pub fn pending_qr(&self, limit: u32) -> Result<Vec<i64>, StoreError>`: images with no `ocr` row or `qr IS NULL`, newest first.
  - `pub fn qr_text(&self, id: i64) -> Result<Option<String>, StoreError>`.
  - `fn fts_ocr_column(ocr: &str, qr: Option<&str>) -> String`: OCR text, plus `\n` and the QR text unless it is empty or `is_secret_qr`. Both `set_ocr` and `set_qr` use it.
  - `pending_ocr` treats `'qr-only'` rows as pending, and `item_detail` reports their `ocr_status` as `None`.
- Produces (model): `pub struct QrInfo { pub text: Option<String>, pub secret: bool }`, as `ItemDetail.qr: Option<QrInfo>`. It is `None` for no QR or `""`, and `text` is `None` when secret.
- Produces (worker):
  - `drain(store, ocr: &dyn Fn(&[u8]) -> OcrRow, qr: &dyn Fn(&[u8]) -> Vec<String>, on_update)`.
  - `pub(crate) fn qr_backfill_step(store: &Store, qr: &dyn Fn(&[u8]) -> Vec<String>, popup_visible: &dyn Fn() -> bool) -> BackfillStep`.
- Produces (commands):
  - `reveal_qr(id) -> Result<Option<String>, String>`.
  - `open_qr_link(id) -> Result<(), String>`, built on `pub fn qr_link(qr: &str) -> Option<String>`: the first line, if it parses as an `http`/`https` URL.

- [ ] **Step 1: failing Rust tests:**
  - `qr.rs`. Draw codes with a test helper that turns `qrcode::QrCode::new(text).to_colors()` into black and white pixels at 4 px/module with a quiet zone.
    - `scan_reads_one_code` → `["https://example.com/qr?x=1"]`.
    - `scan_finds_a_small_code_in_a_big_screenshot`: a 3200×1800 white canvas with the code at (2000, 1000) is found.
    - `scan_of_a_plain_image_is_empty`.
    - `cap_codes`: 5 codes → the first 4; a 5000-char code → 4096 chars on a char boundary; `""` is dropped.
  - `detect.rs` `is_secret_qr`:
    - `WIFI:T:WPA;S:home;P:hunter22;;` → true;
    - `WIFI:T:nopass;S:cafe;;` → false;
    - a `concat!`-built token that `detect_secret` flags → true;
    - `https://example.com/menu` → false.
  - Store tests:
    - `qr_text_is_searchable`: an image with `set_ocr("invoice 42")` and `set_qr("https://qr.example/abc")` → the searches `qr.example` and `invoice` both find it.
    - `ocr_rescan_keeps_qr_text` (Review Focus 4): after `set_qr`, then `set_ocr` with new text, then `set_ocr` with empty text, `qr.example` still finds the image.
    - `qr_before_ocr_row`: `set_qr` on an image with no `ocr` row → `pending_ocr` still lists it; after `set_ocr`, the status is `ok` and `qr_text` is kept.
    - `secret_qr_is_hidden`: `set_qr` with the Wi-Fi text → searching `hunter22` finds nothing; `item_detail.qr == Some(QrInfo { text: None, secret: true })`; `qr_text` returns the text; `summary.secret == None` and `expires_at == None`.
    - `pending_qr_lists_unscanned_images`: images A (no row), B (row, `qr` NULL) and C (`qr = ""`), plus a text item → `[B, A]` by `last_copied_at` desc.
    - `empty_qr_reads_as_none`.
  - `ocr.rs`:
    - `drain_scans_qr_after_ocr_and_updates_once`: injected `ocr` and `qr` fns; per image, `on_update` is called once, and both the `ocr` text and `qr` are stored.
    - `qr_backfill_step` returns `Processed` for one image, then `Done`; it returns `Waited` while the popup is visible.
    - `drain_runs_qr_when_ocr_is_unavailable`: an `ocr` fn returning `"unavailable"` still gets the QR stored.
  - `commands.rs` `qr_link`:
    - `"https://a.example/x\nfoo"` → `Some("https://a.example/x")`;
    - `javascript:alert(1)`, `ftp://x` and `WIFI:…` → `None`.
- [ ] **Step 2:** add `rqrr` (check its licence first). Run `cargo test --no-fail-fast qr detect ocr commands` plus the store test file → FAIL.
- [ ] **Step 3:** implement.
  - **Worker loop.** The worker keeps `qr_backfilling = true`, independent of `ocr_available()`. It runs `qr_backfill_step` once the word backfill is done, with the same `BACKFILL_GAP_MS` and `BACKFILL_WAIT_MS` and the same preemption by new copies. After each `drain`, both flags are set again.
  - **QR in `drain`.** After `set_ocr` succeeds, `drain` runs `qr` and `set_qr`, then calls `on_update` once.
  - **`qr_png`.** It decodes the PNG and calls `qr::scan`. A decode failure stores `""`.
  - **Logs.** Item ids and counts only, never QR text.
  - **Commands.** Register `reveal_qr` and `open_qr_link`. `open_qr_link` spawns `explorer.exe <url>`, the way `open_licenses` does.
- [ ] **Step 4:** run → PASS; the full Rust suite and clippy → clean.
- [ ] **Step 5: failing TS tests:**
  - `Preview.test.tsx`:
    - `image_preview_shows_qr_line`: `qr: { text: 'https://a.example/x', secret: false }` → "QR: https://a.example/x", a Copy button (calls `copy_text` with the full text) and an Open button (calls `open_qr_link`).
    - A non-link QR has no Open.
    - A text over 200 chars shows the first 200.
    - `secret_qr_masked`: `{ text: null, secret: true }` → "QR: hidden" and "Show"; Show calls `reveal_qr` and then shows the text.
  - `ImageViewer.test.tsx` `viewer_qr_badge_opens_panel_with_qr_line`: the info line has a "QR" button. Clicking it opens the text panel, whose top shows the same QR line. There is no badge when `qr` is null.
- [ ] **Step 6:** implement `QrLine` (props `{ itemId: number; qr: QrInfo }`) and use it in the image preview and at the top of the viewer's text panel. Nothing opens without a click. Run `npx vitest run src/popup` → PASS; `npx tsc --noEmit` → clean.
- [ ] **Step 7:** commit `feat(qr): read QR codes in screenshots into search, with masked secrets and a QR line`.

### Task 8: Snippet placeholders and `{cursor}` — **judgment-heavy (paste paths, keystrokes)**

**Files:**
- Modify: `src-tauri/Cargo.toml` (`unicode-segmentation = "1.13.3"`, the `Win32_Globalization` feature), create `src-tauri/src/snippet.rs` (register it in `lib.rs`)
- Modify: `src-tauri/src/clipboard/read.rs` and `clipboard/mod.rs` (export), `src-tauri/src/paste.rs` (`paste_item`, `paste_item_to_foreground`, `paste_all`, `start_queue`), `src-tauri/src/queue.rs` (`QueueHooks::for_app` 177–202), `src-tauri/src/commands.rs` (`paste_item_as` 499–521), `src-tauri/src/transform.rs`
- Test: unit tests in `snippet.rs`, `paste.rs`, `transform.rs`; `src-tauri/tests/clipboard_win.rs` (one `#[ignore]` test)

**Interfaces:**
- Consumes: Task 2's `Store::is_snippet`.
- Produces (`snippet.rs`):
  - `pub struct Fill { pub date: String, pub time: String, pub clipboard: String }` and `impl Fill { pub fn capture(need_clipboard: bool) -> Fill }`.
  - `pub struct Expanded { pub text: String, pub cursor_left: Option<usize> }` and `pub fn expand(text: &str, fill: &Fill) -> Expanded`.
  - `pub fn mentions_clipboard(text: &str) -> bool`.
  - `pub const MAX_CURSOR_PRESSES: usize = 2000`.
  - `pub fn short_date(st: &SYSTEMTIME) -> String` and `pub fn short_time(st: &SYSTEMTIME) -> String`: `GetDateFormatEx(LOCALE_NAME_USER_DEFAULT, DATE_SHORTDATE)` and `GetTimeFormatEx(.., TIME_NOSECONDS)`.
- Produces (clipboard): `pub fn read_text_unless_private() -> Result<Option<String>, ClipError>`. It returns CF_UNICODETEXT only when `privacy::decide(&flags, None, &[], false) == Record`, and copies no image.
- Produces (`paste.rs`):
  - `fn fill_for(store: &Store, ids: &[i64]) -> Result<Fill, String>`: reads the clipboard only when one of `ids` is a snippet whose text `mentions_clipboard`.
  - `fn expand_if_snippet(store: &Store, id: i64, payload: Payload, fill: &Fill) -> Result<(Payload, Option<usize>), String>`.
  - `pub fn text_for_paste_as(store: &Store, id: i64, t: Transform, fill: &Fill) -> Result<String, String>`.
  - `pub fn left_inputs(n: usize) -> Vec<INPUT>`.
  - `fn snippet_loader(store: Arc<Store>, fill: Fill) -> Box<dyn Fn(i64) -> Result<Option<Payload>, String> + Send>`.
  - `QueueHooks::for_app(app, store, fill: Fill)`.
- Produces: `Transform::NoPlaceholders` (`"noPlaceholders"`), the identity in `apply`.

Expansion is one left-to-right scan, the spec's rule:
- `{{name}}` with a known name becomes the literal `{name}`; any other `{{`, `}}`, `{` or `}` is copied unchanged.
- A known `{date}`, `{time}`, `{clipboard}` or `{cursor}` (name case-insensitive) becomes its value.
- Anything else is copied unchanged.
- Only the first `{cursor}` sets the mark; later ones are removed.
- `cursor_left` is the number of `unicode-segmentation` grapheme clusters in the **output** after the mark, or `None` above `MAX_CURSOR_PRESSES` or with no mark.

- [ ] **Step 1: failing unit tests** in `snippet.rs`, with `Fill { date: "2026/12/11", time: "13:05", clipboard: "CLIP" }`:
  - `"Hi {DATE} at {time}"` → `"Hi 2026/12/11 at 13:05"`, `None`.
  - `"{Clipboard}!"` → `"CLIP!"`.
  - `"a{cursor}bc"` → `"abc"`, `Some(2)`.
  - `"a{CURSOR}b{cursor}c"` → `"abc"`, `Some(2)`.
  - `"{cursor} {date}"` → `Some(11)`: the date's characters count.
  - `"{{date}}"` → `"{date}"`; `"{{cursor}}"` → `"{cursor}"`, `None`.
  - `"{unknown} {"` stays unchanged; `"}}"` → `"}}"`; `"}"` → `"}"`; `"{{"` → `"{{"`; `"{{unknown}}"` → `"{{unknown}}"`.
  - `cursor_counts_graphemes_crlf_as_one` (Review Focus 2): `"x{cursor}é👍🏽\r\nb"` → `"xé👍🏽\r\nb"`, `Some(4)`; `"{cursor}e\u{301}"` → `Some(1)`.
  - `"{cursor}"` followed by 2001 `a`s → `None`.
  - `json_snippet_braces` (Review Focus 3):
    - `r#"{"when": "{date}"}"#` → `r#"{"when": "2026/12/11"}"#`;
    - `r#"{"a":{"b":1}}"#` → unchanged (every brace kept).
  - `mentions_clipboard("x {CLIPBOARD}")` is true; `mentions_clipboard("{clip}")` is false.
  - `short_date(2026-12-11)` contains `"11"` and (`"2026"` or `"26"`); `short_time(13:05:59)` contains `"05"` and not `"59"`.
- [ ] **Step 2: failing tests** in `paste.rs` and `transform.rs`. Use a temp `Store` with a snippet on the Snippets board.
  - `left_inputs(3)`: 6 inputs, `VK_LEFT` down/up alternating, `wScan`, `time` and `dwExtraInfo` all 0; `left_inputs(0)` is empty.
  - `expand_if_snippet`:
    - `"Hi {cursor}there {date}"` on Snippets → `Text("Hi there 2026/12/11")` with `Some(…)`;
    - the same text only on Work → unchanged, `None`;
    - an image on Snippets → unchanged.
  - `fill_for_reads_clipboard_only_when_needed`: test through `fn needs_clipboard(store, ids) -> Result<bool, String>`. It is false for a non-snippet `{clipboard}` item and for a snippet without the placeholder, and true for a snippet with it.
  - `text_for_paste_as`:
    - snippet `"{date} x"` with `Upper` → `"2026/12/11 X"`;
    - with `NoPlaceholders` → `"{date} x"`;
    - a non-snippet `"{date}"` with `Upper` → `"{DATE}"`.
  - `snippet_loader_fills_without_cursor`: a snippet `"a{cursor}b {time}"` loads as `Text("ab 13:05")`.
  - `transform.rs`: `apply(NoPlaceholders, "{date}", None) == "{date}"`; serde `"noPlaceholders"`.
- [ ] **Step 3:** run `cargo test --no-fail-fast snippet paste transform` → FAIL.
- [ ] **Step 4:** implement:
  - **`paste_item` and `paste_item_to_foreground`.** They take `fill_for(&[id])` before any write, then `expand_if_snippet`, then write and paste.
  - **`{cursor}` after the paste.** Only on `Pasted` with `Some(n)`: `wait_modifiers_released(QUICK_MODIFIER_TIMEOUT)` (skip if keys are still held), then sleep `CURSOR_DELAY = 150 ms`, then one `SendInput(&left_inputs(n))`.
  - **Paste all.** `paste_all` takes one `fill_for(ids)` and expands each snippet. The cursor is ignored.
  - **Queue.** `start_queue` takes `fill_for(&ids)` before `queue::start`, and `for_app` uses `snippet_loader`.
  - **Paste as.**
    - `Plain` keeps going through `paste_item(plain = true)`, so the cursor applies, as with Shift+Enter.
    - `NoPlaceholders` pastes the stored text.
    - Every other transform pastes `text_for_paste_as`, and the cursor is ignored.
  - **The filled text** goes out through the existing writes, so it never becomes history.
  - **Logs** carry only `snippet=true`, the press count and the outcome.
- [ ] **Step 5: `#[ignore]` test** `clipboard_win.rs` `placeholder_clipboard_read_skips_private_content`: `raw_set` text plus `ExcludeClipboardContentFromMonitorProcessing` → `read_text_unless_private() == Ok(None)`; without the flag → `Some(text)`. Do not run it.
- [ ] **Step 6:** run → PASS; the full Rust suite and clippy → clean. Commit `feat(snippets): fill {date} {time} {clipboard} {cursor} when pasting Snippets board items`.

### Task 9: Snippets in the popup, and docs

**Files:**
- Create: `src/lib/placeholders.ts`, `src/lib/placeholders.test.ts`
- Modify: `src/api.ts` (`PasteTransform` adds `'noPlaceholders'`), `src/popup/Preview.tsx`, `src/popup/ContextMenu.tsx`, `src/styles/preview.css`
- Test: `src/popup/Preview.test.tsx`, `src/popup/ContextMenu.test.tsx`
- Modify: `README.md`, `docs/QA.md`, `docs/FUTURE-FEATURES.md`, `docs/BUGFIX-BACKLOG.md`

**Interfaces:**
- Consumes: Task 2's `isSnippetItem`; Task 8's `noPlaceholders`.
- Produces: `placeholderSegments(text: string): { text: string; placeholder: boolean }[]`. It runs the same scan as Task 8 without filling values: escapes stay as typed and are never marked, and adjacent literal text is merged.

- [ ] **Step 1: failing tests:**
  - `placeholders.test.ts`:
    - `placeholderSegments('Hi {Date} {{cursor}} {x}')` → `[{ text: 'Hi ', placeholder: false }, { text: '{Date}', placeholder: true }, { text: ' {{cursor}} {x}', placeholder: false }]`;
    - `'{cursor}'` → one marked segment;
    - `''` → `[]`.
  - `Preview.test.tsx`:
    - `snippet_preview_marks_placeholders`: a text item on the Snippets board with `Hi {date}` shows `{date}` inside a `mark.placeholder` and the footer "Placeholders fill when pasted";
    - the same item on Work has neither;
    - a JSON snippet renders as plain text with marks, not highlighted.
  - `ContextMenu.test.tsx` `snippet_paste_as_has_without_placeholders`: a snippet's Paste as ends with "Without placeholders", which calls `paste_item_as` with `'noPlaceholders'`. A non-snippet has no such entry.
- [ ] **Step 2:** run `npx vitest run src/lib src/popup` → FAIL. Implement: `mark.placeholder` uses `var(--accent)`, and the footer reuses `preview-info`. Run → PASS; `npm test` and `npx tsc --noEmit` → clean.
- [ ] **Step 3: `README.md`.** Keep the existing structure.
  - Keep what you reuse: **Copied files** (files copied in Explorer are kept as a list of paths; **Enter** pastes them as files, **Shift+Enter** as paths; right-click › **Show in Explorer**) and **Snippets** (add text to the built-in **Snippets** board; `{date}`, `{time}`, `{clipboard}` and `{cursor}` are filled when pasted; `{{date}}` writes a literal `{date}`; Paste as › **Without placeholders**).
  - Paste faster: **QR code** (**QR** in the preview or **Ctrl+Q** shows a text or link as a QR code to scan with a phone).
  - Find anything you copied: **QR codes in screenshots** (a QR code in a copied image is read and its text is searchable; the preview shows it with Copy and Open, and nothing opens by itself).
  - Paste as row: add the file options (Paths, Names, Paths in quotes) and Without placeholders.
  - Shortcuts table: **Ctrl+Q**, "QR code of the selected item".
- [ ] **Step 4: `docs/QA.md`.** Add a section "Share batch owner checks", in the format of "Tools batch owner checks" ("Tick them after installing the build that contains the share batch (version set at release)"). One check each:
  - **Files.** Copy 3 files in Explorer → one row "x + 2 more" with its folder. Enter into an Explorer folder copies them. Shift+Enter in Notepad pastes paths. Each of Paths, Names and Paths in quotes. Show in Explorer selects the file. Delete the files, then Enter → the paths are pasted and the next popup open says "Files not found — pasted their paths". The Files chip.
  - **Copy Image in a browser** (Firefox and Chrome) → still an image item. Report it if Firefox becomes a file item.
  - **Paste one by one with a file item into Explorer**: the Explorer context menu alone does not move the queue on.
  - **Paste all** with a file item picked → paths as lines.
  - **QR.** The QR button and Ctrl+Q on a link, scanned with a phone. A 3 000-character text → "Too long for a QR code". Esc closes the QR first.
  - **QR in a screenshot.** Screenshot a QR code → its link is found by search, the QR badge and line appear in the viewer, and Open opens the browser. A Wi-Fi QR shows "QR: hidden".
  - **Snippets.** The board exists after the update (or the user's "Snippets" board became it). Quick paste still uses Pinned. `{date}`/`{time}` in the locale format. `{clipboard}`. `{cursor}` in Notepad and in a browser text box, including emoji and line breaks. Without placeholders. Paste all and the queue fill placeholders without moving the caret.
  - **W2.** Tab to a line's copy button in the viewer; Enter copies the line.
  - **W3.** Starting with `HIKAE_PROFILE_DIR=relative` uses the normal profile and logs a warning.
  - **Ignored tests for the owner** (run with `--ignored --test-threads=1` on a spare session): `clipboard_win.rs::file_drop_round_trip`, `clipboard_win.rs::placeholder_clipboard_read_skips_private_content`, `paste_win.rs::queue_arms_a_file_item_as_hdrop`.
- [ ] **Step 5: `docs/FUTURE-FEATURES.md`.** Mark I5, I9 and I17 done "in the share batch (version set at release)". Add a "Done in the share batch (built 2026-12-11, version set at release)" block like the tools batch one, listing S1–S3 and W1–W4. Keep "Next up" as it is.
- [ ] **Step 6: `docs/BUGFIX-BACKLOG.md`.** Check that the W1–W4 ticks from Tasks 1 and 4 are in place; the Ctrl+Space half of line 77 stays open.
- [ ] **Step 7:** run the full `cargo test --no-fail-fast` (in `src-tauri`), clippy, `npm test` and `npx tsc --noEmit` → all clean. Commit `feat(snippets): placeholder highlighting and Without placeholders; docs: share batch README, QA checks, roadmap`.

---

## Self-review notes

- **Spec coverage:**
  - S1 → Tasks 3–5; S2 show → Task 6; S2 read → Task 7; S3 → Tasks 2, 8 and 9.
  - V5 → Task 2. W1–W3 → Task 1. W4 → Tasks 4–5.
  - Docs → Task 9 (and the backlog ticks in their tasks).
  - Every bullet of "Details settled" maps to a named test or step above.
- **Decisions the spec left open, made here:**
  - **Snippets board identity.** The board is found by its `app_state` id, not its name.
  - **Renaming system boards.** It is blocked in Rust and the UI, as the spec says ("as today" was only enforced for delete).
  - **The "Files not found" note.** It shows on the next popup open, because the paste hides the popup and `reset()` clears notes.
  - **The QR line.** It also appears in the viewer's text panel, because Space opens images in the viewer, not the preview.
  - **QR secrets.** They are masked whatever the "hide secrets" setting says.
  - **A rejected `HIKAE_PROFILE_DIR`** still blocks HKCU Run writes.
