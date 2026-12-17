import { formatHotkey } from '../../settings/hotkey';
import type { Settings } from '../../types';

export type StepPart = string | { key: string };
export interface TourStep {
  title: string;
  body: StepPart[];
}
export interface StepKeys {
  /** uiInfo().hotkey (null = none registered). */
  hotkey: string | null;
  /** uiInfo().grabHotkey (null = off or unregistered). */
  grabHotkey: string | null;
  /** null when quick paste is off. */
  quickPaste: Settings['quickPasteKeys'] | null;
  /** Name of the quick paste board; null or missing = Pinned (also for a deleted board). */
  quickPasteBoard?: string | null;
}

const MODS: Record<Settings['quickPasteKeys'], string> = {
  ctrlAlt: 'Ctrl+Alt',
  ctrlShift: 'Ctrl+Shift',
  altShift: 'Alt+Shift',
};

const k = (key: string): StepPart => ({ key });

/** The 8 steps, same order as TOUR_TARGETS. */
export function buildSteps({ hotkey, grabHotkey, quickPaste, quickPasteBoard }: StepKeys): TourStep[] {
  return [
    {
      title: 'Search everything you copied',
      body: [
        'Type to find anything. ',
        k('app:chrome'),
        ' shows only items from one app.',
        ...(hotkey ? [' ', k(formatHotkey(hotkey)), ' opens Hikae anywhere.'] : []),
      ],
    },
    { title: 'Filters', body: ['Show only text, links, images or files.'] },
    {
      title: 'Paste',
      body: [
        k('Enter'),
        ' pastes. ',
        k('Shift+Enter'),
        ' pastes plain. Right-click › Paste as for more. ',
        k('Ctrl'),
        '+click several rows to paste them together or one by one.',
      ],
    },
    {
      title: 'Preview',
      body: [
        k('Space'),
        ' previews it. Images open the viewer; ',
        k('T'),
        ' there shows their text. ',
        k('Ctrl+Q'),
        ' shows a QR code for your phone.',
      ],
    },
    {
      title: 'Boards',
      body: [
        k('Ctrl+B'),
        ' saves an item to a board.',
        ...(quickPaste ? [' Quick paste (', k(`${MODS[quickPaste]}+1–9`), `) uses ${quickPasteBoard ?? 'Pinned'}.`] : []),
      ],
    },
    {
      title: 'Snippets',
      body: [
        'Saved text where ',
        k('{date}'),
        ', ',
        k('{clipboard}'),
        ' and ',
        k('{cursor}'),
        ' fill in when you paste.',
      ],
    },
    { title: 'Combine copies', body: ['Turn it on and every copy is added to one item, so you paste once.'] },
    {
      title: 'Settings',
      body: [
        k('Ctrl+,'),
        ' opens Settings; "Show the tour again" lives there.',
        ...(grabHotkey ? [' ', k(formatHotkey(grabHotkey)), ' grabs text from anywhere on screen.'] : []),
      ],
    },
  ];
}
