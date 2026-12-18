# Vercel hosting (L8) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Serve the landing page from Vercel at `https://hikae.vercel.app/` with real security headers, and turn the old Pages address into a forwarder.

**Architecture:** A Node script (`scripts/build-site.mjs`, built-ins only) builds the published set into `_site/`; `vercel.json` makes Vercel's GitHub connection run it, skip the npm install, skip builds that don't touch the site, and send the headers. The Pages workflow now publishes only `site-redirect/index.html`.

**Tech Stack:** Node ES modules, Vercel project config, GitHub Actions, Vitest + jsdom.

**Spec:** `docs/superpowers/specs/2026-12-18-vercel-hosting-design.md`

## Global Constraints

- Build and test from PowerShell (`npx vitest run site`); never launch the app; never write source files with PowerShell `Set-Content`/`Out-File`.
- Published set, exactly: `site/*` minus `*.test.js` → `_site/`, `docs/media/*` → `_site/media/`, `assets/logo/hikae-seal.svg` → `_site/hikae-seal.svg`.
- New address: `https://hikae.vercel.app/`. No custom domain, no Vercel Analytics, no new npm dependency.
- Meta CSP in `site/index.html` changes only in Task 3 (`connect-src 'self' https://api.github.com`). Header CSP = meta CSP + `; frame-ancestors 'none'; base-uri 'none'; form-action 'none'` (the test compares against the meta, so it follows).
- Vercel Web Analytics only (owner's request, spec "Visit counts"); no Speed Insights, no other analytics.
- Vercel's ignore rule is inverted: exit 0 skips the build, non-zero builds.
- Commits end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

## Review Focus

- **A new file in `site/` that's a test or a note** must not be published → Task 1 test `builds exactly the published set` (computes the expected set from the folders, so a stray `*.test.js` fails it).
- **A change to the build script or `vercel.json` alone** must still trigger a Vercel build → Task 1 test `the skip rule watches every path the build reads`.
- **First deploy / shallow clone without `HEAD^`** must build, not skip → Task 1 test asserts the ignore command is `git diff --quiet HEAD^ HEAD -- …` (git exits 128 when `HEAD^` is missing, which builds).
- **Header CSP drifting from the meta CSP** (one gets loosened, not the other) → Task 1 test `the header CSP is the page's CSP plus frame-ancestors`.
- **Old links** keep landing visitors on the site → Task 2 test `the old address forwards to the new one`.

---

### Task 1: Build script and `vercel.json`

**Files:**
- Create: `scripts/build-site.mjs`, `vercel.json`
- Modify: `.gitignore` (add `_site/`), `site/page.test.js`

**Interfaces:**
- Produces: `export function buildSite(root: string, out: string): string[]` — removes and recreates `out`, copies the published set, returns the written files as sorted `/`-separated paths relative to `out` (e.g. `index.html`, `media/og.png`, `hikae-seal.svg`). Run directly (`node scripts/build-site.mjs`) it builds into `<repo>/_site` and logs the file count. Task 2's tests use `buildSite`.

- [ ] **Step 1: Write the failing tests** in `site/page.test.js` (import `buildSite` from `../scripts/build-site.mjs`; `mkdtempSync(join(tmpdir(), 'hikae-site-'))` for `out`; remove it after):

```js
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
test('every local reference resolves in the built site', () => {
  // the existing "every local reference is published" refs loop, checking existsSync(join(out, r))
});
test('vercel.json builds with the script, installs nothing, outputs _site', () => {
  expect(vercel.framework).toBeNull();
  expect(vercel.buildCommand).toBe('node scripts/build-site.mjs');
  expect(vercel.outputDirectory).toBe('_site');
  expect(vercel.installCommand).toBe('echo "nothing to install"');
  expect(vercel.cleanUrls).toBe(true);
});
test('the skip rule watches every path the build reads', () => {
  expect(vercel.ignoreCommand).toMatch(/^git diff --quiet HEAD\^ HEAD -- /);
  for (const p of ['site', 'docs/media', 'assets/logo/hikae-seal.svg', 'vercel.json', 'scripts/build-site.mjs'])
    expect(vercel.ignoreCommand.split(' -- ')[1].split(' ')).toContain(p);
});
test('the header CSP is the page\'s CSP plus frame-ancestors', () => {
  const all = vercel.headers.find((h) => h.source === '/(.*)').headers;
  const get = (k) => all.find((h) => h.key === k)?.value;
  expect(get('Content-Security-Policy')).toBe(`${metaCsp}; frame-ancestors 'none'; base-uri 'none'; form-action 'none'`);
  expect(get('X-Content-Type-Options')).toBe('nosniff');
  expect(get('Referrer-Policy')).toBe('no-referrer');
  expect(get('Permissions-Policy')).toMatch(/camera=\(\)/);
  const media = vercel.headers.find((h) => h.source === '/media/(.*)').headers;
  expect(media).toContainEqual({ key: 'Cache-Control', value: 'public, max-age=86400' });
});
```
(`vercel = JSON.parse(readFileSync('vercel.json', 'utf8'))`; `metaCsp` = the meta tag's content.) Replace the old `published` set and "every local reference is published" test with the built-site version.

- [ ] **Step 2: Run** `npx vitest run site/page.test.js` — Expected: FAIL (cannot find `scripts/build-site.mjs`).

- [ ] **Step 3: Implement** `scripts/build-site.mjs` (`fs.rmSync` + `fs.cpSync`, skip `*.test.js`; direct-run guard like `record.mjs`'s) and `vercel.json` with the values the tests pin; `Permissions-Policy: camera=(), microphone=(), geolocation=(), payment=(), usb=()`; `$schema: "https://openapi.vercel.sh/vercel.json"`. Add `_site/` to `.gitignore` under "Tooling".

- [ ] **Step 4: Run** `npx vitest run site` — Expected: PASS. Then `node scripts/build-site.mjs` — Expected: logs the file count; `_site/` is ignored by `git status`.

- [ ] **Step 5: Commit** `feat(site): build script and vercel.json for Vercel hosting`.

---

### Task 2: New address, forwarder, docs

**Files:**
- Create: `site-redirect/index.html`
- Modify: `site/index.html` (head only), `.github/workflows/pages.yml`, `README.md`, `docs/QA.md`, `docs/FUTURE-FEATURES.md`, `site/page.test.js`

**Interfaces:**
- Consumes: `buildSite` (Task 1) — the built set must not contain `site-redirect`.

- [ ] **Step 1: Write the failing tests:**

```js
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
  expect(wf).toMatch(/- 'site-redirect\/\*\*'/);
  expect(wf).toMatch(/uses: actions\/deploy-pages@[0-9a-f]{40}/);
});
test('the README and QA point to the new address', () => {
  expect(readFileSync('README.md', 'utf8')).toContain('**Website:** <https://hikae.vercel.app/>');
  const qa = readFileSync('docs/QA.md', 'utf8');
  expect(qa).toContain('https://hikae.vercel.app/');
  expect(qa).toContain('import `Ashik234/hikae`');
});
```
Replace the old OG test's two URLs and the old "workflow publishes exactly the site" test with these.

- [ ] **Step 2: Run** `npx vitest run site/page.test.js` — Expected: FAIL on the four new tests.

- [ ] **Step 3: Implement:** OG URLs + canonical link in `site/index.html`; `site-redirect/index.html` (title "Hikae has moved", meta refresh, canonical, `noindex` robots meta, one sentence with the link, no script, inline-free); `pages.yml`: header comment says it now only forwards the old address, `paths` = `site-redirect/**` and the workflow file, assemble step `mkdir _site && cp site-redirect/index.html _site/`, same pinned actions.

- [ ] **Step 4: Docs:** README Website line → `<https://hikae.vercel.app/>`. QA "Landing page owner checks": replace the "Turn on Pages once" item with **Set up Vercel once** (vercel.com › Add New › Project › import `Ashik234/hikae`, keep every setting on default so `vercel.json` decides, name it `hikae`; if the name is taken, say so before launch since the address is in the page and README), the address in "Page" and "Link preview" → `https://hikae.vercel.app/`, "Nothing else published" → `https://hikae.vercel.app/QA.md` and `/download.test.js` are 404, plus: **Old address** `https://ashik234.github.io/hikae/` forwards; **Preview links** a pull request touching `site/` gets a Vercel preview comment; **Headers** browser devtools › Network › the page shows the `Content-Security-Policy` header with `frame-ancestors 'none'`; **Skipped builds** a push that only changes `src/` shows as Canceled in Vercel. FUTURE-FEATURES: L8 done.

- [ ] **Step 5: Run** `npx vitest run site`, then `npx vitest run` — Expected: all pass.

- [ ] **Step 6: Commit** `feat(site): move to hikae.vercel.app; old address forwards`.

---

### Task 3: Visit counts with Vercel Web Analytics

**Files:**
- Modify: `site/index.html` (head), `vercel.json` (header CSP), `PRIVACY.md`, `docs/QA.md`, `site/page.test.js`

**Interfaces:**
- Consumes: Task 1's header-CSP test (it compares against the meta CSP, so changing the meta changes the expected header); Task 1's "every local reference resolves" test.

- [ ] **Step 1: Write the failing tests:**

```js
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
});
```
Change `the CSP is unchanged` to expect `connect-src 'self' https://api.github.com`, and make "every local reference resolves in the built site" skip refs starting with `/_vercel/`.

- [ ] **Step 2: Run** `npx vitest run site/page.test.js` — Expected: FAIL on the two new tests and the CSP test.

- [ ] **Step 3: Implement:** the script tag after the two module scripts; `'self'` in `connect-src` in the meta and in `vercel.json`'s header; PRIVACY.md section "## The website" (2–4 sentences: hikae.vercel.app counts visits with Vercel Web Analytics, no cookies and no personal data, link to Vercel's privacy notice <https://vercel.com/docs/analytics/privacy-policy>; the Hikae app sends nothing like it; the site's Download button asks GitHub for the latest version number). QA: under Set up Vercel once, add "then Analytics › Enable"; new check **Analytics**: after visiting the site, Vercel › Analytics shows the visit within a few minutes.

- [ ] **Step 4: Run** `npx vitest run site`, then `npx vitest run` — Expected: all pass.

- [ ] **Step 5: Commit** `feat(site): count visits with Vercel Web Analytics`.
