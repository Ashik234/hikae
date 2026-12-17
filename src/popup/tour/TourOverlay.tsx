import { useEffect, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent } from 'react';
import { Button } from '@/components/ui/button';
import { Kbd } from '@/components/ui/kbd';
import { getSettings, uiInfo } from '../../api';
import { usePopupStore } from '../../store';
import { buildSteps, type StepKeys } from './steps';
import { placeCard, type Box } from './placement';
import { presentSteps, TOUR_TARGETS, tourTarget, useTourStore } from './tourState';
import './tour.css';

const PAD = 3;
const CARD_WIDTH = 250;

interface Layout {
  cut: Box;
  card: { left: number; top: number };
}

/** Keys from the user's settings; `board` is the quick paste board id (resolved to a name later). */
type Keys = Omit<StepKeys, 'quickPasteBoard'> & { board: number | null };

let stopGuard: (() => void) | null = null;

/** Removes the after-tour key guard now (tests call it between cases). */
export function stopKeyGuard(): void {
  stopGuard?.();
}

/**
 * Runs when the tour ends. A held Enter or Esc that ended it keeps auto-repeating into the
 * popup's own key map (Enter would paste the top item, Esc hide the popup), so repeats are
 * swallowed until that key is released, and a fresh Enter/Esc within 300 ms of the end too.
 * Gone after the release (and the 300 ms), or after 1 s whatever happens.
 */
function swallowKeysAfterTour(): void {
  stopKeyGuard();
  const until = performance.now() + 300;
  let held = true;
  const stop = () => {
    window.removeEventListener('keydown', onDown, true);
    window.removeEventListener('keyup', onUp, true);
    clearTimeout(safety);
    if (stopGuard === stop) stopGuard = null;
  };
  stopGuard = stop;
  const onDown = (e: globalThis.KeyboardEvent) => {
    const early = (e.key === 'Enter' || e.key === 'Escape') && performance.now() < until;
    if ((e.repeat && held) || early) {
      e.preventDefault();
      e.stopImmediatePropagation();
    }
  };
  const onUp = () => {
    held = false;
    setTimeout(stop, Math.max(0, until - performance.now()));
  };
  window.addEventListener('keydown', onDown, true);
  window.addEventListener('keyup', onUp, true);
  const safety = setTimeout(stop, 1000);
}

