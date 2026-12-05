# v0.1.3 Select-and-Copy Text Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** In the image viewer, with the text panel open, let the owner select words on the screenshot (or lines in a readable panel) and copy just those. Ship it as v0.1.3, together with fixes from `docs/BUGFIX-BACKLOG.md`. The owner's rule (2026-12-05) is at least 5 items per version.

**Release bundle (v0.1.3):**
1. **Feature:** select and copy text in screenshots (Tasks 1-4).
2. **Fix:** OCR word boxes are scaled on both axes, so highlights line up vertically on new scans (Task 5).
3. **Fix:** an OCR re-scan that finds no text keeps the old text, instead of wiping it from search (Task 5).
4. **Fix:** flipping to another image no longer flashes the previous zoom for a frame (Task 6).
5. **Fix:** a zoomed image can't be dragged out of view (Task 6).
6. **Upgrade:** tray "Install Hikae X.Y.Z" opens Settings > About, so the download and any error are visible (Task 7).
7. **Fix:** a failed update install doesn't re-download every hour; it waits for the next 6-hourly check (Task 7).
8. **Polish:** the popup's gear button is flat at rest, like the filter chips (Task 7).

**Architecture:**
- A pure text model (`textModel.ts`) rebuilds lines and paragraphs from the stored `ocrText` and `ocrWords`, and turns a word range into text.
- The popup store holds the current item's model, the selection and the hovered line, so the keyboard handler, the image layer and the panel share one selection.
- A thin backend command writes the copied text as Hikae's own clipboard write.

**Tech Stack:** Tauri 2, Rust, React + TypeScript, zustand, Vitest + Testing Library.

**Spec:** `docs/superpowers/specs/2026-12-05-text-select-design.md`. Read it with this plan.

## Global Constraints
- Builds and tests run from PowerShell, never Git Bash.
- Don't launch the app.
- Never touch HKCU Run, `%APPDATA%\Hikae` or `%LOCALAPPDATA%\Hikae`. The owner's installed Hikae is running.
- No new dependencies. No clipboard content in logs. No timer more often than once a minute while idle. The 1.2 s "Copied" label is user-triggered, not idle.
- Copied text must not become a history item. Write it with `clipboard::write_text`, which records the self-write.
- Nothing changes with the text panel closed. The image pans, zooms and double-click-zooms exactly as in v0.1.2, and Ctrl+C/Ctrl+A do nothing in the viewer.
- Exact copy:
  - footer hints "drag text to select", "Shift drag move", "Ctrl C copy"
  - buttons "Copy", "Copy selection", "Copy all"
  - feedback "Copied" (about 1.2 s) and "Couldn't copy"
  - row copy icon `⧉` with `aria-label="Copy line"`
- Rust stays clippy-clean (`cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets`), and TypeScript stays clean under `npx tsc --noEmit`.
- Commits: Conventional Commits with a `Co-Authored-By` trailer naming the model. Never push. Stage files explicitly.

## Review Focus
1. **Turning the panel off (`T`) with a selection.** The selection clears, so a hidden selection can't be copied by Ctrl+C. Task 2 test: `closing_panel_clears_selection`.
2. **Ctrl+C with nothing selected while the search box has selected text.** The browser's own copy still happens: no `preventDefault` and no `copy_text` call. Task 2 test: `ctrl_c_without_selection_is_not_swallowed`.
3. **Flipping images (←/→) in the middle of a drag.** The selection clears, the drag ends without error, and no highlight from the old image shows on the new one. Task 3 test: `flip_during_drag_clears_selection`.
4. **A dense screenshot (about 2,000 words).**
   - Only the selected words' boxes are rendered as highlights, not one element per word.
   - `buildTextModel` runs once per item: it is memoised on `detail`.
   - Task 1 test: `builds_model_for_2000_words`, which checks correctness on the large input.
   - Task 3 test: `renders_only_selected_highlights`.
5. **Selection near the image edge.** The floating Copy button stays inside the stage. Task 3 test: `copy_button_stays_inside_stage`.

---

### Task 1: Text model (pure)

**Files:**
- Create: `src/popup/viewer/textModel.ts`
- Test: `src/popup/viewer/textModel.test.ts`

