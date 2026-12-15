import type { VirtualItem } from '@tanstack/react-virtual';
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { usePopupStore } from '../store';
import { fakeLayout, makeItem } from '../test-utils';
import type { ItemDetail, ItemSummary } from '../types';
import { numberHints } from './ItemList';
import { buildTextModel } from './viewer/textModel';
import Popup from './Popup';
import { TooltipProvider } from '@/components/ui/tooltip';

type Call = { cmd: string; args: Record<string, unknown> };
let calls: Call[];
let items: ItemSummary[];
let details: Record<number, ItemDetail>;
let searchImpl: (args: Record<string, unknown>) => ItemSummary[] | Promise<ItemSummary[]>;
let pasteResult: () => Promise<string> | string;
let restoreLayout: () => void;

const called = (cmd: string) => calls.filter((c) => c.cmd === cmd);

beforeEach(() => {
  restoreLayout = fakeLayout();
  calls = [];
  items = Array.from({ length: 12 }, (_, i) => makeItem(i + 1));
  details = {};
  pasteResult = () => 'pasted';
  searchImpl = () => items;
  usePopupStore.getState().reset();
  usePopupStore.setState({ items: [], frequent: [], boards: [] });
  mockIPC(
    (cmd, args) => {
      if (cmd.startsWith('plugin:event')) return 0;
      calls.push({ cmd, args: (args ?? {}) as Record<string, unknown> });
      switch (cmd) {
        case 'search_items':
          return searchImpl((args ?? {}) as Record<string, unknown>);
        case 'frequent_items':
          return [];
        case 'list_boards':
          return [{ id: 9, name: 'Pinned', position: 0, isSystem: true, isSnippets: false, itemCount: 0 }];
        case 'paste_item':
          return pasteResult();
        case 'qr_svg':
          return '<svg viewBox="0 0 29 29"></svg>';
        case 'item_detail':
          return details[(args as { id: number }).id] ?? null;
        case 'delete_item':
          items = items.filter((i) => i.id !== (args as { id: number }).id);
          return null;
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

test('enter pastes selected', async () => {
  await renderPopup();
  await userEvent.keyboard('{ArrowDown}{Enter}');
  expect(called('paste_item')).toEqual([{ cmd: 'paste_item', args: { id: 2, plain: false } }]);
});

test('shift+enter pastes plain', async () => {
  await renderPopup();
  await userEvent.keyboard('{Shift>}{Enter}{/Shift}');
  expect(called('paste_item')[0].args).toEqual({ id: 1, plain: true });
});

test('ctrl+3 pastes third row', async () => {
  await renderPopup();
  await userEvent.keyboard('{Control>}3{/Control}');
  expect(called('paste_item')[0].args).toEqual({ id: 3, plain: false });
});

test('paste in flight ignores further paste keys', async () => {
  let release!: (v: string) => void;
  pasteResult = () => new Promise((r) => (release = r));
  await renderPopup();
  await userEvent.keyboard('{Enter}{Enter}{Control>}2{/Control}');
  expect(called('paste_item')).toHaveLength(1);
  pasteResult = () => 'pasted';
  release('pasted');
  await vi.waitFor(async () => {
    await userEvent.keyboard('{Enter}');
    expect(called('paste_item').length).toBeGreaterThan(1);
  });
});

test('paste rejection keeps popup open without hiding', async () => {
  const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
  pasteResult = () => Promise.reject('no window');
  await renderPopup();
  await userEvent.keyboard('{Enter}');
  await vi.waitFor(() => expect(warn).toHaveBeenCalled());
  expect(called('hide_popup')).toHaveLength(0);
  warn.mockRestore();
});

test('esc order: preview then query then hide', async () => {
  await renderPopup();
  await userEvent.type(screen.getByLabelText('Search'), 'ab');
  usePopupStore.setState({ previewOpen: true });

  await userEvent.keyboard('{Escape}');
  expect(usePopupStore.getState().previewOpen).toBe(false);
  expect(usePopupStore.getState().query).toBe('ab');

  await userEvent.keyboard('{Escape}');
  expect(usePopupStore.getState().query).toBe('');
  expect(called('hide_popup')).toHaveLength(0);

  await userEvent.keyboard('{Escape}');
  await vi.waitFor(() => expect(called('hide_popup')).toHaveLength(1));
});

test('esc_with_tooltip_open_clears_query_once', async () => {
  await renderPopup();
  await userEvent.type(screen.getByLabelText('Search'), 'abc');
  await userEvent.hover(screen.getByRole('button', { name: 'Settings' }));
  await screen.findByRole('tooltip');
  await userEvent.keyboard('{Escape}');
  expect(usePopupStore.getState().query).toBe('');
  expect(called('hide_popup')).toHaveLength(0);
  await vi.waitFor(() => expect(screen.queryByRole('tooltip')).toBeNull());
});

test('esc_with_tooltip_open_and_empty_query_hides_once', async () => {
  await renderPopup();
  await userEvent.hover(screen.getByRole('button', { name: 'Settings' }));
  await screen.findByRole('tooltip');
  await userEvent.keyboard('{Escape}');
  await vi.waitFor(() => expect(called('hide_popup')).toHaveLength(1));
  await vi.waitFor(() => expect(screen.queryByRole('tooltip')).toBeNull());
});

test('esc closes picker and menu before clearing query', async () => {
  await renderPopup();
  usePopupStore.setState({ pickerOpen: true, menu: { id: 1, x: 0, y: 0 }, query: 'q' });
  await userEvent.keyboard('{Escape}');
  expect(usePopupStore.getState().pickerOpen).toBe(false);
  expect(usePopupStore.getState().menu).not.toBeNull();
  await userEvent.keyboard('{Escape}');
  expect(usePopupStore.getState().menu).toBeNull();
  expect(usePopupStore.getState().query).toBe('q');
});

test('space types into non-empty search', async () => {
  await renderPopup();
  await userEvent.type(screen.getByLabelText('Search'), 'a b');
  expect(screen.getByLabelText('Search')).toHaveValue('a b');
  expect(usePopupStore.getState().previewOpen).toBe(false);
});

test('space opens preview when query empty', async () => {
  await renderPopup();
  screen.getByLabelText('Search').focus();
  await userEvent.keyboard(' ');
  expect(usePopupStore.getState().previewOpen).toBe(true);
  expect(screen.getByRole('dialog', { name: 'Preview' })).toBeInTheDocument();
  expect(screen.getByLabelText('Search')).toHaveValue('');
});

test('space toggles preview when list (not search) is focused with a query', async () => {
  await renderPopup();
  await userEvent.type(screen.getByLabelText('Search'), 'x');
  (document.activeElement as HTMLElement).blur();
  await userEvent.keyboard(' ');
  expect(usePopupStore.getState().previewOpen).toBe(true);
});

test('delete removes selected and refreshes', async () => {
  await renderPopup();
  await userEvent.keyboard('{Delete}');
  expect(called('delete_item')[0].args).toEqual({ id: 1 });
  await vi.waitFor(() => expect(usePopupStore.getState().items).toHaveLength(11));
  expect(usePopupStore.getState().items[0].id).toBe(2);
});

test('delete is left to the search box while a query is typed', async () => {
  await renderPopup();
  await userEvent.type(screen.getByLabelText('Search'), 'ab{Delete}');
  expect(called('delete_item')).toHaveLength(0);
});

test('ctrl+p adds to pinned', async () => {
  await renderPopup();
  await userEvent.keyboard('{Control>}p{/Control}');
  await vi.waitFor(() => expect(called('add_to_board')).toHaveLength(1));
  expect(called('add_to_board')[0].args).toEqual({ itemId: 1, boardId: 9 });
});

test('ctrl+b opens picker', async () => {
  await renderPopup();
  await userEvent.keyboard('{Control>}b{/Control}');
  expect(usePopupStore.getState().pickerOpen).toBe(true);
});

test('tab cycles zones', async () => {
  await renderPopup();
  // The shelf is empty here, so Tab goes list -> boards -> list.
  await userEvent.keyboard('{Tab}');
  expect(usePopupStore.getState().zone).toBe('boards');
  await userEvent.keyboard('{Tab}');
  expect(usePopupStore.getState().zone).toBe('list');
  await userEvent.keyboard('{Shift>}{Tab}{/Shift}');
  expect(usePopupStore.getState().zone).toBe('boards');
});

test('double click pastes row', async () => {
  await renderPopup();
  await userEvent.dblClick(screen.getAllByRole('option')[4]);
  expect(called('paste_item')[0].args).toEqual({ id: 5, plain: false });
});

const openPreview = async () => {
  await renderPopup();
  await userEvent.keyboard(' ');
};

test('preview pretty-prints json', async () => {
  items = [makeItem(1, { kind: 'json', preview: '{"a":1}' })];
  details[1] = { summary: items[0], text: '{"a":1,"b":[2]}', ocrText: null, ocrStatus: null, ocrWords: null, files: null, qr: null };
  await openPreview();
  const dialog = screen.getByRole('dialog', { name: 'Preview' });
  await vi.waitFor(() => expect(dialog.textContent).toContain('"b"'));
  expect(dialog.querySelector('pre')?.textContent).toBe('{\n  "a": 1,\n  "b": [\n    2\n  ]\n}');
});

test('preview renders script text escaped', async () => {
  const evil = '<script>alert(1)</script>\nfunction f() { return 1; }';
  items = [makeItem(1, { kind: 'code', preview: evil })];
  details[1] = { summary: items[0], text: evil, ocrText: null, ocrStatus: null, ocrWords: null, files: null, qr: null };
  await openPreview();
  const dialog = screen.getByRole('dialog', { name: 'Preview' });
  await vi.waitFor(() => expect(dialog.textContent).toContain('<script>alert(1)</script>'));
  expect(dialog.querySelector('script')).toBeNull();
});

test('preview image shows full image and copies OCR text', async () => {
  // Space on an image opens the viewer; the preview still shows an image reached with the arrows.
  items = [makeItem(2), makeItem(1, { kind: 'image' })];
  details[1] = { summary: items[1], text: null, ocrText: 'hello ocr', ocrStatus: 'done', ocrWords: null, files: null, qr: null };
  await openPreview();
  await userEvent.keyboard('{ArrowDown}');
  const dialog = screen.getByRole('dialog', { name: 'Preview' });
  expect(dialog.querySelector('img')).toHaveAttribute('src', 'http://img.localhost/full/1');
  await userEvent.click(await screen.findByRole('button', { name: 'Copy text' }));
  expect(called('copy_ocr_text')[0].args).toEqual({ id: 1 });
});

test('preview swatch uses item.color, never preview text', async () => {
  items = [makeItem(1, { kind: 'color', preview: 'url(http://evil)', color: '#3b82f6' })];
  await openPreview();
  const swatch = document.querySelector('.preview-swatch') as HTMLElement;
  expect(swatch.style.background).toMatch(/#3b82f6|rgb\(59, 130, 246\)/);
});

test.each(['Enter', ' ', 'Escape', 'ArrowDown'])('ignores %j during IME composition', async (key) => {
  await renderPopup();
  const ev = new KeyboardEvent('keydown', { key, isComposing: true, bubbles: true, cancelable: true });
  screen.getByLabelText('Search').dispatchEvent(ev);
  expect(ev.defaultPrevented).toBe(false);
  expect(called('paste_item')).toHaveLength(0);
  expect(called('hide_popup')).toHaveLength(0);
  expect(usePopupStore.getState().previewOpen).toBe(false);
  expect(usePopupStore.getState().selected).toBe(0);
});

describe('space while a search is typed (R7)', () => {
  const word = (t: string) => ({ t, x: 10, y: 10, w: 50, h: 20 });
  const image = (id: number) => makeItem(id, { kind: 'image', preview: '', imageSize: [200, 100] });

  beforeEach(() => {
    items = [image(1), image(2), makeItem(3)];
    details[2] = {
      summary: items[1],
      text: null,
      ocrText: 'Invoice total',
      ocrStatus: 'ok',
      ocrWords: [word('Invoice'), word('total')],
      files: null,
      qr: null,
    };
  });

  const typeQuery = async (q: string) => {
    await renderPopup();
    await userEvent.type(screen.getByLabelText('Search'), q);
    await act(() => usePopupStore.getState().settle());
  };

  test('space_after_arrow_opens_viewer_with_query', async () => {
    await typeQuery('inv');
    await userEvent.keyboard('{ArrowDown} ');
    const s = usePopupStore.getState();
    expect(s.viewerOpen).toBe(true);
    expect(s.viewerItemId).toBe(2);
    expect(s.query).toBe('inv');
    await screen.findByRole('dialog', { name: 'Image viewer' });
    // The ZoomLayer gets the query: a box for "Invoice", none for "total".
    await vi.waitFor(() => expect(document.querySelectorAll('.viewer-hit')).toHaveLength(1));
  });

  test('space_after_typing_inserts_space', async () => {
    await typeQuery('inv');
    await userEvent.keyboard(' ');
    expect(screen.getByLabelText('Search')).toHaveValue('inv ');
    expect(usePopupStore.getState().query).toBe('inv ');
    expect(usePopupStore.getState().viewerOpen).toBe(false);
  });

  test('typing_after_arrow_clears_navigation', async () => {
    await typeQuery('inv');
    await userEvent.keyboard('{ArrowDown}o ');
    expect(screen.getByLabelText('Search')).toHaveValue('invo ');
    expect(usePopupStore.getState().viewerOpen).toBe(false);
  });

  test('backspace_after_arrow_clears_navigation', async () => {
    await typeQuery('inv');
    await userEvent.keyboard('{ArrowDown}{Backspace} ');
    expect(screen.getByLabelText('Search')).toHaveValue('in ');
    expect(usePopupStore.getState().viewerOpen).toBe(false);
  });

  test('space_after_arrow_toggles_preview_for_other_kinds', async () => {
    await typeQuery('inv');
    await userEvent.keyboard('{ArrowDown}{ArrowDown} ');
    expect(usePopupStore.getState().previewOpen).toBe(true);
    expect(usePopupStore.getState().viewerOpen).toBe(false);
    await userEvent.keyboard(' ');
    expect(usePopupStore.getState().previewOpen).toBe(false);
    expect(usePopupStore.getState().query).toBe('inv');
  });

  test('footer_hint_names_the_arrow_while_searching', async () => {
    await renderPopup();
    const footer = screen.getByRole('contentinfo', { name: 'Keyboard shortcuts' });
    expect(footer.textContent).toContain('Space preview');
    expect(footer.textContent).not.toContain('↓Space');
    await userEvent.type(screen.getByLabelText('Search'), 'inv');
    expect(screen.getByRole('contentinfo', { name: 'Keyboard shortcuts' }).textContent).toContain('↓Space preview');
  });

  test('space_after_closing_the_viewer_reopens_it', async () => {
    await typeQuery('inv');
    await userEvent.keyboard('{ArrowDown} ');
    expect(usePopupStore.getState().viewerOpen).toBe(true);
    await userEvent.keyboard(' ');
    expect(usePopupStore.getState().viewerOpen).toBe(false);
    await userEvent.keyboard(' ');
    expect(usePopupStore.getState().viewerOpen).toBe(true);
    expect(usePopupStore.getState().query).toBe('inv');
  });
});

test('numberHints with scrollTop > 0 skips scrolled-off rows', () => {
  const row = (index: number): VirtualItem =>
    ({ index, start: 4 + index * 52, size: 52, end: 4 + (index + 1) * 52, key: index, lane: 0 }) as VirtualItem;
  const rows = Array.from({ length: 16 }, (_, i) => row(i));
  // scrollTop 110: row 2 starts at 108 (>= 109? no) -> first fully-top-visible row is 3 (start 160).
  const hints = numberHints(rows, 110, 300);
  expect(hints.get(0)).toBeUndefined();
  expect(hints.get(2)).toBeUndefined();
  expect(hints.get(3)).toBe(1);
  expect(hints.get(4)).toBe(2);
  // viewport 300: rows whose midpoint (start + 26) <= 410 -> index <= 7
  expect(hints.get(7)).toBe(5);
  expect(hints.get(8)).toBeUndefined();
});

describe('keyboard actions wait for fresh results', () => {
  const deferredSearch = () => {
    let resolve!: (v: ItemSummary[]) => void;
    const promise = new Promise<ItemSummary[]>((r) => (resolve = r));
    return { promise, resolve };
  };
  const press = (init: KeyboardEventInit) => fireEvent.keyDown(window, init);

  test('enter_after_fast_typing_pastes_fresh_top', async () => {
    items = [makeItem(1), makeItem(2)];
    await renderPopup();
    const d = deferredSearch();
    searchImpl = (a) => (a.query === 'inv' ? d.promise : items);
    act(() => usePopupStore.getState().setQuery('inv'));
    press({ key: 'Enter' });
    await vi.waitFor(() => expect(called('search_items').some((c) => c.args.query === 'inv')).toBe(true));
    expect(called('paste_item')).toHaveLength(0);
    d.resolve([makeItem(99)]);
    await vi.waitFor(() => expect(called('paste_item')).toHaveLength(1));
    expect(called('paste_item')[0].args).toEqual({ id: 99, plain: false });
  });

  test('ctrl_digit_waits_for_refresh', async () => {
    items = [makeItem(1), makeItem(2)];
    await renderPopup();
    const d = deferredSearch();
    searchImpl = (a) => (a.query === 'inv' ? d.promise : items);
    act(() => usePopupStore.getState().setQuery('inv'));
    press({ key: '1', ctrlKey: true });
    await vi.waitFor(() => expect(called('search_items').some((c) => c.args.query === 'inv')).toBe(true));
    expect(called('paste_item')).toHaveLength(0);
    d.resolve([makeItem(99)]);
    await vi.waitFor(() => expect(called('paste_item')).toHaveLength(1));
    expect(called('paste_item')[0].args).toEqual({ id: 99, plain: false });
  });

  test('summon_does_not_paste_previous_session_result', async () => {
    items = [makeItem(1), makeItem(2)];
    await renderPopup();
    const d = deferredSearch();
    searchImpl = () => d.promise;
    act(() => usePopupStore.getState().reset());
    expect(usePopupStore.getState().items).toEqual([]);
    expect(usePopupStore.getState().pending).toBe(true);
    press({ key: 'Enter' });
    void usePopupStore.getState().refresh();
    await Promise.resolve();
    expect(called('paste_item')).toHaveLength(0);
    d.resolve([makeItem(50)]);
    await vi.waitFor(() => expect(called('paste_item')).toHaveLength(1));
    expect(called('paste_item')[0].args).toEqual({ id: 50, plain: false });
  });

  test('repeated enter during the wait pastes once', async () => {
    await renderPopup();
    const d = deferredSearch();
    searchImpl = () => d.promise;
    act(() => usePopupStore.getState().setQuery('x'));
    press({ key: 'Enter' });
    press({ key: 'Enter' });
    d.resolve([makeItem(7)]);
    await vi.waitFor(() => expect(called('paste_item')).toHaveLength(1));
    await new Promise((r) => setTimeout(r, 50));
    expect(called('paste_item')).toHaveLength(1);
  });
});

describe('empty state while results load', () => {
  const EMPTY = /Nothing here yet/;
  const pendingSummon = async () => {
    await renderPopup();
    let resolve!: (v: ItemSummary[]) => void;
    searchImpl = () => new Promise<ItemSummary[]>((r) => (resolve = r));
    act(() => usePopupStore.getState().reset());
    void usePopupStore.getState().refresh();
    return () => resolve;
  };

  test('hidden while the post-summon search is pending', async () => {
    await pendingSummon();
    expect(screen.queryByText(EMPTY)).toBeNull();
    expect(screen.queryAllByRole('option')).toHaveLength(0);
  });

  test('shown once the search resolves empty', async () => {
    const resolveOf = await pendingSummon();
    await act(async () => resolveOf()([]));
    expect(await screen.findByText(EMPTY)).toBeInTheDocument();
  });

  test('rows render once the search resolves with items', async () => {
    const resolveOf = await pendingSummon();
    await act(async () => resolveOf()([makeItem(1), makeItem(2)]));
    expect(await screen.findAllByRole('option')).not.toHaveLength(0);
    expect(screen.queryByText(EMPTY)).toBeNull();
  });
});

describe('Settings from the popup (gear and Ctrl+,)', () => {
  const settled = () => vi.waitFor(() => expect(called('hide_popup')).toHaveLength(1));

  test('gear_opens_settings_and_hides_popup', async () => {
    await renderPopup();
    const gear = screen.getByRole('button', { name: 'Settings' });
    expect(gear.hasAttribute('data-tauri-drag-region')).toBe(false);
    expect(gear.getAttribute('tabindex')).toBe('-1');
    await userEvent.click(gear);
    await settled();
    expect(calls.map((c) => c.cmd).filter((c) => c === 'open_settings' || c === 'hide_popup')).toEqual([
      'open_settings',
      'hide_popup',
    ]);
    expect(called('popup_drag_begin')).toHaveLength(0);
  });

  test('ctrl_comma_opens_settings_from_list', async () => {
    await renderPopup();
    await userEvent.keyboard('{Control>},{/Control}');
    await settled();
    expect(called('open_settings')).toHaveLength(1);
    expect(screen.getByLabelText('Search')).toHaveValue('');
  });

  test('ctrl_comma_opens_settings_from_viewer', async () => {
    await renderPopup();
    await act(async () => usePopupStore.setState({ viewerOpen: true, viewerItemId: 1 }));
    expect(usePopupStore.getState().viewerOpen).toBe(true);
    fireEvent.keyDown(window, { key: ',', ctrlKey: true });
    await settled();
    expect(called('open_settings')).toHaveLength(1);
    expect(usePopupStore.getState().viewerOpen).toBe(true);
  });

  test('footer_shows_settings_hint', async () => {
    await renderPopup();
    expect(screen.getByRole('contentinfo', { name: 'Keyboard shortcuts' }).textContent).toContain('Ctrl , settings');
  });
});

describe('viewer text selection keys', () => {
  const WORDS = [
    { t: 'Hello', x: 0, y: 0, w: 50, h: 10 },
    { t: 'world', x: 60, y: 0, w: 50, h: 10 },
    { t: 'second', x: 0, y: 20, w: 60, h: 10 },
    { t: 'line', x: 70, y: 20, w: 40, h: 10 },
  ];
  const model = () => buildTextModel('Hello world\nsecond line', WORDS);
  const state = () => usePopupStore.getState();

  const openViewerWithText = async (panel = true) => {
    items = [makeItem(1, { kind: 'image', preview: '', imageSize: [200, 100] }), makeItem(2, { kind: 'image', preview: '', imageSize: [200, 100] })];
    await renderPopup();
    await act(async () => {
      state().openViewer(1);
      usePopupStore.setState({ viewerPanelOpen: panel });
      state().setViewerText(1, model(), WORDS);
    });
  };
  const key = (k: string, init: KeyboardEventInit = {}) => {
    const ev = new KeyboardEvent('keydown', { key: k, bubbles: true, cancelable: true, ...init });
    act(() => {
      window.dispatchEvent(ev);
    });
    return ev;
  };

  test('ctrl_c_copies_selection', async () => {
    await openViewerWithText();
    act(() => state().selectWords({ anchor: 0, focus: 1 }));
    const ev = key('c', { ctrlKey: true });
    expect(ev.defaultPrevented).toBe(true);
    await vi.waitFor(() => expect(called('copy_text')).toHaveLength(1));
    expect(called('copy_text')[0].args).toEqual({ text: 'Hello world' });
  });

  test('ctrl_c_without_selection_is_not_swallowed', async () => {
    await openViewerWithText();
    const ev = key('c', { ctrlKey: true });
    expect(ev.defaultPrevented).toBe(false);
    expect(called('copy_text')).toHaveLength(0);
  });

  test('ctrl_c_with_panel_closed_does_nothing', async () => {
    await openViewerWithText(false);
    act(() => state().selectWords({ anchor: 0, focus: 1 }));
    key('c', { ctrlKey: true });
    expect(called('copy_text')).toHaveLength(0);
  });

  test('ctrl_a_selects_all_words', async () => {
    await openViewerWithText();
    const ev = key('a', { ctrlKey: true });
    expect(ev.defaultPrevented).toBe(true);
    expect(state().viewerSelection).toEqual({ itemId: 1, anchor: 0, focus: 3 });
  });

  test('ctrl_a_without_words_is_not_swallowed', async () => {
    await openViewerWithText();
    act(() => state().setViewerText(1, buildTextModel('', []), []));
    const ev = key('a', { ctrlKey: true });
    expect(ev.defaultPrevented).toBe(false);
    expect(state().viewerSelection).toBeNull();
  });

  test('ctrl_a_with_panel_closed_does_nothing', async () => {
    await openViewerWithText(false);
    key('a', { ctrlKey: true });
    expect(state().viewerSelection).toBeNull();
  });

  test('esc_clears_selection_then_closes', async () => {
    await openViewerWithText();
    act(() => state().selectWords({ anchor: 0, focus: 1 }));
    key('Escape');
    expect(state().viewerSelection).toBeNull();
    expect(state().viewerOpen).toBe(true);
    key('Escape');
    expect(state().viewerOpen).toBe(false);
  });

  test('space_closes_viewer_even_with_selection', async () => {
    await openViewerWithText();
    act(() => state().selectWords({ anchor: 0, focus: 1 }));
    key(' ');
    expect(state().viewerOpen).toBe(false);
  });

  test('closing_panel_clears_selection', async () => {
    await openViewerWithText();
    act(() => state().selectWords({ anchor: 0, focus: 1 }));
    key('T');
    expect(state().viewerPanelOpen).toBe(false);
    expect(state().viewerSelection).toBeNull();
  });

  test('flip_clears_selection', async () => {
    await openViewerWithText();
    act(() => state().selectWords({ anchor: 0, focus: 1 }));
    key('ArrowRight');
    expect(state().viewerItemId).toBe(2);
    expect(state().viewerSelection).toBeNull();
  });

  test('selected_text_is_null_for_another_item', async () => {
    await openViewerWithText();
    act(() => state().selectWords({ anchor: 0, focus: 1 }));
    expect(state().selectedText()).toBe('Hello world');
    act(() => usePopupStore.setState({ viewerItemId: 2 }));
    expect(state().selectedText()).toBeNull();
  });

  test('footer_shows_selection_hints_only_with_panel_open', async () => {
    await openViewerWithText();
    const text = () => screen.getByRole('contentinfo', { name: 'Keyboard shortcuts' }).textContent;
    expect(text()).toContain('drag text to select');
    expect(text()).toContain('Shift drag move');
    expect(text()).toContain('Ctrl C copy');
    key('T');
    expect(text()).not.toContain('drag text to select');
  });
});

describe('QR code', () => {
  test('ctrl_q_opens_the_preview_in_qr_mode', async () => {
    await renderPopup();
    screen.getByLabelText('Search').focus();
    await userEvent.keyboard('{Control>}q{/Control}');
    expect(usePopupStore.getState().previewOpen).toBe(true);
    expect(await screen.findByRole('img', { name: 'QR code' })).toBeInTheDocument();
    expect(screen.getByLabelText('Search')).toHaveValue('');
    await userEvent.keyboard('{Control>}q{/Control}');
    expect(screen.queryByRole('img', { name: 'QR code' })).toBeNull();
    expect(usePopupStore.getState().previewOpen).toBe(true);
  });

  test('esc_closes_the_qr_first', async () => {
    await renderPopup();
    screen.getByLabelText('Search').focus();
    await userEvent.keyboard('{Control>}q{/Control}');
    await screen.findByRole('img', { name: 'QR code' });
    await userEvent.keyboard('{Escape}');
    expect(usePopupStore.getState().qrShown).toBe(false);
    expect(usePopupStore.getState().previewOpen).toBe(true);
    await userEvent.keyboard('{Escape}');
    expect(usePopupStore.getState().previewOpen).toBe(false);
    expect(called('hide_popup')).toHaveLength(0);
  });

  test('esc_closes_a_menu_over_the_qr_first', async () => {
    await renderPopup();
    screen.getByLabelText('Search').focus();
    await userEvent.keyboard('{Control>}q{/Control}');
    await screen.findByRole('img', { name: 'QR code' });
    act(() => usePopupStore.setState({ menu: { id: 1, x: 0, y: 0 } }));
    await userEvent.keyboard('{Escape}');
    expect(usePopupStore.getState().menu).toBeNull();
    expect(usePopupStore.getState().qrShown).toBe(true);
    expect(usePopupStore.getState().previewOpen).toBe(true);
    act(() => usePopupStore.setState({ pickerOpen: true, pickerItemId: 1 }));
    await userEvent.keyboard('{Escape}');
    expect(usePopupStore.getState().pickerOpen).toBe(false);
    expect(usePopupStore.getState().qrShown).toBe(true);
    await userEvent.keyboard('{Escape}');
    expect(usePopupStore.getState().qrShown).toBe(false);
  });

  test('ctrl_q_on_image_row_does_nothing', async () => {
    items = [makeItem(1, { kind: 'image' })];
    await renderPopup();
    screen.getByLabelText('Search').focus();
    await userEvent.keyboard('{Control>}q{/Control}');
    expect(usePopupStore.getState().previewOpen).toBe(false);
    expect(usePopupStore.getState().qrShown).toBe(false);
  });
});
