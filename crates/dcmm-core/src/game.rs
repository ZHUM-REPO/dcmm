//! Paths inside a Deadlock installation, and recognising the running game.

use crate::error::{Error, Result};
use std::path::{Path, PathBuf};

/// File names of the game's own executable. Deadlock has carried its project
/// name for a long time; the second name covers a rename.
pub const GAME_EXECUTABLES: [&str; 2] = ["project8.exe", "deadlock.exe"];

fn normalised(path: &str) -> String {
    path.replace('\\', "/").to_lowercase()
}

fn file_name_of(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

fn is_game_executable(file_name: &str) -> bool {
    GAME_EXECUTABLES.iter().any(|exe| exe.eq_ignore_ascii_case(file_name.trim_matches('"')))
}

/// Decides from one process's details whether it is the running game.
///
/// A process counts when
/// * its name is one of the game's executables, or
/// * its executable lies in the `game` folder of the Deadlock installation
///   (so a renamed executable is still recognised), or
/// * one of its command-line arguments names a game executable. That is how
///   the game shows up under Proton, where the process itself is Wine.
///
/// A program that merely has a file of the game open (an editor showing
/// `gameinfo.gi`) does not count.
pub fn is_game_process(name: &str, exe: Option<&Path>, command_line: &[String], game_root: Option<&Path>) -> bool {
    if is_game_executable(file_name_of(name)) {
        return true;
    }
    if let (Some(exe), Some(root)) = (exe, game_root) {
        let exe = normalised(&exe.to_string_lossy());
        let mut game_dir = normalised(&root.join("game").to_string_lossy());
        if !game_dir.ends_with('/') {
            game_dir.push('/');
        }
        if exe.starts_with(&game_dir) && exe.ends_with(".exe") {
            return true;
        }
    }
    command_line
        .iter()
        .any(|argument| is_game_executable(file_name_of(argument)))
}

/// The folders of DCMM's own beside `addons`: this and a number from 2 on.
/// Not `addons2`, which Deadlock Mod Manager uses.
pub const MORE_ADDONS: &str = "addons_dcmm";

/// A validated Deadlock install folder (the one that contains `game/`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GamePaths {
    root: PathBuf,
}

impl GamePaths {
    /// Accepts the install folder itself or any of `game`, `game/citadel`,
    /// `game/citadel/addons` inside it (people often pick one of those in the
    /// folder dialog) and normalises to the install folder.
    pub fn new(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        let mut candidate = Some(path);
        for _ in 0..4 {
            let Some(dir) = candidate else { break };
            if is_deadlock_root(dir) {
                return Ok(GamePaths {
                    root: dir.to_path_buf(),
                });
            }
            candidate = dir.parent();
        }
        Err(Error::InvalidGamePath(path.display().to_string()))
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn citadel(&self) -> PathBuf {
        self.root.join("game").join("citadel")
    }

    pub fn gameinfo(&self) -> PathBuf {
        self.citadel().join("gameinfo.gi")
    }

    /// The folder DCMM deploys enabled mods into.
    pub fn addons(&self) -> PathBuf {
        self.citadel().join("addons")
    }

    /// The folders that hold enabled mods, in the order the game loads them.
    /// It takes 99 VPKs from each; what does not fit into `addons` goes into
    /// folders of DCMM's own, which are there only while something is in them.
    pub fn addon_folders(&self) -> Vec<PathBuf> {
        let more = (2..=crate::MAX_ADDON_FOLDERS).map(|n| self.citadel().join(format!("{MORE_ADDONS}{n}")));
        std::iter::once(self.addons()).chain(more).collect()
    }

    /// The game's own program, as Windows writes its path.
    pub fn program(&self) -> Option<PathBuf> {
        let bin = self.root.join("game").join("bin").join("win64");
        // The present name first.
        GAME_EXECUTABLES.iter().rev().map(|exe| bin.join(exe)).find(|p| p.is_file()).map(|p| crate::util::real_path(&p))
    }

    pub fn cfg_dir(&self) -> PathBuf {
        self.citadel().join("cfg")
    }

    pub fn autoexec(&self) -> PathBuf {
        self.cfg_dir().join("autoexec.cfg")
    }
}

fn is_deadlock_root(dir: &Path) -> bool {
    dir.join("game")
        .join("citadel")
        .join("gameinfo.gi")
        .is_file()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_running_game_is_recognised_by_name_folder_or_command_line() {
        let root = Path::new(r"C:\Program Files (x86)\Steam\steamapps\common\Deadlock");
        let none: [String; 0] = [];
        // By name, whatever the spelling and wherever it is.
        assert!(is_game_process("project8.exe", None, &none, None));
        assert!(is_game_process("Deadlock.EXE", None, &none, Some(root)));
        // By folder: a renamed executable inside the game's folder.
        let renamed = Path::new(r"c:\program files (x86)\steam\steamapps\common\deadlock\game\bin\win64\citadel.exe");
        assert!(is_game_process("citadel.exe", Some(renamed), &none, Some(root)));
        // Under Proton the process is Wine; the game is in its arguments.
        let proton = vec![
            "/usr/bin/wine64-preloader".to_string(),
            "Z:\\home\\u\\.steam\\steamapps\\common\\Deadlock\\game\\bin\\win64\\project8.exe".to_string(),
            "-novid".to_string(),
        ];
        assert!(is_game_process("wine64-preloader", Some(Path::new("/usr/bin/wine64-preloader")), &proton, None));
    }

    #[test]
    fn other_programs_are_not_the_game() {
        let root = Path::new(r"C:\Games\Deadlock");
        let none: [String; 0] = [];
        assert!(!is_game_process("dcmm.exe", Some(Path::new(r"C:\Users\u\AppData\Local\Programs\DCMM\dcmm.exe")), &none, Some(root)));
        assert!(!is_game_process("steam.exe", Some(Path::new(r"C:\Program Files (x86)\Steam\steam.exe")), &none, Some(root)));
        // An editor that has a file of the game open.
        let editor = vec!["notepad.exe".to_string(), r"C:\Games\Deadlock\game\citadel\gameinfo.gi".to_string()];
        assert!(!is_game_process("notepad.exe", Some(Path::new(r"C:\Windows\notepad.exe")), &editor, Some(root)));
        // A folder that only starts with the same letters.
        assert!(!is_game_process("tool.exe", Some(Path::new(r"C:\Games\Deadlock2\game\tool.exe")), &none, Some(root)));
        // Something in the game's folder that is not a program.
        assert!(!is_game_process("x", Some(Path::new(r"C:\Games\Deadlock\game\citadel\pak01_dir.vpk")), &none, Some(root)));
        assert!(!is_game_process("", None, &none, None));
    }
    use crate::testutil::fake_game;

    #[test]
    fn accepts_root_and_inner_folders() {
        let dir = tempfile::tempdir().unwrap();
        let game = fake_game(dir.path());
        let root = game.root().to_path_buf();
        assert_eq!(GamePaths::new(&root).unwrap().root(), root);
        assert_eq!(GamePaths::new(root.join("game")).unwrap().root(), root);
        assert_eq!(
            GamePaths::new(root.join("game/citadel")).unwrap().root(),
            root
        );
        std::fs::create_dir_all(root.join("game/citadel/addons")).unwrap();
        assert_eq!(
            GamePaths::new(root.join("game/citadel/addons")).unwrap().root(),
            root
        );
    }

    #[test]
    fn rejects_other_folders() {
        let dir = tempfile::tempdir().unwrap();
        let err = GamePaths::new(dir.path()).unwrap_err();
        assert_eq!(err.code(), "invalid_game_path");
    }
}
