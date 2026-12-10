# Tools batch Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add filter-by-app, colour and JSON paste tools, duplicate cleanup with copy counts, and four backlog fixes to Hikae.

**Architecture:** Rust owns search scoping (`store/search.rs`), paste transforms (`transform.rs` plus two new pure modules `colorfmt.rs` and `jsonfmt.rs`), dedupe and the one-time cleanup pass (`store/items.rs`, new `store/dedupe.rs`, new `dedupe.rs`). React/TS owns the preview maths (`src/lib/color.ts`, new `src/lib/json.ts`), the context menu and the row/preview UI. Rust and TS share test tables for colour and JSON so both sides agree.

**Tech Stack:** Tauri 2, Rust (rusqlite/SQLCipher, serde_json), React 18 + TS + zustand, Vitest, highlight.js.

**Spec:** `docs/superpowers/specs/2026-12-10-tools-batch-design.md`

## Global Constraints

- Windows 10/11, Tauri 2, Rust, React/TS. **No new crates or npm packages. No new Cargo features** (serde_json `preserve_order` stays off).
- **No version change.** Version files (`package.json`, `package-lock.json`, `src-tauri/Cargo.toml`, `Cargo.lock`, `tauri.conf.json`) are not touched.
- Never log clipboard or item text; logs carry ids and counts only.
- Never touch the owner's profile (`%APPDATA%\Hikae`, `%LOCALAPPDATA%\Hikae`, HKCU Run), never launch the app, never stop the installed Hikae. Never run `#[ignore]`d tests (they overwrite the real clipboard).
- Build and test from **PowerShell**, never Git Bash. Never write source files with PowerShell `Set-Content`/`Out-File` (BOM, mojibake); use the editor tools.
- Test values: no real-format fake tokens in source; build them with `concat!`/`format!`.
- Don't copy code from Ditto or CopyQ (GPL) or Recopy (PolyForm).
- Commit each task with a clear message ending with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Never push.
- Commands: Rust tests `cargo test --manifest-path src-tauri/Cargo.toml <filter>`; clippy `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings`; TS tests `npx vitest run <file>`; types `npx tsc --noEmit`.

## Review Focus

