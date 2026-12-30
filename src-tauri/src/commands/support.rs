//! Settings > Logging: reports of a problem, the troubleshooting bundle and
//! the crash reports Deadlock has written.

use crate::commands::player;
use crate::error::{CmdError, CmdResult};
use crate::services::ending::{self, Ending};
use crate::services::opening::{self, Thing};
use crate::services::{pc, steam_account};
use crate::state::{AppState, SharedManager};
use dcmm_core::report::{self, Fault, Private, Problem};
use dcmm_core::support::{self, Bundle, Dump, Request};
use dcmm_core::util;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::{MutexGuard, TryLockError};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager as _, State};
use tauri_plugin_opener::OpenerExt;

/// So long a report waits for the library. Something that hangs may be what
/// it is about.
const PATIENCE: Duration = Duration::from_secs(4);

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Dumps {
    pub count: usize,
    pub newest: Option<Dump>,
    /// A larger crash report does not go into a bundle.
    pub max_bytes: u64,
}

/// The crash reports in the game's folder.
#[tauri::command]
pub async fn crash_dumps(state: State<'_, AppState>) -> CmdResult<Dumps> {
    state
        .run(|m| {
            let found = m.game().ok().map(|game| support::dumps(game.root()).1).unwrap_or_default();
            Ok(Dumps { count: found.len(), newest: found.into_iter().next(), max_bytes: support::MAX_DUMP })
        })
        .await
}

/// Shows the newest crash report in the file manager.
#[tauri::command]
pub async fn show_crash_dump(state: State<'_, AppState>) -> CmdResult<()> {
    let newest: Option<PathBuf> = state
        .run(|m| {
            let (folder, found) = support::dumps(m.game()?.root());
            Ok(found.first().map(|dump| folder.join(&dump.name)))
        })
        .await?;
    let Some(path) = newest else {
        return Err(CmdError::invalid("Deadlock has written no crash report."));
    };
    log::info!("showing {} in the file manager", path.display());
    show(path).await
}

/// A file, selected in the file manager.
async fn show(path: PathBuf) -> CmdResult<()> {
    let failed = format!("could not show {}", path.display());
    opening::open(Thing::Shown(path)).await.map_err(|e| CmdError::new("io", format!("{failed}: {e}")))
}

/// What a bundle says besides the library: read before it is written.
struct Facts {
    platform: String,
    about: Vec<String>,
    data_dir: PathBuf,
    log_dir: PathBuf,
    private: Private,
}

impl Facts {
    fn gather(app: &AppHandle, data_dir: &Path, log_dir: &Path) -> Facts {
        let kind = if crate::portable_dir().is_some() { ", portable" } else { "" };
        let mut about = vec![pc::system()];
        about.extend(pc::room(&[data_dir.to_path_buf()]));
        let home = app.path().home_dir().inspect_err(|e| log::warn!("the home folder is not known, so its name stays in the texts: {e}")).ok();
        let computer = std::env::var(if cfg!(windows) { "COMPUTERNAME" } else { "HOSTNAME" }).unwrap_or_default();
        Facts {
            platform: format!("{} {}{kind}", std::env::consts::OS, std::env::consts::ARCH),
            about,
            data_dir: data_dir.to_path_buf(),
            log_dir: log_dir.to_path_buf(),
            private: Private::new(home.as_deref()).hide(&computer, "(this PC)"),
        }
    }

    /// With the names of the Steam account that is connected.
    fn of(app: &AppHandle, state: &AppState) -> Facts {
        let mut facts = Facts::gather(app, &state.data_dir, &state.log_dir);
        if let Some(player) = player::connected(state) {
            facts.private = facts.private.hide(&player.name, "(player)").hide(&player.account_id.to_string(), "(account)");
        }
        if let Some(account) = steam_account::name(state) {
            facts.private = facts.private.hide(&account, "(steam account)");
        }
        facts
    }

    fn write(&self, library: Result<&mut dcmm_core::Manager, String>, folder: &Path, with_dump: bool, problem: Option<&Problem>) -> dcmm_core::Result<Bundle> {
        let request = Request {
            version: env!("DCMM_VERSION"),
            platform: &self.platform,
            about: &self.about,
            data_dir: &self.data_dir,
            log_dir: &self.log_dir,
            private: self.private.clone(),
            with_dump,
            problem,
        };
        support::write(library, folder, &request)
    }
}

