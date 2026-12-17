// The demo autoplays on a loop. Visitors who ask their system for less motion get it paused
// (the video's controls play it on request).

/**
 * @param {HTMLVideoElement} video
 * @param {(query: string) => { matches: boolean }} [matchMediaFn]
 */
export function respectReducedMotion(video, matchMediaFn = (q) => window.matchMedia(q)) {
  if (!matchMediaFn('(prefers-reduced-motion: reduce)').matches) return;
  video.removeAttribute('autoplay');
  video.pause();
}

if (typeof document !== 'undefined' && typeof window !== 'undefined' && typeof window.matchMedia === 'function') {
  const video = document.querySelector('video');
  if (video instanceof HTMLVideoElement) respectReducedMotion(video);
}
