//! Playing on a community server: for that time the game looks into the
//! folders with the files of servers ([`crate::server_files`]), with the mods
//! or without them, and afterwards everything is as it was before.

use super::*;

/// Kept while a visit goes on, also when DCMM is closed in between.
#[derive(Debug, Serialize, Deserialize)]
struct Visit {
    /// The game loaded the mods before.
    mods_before: bool,
}

impl Manager {
    fn visit_file(&self) -> PathBuf {
        self.paths.store_dir().join("server-visit.json")
    }

    /// Where DCMM notes which files for servers it knows.
    pub fn server_record(&self) -> PathBuf {
        self.paths.store_dir().join("server-files.json")
    }

    /// The game was made ready for a server, and nobody has ended that yet.
    pub fn is_visiting(&self) -> bool {
        self.visit_file().is_file()
    }

    /// Before the game goes to a server. Returns how many mod files are in place.
    pub fn visit_server(&mut self, with_mods: bool) -> Result<usize> {
        let game = self.game()?;
        if !self.visit_file().is_file() {
            let mods_before = gameinfo::read_status(&game).is_ok_and(|s| s.patched);
            util::write_json(&self.visit_file(), &Visit { mods_before })?;
        }
        let placed = if with_mods { self.deploy()?.deployed } else { 0 };
        gameinfo::ensure_for_server(&game, &self.gameinfo_backup_dir(), with_mods)?;
        self.sync_fonts(&game);
        Ok(placed)
    }

    /// After the visit, or when it did not come to one. Returns whether there was one.
    pub fn end_visit(&mut self) -> Result<bool> {
        let file = self.visit_file();
        if !file.is_file() {
            return Ok(false);
        }
        let visit: Option<Visit> = util::read_json(&file)?;
        // Without the note it is as after "Launch modded", which most people want.
        let mods = visit.is_none_or(|v| v.mods_before) && !self.settings.vanilla_from_steam;
        if mods {
            self.enable_mods()?;
        } else {
            self.disable_mods()?;
        }
        log::info!("the visit to a community server is over, gameinfo.gi is as before ({})", if mods { "with mods" } else { "without mods" });
        Ok(true)
    }

    /// Somebody chose anew what the game loads, so nothing is to be put back.
    pub(super) fn forget_visit(&self) {
        util::discard_file(self.visit_file());
    }
}
