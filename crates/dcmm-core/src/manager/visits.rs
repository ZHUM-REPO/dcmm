//! Playing on a community server: for that time the game looks into the
//! folders with the files of servers ([`crate::server_files`]), with the mods
//! or without them, and afterwards everything is as it was before.

use super::*;
use crate::server_card::CardFile;
use crate::server_files::State;
use crate::server_mods::ServerMods;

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

    /// Works with the record of the small mods that servers' cards bring.
    fn with_server_mods<T>(&self, work: impl FnOnce(&mut ServerMods) -> Result<T>) -> Result<T> {
        let path = self.paths.store_dir().join("server-mods.json");
        let before = ServerMods::load(&path);
        let mut mods = before.clone();
        let result = work(&mut mods);
        // What it says about the files in the game's folder is right whatever came of the work.
        if mods != before {
            mods.save(&path)?;
        }
        result
    }

    /// Which of the files in a server's card somebody said yes to, and
    /// whether the game has those already.
    pub fn server_mods(&mut self, card: &str, files: &[CardFile]) -> Result<(Vec<State>, bool)> {
        let game = self.game()?;
        self.with_server_mods(|mods| Ok((files.iter().map(|f| mods.state(card, f)).collect(), mods.are_placed(&game, card, files))))
    }

    /// Somebody said yes to these files of a server's card.
    pub fn agree_to_server_mods(&mut self, card: &str, files: &[CardFile]) -> Result<()> {
        self.with_server_mods(|mods| {
            mods.agree(card, files);
            Ok(())
        })
    }

    /// A server left the list. Its files leave the game's folder when that is
    /// closed. Returns whether it had some.
    pub fn forget_server(&mut self, card: &str) -> Result<bool> {
        self.with_server_mods(|mods| Ok(mods.forget(card)))
    }

    /// Takes away the small mods of all servers. Returns how many there were.
    pub fn forget_server_mods(&mut self) -> Result<usize> {
        let game = self.game()?;
        self.with_server_mods(|mods| {
            mods.put_away(&game)?;
            Ok(mods.forget_all())
        })
    }

    /// Before the game goes to a server. `brings`: the address of its card and
    /// the files in it. Returns how many mod files are in place, and why the
    /// server's own are not, if so: it can be played without them.
    pub fn visit_server(&mut self, with_mods: bool, brings: Option<(&str, &[CardFile])>) -> Result<(usize, Option<String>)> {
        let game = self.game()?;
        if !self.visit_file().is_file() {
            let mods_before = gameinfo::read_status(&game).is_ok_and(|s| s.patched);
            util::write_json(&self.visit_file(), &Visit { mods_before })?;
        }
        let placed = if with_mods { self.deploy()?.deployed } else { 0 };
        gameinfo::ensure_for_server(&game, &self.gameinfo_backup_dir(), with_mods)?;
        self.sync_fonts(&game);
        let (card, files) = brings.unwrap_or_default();
        let laid_out = self.with_server_mods(|mods| mods.lay_out(&game, card, files));
        let trouble = laid_out.inspect_err(|e| log::warn!("the small mods of a server are not all in place: {e}")).err();
        Ok((placed, trouble.map(|e| e.to_string())))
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
    /// What servers brought is taken out of the game's folder.
    pub(super) fn forget_visit(&mut self) {
        util::discard_file(self.visit_file());
        let Ok(game) = self.game() else { return };
        if self.paths.store_dir().join("server-mods.json").is_file() {
            if let Err(e) = self.with_server_mods(|mods| mods.put_away(&game)) {
                log::warn!("the small mods of a server could not be taken away yet: {e}");
            }
        }
    }
}
