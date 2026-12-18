// The hero demo autoplays on a loop; the chapter clips play only while they are on screen, so a
// visitor doesn't download five videos at once. Visitors who ask their system for less motion get
// nothing playing by itself (every video's controls still play it on request). Without
// IntersectionObserver the clips simply wait for a click.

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
 * Wires the page: the hero demo honours reduced motion; the chapter clips are watched only when
 * the visitor hasn't asked for less motion.
 * @param {Document} doc
 * @param {{ matchMedia: (query: string) => { matches: boolean }, IntersectionObserver?: typeof IntersectionObserver }} win
 */
export function init(doc, win) {
  const matchMediaFn = (q) => win.matchMedia(q);
  const demo = doc.getElementById('demo');
  if (demo) respectReducedMotion(/** @type {HTMLVideoElement} */ (demo), matchMediaFn);
  if (matchMediaFn('(prefers-reduced-motion: reduce)').matches) return;
  playWhenVisible([...doc.querySelectorAll('video[data-clip]')], win.IntersectionObserver);
}

if (typeof document !== 'undefined' && typeof window !== 'undefined' && typeof window.matchMedia === 'function') {
  init(document, window);
}
