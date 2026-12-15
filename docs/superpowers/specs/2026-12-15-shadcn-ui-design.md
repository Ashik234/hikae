# U1: the whole UI on shadcn/ui, and a readable text panel in the viewer (design)

Owner request (2026-12-15): start U1 from `docs/FUTURE-FEATURES.md` ("Move the whole UI to shadcn/ui"). While looking at the mockups, the owner showed two screenshots of the image viewer's text panel squeezed to about two letters wide ("Se / ar / ch / Re / dd / it") and asked that the next update make copying text from images good, with the panel readable whenever it is open.

Decisions marked **(owner)** were made by the owner in the brainstorm; everything else is my call and can be overridden. No version change in this batch: the version is set only when the owner says "release now" (last published + 1).

## Contents
1. **Setup:** Tailwind v4 and shadcn/ui, limited to the shadcn parts, with shadcn's colour variables mapped onto Hikae's tokens.
2. **Viewer** (built first): the text panel rebuilt (option A), toolbar, tooltips, footer and thumbnail-strip fixes.
3. **Popup:** tooltips everywhere, shadcn look for buttons, menus, the board picker and banners, with the popup's own keyboard handling kept.
4. **Settings and Welcome:** shadcn Switch, Select, Input, Button and AlertDialog.
5. **Cleanup:** dead CSS and the in-house `Tooltip` removed, docs and QA checks updated.

## Why
- The owner wants one consistent component library across the popup, the viewer, Settings and Welcome, starting with real tooltips everywhere in place of slow, unstyled `title` hints.
- Copying text out of screenshots is a core feature (A3, I15), and today the text panel is unreadable. In `src/styles/viewer.css` the panel is `width: min(32%, 360px)` inside a grid column sized `auto` (`.viewer-main { grid-template-columns: minmax(0, 1fr) auto }`). The column sizes itself from the panel's content, then the panel takes 32% of that column. So the panel is always about a third as wide as its own text, and `overflow-wrap: anywhere` then splits words letter by letter. Short OCR lines make it extreme.

## Goals, non-goals, anti-goals
- **Goals:**
  - Every button, switch, select, input, menu, dialog and tooltip in the popup, viewer, Settings and Welcome looks like one system (shadcn shapes, Hikae colours).
  - The viewer's text panel is readable at every window size and image shape, and copying a line, a selection or all text is one obvious click.
  - Every `title=` hint becomes a styled tooltip.
- **Non-goals (later):**
  - The grab-text overlay (`grab.html`): a full-screen selection box with no controls worth swapping.
  - U2 first-run tour (built on top of this).
  - Remappable popup keys (Block C).
  - Moving app-specific layout (list rows, viewer stage, thumbnail strip, seal) to Tailwind.
  - Resizing the text panel by keyboard.
  - A bottom-docked panel for wide images (mockup option B, not chosen).
- **Anti-goals (a failure even if it works):**
  - The popup feels different from the keyboard: focus leaves the search box, Esc order changes, Tab zones change, or a key stops working.
  - The look drifts to stock shadcn: neutral greys, black accents, Geist/Inter, no Windows blue, no selection pill.
  - The popup opens noticeably slower.
  - Acrylic, mica, light or dark stop following the setting.

## Global constraints
- New dependencies must be MIT and/or Apache-2.0, or another permissive licence already shipped by Hikae (ISC, Zlib), with notices added to `THIRD_PARTY_NOTICES.md`. shadcn/ui (MIT), Radix primitives (MIT), Tailwind CSS (MIT), `class-variance-authority` (Apache-2.0), `clsx` (MIT), `tailwind-merge` (MIT) and `lucide-react` (ISC) qualify.
- Windows 10/11 WebView2 only; no other browser targets.
- Privacy rules unchanged: never log clipboard content or OCR text.
- No version bump.
- Existing tests keep passing; tests find controls by role and name, not by class, wherever possible.

## Approaches (considered)

**Look** (owner picked "A and C combined" from three popup mockups):
- A: today's Fluent look, shadcn under the hood only.
- B: stock shadcn (zinc greys, Geist, black accents). Rejected by the owner; it reads as a web app, not a Windows tool.
- C: shadcn shapes with Hikae's colours and font.
- **Chosen (owner): A + C.** Details in "Look" below.

