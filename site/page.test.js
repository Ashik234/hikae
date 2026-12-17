// @vitest-environment jsdom
import { readFileSync, readdirSync } from 'node:fs';

const html = readFileSync('site/index.html', 'utf8');
const doc = new DOMParser().parseFromString(html, 'text/html');
const published = new Set([
  'style.css',
  'download.js',
  'motion.js',
  'hikae-seal.svg',
  ...readdirSync('docs/media').map((f) => `media/${f}`),
]);

test('every local reference is published', () => {
  const refs = [...doc.querySelectorAll('[src],[href],[poster]')]
    .flatMap((el) => ['src', 'href', 'poster'].map((a) => el.getAttribute(a)))
    .filter((v) => v && !/^(https:|mailto:|#)/.test(v));
  expect(refs.length).toBeGreaterThan(0);
  for (const r of refs) expect(published.has(r), r).toBe(true);
});

test('loads nothing from other sites', () => {
  for (const el of doc.querySelectorAll('script[src],link[href],img[src],video[src],source[src]')) {
    expect(el.getAttribute('src') ?? el.getAttribute('href')).not.toMatch(/^https?:/);
  }
  expect(html).not.toMatch(/fonts\.googleapis|googletagmanager|analytics/i);
});

test('the hero says what Hikae is and downloads without JavaScript', () => {
  expect(doc.querySelector('h1')?.textContent).toBe('A copy kept for later.');
  const button = doc.getElementById('download');
  expect(button?.textContent?.trim()).toBe('Download for Windows');
  expect(button?.getAttribute('href')).toBe('https://github.com/Ashik234/hikae/releases/latest');
  expect(doc.getElementById('download-info')).not.toBeNull();
  expect(html).toContain('More info');
  expect(html).not.toMatch(/winget/i);
});

test('links to privacy, bug reports and the license', () => {
  const hrefs = [...doc.querySelectorAll('a')].map((a) => a.getAttribute('href'));
  expect(hrefs).toContain('https://github.com/Ashik234/hikae/blob/main/PRIVACY.md');
  expect(hrefs).toContain('https://github.com/Ashik234/hikae/issues/new?template=bug_report.yml');
  expect(hrefs).toContain('https://github.com/Ashik234/hikae/blob/main/LICENSE');
  expect(doc.body.textContent).toContain('No account, no telemetry. Your history is encrypted on your PC and never uploaded.');
});

test('the demo is the real video, muted and looping', () => {
  const video = doc.querySelector('video');
  expect(video?.getAttribute('src') ?? video?.querySelector('source')?.getAttribute('src')).toBe('media/hikae-demo.mp4');
  for (const a of ['muted', 'loop', 'autoplay', 'playsinline', 'controls']) expect(video?.hasAttribute(a), a).toBe(true);
  expect(doc.querySelector('script[src="motion.js"]')).not.toBeNull();
  expect(video?.getAttribute('aria-label')).toMatch(/INV-2041/);
});

test('the workflow publishes exactly the site, the media and the seal', () => {
  const wf = readFileSync('.github/workflows/pages.yml', 'utf8');
  expect(wf).toMatch(/cp -r site\/\. _site\//);
  expect(wf).toMatch(/cp -r docs\/media _site\/media/);
  expect(wf).toMatch(/cp assets\/logo\/hikae-seal\.svg _site\//);
  expect(wf).toMatch(/rm -f _site\/\*\.test\.js/);
  expect(wf).not.toMatch(/cp -r docs\/(?!media)/);
  expect(wf).toMatch(/uses: actions\/deploy-pages@[0-9a-f]{40}/);
  expect(readFileSync('docs/QA.md', 'utf8')).toContain('Actions › Site › Run workflow');
});
