# v0.1.3: select and copy text in screenshots (design)

**Status:** draft for the owner's review, 2026-12-05. A builder check has been run and its questions are answered below.
**Parent spec:** `docs/superpowers/specs/2026-12-01-hikae-design.md`. The viewer it builds on is the v0.1.1 design, `2026-12-04-image-viewer-design.md`.

## Intent

**The problem today.** The viewer's text panel (`T`) dumps every word Hikae read from a screenshot into one monospace column:
- menu labels, button captions and the line you care about all run together;
- the only action is "Copy text", which copies everything.

To get one error message out of a screenshot, the owner copies the whole dump and cleans it up somewhere else. The owner called it "clustered".

**Goal.** Copy exactly the part of a screenshot's text you want, quickly, by pointing at it.

**Prior art.**
- iOS/macOS Live Text and PDF readers: drag across words to select them.
- PowerToys Text Extractor and Windows 11 Snipping Tool "Text actions": a separate grab mode.
- Windows 10 has nothing built in.

## Goals
1. In the viewer, with the text panel open, drag across words **on the image** to select them, then copy just those words.
2. Make the text panel readable: a normal font, lines grouped into paragraphs, and a one-click copy for each line.
3. Link the image and the panel: hovering a panel line shows where it is on the image, and clicking it selects that line.

