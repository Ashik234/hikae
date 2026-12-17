import { useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent } from 'react';
import { Button } from '@/components/ui/button';
import { usePopupStore } from '../../store';
import { flatChanges } from '../../whatsNew/notes';
import { swallowKeysAfterTour } from '../tour/keyGuard';
import { placeCard, type Box } from '../tour/placement';
import { tourTarget } from '../tour/tourState';
import { useWhatsNewStore } from './whatsNewState';
import '../tour/tour.css';
import './whatsNew.css';

const PAD = 3;
const LIST_WIDTH = 350;
const SHOW_WIDTH = 260;
const CARD_CLASS = 'tour-card box-border rounded-lg border border-border bg-popover p-3 text-popover-foreground shadow-md';

interface Layout {
  cut: Box;
  card: { left: number; top: number };
}

export default function WhatsNewCard() {
  const releases = useWhatsNewStore((s) => s.releases);
  const focus = useWhatsNewStore((s) => s.focus);
  const items = usePopupStore((s) => s.items);
  const [layout, setLayout] = useState<Layout | null>(null);
  const [placed, setPlaced] = useState(false);
  const layerRef = useRef<HTMLDivElement>(null);
  const cardRef = useRef<HTMLDivElement>(null);
  const changes = flatChanges(releases);
  const shown = focus === null ? null : changes[focus] ?? null;

  // Unlike the tour, no stopKeyGuard() here: the card can open right after the tour's Done,
  // and that guard must keep swallowing a held Enter.
  useEffect(() => () => swallowKeysAfterTour(), []);

  useLayoutEffect(() => {
    usePopupStore.setState({ menu: null, menuSubOpen: false, pickerOpen: false, pickerItemId: null, previewOpen: false });
  }, []);

  // The rest of the popup stays out of reach while the card is open.
  useLayoutEffect(() => {
    const root = layerRef.current?.parentElement;
    if (!root) return;
    const behind = Array.from(root.children).filter((c) => c !== layerRef.current);
    behind.forEach((c) => c.setAttribute('inert', ''));
    return () => behind.forEach((c) => c.removeAttribute('inert'));
  }, []);

  // "Show me": ring the target like the tour; back to the list when it is gone.
  useLayoutEffect(() => {
    setLayout(null);
    setPlaced(false);
    const target = shown?.target;
    if (!target) return;
    const root = layerRef.current?.parentElement;
    if (!root) return;
    const measure = () => {
      const el = tourTarget(target);
      const card = cardRef.current;
      if (!el) return useWhatsNewStore.getState().backToList();
      if (!card) return;
      const base = root.getBoundingClientRect();
      const r = el.getBoundingClientRect();
      const cut = { left: r.left - base.left - PAD, top: r.top - base.top - PAD, width: r.width + 2 * PAD, height: r.height + 2 * PAD };
      const next = { cut, card: placeCard(cut, { width: SHOW_WIDTH, height: card.getBoundingClientRect().height }, base) };
      setLayout((p) => (p && JSON.stringify(p) === JSON.stringify(next) ? p : next));
    };
    measure();
    if (typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(measure);
    ro.observe(root);
    return () => ro.disconnect();
  }, [shown, items]);

  useEffect(() => {
    if (!layout || placed) return;
    const id = requestAnimationFrame(() => setPlaced(true));
    return () => cancelAnimationFrame(id);
  }, [layout, placed]);

  // Focus: Got it on the list; Back to list once the "Show me" card is visible.
  useEffect(() => {
    if (focus === null) cardRef.current?.querySelector<HTMLElement>('[data-wn-action="done"]')?.focus();
    else if (layout) cardRef.current?.querySelector<HTMLElement>('[data-wn-action="back"]')?.focus();
  }, [focus, layout]);

  const { showMe, backToList, close } = useWhatsNewStore.getState();

  const trap = (e: KeyboardEvent) => {
    if (e.key !== 'Tab') return;
    const btns = Array.from(e.currentTarget.querySelectorAll<HTMLElement>('[data-wn-action]'));
    const i = btns.indexOf(document.activeElement as HTMLElement);
    e.preventDefault();
    btns[(i + (e.shiftKey ? -1 : 1) + btns.length) % btns.length]?.focus();
  };

  if (shown) {
    return (
      <div ref={layerRef} className="tour-layer" data-dim={layout ? undefined : ''} data-placed={placed ? '' : undefined}>
        {layout && (
          <div className="tour-cut" style={{ left: layout.cut.left, top: layout.cut.top, width: layout.cut.width, height: layout.cut.height }} />
        )}
        <div
          ref={cardRef}
          role="dialog"
          aria-modal="true"
          aria-labelledby="wn-title"
          onKeyDown={trap}
          className={CARD_CLASS}
          style={{ width: SHOW_WIDTH, left: layout?.card.left ?? 0, top: layout?.card.top ?? 0, visibility: layout ? 'visible' : 'hidden' }}
        >
          <h2 id="wn-title" className="m-0 mb-1 text-[13px] font-bold">
            <span className="wn-tag" aria-hidden="true">NEW</span>
            {shown.title}
          </h2>
          <p className="m-0 text-[12.5px] leading-snug">{shown.text}</p>
          <div className="mt-3 flex justify-end">
            <Button variant="outline" size="xs" data-wn-action="back" onClick={backToList}>
              Back to list
            </Button>
          </div>
        </div>
      </div>
    );
  }

  let index = 0;
  return (
    <div ref={layerRef} className="tour-layer" data-dim="">
      <div
        ref={cardRef}
        role="dialog"
        aria-modal="true"
        aria-labelledby="wn-title"
        onKeyDown={trap}
        className={`wn-card ${CARD_CLASS}`}
        style={{ width: LIST_WIDTH }}
      >
        <h2 id="wn-title" className="m-0 mb-1 text-[13px] font-bold">
          <span className="wn-tag" aria-hidden="true">NEW</span>
          What&apos;s new in Hikae {releases[0]?.version}
        </h2>
        {releases.map((r) => (
          <section key={r.version}>
            {releases.length > 1 && <h3 className="wn-version">{r.version}</h3>}
            <ul className="wn-list">
              {r.changes.map((c) => {
                const i = index++;
                const canShow = !!c.target && tourTarget(c.target) !== null;
                return (
                  <li key={i} className="wn-row">
                    <span className="wn-text">
                      <strong>{c.title}.</strong> {c.text}
                    </span>
                    {canShow ? (
                      <Button variant="link" size="xs" className="h-auto p-0" data-wn-action="show" onClick={() => showMe(i)}>
                        Show me
                      </Button>
                    ) : (
                      c.where && <span className="wn-where">{c.where}</span>
                    )}
                  </li>
                );
              })}
            </ul>
            {r.fixes && <p className="wn-fixes">Also fixed: {r.fixes}</p>}
          </section>
        ))}
        <div className="mt-3 flex items-center gap-1.5">
          <span className="mr-auto text-xs text-muted-foreground">Esc closes</span>
          <Button size="xs" data-wn-action="done" onClick={close}>
            Got it
          </Button>
        </div>
      </div>
    </div>
  );
}
