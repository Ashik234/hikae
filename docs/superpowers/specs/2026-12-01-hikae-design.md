# Hikae — Design Spec

**Date:** 2026-12-01
**Status:** Approved by owner, 2026-12-01
**Tagline:** Hikae — a copy kept for later. (控え, pronounced hee-kah-eh)

## 1. Intent

Hikae is a clipboard manager for Windows 10 and 11. It is a side project and a portfolio piece: it should be something its author uses every day, and something a visitor to the GitHub page immediately understands and wants to try.

The author's own clipboard use, in order: **links** (most), **screenshots**, **plain text**. The pain: reusing the same things means going back to the source and copying them again. Hikae fixes that by keeping often-used items one keystroke away and making everything — including the text inside screenshots and the titles of copied pages — searchable.

The target is CopyQ's depth with the polish of Raycast or Paste (macOS). A nice UI alone will not stand out: several small newer projects exist (Cubby Clipboard, ClipStack, Recopy, kopipe, all under ~30 stars). Hikae stands out with two features none of them have, plus top-tier polish.

### Differentiators

1. **Frequent shelf + Boards.** Hikae learns what you reuse (frecency of pastes) and surfaces it on a shelf at the top. One key promotes a shelf item into a named Board, where it stays forever. Automatic discovery, manual keeping.
2. **Smart cards.** Items are rendered by what they are: links show page title and site icon, colors show a swatch, code is syntax-highlighted, JSON is pretty-printed, screenshots are searchable by their text (offline OCR).

OCR alone is not unique (Cubby has it, Windows 11 only; Raycast has it on macOS). Hikae offers it on Windows 10 as well, but it is a supporting feature, not the headline.

## 2. Goals, non-goals, anti-goals

**Goals (v1)**
- Capture text, images and links from the Windows clipboard, event-driven (no polling).
- Popup summoned by a global hotkey, near the cursor, type-to-search instantly, fully keyboard-driven.
- Frequent shelf + Boards as described above.
- Smart cards for links, colors, code, JSON, images.
- Search across item text, link titles, OCR text and board names.
- Paste into the previously focused app with Enter; quick paste with Ctrl+1–9; paste as plain text with Shift+Enter.
- Privacy: honor password-manager clipboard flags, ignore-apps list, pause recording, local-only storage, encrypted at rest.
- Runs in tray, starts with Windows, follows Windows light/dark theme, Mica on Windows 11 and Acrylic/solid fallback on Windows 10.
- Self-update from GitHub Releases.
- Low idle footprint (budgets in §9).

**Non-goals (v1)** — planned for later, see §11
- Notes on items, editing items, paste transforms (case/trim), snippets with variables, OTP detection.
- Signed builds and winget (v1.1).
- Replacing Win+V (needs a low-level keyboard hook; fragile, see §6.4).
- Sync between devices, macOS/Linux, file copies (CF_HDROP), rich text/HTML preservation beyond plain text.

**Anti-goals** — things that would make Hikae a failure even if it "works"
- Any network request that leaks clipboard content beyond what §6.6 allows.
- Recording secrets that a password manager flagged as private.
- A popup that feels slow (perceptible delay after the hotkey) or steals focus so the paste lands in the wrong window.
- Heavy Japanese theming. Japanese touches stay subtle (seal logo, name).
- Noticeable CPU or battery use while idle.
- Reusing code from GPL projects (Ditto, CopyQ, Cubby) or Recopy (PolyForm Noncommercial). Ideas only. Code from sheheemmulakkal/clipboard-manager (MIT) may be reused with its notice kept.

## 3. Constraints

