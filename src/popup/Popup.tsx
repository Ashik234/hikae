import { useEffect, useRef } from 'react';
import { onPopupShown } from '../api';
import { usePopupStore } from '../store';
import type { ItemSummary } from '../types';
import ItemList from './ItemList';
import Preview from './Preview';
import SearchBar from './SearchBar';
import { useKeyboard } from './useKeyboard';
import '../styles/popup.css';

const chipLabel = (item: ItemSummary) =>
  item.title ?? (item.kind === 'image' ? 'Image' : item.preview.trim().split('\n')[0]);

// Shelf and Boards rows: read-only placeholders until Task 20 adds their interactions.
function Shelf() {
  const frequent = usePopupStore((s) => s.frequent);
  if (frequent.length === 0) return null;
  return (
    <section className="strip" aria-label="Frequent">
      <span className="strip-label">Frequent</span>
      <div className="strip-items">
        {frequent.map((item) => (
          <span key={item.id} className="strip-chip">
            {chipLabel(item)}
          </span>
        ))}
      </div>
    </section>
  );
}

function BoardsRow() {
  const boards = usePopupStore((s) => s.boards);
  if (boards.length === 0) return null;
  return (
    <section className="strip" aria-label="Boards">
      <span className="strip-label">Boards</span>
      <div className="strip-items">
        {boards.map((b) => (
          <span key={b.id} className="strip-chip">
            {b.name}
          </span>
        ))}
      </div>
    </section>
  );
}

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
          <Shelf />
          <BoardsRow />
        </div>
      )}
      <ItemList />
      <Footer />
      <Preview />
    </div>
  );
}
