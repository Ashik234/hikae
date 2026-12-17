import { lazy, Suspense, useEffect, useRef } from 'react';
import { collectStatus, onCollectChanged, onPopupShown, onQueueChanged, queueStatus } from '../api';
import Hint from '@/components/Hint';
import { usePopupStore } from '../store';
import BoardPicker from './BoardPicker';
import BoardsRow from './BoardsRow';
import CollectBanner from './CollectBanner';
import ContextMenu from './ContextMenu';
import FrequentShelf from './FrequentShelf';
import ItemList from './ItemList';
import PopupNote from './PopupNote';
import Preview from './Preview';
import QueueBanner from './QueueBanner';
import SearchBar from './SearchBar';
import SelectionBar from './SelectionBar';
import { useMinuteClock } from './secret';
import { useTour, useTourStore } from './tour/tourState';
import { useDragSave } from './useDragSave';
import { useKeyboard } from './useKeyboard';
import ImageViewer from './viewer/ImageViewer';
import { useWhatsNew, useWhatsNewStore } from './whatsNew/whatsNewState';
import '../styles/popup.css';
import '../styles/viewer.css';

const TourOverlay = lazy(() => import('./tour/TourOverlay'));
const WhatsNewCard = lazy(() => import('./whatsNew/WhatsNewCard'));

function SpaceHint({ searching }: { searching: boolean }) {
  const hint = (
    <span className="footer-hint">
      {searching && <kbd>↓</kbd>}
      <kbd>Space</kbd> preview
    </span>
  );
  return searching ? (
    <Hint label="Move with ↑/↓, then press Space" side="top">
      {hint}
    </Hint>
  ) : (
    hint
  );
}

function Footer({ searching }: { searching: boolean }) {
  return (
    <footer className="footer" aria-label="Keyboard shortcuts">
      <span className="footer-hint">
        <kbd>↵</kbd> paste
      </span>
      <span className="footer-hint">
        <kbd>⇧</kbd>
        <kbd>↵</kbd> plain
      </span>
      {/* While searching, Space types unless the selection was moved with the arrows first. */}
      <SpaceHint searching={searching} />
      <span className="footer-hint">
        <kbd>Ctrl</kbd>
        <kbd>B</kbd> board
      </span>
      <span className="footer-hint">
        <kbd>Ctrl</kbd>
        <kbd>Q</kbd> QR
      </span>
      <span className="footer-hint">
        <kbd>Ctrl</kbd> <kbd>,</kbd> settings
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
  useDragSave();
  useMinuteClock();
  useTour();
  useWhatsNew();
  const searching = usePopupStore((s) => s.query !== '');
  const viewerOpen = usePopupStore((s) => s.viewerOpen);
  const touring = useTourStore((s) => s.step !== null);
  const wasTouring = useRef(false);

  useEffect(() => {
    if (wasTouring.current && !touring) inputRef.current?.focus();
    wasTouring.current = touring;
  }, [touring]);

  const whatsNewOpen = useWhatsNewStore((s) => s.open);
  const wasWhatsNewOpen = useRef(false);
  useEffect(() => {
    if (wasWhatsNewOpen.current && !whatsNewOpen) inputRef.current?.focus();
    wasWhatsNewOpen.current = whatsNewOpen;
  }, [whatsNewOpen]);

  useEffect(() => {
    let cancelled = false;
    const loadCollect = () =>
      void collectStatus()
        .then((st) => !cancelled && st && usePopupStore.getState().setCollect(st))
        .catch(console.error);
    const loadQueue = () =>
      void queueStatus()
        .then((st) => !cancelled && st && usePopupStore.getState().setQueue(st))
        .catch(console.error);
    const unlisteners: Array<() => void> = [];
    const keep = (p: Promise<() => void>) => void p.then((un) => (cancelled ? un() : unlisteners.push(un)));
    keep(
      onPopupShown(() => {
        playOpening(rootRef.current);
        if (useTourStore.getState().step === null && !useWhatsNewStore.getState().open) inputRef.current?.focus();
        loadCollect();
        loadQueue();
      }),
    );
    keep(onCollectChanged((st) => usePopupStore.getState().setCollect(st)));
    keep(onQueueChanged((st) => usePopupStore.getState().setQueue(st)));
    loadCollect();
    loadQueue();
    return () => {
      cancelled = true;
      unlisteners.forEach((un) => un());
    };
  }, []);

  return (
    <div
      className="popup"
      ref={rootRef}
      onAnimationEnd={(e) => e.target === e.currentTarget && e.currentTarget.classList.remove('opening')}
    >
      {viewerOpen ? (
        // The search box remounts (autoFocus) when the viewer closes, so typing works again.
        <ImageViewer />
      ) : (
        <>
          <SearchBar inputRef={inputRef} />
          <QueueBanner />
          <CollectBanner />
          {!searching && (
            <div className="strips">
              <FrequentShelf />
              <BoardsRow />
            </div>
          )}
          <ItemList />
          <SelectionBar />
          <Footer searching={searching} />
          <Preview />
          <BoardPicker />
          <ContextMenu />
        </>
      )}
      <PopupNote />
      {touring && (
        <Suspense fallback={null}>
          <TourOverlay />
        </Suspense>
      )}
      {whatsNewOpen && (
        <Suspense fallback={null}>
          <WhatsNewCard />
        </Suspense>
      )}
    </div>
  );
}
