//! Which fixes are due, and making the files for them.

use super::*;

impl PlannedFix {
    /// The mods whose changes go into a table; nothing for other fixes.
    pub fn table_mods(&self) -> Vec<&str> {
        match &self.kind {
            FixKind::Table { parts, .. } => parts.iter().map(|p| p.mod_id.as_str()).collect(),
            _ => Vec::new(),
        }
    }
}

/// Identifies what a plan's VPK holds: when it matches the key of the VPK
/// already built, nothing has to be written.
pub fn plan_key(plan: &[PlannedFix]) -> String {
    let mut key = format!("rules {RULES_VERSION}");
    for p in plan {
        key.push_str(&format!(
            "|{}<{}#{}:{}/{}:{}/{}",
            p.path, p.mod_id, p.unit, p.copy_sig.0, p.copy_sig.1, p.game_sig.0, p.game_sig.1
        ));
        if let FixKind::Model { from, .. } = &p.kind {
            key.push_str(&format!("={from}"));
        }
        if let FixKind::Games { clips, .. } = &p.kind {
            for (archive, paths) in clips {
                key.push_str(&format!("~{}/{}:{}", archive.sig.0, archive.sig.1, paths.len()));
            }
        }
        if let FixKind::Table { parts, .. } = &p.kind {
            for part in parts {
                // What is missing in the game may be in another mod or not,
                // so the number of changes counts as well.
                key.push_str(&format!("+{}#{}:{}/{}:{}", part.mod_id, part.unit, part.copy_sig.0, part.copy_sig.1, part.own.len()));
            }
        }
    }
    key
}

/// The game's table with the changes of these mods, and how many they are.
fn fixed_table(path: &str, parts: &[TablePart], pak: &Path) -> std::result::Result<(Vec<u8>, usize), String> {
    let most = tables::MAX_TABLE_BYTES;
    let mut copies = Vec::new();
    for part in parts {
        let mut files = vpk::read_files(&part.dir_file, &part.chunk_files, |f| f == path, most).map_err(|e| e.to_string())?;
        copies.push(files.pop().ok_or_else(|| format!("it is no longer in mod {}", part.mod_id))?.1);
    }
    let game = vpk::read_named(pak, |i| vpk::chunk_beside(pak, i), &[path.to_string()], most).map_err(|e| e.to_string())?.pop().ok_or("the game has no such table any more")?.1;
    let changes: Vec<(&[u8], &[Own])> = copies.iter().zip(parts).map(|(bytes, part)| (bytes.as_slice(), part.own.as_slice())).collect();
    tables::merge(&game, &changes)
}

/// The game's skeleton, and the mod's animations for its bones. One that
/// cannot be carried over (which the check has seen before) stays as it is.
fn games_skeleton(path: &str, pak: &Path, copy: &Archive, clips: &[(Archive, Vec<String>)]) -> std::result::Result<Vec<(String, Vec<u8>)>, String> {
    let paths = [path.to_string()];
    let games = vpk::read_named(pak, |i| vpk::chunk_beside(pak, i), &paths, MAX_ANIMATION_BYTES).map_err(|e| e.to_string())?.pop().ok_or("the game has no such skeleton any more")?;
    if clips.is_empty() {
        return Ok(vec![games]);
    }
    let old = anim::skeleton(&copy.read(&paths, MAX_ANIMATION_BYTES)?.pop().ok_or("the copy is no longer there")?.1)?;
    let now = anim::skeleton(&games.1)?;
    let mut out = vec![games];
    for (archive, paths) in clips {
        for (clip, bytes) in archive.read(paths, MAX_ANIMATION_BYTES)? {
            match anim::carry(&bytes, &old, &now) {
                Ok(bytes) => out.push((clip, bytes)),
                Err(e) => log::warn!("health: {clip} was not carried over: {e}"),
            }
        }
    }
    Ok(out)
}

