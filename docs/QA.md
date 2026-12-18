# Hikae QA

Two parts: the measured performance budgets (spec §9) and the manual checklist for what
automated tests cannot cover (spec §10, plus every owner check collected while building v1).

Run the checklist on a **release build** before each release. Tick an item only after doing
it by hand. The items ticked and marked *(auto)* passed when scripted on the author's machine
against a throwaway profile (2026-12-02); they are worth repeating by hand once. Every
unticked item still needs a person at the keyboard.

## Test setup without touching your real profile

```powershell
# from the repo root, in PowerShell (not Git Bash)
npm run tauri build -- --no-bundle
cargo run --manifest-path src-tauri/Cargo.toml --example seed -- "$env:TEMP\hikae-qa" 1000
$env:HIKAE_PROFILE_DIR = "$env:TEMP\hikae-qa"
.\src-tauri\target\release\hikae.exe
```

`HIKAE_PROFILE_DIR` keeps `settings.json`, `hikae.db`, `db.key`, the log
(`<dir>\logs\Hikae.log`) and the WebView2 data in that folder. The seed writes settings with
the welcome done and autostart off. Quit your everyday Hikae first: the app is
single-instance and owns the global shortcut. Turning **autostart** on or off (in Settings
or by closing the Welcome window) still writes the real `HKCU\…\Run\Hikae` entry, whatever
the profile. Checks that are about the real install (installer, autostart, updates) need the
installed app instead.

## Performance budgets (spec §9)

Measured 2026-12-02 on the author's machine: Windows 10 Pro 22H2 (build 19045), Intel Core
i5-7400 (4 cores, 3.0 GHz), 16 GB RAM, Intel HD Graphics 630, one 1920×1080 screen at 100%,
WebView2 runtime 158.0.4370.45. Release build (`npm run tauri build -- --no-bundle`), run
directly with `HIKAE_PROFILE_DIR` pointing at a profile seeded with the `seed` example (links
with titles, text, code, JSON, colors, screenshots with OCR text, two boards, ten pasted
items). The author was using the PC (browser, video) during the runs, so expect some noise.

| Budget (spec §9) | Result | Verdict |
|---|---|---|
| Popup visible ≤ 100 ms after hotkey (warm) | median **50 ms** to the first painted frame, 45–61 ms in 7 of 8 summons; 134 ms on the first summon after launch | met (warm) |
| Search ≤ 50 ms per keystroke at 10k items | 1k items: **2–12 ms** median (app, before the B2 fixes). 10k items, `Store::search` only (release test build, see below): **p95 2.3–10.8 ms** on the `seed` corpus and **2.9–13.3 ms** on a skewed corpus, every query class | met at store level on both corpora; the app's round trip at 10k items was not re-measured after the second fix (it was 67–233 ms median before it) |
| Idle CPU ≈ 0% | **0.07% of one core** over 10 min (0.42 s CPU, all in the WebView2 browser process; `hikae.exe` itself 0.000 s) | met |
| Idle memory ≤ 150 MB private working set | **17–21 MB** idle after the popup was used; 42 MB before first use; 53 MB while shown | met |
| Text capture → stored ≤ 50 ms | not measured yet (needs a run with clipboard access; method below) | — |

### How each number was taken

**Popup latency** (1000 items). A script pressed Win+Alt+V with `SendInput`, noting the
precise system time, then polled `IsWindowVisible` on the popup; a listener injected into the
popup page (WebView2 `--remote-debugging-port`, used for this run only) noted when the
`popup-shown` event was handled and when the next frame was painted (two
`requestAnimationFrame`s), in the same system-time clock. 8 summons with page timings:

| Step | Median | Range |
|---|---|---|
| hotkey → window visible | 14 ms | 7–115 ms (11 summons) |
| hotkey → `popup-shown` handled | 26 ms | 21–103 ms |
| hotkey → first frame painted | 50 ms | 45–134 ms (134 ms = first summon after launch) |

**Search latency** (IPC round trip of `search_items` from the popup page, release build,
median of 7 runs per query, typing "invoice" and "github" one letter at a time, plus CJK and
multi-word queries):

- 1000 items: median 2.4–11.8 ms per query; the slowest single call was 75 ms (the first
  query after launch, cold cache).
- Keystroke → list re-rendered and painted, measured in the page: 19–68 ms, including the
  popup's intentional 30 ms debounce.
- 10,000 items from the `seed` example (measured 2026-12-02, before the B2 fix), whose
  vocabulary is only 16 words, so a word like "invoice" is in about a fifth of all items:
  3+ letter queries for such words took **113–120 ms** median (FTS ranked every match, capped
  at 5000); 1–2 letter queries (the `LIKE` scan over the 5000 newest items) **60–68 ms**; rare
  terms 3–12 ms. Keystroke → painted up to 178 ms.

**Search at 10k items after the B2 fixes** (2026-12-03, same machine). These are
`Store::search` timings inside the test process: no IPC and no rendering, limit 200 as in the
app, 40 interleaved runs per query. Build: `cargo test --release` with
`CARGO_PROFILE_RELEASE_LTO=false` and `CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16`. The shipped
profile (LTO, one codegen unit) was not measured. The three tests assert p95 ≤ 50 ms and run
with
`cargo test --manifest-path src-tauri/Cargo.toml --release --test store_search -- --ignored --test-threads=1`;
in a debug build they print "skipped" and pass.

The fix came in two steps:

- **First fix: bounded candidates.** FTS scores only the 1000 newest matches, the matches
  among the 1000 most recently copied items, and matching board or pasted items. Short queries
  take the newest `LIKE` matches by last copy, plus matching board or pasted items.
- **First fix was not enough.** It was measured only on a skewed text-only corpus. A later
  smoke test of the real app, on the `seed` profile at 10k items, still measured these medians:
  - `invoice` 233 ms
  - `github` 118 ms
  - `receipt` 82 ms
  - `a` 67 ms

  The IPC overhead was only 3–6 ms.
- **Cause.** Screenshot rows kept their ~50 KB PNG and thumbnail in the middle of the row. Every
  column after them sat behind the blobs' overflow pages, so reading `last_copied_at`,
  `frecency` or `meta_json` meant walking and decrypting those pages:
  - The boosted-items subquery scanned the whole items table (`SCAN items`) instead of the
    frecency index, which cost about 65–70 ms on every query.
  - Any query whose results included the screenshots paid again, 60–67 ms each for ranking and
    for loading the result rows. Every screenshot matches "invoice" through its OCR text.
