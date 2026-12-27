//! New mods and new files for them: from downloads, from the PC, and those
//! that lay in the game folder.

use super::*;

impl Manager {
    /// Installs a mod from an archive (`.zip`, `.7z`, `.rar`) or a `.vpk`.
    ///
    /// * `replace` updates an existing mod in place (same id, same position in
    ///   every profile).
    /// * Installing a GameBanana file that is already installed replaces it.
    /// * Otherwise a new mod is added on top of the active profile, enabled.
    pub fn install(
        &mut self,
        source: &Path,
        meta: ModMeta,
        replace: Option<&str>,
    ) -> Result<InstalledMod> {
        self.install_as(source, meta, replace, true)
    }

    /// Like [`Manager::install`], with a say in whether a *new* mod starts
    /// switched on. `enable_new = false` adds it to the library switched off,
    /// so nothing changes in the game folder (used while the game is
    /// running). A mod that is replaced keeps its state either way.
    pub fn install_as(
        &mut self,
        source: &Path,
        meta: ModMeta,
        replace: Option<&str>,
        enable_new: bool,
    ) -> Result<InstalledMod> {
        self.install_from(InstallFrom::File(source), meta, replace, None, enable_new)
    }

    /// [`Manager::install_as`] for a GameBanana download that replaces one
    /// file of an entry (an update): `replaces_file` is that file's key.
    pub fn install_download(
        &mut self,
        source: &Path,
        meta: ModMeta,
        replace: Option<&str>,
        replaces_file: Option<&str>,
        enable_new: bool,
    ) -> Result<InstalledMod> {
        self.install_from(InstallFrom::File(source), meta, replace, replaces_file, enable_new)
    }

    /// Installs VPKs chosen by hand as one new mod, in the order given (the
    /// first wins where two change the same file): `(name in the mod, path)`,
    /// each `*_dir.vpk` with the chunk files next to it.
    pub fn install_parts(&mut self, parts: &[(String, PathBuf)], meta: ModMeta, enable_new: bool) -> Result<InstalledMod> {
        self.install_from(InstallFrom::Parts(parts, &[]), meta, None, None, enable_new)
    }

    pub(super) fn install_from(
        &mut self,
        from: InstallFrom<'_>,
        meta: ModMeta,
        replace: Option<&str>,
        replaces_file: Option<&str>,
        enable_new: bool,
    ) -> Result<InstalledMod> {
        self.files_ready()?;
        let source = from.origin();
        let tmp = self.paths.tmp_dir().join(util::new_id("install"));
        let known: Vec<String> = self.mods.iter().map(|m| m.id.clone()).collect();
        let result = self.install_inner(from, &tmp, meta, replace, replaces_file, enable_new);
        if let Err(e) = util::remove_dir_if_exists(&tmp) {
            log::warn!("could not clean up {}: {e}", tmp.display());
        }
        match &result {
            Ok(m) => log::info!(
                "installed \"{}\" ({}) with {} VPK unit(s), {} bytes{}",
                m.name,
                m.id,
                m.units.len(),
                m.size,
                if enable_new { "" } else { "; a new mod starts switched off" }
            ),
            // A performance config, for one, has none; whoever asked for this says what that means.
            Err(e @ Error::NoVpkFound(_)) => log::info!("nothing to install: {e}"),
            Err(e) => log::error!("installing {} failed: {e}", source.display()),
        }
        if let Ok(installed) = &result {
            // A mod of an imported profile takes its place there, and is
            // switched on there if it is new and may be on.
            let turn_on: Vec<String> = if enable_new && !known.contains(&installed.id) { vec![installed.id.clone()] } else { Vec::new() };
            self.apply_share_plan(&turn_on);
        }
        result
    }

    /// What installing with these arguments would do to the library: add an
    /// entry, replace one, or (for a GameBanana download) replace one file
    /// of the entry of its page or join that entry as another file. A page
    /// has one entry: its files are the entry's variants.
    pub fn install_plan(&self, source: Option<&ModSource>, replace: Option<&str>, replaces_file: Option<&str>) -> InstallPlan {
        let page = source.and_then(|s| {
            let ((model, item), (file, name, _)) = (s.page()?, s.file()?);
            Some((model, item, file, name))
        });
        let target = replace.and_then(|id| self.mods.iter().find(|m| m.id == id)).or_else(|| {
            page.and_then(|(model, item, file, _)| {
                self.mods
                    .iter()
                    .find(|m| m.is_page(model, item))
                    .or_else(|| self.mods.iter().find(|m| m.file_by_id(file).is_some()))
            })
        });
        let Some(target) = target else { return InstallPlan::New };
        let id = target.id.clone();
        let Some((_, _, file_id, file_name)) = page else { return InstallPlan::ReplaceMod { id } };
        if target.files.is_empty() {
            return InstallPlan::ReplaceMod { id };
        }
        if let Some(file) = replaces_file.and_then(|key| target.file(key)).or_else(|| target.file_by_id(file_id)) {
            return InstallPlan::ReplaceFile { id, key: file.key.clone() };
        }
        if replace.is_some() {
            // Asked to update this entry without naming the file: the same
            // download by name, or the only one there is.
            let wanted = crate::updates::normalized_name(file_name);
            let same = target.files.iter().find(|f| crate::updates::normalized_name(&f.file_name) == wanted);
            if let Some(file) = same.or_else(|| (target.files.len() == 1).then(|| &target.files[0])) {
                return InstallPlan::ReplaceFile { id, key: file.key.clone() };
            }
        }
        InstallPlan::AddFile { id }
    }

