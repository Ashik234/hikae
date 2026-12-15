import { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import Hint from '@/components/Hint';
import { Button } from '@/components/ui/button';
import { copyOcrText, imgUrl, itemDetail, qrSvg } from '../api';
import { contrastRatio, parseColor, ratioText, swatchColor, toHex, toHsl, toRgb, wcagBadge, type Rgba } from '../lib/color';
import { isSnippetItem } from '../lib/boards';
import { highlightCode, withinHighlightLimits } from '../lib/highlight';
import { placeholderSegments } from '../lib/placeholders';
import { reflowJson } from '../lib/json';
import { usePopupStore } from '../store';
import type { ItemDetail, ItemKind, ItemSummary } from '../types';
import { fileLabel } from './cards/FileCard';
import QrLine from './QrLine';
import { SECRET_LABELS, SECRET_MASK } from './secret';
import '../styles/preview.css';

const QR_KINDS: ItemKind[] = ['text', 'link', 'color', 'json', 'code'];
const QR_MIN_MODULE_PX = 4;
const QR_TOO_LONG = 'Too long for a QR code';

/** True when the item can show a QR code: a text kind, and not a secret that is still masked. */
export function qrEligible(item: ItemSummary, revealedId: number | null): boolean {
  return QR_KINDS.includes(item.kind) && (!item.secret || revealedId === item.id);
}

/** The module count from an SVG's viewBox side (the backend renders one unit per module). */
function moduleCount(svg: string): number {
  const m = /viewBox="0 0 (\d+) \d+"/.exec(svg);
  return m ? Number(m[1]) : 0;
}

/** The item's text as a QR code: dark modules on white in every theme, whole pixels per module. */
function QrView({ id }: { id: number }) {
  const [state, setState] = useState<{ svg: string } | { error: string } | null>(null);
  const area = useRef<HTMLDivElement>(null);
  const [box, setBox] = useState(0);

  useEffect(() => {
    setState(null);
    let stale = false;
    qrSvg(id)
      .then((svg) => !stale && setState({ svg }))
      .catch((err) => {
        if (stale) return;
        setState({ error: err === 'too long' ? QR_TOO_LONG : "Couldn't make a QR code" });
      });
    return () => {
      stale = true;
    };
  }, [id]);

  useLayoutEffect(() => {
    const el = area.current;
    if (!el) return;
    const measure = () => setBox(Math.min(el.clientWidth, el.clientHeight));
    measure();
    if (typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  let body = null;
  if (state && 'error' in state) body = <div className="preview-qr-error">{state.error}</div>;
  else if (state) {
    const modules = moduleCount(state.svg);
    const side = modules * Math.max(QR_MIN_MODULE_PX, modules > 0 ? Math.floor(box / modules) : 0);
    body = (
      <img
        className="preview-qr-img"
        alt="QR code"
        draggable={false}
        width={side}
        height={side}
        src={'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(state.svg)}
      />
    );
  }
  return (
    <div className="preview-qr" ref={area}>
      {body}
    </div>
  );
}

function QrToggle({ shown }: { shown: boolean }) {
  return (
    <Hint label="Show as a QR code" keys={['Ctrl', 'Q']} side="top">
      <Button
        type="button"
        variant="outline"
        size="sm"
        className={`h-6 px-2.5 text-xs${shown ? ' bg-primary/15 border-primary/60' : ''}`}
        aria-pressed={shown}
        onMouseDown={(e) => e.preventDefault()}
        onClick={() => usePopupStore.getState().toggleQr()}
      >
        {shown ? 'Text' : 'QR'}
      </Button>
    </Hint>
  );
}

function CodeBlock({ kind, text }: { kind: ItemKind; text: string }) {
  // Only code/json are highlighted, only under the size caps, and only re-run when kind or text change.
  const out = useMemo(() => {
    if ((kind !== 'code' && kind !== 'json') || !withinHighlightLimits(text)) return null;
    let source = text;
    if (kind === 'json') {
      // Invalid JSON, or a re-flow that outgrows the caps, shows the raw text.
      const f = reflowJson(text, 2);
      if (f === null || !withinHighlightLimits(f)) return null;
      source = f;
    }
    // highlightCode returns HTML-escaped text with hljs-* spans only, so injecting it is safe.
    // Never pass anything else to dangerouslySetInnerHTML.
    const r = highlightCode(source);
    return { html: r.html, label: kind === 'code' ? r.label : null };
  }, [kind, text]);
  if (out === null) return <pre className="preview-code">{text}</pre>;
  return (
    <>
      {out.label && <div className="preview-lang">{out.label}</div>}
      <pre className="preview-code" dangerouslySetInnerHTML={{ __html: out.html }} />
    </>
  );
}

function ContrastLine({ c, bg, name }: { c: Rgba; bg: 'white' | 'black'; name: string }) {
  const ratio = contrastRatio(c, bg);
  const badge = wcagBadge(ratio);
  return (
    <div className="preview-contrast-line">
      <span>{name}</span>
      <span>{ratioText(ratio)}:1</span>
      <span className={`preview-badge${badge === 'Fail' ? ' fail' : ''}`}>{badge}</span>
    </div>
  );
}

function ColorPreview({ item }: { item: ItemSummary }) {
  const raw = item.preview.trim();
  const c = parseColor(raw);
  return (
    <div className="preview-color">
      <span className="preview-swatch" style={{ background: swatchColor(item.color) }} />
      {c ? (
        <>
          <div className="preview-color-values">
            <span>{toHex(c)}</span>
            <span>{toRgb(c)}</span>
            <span>{toHsl(c)}</span>
          </div>
          <div className="preview-contrast">
            <ContrastLine c={c} bg="white" name="White" />
            <ContrastLine c={c} bg="black" name="Black" />
          </div>
        </>
      ) : (
        <span className="preview-color-value">{raw}</span>
      )}
    </div>
  );
}

function FilePreview({ item, detail }: { item: ItemSummary; detail: ItemDetail | null }) {
  const f = item.files;
  if (!detail?.files) return <div className="preview-file-name">{f ? fileLabel(f) : ''}</div>;
  return (
    <div className="preview-files">
      {detail.files.map((e, i) => (
        <div className="preview-file" key={`${i}-${e.path}`}>
          <span className="preview-file-name">{e.name}</span>
          <span className="preview-file-folder">{e.folder}</span>
          {!e.exists && <span className="preview-file-missing">missing</span>}
        </div>
      ))}
      {f && f.dropped > 0 && <div className="preview-file-more">{`+${f.dropped} more not kept`}</div>}
    </div>
  );
}

function PreviewBody({ item, detail, snippet }: { item: ItemSummary; detail: ItemDetail | null; snippet: boolean }) {
  const text = detail?.text ?? item.preview;
  const showOriginal = usePopupStore((s) => s.originalShownId === item.id);
  switch (item.kind) {
    case 'image':
      return (
        <>
          <img className="preview-image" src={imgUrl('full', item.id)} alt="" draggable={false} />
          {detail?.qr && <QrLine itemId={item.id} qr={detail.qr} />}
          {detail?.ocrText && (
            <div className="preview-ocr">
              <pre>{detail.ocrText}</pre>
              <Button type="button" variant="outline" size="sm" className="h-6 px-2.5 text-xs" onClick={() => void copyOcrText(item.id)}>
                Copy text
              </Button>
            </div>
          )}
        </>
      );
    case 'link':
      return (
        <div className="preview-link">
          {item.hasFavicon && <img className="favicon" src={imgUrl('favicon', item.id)} alt="" />}
          <div className="preview-link-title">{item.title ?? item.domain ?? item.preview}</div>
          <div className="preview-link-url">{showOriginal && item.original ? item.original : item.preview.trim()}</div>
          {item.original !== null && item.cleaned !== null && (
            <div className="preview-cleaned">
              Cleaned {item.cleaned} {item.cleaned === 1 ? 'tracker' : 'trackers'} ·{' '}
              <button
                type="button"
                className="preview-cleaned-toggle"
                onMouseDown={(e) => e.preventDefault()}
                onClick={() => usePopupStore.setState({ originalShownId: showOriginal ? null : item.id })}
              >
                {showOriginal ? 'Show clean link' : 'Show original'}
              </button>
            </div>
          )}
        </div>
      );
    case 'file':
      return <FilePreview item={item} detail={detail} />;
    case 'color':
      return <ColorPreview item={item} />;
    default:
      return snippet ? <SnippetText text={text} /> : <CodeBlock kind={item.kind} text={text} />;
  }
}

/** A snippet's text as typed (never syntax-highlighted), with its placeholders marked. */
function SnippetText({ text }: { text: string }) {
  const segments = useMemo(() => placeholderSegments(text), [text]);
  return (
    <pre className="preview-code">
      {segments.map((s, i) =>
        s.placeholder ? (
          <mark className="placeholder" key={i}>
            {s.text}
          </mark>
        ) : (
          s.text
        ),
      )}
    </pre>
  );
}

/** "Copied 3 times" under the preview; nothing for an item copied once. */
function CopyInfo({ item }: { item: ItemSummary }) {
  if (item.copyCount <= 1) return null;
  return <div className="preview-info">{`Copied ${item.copyCount} times`}</div>;
}

/** Quick Look style overlay for the selected item. */
export default function Preview() {
  const open = usePopupStore((s) => s.previewOpen);
  const item = usePopupStore((s) => s.items[s.selected]);
  const [detail, setDetail] = useState<ItemDetail | null>(null);
  const id = item?.id;
  const isSecret = !!item?.secret;
  const revealed = usePopupStore((s) => id !== undefined && s.revealedId === id);
  const masked = isSecret && !revealed;
  const qrShown = usePopupStore((s) => s.qrShown) && !!item && qrEligible(item, revealed ? id! : null);
  const boards = usePopupStore((s) => s.boards);
  const snippet = !!item && !isSecret && isSnippetItem(item, boards);
  const prevId = useRef(id);

  // A reveal lasts only for this item while the preview is open.
  useEffect(() => {
    if (usePopupStore.getState().revealedId !== id || !open) usePopupStore.setState({ revealedId: null });
    if (usePopupStore.getState().originalShownId !== id || !open) usePopupStore.setState({ originalShownId: null });
    // The QR view ends with the preview or when the selection moves.
    if (!open || prevId.current !== id) usePopupStore.setState({ qrShown: false });
    prevId.current = id;
  }, [id, open]);

  useEffect(() => {
    setDetail(null);
    // A masked secret's text is not even fetched.
    if (!open || id === undefined || masked) return;
    let stale = false;
    itemDetail(id)
      .then((d) => !stale && setDetail(d))
      .catch((err) => console.warn('item detail failed', err));
    return () => {
      stale = true;
    };
  }, [open, id, masked]);

  if (!open || !item) return null;
  if (isSecret) {
    const text = detail?.summary.id === item.id ? (detail.text ?? item.preview) : item.preview;
    return (
      <div className="preview" role="dialog" aria-label="Preview">
        <div className="preview-secret-bar">
          <span className="preview-secret-label">{SECRET_LABELS[item.secret!]}</span>
          {revealed && <QrToggle shown={qrShown} />}
          <Button
            type="button"
            variant="outline"
            size="sm"
            className="h-6 px-2.5 text-xs"
            onMouseDown={(e) => e.preventDefault()}
            // Hide ends the QR too, so the next Show starts with the text.
            onClick={() => usePopupStore.setState(revealed ? { revealedId: null, qrShown: false } : { revealedId: item.id })}
          >
            {revealed ? 'Hide' : 'Show'}
          </Button>
        </div>
        {revealed && qrShown ? (
          <QrView id={item.id} />
        ) : revealed ? (
          <CodeBlock kind="text" text={text} />
        ) : (
          <pre className="preview-code">{SECRET_MASK}</pre>
        )}
        <CopyInfo item={item} />
      </div>
    );
  }
  return (
    <div className="preview" role="dialog" aria-label="Preview">
      {qrShown ? (
        <QrView id={item.id} />
      ) : (
        <PreviewBody item={item} detail={detail?.summary.id === item.id ? detail : null} snippet={snippet} />
      )}
      {qrEligible(item, null) && <QrToggle shown={qrShown} />}
      {snippet && !qrShown && <div className="preview-info">Placeholders fill when pasted</div>}
      <CopyInfo item={item} />
    </div>
  );
}