/// The files of the fixes VPK for a plan.
pub fn build(plan: &[PlannedFix]) -> Vec<(String, Vec<u8>)> {
    plan.iter()
        .flat_map(|p| match &p.kind {
            FixKind::Text { copy, game } => {
                let merged = langfile::merge(game, &[copy]);
                log::info!(
                    "health: fixed {} from mod {}: {} line(s) of the game restored, {} value(s) kept from the mod, {} line(s) only the mod has",
                    p.path,
                    p.mod_id,
                    merged.restored,
                    merged.replaced,
                    merged.added
                );
                vec![(p.path.clone(), merged.bytes)]
            }
            FixKind::Table { parts, pak } => match fixed_table(&p.path, parts, pak) {
                Ok((bytes, changes)) => {
                    let from: Vec<&str> = parts.iter().map(|p| p.mod_id.as_str()).collect();
                    log::info!("health: made {}: the game's current table with {changes} change(s) of {}", p.path, from.join(", "));
                    vec![(p.path.clone(), bytes)]
                }
                Err(e) => {
                    log::warn!("health: {} from mod {} was not fixed: {e}", p.path, p.mod_id);
                    Vec::new()
                }
            },
            FixKind::Games { pak, copy, clips } => match games_skeleton(&p.path, pak, copy, clips) {
                Ok(files) => {
                    log::info!("health: the game's own {} takes the place of the old copy in mod {}, and {} of its animations went along", p.path, p.mod_id, files.len() - 1);
                    files
                }
                Err(e) => {
                    log::warn!("health: {} of mod {} stays as it is: {e}", p.path, p.mod_id);
                    Vec::new()
                }
            },
            FixKind::Model { from, dir_file, chunk_files, report, pak } => {
                let read = vpk::read_files(dir_file, chunk_files, |f| f == from, MAX_MODEL_BYTES);
                let bytes = match read {
                    Ok(mut files) if !files.is_empty() => files.swap_remove(0).1,
                    Ok(_) => {
                        log::warn!("health: {from} is no longer in mod {}; not fixed", p.mod_id);
                        return Vec::new();
                    }
                    Err(e) => {
                        log::warn!("health: {from} of mod {} could not be read: {e}", p.mod_id);
                        return Vec::new();
                    }
                };
                let started = std::time::Instant::now();
                let present = if report.lack.is_something() { games_model(pak, &p.path) } else { Ok(None) };
                match present.and_then(|present| modelfix::fix_model(&bytes, report, present.as_ref())) {
                    Ok(fixed) => {
                        log::info!(
                            "health: fixed {from} from mod {} in {} ms, put at {} (footstep sounds: {}, camera and aim points: {}, animations: {}, settings added: {}, points added: {})",
                            p.mod_id,
                            started.elapsed().as_millis(),
                            p.path,
                            report.legacy_footsteps,
                            report.old_camera,
                            report.lack.moves,
                            report.lack.settings.len(),
                            report.lack.points.len()
                        );
                        vec![(p.path.clone(), fixed)]
                    }
                    Err(e) => {
                        log::warn!("health: {from} from mod {} was not fixed: {e}", p.mod_id);
                        Vec::new()
                    }
                }
            }
        })
        .collect()
}

