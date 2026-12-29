//! Changes to one mod of the library.

use super::*;
use crate::sites;

impl Manager {
    /// Deletes a mod's files and forgets it everywhere.
    pub fn remove_mod(&mut self, id: &str) -> Result<()> {
        let name = self.get_mod(id)?.name.clone();
        if self.search.as_ref().is_some_and(|s| s.mods.iter().any(|m| m.id == id)) {
            return Err(Error::invalid(format!(
                "\"{name}\" is part of the search for the broken mod. Finish or stop the search first."
            )));
        }
        self.files_ready()?;
        // The files only go aside until the library has forgotten the mod: when
        // that cannot be saved, or a file is in use, the mod stays as it was.
        let folder = self.paths.mod_dir(id);
        let aside = self.move_aside(&folder, None, false)?;
        self.mods.retain(|m| m.id != id);
        self.index_cache.remove(id);
        self.health.forget(id);
        for profile in &mut self.profiles.profiles {
            profile.remove(id);
        }
        if let Err(e) = self.save_library() {
            if let Some(aside) = &aside {
                self.move_back(aside, &folder);
            }
            return Err(e);
        }
        if let Some(aside) = &aside {
            self.clear_replaced(aside);
        }
        self.save_profiles()?;
        if self.fixes.choices.remove(id).is_some() {
            self.save_fixes()?;
        }
        log::info!("removed mod \"{name}\" ({id})");
        Ok(())
    }

    /// Removes every installed mod. Returns how many were removed.
    pub fn clear_all(&mut self) -> Result<usize> {
        let ids: Vec<String> = self.mods.iter().map(|m| m.id.clone()).collect();
        log::info!("removing all {} installed mod(s)", ids.len());
        for id in &ids {
            self.remove_mod(id)?;
        }
        Ok(ids.len())
    }

    pub fn patch_mod(&mut self, id: &str, patch: ModPatch) -> Result<InstalledMod> {
        let m = self.get_mod_mut(id)?;
        // Remember what the user chose by hand, so an update does not undo it.
        if let Some(name) = patch.name {
            let name = name.trim();
            if name.is_empty() {
                return Err(Error::invalid("the name cannot be empty"));
            }
            let name: String = name.chars().take(120).collect();
            if name != m.name {
                m.name = name;
                m.name_edited = true;
            }
        }
        if let Some(hero) = patch.hero {
            let hero = hero.trim();
            let hero = (!hero.is_empty()).then(|| hero.to_string());
            if hero != m.hero {
                m.hero = hero;
                m.hero_edited = true;
            }
        }
        if let Some(notes) = patch.notes {
            let notes = notes.trim();
            m.notes = (!notes.is_empty()).then(|| notes.chars().take(2000).collect());
        }
        let updated = m.clone();
        self.save_library()?;
        log::info!(
            "mod {id} edited: name \"{}\", hero {}, notes {}",
            updated.name,
            updated.hero.as_deref().unwrap_or("none"),
            if updated.notes.is_some() { "set" } else { "empty" }
        );
        Ok(updated)
    }

    /// Chooses which VPKs of a multi-file mod are deployed.
    /// Sets which of a mod's VPKs are used, all at once: one entry per file,
    /// at least one of them on (the file picker after a download).
    pub fn set_units(&mut self, id: &str, enabled: &[bool]) -> Result<InstalledMod> {
        let m = self.get_mod_mut(id)?;
        let count = m.units.len();
        if enabled.len() != count {
            return Err(Error::invalid(format!(
                "mod has {count} file(s), the choice names {}",
                enabled.len()
            )));
        }
        if !enabled.iter().any(|on| *on) {
            return Err(Error::invalid(
                "at least one file must stay selected; disable the mod instead",
            ));
        }
        for (unit, on) in m.units.iter_mut().zip(enabled) {
            unit.enabled = *on;
        }
        let updated = m.clone();
        self.save_library()?;
        log::info!(
            "mod \"{}\" ({id}): {} of {count} file(s) in use",
            updated.name,
            enabled.iter().filter(|on| **on).count()
        );
        Ok(updated)
    }