    pub(super) fn install_inner(
        &mut self,
        from: InstallFrom<'_>,
        tmp: &Path,
        meta: ModMeta,
        replace: Option<&str>,
        replaces_file: Option<&str>,
        enable_new: bool,
    ) -> Result<InstalledMod> {
        let source = from.origin();
        let source = source.as_path();
        // An archive's VPKs that change the same files are alternatives: only
        // the first starts switched on. VPKs chosen by hand are all wanted.
        let pick_one = matches!(from, InstallFrom::File(_));
        let build = matches!(from, InstallFrom::Build(..));
        let new_fonts = match &from {
            InstallFrom::File(path) => fonts::beside(path),
            InstallFrom::Parts(_, files) => fonts::read(files),
            InstallFrom::Own(_) | InstallFrom::Build(..) => Vec::new(),
        };
        let extracted = match from {
            InstallFrom::File(path) => archive::extract_vpks(path, &tmp.join("extract"), Limits::default())?,
            InstallFrom::Parts(parts, _) => archive::copy_vpk_parts(parts, &tmp.join("extract"), Limits::default())?,
            InstallFrom::Own(parts) => archive::link_vpk_parts(parts, &tmp.join("extract"), Limits::default())?,
            InstallFrom::Build(part, _) => archive::copy_vpk_parts(std::slice::from_ref(part), &tmp.join("extract"), Limits::default())?,
        };
        let staged = stage_units(extracted, source)?;

        // Which library entry (if any) does this install change, and how?
        if let Some(id) = replace {
            self.get_mod(id)?;
        }
        let plan = self.install_plan(meta.source.as_ref(), replace, replaces_file);
        let previous: Option<InstalledMod> = plan.mod_id().and_then(|id| self.mods.iter().find(|m| m.id == id).cloned());
        let id = match plan.mod_id() {
            Some(id) => id.to_string(),
            None => self.fresh_id(meta.source.as_ref()),
        };
        let replaced_key: Option<String> = match &plan {
            InstallPlan::ReplaceFile { key, .. } => Some(key.clone()),
            _ => None,
        };
        // The entry's other VPKs stay as they are, with what they pack.
        let keeps_units = matches!(plan, InstallPlan::ReplaceFile { .. } | InstallPlan::AddFile { .. });
        let old_units: Vec<VpkUnit> = previous.as_ref().map(|p| p.units.clone()).unwrap_or_default();
        let old_index: Option<ModIndex> = if keeps_units {
            self.index(&id).ok().cloned().filter(|i| i.units.len() == old_units.len())
        } else {
            None
        };
        let is_replaced = |u: &VpkUnit| replaced_key.is_some() && u.part == replaced_key;
        let kept: Vec<usize> = if keeps_units {
            (0..old_units.len()).filter(|i| !is_replaced(&old_units[*i])).collect()
        } else {
            Vec::new()
        };
        // Whose choices (on or off) the new VPKs take over, by name.
        let flags_from: Vec<VpkUnit> = match &plan {
            InstallPlan::ReplaceMod { .. } => old_units.clone(),
            InstallPlan::ReplaceFile { .. } => old_units.iter().filter(|u| is_replaced(u)).cloned().collect(),
            _ => Vec::new(),
        };

        // Put the VPKs into a staging folder next to the final one, so a
        // failure never damages the currently installed version. VPKs that
        // stay are linked there (copied where links are not possible).
        let final_dir = self.paths.mod_dir(&id);
        let staging_dir = self
            .paths
            .mods_dir()
            .join(format!("{STAGING}{}", util::new_id("s")));
        fs::create_dir_all(&staging_dir).ctx("create folder", &staging_dir)?;
        let assembled = (|| -> Result<(Vec<VpkUnit>, Option<ModIndex>, bool, bool)> {
            let mut first = 0;
            for i in &kept {
                let unit = &old_units[*i];
                for name in std::iter::once(&unit.file).chain(unit.chunks.iter()) {
                    first = first.max(storage_number(name).map_or(0, |n| n + 1));
                    let from = final_dir.join(name);
                    // A file deleted outside DCMM stays missing; the mod is marked.
                    if from.is_file() {
                        util::link_or_copy(&from, &staging_dir.join(name), true)?;
                    }
                }
            }
            let (mut fresh, fresh_index) = build_units(&staged, &staging_dir, &flags_from, first)?;
            let carried = staged.iter().any(|s| flags_from.iter().any(|u| u.label == s.label));
            let alternatives = fresh_index.units_overlap();
            let mut added_off = false;
            match &plan {
                InstallPlan::New | InstallPlan::ReplaceMod { .. } => {
                    if alternatives && previous.is_none() && pick_one {
                        // "Pick one" variants: enable only the first.
                        for unit in fresh.iter_mut().skip(1) {
                            unit.enabled = false;
                        }
                    }
                }
                InstallPlan::ReplaceFile { .. } => {
                    let was_on = flags_from.is_empty() || flags_from.iter().any(|u| u.enabled);
                    if !was_on {
                        // The file was not in use: its new version is not either.
                        for unit in &mut fresh {
                            unit.enabled = false;
                        }
                    } else if !carried && alternatives && pick_one {
                        for unit in fresh.iter_mut().skip(1) {
                            unit.enabled = false;
                        }
                    }
                    if was_on && !fresh.iter().any(|u| u.enabled) {
                        fresh[0].enabled = true;
                    }
                }
                InstallPlan::AddFile { .. } => {
                    if alternatives && pick_one {
                        for unit in fresh.iter_mut().skip(1) {
                            unit.enabled = false;
                        }
                    }
                    // A file that changes what a VPK in use already changes
                    // is another variant: it arrives switched off, so the
                    // game keeps loading what the user chose.
                    if let Some(old) = &old_index {
                        let in_use: HashSet<&str> = kept
                            .iter()
                            .filter(|i| old_units[**i].enabled)
                            .flat_map(|i| old.units[*i].iter().map(|e| e.0.as_str()))
                            .collect();
                        let clashes = fresh
                            .iter()
                            .zip(&fresh_index.units)
                            .any(|(unit, entries)| unit.enabled && entries.iter().any(|e| in_use.contains(e.0.as_str())));
                        if clashes {
                            for unit in &mut fresh {
                                unit.enabled = false;
                            }
                            added_off = true;
                        }
                    }
                }
            }

            // The entry's VPKs in order: a replaced file's new VPKs take its
            // place, an added file's go last.
            let at = match &plan {
                InstallPlan::ReplaceFile { .. } => {
                    let first_replaced = old_units.iter().position(is_replaced).unwrap_or(old_units.len());
                    kept.iter().filter(|i| **i < first_replaced).count()
                }
                _ => kept.len(),
            };
            let mut units: Vec<VpkUnit> = kept.iter().map(|i| old_units[*i].clone()).collect();
            let mut index: Option<ModIndex> = match (&old_index, kept.is_empty()) {
                (Some(old), _) => Some(ModIndex { units: kept.iter().map(|i| old.units[*i].clone()).collect() }),
                (None, true) => Some(ModIndex::default()),
                // What the kept VPKs pack is unknown: the index is rebuilt
                // from the VPKs the next time it is needed.
                (None, false) => None,
            };
            let fresh_count = fresh.len();
            units.splice(at..at, fresh);
            if let Some(index) = &mut index {
                index.units.splice(at..at, fresh_index.units);
                util::write_json(&staging_dir.join(INDEX_FILE), index)?;
            }
            if !units.iter().any(|u| u.enabled) {
                let pick = at.min(units.len() - 1);
                units[pick].enabled = true;
            }
            log::debug!("install plan {plan:?}: {} VPK(s) kept, {fresh_count} new at #{}", kept.len(), at + 1);
            Ok((units, index, added_off, alternatives))
        })();
        let (mut units, index, added_off, fresh_alternatives) = match assembled {
            Ok(v) => v,
            Err(e) => {
                util::discard_dir(&staging_dir);
                return Err(e);
            }
        };
        let has_variants = match &index {
            Some(index) => index.units_overlap(),
            None => fresh_alternatives || previous.as_ref().is_some_and(|p| p.has_variants),
        };
        // Fonts beside the VPKs. Those of a file that stays do too; a new
        // version of a whole archive says which there are now.
        let old_fonts = previous.as_ref().filter(|_| keeps_units || !pick_one).map(|p| p.fonts.clone()).unwrap_or_default();
        let fonts = fonts::keep(new_fonts, &staging_dir, fonts::carry(&final_dir, &staging_dir, old_fonts)).unwrap_or_else(|e| {
            log::warn!("fonts: those of {} could not be kept: {e}", source.display());
            Vec::new()
        });

        // Swap the new files in. The version an update replaces is kept when
        // the setting asks for it; adding a file replaces nothing.
        // The files so far only go aside: they come back when the new ones
        // cannot take their place, and leave once the library has these.
        let keep = previous.is_some() && !build && self.settings.backup_before_update && !matches!(plan, InstallPlan::AddFile { .. });
        let replaced = match self.move_aside(&final_dir, previous.as_ref().filter(|_| keep)) {
            Ok(replaced) => replaced,
            Err(e) => {
                util::discard_dir(&staging_dir);
                return Err(e);
            }
        };
        if let Err(e) = util::patiently(|| fs::rename(&staging_dir, &final_dir)) {
            if let Some(aside) = &replaced {
                self.move_back(aside, &final_dir);
            }
            util::discard_dir(&staging_dir);
            return Err(Error::io("move into place", &final_dir, e));
        }

        // Describe the mod.
        let detected_hero = index
            .as_ref()
            .and_then(|index| self.heroes.detect(index.units.iter().flatten().map(|e| e.0.as_str())));
        let mut folders: BTreeMap<String, u32> = BTreeMap::new();
        for unit in &units {
            for (folder, count) in &unit.folders {
                *folders.entry(folder.clone()).or_default() += count;
            }
        }
        let now = util::now_unix();
        let fallback_name = suggested_name(source);
        // A name or hero the user set by hand survives updates.
        let name_edited = previous.as_ref().is_some_and(|p| p.name_edited);
        let hero_edited = previous.as_ref().is_some_and(|p| p.hero_edited);
        let name = previous
            .as_ref()
            .filter(|_| name_edited)
            .map(|p| p.name.clone())
            .or_else(|| {
                Some(meta.name.trim())
                    .filter(|n| !n.is_empty())
                    .map(str::to_string)
            })
            .or_else(|| previous.as_ref().map(|p| p.name.clone()))
            .unwrap_or(fallback_name);
        // A fresh download from GameBanana is a regular GameBanana mod, even
        // if the entry it replaces was a local file linked by hand.
        let (local_origin, link_kind) = match (&meta.source, &previous) {
            (None, Some(p)) => (p.local_origin.clone(), p.link_kind),
            _ => (None, None),
        };

        // The entry's files: the download replaces one, joins them, or is
        // the only one. Installing from disk leaves them as they were.
        let old_files: Vec<ModFile> = previous.as_ref().map(|p| p.files.clone()).unwrap_or_default();
        let files: Vec<ModFile> = match meta.source.as_ref().and_then(ModSource::file) {
            Some((file_id, file_name, file_added)) => {
                let others: Vec<&ModFile> = old_files.iter().filter(|f| keeps_units && Some(&f.key) != replaced_key.as_ref()).collect();
                let replaced = replaced_key.as_ref().and_then(|key| old_files.iter().find(|f| &f.key == key));
                let file = ModFile {
                    key: ModFile::key_for(file_id, others.iter().map(|f| f.key.as_str())),
                    file_id,
                    file_name: file_name.to_string(),
                    file_added,
                    label: meta
                        .file_label
                        .as_deref()
                        .map(str::trim)
                        .filter(|l| !l.is_empty())
                        .map(str::to_string)
                        .or_else(|| replaced.and_then(|f| f.label.clone())),
                    installed_at: now,
                    update: None,
                    skipped_update: None,
                    remote: meta.source.as_ref().and_then(ModSource::remote).cloned(),
                };
                for unit in units.iter_mut().filter(|u| u.part.is_none()) {
                    unit.part = Some(file.key.clone());
                }
                match &plan {
                    InstallPlan::AddFile { .. } => old_files.iter().cloned().chain([file]).collect(),
                    InstallPlan::ReplaceFile { key, .. } => old_files.iter().map(|f| if &f.key == key { file.clone() } else { f.clone() }).collect(),
                    _ => vec![file],
                }
            }
            _ => old_files,
        };
        // A page's entry keeps its page; only a new or wholly replaced entry
        // takes the source it was given.
        let source_info = match (&plan, &previous) {
            (InstallPlan::AddFile { .. } | InstallPlan::ReplaceFile { .. }, Some(p)) => p.source.clone(),
            _ => meta
                .source
                .or_else(|| previous.as_ref().map(|p| p.source.clone()))
                .unwrap_or_else(|| ModSource::Local {
                    original_path: source.display().to_string(),
                }),
        };

        let mut installed = InstalledMod {
            id: id.clone(),
            name,
            author: meta.author.or_else(|| previous.as_ref().and_then(|p| p.author.clone())),
            category: meta
                .category
                .or_else(|| previous.as_ref().and_then(|p| p.category.clone())),
            hero: if hero_edited {
                previous.as_ref().and_then(|p| p.hero.clone())
            } else {
                meta.hero
                    .or_else(|| previous.as_ref().and_then(|p| p.hero.clone()))
                    .or(detected_hero)
            },
            kind: index.as_ref().map_or_else(|| heroes::classify(&folders), |index| heroes::kind_of(index.units.iter().flatten().map(|e| e.0.as_str()))),
            thumbnail: meta
                .thumbnail
                .or_else(|| previous.as_ref().and_then(|p| p.thumbnail.clone())),
            images: if meta.images.is_empty() {
                previous.as_ref().map(|p| p.images.clone()).unwrap_or_default()
            } else {
                meta.images
            },
            description: meta
                .description
                .or_else(|| previous.as_ref().and_then(|p| p.description.clone())),
            version: meta.version.or_else(|| previous.as_ref().filter(|_| keeps_units).and_then(|p| p.version.clone())),
            nsfw: meta.nsfw || previous.as_ref().is_some_and(|p| p.nsfw),
            source: source_info,
            installed_at: previous.as_ref().map(|p| p.installed_at).unwrap_or(now),
            updated_at: now,
            size: units.iter().map(|u| u.size).sum(),
            units,
            has_variants,
            notes: previous.as_ref().and_then(|p| p.notes.clone()),
            update: None,
            name_edited,
            hero_edited,
            local_origin,
            link_kind,
            held: previous.as_ref().is_some_and(|p| p.held),
            skipped_update: None,
            files,
            requires: meta.requires.or_else(|| previous.as_ref().map(|p| p.requires.clone())).unwrap_or_default(),
            recolored: None,
            pictures: None,
            sounds: None,
            effects: None,
            fonts,
            fonts_off: previous.as_ref().is_some_and(|p| p.fonts_off),
        };
        installed.sync_files();
        match &plan {
            InstallPlan::AddFile { .. } => log::info!(
                "\"{}\" ({id}): another file of its page joined it as a variant, {}; it now holds {} file(s)",
                installed.name,
                if added_off { "switched off because it changes files a variant in use changes" } else { "switched on" },
                installed.files.len()
            ),
            InstallPlan::ReplaceFile { key, .. } => log::info!("\"{}\" ({id}): its file {key} was replaced by the download", installed.name),
            _ => {}
        }

        match index {
            Some(index) => {
                self.index_cache.insert(id.clone(), index);
            }
            None => self.forget_index(&id),
        }
        match self.mods.iter_mut().find(|m| m.id == id) {
            Some(slot) => *slot = installed.clone(),
            None => self.mods.push(installed.clone()),
        }
        if let Err(e) = self.save_library() {
            // The library speaks of the version before, or of none.
            util::discard_dir(&final_dir);
            if let Some(aside) = &replaced {
                self.move_back(aside, &final_dir);
            }
            self.forget_index(&id);
            return Err(e);
        }
        if let Some(aside) = &replaced {
            self.clear_replaced(aside);
        }
        if previous.is_none() {
            let active = self.profiles.active.clone();
            for profile in &mut self.profiles.profiles {
                if profile.id == active {
                    profile.add_top(&id, enable_new);
                } else {
                    profile.set_enabled(&id, false);
                }
            }
            self.save_profiles()?;
        }
        Ok(installed)
    }

