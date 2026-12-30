//! Game detection, gameinfo.gi patching, applying mods and launching.

use crate::commands::app::SettingsSaved;
use crate::error::{CmdError, CmdResult};
use crate::services::game_process;
use crate::services::opening::{self, Thing};
use crate::services::{hold, sessions, vanilla};
use crate::state::{apply_if_auto, lock, snapshot, write_game_settings, AppState, LibraryState};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use dcmm_core::manager::GameStatus;
use dcmm_core::maps::{self, ConsoleLog};
use dcmm_core::sessions::Report;
use dcmm_core::steamlog::{LaunchLog, Step};
use dcmm_core::{steam, util};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager as _, State};

pub const EVENT_LAUNCH: &str = "launch://progress";
/// Error code of a launch that was not started because the game is open.
pub const ALREADY_RUNNING: &str = "already_running";
/// Error code of a launch the user cancelled before Steam was asked.
pub const CANCELLED: &str = "cancelled";

#[tauri::command]
pub async fn game_status(state: State<'_, AppState>) -> CmdResult<GameStatus> {
    state.run(|m| Ok(m.game_status())).await
}

/// Forgets a manually chosen folder and searches Steam again.
#[tauri::command]
pub async fn detect_game(state: State<'_, AppState>) -> CmdResult<SettingsSaved> {
    state
        .run(|m| {
            let mut settings = m.settings().clone();
            settings.game_path = None;
            m.update_settings(settings)?;
            m.redetect();
            Ok(SettingsSaved {
                settings: m.settings().clone(),
                game: m.game_status(),
                library: snapshot(m, None),
            })
        })
        .await
}

/// Patches (`true`) or restores (`false`) gameinfo.gi.
#[tauri::command]
pub async fn set_mods_enabled(state: State<'_, AppState>, enabled: bool) -> CmdResult<GameStatus> {
    state
        .run(move |m| {
            if enabled {
                m.enable_mods()?;
            } else {
                m.disable_mods()?;
            }
            Ok(m.game_status())
        })
        .await
}

/// gameinfo.gi as the Game settings show it: where it is, what a check
/// finds, and the copies DCMM kept.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameInfoReport {
    pub path: String,
    pub findings: Vec<dcmm_core::gameinfo::Finding>,
    pub backups: Vec<dcmm_core::gameinfo::Backup>,
}

fn gameinfo_report_of(m: &mut dcmm_core::Manager) -> dcmm_core::Result<GameInfoReport> {
    let path = m.game()?.gameinfo().display().to_string();
    let findings = m.gameinfo_check()?;
    findings.iter().filter(|f| f.level == "problem").for_each(|f| log::warn!("gameinfo.gi: {}", f.message));
    Ok(GameInfoReport { path, findings, backups: m.gameinfo_backups() })
}

/// Checks gameinfo.gi and lists its backups.
#[tauri::command]
pub async fn gameinfo_report(state: State<'_, AppState>) -> CmdResult<GameInfoReport> {
    state.run(gameinfo_report_of).await
}

/// Keeps a copy of gameinfo.gi now; returns its name with the new report.
#[tauri::command]
pub async fn gameinfo_back_up(state: State<'_, AppState>) -> CmdResult<(String, GameInfoReport)> {
    state
        .run(|m| {
            let kept = m.gameinfo_back_up()?;
            Ok((kept.name, gameinfo_report_of(m)?))
        })
        .await
}

/// Puts a kept copy of gameinfo.gi back; the current file is kept first.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameInfoRestored {
    pub game: GameStatus,
    pub report: GameInfoReport,
}

#[tauri::command]
pub async fn gameinfo_restore(state: State<'_, AppState>, name: String) -> CmdResult<GameInfoRestored> {
    state
        .run(move |m| {
            m.gameinfo_restore(&name)?;
            Ok(GameInfoRestored { game: m.game_status(), report: gameinfo_report_of(m)? })
        })
        .await
}

/// Opens gameinfo.gi in a text editor (Notepad on Windows, where the file
/// type has no program of its own; the system's choice elsewhere).
#[tauri::command]
pub async fn gameinfo_open(state: State<'_, AppState>) -> CmdResult<()> {
    let path = state.run(|m| Ok(m.game()?.gameinfo())).await?;
    let with = if cfg!(windows) { Some("notepad") } else { None };
    log::info!("opening {} in {}", path.display(), with.unwrap_or("the system's editor"));
    opening::open(Thing::File(path, with)).await.map_err(|e| CmdError::new("io", format!("gameinfo.gi could not be opened: {e}")))
}

