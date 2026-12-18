import { playWhenVisible, respectReducedMotion } from './motion.js';

class FakeIO {
  static last = null;
  constructor(cb, options) {
    this.cb = cb;
    this.options = options;
    this.observed = [];
    FakeIO.last = this;
  }
  observe(el) {
    this.observed.push(el);
  }
}

function clips(n, play = () => Promise.resolve()) {
  document.body.innerHTML = '<video data-clip muted loop controls></video>'.repeat(n);
  return [...document.querySelectorAll('video')].map((v) => {
    v.play = vi.fn(play);
    v.pause = vi.fn();
    return v;
  });
}

test('playWhenVisible plays a clip when half of it is on screen and pauses it when it leaves', () => {
  const [a, b] = clips(2);
  const io = playWhenVisible([a, b], FakeIO);
  expect(FakeIO.last.options.threshold).toBe(0.5);
  expect(FakeIO.last.observed).toEqual([a, b]);
  FakeIO.last.cb([{ target: a, isIntersecting: true }]);
  expect(a.play).toHaveBeenCalled();
  FakeIO.last.cb([{ target: a, isIntersecting: false }]);
  expect(a.pause).toHaveBeenCalled();
  expect(b.play).not.toHaveBeenCalled();
  expect(io).toBe(FakeIO.last);
});

test('playWhenVisible does nothing without IntersectionObserver', () => {
  const [a] = clips(1);
  expect(playWhenVisible([a], undefined)).toBeNull();
  expect(a.play).not.toHaveBeenCalled();
});

test('a rejected play() (autoplay blocked) is swallowed', async () => {
  const [a] = clips(1, () => Promise.reject(new Error('NotAllowedError')));
  const unhandled = vi.fn();
  process.on('unhandledRejection', unhandled);
  playWhenVisible([a], FakeIO);
  FakeIO.last.cb([{ target: a, isIntersecting: true }]);
  await new Promise((r) => setTimeout(r, 0));
  process.off('unhandledRejection', unhandled);
  expect(a.play).toHaveBeenCalled();
  expect(unhandled).not.toHaveBeenCalled();
});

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
