pub mod clipboard;
pub mod collect;
pub mod colorfmt;
pub mod commands;
pub mod crypto;
pub mod dedupe;
pub mod detect;
pub mod export;
pub mod files;
pub mod frecency;
pub mod grab;
pub mod imaging;
pub mod ingest;
pub mod jsonfmt;
pub mod linkclean;
pub mod linkmeta;
pub mod model;
pub mod ocr;
pub mod paste;
pub mod popup;
pub mod privacy;
pub mod qr;
pub mod queue;
pub mod quickpaste;
pub mod secrets;
pub mod settings;
pub mod snippet;
pub mod store;
pub mod transform;
pub mod tray;
pub mod updater;

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::json;
use tauri::{AppHandle, Emitter, Manager};

use std::sync::atomic::Ordering;

use clipboard::{LAST_SELF_WRITE_SEQ, ReadOutcome, read_clipboard_gated, spawn_watcher};
use ingest::{Gate, IngestOutcome, PauseState, Workers, ingest_collecting};
use model::ItemKind;
use settings::SettingsState;
use store::{Store, open_or_recover};

/// Set when the database was unreadable and had to be recreated (Task 21 shows a notice).
pub struct RecoveredFlag(pub bool);

/// Receivers for the worker queues; the OCR and link workers take theirs at startup.
pub struct WorkerReceivers {
    pub ocr_rx: Mutex<Option<Receiver<i64>>>,
    pub link_rx: Mutex<Option<Receiver<i64>>>,
}

const PRUNE_EVERY: u64 = 50;
const VACUUM_AFTER: Duration = Duration::from_secs(60);
const VACUUM_INTERVAL_MS: i64 = 7 * 24 * 3600 * 1000;

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn prune_now(store: &Store, settings: &SettingsState) {
    let (max_items, max_age) = {
        let s = settings.settings.read().unwrap();
        (s.max_items, s.max_age_days)
    };
    if let Err(e) = store.prune(max_items, max_age, now_ms()) {
        log::warn!("prune failed: {e}");
    }
}

fn spawn_ingest_thread(app: AppHandle, store: Arc<Store>, rx: Receiver<u32>) {
    std::thread::spawn(move || {
        let mut inserted: u64 = 0;
        while let Ok(_seq) = rx.recv() {
            let settings = app.state::<SettingsState>();
            let pause = app.state::<PauseState>();
            let now = now_ms();
            let snapshot = settings.settings.read().unwrap().clone();
            // A timed pause may have run out since the last check.
            tray::sync_pause(&app);
            let paused = pause.is_paused(now);
            // Decided before any content is copied: paused, private and ignored content
            // never enters this process, and a paste that happened since the watcher
            // reported this change is not captured back.
            let read = read_clipboard_gated(|h| {
                ingest::gate(h, LAST_SELF_WRITE_SEQ.load(Ordering::SeqCst), &snapshot.ignore_apps, paused)
            });
            let clip = match read {
                Ok(ReadOutcome::Read(c)) => c,
                Ok(ReadOutcome::Declined(Gate::SelfWrite)) => {
                    log::debug!("own clipboard write; not captured");
                    continue;
                }
                Ok(ReadOutcome::Declined(Gate::Skip(reason))) => {
                    log::info!("skipped reason={reason:?}");
                    continue;
                }
                Err(e) => {
                    log::warn!("clipboard read failed: {e}");
                    continue;
                }
            };
            let captured_seq = clip.sequence;
            let collect = app.state::<collect::Collect>();
            let collect_before = collect.status();
            let outcome = ingest_collecting(&store, clip, &snapshot, paused, now, &collect);
            let collect_after = collect.status();
            if collect_after != collect_before {
                collect::notify(&app, collect_after);
            }
            match outcome {
                Ok(IngestOutcome::Stored { id, is_new, kind, secret, rewrite }) => {
                    log::info!("stored id={id} kind={kind:?} new={is_new}");
                    if let Some(clean) = rewrite {
                        // Never over a newer copy made since this one was read.
                        match clipboard::write_text_if_unchanged(&clean, captured_seq) {
                            Ok(Some(_)) => {}
                            Ok(None) => log::info!("skipped clean rewrite, clipboard changed"),
                            Err(e) => log::warn!("cleaning the clipboard link failed: {e}"),
                        }
                    }
                    if is_new {
                        let workers = app.state::<Workers>();
                        let _ = match kind {
                            ItemKind::Image => workers.ocr_tx.send(id),
                            _ if ingest::should_fetch_meta(kind, secret) => workers.link_tx.send(id),
                            _ => Ok(()),
                        };
                        inserted += 1;
                        if inserted.is_multiple_of(PRUNE_EVERY) {
                            prune_now(&store, &settings);
                        }
                    }
                    let _ = app.emit("history-changed", json!({ "id": id, "isNew": is_new }));
                    if secret {
                        secrets::arm(&app);
                    }
                }
                Ok(IngestOutcome::Skipped(reason)) => log::info!("skipped reason={reason:?}"),
                Ok(IngestOutcome::Ignored) => log::info!("ignored"),
                Err(e) => log::warn!("ingest failed: {e}"),
            }
        }
    });
}

