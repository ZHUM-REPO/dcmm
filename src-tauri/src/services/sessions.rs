//! Watching the running game, to notice when it crashes.
//!
//! Wherever DCMM sees Deadlock running it starts one watch: the setup is
//! noted, and when the game's process is gone the signs of a crash are
//! looked at (see `dcmm_core::sessions`). What is noted is kept on disk, so a
//! game that ends while DCMM is closed is looked at on the next start.

use crate::services::game_process::{self, Running};
use crate::state::{lock, AppState};
use dcmm_core::sessions::{self, End, Session, Sessions};
use dcmm_core::util;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager as _};

/// Sent when a crash is there to be shown.
pub const EVENT_CRASH: &str = "game://crashed";
const LOOK_EVERY: Duration = Duration::from_secs(4);
/// The crash report and Steam's log are finished after the game has ended.
const SETTLE: Duration = Duration::from_secs(4);
/// A start this long ago was not the one that is running now.
const LAUNCH_COUNTS_S: i64 = 180;

#[derive(Default)]
pub struct SessionWatch {
    watching: AtomicBool,
    /// "Stop game" was used: the end that follows is no crash.
    stopped: AtomicBool,
    /// When DCMM last asked Steam to start the game, and with which options.
    launched: Mutex<Option<(i64, Vec<String>)>>,
}

impl SessionWatch {
    /// A password for a server is not written down.
    pub fn launched(&self, options: &[String]) {
        *self.launched.lock().unwrap_or_else(|e| e.into_inner()) = Some((util::now_unix(), dcmm_core::launch::without_password(options)));
    }

    pub fn stopped_by_dcmm(&self) {
        self.stopped.store(true, Ordering::SeqCst);
    }
}

pub fn file(state: &AppState) -> PathBuf {
    state.data_dir.join("store").join("sessions.json")
}

pub fn read(file: &Path) -> Sessions {
    util::read_json(file)
        .unwrap_or_else(|e| {
            log::warn!("the notes about earlier sessions could not be read: {e}");
            None
        })
        .unwrap_or_default()
}

/// Reads the notes, changes them and writes them back, one after the other.
pub fn change(file: &Path, change: impl FnOnce(&mut Sessions)) -> Sessions {
    static TURN: Mutex<()> = Mutex::new(());
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let mut sessions = read(file);
    change(&mut sessions);
    if let Err(e) = util::write_json(file, &sessions) {
        log::warn!("the notes about sessions could not be saved: {e}");
    }
    sessions
}

/// Deadlock was seen running. Starts the watch unless it runs already or is
/// switched off. Takes the manager's lock.
pub fn saw(app: &AppHandle, game: &Running) {
    let state = app.state::<AppState>();
    if !lock(&state.manager).settings().crash_check || state.sessions.watching.swap(true, Ordering::SeqCst) {
        return;
    }
    let (app, game) = (app.clone(), game.clone());
    // A thread of its own: it waits for as long as the game runs.
    std::thread::spawn(move || {
        let state = app.state::<AppState>();
        state.sessions.stopped.store(false, Ordering::SeqCst);
        match note(&state, &game) {
            Some(session) => watch(&app, &session),
            None => state.sessions.watching.store(false, Ordering::SeqCst),
        }
    });
}

/// Writes down how the game is set up as it starts.
fn note(state: &AppState, game: &Running) -> Option<Session> {
    let started = if game.started > 0 { game.started } else { util::now_unix() };
    let mut setup = lock(&state.manager)
        .setup()
        .map_err(|e| log::warn!("the game's setup could not be noted: {e}"))
        .ok()?;
    setup.launch = state
        .sessions
        .launched
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take()
        .filter(|(at, _)| (started - at).abs() <= LAUNCH_COUNTS_S)
        .map(|(_, options)| options);
    log::info!(
        "watching Deadlock ({}) for a crash: {} mod(s) on, mods {}",
        game.pid,
        setup.mods.len(),
        if setup.modded { "loaded" } else { "not loaded" }
    );
    let session = Session { pid: game.pid, started, setup };
    change(&file(state), |s| s.running = Some(session.clone()));
    Some(session)
}

/// Waits for the end of the session and looks at how it ended. Blocks.
fn watch(app: &AppHandle, session: &Session) {
    while game_process::is_alive(session.pid, session.started) {
        std::thread::sleep(LOOK_EVERY);
    }
    let ended = util::now_unix();
    std::thread::sleep(SETTLE);
    let state = app.state::<AppState>();
    judge(app, session, Some(ended));
    state.sessions.watching.store(false, Ordering::SeqCst);
}

/// At DCMM's start: a session noted earlier goes on being watched, or is
/// looked at now if the game was closed in the meantime.
pub fn resume(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let state = app.state::<AppState>();
        let Some(session) = read(&file(&state)).running else { return };
        if state.sessions.watching.swap(true, Ordering::SeqCst) {
            return;
        }
        if game_process::is_alive(session.pid, session.started) {
            log::info!("Deadlock ({}) is still running: watching it on", session.pid);
            watch(&app, &session);
        } else {
            judge(&app, &session, None);
            state.sessions.watching.store(false, Ordering::SeqCst);
        }
    });
}

/// Looks for the signs of a crash and keeps the result. `ended` is `None`
/// when DCMM did not see the end.
fn judge(app: &AppHandle, session: &Session, ended: Option<i64>) {
    let state = app.state::<AppState>();
    let stopped = state.sessions.stopped.swap(false, Ordering::SeqCst);
    let (game, steam) = {
        let mut m = lock(&state.manager);
        (m.game().ok().map(|g| g.root().to_path_buf()), m.game_status().steam_path)
    };
    let dump = game.and_then(|root| sessions::find_dump(&root, session.started));
    let since = util::local_stamp(session.started - 5);
    let exit = steam.and_then(|root| sessions::exit_code_in(Path::new(&root), session.pid, &since));
    // Not seen by DCMM: Steam's log or the report's own time says when.
    let ended = ended
        .or_else(|| exit.as_ref().and_then(|e| util::from_local_stamp(&e.at)))
        .or_else(|| dump.as_ref().and_then(|d| d.metadata().ok()).map(|m| util::mtime_millis(&m) / 1000));
    let end = End {
        seconds: ended.map(|at| (at - session.started).max(0)),
        stopped,
        dump: dump.as_ref().map(|d| d.display().to_string()),
        exit: exit.map(|e| e.code),
    };
    log::info!(
        "Deadlock ({}) ended after {}: exit code {}, crash report {}, {}",
        session.pid,
        end.seconds.map_or("an unknown time".into(), |s| format!("{s} s")),
        end.exit.map_or("unknown".into(), |code| format!("0x{code:X}")),
        end.dump.as_deref().unwrap_or("none"),
        if stopped {
            "closed by DCMM"
        } else if end.is_crash() {
            "a crash"
        } else {
            "an ordinary end"
        }
    );
    let tell = end.is_told();
    let suspects = match &dump {
        Some(dump) if tell && session.setup.modded => lock(&state.manager).crash_suspects(&session.setup, dump),
        _ => Vec::new(),
    };
    let sessions = change(&file(&state), |s| s.end(session, &end, suspects));
    if let Some(report) = sessions.report.as_ref().filter(|_| tell) {
        log::info!(
            "the crash: {} change(s) since the last good session, named by the crash report: {}",
            report.changes.len(),
            report.suspects.iter().map(|m| m.name.as_str()).collect::<Vec<_>>().join(", ")
        );
    }
    if tell {
        if let Err(e) = app.emit(EVENT_CRASH, ()) {
            log::error!("the crash could not be shown: {e}");
        }
    }
}
