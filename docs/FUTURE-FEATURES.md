# Future features

Ideas the owner wants to build later. Each needs a design pass (brainstorm, then spec, then plan) before any code.

When new features are being discussed, start from this list.

**Shipped:** v0.1.0 (first release), v0.1.1 (image viewer A1, movable popup, pause/settings/autostart fixes), v0.1.2 (B1 update toggle, B2 Settings gear and Ctrl+,), v0.1.3 (A3 select and copy text in screenshots; I15 grab text from the screen; I1 Paste as; I18 save image as file; OCR, viewer and paste fixes), v0.1.4 (I3 auto-hide secrets; I2 clean links; grab cancel, grab copy-failure note, store-open test and viewer fixes), v0.1.5 (I4 paste queue; I16 collect mode; I6 quick-paste hotkeys; five fixes Y1–Y5), then the tools batch (I7 filter by app, I8 colour tools, I12 JSON tools, I19 duplicate cleanup, plus fixes; version set at release).

## Next versions (features only, 2026-12-05)

1. **v0.1.3:** select and copy text in screenshots (A3), grab text from the screen (I15), Paste as (I1), and save image as file (I18). Done; one combined release, merged to `main` but not yet published.
2. **v0.1.4:** auto-hide secrets (I3), clean links (I2) and 4 fixes. Done; one combined release.
3. **v0.1.5:** paste queue (I4), collect mode (I16), quick-paste hotkeys (I6) and 5 fixes. Done; one combined release.
4. Then the rest of the ideas, in the owner's order.

Each version bundles at least 5 items: features, upgrades and bug fixes.

## Next up

Chosen by the owner on 2026-12-11 for the next batch. Each still goes through brainstorm, spec and plan first. Show this list first when the owner asks what to do next.

### Already on branch `feat/combine-copies` (not merged)
- **Collect renamed to "Combine copies".** The bar explains itself ("copy text anywhere and it's added to one item", then "N copies joined into one item"), and the tray item and README follow.
- **Styled tooltips** on the Combine copies and Settings buttons. This is a small in-house `Tooltip` component, a stopgap until U1 below replaces it with the shadcn Tooltip.

