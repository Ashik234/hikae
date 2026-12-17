# Landing Page (L3) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A one-page site at `https://ashik234.github.io/hikae/`, built from a `site/` folder of plain HTML/CSS/JS and published by a GitHub Actions workflow.

**Architecture:** `site/download.js` is an ES module with a pure `installerLink(release)` and a `wireDownload(button, info, fetchFn)` that upgrades the Download button from the Releases page to the latest installer. `site/index.html` + `site/style.css` are static. `.github/workflows/pages.yml` assembles `site/`, `docs/media` and the seal logo into one Pages artifact.

**Tech Stack:** HTML, CSS, vanilla JS (ES modules), Vitest + jsdom for tests, GitHub Actions (official Pages actions).

**Spec:** `docs/superpowers/specs/2026-12-17-landing-page-design.md`

## Global Constraints

- No analytics, trackers, cookies, web fonts or third-party scripts; the only network request the page makes is the GitHub API call in `download.js`.
- No winget line anywhere on the page.
- Fallback download URL: `https://github.com/Ashik234/hikae/releases/latest`. API URL: `https://api.github.com/repos/Ashik234/hikae/releases/latest`. Installer asset: name ends with `_x64-setup.exe`.
- Privacy link: `https://github.com/Ashik234/hikae/blob/main/PRIVACY.md`. Report a bug: `https://github.com/Ashik234/hikae/issues/new?template=bug_report.yml`.
- Hero copy verbatim: `A copy kept for later.` / `A free clipboard manager for Windows 10 and 11. Find anything you copied, even the text inside screenshots. Everything stays on your PC, encrypted.` / button `Download for Windows` / `Free and open source · Windows 10 and 11`.
- Privacy strip verbatim: `No account, no telemetry. Your history is encrypted on your PC and never uploaded.`
- Only `site/`, `docs/media/*` and `assets/logo/hikae-seal.svg` are published; nothing else from `docs/`.
- Actions pinned to full commit SHAs with the version in a trailing comment (as in `release.yml`).
- Repo rules: test from PowerShell; never launch the app.

## Review Focus

1. GitHub API rate-limited (403), offline, or blocked → the button still downloads via the Releases page. (Task 1 `wireDownload keeps the fallback when the request fails`.)
2. A release with several assets (`.exe.sig`, `.msi`, `latest.json`) → picks exactly the `_x64-setup.exe`. (Task 1 `installerLink picks the setup exe, not its signature`.)
3. Unexpected API shape (missing `assets`, `tag_name`, non-JSON) → fallback, no thrown error. (Task 1 `installerLink returns null for anything else`.)
4. A release name or tag with markup → shown as text, never parsed as HTML. (Task 1 `wireDownload writes the version as text`.)
5. A page reference to a file the workflow doesn't publish → broken image on the live site. (Task 2 `every local reference is published`.)

---

### Task 1: `site/download.js`

**Files:**
- Create: `site/download.js`, `site/download.test.js`

**Interfaces:**
- Produces:
  - `export const FALLBACK_URL = 'https://github.com/Ashik234/hikae/releases/latest'`
  - `export const API_URL = 'https://api.github.com/repos/Ashik234/hikae/releases/latest'`
  - `export function installerLink(release: unknown): { url: string, version: string, notesUrl: string } | null` — `version` is `tag_name` without a leading `v`; `url` is the `browser_download_url` of the first asset whose `name` ends with `_x64-setup.exe`; `notesUrl` is `html_url`. Any missing piece → `null`. Only `https://github.com/` URLs are accepted.
  - `export async function wireDownload(button: HTMLAnchorElement, info: HTMLElement, fetchFn = fetch): Promise<void>` — on success sets `button.href = url` and fills `info` with the text `Hikae X.Y.Z · 64-bit installer` plus a `Release notes` link to `notesUrl`; on any failure leaves both untouched.
  - The module, when loaded in the page, runs `wireDownload` on `#download` and `#download-info` if both exist.

- [ ] **Step 1: Write the failing tests** (`site/download.test.js`, Vitest globals):

