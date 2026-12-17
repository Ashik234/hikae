import { act, cleanup, render } from '@testing-library/react';
import { emit } from '@tauri-apps/api/event';
import { TooltipProvider } from '@/components/ui/tooltip';
import userEvent from '@testing-library/user-event';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { usePopupStore } from '../../store';
import { fakeLayout, makeItem } from '../../test-utils';
import type { Board, ItemSummary } from '../../types';
import Popup from '../Popup';
import { presentSteps, useTourStore } from './tourState';
import { stopKeyGuard } from './TourOverlay';

const SNIPPETS: Board = { id: 2, name: 'Snippets', position: 0, isSystem: true, isSnippets: true, itemCount: 1 };
const WORK: Board = { id: 5, name: 'Work', position: 1, isSystem: false, isSnippets: false, itemCount: 0 };

let calls: Array<{ cmd: string; args: unknown }> = [];
let items: ItemSummary[];
let boards: Board[];
let settings: { tourSeen: boolean; welcomeDone: boolean } | undefined;
let settingsGate: Promise<void>;
let saveFails: boolean;
let restoreLayout: () => void;
let restoreRect: () => void;

const tour = () => useTourStore.getState();
const popup = () => usePopupStore.getState();
const seenSaves = () => calls.filter((c) => c.cmd === 'set_tour_seen');

function stubRect(): () => void {
  const proto = HTMLElement.prototype;
  const prev = proto.getBoundingClientRect;
  proto.getBoundingClientRect = () => ({ x: 0, y: 0, top: 0, left: 0, right: 100, bottom: 20, width: 100, height: 20, toJSON() {} });
  return () => {
    proto.getBoundingClientRect = prev;
  };
}

beforeEach(() => {
  restoreLayout = fakeLayout();
  restoreRect = stubRect();
  calls = [];
  items = [makeItem(1)];
  boards = [SNIPPETS, WORK];
  settings = { tourSeen: false, welcomeDone: true };
  settingsGate = Promise.resolve();
  saveFails = false;
  usePopupStore.getState().reset();
  usePopupStore.setState({ items: [], frequent: [], boards: [] });
  useTourStore.setState(useTourStore.getInitialState(), true);
  mockIPC(
    async (cmd, args) => {
      calls.push({ cmd, args });
      if (cmd === 'get_settings') {
        await settingsGate;
        return settings;
      }
      if (cmd === 'set_tour_seen') {
        if (saveFails) throw new Error('disk full');
        return;
      }
      if (cmd === 'search_items') return items;
      if (cmd === 'frequent_items') return [];
      if (cmd === 'list_boards') return boards;
      if (cmd.startsWith('plugin:event')) return 0;
    },
    { shouldMockEvents: true },
  );
  (window as unknown as { __TAURI_EVENT_PLUGIN_INTERNALS__: Record<string, unknown> })
    .__TAURI_EVENT_PLUGIN_INTERNALS__.unregisterListener = () => {};
});

afterEach(() => {
  cleanup();
  stopKeyGuard(); // the unmounted overlay's after-tour key guard
  clearMocks();
  restoreLayout();
  restoreRect();
});

/** Renders the popup and waits for the settings and the list. */
async function mount(waitSettings = true) {
  render(<Popup />, { wrapper: TooltipProvider });
  await popup().refresh();
  if (waitSettings) await vi.waitFor(() => expect(tour().settingsLoaded).toBe(true));
}

/** Mounts, shows the popup and waits until the tour runs at `step`. */
async function startAt(step: number) {
  await mount();
  await show();
  await vi.waitFor(() => expect(tour().step).toBe(0));
  if (step > 0) await act(async () => useTourStore.setState({ step }));
}

/** Lets the deferred start check run, inside act so React updates are flushed. */
const settle = () => act(() => new Promise<void>((r) => setTimeout(r, 30)));
const show = () => act(async () => tour().setVisible(true));
const hide = () => act(async () => tour().setVisible(false));
const patch = (s: Partial<ReturnType<typeof popup>>) => act(async () => usePopupStore.setState(s));

describe('start rules', () => {
  it('starts on the first show with an item', async () => {
    await mount();
    await patch({ query: 'abc', selected: 0 });
    await show();
    await vi.waitFor(() => expect(tour().step).toBe(0));
    expect(popup().query).toBe('');
    expect(popup().selected).toBe(0);
  });

  it('does not start with an empty list', async () => {
    items = [];
    await mount();
    await show();
    await settle();
    expect(tour().step).toBeNull();
  });

  it('leaves the popup untouched when no target is present', async () => {
    restoreRect(); // every target is zero-sized
    await mount();
    await show();
    await settle();
    expect(tour().step).toBeNull();
    await act(async () => popup().setQuery('a'));
    await settle();
    await settle();
    expect(popup().query).toBe('a');
    expect(tour().step).toBeNull();
  });

  it('does not start when seen', async () => {
    settings = { tourSeen: true, welcomeDone: true };
    await mount();
    await show();
    await settle();
    expect(tour().step).toBeNull();
  });

  it('does not start before Welcome is done', async () => {
    settings = { tourSeen: false, welcomeDone: false };
    await mount();
    await show();
    await settle();
    expect(tour().step).toBeNull();
  });

  it.each([
    ['viewer', { viewerOpen: true }],
    ['preview', { previewOpen: true }],
    ['menu', { menu: { id: 1, x: 0, y: 0 } }],
    ['picker', { pickerOpen: true }],
    ['multi-selection', { multi: [1] }],
  ])('does not start while the %s is open', async (_name, state) => {
    await mount();
    await patch(state);
    await show();
    await settle();
    expect(tour().step).toBeNull();
  });

  it('starts when settings arrive late', async () => {
    let open!: () => void;
    settingsGate = new Promise((r) => (open = r));
    await mount(false);
    await show();
    await settle();
    expect(tour().step).toBeNull();
    await act(async () => open());
    await vi.waitFor(() => expect(tour().step).toBe(0));
  });

  it('stays stopped when late settings say seen', async () => {
    let open!: () => void;
    settingsGate = new Promise((r) => (open = r));
    settings = { tourSeen: true, welcomeDone: true };
    await mount(false);
    await show();
    await act(async () => open());
    await vi.waitFor(() => expect(tour().settingsLoaded).toBe(true));
    await settle();
    expect(tour().step).toBeNull();
  });
});

