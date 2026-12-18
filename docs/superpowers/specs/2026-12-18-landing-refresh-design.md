# Landing page refresh (L10) — design

Approved 2026-12-18 by the owner from a live preview of the restyled page ("this is good"), with one change: no pause or play on the videos.

## Why

Before the Product Hunt launch the page looked dated: big flat blue "2000s" buttons, uppercase labels, a bright blue table header, long feature descriptions, and video controls over the clips. The owner wants a modern look, a light/dark switch, motion, and copy that gets to the point.

## Goals

- Modern, quiet look built around the red seal from the logo (the one accent), on an ink-and-paper palette, in light and dark.
- Light/dark switch in the nav; the first visit follows Windows, later visits keep the choice. No flash of the wrong theme.
- Buttons: 44 px tall, 15 px text, soft radius; solid primary (Download), outline secondary (Watch the demo). Never underlined, hover included.
- Videos play like GIFs: no controls, nothing to click, no pointer cursor. The hero demo autoplays and loops; chapter clips play while on screen (they still load only then).
- Each of the 25 features gets one short line (its README name is kept).
- Motion with a meaning, each once:
  - hero: "Win+V forgets." fades to grey, then the seal stamps next to "Hikae doesn't.";
  - the Win, Alt and V keys in "How it works" press in order when the steps come on screen;
  - in the comparison table, Win+V's "No" answers fade once the table is on screen;
  - FAQ answers open with a short slide, the + turns into ×.

## Non-goals and anti-goals

- No re-recorded media: the videos and GIF keep their light backdrop (owner's call).
- No web fonts, no outside scripts or styles, no inline styles or scripts: the CSP stays as it is.
- No scattered fade-ins on every section; no pause/play UI.
- No change to the page's facts, sections, links, comparison rows or FAQ questions.

## Constraints

- Everything visible and usable without JavaScript (the switch hides itself; the system theme applies).
- Windows "Animation effects" off (`prefers-reduced-motion: reduce`): no animation or transition, and no video plays by itself; the posters show instead.
- All colours stay theme variables (the existing CSS test).
- Phone width: nothing overflows; the comparison table keeps all three columns.

## Approaches

1. **Restyle the existing page in place (chosen).** New `style.css`, small HTML hooks, a tiny `theme.js`, `motion.js` gains one function. Keeps every test and fact; cheapest.
2. A component framework or CSS library: new build step and dependencies for a one-page site; rejected.
3. Re-record the media on a dark backdrop for dark mode: tried, and the owner said no, since the light frames suit light mode.

## Design decisions

- Palette (dark / light): background `#14161c` / `#f5f6f8`, surface `#1b1e26` / `#ffffff`, line `#2a2e3a` / `#e2e5eb`, text `#eceef3` / `#16181f`, muted `#9aa1b2` / `#5b6170`, seal `#d2402f` / `#c23a2b`.
- Type: Segoe UI Variable Display for headings (tight tracking), Segoe UI Variable Text for body; system fallbacks elsewhere.
- Theme switch: `theme.js`, a plain blocking script in `<head>` before the stylesheet, sets `data-theme` on `<html>` from `localStorage` (`hikae-theme`) or the system; the button `#theme-toggle` flips and saves it and updates its label ("Switch to dark theme" / "Switch to light theme"). CSS: `:root` light tokens, `:root[data-theme="dark"]` dark tokens, and the same dark tokens under `@media (prefers-color-scheme: dark) { :root:not([data-theme]) }` for no-JavaScript visitors.
- Reveal: sections with `data-reveal` (How it works, Compare) get class `seen` once 35% is on screen (`motion.js`, `markSeen`); CSS starts their animation from `.seen`.
- Section labels: only the four chapter names (Find, Keep, Paste, Private) stay, in sentence case with a seal-red mark; the other labels are removed.
- Nav sticks to the top with a blurred background.

## Left to the builder

Exact spacing, shadows and timing, as long as the preview's look holds.
