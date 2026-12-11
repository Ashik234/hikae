# Share batch: copied files, QR codes, snippets, four fixes (design)

Owner request (2026-12-11): "start the next batch, let's release later". I suggested a "share and reuse" batch (I9 QR code, I17 copied files, I5 snippets) plus backlog fixes; the owner said "go with your pick". Every behaviour below is my call unless marked otherwise. No version change in this batch: the version is set only when the owner says "releasing now" (last published + 1).

## Contents
1. **S1 Copied files** (I17).
2. **S2 QR codes** (I9): show a QR for an item, and read QR codes found in screenshots.
3. **S3 Snippets** (I5): a built-in Snippets board whose items fill placeholders when pasted.
4. **W1–W4 fixes** from `docs/BUGFIX-BACKLOG.md`.

## Why
- Files copied in Explorer are lost today: Windows puts only a file list on the clipboard (no text), and Hikae reads only text and images.
- Sending a link or text to a phone means emailing it to yourself; a QR in the preview is one scan. Screenshots of QR codes (tickets, Wi-Fi, 2FA setup pages) hold a link nobody can click.
- Signatures, addresses and reply templates are retyped or hunted for; a Snippets board plus `{date}`/`{cursor}` covers the common cases without a new editor.

## Goals, non-goals, anti-goals
- Goals: the three features and four fixes, Windows 10/11, all local, encrypted, nothing logged but counts and kinds.
- Non-goals (later): a snippet editor (snippets are made by copying text and adding it to the Snippets board); file thumbnails or file contents; QR codes for images; snippet placeholders beyond the four below; custom date formats.
- Anti-goals: Hikae storing copies of files (it stores paths only); placeholders expanding in ordinary history items (only Snippets board items expand); a QR read from a screenshot ever being opened without the owner clicking.

## Global constraints
- Do NOT copy code from Ditto or CopyQ (GPL) or Recopy (PolyForm Noncommercial). New crates must be MIT and/or Apache-2.0, or another permissive licence already shipped by Hikae (ISC, Zlib) with its notice added to THIRD_PARTY_NOTICES.md. (Ruling during the build: `rqrr` is "(MIT OR Apache-2.0) AND ISC" because it ports quirc.)
- Privacy rules unchanged: skip content flagged `ExcludeClipboardContentFromMonitorProcessing`, `CanIncludeInClipboardHistory=0` or "Clipboard Viewer Ignore"; never log clipboard content, paths, QR text or snippet text (counts and kinds only).
- No real-format fake tokens in source (build with `concat!`/`format!`).
- No version bump.

## Approaches (considered)
- **Files:** (a) store paths only, as a `file` item — chosen: small, private, instant, matches how Explorer copy works; (b) store file contents — rejected: huge, duplicates data, a privacy surprise; (c) ignore files and only offer "copy path" — rejected: the owner wants them back as files.
- **QR make:** (a) Rust `qrcode` crate rendering SVG, returned by a command — chosen: one place for the size limit, no new JS dependency; (b) a JS QR library in the popup — workable, but duplicates limits across two languages.
- **QR read:** (a) `rqrr` in the existing OCR worker, after OCR — chosen: reuses the image queue, preemption and backfill; (b) a separate worker — more threads for no gain. Windows has no built-in QR reader.
- **Snippets:** (a) a built-in "Snippets" board; items on it fill placeholders at paste — chosen: no new storage or editor, boards already have UI, keys and quick paste; (b) a separate snippets table with its own editor — rejected for this batch (a much bigger UI; listed as later); (c) placeholders in every item — rejected: code and templates with `{date}` would change unexpectedly.

## S1 — Copied files (I17)

### Capture
- When the clipboard has `CF_HDROP` and no `CF_UNICODETEXT`, capture a `file` item holding the dropped paths (in order). When both exist (some apps put both), text wins as today.
- The privacy gate runs first, as for every capture.
- Paths are stored in `items.text` joined by `\n` (searchable through the FTS body like text). A new `ItemKind::File` (`"file"` in JSON) and `Payload::Files(Vec<PathBuf>)`.
- Dedupe hash: `"f"` + the joined paths (exact, case kept). Copying the same files again bumps the item and its copy count, like text.
- Limits: at most 1000 paths per item; a larger drop keeps the first 1000 and the preview says "+N more not kept". Total stored text follows the existing 1 MB text cap.
- A drop from Hikae's own write (e.g. "copy image as file") is already ignored as a self-write.
- Not captured: an empty drop list. Secrets detection does not run on paths.

