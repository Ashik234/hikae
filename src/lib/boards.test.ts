import { makeItem } from '../test-utils';
import type { Board } from '../types';
import { isSnippetItem, orderedBoards, pinnedBoard, snippetsBoard } from './boards';

const board = (id: number, name: string, position: number, over: Partial<Board> = {}): Board => ({
  id,
  name,
  position,
  isSystem: false,
  isSnippets: false,
  itemCount: 0,
  ...over,
});

const boards: Board[] = [
  board(4, 'Home', 2),
  board(2, 'Snippets', 0, { isSystem: true, isSnippets: true }),
  board(3, 'Work', 1),
  board(1, 'Pinned', 3, { isSystem: true }),
];

test('pinned_is_the_system_board_with_the_lowest_id', () => {
  expect(pinnedBoard(boards)?.id).toBe(1);
  expect(pinnedBoard([])).toBeUndefined();
});

test('snippets_is_the_board_marked_isSnippets', () => {
  expect(snippetsBoard(boards)?.id).toBe(2);
  expect(snippetsBoard([board(1, 'Pinned', 0, { isSystem: true })])).toBeUndefined();
});

test('ordered_boards_puts_pinned_first_then_position_then_id', () => {
  expect(orderedBoards(boards).map((b) => b.id)).toEqual([1, 2, 3, 4]);
  // Equal positions fall back to the id; the input is not reordered in place.
  const tied = [board(6, 'B', 1), board(5, 'A', 1), board(1, 'Pinned', 9, { isSystem: true })];
  expect(orderedBoards(tied).map((b) => b.id)).toEqual([1, 5, 6]);
  expect(tied.map((b) => b.id)).toEqual([6, 5, 1]);
});

test('is_snippet_item_only_for_text_kinds_on_the_snippets_board', () => {
  expect(isSnippetItem(makeItem(10, { kind: 'text', boardIds: [2] }), boards)).toBe(true);
  for (const kind of ['link', 'color', 'json', 'code'] as const) {
    expect(isSnippetItem(makeItem(10, { kind, boardIds: [2] }), boards)).toBe(true);
  }
  expect(isSnippetItem(makeItem(10, { kind: 'image', boardIds: [2] }), boards)).toBe(false);
  expect(isSnippetItem(makeItem(10, { kind: 'text', boardIds: [1, 3] }), boards)).toBe(false);
  expect(isSnippetItem(makeItem(10, { kind: 'text', boardIds: [2] }), [])).toBe(false);
});
