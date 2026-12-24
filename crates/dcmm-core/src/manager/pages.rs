//! Library entries of one GameBanana page become one, and what an older
//! version left behind is put right.

use super::*;

impl Manager {
    /// Brings library and profiles back in line with what is on disk. A mod
    /// whose files were deleted outside DCMM stays in the library, marked
    /// (see `missing_files`), so it can be downloaded again or removed; an
    /// entry without any VPK is dropped.
    pub(super) fn repair(&mut self) -> Result<()> {
        let before = self.mods.len();
        self.mods.retain(|m| {
            if m.units.is_empty() {
                log::warn!("mod \"{}\" ({}) has no VPK; dropping it from the library", m.name, m.id);
            }
            !m.units.is_empty()
        });
        for m in &self.mods {
            if self.files_missing(m) {
                log::warn!(
                    "mod \"{}\" ({}) has files missing in {}: deleted outside DCMM; it stays in the library, marked",
                    m.name,
                    m.id,
                    self.paths.mod_dir(&m.id).display()
                );
            }
        }
        let library_changed = self.mods.len() != before;

        let ids: Vec<String> = self.mods.iter().map(|m| m.id.clone()).collect();
        let mut profiles_changed = false;
        for profile in &mut self.profiles.profiles {
            profiles_changed |= profile.reconcile(&ids);
        }
        if library_changed {
            self.save_library()?;
        }
        if profiles_changed || !self.paths.profiles_file().exists() {
            self.save_profiles()?;
        }
        Ok(())
    }

    /// Skins without a hero and mods for the interface are looked at again:
    /// before 0.104.0 the folders of the newer hero models were not known, and
    /// a skin that brings more pictures than model files counted as a HUD.
    pub(super) fn look_again(&mut self) -> Result<()> {
        let unsure: Vec<String> = self
            .mods
            .iter()
            .filter(|m| m.kind == ModKind::Hud || (m.kind == ModKind::Skin && m.hero.is_none() && !m.hero_edited))
            .map(|m| m.id.clone())
            .collect();
        let mut changed = false;
        for id in unsure {
            // A mod whose files are missing stays as it is.
            let Ok(index) = self.index(&id) else { continue };
            let paths: Vec<String> = index.units.iter().flatten().map(|e| e.0.clone()).collect();
            let kind = heroes::kind_of(paths.iter().map(String::as_str));
            let hero = self.heroes.detect(paths.iter().map(String::as_str));
            let m = self.get_mod_mut(&id)?;
            let hero = if m.hero.is_none() && !m.hero_edited && kind == ModKind::Skin { hero } else { m.hero.clone() };
            if m.kind != kind || m.hero != hero {
                log::info!("looked again at \"{}\" ({id}): {:?} for {}", m.name, kind, hero.as_deref().unwrap_or("no hero"));
                (m.kind, m.hero) = (kind, hero);
                changed = true;
            }
        }
        if changed {
            self.save_library()?;
        }
        Ok(())
    }

    /// Gives every GameBanana entry its list of files and merges entries
    /// that share a GameBanana page into one (since 0.49.0 a page has one
    /// entry and its files are that entry's variants). Runs when the library
    /// is opened; before entries are merged the library and profile files
    /// are copied aside. An entry that cannot be merged stays as it was.
    pub(super) fn merge_pages(&mut self) -> Result<()> {
        let mut changed = false;
        for m in &mut self.mods {
            changed |= m.sync_files();
        }
        let mut pages: BTreeMap<(String, u64), Vec<String>> = BTreeMap::new();
        for m in &self.mods {
            if let ModSource::GameBanana { model, item_id, .. } = &m.source {
                if *item_id != 0 {
                    pages.entry((model.to_ascii_lowercase(), *item_id)).or_default().push(m.id.clone());
                }
            }
        }
        let doubles: Vec<Vec<String>> = pages.into_values().filter(|ids| ids.len() > 1).collect();
        if !doubles.is_empty() {
            log::info!("{} GameBanana page(s) have more than one library entry: merging each into one", doubles.len());
            for file in [self.paths.library_file(), self.paths.profiles_file()] {
                let copy = file.with_extension("before-merge.json");
                if file.is_file() && !copy.exists() {
                    match fs::copy(&file, &copy) {
                        Ok(_) => log::info!("kept a copy of {} as {}", file.display(), copy.display()),
                        Err(e) => log::warn!("could not keep a copy of {}: {e}", file.display()),
                    }
                }
            }
        }
        let mut merged = false;
        let mut gone: Vec<String> = Vec::new();
        for ids in doubles {
            match self.merge_entries(&ids) {
                Ok(m) => {
                    merged = true;
                    gone.extend(ids.iter().filter(|id| **id != m.id).cloned());
                    log::info!("merged {} entries into \"{}\" ({}): {} file(s), {} VPK(s)", ids.len(), m.name, m.id, m.files.len(), m.units.len());
                }
                Err(e) => log::error!("could not merge the entries {}: {e}; they stay separate", ids.join(", ")),
            }
        }
        if changed || merged {
            self.save_library()?;
        }
        if merged {
            self.save_profiles()?;
        }
        self.merged_on_open = gone.len();
        self.drop_merged_folders(&gone);
        Ok(())
    }