```js
import { installerLink, wireDownload, FALLBACK_URL } from './download.js';

const release = {
  tag_name: 'v0.1.5',
  html_url: 'https://github.com/Ashik234/hikae/releases/tag/v0.1.5',
  assets: [
    { name: 'Hikae_0.1.5_x64-setup.exe.sig', browser_download_url: 'https://github.com/Ashik234/hikae/releases/download/v0.1.5/Hikae_0.1.5_x64-setup.exe.sig' },
    { name: 'latest.json', browser_download_url: 'https://github.com/Ashik234/hikae/releases/download/v0.1.5/latest.json' },
    { name: 'Hikae_0.1.5_x64-setup.exe', browser_download_url: 'https://github.com/Ashik234/hikae/releases/download/v0.1.5/Hikae_0.1.5_x64-setup.exe' },
  ],
};

test('installerLink picks the setup exe, not its signature', () => {
  expect(installerLink(release)).toEqual({
    url: 'https://github.com/Ashik234/hikae/releases/download/v0.1.5/Hikae_0.1.5_x64-setup.exe',
    version: '0.1.5',
    notesUrl: 'https://github.com/Ashik234/hikae/releases/tag/v0.1.5',
  });
});

test('installerLink returns null for anything else', () => {
  for (const bad of [null, 'x', {}, { ...release, assets: [] }, { ...release, assets: 'x' }, { ...release, tag_name: undefined },
    { ...release, assets: [{ name: 'Hikae_0.1.5_x64-setup.exe', browser_download_url: 'https://evil.example/x.exe' }] }]) {
    expect(installerLink(bad)).toBeNull();
  }
});

function dom() {
  document.body.innerHTML = `<a id="download" href="${FALLBACK_URL}">Download for Windows</a><p id="download-info"></p>`;
  return [document.getElementById('download'), document.getElementById('download-info')];
}

test('wireDownload points the button at the installer and names the version', async () => {
  const [button, info] = dom();
  await wireDownload(button, info, async () => ({ ok: true, json: async () => release }));
  expect(button.getAttribute('href')).toBe(release.assets[2].browser_download_url);
  expect(info.textContent).toContain('Hikae 0.1.5 · 64-bit installer');
  expect(info.querySelector('a')?.getAttribute('href')).toBe(release.html_url);
});

test('wireDownload keeps the fallback when the request fails', async () => {
  for (const fetchFn of [
    async () => { throw new TypeError('offline'); },
    async () => ({ ok: false, status: 403, json: async () => ({}) }),
    async () => ({ ok: true, json: async () => { throw new SyntaxError('not json'); } }),
  ]) {
    const [button, info] = dom();
    await wireDownload(button, info, fetchFn);
    expect(button.getAttribute('href')).toBe(FALLBACK_URL);
    expect(info.textContent).toBe('');
  }
});

test('wireDownload writes the version as text', async () => {
  const [button, info] = dom();
  await wireDownload(button, info, async () => ({ ok: true, json: async () => ({ ...release, tag_name: 'v<img src=x onerror=alert(1)>' }) }));
  expect(info.querySelector('img')).toBeNull();
});
```

- [ ] **Step 2: Run to verify they fail**

Run (PowerShell): `npx vitest run site/download.test.js` → FAIL (module not found).

- [ ] **Step 3: Implement `site/download.js`** to the Interfaces above. `fetchFn(API_URL, { headers: { Accept: 'application/vnd.github+json' } })`; build `info` with `textContent` and `createElement('a')`, never `innerHTML`. The auto-run guard checks `typeof document !== 'undefined'` and that both elements exist, so importing it in tests doesn't fetch.

- [ ] **Step 4: Run tests**

`npx vitest run site/download.test.js` → PASS; `npm test` → all pass.

- [ ] **Step 5: Commit**

```bash
git add site/download.js site/download.test.js
git commit -m "feat(site): Download button finds the latest installer"
```

---

### Task 2: `site/index.html` and `site/style.css`

**Files:**
- Create: `site/index.html`, `site/style.css`, `site/page.test.js`

**Interfaces:**
- Consumes: `site/download.js` (loaded with `<script type="module" src="download.js">`), element ids `download` and `download-info`.
- Published layout the page may reference: `style.css`, `download.js`, `media/<file in docs/media>`, `hikae-seal.svg`.

- [ ] **Step 1: Write the failing tests** (`site/page.test.js`):

```js
// @vitest-environment jsdom
import { readFileSync, readdirSync } from 'node:fs';

const html = readFileSync('site/index.html', 'utf8');
const doc = new DOMParser().parseFromString(html, 'text/html');
const published = new Set(['style.css', 'download.js', 'hikae-seal.svg', ...readdirSync('docs/media').map((f) => `media/${f}`)]);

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
  for (const a of ['muted', 'loop', 'autoplay', 'playsinline']) expect(video?.hasAttribute(a), a).toBe(true);
  expect(video?.getAttribute('aria-label')).toMatch(/INV-2041/);
});
```

- [ ] **Step 2: Run to verify they fail**

`npx vitest run site/page.test.js` → FAIL (ENOENT site/index.html).

- [ ] **Step 3: Write the page**

