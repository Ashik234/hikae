# Feedback link (L5) — short design

Approved 2026-12-17. Roadmap item L5.

## Intent

The owner wants to publish Hikae for other people. They need an obvious way to report a
bug or suggest an idea, and the owner needs the versions to act on a report.

## Goals

- Settings › About has a "Feedback" heading with **Report a bug** and **Suggest an idea**.
- Each opens a GitHub issue form in the default browser, with the Hikae version and the
  Windows version already filled in.
- Nothing from the history is ever sent; the About text says so.

## Non-goals and anti-goals

- No in-app form, no email, no server, no attachments, no log upload.
- The app never opens a link it was handed by the webview: the URL is built in Rust from a
  fixed base.

## Approaches

- **Rust command builds the URL from a fixed base (picked).** Same pattern as
  `open_licenses`; the webview passes only `"bug"` or `"idea"`.
- **Webview builds the URL and asks Rust to open it.** Rejected: any webview bug could open
  arbitrary links.
- **mailto: link.** Rejected: no fixed address, no structure, and many users have no mail
  client set up.

## Design (as decided)

- **About:** after the Updates block, `<h3>Feedback</h3>`, a hint line "Opens GitHub in your
  browser with your Hikae and Windows versions filled in. Nothing from your history is
  sent.", then two outline buttons **Report a bug** and **Suggest an idea**. A failure
  shows "Couldn't open the browser." in the section's error style.
- **Rust:** `open_feedback(kind: String)`; `kind` is `"bug"` or `"idea"`, anything else is
  rejected. URL: `https://github.com/Ashik234/hikae/issues/new` with query `template`
  (`bug_report.yml` / `idea.yml`), `hikae` (app version) and `windows` (e.g.
  `Windows 11 (build 22631)`; `Windows 10 (build 19045)`; `Windows` when the build can't be
  read). Opened with `ShellExecuteW` "open", like `open_qr_link` (no command line is built,
  so the query's `&` can't be split off).
- **Templates:** `.github/ISSUE_TEMPLATE/bug_report.yml` (What happened, Steps to
  reproduce, What did you expect, Hikae version `id: hikae`, Windows version `id: windows`,
  a markdown note asking not to paste anything private) and `idea.yml` (What would help,
  Why, Hikae version, Windows version). GitHub fills fields whose `id` matches a query
  parameter.
- **What's new:** the 0.1.5 notes get "Send feedback" (where: Settings › About).

## Builder calls (mine)

- Windows 11 = build ≥ 22000 (the existing `WIN11_FIRST_BUILD`).
- The templates only work once they are on GitHub's `main`; QA notes it.
- No `config.yml`: blank issues stay allowed.

## Left to the builder

Test layout; how the Windows label helper is shared with `popup.rs`.