- **Second fix.** Schema version 2 rebuilds `items` with `text` and the blobs as the last
  columns, and the boosted-items subquery is forced onto the frecency index.

`seed` corpus (`search_10k_seed_corpus_under_50ms`, the `seed` example's generator: 85 unique
screenshots with OCR text, 3334 titled links, 12 board items, 10 pasted items):

| Query | Before p50 / p95 | After p50 / p95 |
|---|---|---|
| `invoice` (1057 matches) | 202.4 / **236.6 ms** | 8.3 / **10.8 ms** |
| `github` (334 matches) | 71.1 / **83.5 ms** | 4.0 / **5.5 ms** |
| `receipt` (970 matches) | 79.6 / **129.6 ms** | 7.7 / **10.1 ms** |
| `a` (1 char, `LIKE`) | 66.9 / **118.1 ms** | 1.6 / **2.3 ms** |
| `co` (2 chars, `LIKE`) | 71.2 / **172.3 ms** | 1.9 / **2.9 ms** |
| `handle4324` (1 match) | 76.9 / **145.9 ms** | 2.5 / **3.8 ms** |

The "before" column there is the first fix's code.

Skewed text-only corpus (`search_10k_skewed_under_50ms`: 10k items, "invoice" in 20%, "co" in
~14%, "receipt" in 9%, "github" in 10% of link titles, 100 board items, 200 pasted items):

| Query | Original code p50 / p95 | After both fixes p50 / p95 |
|---|---|---|
| `invoice` | 47.5 / **127.2 ms** | 11.2 / **13.3 ms** |
| `github` | not measured | 6.7 / 8.4 ms |
| `receipt` | not measured | 7.1 / 8.4 ms |
| `a` | 38.6 / **116.9 ms** | 2.1 / **2.9 ms** |
| `co` | 22.9 / **81.8 ms** | 2.9 / **4.4 ms** |
| `zephyrine` (3 items) | 2.9 / 35.5 ms | 1.9 / 3.1 ms |

The varied corpus (`search_10k_under_50ms`, 12 mixed queries) now has p95 **8.0 ms**.

Not re-measured after the second fix:

- the app's IPC round trip at 10k items;
- keystroke → painted at 10k items.

**Capture → stored** (not yet measured). With the release build on a seeded profile, a script
sets a short test text on the clipboard 10 times, 2 s apart, noting the system time right after
each `SetText` returns; a listener for the `history-changed` event injected into the popup
page (WebView2 `--remote-debugging-port`) notes `Date.now()` when each event arrives. Capture
→ stored is the difference, an upper bound since it includes the event's trip to the page.
Report the median and the maximum; budget 50 ms (spec §9).

**Idle CPU.** `TotalProcessorTime` of `hikae.exe` plus every descendant `msedgewebview2.exe`
(found through `Win32_Process.ParentProcessId`), sampled at the start and end of a 10-minute
window with the popup hidden, after the 60 s vacuum and the update check had run.

**Idle memory.** Sum of `WorkingSetPrivate` (`Win32_PerfFormattedData_PerfProc_Process`, the
"Memory (private working set)" column of Task Manager) over `hikae.exe` and its 6 WebView2
child processes:

| Moment (1000 items) | Private working set |
|---|---|
| 90 s after start, popup never shown | 41.7 MB |
| Popup visible (memory target Normal) | 53.0 MB |
| 5 s after hiding (memory target Low) | 45.0 MB |
| 60 s after hiding | 16.7 MB |
| After 10 more idle minutes | 20.6 MB |
| 10k-item profile, 60 s after searching and hiding | 35.9 MB |

For reference, the committed private bytes of the same processes were 132 MB. The popup's
WebView2 is set to `MemoryUsageTargetLevel::Low` whenever it is hidden and back to `Normal`
before it is shown; the Settings and Welcome windows are destroyed when closed (checked:
closing Settings removes its window and its renderer process). Well under the 150 MB budget,
so `TrySuspend` was not needed.

## Manual checklist

Legend: *(auto)* = scripted on the author's machine (see notes); *(Win11)* = needs Windows 11,
**untested** on the author's Windows 10 machine; *(2 monitors)* = needs a second monitor,
**untested** on the author's single 1080p screen.

### Shortcut and popup

- [ ] Real keyboard **Win+Alt+V** opens the popup; Windows does not also react (no Start
      menu, no other Win+Alt+V action).
- [ ] The popup stays open after a real-keyboard summon (a scripted summon once lost focus
      after ~1 s).
- [ ] If Win+Alt+V is taken by another app, Hikae falls back to **Ctrl+Alt+V** and says so
      in Settings › General and in the tray tooltip.
- [ ] Popup appears just below the text caret in Notepad; near the mouse pointer where
      there is no caret.
- [ ] Popup near the bottom of the screen flips above the caret; near the right/left/top
      edges it stays fully on screen.
- [ ] Clicking another window hides the popup; Esc hides it (first Esc clears a search).
- [ ] Launching `hikae.exe` a second time shows the popup of the running instance instead of
      starting another one.
- [ ] *(2 monitors)* Multi-monitor with mixed DPI (100% + 150%): popup opens on the monitor
      of the caret, at the right size (about 640×480 logical px) on each.

### Pasting

- [ ] Win+Alt+V → type → **Enter** pastes into **Notepad**.
- [ ] Same in **Chrome** (address bar and a text field), **VS Code** and **Word**.
- [ ] **Shift+Enter** pastes plain text (no formatting in Word).
- [ ] **Ctrl+1–9** pastes the Nth visible item.
- [ ] A screenshot item: **Enter** pastes the image into Paint, Word and a browser (for
      example a chat or docs editor); **Shift+Enter** pastes its OCR text.
- [ ] Elevated target: in Notepad started **as administrator**, Enter pastes nothing (UIPI),
      but pressing **Ctrl+V** by hand pastes the item.
- [ ] The paste lands in the window that was active before the popup, never in another one.

### Capture and privacy

- [ ] Copy text, a link, a color (`#3b82f6`), JSON and a code snippet: each shows the right
      card (link title + icon, swatch, pretty JSON, highlighted code).
- [ ] **Win+Shift+S** screenshot is captured as an image (log: `stored id=N kind=Image`).
- [ ] **4K and 8K screenshots** (3840×2160 and 7680×4320) are captured as images with a
      thumbnail. Limits: an image whose encoded PNG is over 25 MB is skipped, and an image
      whose decoded RGBA would exceed 256 MiB is rejected from its header before it is
      copied; in both cases text on the clipboard alongside it is stored instead.