## Non-goals
- Fixing OCR mistakes. Hikae can't correct "conunits"; it only makes it easy to copy the part you want.
- Editing the text before copying.
- Text selection in the small preview pane (the popup's right side). Its "Copy text" button stays as is.
- Selecting text in images that have no word boxes yet. Older items get their word boxes from the existing backfill; until then the panel works as today.
- Rectangle (marquee) selection across columns. Selection follows reading order, which can pick up text from a neighbouring column. It might come later if that turns out to bother the owner.

## Anti-goals (would make this a failure even if it works)
- Dragging to move a zoomed-in image stops working, or feels worse.
- The viewer's keys change meaning. ←/→, Space, Esc, `T`, `+`/`−`/`0`/`1` and Enter behave as before, except where listed below.
- Copied text shows up as a new item in history. The existing "Copy text" doesn't record its own copy, so a copied selection mustn't either.
- Anything noticeably slower when opening the viewer on a large screenshot with many words, around 2,000.

## Constraints
- Windows 10/11, Tauri 2, React and TypeScript.
- No new dependencies.
- No clipboard content in logs.
- OCR data already exists:
  - `ItemDetail.ocrText` holds the lines joined by `\n`, in Windows OCR line order.
  - `ItemDetail.ocrWords` is a flat list `{t, x, y, w, h}` in original image pixels. It is `null` until scanned and `[]` when no words were found.
  - Words are stored line by line in the same order as the `ocrText` lines, but with no line index.
- Clipboard writes go through the backend (`clipboard::write_text`), which marks the write as Hikae's own, so it isn't captured.
- The popup keeps keyboard focus in the search input (`keepFocus` on viewer buttons). The window-level `handleKeyDown` routes keys while the viewer is open to `handleViewerKey`. That handler ignores every Ctrl/Alt/Meta combination today, so Ctrl+C and Ctrl+A are free in the viewer.
- `ZoomLayer` pans only when the image is zoomed beyond "fit". Double-click toggles zoom.

## Approaches considered
1. **Select on the image, plus a cleaner panel (picked).** You can see where the text is, so pointing at it is the fastest way to get it. The panel becomes a readable outline, linked to the image.
2. **Only clean up the panel.** Cheaper, but you'd still hunt through a wall of text for the line you want. Dropped.
3. **A separate "grab text" mode with its own shortcut, like PowerToys.** An extra step and another key to learn; selecting while `T` is open covers it. Dropped.

The owner picked approach 1 ("go with your pick").

## Design

### Lines and paragraphs (shared model)
Rebuild the OCR lines from data already stored. This is a pure function with no schema change and no re-scan.
- Split `ocrText` on `\n` into lines. Walk `ocrWords` in order and give each line words until their character count, ignoring whitespace, reaches that line's count, also ignoring whitespace. Matching by count, not exact text, survives a line whose text differs slightly from its words. *(My call.)*
- **Fallback:** if the totals don't match (the words' characters ≠ the lines' characters), drop the text walk for the whole item and group words geometrically. Words whose vertical centres fall within half a word-height of each other form a line, ordered left to right.
- Each line gets an id (its index), its words (with their indexes into `ocrWords`), its text and its bounding box.
- **Paragraphs:** consecutive lines form one paragraph when the gap between them is less than about one line height and their left edges roughly line up. The builder tunes the thresholds against real screenshots.
- The model is built once per opened item (memoised), not per render.

### Selection model
- A selection is a range of word indexes `[anchor, focus]` in reading order, the order of `ocrWords`.
- **Where it lives (my call).** The selection and the current item's line model go in the popup store (`store.ts`), alongside the other viewer state. That way the keyboard handler (`handleViewerKey`), the image layer and the panel all see the same selection.
  - `ImageViewer` hands the model to the store when the item's detail loads.
  - The store clears both in `flipViewer`, `closeViewer` and on `popup-shown`, and whenever the viewed item id changes, which also covers the thumbnail strip.
- **Detail refresh (my call).** No live refresh is needed. The word-box backfill only runs while the popup is hidden, so the viewer can't be open during it. If the detail does change, the model is rebuilt and the selection cleared.
- It belongs to the item being viewed:
  - flipping to another image (←/→, Home/End, the thumbnail strip) clears it;
  - closing the viewer clears it;
  - hiding the popup clears it.
- **Copied text.** The selected words, in order, joined with a space within a line and with `\n` between lines. When both neighbouring words are CJK, they're joined with no space (Japanese/Chinese OCR). Builder's call on the exact CJK test.

### On the image (text panel open)
These only apply while the text panel is open and the item has word boxes. With the panel closed, the image behaves exactly as today.
- **Cursor.** Over a word box, padded by a few pixels, the cursor is the text I-beam. Elsewhere it's the existing cursor: grab or grabbing when zoomed, the default at fit.
- **Pointer down on a word starts a selection.** Dragging extends the focus to the word nearest the pointer in reading order. Selected words get a filled highlight that's visually different from the search-hit outline; both can show at once.
  - The selection only appears once the pointer has moved a few pixels (about 3 px), so the first click of a double-click doesn't flash a one-word selection. *(My call.)*
  - A plain click on a word, with no movement, clears any existing selection and selects nothing.
- **Pointer down anywhere else** pans when zoomed (as today) and clears the selection.
- **Shift+drag always pans** when zoomed, even over text, and keeps the selection. This lets you move a dense, all-text screenshot. The owner chose "text wins, Shift moves". With Shift held over text, the cursor shows grab rather than the I-beam.
- **Double-click on a word** selects its whole line. Double-click anywhere else still toggles zoom.
- **Copy button.** A small "Copy" button floats just below the end of the selection, kept inside the stage. Clicking it copies the selection. It keeps focus like the other viewer buttons.
- The highlight lives in image coordinates, in the same layer as the search-hit boxes, so it follows zoom and pan.

### Text panel
The panel replaces the `<pre>` dump.
- **Font.** The normal UI font (not monospace), with paragraphs separated by a gap.
- **One row per OCR line.** Search hits stay marked inside the rows, as today.
- **Hovering a row** outlines that line's words on the image. If the image is zoomed so the line is off-screen, nothing scrolls; the outline is just not visible.
- **Clicking a row** selects that line, which shows on the image too. **Shift+click** extends the selection from the current anchor to that line.
- **Row copy icon.** Each row shows a ⧉ copy icon on hover, which copies that line only.
- **Rows that are part of the selection** are highlighted in the panel too, so both sides always show the same selection.
- **The panel has no native browser text selection.** One selection model is easier to reason about, and focus stays in the search input.
- **Buttons at the bottom.** "Copy selection" is disabled when nothing is selected. "Copy all" does the same as today's "Copy text".
- **Items without word boxes** (`ocrWords` is `null` or `[]` but `ocrText` exists): show the rows and "Copy all", but no row selection or image selection. Per-row copy still works.

### Keys (viewer open)
- **Ctrl+C** copies the selection if there is one and calls `preventDefault`. With no selection, Hikae does nothing and lets the browser's own copy happen; for example, text selected in the search box still copies. It never copies the image. It only applies while the text panel is open. *(My call.)*
- **Ctrl+A** with the text panel open selects all words.
- **Esc** clears the selection if there is one. Otherwise it closes the viewer, as today.
- **Space** closes the viewer as today, even with a selection. Today Esc and Space share one `case` in `handleViewerKey`; that `case` gets split.
- The viewer footer gains the hints "drag text to select", "Shift drag move" and "Ctrl C copy" while the panel is open.

### Copying
- **New backend command.** `copy_text_selection(id, text)` is a thin command that writes `text` through `clipboard::write_text`, so it's marked as Hikae's own write. Copied selections don't create history items, matching "Copy all". The frontend builds the text from the model.
  - `id` is passed only so the command can check the item exists and is an image. The builder may drop it if that check adds nothing.
- **Feedback.** After a copy, the button or icon that was used briefly shows "Copied" (about 1.2 s). No toast, and the popup stays open.
- **Failure.** If the clipboard write fails, the button shows "Couldn't copy". Nothing is logged except the error kind.

## Tests the builder should include (at least)
- **Line rebuild:**
  - matching lines and words;
  - the fallback when the counts differ;
  - CJK joining;
  - paragraph grouping on a synthetic layout.
- **Selection:**
  - a drag range in reading order, including a backwards drag;
  - double-click selects the line;
  - clicking off a word clears the selection;
  - flipping to another image clears it.
- **Keys:**
  - Ctrl+C with and without a selection;
  - Ctrl+A;
  - Esc clears the selection first, then closes;
  - with the panel closed, Ctrl+C does nothing and dragging still pans.
- **Panel:**
  - hovering a row outlines its words;
  - clicking and shift-clicking select;
  - the row copy icon copies one line;
  - "Copy all" is unchanged;
  - an item with no word boxes shows rows and "Copy all" only.
- **Pan:**
  - At zoom > fit, a pointer down off a word still pans.
  - Shift + pointer down on a word pans and keeps the selection.

## Left to the builder
- The paragraph thresholds, the hit padding around word boxes, the exact highlight colours (from existing theme tokens), and the Copy button's placement rules.
- Whether the line and paragraph model lives in `hits.ts` or a new `textModel.ts`.

## Release
- Version 0.1.3 in the three version files and `Cargo.lock`.
- A "v0.1.3 owner checks" section in `docs/QA.md`.
- A README line about selecting text in screenshots.
- A new entry in `docs/FUTURE-FEATURES.md`, marked done in v0.1.3.
