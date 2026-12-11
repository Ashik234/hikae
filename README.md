<p align="center">
  <img src="assets/logo/hikae-seal.svg" width="96" height="96" alt="Hikae seal logo (控)">
</p>

# Hikae

**A copy kept for later.** (控え, pronounced *hee-kah-eh*)

Hikae is a clipboard manager for Windows 10 and 11. It keeps what you copy, learns what you
paste again and again, and puts it one keystroke away. Links show their page title,
screenshots are searchable by the text inside them, and everything stays on your PC,
encrypted.

<p align="center">
  <img src="docs/media/hikae-demo.gif" width="720" alt="Hikae demo: the popup opens, arrows through the history, a search for INV-2041 finds an invoice screenshot by its text and opens it with the matches boxed, three items are Ctrl+clicked for the paste queue, and a link preview shows its trackers removed">
</p>
<p align="center"><sub><a href="docs/media/hikae-demo.mp4">Watch it as an MP4</a></sub></p>

## Features

[Find](#find-anything-you-copied) · [Keep](#keep-what-you-reuse) · [Paste](#paste-faster) ·
[Privacy](#private-by-default) · [Light and native](#light-and-native) ·
[Keyboard shortcuts](#keyboard-shortcuts)

### Find anything you copied

<p align="center">
  <img src="docs/media/01-popup-overview.png" width="49%" alt="The popup: Frequent shelf, boards and the history list with smart cards">
  <img src="docs/media/02-search-screenshot-text.png" width="49%" alt="Searching INV-2041 opens an invoice screenshot with the matching words boxed">
</p>

| Feature | What it does |
| --- | --- |
| **Search everything** | Type to search item text, link titles, the text inside screenshots and board names. Substring search works for URLs, code and Japanese/Chinese text. |
| **Offline OCR** | Copied images are read with the OCR engine built into Windows (Windows 10 too), so a screenshot of an invoice is found by typing its number. Nothing leaves your PC. |
| **Smart cards** | Links show the page title and site icon, colors a swatch, code is highlighted, JSON is pretty-printed, screenshots show as thumbnails. |
| **Filter by app** | Type `app:chrome` in the search box to show only items copied from that app (prefix match, any case); it combines with other words. Or click the app name in a row, or right-click › **Show only from …**. |
| **QR codes in screenshots** | A QR code in a copied image is read and its text is searchable. The preview shows it with **Copy** and **Open**; nothing opens by itself. |
| **Image viewer** | **Space** opens a screenshot large, with the words you searched for boxed. Press **T** for its text: drag across words to select and copy them. |

### Keep what you reuse

| Feature | What it does |
| --- | --- |
| **Duplicates merged** | Copies that differ only in whitespace (a trailing newline or spaces, blank lines at the start or end) are one item. The newest copy's text wins, and a row shows **×N** when you copied it more than once. |
| **Frequent shelf** | Hikae notices what you paste most (frecency, 7-day half-life) and keeps it in a row at the top of the popup. |
| **Boards** | **Ctrl+B** files an item into a named board (Work, Personal, …) where it stays forever, untouched by history clean-up. **Ctrl+P** adds it to *Pinned*. |
| **Copied files** | Files copied in Explorer are kept as a list of paths. **Enter** pastes them as files, **Shift+Enter** as paths; right-click › **Show in Explorer**. |
| **Snippets** | Add text to the built-in **Snippets** board. `{date}`, `{time}`, `{clipboard}` and `{cursor}` are filled when it is pasted; `{{date}}` writes a literal `{date}`. Paste as › **Without placeholders** pastes it as typed. |
| **Quick paste hotkeys** | Global keys (Ctrl+Alt+1–9 by default) paste a board's first nine items into the app you are in, without opening the popup. Off by default: **Settings › General › Quick paste**. |

### Paste faster

<p align="center">
  <img src="docs/media/04-paste-queue.png" width="49%" alt="Three items picked with order badges and the Paste all / Paste one by one bar">
  <img src="docs/media/06-paste-as-menu.png" width="49%" alt="Right-click menu with the Paste as submenu: plain text, uppercase, title case, Markdown link and more">
</p>

| Feature | What it does |
| --- | --- |
| **Keyboard first** | **Win+Alt+V** opens the popup at your text cursor. Type to search, **Enter** pastes into the app you were in. See [Keyboard shortcuts](#keyboard-shortcuts). |
| **Paste queue** | **Ctrl+click** several items. **Enter** pastes them all on separate lines (not with images; a file item gives its paths); **Ctrl+Enter** pastes them one by one, each **Ctrl+V** giving the next. The tray shows "Paste queue 2 of 5". Nothing is added to history or Win+V. |
| **QR code** | **QR** in the preview, or **Ctrl+Q**, shows a text or link as a QR code to scan with a phone. |
| **Combine copies** | Click **Combine copies** in the popup (or **Tray › Combine copies**), then copy text from anywhere: each copy joins one growing item, one per line, and the bar under the search box counts them. Press **Stop** when done and paste them all at once. Images, files and secrets stay separate items. |
| **Paste as…** | Right-click › **Paste as**: Plain text, UPPERCASE, lowercase, Title Case, Trimmed, One line, or (links) Markdown link. Colours add HEX, RGB and HSL; JSON adds Formatted JSON and Minified JSON (key order is kept). Files add Paths, Names and Paths in quotes; items on the Snippets board add Without placeholders. The stored item is not changed. |
| **Colour tools** | On a colour item, **Paste as** offers Plain text, HEX, RGB and HSL. The preview shows all three values and the WCAG contrast against white and black, with an AAA, AA, AA large or Fail badge. |
| **JSON tools** | On a JSON item, **Paste as** offers Formatted JSON or Minified JSON. The preview shows it formatted, and code previews carry a language label. |
| **Grab text from the screen** | **Win+Shift+X** (or Tray › Grab text from screen), drag a box around any text on any monitor: it is read with OCR, copied and saved. The snapshot stays in memory only. |
| **Save or copy images as files** | Right-click a screenshot to save it as a PNG in Downloads, or copy it as a file for Explorer or an upload box that won't take a pasted image. |

### Private by default

<p align="center">
  <img src="docs/media/03-secret-masked.png" width="49%" alt="A copied API key masked with a lock label and a deletion countdown">
  <img src="docs/media/05-clean-link.png" width="49%" alt="Link preview saying Cleaned 3 trackers with a Show original button">
</p>

| Feature | What it does |
| --- | --- |
| **Local and encrypted** | No account, no sync, no telemetry. The database is encrypted at rest. Details in [Privacy and threat model](#privacy-and-threat-model). |
| **Respects password managers** | Copies flagged "don't record this" are skipped, as are apps you list (KeePass, KeePassXC, 1Password, Bitwarden, Enpass, Dashlane and NordPass by default). Pause recording from the tray. |
| **Hides secrets** | API keys, tokens, card numbers and private keys are masked as `••••••••••` with a 🔒 label, left out of search and deleted after 10 minutes (**Settings › Privacy › Secrets**). **Show** reveals one, pasting works as usual, and boards keep them. |
| **Clean links** | Tracking parameters (`utm_*`, `fbclid`, `si` and more) are removed from copied links. The original is kept: right-click › **Paste original link**, or **Show original** in the preview. Optionally clean the clipboard too (**Settings › Privacy › Links**). |

### Light and native

- **No polling.** Hikae wakes up only when the clipboard changes, and the popup's web view uses
  little memory while hidden.
- **Feels like Windows.** Follows the light/dark theme and accent color, sits in the tray,
  starts with Windows (optional) and updates itself from GitHub Releases.
- **Big screenshots welcome.** Any common size is captured, 4K and 8K included; an image is
  skipped only if it is over 25 MB as a PNG or would take more than 256 MiB once decoded.

## Keyboard shortcuts

**In the popup**

| Key | Action |
| --- | --- |
| **Win+Alt+V** | Open Hikae (falls back to Ctrl+Alt+V if the key is taken) |
| Type | Search |
| `app:chrome` | Search only items copied from that app (combine with other words) |
| **↑ / ↓** | Move |
| **Tab** | Move between the shelf, boards and the list |
| **Enter** | Paste into the app you were in |
| **Shift+Enter** | Paste as plain text |
| **Ctrl+1–9** | Paste the Nth item |
| **Space** | Preview, or open a screenshot (while searching, press ↑/↓ first; until then Space types a space) |
| **Ctrl+B** / **Ctrl+P** | Add to a board / Pin |
| **Ctrl+Q** | QR code of the selected item |
| **Delete** | Remove |
| **Ctrl+click** or **Ctrl+Space** | Pick items for the paste queue |
| **Enter** / **Ctrl+Enter** with items picked | Paste all / Paste one by one |
| **Ctrl+,** | Settings (or the **⚙** button) |
| **Esc** | Clear picked items, then close |

**In the image viewer**

| Key | Action |
| --- | --- |
| **← / →** | Previous / next screenshot |
| **Home / End** | First / last |
| **+ / −**, wheel, double-click | Zoom |
| **0** / **1** | Fit / 100% |
| Drag | Pan |
| **T** | Text panel: drag across words to select, **Ctrl+C** or Copy to copy, double-click a word for its line, **Shift+drag** pans |
| **Enter** / **Shift+Enter** | Paste the image / its text |
| **Esc** or **Space** | Back |

**Anywhere**

| Key | Action |
| --- | --- |
| **Win+Shift+X** | Grab text from the screen (change it in **Settings › General**) |
| **Ctrl+Alt+1–9** | Quick paste from a board (off by default; Ctrl+Shift or Alt+Shift also available) |

## Install

1. Download `Hikae_X.Y.Z_x64-setup.exe` from the
   [latest release](https://github.com/Ashik234/hikae/releases/latest).
2. Run it. It installs for your user only; no administrator rights are needed.
3. **The v1 installer is not code-signed**, so Windows SmartScreen will warn you
   ("Windows protected your PC"). Click **More info → Run anyway**. Signed builds and winget
   are planned for v1.1.

On first start a small welcome window shows the shortcut and the link-title setting. After
that Hikae lives in the tray.

- **Starts with Windows.** On by default in the welcome window; turn it off or on again in
  **Settings › General**.
- **Updates itself silently.** Hikae checks GitHub Releases at startup and every 6 hours,
  installs a new version without asking and restarts (a few seconds). While the popup,
  Settings or the welcome window is open it waits, trying again every 10 minutes.
  With automatic installs on, Tray › Check for updates installs one straight away.
- **Or updates only when you say so.** Untick **Settings › About › Install updates
  automatically** and Hikae still checks, but never installs by itself. While an update is
  waiting, the tray tooltip says "Hikae X.Y.Z is available", the tray menu shows **Install
  Hikae X.Y.Z**, and About shows **Install and restart**.

## Using it

- Press **Win+Alt+V** to open the popup near your text cursor (or the mouse pointer). Start
  typing to search, press **Enter** to paste.
- Drag the popup by its top bar to move it; from then on it opens where you last moved
  it. **Settings › General › Popup opens** switches between *Near the text cursor* (the
  default) and *Where I last moved it*.
- If Win+Alt+V is taken by another program, Hikae falls back to **Ctrl+Alt+V** and says so
  in Settings and in the tray tooltip. You can choose any shortcut with Ctrl, Alt or Win in
  **Settings › General**.
- Press **Win+Shift+X** to grab text from anywhere on the screen (see Features).
- Right-click the tray icon to pause recording (5 minutes, 1 hour or until resumed), open
  Settings or check for updates.
- **OCR needs a Windows language with OCR support.** Most installed display languages have
  it. If *Settings › About* says OCR is not available, add a language with OCR support in
  Windows **Settings → Time & language → Language**.

### Pasting into apps run as administrator

Windows does not let a normal app send keystrokes to an app running as administrator
(User Interface Privilege Isolation). When the target app is elevated, Hikae's automatic
Ctrl+V is silently blocked. The item is still on the clipboard, so just **press Ctrl+V
yourself**. Hikae cannot reliably detect this case.

## Privacy and threat model

- **Local only.** History is stored on your PC, in `%LOCALAPPDATA%\Hikae\hikae.db`; settings
  in `%APPDATA%\Hikae\settings.json`. There is no account, no sync and no telemetry.
- **Encrypted at rest.** The whole database (including the search index) is encrypted with
  SQLCipher. The random 256-bit key is stored next to it in `db.key`, protected with Windows
  DPAPI for your user account.
- **What this protects against:** other Windows users on the same PC, and offline copies of
  your disk or backups.
- **What it does not protect against:** malware running as you. DPAPI unlocks the key for
  any program running under your account, so such a program can read your history (as it
  could read your clipboard directly). Hikae is not a password vault.
- If the key cannot be unlocked (for example, the profile was copied to another PC), Hikae
  starts a fresh history and keeps the old files renamed next to it.
- **Secrets are skipped.** Clipboard data marked by password managers as private
  (`ExcludeClipboardContentFromMonitorProcessing`, `CanIncludeInClipboardHistory = 0`,
  `CanUploadToCloudClipboard = 0`, `Clipboard Viewer Ignore`), anything copied from an
  ignored app, and anything copied while paused is never stored, searched or fetched.

### Link titles and icons

To show a page title and icon, Hikae fetches the page once. This sends the URL to that
site, so the fetch follows strict rules:

- Only `http`/`https` links. Never `localhost`, IP addresses, or hosts that resolve to
  private, loopback or link-local addresses (checked at fetch time, and the connection is
  pinned to the checked address).
- Never URLs that look like they carry a secret: query parameters such as `token`, `key`,
  `sig`, `code`, `auth`, `password`, `secret`, `session`, `otp`, or long opaque path segments.
- A plain GET with no cookies, no login and a generic User-Agent; 3-second timeout, at most
  256 KB read, at most 3 redirects. Nothing is fetched until you have seen the welcome window.
- Fetches go **directly to the site; system proxies are not used** (the address check above
  would not hold through a proxy). Behind a proxy-only network, link titles simply stay empty.

To turn it off: **Settings › General › Fetch link titles and icons** (also offered in the
welcome window). Links then show their domain and URL only.

## Build from source

Builds are tested on Windows 10 x64. You need:

- **Node.js 20+** and npm
- **Rust stable, MSVC toolchain** (`rust-toolchain.toml` pins `stable-x86_64-pc-windows-msvc`;
  rustup picks it up automatically)
- **Visual Studio 2022 Build Tools** with the *Desktop development with C++* workload
- **Strawberry Perl** (the bundled SQLCipher builds a vendored OpenSSL, which needs a native
  Windows Perl)
- Possibly **CMake** and **NASM**: `aws-lc-sys` (pulled in by the TLS stack) may need them on
  machines where its prebuilt path does not apply.

Run the builds from **PowerShell or cmd, not Git Bash**: Git Bash puts its own (msys) Perl
first on `PATH`, which breaks the vendored OpenSSL build.

```powershell
npm install
npm run tauri dev                                  # run in development
npm run tauri build                                # release build + installers
npm test                                           # frontend tests (Vitest)
cargo test --manifest-path src-tauri/Cargo.toml    # Rust tests
# Windows integration tests (they overwrite your clipboard):
cargo test --manifest-path src-tauri/Cargo.toml -- --ignored --test-threads=1
# Search performance tests at 10k items (release only; a debug run prints "skipped"):
cargo test --manifest-path src-tauri/Cargo.toml --release --test store_search -- --ignored --test-threads=1
```

The `--ignored` run above also includes the search performance tests. In a debug build they
only print "release-only perf test; skipped in debug" and pass, so the timings they assert
come from the `--release` command alone.

Publishing a release (version bump, update signing, `latest.json`) is described in
[docs/RELEASING.md](docs/RELEASING.md). The update-signing key is created and kept by the
project owner; builds without it run normally but cannot self-update.

### Testing with a throwaway profile

Set `HIKAE_PROFILE_DIR` to a folder to keep everything there instead of your real profile:
`settings.json`, `hikae.db` and `db.key`, the log file and the WebView2 data. This is how
the performance numbers in [docs/QA.md](docs/QA.md) were measured. Hikae still registers its
global shortcut and is still single-instance, so quit your normal copy first. The autostart
setting is not part of the profile: turning it on or off still changes your real
"start with Windows" entry.

```powershell
cargo run --manifest-path src-tauri/Cargo.toml --example seed -- "$env:TEMP\hikae-test" 1000
$env:HIKAE_PROFILE_DIR = "$env:TEMP\hikae-test"
.\src-tauri\target\release\hikae.exe
```

The `seed` example fills a new, empty folder with 1000 varied items (pass another count as
the second argument) and writes settings with the welcome done and autostart off.

## Quality checks

[docs/QA.md](docs/QA.md) has the manual test checklist (pasting into real apps, multi-monitor,
themes, autostart, updates, password managers, …) and the measured performance numbers.

## License

Hikae is released under the [MIT License](LICENSE).

The logo uses the outline of 控 from Noto Serif JP (SIL Open Font License 1.1). See
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for this and other third-party notices.
