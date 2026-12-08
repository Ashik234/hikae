import { usePopupStore } from '../store';
import { pasteAllGuarded, startQueueGuarded } from './useKeyboard';

/** "N selected · Paste all · Paste one by one · Clear" above the footer while 2 or more items are picked. */
export default function SelectionBar() {
  const count = usePopupStore((s) => s.multi.length);
  const hasImage = usePopupStore((s) => s.multi.some((id) => s.multiKinds[id] === 'image'));
  if (count < 2) return null;
  // Buttons never take focus, so the search box keeps the keyboard.
  const keepFocus = (e: React.MouseEvent) => e.preventDefault();
  return (
    <div className="selection-bar" role="status">
      <span className="selection-count">{count} selected</span>
      <span className="selection-sep" aria-hidden="true">
        {' · '}
      </span>
      <button
        type="button"
        className="selection-btn"
        tabIndex={-1}
        disabled={hasImage}
        title={hasImage ? 'Paste all works with text only' : undefined}
        onMouseDown={keepFocus}
        onClick={() => void pasteAllGuarded()}
      >
        Paste all
      </button>
      <span className="selection-sep" aria-hidden="true">
        {' · '}
      </span>
      <button type="button" className="selection-btn" tabIndex={-1} onMouseDown={keepFocus} onClick={() => void startQueueGuarded()}>
        Paste one by one
      </button>
      <span className="selection-sep" aria-hidden="true">
        {' · '}
      </span>
      <button
        type="button"
        className="selection-btn"
        tabIndex={-1}
        onMouseDown={keepFocus}
        onClick={() => usePopupStore.getState().clearMulti()}
      >
        Clear
      </button>
    </div>
  );
}
