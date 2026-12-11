import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { pasteGuarded } from './popup/useKeyboard';
import { usePopupStore } from './store';
import type { ItemSummary } from './types';

const item = (id: number): ItemSummary => ({
  id,
  kind: 'text',
  preview: `item ${id}`,
  title: null,
  domain: null,
  hasFavicon: false,
  color: null,
  imageSize: null,
  sourceApp: null,
  lastCopiedAt: 0,
  useCount: 0,
  copyCount: 1,
  boardIds: [],
  byteSize: 0,
  secret: null,
  expiresAt: null,
  original: null,
  cleaned: null,
  files: null,
});

let searchArgs: unknown[] = [];

beforeEach(() => {
  searchArgs = [];
  usePopupStore.getState().reset();
  usePopupStore.setState({ items: [], frequent: [], boards: [] });
  mockIPC((cmd, args) => {
    if (cmd === 'search_items') {
      searchArgs.push(args);
      return [item(1), item(2), item(3)];
    }
    if (cmd === 'frequent_items' || cmd === 'list_boards') return [];
  });
});

afterEach(() => clearMocks());

test('setQuery triggers search with query', async () => {
  usePopupStore.getState().setQuery('hello');
  await vi.waitFor(() => expect(usePopupStore.getState().items).toHaveLength(3));
  expect(searchArgs).toEqual([{ query: 'hello', filter: 'all', boardId: null }]);
});

test('move clamps to list bounds', async () => {
  await usePopupStore.getState().refresh();
  const { move } = usePopupStore.getState();
  move(-1);
  expect(usePopupStore.getState().selected).toBe(0);
  move(10);
  expect(usePopupStore.getState().selected).toBe(2);
  move(-1);
  expect(usePopupStore.getState().selected).toBe(1);
});

test('reset clears state', () => {
  usePopupStore.setState({
    query: 'x',
    filter: 'links',
    boardId: 4,
    selected: 2,
    zone: 'shelf',
    previewOpen: true,
    pickerOpen: true,
    menu: { id: 1, x: 2, y: 3 },
  });
  usePopupStore.getState().reset();
  const s = usePopupStore.getState();
  expect([s.query, s.filter, s.boardId, s.selected, s.zone]).toEqual(['', 'all', null, 0, 'list']);
  expect([s.previewOpen, s.pickerOpen, s.menu]).toEqual([false, false, null]);
});

test('setQuery, setFilter and setBoard reset selection to the top', async () => {
  await usePopupStore.getState().refresh();
  const { setQuery, setFilter, setBoard } = usePopupStore.getState();
  for (const change of [() => setQuery('a'), () => setFilter('code'), () => setBoard(2)]) {
    usePopupStore.setState({ selected: 2 });
    change();
    expect(usePopupStore.getState().selected).toBe(0);
  }
  await vi.waitFor(() => expect(searchArgs.length).toBeGreaterThanOrEqual(3));
});

describe('overlapping refreshes and settle', () => {
  let resolvers: Array<(v: ItemSummary[]) => void>;
  beforeEach(() => {
    resolvers = [];
    clearMocks();
    mockIPC((cmd) => {
      if (cmd === 'search_items') return new Promise<ItemSummary[]>((r) => resolvers.push(r));
      return [];
    });
  });

  test('stale_refresh_is_ignored', async () => {
    const older = usePopupStore.getState().refresh();
    const newer = usePopupStore.getState().refresh();
    await vi.waitFor(() => expect(resolvers).toHaveLength(2));
    resolvers[1]([item(2)]);
    await newer;
    resolvers[0]([item(1)]);
    await older;
    expect(usePopupStore.getState().items.map((i) => i.id)).toEqual([2]);
    expect(usePopupStore.getState().pending).toBe(false);
  });

  test('settle flushes the debounce and waits for the refresh', async () => {
    usePopupStore.getState().setQuery('abc');
    expect(usePopupStore.getState().pending).toBe(true);
    expect(resolvers).toHaveLength(0);
    let done = false;
    const settled = usePopupStore.getState().settle().then(() => (done = true));
    await vi.waitFor(() => expect(resolvers).toHaveLength(1));
    expect(done).toBe(false);
    resolvers[0]([item(5)]);
    await settled;
    expect(usePopupStore.getState().items.map((i) => i.id)).toEqual([5]);
    expect(usePopupStore.getState().pending).toBe(false);
  });
});

describe('flipViewer selection', () => {
  const img = (id: number) => ({ ...item(id), kind: 'image' as const, imageSize: [10, 10] as [number, number] });
  const open = (at: number) => {
    usePopupStore.setState({ items: [img(1), img(2)] });
    usePopupStore.getState().openViewer(at);
    usePopupStore.setState({ viewerSelection: { itemId: at, anchor: 0, focus: 1 } });
  };

  test('flip_at_the_edge_keeps_the_selection', () => {
    open(1);
    usePopupStore.getState().flipViewer(-1);
    expect(usePopupStore.getState().viewerItemId).toBe(1);
    expect(usePopupStore.getState().viewerSelection).toEqual({ itemId: 1, anchor: 0, focus: 1 });
    open(2);
    usePopupStore.getState().flipViewer(1);
    expect(usePopupStore.getState().viewerSelection).toEqual({ itemId: 2, anchor: 0, focus: 1 });
  });

  test('flip_to_another_image_clears_the_selection', () => {
    open(1);
    usePopupStore.getState().flipViewer(1);
    expect(usePopupStore.getState().viewerItemId).toBe(2);
    expect(usePopupStore.getState().viewerSelection).toBeNull();
  });
});

test('selectWords_with_an_unchanged_range_does_not_touch_the_store', () => {
  usePopupStore.setState({ viewerItemId: 1, viewerSelection: null });
  usePopupStore.getState().selectWords({ anchor: 1, focus: 3 });
  const stateBefore = usePopupStore.getState();
  const selBefore = stateBefore.viewerSelection;
  usePopupStore.getState().selectWords({ anchor: 1, focus: 3 });
  expect(usePopupStore.getState()).toBe(stateBefore);
  expect(usePopupStore.getState().viewerSelection).toBe(selBefore);
  usePopupStore.getState().selectWords({ anchor: 1, focus: 4 });
  expect(usePopupStore.getState().viewerSelection).toEqual({ itemId: 1, anchor: 1, focus: 4 });
});

test('pasted_paths_note_shows_on_next_open', async () => {
  mockIPC((cmd) => (cmd === 'paste_item' ? 'pastedPaths' : null));
  await pasteGuarded(1, false);
  expect(usePopupStore.getState().pendingNote).toBe('Files not found — pasted their paths');
  usePopupStore.getState().reset();
  expect(usePopupStore.getState().note?.text).toBe('Files not found — pasted their paths');
  expect(usePopupStore.getState().pendingNote).toBeNull();
});
