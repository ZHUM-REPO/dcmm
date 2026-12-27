//! Whether DCMM itself came to its end the way it should.
//!
//! While DCMM runs, a small file says so; it goes when DCMM is closed. One
//! that is still there at the next start tells that DCMM crashed, or hung and
//! was ended by somebody. After Windows was shut down it tells nothing: that is
//! what the session is for.
//!
//! What breaks inside DCMM is written into a second file at once, by the panic
//! hook in `main.rs`, together with the place in the program. DCMM often goes
//! on after that, so the window hears of it, too. A crash of the window's own
//! page (`page.rs`) is written there as well.
//!
//! Both stay until the player has said whether they want to report it.

use crate::state::APP;
use dcmm_core::util;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use tauri::Emitter as _;

/// Something inside DCMM broke just now.
pub const EVENT_BROKE: &str = "app://broke";

const RUNNING: &str = "running.json";
const BROKE: &str = "broke.json";
/// Enough of a trace to see where it came from.
const LONGEST_TRACE: usize = 6000;

/// Written while DCMM runs.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Running {
    version: String,
    started: i64,
    /// The Windows session it runs in; empty when that is not known.
    session: String,
}

/// Written when something in DCMM breaks.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Broke {
    at: i64,
    version: String,
    message: String,
    trace: String,
    /// How often something broke since then.
    times: u32,
    /// It was the page in the window, not DCMM itself.
    page: bool,
}

/// What the player has not been told, or has not answered.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Ending {
    /// Seconds since 1970: when it broke, or when DCMM had been opened.
    pub at: i64,
    pub version: String,
    /// What broke, if DCMM could still write that down.
    pub message: Option<String>,
    /// For a developer.
    pub detail: String,
    /// DCMM went on after it.
    pub went_on: bool,
    /// Only the page in the window crashed, and was loaded again.
    pub page: bool,
}

static FOLDER: OnceLock<PathBuf> = OnceLock::new();
/// The run before this one, when it has no end.
static UNFINISHED: Mutex<Option<Running>> = Mutex::new(None);

/// From here on it is known where to write. Called before anything else that
/// can break.
pub fn known_folder(data_dir: &Path) {
    let _ = FOLDER.set(data_dir.to_path_buf()); // quiet: it is set once, here
}

fn read<T: serde::de::DeserializeOwned>(file: &Path) -> Option<T> {
    let bytes = util::bytes_of(file)?;
    serde_json::from_slice(&bytes).inspect_err(|e| log::warn!("{} could not be understood: {e}", file.display())).ok()
}

/// DCMM is open: looks how the run before ended, and notes this one.
pub fn begin(version: &str) {
    let Some(folder) = FOLDER.get() else { return };
    let session = session();
    if let Some(before) = read::<Running>(&folder.join(RUNNING)) {
        let since = util::local_stamp(before.started);
        if unfinished(&before, &session) {
            log::warn!("DCMM {} was opened at {since} and has no end: it crashed, or was ended from outside", before.version);
            *UNFINISHED.lock().unwrap_or_else(|e| e.into_inner()) = Some(before);
        } else {
            log::info!("DCMM {} was opened at {since} and was still open when Windows was", before.version);
        }
    }
    let now = Running { version: version.to_string(), started: util::now_unix(), session };
    if let Err(e) = util::write_json(&folder.join(RUNNING), &now) {
        log::warn!("a crash of DCMM would not be noticed at the next start: {e}");
    }
}

/// In the same session of Windows only DCMM itself, or somebody, can have
/// ended it.
fn unfinished(before: &Running, session: &str) -> bool {
    !session.is_empty() && before.session == session
}

/// DCMM closes as it should.
pub fn end() {
    if let Some(folder) = FOLDER.get() {
        util::discard_file(folder.join(RUNNING));
        log::info!("DCMM is closed");
    }
}

/// Something broke. Called by the panic hook, in whatever state DCMM is: it
/// takes no lock and does not mind when this fails as well.
pub fn broke(message: &str, trace: &str, version: &str) {
    note(message, trace, version, false);
}

/// The page in the window crashed. It hears of it once it is loaded again.
pub fn page_crashed(why: &str, version: &str) {
    note(&format!("The page in DCMM's window crashed: {why}"), "", version, true);
}

fn note(message: &str, trace: &str, version: &str, page: bool) {
    let Some(folder) = FOLDER.get() else { return };
    let file = folder.join(BROKE);
    // The first one is what the others come from.
    let known = std::fs::read(&file).ok().and_then(|bytes| serde_json::from_slice::<Broke>(&bytes).ok()); // quiet: the log has it already
    let now = noted(known, message, trace, version, util::now_unix(), page);
    let _ = serde_json::to_vec_pretty(&now).map(|bytes| std::fs::write(&file, bytes)); // quiet: the log has it already
    if let Some(app) = APP.get().cloned() {
        // Not from here: this thread may hold what the window needs.
        std::thread::spawn(move || {
            if let Err(e) = app.emit(EVENT_BROKE, ()) {
                log::warn!("the window did not hear that something broke: {e}");
            }
        });
    }
}

