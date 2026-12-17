# U2 — First-run tour: design

Status: draft for owner approval (2026-12-17). Roadmap item U2 in `docs/FUTURE-FEATURES.md`.

## Intent

Hikae has grown features that people do not find on their own: Combine copies, Snippets, QR, Paste as, the paste queue, boards, the viewer's text panel. The owner did not recognise Combine copies while testing. The tour points at the real controls inside the popup, once, so every user knows they exist.

Success: a user who finishes or skims the tour can name what Space, Shift+Enter, Ctrl+B, Ctrl+Q, Snippets and Combine copies do, without opening Settings or the README.

## Goals

- A short, skippable, 8-step tour inside the popup that outlines one real control per step and explains it in a small card.
- Everyone sees it once: new installs, and existing installs the first time the popup opens after the update that ships it (the owner included).
- Works fully by keyboard.
- Settings can bring it back.

## Non-goals

- No "What's new" tour per release (possible later roadmap item, see the end).
- No interactive steps: the tour never waits for the user to press Space, Enter and so on. It only points.
- No tour in the Settings, Welcome or viewer windows.
- No change to the Welcome window.

## Anti-goals (failure even if it "works")

- The tour costs popup open speed or main-bundle size for people who have already seen it.
- The tour pastes, copies, deletes or stores anything, or a key pressed during the tour does something in the popup behind it.
- The tour shows on an empty popup, pointing at rows that do not exist.
- The tour shows again and again (for example because saving "seen" failed and nothing remembered it).
- Esc during the tour hides the popup instead of ending the tour.

## Decisions made with the owner

| Topic | Decision |
|---|---|
| Who sees it | Everyone once: new installs and existing installs after the update. |
| Empty history | Wait: the tour starts the first time the popup opens with at least one item in the list. An empty popup shows the normal empty list. |
| Steps | The 8 steps below, as approved. |
| Look | A. Spotlight: the popup dims, the current control stays bright with a blue (`--accent`) ring, a card sits next to it. (Mockup: `.superpowers/brainstorm/7281-1797487349/content/tour-look-v2.html`.) |
| How it is built | Our own overlay component, lazy-loaded; no tour library. |
| Behaviour | Points only. Next/Back buttons; → or Enter = next, ← = back, Esc = end. Finish or Skip (or Esc) marks it seen. If the popup hides mid-tour, the tour resumes at that step next time. Steps whose control is missing are skipped; the tour clears the search first. |
| "Seen" storage and reset | A `tourSeen` setting, written only by its own command. Settings › General › "Show the tour again". Resume position is kept in memory only; after a restart the tour starts at step 1. |

## Approaches considered

1. **Own overlay, lazy-loaded (chosen).** A React component draws the dim layer with a cut-out around the target and the card next to it. Targets are found by `data-tour="…"` attributes. The card uses the shadcn `Button` and `Kbd`. Keys go through the popup's own `useKeyboard`. The component sits in its own chunk, loaded only when the tour is due, so normal opens cost 0 KB. Most code, full control; the popup's keyboard map is the reason this wins.
2. **driver.js** (≈5 KB gz, MIT). Spotlight and card included, but it binds its own arrow/Esc keys, which clash with `useKeyboard`, and its card needs restyling to Hikae. Less code, more fighting.
3. **react-joyride** (≈30 KB+ gz). Built for websites; uses most of the remaining popup size budget (U1 used 28.08 KB of 60 KB). Ruled out.

## The steps

Hotkeys shown in the card are the user's real ones, not the defaults: the popup hotkey from `uiInfo().hotkey`, the grab hotkey from `settings.grabHotkey`, the quick-paste modifiers from `settings.quickPasteKeys`. A sentence about a hotkey that is off or unregistered is left out.

