# Landing page v2 (L7): design

Approved direction: **A · Story**, shown on the preview page on 2026-12-18. Comparison against **Win+V only**.

## Why

The owner plans to launch Hikae on Product Hunt. Today's page (`site/index.html`) has a hero, one demo video and three short cards: a visitor can't tell what each feature is or why Hikae beats the clipboard history already in Windows. The new page must explain **every feature exactly**, show them (pictures and short clips of the real app), and answer "why not just Win+V?" with a table.

## Goals

- A visitor understands in 5 seconds what Hikae is ("Win+V forgets. Hikae doesn't.") and in 60 seconds everything it does.
- Every user-facing feature in the README's Features section appears on the page, under one of four parts: Find, Keep, Paste, Private.
- Each part has a short looping clip of the real popup doing that part's headline feature.
- A comparison table: Win+V against Hikae, honest (including where Win+V wins).
- An FAQ that answers what Reddit and Product Hunt visitors ask.
- Ready for the Product Hunt launch (L9) without another redesign: anchors to link to (`#compare`, `#faq`), a place for the badge, an Open Graph image.

## Non-goals

- No move to Vercel here (that is L8; this page must deploy unchanged on Pages now and on Vercel later).
- No framework, bundler or new npm dependency for the site.
- No comparison with third-party tools (owner: "no need for comparing Ditto").
- No analytics, cookies, fonts or anything loaded from another site.
- No Product Hunt badge yet (added on launch day, L9).

## Anti-goals (a failure even if it works)

- A claim on the page that the app doesn't do, or a Win+V claim we can't source.
- A page that loads anything from another site (it breaks the privacy promise and the CSP).
- Videos that blast motion at people who asked for less of it, or that can't be paused.
- A heavy page: five autoplaying videos downloaded before the visitor scrolls.

## Constraints (unchanged from L3)

- Plain `site/` folder: HTML, CSS, small ES modules; CSP meta `default-src 'self'` with `connect-src https://api.github.com`; `referrer no-referrer`.
- Published set: `site/*` (minus `*.test.js`), `docs/media/*` as `media/`, the seal. Pages workflow unchanged except where the tests require.
- Tests in `site/*.test.js` run with the repo's Vitest (PowerShell).
- Demo media comes only from `scripts/demo/record.mjs` driving the real popup with the mock backend; all content fictional.
- Copy style: plain words, short sentences, Windows terms ("Settings › Privacy").

## Approaches considered

1. **Extend the plain `site/` and add 4 chapter clips to the recorder (chosen).** Keeps CSP, tests and the no-build site; deploys unchanged on Pages and Vercel; ~1.5–2.5 MB of extra video.
2. Same page with still screenshots only. Fastest, but "show exactly what it does" is weaker.
3. Rebuild in Astro/Next. Fits Vercel, but adds a build and dependencies for one page.

## The page, top to bottom

Nav: seal + Hikae · Features · Compare · FAQ · Privacy (PRIVACY.md) · GitHub · **Download** button (same target as the hero's).

1. **Hero** (two columns, stacks on narrow screens)
   - `h1`: **Win+V forgets. Hikae doesn't.**
   - Lead: "A free clipboard manager for Windows 10 and 11. It keeps everything you copy, finds the words inside your screenshots, and never uploads a thing."
   - `#download` button (kept: `download.js` fills the latest installer and `#download-info` "Hikae X.Y.Z"), plus a secondary "Watch the demo" link to `#demo`.
   - "Free and open source · No account · Windows 10 and 11", and the existing SmartScreen note (unchanged wording, keeps "More info").
   - Right column: the existing `hikae-demo.mp4` (`id="demo"`), same attributes as today.
2. **How it works** (`#how`): three numbered cards: Copy as usual · Press Win+Alt+V (the popup opens at your text cursor) · Type a word, press Enter (pastes into the app you were in).
3. **Features** (`#features`): four chapters, alternating picture side. Each: eyebrow, heading, a bullet list naming every feature in that part, and the chapter clip. Each bullet starts with the feature's **README name verbatim in bold** (exactly as in the first column of the README's feature tables, e.g. "Paste as…", "Quick paste hotkeys", "QR codes in screenshots"), followed by one line from the README's text, shortened. Every bold name in the README's four feature tables appears exactly once.
   - **Find** (`#find`): Search everything · Offline OCR · Smart cards · Filter by app · QR codes in screenshots · Image viewer. Clip: search "INV-2041", the invoice opens in the viewer with matches boxed.
   - **Keep** (`#keep`): Duplicates merged · Frequent shelf · Boards · Copied files · Snippets · Quick paste hotkeys. Clip: Ctrl+B files an item into a board, then the board's tab shows it.
   - **Paste** (`#paste`): Keyboard first · Paste queue · QR code · Combine copies · Paste as… · Colour tools · JSON tools · Grab text from the screen · Save or copy images as files. Clip: three Ctrl+clicks get order badges, then right-click › Paste as.
   - **Private** (`#private`): Local and encrypted · Respects password managers · Hides secrets · Clean links. Clip: the masked API key with its countdown, then a link preview "Cleaned 3 trackers · Show original".
   - Under the chapters, a one-line strip from the README's "Light and native" bullets: No polling · Feels like Windows · Big screenshots welcome.
