//! What is wrong with a mod, and its repair; what a report says.

use super::*;

/// A first look at mods, and at the tables of a new version of the game. It
/// reads much of both, which takes a while on a slow drive. So it needs nothing
/// of the library, and others can use that meanwhile.
pub struct FirstLook {
    twin: health::Twin,
    /// Which mods it was asked for.
    ids: Vec<String>,
    citadel: PathBuf,
    mods: Vec<CheckMod>,
    fixes: FixesState,
    auto_fix: bool,
}

impl FirstLook {
    /// `said` hears the number of the mod that is next.
    pub fn look(&mut self, said: &mut dyn FnMut(usize)) {
        let checker = &mut self.twin.checker;
        checker.note(&self.citadel);
        for (i, m) in self.mods.iter().enumerate() {
            said(i);
            checker.check(Some(&self.citadel), std::slice::from_ref(m), &self.fixes, self.auto_fix);
        }
        said(self.mods.len());
        if !self.mods.is_empty() {
            checker.lost(&self.citadel, &self.mods);
        }
    }
}

impl Manager {
    /// Prepares a first look at these mods. Until the library has learned
    /// what was seen nothing is said about them. `None`: the game is not known.
    pub fn first_look(&mut self, ids: &[String]) -> Option<FirstLook> {
        let citadel = self.game().ok()?.citadel();
        self.unseen.extend(ids.iter().cloned());
        let mut mods = Vec::with_capacity(ids.len());
        for id in ids {
            match self.check_mod(id) {
                Ok(m) => mods.push(m),
                Err(e) => log::warn!("health: mod {id} cannot be looked at: {e}"),
            }
        }
        Some(FirstLook { twin: self.health.twin(), ids: ids.to_vec(), citadel, mods, fixes: self.fixes.clone(), auto_fix: self.settings.auto_fix_mods })
    }

    /// Finds the mods that need a first look, because they or the game changed
    /// since the last one. Until then nothing is said about them.
    pub fn await_first_look(&mut self) {
        let Ok(citadel) = self.game().map(|g| g.citadel()) else { return };
        let ids: Vec<String> = self.mods.iter().filter(|m| !self.files_missing(m)).map(|m| m.id.clone()).collect();
        for id in ids {
            // quiet: the check says it of one that cannot be read.
            if self.check_mod(&id).is_ok_and(|m| !self.health.knows(&citadel, &m)) {
                self.unseen.insert(id);
            }
        }
        if !self.unseen.is_empty() {
            log::info!("health: {} of {} mod(s) wait for a look at them", self.unseen.len(), self.mods.len());
        }
    }

    /// The mods that wait for their first look.
    pub fn unseen(&self) -> Vec<String> {
        self.unseen.iter().cloned().collect()
    }

    /// Takes over what was seen.
    pub fn learn(&mut self, seen: FirstLook) {
        self.health.learn(seen.twin);
        self.no_longer_unseen(&seen.ids);
    }

    /// From now on something is said about these mods, also when their first
    /// look did not get to its end.
    pub fn no_longer_unseen(&mut self, ids: &[String]) {
        self.unseen.retain(|id| !ids.contains(id));
    }

    /// What the checker needs to know about a mod: its switched-on VPKs and
    /// the in-game text files in each.
    pub(super) fn check_mod(&mut self, id: &str) -> Result<CheckMod> {
        let pick = |entries: &[IndexEntry], keep: fn(&str) -> bool| -> Vec<String> {
            entries.iter().filter(|IndexEntry(path, _, _)| keep(path)).map(|IndexEntry(path, _, _)| path.clone()).collect()
        };
        let found: Vec<[Vec<String>; 6]> = self
            .index(id)?
            .units
            .iter()
            .map(|entries| {
                [
                    pick(entries, crate::langfile::is_text_path),
                    pick(entries, crate::modelfix::is_hero_model),
                    pick(entries, crate::tables::is_table),
                    pick(entries, |p| p.ends_with(".vnmskel_c")),
                    pick(entries, |p| p.ends_with(".vnmclip_c")),
                    pick(entries, crate::layouts::is_layout),
                ]
            })
            .collect();
        let dir = self.paths.mod_dir(id);
        let units: Vec<CheckUnit> = self
            .get_mod(id)?
            .enabled_units()
            .map(|(i, unit)| {
                let [text_paths, model_paths, table_paths, skeleton_paths, clip_paths, layout_paths] = found.get(i).cloned().unwrap_or_default();
                CheckUnit { unit: i, dir_file: dir.join(&unit.file), chunk_files: unit.chunks.iter().map(|c| dir.join(c)).collect(), text_paths, model_paths, table_paths, skeleton_paths, clip_paths, layout_paths }
            })
            .collect();
        let mut m = CheckMod { id: id.to_string(), units, files: HashSet::new() };
        if m.has_tables() || m.has_models() {
            self.name_files(&mut m);
        }
        Ok(m)
    }

