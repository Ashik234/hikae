import { formatHotkey } from '../../settings/hotkey';
import { buildSteps, type StepPart } from './steps';

const text = (parts: StepPart[]) => parts.map((p) => (typeof p === 'string' ? p : p.key)).join('').trim();
const none = { hotkey: null, grabHotkey: null, quickPaste: null };

describe('buildSteps', () => {
  it('has 8 steps with the spec titles', () => {
    expect(buildSteps(none).map((s) => s.title)).toEqual([
      'Search everything you copied',
      'Filters',
      'Paste',
      'Preview',
      'Boards',
      'Snippets',
      'Combine copies',
      'Settings',
    ]);
  });

  it('uses the real hotkeys', () => {
    const s = buildSteps({ hotkey: 'Super+Alt+V', grabHotkey: 'Super+Shift+X', quickPaste: 'ctrlShift' });
    expect(s[0].body).toContainEqual({ key: formatHotkey('Super+Alt+V') });
    expect(s[4].body).toContainEqual({ key: 'Ctrl+Shift+1–9' });
    expect(s[7].body).toContainEqual({ key: formatHotkey('Super+Shift+X') });
  });

  it('names the quick paste board', () => {
    const keys = { hotkey: null, grabHotkey: null, quickPaste: 'ctrlAlt' as const };
    expect(text(buildSteps({ ...keys, quickPasteBoard: 'Work' })[4].body).endsWith(') uses Work.')).toBe(true);
    expect(text(buildSteps({ ...keys, quickPasteBoard: null })[4].body).endsWith(') uses Pinned.')).toBe(true);
    expect(text(buildSteps(keys)[4].body).endsWith(') uses Pinned.')).toBe(true);
    expect(text(buildSteps({ ...none, quickPasteBoard: 'Work' })[4].body)).not.toContain('Work');
  });

  it('leaves out sentences for keys that are off', () => {
    const s = buildSteps(none);
    expect(text(s[0].body).endsWith('shows only items from one app.')).toBe(true);
    expect(text(s[4].body).endsWith('saves an item to a board.')).toBe(true);
    expect(text(s[7].body).endsWith('lives there.')).toBe(true);
  });
});
