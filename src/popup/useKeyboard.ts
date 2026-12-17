import { useEffect } from 'react';
import { addToBoard, deleteItem, hidePopup, listBoards, openSettings, pasteAll, pasteItem, pasteItemAs, pasteOriginalLink, removeFromBoard, startPasteQueue, type PasteTransform } from '../api';
import type { PasteOutcome } from '../types';
import { usePopupStore, type FlipDelta, type Zone, type ZoomKind } from '../store';
import { pinnedBoard } from '../lib/boards';
import { orderedBoards, toggleBoard } from './BoardsRow';
import { SHELF_MAX } from './FrequentShelf';
import { renderedIndexForHint } from './ItemList';
import { qrEligible } from './Preview';
import { handleTourKey, useTourStore } from './tour/tourState';
import { handleWhatsNewKey, useWhatsNewStore } from './whatsNew/whatsNewState';
import { copyWithFeedback } from './viewer/copy';

const ZONES: Zone[] = ['list', 'shelf', 'boards'];

let pasting = false;

/** Shown at the next open: the popup is hidden while a paste runs, so a toast would never be seen. */
const PATHS_NOTE = 'Files not found — pasted their paths';

function noteOutcome(outcome: PasteOutcome): void {
  if (outcome === 'pastedPaths') usePopupStore.getState().noteOnNextShow(PATHS_NOTE);
}

/** Pastes an item; ignored while another paste is in flight (the backend has no guard). */
export function pasteGuarded(id: number, plain: boolean): Promise<void> {
  return pasteResolved(() => id, plain, false);
}

/** "Paste as…" with the same in-flight guard as pasteGuarded. */
export async function pasteAsGuarded(id: number, transform: PasteTransform): Promise<void> {
  if (pasting) return;
  pasting = true;
  try {
    noteOutcome(await pasteItemAs(id, transform));
  } catch (err) {
    console.warn('paste as failed', err);
  } finally {
    pasting = false;
  }
}

/** "Paste original link" with the same in-flight guard as pasteGuarded. */
export async function pasteOriginalGuarded(id: number): Promise<void> {
  if (pasting) return;
  pasting = true;
  try {
    await pasteOriginalLink(id);
  } catch (err) {
    console.warn('paste original link failed', err);
  } finally {
    pasting = false;
  }
}

/** Shown when the backend refuses the picked items (one may have expired or been deleted meanwhile). */
const PICKED_FAILED = 'Couldn’t paste the picked items';

/** True when 2 or more items are picked and "Paste all" can run (every picked item is text). */
export function canPasteAll(): boolean {
  const { multi, multiKinds } = usePopupStore.getState();
  return multi.length >= 2 && !multi.some((id) => multiKinds[id] === 'image');
}

/** Pastes the picked items as one text ("Paste all"); same in-flight guard as pasteGuarded. */
export async function pasteAllGuarded(): Promise<void> {
  if (pasting || !canPasteAll()) return;
  pasting = true;
  try {
    noteOutcome(await pasteAll(usePopupStore.getState().multi));
  } catch (err) {
    console.warn('paste all failed', err);
    usePopupStore.getState().showNote(PICKED_FAILED);
  } finally {
    pasting = false;
  }
}

/** Starts "Paste one by one" with the picked items; same in-flight guard as pasteGuarded. */
export async function startQueueGuarded(): Promise<void> {
  const { multi } = usePopupStore.getState();
  if (pasting || multi.length < 2) return;
  pasting = true;
  try {
    noteOutcome(await startPasteQueue(multi));
  } catch (err) {
    console.warn('paste one by one failed', err);
    usePopupStore.getState().showNote(PICKED_FAILED);
  } finally {
    pasting = false;
  }
}

/**
 * Pastes the item `resolve` returns. With `fresh`, first waits for pending search results and
 * resolves afterwards, so a key pressed right after typing or summoning never pastes a stale row.
 * The in-flight lock is taken before the wait, so repeated keys during it are ignored.
 */
