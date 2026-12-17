/** The after-overlay key guard shared by the first-run tour and the What's new card. */

let stopGuard: (() => void) | null = null;

/** Removes the after-tour key guard now (tests call it between cases). */
export function stopKeyGuard(): void {
  stopGuard?.();
}

/**
 * Runs when the tour ends. A held Enter or Esc that ended it keeps auto-repeating into the
 * popup's own key map (Enter would paste the top item, Esc hide the popup), so repeats are
 * swallowed until that key is released, and a fresh Enter/Esc within 300 ms of the end too.
 * Gone after the release (and the 300 ms), or after 1 s whatever happens.
 */
export function swallowKeysAfterTour(): void {
  stopKeyGuard();
  const until = performance.now() + 300;
  let held = true;
  const stop = () => {
    window.removeEventListener('keydown', onDown, true);
    window.removeEventListener('keyup', onUp, true);
    clearTimeout(safety);
    if (stopGuard === stop) stopGuard = null;
  };
  stopGuard = stop;
  const onDown = (e: globalThis.KeyboardEvent) => {
    const early = (e.key === 'Enter' || e.key === 'Escape') && performance.now() < until;
    if ((e.repeat && held) || early) {
      e.preventDefault();
      e.stopImmediatePropagation();
    }
  };
  const onUp = () => {
    held = false;
    setTimeout(stop, Math.max(0, until - performance.now()));
  };
  window.addEventListener('keydown', onDown, true);
  window.addEventListener('keyup', onUp, true);
  const safety = setTimeout(stop, 1000);
}
