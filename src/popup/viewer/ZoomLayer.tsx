import { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { imgUrl } from '../../api';
import { usePopupStore } from '../../store';
import type { ItemDetail, ItemSummary } from '../../types';
import { copyWithFeedback } from './copy';
import { hitBoxes, searchTerms } from './hits';
import { lineRange, nearestWord, rangeWords, wordAt } from './textModel';
import { keepFocus } from './ThumbStrip';
import { centeredView, clampPan, fitScale, zoomAt, ZOOM_STEP, type View } from './zoom';

export interface ZoomLayerProps {
  item: ItemSummary;
  /** Detail of `item` once loaded (carries `ocrWords`), else null. */
  detail: ItemDetail | null;
  /** The search query from when the viewer opened. */
  query: string;
}

const EPS = 1e-6;
/** A word's hit box grows by this many image pixels. */
const WORD_PAD = 4;
/** Screen pixels the pointer must travel before a press becomes a selection drag. */
const DRAG_THRESHOLD = 3;
const COPY_W = 88;
const COPY_H = 28;
const COPIED_MS = 1200;

function reducedMotion(): boolean {
  return typeof window.matchMedia === 'function' && window.matchMedia('(prefers-reduced-motion: reduce)').matches;
}

/**
 * The image area of the viewer: the image at "fit" (never above 100%), zoomable up to 800% with the
 * wheel, keys and double-click, draggable when zoomed, with search-hit boxes drawn over OCR words.
 */
export default function ZoomLayer({ item, detail, query }: ZoomLayerProps) {
  const stageRef = useRef<HTMLDivElement>(null);
  const [box, setBox] = useState({ w: 0, h: 0 });
  // Keyed by id, so a flip shows the loading state again until the new image arrives.
  const [loadedId, setLoadedId] = useState<number | null>(null);
  const [failedId, setFailedId] = useState<number | null>(null);
  const [natural, setNatural] = useState<{ id: number; w: number; h: number } | null>(null);
  // null = "fit" (follows the stage size); otherwise an explicit view.
  // Tagged with the item it belongs to, so a flip never paints the previous image's zoom.
  const [viewState, setViewState] = useState<{ id: number; view: View } | null>(null);
  const view = viewState?.id === item.id ? viewState.view : null;
  const setView = (v: View | null) => setViewState(v ? { id: item.id, view: v } : null);
  const [dragging, setDragging] = useState(false);
  const failed = failedId === item.id;
  const [overWord, setOverWord] = useState(false);
  // Shift turns a press into a pan, so the cursor follows it even while the mouse is still.
  const [shiftHeld, setShiftHeld] = useState(false);
  useEffect(() => {
    const sync = (e: KeyboardEvent) => setShiftHeld(e.shiftKey);
    window.addEventListener('keydown', sync);
    window.addEventListener('keyup', sync);
    return () => {
      window.removeEventListener('keydown', sync);
      window.removeEventListener('keyup', sync);
    };
  }, []);
  const [selecting, setSelecting] = useState(false);
  const [copyState, setCopyState] = useState<'idle' | 'copied' | 'failed'>('idle');
  const copyTimer = useRef<ReturnType<typeof setTimeout>>(undefined);
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
      clearTimeout(copyTimer.current);
    };
  }, []);

  const panelOpen = usePopupStore((s) => s.viewerPanelOpen);
  const text = usePopupStore((s) => s.viewerText);
  const selection = usePopupStore((s) => s.viewerSelection);
  const hoverLineId = usePopupStore((s) => s.viewerHoverLine);
  const selectWords = usePopupStore((s) => s.selectWords);
  const mine = text && text.itemId === item.id && text.words.length > 0 ? text : null;
  const canSelect = panelOpen && mine !== null;

  const img = useMemo(() => {
    if (item.imageSize) return { w: item.imageSize[0], h: item.imageSize[1] };
    if (natural?.id === item.id) return { w: natural.w, h: natural.h };
    return { w: 0, h: 0 };
  }, [item.id, item.imageSize, natural]);

  const fit = fitScale(img, box);
  // Clamped where it is derived, so what is painted, what toImage inverts and what a pan starts from agree
  // (a zoom or a stage resize can leave the stored view off-limits).
  const current: View = view ? clampPan(view, img, box) : centeredView(img, box, fit);

  // A flip starts at fit again.
  useLayoutEffect(() => setViewState(null), [item.id]);

  useLayoutEffect(() => {
    const el = stageRef.current;
    if (!el) return;
    const measure = () => {
      const r = el.getBoundingClientRect();
      setBox((b) => (b.w === r.width && b.h === r.height ? b : { w: r.width, h: r.height }));
    };
    measure();
    if (typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  // Applies a zoom to the current view; landing at (or below) fit goes back to the centred "fit".
  const zoomBy = (factor: number, at: { x: number; y: number }) => {
    const next = zoomAt(current, factor, at, fit);
    setView(next.scale <= fit + EPS ? null : next);
  };
  const centre = () => ({ x: box.w / 2, y: box.h / 2 });
  const localPoint = (e: { clientX: number; clientY: number }) => {
    const r = stageRef.current!.getBoundingClientRect();
    return { x: e.clientX - r.left, y: e.clientY - r.top };
  };

  // Zoom keys arrive through the store (the viewer's key handler owns the keyboard).
  const cmd = usePopupStore((s) => s.zoomCmd);
  const seenSeq = useRef(cmd?.seq ?? 0);
  useEffect(() => {
    if (!cmd || cmd.seq === seenSeq.current) return;
    seenSeq.current = cmd.seq;
    if (cmd.kind === 'fit') setView(null);
    else if (cmd.kind === 'actual') zoomBy(1 / current.scale, centre());
    else zoomBy(cmd.kind === 'in' ? ZOOM_STEP : 1 / ZOOM_STEP, centre());
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [cmd]);

  // One wheel step per animation frame.
  const wheelBusy = useRef(false);
  const onWheel = (e: React.WheelEvent) => {
    if (wheelBusy.current || e.deltaY === 0) return;
    wheelBusy.current = true;
    requestAnimationFrame(() => (wheelBusy.current = false));
    zoomBy(e.deltaY < 0 ? ZOOM_STEP : 1 / ZOOM_STEP, localPoint(e));
  };

  /** Stage point to image pixels, through the inverse of the view transform. */
  const toImage = (e: { clientX: number; clientY: number }) => {
    const p = localPoint(e);
    return { x: (p.x - current.tx) / current.scale, y: (p.y - current.ty) / current.scale };
  };

  const onDoubleClick = (e: React.MouseEvent) => {
    if (canSelect && mine) {
      const w = wordAt(mine.words, toImage(e), WORD_PAD);
      if (w !== null) {
        selectWords(lineRange(mine.model, w));
        return;
      }
    }
    if (current.scale <= fit + EPS) zoomBy(1 / current.scale, localPoint(e));
    else setView(null);
  };

  const drag = useRef<
    | { kind: 'pan'; x: number; y: number; view: View }
    | { kind: 'select'; anchor: number; x: number; y: number; moved: boolean }
    | null
  >(null);
  const onPointerDown = (e: React.PointerEvent) => {
    if (e.button !== 0) return;
    if (canSelect && mine && !e.shiftKey) {
      const w = wordAt(mine.words, toImage(e), WORD_PAD);
      if (w !== null) {
        drag.current = { kind: 'select', anchor: w, x: e.clientX, y: e.clientY, moved: false };
        e.currentTarget.setPointerCapture?.(e.pointerId);
        return;
      }
      selectWords(null);
    }
    if (current.scale <= fit + EPS) return;
    drag.current = { kind: 'pan', x: e.clientX, y: e.clientY, view: current };
    e.currentTarget.setPointerCapture?.(e.pointerId);
    setDragging(true);
  };
  const onPointerMove = (e: React.PointerEvent) => {
    const d = drag.current;
    if (!d) {
      setShiftHeld(e.shiftKey);
      setOverWord(canSelect && mine !== null && wordAt(mine.words, toImage(e), WORD_PAD) !== null);
      return;
    }
    if (d.kind === 'pan') {
      setView(
        clampPan({ ...d.view, tx: d.view.tx + e.clientX - d.x, ty: d.view.ty + e.clientY - d.y }, img, box),
      );
      return;
    }
    // The image changed under the drag (a flip): drop it.
    if (!mine || usePopupStore.getState().viewerItemId !== item.id) {
      drag.current = null;
      setSelecting(false);
      return;
    }
    if (!d.moved && Math.hypot(e.clientX - d.x, e.clientY - d.y) < DRAG_THRESHOLD) return;
    if (!d.moved) {
      d.moved = true;
      setSelecting(true);
    }
    const p = toImage(e);
    const focus = wordAt(mine.words, p, WORD_PAD) ?? nearestWord(mine.words, p);
    if (focus !== null) selectWords({ anchor: d.anchor, focus });
  };
  const endDrag = (released: boolean) => {
    const d = drag.current;
    // A press on a word that never moved is a click: it clears the selection (a cancelled press is not one).
    if (released && d?.kind === 'select' && !d.moved) selectWords(null);
    drag.current = null;
    setDragging(false);
    setSelecting(false);
  };
  // A flip abandons a selection drag; a pan in progress carries on, as it always did.
  useEffect(() => {
    if (drag.current?.kind === 'select') {
      drag.current = null;
      setDragging(false);
    }
    setSelecting(false);
  }, [item.id]);

  const onCopy = async () => {
    const t = usePopupStore.getState().selectedText();
    if (!t) return;
    const r = await copyWithFeedback(t);
    if (!mounted.current) return;
    setCopyState(r === 'copied' ? 'copied' : 'failed');
    clearTimeout(copyTimer.current);
    copyTimer.current = setTimeout(() => setCopyState('idle'), COPIED_MS);
  };

  const selected = useMemo(
    () => (mine && selection && selection.itemId === item.id && panelOpen ? rangeWords(mine.model, selection) : []),
    [mine, selection, item.id, panelOpen],
  );
  const hoverBox = panelOpen && mine ? (mine.model.lines[hoverLineId ?? -1]?.box ?? null) : null;
  let copyPos: { left: number; top: number } | null = null;
  if (selected.length > 0 && !selecting && mine) {
    const last = mine.words[selected[selected.length - 1]];
    const sx = current.tx + (last.x + last.w) * current.scale;
    const sy = current.ty + (last.y + last.h) * current.scale + 6;
    copyPos = {
      left: Math.max(4, Math.min(sx - COPY_W, box.w - COPY_W - 4)),
      top: Math.max(4, Math.min(sy, box.h - COPY_H - 4)),
    };
  }

  const hits = useMemo(() => hitBoxes(detail?.ocrWords ?? null, searchTerms(query)), [detail, query]);
  const instant = reducedMotion();
  const ready = img.w > 0 && box.w > 0;

  return (
    <div
      ref={stageRef}
      className="viewer-stage"
      style={{
        cursor:
          canSelect && ((overWord && !shiftHeld) || selecting)
            ? 'text'
            : current.scale > fit + EPS
              ? dragging
                ? 'grabbing'
                : 'grab'
              : undefined,
      }}
      onWheel={onWheel}
      onDoubleClick={onDoubleClick}
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onPointerUp={() => endDrag(true)}
      onPointerCancel={() => endDrag(false)}
    >
      <div
        data-testid="zoom-layer"
        className={dragging ? 'viewer-layer dragging' : 'viewer-layer'}
        style={{
          width: img.w,
          height: img.h,
          visibility: ready ? 'visible' : 'hidden',
          transform: `translate(${current.tx}px, ${current.ty}px) scale(${current.scale})`,
          transition: instant ? 'none' : undefined,
        }}
      >
        <img
          key={item.id}
          className="viewer-image"
          src={imgUrl('full', item.id)}
          alt=""
          draggable={false}
          onLoad={(e) => {
            setLoadedId(item.id);
            const { naturalWidth: w, naturalHeight: h } = e.currentTarget;
            if (w > 0) setNatural({ id: item.id, w, h });
          }}
          onError={() => setFailedId(item.id)}
        />
        {hits.map((b, i) => (
          <div
            key={i}
            className="viewer-hit"
            style={{ left: b.x, top: b.y, width: b.w, height: b.h, outlineWidth: 2 / current.scale }}
          />
        ))}
        {selected.map((wi) => {
          const b = mine!.words[wi];
          return <div key={wi} className="viewer-sel" style={{ left: b.x, top: b.y, width: b.w, height: b.h }} />;
        })}
        {hoverBox && (
          <div
            className="viewer-line-hover"
            style={{
              left: hoverBox.x,
              top: hoverBox.y,
              width: hoverBox.w,
              height: hoverBox.h,
              outlineWidth: 1.5 / current.scale,
            }}
          />
        )}
      </div>
      {copyPos && (
        <button
          type="button"
          className="viewer-copy"
          style={copyPos}
          onMouseDown={keepFocus}
          onPointerDown={(e) => e.stopPropagation()}
          onDoubleClick={(e) => e.stopPropagation()}
          onClick={() => void onCopy()}
        >
          {copyState === 'copied' ? 'Copied' : copyState === 'failed' ? 'Couldn’t copy' : 'Copy'}
        </button>
      )}
      {loadedId !== item.id && !failed && (
        <div className="viewer-note" role="status">
          Loading…
        </div>
      )}
      {failed && <div className="viewer-note">This image can’t be shown.</div>}
    </div>
  );
}
