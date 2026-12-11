import { Profiler } from 'react';
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import { usePopupStore } from '../../store';
import { makeItem } from '../../test-utils';
import type { ItemDetail, OcrWordBox } from '../../types';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import ZoomLayer from './ZoomLayer';
import { buildTextModel, lineRange } from './textModel';

const item = makeItem(1, { kind: 'image', preview: '', imageSize: [2000, 1000] });
const word = (t: string): OcrWordBox => ({ t, x: 100, y: 50, w: 200, h: 40 });
const detail = (words: OcrWordBox[] | null): ItemDetail => ({
  summary: item,
  text: null,
  ocrText: '',
  ocrStatus: 'ok',
  ocrWords: words,
  files: null,
  qr: null,
});

const item2 = makeItem(2, { kind: 'image', preview: '', imageSize: [2000, 1000] });
function resetViewer() {
  usePopupStore.setState({
    items: [item, item2],
    viewerOpen: true,
    viewerItemId: 1,
    viewerPanelOpen: true,
    viewerText: null,
    viewerSelection: null,
    viewerHoverLine: null,
  });
}
const st = () => usePopupStore.getState();
/** Five words in a row (image px). Default row sits at the top: screen x 50+125i..150+125i, y 25..45 at fit. */
const row = (y = 50, x0 = 100, n = 5): OcrWordBox[] =>
  Array.from({ length: n }, (_, i) => ({ t: `w${i}`, x: x0 + 250 * i, y, w: 200, h: 40 }));
function load(words: OcrWordBox[]) {
  act(() => st().setViewerText(1, buildTextModel('', words), words));
}
const pt = (i: number) => ({ clientX: 100 + 125 * i, clientY: 35 }); // on word i at fit
const stage = () => layer().parentElement!;
const sel = () => layer().querySelectorAll('.viewer-sel');

let proto: typeof Element.prototype.getBoundingClientRect;
beforeEach(() => {
  proto = Element.prototype.getBoundingClientRect;
  // Stage 1000 x 500: a 2000 x 1000 image fits at 0.5.
  Element.prototype.getBoundingClientRect = () => new DOMRect(0, 0, 1000, 500);
  usePopupStore.setState({ zoomCmd: null });
  resetViewer();
});
afterEach(() => {
  clearMocks();
  cleanup();
  Element.prototype.getBoundingClientRect = proto;
  vi.unstubAllGlobals();
});

const layer = () => screen.getByTestId('zoom-layer');
const scaleOf = () => Number(/scale\(([\d.]+)\)/.exec(layer().style.transform)![1]);
const wait = () => act(() => new Promise<void>((r) => requestAnimationFrame(() => r())));

test('wheel_zooms_and_0_resets_to_fit', async () => {
  render(<ZoomLayer item={item} detail={null} query="" />);
  expect(scaleOf()).toBeCloseTo(0.5);
  fireEvent.wheel(screen.getByTestId('zoom-layer').parentElement!, { deltaY: -100, clientX: 500, clientY: 250 });
  expect(scaleOf()).toBeCloseTo(0.625);
  await wait();
  fireEvent.wheel(layer().parentElement!, { deltaY: 100, clientX: 500, clientY: 250 });
  expect(scaleOf()).toBeCloseTo(0.5);
  await wait();
  fireEvent.wheel(layer().parentElement!, { deltaY: 100 });
  expect(scaleOf()).toBeCloseTo(0.5); // never below fit
  act(() => usePopupStore.getState().zoomViewer('in'));
  act(() => usePopupStore.getState().zoomViewer('in'));
  expect(scaleOf()).toBeCloseTo(0.5 * 1.25 * 1.25);
  act(() => usePopupStore.getState().zoomViewer('fit'));
  expect(scaleOf()).toBeCloseTo(0.5);
  act(() => usePopupStore.getState().zoomViewer('actual'));
  expect(scaleOf()).toBeCloseTo(1);
});