fn noted(known: Option<Broke>, message: &str, trace: &str, version: &str, now: i64, page: bool) -> Broke {
    match known {
        Some(known) => Broke { times: known.times + 1, ..known },
        None => Broke {
            at: now,
            version: version.to_string(),
            message: message.to_string(),
            trace: trace.chars().take(LONGEST_TRACE).collect(),
            times: 1,
            page,
        },
    }
}

/// What the player should hear about DCMM itself.
pub fn untold() -> Option<Ending> {
    let broke = FOLDER.get().and_then(|folder| read::<Broke>(&folder.join(BROKE)));
    let unfinished = UNFINISHED.lock().unwrap_or_else(|e| e.into_inner()).clone();
    told_as(broke, unfinished)
}

fn told_as(broke: Option<Broke>, unfinished: Option<Running>) -> Option<Ending> {
    match (broke, unfinished) {
        (Some(broke), before) => {
            let again = if broke.times > 1 { format!("\nIt happened {} times.", broke.times) } else { String::new() };
            // It went on, unless the run it broke in has no end.
            let went_on = before.is_none_or(|before| broke.at < before.started);
            Some(Ending { at: broke.at, version: broke.version, message: Some(broke.message), detail: format!("{}{again}", broke.trace), went_on, page: broke.page })
        }
        (None, Some(before)) => Some(Ending { at: before.started, version: before.version, message: None, detail: String::new(), went_on: false, page: false }),
        (None, None) => None,
    }
}

/// The player has answered: it is not brought up again.
pub fn answered() {
    *UNFINISHED.lock().unwrap_or_else(|e| e.into_inner()) = None;
    if let Some(folder) = FOLDER.get() {
        util::discard_file(folder.join(BROKE));
    }
    log::info!("what is known about the end of an earlier run is answered");
}

/// A name for the time between signing in to Windows and signing out. It is
/// kept in a part of the registry that Windows forgets when somebody signs
/// out, so a portable copy leaves nothing behind either.
#[cfg(windows)]
fn session() -> String {
    use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_OPTION_VOLATILE};
    let place = winreg::RegKey::predef(HKEY_CURRENT_USER).create_subkey_with_options_flags("Software\\DCMM session", REG_OPTION_VOLATILE, KEY_READ | KEY_WRITE);
    let known = place.and_then(|(key, _)| match key.get_value::<String, _>("id") {
        Ok(id) if !id.is_empty() => Ok(id),
        _ => {
            let id = util::new_id("s");
            key.set_value("id", &id).map(|()| id)
        }
    });
    known.unwrap_or_else(|e| {
        log::warn!("the session of Windows is not known, so a crash of DCMM would not be noticed: {e}");
        String::new()
    })
}

/// Linux gives every start of the PC a name.
#[cfg(not(windows))]
fn session() -> String {
    util::text_of(Path::new("/proc/sys/kernel/random/boot_id")).unwrap_or_default().trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn running(session: &str, started: i64) -> Running {
        Running { version: "1.0.0".into(), started, session: session.into() }
    }

    #[test]
    fn only_an_end_in_the_same_session_is_told() {
        assert!(unfinished(&running("s1", 5), "s1"));
        assert!(!unfinished(&running("s1", 5), "s2"), "Windows was shut down meanwhile");
        assert!(!unfinished(&running("", 5), ""), "not known");
        assert_eq!(told_as(None, None), None);
        let told = told_as(None, Some(running("s1", 5))).unwrap();
        assert_eq!((told.at, told.message, told.went_on), (5, None, false));
    }

    #[test]
    fn the_first_that_broke_is_what_is_told() {
        let first = noted(None, "one at a.rs:1", &"x".repeat(9000), "1.27.0", 100, false);
        assert_eq!((first.trace.len(), first.times), (LONGEST_TRACE, 1));
        let again = noted(Some(first), "two at b.rs:2", "y", "1.27.0", 120, true);
        assert_eq!((again.message.as_str(), again.at, again.times, again.page), ("one at a.rs:1", 100, 2, false));
        let page = told_as(Some(noted(None, "the page", "", "1.27.0", 100, true)), None).unwrap();
        assert!(page.page && page.went_on);
        let of = |before: Option<Running>| told_as(Some(again.clone()), before).unwrap();
        assert!(of(None).went_on && of(None).detail.ends_with("It happened 2 times."));
        assert!(!of(Some(running("s1", 90))).went_on, "the run it broke in has no end");
        assert!(of(Some(running("s1", 110))).went_on, "it broke in the run before that one");
    }

    #[test]
    fn a_damaged_note_is_no_note() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(RUNNING);
        assert_eq!(read::<Running>(&file), None);
        std::fs::write(&file, b"{").unwrap();
        assert_eq!(read::<Running>(&file), None);
        std::fs::write(&file, br#"{"started": 7}"#).unwrap();
        assert_eq!(read::<Running>(&file), Some(Running { started: 7, ..Running::default() }));
    }
}
