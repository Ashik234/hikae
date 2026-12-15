import { cleanup, render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { usePopupStore } from '../store';
import { makeItem } from '../test-utils';
import type { Board, ItemSummary } from '../types';
import ContextMenu from './ContextMenu';
import PopupNote from './PopupNote';

type Call = { cmd: string; args: Record<string, unknown> };
let calls: Call[];
let saveImpl: () => unknown;

const called = (cmd: string) => calls.filter((c) => c.cmd === cmd);

function open(item: ItemSummary, boards: Board[] = []) {
  usePopupStore.setState({ items: [item], frequent: [], boards, menu: { id: item.id, x: 20, y: 20 } });
  render(
    <>
      <ContextMenu />
      <PopupNote />
    </>,
  );
}

const subLabels = () =>
  within(screen.getByRole('menu', { name: 'Paste as' }))
    .getAllByRole('menuitem')
    .map((m) => m.textContent);

beforeEach(() => {
  calls = [];
  detailExists = [true];
  saveImpl = () => 'Hikae-2026-12-05-143207.png';
  usePopupStore.getState().reset();
  mockIPC((cmd, args) => {
    calls.push({ cmd, args: (args ?? {}) as Record<string, unknown> });
    if (cmd === 'save_image_to_downloads') return saveImpl();
    if (cmd === 'item_detail') {
      const id = (args as { id: number }).id;
      const files = detailExists.map((exists, n) => ({ path: `C:\\D\\f${n}.txt`, name: `f${n}.txt`, folder: 'C:\\D', exists }));
      return { summary: makeItem(id), text: null, ocrText: null, ocrStatus: null, ocrWords: null, files, qr: null };
    }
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

test('paste_as_for_colour_items', async () => {
  open(makeItem(1, { kind: 'color' }));
  expect(screen.getByText('Paste')).toBeInTheDocument();
  await userEvent.hover(screen.getByText('Paste as ▸'));
  expect(subLabels()).toEqual(['Plain text', 'HEX', 'RGB', 'HSL']);
  await userEvent.click(screen.getByText('HEX'));
  await vi.waitFor(() => expect(called('paste_item_as')[0]?.args).toEqual({ id: 1, transform: 'colorHex' }));
});

test('paste_as_for_json_items', async () => {
  open(makeItem(1, { kind: 'json' }));
  await userEvent.hover(screen.getByText('Paste as ▸'));
  expect(subLabels()).toEqual([
    'Plain text',
    'Formatted JSON',
    'Minified JSON',
    'UPPERCASE',
    'lowercase',
    'Title Case',
    'Trimmed',
    'One line',
  ]);
  await userEvent.click(screen.getByText('Formatted JSON'));
  await vi.waitFor(() => expect(called('paste_item_as')[0]?.args).toEqual({ id: 1, transform: 'jsonPretty' }));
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

const menuLabels = () => screen.getAllByRole('menuitem').map((m) => m.textContent);

test('image_menu_has_save_and_copy_file', () => {
  open(makeItem(1, { kind: 'image' }));
  const labels = menuLabels();
  const at = labels.indexOf('Preview');
  expect(labels.slice(at + 1, at + 3)).toEqual(['Save to Downloads', 'Copy as file']);
});

test('text_menu_has_no_save_or_copy_file', () => {
  open(makeItem(1));
  expect(screen.queryByText('Save to Downloads')).not.toBeInTheDocument();
  expect(screen.queryByText('Copy as file')).not.toBeInTheDocument();
});

test('save_to_downloads_shows_the_saved_note', async () => {
  open(makeItem(1, { kind: 'image' }));
  await userEvent.click(screen.getByText('Save to Downloads'));
  expect(await screen.findByText('Saved Hikae-2026-12-05-143207.png')).toBeInTheDocument();
  expect(called('save_image_to_downloads')[0].args).toEqual({ id: 1 });
});

test('save_failure_shows_the_error_note', async () => {
  saveImpl = () => {
    throw 'disk full';
  };
  open(makeItem(1, { kind: 'image' }));
  await userEvent.click(screen.getByText('Save to Downloads'));
  expect(await screen.findByText('Couldn’t save the image')).toBeInTheDocument();
});

test('save_failure_logs_only_the_error_kind', async () => {
  const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
  saveImpl = () => {
    throw new Error('C:\\Users\\someone\\Downloads is read-only');
  };
  open(makeItem(1, { kind: 'image' }));
  await userEvent.click(screen.getByText('Save to Downloads'));
  await screen.findByText('Couldn’t save the image');
  expect(warn.mock.calls.flat().map(String).join(' ')).not.toContain('someone');
  warn.mockRestore();
});

test('copy_as_file_shows_the_copied_note', async () => {
  open(makeItem(1, { kind: 'image' }));
  await userEvent.click(screen.getByText('Copy as file'));
  expect(await screen.findByText('Copied as file')).toBeInTheDocument();
  expect(called('copy_image_as_file')[0].args).toEqual({ id: 1 });
});

test('the_note_clears_itself_after_a_moment', async () => {
  open(makeItem(1, { kind: 'image' }));
  await userEvent.click(screen.getByText('Copy as file'));
  await screen.findByText('Copied as file');
  await vi.waitFor(() => expect(screen.queryByText('Copied as file')).not.toBeInTheDocument(), { timeout: 3000 });
});

test('paste_original_link_entry', async () => {
  open(makeItem(1, { kind: 'link', original: 'https://a.test/?utm_source=x', cleaned: 1 }));
  const labels = menuLabels();
  expect(labels[labels.indexOf('Paste as ▸') + 1]).toBe('Paste original link');
  await userEvent.click(screen.getByText('Paste original link'));
  await vi.waitFor(() => expect(called('paste_original_link')).toHaveLength(1));
  expect(called('paste_original_link')[0].args).toEqual({ id: 1 });
  expect(screen.queryByRole('menu')).not.toBeInTheDocument();
});

test('paste_original_link_hidden_without_original', () => {
  open(makeItem(1, { kind: 'link' }));
  expect(screen.queryByText('Paste original link')).not.toBeInTheDocument();
});

test('paste_original_link_hidden_for_non_links', () => {
  open(makeItem(1, { kind: 'text', original: 'https://a.test/?utm_source=x', cleaned: 1 }));
  expect(screen.queryByText('Paste original link')).not.toBeInTheDocument();
});

test('paste_original_link_keyboard', async () => {
  open(makeItem(1, { kind: 'link', original: 'https://a.test/?utm_source=x', cleaned: 1 }));
  await userEvent.keyboard('{ArrowDown}{ArrowDown}{Enter}');
  await vi.waitFor(() => expect(called('paste_original_link')).toHaveLength(1));
});

test('paste_original_link_failure_is_only_logged', async () => {
  const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
  mockIPC((cmd) => {
    if (cmd === 'paste_original_link') throw 'no original';
    return null;
  });
  open(makeItem(1, { kind: 'link', original: 'https://a.test/?utm_source=x', cleaned: 1 }));
  await userEvent.click(screen.getByText('Paste original link'));
  await vi.waitFor(() => expect(warn).toHaveBeenCalled());
  warn.mockRestore();
});

test('pin_uses_pinned_not_snippets', async () => {
  open(makeItem(1, { boardIds: [2] }), [
    { id: 2, name: 'Snippets', position: 0, isSystem: true, isSnippets: true, itemCount: 1 },
    { id: 1, name: 'Pinned', position: 1, isSystem: true, isSnippets: false, itemCount: 0 },
  ]);
  expect(screen.getByText('Pin')).toBeInTheDocument();
  expect(screen.queryByText('Unpin')).not.toBeInTheDocument();
  await userEvent.click(screen.getByText('Pin'));
  await vi.waitFor(() => expect(called('add_to_board')).toHaveLength(1));
  expect(called('add_to_board')[0].args).toEqual({ itemId: 1, boardId: 1 });
  expect(called('remove_from_board')).toHaveLength(0);
});

const SNIPPET_BOARDS: Board[] = [
  { id: 2, name: 'Snippets', position: 0, isSystem: true, isSnippets: true, itemCount: 1 },
  { id: 3, name: 'Work', position: 1, isSystem: false, isSnippets: false, itemCount: 1 },
];

test('snippet_paste_as_has_without_placeholders', async () => {
  open(makeItem(1, { boardIds: [2] }), SNIPPET_BOARDS);
  await userEvent.hover(screen.getByText('Paste as ▸'));
  const labels = subLabels();
  expect(labels[labels.length - 1]).toBe('Without placeholders');
  await userEvent.click(screen.getByText('Without placeholders'));
  await vi.waitFor(() => expect(called('paste_item_as')).toHaveLength(1));
  expect(called('paste_item_as')[0].args).toEqual({ id: 1, transform: 'noPlaceholders' });
  cleanup();
  usePopupStore.getState().reset();
  open(makeItem(1, { boardIds: [3] }), SNIPPET_BOARDS);
  await userEvent.hover(screen.getByText('Paste as ▸'));
  expect(subLabels()).not.toContain('Without placeholders');
});

test('snippet_json_paste_as_keeps_without_placeholders_last', async () => {
  open(makeItem(1, { kind: 'json', boardIds: [2] }), SNIPPET_BOARDS);
  await userEvent.hover(screen.getByText('Paste as ▸'));
  const labels = subLabels();
  expect(labels[labels.length - 1]).toBe('Without placeholders');
});

const fileItem = () => makeItem(1, { kind: 'file', preview: '', files: { firstName: 'a.txt', firstFolder: 'C:\\D', count: 1, dropped: 0 } });
let detailExists: boolean[];

test('file_paste_as_entries', async () => {
  open(fileItem());
  await userEvent.hover(screen.getByText('Paste as ▸'));
  expect(subLabels()).toEqual(['Paths', 'Names', 'Paths in quotes']);
  await userEvent.click(within(screen.getByRole('menu', { name: 'Paste as' })).getByText('Names'));
  expect(called('paste_item_as')).toEqual([{ cmd: 'paste_item_as', args: { id: 1, transform: 'fileNames' } }]);
  cleanup();
  usePopupStore.getState().reset();
  open(fileItem());
  await userEvent.hover(screen.getByText('Paste as ▸'));
  await userEvent.click(within(screen.getByRole('menu', { name: 'Paste as' })).getByText('Paths in quotes'));
  expect(called('paste_item_as')[1].args).toEqual({ id: 1, transform: 'filePathsQuoted' });
  cleanup();
  usePopupStore.getState().reset();
  open(fileItem());
  await userEvent.hover(screen.getByText('Paste as ▸'));
  await userEvent.click(within(screen.getByRole('menu', { name: 'Paste as' })).getByText('Paths'));
  expect(called('paste_item')).toEqual([{ cmd: 'paste_item', args: { id: 1, plain: true } }]);
});

test('show_in_explorer_entry', async () => {
  detailExists = [true];
  open(fileItem());
  const labels = () => screen.getAllByRole('menuitem').map((m) => m.textContent);
  expect(labels()[labels().indexOf('Preview') + 1]).toBe('Show in Explorer');
  const entry = screen.getByText('Show in Explorer');
  await vi.waitFor(() => expect(entry).not.toHaveAttribute('aria-disabled'));
  expect(called('item_detail')).toHaveLength(1);
  await userEvent.click(entry);
  expect(called('show_in_explorer')).toEqual([{ cmd: 'show_in_explorer', args: { id: 1 } }]);
});

test('show_in_explorer_disabled_when_all_missing', async () => {
  detailExists = [false, false];
  open(fileItem());
  await vi.waitFor(() => expect(called('item_detail')).toHaveLength(1));
  await new Promise((r) => setTimeout(r, 20));
  expect(screen.getByText('Show in Explorer')).toHaveAttribute('aria-disabled', 'true');
});

test('menu_has_bordered_surface_slot', () => {
  open(makeItem(1));
  const menu = screen.getByRole('menu', { name: 'Item actions' });
  expect(menu).toHaveAttribute('data-slot', 'menu');
  for (const item of within(menu).getAllByRole('menuitem')) expect(item).toHaveAttribute('data-slot', 'menu-item');
});

test('separator_before_delete_is_not_a_menu_item', async () => {
  open(makeItem(1));
  const menu = screen.getByRole('menu', { name: 'Item actions' });
  const sep = within(menu).getByRole('separator');
  expect(sep.nextElementSibling).toHaveTextContent('Delete');
  expect(within(menu).getAllByRole('menuitem').map((m) => m.textContent)).not.toContain('');
});
