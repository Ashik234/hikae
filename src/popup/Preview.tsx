import { useEffect, useMemo, useState } from 'react';
import { copyOcrText, imgUrl, itemDetail } from '../api';
import { swatchColor } from '../lib/color';
import { highlightCode, withinHighlightLimits } from '../lib/highlight';
import { usePopupStore } from '../store';
import type { ItemDetail, ItemKind, ItemSummary } from '../types';
import { SECRET_LABELS, SECRET_MASK } from './secret';
import '../styles/preview.css';

function prettyJson(text: string): string {
  try {
    return JSON.stringify(JSON.parse(text), null, 2);
  } catch {
    return text;
  }
}

function CodeBlock({ kind, text }: { kind: ItemKind; text: string }) {
  // Only code/json are highlighted, only under the size caps, and only re-run when kind or text change.
  const html = useMemo(() => {
    if ((kind !== 'code' && kind !== 'json') || !withinHighlightLimits(text)) return null;
    const source = kind === 'json' ? prettyJson(text) : text;
    // highlightCode returns HTML-escaped text with hljs-* spans only, so injecting it is safe.
    // Never pass anything else to dangerouslySetInnerHTML.
    return highlightCode(source).html;
  }, [kind, text]);
  if (html === null) return <pre className="preview-code">{text}</pre>;
  return <pre className="preview-code" dangerouslySetInnerHTML={{ __html: html }} />;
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
    case 'color':
      return (
        <div className="preview-color">
          <span className="preview-swatch" style={{ background: swatchColor(item.color) }} />
          <span className="preview-color-value">{item.preview.trim()}</span>
        </div>
      );
    default:
      return <CodeBlock kind={item.kind} text={text} />;
  }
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
      </div>
    );
  }
  return (
    <div className="preview" role="dialog" aria-label="Preview">
      <PreviewBody item={item} detail={detail?.summary.id === item.id ? detail : null} />
    </div>
  );
}
