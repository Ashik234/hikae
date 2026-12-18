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
 * In-page links (the logo, the nav, "Watch the demo") scroll to their section without adding
 * "#section" to the address. Scrolling follows the CSS (smooth, or instant for reduced motion);
 * focus moves to the section so keyboard users continue from there. Links elsewhere, sections that
 * don't exist and new-tab clicks keep the browser's own behaviour.
 * @param {Document} doc
 * @param {{ scrollTo: (options: ScrollToOptions) => void }} win
 * @returns {() => void} removes the handler
 */
export function scrollWithoutHash(doc, win) {
  const onClick = (/** @type {MouseEvent} */ e) => {
    if (e.defaultPrevented || e.button !== 0 || e.ctrlKey || e.metaKey || e.shiftKey || e.altKey) return;
    const link = /** @type {Element} */ (e.target).closest?.('a[href^="#"]');
    if (!link) return;
    const id = link.getAttribute('href').slice(1);
    if (id === 'top') {
      e.preventDefault();
      win.scrollTo({ top: 0 });
      return;
    }
    const target = id && doc.getElementById(id);
    if (!target) return;
    e.preventDefault();
    target.scrollIntoView();
    if (!target.hasAttribute('tabindex')) target.setAttribute('tabindex', '-1');
    target.focus({ preventScroll: true });
  };
  doc.addEventListener('click', onClick);
  return () => doc.removeEventListener('click', onClick);
}

/**
 * Wires the page: the hero demo honours reduced motion; the chapter clips and the reveal sections
 * are watched only when the visitor hasn't asked for less motion.
 * @param {Document} doc
 * @param {{ matchMedia: (query: string) => { matches: boolean }, IntersectionObserver?: typeof IntersectionObserver, scrollTo: (options: ScrollToOptions) => void }} win
 * @returns {() => void} removes the link handler (for tests)
 */
export function init(doc, win) {
  const matchMediaFn = (q) => win.matchMedia(q);
  const removeLinks = scrollWithoutHash(doc, win);
  const demo = doc.getElementById('demo');
  if (demo) respectReducedMotion(/** @type {HTMLVideoElement} */ (demo), matchMediaFn);
  if (matchMediaFn('(prefers-reduced-motion: reduce)').matches) return removeLinks;
  playWhenVisible([...doc.querySelectorAll('video[data-clip]')], win.IntersectionObserver);
  markSeen([...doc.querySelectorAll('[data-reveal]')], win.IntersectionObserver);
  return removeLinks;
}

if (typeof document !== 'undefined' && typeof window !== 'undefined' && typeof window.matchMedia === 'function') {
  init(document, window);
}
