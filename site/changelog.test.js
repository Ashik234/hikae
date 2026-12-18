// @vitest-environment jsdom
import { readFileSync } from 'node:fs';
import { WHATS_NEW } from '../src/whatsNew/notes';

const html = readFileSync('site/changelog.html', 'utf8');
const doc = new DOMParser().parseFromString(html, 'text/html');
const index = new DOMParser().parseFromString(readFileSync('site/index.html', 'utf8'), 'text/html');
const pkg = JSON.parse(readFileSync('package.json', 'utf8'));
const releases = () => [...doc.querySelectorAll('main section.release')];
const versionOf = (s) => s.querySelector('h2').firstChild.textContent.trim();

test('the changelog page has the same protection and theme as the home page', () => {
  const csp = (d) => d.querySelector('meta[http-equiv="Content-Security-Policy"]')?.getAttribute('content');
  expect(csp(doc)).toBe(csp(index));
  const theme = doc.head.querySelector('script[src="theme.js"]');
  expect(theme).not.toBeNull();
  for (const a of ['type', 'defer', 'async']) expect(theme.hasAttribute(a), a).toBe(false);
  expect(doc.head.querySelector('link[rel=stylesheet]')?.getAttribute('href')).toBe('style.css');
  expect(doc.querySelector('#theme-toggle')).not.toBeNull();
  expect(doc.querySelector('script[src="/_vercel/insights/script.js"]')?.hasAttribute('defer')).toBe(true);
  expect(doc.querySelector('link[rel=canonical]')?.getAttribute('href')).toBe('https://hikae.vercel.app/changelog');
  expect(doc.querySelectorAll('script:not([src])').length).toBe(0);
});

test('releases run newest first, starting with the current version', () => {
  const versions = releases().map(versionOf);
  expect(versions[0]).toBe(pkg.version);
  expect(versions).toEqual(['0.1.5', '0.1.4', '0.1.3', '0.1.2', '0.1.1', '0.1.0'].filter((v) => versions.includes(v)));
  expect(versions.at(-1)).toBe('0.1.0');
});

test('each release has its date and at least one change', () => {
  for (const s of releases()) {
    expect(s.querySelector('h2 time')?.getAttribute('datetime'), versionOf(s)).toMatch(/^\d{4}-\d{2}-\d{2}$/);
    expect(s.querySelectorAll('li > b').length, versionOf(s)).toBeGreaterThan(0);
  }
});

test("every What's new note from the app is on the changelog", () => {
  for (const r of WHATS_NEW) {
    const s = releases().find((x) => versionOf(x) === r.version);
    expect(s, r.version).toBeTruthy();
    const titles = [...s.querySelectorAll('li > b')].map((b) => b.textContent);
    for (const c of r.changes) expect(titles, `${r.version} ${c.title}`).toContain(c.title);
  }
});

test('the home page links to the changelog from the nav and the footer', () => {
  expect(index.querySelector('header nav a[href="changelog.html"]')).not.toBeNull();
  expect(index.querySelector('footer a[href="changelog.html"]')).not.toBeNull();
});

test('the changelog leads home and to the download', () => {
  expect(doc.querySelector('header a.brand')?.getAttribute('href')).toBe('./');
  expect(doc.querySelector('a.nav-download')?.getAttribute('href')).toBe('https://github.com/Ashik234/hikae/releases/latest');
});
