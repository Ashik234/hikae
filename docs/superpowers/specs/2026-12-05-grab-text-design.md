# v0.1.3 (part 2): grab text from the screen, Paste as…, save images as files (design)

**Status:** the owner approved the approach and look on 2026-12-05 ("looks right, go with approach 1"). The builder check has run, and its questions are answered below, marked *my call*. This document awaits the owner's approval.
**Parent spec:** `docs/superpowers/specs/2026-12-01-hikae-design.md`.
**Builds on:** v0.1.3 part 1, `2026-12-05-text-select-design.md` (text model, the copy command).
**Roadmap items:** I15, I1 and I18 in `docs/FUTURE-FEATURES.md`.

## Release
v0.1.3 is merged to `main` but has not been published. The owner will publish it together with this work as **one v0.1.3 release**. The version number stays 0.1.3; the docs and QA checks grow to cover both parts. The owner's rule is at least 5 items per version, and this part brings 6:

1. **I15:** grab text from anywhere on the screen.
2. **I1:** "Paste as…" submenu.
3. **I18:** "Save to Downloads" and "Copy as file" for images.
4. **Fix:** an automatic (background) update that fails to download or install is shown in About, not only logged.
5. **Fix:** pasting doesn't send keystrokes to the desktop (`Progman` / `WorkerW`).
6. **Fix:** a PNG whose header claims a zero width or height no longer blocks the DIB fallback.

## Intent
- **I15.** Windows 10/11 has no built-in way to copy text you can't select: error dialogs, videos, images, locked PDFs, remote desktops. PowerToys Text Extractor and the Windows 11 Snipping Tool's "Text actions" exist, but each is a separate install or several steps. Hikae already reads text in images (OCR), so one shortcut can do it.
- **I1.** People often paste the same text in a different shape: all caps, cleaned-up spaces, one line, a Markdown link. Today only "plain text" exists.
- **I18.** Pasting a screenshot into an upload box or a folder often fails, because those want a file, not a picture. Saving one today means pasting into Paint.

## Goals
1. Press a shortcut, drag a box anywhere on any monitor, and the text in the box is on the clipboard within about a second. It is also saved in Hikae's history.
2. Right-click a text item, choose "Paste as ▸ UPPERCASE" (or another shape), and the changed text is pasted into the app you were in.
3. Right-click an image, choose "Save to Downloads" or "Copy as file", and it just works, with no dialog.

## Non-goals
- Editing the grabbed text before copying (the owner chose "straight to the clipboard").
- Grabbing an image region as a picture; that is a screenshot tool, which Windows already has.
- Translating, or choosing the OCR language. The language follows the installed Windows OCR languages, as screenshot search does today.
- A save dialog, or choosing the folder. Downloads only.
- Custom "Paste as" transforms.

## Anti-goals (would make this a failure even if it works)
- The grab overlay flashes, lags (more than about 300 ms from shortcut to frozen screen), or appears on only one monitor.
- The box is offset from where the text really is on monitors with 125%/150% scaling, or on a second monitor with different scaling.
- The snapshot of the screen is ever written to disk, logged, or kept after the overlay closes. It can contain anything.
- Grab text breaks the existing Win+Alt+V popup shortcut, or the popup's keys.
- "Paste as" changes the stored item.

## Constraints
- Windows 10/11, Tauri 2, React and TypeScript.
- **No new crates or npm packages.** Enabling more feature flags on the existing `windows` crate is allowed: `Win32_UI_Shell` and `Win32_System_Com` (for `SHGetKnownFolderPath` and `CoTaskMemFree`) for the Downloads folder.
- **Shortcut registration.** Global shortcuts use `tauri-plugin-global-shortcut`. `popup::register_hotkey` currently calls `unregister_all()` before registering the popup hotkey, so the grab shortcut must be registered in the same place (or `unregister_all` changed). Otherwise one silently removes the other.
- **OCR.** OCR runs through `ocr::recognize(&RgbaImage)` (Windows.Media.Ocr), which already downscales large input and maps word boxes back. Grab text reuses it.
- **Clipboard writes.** These go through `clipboard::write_*`, which mark the write as Hikae's own so the watcher ignores it.
- **Privacy.** Pause and the privacy rules (ignored apps, `max_items`, and so on) still apply to anything Hikae saves to history.
- **Tests.** Tests never launch the app, never touch HKCU Run, `%APPDATA%\Hikae` or `%LOCALAPPDATA%\Hikae`, and never touch the owner's installed copy.