| # | Target (`data-tour`) | Title | Card text |
|---|---|---|---|
| 1 | `search` (search input) | Search everything you copied | Type to find anything. `app:chrome` shows only items from one app. `<hotkey>` opens Hikae anywhere. |
| 2 | `chips` (filter chips) | Filters | Show only text, links, images or files. |
| 3 | `row` (the first list row) | Paste | `Enter` pastes. `Shift+Enter` pastes plain. Right-click › Paste as for more. `Ctrl`+click several rows to paste them together or one by one. |
| 4 | `row` (same row) | Preview | `Space` previews it. Images open the viewer; `T` there shows their text. `Ctrl+Q` shows a QR code for your phone. |
| 5 | `boards` (boards row) | Boards | `Ctrl+B` saves an item to a board. Quick paste (`<mods>+1–9`) uses Pinned. |
| 6 | `snippets` (the Snippets board chip) | Snippets | Saved text where `{date}`, `{clipboard}` and `{cursor}` fill in when you paste. |
| 7 | `combine` (Combine copies button) | Combine copies | Turn it on and every copy is added to one item, so you paste once. |
| 8 | `gear` (Settings button) | Settings | `Ctrl+,` opens Settings; "Show the tour again" lives there. `<grab hotkey>` grabs text from anywhere on screen. |

The last step's primary button says "Done"; the others say "Next". Back is hidden on step 1. The card shows "N / M", where M counts only the steps that will be shown.

## Behaviour

### When the tour starts

All of these must hold:

- `tourSeen` is false (from settings, kept current by `settings-changed`), and the in-memory "seen this run" flag is not set.
- `welcomeDone` is true. On a new install the hotkey works before Welcome's "Got it", so this keeps the tour from running while the Welcome window is still up. Existing installs already have it. (Our call.)
- The popup is visible (it has just been shown, or items or settings arrived while it is visible).
- The list has at least one item.
- Nothing else is open: no viewer, preview, context menu, board picker, paste-queue selection.

Where the settings come from: the popup's `App.tsx` already calls `getSettings` and `onSettingsChanged` once at startup (for the theme); the popup webview is created hidden at startup, so the settings are normally loaded long before the first show. The same calls fill the store's `tourSeen` and `welcomeDone`; no fetch is added to the open path. If the settings have not arrived yet when the popup is shown, the start check simply runs again when they arrive. (Our call.)

On start, the tour clears the search query (so the shelf and boards row render), moves the selection to the first row and scrolls the list to the top. The first step's card takes focus.

### While it runs

- **Keys:** `useKeyboard` gives the tour every key first. → and Enter go to the next step (Enter on the focused Back or Skip button activates that button instead). ← goes back. Esc ends the tour and marks it seen. Tab and Shift+Tab move between the card's buttons only. Every other key is swallowed: nothing types into the search box, and nothing pastes, deletes, pins or opens. This includes Ctrl+, even though step 8 names it: the card describes the key for later use, and the tour stays a tour. The hook is the first check in `handleKeyDown`, before its Ctrl+, branch. (Our call.)
- **Mouse:** the dim layer and the cut-out take clicks and do nothing; only the card's buttons work. Dragging the window by its top bar still works (keep the existing drag region usable, or accept that the tour blocks dragging; builder's call, see below).
- **Missing targets:** before showing a step, the tour looks up its `data-tour` element. If it is missing or has no size, the step is skipped (in both directions). If every remaining step is missing, the tour ends without marking seen.
- **Layout changes:** the cut-out and card follow their target when the popup resizes or the list re-renders (for example a new copy arrives at the top). A `ResizeObserver` on the popup plus a re-measure on each step change is enough; the popup window itself does not resize.
- **Card placement:** below the target when it fits inside the popup, otherwise above, clamped to the popup's edges with a 6 px margin. The card never covers its own target.

### When it ends

- **Done, Skip or Esc:** the overlay closes, the popup is back in its normal state (search focused, the first row selected), and `set_tour_seen(true)` is called. If that call fails, the popup keeps an in-memory "seen" so the tour does not come back during this run of Hikae, and logs a warning (no clipboard content in the log).
- **Popup hides mid-tour** (blur, hotkey, paste from elsewhere): the step index stays in the popup's memory. The next time the popup is shown and the start conditions hold, the tour resumes at that step. Nothing is saved.
- **Hikae restarts mid-tour:** `tourSeen` is still false, so the tour starts again at step 1.

### Show the tour again

