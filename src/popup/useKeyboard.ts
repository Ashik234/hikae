import { useEffect } from 'react';
import { addToBoard, deleteItem, hidePopup, listBoards, pasteItem } from '../api';
import { usePopupStore, type Zone } from '../store';
import { renderedIndexForHint } from './ItemList';

const ZONES: Zone[] = ['list', 'shelf', 'boards'];

let pasting = false;

/** Pastes an item; ignored while another paste is in flight (the backend has no guard). */
export async function pasteGuarded(id: number, plain: boolean): Promise<void> {
  if (pasting) return;
  pasting = true;
  try {
    // 'clipboardOnly' means the backend already hid the popup; nothing more to do either way.
    await pasteItem(id, plain);
  } catch (err) {
    console.warn('paste failed', err);
  } finally {
    pasting = false;
  }
}

async function pinToBoard(itemId: number) {
  try {
    const { boards } = usePopupStore.getState();
    const pinned = (boards.length ? boards : await listBoards()).find((b) => b.isSystem);
    if (!pinned) return;
    await addToBoard(itemId, pinned.id);
    await usePopupStore.getState().refresh();
  } catch (err) {
    console.warn('pin failed', err);
  }
}

async function removeItem(itemId: number) {
  try {
    await deleteItem(itemId);
    await usePopupStore.getState().refresh();
  } catch (err) {
    console.warn('delete failed', err);
  }
}

function onEscape() {
  const s = usePopupStore.getState();
  if (s.previewOpen) usePopupStore.setState({ previewOpen: false });
  else if (s.pickerOpen) usePopupStore.setState({ pickerOpen: false });
  else if (s.menu) usePopupStore.setState({ menu: null });
  else if (s.query !== '') s.setQuery('');
  else void hidePopup().catch((err) => console.warn('hide failed', err));
}

export function handleKeyDown(e: KeyboardEvent) {
  // IME composition owns Enter/Space/arrows/Esc; leave them alone.
  if (e.isComposing || e.keyCode === 229) return;
  const s = usePopupStore.getState();
  const current = s.items[s.selected];
  // Typing a query in the search box: Space and Delete belong to the text field.
  const typing = e.target instanceof HTMLInputElement && s.query !== '';
  const plainCtrl = e.ctrlKey && !e.altKey && !e.shiftKey;

  if (plainCtrl && /^[1-9]$/.test(e.key)) {
    e.preventDefault();
    const index = renderedIndexForHint(Number(e.key));
    const item = index === undefined ? undefined : s.items[index];
    if (item) void pasteGuarded(item.id, false);
    return;
  }
  if (plainCtrl && e.key.toLowerCase() === 'b') {
    e.preventDefault();
    usePopupStore.setState({ pickerOpen: true });
    return;
  }
  if (plainCtrl && e.key.toLowerCase() === 'p') {
    e.preventDefault();
    if (current) void pinToBoard(current.id);
    return;
  }

  switch (e.key) {
    case 'ArrowDown':
    case 'ArrowUp':
      e.preventDefault();
      if (s.zone === 'list') s.move(e.key === 'ArrowDown' ? 1 : -1);
      break;
    case 'Enter':
      e.preventDefault();
      if (current) void pasteGuarded(current.id, e.shiftKey);
      break;
    case ' ':
      if (typing) break;
      e.preventDefault();
      usePopupStore.setState((st) => ({ previewOpen: !st.previewOpen }));
      break;
    case 'Delete':
      if (typing) break;
      e.preventDefault();
      if (current) void removeItem(current.id);
      break;
    case 'Tab': {
      e.preventDefault();
      const next = (ZONES.indexOf(s.zone) + (e.shiftKey ? ZONES.length - 1 : 1)) % ZONES.length;
      usePopupStore.setState({ zone: ZONES[next] });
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
