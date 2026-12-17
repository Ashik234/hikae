# First-run tour (U2) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** An 8-step spotlight tour inside the popup that everyone sees once (new installs after the first item, existing installs after the update), fully keyboard-driven, re-runnable from Settings.

**Architecture:** A `tour_seen` setting with its own command (the `viewer_panel_width` pattern). A small tour store and start/key logic in the main popup chunk (`src/popup/tour/tourState.ts`); the overlay, card, step copy and CSS in a lazy chunk (`TourOverlay.tsx`) loaded only while a tour runs. Controls are found by `data-tour` attributes.

**Tech Stack:** Tauri 2 (Rust), React 19, TypeScript, zustand, shadcn/ui (Button, Kbd), Tailwind v4 (no preflight), Vitest + jsdom + `@tauri-apps/api/mocks`.

**Spec:** `docs/superpowers/specs/2026-12-17-first-run-tour-design.md`

## Global Constraints

- Build and test from PowerShell. Never run `#[ignore]` tests. Never launch the app. Never touch `%APPDATA%\Hikae`, `%LOCALAPPDATA%\Hikae` or HKCU Run.
- Never write source files with PowerShell `Set-Content`/`Out-File`. Never log clipboard content or OCR text.
- Do not bump the version anywhere.
- Main popup chunk grows by **under 1 KB gzip** in total (measure in Task 2 and Task 3 against the size recorded before Task 2). No new npm dependency.
- The tour never pastes, copies, deletes, stores, opens Settings or types into the search box. Every key except its own is swallowed while it runs.
- Card copy is exactly the spec's step table; hotkeys shown are the user's real ones; a sentence about a hotkey that is off or unregistered is left out.
- Look: spotlight. Cut-out ring `0 0 0 2px var(--accent)`, dim `rgb(0 0 0 / .42)` in light themes (stronger in dark and acrylic), 8 px radius, 3 px padding; card 250 px wide; 6 px edge margin; glide ≈200 ms, none under `prefers-reduced-motion: reduce`.
- Commit messages end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

## Review Focus

1. A new copy lands at the top of the list while the tour shows a row step: the cut-out and card must follow the row, not stay on stale coordinates. (Task 3 test `follows its target when the list changes`.)
2. The popup hides mid-tour and comes back with an empty list (history cleared meanwhile): no tour on that show, and it resumes at the same step once an item exists. (Task 2 test `resume waits for an item`.)
3. Keys pressed during the tour (Delete, Ctrl+B, Ctrl+,, letters, Space) must do nothing in the popup behind. (Task 2 test `swallows every other key`.)
4. `set_tour_seen` fails: the tour must not come back on the next show in the same run. (Task 2 test `a failed save does not restart the tour`.)
5. Settings arrive after the popup is first shown: the tour starts when they arrive, and never starts when they say seen. (Task 2 test `starts when settings arrive late`.)

---

### Task 1: `tour_seen` setting and `set_tour_seen` command

**Files:**
- Modify: `src-tauri/src/settings.rs` (struct field, `Default`, tests)
- Modify: `src-tauri/src/commands.rs` (`adopt_backend_fields`, new command, tests)
- Modify: `src-tauri/src/lib.rs` (register command next to `commands::set_viewer_panel_width`)
- Modify: `src/types.ts` (`Settings.tourSeen`), `src/api.ts` (`setTourSeen`)
- Modify: every TS `Settings` fixture `tsc` flags (e.g. `src/settings/Settings.test.tsx`, `src/welcome/Welcome.test.tsx`): add `tourSeen: false`

**Interfaces:**
- Produces: Rust `Settings.tour_seen: bool` (serde `tourSeen`, default `false`); command `set_tour_seen(seen: bool) -> Result<(), String>` that writes only that field, persists (warn on failure, like the panel width) and emits `settings-changed`; TS `Settings.tourSeen: boolean`; `api.setTourSeen(seen: boolean): Promise<void>` invoking `'set_tour_seen'` with `{ seen }`.

- [ ] **Step 1: Write the failing Rust tests**

In `settings.rs` tests: extend `defaults_match_spec` with `assert!(!s.tour_seen);` and add

```rust
#[test]
fn settings_without_tour_seen_load_as_not_seen() {
    let s: Settings = serde_json::from_str(r#"{"hotkey":"Alt+V","welcomeDone":true}"#).unwrap();
    assert!(!s.tour_seen);
}
```

