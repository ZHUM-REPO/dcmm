//! Deadlock Custom Mod Manager (DCMM) - desktop shell.
//!
//! All game and library logic lives in the `dcmm-core` crate; this binary
//! wires it to the UI: Tauri commands, the download queue, HTTP access,
//! logging, install links and single-instance handling.

// No console window in release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod error;
mod services;
mod state;

use crate::error::{CmdError, CmdResult};
use crate::services::downloads::{Downloads, EVENT_LIBRARY};
use crate::services::http::Http;
use crate::services::links;
use crate::services::updater::{self, Updater};
use crate::state::{lock, AppState};
use dcmm_core::deadlock_api::{self, Hero};
use dcmm_core::{util, Manager};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{Emitter as _, Manager as _};
use tauri_plugin_deep_link::DeepLinkExt;
use tauri_plugin_log::{RotationStrategy, Target, TargetKind, TimezoneStrategy, WEBVIEW_TARGET};

/// Set this environment variable to keep all DCMM data (library, settings,
/// logs) in a folder of your choice.
const DATA_DIR_ENV: &str = "DCMM_DATA_DIR";
/// Portable mode: when a folder with this name sits next to the program, all
/// DCMM data, the logs and the webview's cache go there, and the `dcmm:` link
/// scheme is not registered. Nothing is written anywhere else on the machine
/// (apart from the game folder, of course).
const PORTABLE_DIR: &str = "dcmm-data";
const MAIN_WINDOW: &str = "main";
const HEROES_CACHE: &str = "heroes.json";

/// Downloads the hero list, teaches the library the hero codenames and
/// remembers the list for the session (and on disk for offline starts).
pub(crate) async fn fetch_heroes(state: &AppState) -> CmdResult<Vec<Hero>> {
    let json = state
        .http
        .json(&deadlock_api::heroes_url(), Duration::from_secs(6 * 60 * 60))
        .await?;
    let heroes = deadlock_api::parse_heroes(&json);
    if heroes.is_empty() {
        return Err(CmdError::new(
            "network",
            "the Deadlock API returned an empty hero list",
        ));
    }
    let known = heroes.clone();
    state::ask(&state.manager, move |m| teach_heroes(m, &known)).await;
    remember_heroes(state, &heroes);
    let cache = state.data_dir.join("cache").join(HEROES_CACHE);
    if let Err(e) = util::write_json(&cache, json.as_ref()) {
        log::warn!("could not cache the hero list: {e}");
    }
    log::info!("hero list refreshed: {} heroes", heroes.len());
    Ok(heroes)
}

fn teach_heroes(m: &mut Manager, heroes: &[Hero]) {
    m.extend_heroes(heroes.iter().filter(|h| !h.class_name.is_empty()).map(|h| (h.class_name.as_str(), h.name.as_str())));
}

fn remember_heroes(state: &AppState, heroes: &[Hero]) {
    if let Ok(mut slot) = state.heroes.lock() {
        *slot = heroes.to_vec();
    }
}

/// Panics are written to the log file (with a backtrace) before the default
/// handler runs, so a crash report always says what happened. The window, or
/// the next start, offers to report them.
fn install_panic_hook() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let backtrace = std::backtrace::Backtrace::force_capture();
        log::error!("PANIC: {info}\n{backtrace}");
        services::ending::broke(&in_one_line(info), &backtrace.to_string(), env!("DCMM_VERSION"));
        default_hook(info);
    }));
}

/// `the tree has no end (crates/dcmm-core/src/vpk.rs:77)`
fn in_one_line(info: &std::panic::PanicHookInfo<'_>) -> String {
    let payload = info.payload();
    let said = payload.downcast_ref::<&str>().map(|s| (*s).to_string()).or_else(|| payload.downcast_ref::<String>().cloned()).unwrap_or_else(|| "unknown".into());
    let place = info.location().map(|at| format!(" ({}:{})", at.file().replace('\\', "/"), at.line())).unwrap_or_default();
    format!("{}{place}", said.lines().next().unwrap_or_default().trim())
}

