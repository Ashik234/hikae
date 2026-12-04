import { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { imgUrl } from '../../api';
import { usePopupStore } from '../../store';
import type { ItemDetail, ItemSummary } from '../../types';
import { hitBoxes, searchTerms } from './hits';
import { centeredView, fitScale, zoomAt, ZOOM_STEP, type View } from './zoom';

export interface ZoomLayerProps {
  item: ItemSummary;
  /** Detail of `item` once loaded (carries `ocrWords`), else null. */
  detail: ItemDetail | null;
  /** The search query from when the viewer opened. */
  query: string;
}

const EPS = 1e-6;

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
  const [view, setView] = useState<View | null>(null);
  const [dragging, setDragging] = useState(false);
  const failed = failedId === item.id;

  const img = useMemo(() => {
    if (item.imageSize) return { w: item.imageSize[0], h: item.imageSize[1] };
    if (natural?.id === item.id) return { w: natural.w, h: natural.h };
    return { w: 0, h: 0 };
  }, [item.id, item.imageSize, natural]);

  const fit = fitScale(img, box);
  const current: View = view ?? centeredView(img, box, fit);

  // A flip starts at fit again.
  useEffect(() => setView(null), [item.id]);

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

  const onDoubleClick = (e: React.MouseEvent) => {
    if (current.scale <= fit + EPS) zoomBy(1 / current.scale, localPoint(e));
    else setView(null);
  };

  const drag = useRef<{ x: number; y: number; view: View } | null>(null);
  const onPointerDown = (e: React.PointerEvent) => {
    if (e.button !== 0 || current.scale <= fit + EPS) return;
    drag.current = { x: e.clientX, y: e.clientY, view: current };
    e.currentTarget.setPointerCapture?.(e.pointerId);
    setDragging(true);
  };
  const onPointerMove = (e: React.PointerEvent) => {
    const d = drag.current;
    if (!d) return;
    setView({ ...d.view, tx: d.view.tx + e.clientX - d.x, ty: d.view.ty + e.clientY - d.y });
  };
  const endDrag = () => {
    drag.current = null;
    setDragging(false);
  };

  const hits = useMemo(() => hitBoxes(detail?.ocrWords ?? null, searchTerms(query)), [detail, query]);
  const instant = reducedMotion();
  const ready = img.w > 0 && box.w > 0;

  return (
    <div
      ref={stageRef}
      className="viewer-stage"
      style={{ cursor: current.scale > fit + EPS ? (dragging ? 'grabbing' : 'grab') : undefined }}
      onWheel={onWheel}
      onDoubleClick={onDoubleClick}
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onPointerUp={endDrag}
      onPointerCancel={endDrag}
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
      </div>
      {loadedId !== item.id && !failed && (
        <div className="viewer-note" role="status">
          Loading…
        </div>
      )}
      {failed && <div className="viewer-note">This image can’t be shown.</div>}
    </div>
  );
}