- **Stack:** Tauri 2, React + TypeScript (frontend), Rust (backend). Owner's decision.
- **Platforms:** Windows 10 (build 19045, author's machine) and Windows 11, x64. Mica cannot be tested on the author's machine; the Windows 10 look is the primary target and must look complete on its own.
- **Distribution:** v1 ships as an unsigned installer on GitHub Releases. SmartScreen warnings are accepted for v1.
- **Workflow:** each completed plan step is committed with a clear message; nothing is pushed by the builder.
- **License:** MIT (builder's call, see §12).

## 4. Approaches considered

The owner handed the architecture to the builder. Three ways to structure the app:

**A. Single Tauri process, popup window kept alive and suspended while hidden (chosen).** One Rust process runs the clipboard watcher, database, OCR worker, link fetcher and paste logic. The popup webview is created at startup and hidden, not destroyed. While hidden, WebView2 is told to lower memory (`MemoryUsageTargetLevel = Low`, and `TrySuspend` if measurements show it helps). Instant popup, one process to debug, moderate idle RAM.

**B. Separate background service + on-demand UI.** A tiny Rust process watches the clipboard and writes to the DB; the Tauri UI starts only when summoned. Lowest idle RAM, but cold-starting WebView2 costs hundreds of milliseconds on every summon, which breaks "instant", and it doubles the IPC and packaging work.

**C. Single process, destroy and recreate the popup webview on each summon.** Frees the most memory between uses, but causes a white flash and a few hundred ms delay (tauri#5889, tauri#4026). Same problem as B.

A wins because "instant" is a core promise and B/C both break it. If measured idle RAM is far over budget, C becomes the fallback for the *settings* window (rarely opened), never for the popup.

## 5. Architecture

```
┌──────────────────────── Hikae.exe (Tauri 2) ─────────────────────────┐
│                                                                      │
│  Rust core                                                           │
│  ┌──────────────┐   ┌─────────────┐   ┌─────────────┐                │
│  │ clipboard    │──▶│ ingest      │──▶│ store       │ SQLCipher +    │
│  │ watcher      │   │ (privacy,   │   │ (repo,      │ FTS5, key      │
│  │ (msg window) │   │ detect,     │   │ migrations) │ wrapped by     │
│  └──────────────┘   │ dedup)      │   └─────▲───────┘ DPAPI          │
│                     └──┬───────┬──┘         │                        │
│                        ▼       ▼            │                        │
│                 ┌─────────┐ ┌──────────┐    │                        │
│                 │ ocr     │ │ linkmeta │────┘ (async workers)         │
│                 │ worker  │ │ fetcher  │                             │
│                 └─────────┘ └──────────┘                             │
│  ┌────────┐ ┌────────┐ ┌──────┐ ┌──────────┐ ┌─────────┐             │
│  │ hotkey │ │ paste  │ │ tray │ │ settings │ │ updater │             │
│  └────────┘ └────────┘ └──────┘ └──────────┘ └─────────┘             │
│                        ▲ Tauri commands / events                      │
├────────────────────────┼─────────────────────────────────────────────┤
│  WebView2: popup window (React)      settings window (React, lazy)   │
└──────────────────────────────────────────────────────────────────────┘
```

### Rust modules (`src-tauri/src/`)

| Module | Responsibility |
|---|---|
| `clipboard` | Message-only window registered with `AddClipboardFormatListener`; on `WM_CLIPBOARDUPDATE` reads formats with retry/backoff (clipboard may be locked by another app). Ignores Hikae's own writes via `GetClipboardSequenceNumber` recorded at write time. May use the `clipboard-master` crate (MIT) or call `windows` directly — builder's call. |
| `privacy` | Decides whether a clipboard change is recorded (§6.5). Pure function over (formats present, format values, source process, pause state, ignore list) → record/skip. Unit-tested. |
| `detect` | Classifies content: `link`, `color`, `json`, `code`, `text`, `image`. Pure, unit-tested (§6.2). |
| `store` | SQLCipher database, migrations, repository functions, FTS5 search, frecency updates, retention pruning. |
| `crypto` | Generates a random 32-byte DB key on first run, stores it DPAPI-protected (`CryptProtectData`, user scope) in the app data folder; unwraps it at startup. |
| `ocr` | Background worker: queue of image item IDs → `Windows.Media.Ocr.OcrEngine` → stores recognized text. |
| `linkmeta` | Background worker: fetches title + favicon for link items under the rules in §6.6. |
| `paste` | Restore previous foreground window and send Ctrl+V (§6.4). |
| `hotkey` | Global shortcut via `tauri-plugin-global-shortcut`. |
| `tray`, `settings`, `updater` | Tray menu; settings persistence (JSON file in app data, not in the encrypted DB); `tauri-plugin-updater` against GitHub Releases. Autostart via `tauri-plugin-autostart`. |

### Frontend (`src/`)
- React + TypeScript + Vite.
- Styling: plain CSS with design tokens (CSS custom properties) for light/dark; no heavy component library (Fluent UI React is too heavy for a popup). Small headless primitives allowed if needed. Builder's call on CSS approach (CSS modules or similar).
- List virtualization for history (e.g. TanStack Virtual).
- Syntax highlighting: `highlight.js` core with ~15 common languages and its auto-detection (clipboard code has no file extension, so auto-detect matters; Shiki has none).
- State: small store (e.g. Zustand) or React state — builder's call.
- Frontend never touches the DB directly; everything goes through Tauri commands. Large payloads (images) are served to the webview as thumbnails via a custom protocol or base64 — builder's call; full images loaded on demand only.

## 6. Behavior

### 6.1 Capture

- Captured kinds: plain text (CF_UNICODETEXT), images (CF_DIB/CF_DIBV5 or PNG format), and links (text that is a single URL). When an app puts both an image and text on the clipboard, prefer the image if text is absent or is just a filename; otherwise store text. Builder may refine.
- Not captured in v1: files (CF_HDROP), HTML/RTF (only their plain-text form is kept).
- **Dedup:** content hash (SHA-256 of normalized payload). Copying something already in history moves the existing item to the top (updates `last_copied_at`), it does not create a duplicate.
- **Limits:** text items over 1 MB are truncated for storage with a marker; images over 25 MB as encoded PNG are skipped; images whose decoded size would exceed 256 MiB are rejected from their header. Builder may tune.
- Source app: record the source process name (via `GetClipboardOwner` → process, falling back to the foreground window's process) for the ignore list and display.

### 6.2 Detection (smart cards)

| Kind | Rule (summary) | Card |
|---|---|---|
| `link` | Entire trimmed text is one `http(s)://` URL | Page title, favicon, domain; raw URL in smaller text |
| `color` | Entire text is a hex (`#rgb`, `#rrggbb`, `#rrggbbaa`), `rgb()/rgba()` or `hsl()/hsla()` color | Swatch + value |
| `json` | Parses as JSON object or array and is longer than a trivial size | Pretty-printed, highlighted preview |
| `code` | Heuristic: multiple lines with code-like signals (braces, semicolons, keywords, indentation); confirmed by highlight.js relevance score | Highlighted preview with detected language |
| `text` | Anything else | Plain text, first lines |
| `image` | Image formats | Thumbnail; OCR text searchable, shown in preview |

Filters in the popup: **All · Links · Images · Code · Colors** (JSON counts as Code).

### 6.3 Popup UI

```
┌──────────────────────────────────────────────┐
│ 控  Search…                         [Filters] │
├──────────────────────────────────────────────┤
│ FREQUENT   🔗 Jira board   🔗 Figma   "addr…" │
│ BOARDS     Pinned · Work · Personal          │
├──────────────────────────────────────────────┤
│ 1  🖼 Screenshot · "Invoice #42 …"     12:40 │
│ 2  🔗 tauri-apps/tauri · github.com    12:31 │
│ 3  ■ #3B82F6                          12:20 │
│ 4  { } json · 24 lines                 11:58 │
│ …                                            │
├──────────────────────────────────────────────┤
│ ↵ paste  ⇧↵ plain  Space preview  Ctrl+B board│
└──────────────────────────────────────────────┘
```

- **Summon:** global hotkey, default **Win+Alt+V**, configurable. Rejected defaults: Win+V (reserved by Windows for clipboard history), Win+Shift+V (Windows uses it to focus notifications), Ctrl+Shift+V (paste-plain in browsers/Office/VS Code), Alt+V (opens "View" menus). Win+Alt+V is believed free but unconfirmed — verify early on the author's Windows 10 machine. If registering the default fails, Hikae falls back to **Ctrl+Alt+V** and shows a notice (tray + settings); if that fails too, it asks the user to pick one in settings.
- **Position:** near the text caret if obtainable, otherwise near the mouse cursor; clamped to the monitor's work area; DPI-aware on mixed-DPI setups.
- **Size:** about 640×480 logical px, not resizable in v1.
- **Search:** focus is in the search box on open; typing filters immediately (target < 50 ms per keystroke at 10k items). Prefix `#board` or a filter chip narrows scope — builder may simplify.
- **Keyboard:** ↑/↓ move, Enter paste, Shift+Enter paste plain text, Ctrl+1–9 paste the Nth visible item, Space toggle large preview (Quick Look style), Ctrl+B add to board (opens a small board picker with type-to-create), Ctrl+P add to Pinned, Delete remove item, Tab moves focus between Frequent shelf / Boards / list, Esc close (clears search first if non-empty).
- **Frequent shelf and Boards row** are hidden while a search query is active (search results only). Selecting a board shows that board's items in the list.
- **Mouse:** click = select, double-click = paste, right-click = context menu with the same actions.
- **Close:** on Esc, on paste, or on losing focus.
- **Look:** Fluent-inspired — rounded corners, subtle borders, Mica (Win11) / Acrylic or solid (Win10) backdrop, Segoe UI Variable/Segoe UI, follows Windows light/dark and accent color. Short, quick animations (open: fade + slight scale, ≤ 150 ms; respect "reduce motion").
- **Logo:** 控 in a small square vermilion seal (hanko) style. Used for app icon, tray icon (monochrome variant for tray, plus a "paused" variant), and the popup's search-box glyph. The builder drafts it as SVG, using the 控 glyph from Noto Serif JP (SIL Open Font License, allows embedding/outlining in an MIT app; include the OFL notice) converted to outlines, then exports the Windows icon set (`.ico` sizes 16–256) via `tauri icon`. Owner may replace the artwork later.

### 6.4 Paste into the previous app

1. On hotkey, record the current foreground window (`GetForegroundWindow`) before showing the popup.
2. On paste: write the chosen item to the clipboard (text, or image as DIB + PNG), record the sequence number so the watcher ignores it, hide the popup, `SetForegroundWindow(previous)`, wait for the hotkey's modifier keys to be released (check `GetAsyncKeyState`), short delay (~50 ms, tunable), then `SendInput` Ctrl+V.
3. Paste as plain text: write only CF_UNICODETEXT.
4. If the target is elevated and Hikae is not, `SendInput` is silently blocked (UIPI). Hikae cannot detect this reliably; the item is on the clipboard anyway, so the user can press Ctrl+V manually. Document this in the README.
5. After paste, update the item's frecency (§6.7) and `last_used_at`. Pasting does not reorder history by copy time; it does affect the Frequent shelf.

v1 uses a normal (activating) popup and restores focus afterward. A non-activating popup (never takes focus; keyboard via low-level hook) is a later polish item, as is Win+V takeover; both need a low-level keyboard hook, which other tools can steal.

### 6.5 Privacy filter

A clipboard change is **skipped** (not stored, not OCR'd, not fetched) if any of these hold:
- Format `ExcludeClipboardContentFromMonitorProcessing` is present (any data).
- Format `CanIncludeInClipboardHistory` is present with DWORD value 0.
- Format `CanUploadToCloudClipboard` is present with DWORD value 0 (treated as private, same as CopyQ).
- Format `Clipboard Viewer Ignore` is present (de-facto convention used by older tools).
- Source process is in the ignore-apps list (default list includes common password managers' executables; user-editable in settings).
- Recording is paused (tray toggle; optional "pause for 5 min / 1 h / until resumed").

Skips are never logged with content.

### 6.6 Link metadata fetching

Fetching a page title sends the URL to the network, which can leak private URLs. Rules:
- Setting **"Fetch link titles and icons"** — **on by default**, explained on first run with a one-line toggle.
- Only `http`/`https`. Skip `localhost`, IP literals, and hosts resolving to private/loopback/link-local ranges.
- Skip URLs that look like they carry secrets: query parameters named like `token`, `key`, `sig`, `signature`, `code`, `auth`, `password`, `secret`, `session`, `otp`, or very long opaque path segments. Builder may extend the list.
- Plain GET, no cookies, no auth, a generic User-Agent, 3 s timeout, read at most the first 256 KB, follow at most 3 redirects.
- Title from `og:title`, then `<title>`. Favicon from `<link rel="icon">`, then `/favicon.ico`; stored small (≤ 64×64) in the DB.
- On failure, the card shows domain + URL; no retries beyond one later attempt.

### 6.7 Frequent shelf and Boards

- **Frecency:** each item has `frecency` and `frecency_updated_at`. On each paste from Hikae: `frecency = frecency × 0.5^(Δdays / 7) + 1` (7-day half-life). Displayed score is decayed to "now" at query time. Copies from other apps do not count; only pastes from Hikae (a true reuse signal).
- **Shelf:** top 8 items by current decayed frecency, with a minimum (pasted ≥ 3 times — builder may tune), excluding items already in any board. Shown as compact chips; Ctrl+B on a chip promotes it to a board.
- **Boards:** named, user-ordered collections. An item may belong to several boards. Board items are exempt from retention pruning. A built-in **Pinned** board exists and cannot be deleted. Boards can be created, renamed, reordered and deleted (deleting a board does not delete items still in history).
- Boards replace "tags" and "groups" from the original idea list (two filing systems would confuse).

### 6.8 OCR

- On image capture, queue the item for OCR on a background thread (low priority). Use `OcrEngine::TryCreateFromUserProfileLanguages`; if unavailable, try English; if no recognizer is installed, mark OCR as unavailable and show a hint in settings (how to add the OCR language feature).
- Downscale images that exceed `OcrEngine::MaxImageDimension`.
- Store the recognized text with the item; it is indexed for search and shown in the large preview with a "Copy text" action.
- OCR runs only for captured (non-private) images; one at a time; never blocks capture.

### 6.9 Retention

- Defaults: keep the last **1000** items or **30 days**, whichever limit is hit first; both configurable (including "forever").
- Board items are never pruned.
- Pruning runs at startup and after inserts (batched), and the DB is vacuumed occasionally (e.g. weekly at idle).
- "Clear history" in settings (with confirmation) removes all non-board items.

### 6.10 Settings window

Separate small window, created lazily. Sections: General (hotkey, autostart, theme override, link fetching), Privacy (ignore list, pause, retention, clear history), Boards (manage), About (version, update check, licenses). Settings stored as JSON in `%APPDATA%\Hikae\`.

### 6.11 Tray

Icon (monochrome seal) with menu: Open Hikae, Pause/Resume recording (with pause durations), Settings, Check for updates, Quit. Paused state is visible in the icon.

### 6.12 First run

On first launch (no settings file), Hikae shows a small welcome window before going to the tray: the hotkey (with a "change" link), a one-line explanation of link title fetching with its toggle, autostart toggle, and a "Got it" button. Clipboard capture starts immediately, but **no link metadata is fetched until the welcome window is acknowledged**; link items captured before that are queued and fetched afterward only if fetching is left on. Closing the welcome window counts as acknowledgment with the shown defaults.

## 7. Data model (SQLCipher)

Indicative; builder finalizes in migrations.

```
items(
  id INTEGER PK, kind TEXT, text TEXT NULL, image BLOB NULL, thumb BLOB NULL,
  hash BLOB UNIQUE, byte_size INTEGER, source_app TEXT NULL,
  created_at INTEGER, last_copied_at INTEGER, last_used_at INTEGER NULL,
  use_count INTEGER DEFAULT 0, frecency REAL DEFAULT 0, frecency_updated_at INTEGER NULL,
  meta_json TEXT NULL            -- e.g. color value, code language, image dims
)
link_meta(item_id PK → items, title TEXT, favicon BLOB, fetched_at INTEGER, status TEXT)
ocr(item_id PK → items, text TEXT, lang TEXT, done_at INTEGER, status TEXT)
boards(id PK, name TEXT UNIQUE, position INTEGER, is_system INTEGER)
board_items(board_id → boards, item_id → items, position INTEGER, PK(board_id,item_id))
items_fts USING fts5(body, title, ocr, tokenize='trigram')   -- content synced by triggers/app code
schema_version via PRAGMA user_version; forward-only migrations.
```

- **Search:** FTS5 with the `trigram` tokenizer (substring matches work for URLs, code and CJK text). Queries shorter than 3 characters fall back to `LIKE` over recent items. Ranking: FTS rank, then recency; board/Frequent items get a small boost.
- **Encryption:** whole DB encrypted with SQLCipher (rusqlite `bundled-sqlcipher-vendored-openssl` or SQLite3MultipleCiphers — builder's call). The FTS shadow tables are inside the encrypted file. Key is a random 32-byte value stored DPAPI-protected (user scope). Set `temp_store = MEMORY`.
- **Threat model:** protects history from other Windows users and from offline copies of the disk/backups. It does not protect against malware running as the same user (DPAPI unwraps for any process of that user). State this honestly in the README.
- If the key cannot be unwrapped (e.g. profile moved to another machine), Hikae offers to start a fresh history, keeping the old file renamed.

## 8. Updates and releases

- `tauri-plugin-updater` with its own update-signing keypair (free; separate from Windows code signing). Endpoint: `https://github.com/Ashik234/hikae/releases/latest/download/latest.json`.
- **Silent updates** (owner decision 2026-12-03, replacing "install on user confirmation"): a background thread checks at startup and then every 6 hours while the app runs (the persisted `last_update_check` gate spans restarts; the thread sleeps at most an hour at a time and never wakes more often than once a minute). A found update is downloaded and installed with no prompt, and the app relaunches: the NSIS installer runs in quiet mode (`plugins.updater.windows.installMode: "quiet"`, `/S /UPDATE /R`), and its `.onInstSuccess` restarts the app. The update downloads in the background first; right before the installer starts (which exits the app), the scheduler checks whether any Hikae window (popup, Settings, Welcome) is visible, and if so keeps the download and asks again every 10 minutes. A failed check forgets any update found earlier, so nothing stale is installed. Tray > Check for updates and Settings > About > Check for updates also install a found update right away; About keeps an Install button to retry a failed install. A failed check or install only logs a warning and is retried at the next cycle; it never shows a dialog. While the public key is the placeholder, nothing is checked and About reports "not configured".
- Installer: NSIS (per-user install, no admin needed). Unsigned for v1.
- DB migrations run on startup before the UI opens; a backup copy of the DB is written before any migration.
- **Releases are automated** (owner decision 2026-12-03): pushing a tag `vX.Y.Z` runs `.github/workflows/release.yml`, which checks the tag against the three version files, builds the signed NSIS installer with `tauri.release.conf.json` and publishes a (non-draft, non-prerelease) GitHub Release with `latest.json`. The release profile uses thin LTO (fat LTO with one codegen unit took over an hour per build).
- **Update-signing key:** the owner generates it locally (`tauri signer generate`), keeps the private key and its password outside the repo (e.g. in a password manager, with a backup), and stores it, with its password, as the repository secrets `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` for the release workflow. Only the public key is committed (in `tauri.conf.json`). Losing the private key means installed copies can never update; leaking it lets anyone ship an update. `docs/RELEASING.md` describes the setup, the release steps and a manual fallback.

## 9. Performance budgets

Measured on the author's Windows 10 machine with 1000 items, release build:
- Popup visible ≤ 100 ms after hotkey (warm).
- Search ≤ 50 ms per keystroke at 10k items.
- Idle CPU ≈ 0% (no polling, no timers more often than once a minute).
- Idle memory, all Hikae + WebView2 processes combined (private working set): target ≤ 150 MB; investigate WebView2 low-memory/suspend if over.
- Capture of a text item → stored ≤ 50 ms; OCR and link fetch are async and never block capture.

## 10. Testing

- **Rust unit tests:** `privacy` decisions, `detect` classification (table-driven), frecency math, URL secret-skip rules, retention pruning, migrations (create → migrate → verify), repository functions against a temp encrypted DB.
- **Rust integration tests (Windows-only):** clipboard watcher round-trip (write to clipboard → item stored), privacy format skip (write with `ExcludeClipboardContentFromMonitorProcessing` → nothing stored), OCR on a fixture image (skipped if no recognizer installed).
- **Frontend:** Vitest + Testing Library for keyboard navigation, filters, board picker, card rendering per kind; Tauri commands mocked.
- **Manual QA checklist** (in `docs/`) for OS integration: paste into Notepad, browser, VS Code, Office; elevated target behavior; multi-monitor and mixed DPI; light/dark switch while running; autostart; tray; update flow; KeePass entry not captured.

## 11. Roadmap after v1

- **v1.1:** notes on items, edit items, paste transforms (case, trim, etc.), snippets with variables (`{date}`, `{time}`, `{clipboard}`), OTP detection with "copy code" action, code signing + winget, optional Win+V takeover, non-activating popup.
- **Later:** encrypted sync between devices, secret detection with auto-expire, paste stack (sequential paste), source app/URL with "jump back", file copies, macOS/Linux.

## 12. Decisions made by the builder (owner to check)

- Architecture A (single process, popup hidden + WebView2 low-memory while idle).
- Default hotkey **Win+Alt+V**, fallback Ctrl+Alt+V (owner agreed).
- Builder drafts the 控 seal logo from Noto Serif JP (owner agreed).
- First-run welcome window; link fetching held until acknowledged.
- Repo: `github.com/Ashik234/hikae` (owner confirmed).
- Link title fetching **on by default** with the skip rules in §6.6.
- Activating popup + focus restore for v1; non-activating popup deferred.
- Boards replace tags/groups; Pinned is a built-in board.
- Frecency counts pastes from Hikae only, 7-day half-life, shelf of 8.
- Retention default 1000 items / 30 days; boards exempt.
- SQLCipher whole-DB encryption with DPAPI-wrapped key.
- `highlight.js` for code (auto-detect), plain CSS tokens instead of a component library.
- Project license MIT.

## 13. Left to the builder

- Crate choices within the constraints above (`clipboard-master` vs direct `windows` calls, SQLCipher vs SQLite3MultipleCiphers, HTTP client).
- How thumbnails/images reach the webview.
- Frontend state management and CSS approach.
- Exact detection heuristics and thresholds marked "builder may tune".
- Whether to add a CI release workflow in v1.
- Exact project folder layout beyond the modules named in §5.
