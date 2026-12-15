import { Button } from '@/components/ui/button';
import Hint from '@/components/Hint';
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
      {hasImage ? (
        // A disabled button emits no pointer events, so a plain (unfocusable) span carries the hint.
        <Hint label="Paste all works with text only" side="top">
          <span>
            <Button type="button" variant="outline" size="sm" className="h-6 px-2.5 text-xs" tabIndex={-1} disabled onMouseDown={keepFocus}>
              Paste all
            </Button>
          </span>
        </Hint>
      ) : (
        <Button
          type="button"
          variant="outline"
          size="sm"
          className="h-6 px-2.5 text-xs"
          tabIndex={-1}
          onMouseDown={keepFocus}
          onClick={() => void pasteAllGuarded()}
        >
          Paste all
        </Button>
      )}
      <span className="selection-sep" aria-hidden="true">
        {' · '}
      </span>
      <Button type="button" variant="outline" size="sm" className="h-6 px-2.5 text-xs" tabIndex={-1} onMouseDown={keepFocus} onClick={() => void startQueueGuarded()}>
        Paste one by one
      </Button>
      <span className="selection-sep" aria-hidden="true">
        {' · '}
      </span>
      <Button
        type="button"
        variant="outline"
        size="sm"
        className="h-6 px-2.5 text-xs"
        tabIndex={-1}
        onMouseDown={keepFocus}
        onClick={() => usePopupStore.getState().clearMulti()}
      >
        Clear
      </Button>
    </div>
  );
}