async function pasteResolved(
  resolve: () => number | undefined | Promise<number | undefined>,
  plain: boolean,
  fresh = true,
): Promise<void> {
  if (pasting) return;
  pasting = true;
  try {
    if (fresh) await usePopupStore.getState().settle();
    const id = await resolve();
    if (id === undefined) return;
    // 'clipboardOnly' means the backend already hid the popup; nothing more to do either way.
    noteOutcome(await pasteItem(id, plain));
  } catch (err) {
    console.warn('paste failed', err);
  } finally {
    pasting = false;
  }
}

/** Finds an item in the visible list or the Frequent shelf. */
export function findItem(id: number) {
  const { items, frequent } = usePopupStore.getState();
  return items.find((i) => i.id === id) ?? frequent.find((i) => i.id === id);
}

/** Adds an item to Pinned, or removes it when `toggle` is set and it is already pinned. */
export async function pinToBoard(itemId: number, toggle = false) {
  try {
    const { boards } = usePopupStore.getState();
    const pinned = pinnedBoard(boards.length ? boards : await listBoards());
    if (!pinned) return;
    if (toggle && findItem(itemId)?.boardIds.includes(pinned.id)) await removeFromBoard(itemId, pinned.id);
    else await addToBoard(itemId, pinned.id);
    await usePopupStore.getState().refresh();
  } catch (err) {
    console.warn('pin failed', err);
  }
}

export async function removeItem(itemId: number) {
  try {
    await deleteItem(itemId);
    // A deleted item must not stay picked (a filtered-out one is not deleted, so only deletes prune).
    usePopupStore.getState().dropMulti(itemId);
    await usePopupStore.getState().refresh();
  } catch (err) {
    console.warn('delete failed', err);
  }
}

/** Opens Settings, then hides the popup. Never throws. */
export async function openSettingsFromPopup(): Promise<void> {
  try {
    await openSettings();
    await hidePopup();
  } catch (err) {
    console.warn('open settings failed', err);
  }
}

function onEscape() {
  const s = usePopupStore.getState();
  // The topmost layer first: a picker or menu sits over the QR and the preview.
  if (s.pickerOpen) usePopupStore.setState({ pickerOpen: false });
  else if (s.menu && s.menuSubOpen) usePopupStore.setState({ menuSubOpen: false });
  else if (s.menu) usePopupStore.setState({ menu: null });
  else if (s.qrShown) usePopupStore.setState({ qrShown: false });
  else if (s.previewOpen) usePopupStore.setState({ previewOpen: false });
  else if (s.multi.length > 0) s.clearMulti();
  else if (s.query !== '') s.setQuery('');
  else void hidePopup().catch((err) => console.warn('hide failed', err));
}

/** Keys while the image viewer is open; the list's keys don't apply (the list isn't shown). */
function handleViewerKey(e: KeyboardEvent) {
  if (e.ctrlKey || e.altKey || e.metaKey) return;
  const s = usePopupStore.getState();
  const zoom = (kind: ZoomKind) => {
    e.preventDefault();
    s.zoomViewer(kind);
  };
  const flip = (delta: FlipDelta) => {
    e.preventDefault();
    s.flipViewer(delta);
  };
  switch (e.key) {
    case 'ArrowLeft':
      flip(-1);
      break;
    case 'ArrowRight':
      flip(1);
      break;
    case 'Home':
      flip('first');
      break;
    case 'End':
      flip('last');
      break;
    case 'Escape':
      e.preventDefault();
      // A held key repeats; it must not open the viewer and close it again.
      if (e.repeat) break;
      if (s.viewerSelection) s.selectWords(null);
      else s.closeViewer();
      break;
    case ' ':
      e.preventDefault();
      if (!e.repeat) s.closeViewer();
      break;
    case 't':
    case 'T':
      e.preventDefault();
      if (!e.repeat) s.toggleViewerPanel();
      break;
    case '+':
    case '=':
      zoom('in');
      break;
    case '-':
      zoom('out');
      break;
    case '0':
      zoom('fit');
      break;
    case '1':
      zoom('actual');
      break;
    case 'Tab':
      e.preventDefault(); // no stray focus on the strip buttons
      if (s.viewerPanelOpen) {
        // Tab order: the list, the active line's copy button, out. Shift+Tab goes back.
        const list = document.querySelector<HTMLElement>('.viewer-ocr-text[role="listbox"]');
        const copyBtn = list?.querySelector<HTMLElement>('.viewer-row.active .viewer-row-copy') ?? null;
        const at = document.activeElement;
        if (list) {
          if (at === copyBtn && copyBtn) {
            if (e.shiftKey) list.focus();
            else copyBtn.blur();
          } else if (at === list) {
            if (e.shiftKey || !copyBtn) list.blur();
            else copyBtn.focus();
          } else list.focus();
        }
      }
      break;
    case 'Enter':
      // Same locked path as the list: Shift pastes the image's OCR text as plain text.
      e.preventDefault();
      void pasteResolved(() => usePopupStore.getState().viewerItemId ?? undefined, e.shiftKey);
      break;
  }
}

