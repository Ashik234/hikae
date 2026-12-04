import { useEffect } from 'react';
import { popupDragBegin } from '../api';

/**
 * Tells the backend when the user presses the popup's top bar (`data-tauri-drag-region`).
 * The backend watches the window move and saves its position when the drag ends.
 */
export function useDragSave() {
  useEffect(() => {
    const onDown = (e: MouseEvent) => {
      const t = e.target;
      if (e.button !== 0 || !(t instanceof Element) || !t.hasAttribute('data-tauri-drag-region')) return;
      void popupDragBegin().catch(() => {});
    };
    document.addEventListener('mousedown', onDown, true);
    return () => document.removeEventListener('mousedown', onDown, true);
  }, []);
}