    /// Marks mods as NSFW whose pages say so now. A mark never goes by itself:
    /// a picture that was hidden stays hidden.
    pub fn mark_nsfw(&mut self, ids: &[String]) -> Result<usize> {
        let mut marked = 0;
        for m in self.mods.iter_mut().filter(|m| !m.nsfw && ids.contains(&m.id)) {
            log::info!("mod \"{}\" ({}) is marked as NSFW on its page", m.name, m.id);
            m.nsfw = true;
            marked += 1;
        }
        if marked > 0 {
            self.save_library()?;
        }
        Ok(marked)
    }

    /// Notes what the mod's page says it needs.
    pub fn set_requires(&mut self, id: &str, requires: Vec<NeededMod>) -> Result<()> {
        let m = self.get_mod_mut(id)?;
        if m.requires == requires {
            return Ok(());
        }
        log::info!("mod \"{}\" ({id}) needs {}", m.name, if requires.is_empty() { "nothing any more".to_string() } else { requires.iter().map(|r| format!("\"{}\" ({} {})", r.name, r.model, r.item_id)).collect::<Vec<_>>().join(", ") });
        m.requires = requires;
        self.save_library()
    }

    /// Uses exactly these VPKs of a mod from another site: each is named by
    /// the site's file and the path in it. As long as none of them is there,
    /// because the file is still on its way, everything stays.
    pub fn use_vpks(&mut self, id: &str, wanted: &[(String, String)]) -> Result<InstalledMod> {
        let m = self.get_mod(id)?;
        let enabled: Vec<bool> = m.units.iter().map(|u| wanted.iter().any(|(file, path)| sites::is_at(m, u, file, path))).collect();
        if !enabled.contains(&true) {
            log::warn!("\"{}\": none of the {} chosen VPK(s) is in it", m.name, wanted.len());
            return Ok(m.clone());
        }
        self.set_units(id, &enabled)
    }

    /// Moves VPK `from` of a mod to position `to` in the mod's own order. A
    /// VPK higher in the list is placed earlier, so it wins where two VPKs
    /// of the mod change the same file.
    pub fn move_unit(&mut self, id: &str, from: usize, to: usize) -> Result<InstalledMod> {
        // The file index lists the VPKs in the same order; it moves along.
        let index = self.index(id).ok().cloned();
        let m = self.get_mod_mut(id)?;
        let count = m.units.len();
        if from >= count || to >= count {
            return Err(Error::invalid(format!(
                "mod has {count} file(s), there is no file #{}",
                from.max(to) + 1
            )));
        }
        if from == to {
            return Ok(m.clone());
        }
        let unit = m.units.remove(from);
        m.units.insert(to, unit);
        let updated = m.clone();
        self.save_library()?;
        let index = index.filter(|index| index.units.len() == count).map(|mut index| {
            let entries = index.units.remove(from);
            index.units.insert(to, entries);
            index
        });
        self.keep_index(id, index);
        log::info!(
            "mod \"{}\" ({id}): file #{} moved to #{} ({})",
            updated.name,
            from + 1,
            to + 1,
            updated.units[to].label
        );
        Ok(updated)
    }

    pub fn set_unit_enabled(&mut self, id: &str, unit: usize, enabled: bool) -> Result<InstalledMod> {
        let m = self.get_mod_mut(id)?;
        let count = m.units.len();
        if unit >= count {
            return Err(Error::invalid(format!(
                "mod has {count} file(s), there is no file #{}",
                unit + 1
            )));
        }
        let leaves_none = !enabled
            && m.units
                .iter()
                .enumerate()
                .all(|(i, u)| i == unit || !u.enabled);
        if leaves_none {
            return Err(Error::invalid(
                "at least one file must stay selected; disable the mod instead",
            ));
        }
        m.units[unit].enabled = enabled;
        let updated = m.clone();
        self.save_library()?;
        log::info!(
            "mod \"{}\" ({id}): file #{} switched {}",
            updated.name,
            unit + 1,
            if enabled { "on" } else { "off" }
        );
        Ok(updated)
    }

    /// Records (or clears) an available update for a mod. A file whose
    /// update the user skipped is not recorded; a newer one is.
    pub fn set_update(&mut self, id: &str, update: Option<UpdateInfo>) -> Result<()> {
        match self.get_mod(id)?.files.first().map(|f| f.key.clone()) {
            Some(key) => self.set_file_updates(id, vec![(key, update)]),
            // A mod from disk has no page to update from.
            None => Ok(()),
        }
    }

