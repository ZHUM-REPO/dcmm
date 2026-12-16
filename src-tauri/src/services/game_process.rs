//! Is Deadlock running right now? Reads the list of running programs.
//!
//! What DCMM does with the answer is in `hold.rs`. This file depends on
//! nothing else in the app, so the scan can be tried on its own.

use dcmm_core::game;
use std::path::Path;
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

/// The running Deadlock process as `name (pid)`, if there is one.
///
/// A process list that cannot be read counts as "not running": DCMM then
/// behaves the way it does with the setting switched off.
pub fn running_game(game_root: Option<&Path>) -> Option<String> {
    let mut system = match System::new() {
        Ok(system) => system,
        Err(e) => {
            log::warn!("could not read the list of running programs ({e}); assuming Deadlock is closed");
            return None;
        }
    };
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

    let found = system.processes().iter().find_map(|(pid, process)| {
        let name = process.name().to_string_lossy();
        let arguments: Vec<String> = process
            .cmd()
            .iter()
            .map(|argument| argument.to_string_lossy().into_owned())
            .collect();
        game::is_game_process(&name, process.exe(), &arguments, game_root).then(|| format!("{name} ({pid})"))
    });
    log::debug!(
        "looked at {scanned} running program(s): Deadlock is {}",
        match &found {
            Some(process) => format!("running as {process}"),
            None => "not running".to_string(),
        }
    );
    found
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

        // The usual executable is recognised by name, wherever it runs from.
        let named = dir.path().join("elsewhere").join("project8.exe");
        let child = start_idle_program(&named);
        assert!(eventually(|| running_game(None).is_some()), "found by its name");
        stop(child);
        assert!(eventually(|| running_game(None).is_none()));
    }
}
