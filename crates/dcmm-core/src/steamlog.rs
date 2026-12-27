//! What Steam is doing between "start Deadlock" and the game's window.
//!
//! In between, Steam can update the game, install what it needs (Windows asks
//! for permission then, and Steam waits up to two minutes for the answer),
//! prepare shaders and synchronize settings. It writes each step down in
//! `logs/console_log.txt`:
//!
//! ```text
//! [2026-12-24 18:53:25] GameAction [AppID 1422450, ActionID 3] : LaunchApp changed task to RunningInstallScript with ""
//! ```
//!
//! Only the launch window uses this. A Steam that words it in another way, or
//! writes nothing, costs that information and nothing else.

use serde::Serialize;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

const FILE: &str = "logs/console_log.txt";
/// More than this is never read at once; a launch writes about 3 KB.
const MOST: u64 = 256 * 1024;

/// A step of Steam's launch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Step {
    /// Looks at the game, or does something DCMM has no word for.
    Checking,
    Updating,
    Shaders,
    /// Runs the game's install script. Windows may ask for permission.
    Installing,
    Syncing,
    /// Steam's window has a question.
    Asking,
    Starting,
    Failed,
}

/// Steam's log from the moment the launch began.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchLog {
    path: PathBuf,
    from: u64,
}

impl LaunchLog {
    /// What the log holds now is older than the launch.
    pub fn now(steam_root: &Path) -> LaunchLog {
        let path = steam_root.join(FILE);
        let from = std::fs::metadata(&path).map_or(0, |m| m.len());
        LaunchLog { path, from }
    }

    /// Steam has noticed that the game was closed.
    pub fn closed(&self, app_id: u32) -> bool {
        let gone = format!("Game process removed: AppID {app_id} ");
        self.text().is_some_and(|text| text.contains(&gone))
    }

    /// The step Steam is at; `None` while it has not written any.
    pub fn step(&self, app_id: u32) -> Option<Step> {
        step_in(&self.text()?, app_id)
    }

    /// What Steam has written since then.
    fn text(&self) -> Option<String> {
        let mut file = File::open(&self.path).ok()?;
        let len = file.metadata().ok()?.len();
        // Steam begins a new file when the old one gets long.
        let from = if len < self.from { 0 } else { self.from };
        file.seek(SeekFrom::Start(from.max(len.saturating_sub(MOST)))).ok()?;
        let mut bytes = Vec::new();
        file.take(MOST).read_to_end(&mut bytes).ok()?;
        Some(String::from_utf8_lossy(&bytes).into_owned())
    }
}

/// The last step of a launch of `app_id` in a piece of the log.
pub(crate) fn step_in(text: &str, app_id: u32) -> Option<Step> {
    let app = format!("[AppID {app_id},");
    let mut now = None;
    let mut before_question = None;
    for line in text.lines() {
        let Some(action) = line.split_once("GameAction ").map(|(_, rest)| rest).filter(|rest| rest.starts_with(&app)) else { continue };
        let Some(said) = action.split_once("LaunchApp ").map(|(_, said)| said.trim()) else { continue };
        if let Some(task) = said.strip_prefix("changed task to ") {
            now = Some(step_of(task.split_whitespace().next().unwrap_or_default()));
        } else if said.starts_with("waiting for user response") {
            before_question = now;
            now = Some(Step::Asking);
        } else if said.starts_with("continues with user response") {
            now = before_question.take().or(Some(Step::Checking));
        } else if said.starts_with("failed") {
            now = Some(Step::Failed);
        }
    }
    now
}

