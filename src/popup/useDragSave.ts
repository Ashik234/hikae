import { useEffect } from 'react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { savePopupPosition } from '../api';

/** How long the window must stay still before a drag counts as finished. */
export const DRAG_SETTLE_MS = 350;

/**
 * Saves the popup's position when the user finishes dragging it by the top bar
 * (`data-tauri-drag-region`). `startDragging` returns before the drag ends, so the end is a
 * quiet spell after the last move. Only moves that follow a mouse press on the drag region
 * count, so Hikae's own placement and viewer resizing never save.
 */
export function useDragSave() {
  useEffect(() => {
    let armed = false;
    let moved = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    let cancelled = false;
    let unlisten: (() => void) | undefined;

    const disarm = () => {
      armed = false;
      moved = false;
      clearTimeout(timer);
    };
    const onDown = (e: MouseEvent) => {
      const t = e.target;
      if (e.button !== 0 || !(t instanceof Element) || !t.hasAttribute('data-tauri-drag-region')) return;
      armed = true;
      moved = false;
    };
    const onUp = () => {
      // A drag swallows the release; one that arrives with no move was only a click.
      if (!moved) disarm();
    };
    const onMoved = () => {
      if (!armed) return;
      moved = true;
      clearTimeout(timer);
      timer = setTimeout(() => {
        disarm();
        void savePopupPosition().catch(() => {});
      }, DRAG_SETTLE_MS);
    };

    document.addEventListener('mousedown', onDown, true);
    document.addEventListener('mouseup', onUp, true);
    window.addEventListener('blur', disarm);
    try {
      void getCurrentWindow()
        .onMoved(onMoved)
        .then((un) => (cancelled ? un() : (unlisten = un)))
        .catch(() => {});
    } catch {
      // No Tauri window (tests): nothing to listen to.
    }
    return () => {
      cancelled = true;
      unlisten?.();
      disarm();
      document.removeEventListener('mousedown', onDown, true);
      document.removeEventListener('mouseup', onUp, true);
      window.removeEventListener('blur', disarm);
    };
  }, []);
}