/// The library, unless a job holds it for longer than somebody waits.
fn soon(manager: &SharedManager) -> Option<MutexGuard<'_, dcmm_core::Manager>> {
    let started = Instant::now();
    loop {
        match manager.try_lock() {
            Ok(guard) => return Some(guard),
            Err(TryLockError::Poisoned(poisoned)) => return Some(poisoned.into_inner()),
            Err(TryLockError::WouldBlock) if started.elapsed() < PATIENCE => std::thread::sleep(Duration::from_millis(50)),
            Err(TryLockError::WouldBlock) => return None,
        }
    }
}

/// Where a report goes: a folder everybody finds.
fn easy_folder(app: &AppHandle, data_dir: &Path) -> PathBuf {
    let path = app.path();
    [path.download_dir(), path.desktop_dir(), path.document_dir()].into_iter().flatten().find(|folder| folder.is_dir()).unwrap_or_else(|| data_dir.to_path_buf())
}

async fn bundle(app: AppHandle, state: &AppState, folder: Option<String>, with_dump: bool, problem: Option<Problem>) -> CmdResult<Bundle> {
    let folder = folder.map_or_else(|| easy_folder(&app, &state.data_dir), PathBuf::from);
    let manager = state.manager.clone();
    let facts = Facts::of(&app, state);
    let work = move || match soon(&manager) {
        Some(mut library) => facts.write(Ok(&mut library), &folder, with_dump, problem.as_ref()),
        None => {
            log::warn!("the report is written without the library: something has been at work on it for longer than {} s", PATIENCE.as_secs());
            facts.write(Err("DCMM was still busy with it".into()), &folder, with_dump, problem.as_ref())
        }
    };
    Ok(tauri::async_runtime::spawn_blocking(work).await.map_err(CmdError::internal)??)
}

/// Writes a troubleshooting bundle into `folder`.
#[tauri::command]
pub async fn support_bundle(app: AppHandle, state: State<'_, AppState>, folder: String, with_dump: bool) -> CmdResult<Bundle> {
    bundle(app, &state, Some(folder), with_dump, None).await
}

/// Writes a report of a problem: into `folder`, or into the Downloads folder.
#[tauri::command]
pub async fn report_problem(app: AppHandle, state: State<'_, AppState>, problem: Problem, folder: Option<String>, with_dump: bool) -> CmdResult<Bundle> {
    log::info!("a report is made{}", problem.error.as_ref().map(|e| format!(" about: {}", e.message)).unwrap_or_default());
    bundle(app, &state, folder, with_dump, Some(problem)).await
}

/// What went wrong with DCMM itself that the player has not answered yet.
#[tauri::command]
pub fn own_ending() -> Option<Ending> {
    ending::untold()
}

/// The player reported it, or does not want to.
#[tauri::command]
pub fn own_ending_answered() {
    ending::answered();
}

/// What DCMM's page is made for (`vite.config.ts`).
const OLDEST_VIEW: u32 = 105;
const WEB_VIEW_PAGE: &str = "https://developer.microsoft.com/microsoft-edge/webview2";

/// DCMM may not write into its own folder, where its log and the library are.
/// There is nothing to report: only the player can change that.
pub fn kept_out(folder: &Path, why: &std::io::Error) {
    let hint = if cfg!(windows) {
        "\n\nWindows' protection against ransomware can be the reason. It guards the desktop, Documents and folders somebody added. Either let DCMM in (Windows Security > Virus & threat protection > Ransomware protection > Allow an app through Controlled folder access), or move DCMM's folder somewhere else."
    } else {
        ""
    };
    let text = format!("DCMM could not start: it may not write into its own folder.\n\n{}\n({why}){hint}", folder.display());
    eprintln!("{text}");
    #[cfg(windows)]
    crate::services::windows::tell("Deadlock Custom Mod Manager", &text);
}