    pub(super) fn fresh_id(&self, source: Option<&ModSource>) -> String {
        let base = match source {
            Some(ModSource::GameBanana {
                item_id, file_id, ..
            }) => format!("gb-{item_id}-{file_id}"),
            Some(ModSource::Site { item_id, file_id, .. }) => format!("site-{item_id}-{file_id}"),
            _ => return util::new_id("local"),
        };
        if !self.mods.iter().any(|m| m.id == base) {
            return base;
        }
        (2..)
            .map(|n| format!("{base}-{n}"))
            .find(|candidate| !self.mods.iter().any(|m| &m.id == candidate))
            .unwrap_or(base)
    }

    /// Takes over VPKs that were placed in the addons folder by hand: they
    /// become regular library mods and the originals are removed.
    pub fn import_unmanaged(&mut self, file_names: &[String]) -> Result<Vec<InstalledMod>> {
        let game = self.game()?;
        let addons = game.addons();
        let manifest = deploy::load_manifest(&addons);
        let unmanaged = deploy::unmanaged_files(&addons, &manifest);
        let mut imported = Vec::new();
        for name in file_names {
            if !unmanaged.contains(name) {
                return Err(Error::invalid(format!(
                    "{name} is not an unmanaged VPK in the addons folder"
                )));
            }
            let source = addons.join(name);
            let slot = deploy::slot_of(name).unwrap_or(0);
            let meta = ModMeta {
                name: format!("Imported pak{slot:02}"),
                source: Some(ModSource::Local {
                    original_path: source.display().to_string(),
                }),
                ..ModMeta::default()
            };
            let chunks = deploy::unmanaged_chunks(&addons, &manifest, slot);
            let installed = self.install(&source, meta, None)?;
            // Remove the originals (directory file and its chunks).
            util::remove_file_if_exists(&source)?;
            for chunk in &chunks {
                util::remove_file_if_exists(&addons.join(chunk))?;
            }
            log::info!(
                "took over {name} from the addons folder as mod \"{}\" ({})",
                installed.name,
                installed.id
            );
            imported.push(installed);
        }
        Ok(imported)
    }

