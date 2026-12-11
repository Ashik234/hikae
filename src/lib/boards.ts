import type { Board, ItemKind, ItemSummary } from '../types';

/** Pinned: the system board with the lowest id (Snippets is the other system board). */
export const pinnedBoard = (boards: Board[]): Board | undefined => {
  let pinned: Board | undefined;
  for (const b of boards) if (b.isSystem && (!pinned || b.id < pinned.id)) pinned = b;
  return pinned;
};

/** The Snippets system board. */
export const snippetsBoard = (boards: Board[]): Board | undefined => boards.find((b) => b.isSnippets);

/** Pinned first, then every other board by its stored position, then id. */
export const orderedBoards = (boards: Board[]): Board[] => {
  const pinnedId = pinnedBoard(boards)?.id;
  return [...boards].sort(
    (a, b) => Number(b.id === pinnedId) - Number(a.id === pinnedId) || a.position - b.position || a.id - b.id,
  );
};

/** Kinds a snippet can be; images (and files) on the Snippets board are not snippets. */
const SNIPPET_KINDS: readonly ItemKind[] = ['text', 'link', 'color', 'json', 'code'];

/** The item is on the Snippets board and is of a text kind. */
export const isSnippetItem = (item: ItemSummary, boards: Board[]): boolean => {
  const snippets = snippetsBoard(boards);
  return !!snippets && item.boardIds.includes(snippets.id) && SNIPPET_KINDS.includes(item.kind);
};
