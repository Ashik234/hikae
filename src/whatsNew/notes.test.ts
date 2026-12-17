import { compareVersions, flatChanges, notesFor, unseenReleases, WHATS_NEW, type WhatsNewRelease } from './notes';

const rel = (version: string): WhatsNewRelease => ({ version, changes: [{ title: `T${version}`, text: 'x', where: 'Settings' }] });
const FAKE = [rel('0.1.7'), rel('0.1.6'), rel('0.1.5')];
const versions = (r: WhatsNewRelease[]) => r.map((x) => x.version);

describe('compareVersions', () => {
  it('compares each part as a number', () => {
    expect(compareVersions('0.1.10', '0.1.9')).toBeGreaterThan(0);
    expect(compareVersions('0.1.5', '0.1.5')).toBe(0);
    expect(compareVersions('0.2', '0.1.9')).toBeGreaterThan(0);
    expect(compareVersions('0.1', '0.1.0')).toBe(0);
    expect(compareVersions('0.1.4', '0.1.5')).toBeLessThan(0);
  });
});

describe('unseenReleases', () => {
  it('returns releases newer than the seen one, newest first', () => {
    expect(versions(unseenReleases('0.1.4', FAKE))).toEqual(['0.1.7', '0.1.6', '0.1.5']);
    expect(versions(unseenReleases('0.1.6', FAKE))).toEqual(['0.1.7']);
    expect(unseenReleases('0.1.7', FAKE)).toEqual([]);
  });

  it('sorts an unordered list newest first', () => {
    expect(versions(unseenReleases('0.1.4', [rel('0.1.5'), rel('0.1.7'), rel('0.1.6')]))).toEqual(['0.1.7', '0.1.6', '0.1.5']);
  });

  it('shows everything once for a malformed seen version', () => {
    expect(versions(unseenReleases('abc', FAKE))).toEqual(['0.1.7', '0.1.6', '0.1.5']);
  });
});

describe('notesFor', () => {
  it('finds the notes of one version', () => {
    expect(notesFor('0.1.6', FAKE)?.version).toBe('0.1.6');
    expect(notesFor('9.9.9', FAKE)).toBeNull();
  });
});

describe('flatChanges', () => {
  it('lists changes in card order', () => {
    expect(flatChanges(FAKE).map((c) => c.title)).toEqual(['T0.1.7', 'T0.1.6', 'T0.1.5']);
  });
});

describe('WHATS_NEW', () => {
  it('0.1.5 lists the privacy page and the update-check switch in About', () => {
    const where = (t: string) => notesFor('0.1.5')?.changes.find((x) => x.title === t)?.where;
    expect(where('Privacy page')).toBe('Settings › About');
    expect(where('Update checks can be turned off')).toBe('Settings › About');
  });

  it('0.1.5 lists Send feedback in About', () => {
    const c = notesFor('0.1.5')?.changes.find((x) => x.title === 'Send feedback');
    expect(c?.where).toBe('Settings › About');
  });

  it('is newest first, starts at 0.1.5 and every change says where it is', () => {
    expect(WHATS_NEW[0].version).toBe('0.1.5');
    expect(versions([...WHATS_NEW])).toEqual(versions(unseenReleases('0', WHATS_NEW)));
    for (const r of WHATS_NEW) {
      expect(r.version).toMatch(/^\d+(\.\d+){0,3}$/);
      for (const c of r.changes) expect(c.target ?? c.where).toBeTruthy();
    }
  });
});