- [ ] The source app shown for items is right for real apps (Chrome, VS Code, Snipping Tool).
- [ ] **KeePass / KeePassXC** entry copy is not captured (log: `skipped reason=IgnoredApp`
      or a privacy-flag reason); same for **Bitwarden**.
- [ ] Windows' own **Win+V** clipboard history still works and is unaffected.
- [ ] Tray › **Pause** (5 min / 1 hour / until resumed): copies are not recorded, the tray
      icon shows the paused seal; **Resume** records again; a timed pause ends by itself.
- [x] *(auto)* **50 MB text** copy: Hikae stays responsive and stores it truncated to 1 MB
      with the "[truncated by Hikae]" marker.
      *Author run:* a 51.5-million-character text was stored truncated to 1 MB
      (1,048,601 bytes) ending with the marker. The first read reported "clipboard busy"
      (the sender was still rendering ~100 MB); the next change notification stored it.
      Popup responsiveness during the copy was not checked.
- [ ] Copy the same thing twice: one item, moved to the top (no duplicate).

### OCR

- [ ] Copy a screenshot with text: the log shows `ocr id=N status=ok` and the text is
      searchable in the popup within a few seconds; Space preview shows it with "Copy text".
- [ ] **8K screenshot** (7680×4320): captured and OCR'd (downscaled to the engine maximum).
      *Author run:* a 2560×1440 screenshot was stored and OCR'd in about 1 s ("Invoice 4242
      total 1337 EUR"). Earlier builds skipped 4K and 8K screenshots because the 25 MB limit
      was applied to the decoded RGBA; it now applies to the encoded PNG (B1), with a separate
      256 MiB decoded-size limit read from the image header. The 4K/8K copies still need a run
      by hand (another program held the clipboard open during the scripted run).
- [ ] On a PC without an OCR language, Settings › About says OCR is not available and how
      to add a language.

### Link titles

- [ ] Titles and icons for 10 common sites.
      *Not run by script:* the clipboard was held open by another program during the run.
- [ ] Secret-looking links (`?token=…`, `?code=…`), `localhost` and IP links get no fetch and
      show domain + URL only.
- [ ] Turning off **Settings › General › Fetch link titles and icons** stops all fetches.

### Look and theme

- [ ] Switch Windows **light ↔ dark** while Hikae runs: the popup (Acrylic on Windows 10)
      and the **tray icon** follow without a restart.
- [ ] The theme override in Settings (Light/Dark) applies to the popup and Settings.
- [ ] Popup seal glyph, cards and the Space preview look right in both themes.
- [ ] "Reduce motion" (Windows Settings › Accessibility › Visual effects › Animation effects
      off) removes the open animation.
- [ ] Installer, taskbar and tray icons look right on light and dark taskbars, including
      the **paused** tray icon.
- [ ] *(Win11)* **Mica** backdrop on Windows 11 — untested on the author's machine.

### First run, settings, recovery

- [ ] **First-run welcome**: with no settings file, the welcome window appears with
      the shortcut, link-title toggle and autostart toggle; "Got it" (or closing it) saves
      the choices; link titles are fetched only after that.
      *Not run by script:* closing the welcome window applies its autostart toggle (on by
      default), which writes the real `HKCU\…\Run\Hikae` entry even with a test profile.
      Do this check on a test account or turn the toggle off first.
- [x] *(auto)* **Key-loss recovery**: quit Hikae, delete `db.key`, start again: Hikae starts
      a fresh history, keeps the old files renamed (`*.unreadable-<time>`) and opens Settings
      with a notice.
      *Author run (test profile):* passed: log `database was unreadable and has been
      recreated`, the old database kept as `hikae.db.unreadable-<ms>`, Settings opened.
- [ ] Settings › Privacy › **Clear history** (confirm) removes everything except board items.
- [ ] Boards: create, rename, reorder, delete in Settings › Boards; Ctrl+B / Ctrl+P from the
      popup; Pinned cannot be deleted.

### Install, autostart, updates

- [ ] The NSIS installer installs per-user without admin; SmartScreen "More info → Run
      anyway" works for the unsigned build.
- [ ] **Autostart**: with "Start Hikae when I sign in" on, Hikae is in the tray after a
      **reboot**; with it off, it is not.
- [ ] Before the first public release: generate the update-signing key and paste the public
      key into `tauri.conf.json` (see [RELEASING.md](RELEASING.md)).
- [ ] **Update flow**: install the previous version, publish a newer signed release (push
      its tag), then Tray › Check for updates (and Settings › About) finds it, installs it
      with no prompt or installer window and restarts into the new version. Leaving the app
      running (or restarting it) more than 6 hours after its last check updates it on its
      own; while the popup, Settings or Welcome is open at install time it waits 10 minutes.
- [ ] **Migration backup**: on a throwaway profile (`HIKAE_PROFILE_DIR`), start a build with a
      newer schema over an older database: a backup copy is written before migrating and the
      history is intact.

### Bug-fix branch owner checks

Left for the owner after `fix/v1-bugfixes`; none could be run by script.

- [x] **Win32 merge gate**: with the clipboard free, run
      `cargo test --manifest-path src-tauri/Cargo.toml -- --ignored --test-threads=1`
      (`clipboard_win` including `skipped_clip_is_not_copied`, `gated_read_recognises_own_write`,
      `image_header_over_the_size_guard_is_not_copied`, `huge_png_header_rejected_before_copy`,
      `reads_a_4k_dib`; `write::partial_write_still_records_the_sequence`; `paste_win`).
      *Author run (debug, 2026-12-03):* all passed: 11 clipboard_win, 1 write, 1 paste_win,
      3 search perf; the clipboard text was saved first and restored.
- [ ] **Newer schema**: launch with a temp `HIKAE_PROFILE_DIR` whose database has
      `user_version` above `LATEST_VERSION`: the "newer version" dialog appears, the app exits
      and the database is untouched.
- [ ] **Paste target**: summon over a normal window and paste: it lands there; summon from the
      tray or taskbar: nothing is pasted into the taskbar.
- [ ] **Heavy items**: copy a 4K screenshot, then search in the popup at once: it stays
      responsive. OCR "Copy text" works. Capture → stored timing (method above). A real
      favicon fetch renders under the CSP.
