import { act, cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { emit } from '@tauri-apps/api/event';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { getCurrentWebviewWindow } from '@tauri-apps/api/webviewWindow';
import App from '../../App';
import { relativeTime } from '../../lib/time';
import { nextImageId, usePopupStore } from '../../store';
import { buildTextModel, linesRange } from './textModel';
import { fakeLayout, makeItem } from '../../test-utils';
import type { ItemDetail, ItemSummary } from '../../types';
import Popup from '../Popup';
import { TooltipProvider } from '@/components/ui/tooltip';

vi.mock('@tauri-apps/api/webviewWindow', () => ({ getCurrentWebviewWindow: vi.fn() }));

type Call = { cmd: string; args: Record<string, unknown> };
let calls: Call[];
let items: ItemSummary[];
let viewerMode: () => unknown;
let restoreLayout: () => void;

const called = (cmd: string) => calls.filter((c) => c.cmd === cmd);
const NOW = Date.now();
const img = (id: number, over: Partial<ItemSummary> = {}) =>
  makeItem(id, {
    kind: 'image',
    preview: '',
    imageSize: [3840, 2160],
    byteSize: 1_887_437,
    sourceApp: 'chrome.exe',
    lastCopiedAt: NOW,
    ...over,
  });
const text = (id: number) => makeItem(id);
let detailOver: Partial<ItemDetail> = {};
let settingsOver: Record<string, unknown> = {};
let saveImpl: () => unknown = () => null;
let copyTextImpl: () => unknown = () => null;
const detailOf = (summary: ItemSummary): ItemDetail => ({
  summary,
  text: null,
  ocrText: `ocr of ${summary.id}`,
  ocrStatus: 'ok',
  ocrWords: null,
  files: null,
  qr: null,
  ...detailOver,
});

beforeEach(() => {
  restoreLayout = fakeLayout();
  calls = [];
  items = [img(1), text(2), img(3)];
  viewerMode = () => null;
  detailOver = {};
  settingsOver = {};
  saveImpl = () => null;
  copyTextImpl = () => null;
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
        case 'list_boards':
          return [];
        case 'item_detail': {
          const found = items.find((i) => i.id === (args as { id: number }).id);
          return found ? detailOf(found) : null;
        }
        case 'viewer_mode':
          return viewerMode();
        case 'copy_text':
          return copyTextImpl();
        case 'paste_item':
          return 'pasted';
        case 'save_image_to_downloads':
          return 'Hikae-2026-12-05-143207.png';
        case 'get_settings':
          return { theme: 'system', ...settingsOver };
        case 'set_viewer_panel_width':
          return saveImpl();
        case 'ui_info':
          return { accent: '#112233', backdrop: 'solid' };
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
  render(
    <TooltipProvider delayDuration={0}>
      <Popup />
    </TooltipProvider>,
  );
  await usePopupStore.getState().refresh();
  await screen.findAllByRole('option');
};

/** Opens the viewer on the first item (an image) with Space. */
const openViewer = async () => {
  await renderPopup();
  await userEvent.keyboard(' ');
  return screen.getByRole('dialog', { name: 'Image viewer' });
};

const viewerImage = () => document.querySelector('img.viewer-image') as HTMLImageElement;

test('space_on_image_opens_viewer_and_calls_viewer_mode', async () => {
  await openViewer();
  expect(called('viewer_mode')).toEqual([{ cmd: 'viewer_mode', args: { on: true } }]);
  expect(usePopupStore.getState()).toMatchObject({ viewerOpen: true, viewerItemId: 1, previewOpen: false });
  expect(screen.queryByRole('listbox')).not.toBeInTheDocument();
  expect(viewerImage()).toHaveAttribute('src', 'http://img.localhost/full/1');
});

test('space_on_text_keeps_old_preview', async () => {
  await renderPopup();
  await userEvent.keyboard('{ArrowDown} ');
  expect(usePopupStore.getState()).toMatchObject({ previewOpen: true, viewerOpen: false });
  expect(screen.getByRole('dialog', { name: 'Preview' })).toBeInTheDocument();
  expect(screen.queryByRole('dialog', { name: 'Image viewer' })).not.toBeInTheDocument();
  expect(called('viewer_mode')).toHaveLength(0);
});

test.each(['{Escape}', ' '])('esc_and_space_close_viewer_and_restore (%s)', async (key) => {
  await openViewer();
  await userEvent.keyboard('{ArrowRight}');
  await userEvent.keyboard(key);
  expect(called('viewer_mode').map((c) => c.args)).toEqual([{ on: true }, { on: false }]);
  expect(screen.queryByRole('dialog', { name: 'Image viewer' })).not.toBeInTheDocument();
  expect(await screen.findByRole('listbox')).toBeInTheDocument();
  expect(usePopupStore.getState()).toMatchObject({ viewerOpen: false, viewerItemId: null, selected: 2 });
  expect(document.getElementById('item-3')).toHaveAttribute('aria-selected', 'true');
  expect(called('hide_popup')).toHaveLength(0);
});

test('flip_skips_non_images_and_stops_at_ends', async () => {
  const list = [img(1), text(2), img(3)];
  expect(nextImageId(list, 1, 1)).toBe(3);
  expect(nextImageId(list, 3, 1)).toBeNull();
  expect(nextImageId(list, 3, -1)).toBe(1);
  expect(nextImageId(list, 1, -1)).toBeNull();
  expect(nextImageId(list, 3, 'first')).toBe(1);
  expect(nextImageId(list, 1, 'last')).toBe(3);
  const single = [text(1), img(2), text(3)];
  expect(nextImageId(single, 2, 1)).toBeNull();
  expect(nextImageId(single, 2, -1)).toBeNull();

  // Through the keyboard: each flip moves the list selection too.
  items = [img(1), text(2), img(3), text(4), img(5)];
  await openViewer();
  await userEvent.keyboard('{ArrowRight}');
  expect(usePopupStore.getState()).toMatchObject({ viewerItemId: 3, selected: 2 });
  await userEvent.keyboard('{End}');
  expect(usePopupStore.getState()).toMatchObject({ viewerItemId: 5, selected: 4 });
  await userEvent.keyboard('{ArrowRight}');
  expect(usePopupStore.getState().viewerItemId).toBe(5);
  await userEvent.keyboard('{Home}');
  expect(usePopupStore.getState()).toMatchObject({ viewerItemId: 1, selected: 0 });
  await userEvent.keyboard('{ArrowLeft}');
  expect(usePopupStore.getState().viewerItemId).toBe(1);
  expect(viewerImage()).toHaveAttribute('src', 'http://img.localhost/full/1');
  expect(called('viewer_mode')).toHaveLength(1);
});

test('flip_with_one_image_is_a_no_op', async () => {
  items = [img(1), text(2)];
  await openViewer();
  await userEvent.keyboard('{ArrowRight}{ArrowLeft}{Home}{End}');
  expect(usePopupStore.getState()).toMatchObject({ viewerOpen: true, viewerItemId: 1, selected: 0 });
});

test('flip_preloads_neighbouring_full_images', async () => {
  const preloaded: string[] = [];
  vi.stubGlobal(
    'Image',
    class {
      set src(url: string) {
        preloaded.push(url);
      }
    },
  );
  try {
    items = [img(1), text(2), img(3), text(4), img(5)];
    await openViewer();
    expect(preloaded).toEqual(['http://img.localhost/full/3']);
    await userEvent.keyboard('{ArrowRight}');
    expect(preloaded.slice(1)).toEqual(['http://img.localhost/full/1', 'http://img.localhost/full/5']);
  } finally {
    vi.unstubAllGlobals();
  }
});

test('enter_pastes_viewed_image_shift_enter_pastes_text', async () => {
  await openViewer();
  await userEvent.keyboard('{ArrowRight}{Enter}');
  await vi.waitFor(() => expect(called('paste_item')).toHaveLength(1));
  expect(called('paste_item')[0].args).toEqual({ id: 3, plain: false });
  await userEvent.keyboard('{Shift>}{Enter}{/Shift}');
  await vi.waitFor(() => expect(called('paste_item')).toHaveLength(2));
  expect(called('paste_item')[1].args).toEqual({ id: 3, plain: true });
});

test('info_line_shows_size_bytes_app_and_age', async () => {
  await openViewer();
  const info = screen.getByRole('region', { name: 'Image info' });
  expect(info).toHaveTextContent('3840 × 2160');
  expect(info).toHaveTextContent('1.8 MB');
  expect(info).toHaveTextContent('chrome.exe');
  expect(info).toHaveTextContent(relativeTime(NOW));
});

test('t_toggles_ocr_panel_hidden_by_default', async () => {
  await openViewer();
  expect(screen.queryByRole('region', { name: 'Text in image' })).not.toBeInTheDocument();
  await userEvent.keyboard('t');
  const panel = await screen.findByRole('region', { name: 'Text in image' });
  await vi.waitFor(() => expect(panel).toHaveTextContent('ocr of 1'));
  await userEvent.click(within(panel).getByRole('button', { name: 'Copy all' }));
  expect(called('copy_ocr_text')[0].args).toEqual({ id: 1 });
  await userEvent.keyboard('T');
  expect(screen.queryByRole('region', { name: 'Text in image' })).not.toBeInTheDocument();
  // The "text" button toggles it too.
  await userEvent.click(screen.getByRole('button', { name: 'Show text' }));
  expect(screen.getByRole('region', { name: 'Text in image' })).toBeInTheDocument();
});

test('viewer_closes_when_item_disappears', async () => {
  await openViewer();
  items = [text(2), img(3)];
  await act(() => usePopupStore.getState().refresh());
  expect(usePopupStore.getState()).toMatchObject({ viewerOpen: false, viewerItemId: null });
  expect(screen.queryByRole('dialog', { name: 'Image viewer' })).not.toBeInTheDocument();
  expect(called('viewer_mode').map((c) => c.args)).toEqual([{ on: true }, { on: false }]);
});

test('viewer_keeps_item_by_id_when_list_refreshes', async () => {
  await openViewer();
  items = [text(9), img(1), text(2), img(3)];
  await act(() => usePopupStore.getState().refresh());
  expect(usePopupStore.getState()).toMatchObject({ viewerOpen: true, viewerItemId: 1, selected: 1 });
});

test('viewer_falls_back_when_viewer_mode_fails', async () => {
  const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
  viewerMode = () => Promise.reject('resize failed');
  await openViewer();
  await vi.waitFor(() => expect(warn).toHaveBeenCalled());
  expect(screen.getByRole('dialog', { name: 'Image viewer' })).toBeInTheDocument();
  expect(viewerImage()).toHaveAttribute('src', 'http://img.localhost/full/1');
  await userEvent.keyboard('{Escape}');
  expect(await screen.findByRole('listbox')).toBeInTheDocument();
  warn.mockRestore();
});

test('viewer_shows_loading_until_image_loads', async () => {
  await openViewer();
  expect(screen.getByRole('status')).toHaveTextContent('Loading');
  fireEvent.load(viewerImage());
  expect(screen.queryByRole('status')).not.toBeInTheDocument();
  await userEvent.keyboard('{ArrowRight}');
  expect(screen.getByRole('status')).toHaveTextContent('Loading');
  fireEvent.load(viewerImage());
  expect(screen.queryByRole('status')).not.toBeInTheDocument();
});

test('strip_lists_images_and_jumps_on_click', async () => {
  await openViewer();
  const strip = screen.getByRole('list', { name: 'Images' });
  const thumbs = within(strip).getAllByRole('button', { name: /^Image \d+ of \d+$/ });
  expect(thumbs).toHaveLength(2);
  expect(thumbs[0]).toHaveAttribute('aria-current', 'true');
  expect(thumbs[0].querySelector('img')).toHaveAttribute('src', 'http://img.localhost/thumb/1');
  expect(thumbs[0].querySelector('img')).toHaveAttribute('loading', 'lazy');
  await userEvent.click(thumbs[1]);
  expect(usePopupStore.getState()).toMatchObject({ viewerItemId: 3, selected: 2 });
  expect(thumbs[1]).toHaveAttribute('aria-current', 'true');
  expect(called('viewer_mode')).toHaveLength(1);
});

test('popup_shown_resets_viewer', async () => {
  vi.mocked(getCurrentWebviewWindow).mockReturnValue({ label: 'popup' } as ReturnType<
    typeof getCurrentWebviewWindow
  >);
  render(<App />);
  await screen.findAllByRole('option');
  await userEvent.keyboard(' ');
  expect(screen.getByRole('dialog', { name: 'Image viewer' })).toBeInTheDocument();

  await act(() => emit('popup-shown'));

  expect(usePopupStore.getState()).toMatchObject({ viewerOpen: false, viewerItemId: null });
  expect(screen.queryByRole('dialog', { name: 'Image viewer' })).not.toBeInTheDocument();
  expect(await screen.findByLabelText('Search')).toBeInTheDocument();
});

test('held_space_and_esc_do_not_close_the_viewer', async () => {
  await openViewer();
  fireEvent.keyDown(window, { key: ' ', repeat: true });
  fireEvent.keyDown(window, { key: 'Escape', repeat: true });
  expect(usePopupStore.getState().viewerOpen).toBe(true);
  fireEvent.keyDown(window, { key: ' ' });
  expect(usePopupStore.getState().viewerOpen).toBe(false);
});

test('t_toggles_panel_and_ignores_ime_composition', async () => {
  await openViewer();
  fireEvent.keyDown(window, { key: 't', isComposing: true });
  fireEvent.keyDown(window, { key: 't', keyCode: 229 });
  expect(screen.queryByLabelText('Text in image')).not.toBeInTheDocument();
  fireEvent.keyDown(window, { key: 'T' });
  expect(screen.getByLabelText('Text in image')).toBeInTheDocument();
  fireEvent.keyDown(window, { key: 't' });
  expect(screen.queryByLabelText('Text in image')).not.toBeInTheDocument();
});

test('zoom_keys_and_tab_are_handled_in_viewer', async () => {
  await openViewer();
  fireEvent.keyDown(window, { key: '+' });
  expect(usePopupStore.getState().zoomCmd).toMatchObject({ kind: 'in' });
  fireEvent.keyDown(window, { key: '0' });
  expect(usePopupStore.getState().zoomCmd).toMatchObject({ kind: 'fit' });
  expect(fireEvent.keyDown(window, { key: 'Tab' })).toBe(false); // default prevented
});

// ---- text panel ----
const W = (t: string, x: number, y: number) => ({ t, x, y, w: 30, h: 10 });
const LINE_WORDS = [
  W('alpha', 10, 10),
  W('one', 50, 10),
  W('beta', 10, 22),
  W('two', 50, 22),
  W('gamma', 10, 80),
  W('three', 50, 80),
];
const LINE_TEXT = 'alpha one\nbeta two\ngamma three';
const model = () => buildTextModel(LINE_TEXT, LINE_WORDS);

const openPanel = async (over: Partial<ItemDetail> = { ocrText: LINE_TEXT, ocrWords: LINE_WORDS }) => {
  detailOver = over;
  await openViewer();
  await userEvent.keyboard('t');
  const panel = await screen.findByRole('region', { name: 'Text in image' });
  await within(panel).findAllByRole('button', { name: /./ });
  await vi.waitFor(() => expect(usePopupStore.getState().viewerText?.itemId).toBe(1));
  return panel;
};
const rows = (panel: HTMLElement) =>
  Array.from(panel.querySelectorAll<HTMLElement>('.viewer-row'));

test('panel_rows_have_no_nested_button', async () => {
  const panel = await openPanel();
  expect(rows(panel)).toHaveLength(3);
  expect(panel.querySelectorAll('[role="button"] button')).toHaveLength(0);
  expect(panel.querySelectorAll('.viewer-row button')).toHaveLength(3);
});

test('text_panel_rows_reachable_by_keyboard', async () => {
  const panel = await openPanel();
  const list = within(panel).getByRole('listbox');
  expect(list).toHaveAttribute('tabindex', '0');
  const options = within(list).getAllByRole('option');
  expect(options).toHaveLength(3);
  await userEvent.keyboard('{Tab}');
  expect(list).toHaveFocus();
  expect(list).toHaveAttribute('aria-activedescendant', options[0].id);
  await userEvent.keyboard('{ArrowDown}');
  expect(list).toHaveAttribute('aria-activedescendant', options[1].id);
  await userEvent.keyboard('{ArrowDown}{ArrowDown}');
  expect(list).toHaveAttribute('aria-activedescendant', options[2].id);
  await userEvent.keyboard('{ArrowUp}');
  expect(list).toHaveAttribute('aria-activedescendant', options[1].id);
  await userEvent.keyboard('{Enter}');
  expect(usePopupStore.getState().viewerSelection).toMatchObject(linesRange(model(), 1, 1));
  await userEvent.keyboard('{ArrowUp}');
  await userEvent.keyboard(' ');
  expect(usePopupStore.getState().viewerSelection).toMatchObject(linesRange(model(), 0, 0));
  await userEvent.keyboard('{Control>}c{/Control}');
  await vi.waitFor(() => expect(called('copy_text')[0]?.args).toEqual({ text: 'alpha one' }));
});

test('panel_keys_do_not_flip_images', async () => {
  const panel = await openPanel();
  await userEvent.keyboard('{Tab}');
  expect(within(panel).getByRole('listbox')).toHaveFocus();
  await userEvent.keyboard('{ArrowDown}{ArrowUp}{Enter} ');
  expect(usePopupStore.getState()).toMatchObject({ viewerOpen: true, viewerItemId: 1 });
  expect(called('paste_item')).toHaveLength(0);
  expect(called('viewer_mode')).toHaveLength(1);
});

test('text_list_home_end_move_rows', async () => {
  const panel = await openPanel();
  const list = within(panel).getByRole('listbox');
  const options = within(list).getAllByRole('option');
  await userEvent.keyboard('{Tab}');
  expect(list).toHaveFocus();
  await userEvent.keyboard('{End}');
  expect(list).toHaveAttribute('aria-activedescendant', options[2].id);
  expect(usePopupStore.getState().viewerItemId).toBe(1);
  await userEvent.keyboard('{Home}');
  expect(list).toHaveAttribute('aria-activedescendant', options[0].id);
  expect(usePopupStore.getState().viewerItemId).toBe(1);
});

test('home_end_outside_text_list_still_flip_images', async () => {
  await openPanel();
  expect(screen.getByRole('listbox')).not.toHaveFocus();
  await userEvent.keyboard('{End}');
  expect(usePopupStore.getState().viewerItemId).toBe(3);
  await userEvent.keyboard('{Home}');
  expect(usePopupStore.getState().viewerItemId).toBe(1);
});

const activeCopy = (panel: HTMLElement) =>
  panel.querySelector<HTMLElement>('.viewer-row.active .viewer-row-copy') as HTMLElement;

test('tab_from_text_list_focuses_the_active_line_copy_button', async () => {
  const panel = await openPanel();
  await userEvent.keyboard('{Tab}');
  expect(within(panel).getByRole('listbox')).toHaveFocus();
  await userEvent.keyboard('{ArrowDown}{Tab}');
  expect(activeCopy(panel)).toHaveFocus();
  expect(activeCopy(panel).closest('.viewer-row')).toBe(rows(panel)[1]);
});

test('enter_on_line_copy_button_copies_the_line', async () => {
  const panel = await openPanel();
  await userEvent.keyboard('{Tab}{Tab}{Enter}');
  await vi.waitFor(() => expect(called('copy_text')[0]?.args).toEqual({ text: 'alpha one' }));
  expect(called('paste_item')).toHaveLength(0);
  expect(activeCopy(panel)).toHaveTextContent('Copied');
});

test('space_on_line_copy_button_copies_the_line', async () => {
  const panel = await openPanel();
  await userEvent.keyboard('{Tab}{Tab} ');
  await vi.waitFor(() => expect(called('copy_text')[0]?.args).toEqual({ text: 'alpha one' }));
  expect(called('paste_item')).toHaveLength(0);
  expect(usePopupStore.getState().viewerOpen).toBe(true);
  expect(activeCopy(panel)).toHaveTextContent('Copied');
});

test('shift_tab_from_copy_button_returns_to_the_list', async () => {
  const panel = await openPanel();
  await userEvent.keyboard('{Tab}{Tab}');
  expect(activeCopy(panel)).toHaveFocus();
  await userEvent.keyboard('{Shift>}{Tab}{/Shift}');
  expect(within(panel).getByRole('listbox')).toHaveFocus();
});

test('tab_from_copy_button_leaves_the_panel', async () => {
  const panel = await openPanel();
  await userEvent.keyboard('{Tab}{Tab}{Tab}');
  expect(panel.contains(document.activeElement)).toBe(false);
});

test('no_nested_interactive', async () => {
  const panel = await openPanel();
  expect(panel.querySelectorAll('[role="option"] button')).toHaveLength(0);
  expect(panel.querySelectorAll('[role="option"] [tabindex]')).toHaveLength(0);
  for (const row of rows(panel)) {
    expect(row.querySelector('[role="option"]')).not.toBeNull();
    expect(row.querySelector(':scope > button.viewer-row-copy')).not.toBeNull();
  }
});

test('panel_shows_paragraphs_in_ui_font', async () => {
  const panel = await openPanel();
  expect(panel.querySelector('pre')).toBeNull();
  expect(panel.querySelectorAll('.viewer-para')).toHaveLength(2);
  const r = rows(panel);
  expect(r.map((x) => x.textContent?.trim())).toEqual(['alpha one', 'beta two', 'gamma three']);
});

test('row_hover_sets_hover_line', async () => {
  const panel = await openPanel();
  fireEvent.mouseEnter(rows(panel)[1]);
  expect(usePopupStore.getState().viewerHoverLine).toBe(1);
  fireEvent.mouseLeave(rows(panel)[1]);
  expect(usePopupStore.getState().viewerHoverLine).toBeNull();
});

test('row_click_selects_line_shift_click_extends', async () => {
  const panel = await openPanel();
  const m = model();
  fireEvent.click(rows(panel)[0]);
  expect(usePopupStore.getState().viewerSelection).toMatchObject(linesRange(m, 0, 0));
  fireEvent.click(rows(panel)[2], { shiftKey: true });
  expect(usePopupStore.getState().viewerSelection).toMatchObject(linesRange(m, 0, 2));
  expect(rows(panel).every((x) => x.classList.contains('selected'))).toBe(true);
});

test('shift_click_without_selection_acts_like_click', async () => {
  const panel = await openPanel();
  fireEvent.click(rows(panel)[1], { shiftKey: true });
  expect(usePopupStore.getState().viewerSelection).toMatchObject(linesRange(model(), 1, 1));
});

test('row_copy_icon_copies_one_line', async () => {
  const panel = await openPanel();
  fireEvent.click(rows(panel)[0]);
  const before = usePopupStore.getState().viewerSelection;
  await userEvent.click(within(rows(panel)[1]).getByRole('button', { name: 'Copy line' }));
  await vi.waitFor(() => expect(called('copy_text')).toHaveLength(1));
  expect(called('copy_text')[0].args).toEqual({ text: 'beta two' });
  expect(usePopupStore.getState().viewerSelection).toEqual(before);
});

test('copy_selection_disabled_without_selection', async () => {
  const panel = await openPanel();
  const btn = within(panel).getByRole('button', { name: /^Copy selection/ });
  expect(btn).toBeDisabled();
  fireEvent.click(rows(panel)[0]);
  expect(btn).toBeEnabled();
  await userEvent.click(btn);
  await vi.waitFor(() => expect(btn).toHaveTextContent('Copied'));
  expect(called('copy_text')[0].args).toEqual({ text: 'alpha one' });
});

test('copy_all_unchanged', async () => {
  const panel = await openPanel();
  await userEvent.click(within(panel).getByRole('button', { name: 'Copy all' }));
  expect(called('copy_ocr_text')[0].args).toEqual({ id: 1 });
  await vi.waitFor(() => expect(within(panel).getByRole('button', { name: 'Copied' })).toBeInTheDocument());
});

test('no_word_boxes_rows_and_copy_all_only', async () => {
  const panel = await openPanel({ ocrText: 'one\ntwo', ocrWords: [] });
  const r = rows(panel);
  expect(r).toHaveLength(2);
  fireEvent.click(r[0]);
  expect(usePopupStore.getState().viewerSelection).toBeNull();
  expect(within(panel).queryByRole('button', { name: 'Copy selection' })).not.toBeInTheDocument();
  await userEvent.click(within(r[1]).getByRole('button', { name: 'Copy line' }));
  await vi.waitFor(() => expect(called('copy_text')[0].args).toEqual({ text: 'two' }));
});

test('search_hits_still_marked_in_rows', async () => {
  const panel = await openPanel();
  act(() => usePopupStore.setState({ query: 'beta' }));
  await vi.waitFor(() => expect(panel.querySelector('mark')).toHaveTextContent('beta'));
});

test('copy_failure_shows_couldnt_copy', async () => {
  copyTextImpl = () => Promise.reject('denied');
  const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
  const panel = await openPanel();
  fireEvent.click(rows(panel)[0]);
  await userEvent.click(within(panel).getByRole('button', { name: /^Copy selection/ }));
  await vi.waitFor(() => expect(within(panel).getByRole('button', { name: 'Couldn’t copy' })).toBeInTheDocument());
  warn.mockRestore();
});

test('whitespace_only_ocr_text_shows_no_text_found', async () => {
  detailOver = { ocrText: '   ', ocrWords: [] };
  await openViewer();
  await userEvent.keyboard('t');
  const panel = await screen.findByRole('region', { name: 'Text in image' });
  expect(await within(panel).findByText('No text found in this image.')).toBeInTheDocument();
});

test('copy_all_failure_warns_with_the_error_kind_only', async () => {
  const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
  const panel = await openPanel();
  mockIPC(
    (cmd) => {
      if (cmd.startsWith('plugin:event')) return 0;
      if (cmd === 'copy_ocr_text') return Promise.reject('denied');
      return null;
    },
    { shouldMockEvents: true },
  );
  await userEvent.click(within(panel).getByRole('button', { name: 'Copy all' }));
  await vi.waitFor(() => expect(within(panel).getByRole('button', { name: 'Couldn’t copy' })).toBeInTheDocument());
  expect(warn).toHaveBeenCalledWith('copy failed', 'denied');
  expect(warn.mock.calls.flat().join(' ')).not.toContain('alpha');
  warn.mockRestore();
});

test('viewer_has_save_button', async () => {
  const dialog = await openViewer();
  await userEvent.click(within(dialog).getByRole('button', { name: 'Save to Downloads' }));
  await vi.waitFor(() => expect(called('save_image_to_downloads')[0]?.args).toEqual({ id: 1 }));
  expect(await screen.findByText('Saved Hikae-2026-12-05-143207.png')).toBeInTheDocument();
});

test('viewer_qr_badge_opens_panel_with_qr_line', async () => {
  detailOver = { qr: { text: 'https://a.example/x', secret: false } };
  await openViewer();
  const info = screen.getByRole('region', { name: 'Image info' });
  const badge = await within(info).findByRole('button', { name: 'QR' });
  expect(screen.queryByRole('region', { name: 'Text in image' })).toBeNull();
  await userEvent.click(badge);
  const panel = await screen.findByRole('region', { name: 'Text in image' });
  const line = within(panel).getByText('QR: https://a.example/x');
  // The QR line comes first in the panel, above the text.
  const head = within(panel).getByRole('heading', { name: /Text in image/ });
  expect(head.compareDocumentPosition(line) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  const lines = panel.querySelector('.viewer-lines') as HTMLElement;
  expect(line.compareDocumentPosition(lines) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  expect(within(panel).getByRole('button', { name: 'Open' })).toBeTruthy();
  // A second click keeps the panel open.
  await userEvent.click(badge);
  expect(screen.getByRole('region', { name: 'Text in image' })).toBeTruthy();
});

test('toolbar_buttons_keep_names', async () => {
  const dialog = await openViewer();
  const show = within(dialog).getByRole('button', { name: 'Show text' });
  expect(show).toHaveAttribute('aria-pressed', 'false');
  await userEvent.keyboard('t');
  expect(within(dialog).getByRole('button', { name: 'Hide text' })).toHaveAttribute('aria-pressed', 'true');
  expect(within(dialog).getByRole('button', { name: 'Save to Downloads' })).toHaveTextContent('Save');
  expect(within(dialog).getByRole('button', { name: 'Close viewer' })).toBeTruthy();
});

test('save_has_hint', async () => {
  const dialog = await openViewer();
  await userEvent.hover(within(dialog).getByRole('button', { name: 'Save to Downloads' }));
  expect(await screen.findByRole('tooltip')).toHaveTextContent('Save to Downloads');
});

test('qr_chip_has_hint', async () => {
  detailOver = { qr: { text: 'https://a.example/x', secret: false } };
  const dialog = await openViewer();
  await userEvent.hover(await within(dialog).findByRole('button', { name: 'QR' }));
  expect(await screen.findByRole('tooltip')).toHaveTextContent('QR code found: show its text');
});

test('toolbar_click_keeps_focus', async () => {
  const dialog = await openViewer();
  const before = document.activeElement;
  await userEvent.click(within(dialog).getByRole('button', { name: 'Save to Downloads' }));
  expect(document.activeElement).toBe(before);
});

test('footer_hints_are_spans', async () => {
  const dialog = await openViewer();
  const footer = within(dialog).getByRole('contentinfo', { name: 'Keyboard shortcuts' });
  expect(footer.children.length).toBeGreaterThan(3);
  for (const c of Array.from(footer.children)) expect(c).toHaveClass('footer-hint');
});

test('viewer_has_no_qr_badge_without_codes', async () => {
  await openViewer();
  const info = screen.getByRole('region', { name: 'Image info' });
  // The detail has loaded once the viewer's text model is set.
  await vi.waitFor(() => expect(usePopupStore.getState().viewerText?.itemId).toBe(1));
  expect(within(info).queryByRole('button', { name: 'QR' })).toBeNull();
});

// ---- readable, resizable panel ----
const mainEl = () => document.querySelector('.viewer-main') as HTMLElement;
const panelW = () => mainEl().style.getPropertyValue('--panel-w');
const grip = () => screen.getByRole('separator', { name: 'Resize text panel' });
const openWide = async (stored: number | null = null) => {
  restoreLayout();
  restoreLayout = fakeLayout(1000, 1600);
  settingsOver = { viewerPanelWidth: stored };
  const panel = await openPanel();
  await vi.waitFor(() => expect(panelW()).not.toBe(''));
  return panel;
};
const drag = (moves: number[], end: 'up' | 'lostcapture' = 'up') => {
  fireEvent.pointerDown(grip(), { clientX: 1000, pointerId: 1, pointerType: 'mouse' });
  for (const x of moves) fireEvent.pointerMove(grip(), { clientX: x, pointerId: 1, pointerType: 'mouse' });
  if (end === 'lostcapture') fireEvent.lostPointerCapture(grip(), { pointerId: 1 });
  fireEvent.pointerUp(grip(), { clientX: moves[moves.length - 1], pointerId: 1 });
};

test('panel_opens_at_340_when_nothing_stored', async () => {
  await openWide(null);
  await vi.waitFor(() => expect(called('get_settings').length).toBeGreaterThan(0));
  expect(panelW()).toBe('340px');
});

test('panel_uses_stored_width_clamped', async () => {
  await openWide(1200);
  await vi.waitFor(() => expect(panelW()).toBe('800px'));
});

test('panel_column_is_pixels_not_percent', async () => {
  await openWide(null);
  const style = mainEl().getAttribute('style') ?? '';
  expect(style).toContain('px');
  expect(style).not.toContain('%');
});

test('drag_resizes_and_saves_once', async () => {
  await openWide(null);
  drag([900, 880]);
  expect(panelW()).toBe('460px');
  expect(called('set_viewer_panel_width')).toHaveLength(1);
  expect(called('set_viewer_panel_width')[0].args).toEqual({ px: 460 });
});

test('fractional_pointer_coordinates_save_an_integer_width', async () => {
  await openWide(null);
  drag([950.25, 879.6]); // fractional DPI scaling: 340 + 120.4 = 460.4
  expect(panelW()).toBe('460px');
  expect(grip()).toHaveAttribute('aria-valuenow', '460');
  const saved = called('set_viewer_panel_width');
  expect(saved).toHaveLength(1);
  const px = (saved[0].args as { px: number }).px;
  expect(Number.isInteger(px)).toBe(true);
  expect(px).toBe(460);
});

test('lost_capture_ends_drag_and_saves_once', async () => {
  await openWide(null);
  drag([900], 'lostcapture');
  expect(called('set_viewer_panel_width')).toHaveLength(1);
  expect(called('set_viewer_panel_width')[0].args).toEqual({ px: 440 });
});

test('double_click_resets_to_340', async () => {
  await openWide(600);
  await vi.waitFor(() => expect(panelW()).toBe('600px'));
  fireEvent.doubleClick(grip());
  expect(panelW()).toBe('340px');
  expect(called('set_viewer_panel_width')).toHaveLength(1);
  expect(called('set_viewer_panel_width')[0].args).toEqual({ px: 340 });
});

test('window_shrink_reclamps', async () => {
  await openWide(700);
  await vi.waitFor(() => expect(panelW()).toBe('700px'));
  restoreLayout();
  restoreLayout = fakeLayout(1000, 800);
  act(() => {
    window.dispatchEvent(new Event('resize'));
  });
  expect(panelW()).toBe('400px');
});

test('failed_save_keeps_width', async () => {
  const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
  saveImpl = () => Promise.reject('denied');
  await openWide(null);
  drag([900, 880]);
  await vi.waitFor(() => expect(warn).toHaveBeenCalledWith('panel width save failed', 'denied'));
  expect(panelW()).toBe('460px');
  expect(warn.mock.calls.flat().join(' ')).not.toContain('alpha');
  warn.mockRestore();
});

test('header_shows_line_count', async () => {
  const panel = await openPanel();
  expect(within(panel).getByRole('heading', { name: 'Text in image · 3 lines' })).toBeInTheDocument();
});

test('header_shows_singular_line', async () => {
  const panel = await openPanel({ ocrText: 'only', ocrWords: [] });
  expect(within(panel).getByRole('heading', { name: 'Text in image · 1 line' })).toBeInTheDocument();
});

test('copy_selection_shows_count', async () => {
  const panel = await openPanel();
  const btn = within(panel).getByRole('button', { name: /^Copy selection/ });
  expect(btn).toBeDisabled();
  expect(btn).not.toHaveTextContent('·');
  fireEvent.click(rows(panel)[0]);
  fireEvent.click(rows(panel)[1], { shiftKey: true });
  expect(within(panel).getByRole('button', { name: 'Copy selection · 2' })).toBeEnabled();
});

test('drag_selection_counts_touched_lines', async () => {
  const panel = await openPanel();
  const m = model();
  act(() => usePopupStore.getState().selectWords({ anchor: m.lines[0].words[1], focus: m.lines[1].words[0] }));
  expect(within(panel).getByRole('button', { name: 'Copy selection · 2' })).toBeEnabled();
});

test('row_copy_button_has_icon_and_name', async () => {
  const panel = await openPanel();
  fireEvent.mouseEnter(rows(panel)[0]);
  const btn = within(rows(panel)[0]).getByRole('button', { name: 'Copy line' });
  expect(btn.querySelector('svg')).not.toBeNull();
});

test('touch_drag_neither_resizes_nor_saves', async () => {
  await openWide(null);
  fireEvent.pointerDown(grip(), { clientX: 1000, pointerId: 2, pointerType: 'touch' });
  fireEvent.pointerMove(grip(), { clientX: 800, pointerId: 2, pointerType: 'touch' });
  fireEvent.pointerUp(grip(), { clientX: 800, pointerId: 2, pointerType: 'touch' });
  expect(panelW()).toBe('340px');
  expect(called('set_viewer_panel_width')).toHaveLength(0);
});

test('grip_has_no_tab_stop', async () => {
  await openWide(null);
  expect(grip()).not.toHaveAttribute('tabindex');
});

test('row_copy_flash_keeps_the_label_and_the_button_name', async () => {
  const panel = await openPanel();
  const btn = within(rows(panel)[0]).getByRole('button', { name: 'Copy line' });
  await userEvent.click(btn);
  await vi.waitFor(() => expect(btn).toHaveTextContent('Copied'));
  expect(btn.querySelector('svg')).not.toBeNull();
});
