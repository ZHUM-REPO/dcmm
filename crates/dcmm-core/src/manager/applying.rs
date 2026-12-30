//! Bringing the game folder in line with the profile.

use super::*;

impl Manager {
    /// Enabled VPK units of the active profile, in load order.
    pub(crate) fn desired_units(&self) -> Vec<DesiredUnit> {
        let mut out = Vec::new();
        for entry in &self.profiles.active().entries {
            if !entry.enabled {
                continue;
            }
            let Some(m) = self.mods.iter().find(|m| m.id == entry.mod_id) else {
                continue;
            };
            // A mod whose files are gone cannot be placed in the game.
            if self.files_missing(m) {
                log::debug!("mod \"{}\" ({}) is left out of the game folder: files missing", m.name, m.id);
                continue;
            }
            let dir = self.paths.mod_dir(&m.id);
            for (index, unit) in m.enabled_units() {
                out.push(DesiredUnit {
                    mod_id: m.id.clone(),
                    unit: index,
                    dir_file: dir.join(&unit.file),
                    chunk_files: unit.chunks.iter().map(|c| dir.join(c)).collect(),
                });
            }
        }
        out
    }

    /// Syncs the addons folder with the active profile, with the fixes for
    /// outdated mods (if any) ahead of every mod.
    pub fn deploy(&mut self) -> Result<DeployReport> {
        let game = self.game()?;
        self.files_ready()?;
        // What a write that was cut off, or that Windows did not let through, left there.
        for folder in [game.citadel(), game.cfg_dir(), game.addons()] {
            util::tidy_temp_files(&folder);
        }
        let mut desired = Vec::new();
        match self.live_unit(&game, true) {
            Ok(unit) => desired.extend(unit.map(|(unit, _)| unit)),
            Err(e) => log::warn!("live view: its VPK could not be made, deploying without it: {e}"),
        }
        match self.fixes_unit(&game, true) {
            Ok(Some((unit, _))) => desired.push(unit),
            Ok(None) => {}
            // The game works without the fixes, so they do not stop the mods.
            Err(e) => log::warn!("health: the fixes could not be built, deploying without them: {e}"),
        }
        desired.extend(self.desired_units());
        let prefer_link = self.settings.deploy_method == DeployMethod::Auto;
        let report = deploy::deploy_all(&game.addon_folders(), &self.profiles.active().name, &desired, prefer_link)?;
        // The folders after the first are listed in gameinfo.gi only while
        // there is something in them, and this may just have changed.
        gameinfo::follow_folders(&game, &self.gameinfo_backup_dir())?;
        self.sync_fonts(&game);
        Ok(report)
    }

    /// Would [`Manager::deploy`] change anything? `None` if the game is unknown.
    pub fn deploy_status(&mut self) -> Option<DeployStatus> {
        let game = self.game().ok()?;
        if !self.paths.files_ready() {
            // Nothing can be applied until the files are back.
            let folders = game.addon_folders();
            return Some(DeployStatus {
                in_sync: true,
                pending: 0,
                deployed: folders.iter().map(|f| deploy::load_manifest(f).units.len()).sum(),
                unmanaged: deploy::unmanaged_files(&folders[0], &deploy::load_manifest(&folders[0])),
            });
        }
        let mut desired = Vec::new();
        let mut stale_fixes = false;
        if let Ok(Some((unit, current))) = self.live_unit(&game, false) {
            desired.push(unit);
            stale_fixes = !current;
        }
        if let Ok(Some((unit, current))) = self.fixes_unit(&game, false) {
            desired.push(unit);
            stale_fixes |= !current;
        }
        desired.extend(self.desired_units());
        let mut status = deploy::status_all(&game.addon_folders(), &desired);
        if stale_fixes && status.in_sync {
            // The fixes VPK has to be built again (the game or a mod changed).
            status.in_sync = false;
            status.pending += 1;
        }
        if status.in_sync && !self.fonts_right(&game) {
            status.in_sync = false;
            status.pending += 1;
        }
        Some(status)
    }

    /// The VPK that makes the game's top bar write down what it shows, `None`
    /// while the live view is switched off. With `build`, it is made if it is
    /// missing; without, the flag says whether it is there.
    pub(super) fn live_unit(&mut self, game: &GamePaths, build: bool) -> Result<Option<(DesiredUnit, bool)>> {
        let folder = self.paths.live_dir();
        let others = |but: Option<&str>| {
            let files = util::entries(&folder);
            files.into_iter().filter(|f| but != f.file_name().to_str()).filter_map(|f| util::remove_file_if_exists(&f.path()).err()).for_each(|e| log::warn!("live view: {e}"));
        };
        if !self.settings.live_view {
            if build {
                others(None);
            }
            return Ok(None);
        }
        let Some((crc, from, archives)) = self.top_bar(game) else {
            return Err(Error::invalid("the game has no top bar as DCMM knows it"));
        };
        let name = live::file_name(crc);
        let file = folder.join(&name);
        if build && !file.is_file() {
            let layout = crate::preview::Sources { archives }.one(live::LAYOUT).ok_or_else(|| Error::invalid(format!("{} could not be read", live::LAYOUT)))?;
            let files = live::files(&layout).map_err(Error::invalid)?;
            fs::create_dir_all(&folder).ctx("create folder", &folder)?;
            vpk::write_vpk(&file, &files)?;
            others(Some(&name));
            log::info!("live view: made {name} of the top bar of {}", from.as_deref().map_or("the game".to_string(), |id| format!("mod {id}")));
        }
        let made = file.is_file();
        Ok(Some((DesiredUnit { mod_id: live::UNIT_ID.to_string(), unit: 0, dir_file: file, chunk_files: Vec::new() }, made)))
    }