/// The `dcmm-data` folder next to the program, if there is one.
fn portable_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?.join(PORTABLE_DIR);
    dir.is_dir().then_some(dir)
}

fn data_dir_override() -> Option<PathBuf> {
    std::env::var_os(DATA_DIR_ENV)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(portable_dir)
}

/// Where DCMM keeps its data, and its log.
fn folders(app: &tauri::AppHandle) -> tauri::Result<(PathBuf, PathBuf)> {
    Ok(match data_dir_override() {
        Some(dir) => (dir.clone(), dir.join("logs")),
        None => (app.path().app_data_dir()?, app.path().app_log_dir()?),
    })
}

/// Whether a window with the given inner size (logical pixels) fits into a
/// usable screen area (physical pixels) at the display's scale factor.
///
/// The frame is allowed for: title bar and borders take about 40 logical
/// pixels of height and 16 of width on Windows 11, and GNOME's header bar is
/// of a similar height.
fn window_fits(width: f64, height: f64, scale: f64, area: (u32, u32)) -> bool {
    const FRAME_WIDTH: f64 = 16.0;
    const FRAME_HEIGHT: f64 = 40.0;
    let needed_width = ((width + FRAME_WIDTH) * scale).ceil();
    let needed_height = ((height + FRAME_HEIGHT) * scale).ceil();
    needed_width <= f64::from(area.0) && needed_height <= f64::from(area.1)
}

/// Creates the main window. tauri.conf.json declares it with `"create": false`
/// so that two things can be settled first:
///
/// * where the webview keeps its data (next to the program in portable mode);
/// * whether the window fits the display. The default size is larger than the
///   usable area of small or scaled screens (1366x768, or 1920x1080 at 150 %),
///   where the lower edge, and with it the launch buttons, would end up behind
///   the taskbar. There the window starts maximized instead.
///
/// It is also created only after the app state exists, so the UI's first
/// command can never arrive too early.
///
/// A proxy of the player's own is given to the web view, too: it loads the
/// pictures. That is only possible when the window is made, and only for
/// plain HTTP and SOCKS proxies.
///
/// The zoom from Settings > Shortcuts is set before anything is drawn.
fn create_main_window(app: &tauri::App, proxy: &dcmm_core::proxy::Proxy, zoom: u32) -> Result<(), Box<dyn std::error::Error>> {
    let config = app
        .config()
        .app
        .windows
        .iter()
        .find(|w| w.label == MAIN_WINDOW)
        .cloned()
        .ok_or("tauri.conf.json does not declare the main window")?;
    let mut builder = tauri::WebviewWindowBuilder::from_config(app.handle(), &config)?;

    if let Some(dir) = portable_dir() {
        let webview_dir = dir.join("webview");
        log::info!("portable mode: webview data goes to {}", webview_dir.display());
        builder = builder.data_directory(webview_dir);
    }
    match proxy.url().map(|url| url.replacen("socks5h://", "socks5://", 1)) {
        Some(url) if url.starts_with("http://") || url.starts_with("socks5://") => match url.parse() {
            Ok(address) => {
                log::info!("the web view uses the proxy {url}");
                builder = builder.proxy_url(address);
            }
            Err(e) => log::warn!("the web view cannot use the proxy {url}: {e}"),
        },
        Some(url) => log::info!("the web view cannot use the proxy {url}; pictures are loaded as set in Windows"),
        None => {}
    }

    match app.primary_monitor() {
        Ok(Some(monitor)) => {
            let area = monitor.work_area().size;
            let scale = monitor.scale_factor();
            if !window_fits(config.width, config.height, scale, (area.width, area.height)) {
                log::info!(
                    "the {}x{} window does not fit the usable screen area ({}x{} pixels at {}% scaling); starting maximized",
                    config.width,
                    config.height,
                    area.width,
                    area.height,
                    (scale * 100.0).round()
                );
                builder = builder.maximized(true);
            }
        }
        Ok(None) => log::debug!("no primary display reported; using the default window size"),
        Err(e) => log::debug!("could not read the display size ({e}); using the default window size"),
    }

    builder = match break_on_purpose().as_deref() {
        Some("page") => builder.initialization_script("CSSStyleDeclaration.prototype.setProperty = () => { throw new Error('broken on purpose'); };"),
        Some("nothing") => builder.disable_javascript(),
        _ => builder,
    };

    let window = builder.build()?;
    if zoom != 100 {
        commands::appearance::apply_zoom(&window, zoom);
    }
    services::page::watch(&window);
    services::window_thread::watch(app.handle());
    Ok(())
}

