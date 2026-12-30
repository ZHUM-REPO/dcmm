//! One thread draws DCMM's window and takes everything it says and hears.
//! While that thread is busy with something else, all of DCMM stands still:
//! no button does anything, and nothing crashes, so nothing tells why. What
//! takes time runs elsewhere. Should something hold that thread up all the
//! same, the log says since when, and which command it is.

use std::sync::mpsc;
use std::sync::{Mutex, OnceLock};
use std::thread::ThreadId;
use std::time::{Duration, Instant};
use tauri::ipc::Invoke;
use tauri::{AppHandle, Wry};

/// A command that takes longer than this on the window's thread is noted.
const SLOW: Duration = Duration::from_millis(700);
/// How often the thread is asked whether it still answers.
const LOOK_EVERY: Duration = Duration::from_secs(15);
/// How long it may take to answer. It gets this time twice: on a PC that was
/// asleep the first one is over before the thread could say anything.
const ANSWERS_WITHIN: Duration = Duration::from_secs(5);

/// The command that runs on the window's thread now.
static RUNS: Mutex<Option<String>> = Mutex::new(None);
/// The window's page asks for something as soon as it is there. After so many
/// looks without that, nothing is drawn; an old PC that has just been switched
/// on can take half a minute. (Looks, because a clock goes on while the PC
/// sleeps.)
const LOOKS_FOR_A_PAGE: usize = 6;
/// Which thread that is, once the window has asked for something.
static THREAD: OnceLock<ThreadId> = OnceLock::new();

/// Whether the caller is the thread that draws the window.
pub fn is_here() -> bool {
    THREAD.get().is_some_and(|window| *window == std::thread::current().id())
}

fn now_runs(command: Option<String>) -> Option<String> {
    std::mem::replace(&mut *RUNS.lock().unwrap_or_else(|e| e.into_inner()), command)
}

/// Notes which command the window's thread is in. An `async` command is only
/// handed on there, which takes no time.
pub fn noted(commands: impl Fn(Invoke<Wry>) -> bool + Send + Sync + 'static) -> impl Fn(Invoke<Wry>) -> bool + Send + Sync + 'static {
    move |invoke| {
        let began = Instant::now();
        THREAD.get_or_init(|| std::thread::current().id());
        // A window of the system can let another command in meanwhile.
        let outer = now_runs(Some(invoke.message.command().to_string()));
        let known = commands(invoke);
        let command = now_runs(outer).unwrap_or_default();
        if began.elapsed() > SLOW {
            log::warn!("DCMM's window stood still for {} ms: {command} ran on its thread", began.elapsed().as_millis());
        }
        known
    }
}

fn what_it_does(command: Option<&str>) -> String {
    command.map_or_else(|| "It is in none of DCMM's commands.".into(), |command| format!("It is in the middle of {command}."))
}

/// Looks for as long as DCMM runs whether the window's thread still answers.
pub fn watch(app: &AppHandle) {
    let app = app.clone();
    let mut looks = 0;
    let mut told = None;
    let looking = move || loop {
        std::thread::sleep(LOOK_EVERY);
        looks += 1;
        // Everybody who wants something of the library waits then.
        if let Some((who, since)) = crate::state::busy_since().filter(|busy| told != Some(*busy)) {
            told = Some((who, since));
            log::warn!("the library has been busy for {} s, with {who}", since.elapsed().as_secs());
        }
        if looks == LOOKS_FOR_A_PAGE && THREAD.get().is_none() {
            let app = app.clone();
            std::thread::spawn(move || crate::commands::support::nothing_drawn(&app));
        }
        let (answer, answered) = mpsc::channel();
        let asked = Instant::now();
        // DCMM is being closed when it cannot be asked or never answers.
        if app.run_on_main_thread(move || answer.send(()).unwrap_or_default()).is_err() {
            return;
        }
        if (0..2).any(|_| answered.recv_timeout(ANSWERS_WITHIN).is_ok()) {
            continue;
        }
        let command = RUNS.lock().unwrap_or_else(|e| e.into_inner()).clone();
        log::error!("DCMM's window has not answered for {} s. {}", asked.elapsed().as_secs(), what_it_does(command.as_deref()));
        if answered.recv().is_err() {
            return;
        }
        log::info!("DCMM's window answers again, after {} s", asked.elapsed().as_secs());
    };
    if let Err(e) = std::thread::Builder::new().name("window-watch".into()).spawn(looking) {
        log::warn!("nobody looks whether the window still answers: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// These are done in a moment and wait for nobody. Whatever else a page
    /// can ask for is `async`, or DCMM stands still for as long as it takes.
    const AT_ONCE: &[&str] = &[
        "app_update_status",
        "cancel_launch",
        "cancel_server_files",
        "commons_state",
        "crash_answer",
        "crash_report",
        "crosshair_code",
        "discord_preset_code",
        "discord_preset_read",
        "discord_status",
        "gb_parse_url",
        "link_compare_cancel",
        "list_downloads",
        "own_ending",
        "own_ending_answered",
        "parse_crosshair",
        "player_disconnect",
        "player_get",
        "player_sign_in_cancel",
        "plugin_keep", // what a plugin keeps stays in the order it comes in
        "plugin_kept",
        "server_address",
        "steam_account_cancel",
        "steam_account_state",
        "storage_move_cancel",
        "store_get",
        "store_set", // the same goes for what the window keeps
        "take_links",
        "ui_broken",
    ];

    #[test]
    fn nothing_that_waits_runs_on_the_windows_thread() {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/commands");
        let mut found = Vec::new();
        for entry in std::fs::read_dir(folder).unwrap() {
            let text = std::fs::read_to_string(entry.unwrap().path()).unwrap();
            for part in text.split("#[tauri::command]").skip(1) {
                let head = part.lines().find(|line| line.starts_with("pub ")).unwrap();
                if let Some(rest) = head.strip_prefix("pub fn ") {
                    found.push(rest.split(['(', '<']).next().unwrap().to_string());
                }
            }
        }
        found.sort();
        assert_eq!(found, AT_ONCE, "a new command that is not async: does it wait for a lock, a program, the disk or the network?");
    }

    #[test]
    fn the_command_that_holds_the_window_up_is_named() {
        assert_eq!(what_it_does(None), "It is in none of DCMM's commands.");
        assert_eq!(what_it_does(Some("store_get")), "It is in the middle of store_get.");
    }

    #[test]
    fn a_command_inside_another_one_leaves_the_outer_one_noted() {
        assert_eq!(now_runs(Some("outer".into())), None);
        let outer = now_runs(Some("inner".into()));
        assert_eq!(now_runs(outer).as_deref(), Some("inner"));
        assert_eq!(now_runs(None).as_deref(), Some("outer"));
    }
}
