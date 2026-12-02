import { formatHotkey, hotkeyFromEvent } from './hotkey';

const key = (code: string, mods: Partial<Record<'ctrlKey' | 'altKey' | 'shiftKey' | 'metaKey', boolean>> = {}) => ({
  code,
  ctrlKey: false,
  altKey: false,
  shiftKey: false,
  metaKey: false,
  ...mods,
});

test('hotkey needs Ctrl, Alt or Win', () => {
  expect(hotkeyFromEvent(key('KeyK', { ctrlKey: true, altKey: true }))).toBe('Control+Alt+K');
  expect(hotkeyFromEvent(key('KeyV', { metaKey: true, altKey: true }))).toBe('Alt+Super+V');
  expect(hotkeyFromEvent(key('Digit1', { altKey: true, shiftKey: true }))).toBe('Alt+Shift+1');
  expect(hotkeyFromEvent(key('KeyA'))).toBeNull();
  expect(hotkeyFromEvent(key('KeyA', { shiftKey: true }))).toBeNull();
  expect(hotkeyFromEvent(key('F5', { shiftKey: true }))).toBeNull();
});

test('hotkey rejects modifiers alone, Tab and Escape', () => {
  expect(hotkeyFromEvent(key('ControlLeft', { ctrlKey: true }))).toBeNull();
  expect(hotkeyFromEvent(key('Tab', { shiftKey: true }))).toBeNull();
  expect(hotkeyFromEvent(key('Tab', { ctrlKey: true }))).toBeNull();
  expect(hotkeyFromEvent(key('Escape', { altKey: true }))).toBeNull();
});

test('formatHotkey uses Windows names', () => {
  expect(formatHotkey('Super+Alt+V')).toBe('Win+Alt+V');
  expect(formatHotkey('Control+Shift+K')).toBe('Ctrl+Shift+K');
});