**Interfaces:**
- Consumes: `OcrWordBox` from `src/types.ts` (`{ t, x, y, w, h }`, in original image pixels).
- Produces:

```ts
export interface Box { x: number; y: number; w: number; h: number }
export interface TextLine { id: number; words: number[]; text: string; box: Box | null }
export interface TextModel {
  lines: TextLine[];
  paragraphs: number[][];   // line ids
  lineOfWord: number[];     // word index -> line id
  order: number[];          // word indexes in reading order (flattened lines[*].words)
  posOfWord: number[];      // word index -> position in `order`
}
/** Inclusive; anchor/focus are word indexes, compared by reading position (`posOfWord`). */
export interface WordRange { anchor: number; focus: number }

export function buildTextModel(ocrText: string, words: OcrWordBox[]): TextModel;
export function rangeText(model: TextModel, words: OcrWordBox[], range: WordRange): string;
export function lineRange(model: TextModel, wordIndex: number): WordRange;
export function linesRange(model: TextModel, fromLine: number, toLine: number): WordRange;
export function wordAt(words: OcrWordBox[], p: { x: number; y: number }, pad: number): number | null;
export function nearestWord(words: OcrWordBox[], p: { x: number; y: number }): number | null;
export function rangeWords(model: TextModel, range: WordRange): number[];
```

`rangeWords` returns the selected word indexes in reading order. It replaces any separate "bounds" helper.

**Step 1: Write the failing tests** in `textModel.test.ts`.

- `matches_words_to_lines_by_character_count`
  - Input: `ocrText = "No local changes\nPull 105 conunits"`, with words `No local changes Pull 105 conunits` given boxes on two rows.
  - Expect 2 lines: words `[0,1,2]` and `[3,4,5]`. Texts are the `ocrText` lines. Each line's `box` is the union of its word boxes.
- `falls_back_to_geometry_when_counts_differ`
  - Input: `ocrText = "abc"`, with words `ab` (y=0) and `cd` (y=40). The character totals differ.
  - Expect 2 lines grouped by vertical centre, each line's words ordered by x. Text is the words joined with a space.
- `joins_cjk_without_spaces`
  - Input: words `漢`, `字`, then `OK` on one line.
  - `rangeText` over all three gives `"漢字 OK"`.
- `range_text_spans_lines_with_newline`
  - On the first fixture, `rangeText(m, words, {anchor: 4, focus: 1})` (a backwards range) gives `"local changes\nPull 105"`.
- `groups_paragraphs_by_gap_and_left_edge`
  - Input: lines at y = 0, 20, 40 (height 16, x = 10), then a line at y = 200.
  - Expect `paragraphs` to be `[[0,1,2],[3]]`.
- `no_word_boxes_gives_text_only_lines`
  - `buildTextModel("a\nb", [])` gives 2 lines, each with `words: []` and `box: null`.
  - `lineOfWord` is `[]`.
- `word_at_uses_padding_and_nearest_extends`
  - `wordAt` hits a box when the point is within `pad` of it, and returns `null` beyond that.
  - `nearestWord` returns the closest box by centre distance.
- `line_range_and_lines_range`
  - `lineRange(m, 4)` is `{anchor: 3, focus: 5}`.
  - `linesRange(m, 1, 0)` covers words 0–5.
- `builds_model_for_2000_words`
  - Input: 100 lines of 20 words each.
  - Expect 100 lines, `lineOfWord.length === 2000`, and `lineOfWord[1999] === 99`.

**Step 2: Run the tests and watch them fail.**
`npx vitest run src/popup/viewer/textModel.test.ts` fails with "Cannot find module './textModel'".

**Step 3: Implement `textModel.ts`.**
- **Character-count walk.** Strip whitespace from each `ocrText` line and from each word. Give words to a line until its count is reached. If the totals over all lines and words differ, use the geometric fallback for the whole item.
- **Geometric fallback.** Sort words by vertical centre. Start a new line when a word's centre is more than half its height from the current line's mean centre. Within a line, order words by x.
  - The fallback re-orders words, but word indexes keep pointing into the original `ocrWords` array.
  - Ranges therefore compare by `posOfWord`, not raw index.