fn spawn_vacuum_thread(app: AppHandle, store: Arc<Store>) {
    let due = {
        let s = app.state::<SettingsState>();
        let last = s.settings.read().unwrap().last_vacuum;
        last.is_none_or(|t| now_ms() - t >= VACUUM_INTERVAL_MS)
    };
    if !due {
        return;
    }
    std::thread::spawn(move || {
        std::thread::sleep(VACUUM_AFTER);
        if let Err(e) = store.vacuum() {
            log::warn!("vacuum failed: {e}");
            return;
        }
        let s = app.state::<SettingsState>();
        let mut g = s.settings.write().unwrap();
        g.last_vacuum = Some(now_ms());
        if let Err(e) = s.persist(&g) {
            log::warn!("saving settings failed: {e}");
        }
    });
}

/// Moves the whole profile into one directory, for testing and measurements without
/// touching the real one: settings.json, hikae.db and db.key, plus the log file and the
/// WebView2 data folder. Read once, at start-up. Not redirected: the global hotkey and the
/// single-instance lock. The autostart entry (`HKCU\...\Run\Hikae`) is never written
/// under an override (see `commands::registry_writes_allowed`).
pub const PROFILE_DIR_ENV: &str = "HIKAE_PROFILE_DIR";

#[derive(Debug, Clone, PartialEq)]
pub struct ProfilePaths {
    pub settings_file: PathBuf,
    /// Holds hikae.db and db.key.
    pub db_dir: PathBuf,
    /// `None` = the log plugin's default folder.
    pub log_dir: Option<PathBuf>,
    /// `None` = Tauri's default WebView2 data folder.
    pub webview_dir: Option<PathBuf>,
}

/// Settings in `%APPDATA%\Hikae`, database and key in `%LOCALAPPDATA%\Hikae`, unless
/// `override_dir` (from [`PROFILE_DIR_ENV`]) holds everything.
pub fn profile_paths(override_dir: Option<&Path>, data_dir: &Path, local_data_dir: &Path) -> ProfilePaths {
    match override_dir {
        Some(dir) => ProfilePaths {
            settings_file: dir.join("settings.json"),
            db_dir: dir.to_path_buf(),
            log_dir: Some(dir.join("logs")),
            webview_dir: Some(dir.join("EBWebView")),
        },
        None => ProfilePaths {
            settings_file: data_dir.join("Hikae").join("settings.json"),
            db_dir: local_data_dir.join("Hikae"),
            log_dir: None,
            webview_dir: None,
        },
    }
}

/// Content-free panic description: location and thread name only. The payload (which may
/// hold clipboard text) is never read.
pub(crate) fn format_panic(file: Option<&str>, line: Option<u32>, thread: Option<&str>) -> String {
    let place = match (file, line) {
        (Some(f), Some(l)) => format!("{f}:{l}"),
        (Some(f), None) => f.to_string(),
        _ => "<unknown>".to_string(),
    };
    format!("panic at {place} on thread {}", thread.unwrap_or("<unnamed>"))
}