- [ ] **v1 database upgrade**: first open of an existing v1 database does a one-time rebuild,
      writes `hikae.db.bak-v1` and leaves the history intact; an older build refuses the v2
      database.
- [ ] **Search at 10k items**: app-level round trip (keystroke → painted) feels instant.
- [ ] **Shipped build**: smoke-test the LTO release build (the smoke runs so far used LTO off, R12).

## v0.1.1 owner checks

Image viewer, search-hit boxes, timed pause, settings notice, autostart reconcile and the
movable popup. None of these could be fully scripted; tick them after installing v0.1.1.

- [ ] **Silent update**: the installed v0.1.0 updates itself within about 6 h or at its next
      start, with no Hikae window open, and relaunches on 0.1.1 with the history intact.
- [ ] **Viewer on real screenshots**: Space on a real 4K and a real 8K screenshot. The window
      grows to 80% of its monitor at once; the 4K image paints in about 150 ms; the 8K image
      shows when loaded and its paint is smooth.
- [ ] **Search-hit boxes**: search a word that is in a screenshot, open it with Space: the
      boxes line up with the words, including on a very large screenshot that was downscaled
      for OCR.
- [ ] **Backfill**: after the upgrade the existing screenshots get word boxes (up to the 500
      most recent) while the popup is hidden, and the backfill finishes.
- [ ] **Timed pause**: a 2-minute pause flips the tray icon back to "on" on time.
- [ ] **Settings notice**: when `settings.json` can't be written (read-only file), Settings
      and Welcome show "settings couldn't be saved".
- [ ] **Zoom and pan on a real WebView2**: layout, drag-to-pan and the trackpad wheel behave;
      flipping with ←/→ while zoomed shows no more than a one-frame glitch.
- [ ] **Autostart**: after v0.1.1 installs, `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\Hikae`
      exists, points at `%LOCALAPPDATA%\Hikae\hikae.exe`, and Hikae starts after a reboot.
      With "Start with Windows" on, Hikae re-enables an entry that Task Manager disabled at
      every launch; to turn startup off, use the Hikae setting, not Task Manager.
- [ ] **Movable popup**: dragging the popup by its search row makes it reopen at that spot
      (Settings, General, "Popup opens: Where I last moved it"); "Near the text cursor"
      clears the spot and restores the old behaviour; unplugging the saved monitor falls back
      to the cursor.
- [ ] **Drag edge cases**: a native caption drag isn't cancelled by a spurious blur; a drag
      followed by a click-away within 350 ms still saves the spot; with swapped mouse buttons
      the drag saves; clicking the bar without dragging, then Space or Esc, keeps the
      placement; opening the viewer doesn't change the saved spot.

## v0.1.2 owner checks

Update toggle and the Settings gear. Tick them after installing v0.1.2.

- [ ] **Update to 0.1.2**: the installed v0.1.1 updates itself to 0.1.2 and relaunches with
      the history intact.
- [ ] **Toggle default**: Settings, About, Updates shows "Install updates automatically",
      ticked by default.
- [ ] **Toggle off**: with it unticked, a later release shows "Hikae X.Y.Z is available" in the
      tray tooltip and "Install Hikae X.Y.Z" in the tray menu, and does not install by itself;
      clicking the menu item (or "Install and restart" in About) installs it. Unticking while
      a downloaded update waits for the popup to close cancels that install.
- [ ] **Gear and Ctrl+,**: the gear at the right end of the popup's top bar and Ctrl+, (in the
      list and in the viewer) open Settings and hide the popup. The footer shows
      "Ctrl , settings".

## v0.1.3 owner checks

Select and copy text in screenshots, grab text from the screen, Paste as, saving images, plus the small fixes. Tick them after installing v0.1.3.

- [ ] **Select words**: in the viewer with the text panel open (`T`), drag across words on a
      screenshot; Copy (the floating button or Ctrl+C) pastes only those words.
- [ ] **Select a line**: double-clicking a word selects its line; double-clicking empty
      space still zooms.
- [ ] **Shift+drag pans**: with the image zoomed, Shift+drag moves it even over text.
- [ ] **Keys**: Ctrl+C copies the selection and Ctrl+A selects all words. Esc clears the
      selection first, then closes the viewer.
- [ ] **Panel rows**: hovering a row outlines that line on the image; click and Shift+click
      select lines; the ⧉ icon copies one line.
- [ ] **Copy all**: "Copy all" and "Copy selection" work and show "Copied".
- [ ] **Panel closed**: with the text panel closed, the viewer behaves as in v0.1.2.
- [ ] **No history item**: copied text does not appear as a new history item.
- [ ] **Flip**: flipping images while zoomed does not flash the previous zoom.
- [ ] **Pan clamp**: a panned image cannot be dragged out of view.
- [ ] **Tray install**: "Install Hikae X.Y.Z" in the tray opens Settings, About first.
- [ ] **Gear**: the popup's gear button is flat at rest, like the filter chips.
- [ ] **Grab text, one monitor**: Win+Shift+X freezes and dims the screen with the hint "Drag a
      box around the text · Esc to cancel"; dragging a box over text shows "✓ Copied N words"
      and the text pastes correctly.
- [ ] **Grab text, two monitors**: the same on two monitors, including one at 125% or 150%
      scaling and one placed left of the primary. Dragging onto the other monitor does not
      cancel.
- [ ] **Grab cancel**: Esc, right-click and Alt+Tab each cancel without copying anything.
- [ ] **Grab on a blank area**: shows "No text found" and leaves the clipboard alone.
- [ ] **Grab while paused**: the text reaches the clipboard, but no history item appears.
- [ ] **Grab from the tray**: Tray, "Grab text from screen" works.
- [ ] **Grab shortcut setting**: in Settings, General, "Grab text shortcut", changing it works,
      "Turn off" disables it, and a key held by another app shows "{Key} is in use by another
      app. Choose another." Recording the popup key as the grab key is refused with "That
      shortcut already opens Hikae." The hint "Same as the Hikae shortcut. Choose another."
      appears only when grab equals the popup's fallback key while that fallback is active.
      Changing the popup shortcut keeps grab working.
- [ ] **Grab speed**: the overlay appears quickly after the shortcut (note if it feels slow).
- [ ] **Grab no flash**: the overlay shows no flash, with no black or white frame and no window
      at the wrong place, and all monitors freeze together.