- **CJK test.** A character is CJK if it falls in U+3040–U+30FF, U+3400–U+4DBF, U+4E00–U+9FFF, U+AC00–U+D7AF or U+FF00–U+FFEF.
- **Paragraph rule.** A line joins the previous paragraph when its top is less than 1.0 × the previous line's height below that line's bottom, and their left edges differ by less than 2 × the line height.

**Step 4: Run the tests and watch them pass.** Run the same command, then `npx tsc --noEmit`.

**Step 5: Commit.** `feat(viewer): text model for OCR lines, paragraphs and word ranges`

### Task 2: Copy command, store selection, and keys

**Files:**
- Modify:
  - `src-tauri/src/commands.rs` (new command near `copy_ocr_text`, ~line 120)
  - `src-tauri/src/lib.rs` (register it next to `commands::copy_ocr_text`, ~line 404)
  - `src/api.ts` (next to `copyOcrText`, line 34)
  - `src/store.ts`
  - `src/popup/useKeyboard.ts` (`handleKeyDown` viewer routing, ~line 169; `handleViewerKey`, line 91)
- Test: a Rust unit test in `commands.rs`, `src/popup/keyboard.test.tsx`, and `src/store.test.ts` if it exists (otherwise put the store cases in `keyboard.test.tsx`).

**Interfaces:**
- Consumes: from Task 1, `TextModel`, `WordRange`, `buildTextModel`, `rangeText` and `rangeWords`.
- Produces:
  - **Rust:** `#[tauri::command(async)] pub fn copy_text(text: String) -> Result<(), String>`. It returns `Err("nothing to copy")` for empty or whitespace-only text, and otherwise calls `clipboard::write_text`. Factor the validation into `fn copy_payload(text: &str) -> Option<&str>` so it can be tested without the clipboard.
  - **TS api:** `export const copyText = (text: string) => invoke<void>('copy_text', { text });`
  - **Store state:**
    - `viewerText: { itemId: number; model: TextModel; words: OcrWordBox[] } | null`
    - `viewerSelection: { itemId: number; anchor: number; focus: number } | null`
    - `viewerHoverLine: number | null`
  - **Store actions:**
    - `setViewerText(itemId: number, model: TextModel, words: OcrWordBox[]): void`
    - `selectWords(range: WordRange | null): void`. It stamps the current `viewerItemId`.
    - `selectAllWords(): void`
    - `hoverLine(line: number | null): void`
    - `selectedText(): string | null`. It returns null unless the selection's `itemId` equals `viewerItemId` and `viewerText` is for that item.
  - **Clearing:** `viewerSelection` and `viewerHoverLine` clear in `closeViewer`, `flipViewer`, in `openViewer` when the id changes, in the `popup-shown` reset, and in `toggleViewerPanel` when it closes the panel. `viewerText` clears in `closeViewer` and the `popup-shown` reset.
  - **Shared helper for Tasks 3 and 4:** `export async function copyWithFeedback(text: string): Promise<'copied' | 'failed'>` in `src/popup/viewer/copy.ts`. It calls `copyText`, and on error returns `'failed'` and logs only `console.warn('copy failed', kind)` without the text.

**Step 1: Write the failing tests.**
- **Rust `copy_payload_rejects_blank`**
  - `copy_payload("")` and `copy_payload("  \n")` are `None`.
  - `copy_payload("x")` is `Some("x")`.
- **`ctrl_c_copies_selection`**
  - Setup: viewer open on an image, panel open, `setViewerText` with a 2-line model, `selectWords({anchor:0, focus:1})`.
  - Action: Ctrl+C on window.
  - Expect: `copy_text` invoked with `{ text: "<words 0-1 text>" }`, and `defaultPrevented` is true.
- **`ctrl_c_without_selection_is_not_swallowed`**
  - Setup: same, but no selection.
  - Expect: no `copy_text` call, and `defaultPrevented` is false.
- **`ctrl_c_with_panel_closed_does_nothing`**
  - Setup: a selection exists in the store, but the panel is closed.
  - Expect: no `copy_text` call.
- **`ctrl_a_selects_all_words`**
  - Setup: panel open.
  - Expect: after Ctrl+A, `viewerSelection` covers word 0 to the last word, and `defaultPrevented` is true.
