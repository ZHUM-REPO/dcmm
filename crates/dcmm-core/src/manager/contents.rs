//! What is in the mods' files, and which of them are gone.

use super::*;
use crate::gamebanana::looks_mature;

impl Manager {
    /// What is packed in each VPK of a mod: path, checksum and size.
    pub fn mod_index(&mut self, id: &str) -> Result<ModIndex> {
        self.index(id).cloned()
    }

    pub(crate) fn index(&mut self, id: &str) -> Result<&ModIndex> {
        if !self.index_cache.contains_key(id) {
            let index = match self.read_index(id) {
                Ok(index) => index,
                Err(e) => {
                    // Asked at every look at the library, so it is said once.
                    if self.index_failed.insert(id.to_string()) {
                        log::warn!("what is in the mod {id} is not known: {e}");
                    }
                    return Err(e);
                }
            };
            self.index_failed.remove(id);
            self.index_cache.insert(id.to_string(), index);
        }
        Ok(&self.index_cache[id])
    }

    fn read_index(&self, id: &str) -> Result<ModIndex> {
        let m = self.get_mod(id)?;
        let dir = self.paths.mod_dir(id);
        let kept = util::read_json::<ModIndex>(&dir.join(INDEX_FILE)).unwrap_or_else(|e| {
            log::warn!("the list of files in the mod {id} is damaged: {e}");
            None
        });
        if let Some(index) = kept.filter(|index| index.units.len() == m.units.len()) {
            return Ok(index);
        }
        // Missing, stale or damaged: made anew from the VPKs themselves.
        log::info!("rebuilding file index for mod {id}");
        util::tidy_temp_files(&dir);
        let mut index = ModIndex::default();
        for unit in &m.units {
            let directory = vpk::read_directory(&dir.join(&unit.file))?;
            index.units.push(directory.entries.iter().map(IndexEntry::from).collect());
        }
        if let Err(e) = util::write_json(&dir.join(INDEX_FILE), &index) {
            log::warn!("the list of files in the mod {id} could not be written: {e}");
        }
        Ok(index)
    }

    /// Notes what is in a mod's VPKs now. Without an index, and when it cannot
    /// be written, it is made from the VPKs the next time it is needed: an old
    /// one would name the wrong files.
    pub(super) fn keep_index(&mut self, id: &str, index: Option<ModIndex>) {
        let path = self.paths.mod_dir(id).join(INDEX_FILE);
        self.forget_index(id);
        let written = index.as_ref().map(|index| util::write_json(&path, index));
        if !matches!(written, Some(Ok(()))) {
            util::discard_file(&path);
        }
        if let Some(Err(e)) = written {
            log::warn!("the list of files in the mod {id} could not be written: {e}");
        }
        if let Some(index) = index {
            self.index_cache.insert(id.to_string(), index);
        }
    }

    pub(crate) fn forget_index(&mut self, id: &str) {
        self.index_cache.remove(id);
        self.index_failed.remove(id);
    }

    /// Lists the files packed inside a mod (at most `limit` per VPK).
    pub fn mod_files(&mut self, id: &str, limit: usize) -> Result<Vec<UnitFiles>> {
        let units: Vec<(String, bool)> = self
            .get_mod(id)?
            .units
            .iter()
            .map(|u| (u.label.clone(), u.enabled))
            .collect();
        let index = self.index(id)?;
        Ok(units
            .into_iter()
            .zip(&index.units)
            .map(|((label, enabled), entries)| {
                let mut files: Vec<(String, u64)> =
                    entries.iter().map(|e| (e.0.clone(), e.2)).collect();
                files.sort();
                let total = files.len();
                files.truncate(limit);
                UnitFiles {
                    label,
                    enabled,
                    total,
                    files,
                }
            })
            .collect())
    }

    /// The maps in the VPKs of a mod that are switched on, by name.
    pub fn mod_maps(&mut self, id: &str) -> Result<Vec<String>> {
        let on: Vec<bool> = self.get_mod(id)?.units.iter().map(|u| u.enabled).collect();
        let index = self.index(id)?;
        let files = on.iter().zip(&index.units).filter(|(on, _)| **on).flat_map(|(_, entries)| entries);
        Ok(crate::maps::names(files.map(|e| e.0.as_str())))
    }

    /// A mod's VPKs with the files a model can be made of. The VPKs of a skin
    /// changed with DCMM belong together and count as one.
    pub fn preview_units(&mut self, id: &str) -> Result<Vec<crate::preview::Unit>> {
        let archives = self.preview_archives(id)?;
        let changes = self.get_mod(id)?.changes_unit();
        let index = self.index(id)?;
        let visual = |path: &str| ["models/", "materials/", "particles/"].iter().any(|folder| path.starts_with(folder));
        let mut units: Vec<crate::preview::Unit> = archives
            .into_iter()
            .zip(&index.units)
            .enumerate()
            .map(|(number, (archive, entries))| crate::preview::Unit { number, archive, files: entries.iter().map(|e| e.0.clone()).filter(|p| visual(p)).collect() })
            .collect();
        if changes.is_some() {
            let files: std::collections::BTreeSet<String> = units.iter().flat_map(|u| u.files.iter().cloned()).collect();
            units.truncate(1);
            if let Some(one) = units.first_mut() {
                one.files = files.into_iter().collect();
            }
        }
        Ok(units)
    }

