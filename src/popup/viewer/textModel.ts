import type { OcrWordBox } from '../../types';

export interface Box {
  x: number;
  y: number;
  w: number;
  h: number;
}
export interface TextLine {
  id: number;
  words: number[];
  text: string;
  box: Box | null;
}
export interface TextModel {
  lines: TextLine[];
  paragraphs: number[][]; // line ids
  lineOfWord: number[]; // word index -> line id
  order: number[]; // word indexes in reading order (flattened lines[*].words)
  posOfWord: number[]; // word index -> position in `order`
}
/** Inclusive; anchor/focus are word indexes, compared by reading position (`posOfWord`). */
export interface WordRange {
  anchor: number;
  focus: number;
}

const CJK = /[぀-ヿ㐀-䶿一-鿿가-힯＀-￯]/;

const strip = (s: string) => s.replace(/\s+/g, '');

function unionBox(words: OcrWordBox[], idx: number[]): Box | null {
  if (idx.length === 0) return null;
  let x0 = Infinity;
  let y0 = Infinity;
  let x1 = -Infinity;
  let y1 = -Infinity;
  for (const i of idx) {
    const b = words[i];
    x0 = Math.min(x0, b.x);
    y0 = Math.min(y0, b.y);
    x1 = Math.max(x1, b.x + b.w);
    y1 = Math.max(y1, b.y + b.h);
  }
  return { x: x0, y: y0, w: x1 - x0, h: y1 - y0 };
}

/** Join word texts with a space, except between two CJK characters. */
function joinWords(texts: string[]): string {
  let out = '';
  for (let i = 0; i < texts.length; i++) {
    if (i > 0) {
      const prev = texts[i - 1];
      const next = texts[i];
      const noSpace =
        prev.length > 0 && next.length > 0 && CJK.test(prev[prev.length - 1]) && CJK.test(next[0]);
      if (!noSpace) out += ' ';
    }
    out += texts[i];
  }
  return out;
}

/** Group word indexes into lines by walking `ocrText` lines by character count; null on mismatch. */
function groupByCharacterCount(ocrText: string, words: OcrWordBox[]): { idx: number[]; text: string }[] | null {
  const textLines = ocrText
    .split(/\r?\n/)
    .map((raw) => ({ raw: raw.trim(), len: strip(raw).length }))
    .filter((l) => l.len > 0);
  const totalText = textLines.reduce((n, l) => n + l.len, 0);
  const wordLens = words.map((w) => strip(w.t).length);
  const totalWords = wordLens.reduce((n, l) => n + l, 0);
  if (textLines.length === 0 || totalText !== totalWords) return null;
  const out: { idx: number[]; text: string }[] = [];
  let wi = 0;
  for (const line of textLines) {
    const idx: number[] = [];
    let count = 0;
    while (count < line.len && wi < words.length) {
      idx.push(wi);
      count += wordLens[wi];
      wi++;
    }
    if (count !== line.len) return null; // a word straddles a line break
    out.push({ idx, text: line.raw });
  }
  // trailing words with no characters (whitespace only) stay with the last line
  while (wi < words.length) out[out.length - 1].idx.push(wi++);
  return out;
}

/** Group by vertical centre; words within a line are ordered by x. Indexes keep pointing into `words`. */
function groupByGeometry(words: OcrWordBox[]): { idx: number[]; text: string }[] {
  const cy = (i: number) => words[i].y + words[i].h / 2;
  const sorted = words.map((_, i) => i).sort((a, b) => cy(a) - cy(b) || words[a].x - words[b].x);
  const groups: { idx: number[]; sum: number }[] = [];
  for (const i of sorted) {
    const g = groups[groups.length - 1];
    if (g && Math.abs(cy(i) - g.sum / g.idx.length) <= words[i].h / 2) {
      g.idx.push(i);
      g.sum += cy(i);
    } else {
      groups.push({ idx: [i], sum: cy(i) });
    }
  }
  return groups.map((g) => {
    const idx = g.idx.sort((a, b) => words[a].x - words[b].x);
    return { idx, text: joinWords(idx.map((i) => words[i].t)) };
  });
}

function groupParagraphs(lines: TextLine[]): number[][] {
  const paragraphs: number[][] = [];
  let prev: TextLine | null = null;
  for (const line of lines) {
    const p = prev?.box;
    const b = line.box;
    const joins =
      prev !== null &&
      p != null &&
      b != null &&
      b.y - (p.y + p.h) < p.h &&
      Math.abs(b.x - p.x) < 2 * p.h;
    if (joins) paragraphs[paragraphs.length - 1].push(line.id);
    else paragraphs.push([line.id]);
    prev = line;
  }
  return paragraphs;
}

