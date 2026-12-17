import { act, cleanup, render, screen } from '@testing-library/react';
import { TooltipProvider } from '@/components/ui/tooltip';
import userEvent from '@testing-library/user-event';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { usePopupStore } from '../../store';
import { fakeLayout, makeItem } from '../../test-utils';
import type { Board } from '../../types';
import Popup from '../Popup';
import { useTourStore } from './tourState';
import { stopKeyGuard } from './TourOverlay';

const SNIPPETS: Board = { id: 2, name: 'Snippets', position: 0, isSystem: true, isSnippets: true, itemCount: 1 };
const WORK: Board = { id: 5, name: 'Work', position: 1, isSystem: false, isSnippets: false, itemCount: 0 };

let calls: Array<{ cmd: string; args: unknown }> = [];
let boards: Board[];
let restoreLayout: () => void;
let restoreRect: () => void;
let rects: Map<string, { left: number; top: number; width: number; height: number }>;

let uiGate: Promise<void> | null;
let extraSettings: Record<string, unknown>;

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
const tour = () => useTourStore.getState();
const popup = () => usePopupStore.getState();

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
  rects = new Map();
  restoreRect = stubRect();
  calls = [];
  uiGate = null;
  extraSettings = {};
  boards = [SNIPPETS, WORK];
  usePopupStore.getState().reset();
  usePopupStore.setState({ items: [], frequent: [], boards: [] });
  useTourStore.setState(useTourStore.getInitialState(), true);
  mockIPC(
    async (cmd, args) => {
      calls.push({ cmd, args });
      if (cmd === 'get_settings') return { tourSeen: false, welcomeDone: true, quickPaste: true, quickPasteKeys: 'ctrlAlt', ...extraSettings };
      if (cmd === 'ui_info') {
        await uiGate;
        return { hotkey: 'Super+Alt+V', grabHotkey: null };
      }
      if (cmd === 'paste_item') return 'pasted';
      if (cmd === 'search_items') return [makeItem(1)];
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

/** Mounts the popup, starts the tour and moves it to `step`; waits for the card. */
async function startAt(step = 0) {
  render(<Popup />, { wrapper: TooltipProvider });
  await popup().refresh();
  await vi.waitFor(() => expect(tour().settingsLoaded).toBe(true));
  await act(async () => tour().setVisible(true));
  await vi.waitFor(() => expect(tour().step).toBe(0));
  if (step > 0) await act(async () => useTourStore.setState({ step }));
  await screen.findByRole('dialog');
}

const primary = () => document.querySelector<HTMLElement>('[data-tour-action="next"]')!;

describe('TourOverlay', () => {
  it('shows the card for the current step', async () => {
    await startAt();
    expect(screen.getByRole('dialog', { name: 'Search everything you copied' })).toBeTruthy();
    expect(screen.getByText('1 / 8')).toBeTruthy();
    expect(document.querySelector('[data-tour-action="back"]')).toBeNull();
    await vi.waitFor(() => expect(document.activeElement).toBe(primary()));
  });

  it('focuses Next only once the card is visible', async () => {
    const seen: string[] = [];
    const focus = HTMLElement.prototype.focus;
    HTMLElement.prototype.focus = function (this: HTMLElement, ...a: []) {
      if (this.getAttribute('data-tour-action') === 'next') {
        seen.push(document.querySelector<HTMLElement>('.tour-card')!.style.visibility);
      }
      return focus.apply(this, a);
    };
    try {
      await startAt();
      await vi.waitFor(() => expect(seen.length).toBeGreaterThan(0));
      expect(seen.every((v) => v === 'visible')).toBe(true);
    } finally {
      HTMLElement.prototype.focus = focus;
    }
  });

  it('Done on the last step', async () => {
    await startAt(7);
    expect(primary().textContent).toBe('Done');
  });

  it('Skip ends the tour and saves', async () => {
    await startAt();
    await userEvent.setup().click(document.querySelector('[data-tour-action="skip"]')!);
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(calls.find((c) => c.cmd === 'set_tour_seen')?.args).toEqual({ seen: true });
    expect(document.activeElement).toBe(document.querySelector('.search-input'));
  });

  it('the popup behind is inert', async () => {
    await startAt();
    const search = document.querySelector('.search')!;
    expect(search.hasAttribute('inert')).toBe(true);
    await act(async () => tour().finish());
    expect(search.hasAttribute('inert')).toBe(false);
  });

  it('Tab stays in the card', async () => {
    await startAt(1);
    const user = userEvent.setup();
    await vi.waitFor(() => expect(document.activeElement).toBe(primary()));
    for (const k of ['{Tab}', '{Tab}', '{Tab}', '{Shift>}{Tab}{/Shift}', '{Shift>}{Tab}{/Shift}']) {
      await user.keyboard(k);
      expect(document.activeElement?.hasAttribute('data-tour-action')).toBe(true);
    }
  });

  it('Enter on the focused Next moves one step', async () => {
    await startAt();
    await vi.waitFor(() => expect(document.activeElement).toBe(primary()));
    await userEvent.setup().keyboard('{Enter}');
    expect(tour().step).toBe(1);
  });

  it('follows its target when the list changes', async () => {
    rects.set('popup', { left: 0, top: 0, width: 560, height: 480 });
    rects.set('row', { left: 10, top: 100, width: 540, height: 48 });
    await startAt(2);
    const cut = () => document.querySelector<HTMLElement>('.tour-cut')!;
    expect(cut().style.top).toBe('97px');
    rects.set('row', { left: 10, top: 150, width: 540, height: 48 });
    await act(async () => usePopupStore.setState({ items: [makeItem(1), makeItem(2)] }));
    expect(cut().style.top).toBe('147px');
  });

  it('counts only present steps', async () => {
    boards = [WORK];
    await startAt();
    expect(screen.getByText('1 / 7')).toBeTruthy();
  });

  it('names the quick paste board when it exists', async () => {
    extraSettings = { quickPasteBoard: 5 };
    await startAt(4);
    expect(screen.getByRole('dialog').textContent).toContain(') uses Work.');
  });

  it('a deleted quick paste board reads as Pinned', async () => {
    extraSettings = { quickPasteBoard: 99 };
    await startAt(4);
    expect(screen.getByRole('dialog').textContent).toContain(') uses Pinned.');
  });

  it('holding Enter through Done pastes nothing', async () => {
    await startAt(7);
    await vi.waitFor(() => expect(document.activeElement).toBe(primary()));
    await userEvent.setup().keyboard('{Enter>5}');
    expect(tour().step).toBeNull();
    await sleep(50);
    expect(calls.filter((c) => c.cmd.startsWith('paste'))).toEqual([]);
  });

  it('holding Esc ends the tour and keeps the popup', async () => {
    await startAt();
    await userEvent.setup().keyboard('{Escape>5}');
    expect(tour().step).toBeNull();
    await sleep(50);
    expect(calls.some((c) => c.cmd === 'hide_popup')).toBe(false);
  });

  it('Enter pastes again once the held key is released', async () => {
    await startAt(7);
    const user = userEvent.setup();
    await vi.waitFor(() => expect(document.activeElement).toBe(primary()));
    await user.keyboard('{Enter>3/}');
    await sleep(350);
    expect(document.activeElement).toBe(document.querySelector('.search-input'));
    await user.keyboard('{Enter}');
    await vi.waitFor(() => expect(calls.some((c) => c.cmd === 'paste_item')).toBe(true));
  });

  it('closes open overlays and blocks the popup before its keys load', async () => {
    let release!: () => void;
    uiGate = new Promise<void>((r) => (release = r));
    render(<Popup />, { wrapper: TooltipProvider });
    await popup().refresh();
    await vi.waitFor(() => expect(tour().settingsLoaded).toBe(true));
    await act(async () => usePopupStore.setState({ menu: { id: 1, x: 0, y: 0 }, pickerOpen: true, pickerItemId: 1, previewOpen: true }));
    await act(async () => useTourStore.setState({ visible: true, step: 0 }));
    await vi.waitFor(() => expect(document.querySelector('.tour-layer')).not.toBeNull());
    expect(popup().menu).toBeNull();
    expect(popup().pickerOpen).toBe(false);
    expect(popup().previewOpen).toBe(false);
    expect(document.querySelector('.search')!.hasAttribute('inert')).toBe(true);
    expect(document.querySelector('.tour-layer')!.hasAttribute('hidden')).toBe(false);
    expect(screen.queryByRole('dialog')).toBeNull();
    release();
    await screen.findByRole('dialog');
  });

  it('turns transitions on only after the first placement', async () => {
    let placedWhenShown: boolean | null = null;
    const mo = new MutationObserver(() => {
      const card = document.querySelector<HTMLElement>('.tour-card');
      if (placedWhenShown === null && card?.style.visibility === 'visible') {
        placedWhenShown = document.querySelector('.tour-layer')!.hasAttribute('data-placed');
      }
    });
    mo.observe(document.body, { subtree: true, childList: true, attributes: true });
    try {
      await startAt();
      await vi.waitFor(() => expect(document.querySelector('.tour-layer')!.hasAttribute('data-placed')).toBe(true));
      expect(placedWhenShown).toBe(false);
    } finally {
      mo.disconnect();
    }
  });
});
