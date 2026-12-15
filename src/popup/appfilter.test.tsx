import { cleanup, render, screen } from '@testing-library/react';
import { TooltipProvider } from '@/components/ui/tooltip';
import userEvent from '@testing-library/user-event';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { usePopupStore } from '../store';
import { fakeLayout, makeItem } from '../test-utils';
import type { ItemSummary } from '../types';
import ContextMenu from './ContextMenu';
import { appFilterToken, appName, withAppFilter } from './menuActions';
import Popup from './Popup';

let searchArgs: Array<{ query: string; filter: string }> = [];
let calls: string[];
let results: (query: string) => ItemSummary[];
let restoreLayout: () => void;

beforeEach(() => {
  restoreLayout = fakeLayout();
  searchArgs = [];
  calls = [];
  results = () => [];
  usePopupStore.getState().reset();
  usePopupStore.setState({ items: [], frequent: [], boards: [] });
  mockIPC(
    (cmd, args) => {
      calls.push(cmd);
      if (cmd === 'search_items') {
        const a = args as { query: string; filter: string };
        searchArgs.push(a);
        return results(a.query);
      }
      if (cmd === 'frequent_items') return [];
      if (cmd === 'list_boards') return [];
      if (cmd.startsWith('plugin:event')) return 0;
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

test('withAppFilter and appName', () => {
  expect(withAppFilter('', 'chrome')).toBe('app:chrome ');
  expect(withAppFilter('invoice', 'chrome')).toBe('app:chrome invoice');
  expect(withAppFilter('app:code invoice', 'chrome')).toBe('app:chrome invoice');
  expect(appName('WindowsTerminal.exe')).toBe('WindowsTerminal');
  expect(appFilterToken('chrome.exe')).toBe('chrome');
  expect(appFilterToken('code - insiders.exe')).toBe('code');
});

test('click_app_name_filters', async () => {
  results = (q) => (q === '' ? [makeItem(1, { sourceApp: 'chrome.exe' }), makeItem(2)] : [makeItem(1, { sourceApp: 'chrome.exe' })]);
  render(<Popup />, { wrapper: TooltipProvider });
  await usePopupStore.getState().refresh();
  usePopupStore.setState({ selected: 1 });

  await userEvent.click(await screen.findByText('chrome'));

  const input = screen.getByLabelText('Search') as HTMLInputElement;
  expect(input.value).toBe('app:chrome ');
  expect(document.activeElement).toBe(input);
  expect(input.selectionStart).toBe(input.value.length);
  await vi.waitFor(() => expect(searchArgs.some((a) => a.query === 'app:chrome ')).toBe(true));
  expect(calls).not.toContain('paste_item');
  expect(usePopupStore.getState().selected).toBe(0);
});

test('context_menu_show_only_from_app', async () => {
  usePopupStore.setState({ items: [makeItem(1, { sourceApp: 'chrome.exe' })], menu: { id: 1, x: 20, y: 20 } });
  render(
    <>
      <input className="search-input" aria-label="Search" />
      <ContextMenu />
    </>,
  );
  const labels = screen.getAllByRole('menuitem').map((m) => m.textContent);
  expect(labels[labels.indexOf('Preview') + 1]).toBe('Show only from chrome');

  await userEvent.click(screen.getByText('Show only from chrome'));
  expect(usePopupStore.getState().query).toBe('app:chrome ');
  expect(screen.queryByRole('menu')).not.toBeInTheDocument();
  expect((document.activeElement as HTMLInputElement).value).toBe('app:chrome ');
});

test('app_name_with_a_space_filters_on_its_first_word', async () => {
  usePopupStore.setState({ items: [makeItem(1, { sourceApp: 'github desktop.exe' })], menu: { id: 1, x: 20, y: 20 } });
  render(
    <>
      <input className="search-input" aria-label="Search" />
      <ContextMenu />
    </>,
  );
  // The label keeps the full name; the search token is only the part before the space.
  await userEvent.click(screen.getByText('Show only from github desktop'));
  expect(usePopupStore.getState().query).toBe('app:github ');
});

test('click_app_name_with_a_space_filters_on_its_first_word', async () => {
  results = () => [makeItem(1, { sourceApp: 'github desktop.exe' })];
  render(<Popup />, { wrapper: TooltipProvider });
  await usePopupStore.getState().refresh();

  const name = await screen.findByText('github desktop');
  await userEvent.hover(name);
  expect(await screen.findByRole('tooltip')).toHaveTextContent('Show only from github desktop');
  await userEvent.click(name);

  expect((screen.getByLabelText('Search') as HTMLInputElement).value).toBe('app:github ');
  await vi.waitFor(() => expect(searchArgs.some((a) => a.query === 'app:github ')).toBe(true));
});

test('context menu has no app entry without a source app', () => {
  usePopupStore.setState({ items: [makeItem(1)], menu: { id: 1, x: 20, y: 20 } });
  render(<ContextMenu />);
  expect(screen.queryByText(/Show only from/)).not.toBeInTheDocument();
});

test('click_app_name_keeps_the_other_terms', async () => {
  results = () => [makeItem(1, { sourceApp: 'chrome.exe' })];
  render(<Popup />, { wrapper: TooltipProvider });
  await userEvent.type(screen.getByLabelText('Search'), 'invoice receipt');
  await usePopupStore.getState().refresh();

  await userEvent.click(await screen.findByText('chrome'));

  expect((screen.getByLabelText('Search') as HTMLInputElement).value).toBe('app:chrome invoice receipt');
  await vi.waitFor(() => expect(searchArgs.some((a) => a.query === 'app:chrome invoice receipt')).toBe(true));
});