    /// The VPKs in the addons folder that DCMM did not put there, with what
    /// can be told about each from its files (for reviewing them).
    pub fn unmanaged_details(&mut self) -> Result<Vec<UnmanagedFile>> {
        let game = self.game()?;
        let addons = game.addons();
        let manifest = deploy::load_manifest(&addons);
        let names = deploy::unmanaged_files(&addons, &manifest);
        let details: Vec<UnmanagedFile> = names
            .into_iter()
            .map(|name| self.describe_unmanaged(&addons, &manifest, name))
            .collect();
        log::debug!("reviewing {} unmanaged VPK(s) in the addons folder", details.len());
        Ok(details)
    }

    pub(super) fn describe_unmanaged(&self, addons: &Path, manifest: &deploy::Manifest, name: String) -> UnmanagedFile {
        let path = addons.join(&name);
        let chunks = deploy::unmanaged_chunks(addons, manifest, deploy::slot_of(&name).unwrap_or(0));
        let meta = fs::metadata(&path).ok();
        let size = meta.as_ref().map_or(0, |m| m.len())
            + chunks
                .iter()
                .map(|c| fs::metadata(addons.join(c)).map_or(0, |m| m.len()))
                .sum::<u64>();
        let modified = meta
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs() as i64);
        let mut file = UnmanagedFile {
            name,
            path: path.display().to_string(),
            chunks,
            size,
            modified,
            kind: None,
            hero: None,
            entries: None,
            problem: None,
        };
        match vpk::read_directory(&path) {
            Ok(directory) => {
                let paths = || directory.entries.iter().map(|e| e.path.as_str());
                file.kind = Some(heroes::kind_of(paths()));
                file.hero = self.heroes.detect(paths());
                file.entries = Some(directory.entries.len());
            }
            Err(e) => {
                log::warn!("could not read the unmanaged VPK {}: {e}", file.name);
                file.problem = Some(e.to_string());
            }
        }
        file
    }

    /// Deletes VPKs that DCMM did not put in the addons folder, each with its
    /// chunk files. Only files that are unmanaged are touched; anything else
    /// is an error and nothing is deleted. This cannot be undone.
    pub fn delete_unmanaged(&mut self, file_names: &[String]) -> Result<usize> {
        let game = self.game()?;
        let addons = game.addons();
        let manifest = deploy::load_manifest(&addons);
        let unmanaged = deploy::unmanaged_files(&addons, &manifest);
        if let Some(name) = file_names.iter().find(|n| !unmanaged.contains(n)) {
            return Err(Error::invalid(format!("{name} is not an unmanaged VPK in the addons folder")));
        }
        for name in file_names {
            let chunks = deploy::unmanaged_chunks(&addons, &manifest, deploy::slot_of(name).unwrap_or(0));
            util::remove_file_if_exists(&addons.join(name))?;
            for chunk in &chunks {
                util::remove_file_if_exists(&addons.join(chunk))?;
            }
            log::info!(
                "deleted {name} from the addons folder{}",
                if chunks.is_empty() { String::new() } else { format!(" with {} chunk file(s)", chunks.len()) }
            );
        }
        Ok(file_names.len())
    }

    /// What a selection for "Add local mod" holds: an archive (read when it
    /// is added), or VPKs and folders, each VPK read now for its kind and hero.
    pub fn preview_local(&self, paths: &[PathBuf]) -> Result<LocalPreview> {
        let first = paths.first().ok_or_else(|| Error::invalid("no files were chosen"))?;
        if paths.len() == 1 && first.is_file() && archive::sniff(first)? != archive::ArchiveKind::Vpk {
            return Ok(LocalPreview {
                archive: Some(first.display().to_string()),
                parts: Vec::new(),
                name: suggested_name(first),
                kind: None,
                hero: None,
                fonts: Vec::new(),
            });
        }
        let planned = archive::plan_vpk_parts(paths)?;
        let mut all: Vec<String> = Vec::new();
        let mut parts = Vec::with_capacity(planned.len());
        for p in planned {
            let mut part = LocalPart {
                label: p.label,
                path: p.path.display().to_string(),
                chunks: p.chunks.len(),
                size: p.size,
                kind: None,
                hero: None,
                entries: None,
                problem: None,
            };
            match vpk::read_directory(&p.path) {
                Ok(directory) => {
                    let names = || directory.entries.iter().map(|e| e.path.as_str());
                    part.kind = Some(heroes::kind_of(names()));
                    part.hero = self.heroes.detect(names());
                    part.entries = Some(directory.entries.len());
                    all.extend(directory.entries.iter().map(|e| e.path.clone()));
                }
                Err(e) => {
                    log::warn!("could not read {}: {e}", part.label);
                    part.problem = Some(e.to_string());
                }
            }
            parts.push(part);
        }
        let names = || all.iter().map(String::as_str);
        log::info!("add local mod: {} VPK(s) chosen from {} place(s)", parts.len(), paths.len());
        Ok(LocalPreview {
            archive: None,
            name: suggested_name(first),
            kind: (!all.is_empty()).then(|| heroes::kind_of(names())),
            hero: self.heroes.detect(names()),
            parts,
            fonts: fonts::in_folders(paths).iter().map(|p| p.display().to_string()).collect(),
        })
    }

    /// "Add local mod": adds the archive, or the chosen VPKs as one mod in
    /// the order given, or each VPK as a mod of its own (named after its
    /// file), with the details given. Separate mods that cannot be added are
    /// listed in `failed`; the others are still added.
    pub fn add_local(&mut self, request: &LocalModRequest, enable_new: bool) -> Result<LocalAdded> {
        check_cover(request.thumbnail.as_deref())?;
        let clean = |value: &Option<String>| value.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
        let meta = |name: String, origin: String| ModMeta {
            name,
            category: clean(&request.category),
            hero: clean(&request.hero),
            thumbnail: request.thumbnail.clone(),
            description: clean(&request.description),
            source: Some(ModSource::Local { original_path: origin }),
            ..ModMeta::default()
        };
        let name = request.name.trim().to_string();
        let mut added = LocalAdded::default();
        if let Some(archive) = &request.archive {
            if !request.parts.is_empty() {
                return Err(Error::invalid("an archive is added on its own, not together with other files"));
            }
            if name.is_empty() {
                return Err(Error::invalid("the mod needs a name"));
            }
            added.mods.push(self.install_as(Path::new(archive), meta(name, archive.clone()), None, enable_new)?);
            return Ok(added);
        }
        if request.parts.is_empty() {
            return Err(Error::invalid("no files were chosen"));
        }
        let parts: Vec<(String, PathBuf)> = request.parts.iter().map(|p| (p.label.clone(), PathBuf::from(&p.path))).collect();
        if request.separate {
            for part in &parts {
                let origin = part.1.display().to_string();
                match self.install_parts(std::slice::from_ref(part), meta(name_from_label(&part.0), origin), enable_new) {
                    Ok(m) => added.mods.push(m),
                    Err(e) => {
                        log::warn!("add local mod: {} was not added: {e}", part.0);
                        added.failed.push((part.0.clone(), e.to_string()));
                    }
                }
            }
            if added.mods.is_empty() {
                let reason = added.failed.first().map(|(_, e)| e.clone()).unwrap_or_default();
                return Err(Error::invalid(format!("nothing could be added: {reason}")));
            }
            return Ok(added);
        }
        if name.is_empty() {
            return Err(Error::invalid("the mod needs a name"));
        }
        let origin = parts[0].1.parent().unwrap_or(&parts[0].1).display().to_string();
        let font_files: Vec<PathBuf> = request.fonts.iter().map(PathBuf::from).collect();
        added.mods.push(self.install_from(InstallFrom::Parts(&parts, &font_files), meta(name, origin), None, None, enable_new)?);
        Ok(added)
    }

    /// "Replace files": puts new files in place of a mod's VPKs. The mod
    /// keeps its name, hero, details, place in the load order and on/off
    /// state, and a VPK of the same name keeps its own on/off state. The old
    /// files are kept as a backup when "Keep the previous version when
    /// updating a mod" is on. Only mods added from files: a GameBanana mod's
    /// files change with its updates.
    pub fn replace_local(&mut self, request: &ReplaceRequest) -> Result<InstalledMod> {
        let existing = self.get_mod(&request.id)?;
        let (id, name) = (existing.id.clone(), existing.name.clone());
        if !matches!(existing.source, ModSource::Local { .. }) {
            return Err(Error::invalid(format!(
                "\"{name}\" comes from GameBanana, so its files change with its updates"
            )));
        }
        let (from, origin) = match (&request.archive, request.parts.first()) {
            (Some(_), Some(_)) => {
                return Err(Error::invalid("an archive is added on its own, not together with other files"))
            }
            (Some(archive), None) => (None, archive.clone()),
            (None, Some(first)) => (
                Some(request.parts.iter().map(|p| (p.label.clone(), PathBuf::from(&p.path))).collect::<Vec<_>>()),
                PathBuf::from(&first.path).parent().map(|p| p.display().to_string()).unwrap_or_else(|| first.path.clone()),
            ),
            (None, None) => return Err(Error::invalid("no files were chosen")),
        };
        log::info!("replacing the files of \"{name}\" ({id}) with files from {origin}");
        let font_files: Vec<PathBuf> = request.fonts.iter().map(PathBuf::from).collect();
        let meta = ModMeta {
            source: Some(ModSource::Local { original_path: origin.clone() }),
            ..ModMeta::default()
        };
        match from {
            Some(parts) => self.install_from(InstallFrom::Parts(&parts, &font_files), meta, Some(&id), None, true),
            None => self.install_as(Path::new(&origin), meta, Some(&id), true),
        }
    }

    /// Whether new builds can take the place of a mod's files: those of a
    /// GameBanana mod change with its updates.
    pub fn can_take_builds(&self, id: &str) -> Result<()> {
        let existing = self.get_mod(id)?;
        if matches!(existing.source, ModSource::Local { .. }) {
            return Ok(());
        }
        Err(Error::invalid(format!("\"{}\" comes from GameBanana, so its files change with its updates", existing.name)))
    }

    /// Puts a new build of a mod that is being made (see [`crate::follow`])
    /// into the library: in place of the files of `id`, or as a new mod with
    /// that name. `vpk`: its name in the mod, and the file. `origin`: what is
    /// followed.
    pub fn take_build(&mut self, id: Option<&str>, name: &str, vpk: &(String, PathBuf), origin: &Path) -> Result<InstalledMod> {
        if let Some(id) = id {
            self.can_take_builds(id)?;
        }
        let meta = ModMeta { name: name.trim().to_string(), source: Some(ModSource::Local { original_path: origin.display().to_string() }), ..ModMeta::default() };
        self.install_from(InstallFrom::Build(vpk, origin), meta, id, None, true)
    }
}

