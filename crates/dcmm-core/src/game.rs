//! Paths inside a Deadlock installation.

use crate::error::{Error, Result};
use std::path::{Path, PathBuf};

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
