# Future features

Ideas the owner wants to build later. Each needs a design pass (brainstorm, then spec, then plan) before any code.

When new features are being discussed, start from this list.

**Shipped (published releases):**
- **v0.1.0** (first release).
- **v0.1.1:** image viewer A1, movable popup, pause/settings/autostart fixes.
- **v0.1.2:** B1 update toggle, B2 Settings gear and Ctrl+,.
- **v0.1.3** (2026-12-08): three planned batches in one release:
  - A3 select and copy text in screenshots, I15 grab text from the screen, I1 Paste as, I18 save image as file, with OCR, viewer and paste fixes.
  - The batch planned as "v0.1.4": I3 auto-hide secrets, I2 clean links, fixes X1–X4.
  - The batch planned as "v0.1.5": I4 paste queue, I16 collect mode, I6 quick-paste hotkeys, fixes Y1–Y5.
- **v0.1.4** (2026-12-15): three batches in one release:
  - Tools batch: I7 filter by app, I8 colour tools, I12 JSON tools, I19 duplicate cleanup, plus fixes.
  - Share batch: S1 copied files, S2 QR codes, S3 snippets, plus fixes W1–W4.
  - shadcn/ui batch: U1 popup, viewer, Settings and Welcome on shadcn/ui, resizable 340 px text panel; Collect renamed to Combine copies, with styled tooltips.

The "v0.1.4" and "v0.1.5" headings further down are the names those batches had while planned; both shipped in the published v0.1.3. Batches are named while they are built, and the version is set at release (the last published version + 1).

Each version bundles at least 5 items: features, upgrades and bug fixes.

## Next up

In order, chosen 2026-12-17 and reordered 2026-12-18 (website first, then the Android app, then the signed installer, with the Product Hunt kit last) with publishing Hikae for other people in mind. Each still goes through brainstorm, spec and plan first. Show this list first when the owner asks what to do next. Mockups of L3, L4 and L5 were shown on the preview page on 2026-12-17.