test('double_click_toggles_fit_and_100', () => {
  render(<ZoomLayer item={item} detail={null} query="" />);
  fireEvent.doubleClick(layer().parentElement!, { clientX: 250, clientY: 125 });
  expect(scaleOf()).toBeCloseTo(1);
  fireEvent.doubleClick(layer().parentElement!, { clientX: 250, clientY: 125 });
  expect(scaleOf()).toBeCloseTo(0.5);
});

test('boxes_render_inside_transform_layer', () => {
  render(<ZoomLayer item={item} detail={detail([word('Invoice'), word('other')])} query="#b inv" />);
  const boxes = layer().querySelectorAll('.viewer-hit');
  expect(boxes).toHaveLength(1);
  expect((boxes[0] as HTMLElement).style.left).toBe('100px');
});

test('no_words_renders_without_boxes', () => {
  render(<ZoomLayer item={item} detail={detail(null)} query="inv" />);
  expect(layer().querySelectorAll('.viewer-hit')).toHaveLength(0);
  expect(screen.getByRole('status')).toBeInTheDocument();
});

test('reduce_motion_disables_transition', () => {
  vi.stubGlobal('matchMedia', (q: string) => ({ matches: q.includes('reduce'), media: q }));
  render(<ZoomLayer item={item} detail={null} query="" />);
  expect(layer().style.transition).toBe('none');
});

test('drag_over_words_selects_range', () => {
  load(row());
  render(<ZoomLayer item={item} detail={detail(row())} query="" />);
  fireEvent.pointerDown(stage(), { button: 0, ...pt(1) });
  fireEvent.pointerMove(stage(), pt(3));
  fireEvent.pointerUp(stage(), pt(3));
  expect(st().viewerSelection).toEqual({ itemId: 1, anchor: 1, focus: 3 });
  expect(sel()).toHaveLength(3);
});

test('click_without_move_clears_and_selects_nothing', () => {
  load(row());
  act(() => st().selectWords({ anchor: 0, focus: 2 }));
  render(<ZoomLayer item={item} detail={detail(row())} query="" />);
  fireEvent.pointerDown(stage(), { button: 0, ...pt(1) });
  fireEvent.pointerUp(stage(), pt(1));
  expect(st().viewerSelection).toBeNull();
});

test('double_click_word_selects_line_and_does_not_zoom', () => {
  const words = row();
  load(words);
  render(<ZoomLayer item={item} detail={detail(words)} query="" />);
  fireEvent.doubleClick(stage(), pt(2));
  const { anchor, focus } = lineRange(buildTextModel('', words), 2);
  expect(st().viewerSelection).toEqual({ itemId: 1, anchor, focus });
  expect(scaleOf()).toBeCloseTo(0.5);
});

test('double_click_off_word_still_zooms', () => {
  load(row());
  render(<ZoomLayer item={item} detail={detail(row())} query="" />);
  fireEvent.doubleClick(stage(), { clientX: 900, clientY: 400 });
  expect(scaleOf()).toBeCloseTo(1);
});

