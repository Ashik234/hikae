import { useEffect, useRef } from 'react';
import { onPopupShown } from '../api';
import { usePopupStore } from '../store';
import BoardPicker from './BoardPicker';
import BoardsRow from './BoardsRow';
import ContextMenu from './ContextMenu';
import FrequentShelf from './FrequentShelf';
import ItemList from './ItemList';
import Preview from './Preview';
import SearchBar from './SearchBar';
import { useKeyboard } from './useKeyboard';
import '../styles/popup.css';

function Footer() {
  return (
    <footer className="footer" aria-label="Keyboard shortcuts">
      <span>
        <kbd>↵</kbd> paste
      </span>
      <span>
        <kbd>⇧</kbd>
        <kbd>↵</kbd> plain
      </span>
      <span>
        <kbd>Space</kbd> preview
      </span>
      <span>
        <kbd>Ctrl</kbd>
        <kbd>B</kbd> board
      </span>
    </footer>
  );
}

/** Replays the open animation (fade + slight scale) on each summon. */
function playOpening(el: HTMLElement | null) {
  if (!el) return;
  el.classList.remove('opening');
  void el.offsetWidth; // restart the animation
  el.classList.add('opening');
}

export default function Popup() {
  const rootRef = useRef<HTMLDivElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  useKeyboard();
  const searching = usePopupStore((s) => s.query !== '');

  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    void onPopupShown(() => {
      playOpening(rootRef.current);
      inputRef.current?.focus();
    }).then((un) => (cancelled ? un() : (unlisten = un)));
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);

  return (
    <div
      className="popup"
      ref={rootRef}
      onAnimationEnd={(e) => e.target === e.currentTarget && e.currentTarget.classList.remove('opening')}
    >
      <SearchBar inputRef={inputRef} />
      {!searching && (
        <div className="strips">
          <FrequentShelf />
          <BoardsRow />
        </div>
      )}
      <ItemList />
      <Footer />
      <Preview />
      <BoardPicker />
      <ContextMenu />
    </div>
  );
}
