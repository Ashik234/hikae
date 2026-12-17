import { act, cleanup, render, screen } from '@testing-library/react';
import { emit } from '@tauri-apps/api/event';
import { TooltipProvider } from '@/components/ui/tooltip';
import userEvent from '@testing-library/user-event';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { usePopupStore } from '../../store';
import { fakeLayout, makeItem } from '../../test-utils';
import type { ItemSummary } from '../../types';
import Popup from '../Popup';
import { useTourStore } from '../tour/tourState';
import { stopKeyGuard } from '../tour/TourOverlay';
import { useWhatsNewStore } from './whatsNewState';

const { FAKE } = vi.hoisted(() => ({
  FAKE: [
    { version: '0.1.6', changes: [{ title: 'Copy text', text: 'Copy from the list.', target: 'row' as const }], fixes: 'a fix.' },
    { version: '0.1.5', changes: [{ title: 'Pause explained', text: 'Shows status.', where: 'Settings › Privacy' }] },
  ],
}));
vi.mock('../../whatsNew/notes', async (orig) => ({ ...(await orig<typeof import('../../whatsNew/notes')>()), WHATS_NEW: FAKE }));

let calls: Array<{ cmd: string; args: unknown }> = [];
let items: ItemSummary[];
let settings: Record<string, unknown>;
let restoreLayout: () => void;
let restoreRect: () => void;
let searchGate: Promise<void>;
let rects: Map<string, { left: number; top: number; width: number; height: number }>;

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
const wn = () => useWhatsNewStore.getState();
const tour = () => useTourStore.getState();
const popup = () => usePopupStore.getState();
const saves = () => calls.filter((c) => c.cmd === 'set_whats_new_seen');
const action = (a: string) => document.querySelector<HTMLElement>(`[data-wn-action="${a}"]`);

function stubRect(): () => void {
  const proto = HTMLElement.prototype;
  const prev = proto.getBoundingClientRect;
  proto.getBoundingClientRect = function (this: HTMLElement) {
    const key = this.classList.contains('popup') ? 'popup' : this.getAttribute('data-tour');
    const r = (key && rects.get(key)) || { left: 0, top: 0, width: 100, height: 20 };
    return { x: r.left, y: r.top, left: r.left, top: r.top, right: r.left + r.width, bottom: r.top + r.height, width: r.width, height: r.height, toJSON() {} };
  };
  return () => {
    proto.getBoundingClientRect = prev;
  };
}

beforeEach(() => {
  restoreLayout = fakeLayout();
  rects = new Map([
    ['popup', { left: 0, top: 0, width: 560, height: 372 }],
    ['row', { left: 8, top: 90, width: 540, height: 48 }],
  ]);
  restoreRect = stubRect();
  calls = [];
  items = [makeItem(1)];
  searchGate = Promise.resolve();
  settings = { tourSeen: true, welcomeDone: true, whatsNewSeen: '0.1.4', quickPaste: false, quickPasteKeys: 'ctrlAlt' };
  usePopupStore.getState().reset();
  usePopupStore.setState({ items: [], frequent: [], boards: [] });
  useTourStore.setState(useTourStore.getInitialState(), true);
  useWhatsNewStore.setState(useWhatsNewStore.getInitialState(), true);
  mockIPC(
    async (cmd, args) => {
      calls.push({ cmd, args });
      if (cmd === 'get_settings') return settings;
      if (cmd === 'plugin:app|version') return '0.1.4';
      if (cmd === 'ui_info') return { hotkey: 'Super+Alt+V', grabHotkey: null };
      if (cmd === 'set_whats_new_seen' || cmd === 'set_tour_seen') return;
      if (cmd === 'search_items') {
        await searchGate;
        return items;
      }
      if (cmd === 'frequent_items') return [];
      if (cmd === 'list_boards') return [];
      if (cmd === 'paste_item') return 'pasted';
      if (cmd.startsWith('plugin:event')) return 0;
    },
    { shouldMockEvents: true },
  );
  (window as unknown as { __TAURI_EVENT_PLUGIN_INTERNALS__: Record<string, unknown> })
    .__TAURI_EVENT_PLUGIN_INTERNALS__.unregisterListener = () => {};
});

afterEach(() => {
  cleanup();
  stopKeyGuard();
  clearMocks();
  restoreLayout();
  restoreRect();
});

/** Mounts the popup, shows it and waits for the card. */
async function openCard() {
  render(<Popup />, { wrapper: TooltipProvider });
  await popup().refresh();
  await vi.waitFor(() => expect(wn().settingsLoaded && wn().version !== null && tour().settingsLoaded).toBe(true));
  await act(async () => void (await emit('popup-shown')));
  return screen.findByRole('dialog');
}

