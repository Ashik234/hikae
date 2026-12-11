import { useEffect, useMemo, useState } from 'react';
import { copyOcrText, imgUrl, itemDetail } from '../api';
import { contrastRatio, parseColor, ratioText, swatchColor, toHex, toHsl, toRgb, wcagBadge, type Rgba } from '../lib/color';
import { highlightCode, withinHighlightLimits } from '../lib/highlight';
import { reflowJson } from '../lib/json';
import { usePopupStore } from '../store';
import type { ItemDetail, ItemKind, ItemSummary } from '../types';
import { fileLabel } from './cards/FileCard';
import { SECRET_LABELS, SECRET_MASK } from './secret';
import '../styles/preview.css';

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

function PreviewBody({ item, detail }: { item: ItemSummary; detail: ItemDetail | null }) {
  const text = detail?.text ?? item.preview;
  const showOriginal = usePopupStore((s) => s.originalShownId === item.id);
  switch (item.kind) {
    case 'image':
      return (
        <>
          <img className="preview-image" src={imgUrl('full', item.id)} alt="" draggable={false} />
          {detail?.ocrText && (
            <div className="preview-ocr">
              <pre>{detail.ocrText}</pre>
              <button type="button" onClick={() => void copyOcrText(item.id)}>
                Copy text
              </button>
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
      return <CodeBlock kind={item.kind} text={text} />;
  }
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

  // A reveal lasts only for this item while the preview is open.
  useEffect(() => {
    if (usePopupStore.getState().revealedId !== id || !open) usePopupStore.setState({ revealedId: null });
    if (usePopupStore.getState().originalShownId !== id || !open) usePopupStore.setState({ originalShownId: null });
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
          <button
            type="button"
            className="preview-secret-toggle"
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => usePopupStore.setState({ revealedId: revealed ? null : item.id })}
          >
            {revealed ? 'Hide' : 'Show'}
          </button>
        </div>
        {revealed ? <CodeBlock kind="text" text={text} /> : <pre className="preview-code">{SECRET_MASK}</pre>}
        <CopyInfo item={item} />
      </div>
    );
  }
  return (
    <div className="preview" role="dialog" aria-label="Preview">
      <PreviewBody item={item} detail={detail?.summary.id === item.id ? detail : null} />
      <CopyInfo item={item} />
    </div>
  );
}
