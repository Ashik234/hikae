import { cleanup, render, screen, within } from '@testing-library/react';
import { TooltipProvider } from '@/components/ui/tooltip';
import userEvent from '@testing-library/user-event';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { usePopupStore } from '../store';
import { fakeLayout, makeItem } from '../test-utils';
import type { ItemSummary } from '../types';
import Popup from './Popup';

let searchArgs: Array<{ query: string; filter: string }> = [];
let results: (query: string) => ItemSummary[];
let frequent: ItemSummary[];
let restoreLayout: () => void;

beforeEach(() => {
  restoreLayout = fakeLayout();
  searchArgs = [];
  frequent = [];
  results = () => [];
  usePopupStore.getState().reset();
  usePopupStore.setState({ items: [], frequent: [], boards: [] });
  mockIPC(
    (cmd, args) => {
      if (cmd === 'search_items') {
        const a = args as { query: string; filter: string };
        searchArgs.push(a);
        return results(a.query);
      }
      if (cmd === 'frequent_items') return frequent;
      if (cmd === 'list_boards') return [];
      if (cmd.startsWith('plugin:event')) return 0;
    },
    { shouldMockEvents: true },
  );
  // The IPC mock does not implement listener teardown; unmounting calls it.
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
};

test('typing filters list', async () => {
  results = (q) =>
    q === 'be'
      ? [makeItem(2, { preview: 'beta' })]
      : [makeItem(1, { preview: 'alpha' }), makeItem(2, { preview: 'beta' })];
  await renderPopup();
  expect(await screen.findByText('alpha')).toBeInTheDocument();

  await userEvent.type(screen.getByLabelText('Search'), 'be');

  await vi.waitFor(() => expect(screen.queryByText('alpha')).not.toBeInTheDocument());
  expect(screen.getByText('beta')).toBeInTheDocument();
  expect(searchArgs[searchArgs.length - 1]).toMatchObject({ query: 'be' });
});

test('filter chip sets filter', async () => {
  await renderPopup();
  const links = screen.getByRole('button', { name: 'Links' });
  expect(links).toHaveAttribute('aria-pressed', 'false');

  await userEvent.click(links);

  expect(usePopupStore.getState().filter).toBe('links');
  expect(links).toHaveAttribute('aria-pressed', 'true');
  expect(screen.getByRole('button', { name: 'All' })).toHaveAttribute('aria-pressed', 'false');
  await vi.waitFor(() => expect(searchArgs[searchArgs.length - 1]).toMatchObject({ filter: 'links' }));
});

test('number hints only on first nine rows', async () => {
  results = () => Array.from({ length: 12 }, (_, i) => makeItem(i + 1));
  await renderPopup();
  const rows = await screen.findAllByRole('option');
  expect(rows).toHaveLength(12);
  rows.forEach((row, i) => {
    const hint = row.querySelector('.row-hint');
    if (i < 9) expect(hint).toHaveTextContent(String(i + 1));
    else expect(hint).toBeEmptyDOMElement();
  });
});

test('shelf hidden while searching', async () => {
  frequent = [makeItem(5, { preview: 'often pasted' })];
  await renderPopup();
  const shelf = await screen.findByRole('region', { name: 'Frequent' });
  expect(within(shelf).getByText('often pasted')).toBeInTheDocument();

  await userEvent.type(screen.getByLabelText('Search'), 'x');

  expect(screen.queryByRole('region', { name: 'Frequent' })).not.toBeInTheDocument();
});

test('shelf hidden when empty', async () => {
  await renderPopup();
  expect(screen.queryByRole('region', { name: 'Frequent' })).not.toBeInTheDocument();
  expect(screen.queryByRole('region', { name: 'Boards' })).not.toBeInTheDocument();
});

test('row_meta_shows_copy_count_above_one', async () => {
  results = () => [makeItem(1, { copyCount: 3 }), makeItem(2, { copyCount: 1 })];
  await renderPopup();
  const row1 = await screen.findByRole('option', { name: /item 1/ });
  const row2 = screen.getByRole('option', { name: /item 2/ });
  const meta1 = row1.querySelector('.row-meta') as HTMLElement;
  expect(within(meta1).getByText('×3')).toBeTruthy();
  expect(within(meta1).getByText('×3')).not.toHaveAttribute('title');
  expect(row2.querySelector('.row-meta')?.textContent).not.toMatch(/×/);
  expect(row2.querySelector('.row-copies')).toBeNull();
});

test('files_chip_after_colors', async () => {
  await renderPopup();
  const labels = within(screen.getByRole('group', { name: 'Filter' }))
    .getAllByRole('button')
    .map((b) => b.textContent);
  expect(labels).toEqual(['All', 'Links', 'Images', 'Code', 'Colors', 'Files']);
  await userEvent.click(screen.getByRole('button', { name: 'Files' }));
  await vi.waitFor(() => expect(searchArgs[searchArgs.length - 1]).toMatchObject({ filter: 'files' }));
});

test('footer_hints_are_spans', async () => {
  await renderPopup();
  const footer = screen.getByRole('contentinfo', { name: 'Keyboard shortcuts' });
  expect(footer.children.length).toBeGreaterThan(3);
  for (const c of Array.from(footer.children)) expect(c).toHaveClass('footer-hint');
});