/// Asks Steam to verify Deadlock's files, which puts back the original
/// gameinfo.gi (and any other changed game file); the mods stay in DCMM.
#[tauri::command]
pub async fn steam_verify() -> CmdResult<()> {
    let url = format!("steam://validate/{}", dcmm_core::DEADLOCK_APP_ID);
    log::info!("asking Steam to verify the game files ({url})");
    ask_steam(url).await
}

/// Opens a `steam://` link.
async fn ask_steam(url: String) -> CmdResult<()> {
    opening::open(Thing::Link(url)).await.map_err(|e| CmdError::new("launch", format!("Steam could not be started ({e}). Is Steam installed?")))
}

/// Syncs the addons folder with the active profile right now.
#[tauri::command]
pub async fn apply_mods(state: State<'_, AppState>, force: Option<bool>) -> CmdResult<LibraryState> {
    // With "Wait for Deadlock to close" on, applying while the game runs
    // needs the user's "Apply anyway" (force).
    if !force.unwrap_or(false) && state.run(|m| Ok(m.settings().wait_while_game_runs)).await? {
        if let Some(process) = crate::services::hold::game_process_async(&state.manager).await {
            log::info!("apply refused: Deadlock is running as {process}");
            return Err(CmdError::new(
                "game_running",
                "Deadlock is running and keeps its mod files open, so a change now can fail halfway. Close the game first, or apply anyway.",
            ));
        }
    }
    if force.unwrap_or(false) {
        log::warn!("applying to the game folder although Deadlock may be running (Apply anyway)");
    }
    state
        .run(|m| {
            m.deploy()?;
            Ok(snapshot(m, None))
        })
        .await
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Launched {
    pub game: GameStatus,
    pub library: LibraryState,
}

/// One step of a launch, for the launch dialog.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchProgress {
    /// `check`, `gameinfo`, `apply` or `steam`.
    pub step: &'static str,
    /// `active`, `done` or `failed`.
    pub state: &'static str,
    /// A few words about what happened, e.g. how many mods were put in place.
    pub detail: Option<String>,
}

fn report(app: &AppHandle, step: &'static str, state: &'static str, detail: Option<String>) {
    let progress = LaunchProgress { step, state, detail };
    if let Err(e) = app.emit(EVENT_LAUNCH, &progress) {
        log::debug!("could not send launch progress to the UI: {e}");
    }
}

/// Whether Deadlock is running right now. The launch dialog asks this while
/// it waits for the game to open.
#[tauri::command]
pub async fn game_running(app: AppHandle, state: State<'_, AppState>) -> CmdResult<bool> {
    let manager = state.manager.clone();
    let game = tauri::async_runtime::spawn_blocking(move || {
        let root = lock(&manager).game().ok().map(|game| game.root().to_path_buf());
        game_process::running(root.as_deref())
    })
    .await
    .map_err(CmdError::internal)?;
    if let Some(game) = &game {
        sessions::saw(&app, game);
    }
    Ok(game.is_some())
}

/// The crash the player has not answered yet.
#[tauri::command]
pub fn crash_report(state: State<'_, AppState>) -> Option<Report> {
    sessions::read(&sessions::file(&state)).report
}

/// Shows the crash report the game wrote in its folder.
#[tauri::command]
pub async fn crash_show(state: State<'_, AppState>) -> CmdResult<()> {
    let dump = sessions::read(&sessions::file(&state))
        .report
        .and_then(|r| r.dump)
        .filter(|d| Path::new(d).is_file())
        .ok_or_else(|| CmdError::invalid("The crash report is no longer there."))?;
    opening::open(Thing::Shown(dump.into())).await.map_err(|e| CmdError::new("open", format!("The folder could not be opened ({e}).")))
}

/// The player has seen the crash. `closed_it`: it was no crash, the game was
/// closed by hand; its setup counts as one that ran well.
#[tauri::command]
pub fn crash_answer(state: State<'_, AppState>, closed_it: bool) {
    log::info!("crash check: {}", if closed_it { "the player closed the game" } else { "seen" });
    sessions::change(&sessions::file(&state), |s| {
        if let Some(report) = s.report.take().filter(|_| closed_it) {
            s.ended_well(report.setup);
        }
    });
}