    /// How many entries were merged into others when the library was opened
    /// (the game folder may then hold VPKs that are no longer in use).
    pub fn merged_on_open(&self) -> usize {
        self.merged_on_open
    }

    /// Deletes the folders of entries that were merged into another one:
    /// only once the library that no longer needs them has been saved.
    pub(super) fn drop_merged_folders(&self, ids: &[String]) {
        for id in ids {
            if let Err(e) = util::remove_dir_if_exists(&self.paths.mod_dir(id)) {
                log::warn!("could not remove the emptied folder of {id}: {e}");
            }
        }
    }

    /// After a change that can leave two entries for one GameBanana page
    /// (linking a mod from disk to a page): merges the entry `id` with the
    /// others of its page. Returns the entry that holds its files now.
    pub fn merge_page_of(&mut self, id: &str) -> Result<InstalledMod> {
        let m = self.get_mod(id)?;
        let ids: Vec<String> = match &m.source {
            ModSource::GameBanana { model, item_id, .. } => self.mods.iter().filter(|x| x.is_page(model, *item_id)).map(|x| x.id.clone()).collect(),
            ModSource::Local { .. } => Vec::new(),
        };
        if ids.len() < 2 {
            return Ok(m.clone());
        }
        let merged = self.merge_entries(&ids)?;
        self.save_library()?;
        self.save_profiles()?;
        self.drop_merged_folders(&ids.iter().filter(|x| **x != merged.id).cloned().collect::<Vec<_>>());
        log::info!("merged {} entries into \"{}\" ({})", ids.len(), merged.name, merged.id);
        Ok(merged)
    }