// Zoomed to 100%: image (900,500) sits at the stage centre, so the centre-row words are on screen.
const zoomed = () => act(() => st().zoomViewer('actual'));
const centreRow = () => row(480, 800); // word 0 at screen x 300..500, y 230..270
const tx = () => Number(/translate\((-?[\d.]+)px/.exec(layer().style.transform)![1]);

test('pointer_down_off_word_pans_when_zoomed_and_clears', () => {
  const words = centreRow();
  load(words);
  act(() => st().selectWords({ anchor: 0, focus: 1 }));
  render(<ZoomLayer item={item} detail={detail(words)} query="" />);
  zoomed();
  const before = tx();
  fireEvent.pointerDown(stage(), { button: 0, clientX: 5, clientY: 5 });
  fireEvent.pointerMove(stage(), { clientX: 45, clientY: 5 });
  fireEvent.pointerUp(stage(), { clientX: 45, clientY: 5 });
  expect(tx()).toBeCloseTo(before + 40);
  expect(st().viewerSelection).toBeNull();
});

test('shift_drag_over_word_pans_and_keeps_selection', () => {
  const words = centreRow();
  load(words);
  act(() => st().selectWords({ anchor: 0, focus: 1 }));
  render(<ZoomLayer item={item} detail={detail(words)} query="" />);
  zoomed();
  const before = tx();
  fireEvent.pointerDown(stage(), { button: 0, shiftKey: true, clientX: 400, clientY: 250 });
  fireEvent.pointerMove(stage(), { clientX: 440, clientY: 250 });
  fireEvent.pointerUp(stage(), { clientX: 440, clientY: 250 });
  expect(tx()).toBeCloseTo(before + 40);
  expect(st().viewerSelection).toEqual({ itemId: 1, anchor: 0, focus: 1 });
});

test('panel_closed_drag_over_word_pans_as_before', () => {
  const words = centreRow();
  load(words);
  act(() => usePopupStore.setState({ viewerPanelOpen: false }));
  render(<ZoomLayer item={item} detail={detail(words)} query="" />);
  zoomed();
  const before = tx();
  fireEvent.pointerDown(stage(), { button: 0, clientX: 400, clientY: 250 });
  fireEvent.pointerMove(stage(), { clientX: 440, clientY: 250 });
  fireEvent.pointerUp(stage(), { clientX: 440, clientY: 250 });
  expect(tx()).toBeCloseTo(before + 40);
  expect(st().viewerSelection).toBeNull();
  expect(sel()).toHaveLength(0);
});

test('renders_only_selected_highlights', () => {
  const words = Array.from({ length: 2000 }, (_, i) => ({ t: `w${i}`, x: (i % 40) * 40, y: Math.floor(i / 40) * 20, w: 30, h: 15 }));
  load(words);
  act(() => st().selectWords({ anchor: 10, focus: 14 }));
  render(<ZoomLayer item={item} detail={detail(words)} query="" />);
  expect(sel()).toHaveLength(5);
});

test('copy_button_copies_and_shows_copied', async () => {
  const calls: { cmd: string; args: unknown }[] = [];
  mockIPC((cmd, args) => void calls.push({ cmd, args }));
  load(row());
  act(() => st().selectWords({ anchor: 0, focus: 1 }));
  render(<ZoomLayer item={item} detail={detail(row())} query="" />);
  fireEvent.click(screen.getByRole('button', { name: 'Copy' }));
  expect(await screen.findByRole('button', { name: 'Copied' })).toBeInTheDocument();
  expect(calls.filter((c) => c.cmd === 'copy_text')).toEqual([{ cmd: 'copy_text', args: { text: 'w0 w1' } }]);
});

test('copy_button_stays_inside_stage', () => {
  const words: OcrWordBox[] = [{ t: 'corner', x: 1800, y: 940, w: 200, h: 60 }];
  load(words);
  act(() => st().selectWords({ anchor: 0, focus: 0 }));
  render(<ZoomLayer item={item} detail={detail(words)} query="" />);
  const b = screen.getByRole('button', { name: 'Copy' });
  const left = parseFloat(b.style.left);
  const top = parseFloat(b.style.top);
  expect(left).toBeGreaterThanOrEqual(0);
  expect(left).toBeLessThan(1000);
  expect(top).toBeGreaterThanOrEqual(0);
  expect(top).toBeLessThan(500);
});

test('flip_during_drag_clears_selection', () => {
  load(row());
  render(<ZoomLayer item={item} detail={detail(row())} query="" />);
  fireEvent.pointerDown(stage(), { button: 0, ...pt(1) });
  fireEvent.pointerMove(stage(), pt(3));
  expect(sel()).toHaveLength(3);
  act(() => st().flipViewer(1));
  fireEvent.pointerMove(stage(), pt(4));
  fireEvent.pointerUp(stage(), pt(4));
  expect(sel()).toHaveLength(0);
  expect(st().viewerSelection).toBeNull();
});

test('hover_line_outlines_words', () => {
  load(row());
  act(() => st().hoverLine(0));
  render(<ZoomLayer item={item} detail={detail(row())} query="" />);
  const el = layer().querySelector('.viewer-line-hover') as HTMLElement;
  expect(el).not.toBeNull();
  expect(el.style.left).toBe('100px');
  expect(el.style.width).toBe('1200px');
});

test('panel_closed_shows_no_selection_ui', () => {
  load(row());
  act(() => {
    usePopupStore.setState({ viewerPanelOpen: false });
    st().selectWords({ anchor: 0, focus: 1 });
  });
  render(<ZoomLayer item={item} detail={detail(row())} query="" />);
  expect(sel()).toHaveLength(0);
  expect(screen.queryByRole('button', { name: 'Copy' })).toBeNull();
});

test('flip_resets_view_before_paint', () => {
  const seen: string[] = [];
  // onRender fires after each commit, so this is the first committed transform for the new item.
  const onRender = () => seen.push(layer().style.transform);
  const ui = (it: typeof item) => (
    <Profiler id="z" onRender={onRender}>
      <ZoomLayer item={it} detail={null} query="" />
    </Profiler>
  );
  const { rerender } = render(ui(item));
  zoomed();
  expect(scaleOf()).toBeCloseTo(1);
  seen.length = 0;
  rerender(ui(item2));
  expect(seen[0]).toMatch(/scale\(0\.5\)/);
});

test('pan_is_clamped_to_keep_image_visible', () => {
  render(<ZoomLayer item={item} detail={null} query="" />);
  zoomed(); // image 2000 x 1000 at 1 in a 1000 x 500 stage: tx in [-1000, 0], ty in [-500, 0]
  fireEvent.pointerDown(stage(), { button: 0, clientX: 5, clientY: 5 });
  fireEvent.pointerMove(stage(), { clientX: 5005, clientY: 5005 });
  expect(tx()).toBeCloseTo(0);
  expect(layer().style.transform).toMatch(/translate\(0px(, 0px)?\)/);
  fireEvent.pointerMove(stage(), { clientX: -5000, clientY: -5000 });
  expect(layer().style.transform).toMatch(/translate\(-1000px, -500px\)/);
  fireEvent.pointerUp(stage(), { clientX: -5000, clientY: -5000 });
});

test('flip_keeps_a_pan_in_progress_and_pointer_up_ends_it', () => {
  const { rerender } = render(<ZoomLayer item={item} detail={null} query="" />);
  zoomed();
  fireEvent.pointerDown(stage(), { button: 0, clientX: 500, clientY: 250 });
  rerender(<ZoomLayer item={item2} detail={null} query="" />);
  expect(layer().className).toContain('dragging');
  fireEvent.pointerMove(stage(), { clientX: 540, clientY: 250 });
  expect(scaleOf()).toBeCloseTo(1); // the pan carried on across the flip, as in v0.1.2
  expect(layer().className).toContain('dragging');
  fireEvent.pointerUp(stage(), { clientX: 540, clientY: 250 });
  expect(layer().className).not.toContain('dragging');
});

test('unmount_during_copy_creates_no_timer', async () => {
  let release!: () => void;
  mockIPC((cmd) => (cmd === 'copy_text' ? new Promise<void>((r) => (release = r)) : undefined));
  load(row());
  act(() => st().selectWords({ anchor: 0, focus: 1 }));
  const { unmount } = render(<ZoomLayer item={item} detail={detail(row())} query="" />);
  fireEvent.click(screen.getByRole('button', { name: 'Copy' }));
  await act(async () => {});
  unmount();
  const spy = vi.spyOn(globalThis, 'setTimeout');
  release();
  await new Promise<void>((r) => setTimeout(r, 20));
  expect(spy.mock.calls.filter((c) => c[1] === 1200)).toHaveLength(0);
  spy.mockRestore();
});

const ty = () => Number(/translate\(-?[\d.]+px,\s*(-?[\d.]+)px/.exec(layer().style.transform)![1]);

/** Zoom in twice at the bottom-right corner, then out once at the top-left: the raw zoom maths leaves the view off-limits. */
async function wheelOffCentre() {
  const s = stage();
  fireEvent.wheel(s, { deltaY: -100, clientX: 1000, clientY: 500 });
  await wait();
  fireEvent.wheel(s, { deltaY: -100, clientX: 1000, clientY: 500 });
  await wait();
  fireEvent.wheel(s, { deltaY: 100, clientX: 0, clientY: 0 });
  await wait();
}

test('wheel_zoom_off_centre_then_pan_does_not_jump', async () => {
  render(<ZoomLayer item={item} detail={null} query="" />);
  await wheelOffCentre();
  const [bx, by] = [tx(), ty()];
  fireEvent.pointerDown(stage(), { button: 0, clientX: 500, clientY: 250 });
  fireEvent.pointerMove(stage(), { clientX: 501, clientY: 250 });
  expect(tx()).toBeCloseTo(bx + 1);
  expect(ty()).toBeCloseTo(by);
  fireEvent.pointerUp(stage(), { clientX: 501, clientY: 250 });
});

test('selection_after_pan_picks_right_words', async () => {
  const words = row(480, 800);
  load(words);
  render(<ZoomLayer item={item} detail={detail(words)} query="" />);
  await wheelOffCentre();
  fireEvent.pointerDown(stage(), { button: 0, clientX: 5, clientY: 5 });
  fireEvent.pointerMove(stage(), { clientX: 2, clientY: 5 });
  fireEvent.pointerUp(stage(), { clientX: 2, clientY: 5 });
  const s = scaleOf();
  const at = (i: number) => ({ clientX: tx() + (words[i].x + 100) * s, clientY: ty() + (words[i].y + 20) * s });
  fireEvent.pointerDown(stage(), { button: 0, ...at(1) });
  fireEvent.pointerMove(stage(), at(2));
  fireEvent.pointerUp(stage(), at(2));
  expect(st().viewerSelection).toEqual({ itemId: 1, anchor: 1, focus: 2 });
});

test('flip_back_restores_fit', () => {
  const { rerender } = render(<ZoomLayer item={item} detail={null} query="" />);
  zoomed();
  expect(scaleOf()).toBeCloseTo(1);
  rerender(<ZoomLayer item={item2} detail={null} query="" />);
  rerender(<ZoomLayer item={item} detail={null} query="" />);
  expect(scaleOf()).toBeCloseTo(0.5);
});

test('select_drag_across_flip_clears_dragging', () => {
  load(row());
  const { rerender } = render(<ZoomLayer item={item} detail={detail(row())} query="" />);
  fireEvent.pointerDown(stage(), { button: 0, ...pt(1) });
  fireEvent.pointerMove(stage(), pt(3));
  expect(stage().style.cursor).toBe('text');
  rerender(<ZoomLayer item={item2} detail={null} query="" />);
  expect(stage().style.cursor).not.toBe('text');
  expect(layer().className).not.toContain('dragging');
  fireEvent.pointerUp(stage(), pt(3));
  expect(layer().className).not.toContain('dragging');
});

test('pointer_cancel_on_an_unmoved_press_keeps_the_selection', () => {
  load(row());
  act(() => st().selectWords({ anchor: 0, focus: 2 }));
  render(<ZoomLayer item={item} detail={detail(row())} query="" />);
  fireEvent.pointerDown(stage(), { button: 0, ...pt(1) });
  fireEvent.pointerCancel(stage(), pt(1));
  expect(st().viewerSelection).toEqual({ itemId: 1, anchor: 0, focus: 2 });
});

test('shift_press_updates_cursor', () => {
  const words = centreRow();
  load(words);
  render(<ZoomLayer item={item} detail={detail(words)} query="" />);
  zoomed();
  fireEvent.pointerMove(stage(), { clientX: 400, clientY: 250 });
  expect(stage().style.cursor).toBe('text');
  fireEvent.keyDown(window, { key: 'Shift', shiftKey: true });
  expect(stage().style.cursor).toBe('grab');
  fireEvent.keyUp(window, { key: 'Shift', shiftKey: false });
  expect(stage().style.cursor).toBe('text');
});