describe('running', () => {
  it('arrows and Enter move, Escape ends and saves', async () => {
    await startAt(0);
    const user = userEvent.setup();
    await user.keyboard('{ArrowRight}');
    expect(tour().step).toBe(1);
    await user.keyboard('{Enter}');
    expect(tour().step).toBe(2);
    await user.keyboard('{ArrowLeft}');
    expect(tour().step).toBe(1);
    await user.keyboard('{Escape}');
    expect(tour().step).toBeNull();
    expect(tour().seenThisRun).toBe(true);
    expect(seenSaves()).toHaveLength(1);
    expect(seenSaves()[0].args).toEqual({ seen: true });
  });

  it('swallows every other key', async () => {
    await startAt(1);
    const user = userEvent.setup();
    await user.keyboard('{Delete}');
    await user.keyboard('x');
    await user.keyboard(' ');
    await user.keyboard('{Control>}b{/Control}');
    await user.keyboard('{Control>},{/Control}');
    const forbidden = ['delete_item', 'add_to_board', 'open_settings', 'paste_item', 'paste_all'];
    expect(calls.filter((c) => forbidden.includes(c.cmd))).toEqual([]);
    expect(popup().query).toBe('');
    expect(popup().previewOpen).toBe(false);
    expect(tour().step).toBe(1);
  });

  it('skips a step whose target is missing', async () => {
    boards = [WORK];
    await startAt(4);
    expect(presentSteps()).toHaveLength(7);
    await act(async () => tour().next());
    expect(tour().step).toBe(6);
  });

  it('back on the first present step does nothing', async () => {
    await startAt(0);
    await act(async () => tour().back());
    expect(tour().step).toBe(0);
  });

  it('next past the last step finishes', async () => {
    await startAt(7);
    await act(async () => tour().next());
    expect(tour().step).toBeNull();
    expect(seenSaves()).toHaveLength(1);
    expect(seenSaves()[0].args).toEqual({ seen: true });
  });

  it('Enter on a focused tour button leaves the click to the button', async () => {
    await startAt(0);
    const button = document.createElement('button');
    button.setAttribute('data-tour-action', 'next');
    document.body.append(button);
    button.focus();
    const ev = new KeyboardEvent('keydown', { key: 'Enter', cancelable: true });
    window.dispatchEvent(ev);
    expect(ev.defaultPrevented).toBe(false);
    expect(tour().step).toBe(0);
    button.remove();
  });
});

describe('hide, resume and save', () => {
  it('hiding mid-tour resumes at the same step', async () => {
    await startAt(4);
    await hide();
    expect(tour().step).toBeNull();
    expect(tour().resumeStep).toBe(4);
    await show();
    await vi.waitFor(() => expect(tour().step).toBe(4));
  });

  it('resume waits for an item', async () => {
    await startAt(4);
    await hide();
    await patch({ items: [] });
    await show();
    await settle();
    expect(tour().step).toBeNull();
    await patch({ items: [makeItem(2)] });
    await vi.waitFor(() => expect(tour().step).toBe(4));
  });

  it('a failed save does not restart the tour', async () => {
    saveFails = true;
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
    await startAt(0);
    await userEvent.setup().keyboard('{Escape}');
    await vi.waitFor(() => expect(warn).toHaveBeenCalledWith('saving the tour state failed', expect.anything()));
    await hide();
    await show();
    await settle();
    expect(tour().step).toBeNull();
    warn.mockRestore();
  });

  it('Show the tour again resets seen and the resume step', async () => {
    await startAt(0);
    await userEvent.setup().keyboard('{Escape}');
    expect(tour().seenThisRun).toBe(true);
    await emit('settings-changed', { tourSeen: true, welcomeDone: true });
    await vi.waitFor(() => expect(tour().tourSeen).toBe(true));
    await emit('settings-changed', { tourSeen: false, welcomeDone: true });
    await vi.waitFor(() => expect(tour().seenThisRun).toBe(false));
    expect(tour().resumeStep).toBe(0);
    await hide();
    await show();
    await vi.waitFor(() => expect(tour().step).toBe(0));
  });

  it('an unrelated settings change keeps a paused tour where it was', async () => {
    await startAt(4);
    await hide();
    await emit('settings-changed', { tourSeen: false, welcomeDone: true, theme: 'dark' });
    await settle();
    expect(tour().resumeStep).toBe(4);
    await show();
    await vi.waitFor(() => expect(tour().step).toBe(4));
  });

  it('a settings change after a failed save does not bring the tour back', async () => {
    saveFails = true;
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
    await startAt(0);
    await userEvent.setup().keyboard('{Escape}');
    await vi.waitFor(() => expect(warn).toHaveBeenCalled());
    await emit('settings-changed', { tourSeen: false, welcomeDone: true });
    await settle();
    await hide();
    await show();
    await settle();
    expect(tour().step).toBeNull();
    warn.mockRestore();
  });
});
