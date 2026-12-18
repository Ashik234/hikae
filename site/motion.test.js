import { init, playWhenVisible, respectReducedMotion } from './motion.js';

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

function page() {
  document.body.innerHTML =
    '<video id="demo" autoplay loop muted controls></video><video data-clip muted loop controls></video><video data-clip muted loop controls></video>';
  for (const v of document.querySelectorAll('video')) {
    v.play = vi.fn(() => Promise.resolve());
    v.pause = vi.fn();
  }
  return document;
}

test('init never autoplays anything for visitors who ask for less motion', () => {
  const doc = page();
  const IO = vi.fn();
  init(doc, { matchMedia: () => ({ matches: true }), IntersectionObserver: IO });
  expect(IO).not.toHaveBeenCalled();
  expect(doc.getElementById('demo').hasAttribute('autoplay')).toBe(false);
  expect(doc.getElementById('demo').pause).toHaveBeenCalled();
  for (const v of doc.querySelectorAll('video[data-clip]')) expect(v.play).not.toHaveBeenCalled();
});

test('init watches the chapter clips otherwise', () => {
  const doc = page();
  FakeIO.last = null;
  init(doc, { matchMedia: () => ({ matches: false }), IntersectionObserver: FakeIO });
  expect(FakeIO.last.observed).toEqual([...doc.querySelectorAll('video[data-clip]')]);
  expect(doc.getElementById('demo').hasAttribute('autoplay')).toBe(true);
});