fn install_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        let loc = info.location();
        let thread = std::thread::current();
        log::error!("{}", format_panic(loc.map(|l| l.file()), loc.map(|l| l.line()), thread.name()));
    }));
}

/// What [`PROFILE_DIR_ENV`] asked for.
#[derive(Debug, PartialEq)]
pub enum ProfileDir {
    /// Unset or empty: the normal profile.
    Default,
    /// An absolute directory that exists now (created if it was missing).
    Override(PathBuf),
    /// Set but unusable; the reason never names the path.
    Rejected(&'static str),
}

/// Validates the raw [`PROFILE_DIR_ENV`] value, creating the directory when it is missing.
pub fn check_profile_dir(raw: Option<std::ffi::OsString>) -> ProfileDir {
    let Some(raw) = raw.filter(|v| !v.is_empty()) else { return ProfileDir::Default };
    let dir = PathBuf::from(raw);
    if !dir.is_absolute() {
        return ProfileDir::Rejected("not an absolute path");
    }
    if dir.exists() && !dir.is_dir() {
        return ProfileDir::Rejected("not a directory");
    }
    if std::fs::create_dir_all(&dir).is_err() {
        return ProfileDir::Rejected("cannot be created");
    }
    ProfileDir::Override(dir)
}

/// Native error dialog for failures before any window exists.
fn show_fatal_message(text: &str) {
    use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
    use windows::core::HSTRING;
    unsafe {
        MessageBoxW(None, &HSTRING::from(text), &HSTRING::from("Hikae"), MB_OK | MB_ICONERROR);
    }
}

fn setup(app: &mut tauri::App, profile_dir: &ProfileDir) -> Result<(), Box<dyn std::error::Error>> {
    let override_dir = match profile_dir {
        ProfileDir::Override(dir) => Some(dir.as_path()),
        _ => None,
    };
    let paths = profile_paths(override_dir, &app.path().data_dir()?, &app.path().local_data_dir()?);
    match profile_dir {
        ProfileDir::Override(_) => log::info!("using the profile override from {PROFILE_DIR_ENV}"),
        ProfileDir::Rejected(reason) => {
            log::warn!("{PROFILE_DIR_ENV} ignored ({reason}); using the normal profile");
        }
        ProfileDir::Default => {}
    }
    let settings_path = paths.settings_file;
    let db_dir = paths.db_dir;
    std::fs::create_dir_all(&db_dir)?;
    if let Some(parent) = settings_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let settings::LoadedSettings { settings: loaded, can_save, set_aside } = settings::load(&settings_path);
    if let Some(name) = set_aside {
        log::warn!("settings.json was unreadable and was set aside as {name}");
    }
    let (store, recovered) = match open_or_recover(&db_dir, now_ms()) {
        Ok(v) => v,
        Err(store::StoreError::NewerSchema { found, supported }) => {
            log::error!("database schema v{found} is newer than the supported v{supported}");
            show_fatal_message("This history was created by a newer version of Hikae. Update Hikae to open it.");
            std::process::exit(1);
        }
        Err(e) => {
            // Store errors name the failing operation or constraint, never clipboard content.
            log::error!("opening the database failed: {e}");
            show_fatal_message("Hikae could not open its history. Details are in Hikae.log.");
            std::process::exit(1);
        }
    };
    if recovered {
        log::warn!("database was unreadable and has been recreated");
    }
    let store = Arc::new(store);

    let (ocr_tx, ocr_rx) = mpsc::channel::<i64>();
    let (link_tx, link_rx) = mpsc::channel::<i64>();
    app.manage(Workers { ocr_tx, link_tx });
    app.manage(WorkerReceivers {
        ocr_rx: Mutex::new(Some(ocr_rx)),
        link_rx: Mutex::new(Some(link_rx)),
    });
    app.manage(RecoveredFlag(recovered));
    app.manage(SettingsState { settings: RwLock::new(loaded), path: settings_path, can_save });
    app.manage(commands::RegistryWrites(commands::registry_writes_allowed(
        !matches!(profile_dir, ProfileDir::Default),
        cfg!(debug_assertions),
    )));
    app.manage(PauseState::default());
    app.manage(collect::Collect::default());
    app.manage(grab::GrabSession::default());
    app.manage(updater::UpdateState::default());
    app.manage(store.clone());

    // Copy-as-file leftovers: once per start, off the main thread.
    std::thread::spawn(|| {
        export::clean_old(&export::temp_dir(), std::time::SystemTime::now(), export::TEMP_MAX_AGE);
    });

    // Off the main thread: the prune can wait on the store lock or run long.
    {
        let (store, handle) = (store.clone(), app.handle().clone());
        std::thread::spawn(move || prune_now(&store, &handle.state::<SettingsState>()));
    }

    if let Some(ocr_rx) = app.state::<WorkerReceivers>().ocr_rx.lock().unwrap().take() {
        // Also processes images left pending by earlier runs.
        ocr::spawn_worker(store.clone(), ocr_rx, app.handle().clone());
    }
    if let Some(link_rx) = app.state::<WorkerReceivers>().link_rx.lock().unwrap().take() {
        linkmeta::spawn_worker(store.clone(), link_rx, app.handle().clone());
        // Picks up links left pending (or failed) by earlier runs.
        linkmeta::kick(&app.state::<Workers>().link_tx);
    }

    let (tx, rx) = mpsc::channel::<u32>();
    spawn_watcher(tx);
    spawn_ingest_thread(app.handle().clone(), store.clone(), rx);
    spawn_vacuum_thread(app.handle().clone(), store.clone());
    // Marks secrets from before v0.1.4 once, then the timer's first pass sweeps expired ones.
    secrets::upgrade_pass(app.handle(), &store);
    // Then, once, merges duplicates the whitespace-insensitive key reveals (background).
    dedupe::startup_pass(app.handle(), &store);
    secrets::start(app.handle());
    popup::init(app.handle());
    // The hotkey still opens the popup without a tray, so this is not fatal.
    if let Err(e) = tray::build_tray(app.handle()) {
        log::error!("creating the tray icon failed: {e}");
    }
    // Before the welcome screen is done it decides the entry. Test profiles and debug
    // builds never write the registry (`apply_autostart` checks `RegistryWrites`).
    let welcome_done = app.state::<SettingsState>().settings.read().unwrap().welcome_done;
    if welcome_done {
        commands::reconcile_autostart(app.handle());
    }
    show_startup_windows(app.handle(), recovered);
    updater::spawn_scheduler(app.handle().clone());
    Ok(())
}

/// The first-run Welcome window, and the Settings window when there is something the
/// user must know: the store was recreated, or no hotkey could be registered. Tauri's
/// tray has no balloon notifications, so Settings › General shows these notices (and the
/// tray tooltip names the active hotkey).
fn show_startup_windows(app: &AppHandle, recovered: bool) {
    let welcome_done = app.state::<SettingsState>().settings.read().unwrap().welcome_done;
    let hotkey = app.state::<popup::UiStatus>().hotkey.lock().unwrap().clone();
    if hotkey.fell_back {
        log::warn!("preferred hotkey unavailable; using the fallback");
    }
    if !welcome_done {
        tray::open_welcome(app);
    }
    // The Welcome window shows the hotkey status itself.
    if recovered || (hotkey.active.is_none() && welcome_done) {
        tray::open_settings(app);
    }
}

/// Crates whose debug logs name the hosts they connect to (reqwest "starting new
/// connection", hyper-util's connector, rustls "No cached session for <server name>").
/// Link hosts come from the user's clipboard, so these crates are capped at Warn in every
/// build: the log file must never reveal which sites were copied.
const HOST_LOGGING_CRATES: [&str; 4] = ["reqwest", "hyper_util", "hyper", "rustls"];

/// Global level (Info in release, Debug in dev builds) plus the per-crate caps above.
fn log_levels() -> (log::LevelFilter, Vec<(&'static str, log::LevelFilter)>) {
    let global = if cfg!(debug_assertions) { log::LevelFilter::Debug } else { log::LevelFilter::Info };
    (global, HOST_LOGGING_CRATES.iter().map(|c| (*c, log::LevelFilter::Warn)).collect())
}

fn log_builder(log_dir: Option<PathBuf>) -> tauri_plugin_log::Builder {
    use tauri_plugin_log::{Target, TargetKind};
    let (global, per_crate) = log_levels();
    let builder = match log_dir {
        Some(path) => tauri_plugin_log::Builder::new()
            .clear_targets()
            .targets([Target::new(TargetKind::Stdout), Target::new(TargetKind::Folder { path, file_name: None })]),
        None => tauri_plugin_log::Builder::new(),
    };
    per_crate
        .into_iter()
        .fold(builder.level(global), |b, (krate, level)| b.level_for(krate, level))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    install_panic_hook();
    let profile_dir = check_profile_dir(std::env::var_os(PROFILE_DIR_ENV));
    // Only the override's folders matter here; the default ones need the app's paths.
    let override_paths = match &profile_dir {
        ProfileDir::Override(d) => Some(profile_paths(Some(d), d, d)),
        _ => None,
    };
    if let Some(dir) = override_paths.as_ref().and_then(|p| p.webview_dir.as_ref())
        && std::env::var_os("WEBVIEW2_USER_DATA_FOLDER").is_none()
    {
        // WebView2 reads this variable in preference to the folder Tauri passes, so a test
        // profile never shares a browser process or cache with the real one.
        // SAFETY: called first thing at start-up, before any other thread exists.
        unsafe { std::env::set_var("WEBVIEW2_USER_DATA_FOLDER", dir) };
    }
    let log_dir = override_paths.and_then(|p| p.log_dir);
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            log::info!("second instance launched");
            popup::show(app);
        }))
        .plugin(log_builder(log_dir).build())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_autostart::Builder::new().build())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .register_asynchronous_uri_scheme_protocol("img", |ctx, request, responder| {
            // The DB read (up to a 25 MB BLOB, behind the shared store mutex) must not run
            // on the UI thread.
            let app = ctx.app_handle().clone();
            let path = request.uri().path().to_string();
            std::thread::spawn(move || {
                // Grab snapshots are served only while the grab is open, and never cached.
                let grab = path.starts_with("/grab/");
                let (status, body) = match app.try_state::<Arc<Store>>() {
                    _ if grab => grab::slice_response(&app, &path),
                    Some(store) => commands::img_response(&store, &path),
                    None => (500, Vec::new()),
                };
                let builder = tauri::http::Response::builder().status(status);
                let builder = if grab {
                    builder.header("Content-Type", "image/bmp").header("Cache-Control", "no-store")
                } else {
                    builder.header("Content-Type", "image/png")
                };
                responder.respond(builder.body(body).expect("valid response"));
            });
        })
        .setup(move |app| setup(app, &profile_dir))
        .invoke_handler(tauri::generate_handler![
            commands::search_items,
            commands::frequent_items,
            commands::item_detail,
            commands::list_boards,
            commands::create_board,
            commands::rename_board,
            commands::delete_board,
            commands::reorder_boards,
            commands::add_to_board,
            commands::remove_from_board,
            commands::delete_item,
            commands::copy_ocr_text,
            commands::copy_text,
            commands::save_image_to_downloads,
            commands::copy_image_as_file,
            commands::show_in_explorer,
            commands::qr_svg,
            commands::reveal_qr,
            commands::open_qr_link,
            commands::get_settings,
            commands::update_settings,
            commands::set_viewer_panel_width,
            commands::set_tour_seen,
            commands::set_whats_new_seen,
            commands::popup_drag_begin,
            commands::clear_history,
            commands::set_pause,
            commands::pause_status,
            commands::set_collect,
            commands::collect_status,
            commands::acknowledge_welcome,
            commands::open_settings,
            commands::open_licenses,
            commands::open_privacy,
            commands::open_feedback,
            commands::paste_item,
            commands::paste_item_as,
            commands::paste_original_link,
            commands::paste_all,
            commands::start_paste_queue,
            commands::stop_paste_queue,
            commands::queue_status,
            commands::hide_popup,
            commands::viewer_mode,
            commands::ui_info,
            commands::check_update,
            commands::install_update,
            commands::last_update_result,
            grab::grab_finish,
            grab::grab_cancel,
            grab::grab_focus_lost,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|_app, event| {
            if let tauri::RunEvent::Exit = event {
                // A running paste queue renders its armed item, so the clipboard is not
                // left with formats nobody can render.
                queue::end_for_quit();
            }
        });
}

