import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { TooltipProvider } from '@/components/ui/tooltip';
import userEvent from '@testing-library/user-event';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { emit } from '@tauri-apps/api/event';
import { usePopupStore } from '../store';
import { fakeLayout, makeItem } from '../test-utils';
import type { ItemSummary, QueueStatus } from '../types';
import Popup from './Popup';

type Call = { cmd: string; args: Record<string, unknown> };
let calls: Call[];
let items: ItemSummary[];
let queue: QueueStatus;
let pasteAllFails = false;
let restoreLayout: () => void;
const called = (cmd: string) => calls.filter((c) => c.cmd === cmd);

const rows = () => screen.getAllByRole('option');
const badge = (row: HTMLElement) => row.querySelector('.row-badge')?.textContent ?? null;
const ctrlClick = (row: HTMLElement) => fireEvent.mouseDown(row, { ctrlKey: true });

beforeEach(() => {
  restoreLayout = fakeLayout();
  calls = [];
  items = Array.from({ length: 60 }, (_, i) => makeItem(i + 1));
  queue = { active: false, next: 0, total: 0 };
  pasteAllFails = false;
  usePopupStore.getState().reset();
  usePopupStore.setState({ items: [], frequent: [], boards: [], queue });
  mockIPC(
    (cmd, args) => {
      if (cmd.startsWith('plugin:event')) return 0;
      calls.push({ cmd, args: (args ?? {}) as Record<string, unknown> });
      switch (cmd) {
        case 'search_items': {
          const q = String((args as { query?: string }).query ?? '');
          return q === 'zzz' ? [] : items;
        }
        case 'frequent_items':
        case 'list_boards':
          return [];
        case 'queue_status':
          return queue;
        case 'paste_all':
          if (pasteAllFails) throw 'item 1 not found';
          return 'pasted';
        case 'start_paste_queue':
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

async function open() {
  render(<Popup />, { wrapper: TooltipProvider });
  await act(async () => {
    await usePopupStore.getState().refresh();
  });
  await screen.findAllByRole('option');
}

test('ctrl_click_toggles_with_order_badges', async () => {
  await open();
  ctrlClick(rows()[2]);
  ctrlClick(rows()[0]);
  ctrlClick(rows()[1]);
  expect(usePopupStore.getState().multi).toEqual([3, 1, 2]);
  expect(badge(rows()[2])).toBe('1');
  expect(badge(rows()[0])).toBe('2');
  expect(badge(rows()[1])).toBe('3');
  ctrlClick(rows()[0]);
  expect(usePopupStore.getState().multi).toEqual([3, 2]);
  expect(badge(rows()[0])).toBeNull();
  expect(badge(rows()[1])).toBe('2');
});

test('plain_click_only_selects', async () => {
  await open();
  fireEvent.mouseDown(rows()[3]);
  expect(usePopupStore.getState().multi).toEqual([]);
  expect(usePopupStore.getState().selected).toBe(3);
});

test('ctrl_space_toggles_selected_row', async () => {
  await open();
  await userEvent.keyboard('{Control>} {/Control}');
  expect(usePopupStore.getState().multi).toEqual([1]);
  await userEvent.keyboard('{ArrowDown}{Control>} {/Control}');
  expect(usePopupStore.getState().multi).toEqual([1, 2]);
  await userEvent.keyboard('{Control>} {/Control}');
  expect(usePopupStore.getState().multi).toEqual([1]);
});

test('fifty_first_pick_refused', async () => {
  await open();
  act(() => {
    for (let i = 1; i <= 50; i++) usePopupStore.getState().toggleMulti(i);
  });
  act(() => usePopupStore.getState().toggleMulti(51));
  expect(usePopupStore.getState().multi).toHaveLength(50);
  expect(usePopupStore.getState().multi).not.toContain(51);
  // Unpicking still works at the cap.
  act(() => usePopupStore.getState().toggleMulti(1));
  expect(usePopupStore.getState().multi).toHaveLength(49);
});

test('bar_and_enter_paste_all_in_pick_order', async () => {
  await open();
  expect(screen.queryByText(/selected/)).not.toBeInTheDocument();
  ctrlClick(rows()[2]);
  expect(screen.queryByText(/selected/)).not.toBeInTheDocument(); // one pick: no bar
  ctrlClick(rows()[0]);
  const bar = document.querySelector('.selection-bar') as HTMLElement;
  expect(bar.textContent).toBe('2 selected · Paste all · Paste one by one · Clear');
  await userEvent.keyboard('{Enter}');
  await vi.waitFor(() => expect(called('paste_all')).toEqual([{ cmd: 'paste_all', args: { ids: [3, 1] } }]));
  expect(called('paste_item')).toHaveLength(0);
});

test('ctrl_enter_starts_queue', async () => {
  await open();
  ctrlClick(rows()[1]);
  ctrlClick(rows()[0]);
  await userEvent.keyboard('{Control>}{Enter}{/Control}');
  await vi.waitFor(() =>
    expect(called('start_paste_queue')).toEqual([{ cmd: 'start_paste_queue', args: { ids: [2, 1] } }]),
  );
});

test('bar_buttons_work', async () => {
  await open();
  ctrlClick(rows()[0]);
  ctrlClick(rows()[1]);
  await userEvent.click(screen.getByRole('button', { name: 'Paste one by one' }));
  await vi.waitFor(() => expect(called('start_paste_queue')).toHaveLength(1));
  await userEvent.click(screen.getByRole('button', { name: 'Clear' }));
  expect(usePopupStore.getState().multi).toEqual([]);
  expect(document.querySelector('.selection-bar')).toBeNull();
});

test('esc_clears_multi_then_hides', async () => {
  await open();
  ctrlClick(rows()[0]);
  ctrlClick(rows()[1]);
  await userEvent.keyboard('{Escape}');
  expect(usePopupStore.getState().multi).toEqual([]);
  expect(called('hide_popup')).toHaveLength(0);
  await userEvent.keyboard('{Escape}');
  await vi.waitFor(() => expect(called('hide_popup')).toHaveLength(1));
});

test('image_disables_paste_all', async () => {
  items[1] = makeItem(2, { kind: 'image' });
  await open();
  ctrlClick(rows()[0]);
  ctrlClick(rows()[1]);
  const btn = screen.getByRole('button', { name: 'Paste all' });
  expect(btn).toBeDisabled();
  await userEvent.keyboard('{Enter}');
  await act(async () => {});
  expect(called('paste_all')).toHaveLength(0);
  expect(called('paste_item')).toHaveLength(0);
  // One by one still works with images.
  expect(screen.getByRole('button', { name: 'Paste one by one' })).toBeEnabled();
});

test('search_keeps_multi_and_hides_badges_of_absent_rows', async () => {
  await open();
  ctrlClick(rows()[0]);
  ctrlClick(rows()[1]);
  act(() => usePopupStore.setState({ items: items.slice(1, 4) }));
  expect(usePopupStore.getState().multi).toEqual([1, 2]);
  expect(rows()).toHaveLength(3);
  expect(badge(rows()[0])).toBe('2');
  expect(document.querySelectorAll('.row-badge')).toHaveLength(1);
  expect(screen.getByText(/2 selected/)).toBeInTheDocument();
});

test('reset_clears_multi', async () => {
  await open();
  ctrlClick(rows()[0]);
  act(() => usePopupStore.getState().reset());
  expect(usePopupStore.getState().multi).toEqual([]);
});

test('queue_banner_shows_and_stops', async () => {
  queue = { active: true, next: 2, total: 5 };
  render(<Popup />, { wrapper: TooltipProvider });
  expect(await screen.findByText('Pasting one by one · 2 of 5')).toBeInTheDocument();
  await userEvent.click(screen.getByRole('button', { name: 'Stop' }));
  expect(called('stop_paste_queue')).toHaveLength(1);
});

test('queue_banner_follows_event', async () => {
  render(<Popup />, { wrapper: TooltipProvider });
  await vi.waitFor(() => expect(called('queue_status').length).toBeGreaterThan(0));
  expect(screen.queryByText(/Pasting one by one/)).not.toBeInTheDocument();
  await vi.waitFor(async () => {
    await act(() => emit('queue-changed', { active: true, next: 3, total: 4 }));
    expect(screen.getByText('Pasting one by one · 3 of 4')).toBeInTheDocument();
  });
  await act(() => emit('queue-changed', { active: false, next: 0, total: 0 }));
  await vi.waitFor(() => expect(screen.queryByText(/Pasting one by one/)).not.toBeInTheDocument());
});

test('regression_zero_or_one_picked_keys_unchanged', async () => {
  await open();
  await userEvent.keyboard('{Enter}');
  await vi.waitFor(() => expect(called('paste_item')).toHaveLength(1));
  expect(called('paste_item')[0].args).toMatchObject({ id: 1, plain: false });
  ctrlClick(rows()[1]); // one pick
  await userEvent.keyboard('{Shift>}{Enter}{/Shift}');
  await vi.waitFor(() => expect(called('paste_item')).toHaveLength(2));
  expect(called('paste_item')[1].args).toMatchObject({ id: 2, plain: true }); // ctrl+click also selects
  await userEvent.keyboard('{Control>}3{/Control}');
  await vi.waitFor(() => expect(called('paste_item')).toHaveLength(3));
  expect(called('paste_item')[2].args).toMatchObject({ id: 3 });
  expect(called('paste_all')).toHaveLength(0);
  expect(called('start_paste_queue')).toHaveLength(0);
});

test('deleting_a_picked_item_drops_it_from_the_selection', async () => {
  await open();
  ctrlClick(rows()[0]);
  ctrlClick(rows()[1]);
  ctrlClick(rows()[2]);
  expect(screen.getByText(/3 selected/)).toBeInTheDocument();
  fireEvent.mouseDown(rows()[0]); // select row 1 (plain click)
  await userEvent.keyboard('{Delete}');
  await vi.waitFor(() => expect(called('delete_item')).toHaveLength(1));
  expect(usePopupStore.getState().multi).toEqual([2, 3]);
  expect(usePopupStore.getState().multiKinds[1]).toBeUndefined();
  expect(screen.getByText(/2 selected/)).toBeInTheDocument();
});

test('failed_paste_all_shows_a_note', async () => {
  pasteAllFails = true;
  await open();
  ctrlClick(rows()[0]);
  ctrlClick(rows()[1]);
  await userEvent.keyboard('{Enter}');
  await vi.waitFor(() => expect(usePopupStore.getState().note?.text).toBe('Couldn’t paste the picked items'));
});

test('paste_all_takes_file_items', async () => {
  items[1] = makeItem(2, { kind: 'file', preview: '' });
  await open();
  ctrlClick(rows()[0]);
  ctrlClick(rows()[1]);
  expect(screen.getByRole('button', { name: 'Paste all' })).toBeEnabled();
  await userEvent.keyboard('{Enter}');
  await vi.waitFor(() => expect(called('paste_all')).toEqual([{ cmd: 'paste_all', args: { ids: [1, 2] } }]));
});
