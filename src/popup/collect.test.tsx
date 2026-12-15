import { act, cleanup, render, screen } from '@testing-library/react';
import { TooltipProvider } from '@/components/ui/tooltip';
import userEvent from '@testing-library/user-event';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { emit } from '@tauri-apps/api/event';
import { usePopupStore } from '../store';
import { fakeLayout, makeItem } from '../test-utils';
import type { CollectStatus } from '../types';
import Popup from './Popup';

type Call = { cmd: string; args: Record<string, unknown> };
let calls: Call[];
let status: CollectStatus;
let restoreLayout: () => void;
const called = (cmd: string) => calls.filter((c) => c.cmd === cmd);

beforeEach(() => {
  restoreLayout = fakeLayout();
  calls = [];
  status = { on: false, itemId: null, pieces: 0 };
  usePopupStore.getState().reset();
  usePopupStore.setState({ items: [], frequent: [], boards: [], collect: status });
  mockIPC(
    (cmd, args) => {
      if (cmd.startsWith('plugin:event')) return 0;
      calls.push({ cmd, args: (args ?? {}) as Record<string, unknown> });
      switch (cmd) {
        case 'search_items':
          return [makeItem(1)];
        case 'frequent_items':
        case 'list_boards':
          return [];
        case 'collect_status':
          return status;
        case 'set_collect':
          status = { on: (args as { on: boolean }).on, itemId: null, pieces: 0 };
          return status;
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

test('collect_button_toggles', async () => {
  render(<Popup />, { wrapper: TooltipProvider });
  const btn = await screen.findByRole('button', { name: 'Combine copies' });
  const order = Array.from(document.querySelectorAll('.search > *'));
  expect(order.indexOf(btn)).toBeGreaterThan(order.indexOf(document.querySelector('.chips')!));
  expect(order.indexOf(btn)).toBeLessThan(order.indexOf(screen.getByRole('button', { name: 'Settings' })));
  expect(btn).toHaveAttribute('aria-pressed', 'false');
  expect(btn).not.toHaveAttribute('title');
  await userEvent.click(btn);
  expect(called('set_collect')).toEqual([{ cmd: 'set_collect', args: { on: true } }]);
  await vi.waitFor(() => expect(btn).toHaveAttribute('aria-pressed', 'true'));
  await userEvent.click(btn);
  expect(called('set_collect')[1].args).toEqual({ on: false });
});

test('top_bar_buttons_have_tooltips', async () => {
  render(<Popup />, { wrapper: TooltipProvider });
  const combine = await screen.findByRole('button', { name: 'Combine copies' });
  await userEvent.hover(combine);
  expect(await screen.findByRole('tooltip')).toHaveTextContent('Join the next text copies into one item');

  const gear = screen.getByRole('button', { name: 'Settings' });
  expect(gear).not.toHaveAttribute('title');
  await userEvent.hover(gear);
  await vi.waitFor(() => expect(screen.getByRole('tooltip')).toHaveTextContent('Open settings'));
  const tip = screen.getByRole('tooltip');
  expect(Array.from(tip.querySelectorAll('kbd')).map((k) => k.textContent)).toEqual(['Ctrl', ',']);
});

test('banner_shows_pieces', async () => {
  render(<Popup />, { wrapper: TooltipProvider });
  await vi.waitFor(() => expect(called('collect_status')).toHaveLength(1));
  await act(async () => {}); // let the initial status land before overriding it
  expect(screen.queryByText(/Combining copies/)).not.toBeInTheDocument();
  act(() => usePopupStore.getState().setCollect({ on: true, itemId: 5, pieces: 3 }));
  expect(screen.getByText('Combining copies · 3 copies joined into one item')).toBeInTheDocument();
  await userEvent.click(screen.getByRole('button', { name: 'Stop' }));
  expect(called('set_collect')).toEqual([{ cmd: 'set_collect', args: { on: false } }]);
  await vi.waitFor(() => expect(screen.queryByText(/Combining copies/)).not.toBeInTheDocument());
});

test('zero pieces explains what to do', async () => {
  render(<Popup />, { wrapper: TooltipProvider });
  await vi.waitFor(() => expect(called('collect_status')).toHaveLength(1));
  await act(async () => {}); // let the initial status land before overriding it
  act(() => usePopupStore.getState().setCollect({ on: true, itemId: null, pieces: 0 }));
  await act(async () => {});
  expect(
    screen.getByText("Combining copies · copy text anywhere and it's added to one item"),
  ).toBeInTheDocument();
});

test('one piece is singular', async () => {
  render(<Popup />, { wrapper: TooltipProvider });
  await vi.waitFor(() => expect(called('collect_status')).toHaveLength(1));
  await act(async () => {}); // let the initial status land before overriding it
  act(() => usePopupStore.getState().setCollect({ on: true, itemId: 5, pieces: 1 }));
  await act(async () => {}); // nothing late overwrites it
  expect(screen.getByText('Combining copies · 1 copy joined into one item')).toBeInTheDocument();
});

test('status_follows_event', async () => {
  render(<Popup />, { wrapper: TooltipProvider });
  await vi.waitFor(() => expect(called('collect_status').length).toBeGreaterThan(0));
  // The listener registers asynchronously; keep emitting until it is attached.
  await vi.waitFor(async () => {
    await act(() => emit('collect-changed', { on: true, itemId: 2, pieces: 2 }));
    expect(screen.getByText('Combining copies · 2 copies joined into one item')).toBeInTheDocument();
  });
});