fn step_of(task: &str) -> Step {
    match task {
        "DownloadingDepots" | "DownloadingWorkshop" => Step::Updating,
        "RunningInstallScript" => Step::Installing,
        "SynchronizingCloud" | "SynchronizingStats" | "SynchronizingControllerConfig" => Step::Syncing,
        "SiteLicenseSeatCheckout" | "DelayLaunch" | "CreatingProcess" | "WaitingGameWindow" | "Completed" => Step::Starting,
        "Failed" => Step::Failed,
        other if other.contains("Shader") && other != "CheckShaderDepotManifest" => Step::Shaders,
        _ => Step::Checking,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    const APP: u32 = 1422450;

    fn line(said: &str) -> String {
        format!("[2026-12-24 18:43:54] GameAction [AppID 1422450, ActionID 2] : LaunchApp {said}\r\n")
    }

    #[test]
    fn a_launch_as_steam_writes_it() {
        // From a real launch: an update, then an install script.
        let steps = [
            ("changed task to UpdatingAppInfo with \"\"", Step::Checking),
            ("changed task to CheckShaderDepotManifest with \"\"", Step::Checking),
            ("changed task to DownloadingDepots with \"\"", Step::Updating),
            ("changed task to DownloadingDepots with \"\"", Step::Updating),
            ("changed task to RunningInstallScript with \"\"", Step::Installing),
            ("changed task to SynchronizingCloud with \"\"", Step::Syncing),
            ("changed task to SynchronizingStats with \"\"", Step::Syncing),
            ("changed task to ShowInterstitials with \"\"", Step::Checking),
            ("waiting for user response to ShowInterstitials \"\"", Step::Asking),
            ("continues with user response \"ShowInterstitials\"", Step::Checking),
            ("changed task to DelayLaunch with \"\"", Step::Starting),
            ("changed task to CreatingProcess with \"\"", Step::Starting),
            ("waiting for user response to CreatingProcess \"\"", Step::Asking),
            ("continues with user response \"CreatingProcess\"", Step::Starting),
            ("changed task to WaitingGameWindow with \"\"", Step::Starting),
            ("changed task to Completed with \"\"", Step::Starting),
        ];
        let mut text = String::from("[2026-12-24 18:43:54] ExecuteSteamURL: \"steam://run/1422450\"\r\n");
        assert_eq!(step_in(&text, APP), None);
        for (said, step) in steps {
            text.push_str(&line(said));
            assert_eq!(step_in(&text, APP), Some(step), "{said}");
        }
        assert_eq!(step_in(&text, 570), None, "another game's launch");
        assert_eq!(step_in(&line("failed with AppError_53 with \"\""), APP), Some(Step::Failed));
        assert_eq!(step_in(&line("changed task to ProcessingShaderCache with \"\""), APP), Some(Step::Shaders));
        assert_eq!(step_in(&line("changed task to SomethingNew with \"\""), APP), Some(Step::Checking));
        assert_eq!(step_in("GameAction [AppID 1422450", APP), None);
    }

    #[test]
    fn only_what_was_written_since_the_launch_counts() {
        let tmp = tempfile::tempdir().unwrap();
        assert_eq!(LaunchLog::now(tmp.path()).step(APP), None, "no log at all");
        let path = tmp.path().join(FILE);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, line("changed task to Completed with \"\"")).unwrap();
        let log = LaunchLog::now(tmp.path());
        assert_eq!(log.step(APP), None, "that was the launch before");
        let mut file = std::fs::OpenOptions::new().append(true).open(&path).unwrap();
        file.write_all(line("changed task to RunningInstallScript with \"\"").as_bytes()).unwrap();
        assert_eq!(log.step(APP), Some(Step::Installing));
        // A new, shorter file: all of it is new.
        std::fs::write(&path, line("changed task to UpdatingAppInfo with \"\"").trim_start()).unwrap();
        let later = LaunchLog { path: path.clone(), from: 1 << 20 };
        assert_eq!(later.step(APP), Some(Step::Checking));
    }

    #[test]
    fn the_end_of_a_game_is_noticed() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join(FILE);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let ended = |app: u32| format!("[2026-12-27 16:29:18] Game process removed: AppID {app} \"\"C:\\deadlock.exe\" -console\", ProcID 17808\r\n");
        std::fs::write(&path, ended(APP)).unwrap();
        let log = LaunchLog::now(tmp.path());
        assert!(!log.closed(APP), "that was the game before");
        let mut file = std::fs::OpenOptions::new().append(true).open(&path).unwrap();
        file.write_all(ended(14224501).as_bytes()).unwrap();
        assert!(!log.closed(APP), "another game");
        file.write_all(ended(APP).as_bytes()).unwrap();
        assert!(log.closed(APP));
    }
}
