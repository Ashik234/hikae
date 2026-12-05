import type { MouseEvent } from 'react';
import { copyImageAsFile, saveImageToDownloads } from '../api';
import { usePopupStore } from '../store';
import { errorKind } from './viewer/copy';

/** Opens the context menu for an item at the pointer. */
export function openMenu(e: MouseEvent, id: number) {
  e.preventDefault();
  usePopupStore.setState({ menu: { id, x: e.clientX, y: e.clientY }, pickerOpen: false });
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
