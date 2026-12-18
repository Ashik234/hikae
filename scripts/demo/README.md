# Demo media harness

Makes the README / LinkedIn screenshots and demo video from the **real popup UI**, without
running Hikae. The app in `src/` runs unchanged in headless Chrome; only the Tauri backend is
replaced by a mock with made-up data.

```powershell
node scripts/demo/record.mjs            # everything below
node scripts/demo/record.mjs --shots    # screenshots only
node scripts/demo/record.mjs --video    # video only
node scripts/demo/record.mjs --clips    # landing-page clips and og.png only
```

Run it from the repo root in PowerShell. It needs Google Chrome (or set `CHROME_PATH`) and
`ffmpeg` on PATH; everything else is already in `node_modules`. It takes about 3 minutes and
writes to `docs/media/`:

| File | What it shows |
| --- | --- |
| `01-popup-overview.png` | Frequent shelf, boards and smart cards (link with title and icon, colour, secret, code, screenshot) |
| `02-search-screenshot-text.png` | Search `INV-2041` → the invoice screenshot open in the viewer, matches boxed |
| `03-secret-masked.png` | A masked API key: 🔒 label and "deletes in N min" |
| `04-paste-queue.png` | Three Ctrl+clicked items with order badges and the selection bar |
| `05-clean-link.png` | Link preview: "Cleaned 3 trackers · Show original" |
| `06-paste-as-menu.png` | Right-click › Paste as |
| `07-settings-privacy.png` | Settings › Privacy (secrets and link cleaning) |
| `hikae-demo.mp4` | ~33 s walkthrough, 1760×1240, H.264, 30 fps |
| `hikae-demo.gif` | The same, 720 px wide, looping |
| `clip-find.mp4` / `.jpg` | Landing page, Find: search `INV-2041`, the invoice opens with the matches boxed |
| `clip-keep.mp4` / `.jpg` | Keep: Ctrl+B files the colour into Work, then the Work board shows it |
| `clip-paste.mp4` / `.jpg` | Paste: three Ctrl+clicks, then right-click › Paste as |
| `clip-private.mp4` / `.jpg` | Private: the masked API key, then a link preview with its trackers cleaned |
| `og.png` | 1200×630 link-preview image (`pages/og.html`) for the landing page's Open Graph tags |

Clips are 1280 px wide, 5–8 s, and must stay under 700 KB each; their JPEG posters (the last frame) under 120 KB, since browsers fetch posters on page load. The run fails otherwise.

## How it works

- `vite.config.mjs` serves the repo root, so `scripts/demo/popup.html` can load the real
  `src/main.tsx`. `entry.ts` imports `mock.ts` first, then the app.
- `mock.ts` uses `@tauri-apps/api/mocks` (`mockIPC` with event mocking, `mockWindows`) to answer
  every command the popup and Settings call. Search, filters, boards and the frequent shelf work
  against `data.mjs`.
- `stage.html` is the "desktop": a neutral backdrop with the app in a 640×480 iframe (the popup
  window's size), a window shadow, and, for the video only, a drawn pointer and key captions.
  The mock's `viewer_mode` grows the frame, as the real window grows for the image viewer.
- `record.mjs` starts Vite, launches a throwaway headless Chrome (its own temp profile, removed
  afterwards) and drives it over the DevTools protocol with Node's built-in `WebSocket`:
  - `pages/invoice.html` and `pages/sprint.html` are rendered to PNG first; their word boxes are
    read from the DOM and become the images' OCR text and boxes.
  - Image and favicon requests (`http://img.localhost/...`) are answered from those PNGs and
    `icons/*.svg` with `Fetch.requestPaused`.
  - Screenshots use deviceScaleFactor 2. Any console error, uncaught exception, unmocked command
    or "undefined" text in the UI fails the run (a `failure.png` lands in `.out/`).
  - The video is recorded in slow motion (CSS animations at ¼ speed, the script waiting 4× as
    long) because a full-size screenshot takes ~120 ms; frame times are then divided by 4 and
    ffmpeg resamples to 30 fps. The caret is hidden in the video, since JS timers (its blink)
    are not slowed.
- Temporary output goes to `scripts/demo/.out/` (git-ignored). Env: `DEMO_PROFILE_DIR` (where
  the temp Chrome profile goes), `DEMO_KEEP_FRAMES=1` (keep the video frames).

All demo content is fictional: companies, domains, addresses and the invoice are made up, and
the "API key" is not in any real key format (it is built by concatenation in `data.mjs`).

## Known limits

- The viewer's **T** text panel is not shown: in Chromium (and so WebView2) it renders about
  120 px wide, because `.viewer-ocr { width: min(32%, 360px) }` resolves against its own `auto`
  grid track. Worth fixing in `src/styles/viewer.css` before featuring it.
- The Settings window is shown without its Windows title bar (the real one is decorated).
