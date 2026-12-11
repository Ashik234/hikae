import { useEffect, useMemo, useRef, useState } from 'react';
import { copyOcrText, imgUrl, itemDetail } from '../../api';
import { relativeTime } from '../../lib/time';
import { nextImageId, usePopupStore } from '../../store';
import type { ItemDetail, ItemSummary } from '../../types';
import { DownloadIcon } from '../icons';
import QrLine from '../QrLine';
import { saveImage } from '../menuActions';
import ThumbStrip, { keepFocus } from './ThumbStrip';
import { highlightSegments, searchTerms } from './hits';
import ZoomLayer from './ZoomLayer';
import { copyWithFeedback, errorKind } from './copy';
import { buildTextModel, linesRange, rangeWords } from './textModel';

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
      {detail?.qr && (
        <button
          type="button"
          className="viewer-button"
          title="QR code found: show its text"
          onMouseDown={keepFocus}
          onClick={() => !panelOpen && onTogglePanel()}
        >
          QR
        </button>
      )}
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
        aria-label="Save to Downloads"
        title="Save to Downloads"
        onMouseDown={keepFocus}
        onClick={() => void saveImage(item.id)}
      >
        <DownloadIcon />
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

const COPIED_MS = 1200;
type CopyKey = 'selection' | 'all' | `line-${number}`;