Settings › General gets a row "Tour of Hikae" with a button "Show the tour again". It calls `set_tour_seen(false)` and then shows "The tour starts the next time you open Hikae." The popup learns of the change through `settings-changed`. A `settings-changed` with `tourSeen` false clears the in-memory "seen this run" flag and any stored resume step, so the tour starts at step 1 on the next open even though Hikae has not restarted. (Our call.)

## Look

- **Dim layer:** a full-popup layer with a cut-out around the target. Built as one positioned element over the target, with `box-shadow: 0 0 0 2px var(--accent), 0 0 0 9999px <dim>`, rounded 8 px, 3 px padding around the target. `<dim>` is `rgb(0 0 0 / .42)` in light themes and stronger in dark and acrylic so the contrast stays visible (builder picks the value; it must look clearly dimmed in all four themes).
- **Card:** 250 px wide, the popover surface of the shadcn layer (`bg-popover`, border, the same shadow as the context menu), 12.5 px text, a bold 13 px title, keys shown with the shadcn `Kbd`. Footer row: "N / M" on the left, then Skip (ghost), Back (outline), Next/Done (default, `primary`).
- **Motion:** the cut-out and card glide between steps (≈200 ms). With `prefers-reduced-motion: reduce` they jump.
- **Accessibility:** the card is `role="dialog"`, `aria-modal="true"`, labelled by its title and described by its text. Focus starts on Next and stays in the card. The popup content behind is `inert` while the tour runs, so the overlay mounts outside that content (a sibling inside the `.popup` root). The `onPopupShown` handler focuses the card instead of the search box while the tour runs or resumes. `PopupNote` toasts may still appear over the tour; they are brief and harmless. (Our call.)
- **`row` target:** only `ItemList` rows carry `data-tour="row"`, and only the first rendered row gets it, never a Frequent shelf chip. (Our call.)

## Data and commands

- **Rust `Settings`:** new field `tour_seen: bool`, `#[serde]` default `false`. Missing in older files, so existing installs read `false` and see the tour once after the update.
- **New command `set_tour_seen(seen: bool)`:** writes only that field and emits `settings-changed`, following `set_viewer_panel_width`.
- **`update_settings` keeps the stored `tour_seen`**, as it keeps `viewer_panel_width`, so the Settings and Welcome windows can never reset it by saving other settings.
- **Frontend:** `api.ts` gets `setTourSeen(seen)`. `types.ts` `Settings` gets `tourSeen: boolean`. The popup store gets the tour state: `tourSeen` (mirrored from settings), `tourStep: number | null` (null = not running) and the in-memory "seen this run" flag.

## Size and loading

- The overlay and step text live in their own lazy chunk (`React.lazy`). The main popup chunk only gains the start check, the store fields and the `data-tour` attributes.
- Budget: the main popup chunk grows by under 1 KB gzip. The tour chunk has no size limit beyond reason (expected a few KB).

## Testing

- Rust: `tour_seen` defaults to false and loads as false from an old settings file; `set_tour_seen` writes it; `update_settings` keeps the stored value.
- Vitest (jsdom has no layout, so tests stub element sizes): the start conditions (not with zero items, not while the viewer or a menu is open, not when seen); step order and skipping of a missing target; →, Enter, ←, Esc and Tab behaviour; other keys swallowed (no paste, no typing into the search); Done/Skip/Esc call `set_tour_seen(true)`; a failed save does not restart the tour; a hide mid-tour resumes at the same step; "Show the tour again" calls `set_tour_seen(false)` and shows its note; the hotkey text follows the user's real hotkeys and drops a sentence for one that is off.
- Owner checks in `docs/QA.md`, new "Tour batch owner checks": first run with an empty history, then after one copy; existing install after the update; all four themes; 125% and 150% scaling; keyboard only; hide mid-tour and resume; Show the tour again; popup open speed unchanged.

## Left to the builder

- The exact dim value for dark and acrylic.
- Whether the top bar stays draggable during the tour.
- The file layout of the tour component and its tests.
- The exact wording of the Settings row's hint, within the copy above.

## Later (not in this item)

- A per-release "What's new" tour that shows only steps for features added since the last version the user saw. Add to the roadmap's ideas list.
