import { init, markSeen, playWhenVisible, respectReducedMotion } from './motion.js';

class FakeIO {
  static last = null;
  static all = [];
  constructor(cb, options) {
    this.cb = cb;
    this.options = options;
    this.observed = [];
    this.unobserved = [];
    FakeIO.last = this;
    FakeIO.all.push(this);
  }
  observe(el) {
    this.observed.push(el);
  }
  unobserve(el) {
    this.unobserved.push(el);
  }
}

function clips(n, play = () => Promise.resolve()) {
  document.body.innerHTML = '<video data-clip muted loop></video>'.repeat(n);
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
  document.body.innerHTML = '<video autoplay loop muted></video>';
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
    '<section data-reveal id="how"></section><section data-reveal id="compare"></section><video id="demo" autoplay loop muted></video><video data-clip muted loop></video><video data-clip muted loop></video>';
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

test('init watches the chapter clips and the reveal sections otherwise', () => {
  const doc = page();
  FakeIO.all = [];
  init(doc, { matchMedia: () => ({ matches: false }), IntersectionObserver: FakeIO });
  const observed = FakeIO.all.map((io) => io.observed);
  expect(observed).toContainEqual([...doc.querySelectorAll('video[data-clip]')]);
  expect(observed).toContainEqual([...doc.querySelectorAll('[data-reveal]')]);
  expect(doc.getElementById('demo').hasAttribute('autoplay')).toBe(true);
});

test('markSeen adds seen once a section is on screen and stops watching it', () => {
  document.body.innerHTML = '<section data-reveal></section><section data-reveal></section>';
  const [a, b] = document.querySelectorAll('section');
  const io = markSeen([a, b], FakeIO);
  expect(io).toBe(FakeIO.last);
  expect(FakeIO.last.options.threshold).toBe(0.35);
  expect(FakeIO.last.observed).toEqual([a, b]);
  FakeIO.last.cb([{ target: b, isIntersecting: false }]);
  expect(b.classList.contains('seen')).toBe(false);
  FakeIO.last.cb([{ target: a, isIntersecting: true }]);
  expect(a.classList.contains('seen')).toBe(true);
  expect(FakeIO.last.unobserved).toEqual([a]);
});

test('markSeen does nothing without IntersectionObserver', () => {
  document.body.innerHTML = '<section data-reveal></section>';
  const s = document.querySelector('section');
  expect(markSeen([s], undefined)).toBeNull();
  expect(s.classList.contains('seen')).toBe(false);
});