- [ ] **Grab sharpness**: the frozen image is sharp and aligned 1:1 with the real screen.
- [ ] **Grab mixed monitors**: the box lands on the text on a second monitor with different
      scaling, and on a monitor placed above the primary.
- [ ] **Grab monitor edge**: a drag stops at the monitor edge.
- [ ] **Grab with the popup open**: with the popup open, Win+Shift+X leaves the popup out of
      the snapshot.
- [ ] **Grab shortcut repeated**: pressing the shortcut again while the overlay is open does
      nothing.
- [ ] **Grab Esc while reading**: Esc while it is reading cancels without copying.
- [ ] **Paste as**: right-click a text, link, code, JSON or colour item, Paste as: Plain text, UPPERCASE,
      lowercase, Title Case, Trimmed (keeps indentation), One line each paste the expected
      text; "Markdown link" appears only for links; the stored item is unchanged; Esc closes
      only the submenu.
- [ ] **Save to Downloads**: right-click an image, Save to Downloads (and the viewer button):
      the file appears in Downloads named like `Hikae-2026-12-05-143207.png`, a second save in
      the same second gets a `-2` suffix, and the note says "Saved …".
- [ ] **Copy as file**: right-click an image, Copy as file: the note says "Copied as file" and
      Ctrl+V pastes the file into Explorer and into a browser upload box.
- [ ] **Update failure shown**: if a background update download or install fails, About shows
      the failure (check this only if it happens).
- [ ] **Desktop paste**: with the desktop focused, pasting from the popup does not type
      anything, and Ctrl+V pastes the item.

## v0.1.3 owner checks, part 2 (planned as v0.1.4)

Auto-hide secrets, clean links and four fixes. Tick them after installing v0.1.3.

### Secrets

- [ ] **Masked and labelled**: copy a GitHub token (`ghp_` and 36 letters or digits) from a
      text editor. The list card shows `••••••••••`, the label "🔒 API key" or "🔒 Token",
      and "deletes in 10 min".
- [ ] **Show**: in the preview, "Show" reveals the text and "Hide" masks it again.
- [ ] **Masked again after closing**: reveal a secret with Show, hide the popup, reopen it:
      it is masked again, with no flash of the text.
- [ ] **Pastes normally**: Enter pastes the real text into the app you were in.
- [ ] **Not searchable**: searching for part of the token does not find it.
- [ ] **Deleted after 10 minutes**: after 10 minutes the item is gone from the list.
- [ ] **Board keeps it**: a secret added to a board stays, masked, and does not expire.
- [ ] **Old items kept**: items copied before the upgrade that look like secrets are masked
      but not deleted.
- [ ] Copy a file name like `report-2024-final-v3.docx` and a branch name like
      `feat/add-login-page-2024-v2`: neither is masked.
- [ ] Copy a 13-digit timestamp like `1733650000000`: it isn’t masked.
- [ ] **Setting off**: in Settings, Privacy, Secrets, turning off "Hide and delete secrets"
      makes new copies show and stay as normal items. "Delete after" offers 1 minute, 5
      minutes, 10 minutes, 30 minutes, 1 hour and Never.

### Links

- [ ] **Clean on capture**: copy a YouTube share link (with `?si=…`). The item shows the clean
      link, and the preview says "Cleaned 1 tracker".
- [ ] **Enter pastes it clean**: Enter pastes the clean link.
- [ ] **Paste original link**: right-click the item, "Paste original link" pastes the original.
      "Show original" in the preview shows it, and "Show clean link" goes back.
- [ ] **Clean the clipboard right away**: with "Also clean the clipboard right away" on
      (Settings, Privacy, Links), copying a tracked link and pressing Ctrl+V outside Hikae
      pastes the clean link. It is off by default.
- [ ] With “Also clean the clipboard right away” on, copy a tracked link and then quickly copy
      something else: the second copy is kept.
- [ ] **Setting off**: turning off "Clean tracking from links" keeps new links as copied.

### Fixes

- [ ] **Esc while grabbing**: press Esc as soon as you release the box. Nothing is copied.
- [ ] **Grab copy failure**: if the text can't be copied, the note says "Couldn’t copy the
      text" and no history item appears (check this only if it happens).
- [ ] **Shift cursor**: in the viewer, press Shift without moving the mouse. The cursor
      changes at once.

## v0.1.3 owner checks, part 3 (planned as v0.1.5)

Paste queue, collect mode, quick paste and five fixes. Tick them after installing v0.1.3.

### Paste queue

The one-by-one paste uses Windows delayed rendering, which has never been run on a real
desktop. Check it by hand in more than one app.

- [ ] **Paste all**: in the popup, Ctrl+click 3 text items, then press Enter. They paste into
      Notepad on 3 lines.
- [ ] **One by one**: Ctrl+click 3 items, press Ctrl+Enter in a form. Item 1 pastes. Ctrl+V in
      the next field pastes item 2, then Ctrl+V in the next pastes item 3, in pick order.
- [ ] **Across apps**: repeat the one-by-one paste in Notepad, in a browser text field and in
      Word (or another rich-text app). One Ctrl+V pastes exactly one item each time.
- [ ] **First item**: the first item is also served by delayed rendering, so Ctrl+V after
      starting the queue pastes item 1 (when you did not paste it at once).
- [ ] **Tray tooltip**: while a queue runs, the tray tooltip shows "Paste queue 2 of 5" (your
      numbers) and follows each paste.
- [ ] **Foreign copy ends it**: copy something else mid-queue. The queue ends silently and the
      new copy is saved to history.
- [ ] **Stop from the banner**: click "Stop" in the popup banner. The queue ends and the next
      item stays on the clipboard.
- [ ] **Stop from the tray**: tray "Stop paste queue" does the same.
- [ ] **Quit**: quit Hikae while a queue is running. The clipboard still holds the current item.
- [ ] **Image item**: an image in the queue pastes as an image (for example into Paint or Word).
- [ ] **Invisible in history**: nothing the queue writes appears as a new Hikae item or in
      Win+V history.
- [ ] **Update waits**: a silent auto-update waits while a queue runs (check this only if an
      update arrives).
- [ ] **Busy clipboard**: if another app holds the clipboard during a re-arm, Hikae retries up
      to 3 times, 300 ms apart, before the queue ends (hard to trigger; check only if it
      happens).
- [ ] **Paste all with an image**: with 2 or more picks and one of them an image, "Paste all"
      is disabled and its tooltip says "Paste all works with text only".
