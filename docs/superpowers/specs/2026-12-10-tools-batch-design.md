# Tools batch: filter by app, colour tools, JSON tools, duplicate cleanup, four fixes (design)

**Status:** the owner said "go with your pick" (2026-12-10) for I7, I8, I12, I19 plus backlog fixes. Every choice below is *my call*; the owner can correct any of it.

**Parent spec:** `docs/superpowers/specs/2026-12-01-hikae-design.md`. **Roadmap:** `docs/FUTURE-FEATURES.md` (I7, I8, I12, I19).

**Version:** none. Per the owner's rule, the version is set only when the owner says they are releasing (last published + 1). No version files change in this batch.

## Release
8 items (owner's rule: at least 5 per release).
1. **T1 Filter by app** (I7).
2. **T2 Colour tools** (I8).
3. **T3 JSON tools** (I12).
4. **T4 Duplicate cleanup** (I19).
5. **Z1** Paste queue start retries a busy clipboard.
6. **Z2** Viewer text list: Home/End.
7. **Z3** Deleted items are overwritten on disk (`secure_delete`).
8. **Z4** The store-open test flake.

## Intent
Small tools for the owner's top uses (links, code, repeated copies) that make the history cleaner and faster to narrow down. Win+V has none of them.

## Anti-goals (all items)
- **Changing what the user copied** without asking: the stored text of an item is only ever replaced by a newer copy of the same item (T4), never rewritten by a tool.
- **Reordering or rewriting JSON**: formatting keeps key order, number text and string text exactly.
- **Slower capture or search**: no extra pass over history on each copy; the one-time cleanup (T4) runs once in the background.
- **Logging content**: logs carry ids and counts only.

## T1 — Filter by app (I7)

### Today
Each item stores `items.source_app` as the exe file name (`chrome.exe`); the row shows it without `.exe` ("chrome"). Nothing filters by it.

### Behaviour (my calls)
- **Search prefix `app:`.** A search term `app:<name>` keeps only items whose `source_app` starts with `<name>` (case-insensitive; `app:chrome` matches `chrome.exe`, `app:windowst` matches `WindowsTerminal.exe`). Several `app:` terms are OR-ed. Other terms search as today. `app:` with nothing after it is ignored. LIKE wildcards in `<name>` (`%`, `_`) are escaped.
- `app:` terms combine with the filter chips, a board scope and the text terms. A query of only `app:` terms lists that app's items newest first (the empty-query path with the app scope).
- **Click the app name in a row** ("chrome" in the row meta): the search box becomes `app:chrome ` (replacing any existing `app:` terms, keeping other text), the caret goes to the end, and the search box gets focus. The click doesn't select or paste the row. The name is a plain element with a click handler and a pointer cursor, not a nested button (keeps the row markup valid, same rule as X4).
- **Keyboard:** the right-click menu gets **"Show only from chrome"** (the app name filled in) for items with a source app, after "Preview". It does the same as the click.
- Items with no source app never match an `app:` term.
- Footer/empty state: when an `app:` search finds nothing, the empty message is the usual one.

## T2 — Colour tools (I8)

### Today
Colour items (`kind = 'color'`) are detected from `#hex` (3/4/6/8 digits), `rgb()/rgba()`, `hsl()/hsla()`; `meta.color` holds the trimmed original text. Row and preview show a swatch and the text.

### Behaviour (my calls)
- **Paste as for colour items** shows: **Plain text**, **HEX**, **RGB**, **HSL** (the case transforms, Trimmed, One line are hidden for colours: they do nothing useful there).
  - HEX: `#RRGGBB` upper-case, or `#RRGGBBAA` when alpha < 1.
  - RGB: `rgb(91, 91, 214)`, or `rgba(91, 91, 214, 0.5)` when alpha < 1.
  - HSL: `hsl(240, 60%, 60%)` with whole numbers, or `hsla(…, 0.5)` when alpha < 1.
  - Alpha prints with up to 2 decimals, trailing zeros dropped.
  - Implemented as new `Transform` variants in `transform.rs` (`ColorHex`, `ColorRgb`, `ColorHsl`) with a colour parser in Rust that accepts exactly what `detect.rs` accepts. If parsing fails, the transform returns the text unchanged.
- **Preview for colour items** adds, under the swatch:
  - the three values (HEX, RGB, HSL) as read-only text lines;
  - **contrast** against white and black: the ratio (WCAG 2.x relative luminance, one decimal, e.g. "4.6:1") and a badge "AAA" (≥ 7), "AA" (≥ 4.5), "AA large" (≥ 3) or "Fail". For a colour with alpha < 1, contrast is computed for the colour composited over the background it is tested against.
  - Computed in TS for the preview (pure functions in `src/lib/color.ts`, unit-tested); Rust does the paste conversion. Both use the same rounding rules and are tested with the same sample values.

## T3 — JSON tools (I12)

### Today
JSON items (`kind = 'json'`) are pretty-printed in the preview with `JSON.stringify(JSON.parse(text), null, 2)` (which changes number text like `1.0` → `1` and drops duplicate keys) and highlighted with highlight.js auto-detect. Paste as offers the text transforms.

### Behaviour (my calls)
- **Paste as for JSON items** adds **Formatted JSON** (2-space indent) and **Minified JSON** after "Plain text".
- **Formatting is a reflow, not a re-encode:** a small tokenizer in Rust (`transform.rs`) walks the text, copies strings and numbers byte for byte, and only changes whitespace between tokens. Key order, duplicate keys, number text (`1.0`, `1e3`) and escapes are kept. The text must parse with `serde_json` first; if it doesn't, the transform returns the text unchanged. (serde_json's `Value` would sort keys here, because `preserve_order` is off; don't use it to print.)
- **Preview** uses the same reflow for JSON (a TS port of the tokenizer in `src/lib/json.ts`) instead of `JSON.parse`/`stringify`, so the preview shows exactly what "Formatted JSON" pastes.
- **Code preview** shows the detected language name ("TypeScript", "Python"…) at the top right of the code block when highlight.js detects one above the existing relevance threshold; nothing otherwise.
- Code items get no new transforms (One line already exists).

## T4 — Duplicate cleanup (I19)

### Today
Text dedupe hashes `"t" + text` with CRLF folded to LF; a copy differing only in surrounding whitespace (a trailing newline, a leading space) becomes a new item. Images hash their decoded pixels, so a re-copied screenshot already dedupes. A duplicate only bumps `last_copied_at`. There is no copy count.

### Behaviour (my calls)
- **Looser text key.** The text hash uses a normalised form: CRLF → LF, trailing spaces and tabs removed from every line, then leading and trailing blank space of the whole text removed. Inner spacing and indentation of inner lines are kept. (Links are already trimmed by Y1.) Empty-after-normalising text keeps today's behaviour (not stored).
- **Newest copy wins.** When a copy matches an existing item, the item's stored text becomes the new copy's text (so a paste gives exactly what was copied last, trailing newline or not), its search text updates, and it moves to the top as today. Kind is re-detected from the new text only if the old and new kinds differ; otherwise meta is kept.
- **Copy count.** New column `items.copy_count INTEGER NOT NULL DEFAULT 1` (migration V4). Each duplicate copy adds 1. The row shows **"×3"** in the row meta when the count is above 1; the preview info line shows "Copied 3 times".
- **One-time cleanup of existing history.** At startup, if not yet done, a background pass recomputes the text hash of every text item with the new rule and merges items that now collide:
  - the newest item (by `last_copied_at`) survives with its text;
  - `copy_count` is the sum, `use_count` the sum, `last_used_at` the latest, `first`/created time the earliest;
  - board memberships move to the survivor (no duplicates);
  - if any merged item is secret, the survivor stays secret, with no `expires_at` if any merged item had none (never deletes history early);
  - link meta and OCR of the survivor are kept.
  - It runs in batches (500 items per transaction) so the store lock is never held long, logs only counts, and records completion so it runs once (a DB flag in a new `app_state(key, value)` table created by V4, not settings.json, so a settings save failure can't make it run again).
  - Emits `history-changed` when it merged anything.
- **Secrets, collect, queue.** Every place that compares hashes uses the new key: capture dedupe, `append_text` (collect), the secret upgrade pass. The absorb rules from collect (an absorbed duplicate's boards move, a secret mark stays) apply unchanged.
- Images are unchanged (pixel hash), but now also count copies.

## Details settled after the builder check (my calls)

**T4 and secrets.** Secret text lives in `items.text` like any item (the whole DB is SQLCipher-encrypted); only its FTS body and title are empty. No crypto path is involved.
- On a duplicate copy, the new copy is checked with the capture secret rule. If it is a secret, the item is marked as at capture (kind label, `expires_at` per the TTL unless the item is on a board). If it isn't but the old item was secret, the mark and its `expires_at` stay. While an item is secret its FTS body and title stay empty; a non-secret item's FTS body is updated to the new text.
- Cleanup merge: the survivor is secret if any merged item was. `expires_at` is cleared if any merged item had none, otherwise the latest one is kept.

**T4 and hash collisions.** `hash` is UNIQUE.
- Capture: the new key is computed before insert; a match is a duplicate (the path above).
- `append_text` (collect): the grown text's key is computed with the new rule; a collision uses the existing absorb rule (the other item is merged into the collect item, boards move, a secret mark stays).
- Cleanup: load `(id, new key)` for every text item first, group by new key, and for each group with 2+ items merge into the survivor and delete the others **before** writing any changed hash. Then update the remaining items whose hash changed. Batches of 500 groups or updates per transaction.
- No other place changes an item's text after capture (Paste as never saves; link cleaning happens before the key is computed).

**T4 cleanup state.** `app_state` holds one key, `dedupe_v1 = done`, written after the pass finishes. A pass cut short by quitting simply runs again from the start next time (every step is idempotent). Images are skipped (their key doesn't change).
- A queue or collect session that refers to a merged-away id behaves as it does for a deleted item today (the queue skips it; collect starts a new item).

**T4 kind and meta.** On a duplicate, the new text is detected. Same kind: meta and link meta are kept, except `meta.color` is set to the new text for colours. Different kind: kind and meta are replaced and any link meta is deleted.

**T1 matching.** The `app:` condition is a `LIKE '<name>%' ESCAPE '\'` (case-insensitive) added to the shared scope SQL, so the empty, FTS and LIKE paths all honour it. A term is `app:` followed by non-space characters; no quoting. Clicking a row's app name fills the name without `.exe`; it is a prefix match, so `code` also matches `codex.exe` (accepted).

**T2 numbers.**
- Parsing clamps: RGB channels to 0–255 (`50%` channels scale to 0–255), saturation and lightness to 0–100%, alpha to 0–1 (`50%` alpha = 0.5), hue taken modulo 360 (`deg` allowed).
- Rounding is half away from zero for every printed number (`f64::round` in Rust, an equivalent helper in TS; all values are non-negative).
- Achromatic colours print hue 0 and saturation 0%.
- A shared test table (same inputs, same outputs in Rust and TS) includes at least: `#5B5BD6` → `rgb(91, 91, 214)` / `hsl(240, 60%, 60%)`; `#fff` → `#FFFFFF`, `hsl(0, 0%, 100%)`; `rgba(255, 0, 0, 0.5)` → `#FF000080`, `hsla(0, 100%, 50%, 0.5)`; `hsl(120deg 100% 25%)` → `#008000`, `rgb(0, 128, 0)`; `rgb(300, -5, 0)` → `#FF0000`.
- Contrast: white on `#5B5BD6` is about 5.4:1 (AA), black is about 3.9:1 (AA large); the table pins the exact one-decimal values.

**T3 details.** Formatted/Minified are offered for `kind = 'json'` items only, which are always an object or array. A leading BOM is dropped. Empty `{}` and `[]` stay inline. The preview reflows only within the existing highlight caps (100 KB, 2000 lines); past them, or if the text doesn't parse, it shows the raw text as today.

**Paste as menu.** The submenu stays hard-coded per kind in TS (`ContextMenu.tsx`), as today; the new transforms are new `PasteTransform` values mirrored in the Rust `Transform` enum.

**Z3.** Only future deletes are overwritten; already-free pages are cleaned by the existing periodic `VACUUM`. No extra vacuum is forced.

## Fixes (Z1–Z4)
- **Z1.** `start_paste_queue`: when the very first arm finds the clipboard busy, retry up to 3 times, 300 ms apart (same as a re-arm), before failing the start with the existing note.
- **Z2.** Viewer text panel list: **Home** and **End** move to the first and last row.
- **Z3.** The store sets `PRAGMA secure_delete = ON` when it opens, so deleted items (expired secrets included) are overwritten on disk.
- **Z4.** The test helper `temp_store()` retries `Store::open` up to 3 times on any error (not only I/O), 100 ms apart, each on a fresh temp directory; on failure it panics with the real error text.

## Constraints
- Windows 10/11, Tauri 2, Rust, React/TS. **No new crates or npm packages.** No new Cargo features (turning on serde_json `preserve_order` would pull a new crate).
- Migration V4 follows the existing pattern in `store/migrations.rs` (`LATEST_VERSION` 4); the open-time newer-schema check stays.
- Never log clipboard or item text. Never touch the owner's profile, never launch the app, build and test from PowerShell, never run `#[ignore]`d clipboard tests.
- Test values: no real-format fake tokens in source (build them with `concat!`/`format!`).
- Don't copy code from Ditto or CopyQ (GPL) or Recopy (PolyForm).

## Approaches considered
- **App filter UI:** (a) an `app:` search prefix plus a clickable app name and a menu entry; (b) an app dropdown next to the filter chips; (c) a chip per recent app. Picked (a): no new top-bar space (the bar is already full: chips, Collect, ⚙), works with the keyboard, and combines with every other filter. (b) and (c) crowd the bar.
- **JSON formatting:** (a) re-encode with serde_json / `JSON.stringify`; (b) a whitespace reflow over tokens. Picked (b): (a) reorders keys here and rewrites numbers, which breaks the anti-goal.
- **Duplicates:** (a) normalise the hash and keep the newest text; (b) keep the oldest text; (c) fuzzy matching (edit distance, near-identical screenshots). Picked (a): pasting gives what was copied last, and it stays cheap. (c) is slow and surprising; screenshots already dedupe by pixels.

## Left to the builder
The exact tokenizer code, the colour parser, the badge styling (theme tokens), where the "×N" sits in the row meta, and the batch mechanics of the cleanup pass.

## Release
- No version change (owner sets it at release time).
- `docs/QA.md` gets "Tools batch owner checks"; README features and shortcuts updated (`app:`, colour/JSON Paste as, copy count); `docs/FUTURE-FEATURES.md` marks I7, I8, I12, I19 done; `docs/BUGFIX-BACKLOG.md` ticks Z1–Z4.
