//! The search for the mod that breaks the game.

use super::*;

impl Manager {
    /// Takes up a search from an earlier run, if everything it needs is
    /// still there.
    pub(super) fn load_search(&mut self) {
        let file = self.paths.search_file();
        let search = util::read_json::<Search>(&file).unwrap_or_else(|e| {
            log::warn!("the search for a broken mod could not be read: {e}");
            None
        });
        let Some(search) = search else { return };
        let whole = search.profile == self.profiles.active && search.mods.iter().all(|m| self.mods.iter().any(|x| x.id == m.id));
        if whole {
            log::info!("the search for a broken mod goes on: {} mod(s), {} answer(s)", search.mods.len(), search.answers.len());
            self.search = Some(search);
        } else {
            log::warn!("the search for a broken mod cannot go on: its mods or its profile are gone");
            let _ = util::remove_file_if_exists(&file);
        }
    }

    pub(crate) fn not_while_searching(&self) -> Result<()> {
        match self.search {
            Some(_) => Err(Error::invalid("Finish or stop the search for the broken mod first.")),
            None => Ok(()),
        }
    }

    pub fn search(&self) -> Option<SearchView> {
        self.search.as_ref().map(SearchView::from)
    }

    /// Begins a search among mods that are on, and sets up its first round.
    pub fn start_search(&mut self, ids: &[String]) -> Result<()> {
        self.not_while_searching()?;
        let profile = self.profiles.active();
        // In load order, whatever order they were ticked in.
        let mods: Vec<sessions::ModMark> = profile
            .entries
            .iter()
            .filter(|e| e.enabled && ids.contains(&e.mod_id))
            .filter_map(|e| self.mods.iter().find(|m| m.id == e.mod_id))
            .map(|m| sessions::ModMark { id: m.id.clone(), name: m.name.clone(), files: String::new() })
            .collect();
        if mods.is_empty() {
            return Err(Error::invalid("Choose at least one mod that is switched on."));
        }
        log::info!("searching for a broken mod among {} in profile \"{}\"", mods.len(), profile.name);
        self.search = Some(Search { profile: profile.id.clone(), mods, answers: Vec::new() });
        self.set_up_round()
    }

    /// Is the problem still there? `false` is returned, and the answer not
    /// counted, when mods of the search were switched by hand in this round:
    /// it is set up again, to be tried once more.
    pub fn answer_search(&mut self, broken: bool) -> Result<bool> {
        let Some(search) = &self.search else {
            return Err(Error::invalid("No search is going on."));
        };
        if !matches!(search.step(), Step::Test(_)) {
            return Err(Error::invalid("The search is over."));
        }
        let on = search.on();
        let profile = self.profiles.active();
        let as_set_up = search.mods.iter().all(|m| profile.is_enabled(&m.id) == on.contains(&m.id.as_str()));
        if !as_set_up {
            log::info!("search: mods were switched by hand, the round is set up again");
            self.set_up_round()?;
            return Ok(false);
        }
        if let Some(search) = &mut self.search {
            search.answers.push(broken);
            log::info!("search: launch {}: {}", search.answers.len(), if broken { "still broken" } else { "works" });
        }
        self.set_up_round()?;
        Ok(true)
    }

    /// Forgets the last answer and sets its round up again.
    pub fn undo_search(&mut self) -> Result<()> {
        if self.search.as_mut().and_then(|s| s.answers.pop()).is_none() {
            return Err(Error::invalid("There is no answer to take back."));
        }
        log::info!("search: the last answer was taken back");
        self.set_up_round()
    }

    /// Ends the search: every mod of it is on again, as before. With
    /// `keep_off` the ones that were found stay off.
    pub fn end_search(&mut self, keep_off: bool) -> Result<()> {
        let Some(search) = self.search.take() else {
            return Err(Error::invalid("No search is going on."));
        };
        let culprits: Vec<String> = search.culprits().iter().map(|m| m.id.clone()).collect();
        let off: Vec<String> = if keep_off { culprits } else { Vec::new() };
        let on: Vec<String> = search.mods.iter().map(|m| m.id.clone()).filter(|id| !off.contains(id)).collect();
        log::info!("the search for a broken mod ends: {} mod(s) on again, {} off", on.len(), off.len());
        let done = self.set_many_enabled(&on, true).and_then(|()| self.set_many_enabled(&off, false));
        if done.is_err() {
            self.search = Some(search);
            return done;
        }
        util::remove_file_if_exists(&self.paths.search_file())
    }

    /// Switches the mods of the search on and off for the step it is at, and
    /// saves it. Over: they stay as they were in the last round.
    pub(super) fn set_up_round(&mut self) -> Result<()> {
        let Some(search) = &self.search else { return Ok(()) };
        util::write_json(&self.paths.search_file(), search)?;
        if !matches!(search.step(), Step::Test(_)) {
            return Ok(());
        }
        let on: Vec<String> = search.on().into_iter().map(str::to_string).collect();
        let off: Vec<String> = search.mods.iter().map(|m| m.id.clone()).filter(|id| !on.contains(id)).collect();
        self.set_many_enabled(&on, true)?;
        self.set_many_enabled(&off, false)
    }
}