### U1 — Move the whole UI to shadcn/ui
- **Why:** the owner wants one consistent component library for the popup, the viewer and Settings, starting with real tooltips everywhere in place of `title` attributes.
- **What:**
  - Adopt [shadcn/ui](https://ui.shadcn.com) (MIT; components are copied into the repo and built on Radix primitives).
  - Replace the hand-written buttons, chips, menus, dialogs, switches, inputs and tooltips across the popup, image viewer and Settings.
  - Every `title=` hint becomes a shadcn `Tooltip`, including the one on Settings with its Ctrl+, keycaps.
- **Open questions:**
  - **Tailwind.** shadcn needs Tailwind CSS. The app has plain CSS with tokens in `src/styles/tokens.css`, so either move fully to Tailwind or map the tokens into Tailwind's theme.
  - **The look must stay.** Keep the Windows look: Segoe UI, light/dark/acrylic backdrops, `--accent`, and the compact 52 px rows.
  - **Keyboard and focus.** Radix focus handling must not pull focus out of the search box, and keyboard rules such as Esc order and the Tab zones must still hold.
  - **Bundle size and start-up time** of the popup.
  - **Tests.** jsdom tests rely on roles and names, so check them as each component is swapped.
  - **Order of work:** popup first, then viewer, then Settings; or all at once.
- **Size:** L.

### U2 — First-run tour
- **Why:** features such as Combine copies, Snippets, QR, Paste as and the paste queue are hard to discover; the owner did not recognise Combine copies when testing.
- **What:**
  - The first time the popup opens after install (or after an update that adds features), show a short, skippable step-by-step tour that points at the real controls: the hotkey, search and filters, Space to preview, Enter and Shift+Enter, boards, Combine copies, Snippets with placeholders, Ctrl+Q for QR, and Settings.
  - Settings gets "Show the tour again".
- **Open questions:**
  - **Steps.** How many, and which. A separate short "What's new" tour after an update?
  - **Where "seen" is stored** (settings.json).
  - **Pointing at controls.** How a step points at a control inside the small popup window.
  - **Keyboard.** The tour must work with the keyboard only.
  - **Build order.** Build it on shadcn (U1) components, so U1 comes first or together.
- **Size:** M.

## Done in the tools batch (built 2026-12-10, version set at release)

Four features and four fixes. The owner checks are in `docs/QA.md`.

### I7 — Filter by app: done in the tools batch (version set at release)
`app:chrome` in the search box limits results to that source app (prefix match, case-insensitive) and combines with other words. Clicking the app name in a row fills the search with `app:<name>` (only its first word when the name has a space); the right-click menu has "Show only from <app>".

### I8 — Colour tools: done in the tools batch (version set at release)
Paste as HEX, RGB or HSL on colour items. The preview shows the three values and the WCAG contrast against white and black, with an AAA, AA, AA large or Fail badge.

### I12 — JSON tools: done in the tools batch (version set at release)
Paste as Formatted JSON or Minified JSON on JSON items; key order is kept. The preview shows formatted JSON and code previews show a language label.

### I19 — Duplicate cleanup: done in the tools batch (version set at release)
Copies that differ only in surrounding whitespace are one item; the newest copy's text wins. A row shows "×N", the preview says "Copied N times". A one-time background pass on the first start merges existing duplicates (board memberships kept). Truncated very large texts are left as they are.

### Fixes: done in the tools batch
- The queue start retries when another app holds the clipboard.
- Home/End work in the image viewer's text list.
- Deleted history is overwritten on disk (SQLite `secure_delete`).
- A flaky test was fixed.

## Done in the share batch (built 2026-12-11, version set at release)

Three features and four fixes. The owner checks are in `docs/QA.md`.

### S1 — Copied files: done in the share batch (version set at release)
Files copied in Explorer are kept as one item (a list of paths): Enter pastes them as files, Shift+Enter as paths, and Paste as offers Paths, Names and Paths in quotes. Right-click › Show in Explorer selects the file. Missing files fall back to pasting their paths.

### S2 — QR codes: done in the share batch (version set at release)
Show: the QR button or Ctrl+Q shows a text or link as a QR code to scan with a phone. Read: a QR code in a copied screenshot is read, its text is searchable, and the viewer shows it with Copy and Open (nothing opens by itself). Secrets in QR codes are masked.

### S3 — Snippets: done in the share batch (version set at release)
A built-in Snippets board. `{date}`, `{time}`, `{clipboard}` and `{cursor}` are filled when its items are pasted; `{{date}}` writes a literal `{date}`; Paste as › Without placeholders pastes the text as typed. The preview marks placeholders.

### Fixes: done in the share batch
- W1: the duplicate cleanup pass reads at most 8 MB of text per batch, so the store lock is never held long while hashing.
- W2: the image viewer's per-line copy buttons are reachable by keyboard, with a visible focus ring.
- W3: a relative or unusable `HIKAE_PROFILE_DIR` is rejected with a warning and the normal profile is used.
- W4: file items in Paste all paste their paths; the queue pastes them as files.

## Done in v0.1.5 (planned 2026-12-08, built 2026-12-08)

Three features and five fixes. The owner checks are in `docs/QA.md`.

### F1 — Paste queue (I4): done in v0.1.5
Ctrl+click several items in the popup. Enter pastes them all joined by newlines (text only); Ctrl+Enter pastes them one by one, each Ctrl+V pasting the next item, using Windows delayed rendering. The tray shows "Paste queue 2 of 5". A copy from another app ends the queue. Queue writes never reach Hikae history or Win+V.

### F2 — Collect mode (I16): done in v0.1.5
Tray › Collect copies, or the popup's Collect button: each copy is added to one growing item, with a banner showing the count. Secrets are never added; Grab text never collects.

### F3 — Quick-paste hotkeys (I6): done in v0.1.5
Settings › General › Quick paste: global Ctrl+Alt+1–9 (or Ctrl+Shift, Alt+Shift) paste the first nine items of a board without opening the popup. Off by default.

### Fixes: done in v0.1.5
- **Y1** a link copied with a trailing newline is one item.
- **Y2** a stray `&` left after cleaning a link is dropped.
- **Y3** PGP private keys are masked.
- **Y4** the viewer text panel works by keyboard.
- **Y5** secret links are not findable by their page title.

## Done in v0.1.4 (planned 2026-12-05, built 2026-12-08)

Two features and four fixes. The owner checks are in `docs/QA.md`.

### F1 — Auto-hide secrets (I3): done in v0.1.4
Likely API keys, tokens, card numbers and private keys are masked in the list (🔒 label, "deletes in N min"), left out of search, the frequent shelf and the link-title fetcher, and deleted after 10 minutes by default. Settings › Privacy › Secrets has "Hide and delete secrets" and "Delete after". "Show" reveals one in the preview. Boards keep them. Older items are masked but never deleted.

### F2 — Clean links on copy (I2): done in v0.1.4
Tracking parameters are removed when a link is captured, and the original is kept. Right-click › "Paste original link"; the preview shows "Cleaned N trackers · Show original". Settings › Privacy › Links has "Clean tracking from links" and "Also clean the clipboard right away" (off by default).

### Fixes: done in v0.1.4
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
| I2 | **Clean links on copy** (done in v0.1.4) | Strip tracking parameters (`utm_*`, `fbclid`, `si`…) from copied links, with a per-item "keep original". Links are the owner's #1 clipboard use. | S |
| I3 | **Auto-expire secrets** (done in v0.1.4) | Detect passwords, API keys, tokens and card numbers. Mask them in the list and delete them after N minutes. Win+V can't do this. | M |
| I4 | **Paste queue** (done in v0.1.5) | Select several items (Ctrl+click), then paste them one after another with repeated Ctrl+V, or all at once joined by newlines. | M |
| I5 | **Snippets with placeholders** (done in the share batch, version set at release) | Saved text like an email signature, address or reply template. Placeholders such as `{date}`, `{clipboard}` and `{cursor}` are filled in at paste. | M |
| I6 | **Quick-paste hotkeys** (done in v0.1.5) | Global Ctrl+Alt+1–9 paste the first 9 items of a chosen board without opening the popup. | S |
| I7 | **Filter by app** (done in the tools batch, version set at release) | Click a source app (chrome, kiro…) in the list to show only items copied from that app. Add an `app:` search prefix. | S |
| I8 | **Color tools** (done in the tools batch, version set at release) | For color items: copy as HEX, RGB or HSL, and show a contrast check against white and black. | S |
| I9 | **QR code** (done in the share batch, version set at release) | Show a QR code for any text or link (to send to a phone), and read QR codes found in screenshots. | S |
| I10 | **Export / import** | Back up the history and boards to one encrypted file, and restore it on a new PC. Encryption is DPAPI-free, with a password. | M |
| I11 | **Drag out of the popup** | Drag an item or image straight into another app or onto the desktop as a file. | M |
| I12 | **JSON and code tools** (done in the tools batch, version set at release) | For code and JSON items: format or minify JSON, copy as a one-liner, and detect the language for highlighting. | S |
| I13 | **Sync between PCs** | Opt-in, end-to-end encrypted sync of history and boards. Needs a server or a cloud-folder approach. | L |
| I14 | **Smart boards** | Auto-boards by rule, for example "all links from github.com" or "screenshots from Snipping Tool", that fill themselves. | M |
| I15 | **Grab text from the screen** (done in v0.1.3) | A global shortcut, then drag a box anywhere on screen: the text in it goes straight to the clipboard (and history). Win+V can't; today it needs PowerToys. Reuses the OCR and the v0.1.3 text model. | M |
| I16 | **Append mode** (done in v0.1.5, as "Collect") | Toggle "collect": each copy is added to one growing item (with a newline), so you can gather bits from several places and paste once. | S |
| I17 | **Copied files** (done in the share batch, version set at release) | Keep files copied in Explorer as items: paste them again as files, or paste their full path as text. | M |
| I18 | **Save image as file** (done in v0.1.3) | From the viewer or the context menu: save a screenshot to Desktop/Downloads, or copy it as a PNG file for upload boxes that won't take a pasted image. | S |
| I19 | **Duplicate cleanup** (done in the tools batch, version set at release) | Collapse near-identical copies (same text with different whitespace, re-copied screenshots) into one item with a count. | S |

## Launch checklist (reference only)

Things that decide whether strangers install it and keep it, more than any single feature.

| # | Item | Why it matters |
|---|---|---|
| L1 | **Trusted installer** | The installer is unsigned, so Windows shows "Windows protected your PC" and many people stop there. Options: publish on the Microsoft Store (free for individuals; the Store signs it), free open-source signing (SignPath Foundation), or Azure Trusted Signing (~US$10/month). |
| L2 | **winget** | `winget install Hikae` is how many Windows power users (Reddit's audience) install tools. |
| L3 | **Demo GIF and landing page** | A 20-second GIF in the README (search a screenshot by its text, paste) and a one-page site on GitHub Pages. The post links there. |
| L4 | **Privacy page** | One short page: everything stays on your PC, encrypted, no telemetry, no account. Reddit will ask. |
| L5 | **Feedback path** | Issue templates (bug, idea) and a "Send feedback" link in Settings → About. |
| L6 | **First-run polish** | A 3-step welcome showing the shortcut, search-in-images and boards; checked on a clean Windows 10 and 11 install, high-DPI and two monitors. |

## Other backlogs
- Small deferred fixes from the reviews: `docs/BUGFIX-BACKLOG.md` ("Nice to have").
- Manual checks still to run: `docs/QA.md`, the "v0.1.1 owner checks", "v0.1.2 owner checks" and "v0.1.3 owner checks", "v0.1.4 owner checks", "v0.1.5 owner checks" and "Tools batch owner checks" sections.
