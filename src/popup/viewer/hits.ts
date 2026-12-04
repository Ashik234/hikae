import type { OcrWordBox } from '../../types';

/** Query terms for hit matching: lowercase, whitespace-split, board tokens (`#...`) dropped. */
export function searchTerms(query: string): string[] {
  return query
    .toLowerCase()
    .split(/\s+/)
    .filter((t) => t !== '' && !t.startsWith('#'));
}

/** Words whose text contains any term (plain, case-insensitive substring; no RegExp). */
export function hitBoxes(words: OcrWordBox[] | null, terms: string[]): OcrWordBox[] {
  if (!words || terms.length === 0) return [];
  return words.filter((w) => {
    const t = w.t.toLowerCase();
    return terms.some((term) => t.includes(term));
  });
}

export interface Segment {
  text: string;
  hit: boolean;
}

/** Splits `text` into runs, marking the parts that match a term (same rules as `hitBoxes`). */
export function highlightSegments(text: string, terms: string[]): Segment[] {
  const lower = text.toLowerCase();
  if (terms.length === 0 || lower.length !== text.length) return [{ text, hit: false }];
  const out: Segment[] = [];
  let at = 0;
  let plainFrom = 0;
  while (at < text.length) {
    let len = 0;
    for (const term of terms) if (lower.startsWith(term, at)) len = Math.max(len, term.length);
    if (len === 0) {
      at++;
      continue;
    }
    if (plainFrom < at) out.push({ text: text.slice(plainFrom, at), hit: false });
    out.push({ text: text.slice(at, at + len), hit: true });
    at += len;
    plainFrom = at;
  }
  if (plainFrom < text.length) out.push({ text: text.slice(plainFrom), hit: false });
  return out;
}
