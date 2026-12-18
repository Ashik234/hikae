// The videos play like GIFs, with no controls: the hero demo autoplays on a loop, and the chapter
// clips play only while they are on screen, so a visitor doesn't download five videos at once.
// Sections marked data-reveal get the class "seen" once on screen, which starts their one
// animation in CSS. Visitors who ask their system for less motion get no video playing and no
// reveal: they see the posters and the finished page.

/**
 * @param {HTMLVideoElement} video
 * @param {(query: string) => { matches: boolean }} [matchMediaFn]
 */
export function respectReducedMotion(video, matchMediaFn = (q) => window.matchMedia(q)) {
  if (!matchMediaFn('(prefers-reduced-motion: reduce)').matches) return;
  video.removeAttribute('autoplay');
  video.pause();
}

/**
 * Plays each clip while at least half of it is visible and pauses it when it leaves.
 * @param {HTMLVideoElement[]} videos
 * @param {typeof IntersectionObserver | undefined} IO
 * @returns {IntersectionObserver | null}
 */
export function playWhenVisible(videos, IO) {
  if (typeof IO !== 'function') return null;
  const io = new IO(
    (entries) => {
      for (const { target, isIntersecting } of entries) {
        const video = /** @type {HTMLVideoElement} */ (target);
        if (isIntersecting) video.play()?.catch(() => {});
        else video.pause();
      }
    },
    { threshold: 0.5 },
  );
  for (const v of videos) io.observe(v);
  return io;
}

/**
 * Adds "seen" to each section once 35% of it is on screen, then stops watching it.
 * @param {Element[]} sections
 * @param {typeof IntersectionObserver | undefined} IO
 * @returns {IntersectionObserver | null}
 */
export function markSeen(sections, IO) {
  if (typeof IO !== 'function') return null;
  const io = new IO(
    (entries) => {
      for (const { target, isIntersecting } of entries) {
        if (!isIntersecting) continue;
        target.classList.add('seen');
        io.unobserve(target);
      }
    },
    { threshold: 0.35 },
  );
  for (const s of sections) io.observe(s);
  return io;
}

/**
 * Wires the page: the hero demo honours reduced motion; the chapter clips and the reveal sections
 * are watched only when the visitor hasn't asked for less motion.
 * @param {Document} doc
 * @param {{ matchMedia: (query: string) => { matches: boolean }, IntersectionObserver?: typeof IntersectionObserver }} win
 */
export function init(doc, win) {
  const matchMediaFn = (q) => win.matchMedia(q);
  const demo = doc.getElementById('demo');
  if (demo) respectReducedMotion(/** @type {HTMLVideoElement} */ (demo), matchMediaFn);
  if (matchMediaFn('(prefers-reduced-motion: reduce)').matches) return;
  playWhenVisible([...doc.querySelectorAll('video[data-clip]')], win.IntersectionObserver);
  markSeen([...doc.querySelectorAll('[data-reveal]')], win.IntersectionObserver);
}

if (typeof document !== 'undefined' && typeof window !== 'undefined' && typeof window.matchMedia === 'function') {
  init(document, window);
}
