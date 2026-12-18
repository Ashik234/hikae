// @vitest-environment jsdom
import { existsSync, mkdtempSync, readFileSync, readdirSync, rmSync, statSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { buildSite } from '../scripts/build-site.mjs';

const html = readFileSync('site/index.html', 'utf8');
const css = readFileSync('site/style.css', 'utf8');
const doc = new DOMParser().parseFromString(html, 'text/html');
const vercel = JSON.parse(readFileSync('vercel.json', 'utf8'));
const metaCsp = doc.querySelector('meta[http-equiv="Content-Security-Policy"]')?.getAttribute('content');
let out;
beforeEach(() => {
  out = mkdtempSync(join(tmpdir(), 'hikae-site-'));
});
afterEach(() => {
  rmSync(out, { recursive: true, force: true });
});
const meta = (p) => doc.querySelector(`meta[property="${p}"], meta[name="${p}"]`)?.getAttribute('content');
const CHAPTERS = ['find', 'keep', 'paste', 'private'];

/** Bold first-column names of the README's feature tables, in order. */
function readmeFeatures() {
  const readme = readFileSync('README.md', 'utf8');
  const section = readme.slice(readme.indexOf('## Features'), readme.indexOf('## Keyboard shortcuts'));
  return [...section.matchAll(/^\| \*\*(.+?)\*\* \|/gm)].map((m) => m[1]);
}

test('builds exactly the published set', () => {
  const files = buildSite(process.cwd(), out);
  const expected = [
    ...readdirSync('site').filter((f) => !f.endsWith('.test.js')),
    ...readdirSync('docs/media').map((f) => `media/${f}`),
    'hikae-seal.svg',
  ].sort();
  expect(files).toEqual(expected);
  expect(files.some((f) => f.endsWith('.test.js') || f.endsWith('.md'))).toBe(false);
});

test('every local reference on every page resolves in the built site', () => {
  buildSite(process.cwd(), out);
  const pages = readdirSync('site').filter((f) => f.endsWith('.html'));
  expect(pages).toContain('changelog.html');
  for (const page of pages) {
    const d = new DOMParser().parseFromString(readFileSync(`site/${page}`, 'utf8'), 'text/html');
    const refs = [...d.querySelectorAll('[src],[href],[poster]')]
      .flatMap((el) => ['src', 'href', 'poster'].map((a) => el.getAttribute(a)))
      .filter((v) => v && !/^(https:|mailto:|#|\/_vercel\/)/.test(v));
    expect(refs.length, page).toBeGreaterThan(0);
    // cleanUrls (checked below) serves /changelog from changelog.html and / from index.html
    const served = (p) => existsSync(join(out, p)) || existsSync(join(out, `${p}.html`));
    for (const r of refs) expect(served(r.split('#')[0]), `${page}: ${r}`).toBe(true);
  }
});

test('no page links to an address ending in .html, so the address bar never shows one', () => {
  for (const page of readdirSync('site').filter((f) => f.endsWith('.html'))) {
    const d = new DOMParser().parseFromString(readFileSync(`site/${page}`, 'utf8'), 'text/html');
    for (const a of d.querySelectorAll('a[href]')) {
      const href = a.getAttribute('href');
      if (/^(https:|mailto:|#)/.test(href)) continue;
      expect(href.split('#')[0], `${page}: ${href}`).not.toMatch(/\.html$|^\.\/?$/);
    }
  }
});

test('vercel.json builds with the script, installs nothing, outputs _site', () => {
  expect(vercel.framework).toBeNull();
  expect(vercel.buildCommand).toBe('node scripts/build-site.mjs');
  expect(vercel.outputDirectory).toBe('_site');
  expect(vercel.installCommand).toBe('echo "nothing to install"');
  expect(vercel.cleanUrls).toBe(true);
});

test('the skip rule watches every path the build reads', () => {
  expect(vercel.ignoreCommand).toMatch(/^git diff --quiet "\$\{VERCEL_GIT_PREVIOUS_SHA:-HEAD\^\}" HEAD -- /);
  // a git error (exit 128, e.g. the previous commit is outside a shallow clone) must build, not skip
  expect(vercel.ignoreCommand).toMatch(/ \|\| exit 1$/);
  const watched = vercel.ignoreCommand.split(' -- ')[1].split(' ');
  for (const p of ['site', 'docs/media', 'assets/logo/hikae-seal.svg', 'vercel.json', 'scripts/build-site.mjs'])
    expect(watched).toContain(p);
});

test("the header CSP is the page's CSP plus frame-ancestors", () => {
  const all = vercel.headers.find((h) => h.source === '/(.*)').headers;
  const get = (k) => all.find((h) => h.key === k)?.value;
  expect(get('Content-Security-Policy')).toBe(`${metaCsp}; frame-ancestors 'none'; base-uri 'none'; form-action 'none'`);
  expect(get('X-Content-Type-Options')).toBe('nosniff');
  expect(get('Referrer-Policy')).toBe('no-referrer');
  expect(get('Permissions-Policy')).toMatch(/camera=\(\)/);
  const media = vercel.headers.find((h) => h.source === '/media/(.*)').headers;
  expect(media).toContainEqual({ key: 'Cache-Control', value: 'public, max-age=86400' });
});

test('loads nothing from other sites', () => {
  for (const el of doc.querySelectorAll('script[src],link[href]:not([rel=canonical]),img[src],video[src],source[src]')) {
    expect(el.getAttribute('src') ?? el.getAttribute('href')).not.toMatch(/^https?:/);
  }
  expect(html).not.toMatch(/fonts\.googleapis|googletagmanager|analytics/i);
});

test('the CSP is unchanged', () => {
  expect(doc.querySelector('meta[http-equiv="Content-Security-Policy"]')?.getAttribute('content')).toBe(
    "default-src 'self'; img-src 'self'; media-src 'self'; style-src 'self'; script-src 'self'; connect-src 'self' https://api.github.com",
  );
});

test('visits are counted by Vercel Web Analytics from the site itself', () => {
  const s = doc.querySelector('script[src="/_vercel/insights/script.js"]');
  expect(s?.hasAttribute('defer')).toBe(true);
  expect(doc.querySelectorAll('script:not([src])').length).toBe(0); // no inline va() queue
  expect(metaCsp).toContain("connect-src 'self' https://api.github.com");
});

test('PRIVACY.md says the website counts visits and the app does not', () => {
  const p = readFileSync('PRIVACY.md', 'utf8');
  expect(p).toContain('Vercel Web Analytics');
  expect(p).toContain('hikae.vercel.app');
  expect(p).toMatch(/country, browser, operating\s+system and device type/);
});

test('theme.js loads first, as a plain script, so the saved theme paints with the page', () => {
  const head = doc.head;
  const s = head.querySelector('script[src="theme.js"]');
  expect(s).not.toBeNull();
  for (const a of ['type', 'defer', 'async']) expect(s.hasAttribute(a), a).toBe(false);
  const all = [...head.children];
  expect(all.indexOf(s)).toBeLessThan(all.indexOf(head.querySelector('link[rel=stylesheet]')));
});

test('the nav has the light and dark switch', () => {
  const b = doc.querySelector('header nav button#theme-toggle');
  expect(b?.getAttribute('type')).toBe('button');
  expect(b?.getAttribute('aria-label')).toBeTruthy();
});

test('dark comes from the switch, or from the system before the switch is used', () => {
  expect(css).toMatch(/:root\[data-theme="dark"\]\s*\{[^}]*--bg:/);
  const media = css.slice(css.indexOf('@media (prefers-color-scheme: dark)'));
  expect(media).toMatch(/^@media \(prefers-color-scheme: dark\)\s*\{\s*:root:not\(\[data-theme\]\)\s*\{[^}]*--bg:/);
  expect(css).toMatch(/:root:not\(\[data-theme\]\) \.theme-toggle\s*\{[^}]*display:\s*none/);
});

test('the hero says what Hikae is and downloads without JavaScript', () => {
  expect(doc.querySelector('h1')?.textContent).toBe("Win+V forgets. Hikae doesn't.");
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

test('the nav reaches every part', () => {
  const hrefs = [...doc.querySelectorAll('header nav a')].map((a) => a.getAttribute('href'));
  for (const h of ['#features', '#compare', '#faq']) expect(hrefs).toContain(h);
});

test('the demo is the real video, muted and looping', () => {
  const video = doc.getElementById('demo');
  expect(video?.tagName).toBe('VIDEO');
  expect(video?.getAttribute('src')).toBe('media/hikae-demo.mp4');
  for (const a of ['muted', 'loop', 'autoplay', 'playsinline']) expect(video?.hasAttribute(a), a).toBe(true);
  expect(video?.hasAttribute('controls')).toBe(false);
  expect(doc.querySelector('script[src="motion.js"]')).not.toBeNull();
  expect(video?.getAttribute('aria-label')).toMatch(/INV-2041/);
});

test('every README feature is on the page, by its README name', () => {
  const names = readmeFeatures();
  expect(names).toHaveLength(25);
  const onPage = [...doc.querySelectorAll('#features li > b:first-child')].map((b) => b.textContent);
  expect(onPage).toEqual(names);
});

test('each feature is one short line', () => {
  for (const li of doc.querySelectorAll('#features li')) {
    const name = li.querySelector('b').textContent;
    const line = li.textContent.slice(name.length).trim();
    expect(line.length, name).toBeLessThanOrEqual(70);
  }
});

test('the headline forgets, then the seal stamps', () => {
  const h1 = doc.querySelector('h1');
  expect(h1.querySelector('.forgets')?.textContent).toBe('Win+V forgets.');
  expect(h1.querySelector('.keeps')?.textContent).toBe("Hikae doesn't.");
  expect(h1.querySelector('img.stamp')?.getAttribute('alt')).toBe('');
});

test('buttons are never underlined', () => {
  expect(css).toMatch(/\.download,[^{]*\{[^}]*text-decoration:\s*none/);
  expect(css).toMatch(/\.secondary,[^{]*\{[^}]*text-decoration:\s*none|\.download,\s*\.secondary[^{]*\{[^}]*text-decoration:\s*none/);
});

test('animations stop when Windows asks for less motion', () => {
  const reduce = css.slice(css.lastIndexOf('@media (prefers-reduced-motion: reduce)'));
  expect(reduce).toMatch(/animation:\s*none/);
  expect(reduce).toMatch(/transition:\s*none/);
});

/** The declarations of the first rule whose selector is exactly `sel`, searched from `from`. */
function rule(sel, from = css) {
  const m = from.match(new RegExp(`(^|\\n)\\s*${sel.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}\\s*\\{([^}]*)\\}`));
  return m?.[2] ?? '';
}
const phoneCss = () => css.slice(css.indexOf('@media (max-width: 480px)'));

test('the seal stamp stays inside the page on narrow phones', () => {
  expect(rule('.hero h1')).toMatch(/padding-right:/);
  expect(rule('.hero h1 .stamp')).toMatch(/right:\s*0;/);
  expect(rule('html')).toMatch(/overflow-x:\s*clip/);
  expect(rule('body')).toMatch(/overflow-x:\s*clip/);
});

test('on a phone the nav scrolls away instead of covering the screen', () => {
  expect(rule('.nav', phoneCss())).toMatch(/position:\s*static/);
});

test("Win+V's faded answers stay readable", () => {
  const faded = rule('.seen .compare tbody td.no:not(.us)');
  const opacity = Number(faded.match(/opacity:\s*([\d.]+)/)?.[1]);
  expect(opacity).toBeGreaterThanOrEqual(0.65);
});

test('only the four chapters keep a label', () => {
  expect([...doc.querySelectorAll('.eyebrow')].map((e) => e.textContent)).toEqual(['Find', 'Keep', 'Paste', 'Private']);
});

test('each chapter has its clip, quiet until it is on screen', () => {
  for (const id of CHAPTERS) {
    const v = doc.querySelector(`section#${id} video[data-clip]`);
    expect(v?.getAttribute('src'), id).toBe(`media/clip-${id}.mp4`);
    expect(v?.getAttribute('poster')).toBe(`media/clip-${id}.jpg`);
    for (const a of ['muted', 'loop', 'playsinline']) expect(v?.hasAttribute(a), `${id} ${a}`).toBe(true);
    expect(v?.hasAttribute('controls'), id).toBe(false);
    expect(v?.hasAttribute('autoplay')).toBe(false);
    expect(v?.getAttribute('preload')).toBe('none');
    expect(v?.getAttribute('aria-label')?.length).toBeGreaterThan(20);
  }
});

test('videos play like GIFs: no controls anywhere', () => {
  const videos = [...doc.querySelectorAll('video')];
  expect(videos).toHaveLength(5);
  for (const v of videos) expect(v.hasAttribute('controls'), v.getAttribute('src')).toBe(false);
});

test('how it works and the comparison reveal once on screen', () => {
  expect([...doc.querySelectorAll('[data-reveal]')].map((s) => s.id)).toEqual(['how', 'compare']);
});

test('chapter clips stay within 700 KB', () => {
  for (const id of CHAPTERS) expect(statSync(`docs/media/clip-${id}.mp4`).size, id).toBeLessThanOrEqual(700 * 1024);
});

test('clip posters are light, since browsers fetch them on load', () => {
  for (const id of CHAPTERS) expect(statSync(`docs/media/clip-${id}.jpg`).size, id).toBeLessThanOrEqual(120 * 1024);
});

test('the comparison is Win+V against Hikae only', () => {
  const t = doc.querySelector('#compare table');
  expect([...t.querySelectorAll('thead th[scope=col]')].map((th) => th.textContent.trim())).toEqual(['Win+V', 'Hikae']);
  expect([...t.querySelectorAll('tbody th[scope=row]')].map((th) => th.textContent.trim())).toEqual([
    'How much it keeps',
    'After a restart',
    'Search',
    'Words inside screenshots',
    'Masks API keys and card numbers',
    'Removes link trackers',
    'Folders for things you reuse',
    'Paste several in order',
    'Paste as plain text, UPPERCASE, JSON…',
    'Sync between PCs',
    'Price',
  ]);
  const sync = [...t.querySelectorAll('tbody tr')][9];
  expect([...sync.querySelectorAll('td')].map((td) => td.textContent.trim())).toEqual([
    'Yes, with a Microsoft account',
    'No, local only by design',
  ]);
  expect(doc.querySelector('#compare a[href="https://support.microsoft.com/help/4464215"]')).not.toBeNull();
  const search = [...t.querySelectorAll('tbody tr')][2];
  expect(search.querySelector('td.us').textContent.trim()).toBe('Yes');
  expect(doc.body.textContent).not.toMatch(/Ditto/);
});

test('the comparison table scrolls on its own at narrow widths', () => {
  expect(doc.querySelector('#compare .table-scroll > table')).not.toBeNull();
  expect(css).toMatch(/\.table-scroll\s*\{[^}]*overflow-x:\s*auto/);
});

test('on a phone the table shrinks so the Hikae column stays on screen', () => {
  const phone = css.slice(css.indexOf('@media (max-width: 480px)'));
  expect(phone).toMatch(/\.compare\s*\{[^}]*min-width:\s*0/);
});

test('colours come from the theme variables', () => {
  const offenders = css.split('\n').filter((l) => /#[0-9a-f]{3,8}\b|rgba?\(|hsla?\(/i.test(l) && !/^\s*--/.test(l));
  expect(offenders).toEqual([]);
});

test('the FAQ answers the six questions', () => {
  expect([...doc.querySelectorAll('#faq details > summary')].map((s) => s.textContent.trim())).toEqual([
    'What is a clipboard manager?',
    "Is it free? What's the catch?",
    'Does anything I copy leave my PC?',
    'Why does Windows say "Windows protected your PC"?',
    'Does it replace Win+V?',
    'Windows 10 too?',
  ]);
});

test('the privacy answer matches PRIVACY.md: copied links go to their own site', () => {
  const q = [...doc.querySelectorAll('#faq details')].find((d) => d.querySelector('summary').textContent.includes('leave my PC'));
  const answer = q.querySelector('p').textContent.trim();
  expect(answer).not.toMatch(/^No\b/);
  expect(answer).toContain('a copied link is sent to its own website');
  expect(answer).toContain('Settings › General › Fetch link titles and icons');
  expect(readFileSync('PRIVACY.md', 'utf8')).toContain('Settings › General › Fetch link titles and icons');
});

test('link previews use the published sharing image', () => {
  expect(meta('twitter:card')).toBe('summary_large_image');
  expect(meta('og:title')).toBeTruthy();
  expect(meta('og:description')).toBeTruthy();
  expect(existsSync('docs/media/og.png')).toBe(true);
});

test('link previews and the canonical address use hikae.vercel.app', () => {
  expect(meta('og:url')).toBe('https://hikae.vercel.app/');
  expect(meta('og:image')).toBe('https://hikae.vercel.app/media/og.png');
  expect(doc.querySelector('link[rel=canonical]')?.getAttribute('href')).toBe('https://hikae.vercel.app/');
  expect(html).not.toContain('github.io');
});

test('the old address forwards to the new one', () => {
  const r = new DOMParser().parseFromString(readFileSync('site-redirect/index.html', 'utf8'), 'text/html');
  expect(r.querySelector('meta[http-equiv=refresh]')?.getAttribute('content')).toBe('0; url=https://hikae.vercel.app/');
  expect(r.querySelector('link[rel=canonical]')?.getAttribute('href')).toBe('https://hikae.vercel.app/');
  expect(r.querySelector('a[href="https://hikae.vercel.app/"]')?.textContent).toContain('hikae.vercel.app');
  expect(r.querySelectorAll('script').length).toBe(0);
});

test('Pages publishes only the forwarder', () => {
  const wf = readFileSync('.github/workflows/pages.yml', 'utf8');
  expect(wf).toMatch(/cp site-redirect\/index\.html _site\//);
  expect(wf).not.toMatch(/cp -r site\/|docs\/media|hikae-seal/);
  // run by hand once hikae.vercel.app is confirmed, so a push never forwards visitors early
  expect(wf).toMatch(/^\s*workflow_dispatch:/m);
  expect(wf).not.toMatch(/^\s*push:/m);
  expect(wf).toMatch(/uses: actions\/deploy-pages@[0-9a-f]{40}/);
});

test('the README and QA point to the new address', () => {
  expect(readFileSync('README.md', 'utf8')).toContain('**Website:** <https://hikae.vercel.app/>');
  const qa = readFileSync('docs/QA.md', 'utf8');
  expect(qa).toContain('https://hikae.vercel.app/');
  expect(qa).toContain('import `Ashik234/hikae`');
});