/// Debug builds only, to try what happens then: `DCMM_BREAK=1` makes something
/// break after a while, `DCMM_BREAK=window` keeps the window's thread busy for
/// 40 seconds, `DCMM_BREAK=page` breaks the page before it is drawn, and with
/// `DCMM_BREAK=nothing` its scripts do not run at all.
fn break_on_purpose() -> Option<String> {
    std::env::var("DCMM_BREAK").ok().filter(|_| cfg!(debug_assertions))
}

/// Opens DCMM. Without a window nobody would hear why that did not work.
fn setup(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    if let Err(e) = open(app) {
        commands::support::cannot_start(Some(app.handle()), &e.to_string());
        services::ending::end();
        std::process::exit(1);
    }
    Ok(())
}

fn open(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    install_panic_hook();
    let _ = state::APP.set(app.handle().clone()); // quiet: it is set once, here

    let (data_dir, log_dir) = folders(app.handle())?;
    services::ending::known_folder(&data_dir);
    log::info!(
        "DCMM {} starting on {} ({}): {}",
        env!("DCMM_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH,
        services::pc::system()
    );
    log::info!("data folder: {}", data_dir.display());
    log::info!("log folder: {}", log_dir.display());
    if let Some(what) = services::alone::before() {
        log::warn!("{what}");
    }
    if !services::alone::take(&data_dir) {
        commands::support::open_already(&data_dir);
        std::process::exit(0);
    }

    let manager = Manager::open(&data_dir).map_err(|e| format!("Its data folder could not be opened: {e}\nFolder: {}", data_dir.display()))?;
    commands::app::apply_log_level(&manager.settings().log_level);

    // DCMM's own updates. A downloaded update is installed here, before any
    // window exists: the installer replaces the program and starts it again.
    let install_kind = updater::install_kind(portable_dir().is_some());
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cwd = std::env::current_dir().ok();
    let errand = links::brings_something(&args, cwd.as_deref());
    let update_start = updater::at_start(&data_dir, &install_kind, manager.settings().auto_update_app, manager.settings().update_channel, errand);
    if update_start.exit {
        log::info!("leaving so the update can be installed");
        std::process::exit(0);
    }
    services::ending::begin(env!("DCMM_VERSION"));

    // Downloads that were not finished in the last run come back paused, with
    // the bytes they had; everything else in the downloads folder is removed.
    // Without the drive the mod files are on, new ones go to the data folder.
    let downloads_dir = if manager.paths().files_ready() { manager.paths().downloads_dir() } else { data_dir.join("downloads") };
    let downloads = Arc::new(Downloads::new(downloads_dir));
    downloads.restore();
    downloads.set_limit(manager.settings().concurrent_downloads);

    let zoom = manager.settings().zoom;
    let (mut proxy, password) = (manager.settings().proxy.clone(), manager.proxy_password());
    log::info!("connecting {}", proxy.describe());
    let http = Http::new(&proxy, password.as_deref()).or_else(|e| {
        log::error!("the saved proxy cannot be used, connecting as set in Windows: {e}");
        proxy = Default::default();
        Http::new(&proxy, None)
    })?;
    let sites = dcmm_core::sites::Book::open(manager.paths().sites_dir());
    let plugins = dcmm_core::plugins::Shelf::open(manager.paths().plugins_dir());
    let commons = services::commons::Commons::open(manager.paths().commons_file());
    let (discord, discord_woken) = services::discord::Discord::new();
    let state = AppState {
        manager: Arc::new(Mutex::new(manager)),
        http,
        downloads,
        pending_links: Mutex::new(Vec::new()),
        startup_files: Mutex::new(Vec::new()),
        heroes: Mutex::new(Vec::new()),
        updater: Updater::new(&data_dir, &install_kind, &update_start, &proxy, password.as_deref())?,
        steam_login: Default::default(),
        comparisons: Default::default(),
        release_watch: Default::default(),
        sessions: Default::default(),
        follow: Default::default(),
        launching: Default::default(),
        visits: Default::default(),
        cards: Default::default(),
        launch_cancel: Default::default(),
        map_log: Default::default(),
        steam_log: Default::default(),
        discord,
        live: Mutex::default(),
        steam_account: Default::default(),
        unread: Default::default(),
        match_data: Default::default(),
        seen_configs: Default::default(),
        sites: Mutex::new(sites),
        commons,
        plugins: Mutex::new(plugins),
        data_dir: data_dir.clone(),
        log_dir,
    };

    // Hero codenames from the last successful fetch, for offline starts.
    match util::read_json::<serde_json::Value>(&data_dir.join("cache").join(HEROES_CACHE)) {
        Ok(Some(cached)) => {
            let heroes = deadlock_api::parse_heroes(&cached);
            if !heroes.is_empty() {
                teach_heroes(&mut lock(&state.manager), &heroes);
                remember_heroes(&state, &heroes);
                log::debug!("loaded {} heroes from the cache", heroes.len());
            }
        }
        Ok(None) => {}
        Err(e) => log::warn!("could not read the cached hero list: {e}"),
    }

    // Mod files passed on the command line ("Open with DCMM"); they are
    // installed once the UI is ready to show the result.
    if let Ok(mut startup) = state.startup_files.lock() {
        *startup = links::mod_files_in_args(&args, cwd.as_deref());
        if !startup.is_empty() {
            log::info!("{} mod file(s) passed on the command line", startup.len());
        }
    }

    commands::storage::clear_web_cache_if_asked(app.handle(), &state);
    app.manage(state);
    create_main_window(app, &proxy, zoom)?;
    let handle = app.handle().clone();

    // dcmm: install links. Installed builds register the scheme through
    // their installer; this covers development builds. A portable copy does
    // not write to the registry, so it does not claim the scheme.
    #[cfg(any(windows, target_os = "linux"))]
    if portable_dir().is_some() {
        log::info!("portable mode: the dcmm: link scheme is not registered");
    } else if let Err(e) = app.deep_link().register_all() {
        log::warn!("could not register the dcmm: link scheme: {e}");
    }
    let link_handle = handle.clone();
    app.deep_link().on_open_url(move |event| {
        for url in event.urls() {
            links::handle_link(&link_handle, url.as_str());
        }
    });
    match app.deep_link().get_current() {
        Ok(Some(urls)) => {
            for url in urls {
                links::handle_link(&handle, url.as_str());
            }
        }
        Ok(None) => {}
        Err(e) => log::warn!("could not read the launch link: {e}"),
    }

    services::match_data::look_soon(&handle, "DCMM was opened");

    // The game was running when DCMM was last closed: watch it on, or look at
    // how it ended.
    services::sessions::resume(&handle);

    // Deadlock may have been closed while DCMM was.
    let vanilla_handle = handle.clone();
    tauri::async_runtime::spawn_blocking(move || services::vanilla::settle(&vanilla_handle, "DCMM was opened"));

    // Refresh the hero list in the background; failures are not fatal.
    let refresh_handle = handle.clone();
    tauri::async_runtime::spawn(async move {
        let state = refresh_handle.state::<AppState>();
        if let Err(e) = fetch_heroes(&state).await {
            log::info!("hero list not refreshed ({}); using what is known", e.message);
        }
    });

    // Entries of one GameBanana page were merged: the game folder may hold a
    // variant that is not in use, so the changes go in like any other.
    let merge_handle = handle.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let state = merge_handle.state::<AppState>();
        let library = {
            let mut m = state::lock(&state.manager);
            if m.merged_on_open() == 0 {
                return;
            }
            let error = state::apply_if_auto(&mut m);
            state::snapshot(&mut m, error)
        };
        if let Err(e) = merge_handle.emit(EVENT_LIBRARY, &library) {
            log::warn!("could not notify the UI about the merged entries: {e}");
        }
    });

    // A game update since the last run took the performance config out with
    // the file, or something waited for the game when DCMM was closed.
    let settings_handle = handle.clone();
    tauri::async_runtime::spawn(async move {
        let state = settings_handle.state::<AppState>();
        if services::hold::game_process_async(&state.manager).await.is_none() {
            let written = state.run(|m| {
                state::write_game_settings(m);
                Ok(())
            });
            if let Err(e) = written.await {
                log::warn!("the game's settings could not be looked at: {}", e.message);
            }
        }
    });

    // After a game update DCMM notes how the game's tables changed. That takes
    // a moment, so the window comes first.
    let tables_handle = handle.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(8)).await;
        let state = tables_handle.state::<AppState>();
        let noted = state.run(|m| {
            m.note_tables();
            Ok(())
        });
        if let Err(e) = noted.await {
            log::warn!("the game's tables could not be noted: {}", e.message);
        }
    });

    updater::opened(&handle);
    services::game_watch::spawn(handle.clone());
    services::discord::spawn(handle.clone(), discord_woken);

    if let Some(what) = break_on_purpose().filter(|what| what != "page" && what != "nothing") {
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(6)).await;
            assert!(what == "window", "broken on purpose");
            handle.run_on_main_thread(|| std::thread::sleep(std::time::Duration::from_secs(40)))
        });
    }

    log::info!("startup complete");
    Ok(())
}

