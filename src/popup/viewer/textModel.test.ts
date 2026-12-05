import { expect, test } from 'vitest';
import type { OcrWordBox } from '../../types';
import {
  buildTextModel,
  lineRange,
  linesRange,
  nearestWord,
  rangeText,
  rangeWords,
  wordAt,
} from './textModel';

const box = (t: string, x: number, y: number, w = 40, h = 16): OcrWordBox => ({ t, x, y, w, h });

const OCR = 'No local changes\nPull 105 conunits';
const fixture = (): OcrWordBox[] => [
  box('No', 10, 0),
  box('local', 60, 0),
  box('changes', 110, 0),
  box('Pull', 10, 20),
  box('105', 60, 20),
  box('conunits', 110, 20),
];

test('matches_words_to_lines_by_character_count', () => {
  const words = fixture();
  const m = buildTextModel(OCR, words);
  expect(m.lines).toHaveLength(2);
  expect(m.lines[0].words).toEqual([0, 1, 2]);
  expect(m.lines[1].words).toEqual([3, 4, 5]);
  expect(m.lines[0].text).toBe('No local changes');
  expect(m.lines[1].text).toBe('Pull 105 conunits');
  expect(m.lines[0].box).toEqual({ x: 10, y: 0, w: 140, h: 16 });
  expect(m.lines[1].box).toEqual({ x: 10, y: 20, w: 140, h: 16 });
});

test('falls_back_to_geometry_when_counts_differ', () => {
  const words = [box('ab', 0, 0), box('cd', 0, 40)];
  const m = buildTextModel('abc', words);
  expect(m.lines).toHaveLength(2);
  expect(m.lines[0].words).toEqual([0]);
  expect(m.lines[1].words).toEqual([1]);
  expect(m.lines[0].text).toBe('ab');
  expect(m.lines[1].text).toBe('cd');
  // within a line, words are ordered by x
  const same = buildTextModel('zzz', [box('b', 50, 0), box('a', 10, 0)]);
  expect(same.lines).toHaveLength(1);
  expect(same.lines[0].words).toEqual([1, 0]);
  expect(same.lines[0].text).toBe('a b');
  expect(same.order).toEqual([1, 0]);
  expect(same.posOfWord).toEqual([1, 0]);
});

test('range_compares_by_reading_position_in_fallback', () => {
  const words = [box('b', 50, 0), box('a', 10, 0), box('c', 90, 0)];
  const m = buildTextModel('nomatch', words);
  expect(m.order).toEqual([1, 0, 2]);
  expect(rangeWords(m, { anchor: 1, focus: 0 })).toEqual([1, 0]);
  expect(rangeText(m, words, { anchor: 0, focus: 1 })).toBe('a b');
});

test('joins_cjk_without_spaces', () => {
  const words = [box('漢', 10, 0, 16), box('字', 26, 0, 16), box('OK', 50, 0)];
  const m = buildTextModel('漢字 OK', words);
  expect(rangeText(m, words, { anchor: 0, focus: 2 })).toBe('漢字 OK');
});

test('range_text_spans_lines_with_newline', () => {
  const words = fixture();
  const m = buildTextModel(OCR, words);
  expect(rangeText(m, words, { anchor: 4, focus: 1 })).toBe('local changes\nPull 105');
});

test('groups_paragraphs_by_gap_and_left_edge', () => {
  const ys = [0, 20, 40, 200];
  const words = ys.map((y, i) => box(`l${i}`, 10, y, 40, 16));
  const m = buildTextModel('l0\nl1\nl2\nl3', words);
  expect(m.paragraphs).toEqual([[0, 1, 2], [3]]);
});

test('no_word_boxes_gives_text_only_lines', () => {
  const m = buildTextModel('a\nb', []);
  expect(m.lines).toHaveLength(2);
  expect(m.paragraphs).toEqual([[0, 1]]);
  expect(m.lines[0].words).toEqual([]);
  expect(m.lines[0].box).toBeNull();
  expect(m.lines[1].words).toEqual([]);
  expect(m.lines[1].box).toBeNull();
  expect(m.lineOfWord).toEqual([]);
  expect(m.order).toEqual([]);
  expect(m.posOfWord).toEqual([]);
  expect(rangeWords(m, { anchor: 0, focus: 0 })).toEqual([]);
});

test('word_at_uses_padding_and_nearest_extends', () => {
  const words = [box('a', 100, 100, 20, 10), box('b', 300, 100, 20, 10)];
  expect(wordAt(words, { x: 110, y: 105 }, 0)).toBe(0);
  expect(wordAt(words, { x: 95, y: 105 }, 6)).toBe(0);
  expect(wordAt(words, { x: 95, y: 105 }, 2)).toBeNull();
  expect(wordAt(words, { x: 200, y: 105 }, 6)).toBeNull();
  expect(nearestWord(words, { x: 250, y: 0 })).toBe(1);
  expect(nearestWord(words, { x: 150, y: 0 })).toBe(0);
  expect(nearestWord([], { x: 0, y: 0 })).toBeNull();
});

test('line_range_and_lines_range', () => {
  const m = buildTextModel(OCR, fixture());
  expect(lineRange(m, 4)).toEqual({ anchor: 3, focus: 5 });
  expect(linesRange(m, 1, 0)).toEqual({ anchor: 0, focus: 5 });
});

test('builds_model_for_2000_words', () => {
  const words: OcrWordBox[] = [];
  const lines: string[] = [];
  for (let l = 0; l < 100; l++) {
    const ws: string[] = [];
    for (let i = 0; i < 20; i++) {
      ws.push('w');
      words.push(box('w', 10 + i * 30, l * 20, 20, 16));
    }
    lines.push(ws.join(' '));
  }
  const m = buildTextModel(lines.join('\n'), words);
  expect(m.lines).toHaveLength(100);
  expect(m.lineOfWord).toHaveLength(2000);
  expect(m.lineOfWord[1999]).toBe(99);
});
