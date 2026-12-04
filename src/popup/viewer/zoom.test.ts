import { expect, test } from 'vitest';
import { fitScale, zoomAt, type View } from './zoom';

test('fitScale_never_upscales', () => {
  expect(fitScale({ w: 100, h: 100 }, { w: 500, h: 500 })).toBe(1);
  expect(fitScale({ w: 3840, h: 2160 }, { w: 1536, h: 832 })).toBeCloseTo(0.385, 3);
});

test('zoomAt_keeps_point_fixed', () => {
  const v: View = { scale: 0.5, tx: 30, ty: -20 };
  const at = { x: 400, y: 250 };
  const before = { x: (at.x - v.tx) / v.scale, y: (at.y - v.ty) / v.scale };
  const n = zoomAt(v, 1.25, at, 0.1);
  expect(before.x * n.scale + n.tx).toBeCloseTo(at.x);
  expect(before.y * n.scale + n.ty).toBeCloseTo(at.y);
  expect(n.scale).toBeCloseTo(0.625);
});

test('zoomAt_clamps', () => {
  const v: View = { scale: 7.5, tx: 0, ty: 0 };
  expect(zoomAt(v, 1.25, { x: 0, y: 0 }, 0.4).scale).toBe(8);
  expect(zoomAt({ scale: 0.5, tx: 0, ty: 0 }, 0.5, { x: 0, y: 0 }, 0.4).scale).toBe(0.4);
});
