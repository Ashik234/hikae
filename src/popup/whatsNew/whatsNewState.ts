import { useEffect } from 'react';
import { create } from 'zustand';
import { appVersion, getSettings, onPopupHidden, onSettingsChanged, setWhatsNewSeen } from '../../api';
import { usePopupStore } from '../../store';
import type { Settings } from '../../types';
import { compareVersions, unseenReleases, WHATS_NEW, type WhatsNewRelease } from '../../whatsNew/notes';
import { useTourStore } from '../tour/tourState';

export interface WhatsNewState {
  settingsLoaded: boolean;
  /** Newest notes version the user closed (from settings). */
  seen: string | null;
  /** The running app version. */
  version: string | null;
  open: boolean;
  /** What the open card lists, newest first; [] when closed. */
  releases: WhatsNewRelease[];
  /** Index into flatChanges(releases) being shown with "Show me"; null = the list. */
  focus: number | null;
  /** Closed once this run, so a failed save never brings it back. */
  closedThisRun: boolean;
  syncSettings(s: Pick<Settings, 'whatsNewSeen'> | null | undefined): void;
  setVersion(v: string): void;
  maybeOpen(): void;
  showMe(i: number): void;
  backToList(): void;
  close(): void;
  hide(): void;
}

export const useWhatsNewStore = create<WhatsNewState>()((set, get) => ({
  settingsLoaded: false,
  seen: null,
  version: null,
  open: false,
  releases: [],
  focus: null,
  closedThisRun: false,
  syncSettings(s) {
    // A payload without the field (older backend) leaves it unknown rather than crashing.
    if (s) set({ settingsLoaded: true, seen: typeof s.whatsNewSeen === 'string' ? s.whatsNewSeen : null });
  },
  setVersion(version) {
    if (typeof version === 'string') set({ version });
  },
  maybeOpen() {
    const w = get();
    if (w.open || w.closedThisRun || !w.settingsLoaded || w.version === null) return;
    const t = useTourStore.getState();
    if (!(t.visible && t.step === null && t.welcomeDone && (t.tourSeen || t.seenThisRun))) return;
    const p = usePopupStore.getState();
    // `pending`: every show resets the list and reloads it; wait for the rows so "Show me"
    // can find its target.
    if (p.pending || p.viewerOpen || p.previewOpen || p.menu || p.pickerOpen || p.multi.length > 0) return;
    const releases = unseenReleases(w.seen ?? w.version, WHATS_NEW);
    if (releases.length > 0) set({ open: true, releases, focus: null });
  },
  showMe(i) {
    if (get().open) set({ focus: i });
  },
  backToList() {
    set({ focus: null });
  },
  close() {
    const { open, version, releases } = get();
    if (!open) return;
    const newest = releases[0]?.version;
    const next = !newest || (version !== null && compareVersions(version, newest) >= 0) ? version : newest;
    set({ open: false, focus: null, releases: [], closedThisRun: true, ...(next && { seen: next }) });
    if (next) void setWhatsNewSeen(next).catch((err) => console.warn("saving the What's new state failed", err));
  },
  hide() {
    set({ open: false, focus: null, releases: [] });
  },
}));

/** Handles a keydown while the card is open: the popup's own keys do nothing. */
export function handleWhatsNewKey(e: KeyboardEvent): void {
  const { key } = e;
  // A held key's auto-repeat never closes the card (the after-tour guard lasts at most 1 s).
  if (e.repeat && (key === 'Enter' || key === 'Escape')) {
    e.preventDefault();
    return;
  }
  // Tab belongs to the card; a focused card button runs its own click on Enter.
  if (key === 'Tab' || (key === 'Enter' && document.activeElement?.closest('[data-wn-action]'))) return;
  e.preventDefault();
  if (key === 'Escape') useWhatsNewStore.getState().close();
}

/** Popup hook: settings and version sync, hide listener, open checks. */
export function useWhatsNew(): void {
  useEffect(() => {
    let cancelled = false;
    const unlisteners: Array<() => void> = [];
    const keep = (p: Promise<() => void>) => void p.then((un) => (cancelled ? un() : unlisteners.push(un)));
    const wn = useWhatsNewStore.getState;
    void getSettings()
      .then((s) => !cancelled && wn().syncSettings(s))
      .catch(console.error);
    void appVersion()
      .then((v) => !cancelled && wn().setVersion(v))
      .catch(console.error);
    keep(onSettingsChanged((s) => wn().syncSettings(s)));
    keep(onPopupHidden(() => wn().hide()));
    // Deferred a tick, like the tour, so the popup has rendered and the tour has had its turn.
    let timer: ReturnType<typeof setTimeout> | undefined;
    const check = () => {
      clearTimeout(timer);
      timer = setTimeout(() => wn().maybeOpen(), 0);
    };
    unlisteners.push(usePopupStore.subscribe(check), useTourStore.subscribe(check), useWhatsNewStore.subscribe(check));
    return () => {
      cancelled = true;
      clearTimeout(timer);
      unlisteners.forEach((un) => un());
    };
  }, []);
}