/// Where the VPKs of an install come from.
pub(super) enum InstallFrom<'a> {
    /// A downloaded or chosen archive, or one bare VPK.
    File(&'a Path),
    /// VPKs chosen by hand, in order, with their names in the mod.
    /// The second: fonts that go with them.
    Parts(&'a [(String, PathBuf)], &'a [PathBuf]),
    /// VPKs from DCMM's own storage, for a mod made out of others.
    Own(&'a [archive::VpkPart]),
    /// The VPK of a mod that is being made, with its name in the mod, and
    /// what it came from. Earlier builds are not kept.
    Build(&'a (String, PathBuf), &'a Path),
}

impl InstallFrom<'_> {
    /// The path errors and the log name.
    fn origin(&self) -> PathBuf {
        match self {
            InstallFrom::File(path) => path.to_path_buf(),
            InstallFrom::Parts(parts, _) => parts.first().map(|p| p.1.clone()).unwrap_or_default(),
            InstallFrom::Own(parts) => parts.first().map(|p| p.path.clone()).unwrap_or_default(),
            InstallFrom::Build(_, origin) => origin.to_path_buf(),
        }
    }
}

/// What "Add local mod" added, and the separate mods it could not add.
#[derive(Debug, Default)]
pub struct LocalAdded {
    pub mods: Vec<InstalledMod>,
    /// `(the VPK's name, why)`.
    pub failed: Vec<(String, String)>,
}