- **`esc_clears_selection_then_closes`**
  - The first Esc clears the selection and the viewer stays open.
  - The second Esc closes it.
- **`space_closes_viewer_even_with_selection`**
- **`closing_panel_clears_selection`**
  - `T` with a selection: the panel closes and `viewerSelection` is null.
- **`flip_clears_selection`**
  - `ArrowRight` with a selection: `viewerSelection` is null.

**Step 2: Run the tests and watch them fail.**
- `cargo test --manifest-path src-tauri/Cargo.toml copy_payload` fails to compile.
- `npx vitest run src/popup/keyboard.test.tsx` shows the new cases failing.

**Step 3: Implement.**
- **Ctrl+C and Ctrl+A.** Put both in `handleKeyDown`'s viewer branch, before `handleViewerKey` (which returns on any Ctrl). Plain Ctrl only. Ignore repeat for Ctrl+C.
- **Esc and Space.** Split `case 'Escape': case ' ':` in `handleViewerKey`. Esc clears a live selection first, otherwise it closes. Space always closes.
- **Footer hints.** `ViewerFooter` in `ImageViewer.tsx` shows the three hints from the Global Constraints, but only while `viewerPanelOpen`. Read it from the store.

**Step 4: Run the tests and watch them pass.** Then run the full `npm test`, `cargo test`, clippy and `tsc`.

**Step 5: Commit.** `feat(viewer): copy a text selection with Ctrl+C, select all with Ctrl+A`

### Task 3: Select on the image (ZoomLayer)

**Files:**
- Modify:
  - `src/popup/viewer/ZoomLayer.tsx` (the pointer handlers at ~lines 95–120, the hits layer at ~line 158)
  - `src/popup/viewer/ImageViewer.tsx` (call `setViewerText` when `detail` loads)
  - `src/styles/viewer.css`
- Test: `src/popup/viewer/ZoomLayer.test.tsx`

**Interfaces:**
- Consumes:
  - From Task 1: `wordAt`, `nearestWord`, `lineRange` and `rangeWords`.
  - From Task 2: the store fields and actions, and `copyWithFeedback`.
- Produces: no new exports. The highlight elements use `className="viewer-sel"`, the line outline uses `className="viewer-line-hover"`, and the button is `<button className="viewer-copy">Copy</button>`.

**Step 1: Write the failing tests.**

The image layer only behaves this way while the panel is open, and only for items whose `ocrWords` is not empty. Mock the stage's `getBoundingClientRect` the way the existing ZoomLayer tests do.

- **`drag_over_words_selects_range`**
  - Action: pointer down on word 1, move 10 px onto word 3, pointer up.
  - Expect: the selection is `{anchor:1, focus:3}`, and 3 `.viewer-sel` elements are rendered.
- **`click_without_move_clears_and_selects_nothing`**
  - Setup: an existing selection.
  - Action: pointer down and up on a word with no move.
  - Expect: the selection is null.
- **`double_click_word_selects_line_and_does_not_zoom`**
  - Expect: the selection is the word's `lineRange`, and the scale is unchanged.
- **`double_click_off_word_still_zooms`**
- **`pointer_down_off_word_pans_when_zoomed_and_clears`**
- **`shift_drag_over_word_pans_and_keeps_selection`**
- **`panel_closed_drag_over_word_pans_as_before`**
  - Setup: zoomed in, panel closed.
  - Expect: the drag pans, and no selection is made.
- **`renders_only_selected_highlights`**
  - Setup: 2,000 words and a selection of 5.
  - Expect: exactly 5 `.viewer-sel` elements.
- **`copy_button_copies_and_shows_copied`**
  - Click `Copy`: `copy_text` is invoked, and the button reads "Copied".
- **`copy_button_stays_inside_stage`**
  - Setup: the selection ends at the bottom-right corner of the image.
  - Expect: the button's computed left/top stays within the stage box.
- **`flip_during_drag_clears_selection`**
  - Action: pointer down on a word, move, then `ArrowRight` before pointer up, then pointer up.
  - Expect: no error and no `.viewer-sel`.