    /// Records (or clears) the newer upload found for files of a mod, each
    /// named by its key. A file whose update the user skipped is not marked
    /// again; a newer one is.
    pub fn set_file_updates(&mut self, id: &str, updates: Vec<(String, Option<UpdateInfo>)>) -> Result<()> {
        let m = self.get_mod_mut(id)?;
        for (key, update) in updates {
            let Some(file) = m.files.iter_mut().find(|f| f.key == key) else { continue };
            let skipped = update.as_ref().is_some_and(|u| file.skipped_update == Some(u.file_id));
            log::debug!(
                "mod {id}, file {}: {}",
                file.file_name,
                match (&update, skipped) {
                    (Some(u), true) => format!("the update to {} was skipped", u.file_name),
                    (Some(_), false) => "an update is available".to_string(),
                    (None, _) => "no update pending".to_string(),
                }
            );
            file.update = if skipped { None } else { update };
        }
        m.sync_files();
        self.save_library()
    }

    /// Skips a mod's pending updates (of every file that has one): they are
    /// not offered again until the author publishes newer files.
    pub fn skip_update(&mut self, id: &str) -> Result<()> {
        let m = self.get_mod_mut(id)?;
        let mut skipped: Vec<String> = Vec::new();
        for file in &mut m.files {
            if let Some(update) = file.update.take() {
                file.skipped_update = Some(update.file_id);
                skipped.push(update.file_name);
            }
        }
        if skipped.is_empty() {
            return Err(Error::invalid(format!("\"{}\" has no update to skip", m.name)));
        }
        m.sync_files();
        log::info!("mod \"{}\" ({id}): the update to {} is skipped", m.name, skipped.join(", "));
        self.save_library()
    }

    /// Puts one of a mod's files in use: its VPKs are switched on (of ones
    /// that are alternatives of each other, the first; a choice made among
    /// them before stays), and VPKs of the mod's other files that change the
    /// same game files are switched off, the way choosing a skin does.
    pub fn use_file(&mut self, id: &str, key: &str) -> Result<InstalledMod> {
        let m = self.get_mod(id)?.clone();
        let file = m.file(key).ok_or_else(|| Error::invalid(format!("\"{}\" has no file {key}", m.name)))?.clone();
        let mine = m.units_of(key);
        let index = self.index(id)?.clone();
        if mine.is_empty() || index.units.len() != m.units.len() {
            return Err(Error::invalid(format!("the VPKs of {} cannot be read", file.file_name)));
        }
        let mut enabled: Vec<bool> = m.units.iter().map(|u| u.enabled).collect();
        if !mine.iter().any(|i| enabled[*i]) {
            let mut taken: HashSet<&str> = HashSet::new();
            for i in &mine {
                if index.units[*i].iter().any(|e| taken.contains(e.0.as_str())) {
                    continue;
                }
                enabled[*i] = true;
                taken.extend(index.units[*i].iter().map(|e| e.0.as_str()));
            }
        }
        let in_use: HashSet<&str> = mine
            .iter()
            .filter(|i| enabled[**i])
            .flat_map(|i| index.units[*i].iter().map(|e| e.0.as_str()))
            .collect();
        let mut off: Vec<String> = Vec::new();
        for (i, unit) in m.units.iter().enumerate() {
            if !mine.contains(&i) && enabled[i] && index.units[i].iter().any(|e| in_use.contains(e.0.as_str())) {
                enabled[i] = false;
                off.push(unit.label.clone());
            }
        }
        let m = self.get_mod_mut(id)?;
        for (unit, on) in m.units.iter_mut().zip(&enabled) {
            unit.enabled = *on;
        }
        let updated = m.clone();
        self.save_library()?;
        log::info!(
            "mod \"{}\" ({id}): file {} is in use now{}",
            updated.name,
            file.file_name,
            if off.is_empty() { String::new() } else { format!("; switched off: {}", off.join(", ")) }
        );
        Ok(updated)
    }

