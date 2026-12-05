import { expect, test } from 'vitest';
import { clampPan, fitScale, zoomAt, type View } from './zoom';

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

test('clamp_keeps_large_image_covering_stage', () => {
  const img = { w: 2000, h: 1000 };
  const stage = { w: 800, h: 600 };
  const far = clampPan({ scale: 1, tx: 500, ty: 0 }, img, stage);
  expect(far.tx).toBeLessThanOrEqual(0); // left edge at or left of the stage's
  const gone = clampPan({ scale: 1, tx: -9000, ty: 0 }, img, stage);
  expect(gone.tx + img.w * 1).toBeGreaterThanOrEqual(stage.w); // right edge at or right of the stage's
  const ok = clampPan({ scale: 1, tx: -300, ty: -100 }, img, stage);
  expect(ok).toEqual({ scale: 1, tx: -300, ty: -100 });
});

test('clamp_centres_small_axis', () => {
  const v = clampPan({ scale: 1, tx: -50, ty: 400 }, { w: 2000, h: 400 }, { w: 800, h: 600 });
  expect(v.ty).toBeCloseTo(100); // (600 - 400) / 2
  const w = clampPan({ scale: 0.25, tx: 900, ty: 0 }, { w: 2000, h: 400 }, { w: 800, h: 600 });
  expect(w.tx).toBeCloseTo(150); // (800 - 500) / 2
});