### Popup
- Row: a file icon, then the first file's name; for several, "report.pdf + 2 more". The row meta shows the folder of the first file.
- Filter chip: a new **Files** chip after Colors (`Filter::Files`).
- Preview: one line per path (name in bold, folder dimmed). A path that no longer exists is marked "missing" (checked when the preview opens, not at capture).
- **Enter** pastes the files (CF_HDROP + "Preferred DropEffect" = copy, multi-path version of today's `write_file_drop`). If every path is missing, paste their text instead and show "Files not found — pasted their paths".
- **Shift+Enter** (plain) pastes the paths as text, one per line (CRLF).
- Paste as: **Paths** (one per line), **Names** (file names, one per line), **Paths in quotes** (each in double quotes, space-separated — for a command line).
- Right-click: **Show in Explorer** (first path; opens Explorer with it selected; disabled when missing).
- Paste all (multi-select): file items contribute their paths as text lines (W4). The paste queue pastes a file item as files.

## S2 — QR codes (I9)

### Show a QR
- Preview of a text, link, colour, JSON or code item: a **QR** button (and **Ctrl+Q**) swaps the preview body for a QR code of the item's full text (links: the cleaned link). Esc or Ctrl+Q returns.
- Generated by the Rust `qrcode` crate as an SVG string (error correction M, quiet zone 4 modules), via a command `qr_svg(id) -> Result<String, String>`; the popup renders it on white with dark modules regardless of theme, sized to fit the preview (at least 4 px per module).
- Too long (does not fit version 40 at level M, about 2,300 bytes): the QR area shows "Too long for a QR code".
- Secrets: the QR button is hidden while the item is masked; after **Show** it is available.
- Image and file items: no QR button.

### Read QR codes in screenshots
- The OCR worker, after OCR of an image item, scans it with `rqrr` and stores the decoded text(s) in a new `ocr.qr TEXT NULL` column (several codes joined by `\n`, max 4 codes, each capped at 4,096 chars). No code → empty string (scanned, nothing found). `NULL` = not scanned yet.
- Image size for the scan: downscale only above 2,560 px on the long side (QR codes in big screenshots are small).
- Backfill: existing images with `qr IS NULL` are scanned one at a time after the OCR backfill, with the same preemption by new copies and the same "popup visible" pause. Done once per image.
- Search: QR text is added to the FTS `ocr` column next to the OCR text, so searching a link inside a screenshot's QR finds the screenshot.
- Preview of an image with a QR: a line "QR: <text>" (first 200 chars) with **Copy** and, when the text is an http(s) link, **Open** (default browser). Never opened automatically. In the image viewer's info line, a "QR" badge.
- Secrets: a QR text that the existing secret detector flags (or a Wi-Fi QR, `WIFI:` with a `P:` field) is stored but not added to FTS, and shown masked ("QR: hidden · Show").
- OCR off or unavailable: QR scanning still runs (it does not need Windows OCR).

## S3 — Snippets (I5)

### The Snippets board
- Migration V5 adds a system board **Snippets** at the end of the board list (`is_system = 1`). If a user board named "Snippets" already exists, it becomes the system board (keeps its items and position). System boards cannot be renamed or deleted, as today.
- Quick-paste's fallback board stays Pinned: `quickpaste::board_for` must pick Pinned (the first system board by position), not Snippets.
- A snippet is any text item on the Snippets board. You make one by copying the text and adding it to the board (existing board menu / Ctrl+B). Items keep working as normal history items elsewhere.

### Placeholders (filled at paste, only for items on the Snippets board)
- `{date}` — today's date in the Windows short date format of the user's locale.
- `{time}` — the time now, Windows short time format (no seconds).
- `{clipboard}` — the text on the clipboard just before the paste (read before Hikae writes; empty if none or not text).
- `{cursor}` — removed from the text; after the paste Hikae sends Left-arrow presses so the caret lands there. The count is the number of user-perceived characters after the marker, with CRLF counting as one. Only the first `{cursor}` counts; others are removed. Over 2,000 presses: skipped (caret stays at the end).
- Names are case-insensitive. Unknown `{…}` text and every other brace are left as is. A doubled known name, `{{date}}`, writes it literally (`{date}`).
- Where they fill: Enter, Shift+Enter, quick-paste hotkeys, Paste as (fill first, then transform), Paste all and the paste queue (`{cursor}` is ignored in Paste all and the queue). Not on plain copy to clipboard without a paste (there is none today).
- Paste as gains **Without placeholders** for Snippets items (pastes the stored text untouched).
- The filled text is Hikae's own write: it never becomes a history item.

### Popup
- Snippets board items show placeholders highlighted (accent colour) in the preview, and a footer hint "Placeholders fill when pasted".
- The board shows like other boards (chip / Ctrl+B list); no new UI beyond that.

## W1–W4 fixes
- **W1** Dedupe cleanup pass: a byte budget per read batch (stop a batch at 8 MB of text read, besides the 500-row cap), so the store lock is never held for long while hashing. (Backlog: "Dedupe cleanup pass holds the store lock while hashing".)
- **W2** Image viewer text list: the per-line copy buttons are reachable by keyboard (Tab or Enter on the focused line copies it; a visible focus ring). (Backlog: "per-line copy buttons are mouse-only".)
- **W3** `HIKAE_PROFILE_DIR`: a relative or unusable path is rejected (logged, and Hikae falls back to the normal profile) instead of resolving against the working directory (System32 under autostart). (Backlog.)
- **W4** Multi-select: file items in Paste all paste their paths; the queue pastes them as files. (Backlog: "no `file` kind exists for the Paste all check".)

## Data and migration
- V5 (small, no table rebuild): `ALTER TABLE ocr ADD COLUMN qr TEXT NULL`; insert or adopt the Snippets system board. `kind = 'file'` needs no schema change. The pre-migration backup follows the existing pattern.
- Older Hikae opening a V5 database refuses it (`NewerSchema`), as today.

## Docs
- README feature rows (Keep / Paste faster / Find groups), QA "Share batch owner checks", FUTURE-FEATURES (I5, I9, I17 done "in the share batch (version set at release)"), BUGFIX-BACKLOG ticks.

## Details settled after the builder check (my calls; these override anything above)

**Snippets — what counts and where.**
- An item is a snippet when it is a **member of the Snippets board**, wherever it is pasted from (All, search, another board). The Rust paste paths check membership themselves (`Store::is_snippet(id)`); no view parameter.
- Kinds: text, link, colour, JSON and code items on the board. Images and files never expand.
- Expansion is one left-to-right scan: `{{name}}` with a known name → the literal `{name}`; a known `{name}` (case-insensitive) → its value; every other character, braces included, unchanged. So `{{cursor}}` pastes a literal `{cursor}` and JSON like `{"a":{"b":1}}` pastes untouched. (Ruling after planning: a general `}}` escape would break JSON snippets.)
- `{clipboard}`: the clipboard's text read just before Hikae writes, through the same privacy flags as capture. Flagged-private content gives an empty string.
- `{cursor}`: only after a `Pasted` outcome.
  - Hikae waits for modifiers to be released (the existing `wait_modifiers_released`, up to 1.5 s; skip if still held), waits 150 ms more, then sends Left presses.
  - The count is grapheme clusters after the marker, using `unicode-segmentation` (MIT/Apache), which counts CRLF as one.
  - Skipped on `ClipboardOnly`, in Paste all, in the queue, and with any Paste as transform (transforms change the text).
- Paste queue: placeholders resolve when the queue starts. `{date}`, `{time}` and `{clipboard}` are captured at start, before arming, and the loader returns already-filled payloads.

**Snippets board in the migration.**
- V5 puts Snippets at the end (`max(position) + 1`), so no boards shift.
- Adopting an existing board matches the name case-insensitively, choosing the lowest id.
- `quickpaste::board_for` falls back to the system board with the lowest id (Pinned, created by V1), not the first by position. Add a test with Snippets placed before Pinned.
- The plan audits every popup and settings use of `is_system` and "Pinned", since there are now two system boards.
- `LATEST_VERSION` = 5, with migration tests (fresh DB, V4 → V5, adopting a user "Snippets" board, the backup taken).
- Renaming the system boards (Pinned, Snippets) is allowed: both are found by id, never by name. Deleting them is not. (Ruling at the final review; it overrides "cannot be renamed" above.)

**Files — model and paste.**
- `RawClip` gets `files: Option<Vec<PathBuf>>`, read after the gate.
- Capture order: text, then image, then files. When an image is present, a file list alongside it is ignored (browsers put a temp file next to a copied image). Explorer copies of image files carry no bitmap, so they stay file items. (Ruling after planning.)
- `Payload::Files` is handled everywhere `Payload` is matched:
  - `join_texts` (paths as lines);
  - `clip_content` (plain gives paths as text);
  - `paste_all`;
  - the queue loader and delayed rendering, which share one "formats for a payload" function, so the queue pastes files as files;
  - `store.payload`;
  - the OCR drain (skip);
  - the TS `ItemKind` and `Filter` types, and `scope_sql` for `Filter::Files`.
- The 1000-path / 1 MB cap drops **whole paths** from the end. The dropped count goes in `meta_json` (`{"dropped": N}`).
- Rust sends the row fields: `ItemSummary.files: Option<FileSummary { first_name, first_folder, count, dropped }>`. The popup does not parse `preview`.
- `item_detail` returns every path with an `exists` flag.
- The paste writes `CF_HDROP` + "Preferred DropEffect" only (no text format), with paths as stored (no `\\?\` rewriting).
- When every path is missing, the paths are pasted as text, and `PasteOutcome` gains a `pastedPaths` variant. The popup shows a toast "Files not found — pasted their paths".
- **Show in Explorer** is a new command `show_in_explorer(id)`. It runs `explorer.exe /select,"<path>"` for the first existing path.

**QR — reading.**
- The worker gets its own `pending_qr` query (images with `ocr.qr IS NULL`, or with no `ocr` row) and its own backfill flag, independent of `ocr_available()`.
- For a new image, OCR (if available) and the QR scan run in the same handling, followed by one `history-changed`.
- One helper builds the FTS `ocr` column from OCR text + QR text (non-secret only), and both `set_ocr` and `set_qr` use it, so an OCR rescan never drops the QR text.
- Masking happens in Rust. `item_detail` returns `qr: Option<QrInfo { text: Option<String>, secret: bool }>` with `text = None` when secret, and "Show" calls a new command `reveal_qr(id)`.
- An image with a secret QR is not marked `secret` and gets no `expires_at`, because the image itself is kept.
- `is_secret_qr` lives in `detect.rs`: the existing secret rules, plus `WIFI:` with a `P:` field.

**QR — showing.**
- The popup's focus stays in the search box, so letter keys type. The QR toggle is the button plus **Ctrl+Q**; the plan confirms Ctrl+Q is free. While the QR is shown, Esc closes the QR first, one layer, like the viewer.
- `qr_svg(id)` encodes the stored text (for links, the cleaned link).
- When the text doesn't fit (UTF-8 bytes, decided by the crate's encoder), it returns `Err("too long")`. The popup then shows "Too long for a QR code" in place of the code; the button is not pre-disabled.

**Fixes.**
- **W1:** the budget counts text bytes read before hashing. A batch ends early at 8 MB, and the same run continues with the next batch (keyset paging).
- **W2:** in the viewer text panel, each line's copy button is focusable with Tab and has a visible focus ring. Enter or Space on it copies the line.
- **W3:** `HIKAE_PROFILE_DIR` is rejected when it is not absolute, exists but is not a directory, or cannot be created. Hikae then logs a warning and uses the normal profile. Creating a missing directory stays as today.

## Left to the builder
Exact crate versions; the Win32 calls for locale date/time; the file icon; how the QR SVG is scaled; the order of tasks; test names.