- `index.html`: `lang="en"`, viewport meta, a CSP meta `default-src 'self'; img-src 'self'; media-src 'self'; style-src 'self'; script-src 'self'; connect-src https://api.github.com`, title `Hikae — a clipboard manager for Windows`, description meta. Sections in spec order: top bar (seal `hikae-seal.svg`, `Hikae`, links `#features`, the privacy URL, the repo); hero (h1, lead copy, `#download` button with the fallback href, `#download-info`, the free/open line, SmartScreen note: "The installer isn't signed yet, so Windows may show "Windows protected your PC". Click More info, then Run anyway. It installs for your user only; no admin rights needed."); demo video (`poster="media/01-popup-overview.png"`, `aria-label` = the README GIF alt text); `#features` with the three cards from the spec; privacy strip; footer (Releases, Report a bug, Privacy, License `blob/main/LICENSE`, Source on GitHub). `<script type="module" src="download.js">`.
- `style.css`: the mockup's look — system font stack, seal accent red, centred max-width column, cards in a responsive grid (one column under 700 px), `prefers-color-scheme: dark` palette, visible focus outlines, no CSS animation.

- [ ] **Step 4: Run tests**

`npx vitest run site` → PASS; `npm test` → all pass.

- [ ] **Step 5: Commit**

```bash
git add site/index.html site/style.css site/page.test.js
git commit -m "feat(site): landing page"
```

---

### Task 3: Publish workflow, links and docs

**Files:**
- Create: `.github/workflows/pages.yml`
- Modify: `README.md` (one line under the intro, before the demo), `docs/FUTURE-FEATURES.md` (Next up, Done block, `| L3 |` row), `docs/QA.md` (new section after "Privacy batch owner checks")
- Test: `site/page.test.js` (add one test)

**Interfaces:**
- Consumes: the published layout from Task 2.

- [ ] **Step 1: Write the failing test** (append to `site/page.test.js`):

```js
test('the workflow publishes exactly the site, the media and the seal', () => {
  const wf = readFileSync('.github/workflows/pages.yml', 'utf8');
  expect(wf).toMatch(/cp -r site\/\. _site\//);
  expect(wf).toMatch(/cp -r docs\/media _site\/media/);
  expect(wf).toMatch(/cp assets\/logo\/hikae-seal\.svg _site\//);
  expect(wf).toMatch(/rm -f _site\/\*\.test\.js/);
  expect(wf).not.toMatch(/cp -r docs\/(?!media)/);
  expect(wf).toMatch(/uses: actions\/deploy-pages@[0-9a-f]{40}/);
});
```

Run `npx vitest run site/page.test.js` → FAIL (ENOENT pages.yml).

- [ ] **Step 2: Write `.github/workflows/pages.yml`**: name `Site`; `on: push` to `main` with `paths: [site/**, docs/media/**, assets/logo/hikae-seal.svg, .github/workflows/pages.yml]`, plus `workflow_dispatch`; `permissions: contents: read, pages: write, id-token: write`; `concurrency: group: pages, cancel-in-progress: false`; job `deploy` on `ubuntu-latest`, `environment: github-pages` with `url: ${{ steps.deployment.outputs.page_url }}`; steps: checkout (same SHA as `release.yml`), `actions/configure-pages`, a shell step `mkdir _site && cp -r site/. _site/ && cp -r docs/media _site/media && cp assets/logo/hikae-seal.svg _site/ && rm -f _site/*.test.js`, `actions/upload-pages-artifact` with `path: _site`, `actions/deploy-pages` (id `deployment`). Look up each action's latest release SHA with `gh api repos/actions/<name>/releases/latest` and `gh api repos/actions/<name>/git/ref/tags/<tag>` (dereference annotated tags), pin it with `# vX.Y.Z`.

- [ ] **Step 3: Docs**

- README: after the intro paragraph, `**Website:** <https://ashik234.github.io/hikae/>`.
- QA.md `## Landing page owner checks`: turn on Pages once (Settings › Pages › Source: GitHub Actions); push; the Site workflow runs green; the page loads with the demo playing, light and dark; Download fetches the current installer and shows its version; with JavaScript off it opens the Releases page; Privacy, Report a bug and License links work; on a phone-width window the cards stack.
- FUTURE-FEATURES: drop L3 from Next up (I10 becomes 1); add `### L3 — Landing page: done` (two bullets) at the top of "Done in the tour batch"; mark the table row `(done in the tour batch)`.

- [ ] **Step 4: Run tests**

`npx vitest run site` → PASS; `npm test` → all pass.

- [ ] **Step 5: Commit**

```bash
git add .github/workflows/pages.yml site/page.test.js README.md docs/QA.md docs/FUTURE-FEATURES.md
git commit -m "feat(site): Pages workflow, README link and owner checks"
```
