import { respectReducedMotion } from './motion.js';

function video() {
  document.body.innerHTML = '<video autoplay loop muted controls></video>';
  const v = document.querySelector('video');
  v.pause = vi.fn();
  return v;
}

test('respectReducedMotion stops the demo when the visitor asks for less motion', () => {
  const v = video();
  respectReducedMotion(v, () => ({ matches: true }));
  expect(v.hasAttribute('autoplay')).toBe(false);
  expect(v.pause).toHaveBeenCalled();
});

test('respectReducedMotion leaves the demo playing otherwise', () => {
  const v = video();
  respectReducedMotion(v, () => ({ matches: false }));
  expect(v.hasAttribute('autoplay')).toBe(true);
  expect(v.pause).not.toHaveBeenCalled();
});
