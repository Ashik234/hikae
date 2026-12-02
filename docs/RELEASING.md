# Releasing Hikae

Hikae updates itself from GitHub Releases using `tauri-plugin-updater`. Every update is
signed; installed copies only accept updates signed with your key.

> **Never commit the private key.** It must not be in the repo, in a `.env` file or in CI
> logs. **If you lose it, installed copies can never be updated again** (users would have
> to reinstall by hand), so keep a backup.

## One-time setup: the signing key (owner only)

Nobody else (including tooling or assistants) should generate, see or handle this key.

1. Generate it (you will be asked for a password):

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
   normally but Settings > About reports "Updates are not configured in this build."
4. Releases that ship with the placeholder can never be updated, so do step 3 before the
   first public release.

## Making a release

1. Bump the version in all three places, to the same value:
   `package.json`, `src-tauri/Cargo.toml` and `src-tauri/tauri.conf.json`
   (and run a build once so `Cargo.lock` follows).
2. Set the signing variables in the shell you build from (the key path or its contents,
   plus the password):

   ```powershell
   $env:TAURI_SIGNING_PRIVATE_KEY = "$env:USERPROFILE\.tauri\hikae.key"
   $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = "<password from your password manager>"
   ```

3. Build with the release config, which turns on updater artifacts (the normal
   `npm run tauri build` works without a key and produces no `.sig`). The release config
   builds only the NSIS installer, the one the updater uses (no MSI):

   ```powershell
   npm run tauri build -- --config src-tauri/tauri.release.conf.json
   ```

4. In `src-tauri/target/release/bundle/nsis/` you get:
   - `Hikae_X.Y.Z_x64-setup.exe` (the per-user installer, no admin rights needed)
   - `Hikae_X.Y.Z_x64-setup.exe.sig` (its signature)
5. Write `latest.json` (the `signature` value is the whole text of the `.sig` file):

   ```json
   {
     "version": "X.Y.Z",
     "notes": "What changed in this release.",
     "pub_date": "2026-01-31T12:00:00Z",
     "platforms": {
       "windows-x86_64": {
         "signature": "<contents of Hikae_X.Y.Z_x64-setup.exe.sig>",
         "url": "https://github.com/ashik-dignizant/hikae/releases/download/vX.Y.Z/Hikae_X.Y.Z_x64-setup.exe"
       }
     }
   }
   ```

6. Create the GitHub Release `vX.Y.Z` and attach the installer, the `.sig` and
   `latest.json`. The app reads
   `https://github.com/ashik-dignizant/hikae/releases/latest/download/latest.json`, so
   the release must be the latest non-prerelease one.
7. Smoke-test: install the previous version, run it, then Tray > Check for updates (or
   Settings > About > Check for updates). It should offer the new version; Install and
   restart should relaunch on `X.Y.Z`.

## Schema migrations

When a release bumps the database schema (`LATEST_VERSION` in
`src-tauri/src/store/migrations.rs`), opening an older database first copies it to
`hikae.db.bak-vN` (N is the old version) in `%LOCALAPPDATA%\Hikae`. Check this once on a
throwaway profile before shipping a migration: install the old build, add some items,
run the new build, and confirm the `.bak-vN` file appears and the items are still there.