describe('WhatsNewCard', () => {
  it('lists every unseen change, newest release first', async () => {
    const dialog = await openCard();
    expect(screen.getByRole('dialog', { name: "What's new in Hikae 0.1.6" })).toBe(dialog);
    const text = dialog.textContent ?? '';
    expect(text.indexOf('Copy text.')).toBeGreaterThan(-1);
    expect(text.indexOf('Copy text.')).toBeLessThan(text.indexOf('Pause explained.'));
    expect(text).toContain('Settings › Privacy');
    expect(text).toContain('Also fixed: a fix.');
    expect(text).toContain('Esc closes');
  });

  it('Got it is focused and Enter closes and saves', async () => {
    await openCard();
    await vi.waitFor(() => expect(document.activeElement).toBe(action('done')));
    await userEvent.keyboard('{Enter}');
    await vi.waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(saves()).toHaveLength(1);
    await vi.waitFor(() => expect(document.activeElement).toBe(document.querySelector('.search-input')));
  });

  it('Show me rings the target and Back to list returns', async () => {
    await openCard();
    await userEvent.click(screen.getByRole('button', { name: 'Show me' }));
    await vi.waitFor(() => expect(document.querySelector('.tour-cut')).not.toBeNull());
    expect(screen.queryByText('Pause explained.')).toBeNull();
    await vi.waitFor(() => expect(document.activeElement).toBe(action('back')));
    await userEvent.click(screen.getByRole('button', { name: 'Back to list' }));
    expect(document.querySelector('.tour-cut')).toBeNull();
    expect(screen.getByText('Pause explained.')).toBeInTheDocument();
  });

  it('Show me is missing when its target is not in the popup', async () => {
    items = [];
    await openCard();
    expect(screen.queryByRole('button', { name: 'Show me' })).toBeNull();
  });

  it('Show me falls back to the list when its target disappears', async () => {
    await openCard();
    await userEvent.click(screen.getByRole('button', { name: 'Show me' }));
    await vi.waitFor(() => expect(document.querySelector('.tour-cut')).not.toBeNull());
    await act(async () => usePopupStore.setState({ items: [] }));
    await vi.waitFor(() => expect(screen.getByText('Pause explained.')).toBeInTheDocument());
    expect(wn().focus).toBeNull();
  });

  it('Show me is there in the real show sequence (reset, then a slow list load)', async () => {
    render(<Popup />, { wrapper: TooltipProvider });
    await popup().refresh();
    await vi.waitFor(() => expect(wn().settingsLoaded && wn().version !== null && tour().settingsLoaded).toBe(true));
    let release!: () => void;
    searchGate = new Promise((r) => (release = r));
    // What App does on every popup-shown: reset the list, then reload it.
    await act(async () => {
      await emit('popup-shown');
      popup().reset();
      void popup().refresh();
    });
    await act(() => new Promise<void>((r) => setTimeout(r, 30)));
    await act(async () => release());
    await screen.findByRole('dialog');
    expect(await screen.findByRole('button', { name: 'Show me' })).toBeInTheDocument();
  });

  it.each(['Enter', 'Escape'])('a repeated %s never closes the card', async (key) => {
    await openCard();
    await vi.waitFor(() => expect(document.activeElement).toBe(action('done')));
    stopKeyGuard(); // the after-tour guard has long timed out
    const ev = new KeyboardEvent('keydown', { key, repeat: true, bubbles: true, cancelable: true });
    act(() => void action('done')!.dispatchEvent(ev));
    expect(ev.defaultPrevented).toBe(true);
    expect(wn().open).toBe(true);
  });

  it('Tab stays in the card', async () => {
    await openCard();
    await vi.waitFor(() => expect(document.activeElement).toBe(action('done')));
    await userEvent.tab();
    expect(document.activeElement).toBe(action('show'));
    await userEvent.tab();
    expect(document.activeElement).toBe(action('done'));
  });

  it('the popup behind is inert', async () => {
    await openCard();
    expect(document.querySelector('.search')!.hasAttribute('inert')).toBe(true);
    await act(async () => wn().close());
    await vi.waitFor(() => expect(document.querySelector('.search')!.hasAttribute('inert')).toBe(false));
  });

  it('closes open overlays on mount', async () => {
    render(<Popup />, { wrapper: TooltipProvider });
    await popup().refresh();
    await act(async () => {
      usePopupStore.setState({ menu: { id: 1, x: 0, y: 0 }, pickerOpen: true, previewOpen: true });
      useWhatsNewStore.setState({ open: true, releases: FAKE });
    });
    await screen.findByRole('dialog');
    expect(popup().menu).toBeNull();
    expect(popup().pickerOpen).toBe(false);
    expect(popup().previewOpen).toBe(false);
  });

  it('holding Enter through Got it pastes nothing', async () => {
    await openCard();
    await vi.waitFor(() => expect(document.activeElement).toBe(action('done')));
    await userEvent.setup().keyboard('{Enter>5}');
    expect(wn().open).toBe(false);
    await sleep(50);
    expect(calls.filter((c) => c.cmd.startsWith('paste'))).toEqual([]);
  });

  it('holding Esc closes the card and keeps the popup', async () => {
    await openCard();
    await userEvent.setup().keyboard('{Escape>5}');
    expect(wn().open).toBe(false);
    await sleep(50);
    expect(calls.some((c) => c.cmd === 'hide_popup')).toBe(false);
  });

  it("holding Enter on the tour's Done leaves the card open", async () => {
    settings = { ...settings, tourSeen: false };
    render(<Popup />, { wrapper: TooltipProvider });
    await popup().refresh();
    await vi.waitFor(() => expect(tour().settingsLoaded && wn().version !== null).toBe(true));
    await act(async () => void (await emit('popup-shown')));
    await vi.waitFor(() => expect(tour().step).toBe(0));
    await act(async () => useTourStore.setState({ step: 7 }));
    const next = () => document.querySelector<HTMLElement>('[data-tour-action="next"]');
    await vi.waitFor(() => expect(document.activeElement).toBe(next()));
    const user = userEvent.setup();
    await user.keyboard('{Enter>}'); // Done, still held
    expect(tour().step).toBeNull();
    await screen.findByRole('dialog', { name: "What's new in Hikae 0.1.6" });
    await vi.waitFor(() => expect(document.activeElement).toBe(action('done')));
    await user.keyboard('{Enter>3/}'); // auto-repeat reaching the card's Got it
    await sleep(50);
    expect(wn().open).toBe(true);
    expect(calls.filter((c) => c.cmd.startsWith('paste'))).toEqual([]);
  });
});
