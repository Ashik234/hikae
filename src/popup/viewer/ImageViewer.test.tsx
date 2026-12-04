import { act, cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { emit } from '@tauri-apps/api/event';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { getCurrentWebviewWindow } from '@tauri-apps/api/webviewWindow';
import App from '../../App';
import { relativeTime } from '../../lib/time';
import { nextImageId, usePopupStore } from '../../store';
import { fakeLayout, makeItem } from '../../test-utils';
import type { ItemDetail, ItemSummary } from '../../types';
import Popup from '../Popup';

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
const detailOf = (summary: ItemSummary): ItemDetail => ({
  summary,
  text: null,
  ocrText: `ocr of ${summary.id}`,
  ocrStatus: 'ok',
  ocrWords: null,
});

beforeEach(() => {
  restoreLayout = fakeLayout();
  calls = [];
  items = [img(1), text(2), img(3)];
  viewerMode = () => null;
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
        case 'paste_item':
          return 'pasted';
        case 'get_settings':
          return { theme: 'system' };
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
  render(<Popup />);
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
  await userEvent.click(within(panel).getByRole('button', { name: 'Copy text' }));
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
