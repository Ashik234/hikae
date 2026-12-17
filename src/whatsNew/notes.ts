import type { TourTarget } from '../popup/tour/tourState';

/** One change on the What's new card. `target` (a popup control) gets "Show me"; else `where`. */
export interface WhatsNewChange {
  title: string;
  text: string;
  target?: TourTarget;
  where?: string;
}

export interface WhatsNewRelease {
  version: string;
  changes: WhatsNewChange[];
  /** One line of small fixes, shown as "Also fixed: …". */
  fixes?: string;
}

/**
 * Hand-written for each release, newest first (see docs/RELEASING.md). A `target` only for
 * controls in the popup.
 */
export const WHATS_NEW: readonly WhatsNewRelease[] = [
  {
    version: '0.1.5',
    changes: [
      { title: 'Tour of Hikae', text: 'A short walk through the popup. Start it again any time.', where: 'Settings › General' },
      { title: "What's new", text: 'This card, after each update. The notes for your version are also in About.', where: 'Settings › About' },
      { title: 'Pause recording, explained', text: 'Shows whether new copies are being saved, and until when.', where: 'Settings › Privacy' },
      { title: 'Send feedback', text: 'Report a bug or suggest an idea; your Hikae and Windows versions are filled in.', where: 'Settings › About' },
      { title: 'Privacy page', text: 'What Hikae keeps, where, and the only things that go online.', where: 'Settings › About' },
      {
        title: 'Update checks can be turned off',
        text: 'Check for updates automatically, with Check for updates still there when you want it.',
        where: 'Settings › About',
      },
    ],
    fixes: 'link buttons in Settings › About are readable; each Settings section opens at its top.',
  },
];

/** Compares dotted versions part by part as numbers; a missing or non-numeric part is 0. */
export function compareVersions(a: string, b: string): number {
  const pa = a.split('.');
  const pb = b.split('.');
  for (let i = 0; i < Math.max(pa.length, pb.length); i++) {
    const d = (Number(pa[i]) || 0) - (Number(pb[i]) || 0);
    if (d !== 0) return d;
  }
  return 0;
}

/** Releases newer than `seen`, newest first. */
export function unseenReleases(seen: string, notes: readonly WhatsNewRelease[] = WHATS_NEW): WhatsNewRelease[] {
  return notes.filter((r) => compareVersions(r.version, seen) > 0).sort((x, y) => compareVersions(y.version, x.version));
}

export function notesFor(version: string, notes: readonly WhatsNewRelease[] = WHATS_NEW): WhatsNewRelease | null {
  return notes.find((r) => compareVersions(r.version, version) === 0) ?? null;
}

/** Every change of `releases`, in card order. */
export function flatChanges(releases: readonly WhatsNewRelease[]): WhatsNewChange[] {
  return releases.flatMap((r) => r.changes);
}