- **`hover_line_outlines_words`**
  - Setup: `hoverLine(0)` in the store.
  - Expect: a `.viewer-line-hover` element over line 0's box.

**Step 2: Run the tests and watch them fail.**
`npx vitest run src/popup/viewer/ZoomLayer.test.tsx`

**Step 3: Implement.**
- **Coordinates.** Convert the pointer to image coordinates with the existing `localPoint` and the inverse of `{tx, ty, scale}`.
- **Word hit padding** is 4 image pixels.
- **Drag threshold** is 3 screen pixels.
- **Cursor.** Use `text` over a word while the panel is open and Shift isn't held. Otherwise use the existing grab/grabbing logic.
- **"Copied" label.** Revert it after 1200 ms with a `setTimeout`, and clear the timeout on unmount.
- **Building the model.** `ImageViewer` builds the model with `useMemo(() => buildTextModel(detail.ocrText ?? '', detail.ocrWords ?? []), [detail])`, then calls `setViewerText`.

**Step 4: Run the tests and watch them pass.** Then run the full `npm test` and `tsc`.

**Step 5: Commit.** `feat(viewer): drag across words on a screenshot to select them`

### Task 4: Readable text panel (OcrPanel)

**Files:**
- Modify:
  - `src/popup/viewer/ImageViewer.tsx` (`OcrPanel`, lines 68–90)
  - `src/styles/viewer.css` (`.viewer-ocr pre` → row styles)
- Test: `src/popup/viewer/ImageViewer.test.tsx`

**Interfaces:**
- Consumes:
  - From Task 1: `linesRange`.
  - From Task 2: the store's `viewerText`, `viewerSelection`, `selectWords`, `hoverLine` and `selectedText`, plus `copyWithFeedback`.
  - Existing: `copyOcrText(id)` for "Copy all", and `highlightSegments` and `searchTerms` from `hits.ts`.
- Produces: no new exports.

**Step 1: Write the failing tests.**
- **`panel_shows_paragraphs_in_ui_font`**
  - Expect: no `<pre>`, one element with `className="viewer-para"` per paragraph, and one `role="button"` row per line with the line's text.
- **`row_hover_sets_hover_line`**
  - mouseenter on row 1 gives `viewerHoverLine === 1`.
  - mouseleave sets it back to null.
- **`row_click_selects_line_shift_click_extends`**
  - Clicking row 0 selects `linesRange(m, 0, 0)`.
  - Shift+click on row 2 selects `linesRange(m, 0, 2)`.
- **`row_copy_icon_copies_one_line`**
  - Clicking `aria-label="Copy line"` on row 1 invokes `copy_text` with row 1's text.
  - It does not change the selection.
- **`copy_selection_disabled_without_selection`**
  - "Copy selection" is disabled with no selection, and enabled with one.
  - Clicking it invokes `copy_text` and shows "Copied".
- **`copy_all_unchanged`**
  - "Copy all" invokes `copy_ocr_text` with the item id.
- **`no_word_boxes_rows_and_copy_all_only`**
  - Setup: `ocrWords: []` with `ocrText` present.
  - Expect: rows render. Clicking a row selects nothing. "Copy selection" is absent. "Copy line" works.
- **`search_hits_still_marked_in_rows`**
- **`copy_failure_shows_couldnt_copy`**
  - Setup: `copy_text` rejects.
  - Expect: the button reads "Couldn't copy".

**Step 2: Run the tests and watch them fail.**
`npx vitest run src/popup/viewer/ImageViewer.test.tsx`

**Step 3: Implement.**
- Rows keep focus in the search input: use `onMouseDown={keepFocus}`, as the existing viewer buttons do.
- The panel sets `user-select: none`.
- Rows that are part of the selection get the class `selected`.

**Step 4: Run the tests and watch them pass.** Then run the full `npm test` and `tsc`.

**Step 5: Commit.** `feat(viewer): readable text panel with line copy and linked selection`

### Task 5: OCR fixes (word-box scaling, empty re-scan)

**Files:**
- Modify: `src-tauri/src/ocr.rs`:
  - `scale_words` (~line 94) and its caller (~line 87)
  - `backfill_step_with` (~line 267)