/// What Steam is doing with the game, for the bar under the title bar.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameUpdate {
    state: steam::UpdateState,
    percent: Option<u8>,
    /// Steam has installed another version since the player last knew.
    updated: bool,
}

fn build_file(state: &AppState) -> std::path::PathBuf {
    state.data_dir.join("store").join("game-build.json")
}

/// The version of the game whose tables were looked at while DCMM was open.
static LOOKED_AT: AtomicU64 = AtomicU64::new(0);

/// Asked every few seconds: reads one small file, and the process list only
/// while that file says Steam is at work.
#[tauri::command]
pub async fn game_update(app: AppHandle, state: State<'_, AppState>) -> CmdResult<GameUpdate> {
    let file = build_file(&state);
    let (found, build) = state
        .run(move |m| {
            let nothing = GameUpdate { state: steam::UpdateState::None, percent: None, updated: false };
            let Some(manifest) = m.game().ok().and_then(|game| steam::read_manifest(&game)) else {
                return Ok((nothing, None));
            };
            let mut update = manifest.update;
            if update == steam::UpdateState::Running && !game_process::steam_running() {
                // Begun, but Steam was closed: it goes on when Steam is back.
                update = steam::UpdateState::Waiting;
            }
            let Some(build) = manifest.build.filter(|_| update == steam::UpdateState::None) else {
                return Ok((GameUpdate { state: update, percent: manifest.percent, updated: false }, None));
            };
            let known = util::read_json::<u64>(&file)?;
            if known.is_none() {
                // The first time there is nothing to compare with.
                util::write_json(&file, &build)?;
            }
            Ok((GameUpdate { updated: known.is_some_and(|k| k != build), ..nothing }, Some(build)))
        })
        .await?;
    if let Some(build) = build.filter(|build| found.updated && LOOKED_AT.swap(*build, Ordering::SeqCst) != *build) {
        log::info!("Deadlock was updated to build {build}: DCMM looks at the game's tables");
        tauri::async_runtime::spawn(async move { app.state::<AppState>().look_first(Vec::new(), |_| ()).await });
    }
    Ok(found)
}

/// The player knows about the update: the installed version is the known one.
#[tauri::command]
pub async fn game_update_seen(state: State<'_, AppState>) -> CmdResult<()> {
    let file = build_file(&state);
    state
        .run(move |m| {
            if let Some(build) = steam::read_manifest(&m.game()?).and_then(|manifest| manifest.build) {
                log::info!("Deadlock's build {build} is the known one now");
                util::write_json(&file, &build)?;
            }
            Ok(())
        })
        .await
}

/// Opens Steam's list of downloads.
#[tauri::command]
pub async fn open_steam_downloads() -> CmdResult<()> {
    log::info!("opening Steam's downloads");
    ask_steam("steam://open/downloads".into()).await
}

/// "Cancel" in the launch dialog. Stops the launch in progress before Steam
/// is asked; once Steam has the request there is nothing left to stop, and
/// the dialog only stops waiting.
#[tauri::command]
pub fn cancel_launch(state: State<'_, AppState>) {
    log::info!("launch: cancel requested");
    state.launch_cancel.store(true, Ordering::SeqCst);
}

/// Closes the running game ("Stop game"). Returns how many processes were
/// ended; an error if Deadlock was not running or could not be closed.
#[tauri::command]
pub async fn stop_game(state: State<'_, AppState>) -> CmdResult<usize> {
    let manager = state.manager.clone();
    state.sessions.stopped_by_dcmm();
    let ended = tauri::async_runtime::spawn_blocking(move || {
        let root = {
            let mut m = lock(&manager);
            m.game().ok().map(|game| game.root().to_path_buf())
        };
        game_process::stop_game(root.as_deref())
    })
    .await
    .map_err(CmdError::internal)?
    .map_err(|message| {
        log::error!("stop game failed: {message}");
        CmdError::new("stop_game", message)
    })?;
    if ended == 0 {
        log::info!("stop game: Deadlock was not running");
        return Err(CmdError::new("not_running", "Deadlock is not running."));
    }
    // Mods that waited for the game to close can be switched on now.
    Ok(ended)
}

