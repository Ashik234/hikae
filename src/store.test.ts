import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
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
  boardIds: [],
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
