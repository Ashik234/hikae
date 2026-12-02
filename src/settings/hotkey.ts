/** `Super+Alt+V` → `Win+Alt+V`, `Control` → `Ctrl`. */
export function formatHotkey(accel: string): string {
  return accel
    .split('+')
    .map((part) => (part === 'Super' ? 'Win' : part === 'Control' || part === 'CommandOrControl' ? 'Ctrl' : part))
    .join('+');
}

const MODIFIER_CODES = /^(Control|Alt|Shift|Meta|OS)(Left|Right)?$/;

interface KeyLike {
  code: string;
  ctrlKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
  metaKey: boolean;
}

/** Keys that move focus or cancel; never the main key of a shortcut. */
const RESERVED_CODES = new Set(['Tab', 'Escape']);

/**
 * The global-shortcut accelerator for a key press (e.g. `Control+Alt+K`), or null when it
 * can't be a global shortcut: only modifiers held, no Ctrl/Alt/Win (Shift alone would
 * swallow ordinary typing in every app), or Tab/Escape as the key.
 */
export function hotkeyFromEvent(e: KeyLike): string | null {
  if (!e.code || MODIFIER_CODES.test(e.code) || RESERVED_CODES.has(e.code)) return null;
  if (!e.ctrlKey && !e.altKey && !e.metaKey) return null;
  const mods = [
    e.ctrlKey && 'Control',
    e.altKey && 'Alt',
    e.shiftKey && 'Shift',
    e.metaKey && 'Super',
  ].filter(Boolean) as string[];
  const key = e.code.replace(/^Key([A-Z])$/, '$1').replace(/^Digit(\d)$/, '$1');
  return [...mods, key].join('+');
}