    pub(super) fn preview_archives(&self, id: &str) -> Result<Vec<crate::preview::Archive>> {
        let dir = self.paths.mod_dir(id);
        let units = &self.get_mod(id)?.units;
        Ok(units.iter().map(|u| crate::preview::Archive { dir: dir.join(&u.file), chunks: u.chunks.iter().map(|c| dir.join(c)).collect(), game: false }).collect())
    }

    /// The VPKs a mod is shown with, the first one wins: the one looked at,
    /// then the others that are on. One that is off is shown in place of
    /// those that bring the same model, as if it had been chosen instead.
    /// `plain` leaves out what DCMM changed, to show what is underneath.
    pub(super) fn shown_units(&mut self, id: &str, unit: usize, plain: bool) -> Result<Vec<usize>> {
        let m = self.get_mod(id)?.clone();
        if let Some(changes) = m.changes_unit() {
            return Ok((0..m.units.len()).filter(|i| m.units[*i].enabled && !(plain && *i == changes)).collect());
        }
        let chosen = m.units.get(unit).ok_or_else(|| Error::invalid("this mod has no such VPK"))?;
        let index = self.index(id)?;
        let models = |i: usize| -> HashSet<&str> { index.units.get(i).into_iter().flatten().map(|e| e.0.as_str()).filter(|p| p.ends_with(".vmdl_c")).collect() };
        let mine = models(unit);
        let beside = (0..m.units.len()).filter(|i| *i != unit && m.units[*i].enabled && (chosen.enabled || mine.is_disjoint(&models(*i))));
        Ok(std::iter::once(unit).chain(beside).collect())
    }

    /// The VPKs of a mod that are switched on, each with its chunk archives,
    /// to be made into one file. The first one's files count.
    pub fn vpks_to_join(&self, id: &str) -> Result<Vec<(PathBuf, Vec<PathBuf>)>> {
        let m = self.get_mod(id)?;
        if self.files_missing(m) {
            return Err(Error::invalid("some of this mod's files are missing"));
        }
        let dir = self.paths.mod_dir(id);
        let on: Vec<&VpkUnit> = m.units.iter().filter(|u| u.enabled).collect();
        Ok(on.iter().map(|u| (dir.join(&u.file), u.chunks.iter().map(|c| dir.join(c)).collect())).collect())
    }

    /// The game's own archives.
    pub fn preview_game(&mut self) -> crate::preview::Sources {
        let archives = match self.game() {
            Ok(game) => {
                let citadel = game.citadel();
                let core = citadel.parent().map(|g| g.join("core"));
                let files = std::iter::once(citadel).chain(core).map(|folder| folder.join("pak01_dir.vpk"));
                files.filter(|f| f.is_file()).map(crate::preview::Archive::of_game).collect()
            }
            Err(_) => Vec::new(),
        };
        crate::preview::Sources { archives }
    }

    /// Where the files of a preview come from, and how many of these
    /// archives belong to mods.
    pub fn preview_sources(&mut self, from: &PaintFrom, with: crate::preview::With, plain: bool) -> Result<(crate::preview::Sources, usize)> {
        use crate::preview::With;
        let mut archives = Vec::new();
        match (with, from) {
            (With::Game, _) | (With::Mod, PaintFrom::Hero { .. }) => {}
            (With::Mod, PaintFrom::Mod { id, unit }) => {
                let own = self.preview_archives(id)?;
                archives.extend(self.shown_units(id, *unit, plain)?.into_iter().map(|i| own[i].clone()));
            }
            (With::All, _) => {
                let ids: Vec<String> = self.profiles.active().entries.iter().filter(|e| e.enabled).map(|e| e.mod_id.clone()).collect();
                for id in ids {
                    let on: Vec<bool> = self.get_mod(&id)?.units.iter().map(|u| u.enabled).collect();
                    archives.extend(self.preview_archives(&id)?.into_iter().zip(on).filter(|(_, on)| *on).map(|(a, _)| a));
                }
            }
        }
        let own = archives.len();
        archives.extend(self.preview_game().archives);
        Ok((crate::preview::Sources { archives }, own))
    }

    /// The same, with where the names of abilities and heroes are found.
    pub fn preview_shelf(&mut self, from: &PaintFrom, with: crate::preview::With, plain: bool) -> Result<crate::heroplay::Shelf> {
        let (sources, own) = self.preview_sources(from, with, plain)?;
        let words = self.game().map(|g| g.citadel().join("resource").join("localization")).unwrap_or_default();
        Ok(crate::heroplay::Shelf { sources, own, game: self.preview_game(), words, heroes: self.heroes.clone() })
    }

