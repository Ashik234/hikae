import { useEffect, useMemo, useState } from 'react';
import { copyOcrText, imgUrl, itemDetail } from '../../api';
import { relativeTime } from '../../lib/time';
import { nextImageId, usePopupStore } from '../../store';
import type { ItemDetail, ItemSummary } from '../../types';
import ThumbStrip, { keepFocus } from './ThumbStrip';
import { highlightSegments, searchTerms } from './hits';
import ZoomLayer from './ZoomLayer';
import { buildTextModel } from './textModel';

/** `1887437` → `1.8 MB`. */
export function formatBytes(n: number): string {
  if (n < 1024) return `${n} B`;
  const kb = n / 1024;
  if (kb < 1024) return `${kb < 10 ? kb.toFixed(1) : Math.round(kb)} KB`;
  const mb = kb / 1024;
  return `${mb < 10 ? mb.toFixed(1) : Math.round(mb)} MB`;
}

/** OCR status worth showing; "ok" and not-yet-loaded show nothing. */
function ocrNote(detail: ItemDetail | null): string | null {
  if (!detail) return null;
  if (detail.ocrStatus === null) return 'reading text…';
  if (detail.ocrStatus !== 'ok') return 'text not read';
  return null;
}

function InfoLine(props: {
  item: ItemSummary;
  detail: ItemDetail | null;
  panelOpen: boolean;
  onTogglePanel(): void;
}) {
  const { item, detail, panelOpen, onTogglePanel } = props;
  const closeViewer = usePopupStore((s) => s.closeViewer);
  const parts = [
    item.imageSize && `${item.imageSize[0]} × ${item.imageSize[1]}`,
    item.byteSize > 0 && formatBytes(item.byteSize),
    item.sourceApp,
    relativeTime(item.lastCopiedAt),
    ocrNote(detail),
  ].filter(Boolean);
  return (
    <header className="viewer-info" role="region" aria-label="Image info">
      <span className="viewer-info-text">{parts.join(' · ')}</span>
      <button
        type="button"
        className="viewer-button"
        aria-label={panelOpen ? 'Hide text' : 'Show text'}
        aria-pressed={panelOpen}
        onMouseDown={keepFocus}
        onClick={onTogglePanel}
      >
        <kbd>T</kbd> text
      </button>
      <button
        type="button"
        className="viewer-button"
        aria-label="Close viewer"
        onMouseDown={keepFocus}
        onClick={closeViewer}
      >
        ✕
      </button>
    </header>
  );
}

function OcrPanel({ item, detail, query }: { item: ItemSummary; detail: ItemDetail | null; query: string }) {
  return (
    <section className="viewer-ocr" aria-label="Text in image">
      {detail?.ocrText ? (
        <>
          <pre>
            {highlightSegments(detail.ocrText, searchTerms(query)).map((seg, i) =>
              seg.hit ? <mark key={i}>{seg.text}</mark> : seg.text,
            )}
          </pre>
          <button type="button" onMouseDown={keepFocus} onClick={() => void copyOcrText(item.id)}>
            Copy text
          </button>
        </>
      ) : (
        <p className="viewer-ocr-empty">{detail?.ocrStatus ? 'No text found in this image.' : 'Reading text…'}</p>
      )}
    </section>
  );
}

function ViewerFooter() {
  const panelOpen = usePopupStore((s) => s.viewerPanelOpen);
  return (
    <footer className="footer" aria-label="Keyboard shortcuts">
      <span>
        <kbd>↵</kbd> paste
      </span>
      <span>
        <kbd>⇧</kbd>
        <kbd>↵</kbd> paste text
      </span>
      <span>
        <kbd>←</kbd>
        <kbd>→</kbd> next
      </span>
      <span>
        <kbd>T</kbd> text
      </span>
      {panelOpen && (
        <>
          <span>drag text to select</span>
          <span>
            <kbd>Shift</kbd> drag move
          </span>
          <span>
            <kbd>Ctrl</kbd> <kbd>C</kbd> copy
          </span>
        </>
      )}
      <span>
        <kbd>Esc</kbd> back
      </span>
    </footer>
  );
}

/** Large view of the image the list had selected; replaces the list while open. */
export default function ImageViewer() {
  const id = usePopupStore((s) => s.viewerItemId);
  const items = usePopupStore((s) => s.items);
  const query = usePopupStore((s) => s.query);
  const [detail, setDetail] = useState<ItemDetail | null>(null);
  const panelOpen = usePopupStore((s) => s.viewerPanelOpen);
  const togglePanel = usePopupStore((s) => s.toggleViewerPanel);
  const item = items.find((i) => i.id === id);

  useEffect(() => {
    setDetail(null);
    if (id === null) return;
    let stale = false;
    itemDetail(id)
      .then((d) => !stale && setDetail(d))
      .catch((err) => console.warn('item detail failed', err));
    return () => {
      stale = true;
    };
  }, [id]);

  // Warm the cache for the neighbours, so flipping paints at once.
  useEffect(() => {
    if (id === null) return;
    for (const delta of [-1, 1] as const) {
      const next = nextImageId(items, id, delta);
      if (next !== null) new Image().src = imgUrl('full', next);
    }
  }, [id, items]);

  const current = detail && detail.summary.id === id ? detail : null;
  const setViewerText = usePopupStore((s) => s.setViewerText);
  const model = useMemo(
    () => (current ? buildTextModel(current.ocrText ?? '', current.ocrWords ?? []) : null),
    [current],
  );
  useEffect(() => {
    if (current && model) setViewerText(current.summary.id, model, current.ocrWords ?? []);
  }, [current, model, setViewerText]);

  if (!item) return null;
  return (
    <div className="viewer" role="dialog" aria-label="Image viewer">
      <InfoLine
        item={item}
        detail={current}
        panelOpen={panelOpen}
        onTogglePanel={togglePanel}
      />
      <div className="viewer-main">
        <ZoomLayer item={item} detail={current} query={query} />
        {panelOpen && <OcrPanel item={item} detail={current} query={query} />}
      </div>
      <ThumbStrip items={items} currentId={item.id} />
      <ViewerFooter />
    </div>
  );
}
