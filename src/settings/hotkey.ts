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

/**
 * The global-shortcut accelerator for a key press (e.g. `Control+Alt+K`), or null while
 * only modifiers are held or when no modifier is held.
 */
export function hotkeyFromEvent(e: KeyLike): string | null {
  if (!e.code || MODIFIER_CODES.test(e.code)) return null;
  const mods = [
    e.ctrlKey && 'Control',
    e.altKey && 'Alt',
    e.shiftKey && 'Shift',
    e.metaKey && 'Super',
  ].filter(Boolean) as string[];
  if (mods.length === 0) return null;
  const key = e.code.replace(/^Key([A-Z])$/, '$1').replace(/^Digit(\d)$/, '$1');
  return [...mods, key].join('+');
}
