import { useEffect, useState } from 'react';
import { Button } from '@/components/ui/button';
import { copyText, openQrLink, revealQr } from '../api';
import type { QrInfo } from '../types';
import { errorKind } from './viewer/copy';
import '../styles/preview.css';

/** The QR text shown on the line; Copy always takes all of it. */
export const QR_SHOWN_CHARS = 200;

/** Characters `qr_link` refuses in a link: whitespace, control characters, `\` and `,`. */
const RISKY_LINK_CHARS = /[\s\p{Cc}\\,]/u;

/** The first line, when it is an http(s) link the backend will open (the same checks as
 * `qr_link`); any other text gets Copy only. */
export function qrWebLink(text: string): boolean {
  const line = text.split('\n')[0].trim();
  if (RISKY_LINK_CHARS.test(line)) return false;
  try {
    const url = new URL(line);
    return url.protocol === 'http:' || url.protocol === 'https:';
  } catch {
    return false;
  }
}

/** "QR: …" under an image: the text of its QR codes with Copy, and Open for a web link. A
 * secret code reads "QR: hidden" until Show fetches it. Nothing is opened without a click. */
export default function QrLine({ itemId, qr }: { itemId: number; qr: QrInfo }) {
  const [revealed, setRevealed] = useState<string | null>(null);
  useEffect(() => setRevealed(null), [itemId]);
  const text = qr.text ?? revealed;
  const warn = (what: string) => (err: unknown) => console.warn(what, errorKind(err));

  const button = (label: string, onClick: () => void) => (
    <Button type="button" variant="outline" size="sm" className="h-6 px-2.5 text-xs" onMouseDown={(e) => e.preventDefault()} onClick={onClick}>
      {label}
    </Button>
  );

  if (text === null) {
    return (
      <div className="qr-line">
        <span className="qr-line-text">QR: hidden</span>
        {button('Show', () => {
          revealQr(itemId).then((t) => setRevealed(t), warn('reveal qr failed'));
        })}
      </div>
    );
  }
  const shown = text.length > QR_SHOWN_CHARS ? `${text.slice(0, QR_SHOWN_CHARS)}…` : text;
  return (
    <div className="qr-line">
      <span className="qr-line-text">{`QR: ${shown}`}</span>
      {button('Copy', () => {
        copyText(text).catch(warn('copy failed'));
      })}
      {qrWebLink(text) &&
        button('Open', () => {
          openQrLink(itemId).catch(warn('open qr link failed'));
        })}
    </div>
  );
}
