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
| Search ≤ 50 ms per keystroke at 10k items | 1k items: **2–12 ms** median (app, before the B2 fix). 10k items (store, after the B2 fix): **p95 5.7–27.5 ms** for every query class, worst a word in 20% of items; varied corpus p95 9.1 ms | met (store-level at 10k; app round trip at 10k not re-measured) |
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

**Search at 10k items after the B2 fix** (2026-12-03, same machine, `Store::search` timed
inside the test process, no IPC or rendering; limit 200 as in the app; 40 interleaved runs per
query). Build: `cargo test --release` with `CARGO_PROFILE_RELEASE_LTO=false` and
`CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16`; the shipped profile (LTO, one codegen unit) was not
measured. FTS now scores only the 1000 newest matches, the matches among the
1000 most recently copied items, and matching board or pasted items; short queries take the
newest `LIKE` matches by last copy, plus matching board or pasted items.

| Query (10k items) | Before p50 / p95 | After p50 / p95 |
|---|---|---|
| `invoice` (in 20% of items, plus 1000 link titles) | 47.5 / **127.2 ms** | 12.0 / **27.5 ms** |
| `a` (1 char, `LIKE`) | 38.6 / **116.9 ms** | 3.2 / **7.5 ms** |
| `co` (2 chars, in ~14% of items) | 22.9 / **81.8 ms** | 3.6 / **7.1 ms** |
| `zephyrine` (rare, 3 items) | 2.9 / 35.5 ms | 3.0 / 5.7 ms |
| varied corpus, 12 mixed queries (`search_10k_under_50ms`) | — | p95 **9.1 ms** |

The first four rows are `search_10k_skewed_under_50ms` (100 board items, 200 pasted items,
1000 titled links); both tests assert p95 ≤ 50 ms and run with
`cargo test --manifest-path src-tauri/Cargo.toml --release --test store_search -- --ignored --test-threads=1`.
In a debug build they print "skipped" and pass. The before column is the same test on the
old code; its p95 is noisy (the per-phase run of the same code measured `invoice` at
26.3 / 87.5 ms). A 2-letter query with no match at all (`qz`, a full `LIKE` scan) took
6.6 / 7.7 ms after, 8.2 / 34.0 ms before. Not re-measured after the fix: the app's IPC round
trip and keystroke → painted at 10k items.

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
- [ ] **Update flow**: install the previous version, publish a newer signed release, then
      Tray › Check for updates (and Settings › About) finds it, installs on confirmation and
      restarts into the new version.
- [ ] **Migration backup**: on a throwaway profile (`HIKAE_PROFILE_DIR`), start a build with a
      newer schema over an older database: a backup copy is written before migrating and the
      history is intact.