    /// Fills in the files a table or a model can point to.
    pub(super) fn name_files(&mut self, m: &mut CheckMod) {
        let on: Vec<usize> = m.units.iter().map(|u| u.unit).collect();
        if let Ok(index) = self.index(&m.id) {
            let entries = on.iter().filter_map(|i| index.units.get(*i)).flatten();
            m.files = entries.filter(|IndexEntry(path, _, _)| crate::tables::can_point_to(path) || crate::revive::moves_models(path)).map(|IndexEntry(path, _, _)| path.clone()).collect();
        }
    }

    /// Checks every installed mod against the current game (a mod whose
    /// files are missing cannot be checked).
    pub fn mod_health(&mut self) -> Vec<ModHealth> {
        let citadel = self.game().ok().map(|g| g.citadel());
        let ids: Vec<String> = self.mods.iter().filter(|m| !self.unseen.contains(&m.id) && !self.files_missing(m)).map(|m| m.id.clone()).collect();
        let mut out = Vec::with_capacity(ids.len());
        let mut checked = Vec::with_capacity(ids.len());
        for id in ids {
            match self.check_mod(&id) {
                Ok(m) => {
                    out.extend(self.health.check(citadel.as_deref(), std::slice::from_ref(&m), &self.fixes, self.settings.auto_fix_mods));
                    checked.push(m);
                }
                Err(e) => {
                    log::warn!("health: mod {id} could not be checked: {e}");
                    out.push(ModHealth {
                        mod_id: id.clone(),
                        status: health::HealthStatus::Unchecked,
                        choice: self.fixes.choice(&id),
                        outdated_text: Vec::new(),
                        outdated_models: Vec::new(),
                        outdated_tables: Vec::new(),
                        outdated_skeletons: Vec::new(),
                        outdated_layouts: Vec::new(),
                        lost_files: Vec::new(),
                        note: Some(format!("Its files could not be read: {e}")),
                    });
                }
            }
        }
        if let Some(citadel) = &citadel {
            self.find_lost_files(citadel, &checked, &mut out);
        }
        self.health.keep(&self.mods.iter().map(|m| m.id.as_str()).collect());
        // Heroes by the names players know.
        let heroes = &self.heroes;
        let named = |row: &mut String| {
            if let Some(name) = row.strip_prefix("hero_").and_then(|code| heroes.name(code)) {
                *row = name.to_string();
            }
        };
        for health in &mut out {
            health.outdated_tables.iter_mut().flat_map(|t| t.examples.iter_mut().chain(&mut t.own_rows)).for_each(named);
            health.outdated_models.iter_mut().filter_map(|m| m.former.as_mut()).for_each(named);
        }
        let count = |s| out.iter().filter(|h| h.status == s).count();
        log::debug!(
            "health: {} mod(s) checked: {} fixable, {} fixed, {} with original files, {} not checked",
            out.len(),
            count(health::HealthStatus::Fixable),
            count(health::HealthStatus::Fixed),
            count(health::HealthStatus::OriginalFiles),
            count(health::HealthStatus::Unchecked)
        );
        out
    }

    /// Sets what to do with outdated mods: fix them, keep their original
    /// files, or ask (the default). Unknown ids are an error and nothing changes.
    pub fn set_fix_choice(&mut self, ids: &[String], choice: FixChoice) -> Result<()> {
        for id in ids {
            self.get_mod(id)?;
        }
        for id in ids {
            self.fixes.set(id, choice);
        }
        self.save_fixes()?;
        log::info!("health: {} mod(s) set to {choice:?}: {}", ids.len(), ids.join(", "));
        Ok(())
    }

    /// The switched-on mods of the active profile, in load order, as the
    /// checker sees them. `unseen`: also those that wait for their first look.
    pub(super) fn active_check_mods(&mut self, unseen: bool) -> Vec<CheckMod> {
        let ids: Vec<String> = self
            .profiles
            .active()
            .entries
            .iter()
            .filter(|e| e.enabled && (unseen || !self.unseen.contains(&e.mod_id)))
            .map(|e| e.mod_id.clone())
            .collect();
        let mut mods: Vec<CheckMod> = ids
            .iter()
            .filter_map(|id| match self.check_mod(id) {
                Ok(m) => Some(m),
                Err(e) => {
                    log::warn!("health: mod {id} is left out of the fixes: {e}");
                    None
                }
            })
            .collect();
        if mods.iter().any(CheckMod::has_tables) {
            // One mod's table may point to files of another.
            mods.iter_mut().filter(|m| !m.has_tables()).for_each(|m| self.name_files(m));
        }
        mods
    }

