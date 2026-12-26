//! Where the game is, and its `gameinfo.gi`.

use super::*;

impl Manager {
    /// The game install to work on: the manual folder if one is set,
    /// otherwise whatever Steam detection finds (cached after the first call).
    pub fn game(&mut self) -> Result<GamePaths> {
        if let Some(path) = &self.settings.game_path {
            return GamePaths::new(path);
        }
        if !self.detect_attempted {
            self.redetect();
        }
        self.detected
            .as_ref()
            .map(|d| d.game.clone())
            .ok_or(Error::GameNotFound)
    }

    /// Runs Steam detection again (e.g. after the user installed the game),
    /// looking at a Steam folder chosen by hand first.
    pub fn redetect(&mut self) -> Option<GamePaths> {
        self.detect_attempted = true;
        let custom = self.settings.steam_path.clone().map(PathBuf::from);
        self.detected = steam::detect_deadlock_with(custom.as_deref());
        self.detected.as_ref().map(|d| d.game.clone())
    }

    /// The Steam folder in use: chosen by hand, else the one the game was
    /// found through.
    pub fn steam_root(&self) -> Option<PathBuf> {
        if let Some(path) = &self.settings.steam_path {
            return Some(PathBuf::from(path));
        }
        self.detected.as_ref().map(|d| d.steam_root.clone())
    }

    /// The Steam folder to show: [`Manager::steam_root`], else the first
    /// Steam installation found on this computer.
    pub(super) fn steam_shown(&self) -> Option<String> {
        self.steam_root()
            .or_else(|| steam::candidate_steam_roots().into_iter().next())
            .map(|p| p.display().to_string())
    }

    pub fn game_status(&mut self) -> GameStatus {
        let manual = self.settings.game_path.is_some();
        match self.game() {
            Ok(game) => {
                let (gameinfo, problem) = match gameinfo::read_status(&game) {
                    Ok(status) => (Some(status), None),
                    Err(e) => {
                        log::warn!("gameinfo.gi could not be inspected: {e}");
                        (None, Some(e.to_string()))
                    }
                };
                GameStatus {
                    found: true,
                    path: Some(game.root().display().to_string()),
                    manual,
                    steam_path: self.steam_shown(),
                    steam_manual: self.settings.steam_path.is_some(),
                    addons_path: Some(game.addons().display().to_string()),
                    gameinfo,
                    problem,
                }
            }
            Err(e) => GameStatus {
                found: false,
                path: self.settings.game_path.clone(),
                manual,
                steam_path: self.steam_shown(),
                steam_manual: self.settings.steam_path.is_some(),
                addons_path: None,
                gameinfo: None,
                // Every place that shows this has the way to the folder beside it.
                problem: Some(if matches!(e, Error::GameNotFound) { "Deadlock was not found.".into() } else { format!("{e}.") }),
            },
        }
    }

    pub(crate) fn gameinfo_backup_dir(&self) -> PathBuf {
        self.paths.backups_dir().join("gameinfo")
    }

    /// Patches gameinfo.gi so the game loads the addons folder.
    pub fn enable_mods(&mut self) -> Result<bool> {
        let game = self.game()?;
        let changed = gameinfo::ensure_patched(&game, &self.gameinfo_backup_dir())?;
        self.forget_visit();
        self.sync_fonts(&game);
        Ok(changed)
    }

    /// Restores vanilla search paths (mods stay installed but are not loaded).
    pub fn disable_mods(&mut self) -> Result<bool> {
        let game = self.game()?;
        let changed = gameinfo::ensure_unpatched(&game, &self.gameinfo_backup_dir())?;
        self.forget_visit();
        self.sync_fonts(&game);
        Ok(changed)
    }

    /// What a check of the game's gameinfo.gi finds.
    pub fn gameinfo_check(&mut self) -> Result<Vec<gameinfo::Finding>> {
        let game = self.game()?;
        let findings = gameinfo::check(&game);
        log::info!(
            "gameinfo.gi checked: {}",
            findings.iter().map(|f| format!("{}: {}", f.level, f.message)).collect::<Vec<_>>().join(" | ")
        );
        Ok(findings)
    }

    /// The copies of gameinfo.gi DCMM kept, newest first.
    pub fn gameinfo_backups(&self) -> Vec<gameinfo::Backup> {
        gameinfo::backups(&self.gameinfo_backup_dir())
    }

    /// Keeps a copy of the game's gameinfo.gi now.
    pub fn gameinfo_back_up(&mut self) -> Result<gameinfo::Backup> {
        let game = self.game()?;
        gameinfo::back_up_now(&game, &self.gameinfo_backup_dir())
    }

    /// Puts a kept copy of gameinfo.gi back (the current file is kept first).
    pub fn gameinfo_restore(&mut self, name: &str) -> Result<()> {
        let game = self.game()?;
        gameinfo::restore(&game, &self.gameinfo_backup_dir(), name)?;
        // What came back with it is nobody's change from outside.
        if let Err(e) = self.perf_outside_accept() {
            log::info!("gameinfo.gi: the restored file could not be noted: {e}");
        }
        Ok(())
    }
}
