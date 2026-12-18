// @vitest-environment jsdom
import { readFileSync } from 'node:fs';

const source = readFileSync('site/theme.js', 'utf8');
const root = document.documentElement;
const added = [];

/** Runs theme.js the way the browser does: a plain script, before the page is parsed. */
function run({ systemDark = false } = {}) {
  const stub = vi.fn(() => ({ matches: systemDark }));
  window.matchMedia = stub;
  globalThis.matchMedia = stub;
  // Track the script's listeners so each test starts with a page that has only its own.
  const add = document.addEventListener;
  document.addEventListener = (type, fn, opts) => {
    added.push([type, fn, opts]);
    add.call(document, type, fn, opts);
  };
  try {
    new Function(source)();
  } finally {
    document.addEventListener = add;
  }
}

function pageReady() {
  document.body.innerHTML = '<button id="theme-toggle" type="button" aria-label="Switch theme"></button>';
  document.dispatchEvent(new Event('DOMContentLoaded'));
  return document.getElementById('theme-toggle');
}

afterEach(() => {
  for (const [type, fn, opts] of added.splice(0)) document.removeEventListener(type, fn, opts);
});

beforeEach(() => {
  delete root.dataset.theme;
  localStorage.clear();
  vi.restoreAllMocks();
});

test('the first visit follows the system', () => {
  run({ systemDark: true });
  expect(root.dataset.theme).toBe('dark');
  delete root.dataset.theme;
  run({ systemDark: false });
  expect(root.dataset.theme).toBe('light');
});

test('a saved choice wins over the system', () => {
  localStorage.setItem('hikae-theme', 'light');
  run({ systemDark: true });
  expect(root.dataset.theme).toBe('light');
});

test('a saved value that is not a theme is ignored', () => {
  localStorage.setItem('hikae-theme', 'purple');
  run({ systemDark: true });
  expect(root.dataset.theme).toBe('dark');
});

test('the switch flips the theme, saves it and relabels itself', () => {
  run({ systemDark: false });
  const button = pageReady();
  expect(button.getAttribute('aria-label')).toBe('Switch to dark theme');
  button.click();
  expect(root.dataset.theme).toBe('dark');
  expect(localStorage.getItem('hikae-theme')).toBe('dark');
  expect(button.getAttribute('aria-label')).toBe('Switch to light theme');
  button.click();
  expect(root.dataset.theme).toBe('light');
  expect(localStorage.getItem('hikae-theme')).toBe('light');
});

test('the switch still works when storage is blocked', () => {
  vi.spyOn(Storage.prototype, 'getItem').mockImplementation(() => {
    throw new Error('SecurityError');
  });
  vi.spyOn(Storage.prototype, 'setItem').mockImplementation(() => {
    throw new Error('SecurityError');
  });
  run({ systemDark: true });
  expect(root.dataset.theme).toBe('dark');
  const button = pageReady();
  button.click();
  expect(root.dataset.theme).toBe('light');
});