    /// Every map that can be played here: the game's own ones, and those of
    /// the map mods in the library with whether the mod is on.
    pub fn playable_maps(&mut self) -> Result<PlayableMaps> {
        let stock = self.game().map(|g| crate::maps::stock(&g.citadel())).unwrap_or_default();
        let ids: Vec<String> = self.mods.iter().filter(|m| m.kind == ModKind::Map).map(|m| m.id.clone()).collect();
        let mut mods = Vec::new();
        for id in ids {
            // A mod whose files are missing has no maps to offer.
            for map in self.mod_maps(&id).unwrap_or_default() {
                mods.push(ModMap { map, mod_id: id.clone() });
            }
        }
        Ok(PlayableMaps { stock, mods })
    }

    /// Whether some of a mod's files are gone from DCMM's storage (deleted
    /// outside DCMM): a VPK or one of its chunk files.
    pub(crate) fn files_missing(&self, m: &InstalledMod) -> bool {
        let dir = self.paths.mod_dir(&m.id);
        m.units.iter().any(|u| !dir.join(&u.file).is_file() || u.chunks.iter().any(|c| !dir.join(c).is_file()))
    }

    /// The mods whose files were deleted outside DCMM. They are left out of
    /// the game folder until downloaded again (or removed).
    pub fn missing_files(&self) -> Vec<String> {
        if !self.paths.files_ready() {
            // All of them, for one reason, which the storage notice names.
            return Vec::new();
        }
        self.mods.iter().filter(|m| self.files_missing(m)).map(|m| m.id.clone()).collect()
    }

    /// The mods that nobody marked as NSFW, but whose name says it: the same
    /// words that count in the store.
    pub fn nsfw_by_name(&self) -> Vec<String> {
        self.mods.iter().filter(|m| !m.nsfw && looks_mature(&m.name)).map(|m| m.id.clone()).collect()
    }

    /// Where a mod's VPKs are in the game's addons folder now (its first
    /// VPK's `pakNN_dir.vpk` first), from the deploy manifest. Empty when the
    /// mod is not placed there (switched off, or changes not applied yet).
    pub fn deployed_paths(&mut self, id: &str) -> Result<Vec<PathBuf>> {
        let id = self.get_mod(id)?.id.clone();
        let mut found: Vec<(usize, PathBuf)> = Vec::new();
        for folder in self.game()?.addon_folders() {
            let units = deploy::load_manifest(&folder).units;
            found.extend(units.iter().filter(|u| u.mod_id == id).filter_map(|u| Some((u.unit, folder.join(u.files.first()?)))));
        }
        found.sort();
        Ok(found.into_iter().map(|(_, path)| path).filter(|p| p.is_file()).collect())
    }

    /// Adds the files that the mods need and that neither they, nor the game,
    /// nor another mod that is on have.
    pub(super) fn find_lost_files(&mut self, citadel: &Path, mods: &[CheckMod], out: &mut [ModHealth]) {
        const MOST: usize = 200;
        let lost = self.health.lost(citadel, mods);
        let asked: HashSet<&str> = lost.iter().flatten().map(|n| n.file.as_str()).collect();
        if asked.is_empty() {
            return;
        }
        // Who has them: the mod, and whether it and its file are on.
        let on: HashSet<&str> = self.profiles.active().entries.iter().filter(|e| e.enabled).map(|e| e.mod_id.as_str()).collect();
        let mut held: HashMap<&str, Vec<(&str, bool)>> = HashMap::new();
        for m in &self.mods {
            let Some(index) = self.index_cache.get(&m.id) else { continue };
            for (unit, entries) in m.units.iter().zip(&index.units) {
                for IndexEntry(path, _, _) in entries.iter().filter(|e| asked.contains(e.0.as_str())) {
                    held.entry(path).or_default().push((&m.id, unit.enabled));
                }
            }
        }
        for (m, needs) in mods.iter().zip(lost.iter()).filter(|(_, needs)| !needs.is_empty()) {
            let Some(health) = out.iter_mut().find(|h| h.mod_id == m.id) else { continue };
            for need in needs {
                let holders = held.get(need.file.as_str()).map_or(&[][..], Vec::as_slice);
                if holders.iter().any(|(id, enabled)| *enabled && (*id == m.id || on.contains(id))) {
                    continue;
                }
                health.lost_files.push(health::LostFile { path: need.file.clone(), by: need.by.clone(), held_by: holders.first().map(|(id, _)| id.to_string()) });
            }
            if health.lost_files.is_empty() {
                continue;
            }
            log::info!("health: mod {} needs {} file(s) that nobody has, such as {}", m.id, health.lost_files.len(), health.lost_files[0].path);
            health.lost_files.truncate(MOST);
            if health.status == health::HealthStatus::Works {
                health.status = health::HealthStatus::NeedsUpdate;
            }
        }
    }
}