- Modify: `src-tauri/src/store/boards.rs` (`set_ocr` ~line 173), only if the keep-old-text rule fits better there.
- Test: unit tests in `ocr.rs` and the store tests.

**Interfaces:**
- Produces: `pub(crate) fn scale_words(words: Vec<OcrWordBox>, fx: f32, fy: f32) -> Vec<OcrWordBox>`.
  - x/w scale by `fx`; y/h scale by `fy`.
  - The caller passes `original_width / w` and `original_height / h`.

- [ ] **Step 1: Write the failing tests.**
  - `scale_words_uses_separate_axes`: box `{x:10,y:10,w:10,h:10}` with `fx=2.0`, `fy=3.0` gives `{20,30,20,30}`.
  - Update `scale_words_maps_back_to_original` to the new signature.
  - `rescan_with_no_text_keeps_old_text`:
    - Given: an image item with OCR text "hello".
    - When: a backfill re-scan returns empty text and no words.
    - Then: the item's OCR text is still "hello", and searching "hello" still finds it.
    - The words become `[]`; only the text is kept.
- [ ] **Step 2: Run the tests and watch them fail.** `cargo test --manifest-path src-tauri/Cargo.toml scale_words` and `... rescan_with_no_text`. Expect a compile error or failed assertions.
- [ ] **Step 3: Implement.** Existing stored boxes are not recomputed; only new scans and backfills benefit.
- [ ] **Step 4: Run the tests and watch them pass.** Then full `cargo test` and clippy `--all-targets`.
- [ ] **Step 5: Commit.** `fix(ocr): scale word boxes per axis and keep old text when a re-scan finds none`

### Task 6: Viewer zoom fixes (flip flash, unclamped pan)

**Files:**
- Modify: `src/popup/viewer/ZoomLayer.tsx`:
  - the view reset `useEffect(() => setView(null), [item.id])` (~line 48)
  - the pan in `onPointerMove` (~line 111)
- Modify: `src/popup/viewer/zoom.ts` (the new pure clamp).
- Test: `src/popup/viewer/zoom.test.ts`, `src/popup/viewer/ZoomLayer.test.tsx`

**Interfaces:**
- Produces: `export function clampPan(view: { scale: number; tx: number; ty: number }, img: { w: number; h: number }, stage: { w: number; h: number }): { scale: number; tx: number; ty: number }` in `zoom.ts`.
  - On an axis where the scaled image is larger than the stage: clamp so no gap opens between an image edge and the stage edge.
  - On an axis where it's smaller: centre it.
  - Use the same `tx`/`ty` convention as the existing view math in `zoom.ts`.

- [ ] **Step 1: Write the failing tests.**
  - `clamp_keeps_large_image_covering_stage`: image 2000x1000 at scale 1, stage 800x600. A `tx` past either edge is clamped, so the image's left edge stays at or left of the stage's left edge, and the same for the right edge.
  - `clamp_centres_small_axis`: when the scaled height is less than the stage height, `ty` centres it.
  - `flip_resets_view_before_paint`: render zoomed in on item A, then rerender with item B. The first committed transform for B is the fit view. Assert synchronously after `rerender`, with no flush of passive effects.
  - `pan_is_clamped_to_keep_image_visible`: a drag of 5000 px leaves the transform within the clamp.
- [ ] **Step 2: Run the tests and watch them fail.** `npx vitest run src/popup/viewer/zoom.test.ts src/popup/viewer/ZoomLayer.test.tsx`
- [ ] **Step 3: Implement.**
  - Reset the view in a `useLayoutEffect` keyed on `item.id`, or key the view state by item id.
  - Apply `clampPan` in `onPointerMove`.
  - Only pan is clamped, not zoom-at-point.
- [ ] **Step 4: Run the tests and watch them pass.** Then full `npm test` and `tsc`.
- [ ] **Step 5: Commit.** `fix(viewer): reset zoom before painting a flipped image and keep a panned image in view`

### Task 7: Updater and tray upgrades, gear polish

**Files:**
- Modify: `src-tauri/src/updater.rs`:
  - `install_from_tray` (~line 394)
  - `UpdateState`
  - the scheduler's non-due install
  - `install_when_idle`'s failure branches
