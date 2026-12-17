# Landing page (L3) — short design

Drafted 2026-12-17. Roadmap item L3.

## Intent

The owner is publishing Hikae for other people. Someone arriving from a post or a search
needs one page that says what Hikae is, shows it working, and gets the installer onto their
PC without confusion. Everything on it must be true today.

## Goals

- `https://ashik234.github.io/hikae/`: hero, Download button, the real demo, three feature
  cards, a privacy strip, a footer.
- The Download button gets the latest installer directly when it can.
- Honest about the unsigned installer (SmartScreen).

## Non-goals and anti-goals

- No winget line (Hikae isn't on winget; planned for v1.1).
- No analytics, trackers, cookies, web fonts or third-party scripts. A privacy-first app's
  page must not phone home.
- No build tool or site generator. No copy of the privacy page: link to `PRIVACY.md`.
- Internal docs (`docs/QA.md`, specs, plans) are never published.

## Approaches

- **`site/` folder of plain HTML/CSS + an Actions workflow that publishes it (picked).** Only
  `site/` goes public; the workflow copies `docs/media` in at publish time.
- **Pages from `docs/`.** Rejected: publishes QA, specs, plans and the backlog.
- **Site generator.** Rejected: too much for one page.

## Design (as decided)

- **Files:** `site/index.html`, `site/style.css`, `site/download.js` (ES module), the seal
  logo copied from `assets/logo/hikae-seal.svg` at publish time like the media.
- **Look:** the L3 mockup the owner saw on the preview page: seal 控 + Hikae in a top bar
  (Features, Privacy, GitHub), big headline, light and dark via `prefers-color-scheme`.
- **Hero copy:** "A copy kept for later." / "A free clipboard manager for Windows 10 and 11.
  Find anything you copied, even the text inside screenshots. Everything stays on your PC,
  encrypted." / **Download for Windows** / a line "Free and open source · Windows 10 and 11".
- **Download button:** `download.js` asks the GitHub API for the latest release
  (`api.github.com/repos/Ashik234/hikae/releases/latest`), finds the `_x64-setup.exe`
  asset, points the button at it and shows "Hikae X.Y.Z · 64-bit installer" with a link to
  that release's notes. Without JavaScript, or if the request fails or has no such asset,
  the button links to `github.com/Ashik234/hikae/releases/latest`.
- **SmartScreen note** under the button: the installer isn't signed yet, so Windows may say
  "Windows protected your PC"; click More info → Run anyway. Installs for your user only,
  no admin rights.
- **Demo:** `media/hikae-demo.mp4` as a muted, looping, autoplaying `<video>` with the GIF's
  alt text as its label, and a poster frame (`media/01-popup-overview.png`).
- **Three cards:** Find anything (search text, link titles and the words inside
  screenshots; OCR built into Windows, offline) · Keep what you reuse (boards, snippets with
  `{date}` and `{clipboard}`, a shelf of what you paste most) · Paste faster (paste plain,
  paste several in order, or a board item with Ctrl+Alt+1–9, turned on in Settings).
- **Privacy strip:** "No account, no telemetry. Your history is encrypted on your PC and
  never uploaded." → "Read the privacy page" (GitHub `PRIVACY.md`).
- **Footer:** Releases · Report a bug (the bug issue form) · Privacy · License (MIT) ·
  Source on GitHub.
- **Workflow:** `.github/workflows/pages.yml`, on push to `main` touching `site/**`,
  `docs/media/**` or itself, plus manual run. Assembles `site/` + `docs/media` + the seal
  into one artifact and deploys with GitHub's official Pages actions.
- **Links in:** README gets a line linking the site; FUTURE-FEATURES marks L3 done.

## Builder calls (mine)

- The owner turns Pages on once (repo Settings › Pages › Source: GitHub Actions) and pushes;
  the site doesn't exist until then. QA notes it.
- `download.js`'s pick-the-installer logic is a pure function tested with Vitest.

## Left to the builder

CSS details within the mockup's look; exact alt texts; the workflow's action versions.