- [ ] **Delete a picked item**: deleting a picked item drops it from the selection. If pasting
      the picks fails, the note says "Couldn’t paste the picked items".
- [ ] **Missing item skipped**: start a one-by-one paste of 3 items, then delete item 2 in the
      popup before pasting it (or let a picked secret expire). The next Ctrl+V pastes item 3,
      and the tooltip reads "3 of 3".
- [ ] **Limit**: the 51st pick is ignored.
- [ ] **Dev check (optional)**: on an idle PC, run
      `cargo test --test clipboard_win -- --ignored --test-threads=1 paste_queue` from
      `src-tauri`. It overwrites the clipboard.

### Collect mode

- [ ] **On and banner**: tray "Combine copies" (was "Collect copies") on, copy 3 bits of text. They become one item
      with 3 lines, and the popup banner counts the pieces.
- [ ] **Token not appended**: a copied secret token is not appended to the collect item.
- [ ] **Split key masked**: with collect on, copy a long private key (over 100 lines, for
      example a PGP private key block) in two pieces: the first from a line of text above the
      BEGIN line to the middle of the key, the second from there to the END line. The collect
      item that ends up holding the whole key is masked and not found by search, and the next
      copy starts a new collect item. (A shorter piece holding the BEGIN line is already a
      secret alone and is never appended.)
- [ ] **First copy matches a board item**: if the first copy of a session equals an item already
      on a board, that board item is left untouched. The next copy creates a new combined item.
- [ ] **Absorbed duplicate**: when a copy is an exact duplicate of an existing item, that item's
      board memberships move to the collect item.
- [ ] **Grab text**: grab text (Win+Shift+X) never collects. It makes its own item. This is a
      known behaviour.
- [ ] **Delete resets**: deleting the collect item resets the banner.
- [ ] **Off keeps it**: turning collect off keeps the item.

### Quick paste

- [ ] **Off by default**: Settings › General › Quick paste is off on a fresh profile.
- [ ] **Pastes**: turn it on with the Pinned board. Ctrl+Alt+1 in Notepad pastes the first
      pinned item. Keys 1–9 follow the board's items in popup order (newest copied first).
- [ ] **Quick presses**: pressing several keys fast pastes each item in turn, one after another.
- [ ] **Own window**: with Hikae's own window in front, the keys do nothing.
- [ ] **Switch keys**: changing the keys (Ctrl+Shift or Alt+Shift) and the board takes effect
      without a restart.
- [ ] **Taken key**: a key already used by another app shows the "Some keys are used by another
      app" warning. The warning shows only while quick paste is on.

### Fixes

- [ ] **Link newline**: a link copied with a trailing newline does not make a second item.
- [ ] **Stray &**: `?a=1&&utm_source=x` cleans to `?a=1`.
- [ ] **PGP key**: a PGP private key block is masked.
- [ ] **Viewer text panel**: the panel works by keyboard (Tab in, ↑/↓ between rows, Enter or
      Space selects the line, Ctrl+C copies).
- [ ] **Secret link**: a secret link is not found by its page title.

## Tools batch owner checks

Filter by app, colour and JSON tools, merged duplicates and four fixes. Tick them after installing v0.1.4.

- [ ] **Filter by app**: copy something in Chrome (or another app), then type `app:chrome` in the popup search. Only items from that app show. Add another word and the list narrows further.
- [ ] **Clickable app name**: click the app name in a row. The search box fills with `app:<name>` and the list is filtered. Right-click › "Show only from <app>" does the same.
- [ ] **App name with a space**: click the app name of an app whose exe contains a space (for example GitHub Desktop, shown as `github desktop`). The search box fills with `app:github ` (the first word only) and all its items show.
- [ ] **Paste as HEX/RGB/HSL**: copy a colour such as `#3366cc`. Right-click › Paste as › HEX, RGB, HSL, each into a text editor. The text matches the format chosen.
- [ ] **Contrast lines**: the colour preview shows HEX, RGB and HSL, and the contrast against white and black with an AAA, AA, AA large or Fail badge. A light colour gets Fail on white and passes on black. The ratio is never rounded up: `#777777` on white shows 4.4:1 with AA large.
- [ ] **Formatted JSON / Minified JSON**: copy a JSON object with keys in a non-alphabetical order. Paste as › Formatted JSON and Minified JSON into a text editor. Both keep the key order.
- [ ] **Code language label**: a code preview shows its language label.
- [ ] **Same text, trailing newline**: copy `hello`, then copy `hello` with a trailing newline. There is one item, the row shows ×2, and the preview says "Copied 2 times". The newest copy's text is kept.
- [ ] **One-time merge**: start the new build on an existing history that has whitespace duplicates. They are merged once in the background. Items that were on boards are still on their boards. A second start changes nothing. The first start after updating may take longer on a large history (table rebuild and one-time merge).
- [ ] **Queue start while the clipboard is held**: with another app holding the clipboard (for example a remote-desktop or clipboard-heavy tool), start a paste queue with Ctrl+Enter. It retries and starts instead of failing.
- [ ] **Home/End in the viewer**: open a screenshot, press T, Tab into the text list. Home jumps to the first row and End to the last.

## Share batch owner checks

Copied files, QR codes (show and read), snippets with placeholders, and four fixes. Tick them after installing v0.1.4.

