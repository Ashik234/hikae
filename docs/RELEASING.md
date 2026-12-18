# Releasing Hikae

Hikae updates itself from GitHub Releases using `tauri-plugin-updater`. Every update is
signed; installed copies only accept updates signed with your key.

Releases are automated: pushing a tag `vX.Y.Z` makes GitHub Actions
(`.github/workflows/release.yml`) build the signed NSIS installer and publish the GitHub
Release with `latest.json`. Installed copies check at startup and every 6 hours, then
download and install the update silently and restart.

> **Never commit the private key.** It must not be in the repo, in a `.env` file or in CI
> logs; the workflow reads it only from the repository secrets. **If you lose it, installed
> copies can never be updated again** (users would have to reinstall by hand), so keep a
> backup.

## One-time setup (owner only)

Nobody else (including tooling or assistants) should generate, see or handle this key.

1. Generate the signing key (you will be asked for a password):

   ```powershell
   npx tauri signer generate -w $env:USERPROFILE\.tauri\hikae.key
   ```

   (In `cmd.exe`: `npx tauri signer generate -w %USERPROFILE%\.tauri\hikae.key`.)
   This writes `hikae.key` (private) and `hikae.key.pub` (public).
2. Store the private key file **and** its password in your password manager, and keep a
   second backup (for example an encrypted USB drive). Never put them in the repo.
3. Paste the **public** key (the contents of `hikae.key.pub`) into
   `src-tauri/tauri.conf.json`, replacing `REPLACE_WITH_OWNER_PUBKEY` under
   `plugins.updater.pubkey`, and commit that change. Until you do this, the app starts
   normally but Settings > About reports "Updates are not configured in this build", and
   the release workflow refuses to run.
4. Add two repository secrets on GitHub, at **Settings → Secrets and variables → Actions →
   New repository secret**:
   - `TAURI_SIGNING_PRIVATE_KEY`: the full contents of the private key file `hikae.key`.
   - `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`: its password.
5. Releases that ship with the placeholder can never be updated, so do step 3 before the
   first public release.

## Making a release

Before you start, write the What's new notes for the new version in
`src/whatsNew/notes.ts` (newest first; a `target` only for controls in the popup). Users
see them once, on the first popup open after the update, and in Settings › About. Skip
it for a release with nothing to tell users.

Add the same version to the website's changelog too: a new `<section class="release">` at the
top of `site/changelog.html`, with the release date and one line per change. The site
tests check that its newest version matches `package.json` and that every What's new
title appears in it, so the tests fail until it's there.

1. Bump the version in all three places, to the same value:
   `package.json`, `src-tauri/Cargo.toml` and `src-tauri/tauri.conf.json`
   (and run a build or `cargo check` once so `Cargo.lock` follows).
2. Commit, tag and push:

   ```powershell
   git commit -am "chore: release vX.Y.Z"
   git tag vX.Y.Z
   git push origin main --tags
   ```

3. Watch the run under the repository's **Actions** tab ("Release"). It fails early with a
   clear message if the public key is still the placeholder or if the tag does not match
   the three version files. A release build takes a while (the Rust build dominates).
4. When it finishes, the release `vX.Y.Z` is published (not a draft, not a prerelease) with
   `Hikae_X.Y.Z_x64-setup.exe`, its `.sig` and `latest.json`. The app reads
   `https://github.com/Ashik234/hikae/releases/latest/download/latest.json`, so the
   release must be the latest non-prerelease one.
5. Installed copies update themselves within about 6 hours, or at their next start if the
   last check was longer ago. To see it straight away: Tray > Check for updates (or
   Settings > About > Check for updates). With automatic installs on (the default) that
   installs it and restarts on `X.Y.Z`; with them off it only shows the update, and
   Tray > Install Hikae X.Y.Z (or About > Install and restart) installs it.

If a run fails after the tag was pushed, fix the problem, then move the tag
(`git tag -f vX.Y.Z`, `git push -f origin vX.Y.Z`) and delete any half-made release on
GitHub, or release the fix as the next version.

## Manual fallback

Only if the workflow cannot be used.

1. Bump the version as above.
2. Set the signing variables in the shell you build from (the key path or its contents,
   plus the password):

   ```powershell
   $env:TAURI_SIGNING_PRIVATE_KEY = "$env:USERPROFILE\.tauri\hikae.key"
   $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = "<password from your password manager>"
   ```

3. Build with the release config, which turns on updater artifacts and builds only the
   NSIS installer:

   ```powershell
   npm run tauri build -- --config src-tauri/tauri.release.conf.json
   ```

4. In `src-tauri/target/release/bundle/nsis/` you get `Hikae_X.Y.Z_x64-setup.exe` and
   `Hikae_X.Y.Z_x64-setup.exe.sig`.
5. Write `latest.json` (the `signature` value is the whole text of the `.sig` file):

   ```json
   {
     "version": "X.Y.Z",
     "notes": "What changed in this release.",
     "pub_date": "2026-01-31T12:00:00Z",
     "platforms": {
       "windows-x86_64": {
         "signature": "<contents of Hikae_X.Y.Z_x64-setup.exe.sig>",
         "url": "https://github.com/Ashik234/hikae/releases/download/vX.Y.Z/Hikae_X.Y.Z_x64-setup.exe"
       }
     }
   }
   ```

6. Create the GitHub Release `vX.Y.Z` (not a draft, not a prerelease) and attach the
   installer, the `.sig` and `latest.json`.

## Schema migrations

When a release bumps the database schema (`LATEST_VERSION` in
`src-tauri/src/store/migrations.rs`), opening an older database first copies it to
`hikae.db.bak-vN` (N is the old version) in `%LOCALAPPDATA%\Hikae`. Check this once on a
throwaway profile before shipping a migration: install the old build, add some items,
run the new build, and confirm the `.bak-vN` file appears and the items are still there.
