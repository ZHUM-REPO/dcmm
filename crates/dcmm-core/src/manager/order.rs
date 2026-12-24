//! Which mods are on, in which order, and the profiles that hold this.

use super::*;

impl Manager {
    /// Marks a mod that was just added switched off because Deadlock is
    /// running; [`Manager::release_held`] switches it on later.
    pub fn mark_held(&mut self, id: &str) -> Result<()> {
        self.get_mod_mut(id)?.held = true;
        self.save_library()
    }

    /// Whether any mod waits for the game to close.
    pub fn has_held(&self) -> bool {
        self.mods.iter().any(|m| m.held)
    }

    /// The user decided about these mods themselves: they no longer wait.
    pub(super) fn forget_held(&mut self, ids: &[&str]) -> Result<()> {
        let mut changed = false;
        for m in self.mods.iter_mut().filter(|m| m.held && ids.contains(&m.id.as_str())) {
            m.held = false;
            changed = true;
        }
        if changed {
            self.save_library()?;
        }
        Ok(())
    }

    /// Switches on, in the active profile, every mod that was held back while
    /// Deadlock was running. Returns their names (empty if none waited).
    pub fn release_held(&mut self) -> Result<Vec<String>> {
        let held: Vec<(String, String)> = self
            .mods
            .iter()
            .filter(|m| m.held)
            .map(|m| (m.id.clone(), m.name.clone()))
            .collect();
        if held.is_empty() {
            return Ok(Vec::new());
        }
        let profile = self.profiles.active_mut();
        for (id, _) in &held {
            profile.set_enabled(id, true);
        }
        for m in self.mods.iter_mut() {
            m.held = false;
        }
        self.save_profiles()?;
        self.save_library()?;
        let names: Vec<String> = held.into_iter().map(|(_, name)| name).collect();
        log::info!(
            "Deadlock is closed: switched on {} held mod(s) in profile \"{}\": {}",
            names.len(),
            self.profiles.active().name,
            names.join(", ")
        );
        Ok(names)
    }

    /// Switches several mods on or off in the active profile. Unknown ids
    /// are an error and nothing is changed.
    pub fn set_many_enabled(&mut self, ids: &[String], enabled: bool) -> Result<()> {
        for id in ids {
            self.get_mod(id)?;
        }
        let profile = self.profiles.active_mut();
        for id in ids {
            profile.set_enabled(id, enabled);
        }
        self.save_profiles()?;
        self.forget_held(&ids.iter().map(String::as_str).collect::<Vec<_>>())?;
        log::info!(
            "{} mod(s) {} in profile \"{}\"",
            ids.len(),
            if enabled { "enabled" } else { "disabled" },
            self.profiles.active().name
        );
        Ok(())
    }

    /// Removes several mods. Unknown ids are an error and nothing is removed.
    pub fn remove_many(&mut self, ids: &[String]) -> Result<usize> {
        for id in ids {
            self.get_mod(id)?;
        }
        log::info!("removing {} selected mod(s)", ids.len());
        for id in ids {
            self.remove_mod(id)?;
        }
        Ok(ids.len())
    }

    pub fn set_enabled(&mut self, id: &str, enabled: bool) -> Result<()> {
        let name = self.get_mod(id)?.name.clone();
        self.profiles.active_mut().set_enabled(id, enabled);
        self.save_profiles()?;
        self.forget_held(&[id])?;
        log::info!(
            "mod \"{name}\" ({id}) {} in profile \"{}\"",
            if enabled { "enabled" } else { "disabled" },
            self.profiles.active().name
        );
        Ok(())
    }

    pub fn set_all_enabled(&mut self, enabled: bool) -> Result<()> {
        for entry in &mut self.profiles.active_mut().entries {
            entry.enabled = enabled;
        }
        self.save_profiles()?;
        let all: Vec<String> = self.mods.iter().map(|m| m.id.clone()).collect();
        self.forget_held(&all.iter().map(String::as_str).collect::<Vec<_>>())?;
        log::info!(
            "all mods {} in profile \"{}\"",
            if enabled { "enabled" } else { "disabled" },
            self.profiles.active().name
        );
        Ok(())
    }

    /// Sets the load order of the active profile (first = highest priority).
    pub fn reorder(&mut self, order: &[String]) -> Result<()> {
        self.profiles.active_mut().reorder(order);
        self.save_profiles()?;
        log::info!(
            "load order of profile \"{}\" changed ({} mod(s))",
            self.profiles.active().name,
            self.profiles.active().entries.len()
        );
        log::debug!("new load order: {order:?}");
        Ok(())
    }

    /// Puts mods at the end of a profile, in the order given and with the
    /// on/off states given (how an imported profile's mods are placed after
    /// the ones it already has). Unknown mods are left out.
    pub fn place_in_profile(&mut self, profile_id: &str, entries: &[(String, bool)]) -> Result<()> {
        let known: Vec<String> = self.mods.iter().map(|m| m.id.clone()).collect();
        let profile = self
            .profiles
            .profiles
            .iter_mut()
            .find(|p| p.id == profile_id)
            .ok_or_else(|| Error::invalid(format!("there is no profile {profile_id}")))?;
        profile.entries.retain(|e| !entries.iter().any(|(id, _)| *id == e.mod_id));
        for (id, enabled) in entries.iter().filter(|(id, _)| known.contains(id)) {
            profile.entries.push(ProfileEntry { mod_id: id.clone(), enabled: *enabled });
        }
        let name = profile.name.clone();
        self.save_profiles()?;
        log::info!("placed {} mod(s) at the end of profile \"{name}\"", entries.len());
        Ok(())
    }