**Keyboard in the popup** (owner):
- (a) Full Radix: menus and the picker take focus and handle their own keys. Rejected: typing stops reaching search while a menu is open, and about 300 lines of `useKeyboard.ts` plus many keyboard tests would be reworked.
- **(b) Chosen: shadcn look, our keys.** `useKeyboard.ts` keeps driving the context menu, its submenu, the board picker and the Esc order; focus never leaves the search box. Radix-driven components are used only where popup keys aren't involved: tooltips, Settings, Welcome and the viewer's toolbar buttons.

**Text panel layout** (owner picked A from three viewer mockups):
- **A, chosen: side panel, 340 px, resizable, width remembered.**
- B: auto, with a side panel normally and a bottom panel for wide, short images. Not chosen.
- C: 50/50 reading mode. Not chosen; the image gets too small.

**Scope and order** (owner): the whole app in one update, with the viewer built first.

**Tailwind** (owner):
- **1, chosen: Tailwind only for the shadcn parts.** shadcn components go in `src/components/ui/` as shipped, and app-specific layout stays in plain CSS.
- 2: everything in Tailwind. Rejected: a huge diff for the same visible result, with a high regression risk.
- 3: no Tailwind, Radix plus own CSS. Rejected: it isn't shadcn, and shadcn components can't be copied in.

## Look (A + C)
- **Kept from today (A):**
  - fonts: Segoe UI Variable / Segoe UI, Cascadia Mono for code
  - colours: the Windows blue `--accent` and all colours from `tokens.css`; light, dark, mica and acrylic
  - the 控 seal
  - list rows: compact 52 px, with the 3 px blue pill on the left of the selected row and the selected tint
  - the flat segmented filter chips
  - the borderless search box in the top bar
- **From shadcn (C):**
  - outlined buttons (`variant="outline"`) for toolbar and secondary actions, and a filled accent button (`default`) for the main action in a group (for example "Copy selection")
  - bordered menus with shadcn's spacing and shadow
  - the shadcn Switch and Select in Settings
  - the shadcn Tooltip, dark with keycaps
  - the shadcn AlertDialog
  - shadcn's focus ring (`--ring` = accent)
- **Corner radius:** 8 px for buttons, menus, dialogs and tiles; 6 px for small items (menu rows, chips). This matches today's `--radius: 8px`.
- **Reference mockups:** `.superpowers/brainstorm/9771-1797315465/content/look.html` (A and C) and `viewer-text.html` (option A). These are local and git-ignored; their content is described here.

## 1. Setup

### Tailwind and shadcn
- Add `tailwindcss` v4 and `@tailwindcss/vite`. Its peer range is `vite ^5.2 || ^6 || ^7 || ^8`, checked 2026-12-15 against 4.3.5. Register the plugin in `vite.config.ts` for both pages (`index.html`, `grab.html`). The grab page imports no Tailwind CSS, so it is unaffected.
- Run `shadcn init`, or write `components.json` by hand: style new-york, `src/components/ui`, alias `@/` → `src/`. The `@/` alias goes in `tsconfig.json` `paths` and in `vite.config.ts` `resolve.alias`; the vitest config is in the same file.
- Add components with the shadcn CLI as needed: `button`, `tooltip`, `switch`, `select`, `input`, `alert-dialog`, `label`, `separator`, and `kbd` if available. Otherwise write a small local `Kbd` styled like today's footer keycaps.
- Add `src/lib/utils.ts` with `cn()`, using `clsx` and `tailwind-merge`.

### One stylesheet entry, no global reset
- New `src/styles/ui.css`, imported once in `src/main.tsx` after `tokens.css`. It contains:
  - `@import "tailwindcss/theme.css" layer(theme); @import "tailwindcss/utilities.css" layer(utilities);`. This leaves out the **preflight** reset, so existing elements (headings, lists, buttons) are not restyled.
  - a small scoped base: `[data-slot]` elements (every shadcn v4 component sets `data-slot`) get `box-sizing: border-box` and `border: 0 solid` so shadcn's border utilities work without preflight.
  - `@theme inline` mapping (below).