4. **Compare** (`#compare`): heading "Why not just use Win+V?", lead "Windows' own clipboard history is fine for the last few copies. Hikae is for everything after that." Table, two columns **Win+V** and **Hikae**:

   | Row | Win+V | Hikae |
   |---|---|---|
   | How much it keeps | The last 25 items | 1,000 items for 30 days by default; you can choose no limit |
   | After a restart | Wiped, except pinned items | Kept, encrypted on your PC |
   | Search | No | Yes, as you type |
   | Words inside screenshots | No | Yes, read offline |
   | Masks API keys and card numbers | No | Yes, deleted after 10 minutes |
   | Removes link trackers | No | Yes, original kept |
   | Folders for things you reuse | Pins only | Boards and snippets |
   | Paste several in order | No | Paste queue |
   | Paste as plain text, UPPERCASE, JSON… | No | Yes |
   | Sync between PCs | Yes, with a Microsoft account | No, local only by design |
   | Price | Free, built in | Free, open source |

   Under it: "Win+V facts from Microsoft's support page" linking `https://support.microsoft.com/help/4464215`. It's a real `<table>` with `<th scope>` so screen readers read it.

   Sources: "25 items" and "wiped on restart except pinned" are stated on Microsoft's clipboard pages (checked 2026-12-18). The "No" cells are things Win+V's panel doesn't have, which Microsoft can't state; the owner confirms each by opening Win+V on Windows 10 and Windows 11 (a QA owner check, before L9). The 4 MB per-item limit and a "stored encrypted" row were dropped: not sourced well enough. Hikae's limits come from Settings › Privacy (1,000 items / 30 days defaults, "No limit" option) and PRIVACY.md.
5. **FAQ** (`#faq`): `<details>` items, no script: What is a clipboard manager? · Is it free? What's the catch? · Does anything I copy leave my PC? (link PRIVACY.md) · Why does Windows say "Windows protected your PC"? · Does it replace Win+V? (both keep working; Hikae is Win+Alt+V, changeable) · Windows 10 too? (yes, OCR included).
6. **Closing band**: "Copy something. Find it next week." + second Download link to the releases page (plain link; only the hero button is wired by `download.js`).
7. **Footer**: unchanged links (Releases, Report a bug, Privacy, License, Source).

Kept from today: the privacy sentence "No account, no telemetry. Your history is encrypted on your PC and never uploaded." (in the Private chapter's intro).

## Clips

- `record.mjs` gets a `--clips` mode that records only the four clips; the plain run (no flag) now does shots, video and clips (a few minutes longer, accepted). `--shots` and `--video` keep their meaning.
- Clips use the same `VIDEO_STAGE` (880×620 at deviceScaleFactor 2), captions, `DILATION` slow-motion capture and ffmpeg path as the main video. Refactor `recordVideo` into a shared `capture(page, cdp, name, script)` that records frames while `script` runs and an `encode(frames, outFile, { width })` step; the main video calls it with today's script and full size, the clips with their own scripts and `-vf scale=1280:-2`. Each capture gets its own frame folder under `.out/`.
- If a clip needs something the mock doesn't do yet (for example the board tab after Ctrl+B), extend `data.mjs` / `mock.ts`; the content stays fictional. The secret's countdown text only has to look right in the frames (it doesn't need to tick).
- Output to `docs/media/`: `clip-find.mp4`, `clip-keep.mp4`, `clip-paste.mp4`, `clip-private.mp4` (5–8 s each, H.264, `+faststart`, no audio, 1280 px wide, target ≤ 700 KB each) and a poster `clip-<name>.png` (the clip's last frame) for each.
- Each clip starts with the popup already open, so there's no dead time.
- The README table in `scripts/demo/README.md` lists the new files.

## Video behaviour (`motion.js`)

- Every `<video>` on the page: muted, loop, playsinline, controls, an `aria-label` describing what it shows, `poster` set.
- Chapter clips use `preload="none"` and **no** `autoplay` attribute: `motion.js` plays a clip when at least half of it is on screen (IntersectionObserver) and pauses it when it leaves; with `prefers-reduced-motion: reduce` nothing autoplays (the hero video included) and the controls still work.
- Without JavaScript, or where `IntersectionObserver` doesn't exist, the clips show their poster and play on request (no autoplay). Tests stub `IntersectionObserver` and `matchMedia`.

## Sharing metadata

- `<meta property="og:title|og:description|og:image|og:url">` and `twitter:card summary_large_image`, image `media/og.png` (1200×630, rendered by the recorder from a small `scripts/demo/pages/og.html`: seal, "Win+V forgets. Hikae doesn't.", a popup screenshot). `og:url` is `https://ashik234.github.io/hikae/` and `og:image` is `https://ashik234.github.io/hikae/media/og.png` (absolute, as the protocol requires); L8 changes them if the domain changes. `og.png` lands in `docs/media/`, which the workflow already publishes, so `pages.yml` doesn't change.

## Tests (`site/page.test.js`, `site/motion.test.js`)

- Update the hero test to the new `h1`; keep download-button, SmartScreen and "every local reference is published" and "loads nothing from other sites" tests.
- New: every feature title in the README's feature tables (`**Name**` in the first column of the four tables under "## Features") appears in the page text, verbatim; four chapter ids exist, each with a `<video>` whose `src` and `poster` are published files; the compare table has exactly the two columns "Win+V" and "Hikae" and the "Sync between PCs" row; the Microsoft source link exists; the FAQ has 6 `<details>`; OG tags point to a published image.
- `motion.test.js`: in-view plays and out-of-view pauses; reduced motion never plays; hero video still honours reduced motion.

## Left to the builder

- CSS details (spacing, breakpoints; must work at 320 px), exact bullet wording within the README's facts.
- How the recorder drives each clip, within the clip scripts above.
- Whether the poster is the last frame or a chosen frame, as long as it shows the feature.

## Later (not here)

- L8: Vercel hosting (headers in `vercel.json` replace the CSP meta; `og:url` follows the domain).
- L9: Product Hunt badge (self-hosted image, not loaded from producthunt.com), gallery images, tagline.
