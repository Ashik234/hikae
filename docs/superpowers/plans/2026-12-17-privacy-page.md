# Privacy Page (L4) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A true, plain `PRIVACY.md`, a **Check for updates automatically** switch so every online feature can be turned off, and links to the page from the README and Settings › About.

**Architecture:** New user setting `auto_check_updates` gates the background update scheduler through a pure `background_check_due`. About gets the switch and a Privacy link that calls a fixed-URL Rust command `open_privacy`. `PRIVACY.md` takes over the README's privacy details; the README keeps a short summary and link.

**Tech Stack:** Tauri 2 / Rust, React 19 + TypeScript, Vitest + `@tauri-apps/api/mocks`.

**Spec:** `docs/superpowers/specs/2026-12-17-privacy-page-design.md`

## Global Constraints

- Setting: Rust `auto_check_updates: bool`, JSON `autoCheckUpdates`, default `true`; a settings file without it reads as `true`.
- Switch label `Check for updates automatically`; hint `Every 6 hours. Hikae only asks GitHub for the latest version number.`; placed above `Install updates automatically` in About › Updates.
- Off: no background checks. The Check for updates button and the tray item still check; "Install updates automatically" still applies to them.
- Privacy URL, fixed in Rust: `https://github.com/Ashik234/hikae/blob/main/PRIVACY.md`. About: `<h3>Privacy</h3>` and link button `How Hikae handles your data`.
- PRIVACY.md makes no claim the code doesn't back.
- Repo rules: build and test from PowerShell; never run `#[ignore]` tests; never launch the app; never touch `%APPDATA%\Hikae` / `%LOCALAPPDATA%\Hikae`; never write source with `Set-Content`/`Out-File`.

## Review Focus

1. An existing install's settings file (no `autoCheckUpdates`) → checks stay on. (Task 1 `auto_check_updates_defaults_on`.)
2. Switch turned off, then on again without a restart → the next due check runs. (Task 1 `background_check_due_follows_the_switch`.)
3. With the switch off, Check for updates still checks. (Task 2 `About: Check for updates still works with automatic checks off`.)
4. PRIVACY.md names a setting that was renamed or doesn't exist → readers hunt for a missing switch. (Task 3 `privacy_page_names_the_real_switches`.)
5. README links that pointed at `#privacy-and-threat-model` break when the section shrinks → keep the heading. (Task 3 step 3, checked by grep.)

---

### Task 1: `auto_check_updates` setting gates the scheduler

**Files:**
- Modify: `src-tauri/src/settings.rs` (field after `auto_install_updates` line 71; `Default` line 150; tests ~409)
- Modify: `src-tauri/src/updater.rs` (`should_check` ~215; scheduler `spawn_scheduler` ~412; tests ~529)
- Modify: `src/types.ts:124`, fixtures `src/settings/Settings.test.tsx:35`, `src/welcome/Welcome.test.tsx:23`

**Interfaces:**
- Produces: `Settings.auto_check_updates: bool` / TS `autoCheckUpdates: boolean`; `pub fn background_check_due(auto_check: bool, last: Option<i64>, now_ms: i64) -> bool` in `updater.rs`.

- [ ] **Step 1: Write the failing tests**

`settings.rs` tests:

```rust
#[test]
fn auto_check_updates_defaults_on() {
    assert!(Settings::default().auto_check_updates);
    let old: Settings = serde_json::from_str("{}").unwrap();
    assert!(old.auto_check_updates);
    let off: Settings = serde_json::from_str(r#"{"autoCheckUpdates":false}"#).unwrap();
    assert!(!off.auto_check_updates);
}
```

