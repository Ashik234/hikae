import { cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import { TooltipProvider } from '@/components/ui/tooltip';
import userEvent from '@testing-library/user-event';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { usePopupStore } from '../store';
import { fakeLayout, makeItem } from '../test-utils';
import type { Board, ItemSummary } from '../types';
import Popup from './Popup';

type Call = { cmd: string; args: Record<string, unknown> };
let calls: Call[];
let items: ItemSummary[];
let frequent: ItemSummary[];
let boards: Board[];
let createError: string | null;
let restoreLayout: () => void;

const called = (cmd: string) => calls.filter((c) => c.cmd === cmd);
const board = (id: number, name: string, over: Partial<Board> = {}): Board => ({
  id,
  name,
  position: id,
  isSystem: false,
  isSnippets: false,
  itemCount: 0,
  ...over,
});

beforeEach(() => {
  restoreLayout = fakeLayout();
  calls = [];
  items = [makeItem(1), makeItem(2), makeItem(3)];
  frequent = [makeItem(10, { preview: 'often pasted' }), makeItem(11, { preview: 'also often', boardIds: [5] })];
  boards = [board(9, 'Pinned', { isSystem: true, position: 0, itemCount: 2 }), board(5, 'Work', { itemCount: 1 })];
  createError = null;
  usePopupStore.getState().reset();
  usePopupStore.setState({ items: [], frequent: [], boards: [] });
  mockIPC(
    (cmd, args) => {
      if (cmd.startsWith('plugin:event')) return 0;
      calls.push({ cmd, args: (args ?? {}) as Record<string, unknown> });
      switch (cmd) {
        case 'search_items':
          return items;
        case 'frequent_items':
          return frequent;
        case 'list_boards':
          return boards;
        case 'create_board':
          if (createError) return Promise.reject(createError);
          return board(77, (args as { name: string }).name);
        case 'paste_item':
          return 'pasted';
        default:
          return null;
      }
    },
    { shouldMockEvents: true },
  );
  (window as unknown as { __TAURI_EVENT_PLUGIN_INTERNALS__: Record<string, unknown> })
    .__TAURI_EVENT_PLUGIN_INTERNALS__.unregisterListener = () => {};
});

afterEach(() => {
  cleanup();
  clearMocks();
  restoreLayout();
});

const renderPopup = async () => {
  render(<Popup />, { wrapper: TooltipProvider });
  await usePopupStore.getState().refresh();
  await screen.findAllByRole('option');
};

test('shelf renders frequent items', async () => {
  await renderPopup();
  const shelf = screen.getByRole('region', { name: 'Frequent' });
  expect(within(shelf).getByText('often pasted')).toBeInTheDocument();
  expect(within(shelf).getByText('also often')).toBeInTheDocument();
});

test('shelf chip label is capped at 24 chars', async () => {
  frequent = [makeItem(10, { preview: 'x'.repeat(40) })];
  await renderPopup();
  expect(within(screen.getByRole('region', { name: 'Frequent' })).getByText('x'.repeat(23) + '…')).toBeInTheDocument();
});

test('shelf chip for a file item shows the file label', async () => {
  const files = { firstName: 'report.pdf', firstFolder: 'C:\\Users\\me\\Documents', count: 3, dropped: 0 };
  frequent = [makeItem(10, { kind: 'file', preview: 'C:\\Users\\me\\Documents\\report.pdf\nC:\\b.txt', files })];
  await renderPopup();
  const shelf = screen.getByRole('region', { name: 'Frequent' });
  expect(within(shelf).getByText('report.pdf + 2 more')).toBeInTheDocument();
});

test('shelf and boards hidden while searching', async () => {
  await renderPopup();
  await userEvent.type(screen.getByLabelText('Search'), 'a');
  expect(screen.queryByRole('region', { name: 'Frequent' })).not.toBeInTheDocument();
  expect(screen.queryByRole('region', { name: 'Boards' })).not.toBeInTheDocument();
});

test('boards row shows counts, Pinned first', async () => {
  boards = [boards[1], boards[0]];
  await renderPopup();
  const chips = within(screen.getByRole('region', { name: 'Boards' })).getAllByRole('button');
  expect(chips[0]).toHaveTextContent('Pinned2');
  expect(chips[1]).toHaveTextContent('Work1');
});

test('arrows move within shelf and enter pastes the focused chip', async () => {
  await renderPopup();
  await userEvent.keyboard('{Tab}{ArrowRight}{ArrowRight}{Enter}');
  expect(called('paste_item')).toEqual([{ cmd: 'paste_item', args: { id: 11, plain: false } }]);
  await userEvent.keyboard('{ArrowLeft}');
  expect(usePopupStore.getState().shelfIndex).toBe(0);
});

test('enter in boards zone selects board, again clears it', async () => {
  await renderPopup();
  await userEvent.keyboard('{Tab}{Tab}{ArrowRight}{Enter}');
  expect(usePopupStore.getState().boardId).toBe(5);
  expect(called('paste_item')).toHaveLength(0);
  await vi.waitFor(() => expect(called('search_items').slice(-1)[0]?.args).toMatchObject({ boardId: 5 }));
  await userEvent.keyboard('{Tab}{Tab}{Enter}');
  expect(usePopupStore.getState().boardId).toBeNull();
});

test('selecting board filters list by boardId', async () => {
  await renderPopup();
  await userEvent.click(screen.getByRole('button', { name: /Work/ }));
  expect(usePopupStore.getState().boardId).toBe(5);
  await vi.waitFor(() => expect(called('search_items').slice(-1)[0]?.args).toMatchObject({ boardId: 5 }));
});

test('enter in list zone pastes the selected row, not a chip', async () => {
  await renderPopup();
  await userEvent.keyboard('{Enter}');
  expect(called('paste_item')[0].args).toEqual({ id: 1, plain: false });
});

test('ctrl+b on shelf chip opens picker for that item', async () => {
  await renderPopup();
  await userEvent.keyboard('{Tab}{ArrowRight}{Control>}b{/Control}');
  expect(usePopupStore.getState().pickerOpen).toBe(true);
  expect(usePopupStore.getState().pickerItemId).toBe(11);
  expect(screen.getByRole('dialog', { name: 'Add to board' })).toBeInTheDocument();
});

const openPicker = async () => {
  await renderPopup();
  await userEvent.keyboard('{Control>}b{/Control}');
  await screen.findByRole('dialog', { name: 'Add to board' });
};

test('picker creates board when name is new', async () => {
  await openPicker();
  await userEvent.type(screen.getByLabelText('Board name'), '  Ideas ');
  expect(screen.getByRole('option', { name: 'Create “Ideas”' })).toBeInTheDocument();
  expect(usePopupStore.getState().query).toBe('');
  await userEvent.keyboard('{Enter}');
  await vi.waitFor(() => expect(called('add_to_board')).toHaveLength(1));
  expect(called('create_board')[0].args).toEqual({ name: 'Ideas' });
  expect(called('add_to_board')[0].args).toEqual({ itemId: 1, boardId: 77 });
  await vi.waitFor(() => expect(usePopupStore.getState().pickerOpen).toBe(false));
});

test('picker reuses an existing board for a case-insensitive name', async () => {
  await openPicker();
  await userEvent.type(screen.getByLabelText('Board name'), 'work');
  expect(screen.queryByRole('option', { name: /Create/ })).not.toBeInTheDocument();
  await userEvent.keyboard('{Enter}');
  await vi.waitFor(() => expect(called('add_to_board')).toHaveLength(1));
  expect(called('create_board')).toHaveLength(0);
  expect(called('add_to_board')[0].args).toEqual({ itemId: 1, boardId: 5 });
});

test('picker shows backend error inline and stays open', async () => {
  createError = 'Invalid board name';
  await openPicker();
  await userEvent.type(screen.getByLabelText('Board name'), 'Nope');
  await userEvent.keyboard('{Enter}');
  expect(await screen.findByRole('alert')).toHaveTextContent('Invalid board name');
  expect(usePopupStore.getState().pickerOpen).toBe(true);
});

test('picker toggles membership', async () => {
  frequent = [];
  items = [makeItem(1, { boardIds: [5] }), makeItem(2)];
  await openPicker();
  const work = screen.getByRole('option', { name: /Work/ });
  expect(work.querySelector('svg')).not.toBeNull();
  await userEvent.keyboard('{ArrowDown}{Enter}');
  await vi.waitFor(() => expect(called('remove_from_board')).toHaveLength(1));
  expect(called('remove_from_board')[0].args).toEqual({ itemId: 1, boardId: 5 });
  expect(called('add_to_board')).toHaveLength(0);
});

test('esc closes picker without clearing query', async () => {
  await openPicker();
  await userEvent.keyboard('{Escape}');
  expect(screen.queryByRole('dialog', { name: 'Add to board' })).not.toBeInTheDocument();
});

test('context menu pin calls addToBoard with pinned id', async () => {
  await renderPopup();
  fireEvent.contextMenu(screen.getAllByRole('option')[1], { clientX: 50, clientY: 60 });
  const menu = await screen.findByRole('menu');
  expect(within(menu).getAllByRole('menuitem').map((m) => m.textContent)).toEqual([
    'Paste',
    'Paste as ▸',
    'Preview',
    'Add to board…',
    'Pin',
    'Delete',
  ]);
  await userEvent.click(within(menu).getByText('Pin'));
  await vi.waitFor(() => expect(called('add_to_board')).toHaveLength(1));
  expect(called('add_to_board')[0].args).toEqual({ itemId: 2, boardId: 9 });
  expect(screen.queryByRole('menu')).not.toBeInTheDocument();
});

test('context menu shows Unpin and removes from pinned', async () => {
  items = [makeItem(1, { boardIds: [9] })];
  await renderPopup();
  fireEvent.contextMenu(screen.getAllByRole('option')[0]);
  await userEvent.click(await screen.findByText('Unpin'));
  await vi.waitFor(() => expect(called('remove_from_board')).toHaveLength(1));
  expect(called('remove_from_board')[0].args).toEqual({ itemId: 1, boardId: 9 });
});

test('context menu keyboard: arrows, enter, esc; clamped inside popup', async () => {
  await renderPopup();
  fireEvent.contextMenu(screen.getAllByRole('option')[0], { clientX: 630, clientY: 475 });
  const menu = await screen.findByRole('menu');
  expect(parseInt(menu.style.left)).toBeLessThanOrEqual(640 - 188);
  expect(parseInt(menu.style.top)).toBeLessThanOrEqual(480 - 6 * 28);
  await userEvent.keyboard('{ArrowDown}{Enter}{Enter}');
  expect(called('paste_item')[0].args).toEqual({ id: 1, plain: true });
  fireEvent.contextMenu(screen.getAllByRole('option')[0]);
  await screen.findByRole('menu');
  await userEvent.keyboard('{Escape}');
  expect(screen.queryByRole('menu')).not.toBeInTheDocument();
});

test('esc closes only the Paste as submenu first, then the menu', async () => {
  await renderPopup();
  fireEvent.contextMenu(screen.getAllByRole('option')[0]);
  await screen.findByRole('menu');
  await userEvent.keyboard('{ArrowDown}{ArrowRight}');
  expect(screen.getByRole('menu', { name: 'Paste as' })).toBeInTheDocument();
  await userEvent.keyboard('{Escape}');
  expect(screen.queryByRole('menu', { name: 'Paste as' })).not.toBeInTheDocument();
  expect(screen.getByRole('menu', { name: 'Item actions' })).toBeInTheDocument();
  await userEvent.keyboard('{Escape}');
  expect(screen.queryByRole('menu')).not.toBeInTheDocument();
});

test('context menu on shelf chip delete calls deleteItem and refreshes', async () => {
  await renderPopup();
  const before = called('frequent_items').length;
  expect(before).toBeGreaterThan(0);
  fireEvent.contextMenu(screen.getByText('often pasted'));
  await userEvent.click(await screen.findByText('Delete'));
  await vi.waitFor(() => expect(called('delete_item')[0].args).toEqual({ id: 10 }));
  await vi.waitFor(() => expect(called('frequent_items').length).toBeGreaterThan(before));
});

test('tab cycles zones', async () => {
  await renderPopup();
  await userEvent.keyboard('{Tab}');
  expect(usePopupStore.getState().zone).toBe('shelf');
  await userEvent.keyboard('{Tab}');
  expect(usePopupStore.getState().zone).toBe('boards');
  await userEvent.keyboard('{Tab}');
  expect(usePopupStore.getState().zone).toBe('list');
});

test('tab skips an empty shelf and an empty boards row', async () => {
  frequent = [];
  boards = [];
  await renderPopup();
  await userEvent.keyboard('{Tab}');
  expect(usePopupStore.getState().zone).toBe('list');
  frequent = [makeItem(10)];
  await usePopupStore.getState().refresh();
  await userEvent.keyboard('{Tab}');
  expect(usePopupStore.getState().zone).toBe('shelf');
  await userEvent.keyboard('{Tab}');
  expect(usePopupStore.getState().zone).toBe('list');
});

test('tab stays in list while a query hides the strips', async () => {
  await renderPopup();
  await userEvent.type(screen.getByLabelText('Search'), 'a');
  await userEvent.keyboard('{Tab}');
  expect(usePopupStore.getState().zone).toBe('list');
});

test('selecting a board returns to the list zone with the first row selected', async () => {
  await renderPopup();
  await userEvent.keyboard('{ArrowDown}{Tab}{Tab}{ArrowRight}{Enter}');
  expect(usePopupStore.getState().zone).toBe('list');
  expect(usePopupStore.getState().selected).toBe(0);
  await userEvent.keyboard('{ArrowDown}');
  expect(usePopupStore.getState().selected).toBe(1);
});
