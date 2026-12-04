import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import { usePopupStore } from '../../store';
import { makeItem } from '../../test-utils';
import type { ItemDetail, OcrWordBox } from '../../types';
import ZoomLayer from './ZoomLayer';

const item = makeItem(1, { kind: 'image', preview: '', imageSize: [2000, 1000] });
const word = (t: string): OcrWordBox => ({ t, x: 100, y: 50, w: 200, h: 40 });
const detail = (words: OcrWordBox[] | null): ItemDetail => ({
  summary: item,
  text: null,
  ocrText: '',
  ocrStatus: 'ok',
  ocrWords: words,
});

let proto: typeof Element.prototype.getBoundingClientRect;
beforeEach(() => {
  proto = Element.prototype.getBoundingClientRect;
  // Stage 1000 x 500: a 2000 x 1000 image fits at 0.5.
  Element.prototype.getBoundingClientRect = () => new DOMRect(0, 0, 1000, 500);
  usePopupStore.setState({ zoomCmd: null });
});
afterEach(() => {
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