impl Checker {
    /// The fixes for switched-on mods. `mods` come in load order (highest
    /// priority first), each with only its switched-on VPKs; the result
    /// holds one entry per text file whose winning copy is out of date and
    /// belongs to a mod that is to be fixed.
    pub fn plan(
        &mut self,
        citadel: &Path,
        mods: &[CheckMod],
        state: &FixesState,
        auto_fix: bool,
        combine: bool,
    ) -> Vec<PlannedFix> {
        let mut decided: HashSet<String> = HashSet::new();
        let mut planned = self.plan_tables(citadel, mods, state, auto_fix, combine);
        for m in mods {
            let fix = state.choice(&m.id).effective(auto_fix) == FixChoice::Fix;
            for unit in &m.units {
                let mut reports = Models::default();
                if fix && !unit.model_paths.is_empty() {
                    match self.models(Some(citadel), m, unit) {
                        Ok(found) => reports = found,
                        Err(e) => log::warn!("health: no model fix for mod {}: {e}", m.id),
                    }
                }
                let pak = citadel.join(PAK);
                for path in &unit.model_paths {
                    let report = reports.iter().find(|(p, _)| p == path).and_then(|(_, report)| report.fixable());
                    // Fixed, a hero's former model takes the place of the present one.
                    let place = report.as_ref().and_then(|r| r.former.as_ref()).map_or(path, |f| &f.now).clone();
                    // The game reads the model of the first VPK that has one there.
                    if !decided.insert(place.clone()) {
                        continue;
                    }
                    let (Some(report), Some(copy_sig)) = (report, sig(&unit.dir_file)) else { continue };
                    // The game's file counts only when parts of it are taken.
                    let game_sig = sig(&pak).filter(|_| report.lack.is_something()).unwrap_or_default();
                    let (dir_file, chunk_files) = (unit.dir_file.clone(), unit.chunk_files.clone());
                    planned.push(PlannedFix {
                        path: place,
                        mod_id: m.id.clone(),
                        unit: unit.unit,
                        kind: FixKind::Model { from: path.clone(), dir_file, chunk_files, report: Box::new(report), pak: pak.clone() },
                        copy_sig,
                        game_sig,
                    });
                }
                // Skeletons this VPK wins.
                let won: Vec<&String> = unit.skeleton_paths.iter().filter(|p| decided.insert((*p).clone())).collect();
                if fix && !won.is_empty() {
                    match self.skeletons(citadel, m, unit) {
                        Ok(found) => {
                            let (copy_sig, game_sig) = (sig(&unit.dir_file).unwrap_or_default(), sig(&pak).unwrap_or_default());
                            let old = found.iter().filter(|s| s.is_fixable() && won.contains(&&s.path));
                            planned.extend(old.map(|s| PlannedFix { path: s.path.clone(), mod_id: m.id.clone(), unit: unit.unit, kind: FixKind::Games { pak: pak.clone(), copy: Archive::of(unit), clips: Vec::new() }, copy_sig, game_sig }));
                        }
                        Err(e) => log::warn!("health: no skeleton fix for mod {}: {e}", m.id),
                    }
                }
                // Text files this VPK wins.
                let won: Vec<&String> = unit
                    .text_paths
                    .iter()
                    .filter(|p| decided.insert((*p).clone()))
                    .collect();
                if !fix || won.is_empty() {
                    continue;
                }
                let (copies, copy_sig) = match self.copies(&m.id, unit) {
                    Ok(c) => c,
                    Err(e) => {
                        log::warn!("health: no fix for mod {}: {e}", m.id);
                        continue;
                    }
                };
                for path in won {
                    let Some((_, copy)) = copies.iter().find(|(p, _)| p == path) else {
                        continue;
                    };
                    let Some((game, game_sig)) = self.game_file(citadel, path) else {
                        continue;
                    };
                    if langfile::missing_from(&game, copy).is_empty() {
                        continue;
                    }
                    planned.push(PlannedFix {
                        path: path.clone(),
                        mod_id: m.id.clone(),
                        unit: unit.unit,
                        kind: FixKind::Text { copy: copy.clone(), game },
                        copy_sig,
                        game_sig,
                    });
                }
            }
        }
        self.plan_clips(citadel, mods, &mut planned);
        planned
    }

    /// The mods' own animations that go along to the game's skeletons: those
    /// the game reads, which are the ones of the first VPK that has them.
    fn plan_clips(&mut self, citadel: &Path, mods: &[CheckMod], planned: &mut [PlannedFix]) {
        let mut first: HashMap<&str, (&str, usize)> = HashMap::new();
        for (m, unit) in mods.iter().flat_map(|m| m.units.iter().map(move |u| (m, u))) {
            for path in &unit.clip_paths {
                first.entry(path).or_insert((&m.id, unit.unit));
            }
        }
        for fix in planned {
            let FixKind::Games { clips, .. } = &mut fix.kind else { continue };
            let Some(m) = mods.iter().find(|m| m.id == fix.mod_id) else { continue };
            let Some(unit) = m.units.iter().find(|u| u.unit == fix.unit) else { continue };
            let Ok(found) = self.skeletons(citadel, m, unit) else { continue };
            let own = found.into_iter().filter(|s| s.path == fix.path).flat_map(|s| s.own);
            let mut by_unit: BTreeMap<usize, Vec<String>> = BTreeMap::new();
            for (at, path) in own.filter(|(at, path)| first.get(path.as_str()) == Some(&(m.id.as_str(), *at))) {
                by_unit.entry(at).or_default().push(path);
            }
            clips.extend(by_unit.into_iter().filter_map(|(at, paths)| Some((Archive::of(m.units.iter().find(|u| u.unit == at)?), paths))));
        }
    }

    /// The heroes' former models in these mods that are to be fixed: the mod,
    /// the model, and the place it gets.
    pub fn placed(&mut self, citadel: &Path, mods: &[CheckMod], state: &FixesState, auto_fix: bool) -> Vec<(String, String, String)> {
        let mut out = Vec::new();
        for m in mods.iter().filter(|m| state.choice(&m.id).effective(auto_fix) == FixChoice::Fix) {
            for unit in m.units.iter().filter(|u| u.model_paths.iter().any(|p| heromodels::hero_of(p).is_some())) {
                let Ok(reports) = self.models(Some(citadel), m, unit) else { continue };
                let fixed = reports.iter().filter_map(|(path, report)| Some((path, report.fixable()?.former?)));
                out.extend(fixed.map(|(path, former)| (m.id.clone(), path.clone(), former.now)));
            }
        }
        out
    }

