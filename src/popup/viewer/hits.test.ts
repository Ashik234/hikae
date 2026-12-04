import { expect, test } from 'vitest';
import type { OcrWordBox } from '../../types';
import { highlightSegments, hitBoxes, searchTerms } from './hits';

const w = (t: string): OcrWordBox => ({ t, x: 0, y: 0, w: 1, h: 1 });
const words = [w('Invoice'), w('TOTAL'), w('x')];

test('searchTerms_drops_board_tokens', () => {
  expect(searchTerms('#work Invoice  total')).toEqual(['invoice', 'total']);
});

test('special_and_board_only_queries_are_safe', () => {
  expect(searchTerms('#board')).toEqual([]);
  expect(hitBoxes(words, searchTerms('#board'))).toEqual([]);
  expect(() => hitBoxes(words, ['a+(b'])).not.toThrow();
});

test('hitBoxes_case_insensitive_substring', () => {
  expect(hitBoxes(words, ['voice', 'tot'])).toHaveLength(2);
});

test('no_words_means_no_boxes_and_no_error', () => {
  expect(hitBoxes(null, ['a'])).toEqual([]);
});

test('highlightSegments_marks_terms', () => {
  expect(highlightSegments('Total: 5 total', ['total'])).toEqual([
    { text: 'Total', hit: true },
    { text: ': 5 ', hit: false },
    { text: 'total', hit: true },
  ]);
  expect(highlightSegments('abc', [])).toEqual([{ text: 'abc', hit: false }]);
});