## Approaches considered (I15)
1. **Hikae's own frozen overlay (picked).** Snapshot all screens, show the snapshot dimmed and frozen, drag a box, OCR the crop. Works the same on Windows 10 and 11, needs nothing else installed, and Hikae controls the look and the result note. Most code: multi-monitor and DPI.
2. **Reuse Windows' Snipping Tool** (`ms-screenclip:`), then OCR the clipboard image. Less code, but it depends on Snipping Tool's behaviour, which differs between Windows 10 and 11. It also shows Snipping Tool's own popup, puts the image in history first, and is slower. Dropped.
3. **Live, non-frozen overlay.** Barely less work than 1, and worse for videos. Dropped.

## Design

### I15 — Grab text from the screen

**Shortcut**
- New setting `grab_hotkey: String` (camelCase `grabHotkey`), default **`Super+Shift+X`** (Win+Shift+X). *(My call: Win+Shift+T is PowerToys', Win+Alt+T is Xbox Game Bar's.)* An empty string turns the shortcut off. Old settings files load with the default.
- Settings → General gains a row "Grab text shortcut", with the same record-a-shortcut control the popup shortcut uses, and a "Turn off" link.
- **Validation:** the same `validate_hotkey`, plus it must differ from the popup hotkey.
- **If registration fails** (taken by another app), Settings shows "Win+Shift+X is in use by another app. Choose another." The popup hotkey is unaffected.
- **Tray menu:** a new item, "Grab text from screen", placed after "Open Hikae".
- **Registration and status** *(my call)*:
  - The grab hotkey is registered in the same function as the popup hotkey, after `unregister_all`. That covers every re-registration path: startup, and a change to either shortcut.
  - The grab hotkey has **no fallback**. It stays off for the session if it can't be registered, or if it equals the popup hotkey that actually got registered (including the popup's fallback key).
  - The hotkey status gains `grab_active: Option<String>` (camelCase `grabActive`) through the same `set_hotkey_status` / Settings plumbing.
  - Settings shows the "in use" message when `grabHotkey` is set but `grabActive` is null.

**Flow**
1. The shortcut (or the tray item) fires. If the popup is open, it hides first.
2. **Snapshot.** Hikae captures every monitor in physical pixels with GDI (`BitBlt` from the screen DC per monitor, via `EnumDisplayMonitors`). The snapshot is kept in memory only.
3. **Overlay.** One borderless, always-on-top, no-taskbar window per monitor, covering that monitor exactly.
   - Each window shows its monitor's slice of the snapshot with a dark tint (about 55% black).
   - Cursor is a crosshair.
   - A hint at the bottom centre: "Drag a box around the text · Esc to cancel".
   - The overlay takes keyboard focus so Esc works.
