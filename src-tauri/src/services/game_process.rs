//! Is Deadlock running right now? Reads the list of running programs.
//!
//! What DCMM does with the answer is in `hold.rs`. This file depends on
//! nothing else in the app, so the scan can be tried on its own.

use dcmm_core::game;
use std::path::Path;
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

/// Reads the process list and keeps the processes that are the game.
fn scan(game_root: Option<&Path>) -> Result<(System, Vec<(sysinfo::Pid, String)>), String> {
    let mut system = System::new().map_err(|e| e.to_string())?;
    // The program's path tells a renamed game executable apart. Command
    // lines are only needed where the game runs through Wine/Proton; on
    // Windows reading them means reading other programs' memory, so they are
    // left out there.
    let details = ProcessRefreshKind::nothing()
        .without_tasks()
        .with_exe(UpdateKind::OnlyIfNotSet);
    #[cfg(not(windows))]
    let details = details.with_cmd(UpdateKind::OnlyIfNotSet);
    let scanned = system.refresh_processes_specifics(ProcessesToUpdate::All, true, details);

    let found: Vec<(sysinfo::Pid, String)> = system
        .processes()
        .iter()
        .filter_map(|(pid, process)| {
            let name = process.name().to_string_lossy();
            let arguments: Vec<String> = process
                .cmd()
                .iter()
                .map(|argument| argument.to_string_lossy().into_owned())
                .collect();
            game::is_game_process(&name, process.exe(), &arguments, game_root).then(|| (*pid, name.into_owned()))
        })
        .collect();
    log::debug!(
        "looked at {scanned} running program(s): Deadlock is {}",
        match found.first() {
            Some((pid, name)) => format!("running as {name} ({pid})"),
            None => "not running".to_string(),
        }
    );
    Ok((system, found))
}

/// The running game. Shown and logged as `name (pid)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Running {
    pub pid: u32,
    /// When the process started (seconds since 1970).
    pub started: i64,
    name: String,
}

impl std::fmt::Display for Running {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} ({})", self.name, self.pid)
    }
}

/// [`running`] as `name (pid)`.
pub fn running_game(game_root: Option<&Path>) -> Option<String> {
    running(game_root).map(|game| game.to_string())
}

/// Whether the process seen as `game` is still there.
pub fn is_alive(pid: u32, started: i64) -> bool {
    let Ok(mut system) = System::new() else { return false };
    let pid = sysinfo::Pid::from_u32(pid);
    system.refresh_processes_specifics(ProcessesToUpdate::Some(&[pid]), true, ProcessRefreshKind::nothing().without_tasks());
    // Another program can get the number of one that has ended.
    system.process(pid).is_some_and(|p| (p.start_time() as i64 - started).abs() <= 2)
}

/// The running Deadlock process, if there is one.
///
/// A process list that cannot be read counts as "not running": DCMM then
/// behaves the way it does with the setting switched off.
pub fn running(game_root: Option<&Path>) -> Option<Running> {
    match scan(game_root) {
        Ok((system, found)) => found.first().map(|(pid, name)| Running {
            pid: pid.as_u32(),
            started: system.process(*pid).map_or(0, |p| p.start_time() as i64),
            name: name.clone(),
        }),
        Err(e) => {
            log::warn!("could not read the list of running programs ({e}); assuming Deadlock is closed");
            None
        }
    }
}

/// Whether Steam itself is running. A list that cannot be read counts as
/// "yes": the question is only asked when Steam's files say it is at work.
pub fn steam_running() -> bool {
    let Ok(mut system) = System::new() else { return true };
    system.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing().without_tasks());
    system.processes().values().any(|p| {
        let name = p.name().to_string_lossy();
        name.eq_ignore_ascii_case("steam.exe") || name == "steam"
    })
}

/// Closes Deadlock by ending its process(es), the way the task manager
/// does. Returns how many were ended; `Ok(0)` means the game was not running.
pub fn stop_game(game_root: Option<&Path>) -> Result<usize, String> {
    let (system, found) = scan(game_root).map_err(|e| format!("the list of running programs could not be read ({e})"))?;
    let mut ended = 0;
    for (pid, name) in &found {
        match system.process(*pid) {
            Some(process) if process.kill() => {
                log::info!("stop game: ended {name} ({pid})");
                ended += 1;
            }
            _ => log::warn!("stop game: {name} ({pid}) could not be ended"),
        }
    }
    if ended == 0 && !found.is_empty() {
        let system = if cfg!(windows) { "Windows" } else { "The system" };
        return Err(format!("{system} does not let DCMM close Deadlock. That is so when Steam or the game was started as administrator. Close it in the game."));
    }
    Ok(ended)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::process::{Child, Command, Stdio};
    use std::time::{Duration, Instant};

    /// Starts a copy of a harmless system program under another name; it
    /// does nothing for half a minute.
    fn start_idle_program(path: &Path) -> Child {
        let (program, arguments): (PathBuf, &[&str]) = if cfg!(windows) {
            let system = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
            (PathBuf::from(system).join("System32").join("ping.exe"), &["-n", "30", "127.0.0.1"])
        } else {
            (PathBuf::from("/bin/sleep"), &["30"])
        };
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::copy(&program, path).unwrap();
        Command::new(path)
            .args(arguments)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap()
    }

    fn stop(mut child: Child) {
        let _ = child.kill();
        let _ = child.wait();
    }

    /// The process list can lag a moment behind a start.
    fn eventually(mut check: impl FnMut() -> bool) -> bool {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if check() {
                return true;
            }
            if Instant::now() > deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    // One test, so that the pretend game of one case cannot disturb another.
    #[test]
    fn a_running_game_is_found_and_a_closed_one_is_not() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Deadlock");
        assert_eq!(running_game(None), None, "no game runs where the tests run");
        assert_eq!(running_game(Some(&root)), None);

        // A renamed executable is recognised by where it lives.
        let renamed = root.join("game").join("bin").join("win64").join("citadel.exe");
        let child = start_idle_program(&renamed);
        assert!(eventually(|| running_game(Some(&root)).is_some()), "found by its folder");
        let found = running_game(Some(&root)).unwrap();
        assert!(found.starts_with("citadel.exe ("), "{found}");
        assert_eq!(running_game(None), None, "the name alone says nothing here");
        assert_eq!(running_game(Some(dir.path())), None, "another folder is not the game's");
        stop(child);
        assert!(eventually(|| running_game(Some(&root)).is_none()), "gone once it is closed");

        // "Stop game" ends it, and says so when there is nothing to end.
        assert_eq!(stop_game(Some(&root)), Ok(0), "nothing runs: nothing is ended");
        let mut again = start_idle_program(&root.join("game/bin/win64/citadel.exe"));
        assert!(eventually(|| running_game(Some(&root)).is_some()));
        assert_eq!(stop_game(Some(&root)), Ok(1));
        let _ = again.wait();
        assert!(eventually(|| running_game(Some(&root)).is_none()), "closed by stop_game");

        // The usual executable is recognised by name, wherever it runs from.
        let named = dir.path().join("elsewhere").join("project8.exe");
        let child = start_idle_program(&named);
        assert!(eventually(|| running_game(None).is_some()), "found by its name");
        stop(child);
        assert!(eventually(|| running_game(None).is_none()));
    }
}