- The existing CSS files stay, imported as today, and shrink as hand-written controls are replaced.

### Token bridge (`@theme inline` in `ui.css`)
shadcn's variables point at Hikae's tokens, so theme, accent and backdrop changes reach shadcn parts with no extra code:

| shadcn variable | Hikae value |
|---|---|
| `--background` | `var(--bg)` |
| `--foreground` | `var(--fg)` |
| `--card`, `--popover` | `var(--bg-elevated)` |
| `--card-foreground`, `--popover-foreground` | `var(--fg)` |
| `--primary` | `var(--accent)` |
| `--primary-foreground` | `#fff` |
| `--secondary`, `--muted`, `--accent` (shadcn's hover surface) | `color-mix(in srgb, var(--fg) 6%, transparent)` |
| `--muted-foreground` | `var(--fg-muted)` |
| `--border`, `--input` | `var(--border)` |
| `--ring` | `var(--accent)` |
| `--destructive` | `#c42b1c` (Windows' error red) |
| `--accent-foreground` (text on the hover surface) | `var(--fg)` |
| `--destructive-foreground` | `#fff` |
| `--radius-md` (buttons, menus, inputs) | `var(--radius)` (8 px) |
| `--radius-sm` (menu rows, small items) | `6px` |
| `--radius-lg` (dialogs) | `10px` |
| `--font-sans` | `var(--font)` |

**These follow from the reviewer's check; they are my calls:**
- **Dark variant:** Tailwind's `dark:` must follow Hikae's theme setting, not only the OS. `ui.css` defines `@custom-variant dark` to match `:root[data-theme="dark"]`, or the OS dark mode while `data-theme` is not `light`. That is the same rule `tokens.css` uses.
- **Cascade order:** layers are declared as `@layer theme, legacy, utilities;`. Each existing app CSS file (`popup.css`, `viewer.css`, `preview.css`, `overlays.css`, `settings.css`, `highlight.css`) is wrapped in `@layer legacy { … }`. Utilities then win over legacy rules where both apply to a shadcn component, while legacy rules keep their current mutual order. `tokens.css` stays unlayered; it only defines variables and the body base.
- **No generated root variables:** `components.json` is written by hand, and `ui.css` is hand-written. If the shadcn CLI adds `:root` / `.dark` colour blocks to any CSS file, they are removed. Hikae's `--accent` is set inline by `applyUiInfo` from the Windows accent and must stay the only definition.

Name clash: shadcn's `--accent` means "hover surface", while Hikae's `--accent` is the blue. Tailwind's `@theme inline` exposes them as `--color-*`, so this is solved by mapping `--color-accent` to the hover surface and `--color-primary` to `var(--accent)`. Hikae's `:root --accent` is never redefined. Generated shadcn files that reference `bg-accent` keep working with the hover-surface meaning.

**Popover surfaces in acrylic/mica:** `--bg-elevated` is 55% opaque there. Menus and tooltips use it today too, so that stays unchanged. Tooltips use a fixed dark surface (`#1b1b1f`, as in the mockups) in every theme.

## 2. Viewer (built first)

### Text panel (option A, owner)
- **Width:**
  - Opens at 340 px. Never narrower than 260 px, and never wider than 50% of the viewer's width (the window is 80% of the monitor in viewer mode).
  - If the window is too narrow for both limits, 260 px wins and the image stage shrinks.
- **Root-cause fix:** the grid column gets the width directly. `.viewer-main { grid-template-columns: minmax(0, 1fr) var(--panel-w) }`, with `--panel-w` set inline from state, clamped as above. The panel itself has `width: 100%`. No percentage widths inside `auto` tracks anywhere in the viewer.
- **Resize:**
  - A 6 px grip on the panel's left edge (`role="separator"`, `aria-orientation="vertical"`, `aria-label="Resize text panel"`, `aria-valuenow/min/max` in px), with the `col-resize` cursor and a short visible handle line.
  - Dragging uses pointer capture and changes the width live, clamped. Double-click resets to 340.
  - The grip is mouse-only and has no tab stop; keyboard resize is a non-goal. It never takes focus, so the text list keeps its keyboard focus.
- **Remembered width:**
  - New setting `viewer_panel_width: Option<u32>` in `src-tauri/src/settings.rs`. The struct already has `#[serde(default)]`, so old files load as `None`, meaning 340.
  - Saved when a drag ends (on release only, not while dragging) through a new command, `set_viewer_panel_width(px: u32)`. It patches this one field under the settings lock and persists, so it never races with the Settings window's whole-struct `update_settings`.
  - `update_settings` keeps the stored `viewer_panel_width` and ignores the incoming value, the way it already treats `popup_pos`. That way an open Settings window can't overwrite a newer width.
  - Read with `get_settings` when the viewer opens.
  - The saved value is the width shown when the drag ends: already clamped to the current window and rounded to whole px (fractional DPI scaling gives fractional pointer coordinates). Clamping is also applied at render, so a smaller monitor never gets a panel wider than half the window.
- **Text:**
  - Lines are 13.5 px with a 1.5 line height (today 12 px / 1.45).
  - `overflow-wrap: break-word`, not `anywhere`: words wrap whole, and only a single token longer than the line (a long URL or hash) breaks.
- **Header:** "Text in image · N lines" (N = OCR line count; "1 line" when singular). A QR line, when present, stays above the list as today.
- **Footer of the panel:**
  - Always visible. It's pinned to the bottom of the panel, and only the line list scrolls.
  - "Copy selection · N" is a filled accent button. Disabled with no count when nothing is selected, and hidden when the image has no selectable text (as today's `canSelect`).
  - "Copy all" is an outline button.
  - The existing flash labels ("Copied", "Couldn't copy") keep working on both.
- **Rows:**
  - The hover tint shows the line's copy button: a 22 px outlined square with a lucide `Copy` icon, `aria-label="Copy line"`. On success it flashes a check for the existing flash duration.
  - The active line (keyboard) gets the 3 px blue pill, like popup rows. As today, it shows only while the line list has keyboard focus (`:focus-visible`).
  - The count on "Copy selection · N" is the number of lines the selection touches. A drag across part of a line counts as that line.
  - Selected lines get the accent tint, and search hits are highlighted as today.
- **Scrolling:** only the line list scrolls vertically, never horizontally.
- **Unchanged behaviour:**
  - The listbox role, `aria-activedescendant` and the keyboard handling in `OcrPanel` (↑/↓, Home/End, Enter/Space, Shift+click range, Ctrl+A/C).
  - Drag-select on the image, the floating Copy button, and copied text not becoming a history item.

### Toolbar (info line)
- "Text" (with a `T` keycap, `aria-pressed`), the QR chip, "Save" and close become shadcn `Button`s:
  - "Text" and "Save" are `outline`; "Text" gets an accent-tinted pressed state.
  - Close is `ghost`; the QR chip is `outline`.
- Their `title` hints become Tooltips: "Save to Downloads", and "QR code found: show its text".
- They keep `tabIndex` and `onMouseDown` focus-keeping as today.

### Footer and thumbnail strip
- **Footer hints never wrap.** Each hint is `white-space: nowrap`. When the footer is too narrow, hints are dropped from the end (lowest priority last in the list) instead of wrapping onto two lines, which is what happens in the owner's first screenshot.
  - The popup footer shares the `.footer` class and gets the same rule. It fits today, so nothing visible changes there.
- **Thumbnail strip:**
  - The horizontal scrollbar is hidden (`scrollbar-width: none`). Scrolling still works with the strip's ◀ ▶ arrows, the mouse wheel and ←/→ as today.
  - The thumbnail rings and current-item styling stay.

## 3. Popup
- **Tooltips:** the in-house `src/popup/Tooltip.tsx` is replaced by shadcn `Tooltip`.
  - One `TooltipProvider` at the popup root with `delayDuration={400}` (today's `TOOLTIP_DELAY_MS`).
  - Keycaps are rendered inside the content with `Kbd`. Tooltip content goes into a portal, as today.
  - Tooltips must not take focus. Radix Tooltip doesn't, and the trigger buttons keep `tabIndex={-1}` and `onMouseDown` preventDefault.
- **Every `title=` hint in the popup becomes a Tooltip:**
  - `ItemRow` "Copied N times" (on `×N`), and "Show only from <app>" (on the app name)
  - `FrequentShelf` chip full title; secrets keep showing their secret label, never the text
  - `Popup.tsx` "Move with ↑/↓, then press Space"
  - `Preview.tsx` "Show as a QR code" with `Ctrl` `Q` keycaps
  - `SelectionBar` "Paste all works with text only"
- **Row tooltips** must not slow scrolling. Use one shared Tooltip instance per kind if per-row instances cost frame time in the 1000-row list. The builder measures and decides.
- **Buttons:**
  - "Combine copies", the gear, the QR button, and the Selection, Queue and Collect banner buttons become shadcn `Button`: `outline` for actions and `ghost` for icon-only buttons (the gear).
  - Sizes stay compact: 24–28 px high, 12 px text.
- **Filter chips:** they keep today's segmented look (A), restyled only to use the bridged tokens. They are not shadcn ToggleGroup, which would bring its own arrow-key handling.
- **Context menu and submenu:**
  - They stay our components in `ContextMenu.tsx`, driven by `useKeyboard.ts` (`active` index in the store).
  - Their markup gets shadcn's DropdownMenu classes: a bordered menu, 6 px rows, separators, and right-aligned shortcut text in muted colour.
  - Roles and `aria-*` stay as today.
- **Board picker** (`BoardPicker.tsx`): it stays our component and keyboard, restyled like a shadcn Command dialog: a bordered surface, an input row with a bottom border, and an option list with an accent-tinted active row. Roles stay `dialog` / `listbox` / `option`.
- **Unchanged:**
  - list rows, cards, the preview pane layout, the strips, the seal and the search input (A)
  - all of `useKeyboard.ts` behaviour, Esc order and Tab zones

## 4. Settings and Welcome
- **Checkboxes → shadcn `Switch`** (`role="switch"`): every on/off setting in General, Privacy, About ("Install updates automatically"), and the Welcome choices. Labels stay clickable, and each switch keeps its accessible name.
- **Native `<select>` → shadcn `Select`:** General (popup placement, theme, quick-paste board and keys, and any other selects) and Privacy (delete after, max items, max age). Options and values are unchanged.
- **Text inputs → shadcn `Input`:** ignore-apps entry and the shortcut fields' display.
  - The hotkey recorder keeps its own key capture logic; only the look changes.
- **Buttons → shadcn `Button`:**
  - `settings-button` becomes `outline`, `primary` becomes `default` (accent), `danger` becomes `destructive`.
  - `settings-link` becomes `link`.
- **`ConfirmDialog` → shadcn `AlertDialog`:**
  - Cancel keeps initial focus, Escape cancels, and the confirm button is `destructive`.
  - The `title=` props on the Boards and Privacy dialogs are their headings, not hints, so they stay.
- **Layout** of Settings sections (`settings.css`) stays; only the controls change.

## 5. Cleanup and docs
- Delete `src/popup/Tooltip.tsx` and `Tooltip.test.tsx`; replace them with tests on the shadcn-based usage.
- Remove CSS rules for replaced controls: `.gear`, `.collect-btn`, `.viewer-button`, `.settings-button`, `.settings-dialog`, `.tooltip` and similar. Grep that no class is left unused.
- `docs/FUTURE-FEATURES.md`: move U1 to done (version set at release), and fix the stale "Already on branch `feat/combine-copies` (not merged)" line, since those commits are on `main`.
- `docs/QA.md`: new "shadcn batch owner checks" section (below).
- `THIRD_PARTY_NOTICES.md`: add the new packages.
- `README.md`: no change unless a screenshot shows a changed control.

## Tests
- **The current suite must pass.** 81 class-based queries in 10 test files (`querySelector`, `toHaveClass`, `container.`) must be updated where a class changes. Prefer switching them to role/name queries.
- **Radix in jsdom:** Select and Tooltip need `hasPointerCapture`, `releasePointerCapture`, `scrollIntoView` and `ResizeObserver` stubs in `vitest.setup.ts`. Settings tests that call `userEvent.selectOptions` or use `getByRole('checkbox')` change to opening the Select and picking the option, and to `getByRole('switch')`.
- **New tests:**
  - Panel width:
    - the clamp at 260 and at 50%
    - double-click reset to 340
    - the width saved once on release, not on every move
    - `None` → 340
    - a stored width wider than half the window is clamped at render
  - The panel's `grid-template-columns` uses px, not a percentage (a regression guard for the collapse).
  - Header line count, and singular "1 line".
  - Copy selection disabled with nothing selected and showing its count with a selection.
  - The footer never wraps (`white-space: nowrap`) and drops hints when narrow.
  - Each former `title=` hint shows as a tooltip on hover after the delay; tooltips never move focus out of the search box (`document.activeElement` stays the search input).
  - Popup keyboard regression: the existing `keyboard.test.tsx`, `ContextMenu.test.tsx` and `multiselect.test.tsx` pass unchanged in behaviour.
  - Esc with a tooltip open: the tooltip closes, and the popup's Esc action for that state (close menu, leave viewer, clear search, hide) still happens exactly once. Radix Tooltip's own Escape handling must not stop the event before `useKeyboard`.
  - Esc in the Settings AlertDialog cancels only the dialog and doesn't close Settings.
- **Rust:** `viewer_panel_width` round-trips; old settings files without it load as `None`.

## Performance budgets (my calls)
- **Popup JS bundle:** gzip grows by at most 60 KB. Report the before/after `vite build` sizes.
  - The popup, Settings and Welcome share one bundle (`index.html`; `App.tsx` picks by window label). Settings and Welcome are loaded with `React.lazy` so Settings-only parts (Select, AlertDialog, Switch) stay out of the popup's start-up JS.
- **Popup show time** (hotkey to first paint, as measured in QA today): no regression beyond measurement noise. Report before/after.
- **List scrolling** with 1000 rows stays smooth with row tooltips (no long frames in a DevTools trace while scrolling).

## Order of work
1. Setup: Tailwind, shadcn init, alias, `ui.css`, token bridge, test stubs. Nothing visible changes yet; the full suite still passes.
2. Viewer: text panel (width fix, resize, remembered width, text, header, footer buttons, rows), toolbar buttons and tooltips, footer no-wrap, strip scrollbar.
3. Popup: Tooltip swap and `title=` hints, buttons, context menu and board picker restyle, banners.
4. Settings and Welcome: Switch, Select, Input, Button, AlertDialog.
5. Cleanup, docs, QA section, notices, budgets measured.

## Owner checks (to add to docs/QA.md)
1. **Wide strip:** open a wide, short screenshot (like 1755 × 145) in the viewer and press T. The text panel is about 340 px wide, the lines read as whole words, and Copy all copies everything.
2. **Small window:** same with a normal screenshot in a small window. The panel never goes under 260 px and the words don't break.
3. **Resize:** drag the panel edge wider, close Hikae, and reopen the viewer. The width is kept. Double-click the edge: it goes back to 340.
4. **Copying lines:** hover a line and click its copy button; select two lines and use "Copy selection · 2". Both paste correctly.
5. **Viewer footer:** at the smallest viewer size the footer hints stay on one line, and the thumbnail strip shows no scrollbar.
6. **Popup tooltips:** hover the gear, Combine copies, a row's ×N, a row's app name, and the QR button. Each shows a dark tooltip after a short delay, and typing still goes into search.
7. **Popup keyboard:** right-click menu, submenu, Ctrl+B board picker and Esc order all work exactly as before, and focus stays in search.
8. **Settings:** every on/off is a switch and every dropdown is the new select. Changing each still saves (reopen Settings to check).
9. **Clear history:** the dialog has Cancel focused, and Esc cancels.
10. **Themes:** light, dark, mica and acrylic in Settings › General; the popup, viewer and Settings all follow.
11. **Look:** the popup still looks like Hikae (Segoe UI, blue accent, seal, pill on the selected row), not like a generic web app.

## Left to the builder
- Exact Tailwind class strings, and which shadcn variants map to which existing buttons beyond the rules above.
- Whether row tooltips use per-row Radix instances or one shared instance (decided by measurement).
- The footer hint priority order for dropping.
- File layout inside `src/components/ui/`.