/// A name to start from: `Haze Miku` from `Haze Miku.zip` or the folder
/// `Haze Miku`, `haze_miku` from `haze_miku_dir.vpk`.
pub(super) fn suggested_name(path: &Path) -> String {
    let stem = if path.is_dir() { path.file_name() } else { path.file_stem() };
    let stem = stem.map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let cut = if stem.to_ascii_lowercase().ends_with("_dir") { &stem[..stem.len() - 4] } else { stem.as_str() };
    let name = cut.trim();
    if name.is_empty() { "Local mod".to_string() } else { name.to_string() }
}

/// The name of a separate mod made from one VPK: its file's name, or for a
/// numbered `pakNN_dir.vpk` inside a folder, the folder's (`Red/pak01_dir.vpk`
/// is "Red").
fn name_from_label(label: &str) -> String {
    let (folder, file) = label.rsplit_once('/').unwrap_or(("", label));
    let stem = suggested_name(Path::new(file));
    let numbered = stem.len() == 5 && stem.to_ascii_lowercase().starts_with("pak") && stem[3..].chars().all(|c| c.is_ascii_digit());
    match folder.rsplit('/').next() {
        Some(last) if numbered && !last.is_empty() => last.to_string(),
        _ => stem,
    }
}

/// Groups extracted `.vpk` files into units: each `*_dir.vpk` with its
/// numbered chunks, and every other `.vpk` on its own.
pub(crate) fn stage_units(extracted: Vec<ExtractedVpk>, source: &Path) -> Result<Vec<StagedUnit>> {
    // (folder, lower-case stem) of every directory VPK
    let split = |archive_path: &str| -> (String, String) {
        match archive_path.rsplit_once('/') {
            Some((folder, file)) => (folder.to_string(), file.to_string()),
            None => (String::new(), archive_path.to_string()),
        }
    };
    let dir_keys: Vec<(String, String)> = extracted
        .iter()
        .filter_map(|e| {
            let (folder, file) = split(&e.archive_path);
            let stem = file.to_ascii_lowercase().strip_suffix("_dir.vpk")?.to_string();
            Some((folder, stem))
        })
        .collect();

    // A chunk is `<stem>_NNN.vpk` next to `<stem>_dir.vpk`.
    let chunk_of = |e: &ExtractedVpk| -> Option<(String, String, u32)> {
        let (folder, file) = split(&e.archive_path);
        let lower = file.to_ascii_lowercase();
        let base = lower.strip_suffix(".vpk")?;
        let (stem, number) = base.rsplit_once('_')?;
        if number.len() != 3 || !number.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        let key = (folder, stem.to_string());
        dir_keys
            .contains(&key)
            .then(|| (key.0, key.1, number.parse().unwrap_or(0)))
    };

    let mut chunks: Vec<(String, String, u32, PathBuf, u64)> = Vec::new();
    let mut mains: Vec<&ExtractedVpk> = Vec::new();
    for e in &extracted {
        match chunk_of(e) {
            Some((folder, stem, number)) => chunks.push((folder, stem, number, e.file.clone(), e.size)),
            None => mains.push(e),
        }
    }
    chunks.sort();

    let mut units = Vec::new();
    let mut first_error: Option<Error> = None;
    for main in mains {
        let directory = match vpk::read_directory(&main.file) {
            Ok(d) => d,
            Err(e) => {
                // Named as in the archive; where DCMM unpacked it says nothing to anybody.
                let e = match e {
                    Error::Vpk { reason, .. } => Error::Vpk { path: PathBuf::from(&main.archive_path), reason },
                    other => other,
                };
                log::warn!("skipping {}: {e}", main.archive_path);
                first_error.get_or_insert(e);
                continue;
            }
        };
        let (folder, file) = split(&main.archive_path);
        let stem = file
            .to_ascii_lowercase()
            .strip_suffix("_dir.vpk")
            .map(str::to_string);
        let own_chunks: Vec<(u32, PathBuf, u64)> = match &stem {
            Some(stem) => chunks
                .iter()
                .filter(|(f, s, ..)| f == &folder && s == stem)
                .map(|(_, _, n, p, size)| (*n, p.clone(), *size))
                .collect(),
            None => Vec::new(),
        };
        // Every chunk the directory refers to must be present, in sequence.
        if let Some(max) = directory.max_chunk_index() {
            let complete = (0..=max as u32).all(|n| own_chunks.iter().any(|(c, ..)| *c == n));
            if !complete {
                let e = Error::Vpk {
                    path: PathBuf::from(&main.archive_path),
                    reason: format!(
                        "it needs chunk files _000 to _{max:03} which are missing from the download"
                    ),
                };
                log::warn!("skipping {}: {e}", main.archive_path);
                first_error.get_or_insert(e);
                continue;
            }
        }
        let needed = directory.max_chunk_index().map(|m| m as usize + 1).unwrap_or(0);
        let used: Vec<&(u32, PathBuf, u64)> = own_chunks.iter().take(needed).collect();
        units.push(StagedUnit {
            label: main.archive_path.clone(),
            dir_file: main.file.clone(),
            size: main.size + used.iter().map(|(_, _, s)| s).sum::<u64>(),
            chunks: used.iter().map(|(_, p, _)| p.clone()).collect(),
            entries: directory.entries.iter().map(IndexEntry::from).collect(),
        });
    }

    if units.is_empty() {
        return Err(first_error.unwrap_or_else(|| {
            Error::NoVpkFound(
                source
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
            )
        }));
    }
    Ok(units)
}