4. **Drag.** A box is drawn from the press point; inside the box the tint is removed (the mockup's look).
   - The box stays on the monitor where the drag started.
   - Releasing with a box smaller than 6×6 physical pixels counts as a click and cancels.
5. **Cancel.** Esc, a right-click, or **no overlay window being in the foreground any more** (Alt+Tab, another window popping up) closes every overlay window and does nothing else.
   - Focus moving from one overlay window to another (dragging on a second monitor) is not a cancel. On blur, check the foreground window after a one-shot delay of about 100 ms, and cancel only if it is not one of the overlays.
   - The overlay may force itself to the foreground when shown, with the standard `AllowSetForegroundWindow` / `AttachThreadInput` technique. The global-shortcut handler normally has foreground rights, so this is a safety net.
6. **Read.** On release, the crop is taken from the snapshot in physical pixels and run through `ocr::recognize`.
   - *(Builder's call)* Upscaling small crops (for example, line height under about 20 px) before OCR is allowed if it measurably helps.
   - Text is the OCR lines joined with `\n`.
7. **Result.**
   - **Text found:** write it to the clipboard, show "✓ Copied N words" next to the box for about 1 second, then close the overlays. N is the OCR word count.
   - **No text:** show "No text found" for about 1 second, then close. The clipboard is unchanged.
   - **OCR unavailable** (no OCR language installed): show "Text reading isn't available on this PC", then close.
8. **History.** The grabbed text is saved to history once, as a text item, as if the user had copied it.
   - It must follow pause and the privacy rules: while paused it still goes to the clipboard, but isn't saved.
   - **Mechanism** *(my call)*: a self-marked clipboard write (`clipboard::write_text`), plus a new ingest entry point `ingest_text(store, text, source_app, settings, paused, now_ms)`.
     - It applies pause, the size, `max_items` and age rules, and the normal dedupe, exactly like a captured text copy.
     - The ignored-apps rule does not apply, since Hikae is the source.
     - The result is exactly one history item, with no duplicate.
   - Source app shown: "Hikae".
9. **Discard.** The snapshot buffers are dropped as soon as the overlays close.

**Overlay page and timing** *(my call)*
- **Page:** the overlay is its own small page, a second Vite entry `grab.html` written in plain TypeScript with **no React**, so it boots fast.
- **Permissions:** it gets its own capability file with only the permissions it needs, and the window label prefix `grab-`.
- **Windows:** created on demand when the shortcut fires.
- **Timing target:** from shortcut to frozen overlay on screen in ≤ 300 ms on the owner's PC.
- **Fallback:** if on-demand creation misses that target in the owner's QA, a follow-up may pre-create one hidden overlay per monitor at startup. That is not the default: hidden WebView2 windows are idle and add no timers, but they cost memory.

**DPI and multi-monitor**
- Each overlay window is sized and positioned in that monitor's physical pixels.
- Its snapshot slice is shown at 1:1 physical pixels, so there is no blur and no offset.
- Pointer positions map to snapshot pixels through that monitor's scale factor.
- This must hold for:
  - a single monitor at 100%, 125% and 150%;
  - two monitors with different scaling;
  - a monitor placed left of or above the primary (negative virtual coordinates).

**Edge cases**
- Pressing the shortcut while the overlay is already open does nothing.
- Some full-screen exclusive games or protected content (DRM video) may capture as black; then OCR finds no text and the note says so. This is acceptable.
- Multi-monitor and DPI correctness can only be checked by hand on real screens. Unit tests cover the mapping maths, and the owner's QA checklist covers the real screens.
- A secure desktop (UAC prompt, lock screen) can't be captured; the shortcut does nothing there.

### I1 — Paste as…

**Where it appears**
- The right-click menu of text, link and code items. Not images or files.
- The existing "Paste as plain text" entry becomes the first entry of a **"Paste as ▸"** submenu, labelled "Plain text", with its existing Shift+Enter hint.

**Submenu entries**, each with an exact rule:

| Entry | Rule |
|---|---|
| Plain text | Today's behaviour. |
| UPPERCASE | Unicode-aware upper case. |
| lowercase | Unicode-aware lower case. |
| Title Case | The first letter of each whitespace-separated word upper-cased, the rest lower-cased. No special cases for small words. |
| Trimmed | Trim the whole text; trim trailing spaces and tabs on each line; collapse runs of spaces and tabs inside a line to one space; keep line breaks, but collapse 3 or more blank lines to 1. |
| One line | Every run of whitespace, including line breaks, becomes a single space, then trim. |
| Markdown link | **Link items only;** hidden for other kinds. `[title](url)` when the item has a fetched title, else `[url](url)`. |

**Behaviour**
- **Implementation** *(my call)*: a new Rust command `paste_item_as(id, transform)`.
  - `transform` is an enum: `plain`, `upper`, `lower`, `title`, `trimmed`, `oneLine`, `markdownLink`.
  - The text is read from the store, transformed in Rust, and pasted.
  - Rich (HTML/RTF) items transform their plain text.
- **Title Case** uses `char::to_uppercase` on the first character of each word. `ß` becoming `SS` at the start of a word is acceptable. There is no Unicode titlecase-digraph handling.
- **The submenu is new UI**; the context menu is flat today.
  - → or Enter on "Paste as ▸" opens it.
  - ↑/↓ move inside it.
  - ← or Esc closes it.
- Pastes the transformed text as plain text into the target app, exactly as plain paste does today: same target and focus handling, and same frecency bump.
- The stored item is not changed.
- The transformed text does not become a new history item; it's a self-marked write.
- The submenu is reachable by keyboard the same way the context menu is today: ↑/↓, → to open the submenu, ← to close it, Enter.

### I18 — Save image as file

**Where it appears**
- The right-click menu of image items gains **"Save to Downloads"** and **"Copy as file"**, after "Preview".
- The viewer header gains a "Save to Downloads" button (a download icon, `aria-label="Save to Downloads"`) next to the text-panel button.

**Save to Downloads**
- Writes the item's PNG to the user's Downloads folder (Known Folder `FOLDERID_Downloads`).
- The file name is `Hikae-YYYY-MM-DD-HHMMSS.png` in local time; if the name is taken, add `-2`, `-3` and so on.
- **Feedback:**
  - success: a small note "Saved Hikae-….png" for about 1.5 s, inside the popup;
  - failure: "Couldn't save the image".

**Copy as file**
- Writes the PNG to `%TEMP%\Hikae\` with the same naming, then puts it on the clipboard as a file. That's what Explorer and upload boxes accept.
  - The clipboard gets `CF_HDROP` (a DROPFILES struct with a wide path) plus `Preferred DropEffect` = copy, so targets copy the file rather than move it.
- The write is self-marked, so it doesn't become a history item.
- Feedback: "Copied as file".
- **Cleanup:** files in `%TEMP%\Hikae\` older than 24 hours are deleted at app startup, once.

### Fixes
- **F1: Background update failures are visible.**
  - Today `install_when_idle` only logs a download failure, and publishes `Available` on an install failure.
  - Both branches should publish `UpdateResult::InstallFailed { version, message }`. Part 1 added that variant; today only the tray and manual install path uses it.
  - About then explains the failure and offers "Install and restart".
  - The retry backoff from part 1 is unchanged.
- **F2: No paste into the desktop.** When the paste target window's class is `Progman` or `WorkerW` (the desktop), Hikae writes the clipboard but doesn't send Ctrl+V. It behaves as it already does for an unusable target; the builder should find that path in `paste.rs`. See `docs/BUGFIX-BACKLOG.md`.
- **F3: PNG zero sizes.** `imaging::png_dimensions` returns `None` when width or height is 0, so a malformed PNG next to a valid DIB no longer blocks the DIB fallback. See the backlog line about `TooLarge`.

## Tests the builder should include (at least)
- **I15 pure parts:**
  - **Monitor mapping:** physical rects and scale factors map a pointer point to snapshot pixels. Cases: 100%, 150%, a second monitor at a different scale, negative origin.
  - **Crop maths:** a box is clamped to its monitor, and a box under 6×6 counts as a cancel.
  - **Word count:** "N words" matches the OCR word count.
  - **Result note** text for found, none and unavailable.
  - **Settings:** `grabHotkey` defaults to `Super+Shift+X` when missing from an old settings file; validation rejects a grab hotkey equal to the popup hotkey.
  - **Registration:** both shortcuts survive the hotkey re-registration path, so changing the popup hotkey keeps the grab hotkey.
  - **History rule:** the grabbed text produces exactly one history item when not paused, and none when paused.
- **I1:** every transform on fixed strings, including:
  - Unicode, for example `straße` → `STRASSE`;
  - Trimmed with tabs and 4 blank lines;
  - One line with `\r\n`;
  - Markdown link with and without a title.
  - Also: the submenu is shown only for the right kinds; keyboard → / ← works; the stored item is unchanged after a "Paste as".
- **I18:**
  - The name format, and the `-2` suffix on collision (in a temp dir, not the real Downloads).
  - The temp cleanup deletes only files older than 24 hours.
  - Context menu entries are shown only for images; the viewer button exists with its aria-label.
- **F1–F3:** unit tests on the pure decision for each.

## Left to the builder
- The capture code details, the overlay windows (Tauri windows with their own HTML page, or another approach), and how the snapshot slice reaches each overlay page. It must stay in memory; serving it through the existing `img` protocol under a new path is fine.
- The upscaling heuristic for small crops.
- How the "Copied N words" note is drawn (inside the overlay page is simplest).
- The exact styling, using the existing theme tokens.

## Release (combined v0.1.3)
- The version stays **0.1.3**; part 1 already bumped it, so no version change is needed.
- `docs/QA.md`: extend "v0.1.3 owner checks" with grab text, including the multi-monitor and 125%/150% checks, Paste as, Save to Downloads, Copy as file, and F1–F3 where they can be checked by hand.
- `README.md`: add grab text (with its shortcut), Paste as, and saving images.
- `docs/FUTURE-FEATURES.md`: mark I15, I1 and I18 done in v0.1.3, and update "Next versions".
- `docs/BUGFIX-BACKLOG.md`: tick F2 and F3. F1 has no open line yet, so add one and mark it done in v0.1.3.