- [ ] **Files**: copy 3 files in Explorer. The popup shows one row "x + 2 more" with their folder. Enter into an Explorer folder copies them. Shift+Enter in Notepad pastes their paths. Right-click › Paste as › Paths, Names and Paths in quotes each paste the right text. Right-click › Show in Explorer selects the file. Delete the files, then press Enter: the paths are pasted, and the next time the popup opens it says "Files not found — pasted their paths". The Files chip filters to file items.
- [ ] **Copy Image in a browser** (Firefox and Chrome): right-click an image › Copy Image. It is still an image item. Report it if Firefox makes a file item.
- [ ] **Paste one by one with a file item into Explorer**: the Explorer context menu alone does not move the queue on.
- [ ] **Paste one by one** with [file item, text item], with Explorer and the desktop visible. The queue stays armed until a real Ctrl+V.
- [ ] **Paste all** with a file item picked: the paths are pasted as lines.
- [ ] **QR**: the QR button in the preview and Ctrl+Q on a link, scanned with a phone, open that link. A 3 000-character text says "Too long for a QR code". Esc closes the QR first, then the preview.
- [ ] **QR preview sizing**: the QR fits the preview without scrolling or clipping.
- [ ] **QR in a screenshot**: screenshot a QR code. Its link is found by search, the QR badge and the QR line appear in the viewer, and Open opens the browser. A Wi-Fi QR shows "QR: hidden".
- [ ] **Snippets**: the Snippets board exists after the update (or the board you called "Snippets" became it). Quick paste still uses Pinned. `{date}` and `{time}` paste in your locale's format. `{clipboard}` pastes what was copied. `{cursor}` leaves the caret in place in Notepad and in a browser text box, including text with emoji and line breaks. Paste as › Without placeholders pastes the text as typed. Paste all and the queue fill placeholders without moving the caret. The preview marks placeholders in the accent colour and says "Placeholders fill when pasted"; `{{date}}` is not marked and pastes `{date}`.
- [ ] **`{cursor}` near combining marks and CRLF**: with `e{cursor}` followed by U+0301 the caret lands before "é", and with `\r{cursor}\n` before the line break. This is expected: the caret can't sit inside a cluster.
- [ ] **`{cursor}` focus safety**: switch windows, or hold Shift, right after a Quick paste of a `{cursor}` snippet. No Left presses reach the other window, and no text gets selected.
- [ ] **WebView2**: Space opens the viewer, and keyboard focus rings are visible on the new buttons (QR, Copy, Open, Show in Explorer).
- [ ] **System board rename**: rename Pinned and Snippets in Settings, then check that Quick paste still uses Pinned and snippet placeholders still fill.
- [ ] **Show in Explorer at a drive root**: on a file at a drive root (for example `C:\file.txt`) and on a drive itself, it selects the file or opens the drive.
- [ ] **W2**: Tab to a line's copy button in the viewer; Enter copies the line.
- [ ] **W3**: starting with `HIKAE_PROFILE_DIR=relative` uses the normal profile and logs a warning.
- [ ] **Ignored tests for the owner** (run with `--ignored --test-threads=1` on a spare session, they use the real clipboard): `clipboard_win.rs::file_drop_round_trip`, `clipboard_win.rs::placeholder_clipboard_read_skips_private_content`, `paste_win.rs::queue_arms_a_file_item_as_hdrop`.

## shadcn batch owner checks

The popup, image viewer, Settings and Welcome on shadcn/ui, plus the resizable text panel. Tick them after installing v0.1.4.

- [ ] **Wide strip:** open a wide, short screenshot (like 1755 × 145) in the viewer and press T. The text panel is about 340 px wide, the lines read as whole words, and Copy all copies everything.
- [ ] **Small window:** same with a normal screenshot in a small window. The panel never goes under 260 px and the words don't break.
- [ ] **Resize:** drag the panel edge wider, close Hikae, and reopen the viewer. The width is kept. Double-click the edge: it goes back to 340.
- [ ] **Copying lines:** hover a line and click its copy button; select two lines and use "Copy selection · 2". Both paste correctly.
- [ ] **Viewer footer:** at the smallest viewer size the footer hints stay on one line, and the thumbnail strip shows no scrollbar.
- [ ] **Popup tooltips:** hover the gear, Combine copies, a row's ×N, a row's app name, and the QR button. Each shows a dark tooltip after a short delay, and typing still goes into search.
- [ ] **Popup keyboard:** right-click menu, submenu, Ctrl+B board picker and Esc order all work exactly as before, and focus stays in search.
- [ ] **Settings:** every on/off is a switch and every dropdown is the new select. Changing each still saves (reopen Settings to check).
- [ ] **Clear history:** the dialog has Cancel focused, and Esc cancels.
- [ ] **Themes:** light, dark, mica and acrylic in Settings › General; the popup, viewer and Settings all follow.
- [ ] **Look:** the popup still looks like Hikae (Segoe UI, blue accent, seal, pill on the selected row), not like a generic web app.
- [ ] **Popup show time**: measure as in the existing show-time check, compare to the last recorded value; no regression beyond noise.
- [ ] **Row tooltips while scrolling**: scroll a 1000-item history with a DevTools performance trace running: no long frames from row tooltips.

## Tour batch owner checks

The first-run tour in the popup. Tick them after installing the build.

- [ ] **New profile**: the first popup with an empty history shows no tour; after one copy the next popup starts it at 1 / 8.
- [ ] **Existing install after the update**: the first popup open starts the tour.
- [ ] **Every step**: each step outlines the right control; the card never covers its control; the text shows your own hotkeys.
- [ ] **Keyboard only**: use →, Enter, ←, Tab and Esc. Esc ends the tour and does not hide the popup; no other key does anything.
- [ ] **Click elsewhere**: click outside the popup mid-tour, then reopen it. The tour resumes at the same step.
- [ ] **Show the tour again**: Settings › General › Show the tour again. The next popup open starts at 1 / 8.
- [ ] **Themes**: light, dark and system themes, on this PC's backdrop (Mica or Acrylic is picked by Windows). The popup is clearly dimmed, and the ring and card are readable.
- [ ] **Top bar**: while the tour runs, the popup cannot be dragged by its top bar. This is intended: the whole popup is behind the tour.
- [ ] **Display scaling**: at 125% and 150%, the cut-out and card line up with their controls.
- [ ] **Popup show time**: the popup opens as fast as before once the tour is seen.
- [ ] **Link and plain buttons**: Settings › About's "Check for updates" and "Third-party licenses", the tour's Skip, and the search bar and image viewer buttons have no grey box behind them in light and dark themes.
- [ ] **Settings scroll**: scroll down in General, then open Privacy, Boards and About. Each one starts at its top.
- [ ] **Pause recording**: Settings › Privacy says "On: every copy is saved to your history." with no Resume button. After Pause 5 min it shows the end time, says new copies are not saved, and offers Resume.

## What's new batch owner checks

The What's new card after an update. Tick them after installing the build. A dev build reports the last published version, so a new profile in a dev build does see the next release's card; check the new-profile line on the installed build.

