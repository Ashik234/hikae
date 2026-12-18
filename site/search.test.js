// @vitest-environment jsdom
import { existsSync, mkdtempSync, readFileSync, readdirSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { buildSite } from '../scripts/build-site.mjs';

const SITE = 'https://hikae.vercel.app';
const parse = (file) => new DOMParser().parseFromString(readFileSync(file, 'utf8'), 'text/html');
const index = parse('site/index.html');
const notFound = () => parse('site/404.html');
const csp = (d) => d.querySelector('meta[http-equiv="Content-Security-Policy"]')?.getAttribute('content');

test('robots.txt lets every crawler in and points at the sitemap', () => {
  const robots = readFileSync('site/robots.txt', 'utf8');
  expect(robots).toMatch(/^User-agent: \*$/m);
  expect(robots).toMatch(/^Allow: \/$/m);
  expect(robots).not.toMatch(/^Disallow: \/\s*$/m);
  expect(robots).toMatch(new RegExp(`^Sitemap: ${SITE}/sitemap\\.xml$`, 'm'));
});

test('the sitemap lists the canonical address of every page and nothing else', () => {
  const xml = new DOMParser().parseFromString(readFileSync('site/sitemap.xml', 'utf8'), 'application/xml');
  expect(xml.querySelector('parsererror')).toBeNull();
  expect(xml.documentElement.namespaceURI).toBe('http://www.sitemaps.org/schemas/sitemap/0.9');
  const locs = [...xml.getElementsByTagName('loc')].map((l) => l.textContent.trim());
  const canonicals = readdirSync('site')
    .filter((f) => f.endsWith('.html') && f !== '404.html')
    .map((f) => parse(`site/${f}`).querySelector('link[rel=canonical]')?.getAttribute('href'));
  expect(canonicals).not.toContain(undefined);
  expect([...locs].sort()).toEqual([...canonicals].sort());
  expect(locs).toEqual([`${SITE}/`, `${SITE}/changelog`]);
});

test('the not-found page has the same protection and look as the home page and stays out of search', () => {
  const d = notFound();
  expect(csp(d)).toBe(csp(index));
  expect(d.querySelector('meta[name=robots]')?.getAttribute('content')).toBe('noindex');
  expect(d.head.querySelector('script[src="/theme.js"]')).not.toBeNull();
  expect(d.head.querySelector('link[rel=stylesheet]')?.getAttribute('href')).toBe('/style.css');
  expect(d.querySelector('#theme-toggle')).not.toBeNull();
  expect(d.querySelectorAll('script:not([src])').length).toBe(0);
  expect(d.querySelector('h1')?.textContent).toMatch(/\S/);
});

test('the not-found page links home and to the changelog', () => {
  const hrefs = [...notFound().querySelectorAll('main a')].map((a) => a.getAttribute('href'));
  expect(hrefs).toContain('/');
  expect(hrefs).toContain('/changelog');
});

test('the not-found page only uses root-relative links, so it works at any depth', () => {
  // Vercel serves it for /any/missing/path, where "style.css" would resolve to /any/missing/style.css.
  const refs = [...notFound().querySelectorAll('[src],[href]')]
    .flatMap((el) => ['src', 'href'].map((a) => el.getAttribute(a)))
    .filter((v) => v && !/^(https:|mailto:)/.test(v));
  expect(refs.length).toBeGreaterThan(0);
  for (const r of refs) expect(r, r).toMatch(/^\//);
});

test('the built site includes robots.txt, sitemap.xml and 404.html', () => {
  const out = mkdtempSync(join(tmpdir(), 'hikae-site-'));
  buildSite(process.cwd(), out);
  for (const f of ['robots.txt', 'sitemap.xml', '404.html']) expect(existsSync(join(out, f)), f).toBe(true);
});

test('the not-found page says there is nothing to paste, over Ctrl + V keys', () => {
  const d = notFound();
  expect(d.querySelector('main h1')?.textContent).toBe('Nothing to paste here.');
  const keys = [...d.querySelectorAll('main .press kbd')].map((k) => k.textContent);
  expect(keys).toEqual(['Ctrl', 'V']);
  expect(d.querySelector('main .press')?.getAttribute('aria-hidden')).toBe('true');
});

test('the not-found page fills the window, so the footer sits at the bottom', () => {
  expect(notFound().body.classList.contains('lost')).toBe(true);
  const css = readFileSync('site/style.css', 'utf8').replace(/\r\n/g, '\n');
  const rule = css.match(/body\.lost \{([^}]*)\}/)?.[1] ?? '';
  expect(rule).toMatch(/min-height: 100vh;/);
  expect(rule).toMatch(/display: flex;/);
  expect(rule).toMatch(/flex-direction: column;/);
  expect(css.match(/\.missing \{([^}]*)\}/)?.[1] ?? '').toMatch(/flex: 1;/);
});

test('the keys only tap when motion is allowed', () => {
  const css = readFileSync('site/style.css', 'utf8').replace(/\r\n/g, '\n');
  const tap = css.indexOf('.press kbd {\n    animation');
  expect(tap).toBeGreaterThan(-1);
  const block = css.lastIndexOf('@media (prefers-reduced-motion: no-preference)', tap);
  expect(block).toBeGreaterThan(-1);
  expect(css.slice(block, tap).match(/^\}/m)).toBeNull();
});
