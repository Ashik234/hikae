# What's new card (I20) — short design

Approved 2026-12-17. Roadmap idea I20; builds on the first-run tour (U2).

## Intent

Hikae updates itself silently, so people never learn what changed. The owner wants to
publish Hikae for other people, and a short "what's new" after each update is how they
find new features without reading release notes.

## Goals

- After an update, the first popup open shows one card listing what changed in that
  version, once.
- Popup changes can be pointed at; changes elsewhere (Settings, viewer) say where they live.
- Small fixes fit in one line.

## Non-goals and anti-goals

- No card for new installs: they get the full tour, which already covers everything.
- No step-by-step tour of changes (look A was rejected) and no "new" dots (look C rejected).
- Never in the way: one Esc closes it, and it never shows twice for the same version.
- No network: the notes ship inside the app.

## Approaches

- **A. Spotlight tour of new controls only.** Same as the first-run tour, one step per
  change. Rejected: long for 5 changes, and can't point at Settings or the viewer.
- **B. One "What's new" card with "Show me" (picked by the owner).** Everything on one
  card; popup changes get **Show me**, which rings the control with the tour's spotlight.
- **C. Quiet blue dots on changed controls.** Rejected: easy to miss, can't cover changes
  outside the popup.

## Design (as decided)

- **Look:** mockup B in the release preview (`.superpowers/brainstorm/…/release-preview.html`).
  Card over the dimmed popup: "NEW" tag, title "What's new in Hikae 0.1.5", one row per
  change (bold title, one sentence). Popup changes end in **Show me**; others show where
  they live ("Settings › Privacy"). One grey "Also fixed: …" line. Footer: "Esc closes" and
  **Got it**.
- **Show me:** the list hides, the tour's spotlight rings the control, the card shrinks to
  that change with **Back to list**.
- **When:** the first popup open after an update, if the notes have an entry newer than
  the last version whose card was closed. Skipped updates (0.1.5 → 0.1.7) show one card with
  both versions' changes, newest first.
- **With the tour:** while the first-run tour runs or is due, the card waits. This release
  (0.1.5) existing users get the tour first; the card shows right after the tour ends, in
  the same popup open. New installs: the tour runs and the card never shows.
- **Closing:** Esc, Enter on Got it, or Got it. Closing records as seen the newer of the
  running version and the newest version on the card (a dev build still reports the last
  published version, so the owner can preview the next release's card).
  Clicking outside the popup hides it as usual; the card shows again on the next open.
- **Settings › About:** under the version line, "What's new in this version" lists the
  same notes for the running version (no Show me there).
- **Notes:** written by hand for each release, in one notes file in the code (version,
  changes with title / sentence / popup target or "where", fixes line). `docs/RELEASING.md`
  gets a checklist line: "Write the What's new notes".

## Builder calls (mine, correct me)

- **Seen state:** a backend-owned setting `whatsNewSeen` (a version string), changed only
  by its own command, like `tour_seen`. A settings file from before this feature loads it
  as "0.1.4", so existing users see the 0.1.5 card; a brand-new settings file starts at
  the running version, so new installs never see one.
- **Version compare:** numeric per part (0.1.10 > 0.1.9).
- **Keys:** same rules as the tour: the popup's own keys do nothing while the card is
  open; Tab moves through Show me / Got it; held Enter/Esc after closing does not paste
  or hide.
- **Size:** the card lives in a lazy chunk like the tour; the main popup chunk grows by
  under 1 KB gzip.
- **0.1.5 notes:** Tour of Hikae (Settings › General), Pause recording explained
  (Settings › Privacy), What's new (this card); fixes: readable link buttons in About,
  Settings sections open at the top.

## Left to the builder

Component structure, how much of the tour overlay is shared, test layout.
