import type { MouseEvent } from 'react';
import { usePopupStore } from '../store';

/** Opens the context menu for an item at the pointer. */
export function openMenu(e: MouseEvent, id: number) {
  e.preventDefault();
  usePopupStore.setState({ menu: { id, x: e.clientX, y: e.clientY }, pickerOpen: false });
}