/// Another DCMM has the data folder, and this one could not hand over to it.
pub fn open_already(data_dir: &Path) {
    log::warn!("another DCMM uses {}, so this one ends", data_dir.display());
    let text = "DCMM is open already, but this start cannot reach it: somebody started that one as administrator, or in another account of this PC.\n\nUse its window, or close it first. Two at once would write over each other's library.";
    eprintln!("{text}");
    #[cfg(windows)]
    crate::services::windows::tell("Deadlock Custom Mod Manager", text);
}

/// DCMM cannot open its window. Says why in a plain message, and offers the
/// file with the log: there is no page to do that on.
pub fn cannot_start(app: Option<&AppHandle>, why: &str) {
    log::error!("DCMM cannot start: {why}");
    let hint = if tauri::webview_version().is_err() {
        format!("\n\nWindows' part that draws the window (Microsoft Edge WebView2 Runtime) was not found. Microsoft offers it for free: {WEB_VIEW_PAGE}")
    } else {
        String::new()
    };
    offer_report(app, "DCMM could not start.", &format!("{why}{hint}"), why);
}

/// DCMM's window is open and stays empty: its page has asked for nothing. It
/// has no button to close it then either, as the page draws those.
pub fn nothing_drawn(app: &AppHandle) {
    let why = "nothing came up in DCMM's window within 90 seconds";
    log::error!("{why}");
    let hint = tauri::webview_version().ok().filter(|_| cfg!(windows)).and_then(|version| too_old(&version)).unwrap_or_default();
    offer_report(Some(app), "DCMM's window is open, but nothing is drawn in it.", &format!("You can close it with Alt+F4.{hint}"), why);
}

/// For a web view from before the ones DCMM's page is made for. Somebody who
/// keeps Windows from updating can have one.
fn too_old(version: &str) -> Option<String> {
    let number: u32 = version.split('.').next()?.parse().ok()?;
    (number < OLDEST_VIEW).then(|| format!("\n\nWindows' part that draws the window (Microsoft Edge WebView2 Runtime) is version {version}. DCMM needs {OLDEST_VIEW} or newer. Microsoft offers the newest one for free: {WEB_VIEW_PAGE}"))
}

/// Says something without DCMM's page, and offers the file with the log.
/// `about` goes into the report.
fn offer_report(app: Option<&AppHandle>, headline: &str, more: &str, about: &str) {
    let then = if app.is_some() { "saves a file with its log and opens the page for reports" } else { "opens the page for reports, filled in" };
    let text = format!("{headline}\n\n{more}\n\nDo you want to report this? DCMM then {then}. Your mods and settings are not changed.");
    #[cfg(windows)]
    let wanted = crate::services::windows::ask("Deadlock Custom Mod Manager", &text);
    // There is no message without a window elsewhere: who starts it reads this.
    #[cfg(not(windows))]
    let wanted = {
        eprintln!("{text}");
        false
    };
    if !wanted {
        return;
    }
    let error = Fault { message: about.to_string(), code: "start".into(), at: util::now_unix(), ..Fault::default() };
    let mut problem = Problem { wrote: headline.into(), error: Some(error), ..Problem::default() };
    let Some(app) = app else {
        // So early that nobody knows a folder to write to: the page alone.
        let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" });
        let private = Private::new(home.as_deref().map(Path::new));
        if let Some(error) = &mut problem.error {
            error.message = private.clean(&error.message);
        }
        let about = format!("DCMM {} on {} {}, {}", env!("DCMM_VERSION"), std::env::consts::OS, std::env::consts::ARCH, pc::system());
        if let Err(e) = tauri_plugin_opener::open_url(report::short(&problem, &private.clean(&about), None).link, None::<&str>) {
            log::error!("the page for reports could not be opened: {e}");
        }
        return;
    };
    let (data_dir, log_dir) = match crate::folders(app) {
        Ok(folders) => folders,
        Err(e) => return log::error!("the report cannot be written: {e}"),
    };
    let facts = Facts::gather(app, &data_dir, &log_dir);
    match facts.write(Err("DCMM has no window to work with".into()), &easy_folder(app, &data_dir), false, Some(&problem)) {
        Ok(made) => {
            let shown = app.opener().reveal_item_in_dir(&made.path).and_then(|()| app.opener().open_url(made.short.unwrap_or_default().link, None::<&str>));
            if let Err(e) = shown {
                log::error!("the report could not be shown: {e}");
            }
        }
        Err(e) => log::error!("the report could not be written: {e}"),
    }
}