1. **`app:` with SQL-special characters** (`'`, `%`, `_`, `\`, `"`): matched literally, never breaks or alters the query. Test in Task 2.
2. **A duplicate of a secret item that is on a board:** the newest text replaces the old, it stays on the board, stays masked, and gets no `expires_at`. Test in Task 5.
3. **The cleanup pass run twice, or cut short and re-run:** the second run changes nothing; once `dedupe_v1 = done` it never runs again. Test in Task 6.
4. **JSON with strings holding braces, commas, colons, escaped quotes and `\u` escapes, nested empty containers, and numbers like `1.0`, `-0`, `1e3`:** reflow keeps every string and number byte for byte. Test in Task 3 (Rust) and Task 4 (TS).
5. **Whitespace-only text** (normalised key empty): not stored, as today, and no panic. Test in Task 5.

---

### Task 1: Four fixes (Z1–Z4)

**Files:**
- Modify: `src-tauri/src/queue.rs` (`arm_first`, ~line 476)
- Modify: `src/popup/viewer/ImageViewer.tsx` (key handling ~line 165) and its test `src/popup/viewer/ImageViewer.test.tsx`
- Modify: `src-tauri/src/store/mod.rs` (`Store::open`, ~line 63)
- Modify: `src-tauri/tests/common/mod.rs` (`temp_store`), `src-tauri/tests/store_open.rs`
- Modify: `docs/BUGFIX-BACKLOG.md` (tick the four items)

**Interfaces:**
- Produces: nothing other tasks use.

- [ ] **Step 1 (Z1): failing test.** In `queue.rs` tests, `first_arm_retries_busy_then_starts`: a first arm that returns `ArmError::Busy` twice then `Ok` makes the start succeed after 2 waits; `first_arm_gives_up_after_three_busy`: 4 × `Busy` fails the start. If `arm_first` can't take a fake arm, extract `fn arm_first_with(len, arm: impl FnMut(usize) -> Result<(), ArmError>, wait: impl FnMut(Duration), state)` and have `arm_first` call it with the real arm and `std::thread::sleep`. The retry limit and delay are the existing `MAX_ARM_RETRIES` (3) and the 300 ms re-arm delay constant; reuse them, don't add new ones.
- [ ] **Step 2:** run `cargo test --manifest-path src-tauri/Cargo.toml queue::tests::first_arm` → FAIL.
- [ ] **Step 3:** implement: `Busy` on the first arm retries through the same `step(…, QueueEvent::ArmBusy)` state machine (`RetryArm` → wait, `Cancel` → fail with the existing start-failure error). Missing-item skipping stays as is.
- [ ] **Step 4:** run → PASS.
- [ ] **Step 5 (Z2): failing test** `ImageViewer.test.tsx` › `text_list_home_end_move_rows`: open the viewer on an image with ≥ 3 OCR lines, open the text panel (`T`), focus the text list, press `End` → the last row is active (`aria-activedescendant` points at it) and the shown image did not change; `Home` → the first row. Also `home_end_outside_text_list_still_flip_images` (existing behaviour) still passes.
- [ ] **Step 6:** implement in `ImageViewer.tsx`: when the key event comes from inside the text list, `Home`/`End` set the active row to first/last, `preventDefault`, and do not flip images.
- [ ] **Step 7:** run `npx vitest run src/popup/viewer/ImageViewer.test.tsx` → PASS.
- [ ] **Step 8 (Z3): failing test** `tests/store_open.rs` › `secure_delete_is_on`: open a temp store, `PRAGMA secure_delete` returns `1`. Implement by adding `PRAGMA secure_delete = ON;` to the pragmas run in `Store::open` after the key is set. Run → PASS.
- [ ] **Step 9 (Z4):** change `temp_store()` to retry `Store::open` up to 3 attempts on **any** error, 100 ms apart, each attempt on a fresh `tempfile::tempdir()`; on the final failure panic with `"Store::open failed after {n} attempt(s): {e}"`. Run `cargo test --manifest-path src-tauri/Cargo.toml --test store_open` → PASS.
- [ ] **Step 10:** tick Z1–Z4's backlog lines in `docs/BUGFIX-BACKLOG.md` ("a busy clipboard on the very first arm fails the start", "Viewer text list: no Home/End" (Home/End part), "`store_open` test flake", and add "Set `PRAGMA secure_delete = ON`" as done). Commit: `fix: retry a busy first queue arm, Home/End in the viewer text list, secure_delete, sturdier temp_store`.

### Task 2: Filter by app (T1)

**Files:**
- Modify: `src-tauri/src/store/search.rs` (`scope_sql` ~line 73, `Store::search` ~line 121)
- Test: `src-tauri/tests/store_search.rs`
- Modify: `src/popup/ItemRow.tsx` (app name ~line 67), `src/popup/ContextMenu.tsx`, `src/popup/menuActions.ts`, `src/store.ts` (query setter), and tests `src/popup/ContextMenu.test.tsx`, `src/popup/Popup.test.tsx` (or a new `src/popup/appfilter.test.tsx`)

**Interfaces:**
- Produces (Rust): `pub(crate) fn split_app_terms(text: &str) -> (Vec<String>, Vec<&str>)` in `search.rs` — returns (app names, remaining terms). An `app:` term with nothing after it is dropped from both.
- Produces (TS): `withAppFilter(query: string, app: string): string` in `src/popup/menuActions.ts` — removes every `app:` term from `query`, then returns `` `app:${app} ${rest}` `` trimmed of a trailing space only when `rest` is empty (result always ends with one space when rest is empty: `"app:chrome "`).
- Produces (TS): `appName(exe: string): string` (already in `ItemRow.tsx`; move it to `src/popup/menuActions.ts` and import it in both places).

- [ ] **Step 1: failing Rust tests** in `tests/store_search.rs` (seed items with `source_app` `chrome.exe`, `WindowsTerminal.exe`, `Code.exe`, `codex.exe`, and one with none):
  - `app_prefix_filters_by_source_app`: `app:chrome` → only the chrome items; `app:CHROME` → same (case-insensitive).
  - `app_prefix_is_a_prefix_match`: `app:windowst` → the WindowsTerminal items; `app:code` → Code.exe and codex.exe items.
  - `app_terms_are_ored`: `app:chrome app:code` → chrome + Code + codex items.
  - `app_prefix_combines_with_text_and_filter`: `app:chrome invoice` with `Filter::Links` → only chrome links containing "invoice"; also via the < 3-char LIKE path (`app:chrome in`).
  - `app_prefix_alone_lists_newest_first`: `app:chrome` → chrome items ordered by `last_copied_at DESC`.
  - `empty_app_prefix_is_ignored`: `app:` → same result as the empty query.
  - `app_prefix_special_chars_are_literal` (Review Focus 1): `app:%`, `app:_`, `app:'`, `app:\`, `app:x')--` return no rows and no error; an item with `source_app` `my_app.exe` is found by `app:my_`, and `app:my%` finds nothing.
  - `no_source_app_never_matches`: the item without a source app is never returned for any `app:` term.
- [ ] **Step 2:** run `cargo test --manifest-path src-tauri/Cargo.toml --test store_search app_` → FAIL.
- [ ] **Step 3:** implement: parse with `split_app_terms` at the top of `Store::search`; feed only the remaining terms to the empty/FTS/LIKE branch choice; add `AND (i.source_app LIKE ? ESCAPE '\' COLLATE NOCASE OR …)` to the shared scope for all three paths. Pattern = name with `\`, `%`, `_` escaped by `\`, plus `%`. Values must be **bound parameters**, never spliced into the SQL string.
- [ ] **Step 4:** run → PASS.
- [ ] **Step 5: failing TS tests:**
  - `menuActions` unit: `withAppFilter('', 'chrome') === 'app:chrome '`; `withAppFilter('invoice', 'chrome') === 'app:chrome invoice'`; `withAppFilter('app:code invoice', 'chrome') === 'app:chrome invoice'`; `appName('WindowsTerminal.exe') === 'WindowsTerminal'`.
  - `click_app_name_filters`: clicking the "chrome" label in a row sets the search box to `app:chrome `, focuses the search box with the caret at the end, calls `search_items` with that query, and does **not** paste or change the selected row.
  - `context_menu_show_only_from_app`: right-click an item with source app `chrome.exe` → menu has "Show only from chrome" right after "Preview"; choosing it does the same as the click. An item without a source app has no such entry.
- [ ] **Step 6:** implement: the label stays a `<span className="row-app">` with an `onClick` (stopPropagation + preventDefault on mousedown so the row isn't selected) and `cursor: pointer`; no nested button. The menu entry label is `` `Show only from ${appName(item.sourceApp)}` ``.
- [ ] **Step 7:** run `npx vitest run src/popup` → PASS; `npx tsc --noEmit` → clean.
- [ ] **Step 8:** commit `feat(search): filter by source app with app: and a clickable app name`.

### Task 3: Colour and JSON transforms in Rust (T2, T3 backend)

**Files:**
- Create: `src-tauri/src/colorfmt.rs`, `src-tauri/src/jsonfmt.rs` (register in `lib.rs`)
- Modify: `src-tauri/src/transform.rs` (enum ~line 8, `apply` ~line 19)

**Interfaces:**
- Produces: `pub struct Rgba { pub r: u8, pub g: u8, pub b: u8, pub a: f64 }`; `pub fn parse_color(s: &str) -> Option<Rgba>`; `pub fn to_hex(c: Rgba) -> String`; `pub fn to_rgb(c: Rgba) -> String`; `pub fn to_hsl(c: Rgba) -> String` in `colorfmt.rs`.
- Produces: `pub fn reflow(text: &str, indent: Option<usize>) -> Option<String>` in `jsonfmt.rs` (`None` indent = minified; returns `None` if `serde_json::from_str::<serde_json::Value>` fails or the top level isn't an object/array).
- Produces: `Transform::{ColorHex, ColorRgb, ColorHsl, JsonPretty, JsonMinify}` serialised camelCase as `colorHex`, `colorRgb`, `colorHsl`, `jsonPretty`, `jsonMinify` (match the existing serde attribute on the enum).

- [ ] **Step 1: failing tests** in `colorfmt.rs` — the shared table (Task 4 copies it verbatim):

| input | hex | rgb | hsl |
|---|---|---|---|
| `#5B5BD6` | `#5B5BD6` | `rgb(91, 91, 214)` | `hsl(240, 60%, 60%)` |
| `#fff` | `#FFFFFF` | `rgb(255, 255, 255)` | `hsl(0, 0%, 100%)` |
| `#5B5BD6FF` | `#5B5BD6` | `rgb(91, 91, 214)` | `hsl(240, 60%, 60%)` |
| `rgba(255, 0, 0, 0.5)` | `#FF000080` | `rgba(255, 0, 0, 0.5)` | `hsla(0, 100%, 50%, 0.5)` |
| `hsl(120deg 100% 25%)` | `#008000` | `rgb(0, 128, 0)` | `hsl(120, 100%, 25%)` |
| `rgb(300, -5, 0)` | `#FF0000` | `rgb(255, 0, 0)` | `hsl(0, 100%, 50%)` |
| `rgb(50% 0% 100% / 25%)` | `#8000FF40` | `rgba(128, 0, 255, 0.25)` | `hsla(270, 100%, 50%, 0.25)` |
| `#0000` | `#00000000` | `rgba(0, 0, 0, 0)` | `hsla(0, 0%, 0%, 0)` |

  Plus `parse_color("red") == None`, `parse_color("#12345") == None`. Rounding: half away from zero (`f64::round`); alpha printed with at most 2 decimals, trailing zeros dropped; hex upper-case; achromatic → hue 0, saturation 0%.
- [ ] **Step 2: failing tests** in `jsonfmt.rs`:
  - `reflow(r#"{"b":1,"a":[1.0,-0,1e3],"c":{}}"#, Some(2))` == `"{\n  \"b\": 1,\n  \"a\": [\n    1.0,\n    -0,\n    1e3\n  ],\n  \"c\": {}\n}"` (key order kept, empty `{}` inline, numbers verbatim).
  - `reflow("{\n  \"x\" : [ ]\n}", None)` == `{"x":[]}`.
  - strings kept byte for byte (Review Focus 4): `{"s":"a, b: {c} [d] \"q\" \\ é é"}` round-trips through `Some(2)` then `None` back to exactly the minified input.
  - duplicate keys kept: `{"a":1,"a":2}` minified stays `{"a":1,"a":2}`.
  - leading BOM dropped; `reflow("[1,", Some(2)) == None`; `reflow("42", Some(2)) == None`.
- [ ] **Step 3: failing tests** in `transform.rs`: `apply(Transform::ColorHex, "#5b5bd6", None) == "#5B5BD6"`; `apply(Transform::ColorRgb, "not a colour", None) == "not a colour"`; `apply(Transform::JsonMinify, "{ \"a\" : 1 }", None) == "{\"a\":1}"`; `apply(Transform::JsonPretty, "[1,", None) == "[1,"`.
- [ ] **Step 4:** run `cargo test --manifest-path src-tauri/Cargo.toml colorfmt jsonfmt transform` → FAIL.
- [ ] **Step 5:** implement. `parse_color` accepts exactly the shapes `detect.rs` `is_color` accepts (reuse its splitting rules; read it first) and clamps per the spec (channels 0–255, `%` channels scale ×2.55, s/l 0–100%, alpha 0–1 or `%`, hue mod 360 with optional `deg`). `reflow` is a single pass over the text that copies string tokens (with escapes) and number/literal tokens verbatim and rewrites only the whitespace between tokens; validate first with serde_json. The existing whitespace-only early return in `apply` stays.
- [ ] **Step 6:** run → PASS; clippy clean.
- [ ] **Step 7:** commit `feat(transform): colour HEX/RGB/HSL and order-keeping JSON format/minify transforms`.

### Task 4: Colour and JSON tools in the popup (T2, T3 UI)

**Files:**
- Modify: `src/lib/color.ts` (+ new `src/lib/color.test.ts`), create `src/lib/json.ts` + `src/lib/json.test.ts`
- Modify: `src/api.ts` (`PasteTransform` ~line 45), `src/popup/ContextMenu.tsx` (`PASTE_AS` ~line 23), `src/popup/Preview.tsx` (`prettyJson` ~line 10, `CodeBlock`, `case 'color'` ~line 70), `src/lib/highlight.ts`
- Test: `src/popup/ContextMenu.test.tsx`, `src/popup/Preview.test.tsx`, `src/lib/highlight.test.ts`

**Interfaces:**
- Consumes: Task 3's transform names `colorHex`, `colorRgb`, `colorHsl`, `jsonPretty`, `jsonMinify`.
- Produces: in `color.ts`: `type Rgba = { r: number; g: number; b: number; a: number }`, `parseColor(s: string): Rgba | null`, `toHex(c)`, `toRgb(c)`, `toHsl(c)` (strings), `contrastRatio(c: Rgba, bg: 'white' | 'black'): number` (unrounded), `wcagBadge(ratio: number): 'AAA' | 'AA' | 'AA large' | 'Fail'`. In `json.ts`: `reflowJson(text: string, indent: number | null): string | null`. In `highlight.ts`: `highlightCode` also returns the detected language display name (or `null` below the relevance threshold).

- [ ] **Step 1: failing tests:**
  - `color.test.ts`: the Task 3 table verbatim (parse + three outputs); `contrastRatio(parseColor('#5B5BD6')!, 'white').toFixed(1) === '5.4'`, black `'3.9'`; `wcagBadge(7) === 'AAA'`, `wcagBadge(6.99) === 'AA'`, `wcagBadge(4.5) === 'AA'`, `wcagBadge(3) === 'AA large'`, `wcagBadge(2.99) === 'Fail'`; alpha < 1 composites over the tested background (`rgba(0,0,0,0)` vs white → `1.0`).
  - `json.test.ts`: the Task 3 JSON cases verbatim, same outputs.
  - `ContextMenu.test.tsx`: Paste as for a colour item lists exactly `Plain text, HEX, RGB, HSL`; for a JSON item `Plain text, Formatted JSON, Minified JSON, UPPERCASE, lowercase, Title Case, Trimmed, One line`; for text/code/link unchanged. Choosing "HEX" calls `paste_item_as` with `colorHex`; "Formatted JSON" with `jsonPretty`.
  - `Preview.test.tsx`: colour preview shows `#5B5BD6`, `rgb(91, 91, 214)`, `hsl(240, 60%, 60%)`, "White 5.4:1 AA" and "Black 3.9:1 AA large" (exact copy per the label you choose; keep "5.4:1" and the badge text); JSON preview of `{"b":1,"a":1.0}` shows `"b": 1` before `"a": 1.0` (order and `1.0` kept); invalid or over-cap JSON shows the raw text; code preview shows a language label (e.g. "TypeScript") for a clear TypeScript sample and none for prose.
- [ ] **Step 2:** run `npx vitest run src/lib src/popup/ContextMenu.test.tsx src/popup/Preview.test.tsx` → FAIL.
- [ ] **Step 3:** implement: Preview's `prettyJson` uses `reflowJson(text, 2)` within the existing highlight caps; the colour preview lists the three values and a two-line contrast block (badge styled with theme tokens); `ContextMenu` builds the Paste as list per kind as tested. Rounding helper = half away from zero (`Math.sign(x) * Math.round(Math.abs(x))` style; values are non-negative).
- [ ] **Step 4:** run → PASS; `npx tsc --noEmit` clean.
- [ ] **Step 5:** commit `feat(popup): colour formats and contrast, order-keeping JSON preview, Paste as per kind, code language label`.

### Task 5: Duplicate key, newest copy wins, copy count (T4 core)

**Files:**
- Modify: `src-tauri/src/store/migrations.rs` (add `V4`, `LATEST_VERSION = 4`)
- Modify: `src-tauri/src/store/items.rs` (`text_hash` ~line 123, `insert_prepared` ~line 411, `append_text` ~line 483), `src-tauri/src/model.rs` (`ItemSummary`), the summary SELECTs
- Modify: `src/types.ts`, `src/popup/ItemRow.tsx`, `src/popup/Preview.tsx`
- Test: `src-tauri/tests/store_items.rs`, `src-tauri/tests/store_open.rs` (migration), `src/popup/Popup.test.tsx` or `Preview.test.tsx`

**Interfaces:**
- Produces: `pub fn text_key(t: &str) -> String` in `store/items.rs` (CRLF → LF, trailing spaces/tabs removed from every line, then the whole text trimmed of leading/trailing whitespace); `text_hash(t)` now hashes `"t" + text_key(t)`.
- Produces: V4 = `ALTER TABLE items ADD COLUMN copy_count INTEGER NOT NULL DEFAULT 1; CREATE TABLE app_state (key TEXT PRIMARY KEY, value TEXT NOT NULL);`
- Produces: `ItemSummary.copy_count: i64` → TS `Item.copyCount: number`.
- Produces: `pub(crate) fn absorb_into(tx: &rusqlite::Transaction, survivor: i64, other: i64) -> Result<(), StoreError>` in `store/items.rs`, extracted from `append_text`'s existing absorb code (moves board memberships with INSERT OR IGNORE, keeps a secret mark, sums `copy_count` and `use_count`, keeps the latest `last_used_at` and earliest created time, deletes `other`). Task 6 uses it.

- [ ] **Step 1: failing tests** (`tests/store_items.rs`):
  - `text_key_normalises_edges_and_line_ends`: `text_key("  a  \r\n\tb\t \n\n") == "a\n\tb"`; inner spacing kept: `text_key("a  b") == "a  b"`.
  - `whitespace_variants_are_one_item`: insert `"hello\n"`, then `"hello"`, then `"  hello  "` → one item; its text is `"  hello  "` (newest wins); `copy_count == 3`; it is first by `last_copied_at`.
  - `newest_copy_updates_search`: insert `"report v1 "`, then `"report v1"`; FTS search "report" returns the item; the stored text is `"report v1"`.
  - `duplicate_meta_rules`: a same-kind link duplicate keeps its link meta (title); a colour duplicate `"#fff"` then `"#fff\n"` stays kind color with `meta.color == "#fff"`; a duplicate whose new text detects as a different kind (seed an item with kind `text` and text `"{\"a\":1}"` written directly, then copy `"{\"a\":1}\n"`) gets kind `json`, new meta, and its link meta row (if any) deleted.
  - `secret_on_board_duplicate_stays_masked` (Review Focus 2): a secret item added to a board (so `expires_at` cleared), then a duplicate copy with surrounding whitespace marked secret by the capture rule → text replaced, still on the board, still secret, `expires_at` stays `None`, FTS body and title empty.
  - `non_secret_duplicate_of_secret_keeps_mark`: old secret with an expiry, new copy not detected as secret → mark and `expires_at` unchanged.
  - `image_duplicate_counts`: inserting the same image twice → `copy_count == 2`.
  - `whitespace_only_is_not_stored` (Review Focus 5): `"  \n\t "` → not stored, no error (same outcome type as today's empty text).
  - `append_text_collision_absorbs`: a collect item whose grown text's key equals another item's key absorbs that item via `absorb_into` (its boards move, `copy_count` sums).
  - `migration_v4_adds_copy_count`: a V3 database opens, migrates to 4, existing items read `copy_count == 1`, `app_state` exists.
- [ ] **Step 2:** run `cargo test --manifest-path src-tauri/Cargo.toml --test store_items --test store_open` → FAIL.
- [ ] **Step 3:** implement per the spec's "T4" and "Details settled" sections: on a hash match, `insert_prepared` updates `text`, `byte_size`, `last_copied_at`, `copy_count = copy_count + 1`, re-detects kind (from the prepared item) and applies the kind/meta rule, applies the secret rule (prepared secret → mark as at capture, no expiry while on a board; else keep any existing mark), and updates the FTS body/title (empty while secret). `append_text` and every other hash comparison use the new `text_hash`. Add `copy_count` to every `ItemSummary` SELECT.
- [ ] **Step 4:** run → PASS; full `cargo test --manifest-path src-tauri/Cargo.toml --no-fail-fast` green (the collect and secrets suites must still pass); clippy clean.
- [ ] **Step 5: failing TS tests:** a row with `copyCount: 3` shows `×3` in the row meta; `copyCount: 1` shows nothing; the preview info line shows `Copied 3 times` (and nothing for 1).
- [ ] **Step 6:** implement in `ItemRow.tsx` / `Preview.tsx` (theme tokens); add `copyCount` to `src/types.ts` and every test fixture factory that builds an `Item`.
- [ ] **Step 7:** run `npx vitest run` → PASS; `npx tsc --noEmit` clean.
- [ ] **Step 8:** commit `feat(dedupe): whitespace-insensitive duplicates, newest copy wins, copy count`.

### Task 6: One-time cleanup of existing duplicates (T4 pass)

**Files:**
- Create: `src-tauri/src/store/dedupe.rs` (register in `store/mod.rs`), `src-tauri/src/dedupe.rs` (register in `lib.rs`)
- Modify: `src-tauri/src/lib.rs` (startup, next to the secrets `upgrade_pass` call)
- Test: `src-tauri/tests/store_dedupe.rs` (new)

**Interfaces:**
- Consumes: Task 5's `text_key`, `text_hash`, `absorb_into`, `app_state` table.
- Produces: `pub struct DedupeReport { pub merged: usize, pub rehashed: usize }`; `impl Store { pub fn app_state_get(&self, key: &str) -> Result<Option<String>, StoreError>; pub fn app_state_set(&self, key: &str, value: &str) -> Result<(), StoreError>; pub fn dedupe_pass(&self, batch: usize) -> Result<DedupeReport, StoreError> }` in `store/dedupe.rs`; `pub fn startup_pass(app: &tauri::AppHandle, store: &Store)` in `dedupe.rs`.

- [ ] **Step 1: failing tests** (`tests/store_dedupe.rs`). Seed with rows written directly with **old-style** hashes (`sha256("t" + text with CRLF→LF)`, computed in the test) so they collide only under the new key:
  - `merges_whitespace_duplicates`: `"a"`, `"a\n"`, `" a "` (different `last_copied_at`) → one item left, the newest's text, `copy_count` = sum, `use_count` = sum, latest `last_used_at`, earliest created time; `DedupeReport { merged: 2, .. }`.
  - `merge_moves_boards`: the two older items on boards Work and Pinned → the survivor is on both, no duplicate memberships.
  - `merge_keeps_secret`: one merged item secret with no expiry → survivor secret, `expires_at` None, FTS body/title empty; all merged secrets with expiries → survivor keeps the latest expiry.
  - `rehashes_non_colliding`: an item `"b\n"` alone → its stored hash becomes `text_hash("b\n")`; `rehashed == 1`.
  - `images_untouched`: an image item keeps its hash.
  - `idempotent` (Review Focus 3): running `dedupe_pass` twice → the second report is `{ merged: 0, rehashed: 0 }` and the rows are identical.
  - `batches_small`: with `batch = 2` and 7 colliding groups, the result equals a run with `batch = 500`.
  - `app_state_roundtrip`: `app_state_set("dedupe_v1", "done")` then get → `Some("done")`.
- [ ] **Step 2:** run `cargo test --manifest-path src-tauri/Cargo.toml --test store_dedupe` → FAIL.
- [ ] **Step 3:** implement `dedupe_pass`: read `(id, text, last_copied_at, hash)` for text items (kind ≠ image); group by `text_hash(text)`; for each group with 2+ items, in batches of `batch` groups per transaction, `absorb_into(survivor, other)` for every non-newest item **before** writing any changed hash; then update the hashes that differ, in batches. `startup_pass`: if `app_state_get("dedupe_v1")` is `Some("done")` return; otherwise run on a named thread (`"dedupe-pass"`) after the secrets upgrade pass, log only the report counts, `app_state_set("dedupe_v1", "done")` on success, emit `history-changed` if `merged > 0`. On error, log the error kind and leave the flag unset.
- [ ] **Step 4:** run → PASS; full Rust suite green; clippy clean.
- [ ] **Step 5:** commit `feat(dedupe): one-time merge of existing whitespace duplicates`.

### Task 7: Docs

**Files:**
- Modify: `docs/QA.md`, `README.md`, `docs/FUTURE-FEATURES.md`, `docs/BUGFIX-BACKLOG.md` (if Task 1 missed anything)

- [ ] **Step 1:** `docs/QA.md`: new section "Tools batch owner checks" with one check per item: `app:` search and the clickable app name; Paste as HEX/RGB/HSL into a text editor; the contrast lines; Formatted/Minified JSON paste keeps key order; copy the same text with and without a trailing newline → one item with ×2; after first start on an existing history, whitespace duplicates are merged once (board items kept); queue start while another app holds the clipboard; Home/End in the viewer text list.
- [ ] **Step 2:** `README.md`: in the grouped Features tables add **Filter by app** (Find group: `app:chrome` or click the app name), **Colour tools** and **JSON tools** (Paste faster group: Paste as rows for colours and JSON, contrast in the preview), **Duplicates merged** (Keep group: whitespace-only differences become one item with a ×N count). Add `app:` to the popup shortcuts table and the new Paste as options where Paste as is described. Keep the existing structure.
- [ ] **Step 3:** `docs/FUTURE-FEATURES.md`: mark I7, I8, I12, I19 done "in the tools batch (version set at release)", add a "Done in the tools batch" block like the v0.1.5 one, and keep "Next up" empty.
- [ ] **Step 4:** commit `docs: tools batch QA checks, README features, roadmap`.