`updater.rs` tests (use the module's existing `HOUR` constant):

```rust
#[test]
fn background_check_due_follows_the_switch() {
    assert!(background_check_due(true, None, 1_000));
    assert!(!background_check_due(false, None, 1_000));
    assert!(!background_check_due(false, Some(1_000), 1_000 + 7 * HOUR));
    // Turned back on: a check that came due while it was off runs at once.
    assert!(background_check_due(true, Some(1_000), 1_000 + 7 * HOUR));
    assert!(!background_check_due(true, Some(1_000), 1_000 + HOUR));
}
```

- [ ] **Step 2: Run to verify they fail**

Run (PowerShell, `src-tauri`): `cargo test --lib auto_check_updates` then `cargo test --lib background_check_due`.
Expected: compile errors (no field / no function).

- [ ] **Step 3: Implement**

- `settings.rs`: field `pub auto_check_updates: bool` with doc comment; default `true` (the struct's `#[serde(default)]` covers old files).
- `updater.rs`: `background_check_due` = switch on AND `should_check`. `spawn_scheduler` uses it in place of the bare `should_check(...)` with `app.state::<SettingsState>().settings.read().unwrap().auto_check_updates`; read the setting each loop so a change applies without restart. Update the scheduler doc comment ("unless Check for updates automatically is off"). Leave the pending-install retry branch alone.
- TS: `autoCheckUpdates: boolean` in `types.ts` after `autoInstallUpdates`; add `autoCheckUpdates: true` to both fixtures.

- [ ] **Step 4: Run tests**

`cargo test --lib` → all pass (1 ignored); `cargo clippy --all-targets -- -D warnings` → clean; repo root `npx tsc --noEmit` → clean.

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/settings.rs src-tauri/src/updater.rs src/types.ts src/settings/Settings.test.tsx src/welcome/Welcome.test.tsx
git commit -m "feat(updates): Check for updates automatically setting gates background checks"
```

---

### Task 2: The switch in Settings › About

**Files:**
- Modify: `src/settings/About.tsx` (Updates block, before the `Install updates automatically` label ~line 152)
- Test: `src/settings/Settings.test.tsx` (About tests; `flip` test ~line 723)

**Interfaces:**
- Consumes: `autoCheckUpdates` from Task 1; the existing `save` prop.

- [ ] **Step 1: Write the failing tests**

```tsx
test('About: Check for updates automatically sits above automatic installs and explains itself', async () => {
  render(<Settings />);
  await openSection('About');
  const check = await screen.findByRole('switch', { name: /Check for updates automatically/ });
  const install = screen.getByRole('switch', { name: /Install updates automatically/ });
  expect(check.compareDocumentPosition(install) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  expect(screen.getByText('Every 6 hours. Hikae only asks GitHub for the latest version number.')).toBeInTheDocument();
});

test('About: Check for updates still works with automatic checks off', async () => {
  settings = { ...base, autoCheckUpdates: false };
  render(<Settings />);
  await openSection('About');
  expect(await screen.findByRole('switch', { name: /Check for updates automatically/ })).not.toBeChecked();
  await userEvent.click(screen.getByRole('button', { name: 'Check for updates' }));
  expect(await screen.findByText('Hikae is up to date.')).toBeInTheDocument();
  expect(called('check_update')).toHaveLength(1);
});
```

In the `flip` test, before the `Install updates automatically` line: `await flip(/Check for updates automatically/, 'autoCheckUpdates');`

- [ ] **Step 2: Run to verify they fail**

Run: `npx vitest run src/settings/Settings.test.tsx -t "automatic"` (PowerShell). Expected: FAIL, no switch "Check for updates automatically".

- [ ] **Step 3: Implement** a `settings-row` label + `Switch` like the existing Install row, with `settings-label` text and `settings-hint` hint; `checked={settings?.autoCheckUpdates ?? true}`, `disabled={!settings}`; save errors go to the existing `saveError`.

- [ ] **Step 4: Run tests**

`npx vitest run src/settings/Settings.test.tsx` → PASS; `npm test` → all pass; `npx tsc --noEmit` → clean.

- [ ] **Step 5: Commit**

```bash
git add src/settings/About.tsx src/settings/Settings.test.tsx
git commit -m "feat(settings): Check for updates automatically switch in About"
```

---

### Task 3: PRIVACY.md and the README

**Files:**
- Create: `PRIVACY.md`
- Modify: `README.md` (section `## Privacy and threat model` line 184 through the end of `### Link titles and icons`, before `## Build from source`)
- Modify: `src-tauri/src/commands.rs` (`mod tests`)

**Interfaces:**
- Produces: `PRIVACY.md` at the repo root (Task 4 links to it).

- [ ] **Step 1: Write the failing test** (`commands.rs` tests):

```rust
/// Every switch the privacy page sends people to must exist under that name.
#[test]
fn privacy_page_names_the_real_switches() {
    let page = include_str!("../../PRIVACY.md");
    for name in ["Fetch link titles and icons", "Check for updates automatically", "Install updates automatically", "Clear history"] {
        assert!(page.contains(name), "{name}");
    }
}
```

Run `cargo test --lib privacy_page` → compile error (file not found).

- [ ] **Step 2: Confirm the facts in code before writing** (each becomes a sentence, or is left out):
  - what an item stores (kinds, source app, time, OCR text, link title/icon) — `src-tauri/src/store*.rs`;
  - limits: `max_items` 1000, `max_age_days` 30 defaults (`settings.rs`) and their Settings labels;
  - folders: `%LOCALAPPDATA%\Hikae` (db, `db.key`, images if on disk), `%APPDATA%\Hikae\settings.json`; the log folder (`lib.rs` `log_builder`, Tauri's default log dir);
  - whether the NSIS uninstaller removes these folders (`tauri.conf.json` `bundle.windows.nsis`);
  - Clear history's exact label and location; the pause and ignore-app labels;
  - logs never hold clipboard content or OCR text (repo rule; spot-check `log::` calls in `collect.rs`, `ocr.rs`, `linkmeta.rs`).

- [ ] **Step 3: Write PRIVACY.md and shrink the README**

PRIVACY.md sections, in this order: Short version · What Hikae keeps · Where it lives (incl. deleting everything) · What never gets stored · What goes online, and how to turn it off (table: What / Sends to / When / Turn off — link titles and icons; update check; downloading an update; links you click; analytics, crash reports, ads, accounts: none; one line that each site sees your IP address) · The link-title fetch rules (moved from the README) · What Hikae can't protect against · Logs · Questions (Report a bug in Settings › About, or open an issue; the code is open). Plain short sentences; exact Settings paths as `Settings › Section › Label`.

README: keep the `## Privacy and threat model` heading (anchors on lines 22 and 80 still resolve); replace its body and `### Link titles and icons` with 3–4 bullets (local only, encrypted, no telemetry, every online feature can be turned off) and `Full details: [PRIVACY.md](PRIVACY.md).`

Check: `grep -n "privacy-and-threat-model\|PRIVACY.md" README.md` shows the anchor users and the new link.

- [ ] **Step 4: Run tests**

`cargo test --lib` → all pass.

- [ ] **Step 5: Commit**

```bash
git add PRIVACY.md README.md src-tauri/src/commands.rs
git commit -m "docs: PRIVACY.md, README links to it"
```

---

### Task 4: Privacy link in About, notes and docs

**Files:**
- Modify: `src-tauri/src/commands.rs` (beside `open_licenses` ~line 627), `src-tauri/src/lib.rs` (register), `src/api.ts` (after `openLicenses`)
- Modify: `src/settings/About.tsx` (before `<h3>Licenses</h3>`), `src/settings/Settings.test.tsx`
- Modify: `src/whatsNew/notes.ts`, `src/whatsNew/notes.test.ts`
- Modify: `docs/QA.md` (new section after "Feedback batch owner checks"), `docs/FUTURE-FEATURES.md` (Next up, Done block, table row `| L4 |`)

**Interfaces:**
- Consumes: `PRIVACY.md` from Task 3.
- Produces: `pub const PRIVACY_URL: &str`, `#[tauri::command] pub fn open_privacy() -> Result<(), String>`; `export const openPrivacy = () => invoke<void>('open_privacy')`.

- [ ] **Step 1: Write the failing tests**

Rust: `assert_eq!(PRIVACY_URL, "https://github.com/Ashik234/hikae/blob/main/PRIVACY.md");` in `privacy_url_is_the_repo_page`.

Settings test:

```tsx
test('About: How Hikae handles your data opens the privacy page', async () => {
  render(<Settings />);
  await openSection('About');
  expect(await screen.findByRole('heading', { name: 'Privacy' })).toBeInTheDocument();
  await userEvent.click(screen.getByRole('button', { name: 'How Hikae handles your data' }));
  expect(called('open_privacy')).toHaveLength(1);
});
```

notes test (in `describe('WHATS_NEW')`):

```ts
it('0.1.5 lists the privacy page and the update-check switch in About', () => {
  const where = (t: string) => notesFor('0.1.5')?.changes.find((x) => x.title === t)?.where;
  expect(where('Privacy page')).toBe('Settings › About');
  expect(where('Update checks can be turned off')).toBe('Settings › About');
});
```

- [ ] **Step 2: Run to verify they fail**

`cargo test --lib privacy_url` → compile error; `npx vitest run src/settings/Settings.test.tsx -t "privacy page"` and `npx vitest run src/whatsNew/notes.test.ts` → FAIL.

- [ ] **Step 3: Implement**

- Rust: `PRIVACY_URL`; `open_privacy` opens it like `open_licenses` (share one private `open_fixed_url(url: &'static str)` helper between them); register; `openPrivacy` in `api.ts`.
- About: `<h3>Privacy</h3>` and a `variant="link"` button `How Hikae handles your data` (same classes as the Licenses button) calling `openPrivacy().catch(console.error)`.
- notes 0.1.5: `{ title: 'Privacy page', text: 'What Hikae keeps, where, and the only things that go online.', where: 'Settings › About' }` and `{ title: 'Update checks can be turned off', text: 'Check for updates automatically, with Check for updates still there when you want it.', where: 'Settings › About' }`.
- QA.md `## Privacy batch owner checks`: the page opens once PRIVACY.md is on GitHub `main`; every Settings path it names exists; with the switch off no update check is logged over a 6-hour run (logs "no update available"/"update check failed" absent) and Check for updates still works; turning it on again checks within an hour.
- FUTURE-FEATURES: drop L4 from Next up and renumber (1 L3, 2 I10); add `### L4 — Privacy page: done` (two bullets) at the top of "Done in the tour batch"; mark the table row `(done in the tour batch)`.

- [ ] **Step 4: Run tests**

`cargo test --lib` → pass; `cargo clippy --all-targets -- -D warnings` → clean; `npm test` → all pass; `npx tsc --noEmit` → clean.

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/commands.rs src-tauri/src/lib.rs src/api.ts src/settings/About.tsx src/settings/Settings.test.tsx src/whatsNew/notes.ts src/whatsNew/notes.test.ts docs/QA.md docs/FUTURE-FEATURES.md
git commit -m "feat(settings): privacy link in About, notes and owner checks"
```