/// Asks Steam to start Deadlock. With launch options Steam's own program is
/// called where it is known; without any, or if that fails, a `steam://` link
/// does it.
pub(crate) async fn start_through_steam(steam: Option<&str>, options: &[String]) -> CmdResult<()> {
    // What the log gets: a password for a server stays out of it.
    let shown = dcmm_core::launch::join(&dcmm_core::launch::without_password(options));
    if !options.is_empty() {
        if let Some(program) = steam.and_then(|root| steam::program(Path::new(root))) {
            log::info!("starting Deadlock through {} with: {shown}", program.display());
            let mut command = std::process::Command::new(&program);
            command
                .args(steam::start_args(options))
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null());
            // Steam keeps running: it must not hold on to DCMM's folder.
            if let Some(folder) = program.parent() {
                command.current_dir(folder);
            }
            match command.spawn() {
                Ok(_) => return Ok(()),
                Err(e) => log::warn!("{} could not be started ({e}); using a steam:// link", program.display()),
            }
        }
    }
    let url = steam::launch_url(&dcmm_core::launch::join(options));
    log::info!("starting Deadlock through {}", steam::launch_url(&shown));
    ask_steam(url).await
}

/// A number nobody can foresee, without a dependency for it: the standard
/// library seeds each hasher state at random.
fn random() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    std::collections::hash_map::RandomState::new().build_hasher().finish()
}

/// Starts Deadlock through Steam and reports each step as `launch://progress`.
///
/// * If Deadlock is already running nothing is changed and the launch is
///   refused: the game has its mod files open.
/// * modded: makes sure gameinfo.gi is patched and the addons folder matches
///   the active profile first.
/// * vanilla: restores the stock search paths so no addon is loaded (the mods
///   stay installed).
/// * map: opens this map instead of the menu; [`map_server`] then finds the
///   address friends can join it by.
#[tauri::command]
pub async fn launch_game(
    app: AppHandle,
    state: State<'_, AppState>,
    modded: bool,
    map: Option<String>,
) -> CmdResult<Launched> {
    let launched = start_game(&app, &state, modded, map).await;
    if launched.is_err() {
        // Nothing will open the game: its file is not needed any more.
        state.launching.end();
        let app = app.clone();
        let settled = tauri::async_runtime::spawn_blocking(move || vanilla::settle(&app, "the game was not started")).await;
        if let Err(e) = settled {
            log::error!("setting gameinfo.gi back crashed: {e}");
        }
    }
    launched
}