export default function TourOverlay() {
  const step = useTourStore((s) => s.step);
  const items = usePopupStore((s) => s.items);
  const boards = usePopupStore((s) => s.boards);
  const [keys, setKeys] = useState<Keys | null>(null);
  const [layout, setLayout] = useState<Layout | null>(null);
  const [placed, setPlaced] = useState(false);
  const layerRef = useRef<HTMLDivElement>(null);
  const cardRef = useRef<HTMLDivElement>(null);
  const nextRef = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    // A running tour owns the keys again (also undoes StrictMode's dev-only unmount).
    stopKeyGuard();
    let cancelled = false;
    Promise.all([uiInfo().catch(() => null), getSettings().catch(() => null)]).then(([info, s]) => {
      if (cancelled) return;
      setKeys({
        hotkey: info?.hotkey ?? null,
        grabHotkey: info?.grabHotkey ?? null,
        quickPaste: s?.quickPaste ? s.quickPasteKeys : null,
        board: s?.quickPasteBoard ?? null,
      });
    });
    return () => {
      cancelled = true;
      swallowKeysAfterTour();
    };
  }, []);

  const steps = useMemo(() => {
    if (!keys) return null;
    const { board, ...rest } = keys;
    // null or a deleted board means Pinned.
    return buildSteps({ ...rest, quickPasteBoard: boards.find((b) => b.id === board)?.name ?? null });
  }, [keys, boards]);
  const ready = steps !== null;
  const laidOut = layout !== null;

  // From mount, not from `ready`: an open menu, picker or preview must not act on a key
  // while the card's text loads. Their own window key handlers go with them.
  useLayoutEffect(() => {
    usePopupStore.setState({ menu: null, menuSubOpen: false, pickerOpen: false, pickerItemId: null, previewOpen: false });
  }, []);

  // Everything else in the popup stays out of reach while the tour runs (re-collected at
  // `ready` in case the popup's children changed meanwhile).
  useLayoutEffect(() => {
    const root = layerRef.current?.parentElement;
    if (!root) return;
    const behind = Array.from(root.children).filter((c) => c !== layerRef.current);
    behind.forEach((c) => c.setAttribute('inert', ''));
    return () => behind.forEach((c) => c.removeAttribute('inert'));
  }, [ready]);

  // Moves animate only once the first placement has been painted; else the card would
  // glide in from the corner on every start.
  useEffect(() => {
    if (!laidOut || placed) return;
    const id = requestAnimationFrame(() => setPlaced(true));
    return () => cancelAnimationFrame(id);
  }, [laidOut, placed]);

  useLayoutEffect(() => {
    if (!ready || step === null) return;
    const root = layerRef.current?.parentElement;
    if (!root) return;
    const measure = () => {
      const el = tourTarget(TOUR_TARGETS[step]);
      const card = cardRef.current;
      if (!el || !card) return;
      const base = root.getBoundingClientRect();
      const r = el.getBoundingClientRect();
      const cut = { left: r.left - base.left - PAD, top: r.top - base.top - PAD, width: r.width + 2 * PAD, height: r.height + 2 * PAD };
      const next = { cut, card: placeCard(cut, { width: CARD_WIDTH, height: card.getBoundingClientRect().height }, base) };
      setLayout((p) => (p && JSON.stringify(p) === JSON.stringify(next) ? p : next));
    };
    measure();
    if (typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(measure);
    ro.observe(root);
    return () => ro.disconnect();
  }, [ready, step, items]);

  useEffect(() => {
    // Only once the card is laid out: Chromium ignores focus on a visibility:hidden element.
    if (ready && laidOut) nextRef.current?.focus();
  }, [ready, step, laidOut]);

  if (step === null) return <div ref={layerRef} className="tour-layer" hidden />;
  // Still loading the keys: a plain full dim that blocks clicks; the card waits.
  if (!steps) return <div ref={layerRef} className="tour-layer" data-dim="" />;

  const present = presentSteps();
  const pos = present.indexOf(step);
  const first = pos <= 0;
  const last = pos === present.length - 1;
  const { title, body } = steps[step];
  const { next, back, finish } = useTourStore.getState();

  const trap = (e: KeyboardEvent) => {
    if (e.key !== 'Tab') return;
    const btns = Array.from(e.currentTarget.querySelectorAll<HTMLElement>('[data-tour-action]'));
    const i = btns.indexOf(document.activeElement as HTMLElement);
    e.preventDefault();
    btns[(i + (e.shiftKey ? -1 : 1) + btns.length) % btns.length]?.focus();
  };

  return (
    <div ref={layerRef} className="tour-layer" data-dim={layout ? undefined : ''} data-placed={placed ? '' : undefined}>
      {layout && (
        <div
          className="tour-cut"
          style={{ left: layout.cut.left, top: layout.cut.top, width: layout.cut.width, height: layout.cut.height }}
        />
      )}
      <div
        ref={cardRef}
        role="dialog"
        aria-modal="true"
        aria-labelledby="tour-title"
        aria-describedby="tour-body"
        onKeyDown={trap}
        className="tour-card box-border rounded-lg border border-border bg-popover p-3 text-popover-foreground shadow-md"
        style={{ width: CARD_WIDTH, left: layout?.card.left ?? 0, top: layout?.card.top ?? 0, visibility: layout ? 'visible' : 'hidden' }}
      >
        <h2 id="tour-title" className="m-0 mb-1 text-[13px] font-bold">
          {title}
        </h2>
        <p id="tour-body" className="m-0 text-[12.5px] leading-snug">
          {body.map((p, i) => (typeof p === 'string' ? p : <Kbd key={i}>{p.key}</Kbd>))}
        </p>
        <div className="mt-3 flex items-center gap-1.5">
          <span className="mr-auto text-xs text-muted-foreground">
            {pos + 1} / {present.length}
          </span>
          <Button variant="ghost" size="xs" data-tour-action="skip" onClick={finish}>
            Skip
          </Button>
          {!first && (
            <Button variant="outline" size="xs" data-tour-action="back" onClick={back}>
              Back
            </Button>
          )}
          <Button ref={nextRef} size="xs" data-tour-action="next" onClick={next}>
            {last ? 'Done' : 'Next'}
          </Button>
        </div>
      </div>
    </div>
  );
}