function OcrPanel({ item, detail, query }: { item: ItemSummary; detail: ItemDetail | null; query: string }) {
  const vt = usePopupStore((s) => (s.viewerText?.itemId === item.id ? s.viewerText : null));
  const sel = usePopupStore((s) => (s.viewerSelection?.itemId === item.id ? s.viewerSelection : null));
  const selectWords = usePopupStore((s) => s.selectWords);
  const hoverLine = usePopupStore((s) => s.hoverLine);
  const [fb, setFb] = useState<{ key: CopyKey; state: 'copied' | 'failed' } | null>(null);
  const [activeId, setActiveId] = useState(0);
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
      clearTimeout(timer.current);
    };
  }, []);
  // The hover outline belongs to the rows; leaving the panel clears it.
  useEffect(() => () => usePopupStore.getState().hoverLine(null), []);

  const flash = (key: CopyKey, state: 'copied' | 'failed') => {
    if (!mounted.current) return;
    setFb({ key, state });
    clearTimeout(timer.current);
    timer.current = setTimeout(() => setFb(null), COPIED_MS);
  };
  const copy = async (key: CopyKey, text: string) => {
    const r = await copyWithFeedback(text);
    flash(key, r);
  };
  const label = (key: CopyKey, idle: string) =>
    fb?.key !== key ? idle : fb.state === 'copied' ? 'Copied' : 'Couldn’t copy';
  // The image's QR codes head the panel, above its text.
  const qrLine = detail?.qr ? <QrLine itemId={item.id} qr={detail.qr} /> : null;

  if (!detail?.ocrText?.trim()) {
    return (
      <section className="viewer-ocr" aria-label="Text in image">
        {qrLine}
        <p className="viewer-ocr-empty">{detail?.ocrStatus ? 'No text found in this image.' : 'Reading text…'}</p>
      </section>
    );
  }
  if (!vt) {
    return (
      <section className="viewer-ocr" aria-label="Text in image">
        {qrLine}
        <p className="viewer-ocr-empty">Reading text…</p>
      </section>
    );
  }

  const { model } = vt;
  const canSelect = model.order.length > 0;
  const selectedLines = new Set<number>();
  if (sel) for (const w of rangeWords(model, sel)) selectedLines.add(model.lineOfWord[w]);
  const terms = searchTerms(query);

  const onRowClick = (lineId: number, shift: boolean) => {
    if (!canSelect) return;
    if (shift && sel) {
      const from = model.lineOfWord[sel.anchor];
      if (from !== undefined) {
        const r = linesRange(model, from, lineId);
        selectWords(lineId < from ? { anchor: r.focus, focus: r.anchor } : r);
        return;
      }
    }
    selectWords(linesRange(model, lineId, lineId));
  };

  const lineIds = model.paragraphs.flat();
  const active = lineIds.includes(activeId) ? activeId : (lineIds[0] ?? 0);
  const rowId = (id: number) => `viewer-line-${id}`;
  const moveActive = (delta: number | 'first' | 'last') => {
    const at = lineIds.indexOf(active);
    const to = delta === 'first' ? 0 : delta === 'last' ? lineIds.length - 1 : at + delta;
    const next = lineIds[Math.min(lineIds.length - 1, Math.max(0, to))];
    if (next === undefined) return;
    setActiveId(next);
    document.getElementById(rowId(next))?.scrollIntoView?.({ block: 'nearest' });
  };
  // Keys the list uses stop here, so the viewer's own handler (flip, paste, close) never sees them.
  const onListKey = (e: React.KeyboardEvent) => {
    if (e.target !== e.currentTarget) return;
    if (e.ctrlKey || e.altKey || e.metaKey || e.nativeEvent.isComposing) return;
    switch (e.key) {
      case 'ArrowDown':
      case 'ArrowUp':
        e.preventDefault();
        e.stopPropagation();
        moveActive(e.key === 'ArrowDown' ? 1 : -1);
        break;
      case 'Home':
      case 'End':
        e.preventDefault();
        e.stopPropagation();
        moveActive(e.key === 'Home' ? 'first' : 'last');
        break;
      case 'Enter':
      case ' ':
        e.preventDefault();
        e.stopPropagation();
        if (!e.repeat) onRowClick(active, e.shiftKey);
        break;
    }
  };

  return (
    <section className="viewer-ocr" aria-label="Text in image">
      {qrLine}
      <div
        className="viewer-ocr-text"
        role="listbox"
        aria-label="Lines of text"
        aria-multiselectable="true"
        tabIndex={0}
        aria-activedescendant={rowId(active)}
        onKeyDown={onListKey}
      >
        {model.paragraphs.map((para, pi) => (
          <div key={pi} className="viewer-para" role="presentation">
            {para.map((id) => {
              const line = model.lines[id];
              const key: CopyKey = `line-${id}`;
              return (
                <div
                  key={id}
                  role="presentation"
                  className={`viewer-row${selectedLines.has(id) ? ' selected' : ''}${id === active ? ' active' : ''}`}
                  onMouseDown={keepFocus}
                  onMouseEnter={() => canSelect && hoverLine(id)}
                  onMouseLeave={() => canSelect && hoverLine(null)}
                  onClick={(e) => {
                    setActiveId(id);
                    onRowClick(id, e.shiftKey);
                  }}
                >
                  <span
                    id={rowId(id)}
                    role="option"
                    aria-selected={selectedLines.has(id)}
                    className="viewer-row-text"
                  >
                    {highlightSegments(line.text, terms).map((seg, i) =>
                      seg.hit ? <mark key={i}>{seg.text}</mark> : seg.text,
                    )}
                  </span>
                  <button
                    type="button"
                    className="viewer-row-copy"
                    aria-label="Copy line"
                    tabIndex={-1}
                    onMouseDown={keepFocus}
                    onKeyDown={(e) => {
                      if (e.key !== 'Enter' && e.key !== ' ') return;
                      e.preventDefault();
                      e.stopPropagation();
                      if (!e.repeat) void copy(key, line.text);
                    }}
                    onClick={(e) => {
                      e.stopPropagation();
                      void copy(key, line.text);
                    }}
                  >
                    {label(key, '⧉')}
                  </button>
                </div>
              );
            })}
          </div>
        ))}
      </div>
      <div className="viewer-ocr-actions">
        {canSelect && (
          <button
            type="button"
            disabled={!sel}
            onMouseDown={keepFocus}
            onClick={() => {
              const t = usePopupStore.getState().selectedText();
              if (t) void copy('selection', t);
            }}
          >
            {label('selection', 'Copy selection')}
          </button>
        )}
        <button
          type="button"
          onMouseDown={keepFocus}
          onClick={() => {
            void copyOcrText(item.id).then(
              () => flash('all', 'copied'),
              (err) => {
                console.warn('copy failed', errorKind(err));
                flash('all', 'failed');
              },
            );
          }}
        >
          {label('all', 'Copy all')}
        </button>
      </div>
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
