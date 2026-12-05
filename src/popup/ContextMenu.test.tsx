import { cleanup, render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { usePopupStore } from '../store';
import { makeItem } from '../test-utils';
import type { ItemSummary } from '../types';
import ContextMenu from './ContextMenu';

type Call = { cmd: string; args: Record<string, unknown> };
let calls: Call[];

const called = (cmd: string) => calls.filter((c) => c.cmd === cmd);

function open(item: ItemSummary) {
  usePopupStore.setState({ items: [item], frequent: [], boards: [], menu: { id: item.id, x: 20, y: 20 } });
  render(<ContextMenu />);
}

const subLabels = () =>
  within(screen.getByRole('menu', { name: 'Paste as' }))
    .getAllByRole('menuitem')
    .map((m) => m.textContent);

beforeEach(() => {
  calls = [];
  usePopupStore.getState().reset();
  mockIPC((cmd, args) => {
    calls.push({ cmd, args: (args ?? {}) as Record<string, unknown> });
    return cmd === 'paste_item' || cmd === 'paste_item_as' ? 'pasted' : null;
  });
});

afterEach(() => {
  cleanup();
  clearMocks();
});

test('paste_as_submenu_for_text_items', async () => {
  open(makeItem(1));
  await userEvent.hover(screen.getByText('Paste as ▸'));
  expect(subLabels()).toEqual([
    'Plain text',
    'UPPERCASE',
    'lowercase',
    'Title Case',
    'Trimmed',
    'One line',
  ]);
  await userEvent.click(screen.getByText('UPPERCASE'));
  await vi.waitFor(() => expect(called('paste_item_as')).toHaveLength(1));
  expect(called('paste_item_as')[0].args).toEqual({ id: 1, transform: 'upper' });
  expect(screen.queryByRole('menu')).not.toBeInTheDocument();
});

test('plain text entry uses the existing plain paste', async () => {
  open(makeItem(1, { kind: 'code' }));
  await userEvent.click(screen.getByText('Paste as ▸'));
  await userEvent.click(screen.getByText('Plain text'));
  await vi.waitFor(() => expect(called('paste_item')).toHaveLength(1));
  expect(called('paste_item')[0].args).toEqual({ id: 1, plain: true });
  expect(called('paste_item_as')).toHaveLength(0);
});

test('paste_as_hidden_for_images', () => {
  open(makeItem(1, { kind: 'image' }));
  expect(screen.queryByText('Paste as ▸')).not.toBeInTheDocument();
  expect(screen.getByText('Paste')).toBeInTheDocument();
});

test('markdown_link_only_for_links', async () => {
  open(makeItem(1, { kind: 'link' }));
  await userEvent.hover(screen.getByText('Paste as ▸'));
  expect(subLabels()).toEqual([
    'Plain text',
    'UPPERCASE',
    'lowercase',
    'Title Case',
    'Trimmed',
    'One line',
    'Markdown link',
  ]);
  await userEvent.click(screen.getByText('Markdown link'));
  await vi.waitFor(() => expect(called('paste_item_as')[0]?.args).toEqual({ id: 1, transform: 'markdownLink' }));
});

test('submenu_keyboard', async () => {
  open(makeItem(1));
  await userEvent.keyboard('{ArrowDown}{ArrowRight}');
  expect(screen.getByRole('menu', { name: 'Paste as' })).toBeInTheDocument();
  await userEvent.keyboard('{ArrowDown}');
  await userEvent.keyboard('{ArrowLeft}');
  expect(screen.queryByRole('menu', { name: 'Paste as' })).not.toBeInTheDocument();
  await userEvent.keyboard('{ArrowRight}{ArrowDown}{Enter}');
  await vi.waitFor(() => expect(called('paste_item_as')).toHaveLength(1));

  expect(called('paste_item_as')[0].args).toEqual({ id: 1, transform: 'upper' });
});