In `commands.rs` tests, next to `update_settings_keeps_stored_panel_width`:

```rust
#[test]
fn update_settings_keeps_stored_tour_seen() {
    let old = Settings { tour_seen: true, ..Settings::default() };
    let mut new = Settings { tour_seen: false, ..Settings::default() };
    adopt_backend_fields(&old, &mut new);
    assert!(new.tour_seen);
}
```

- [ ] **Step 2: Run them to verify they fail**

Run (PowerShell, in `src-tauri`): `cargo test --lib tour_seen`
Expected: compile error, no field `tour_seen`.

- [ ] **Step 3: Implement**

Add the field (doc comment: "The first-run tour was finished or skipped. Backend-owned: only `set_tour_seen` changes it."), `tour_seen: false` in `Default`, `new.tour_seen = current.tour_seen;` in `adopt_backend_fields` (update its doc comment's field list), and `set_tour_seen_blocking` + `#[tauri::command] pub async fn set_tour_seen(app: AppHandle, seen: bool)` mirroring `set_viewer_panel_width` (log text "saving the tour state failed"). Register it in `lib.rs`. Add the TS field and `setTourSeen`; fix fixtures until `npx tsc --noEmit` passes.

- [ ] **Step 4: Verify**

Run: `cargo test --lib` (in `src-tauri`), `cargo clippy --all-targets -- -D warnings`, then `npx tsc --noEmit` and `npm test` (repo root).
Expected: all pass, clippy clean.

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/settings.rs src-tauri/src/commands.rs src-tauri/src/lib.rs src/types.ts src/api.ts
git add <every fixture file tsc flagged>
git commit -m "feat(settings): tour_seen setting and set_tour_seen command"
```

---

### Task 2: Tour state, start rules, keys and `data-tour` targets (main chunk)

**Files:**
- Create: `src/popup/tour/tourState.ts`
- Create: `src/popup/tour/tourState.test.tsx`
- Modify: `src/popup/useKeyboard.ts` (first check in `handleKeyDown`)
- Modify: `src/popup/Popup.tsx` (call `useTour()`; `onPopupShown` focuses the search only when no tour runs)
- Modify (attributes only): `src/popup/SearchBar.tsx` (`data-tour="search"` on the input, `"combine"` on the Combine copies button, `"gear"` on the Settings button), `src/popup/FilterChips.tsx` (`"chips"` on the group), `src/popup/BoardsRow.tsx` (`"boards"` on the section, `"snippets"` on the chip whose board `isSnippets`), `src/popup/ItemRow.tsx` (`"row"` when `index === 0`, list rows only)

**Interfaces:**
- Consumes: `setTourSeen`, `getSettings`, `onSettingsChanged`, `onPopupShown`, `onPopupHidden` from `src/api.ts`; `usePopupStore` (`items`, `viewerOpen`, `previewOpen`, `menu`, `pickerOpen`, `multi`, `setQuery`, `selected`).
- Produces (all exported from `src/popup/tour/tourState.ts`):

```ts
export type TourTarget = 'search' | 'chips' | 'row' | 'boards' | 'snippets' | 'combine' | 'gear';
/** Step i points at TOUR_TARGETS[i]; steps 3 and 4 share the first row. */
export const TOUR_TARGETS: readonly TourTarget[] =
  ['search', 'chips', 'row', 'row', 'boards', 'snippets', 'combine', 'gear'];

export interface TourState {
  settingsLoaded: boolean;
  tourSeen: boolean;
  welcomeDone: boolean;
  /** Set when the tour ended this run, so a failed save never brings it back. */
  seenThisRun: boolean;
  visible: boolean;
  /** Running step index into TOUR_TARGETS; null = not running. */
  step: number | null;
  /** Where the next start begins (kept when the popup hides mid-tour). */
  resumeStep: number;
  syncSettings(s: Pick<Settings, 'tourSeen' | 'welcomeDone'> | null | undefined): void;
  setVisible(visible: boolean): void;
  maybeStart(): void;
  next(): void;
  back(): void;
  finish(): void;
}
export const useTourStore: UseBoundStore<StoreApi<TourState>>;
/** The element for a target, or null when missing or zero-sized. */
export function tourTarget(t: TourTarget): HTMLElement | null;
/** Indices of TOUR_TARGETS whose target is present now. */
export function presentSteps(): number[];
/** Handles a keydown while a tour runs. */
export function handleTourKey(e: KeyboardEvent): void;
/** Popup hook: settings sync, shown/hidden listeners, start checks. */
export function useTour(): void;
```

Rules the implementation must follow (from the spec):
- `maybeStart` starts only when `settingsLoaded && !tourSeen && !seenThisRun && welcomeDone && visible && step === null`, the popup store has `items.length > 0`, and `!viewerOpen && !previewOpen && !menu && !pickerOpen && multi.length === 0`. On start: `setQuery('')`, selection to row 0, then `step` = first present index ≥ `resumeStep` (or the first present index at all). If nothing is present, stay stopped and do not mark seen.
- `next`/`back` move to the next/previous present index; `next` past the last present step calls `finish`; `back` on the first present step does nothing.
- `finish`: `step = null`, `resumeStep = 0`, `seenThisRun = true`, then `setTourSeen(true)`; a rejection is caught and logged with `console.warn('saving the tour state failed', err)` (no other data).
- `setVisible(false)` while running: `resumeStep = step`, `step = null`. `setVisible(true)` then `maybeStart()`.
- `syncSettings` ignores a null/undefined payload; when the new `tourSeen` is false it also clears `seenThisRun` and sets `resumeStep = 0`.
- `useTour` calls `getSettings().then(syncSettings)` once, subscribes to `settings-changed`, `popup-shown` (`setVisible(true)`), `popup-hidden` (`setVisible(false)`), and calls `maybeStart()` whenever the popup store or tour store changes.
- `handleTourKey`: `ArrowRight` → `next`; `Enter` → `next` unless the focused element is a `[data-tour-action]` button (then do nothing, not even `preventDefault`, and let the button's own click run, so Enter on a focused Next moves exactly one step); `ArrowLeft` → `back`; `Escape` → `finish`; `Tab` → not handled here (the overlay traps it in Task 3); every other key → `preventDefault()` and nothing else. `handleKeyDown` in `useKeyboard.ts` calls it and returns as its very first check when `useTourStore.getState().step !== null`.

- [ ] **Step 0: Record the size baseline**

Run: `npm run build` and note the gzip size vite prints for the main popup chunk (`dist/assets/index-*.js`). Write it in the task report.

- [ ] **Step 1: Write the failing tests** in `src/popup/tour/tourState.test.tsx`

Harness: as `src/popup/Popup.test.tsx` (`mockIPC` with `shouldMockEvents`, `fakeLayout`, `makeItem`, render `<Popup />` in `TooltipProvider`), answering `get_settings` with `{ tourSeen: false, welcomeDone: true, ... }`, recording every invoked command, and stubbing `HTMLElement.prototype.getBoundingClientRect` to a 100×20 rect so targets count as present. Reset `useTourStore` to its initial state in `beforeEach`. Drive visibility with `useTourStore.getState().setVisible(true/false)`.

Tests (names and assertions):
- `starts on the first show with an item`: items `[makeItem(1)]`, query `'abc'` → after `setVisible(true)` and refresh: `step === 0`, popup `query === ''`, `selected === 0`.
- `does not start with an empty list`, `does not start when seen`, `does not start before Welcome is done` (`welcomeDone: false`), `does not start while the viewer, preview, menu, picker or a multi-selection is open` (one `it.each` row per condition) → `step === null`.
- `starts when settings arrive late`: `get_settings` resolves only after `setVisible(true)` and items exist → then `step === 0`; with `tourSeen: true` → stays `null`.
- `arrows and Enter move, Escape ends and saves`: `{ArrowRight}` → 1, `{Enter}` → 2, `{ArrowLeft}` → 1, `{Escape}` → `step === null`, `seenThisRun === true`, and `set_tour_seen` was invoked with `{ seen: true }` exactly once.
- `swallows every other key`: during the tour press `{Delete}`, `x`, ` ` (Space), `{Control>}b{/Control}`, `{Control>},{/Control}` → no `delete_item`, `add_to_board`, `open_settings` or paste command invoked; popup `query === ''`; `previewOpen === false`; `step` unchanged.
- `skips a step whose target is missing`: boards without an `isSnippets` board → from step 4 (`boards`) `next` goes to 6 (`combine`); `presentSteps()` has length 7.
- `next past the last step finishes`: from step 7, `next` → `step === null`, `set_tour_seen` `{ seen: true }`.
- `hiding mid-tour resumes at the same step`: at step 4, `setVisible(false)` → `step === null`, `resumeStep === 4`; `setVisible(true)` → `step === 4`.
- `resume waits for an item`: at step 4 hide, set items `[]`, show → `step === null`; set items `[makeItem(2)]` → `step === 4`.
- `a failed save does not restart the tour`: `set_tour_seen` throws → after `{Escape}`, hide, show → `step === null`.
- `Show the tour again resets seen and the resume step`: after finishing, emit `settings-changed` with `tourSeen: false` → `seenThisRun === false`, `resumeStep === 0`; hide and show → `step === 0`.

- [ ] **Step 2: Run them to verify they fail**

Run: `npx vitest run src/popup/tour/tourState.test.tsx`
Expected: FAIL, cannot resolve `./tourState`.

- [ ] **Step 3: Implement `tourState.ts`, the `handleKeyDown` hook, `useTour()` in `Popup.tsx` and the `data-tour` attributes**

Keep `tourState.ts` free of step copy, CSS and React components: it ships in the main chunk.

- [ ] **Step 4: Verify**

Run: `npx vitest run src/popup` then `npm test`, `npx tsc --noEmit`, `npm run build`.
Expected: all pass; main popup chunk gzip grew by under 0.6 KB vs Step 0 (leave room for Task 3).

- [ ] **Step 5: Commit**

```bash
git add src/popup/tour src/popup/useKeyboard.ts src/popup/Popup.tsx src/popup/SearchBar.tsx src/popup/FilterChips.tsx src/popup/BoardsRow.tsx src/popup/ItemRow.tsx
git commit -m "feat(tour): tour state, start rules, keys and targets"
```

---

### Task 3: Spotlight overlay and card (lazy chunk)

**Files:**
- Create: `src/popup/tour/steps.ts`, `src/popup/tour/placement.ts`, `src/popup/tour/TourOverlay.tsx`, `src/popup/tour/tour.css`
- Create: `src/popup/tour/steps.test.ts`, `src/popup/tour/placement.test.ts`, `src/popup/tour/TourOverlay.test.tsx`
- Modify: `src/popup/Popup.tsx` (lazy mount; focus the search when the tour ends)

**Interfaces:**
- Consumes: everything Task 2 exports; `uiInfo()` and `getSettings()` from `src/api.ts` (called when the overlay mounts, never on a normal open); `formatHotkey` from `src/settings/hotkey.ts`; `Button` and `Kbd` from `@/components/ui`.
- Produces:

```ts
// steps.ts
export type StepPart = string | { key: string };
export interface TourStep { title: string; body: StepPart[] }
export interface StepKeys {
  hotkey: string | null;      // uiInfo().hotkey (null = none registered)
  grabHotkey: string | null;  // uiInfo().grabHotkey (null = off or unregistered)
  quickPaste: Settings['quickPasteKeys'] | null; // null when settings.quickPaste is false
}
/** The 8 steps, same order as TOUR_TARGETS. */
export function buildSteps(keys: StepKeys): TourStep[];

// placement.ts
export interface Box { left: number; top: number; width: number; height: number }
/** Below the target when it fits, else above; clamped to the bounds with `margin`. */
export function placeCard(target: Box, card: { width: number; height: number },
  bounds: { width: number; height: number }, margin = 6, gap = 8): { left: number; top: number };

// TourOverlay.tsx
export default function TourOverlay(): JSX.Element;
```

Copy for `buildSteps` (exact; `{key}` parts render as `Kbd`; hotkeys pass through `formatHotkey`; quick-paste mods: `ctrlAlt` → `Ctrl+Alt`, `ctrlShift` → `Ctrl+Shift`, `altShift` → `Alt+Shift`, shown as `<mods>+1–9`):

| # | Title | Body |
|---|---|---|
| 1 | Search everything you copied | Type to find anything. `app:chrome` shows only items from one app. `<hotkey>` opens Hikae anywhere. *(last sentence only with a hotkey)* |
| 2 | Filters | Show only text, links, images or files. |
| 3 | Paste | `Enter` pastes. `Shift+Enter` pastes plain. Right-click › Paste as for more. `Ctrl`+click several rows to paste them together or one by one. |
| 4 | Preview | `Space` previews it. Images open the viewer; `T` there shows their text. `Ctrl+Q` shows a QR code for your phone. |
| 5 | Boards | `Ctrl+B` saves an item to a board. Quick paste (`<mods>+1–9`) uses Pinned. *(last sentence only when quick paste is on)* |
| 6 | Snippets | Saved text where `{date}`, `{clipboard}` and `{cursor}` fill in when you paste. |
| 7 | Combine copies | Turn it on and every copy is added to one item, so you paste once. |
| 8 | Settings | `Ctrl+,` opens Settings; "Show the tour again" lives there. `<grab>` grabs text from anywhere on screen. *(last sentence only with a grab hotkey)* |

Overlay behaviour (from the spec):
- Renders inside the `.popup` root as its last child (class `tour-layer`); while mounted, every other child of `.popup` gets `inert`, removed on unmount.
- Cut-out: one absolutely positioned element at the target's rect relative to the `.popup` root, padded 3 px, `box-shadow: 0 0 0 2px var(--accent), 0 0 0 9999px <dim>`, radius 8 px. Dim per Global Constraints; pick the dark/acrylic value so it reads as clearly dimmed (Tailwind `dark:` variant and `[data-backdrop]`). The layer swallows pointer events except on the card.
- Card: `role="dialog"`, `aria-modal="true"`, `aria-labelledby` the title, `aria-describedby` the body; 250 px; `bg-popover` surface with the context menu's border and shadow; title 13 px bold, body 12.5 px. Footer: `N / M` (position within `presentSteps()`, count of `presentSteps()`), Skip (`variant="ghost"`), Back (`variant="outline"`, hidden on the first present step), Next/Done (default variant; "Done" on the last present step). Buttons carry `data-tour-action="skip" | "back" | "next"`. Skip → `finish`.
- Focus: Next gets focus on mount and on every step change; Tab and Shift+Tab cycle only the card's visible buttons.
- Position: `placeCard` with the `.popup` root's size as bounds. Re-measure on step change, on `ResizeObserver` callbacks for the `.popup` root (guard `typeof ResizeObserver !== 'undefined'`) and whenever the popup store's `items` change. Cut-out and card transition `left/top/width/height` over 200 ms; none under `prefers-reduced-motion: reduce`.
- `Popup.tsx`: `const TourOverlay = lazy(() => import('./tour/TourOverlay'))`, rendered in `<Suspense fallback={null}>` only while `step !== null`; when `step` goes from a number to `null`, focus the search input.

- [ ] **Step 1: Write the failing tests**

`placement.test.ts`:
- `places the card below when it fits`: target `{left:20,top:10,width:100,height:30}`, card `{250,120}`, bounds `{560,480}` → `{ left: 6, top: 48 }`.
- `flips above when below does not fit`: target top 400, height 40 → `top === 400 - 8 - 120`.
- `clamps to the right edge`: target left 500 → `left === 560 - 250 - 6`.

`steps.test.ts`:
- `uses the real hotkeys`: `{hotkey:'Super+Alt+V', grabHotkey:'Super+Shift+X', quickPaste:'ctrlShift'}` → step 1 body contains `formatHotkey('Super+Alt+V')` as a key part, step 5 contains the key `Ctrl+Shift+1–9`, step 8 contains `formatHotkey('Super+Shift+X')`.
- `leaves out sentences for keys that are off`: all `null` → step 1 body text ends with `shows only items from one app.`, step 5 ends with `saves an item to a board.`, step 8 ends with `lives there.`
- `has 8 steps with the spec titles`: titles equal the table's, in order.

`TourOverlay.test.tsx` (Popup harness from Task 2, `uiInfo` and `get_settings` answered):
- `shows the card for the current step`: dialog named `Search everything you copied`, text `1 / 8`, no Back button, Next focused.
- `Done on the last step`: at step 7 the primary button reads `Done`.
- `Skip ends the tour and saves`: click Skip → no dialog, `set_tour_seen {seen:true}`, search input focused.
- `the popup behind is inert`: while running, the search bar's parent element has the `inert` attribute; after finishing it does not.
- `Tab stays in the card`: from Next, `{Tab}` and `{Shift>}{Tab}{/Shift}` keep focus on a `[data-tour-action]` button.
- `Enter on the focused Next moves one step`: at step 0 with Next focused, `{Enter}` → `step === 1`.
- `follows its target when the list changes`: stub rects per element (`.popup` root → `{left:0, top:0, width:560, height:480}`; the `data-tour="row"` element → `{left:10, top:100, width:540, height:48}`). At step 2 (`row`), cut-out `style.top` is `97px`; change the row's stub to top 150 and replace `items` → `147px`.
- `counts only present steps`: without a Snippets board the text reads `N / 7`.

- [ ] **Step 2: Run them to verify they fail**

Run: `npx vitest run src/popup/tour`
Expected: the new files fail to resolve; Task 2 tests still pass.

- [ ] **Step 3: Implement `steps.ts`, `placement.ts`, `TourOverlay.tsx`, `tour.css` and the `Popup.tsx` mount**

`tour.css` goes in `@layer legacy` like the other popup CSS; prefer Tailwind classes on the card.

- [ ] **Step 4: Verify**

Run: `npm test`, `npx tsc --noEmit`, `npm run build`.
Expected: all pass; the main popup chunk is under 1 KB gzip above Task 2's Step 0 baseline, and a separate `TourOverlay-*.js` chunk exists. Put both numbers in the report.

- [ ] **Step 5: Commit**

```bash
git add src/popup/tour src/popup/Popup.tsx
git commit -m "feat(tour): spotlight overlay, step cards with the user's real keys"
```

---

### Task 4: "Show the tour again" in Settings, docs

**Files:**
- Modify: `src/settings/General.tsx` (new row, last in the section)
- Modify: `src/settings/Settings.test.tsx`
- Modify: `docs/QA.md` (new "Tour batch owner checks" section after "shadcn batch owner checks")
- Modify: `docs/FUTURE-FEATURES.md` (U2 done; "What's new" tour idea)

**Interfaces:**
- Consumes: `setTourSeen` (Task 1).

- [ ] **Step 1: Write the failing tests** in `src/settings/Settings.test.tsx`

- `Show the tour again resets the tour`: click button `Show the tour again` → `set_tour_seen` invoked with `{ seen: false }`; text `The tour starts the next time you open Hikae.` is shown.
- `Show the tour again reports a failure`: `set_tour_seen` throws `'boom'` → the section's error text shows `boom` and the success text is absent.

- [ ] **Step 2: Run them to verify they fail**

Run: `npx vitest run src/settings/Settings.test.tsx`
Expected: FAIL, no button named `Show the tour again`.

- [ ] **Step 3: Implement the row**

A `settings-row` with label `Tour of Hikae`, hint `A short walk through the popup's controls.`, and an outline `Button` `Show the tour again`. On success show the note `The tour starts the next time you open Hikae.` (`role="status"`); on failure show the error the way the section shows its other errors.

- [ ] **Step 4: Docs**

`docs/QA.md`, "Tour batch owner checks" (one checkbox each, owner wording as in the other sections):
1. New profile: the first popup with an empty history shows no tour; after one copy the next popup starts it at 1 / 8.
2. Existing install after the update: the first popup open starts the tour.
3. Every step outlines the right control; the card never covers its control; the text shows your own hotkeys.
4. Keyboard only: →, Enter, ←, Tab, Esc; Esc ends the tour and does not hide the popup; no other key does anything.
5. Click elsewhere mid-tour, reopen: the tour resumes at the same step.
6. Settings › General › Show the tour again: the next popup open starts at 1 / 8.
7. Light, dark, acrylic and system themes: the popup is clearly dimmed, the ring and card are readable.
8. 125% and 150% display scaling: cut-out and card line up with their controls.
9. Popup opens as fast as before once the tour is seen.

`docs/FUTURE-FEATURES.md`: move U2 out of "Next up" into a new "Done in the tour batch (built <date>, version set at release)" section with a two-line summary; leave "Next up" saying the owner picks the next item; add idea row `I20 | **What's new tour** | After an update that adds features, a short tour of only the new controls. | S` to the ideas table; add the tour batch to the "Other backlogs" manual-checks line.

- [ ] **Step 5: Verify and commit**

Run: `npm test`, `npx tsc --noEmit`.
Expected: all pass.

```bash
git add src/settings/General.tsx src/settings/Settings.test.tsx docs/QA.md docs/FUTURE-FEATURES.md
git commit -m "feat(settings): Show the tour again; tour QA checks and roadmap"
```