    /// Merges library entries of one GameBanana page into the one highest in
    /// the active profile. The others' VPKs are linked into its folder, their
    /// files become files of it, and what the game loads in the active
    /// profile stays the same: a VPK is in use if it was in use, its entry
    /// was switched on, and it was not wholly overridden by another of these
    /// entries (so only the variant the game showed is marked as in use).
    /// Where no entry was on, the first entry's choice stays and the other
    /// files are off, ready to be chosen. In other profiles the entry is on
    /// if any of the merged ones was. Nothing is saved here, and the merged
    /// entries' own folders stay until the caller has saved the library, so
    /// an interruption loses no files.
    pub(super) fn merge_entries(&mut self, ids: &[String]) -> Result<InstalledMod> {
        let active = self.profiles.active().clone();
        let mut order: Vec<String> = ids.to_vec();
        order.sort_by_key(|id| active.position(id).unwrap_or(usize::MAX));
        let entries: Vec<InstalledMod> = order.iter().map(|id| self.get_mod(id).cloned()).collect::<Result<_>>()?;
        let (target, others) = entries.split_first().ok_or_else(|| Error::invalid("nothing to merge"))?;
        // What each VPK packs, where it can still be read.
        let indexes: Vec<Option<ModIndex>> = entries
            .iter()
            .map(|m| self.index(&m.id).ok().cloned().filter(|i| i.units.len() == m.units.len()))
            .collect();
        let on: Vec<bool> = entries.iter().map(|m| active.is_enabled(&m.id)).collect();
        let any_on = on.iter().any(|v| *v);
        let target_dir = self.paths.mod_dir(&target.id);
        fs::create_dir_all(&target_dir).ctx("create folder", &target_dir)?;

        // One entry: the page's name without a file's name in brackets
        // (DCMM named a page's second file "Mod (File)").
        let base = |name: &str| name.strip_suffix(')').and_then(|n| n.rsplit_once(" (")).map(|(b, l)| (b.to_string(), l.to_string()));
        let name = if target.name_edited {
            target.name.clone()
        } else {
            let mut candidates: Vec<String> = entries.iter().flat_map(|m| [Some(m.name.clone()), base(&m.name).map(|b| b.0)]).flatten().collect();
            candidates.sort_by_key(|c| std::cmp::Reverse(c.len()));
            let fits = |c: &String| entries.iter().all(|m| &m.name == c || m.name.starts_with(&format!("{c} (")));
            candidates.into_iter().find(fits).unwrap_or_else(|| target.name.clone())
        };
        // A file without a name of its own takes the one its entry carried.
        let labelled = |m: &InstalledMod, file: &ModFile| -> Option<String> {
            file.label.clone().or_else(|| base(&m.name).filter(|(b, _)| m.files.len() == 1 && *b == name).map(|(_, label)| label))
        };

        // Plan: every other entry's VPKs get the next free numbers.
        let mut next = target
            .units
            .iter()
            .flat_map(|u| std::iter::once(&u.file).chain(u.chunks.iter()))
            .filter_map(|name| storage_number(name))
            .max()
            .map_or(0, |n| n + 1);
        let mut units: Vec<VpkUnit> = target
            .units
            .iter()
            .map(|u| VpkUnit { enabled: u.enabled && (on[0] || !any_on), ..u.clone() })
            .collect();
        let mut files: Vec<ModFile> = target.files.iter().map(|f| ModFile { label: labelled(target, f), ..f.clone() }).collect();
        let mut moves: Vec<(PathBuf, PathBuf)> = Vec::new();
        for (n, other) in others.iter().enumerate() {
            let from_dir = self.paths.mod_dir(&other.id);
            let mut keys: HashMap<String, String> = HashMap::new();
            for file in &other.files {
                let key = ModFile::key_for(file.file_id, files.iter().map(|f| f.key.as_str()));
                keys.insert(file.key.clone(), key.clone());
                files.push(ModFile { key, label: labelled(other, file), ..file.clone() });
            }
            for unit in &other.units {
                let rest = unit.file.split_once('_').filter(|_| storage_number(&unit.file).is_some()).map_or(unit.file.as_str(), |(_, rest)| rest);
                let file = format!("u{next:02}_{rest}");
                moves.push((from_dir.join(&unit.file), target_dir.join(&file)));
                let chunks: Vec<String> = (0..unit.chunks.len()).map(|c| format!("u{next:02}_chunk_{c:03}.vpk")).collect();
                for (old, new) in unit.chunks.iter().zip(&chunks) {
                    moves.push((from_dir.join(old), target_dir.join(new)));
                }
                next += 1;
                units.push(VpkUnit {
                    file,
                    chunks,
                    enabled: unit.enabled && on[n + 1] && any_on,
                    part: unit.part.as_ref().and_then(|k| keys.get(k).cloned()),
                    ..unit.clone()
                });
            }
        }
        let index: Option<ModIndex> = indexes
            .into_iter()
            .collect::<Option<Vec<ModIndex>>>()
            .map(|all| ModIndex { units: all.into_iter().flat_map(|i| i.units).collect() });
        if let Some(index) = &index {
            // A VPK whose every file a VPK above it also changes never
            // reached the game: it is a variant that was not the one shown.
            let mut covered: HashSet<&str> = HashSet::new();
            for (unit, packed) in units.iter_mut().zip(&index.units) {
                if !unit.enabled {
                    continue;
                }
                if !packed.is_empty() && packed.iter().all(|e| covered.contains(e.0.as_str())) {
                    unit.enabled = false;
                    log::info!("merge: {} was wholly overridden by a file above it, so it is not marked as in use", unit.label);
                } else {
                    covered.extend(packed.iter().map(|e| e.0.as_str()));
                }
            }
        }
        if !units.iter().any(|u| u.enabled) {
            if let Some(first) = units.first_mut() {
                first.enabled = true;
            }
        }

        // Link the files (or copy them where links are not possible); undone
        // if one of them fails.
        let mut done: Vec<&(PathBuf, PathBuf)> = Vec::new();
        for pair in &moves {
            // A file deleted outside DCMM stays missing; the entry is marked.
            if !pair.0.is_file() {
                continue;
            }
            if let Err(e) = util::link_or_copy(&pair.0, &pair.1, true) {
                for (_, to) in &done {
                    let _ = util::remove_file_if_exists(to);
                }
                return Err(e);
            }
            done.push(pair);
        }

        let mut merged = target.clone();
        merged.name = name;
        let first = |pick: fn(&InstalledMod) -> Option<String>| entries.iter().find_map(pick);
        merged.author = first(|m| m.author.clone());
        merged.category = first(|m| m.category.clone());
        merged.thumbnail = first(|m| m.thumbnail.clone());
        merged.description = first(|m| m.description.clone());
        merged.version = first(|m| m.version.clone());
        if !merged.hero_edited {
            merged.hero = first(|m| m.hero.clone());
        }
        if merged.images.is_empty() {
            merged.images = entries.iter().map(|m| m.images.clone()).find(|i| !i.is_empty()).unwrap_or_default();
        }
        let notes: Vec<String> = entries.iter().filter_map(|m| m.notes.clone()).filter(|n| !n.trim().is_empty()).collect();
        merged.notes = (!notes.is_empty()).then(|| notes.join("\n"));
        merged.nsfw = entries.iter().any(|m| m.nsfw);
        merged.held = entries.iter().any(|m| m.held);
        merged.installed_at = entries.iter().map(|m| m.installed_at).min().unwrap_or(merged.installed_at);
        merged.updated_at = entries.iter().map(|m| m.updated_at).max().unwrap_or(merged.updated_at);
        merged.size = units.iter().map(|u| u.size).sum();
        let mut folders: BTreeMap<String, u32> = BTreeMap::new();
        for unit in &units {
            for (folder, count) in &unit.folders {
                *folders.entry(folder.clone()).or_default() += count;
            }
        }
        merged.kind = index.as_ref().map_or_else(|| heroes::classify(&folders), |index| heroes::kind_of(index.units.iter().flatten().map(|e| e.0.as_str())));
        merged.has_variants = match &index {
            Some(index) => index.units_overlap(),
            None => files.len() > 1,
        };
        merged.units = units;
        merged.files = files;
        for other in others {
            let more = fonts::carry(&self.paths.mod_dir(&other.id), &target_dir, other.fonts.iter().filter(|f| !merged.fonts.iter().any(|m| m.file.eq_ignore_ascii_case(&f.file))).cloned().collect());
            merged.fonts.extend(more);
        }
        merged.fonts_off = entries.iter().all(|m| m.fonts_off);
        // Several files make a regular page entry, also when one of them
        // was a file from disk linked by hand.
        merged.link_kind = None;
        merged.local_origin = None;
        merged.sync_files();

        // The library: the merged entry in the target's place, the others gone.
        let gone: Vec<String> = others.iter().map(|m| m.id.clone()).collect();
        self.mods.retain(|m| !gone.contains(&m.id));
        if let Some(slot) = self.mods.iter_mut().find(|m| m.id == merged.id) {
            *slot = merged.clone();
        }
        for id in &gone {
            self.index_cache.remove(id);
            self.health.forget(id);
            self.fixes.choices.remove(id);
        }
        self.health.forget(&merged.id);
        match index {
            Some(index) => {
                util::write_json(&target_dir.join(INDEX_FILE), &index)?;
                self.index_cache.insert(merged.id.clone(), index);
            }
            None => {
                // Read again from the VPKs when it is needed.
                util::remove_file_if_exists(&target_dir.join(INDEX_FILE))?;
                self.forget_index(&merged.id);
            }
        }

        // Profiles: one entry where the highest of them was, on if any was.
        for profile in &mut self.profiles.profiles {
            let Some(at) = profile.entries.iter().position(|e| ids.contains(&e.mod_id)) else { continue };
            let enabled = profile.entries.iter().any(|e| ids.contains(&e.mod_id) && e.enabled);
            profile.entries.retain(|e| !ids.contains(&e.mod_id));
            profile.entries.insert(at.min(profile.entries.len()), ProfileEntry { mod_id: merged.id.clone(), enabled });
        }
        Ok(merged)
    }
}