    /// Says which GameBanana file each VPK of a mod came with: `files` are
    /// the page's files the mod holds and `parts` names, VPK by VPK, the key
    /// of its file (a library exported by DCMM and imported again). Refused
    /// unless every VPK names a listed file, every file has a VPK, and no
    /// other mod holds one of the files.
    pub fn restore_files(&mut self, id: &str, files: Vec<ModFile>, parts: Vec<String>) -> Result<InstalledMod> {
        let m = self.get_mod(id)?;
        if !matches!(m.source, ModSource::GameBanana { .. }) {
            return Err(Error::invalid("only a GameBanana mod has files"));
        }
        let keys: Vec<&str> = files.iter().map(|f| f.key.as_str()).collect();
        let unique = keys.iter().collect::<HashSet<_>>().len() == keys.len();
        let ids: Vec<u64> = files.iter().map(|f| f.file_id).filter(|i| *i != 0).collect();
        let unique_ids = ids.iter().collect::<HashSet<_>>().len() == ids.len();
        if parts.len() != m.units.len()
            || files.is_empty()
            || !unique
            || !unique_ids
            || parts.iter().any(|p| !keys.contains(&p.as_str()))
            || keys.iter().any(|k| !parts.iter().any(|p| p == k))
        {
            return Err(Error::invalid("the files and the VPKs do not fit together"));
        }
        if let Some(other) = self.mods.iter().find(|x| x.id != id && ids.iter().any(|i| x.file_by_id(*i).is_some())) {
            return Err(Error::invalid(format!("\"{}\" already holds one of these files", other.name)));
        }
        let now = util::now_unix();
        let m = self.get_mod_mut(id)?;
        m.files = files.into_iter().map(|f| ModFile { installed_at: now, update: None, skipped_update: None, ..f }).collect();
        for (unit, part) in m.units.iter_mut().zip(parts) {
            unit.part = Some(part);
        }
        m.sync_files();
        let updated = m.clone();
        self.save_library()?;
        log::info!("mod \"{}\" ({id}): {} file(s) of its page told apart", updated.name, updated.files.len());
        Ok(updated)
    }

    /// Takes one of a mod's files out of use (its VPKs are switched off).
    /// Another file must stay in use; otherwise the mod is switched off
    /// instead.
    pub fn rest_file(&mut self, id: &str, key: &str) -> Result<InstalledMod> {
        let m = self.get_mod_mut(id)?;
        if !m.files.iter().any(|f| f.key == key) {
            return Err(Error::invalid(format!("\"{}\" has no file {key}", m.name)));
        }
        let stays = m.units.iter().any(|u| u.enabled && u.part.as_deref() != Some(key));
        if !stays {
            return Err(Error::invalid("at least one file must stay in use; disable the mod instead"));
        }
        for unit in m.units.iter_mut().filter(|u| u.part.as_deref() == Some(key)) {
            unit.enabled = false;
        }
        let updated = m.clone();
        self.save_library()?;
        log::info!("mod \"{}\" ({id}): file {key} is out of use", updated.name);
        Ok(updated)
    }

    /// Removes one of a mod's files with its VPKs. The mod's only file
    /// cannot be removed: remove the mod instead.
    pub fn remove_file(&mut self, id: &str, key: &str) -> Result<InstalledMod> {
        let m = self.get_mod(id)?.clone();
        let file = m.file(key).ok_or_else(|| Error::invalid(format!("\"{}\" has no file {key}", m.name)))?.clone();
        let gone = m.units_of(key);
        if m.files.len() < 2 || gone.len() == m.units.len() {
            return Err(Error::invalid("this is the mod's only file; remove the mod instead"));
        }
        let dir = self.paths.mod_dir(id);
        let index = self.index(id).ok().cloned().filter(|i| i.units.len() == m.units.len());
        let vpks: Vec<PathBuf> = gone.iter().flat_map(|i| std::iter::once(&m.units[*i].file).chain(&m.units[*i].chunks)).map(|name| dir.join(name)).collect();
        let keep = |i: usize| !gone.contains(&i);
        let reduced = index.map(|index| ModIndex { units: index.units.into_iter().enumerate().filter(|(i, _)| keep(*i)).map(|(_, e)| e).collect() });
        let m = self.get_mod_mut(id)?;
        let mut position = 0;
        m.units.retain(|_| {
            position += 1;
            keep(position - 1)
        });
        m.files.retain(|f| f.key != key);
        if !m.units.iter().any(|u| u.enabled) {
            // The file in use was removed: the first one left takes over.
            m.units[0].enabled = true;
        }
        m.size = m.units.iter().map(|u| u.size).sum();
        m.updated_at = util::now_unix();
        if let Some(index) = &reduced {
            m.has_variants = index.units_overlap();
        }
        m.sync_files();
        let updated = m.clone();
        self.save_library()?;
        // Nothing needs them any more. One that is in use stays behind, until
        // the mod is updated or removed.
        vpks.iter().for_each(util::discard_file);
        self.keep_index(id, reduced);
        self.health.forget(id);
        log::info!("mod \"{}\" ({id}): file {} removed with {} VPK(s)", updated.name, file.file_name, gone.len());
        Ok(updated)
    }

