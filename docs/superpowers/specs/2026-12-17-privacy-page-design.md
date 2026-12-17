# Privacy page (L4) — short design

Drafted 2026-12-17. Roadmap item L4.

## Intent

The owner is publishing Hikae for other people. Someone deciding whether to trust a
clipboard manager needs one plain page: what it keeps, where, what it never keeps, and
every thing that goes online with the switch that stops it. The page must be true; a
privacy claim the code doesn't back is worse than none.

## Goals

- `PRIVACY.md` at the repo root, readable by non-technical people.
- Every online feature on the page can be turned off. That needs one new switch:
  **Check for updates automatically**.
- Linked from the README and Settings › About (and later the landing page, L3).

## Non-goals and anti-goals

- No GitHub Pages site now (L3 decides the site; the page can move there then).
- No legal-style policy text, no cookie banner language.
- No claim the code doesn't back. Anything the builder can't confirm in code is left out.

## Approaches

- **`PRIVACY.md` in the repo (picked).** GitHub renders it; works today, nothing to host.
  Address is `github.com/Ashik234/hikae/blob/main/PRIVACY.md`.
- **GitHub Pages page now.** Rejected for now: half of L3's work before L3's design.
- **In-app Settings page.** Rejected: people reading the README can't reach it before
  installing.
- Update check: **new switch (picked)** over a page that says it can't be turned off.

## Design (as decided)

### Switch

- Setting `autoCheckUpdates` (Rust `auto_check_updates: bool`), default **on**; old
  settings files without it read as on.
- Settings › About › Updates, above "Install updates automatically": switch **Check for
  updates automatically**, hint "Every 6 hours. Hikae only asks GitHub for the latest
  version number."
- Off: the background scheduler makes no checks. Turning it back on lets the next due
  check run (no restart). The **Check for updates** button still works, and "Install
  updates automatically" still applies to a check the user starts.

### PRIVACY.md

Sections, in order (content corrected from the mockup):

1. **Short version:** no account, no telemetry, no servers; history stays on your PC,
   encrypted.
2. **What Hikae keeps:** what you copy (text, links, images, file paths), the app it came
   from and when; text read from images (OCR, on your PC); link titles and icons;
   settings. History limit (default 1000 items).
3. **Where it lives:** the exact folders (`%LOCALAPPDATA%\Hikae`, `%APPDATA%\Hikae`),
   SQLCipher with a 256-bit key protected by Windows DPAPI for your account; what
   happens if the key can't be unlocked; how to delete everything (Clear history, and
   what uninstalling does or doesn't remove — builder checks the installer).
4. **What never gets stored:** copies password managers mark private, copies from
   ignored apps, copies while paused; secrets masked and deleted after 10 minutes by
   default.
5. **What goes online, and how to turn it off:** a table.
   - Link titles and icons → the link's website → Settings › General › Fetch link titles
     and icons (with the fetch rules now in the README).
   - Update check → GitHub, every 6 hours, asks for the latest version → Settings ›
     About › Check for updates automatically.
   - Downloading an update → GitHub, only when one installs.
   - Links you click (Report a bug, Suggest an idea, licenses, QR links, this page) →
     opened in your browser, only when you click.
   - Analytics, crash reports, ads, accounts: none.
   Each line notes the site sees your IP address, as with any web request.
6. **What Hikae can't protect against:** malware running as you; not a password vault.
7. **Logs:** what they hold and that they never hold clipboard content or OCR text
   (builder confirms the log folder).
8. **Questions:** Report a bug / open an issue; the code is open to check every claim.

### Links

- README: the "Privacy and threat model" section shrinks to a short summary plus a link
  to `PRIVACY.md`; its details move to the page. Anchors in the README that pointed to it
  still resolve.
- Settings › About: `<h3>Privacy</h3>` with a link button **How Hikae handles your data**
  that opens the fixed `PRIVACY.md` URL (a fixed-URL Rust command, like
  `open_licenses`).
- What's new 0.1.5: "Privacy page" (Settings › About) and "Update checks can be turned
  off" (Settings › About).

## Builder calls (mine)

- The page only works from the app once it is on GitHub's `main`; QA notes it.
- The README keeps a two-to-three line summary so it still answers "is it private?" at a
  glance.

## Left to the builder

Exact wording of PRIVACY.md (plain, short sentences, matching the code); whether the About
link reuses one open-a-fixed-URL helper with `open_licenses`; where the scheduler skips.