/// Whether a path names a bundle DCMM wrote: nothing else is shown.
fn is_bundle(path: &Path) -> bool {
    path.is_absolute()
        && path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(Bundle::is_one)
        && path.is_file()
}

/// Shows a bundle that was just written in the file manager.
#[tauri::command]
pub async fn show_bundle(path: String) -> CmdResult<()> {
    let path = PathBuf::from(path);
    if !is_bundle(&path) {
        return Err(CmdError::invalid("that is not a file DCMM made for troubleshooting"));
    }
    show(path).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_old_web_view_is_named_with_where_to_get_a_newer_one() {
        let said = too_old("98.0.1108.62").unwrap();
        assert!(said.contains("is version 98.0.1108.62. DCMM needs 105 or newer") && said.ends_with(WEB_VIEW_PAGE), "{said}");
        for fine in ["105.0.1343.22", "143.0.3650.80", "not found"] {
            assert_eq!(too_old(fine), None, "{fine}");
        }
        let made_for = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../vite.config.ts")).unwrap();
        assert!(made_for.contains(&format!("\"chrome{OLDEST_VIEW}\"")), "the page is made for another one");
    }

    /// The third-party notices name every package at the version that is
    /// built: after dependencies change, `npm run notices` writes them again.
    #[test]
    fn third_party_notices_match_the_lock_file() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let lock = std::fs::read_to_string(root.join("Cargo.lock")).unwrap();
        let locked: std::collections::HashSet<(String, String)> = lock
            .split("[[package]]")
            .filter_map(|block| {
                let field = |key: &str| block.lines().find_map(|l| l.strip_prefix(key)).map(|v| v.trim().trim_matches('"').to_string());
                Some((field("name = ")?, field("version = ")?))
            })
            .collect();
        let notices: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(root.join("src/assets/third-party.json")).unwrap()).unwrap();
        let packages = notices["packages"].as_array().unwrap();
        let texts = notices["texts"].as_array().unwrap().len();
        let rust: Vec<_> = packages.iter().filter(|p| p["kind"] == "rust").collect();
        assert!(rust.len() > 100 && packages.len() > rust.len(), "crates and JavaScript packages are listed");
        for p in &rust {
            let key = (p["name"].as_str().unwrap().to_string(), p["version"].as_str().unwrap().to_string());
            assert!(locked.contains(&key), "{} {} is not in Cargo.lock: run `npm run notices`", key.0, key.1);
        }
        for p in packages {
            assert!(p["texts"].as_array().unwrap().iter().all(|i| (i.as_u64().unwrap() as usize) < texts), "{} points at a text that is not there", p["name"]);
        }
        // Code DCMM carries that has terms of its own.
        let unrar = packages.iter().find(|p| p["name"] == "unrar_sys").expect("unrar_sys is listed");
        let text = notices["texts"][unrar["texts"][0].as_u64().unwrap() as usize].as_str().unwrap();
        assert!(text.contains("UnRAR"), "UnRAR's own license is included");
    }

    #[test]
    fn only_a_bundle_is_shown() {
        let dir = tempfile::tempdir().unwrap();
        let bundle = dir.path().join("dcmm-troubleshooting-2026-12-23_14-00-00.zip");
        assert!(!is_bundle(&bundle), "it does not exist");
        std::fs::write(&bundle, b"zip").unwrap();
        assert!(is_bundle(&bundle));
        let report = dir.path().join("dcmm-report-2026-12-27_14-00-00.zip");
        std::fs::write(&report, b"zip").unwrap();
        assert!(is_bundle(&report));
        let other = dir.path().join("notes.zip");
        std::fs::write(&other, b"zip").unwrap();
        assert!(!is_bundle(&other));
        assert!(!is_bundle(Path::new("dcmm-troubleshooting-x.zip")));
    }
}