/// The threads that all tasks share. Tauri makes one for each core. But a file
/// window of Windows keeps one of them for as long as it is open (Tauri's plugin
/// waits for it there), and on a small PC that is half of all there are. So
/// there are some to spare.
fn share_threads() -> std::io::Result<()> {
    let cores = std::thread::available_parallelism().map_or(4, usize::from);
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().worker_threads(cores + 6).build()?;
    tauri::async_runtime::set(runtime.handle().clone());
    // It runs for as long as DCMM does.
    std::mem::forget(runtime);
    Ok(())
}

fn main() {
    // Started for the firewall alone, with an administrator's rights: no
    // window, no library, no log.
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(code) = services::firewall::helper(&args) {
        std::process::exit(code);
    }
    // Without its own folder there is neither a log nor a library.
    if let Some((dir, why)) = data_dir_override().and_then(|dir| util::kept_out_of(&dir).map(|why| (dir, why))) {
        commands::support::kept_out(&dir, &why);
        std::process::exit(1);
    }
    let context = tauri::generate_context!();
    #[cfg(windows)]
    if !services::alone::before_all(&context.config().identifier) {
        std::process::exit(0);
    }
    if let Err(e) = share_threads() {
        eprintln!("DCMM goes on with fewer threads: {e}");
    }
    let file_target = match data_dir_override() {
        Some(dir) => TargetKind::Folder {
            path: dir.join("logs"),
            file_name: Some("dcmm".into()),
        },
        None => TargetKind::LogDir {
            file_name: Some("dcmm".into()),
        },
    };
    let logging = tauri_plugin_log::Builder::new()
        .clear_targets()
        .targets([
            Target::new(TargetKind::Stdout),
            Target::new(file_target),
            Target::new(TargetKind::Webview),
        ])
        // The level chosen in Settings is applied at runtime through
        // `log::set_max_level`; other crates never log below Info.
        .level(log::LevelFilter::Trace)
        .filter(|metadata| {
            metadata.level() <= log::Level::Info
                || metadata.target().starts_with("dcmm")
                || metadata.target().starts_with("webview")
        })
        .max_file_size(4_000_000)
        .rotation_strategy(RotationStrategy::KeepSome(4))
        // Names the rotated log files.
        .timezone_strategy(TimezoneStrategy::UseLocal)
        // The plugin's own line format, with two differences: the time comes
        // from `util::log_stamp` (local time on every platform), and lines
        // written by the UI are tagged `ui` instead of
        // `webview:<position in the minified script>`.
        .format(|out, message, record| {
            let target = record.target();
            let target = if target.starts_with(WEBVIEW_TARGET) {
                "ui"
            } else {
                target
            };
            out.finish(format_args!(
                "{}[{}][{}] {}",
                util::log_stamp(),
                record.level(),
                target,
                message
            ))
        })
        .build();

    let result = tauri::Builder::default()
        // Must be the first plugin: a second launch hands its arguments
        // (install links, mod files) to the running instance and exits.
        .plugin(tauri_plugin_single_instance::init(|app, args, cwd| {
            log::info!("another instance was started; taking over its arguments");
            updater::opened_again(app);
            links::focus_main_window(app);
            let rest = args.get(1..).unwrap_or(&[]);
            links::handle_args(app, rest, Some(std::path::Path::new(&cwd)));
        }))
        .plugin(logging)
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_deep_link::init())
        // The pages of plugins, read beside the thread that draws the window.
        .register_asynchronous_uri_scheme_protocol(services::plugins::SCHEME, |context, request, responder| {
            let app = context.app_handle().clone();
            tauri::async_runtime::spawn_blocking(move || responder.respond(services::plugins::answer(&app, request.uri())));
        })
        .setup(setup)
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if updater::before_closing(window) {
                    api.prevent_close();
                }
            }
        })
        .invoke_handler(services::window_thread::noted(tauri::generate_handler![
            commands::app::bootstrap,
            commands::app::save_settings,
            commands::app::ui_ready,
            commands::app::take_links,
            commands::app::ui_broken,
            commands::app::notify,
            commands::app::open_folder,
            commands::app::reveal_unmanaged,
            commands::app::reveal_deployed,
            commands::app::save_vpk,
            commands::app::export_interchange,
            commands::app::open_export_folder,
            commands::app::preview_interchange,
            commands::app::import_interchange,
            commands::game::gameinfo_report,
            commands::game::gameinfo_back_up,
            commands::game::gameinfo_restore,
            commands::game::gameinfo_open,
            commands::game::steam_verify,
            commands::app::open_external,
            commands::app::read_log,
            commands::app::store_get,
            commands::app::store_set,
            commands::app::discord_status,
            commands::app::discord_texts,
            commands::app::discord_preset_code,
            commands::app::discord_preset_read,
            commands::live::live_view,
            commands::matches::match_data_state,
            commands::matches::match_data_look,
            commands::matches::steam_account_state,
            commands::matches::steam_account_sign_in,
            commands::matches::steam_account_cancel,
            commands::matches::steam_account_sign_out,
            commands::relays::relay_places,
            commands::relays::relay_apply,
            commands::relays::relay_ping,
            commands::relays::relay_played,
            commands::app::app_update_status,
            commands::app::app_update_check,
            commands::app::app_update_install_now,
            commands::game::game_status,
            commands::game::detect_game,
            commands::game::set_mods_enabled,
            commands::game::apply_mods,
            commands::game::launch_game,
            commands::game::map_server,
            commands::game::launch_step,
            commands::game::apply_after_update,
            commands::game::game_running,
            commands::game::game_update,
            commands::game::game_update_seen,
            commands::game::open_steam_downloads,
            commands::game::crash_report,
            commands::game::crash_answer,
            commands::game::crash_show,
            commands::network::network_state,
            commands::network::network_save,
            commands::network::network_test,
            commands::network::network_check,
            commands::network::network_servers,
            commands::library::share_profile,
            commands::library::share_save,
            commands::library::share_open,
            commands::library::share_import,
            commands::library::groups_set,
            commands::library::groups_copy,
            commands::library::shuffle_get,
            commands::library::shuffle_set,
            commands::library::shuffle_all,
            commands::plugins::plugins_list,
            commands::plugins::plugin_look,
            commands::plugins::plugin_add,
            commands::plugins::plugin_enable,
            commands::plugins::plugin_remove,
            commands::plugins::plugin_kept,
            commands::plugins::plugin_keep,
            commands::plugins::plugin_fetch,
            commands::plugins::plugin_game_files,
            commands::plugins::plugin_game_file,
            commands::plugins::plugin_add_mod,
            commands::commons::commons_state,
            commands::commons::commons_votes,
            commands::commons::commons_say,
            commands::commons::commons_take_back,
            commands::sites::sites_list,
            commands::sites::site_look,
            commands::sites::site_add,
            commands::sites::site_refresh,
            commands::sites::site_set,
            commands::sites::site_remove,
            commands::sites::site_mods,
            commands::sites::site_mod,
            commands::sites::site_versions,
            commands::sites::site_install,
            commands::reinstall::reinstall_plan,
            commands::reinstall::reinstall_mods,
            commands::search::search_state,
            commands::search::search_start,
            commands::search::search_answer,
            commands::search::search_undo,
            commands::search::search_end,
            commands::support::crash_dumps,
            commands::support::show_crash_dump,
            commands::support::support_bundle,
            commands::support::report_problem,
            commands::support::own_ending,
            commands::support::own_ending_answered,
            commands::support::show_bundle,
            commands::storage::storage_state,
            commands::storage::storage_check,
            commands::storage::storage_move,
            commands::storage::storage_move_cancel,
            commands::storage::storage_find,
            commands::storage::storage_forget,
            commands::storage::storage_clear,
            commands::storage::redeploy,
            commands::game::cancel_launch,
            commands::game::stop_game,
            commands::library::set_mods_enabled_many,
            commands::library::remove_mods,
            commands::library::get_library,
            commands::library::set_mod_enabled,
            commands::library::mod_fonts,
            commands::library::mod_font_bytes,
            commands::library::set_mod_fonts,
            commands::library::set_all_enabled,
            commands::library::set_unit_enabled,
            commands::library::move_unit,
            commands::library::set_unit_selection,
            commands::library::set_fix_choice,
            commands::library::reorder_mods,
            commands::library::remove_mod,
            commands::library::remove_all_mods,
            commands::library::patch_mod,
            commands::library::select_hero_skin,
            commands::library::skin_overlaps,
            commands::library::add_skin,
            commands::library::mod_files,
            commands::library::mod_maps,
            commands::preview::preview_models,
            commands::preview::preview_scene,
            commands::preview::preview_moves,
            commands::preview::preview_move,
            commands::preview::preview_effects,
            commands::preview::preview_choices,
            commands::preview::preview_hero,
            commands::preview::paint_skin,
            commands::preview::hero_pictures,
            commands::preview::save_hero_pictures,
            commands::sounds::hero_sounds,
            commands::sounds::hero_sound,
            commands::sounds::save_hero_sounds,
            commands::effects::hero_effects,
            commands::effects::save_hero_effects,
            commands::library::import_files,
            commands::library::import_unmanaged,
            commands::library::list_unmanaged,
            commands::library::preview_local_mod,
            commands::library::add_local_mod,
            commands::library::replace_local_mod,
            commands::library::skip_update,
            commands::player::player_get,
            commands::player::player_accounts,
            commands::player::player_search,
            commands::player::player_sign_in,
            commands::player::player_sign_in_cancel,
            commands::player::player_connect,
            commands::player::player_disconnect,
            commands::player::player_overview,
            commands::player::player_wrapped,
            commands::player::save_picture,
            commands::library::use_mod_file,
            commands::library::rest_mod_file,
            commands::library::remove_mod_file,
            commands::library::delete_unmanaged,
            commands::library::inspect_vpk,
            commands::library::create_profile,
            commands::library::edit_profile,
            commands::library::delete_profile,
            commands::library::set_active_profile,
            commands::linking::link_suggest,
            commands::linking::gb_parse_url,
            commands::linking::link_compare,
            commands::linking::link_compare_cancel,
            commands::linking::link_mod,
            commands::linking::unlink_mod,
            commands::gamebanana::gb_list,
            commands::gamebanana::gb_details,
            commands::gamebanana::gb_top,
            commands::gamebanana::gb_facts,
            commands::gamebanana::gb_author,
            commands::gamebanana::gb_collections,
            commands::gamebanana::gb_collection,
            commands::gamebanana::gb_collection_items,
            commands::gamebanana::gb_updates,
            commands::gamebanana::gb_posts,
            commands::gamebanana::gb_categories,
            commands::downloads::list_downloads,
            commands::downloads::download_mod,
            commands::downloads::cancel_download,
            commands::downloads::retry_download,
            commands::downloads::pause_download,
            commands::downloads::resume_download,
            commands::downloads::clear_downloads,
            commands::downloads::check_updates,
            commands::downloads::update_mods,
            commands::backups::list_backups,
            commands::backups::create_snapshot,
            commands::backups::restore_snapshot,
            commands::backups::delete_snapshot,
            commands::backups::restore_mod_backup,
            commands::backups::delete_mod_backup,
            commands::tweaks::read_autoexec,
            commands::tweaks::save_autoexec,
            commands::tweaks::autoexec_maps,
            commands::tweaks::autoexec_maps_off,
            commands::tweaks::console_known,
            commands::appearance::background_get,
            commands::appearance::background_set,
            commands::appearance::background_clear,
            commands::appearance::background_fetch,
            commands::matches::match_details,
            commands::habits::player_seasons,
            commands::habits::player_heroes,
            commands::habits::player_items,
            commands::habits::player_people,
            commands::tweaks::crosshair_view,
            commands::tweaks::apply_crosshair,
            commands::tweaks::remove_crosshair,
            commands::tweaks::crosshair_code,
            commands::tweaks::parse_crosshair,
            commands::online::community_servers,
            commands::online::query_servers,
            commands::online::server_address,
            commands::preview::covers,
            commands::preview::cover_save,
            commands::making::follows,
            commands::making::follow_add,
            commands::making::follow_set,
            commands::making::follow_again,
            commands::making::follow_end,
            commands::making::follow_show,
            commands::perf::perf_state,
            commands::perf::perf_outside,
            commands::perf::perf_read,
            commands::perf::perf_read_file,
            commands::perf::perf_read_gb,
            commands::perf::perf_add,
            commands::perf::perf_change,
            commands::perf::perf_remove,
            commands::perf::perf_use,
            commands::perf::perf_again,
            commands::perf::perf_history,
            commands::perf::perf_undo,
            commands::perf::perf_back,
            commands::perf::perf_video_own,
            commands::perf::perf_video_answer,
            commands::perf::perf_video_restore,
            commands::perf::perf_rows,
            commands::perf::perf_text,
            commands::online::connect_server,
            commands::servers::server_needs,
            commands::servers::server_card,
            commands::servers::close_for_server,
            commands::servers::servers_of_other_versions,
            commands::servers::fetch_server_files,
            commands::servers::cancel_server_files,
            commands::servers::server_files_kept,
            commands::servers::clear_server_files,
            commands::servers::forget_server,
            commands::online::server_players,
            commands::online::playable_maps,
            commands::online::get_heroes,
            commands::online::get_hero_stats,
            commands::online::party_rate,
            commands::online::get_patches,
        ]))
        .build(context);

    match result {
        Ok(app) => app.run(|_, event| {
            if let tauri::RunEvent::Exit = event {
                services::ending::end();
            }
        }),
        Err(e) => {
            // The logger may not be running when it fails this early.
            eprintln!("DCMM failed to start: {e}");
            commands::support::cannot_start(None, &e.to_string());
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::window_fits;

    #[test]
    fn default_window_fits_common_displays_and_not_small_ones() {
        // Usable areas in physical pixels (taskbar taken off) and scale factors.
        let full_hd = (1920, 1032);
        let full_hd_125 = (1920, 1020); // 1080p laptop at 125 %: where this was found
        let full_hd_150 = (1920, 1008);
        let small_laptop = (1366, 720);

        assert!(window_fits(1280.0, 760.0, 1.0, full_hd));
        assert!(window_fits(1280.0, 760.0, 1.25, full_hd_125));
        // The first default, 1320x840, lost its lower edge behind the taskbar there.
        assert!(!window_fits(1320.0, 840.0, 1.25, full_hd_125));

        assert!(!window_fits(1280.0, 760.0, 1.5, full_hd_150), "starts maximized instead");
        assert!(!window_fits(1280.0, 760.0, 1.0, small_laptop), "starts maximized instead");
        // Too wide counts as well.
        assert!(!window_fits(1280.0, 600.0, 1.0, (1200, 1000)));
    }
}
