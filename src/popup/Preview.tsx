import { useEffect, useMemo, useState } from 'react';
import { copyOcrText, imgUrl, itemDetail } from '../api';
import { swatchColor } from '../lib/color';
import { highlightCode, withinHighlightLimits } from '../lib/highlight';
import { usePopupStore } from '../store';
import type { ItemDetail, ItemKind, ItemSummary } from '../types';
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
          <div className="preview-link-url">{item.preview.trim()}</div>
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

  useEffect(() => {
    setDetail(null);
    if (!open || id === undefined) return;
    let stale = false;
    itemDetail(id)
      .then((d) => !stale && setDetail(d))
      .catch((err) => console.warn('item detail failed', err));
    return () => {
      stale = true;
    };
  }, [open, id]);

  if (!open || !item) return null;
  return (
    <div className="preview" role="dialog" aria-label="Preview">
      <PreviewBody item={item} detail={detail?.summary.id === item.id ? detail : null} />
    </div>
  );
}
