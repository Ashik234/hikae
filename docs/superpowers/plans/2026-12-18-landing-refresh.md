# Landing page refresh (L10) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Restyle the landing page to the approved preview: seal-red accent, light/dark switch, modern buttons, GIF-like videos, short feature lines, four purposeful animations.

**Architecture:** Plain HTML/CSS/JS in `site/`. `theme.js` (blocking, in `<head>`) sets `data-theme`; `motion.js` keeps clips playing on screen and adds `seen` to `[data-reveal]` sections; `style.css` carries tokens, layout and motion. The approved preview lives in the scratchpad (`redesign/`) and is the reference for the CSS.

**Tech Stack:** HTML, CSS, ES modules, Vitest + jsdom.

**Spec:** `docs/superpowers/specs/2026-12-18-landing-refresh-design.md`

## Global Constraints

- Build and test from PowerShell (`npx vitest run site`); never write source files with PowerShell `Set-Content`/`Out-File`; repo files are CRLF.
- CSP meta and `vercel.json` header unchanged; no inline scripts or styles; nothing loaded from other sites.
- Every colour is a theme variable (lines with a colour literal start with `--`).
- No video has `controls`; nothing pauses or plays a video on click.
- Reduced motion: no animation or transition, no video plays by itself.
- Commits end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

## Review Focus

- **First paint in the saved theme** (no flash) → Task 2 test that `theme.js` is a plain script in `<head>` before the stylesheet.
- **No JavaScript** → the switch hides and the system theme still applies → Task 2 CSS test for `:root:not([data-theme])`.
- **Storage blocked** (private mode throws on `localStorage`) → Task 2 test that the switch still works.
- **Reduced motion** → Task 1 init test (no `markSeen`, no clip playback) and Task 3 CSS test.
- **Feature lines creeping back to paragraphs** → Task 3 test caps each line at 70 characters.

---

### Task 1: GIF-like videos and section reveal

**Files:** Modify `site/motion.js`, `site/motion.test.js`, `site/index.html` (video attributes, `data-reveal`), `site/page.test.js`.

**Interfaces:** Produces `export function markSeen(sections: Element[], IO): IntersectionObserver | null` — threshold 0.35; on intersect adds class `seen` and unobserves; returns null without IO. `init(doc, win)` calls it with `[...doc.querySelectorAll('[data-reveal]')]` after clips, only without reduced motion.

- [ ] **Step 1: Failing tests.** motion.test.js: `markSeen adds seen once a section is on screen and stops watching it` (FakeIO gains `unobserve`; threshold 0.35; not-intersecting entry adds nothing); `markSeen does nothing without IntersectionObserver`; extend the init tests: with reduced motion nothing gets `seen` observed; otherwise `[data-reveal]` sections are observed. page.test.js: demo and chapter clips have no `controls` (replace `controls` in the attribute lists with `expect(v.hasAttribute('controls')).toBe(false)`); `#how` and `#compare` have `data-reveal`; `no video has controls` over all videos.
- [ ] **Step 2: Run** `npx vitest run site` — Expected: FAIL (markSeen missing; controls present).
- [ ] **Step 3: Implement** `markSeen`, wire it in `init`, update motion.js header comment (no controls; clips play on screen; reveal); remove `controls` from all five videos; add `data-reveal` to `#how` and `#compare`.
- [ ] **Step 4: Run** `npx vitest run site` — Expected: PASS.
- [ ] **Step 5: Commit** `feat(site): videos loop like GIFs; sections reveal once on screen`.

### Task 2: Light/dark switch

**Files:** Create `site/theme.js`, `site/theme.test.js`. Modify `site/index.html` (head script, nav button), `site/style.css` (tokens split; switch styles), `site/page.test.js`.

**Interfaces:** `theme.js` is a classic script (IIFE, no exports). Key `hikae-theme`; values `light`/`dark`. Button `#theme-toggle` (`type="button"`, `aria-label` "Switch to dark theme"/"Switch to light theme").

- [ ] **Step 1: Failing tests.** theme.test.js (jsdom; runs the file's source with `new Function`): `first visit follows the system` (matchMedia dark → `data-theme="dark"`); `a saved choice wins over the system`; `the switch flips the theme, saves it and relabels itself` (dispatch DOMContentLoaded, click); `the switch still works when storage is blocked` (localStorage getters throw). page.test.js: `theme.js loads first, as a plain script` (`script[src="theme.js"]` in head, no `type="module"`, no `defer`/`async`, before `link[rel=stylesheet]`); `the nav has the theme switch` (`button#theme-toggle[type=button]` with `aria-label`); CSS has `:root[data-theme="dark"]` and `:root:not([data-theme])` inside `@media (prefers-color-scheme: dark)`.
- [ ] **Step 2: Run** — Expected: FAIL.
- [ ] **Step 3: Implement** `theme.js` and the HTML; split the dark tokens in style.css as the spec says; switch styles (34 px square, icons swap with theme, hidden when `:root:not([data-theme])`).
- [ ] **Step 4: Run** `npx vitest run site` — Expected: PASS.
- [ ] **Step 5: Commit** `feat(site): light and dark switch, remembered per visitor`.

### Task 3: The new look and short feature lines

**Files:** Modify `site/style.css` (the preview's styles), `site/index.html` (hero h1 spans + stamp, labels, 25 short lines), `site/page.test.js`, `docs/QA.md`, `docs/FUTURE-FEATURES.md`.

- [ ] **Step 1: Failing tests.** `each feature is one short line` (every `#features li` text minus its `<b>` name ≤ 70 characters, trimmed); `the headline forgets, then the seal stamps` (`h1 .forgets` "Win+V forgets.", `h1 .keeps` "Hikae doesn't.", `h1 img.stamp[alt=""]`; `h1.textContent` unchanged); `buttons are never underlined` (CSS rule for `.download` has `text-decoration: none`); `animations stop when Windows asks for less motion` (a `prefers-reduced-motion: reduce` block sets `animation: none` and `transition: none`); `only the four chapters keep a label` (`.eyebrow` elements are exactly Find, Keep, Paste, Private).
- [ ] **Step 2: Run** — Expected: FAIL.
- [ ] **Step 3: Implement** the preview's `style.css`, the h1 markup, remove the four other `.eyebrow` lines, the short lines (README names unchanged).
- [ ] **Step 4: Docs.** QA "Landing page owner checks": Theme switch (flips, remembered after reload, no flash), Videos (no controls, loop, clips play on screen, reduced motion shows stills), Motion (headline stamp, keys press, Win+V column fades, FAQ opens). FUTURE-FEATURES: add `L10 — Landing page refresh: done 2026-12-18` under Next up.
- [ ] **Step 5: Run** `npx vitest run site`, then `npx vitest run` — Expected: all pass.
- [ ] **Step 6: Commit** `feat(site): modern look with the seal accent and short feature lines`.