export function buildTextModel(ocrText: string, words: OcrWordBox[]): TextModel {
  let groups: { idx: number[]; text: string }[];
  if (words.length === 0) {
    groups = ocrText
      .split(/\r?\n/)
      .map((l) => l.trim())
      .filter((l) => l.length > 0)
      .map((text) => ({ idx: [], text }));
  } else {
    groups = groupByCharacterCount(ocrText, words) ?? groupByGeometry(words);
  }
  const lines: TextLine[] = groups.map((g, id) => ({
    id,
    words: g.idx,
    text: g.text,
    box: unionBox(words, g.idx),
  }));
  const lineOfWord: number[] = new Array(words.length);
  const posOfWord: number[] = new Array(words.length);
  const order: number[] = [];
  for (const line of lines) {
    for (const wi of line.words) {
      lineOfWord[wi] = line.id;
      posOfWord[wi] = order.length;
      order.push(wi);
    }
  }
  // Without word boxes there is no geometry to split on: the text is one paragraph.
  const paragraphs = words.length === 0 ? (lines.length > 0 ? [lines.map((l) => l.id)] : []) : groupParagraphs(lines);
  return { lines, paragraphs, lineOfWord, order, posOfWord };
}

/** Selected word indexes in reading order (inclusive, direction-independent). */
export function rangeWords(model: TextModel, range: WordRange): number[] {
  const pa = model.posOfWord[range.anchor];
  const pf = model.posOfWord[range.focus];
  if (pa === undefined || pf === undefined) return [];
  return model.order.slice(Math.min(pa, pf), Math.max(pa, pf) + 1);
}

export function rangeText(model: TextModel, words: OcrWordBox[], range: WordRange): string {
  const sel = rangeWords(model, range);
  let out = '';
  let row: string[] = [];
  let curLine = -1;
  for (const wi of sel) {
    const line = model.lineOfWord[wi];
    if (line !== curLine && row.length > 0) {
      out += (out ? '\n' : '') + joinWords(row);
      row = [];
    }
    curLine = line;
    row.push(words[wi].t);
  }
  if (row.length > 0) out += (out ? '\n' : '') + joinWords(row);
  return out;
}

export function lineRange(model: TextModel, wordIndex: number): WordRange {
  const line = model.lines[model.lineOfWord[wordIndex]];
  if (!line || line.words.length === 0) return { anchor: wordIndex, focus: wordIndex };
  return { anchor: line.words[0], focus: line.words[line.words.length - 1] };
}

export function linesRange(model: TextModel, fromLine: number, toLine: number): WordRange {
  const lo = Math.min(fromLine, toLine);
  const hi = Math.max(fromLine, toLine);
  let anchor: number | undefined;
  let focus: number | undefined;
  for (let i = lo; i <= hi; i++) {
    const ws = model.lines[i]?.words ?? [];
    if (ws.length === 0) continue;
    if (anchor === undefined) anchor = ws[0];
    focus = ws[ws.length - 1];
  }
  return anchor === undefined || focus === undefined ? { anchor: 0, focus: 0 } : { anchor, focus };
}

const dist2 = (b: OcrWordBox, p: { x: number; y: number }) => {
  const dx = b.x + b.w / 2 - p.x;
  const dy = b.y + b.h / 2 - p.y;
  return dx * dx + dy * dy;
};

/** Word whose box, grown by `pad`, contains the point (closest centre wins); else null. */
export function wordAt(words: OcrWordBox[], p: { x: number; y: number }, pad: number): number | null {
  let best: number | null = null;
  let bestD = Infinity;
  words.forEach((b, i) => {
    if (p.x >= b.x - pad && p.x <= b.x + b.w + pad && p.y >= b.y - pad && p.y <= b.y + b.h + pad) {
      const d = dist2(b, p);
      if (d < bestD) {
        bestD = d;
        best = i;
      }
    }
  });
  return best;
}

export function nearestWord(words: OcrWordBox[], p: { x: number; y: number }): number | null {
  let best: number | null = null;
  let bestD = Infinity;
  words.forEach((b, i) => {
    const d = dist2(b, p);
    if (d < bestD) {
      bestD = d;
      best = i;
    }
  });
  return best;
}