- [ ] **Existing install after the update**: the first popup open runs the tour; right after Done (or Esc) the What's new card shows in the same popup open.
- [ ] **New profile**: the tour runs after the first copy and the card never shows.
- [ ] **Closing**: Got it, Enter on Got it and Esc each close it for good; it does not come back on the next open.
- [ ] **Click away**: click outside the popup while the card shows, then reopen. The card shows again.
- [ ] **Show me**: appears only for changes in the popup; it outlines the control, and Back to list returns. Changes elsewhere show where they live.
- [ ] **Held keys**: hold Enter on the tour's Done: the card opens and stays. Hold Enter on Got it: nothing is pasted. Hold Esc: the popup stays open.
- [ ] **Keyboard**: while the card shows, letters and arrows do nothing to the popup; Tab moves between the card's buttons only.
- [ ] **Settings › About**: lists "What's new in this version" with the same notes.
- [ ] **Themes**: light, dark and system, on this PC's backdrop. The card and its dim are readable.

## Feedback batch owner checks

Settings › About › Feedback. The issue forms only appear once `.github/ISSUE_TEMPLATE` is on GitHub's `main`; before that GitHub shows a blank issue.

- [ ] **Report a bug**: opens the bug form in the default browser with Hikae version and Windows version filled in (e.g. "Windows 10 (build 19045)").
- [ ] **Suggest an idea**: opens the idea form with both versions filled in.
- [ ] **Nothing private**: the address holds only template, hikae and windows.
- [ ] **No browser**: if the browser can't start, About says "Couldn't open the browser." and Hikae keeps running.

## Privacy batch owner checks

PRIVACY.md and the update-check switch. The page only opens once `PRIVACY.md` is on GitHub's `main`.

- [ ] **Privacy link**: Settings › About › How Hikae handles your data opens the page in the browser.
- [ ] **Page is true**: every `Settings › …` path it names exists with that label; the three folders it lists exist on the installed build (`%LOCALAPPDATA%\Hikae`, `%APPDATA%\Hikae`, `%LOCALAPPDATA%\dev.hikae.app` with `logs`).
- [ ] **Uninstall**: uninstalling leaves the folders, as the page says.
- [ ] **Switch off**: turn off Check for updates automatically and leave Hikae running past 6 hours. The log shows no "no update available" or "update check failed" lines from that time. Check for updates in About still reports a result.
- [ ] **Switch on again**: turn it back on (no restart). Within an hour the log shows a check.
- [ ] **Existing install**: after updating, the switch is on.

## Landing page owner checks

The site in `site/`, built by `scripts/build-site.mjs` and served by Vercel at <https://hikae.vercel.app/> (settings in `vercel.json`). The Site workflow (`.github/workflows/pages.yml`) now only keeps the old GitHub Pages address forwarding there.

- [ ] **Set up Vercel once**: vercel.com › Add New › Project › import `Ashik234/hikae`. Keep every setting on its default so `vercel.json` decides, and name the project `hikae`. If the name `hikae` is taken, say so before launch: the address is in the page, the README and the link previews. Then, in the project, Analytics › Enable.
- [ ] **Analytics**: after visiting the site, Vercel › the `hikae` project › Analytics shows the visit within a few minutes.
- [ ] **Old address**: <https://ashik234.github.io/hikae/> forwards to <https://hikae.vercel.app/>. Only after the Vercel page loads (pushing main never turns forwarding on): with Pages on (repo Settings › Pages › Source: **GitHub Actions**), start the Site workflow by hand: Actions › Site › Run workflow.
- [ ] **Preview links**: a pull request that touches `site/` gets a Vercel comment with a preview link.
- [ ] **Headers**: browser devtools › Network › the page's response shows the `Content-Security-Policy` header with `frame-ancestors 'none'`.
- [ ] **Skipped builds**: a push that only changes `src/` shows as Canceled in Vercel's Deployments list.
- [ ] **Reduced motion**: with Windows Settings › Accessibility › Visual effects › Animation effects off, no video plays (each shows its still image), the headline shows "Win+V forgets." in grey with the seal already in place, and nothing else moves. With it on, the demo plays.
- [ ] **Theme switch**: the moon/sun button in the nav flips light and dark; reload keeps the choice, with no flash of the other theme. In a new private window the page follows Windows' own light or dark setting.
- [ ] **Videos**: no video shows controls, and clicking one does nothing; the demo loops on its own.
- [ ] **Motion**: on load "Win+V forgets." fades to grey and the seal stamps beside "Hikae doesn't."; scrolling to How it works presses Win, Alt, V in turn; scrolling to the comparison fades Win+V's "No" answers; a FAQ answer slides open and its + turns to ×. Each happens once.
- [ ] **Buttons**: Download, Watch the demo and the nav's Download never show an underline, hover included.
- [ ] **Page**: <https://hikae.vercel.app/> loads with the demo playing, in light and dark.
- [ ] **Chapter clips**: scrolling to Find, Keep, Paste and Private starts each clip; scrolling away pauses it. Each shows its feature (search in a screenshot, Ctrl+B into a board, paste queue and Paste as, masked key and cleaned link).
- [ ] **Download**: the button downloads the current installer and the line under it shows its version and Release notes. The nav's Download and the closing Download open the Releases page.
- [ ] **Changelog**: Changelog in the nav and the footer opens <https://hikae.vercel.app/changelog>, newest version first, readable in light and dark and at phone width; Release notes under the Download button opens it too; Hikae in its header goes back home.
- [ ] **Search basics**: <https://hikae.vercel.app/robots.txt> and </sitemap.xml> load; a made-up address such as `/nope` or `/a/b/nope` shows the "Nothing to paste here." page with Ctrl + V keys, its footer at the bottom of the window (in light and dark) with working links home and to the changelog. Optional: add the sitemap in Google Search Console and Bing Webmaster Tools.
- [ ] **No JavaScript**: with scripts blocked, Download opens the Releases page, the theme follows Windows and the switch is hidden, and the clips show their still images.
- [ ] **Links**: Features, Compare, FAQ, Privacy, GitHub, Watch the demo, Read the privacy page, Microsoft's support page, Releases, Report a bug, License and Source all open the right place.
- [ ] **Narrow window**: at phone width the hero, steps and chapters stack, all three columns of the comparison table fit (Hikae included), and nothing overflows sideways.
- [ ] **Win+V check** (before the Product Hunt launch): open Win+V on Windows 10 and on Windows 11 and confirm every "No" and "Pins only" in the comparison table, and that history is wiped on restart except pinned items.
- [ ] **Link preview**: paste <https://hikae.vercel.app/> into a Slack message or a LinkedIn post box: the preview shows `og.png` (seal, "Win+V forgets. Hikae doesn't.", the popup).
- [ ] **Nothing else published**: `https://hikae.vercel.app/QA.md` and `/download.test.js` are 404.
