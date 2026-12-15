import { clampPanelWidth } from './panelWidth';

test.each([
  [null, 2000, 340],
  [900, 1000, 500],
  [200, 2000, 260],
  [340, 400, 260], // the minimum wins over 50%
  [800, 0, 800], // unknown viewer width: no upper cap
  [460.4, 2000, 460], // fractional DPI pointer coordinates round to whole px
  [460.6, 2000, 461],
])('clampPanelWidth(%s, %s) = %s', (px, viewerWidth, expected) => {
  expect(clampPanelWidth(px, viewerWidth)).toBe(expected);
});