/** Keys that change the search text: printable characters, Backspace, Delete and paste. */
function editsQuery(e: KeyboardEvent): boolean {
  if (e.key === 'Backspace' || e.key === 'Delete') return true;
  const ctrl = e.ctrlKey || e.metaKey;
  if (ctrl && !e.altKey && e.key.toLowerCase() === 'v') return true; // paste
  if (e.shiftKey && e.key === 'Insert') return true; // paste
  // Space is excluded: with the flag set it acts on the row; without it, it just types.
  return e.key.length === 1 && e.key !== ' ' && !ctrl && !e.altKey;
}

export function handleKeyDown(e: KeyboardEvent) {
  // The first-run tour owns every key while it runs.
  if (useTourStore.getState().step !== null) return handleTourKey(e);
  // So does the What's new card.
  if (useWhatsNewStore.getState().open) return handleWhatsNewKey(e);
  // IME composition owns Enter/Space/arrows/Esc; leave them alone.
  if (e.isComposing || e.keyCode === 229) return;
  if (e.ctrlKey && !e.altKey && !e.shiftKey && !e.metaKey && e.key === ',') {
    e.preventDefault();
    if (!e.repeat) void openSettingsFromPopup();
    return;
  }
  const s = usePopupStore.getState();
  if (s.viewerOpen) {
    // Text selection keys live here: handleViewerKey ignores every Ctrl combination.
    if (s.viewerPanelOpen && e.ctrlKey && !e.altKey && !e.shiftKey && !e.metaKey) {
      const k = e.key.toLowerCase();
      if (k === 'c') {
        const text = s.selectedText();
        if (text) {
          e.preventDefault();
          if (!e.repeat) void copyWithFeedback(text);
        }
        return;
      }
      if (k === 'a') {
        // With no words, leave native select-all alone (e.g. the search box).
        if (s.viewerText?.itemId === s.viewerItemId && s.viewerText.model.order.length > 0) {
          e.preventDefault();
          s.selectAllWords();
        }
        return;
      }
    }
    handleViewerKey(e);
    return;
  }
  if (s.pickerOpen || s.menu) {
    // Overlays own every key except Esc.
    if (e.key === 'Escape') {
      e.preventDefault();
      onEscape();
    }
    return;
  }
  // Shelf/Boards are hidden while searching, so their zones don't apply then.
  const zone: Zone = s.query !== '' ? 'list' : s.zone;
  const chips = s.frequent.slice(0, SHELF_MAX);
  const chip = chips[Math.min(s.shelfIndex, chips.length - 1)];
  const current = s.items[s.selected];
  const target = zone === 'shelf' ? chip : current;
  // Re-resolved after settle(): the list may have changed while results were pending.
  const freshTarget = () => {
    const f = usePopupStore.getState();
    if (zone === 'shelf') {
      const c = f.frequent.slice(0, SHELF_MAX);
      return c[Math.min(f.shelfIndex, c.length - 1)]?.id;
    }
    return f.items[f.selected]?.id;
  };
  const inInput = e.target instanceof HTMLInputElement;
  // Typing a query in the search box: Space and Delete belong to the text field.
  const typing = inInput && s.query !== '';
  const plainCtrl = e.ctrlKey && !e.altKey && !e.shiftKey;
  // Editing the query ends "navigated since the last keystroke" (setQuery clears it too).
  if (inInput && s.navigated && editsQuery(e)) usePopupStore.setState({ navigated: false });

  // Multi-select layers on top: Ctrl+Space picks, and with 2+ picked Enter / Ctrl+Enter paste them.
  if (plainCtrl && e.key === ' ') {
    e.preventDefault();
    if (zone === 'list' && current && !e.repeat) s.toggleMulti(current.id);
    return;
  }
  if (e.key === 'Enter' && !e.altKey && !e.shiftKey && !e.metaKey && zone !== 'boards' && s.multi.length >= 2) {
    e.preventDefault();
    if (!e.repeat) void (e.ctrlKey ? startQueueGuarded() : pasteAllGuarded());
    return;
  }
  if (plainCtrl && /^[1-9]$/.test(e.key)) {
    e.preventDefault();
    const hint = Number(e.key);
    void pasteResolved(async () => {
      // Hints are published from a post-commit effect; let the fresh render land first.
      await new Promise((r) => setTimeout(r, 0));
      const index = renderedIndexForHint(hint);
      return index === undefined ? undefined : usePopupStore.getState().items[index]?.id;
    }, false);
    return;
  }
  if (plainCtrl && e.key.toLowerCase() === 'b') {
    e.preventDefault();
    if (target) usePopupStore.setState({ pickerOpen: true, pickerItemId: target.id });
    return;
  }
  if (plainCtrl && e.key.toLowerCase() === 'q') {
    e.preventDefault();
    // Opens the preview showing the QR, or flips an open preview between the text and the code.
    if (!e.repeat && current && qrEligible(current, s.revealedId)) {
      if (!s.previewOpen) usePopupStore.setState({ previewOpen: true, qrShown: true });
      else s.toggleQr();
    }
    return;
  }
  if (plainCtrl && e.key.toLowerCase() === 'p') {
    e.preventDefault();
    if (target) void pinToBoard(target.id);
    return;
  }

  switch (e.key) {
    case 'ArrowDown':
    case 'ArrowUp':
      e.preventDefault();
      if (zone === 'list') {
        s.move(e.key === 'ArrowDown' ? 1 : -1);
        usePopupStore.setState({ navigated: true });
      }
      break;
    case 'ArrowLeft':
    case 'ArrowRight': {
      if (zone === 'list') break; // caret movement in the search box
      e.preventDefault();
      const d = e.key === 'ArrowRight' ? 1 : -1;
      const count = zone === 'shelf' ? chips.length : s.boards.length;
      const key = zone === 'shelf' ? 'shelfIndex' : 'boardsIndex';
      usePopupStore.setState({ [key]: Math.max(0, Math.min(s[key] + d, count - 1)) });
      break;
    }
    case 'Enter':
      e.preventDefault();
      if (zone === 'boards') {
        const ordered = orderedBoards(s.boards);
        const board = ordered[Math.min(s.boardsIndex, ordered.length - 1)];
        if (board) {
          toggleBoard(board.id);
          usePopupStore.setState({ zone: 'list', selected: 0 });
        }
      } else void pasteResolved(freshTarget, e.shiftKey);
      break;
    case ' ':
      // While a query is typed, Space types into it unless the selection was just moved
      // with ↑/↓; then it acts on the selected row as with an empty query.
      if (typing && !s.navigated) break;
      e.preventDefault();
      // Images open the large viewer; other kinds keep the in-popup preview.
      if (s.previewOpen) usePopupStore.setState({ previewOpen: false });
      else if (current?.kind === 'image') s.openViewer(current.id);
      else usePopupStore.setState({ previewOpen: true });
      break;
    case 'Delete':
      if (typing || zone !== 'list') break;
      e.preventDefault();
      if (current) void removeItem(current.id);
      break;
    case 'Tab': {
      e.preventDefault();
      // Only zones that are rendered and have chips can take focus.
      const avail = ZONES.filter(
        (z) => z === 'list' || (s.query === '' && (z === 'shelf' ? chips.length : s.boards.length) > 0),
      );
      const at = Math.max(0, avail.indexOf(zone));
      usePopupStore.setState({ zone: avail[(at + (e.shiftKey ? avail.length - 1 : 1)) % avail.length] });
      break;
    }
    case 'Escape':
      e.preventDefault();
      onEscape();
      break;
  }
}

/** Binds the popup's keyboard map on `window`. */
export function useKeyboard() {
  useEffect(() => {
    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  }, []);
}
