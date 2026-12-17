# Feedback Link (L5) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Settings › About gets **Report a bug** and **Suggest an idea**, which open a prefilled GitHub issue form in the default browser.

**Architecture:** A Rust command `open_feedback(kind)` builds the URL from a fixed base with a pure, unit-tested `feedback_url`, labels Windows with `windows_label` (beside `WIN11_FIRST_BUILD` in `popup.rs`) and opens it with `ShellExecuteW` "open", like `open_qr_link`. About calls it through `openFeedback` in `api.ts`. Two issue forms in `.github/ISSUE_TEMPLATE/` carry fields whose `id` matches the query parameters.

**Tech Stack:** Tauri 2 / Rust (`url` crate, `windows` crate), React 19 + TypeScript, Vitest + `@tauri-apps/api/mocks`.

**Spec:** `docs/superpowers/specs/2026-12-17-feedback-link-design.md`

## Global Constraints

- Base URL, fixed in Rust: `https://github.com/Ashik234/hikae/issues/new`.
- `kind` is `"bug"` → `template=bug_report.yml`, `"idea"` → `template=idea.yml`; anything else is rejected and nothing is opened.
- Query parameters, in this order: `template`, `hikae` (app version), `windows`.
- Windows label: `Windows 11 (build N)` when N ≥ 22000 (`WIN11_FIRST_BUILD`), `Windows 10 (build N)` below, `Windows` when the build can't be read.
- Copy, verbatim: heading `Feedback`; hint `Opens GitHub in your browser with your Hikae and Windows versions filled in. Nothing from your history is sent.`; buttons `Report a bug`, `Suggest an idea`; failure `Couldn't open the browser.`
- Nothing from the history or clipboard is read, sent or logged by this feature.
- Repo rules: build and test from PowerShell; never run `#[ignore]` tests; never launch the app; never write source files with `Set-Content`/`Out-File`.

## Review Focus

1. A `kind` other than exactly `bug`/`idea` (`""`, `"Bug"`, `"bug_report.yml"`) → error, no URL built, nothing opened. (Task 1 test `feedback_url_rejects_other_kinds`.)
2. A version or label holding URL-special characters (`0.1.5-beta+1`, `&`, spaces, parentheses) → percent-encoded so GitHub reads back the same text (`+` must not become a space). (Task 1 test `feedback_url_encodes_values`.)
3. The build exactly at the boundary (22000) and an unreadable build → `Windows 11 (build 22000)` and `Windows`. (Task 1 test `windows_label_names_the_version`.)
4. The browser fails, then a later click succeeds → the error shows, then clears; buttons never go dead. (Task 2 test `About: a failed feedback open shows an error that a later success clears`.)
5. A template file renamed or a field `id` changed → GitHub silently stops prefilling. (Task 3 test `feedback_templates_exist_with_version_fields`.)

---

### Task 1: Rust `open_feedback` command

**Files:**
- Modify: `src-tauri/src/popup.rs` (beside `WIN11_FIRST_BUILD` line 37 and `windows_build` line 828)
- Modify: `src-tauri/src/commands.rs` (after `open_licenses`, ~line 634; tests in `mod tests` line 856)
- Modify: `src-tauri/src/lib.rs` (register after `commands::open_licenses`, line 507)
- Modify: `src/api.ts` (after `openLicenses`, line 111)

**Interfaces:**
- Produces: `pub(crate) fn windows_label(build: Option<u32>) -> String` and `pub(crate) fn windows_build() -> Option<u32>` in `popup.rs`; `pub const FEEDBACK_URL: &str`, `pub fn feedback_url(kind: &str, hikae: &str, windows: &str) -> Result<String, String>`, `#[tauri::command(async)] pub fn open_feedback(app: AppHandle, kind: String) -> Result<(), String>` in `commands.rs`; `export const openFeedback = (kind: 'bug' | 'idea') => invoke<void>('open_feedback', { kind })` in `api.ts`.

- [ ] **Step 1: Write the failing tests** in `commands.rs` `mod tests`:

```rust
#[test]
fn feedback_url_builds_the_issue_form_link() {
    use super::feedback_url;
    assert_eq!(
        feedback_url("bug", "0.1.5", "Windows 11 (build 22631)").unwrap(),
        "https://github.com/Ashik234/hikae/issues/new?template=bug_report.yml&hikae=0.1.5&windows=Windows+11+%28build+22631%29"
    );
    assert_eq!(
        feedback_url("idea", "0.1.5", "Windows").unwrap(),
        "https://github.com/Ashik234/hikae/issues/new?template=idea.yml&hikae=0.1.5&windows=Windows"
    );
}

#[test]
fn feedback_url_rejects_other_kinds() {
    use super::feedback_url;
    for kind in ["", "Bug", "IDEA", "bug_report.yml", "bug ", "question"] {
        assert!(feedback_url(kind, "0.1.5", "Windows").is_err(), "{kind:?}");
    }
}

#[test]
fn feedback_url_encodes_values() {
    use super::feedback_url;
    let url = feedback_url("bug", "0.1.5-beta+1", "a&b=c d").unwrap();
    assert!(url.ends_with("&hikae=0.1.5-beta%2B1&windows=a%26b%3Dc+d"), "{url}");
}

#[test]
fn windows_label_names_the_version() {
    use crate::popup::windows_label;
    assert_eq!(windows_label(Some(22631)), "Windows 11 (build 22631)");
    assert_eq!(windows_label(Some(22000)), "Windows 11 (build 22000)");
    assert_eq!(windows_label(Some(21999)), "Windows 10 (build 21999)");
    assert_eq!(windows_label(Some(19045)), "Windows 10 (build 19045)");
    assert_eq!(windows_label(None), "Windows");
}
```

- [ ] **Step 2: Run them to verify they fail**

Run (PowerShell, in `src-tauri`): `cargo test --lib feedback_url windows_label` — cargo takes one filter, so run `cargo test --lib feedback` then `cargo test --lib windows_label`.
Expected: compile error, `feedback_url` / `windows_label` not found.

- [ ] **Step 3: Implement**

- `popup.rs`: make `windows_build` `pub(crate)`; add `windows_label` using `WIN11_FIRST_BUILD`.
- `commands.rs`: `FEEDBACK_URL = "https://github.com/Ashik234/hikae/issues/new"`; `feedback_url` maps kind to the template name (else `Err("Unknown feedback kind.")`) and builds with `url::Url::parse_with_params(FEEDBACK_URL, [("template", t), ("hikae", hikae), ("windows", windows)])`, returning `.to_string()`.
- `open_feedback`: `feedback_url(&kind, &app.package_info().version.to_string(), &crate::popup::windows_label(crate::popup::windows_build()))?`, then the same `ShellExecuteW` call and `> 32` check as `open_qr_link`; on failure `log::warn!("open feedback kind={kind}: launch failed (code {code})")` (kind is already one of two fixed words here) and `Err("Couldn't open the browser.".to_string())`. Doc comment: fixed base, webview passes only the kind, no history read.
- Register `commands::open_feedback` in `lib.rs`; add `openFeedback` to `api.ts`.

- [ ] **Step 4: Run tests, clippy and tsc**

Run (in `src-tauri`): `cargo test --lib` → all pass (1 ignored); `cargo clippy --all-targets -- -D warnings` → clean. Run (repo root): `npx tsc --noEmit` → clean.

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/popup.rs src-tauri/src/commands.rs src-tauri/src/lib.rs src/api.ts
git commit -m "feat(feedback): open_feedback builds the GitHub issue link in Rust"
```

---

### Task 2: Feedback section in Settings › About

**Files:**
- Modify: `src/settings/About.tsx` (new block after the Updates block's "Install and restart", before `<h3>Text in images</h3>` ~line 176)
- Test: `src/settings/Settings.test.tsx` (mock + tests near the other About tests, ~line 428)

**Interfaces:**
- Consumes: `openFeedback(kind: 'bug' | 'idea'): Promise<void>` from Task 1.

- [ ] **Step 1: Write the failing tests**

In `beforeEach`, add `feedbackError = null` (declare `let feedbackError: string | null;` with the other mock state) and the mock case `case 'open_feedback': return feedbackError ? Promise.reject(feedbackError) : null;`.

```tsx
test('About: Feedback buttons open the bug and idea forms', async () => {
  render(<Settings />);
  await openSection('About');
  expect(await screen.findByRole('heading', { name: 'Feedback' })).toBeInTheDocument();
  expect(
    screen.getByText('Opens GitHub in your browser with your Hikae and Windows versions filled in. Nothing from your history is sent.'),
  ).toBeInTheDocument();
  await userEvent.click(screen.getByRole('button', { name: 'Report a bug' }));
  await userEvent.click(screen.getByRole('button', { name: 'Suggest an idea' }));
  expect(called('open_feedback').map((c) => c.args)).toEqual([{ kind: 'bug' }, { kind: 'idea' }]);
});