    /// The tables of switched-on mods, each with the mods that have a copy of
    /// it, in load order.
    fn holders(&mut self, citadel: &Path, mods: &[CheckMod], state: &FixesState, auto_fix: bool) -> BTreeMap<String, Vec<Holder>> {
        let mut out: BTreeMap<String, Vec<Holder>> = BTreeMap::new();
        for m in mods.iter().filter(|m| m.has_tables()) {
            let choice = state.choice(&m.id).effective(auto_fix);
            let mut seen: HashSet<&str> = HashSet::new();
            for unit in m.units.iter().filter(|u| !u.table_paths.is_empty()) {
                let first: Vec<&str> = unit.table_paths.iter().map(String::as_str).filter(|p| seen.insert(p)).collect();
                let copies = match self.table_copies(citadel, m, unit) {
                    Ok(copies) => copies,
                    Err(e) => {
                        log::warn!("health: no table fix for mod {}: {e}", m.id);
                        continue;
                    }
                };
                let Some(copy_sig) = sig(&unit.dir_file) else { continue };
                for copy in copies.iter().filter(|c| first.contains(&c.path.as_str())) {
                    // A file that is gone may still be in another mod.
                    let gone = |files: &[String]| files.iter().any(|f| !mods.iter().any(|other| other.files.contains(f)));
                    let lost: HashSet<usize> = copy.lost.iter().filter(|(_, files)| gone(files)).map(|(i, _)| *i).collect();
                    let own = copy.compared.own.iter().enumerate().filter(|(i, _)| !lost.contains(i)).map(|(_, own)| own.clone()).collect();
                    let outdated = copy.compared.is_outdated();
                    let may = match choice {
                        FixChoice::Fix => true,
                        FixChoice::Ask => !outdated,
                        FixChoice::Original => false,
                    };
                    let part = TablePart { mod_id: m.id.clone(), unit: unit.unit, dir_file: unit.dir_file.clone(), chunk_files: unit.chunk_files.clone(), copy_sig, own };
                    out.entry(copy.path.clone()).or_default().push(Holder { part, outdated, may, mark: copy.mark });
                }
            }
        }
        out
    }

    /// The tables of the fixes VPK: an outdated one of the mod that wins,
    /// and with `combine` those of which another mod changes something, too.
    fn plan_tables(&mut self, citadel: &Path, mods: &[CheckMod], state: &FixesState, auto_fix: bool, combine: bool) -> Vec<PlannedFix> {
        let mut planned = Vec::new();
        for (path, holders) in self.holders(citadel, mods, state, auto_fix) {
            let mut holders = holders.into_iter();
            // The game reads the first copy. If that is to stay as it is,
            // there is nothing to put together.
            let Some(Holder { part: first, outdated, may: true, mark }) = holders.next() else { continue };
            let (copy_sig, mod_id, unit) = (first.copy_sig, first.mod_id.clone(), first.unit);
            let mut parts = vec![first];
            if combine {
                for Holder { part, may, .. } in holders {
                    let adds = part.own.iter().any(|own| !parts.iter().flat_map(|p| &p.own).any(|other| tables::clash(own, other)));
                    if may && adds {
                        parts.push(part);
                    }
                }
            }
            if outdated || parts.len() > 1 {
                planned.push(PlannedFix { path, mod_id, unit, kind: FixKind::Table { parts, pak: citadel.join("pak01_dir.vpk") }, copy_sig, game_sig: (mark.0, i64::from(mark.1)) });
            }
        }
        planned
    }

    /// The tables that more than one of these mods has.
    pub fn shared_tables(&mut self, citadel: &Path, mods: &[CheckMod], state: &FixesState, auto_fix: bool) -> Vec<SharedTable> {
        let holders = self.holders(citadel, mods, state, auto_fix);
        let shared = holders.into_iter().filter(|(_, list)| list.len() > 1);
        shared
            .map(|(path, list)| {
                let mut before: Vec<&Own> = Vec::new();
                let mut mods = Vec::new();
                for holder in &list {
                    let part = &holder.part;
                    let adds = part.own.iter().filter(|own| !before.iter().any(|other| tables::clash(own, other))).count();
                    mods.push((part.mod_id.clone(), adds));
                    before.extend(&part.own);
                }
                SharedTable { path, mods }
            })
            .collect()
    }
}