1. **L7 — Landing page v2 (for Product Hunt): done 2026-12-18** (branch `feat/landing-v2`; direction A · Story, Win+V-only comparison; demo media re-recorded with the current UI). Added 2026-12-18. Every feature explained with a picture or a short looping clip (made with `scripts/demo/record.mjs`), a comparison table against Win+V (and possibly Ditto; check every third-party cell before publishing), an FAQ, a Product Hunt badge spot and an Open Graph image. Three directions shown on the preview page on 2026-12-18 (Story, Feature tour, Versus Win+V); the owner picks.
2. **L8 — Host the site on Vercel instead of GitHub Pages: done 2026-12-18** (branch `feat/vercel-hosting`; <https://hikae.vercel.app/>, built by `scripts/build-site.mjs` with `vercel.json`; the Pages workflow now only forwards the old address; visits counted with Vercel Web Analytics, noted in PRIVACY.md; owner sets up the Vercel project, see `docs/QA.md`). Added 2026-12-18. Deploy `site/` (plus `docs/media` and the seal) from the GitHub repo with a `vercel.json`: real security headers instead of the CSP meta tag, clean URLs, a preview link for every pull request. Owner-only steps: create the Vercel project, connect the repo, and (optional) buy and point a domain. Turn off the Pages workflow once Vercel serves the site, and update the README, QA and `site/page.test.js`. Open questions: custom domain or `*.vercel.app`; Vercel Web Analytics or none (the privacy page promises no third-party requests).
3. **L10 — Landing page refresh: done 2026-12-18** (branch `feat/landing-refresh`). Added 2026-12-18 after the owner found L7's look dated. Seal-red accent on an ink-and-paper palette, a light/dark switch, modern buttons, videos that loop like GIFs with no controls, one short line per feature, and four small animations with a meaning (headline forgets then the seal stamps, keys press, Win+V's column fades, FAQ opens). Media kept as recorded.
4. **L11 — Changelog page: done 2026-12-18** (`site/changelog.html` at <https://hikae.vercel.app/changelog>). Added 2026-12-18. Every release, newest first, linked from the nav and footer; Release notes under the Download button opens it. Each release adds its entry (see `docs/RELEASING.md`); the tests keep it in step with `package.json` and the What's new notes.
5. **L12 — Search basics: done 2026-12-18** (`site/robots.txt`, `site/sitemap.xml`, `site/404.html`). Added 2026-12-18. `robots.txt`, `sitemap.xml` (home and changelog) and a styled 404 page with a way home, so search engines find both pages and a broken link isn't a dead end.
6. **M1 — Android app (try-out, GitHub download only).** Added 2026-12-18. Not for the Play Store: an APK on the GitHub releases page. A Hikae bubble while typing opens a small popup to search history and paste. The person picks how it works: history kept on the phone only, or synced with Hikae on their PC (local network, no account). Research: `reports/Hikae mobile companion app scope.md`. Brainstorm first.
7. **L13 — GitHub stars on the site.** Added 2026-12-18. A star count or Star on GitHub button on the landing page. Open question: fetch the count live from the GitHub API (already allowed by the page's CSP) or a plain link with no count.
8. **L1 — Trusted installer.** Moved up 2026-12-18. See the table below. Before L9, so Product Hunt visitors don't hit "Windows protected your PC".
9. **L9 — Product Hunt launch kit.** Added 2026-12-18. Gallery images (1270×760), a 240×240 thumbnail, a tagline under 60 characters, the first maker comment, and the badge on the site on launch day. Best after L1 (signed installer), so first-time visitors don't hit "Windows protected your PC".

## Done in the tour batch (built 2026-12-17, version set at release)

The owner checks are in `docs/QA.md`.

### L3 — Landing page: done
- `site/` (plain HTML, CSS and one small script) is published to <https://ashik234.github.io/hikae/> by the Site workflow, with `docs/media` and the seal copied in; nothing else from `docs/` goes public. The owner turns Pages on once.
- Hero with Download (the script links the latest installer and its version; without it, the Releases page), a SmartScreen note, the real demo video, three feature cards, a privacy strip linking PRIVACY.md. No winget line until Hikae is on winget; no analytics, fonts or third-party scripts.

### L4 — Privacy page: done
- `PRIVACY.md` says what Hikae keeps, where (the exact folders), what it never stores, everything that goes online with the switch that stops it, and what it can't protect against. The README keeps a short summary and links to it; Settings › About has How Hikae handles your data. The landing page (L3) should link it or move it to the site.
- New switch Settings › About › Check for updates automatically (on by default): off stops the 6-hourly background check; Check for updates still works.

### L5 — Feedback link: done
- Settings › About › Feedback has Report a bug and Suggest an idea; each opens a GitHub issue form in the default browser with the Hikae and Windows versions filled in. Nothing from the history is sent.
- The URL is built in Rust from a fixed base; the forms are `.github/ISSUE_TEMPLATE/bug_report.yml` and `idea.yml`.

### I20 — What's new card: done
- After an update, the first popup open shows one card with that version's changes (after the tour when it runs); popup changes have Show me, others say where they live, and small fixes share one line. Esc or Got it closes it for good; new installs never see it.
- The notes are written by hand for each release in `src/whatsNew/notes.ts` (see `docs/RELEASING.md`); Settings › About lists the running version's notes.

### U2 — First-run tour: done
- The first popup open after a copy (or after updating an existing install) starts an 8-step, keyboard-friendly tour that outlines the real controls and shows your own hotkeys; Esc ends it, and it resumes where it stopped if you click away.
- Settings › General has "Show the tour again", which restarts it at step 1 on the next popup open.

## Done in v0.1.4: shadcn/ui batch (built 2026-12-15)

The owner checks are in `docs/QA.md`.

### U1 — Move the whole UI to shadcn/ui: done in v0.1.4
- The popup, image viewer, Settings and Welcome now use shadcn/ui (Radix) components in the Hikae look (the A + C look: Windows feel, `--accent`, compact 52 px rows), with real tooltips in place of `title` hints.
- The viewer's OCR text panel is rebuilt: 340 px wide, resizable from 260 px to 50% of the window, and the width is remembered.

### Combine copies rename and tooltips: done in v0.1.4
- **Collect renamed to "Combine copies".** The bar explains itself ("copy text anywhere and it's added to one item", then "N copies joined into one item"), and the tray item and README follow.
- **Styled tooltips** on the Combine copies and Settings buttons, using the shadcn Tooltip; the old in-house `Tooltip` component is deleted.

## Done in v0.1.4: tools batch (built 2026-12-10)

Four features and four fixes. The owner checks are in `docs/QA.md`.

### I7 — Filter by app: done in v0.1.4
`app:chrome` in the search box limits results to that source app (prefix match, case-insensitive) and combines with other words. Clicking the app name in a row fills the search with `app:<name>` (only its first word when the name has a space); the right-click menu has "Show only from <app>".

### I8 — Colour tools: done in v0.1.4
Paste as HEX, RGB or HSL on colour items. The preview shows the three values and the WCAG contrast against white and black, with an AAA, AA, AA large or Fail badge.

### I12 — JSON tools: done in v0.1.4
Paste as Formatted JSON or Minified JSON on JSON items; key order is kept. The preview shows formatted JSON and code previews show a language label.

### I19 — Duplicate cleanup: done in v0.1.4
Copies that differ only in surrounding whitespace are one item; the newest copy's text wins. A row shows "×N", the preview says "Copied N times". A one-time background pass on the first start merges existing duplicates (board memberships kept). Truncated very large texts are left as they are.

### Fixes: done in v0.1.4 (tools batch)
- The queue start retries when another app holds the clipboard.
- Home/End work in the image viewer's text list.
- Deleted history is overwritten on disk (SQLite `secure_delete`).
- A flaky test was fixed.

## Done in v0.1.4: share batch (built 2026-12-11)

Three features and four fixes. The owner checks are in `docs/QA.md`.

### S1 — Copied files: done in v0.1.4
Files copied in Explorer are kept as one item (a list of paths): Enter pastes them as files, Shift+Enter as paths, and Paste as offers Paths, Names and Paths in quotes. Right-click › Show in Explorer selects the file. Missing files fall back to pasting their paths.

### S2 — QR codes: done in v0.1.4
Show: the QR button or Ctrl+Q shows a text or link as a QR code to scan with a phone. Read: a QR code in a copied screenshot is read, its text is searchable, and the viewer shows it with Copy and Open (nothing opens by itself). Secrets in QR codes are masked.

### S3 — Snippets: done in v0.1.4
A built-in Snippets board. `{date}`, `{time}`, `{clipboard}` and `{cursor}` are filled when its items are pasted; `{{date}}` writes a literal `{date}`; Paste as › Without placeholders pastes the text as typed. The preview marks placeholders.

### Fixes: done in v0.1.4 (share batch)
- W1: the duplicate cleanup pass reads at most 8 MB of text per batch, so the store lock is never held long while hashing.
- W2: the image viewer's per-line copy buttons are reachable by keyboard, with a visible focus ring.
- W3: a relative or unusable `HIKAE_PROFILE_DIR` is rejected with a warning and the normal profile is used.
- W4: file items in Paste all paste their paths; the queue pastes them as files.

## Done in v0.1.3: batch planned as "v0.1.5" (built 2026-12-08)

Three features and five fixes. The owner checks are in `docs/QA.md`.

### F1 — Paste queue (I4): done in v0.1.3
Ctrl+click several items in the popup. Enter pastes them all joined by newlines (text only); Ctrl+Enter pastes them one by one, each Ctrl+V pasting the next item, using Windows delayed rendering. The tray shows "Paste queue 2 of 5". A copy from another app ends the queue. Queue writes never reach Hikae history or Win+V.

### F2 — Collect mode (I16): done in v0.1.3
Tray › Collect copies, or the popup's Collect button: each copy is added to one growing item, with a banner showing the count. Secrets are never added; Grab text never collects.

### F3 — Quick-paste hotkeys (I6): done in v0.1.3
Settings › General › Quick paste: global Ctrl+Alt+1–9 (or Ctrl+Shift, Alt+Shift) paste the first nine items of a board without opening the popup. Off by default.

### Fixes: done in v0.1.3
- **Y1** a link copied with a trailing newline is one item.
- **Y2** a stray `&` left after cleaning a link is dropped.
- **Y3** PGP private keys are masked.
- **Y4** the viewer text panel works by keyboard.
- **Y5** secret links are not findable by their page title.

## Done in v0.1.3: batch planned as "v0.1.4" (built 2026-12-08)

Two features and four fixes. The owner checks are in `docs/QA.md`.

### F1 — Auto-hide secrets (I3): done in v0.1.3
Likely API keys, tokens, card numbers and private keys are masked in the list (🔒 label, "deletes in N min"), left out of search, the frequent shelf and the link-title fetcher, and deleted after 10 minutes by default. Settings › Privacy › Secrets has "Hide and delete secrets" and "Delete after". "Show" reveals one in the preview. Boards keep them. Older items are masked but never deleted.

### F2 — Clean links on copy (I2): done in v0.1.3
Tracking parameters are removed when a link is captured, and the original is kept. Right-click › "Paste original link"; the preview shows "Cleaned N trackers · Show original". Settings › Privacy › Links has "Clean tracking from links" and "Also clean the clipboard right away" (off by default).

### Fixes: done in v0.1.3
- **X1** grab cancel race.
- **X2** "Couldn’t copy the text" after a failed grab copy.
- **X3** sturdier store-open test.
- **X4** viewer Shift cursor and text-panel row markup.

## Done in v0.1.2 (agreed 2026-12-04, built 2026-12-05)

Small release. Both items are done; the owner checks are in `docs/QA.md`.

### B1 — "Install updates automatically" setting: done in v0.1.2
- **Why:** updates always install silently today, and there is no way to turn that off. Settings → About only has "Check for updates".
- **What:**
  - A toggle in Settings → About → Updates, labelled **"Install updates automatically"**, on by default.
  - **On:** today's behaviour. Hikae checks at startup and every 6 hours, downloads, waits until no Hikae window is open, then installs and restarts.
  - **Off:** Hikae still checks. When an update is found, it shows "Hikae X.Y.Z is available" in the tray tooltip/menu and in About, and the owner clicks **Install and restart**.
- **Touches:**
  - `updater.rs`: the scheduler's `next_action` gains a setting input.
  - `settings.rs`: a new field with a serde default, so old files load as "on".
  - `About.tsx`: the toggle.
  - Tray: the menu item when an update is available.

### B2 — Open Settings from the popup: done in v0.1.2
- **Why:** today the only way to reach Settings is the tray icon, which Windows often hides under the "^" overflow.
- **What:**
  - A ⚙ gear button at the right end of the popup's top bar, after the filter chips. It must not be a drag region.
  - The shortcut **Ctrl+,** inside the popup.
  - Both open the Settings window, using the existing `open_settings` command, and hide the popup.
- **Touches:** `Popup.tsx`/`SearchBar.tsx`, `useKeyboard.ts`, and the footer hint.

## Block C — Changeable popup keys (later)
- **Why:** the shortcut that opens Hikae can already be changed (Settings → General → Shortcut). The keys inside the popup and viewer are fixed: Space, ↑/↓, Enter, Shift+Enter, Ctrl+1–9, Ctrl+B, Delete, `T`, `+`/`−`/`0`/`1`.
- **What:** a "Keyboard" section in Settings that lists the actions, lets the owner record a new key for each, and blocks conflicts. A "Reset to defaults" button.
- **Open questions:**
  - Which actions are remappable?
  - How does this interact with IME input and with typing in the search box (see ruling R7, "Space after ↑/↓")?

## Block A — Image viewer before pasting

### A1 — Viewer: done in v0.1.1
Zoom and pan, ←/→ flip with a thumbnail strip, search hits boxed on the image, info line, `T` text panel.

### A3 — Select and copy text in screenshots: done in v0.1.3
In the viewer with the text panel open: drag across words to select them, double-click for a line, Shift+drag to pan, Ctrl+C / Ctrl+A, a floating Copy button, and panel rows with hover outline, line select and per-line copy. Copied text does not become a history item. Owner checks are in `docs/QA.md`.

### A2 — Edit before pasting (its own design; a real mini-editor)
1. **Quick edit:** crop, and blur or black out regions (passwords, names, emails), then paste the edited image.
   - Decide whether the edit replaces the stored item or pastes a one-off copy.
2. **Paste smaller:** paste at 50%, or fit to 1280 px wide, so 4K screenshots stay readable in chat and email.

**Open question:** for edits, keep the original, the edited version, or both in history?

## Ideas to pick from (suggested 2026-12-04, not chosen yet)

The owner will pick from these later. Move a picked idea into its own block above before designing it.

Size: **S** is a small release, **M** is a feature release, **L** is a multi-release project.

| # | Idea | What it gives you | Size |
|---|---|---|---|
| I1 | **Paste as…** menu (done in v0.1.3) | Paste plain, UPPERCASE, lowercase, trimmed, joined on one line, or as a Markdown link. Shift+Enter today is only plain. | S |
| I2 | **Clean links on copy** (done in v0.1.3) | Strip tracking parameters (`utm_*`, `fbclid`, `si`…) from copied links, with a per-item "keep original". Links are the owner's #1 clipboard use. | S |
| I3 | **Auto-expire secrets** (done in v0.1.3) | Detect passwords, API keys, tokens and card numbers. Mask them in the list and delete them after N minutes. Win+V can't do this. | M |
| I4 | **Paste queue** (done in v0.1.3) | Select several items (Ctrl+click), then paste them one after another with repeated Ctrl+V, or all at once joined by newlines. | M |
| I5 | **Snippets with placeholders** (done in v0.1.4) | Saved text like an email signature, address or reply template. Placeholders such as `{date}`, `{clipboard}` and `{cursor}` are filled in at paste. | M |
| I6 | **Quick-paste hotkeys** (done in v0.1.3) | Global Ctrl+Alt+1–9 paste the first 9 items of a chosen board without opening the popup. | S |
| I7 | **Filter by app** (done in v0.1.4) | Click a source app (chrome, kiro…) in the list to show only items copied from that app. Add an `app:` search prefix. | S |
| I8 | **Color tools** (done in v0.1.4) | For color items: copy as HEX, RGB or HSL, and show a contrast check against white and black. | S |
| I9 | **QR code** (done in v0.1.4) | Show a QR code for any text or link (to send to a phone), and read QR codes found in screenshots. | S |
| I11 | **Drag out of the popup** | Drag an item or image straight into another app or onto the desktop as a file. | M |
| I12 | **JSON and code tools** (done in v0.1.4) | For code and JSON items: format or minify JSON, copy as a one-liner, and detect the language for highlighting. | S |
| I13 | **Sync between PCs** | Opt-in, end-to-end encrypted sync of history and boards. Needs a server or a cloud-folder approach. | L |
| I14 | **Smart boards** | Auto-boards by rule, for example "all links from github.com" or "screenshots from Snipping Tool", that fill themselves. | M |
| I15 | **Grab text from the screen** (done in v0.1.3) | A global shortcut, then drag a box anywhere on screen: the text in it goes straight to the clipboard (and history). Win+V can't; today it needs PowerToys. Reuses the OCR and the v0.1.3 text model. | M |
| I16 | **Append mode** (done in v0.1.3, as "Collect", now "Combine copies") | Toggle "collect": each copy is added to one growing item (with a newline), so you can gather bits from several places and paste once. | S |
| I17 | **Copied files** (done in v0.1.4) | Keep files copied in Explorer as items: paste them again as files, or paste their full path as text. | M |
| I18 | **Save image as file** (done in v0.1.3) | From the viewer or the context menu: save a screenshot to Desktop/Downloads, or copy it as a PNG file for upload boxes that won't take a pasted image. | S |
| I19 | **Duplicate cleanup** (done in v0.1.4) | Collapse near-identical copies (same text with different whitespace, re-copied screenshots) into one item with a count. | S |
| I20 | **What's new tour** (done in the tour batch, as the What's new card) | After an update that adds features, a short tour of only the new controls. | S |

## Launch checklist (reference only)

Things that decide whether strangers install it and keep it, more than any single feature.

| # | Item | Why it matters |
|---|---|---|
| L1 | **Trusted installer** | The installer is unsigned, so Windows shows "Windows protected your PC" and many people stop there. Options: publish on the Microsoft Store (free for individuals; the Store signs it), free open-source signing (SignPath Foundation), or Azure Trusted Signing (~US$10/month). |
| L2 | **winget** | `winget install Hikae` is how many Windows power users (Reddit's audience) install tools. |
| L3 | **Demo GIF and landing page** (done in the tour batch) | A 20-second GIF in the README (search a screenshot by its text, paste) and a one-page site on GitHub Pages. The post links there. |
| L4 | **Privacy page** (done in the tour batch) | One short page: everything stays on your PC, encrypted, no telemetry, no account. Reddit will ask. |
| L5 | **Feedback path** (done in the tour batch) | Issue templates (bug, idea) and a "Send feedback" link in Settings → About. |
| L6 | **First-run polish** | A 3-step welcome showing the shortcut, search-in-images and boards; checked on a clean Windows 10 and 11 install, high-DPI and two monitors. |

## Other backlogs
- Small deferred fixes from the reviews: `docs/BUGFIX-BACKLOG.md` ("Nice to have").
- Manual checks still to run: `docs/QA.md`, the "v0.1.1 owner checks", "v0.1.2 owner checks", the three "v0.1.3 owner checks" sections, and the "Tools batch", "Share batch" and "shadcn batch owner checks" sections (all three shipped in v0.1.4), and the "Tour batch owner checks" section (not released yet).