    /// The fixes VPK as a unit to deploy, `None` when no switched-on mod
    /// needs a fix. With `build`, the VPK is written if it is missing or out
    /// of date; without, the flag says whether the one on disk is current.
    pub(super) fn fixes_unit(&mut self, game: &GamePaths, build: bool) -> Result<Option<(DesiredUnit, bool)>> {
        let unit = |file: PathBuf| DesiredUnit { mod_id: health::FIXES_ID.to_string(), unit: 0, dir_file: file, chunk_files: Vec::new() };
        if !build && !self.unseen.is_empty() {
            // Not everything is known yet: what is there counts as right until it is.
            let file = self.paths.fixes_vpk();
            return Ok((self.fixes.built_key.is_some() && file.is_file()).then(|| (unit(file), true)));
        }
        let mods = self.active_check_mods(true);
        let plan = self
            .health
            .plan(&game.citadel(), &mods, &self.fixes, self.settings.auto_fix_mods, self.settings.combine_tables);
        if plan.is_empty() {
            if build && self.fixes.built_key.is_some() {
                // Nothing to fix any more: the old fixes VPK goes too.
                util::remove_file_if_exists(&self.paths.fixes_vpk())?;
                self.fixes.built_key = None;
                self.save_fixes()?;
                log::info!("health: no switched-on mod needs a fix any more; removed the fixes VPK");
            }
            return Ok(None);
        }
        let key = health::plan_key(&plan);
        let file = self.paths.fixes_vpk();
        let mut current = file.is_file() && self.fixes.built_key.as_deref() == Some(key.as_str());
        if build && !current {
            let files = health::build(&plan);
            if let Some(dir) = file.parent() {
                fs::create_dir_all(dir).ctx("create folder", dir)?;
            }
            vpk::write_vpk(&file, &files)?;
            self.fixes.built_key = Some(key);
            self.save_fixes()?;
            log::info!(
                "health: built {} with {} fixed file(s)",
                file.display(),
                files.len()
            );
            current = true;
        }
        Ok(Some((unit(file), current)))
    }

    /// How the game is set up right now. Kept for each time it runs, to tell
    /// after a crash what is different.
    pub fn setup(&mut self) -> Result<sessions::Setup> {
        let game = self.game()?;
        let addons = game.addons();
        let modded = self.game_status().gameinfo.is_some_and(|g| g.patched);
        let mods = self
            .profiles
            .active()
            .entries
            .iter()
            .filter(|e| e.enabled)
            .filter_map(|e| self.mods.iter().find(|m| m.id == e.mod_id))
            .filter(|m| !self.files_missing(m))
            .map(|m| {
                let files: Vec<String> = m
                    .enabled_units()
                    .map(|(_, u)| format!("{}/{}:{}", u.part.as_deref().unwrap_or_default(), u.file, u.size))
                    .collect();
                sessions::ModMark { id: m.id.clone(), name: m.name.clone(), files: files.join(",") }
            })
            .collect();
        let manifest = deploy::load_manifest(&addons);
        let others = deploy::unmanaged_files(&addons, &manifest)
            .into_iter()
            .map(|name| {
                let size = fs::metadata(addons.join(&name)).map_or(0, |m| m.len());
                format!("{name} ({})", util::human_size(size))
            })
            .collect();
        let autoexec = util::bytes_of(&game.autoexec()).map_or_else(String::new, |b| format!("{:08x}-{}", crc32fast::hash(&b), b.len()));
        Ok(sessions::Setup {
            build: steam::read_manifest(&game).and_then(|m| m.build),
            modded,
            mods,
            autoexec,
            performance: self.perf_mark(),
            launch: None,
            others,
        })
    }

    /// The mods of a session whose files its crash report names.
    pub fn crash_suspects(&mut self, setup: &sessions::Setup, dump: &Path) -> Vec<sessions::ModMark> {
        let named = sessions::read_dump(dump);
        if named.is_empty() {
            return Vec::new();
        }
        for mark in &setup.mods {
            // quiet: a mod removed since then cannot be looked into.
            let _ = self.index(&mark.id);
        }
        let placed = self.placed_files();
        let files = setup.mods.iter().filter_map(|mark| {
            let index = self.index_cache.get(&mark.id)?;
            let m = self.mods.iter().find(|m| m.id == mark.id)?;
            let paths = m
                .enabled_units()
                .filter_map(|(i, _)| index.units.get(i))
                .flatten()
                .chain(placed.iter().filter(|(id, _)| *id == mark.id).map(|(_, entry)| entry))
                .map(|e| e.0.as_str())
                .collect();
            Some((mark.clone(), paths))
        });
        sessions::suspects(&named, files)
    }
}
