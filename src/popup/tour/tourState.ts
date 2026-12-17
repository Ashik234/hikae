import { useEffect } from 'react';
import { create } from 'zustand';
import { getSettings, onPopupHidden, onPopupShown, onSettingsChanged, setTourSeen } from '../../api';
import { usePopupStore } from '../../store';
import type { Settings } from '../../types';

export type TourTarget = 'search' | 'chips' | 'row' | 'boards' | 'snippets' | 'combine' | 'gear';

/** Step i points at TOUR_TARGETS[i]; steps 3 and 4 share the first row. */
export const TOUR_TARGETS: readonly TourTarget[] = ['search', 'chips', 'row', 'row', 'boards', 'snippets', 'combine', 'gear'];

export interface TourState {
  settingsLoaded: boolean;
  tourSeen: boolean;
  welcomeDone: boolean;
  /** Set when the tour ended this run, so a failed save never brings it back. */
  seenThisRun: boolean;
  visible: boolean;
  /** Running step index into TOUR_TARGETS; null = not running. */
  step: number | null;
  /** Where the next start begins (kept when the popup hides mid-tour). */
  resumeStep: number;
  syncSettings(s: Pick<Settings, 'tourSeen' | 'welcomeDone'> | null | undefined): void;
  setVisible(visible: boolean): void;
  maybeStart(): void;
  next(): void;
  back(): void;
  finish(): void;
}

/** The element for a target, or null when missing or zero-sized. */
export function tourTarget(t: TourTarget): HTMLElement | null {
  const el = document.querySelector<HTMLElement>(`[data-tour="${t}"]`);
  if (!el) return null;
  const r = el.getBoundingClientRect();
  return r.width > 0 && r.height > 0 ? el : null;
}

/** Indices of TOUR_TARGETS whose target is present now. */
export function presentSteps(): number[] {
  const out: number[] = [];
  TOUR_TARGETS.forEach((t, i) => {
    if (tourTarget(t)) out.push(i);
  });
  return out;
}

const initial = {
  settingsLoaded: false,
  tourSeen: false,
  welcomeDone: false,
  seenThisRun: false,
  visible: false,
  step: null,
  resumeStep: 0,
};

export const useTourStore = create<TourState>()((set, get) => ({
  ...initial,
  syncSettings(s) {
    if (!s) return;
    // Only "Show the tour again" (seen -> not seen) clears this run's state.
    const again = get().tourSeen && !s.tourSeen;
    set({ settingsLoaded: true, tourSeen: s.tourSeen, welcomeDone: s.welcomeDone, ...(again && { seenThisRun: false, resumeStep: 0 }) });
  },
  setVisible(visible) {
    const { step } = get();
    set({ visible, ...(!visible && step !== null && { resumeStep: step, step: null }) });
    if (visible) get().maybeStart();
  },
  maybeStart() {
    const t = get();
    if (t.step !== null) return;
    if (!(t.settingsLoaded && !t.tourSeen && !t.seenThisRun && t.welcomeDone && t.visible)) return;
    const p = usePopupStore.getState();
    if (p.items.length === 0 || p.viewerOpen || p.previewOpen || p.menu || p.pickerOpen || p.multi.length > 0) return;
    const present = presentSteps();
    const first = present.find((i) => i >= t.resumeStep) ?? present[0];
    if (first === undefined) return; // nothing to show: leave the popup untouched
    if (p.query !== '') p.setQuery('');
    usePopupStore.setState({ selected: 0 });
    set({ step: first });
  },
  next() {
    const { step } = get();
    if (step === null) return;
    const to = presentSteps().find((i) => i > step);
    if (to === undefined) get().finish();
    else set({ step: to });
  },
  back() {
    const { step } = get();
    if (step === null) return;
    const to = presentSteps().filter((i) => i < step).pop();
    if (to !== undefined) set({ step: to });
  },
  finish() {
    set({ step: null, resumeStep: 0, seenThisRun: true });
    void setTourSeen(true).catch((err) => console.warn('saving the tour state failed', err));
  },
}));

/** Handles a keydown while a tour runs. */
export function handleTourKey(e: KeyboardEvent): void {
  const { key } = e;
  // Tab belongs to the overlay; a focused Next/Back/Done button runs its own click on Enter.
  if (key === 'Tab' || (key === 'Enter' && document.activeElement?.closest('[data-tour-action]'))) return;
  e.preventDefault();
  const t = useTourStore.getState();
  if (key === 'ArrowRight' || key === 'Enter') t.next();
  else if (key === 'ArrowLeft') t.back();
  else if (key === 'Escape') t.finish();
}

/** Popup hook: settings sync, shown/hidden listeners, start checks. */
export function useTour(): void {
  useEffect(() => {
    let cancelled = false;
    const unlisteners: Array<() => void> = [];
    const keep = (p: Promise<() => void>) => void p.then((un) => (cancelled ? un() : unlisteners.push(un)));
    const tour = useTourStore.getState;
    void getSettings()
      .then((s) => !cancelled && tour().syncSettings(s))
      .catch(console.error);
    keep(onSettingsChanged((s) => tour().syncSettings(s)));
    keep(onPopupShown(() => tour().setVisible(true)));
    keep(onPopupHidden(() => tour().setVisible(false)));
    // Deferred a tick so the list and strips have rendered before targets are measured.
    let timer: ReturnType<typeof setTimeout> | undefined;
    const check = () => {
      clearTimeout(timer);
      timer = setTimeout(() => tour().maybeStart(), 0);
    };
    unlisteners.push(usePopupStore.subscribe(check), useTourStore.subscribe(check));
    return () => {
      cancelled = true;
      clearTimeout(timer);
      unlisteners.forEach((un) => un());
    };
  }, []);
}
