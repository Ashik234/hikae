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
let settings: { tourSeen: boolean; welcomeDone: boolean; whatsNewSeen: string };
let appVersion: string;
let saveFails: boolean;
let restoreLayout: () => void;
let restoreRect: () => void;

const wn = () => useWhatsNewStore.getState();
const tour = () => useTourStore.getState();
const popup = () => usePopupStore.getState();
const saves = () => calls.filter((c) => c.cmd === 'set_whats_new_seen');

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
  settings = { tourSeen: true, welcomeDone: true, whatsNewSeen: '0.1.4' };
  appVersion = '0.1.4';
  saveFails = false;
  usePopupStore.getState().reset();
  usePopupStore.setState({ items: [], frequent: [], boards: [] });
  useTourStore.setState(useTourStore.getInitialState(), true);
  useWhatsNewStore.setState(useWhatsNewStore.getInitialState(), true);
  mockIPC(
    async (cmd, args) => {
      calls.push({ cmd, args });
      if (cmd === 'get_settings') return settings;
      if (cmd === 'plugin:app|version') return appVersion;
      if (cmd === 'set_whats_new_seen') {
        if (saveFails) throw new Error('disk full');
        return;
      }
      if (cmd === 'search_items') return items;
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

async function mount() {
  render(<Popup />, { wrapper: TooltipProvider });
  await popup().refresh();
  await vi.waitFor(() => expect(wn().settingsLoaded && wn().version !== null && tour().settingsLoaded).toBe(true));
}

const settle = () => act(() => new Promise<void>((r) => setTimeout(r, 30)));
const show = () => act(async () => void (await emit('popup-shown')));
const hide = () => act(async () => void (await emit('popup-hidden')));
const patch = (s: Partial<ReturnType<typeof popup>>) => act(async () => usePopupStore.setState(s));

describe('open rules', () => {
  it('opens after the popup shows when notes are unseen', async () => {
    await mount();
    await show();
    await vi.waitFor(() => expect(wn().open).toBe(true));
    expect(wn().releases.map((r) => r.version)).toEqual(['0.1.6', '0.1.5']);
  });

  it('stays closed when the newest notes are seen', async () => {
    settings = { ...settings, whatsNewSeen: '0.1.6' };
    await mount();
    await show();
    await settle();
    expect(wn().open).toBe(false);
  });

  it('new install: never opens', async () => {
    settings = { tourSeen: false, welcomeDone: true, whatsNewSeen: '0.1.6' };
    appVersion = '0.1.6';
    await mount();
    await show();
    await vi.waitFor(() => expect(tour().step).toBe(0));
    await act(async () => tour().finish());
    await settle();
    expect(wn().open).toBe(false);
  });

  it('waits for the tour and opens when it ends', async () => {
    settings = { ...settings, tourSeen: false };
    await mount();
    await show();
    await vi.waitFor(() => expect(tour().step).toBe(0));
    await settle();
    expect(wn().open).toBe(false);
    await act(async () => tour().finish());
    await vi.waitFor(() => expect(wn().open).toBe(true));
  });

  it('settings without whatsNewSeen and no version never crash and stay closed', async () => {
    settings = { tourSeen: true, welcomeDone: true } as typeof settings;
    appVersion = undefined as unknown as string;
    render(<Popup />, { wrapper: TooltipProvider });
    await popup().refresh();
    await vi.waitFor(() => expect(tour().settingsLoaded).toBe(true));
    await show();
    await settle();
    expect(wn().open).toBe(false);
  });

  it.each([
    ['viewer', { viewerOpen: true }, { viewerOpen: false }],
    ['preview', { previewOpen: true }, { previewOpen: false }],
    ['menu', { menu: { id: 1, x: 0, y: 0 } }, { menu: null }],
    ['picker', { pickerOpen: true }, { pickerOpen: false }],
    ['multi-selection', { multi: [1] }, { multi: [] }],
  ])('waits while the %s is open', async (_name, on, off) => {
    await mount();
    await patch(on as never);
    await show();
    await settle();
    expect(wn().open).toBe(false);
    await patch(off as never);
    await vi.waitFor(() => expect(wn().open).toBe(true));
  });
});

describe('closing', () => {
  it('close saves the newer of running and newest notes', async () => {
    await mount();
    await show();
    await vi.waitFor(() => expect(wn().open).toBe(true));
    await act(async () => wn().close());
    expect(saves().map((c) => c.args)).toEqual([{ version: '0.1.6' }]);
  });

  it('close saves the running version when it is newer', async () => {
    appVersion = '0.1.8';
    settings = { ...settings, whatsNewSeen: '0.1.5' };
    await mount();
    await show();
    await vi.waitFor(() => expect(wn().open).toBe(true));
    await act(async () => wn().close());
    expect(saves().map((c) => c.args)).toEqual([{ version: '0.1.8' }]);
  });

  it('hiding the popup keeps it unseen', async () => {
    await mount();
    await show();
    await vi.waitFor(() => expect(wn().open).toBe(true));
    await hide();
    expect(wn().open).toBe(false);
    expect(saves()).toEqual([]);
    await show();
    await vi.waitFor(() => expect(wn().open).toBe(true));
  });

  it('a failed save does not reopen it this run', async () => {
    saveFails = true;
    await mount();
    await show();
    await vi.waitFor(() => expect(wn().open).toBe(true));
    await act(async () => wn().close());
    await settle();
    await hide();
    await show();
    await settle();
    expect(wn().open).toBe(false);
  });
});

describe('keys', () => {
  it('letters do nothing; Esc closes and keeps the popup', async () => {
    await mount();
    await show();
    await vi.waitFor(() => expect(wn().open).toBe(true));
    await userEvent.keyboard('a');
    expect(popup().query).toBe('');
    expect(wn().open).toBe(true);
    await userEvent.keyboard('{Escape}');
    expect(wn().open).toBe(false);
    expect(calls.some((c) => c.cmd === 'hide_popup')).toBe(false);
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('Enter never pastes while the card is open', async () => {
    await mount();
    await show();
    await vi.waitFor(() => expect(wn().open).toBe(true));
    await userEvent.keyboard('{Enter}');
    await settle();
    expect(calls.some((c) => c.cmd === 'paste_item')).toBe(false);
  });
});