async fn start_game(app: &AppHandle, state: &AppState, modded: bool, map: Option<String>) -> CmdResult<Launched> {
    let kind = if modded { "modded" } else { "vanilla" };
    if let Some(name) = map.as_deref().filter(|name| !maps::is_name(name)) {
        return Err(CmdError::invalid(format!("\"{name}\" cannot be the name of a map. Use letters, numbers, - and _ only.")));
    }
    log::info!("launch ({kind}) requested{}", map.as_deref().map(|name| format!(", opening the map {name}")).unwrap_or_default());

    state.launch_cancel.store(false, Ordering::SeqCst);
    // Checked between the steps: "Cancel" stops the launch before the next
    // one. What was already done (gameinfo.gi, the addons folder) stays; it
    // is what the next launch would do again anyway.
    let cancelled = |next: &'static str| -> CmdResult<()> {
        if state.launch_cancel.load(Ordering::SeqCst) {
            log::info!("launch ({kind}) cancelled before step \"{next}\"");
            report(app, next, "failed", Some("cancelled".into()));
            return Err(CmdError::new(
                CANCELLED,
                "The launch was cancelled. Steam was not asked to start Deadlock.",
            ));
        }
        Ok(())
    };

    report(app, "check", "active", None);
    if let Some(process) = hold::game_process_async(&state.manager).await {
        log::info!("launch ({kind}) not started: Deadlock is already running as {process}");
        report(app, "check", "failed", Some("Deadlock is already running".into()));
        return Err(CmdError::new(
            ALREADY_RUNNING,
            "Deadlock is already running, so nothing was changed. Close the game first, then launch again.",
        ));
    }
    report(app, "check", "done", None);
    cancelled("gameinfo")?;

    // Each step reports before and after, so the dialog can show where a
    // failure happened.
    let fail = |step: &'static str, error: CmdError| {
        log::error!("launch ({kind}) failed at step \"{step}\": {}", error.message);
        report(app, step, "failed", Some(error.message.clone()));
        error
    };

    report(app, "gameinfo", "active", None);
    if modded {
        state.launching.begin();
    }
    state
        .run(move |m| {
            if modded {
                m.enable_mods()?;
            } else {
                m.disable_mods()?;
            }
            // What cannot be written is no reason not to play.
            write_game_settings(m);
            Ok(())
        })
        .await
        .map_err(|e| fail("gameinfo", e))?;
    report(app, "gameinfo", "done", None);

    if modded {
        cancelled("apply")?;
        report(app, "apply", "active", None);
        // Heroes with a skin shuffle get another skin first, and groups that
        // want it another of their mods.
        let (deployed, picks) = state
            .run(|m| {
                let picks = m.shuffle_now(&mut |n| (random() % n.max(1) as u64) as usize)?;
                Ok((m.deploy()?.deployed, picks))
            })
            .await
            .map_err(|e| fail("apply", e))?;
        let mut detail = match deployed {
            0 => "no mods are switched on".to_string(),
            1 => "1 mod file in place".to_string(),
            n => format!("{n} mod files in place"),
        };
        if !picks.is_empty() {
            let named: Vec<String> = picks.iter().take(4).map(|p| format!("{}: {}", p.of, p.name)).collect();
            detail.push_str(&format!("; shuffled {}{}", named.join(", "), if picks.len() > 4 { " and more" } else { "" }));
        }
        report(app, "apply", "done", Some(detail));
    }

    let (launched, mut options, folder) = state
        .run(move |m| {
            Ok((
                Launched {
                    game: m.game_status(),
                    library: snapshot(m, None),
                },
                m.settings().launch.args(modded),
                m.game().ok().map(|g| g.citadel()),
            ))
        })
        .await?;

    cancelled("steam")?;
    if let Some(name) = &map {
        options = maps::with_map(options, name);
    }
    // The log is looked at from here on: what it holds now is older.
    if let Ok(mut log) = state.map_log.lock() {
        *log = map.as_ref().and(folder.as_deref()).map(ConsoleLog::now);
    }
    if let Ok(mut log) = state.steam_log.lock() {
        *log = launched.game.steam_path.as_deref().map(|root| LaunchLog::now(Path::new(root)));
    }
    report(app, "steam", "active", None);
    start_through_steam(launched.game.steam_path.as_deref(), &options).await.map_err(|e| fail("steam", e))?;
    state.sessions.launched(&options);
    report(app, "steam", "done", None);
    Ok(launched)
}

/// What Steam is doing for the last launch, from its own log.
#[tauri::command]
pub async fn launch_step(state: State<'_, AppState>) -> CmdResult<Option<Step>> {
    let Some(log) = state.steam_log.lock().ok().and_then(|log| log.clone()) else { return Ok(None) };
    tauri::async_runtime::spawn_blocking(move || log.step(dcmm_core::DEADLOCK_APP_ID))
        .await
        .map_err(|e| CmdError::new("internal", e.to_string()))
}

/// The game was updated: what DCMM makes out of the game's own files (repaired
/// mods, lists put together) is made again and put into place. While Deadlock
/// runs that waits for it to close, and without "Apply changes by themselves"
/// it is left to the player.
#[tauri::command]
pub async fn apply_after_update(app: AppHandle, state: State<'_, AppState>) -> CmdResult<LibraryState> {
    let library = state
        .run(|m| {
            log::info!("the game was updated: applying what is made from its files");
            let error = apply_if_auto(m);
            Ok(snapshot(m, error))
        })
        .await?;
    hold::watch_for_release(&app);
    Ok(library)
}

/// What friends type to join the map this session was started with, once the
/// game has written its server's address into the console log.
#[tauri::command]
pub async fn map_server(state: State<'_, AppState>) -> CmdResult<Option<String>> {
    let Some(mut watched) = state.map_log.lock().ok().and_then(|log| log.clone()) else {
        return Err(CmdError::invalid("Deadlock was not started with a map."));
    };
    let first = watched.known().is_none();
    let (watched, address) = tauri::async_runtime::spawn_blocking(move || {
        let address = watched.server();
        (watched, address)
    })
    .await
    .map_err(|e| CmdError::new("internal", e.to_string()))?;
    if let Ok(mut log) = state.map_log.lock() {
        *log = Some(watched);
    }
    let address = address?;
    if first && address.is_some() {
        log::info!("the map's server is ready to be joined");
    }
    Ok(address.as_deref().map(maps::connect_command))
}

