import type { MouseEvent } from 'react';
import { copyImageAsFile, saveImageToDownloads } from '../api';
import { usePopupStore } from '../store';
import { errorKind } from './viewer/copy';

/** Opens the context menu for an item at the pointer. */
export function openMenu(e: MouseEvent, id: number) {
  e.preventDefault();
  usePopupStore.setState({ menu: { id, x: e.clientX, y: e.clientY }, pickerOpen: false });
}

/** `chrome.exe` → `chrome`. */
export const appName = (exe: string) => exe.replace(/\.exe$/i, '');

/** `query` with any `app:` terms replaced by `app:<app>` first; ends with a space when nothing else is typed. */
export function withAppFilter(query: string, app: string): string {
  const rest = query
    .split(/\s+/)
    .filter((t) => t !== '' && !t.startsWith('app:'))
    .join(' ');
  return rest === '' ? `app:${app} ` : `app:${app} ${rest}`;
}

/** Restricts the list to one source app: rewrites the search box and puts the caret at its end. */
export function filterByApp(exe: string) {
  const { query, setQuery } = usePopupStore.getState();
  const next = withAppFilter(query, appName(exe));
  setQuery(next);
  const input = document.querySelector<HTMLInputElement>('.search-input');
  if (input) {
    // Set now so the caret can go to the end; the controlled input re-renders with the same value.
    input.value = next;
    input.focus();
    input.setSelectionRange(next.length, next.length);
  }
}

/** "Save to Downloads": writes the PNG, then notes the file name (or the failure). */
export async function saveImage(id: number): Promise<void> {
  const { showNote } = usePopupStore.getState();
  try {
    showNote(`Saved ${await saveImageToDownloads(id)}`);
  } catch (err) {
    console.warn('save image failed', errorKind(err));
    showNote('Couldn’t save the image');
  }
}

/** "Copy as file": puts the PNG on the clipboard as a file. */
export async function copyImageFile(id: number): Promise<void> {
  const { showNote } = usePopupStore.getState();
  try {
    await copyImageAsFile(id);
    showNote('Copied as file');
  } catch (err) {
    console.warn('copy as file failed', errorKind(err));
    showNote('Couldn’t save the image');
  }
}