    /// Attaches a GameBanana page to a mod that was added from a file. The
    /// files stay as they are; the mod gets the page's name, picture and
    /// description and takes part in update checks from then on.
    pub fn link_mod(&mut self, id: &str, link: LinkRequest) -> Result<InstalledMod> {
        let ModSource::GameBanana { item_id, file_id, .. } = &link.source else {
            return Err(Error::invalid("a link needs a GameBanana page"));
        };
        let (item_id, file_id) = (*item_id, *file_id);
        let current = self.get_mod(id)?;
        let was_local = matches!(current.source, ModSource::Local { .. });
        if !was_local && current.link_kind.is_none() {
            return Err(Error::invalid(format!(
                "\"{}\" was installed from GameBanana by DCMM and already has its page",
                current.name
            )));
        }
        // The same GameBanana file twice would confuse updates. (Another file
        // of the same page is fine: the caller merges the two entries.)
        if file_id != 0 {
            if let Some(other) = self.mods.iter().find(|m| m.id != id && m.file_by_id(file_id).is_some()) {
                return Err(Error::invalid(format!(
                    "this GameBanana file is already installed as \"{}\"",
                    other.name
                )));
            }
        }
        let m = self.get_mod_mut(id)?;
        if let ModSource::Local { original_path } = &m.source {
            m.local_origin = Some(original_path.clone());
        }
        let meta = link.meta;
        let name = meta.name.trim();
        if !m.name_edited && !name.is_empty() {
            m.name = name.chars().take(120).collect();
        }
        if !m.hero_edited {
            if let Some(hero) = meta.hero.filter(|h| !h.trim().is_empty()) {
                m.hero = Some(hero);
            }
        }
        m.author = meta.author;
        m.category = meta.category;
        m.thumbnail = meta.thumbnail;
        m.images = meta.images;
        m.description = meta.description;
        m.version = meta.version;
        m.nsfw = meta.nsfw;
        m.requires = meta.requires.unwrap_or_default();
        m.source = link.source;
        m.link_kind = Some(link.kind);
        m.update = None;
        m.skipped_update = None;
        m.files.clear();
        m.sync_files();
        let updated = m.clone();
        self.save_library()?;
        log::info!(
            "mod \"{}\" ({id}) linked to GameBanana item {item_id}, file {} ({:?})",
            updated.name,
            if file_id == 0 { "unknown".to_string() } else { file_id.to_string() },
            link.kind
        );
        Ok(updated)
    }

    /// Undoes [`Manager::link_mod`]: the mod is a plain local file again,
    /// described the way a fresh import of that file would be (a name or
    /// hero the user chose stays).
    pub fn unlink_mod(&mut self, id: &str) -> Result<InstalledMod> {
        let detected_hero = {
            let index = self.index(id)?;
            let paths: Vec<String> = index.units.iter().flatten().map(|e| e.0.clone()).collect();
            self.heroes.detect(paths.iter().map(String::as_str))
        };
        let m = self.get_mod_mut(id)?;
        let origin = match (m.link_kind, m.local_origin.take()) {
            (Some(_), Some(origin)) => origin,
            (_, origin) => {
                m.local_origin = origin;
                return Err(Error::invalid(format!(
                    "\"{}\" was not linked to GameBanana by hand",
                    m.name
                )));
            }
        };
        if !m.name_edited {
            // The file's own name, as on import.
            let file = origin.rsplit(['/', '\\']).next().unwrap_or(&origin);
            m.name = suggested_name(Path::new(file));
        }
        if !m.hero_edited {
            m.hero = detected_hero;
        }
        m.source = ModSource::Local { original_path: origin };
        m.link_kind = None;
        m.update = None;
        m.sync_files();
        // What the page said about the mod goes with the page.
        m.author = None;
        m.category = None;
        m.thumbnail = None;
        m.images = Vec::new();
        m.description = None;
        m.version = None;
        m.nsfw = false;
        m.requires = Vec::new();
        let updated = m.clone();
        self.save_library()?;
        log::info!("mod \"{}\" ({id}) unlinked from GameBanana", updated.name);
        Ok(updated)
    }
}
