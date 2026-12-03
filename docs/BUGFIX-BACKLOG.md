# Bug-fix backlog (from the v1 final review)

The v1 must-fix items B1–B17 were cleared on `fix/v1-bugfixes`; what remains below is deferred.

## Nice to have (deferred)

- [ ] The tray icon stays "paused" after a timed pause ends, until the next copy or summon. Fix with a one-shot thread that sleeps until the end time.
- [ ] The hidden popup refreshes on every copy (3 IPC calls). Refreshing on `popup-shown` is enough once B9 lands.
- [ ] Key recovery runs on any DPAPI failure, transient ones included, and runs automatically; the spec says Hikae "offers" a fresh start. Retry once first.
- [ ] Set `PRAGMA secure_delete = ON`.
- [ ] The img protocol spawns one OS thread per request; use `spawn_blocking`.
- [ ] Reject a relative or invalid `HIKAE_PROFILE_DIR` (when launched from autostart, the working directory is System32).
- [ ] Log the WebView2 memory-target warning once, not on every show/hide, on runtimes without `ICoreWebView2_19`.
- [ ] Blur-path race can leave the visible popup at the Low memory target (performance hint only).
- [ ] Replace the `profile_paths(Some(d), d, d)` dummy-argument call with an `override_paths(dir)` helper.
- [ ] Add "capture → stored ≤ 50 ms" (spec §9) to the QA measurements.
