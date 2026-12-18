# Host the site on Vercel (L8): short design

Approved in conversation on 2026-12-18.

## Why

The owner is preparing a Product Hunt launch and wants the landing page on Vercel at
**`https://hikae.vercel.app/`** instead of `https://ashik234.github.io/hikae/`. A custom domain may
come later (a small config change then).

## Goals

- `site/` (the L7 page) served by Vercel at `hikae.vercel.app`, with exactly today's published
  set: `site/*` minus `*.test.js`, `docs/media/*` as `media/`, and `assets/logo/hikae-seal.svg`.
  Nothing else from the repo goes public.
- Security rules as real HTTP headers: the page's CSP plus `frame-ancestors 'none'`,
  `X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer`, a restrictive
  `Permissions-Policy`. The CSP meta tag stays as a second layer (and for local preview).
- A preview link for every pull request (Vercel does this by itself).
- The old address keeps working: `ashik234.github.io/hikae/` forwards to `hikae.vercel.app`.

## Non-goals and anti-goals

- No custom domain, no Speed Insights, no framework, no new npm dependency.
- **Changed 2026-12-18 at the owner's request: Vercel Web Analytics is in** (visitors, page
  views, referrers, like the owner's other Vercel project). See "Visit counts" below.
- Anti-goal: Vercel publishing anything outside the set above (QA notes, specs, tests).
- Anti-goal: a Vercel build on every app-only commit, or one that installs the app's npm packages.

## Approaches

1. **Vercel's GitHub connection + `vercel.json` (chosen).** No tokens; PR previews free; the rules
   live in the repo and are testable.
2. GitHub Actions + Vercel CLI with a `VERCEL_TOKEN` secret. More control, but a token to create
   and rotate, and previews need extra wiring. Rejected.

For the old address: a forwarding page on Pages (chosen) over turning Pages off (breaks shared
links).

## Design

- **`scripts/build-site.mjs`** (Node built-ins only): empties and fills `_site/` with the
  published set, the same as `pages.yml` does today. `_site/` is git-ignored.
- **`vercel.json`** at the repo root:
  - `framework: null`, `buildCommand: "node scripts/build-site.mjs"`, `outputDirectory: "_site"`,
    an `installCommand` that installs nothing (the script needs no packages; check Vercel's docs
    for the exact value).
  - `ignoreCommand`: skips the build when the commit doesn't touch `site/`, `docs/media/`, the
    seal, `vercel.json` or the build script. Vercel's rule is inverted: **exit 0 skips, exit 1
    builds** (`git diff --quiet HEAD^ HEAD -- <paths>` does exactly that). If `HEAD^` is missing
    (first deploy, shallow clone), it must build.
  - `headers` for `/(.*)`: the CSP
    `default-src 'self'; img-src 'self'; media-src 'self'; style-src 'self'; script-src 'self'; connect-src https://api.github.com; frame-ancestors 'none'; base-uri 'none'; form-action 'none'`,
    plus the three headers above. `/media/(.*)` gets `Cache-Control: public, max-age=86400`.
  - `cleanUrls: true`.
- **The page:** `og:url` → `https://hikae.vercel.app/`, `og:image` →
  `https://hikae.vercel.app/media/og.png`. Add `<link rel="canonical" href="https://hikae.vercel.app/">`.
- **Forwarding (`pages.yml` + `site-redirect/index.html`):** the Pages workflow now publishes only
  a one-page forwarder: `<meta http-equiv="refresh" content="0; url=https://hikae.vercel.app/">`,
  a canonical link, and a plain "Hikae has moved to hikae.vercel.app" link for no-meta-refresh
  browsers. Triggered on changes to that file or the workflow. Same pinned actions as today.
- **Docs:** README "Website" line, QA "Landing page owner checks" (new address; owner steps:
  create the Vercel project from the repo with no overrides in the dashboard, confirm the
  `vercel.app` name, check the old address forwards, check a PR gets a preview link; the
  "Nothing else published" check runs against Vercel), FUTURE-FEATURES (L8 done).
- **Tests** (`site/page.test.js`, Vitest, PowerShell):
  - `vercel.json` has the build/output/ignore commands above and a CSP header that equals the
    meta CSP plus `frame-ancestors 'none'`.
  - The build script, run into a temp folder, produces exactly the published set (no
    `*.test.js`, no other `docs/` files) and every local reference in `index.html` resolves in it.
  - The ignore command lists the paths the build reads.
  - OG/canonical point to `hikae.vercel.app`; the forwarder points there and `pages.yml`
    publishes only it.
  - The existing "workflow publishes exactly the site" test is replaced by the build-script test.

## Visit counts (Vercel Web Analytics)

- The page loads `<script defer src="/_vercel/insights/script.js"></script>` (Vercel's snippet
  for plain HTML, without the optional inline `window.va` queue, which the CSP would block). It is
  served by Vercel from the site's own origin and reports to the same origin, so nothing loads
  from another site.
- CSP (meta and header): `connect-src 'self' https://api.github.com` (was only
  `https://api.github.com`). Everything else unchanged.
- Locally and on any host but Vercel the script is simply missing (a 404); the page works the
  same.
- `PRIVACY.md` gets a short "The website" section: hikae.vercel.app counts visits with Vercel
  Web Analytics (no cookies, no personal data; Vercel's own privacy notice linked); the app sends
  nothing of the kind. The page's own privacy copy is about the app and stays.
- Owner step: Vercel project › Analytics › Enable.
- Tests: the script tag exists with `defer` and that exact `src`; the meta and header CSP allow
  `'self'` in `connect-src`; the "every local reference resolves" test skips `/_vercel/` paths
  (they exist only on Vercel); PRIVACY.md names Vercel Web Analytics.

## Left to the builder

- The exact `installCommand` value that skips installing, per Vercel's docs.
- The `Permissions-Policy` list (deny camera, microphone, geolocation and the like).
- Whether the build script is also used by `pages.yml`'s old job (it isn't needed there any more).

## Owner steps (after merge and push)

1. vercel.com › Add New › Project › import `Ashik234/hikae`; leave every setting on default
   (`vercel.json` decides). Name the project `hikae` so the address is `hikae.vercel.app`.
2. Check `https://hikae.vercel.app/` and that the old address forwards.
