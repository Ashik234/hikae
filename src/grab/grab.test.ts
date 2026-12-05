import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { afterEach, expect, test, vi } from 'vitest';
import { boxFrom, isClick, mount, notePosition } from './grab';

let unmount: (() => void) | null = null;

afterEach(() => {
  unmount?.();
  unmount = null;
  clearMocks();
  vi.useRealTimers();
  document.body.innerHTML = '';
});

/** A fresh overlay root for one test. */
function setup(monitor = 1): HTMLElement {
  const root = document.createElement('div');
  document.body.appendChild(root);
  unmount = mount(root, monitor);
  return root;
}

const mouse = (type: string, x: number, y: number, button = 0) =>
  window.dispatchEvent(new MouseEvent(type, { clientX: x, clientY: y, button, bubbles: true }));

test('boxFrom normalises a backwards drag', () => {
  expect(boxFrom({ x: 50, y: 40 }, { x: 10, y: 10 })).toEqual({ x: 10, y: 10, w: 40, h: 30 });
  expect(boxFrom({ x: 10, y: 10 }, { x: 50, y: 40 })).toEqual({ x: 10, y: 10, w: 40, h: 30 });
});

test('isClick is true for a 5x5 box', () => {
  expect(isClick({ x: 0, y: 0 }, { x: 5, y: 5 })).toBe(true);
  expect(isClick({ x: 0, y: 0 }, { x: 6, y: 6 })).toBe(false);
});

test('notePosition keeps the note inside an 800x600 viewport at the right/bottom edge', () => {
  const viewport = { w: 800, h: 600 };
  const note = { w: 220, h: 36 };
  for (const box of [
    { x: 700, y: 550, w: 100, h: 50 },
    { x: 0, y: 0, w: 800, h: 600 },
    { x: 760, y: 590, w: 40, h: 10 },
  ]) {
    const p = notePosition(box, viewport, note);
    expect(p.x).toBeGreaterThanOrEqual(0);
    expect(p.y).toBeGreaterThanOrEqual(0);
    expect(p.x + note.w).toBeLessThanOrEqual(viewport.w);
    expect(p.y + note.h).toBeLessThanOrEqual(viewport.h);
  }
});

test('esc_cancels', async () => {
  const calls: string[] = [];
  mockIPC((cmd) => {
    calls.push(cmd);
  });
  setup();
  window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
  await vi.waitFor(() => expect(calls).toEqual(['grab_cancel']));
});

test('mouseup_finishes_and_shows_note', async () => {
  vi.useFakeTimers({ toFake: ['setTimeout'] });
  const calls: Array<[string, unknown]> = [];
  mockIPC((cmd, args) => {
    calls.push([cmd, args]);
    if (cmd === 'grab_finish') return '✓ Copied 8 words';
  });
  const root = setup(2);
  mouse('mousedown', 100, 80);
  mouse('mousemove', 300, 160);
  mouse('mouseup', 300, 160);
  await vi.waitFor(() => expect(root.textContent).toContain('✓ Copied 8 words'));
  expect(calls).toEqual([['grab_finish', { monitor: 2, a: [100, 80], b: [300, 160], inner: [window.innerWidth, window.innerHeight] }]]);
  vi.advanceTimersByTime(1000);
  await vi.waitFor(() => expect(calls.map(([c]) => c)).toEqual(['grab_finish', 'grab_cancel']));
});