    pub fn create_profile(&mut self, name: &str, copy_from: Option<&str>) -> Result<String> {
        let id = self.profiles.create(name, copy_from)?;
        self.save_profiles()?;
        log::info!("created profile \"{name}\" ({id})");
        Ok(id)
    }

    pub fn rename_profile(&mut self, id: &str, name: &str) -> Result<()> {
        self.profiles.rename(id, name)?;
        self.save_profiles()?;
        log::info!("profile {id} renamed to \"{}\"", name.trim());
        Ok(())
    }

    /// Sets a profile's name and what it is for.
    pub fn edit_profile(&mut self, id: &str, name: &str, description: &str) -> Result<()> {
        self.profiles.rename(id, name)?;
        self.profiles.describe(id, description)?;
        self.save_profiles()?;
        log::info!("profile {id} is now \"{}\"{}", name.trim(), if description.trim().is_empty() { "" } else { ", with a description" });
        Ok(())
    }

    pub fn delete_profile(&mut self, id: &str) -> Result<()> {
        self.not_while_searching()?;
        self.profiles.delete(id)?;
        self.save_profiles()?;
        log::info!("deleted profile {id}");
        Ok(())
    }

    pub fn set_active_profile(&mut self, id: &str) -> Result<()> {
        self.not_while_searching()?;
        self.profiles.set_active(id)?;
        self.save_profiles()?;
        log::info!("active profile is now \"{}\"", self.profiles.active().name);
        Ok(())
    }

    /// Picks the skin used for a hero: enables `mod_id` and disables every
    /// other skin mod for that hero. `None` goes back to the default look.
    pub fn select_hero_skin(&mut self, hero: &str, mod_id: Option<&str>) -> Result<()> {
        let key = hero_key(hero);
        if let Some(id) = mod_id {
            self.get_mod(id)?;
        }
        let skins: Vec<String> = self
            .mods
            .iter()
            .filter(|m| m.is_skin() && m.hero.as_deref().map(hero_key).as_ref() == Some(&key))
            .map(|m| m.id.clone())
            .collect();
        let profile = self.profiles.active_mut();
        for id in &skins {
            profile.set_enabled(id, Some(id.as_str()) == mod_id);
        }
        if let Some(id) = mod_id {
            profile.set_enabled(id, true);
        }
        self.save_profiles()?;
        self.forget_held(&skins.iter().map(String::as_str).collect::<Vec<_>>())?;
        log::info!(
            "skin for {hero}: {} ({} skin mod(s) for this hero)",
            mod_id.unwrap_or("default look"),
            skins.len()
        );
        Ok(())
    }

    /// The skins that are on for the hero of this skin, without itself, in
    /// load order.
    pub(super) fn skins_beside(&self, id: &str) -> Result<Vec<String>> {
        let m = self.get_mod(id)?;
        let Some(key) = m.hero.as_deref().map(hero_key).filter(|_| m.is_skin()) else { return Ok(Vec::new()) };
        Ok(self
            .profiles
            .active()
            .entries
            .iter()
            .filter(|e| e.enabled && e.mod_id != id)
            .filter(|e| self.mods.iter().any(|m| m.id == e.mod_id && m.is_skin() && m.hero.as_deref().map(hero_key).as_ref() == Some(&key)))
            .map(|e| e.mod_id.clone())
            .collect())
    }

    /// What a skin would share with each of its hero's skins that are on.
    /// Empty: none is on, or this is no skin of a hero.
    pub fn skin_overlaps(&mut self, id: &str) -> Result<Vec<Overlap>> {
        let others: Vec<String> = self.skins_beside(id)?.into_iter().filter(|other| !self.mods.iter().any(|m| m.id == *other && self.files_missing(m))).collect();
        for each in others.iter().map(String::as_str).chain([id]) {
            self.index(each)?;
        }
        let files = |id: &str| -> Vec<&IndexEntry> {
            let units: Vec<usize> = self.mods.iter().find(|m| m.id == id).map(|m| m.enabled_units().map(|(i, _)| i).collect()).unwrap_or_default();
            units.iter().filter_map(|u| self.index_cache[id].units.get(*u)).flatten().collect()
        };
        let place = |id: &str| self.profiles.active().position(id).unwrap_or(usize::MAX);
        let mine = files(id);
        Ok(others.iter().map(|other| conflicts::overlap(other, &mine, &files(other), place(other) < place(id))).collect())
    }

    /// Switches a skin on beside the ones its hero has on. `on_top` puts it
    /// right above them in the load order, or right below: the upper one
    /// counts where two change the same file. `None` leaves the order alone.
    pub fn add_skin(&mut self, id: &str, on_top: Option<bool>) -> Result<()> {
        let others = self.skins_beside(id)?;
        let profile = self.profiles.active_mut();
        profile.set_enabled(id, true);
        if let Some(on_top) = on_top {
            let at: Vec<usize> = others.iter().filter_map(|other| profile.position(other)).collect();
            let mine = profile.position(id);
            if let (Some(mine), Some(first), Some(last)) = (mine, at.iter().min().copied(), at.iter().max().copied()) {
                if on_top && mine > first {
                    let entry = profile.entries.remove(mine);
                    profile.entries.insert(first, entry);
                } else if !on_top && mine < last {
                    let entry = profile.entries.remove(mine);
                    profile.entries.insert(last, entry);
                }
            }
        }
        self.save_profiles()?;
        self.forget_held(&[id])?;
        log::info!(
            "skin {id} is on beside {} other(s) of its hero{}",
            others.len(),
            match on_top {
                Some(true) => ", above them",
                Some(false) => ", below them",
                None => "",
            }
        );
        Ok(())
    }
}