- Modify: `src/styles/popup.css` (`.gear` ~line 123)
- Test: unit tests in `updater.rs`

**Interfaces:**
- Produces: `pub fn retry_install_allowed(failed_at_ms: Option<i64>, now_ms: i64) -> bool`.
  - True when `failed_at_ms` is `None`, or when at least the existing 6-hour check interval has passed since it.
  - Reuse the existing interval constant; don't add a new value.
- `UpdateState` gains an install-failure timestamp:
  - set when the download or `update.install` fails in `install_when_idle`;
  - cleared when a new version is found.

- [ ] **Step 1: Write the failing tests.**
  - `retry_after_failed_install_waits_for_next_check`:
    - `retry_install_allowed(None, t)` is true.
    - `Some(t)` at `t + 1h` is false.
    - `Some(t)` at `t + 6h` is true.
  - `new_version_clears_install_failure`, through whatever pure helper records "found".
- [ ] **Step 2: Run the tests and watch them fail.** `cargo test --manifest-path src-tauri/Cargo.toml retry_after_failed_install`
- [ ] **Step 3: Implement.**
  - The scheduler's non-due install path (auto on, update pending) also requires `retry_install_allowed`. Due checks install as before.
  - `install_from_tray` first calls `tray::open_settings_at(app, Some("about"))`, like `check_from_tray`, so About shows "Installing..." or the error.
  - `.gear`: `background: transparent` at rest, keeping the chip-like hover colour.
- [ ] **Step 4: Run the tests and watch them pass.** Then full `cargo test`, clippy and `npm test`.
- [ ] **Step 5: Commit.** `fix(updater): back off after a failed install and show tray installs in About`

### Task 8: v0.1.3 - version and docs

**Files:**
- Modify:
  - Version files: `package.json`, `package-lock.json` (top-level and `packages[""]`), `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock` (via one `cargo build`), and the version line in `src-tauri/tauri.conf.json`.
  - Docs: `docs/QA.md`, `README.md`, `docs/FUTURE-FEATURES.md`.

**Step 1: Bump the version** to `0.1.3` everywhere. Run `cargo build --manifest-path src-tauri/Cargo.toml`; the only change in `Cargo.lock` should be the `hikae` line.

**Step 2: Update the docs.**
- **`QA.md`** gets a section, "v0.1.3 owner checks":
  - Drag over words to select them, and Copy pastes only those words.
  - Double-click selects a line.
  - Shift+drag moves a zoomed image over text.
  - Ctrl+C and Ctrl+A work, and Esc clears the selection, then closes the viewer.
  - Panel rows: hover outlines the line on the image, click and shift-click select, and ⧉ copies one line.
  - "Copy all" works as before.
  - With the panel closed, the viewer behaves as in v0.1.2.
  - Copied text doesn't appear as a new history item.
  - Also check the Task 5-7 fixes:
    - A flipped image doesn't flash the old zoom.
    - A panned image can't leave the view.
    - Tray "Install Hikae X.Y.Z" opens About.
    - The gear is flat at rest.
- **`README.md`**: one bullet under the image viewer about selecting and copying text in screenshots.
- **`docs/BUGFIX-BACKLOG.md`**: tick off the backlog items fixed in Tasks 5-7. The release bundle at the top of this plan lists them.
- **`docs/FUTURE-FEATURES.md`**: also replace the "Agreed order towards the public launch" section with a features-only "Next versions" order:
  1. v0.1.3 (this release)
  2. I15 grab text from screen
  3. I3 auto-hide secrets
  4. I2 clean links
  5. the rest

  Keep the L1-L6 table, renamed "Launch checklist (reference only)", and remove the "Post on LinkedIn/Reddit" step.
- **`FUTURE-FEATURES.md`**: add "A3 — Select and copy text in screenshots: done in v0.1.3" under Block A, and update the Shipped line.

**Step 3: Run the full suites.** `cargo test`, clippy, `npm test` and `tsc`. Don't launch the app.

**Step 4: Commit.** `chore(release): v0.1.3`

**Owner, after merge:** push `main`, then publish release `v0.1.3` from the GitHub UI (tag `v0.1.3`, target `main`, latest).