/// Moves staged units into `dir` under collision-free names and describes them.
/// The number in a storage name (`u03_pak01_dir.vpk`, `u03_chunk_000.vpk`).
pub(super) fn storage_number(name: &str) -> Option<usize> {
    let digits: String = name.strip_prefix('u')?.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

/// Moves staged units into `dir` under collision-free names, numbered from
/// `first` (VPKs the mod keeps hold the numbers below), and describes them.
/// A unit named like one of `previous` takes over whether that was in use.
fn build_units(
    staged: &[StagedUnit],
    dir: &Path,
    previous: &[VpkUnit],
    first: usize,
) -> Result<(Vec<VpkUnit>, ModIndex)> {
    let mut units = Vec::with_capacity(staged.len());
    let mut index = ModIndex::default();
    for (n, unit) in staged.iter().enumerate() {
        let n = first + n;
        let base = unit.label.rsplit('/').next().unwrap_or(&unit.label);
        let file = format!("u{n:02}_{}", util::sanitize_file_name(base));
        util::move_file(&unit.dir_file, &dir.join(&file))?;
        let mut chunk_names = Vec::with_capacity(unit.chunks.len());
        for (c, chunk) in unit.chunks.iter().enumerate() {
            let name = format!("u{n:02}_chunk_{c:03}.vpk");
            util::move_file(chunk, &dir.join(&name))?;
            chunk_names.push(name);
        }
        // Keep the user's file selection across updates when labels match.
        let enabled = previous.iter().find(|u| u.label == unit.label).map(|u| u.enabled).unwrap_or(true);
        units.push(VpkUnit {
            label: unit.label.clone(),
            file,
            chunks: chunk_names,
            enabled,
            size: unit.size,
            entry_count: unit.entries.len() as u32,
            folders: heroes::folder_counts(unit.entries.iter().map(|e| e.0.as_str())),
            part: None,
        });
        index.units.push(unit.entries.clone());
    }
    Ok((units, index))
}