#[cfg(test)]
mod tests {
    use log::LevelFilter;

    use std::path::{Path, PathBuf};

    use std::ffi::OsString;

    use super::{ProfileDir, check_profile_dir, format_panic, log_levels, profile_paths};

    #[test]
    fn no_or_empty_profile_variable_is_the_default() {
        assert_eq!(check_profile_dir(None), ProfileDir::Default);
        assert_eq!(check_profile_dir(Some(OsString::new())), ProfileDir::Default);
    }

    #[test]
    fn a_relative_profile_dir_is_rejected() {
        assert_eq!(check_profile_dir(Some("prof".into())), ProfileDir::Rejected("not an absolute path"));
    }

    #[test]
    fn a_file_is_not_a_profile_dir() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("f.txt");
        std::fs::write(&file, b"x").unwrap();
        assert_eq!(check_profile_dir(Some(file.clone().into_os_string())), ProfileDir::Rejected("not a directory"));
        let under = file.join("sub");
        assert_eq!(check_profile_dir(Some(under.into_os_string())), ProfileDir::Rejected("cannot be created"));
    }

    #[test]
    fn a_new_absolute_profile_dir_is_created_and_used() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("new").join("sub");
        assert_eq!(check_profile_dir(Some(dir.clone().into_os_string())), ProfileDir::Override(dir.clone()));
        assert!(dir.is_dir());
    }

    #[test]
    fn panic_message_has_no_payload() {
        let msg = format_panic(Some("src/x.rs"), Some(1), Some("ingest"));
        assert_eq!(msg, "panic at src/x.rs:1 on thread ingest");
        assert_eq!(format_panic(None, None, None), "panic at <unknown> on thread <unnamed>");
    }

    #[test]
    fn crate_builds() {}

    #[test]
    fn profile_defaults_to_appdata_and_localappdata() {
        let p = profile_paths(None, Path::new("C:/roam"), Path::new("C:/local"));
        assert_eq!(p.settings_file, PathBuf::from("C:/roam/Hikae/settings.json"));
        assert_eq!(p.db_dir, PathBuf::from("C:/local/Hikae"));
        assert_eq!(p.log_dir, None);
        assert_eq!(p.webview_dir, None);
    }

    #[test]
    fn profile_override_holds_settings_db_and_key() {
        let p = profile_paths(Some(Path::new("D:/t/prof")), Path::new("C:/roam"), Path::new("C:/local"));
        assert_eq!(p.settings_file, PathBuf::from("D:/t/prof/settings.json"));
        assert_eq!(p.db_dir, PathBuf::from("D:/t/prof"));
        assert_eq!(p.log_dir, Some(PathBuf::from("D:/t/prof/logs")));
        assert_eq!(p.webview_dir, Some(PathBuf::from("D:/t/prof/EBWebView")));
    }

    #[test]
    fn network_crates_never_log_below_warn() {
        let (global, per_crate) = log_levels();
        let expected = if cfg!(debug_assertions) { LevelFilter::Debug } else { LevelFilter::Info };
        assert_eq!(global, expected);
        for krate in ["reqwest", "hyper_util", "hyper", "rustls"] {
            let level = per_crate.iter().find(|(c, _)| *c == krate).map(|(_, l)| *l);
            assert_eq!(level, Some(LevelFilter::Warn), "{krate}");
        }
    }
}