test('About: a failed feedback open shows an error that a later success clears', async () => {
  feedbackError = "Couldn't open the browser.";
  render(<Settings />);
  await openSection('About');
  await userEvent.click(await screen.findByRole('button', { name: 'Report a bug' }));
  expect(await screen.findByText("Couldn't open the browser.")).toHaveAttribute('role', 'alert');
  feedbackError = null;
  await userEvent.click(screen.getByRole('button', { name: 'Suggest an idea' }));
  await waitFor(() => expect(screen.queryByText("Couldn't open the browser.")).toBeNull());
});
```

(Import `waitFor` from `@testing-library/react` if the file doesn't already.)

- [ ] **Step 2: Run them to verify they fail**

Run: `npx vitest run src/settings/Settings.test.tsx -t "Feedback|feedback"`
Expected: FAIL, no heading "Feedback".

- [ ] **Step 3: Implement** in `About.tsx`: `const [feedbackError, setFeedbackError] = useState(false)`; `sendFeedback(kind)` awaits `openFeedback(kind)`, clears the error on success, sets it on failure (the shown text is always the fixed copy, not the rejection). Markup: `<h3>Feedback</h3>`, `<p className="settings-hint">` hint, then a `<p>` with two `Button type="button" variant="outline" size="sm"` (Report a bug, Suggest an idea) separated by the same gap General.tsx uses for its outline buttons, then `{feedbackError && <p className="settings-error" role="alert">Couldn't open the browser.</p>}`.

- [ ] **Step 4: Run tests**

Run: `npx vitest run src/settings/Settings.test.tsx` → PASS. Then `npm test` → all pass; `npx tsc --noEmit` → clean.

- [ ] **Step 5: Commit**

```bash
git add src/settings/About.tsx src/settings/Settings.test.tsx
git commit -m "feat(settings): Feedback section in About"
```

---

### Task 3: Issue forms, What's new note, docs

**Files:**
- Create: `.github/ISSUE_TEMPLATE/bug_report.yml`, `.github/ISSUE_TEMPLATE/idea.yml`
- Modify: `src-tauri/src/commands.rs` (`mod tests`)
- Modify: `src/whatsNew/notes.ts` (0.1.5 changes), `src/whatsNew/notes.test.ts`
- Modify: `docs/QA.md` (new section after "What's new batch owner checks"), `docs/FUTURE-FEATURES.md` (Next up, Done block, table row line 219)

**Interfaces:**
- Consumes: template names `bug_report.yml` / `idea.yml` and query names `hikae` / `windows` from Task 1.

- [ ] **Step 1: Write the failing tests**

`commands.rs` `mod tests`:

```rust
/// GitHub prefills only fields whose id matches a query parameter of `feedback_url`.
#[test]
fn feedback_templates_exist_with_version_fields() {
    for yml in [
        include_str!("../../.github/ISSUE_TEMPLATE/bug_report.yml"),
        include_str!("../../.github/ISSUE_TEMPLATE/idea.yml"),
    ] {
        assert!(yml.contains("id: hikae"));
        assert!(yml.contains("id: windows"));
    }
}
```

`notes.test.ts`, in `describe('WHATS_NEW')`:

```ts
it('0.1.5 lists Send feedback in About', () => {
  const c = notesFor('0.1.5')?.changes.find((x) => x.title === 'Send feedback');
  expect(c?.where).toBe('Settings › About');
});
```

- [ ] **Step 2: Run them to verify they fail**

Run: `cargo test --lib feedback_templates` → compile error (file not found). `npx vitest run src/whatsNew/notes.test.ts` → FAIL (`undefined`).

- [ ] **Step 3: Implement**

- `bug_report.yml`: `name: Bug report`, `description: Something in Hikae doesn't work as it should.`, `labels: [bug]`; body: a `markdown` note "Please don't paste anything private (passwords, personal text or screenshots of your history).", textareas `what-happened` "What happened" (required), `steps` "Steps to reproduce", `expected` "What did you expect", inputs `hikae` "Hikae version" and `windows` "Windows version" (both required).
- `idea.yml`: `name: Idea`, `description: Suggest something that would make Hikae better.`, `labels: [idea]`; textareas `idea` "What would help" (required), `why` "Why", the same `hikae` and `windows` inputs (not required).
- `notes.ts` 0.1.5: append `{ title: 'Send feedback', text: 'Report a bug or suggest an idea; your Hikae and Windows versions are filled in.', where: 'Settings › About' }`.
- `QA.md`: `## Feedback batch owner checks` — the forms only work once `.github/ISSUE_TEMPLATE` is on GitHub `main`; Report a bug opens the bug form with both versions filled in; Suggest an idea opens the idea form; the URL holds nothing but template, hikae and windows; with no browser set (or offline) nothing crashes.
- `FUTURE-FEATURES.md`: remove L5 from Next up and renumber (1 L4, 2 L3, 3 I10); add `### L5 — Feedback link: done` (two bullets) to the top "Done in the tour batch" section; mark the table row `(done in the tour batch)` like I20.

- [ ] **Step 4: Run tests**

Run: `cargo test --lib` → all pass; `npm test` → all pass.

- [ ] **Step 5: Commit**

```bash
git add .github/ISSUE_TEMPLATE src-tauri/src/commands.rs src/whatsNew/notes.ts src/whatsNew/notes.test.ts docs/QA.md docs/FUTURE-FEATURES.md
git commit -m "feat(feedback): GitHub issue forms, What's new note and owner checks"
```