    /// The top bar's layout that the game uses: that of the first mod which
    /// brings one, or the game's own. Its checksum, the mod, and where to read
    /// it.
    pub(super) fn top_bar(&mut self, game: &GamePaths) -> Option<(u32, Option<String>, Vec<crate::preview::Archive>)> {
        let ids: Vec<String> = self.profiles.active().entries.iter().filter(|e| e.enabled).map(|e| e.mod_id.clone()).collect();
        for id in ids {
            let Ok(m) = self.get_mod(&id) else { continue };
            let units: Vec<usize> = m.enabled_units().map(|(i, _)| i).collect();
            let Ok(index) = self.index(&id) else { continue };
            let found = units.iter().find_map(|u| index.units.get(*u)?.iter().find(|e| e.0 == live::LAYOUT).map(|e| (*u, e.1)));
            if let Some((unit, crc)) = found {
                let archive = self.preview_archives(&id).ok()?.swap_remove(unit);
                return Some((crc, Some(id), vec![archive]));
            }
        }
        let dir = game.citadel().join("pak01_dir.vpk");
        let about = fs::metadata(&dir).ok()?;
        let stamp = (util::mtime_millis(&about), about.len());
        if self.game_bar.is_none_or(|(known, _)| known != stamp) {
            let entries = vpk::list_in(&dir, |folder, kind| folder == "panorama/layout" && kind == "vxml_c").inspect_err(|e| log::warn!("the game's own top bar is not known: {e}")).unwrap_or_default();
            self.game_bar = Some((stamp, entries.iter().find(|e| e.path == live::LAYOUT).map(|e| e.crc)));
        }
        let crc = self.game_bar?.1?;
        Some((crc, None, vec![crate::preview::Archive::of_game(dir)]))
    }

    /// Files that fixes put where the mod itself has none, by mod: a hero's
    /// former model in the place of the present one.
    pub(super) fn placed_files(&mut self) -> Vec<(String, IndexEntry)> {
        let Ok(citadel) = self.game().map(|g| g.citadel()) else { return Vec::new() };
        let mods = self.active_check_mods(false);
        let placed = self.health.placed(&citadel, &mods, &self.fixes, self.settings.auto_fix_mods);
        placed
            .into_iter()
            .filter_map(|(id, from, to)| {
                let was = self.index_cache.get(&id)?.units.iter().flatten().find(|e| e.0 == from)?;
                Some((id, IndexEntry(to, was.1, was.2)))
            })
            .collect()
    }

    /// Conflicts between the enabled mods of the active profile.
    pub fn conflicts(&mut self) -> Result<Vec<Conflict>> {
        let order: Vec<(String, Vec<usize>)> = self
            .profiles
            .active()
            .entries
            .iter()
            .filter(|e| e.enabled)
            .filter_map(|e| self.mods.iter().find(|m| m.id == e.mod_id))
            .filter(|m| !self.files_missing(m))
            .map(|m| (m.id.clone(), m.enabled_units().map(|(i, _)| i).collect()))
            .collect();
        for (id, _) in &order {
            self.index(id)?;
        }
        let placed = self.placed_files();
        let lists: Vec<(&str, Vec<&IndexEntry>)> = order
            .iter()
            .map(|(id, units)| {
                let index = &self.index_cache[id];
                let entries = units
                    .iter()
                    .filter_map(|u| index.units.get(*u))
                    .flatten()
                    .chain(placed.iter().filter(|(m, _)| m == id).map(|(_, entry)| entry))
                    .collect();
                (id.as_str(), entries)
            })
            .collect();
        let mut found = conflicts::find_conflicts(&lists);
        self.mark_tables(&mut found);
        Ok(found)
    }

    /// Says of each conflict which of the game's tables DCMM can put
    /// together, and whether it does.
    pub(super) fn mark_tables(&mut self, found: &mut [Conflict]) {
        if found.is_empty() {
            return;
        }
        let Ok(citadel) = self.game().map(|g| g.citadel()) else { return };
        let mods = self.active_check_mods(false);
        if mods.iter().filter(|m| m.has_tables()).count() < 2 {
            return;
        }
        let shared = self.health.shared_tables(&citadel, &mods, &self.fixes, self.settings.auto_fix_mods);
        let plan = self.health.plan(&citadel, &mods, &self.fixes, self.settings.auto_fix_mods, self.settings.combine_tables);
        for conflict in found {
            let both = |table: &&health::SharedTable| table.mods.iter().any(|(id, _)| *id == conflict.winner) && table.mods.iter().any(|(id, adds)| *id == conflict.loser && *adds > 0);
            conflict.tables = shared.iter().filter(both).map(|t| t.path.clone()).collect();
            let made = |path: &String| plan.iter().any(|p| p.path == *path && [&conflict.winner, &conflict.loser].iter().all(|id| p.table_mods().contains(&id.as_str())));
            conflict.combined = !conflict.tables.is_empty() && conflict.tables.iter().all(made);
        }
    }
}
