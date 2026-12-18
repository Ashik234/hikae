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

if (typeof document !== 'undefined' && typeof window !== 'undefined' && typeof window.matchMedia === 'function') {
  const demo = document.getElementById('demo');
  if (demo instanceof HTMLVideoElement) respectReducedMotion(demo);
  if (!window.matchMedia('(prefers-reduced-motion: reduce)').matches) {
    playWhenVisible([...document.querySelectorAll('video[data-clip]')], window.IntersectionObserver);
  }
}
