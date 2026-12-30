//! Holds the files of a mod against the game's: text files, tables, layouts,
//! skeletons and models.

use super::*;

/// The game's own model at a place; `None`: there is none that the present
/// animations move.
pub(super) fn games_model(pak: &Path, path: &str) -> std::result::Result<Option<Present>, String> {
    let read = |name: &str| -> std::result::Result<Option<Vec<u8>>, String> {
        let files = vpk::read_named(pak, |i| vpk::chunk_beside(pak, i), &[name.to_string()], MAX_MODEL_BYTES).map_err(|e| e.to_string())?;
        Ok(files.into_iter().next().map(|(_, bytes)| bytes))
    };
    match read(path)? {
        Some(bytes) => Present::read(&bytes, |name| read(name).ok().flatten()),
        None => Ok(None),
    }
}

impl Checker {
    /// The tables in one of a mod's VPKs beside those of the game. What the
    /// game has no table for, or what cannot be read, is left out.
    pub(super) fn table_copies(&mut self, citadel: &Path, m: &CheckMod, unit: &CheckUnit) -> std::result::Result<TableCopies, String> {
        let key = (m.id.clone(), unit.unit);
        let s = sig(&unit.dir_file).ok_or_else(|| format!("{} is missing", unit.dir_file.display()))?;
        let marks: Vec<(&String, Mark)> = unit.table_paths.iter().filter_map(|p| Some((p, self.tables.mark(citadel, p)?))).collect();
        if let Some((cached, copies)) = self.table_copies.get(&key) {
            let known = |(path, mark): &(&String, Mark)| copies.iter().any(|c| c.path == **path && c.mark == *mark);
            if *cached == s && marks.iter().all(known) {
                return Ok(copies.clone());
            }
        }
        let files = vpk::read_files(&unit.dir_file, &unit.chunk_files, |p| marks.iter().any(|(path, _)| *path == p), tables::MAX_TABLE_BYTES).map_err(|e| e.to_string())?;
        let mut copies = Vec::new();
        for (path, mark) in marks {
            let Some((_, bytes)) = files.iter().find(|(p, _)| p == path) else { continue };
            let Some(game) = self.tables.current(citadel, path) else { continue };
            // A table that cannot be read stays as the mod has it.
            let copy = tables::values(bytes).unwrap_or_else(|e| {
                log::warn!("health: {path} in mod {} could not be read ({e}); it is left as it is", m.id);
                game.values.clone()
            });
            let compared = tables::compare(&game.values, &copy, game.known.as_ref());
            let asked: Vec<(usize, Vec<String>)> = compared
                .own
                .iter()
                .enumerate()
                .map(|(i, own)| (i, tables::files_of(&copy, own).into_iter().map(|f| format!("{f}_c")).filter(|f| !m.files.contains(f)).collect::<Vec<_>>()))
                .filter(|(_, files)| !files.is_empty())
                .collect();
            let gone: HashSet<String> = self.tables.missing(citadel, asked.iter().flat_map(|(_, files)| files.clone()).collect()).into_iter().collect();
            let lost: Vec<(usize, Vec<String>)> = asked.into_iter().map(|(i, files)| (i, files.into_iter().filter(|f| gone.contains(f)).collect::<Vec<_>>())).filter(|(_, files)| !files.is_empty()).collect();
            log::info!(
                "health: {path} in mod {}: made from version {}, {} row(s) missing, {} value(s) old, {} changed by the mod, {} of them pointing to files that are gone",
                m.id,
                compared.version.map_or_else(|| "?".into(), |v| v.build.to_string()),
                compared.rows.len(),
                compared.old,
                compared.own.len(),
                lost.len()
            );
            copies.push(TableCopy { path: path.clone(), mark, compared, lost });
        }
        self.tables.rest();
        let copies: TableCopies = Arc::new(copies);
        self.table_copies.insert(key, (s, copies.clone()));
        Ok(copies)
    }

    /// The skeletons of the game that one of a mod's VPKs has an old copy of
    /// or old animations for.
    pub(super) fn skeletons(&mut self, citadel: &Path, m: &CheckMod, unit: &CheckUnit) -> std::result::Result<Skeletons, String> {
        let key = key_of(m, unit);
        let s = sig(&unit.dir_file).ok_or_else(|| format!("{} is missing", unit.dir_file.display()))?;
        let pak = citadel.join(PAK);
        let with: With = (s, sig(&pak), m.files.len());
        if let Some((_, found)) = self.kept.skeletons.get(&key).filter(|(then, _)| *then == with) {
            return Ok(found.clone());
        }
        let read = |unit: &CheckUnit, paths: &[String]| {
            let files = vpk::read_files(&unit.dir_file, &unit.chunk_files, |p| paths.iter().any(|path| path == p), MAX_ANIMATION_BYTES);
            files.map_err(|e| e.to_string())
        };
        let copies = read(unit, &unit.skeleton_paths)?;
        // Its own animations, by the skeleton they are for: where each is, and
        // for how many bones. A copy of a skeleton counts for those in all
        // its VPKs.
        struct Own {
            at: (usize, String),
            bones: usize,
            bytes: Vec<u8>,
        }
        let mut clips: BTreeMap<String, Vec<Own>> = BTreeMap::new();
        for other in m.units.iter().filter(|u| !u.clip_paths.is_empty() && (u.unit == unit.unit || !copies.is_empty())) {
            for (path, bytes) in read(other, &other.clip_paths)? {
                match anim::made_for(&bytes) {
                    Ok((skeleton, bones)) if other.unit == unit.unit || copies.iter().any(|(p, _)| *p == skeleton) => {
                        clips.entry(skeleton).or_default().push(Own { at: (other.unit, path), bones, bytes });
                    }
                    Ok(_) => {}
                    Err(e) => log::debug!("health: {path} in mod {} was not checked: {e}", m.id),
                }
            }
        }
        let asked: Vec<String> = copies.iter().map(|(p, _)| p).chain(clips.keys()).cloned().collect::<HashSet<_>>().into_iter().collect();
        let theirs = vpk::read_named(&pak, |i| vpk::chunk_beside(&pak, i), &asked, MAX_ANIMATION_BYTES).map_err(|e| e.to_string())?;
        let mut found = Vec::new();
        for (path, bytes) in theirs {
            let Ok(game) = anim::skeleton(&bytes).inspect_err(|e| log::warn!("health: the game's {path} could not be read: {e}")) else { continue };
            let mine = copies.iter().find(|(p, _)| *p == path).map(|(_, bytes)| anim::skeleton(bytes));
            let copy = match &mine {
                Some(Ok(mine)) => !game.takes_clips_of(mine),
                Some(Err(e)) => {
                    log::debug!("health: {path} in mod {} could not be read: {e}", m.id);
                    continue;
                }
                None => false,
            };
            let mine = mine.and_then(|m| m.ok()).filter(|_| copy);
            // As many bones as the copy, or not as many as the game's.
            let off = |bones: usize| bones != game.bones.len() || mine.as_ref().is_some_and(|m| m.bones.len() == bones);
            let own: Vec<Own> = clips.remove(&path).unwrap_or_default().into_iter().filter(|clip| off(clip.bones)).collect();
            if copy || !own.is_empty() {
                let lacks = mine.as_ref().map_or(0, |m| m.lacks_of(&game));
                // Only an old copy says which bones they are for.
                let stays = |clip: &&Own| match &mine {
                    Some(mine) => anim::carry(&clip.bytes, mine, &game).inspect_err(|e| log::info!("health: {} in mod {} stays as it is: {e}", clip.at.1, m.id)).is_err(),
                    None => true,
                };
                let stuck = own.iter().filter(stays).count();
                log::info!(
                    "health: mod {} has {} for {path}, and {} animation(s) for other bones than the game's {}, of which {stuck} cannot be carried over",
                    m.id,
                    if copy { format!("an old copy without {lacks} of the bones") } else { "no old copy".into() },
                    own.len(),
                    game.bones.len()
                );
                found.push(OutdatedSkeleton { path, copy, lacks, clips: own.len(), stuck, own: own.into_iter().map(|clip| clip.at).collect() });
            }
        }
        found.sort_by(|a, b| a.path.cmp(&b.path));
        self.kept.skeletons.insert(key, (with, found.clone()));
        self.news = true;
        Ok(found)
    }

    /// The layouts in one of a mod's VPKs that lack parts the game's got
    /// since. What cannot be read is left out.
    pub(super) fn layouts(&mut self, citadel: &Path, m: &CheckMod, unit: &CheckUnit) -> std::result::Result<Vec<OutdatedLayout>, String> {
        let key = key_of(m, unit);
        let s = sig(&unit.dir_file).ok_or_else(|| format!("{} is missing", unit.dir_file.display()))?;
        let pak = citadel.join(PAK);
        let history = History::known();
        let with: Beside = (s, sig(&pak), history.until());
        if let Some((_, found)) = self.kept.layouts.get(&key).filter(|(then, _)| *then == with) {
            return Ok(found.clone());
        }
        let mine = vpk::read_files(&unit.dir_file, &unit.chunk_files, |p| unit.layout_paths.iter().any(|path| path == p), MAX_LAYOUT_BYTES).map_err(|e| e.to_string())?;
        let mut theirs: HashMap<String, Vec<u8>> = HashMap::new();
        for pak in std::iter::once(pak).chain(gametables::engine(citadel)) {
            let left: Vec<String> = unit.layout_paths.iter().filter(|p| !theirs.contains_key(*p)).cloned().collect();
            theirs.extend(vpk::read_named(&pak, |i| vpk::chunk_beside(&pak, i), &left, MAX_LAYOUT_BYTES).map_err(|e| e.to_string())?);
        }
        let mut found = Vec::new();
        let mut read = 0;
        for (path, bytes) in &mine {
            // One the game does not have is the mod's own.
            let Some(game) = theirs.get(path) else { continue };
            match (layouts::parts(bytes), layouts::parts(game)) {
                (Ok(mine), Ok(game)) => {
                    read += 1;
                    if let Some(old) = layouts::compare(path, &mine, &game, history) {
                        log::info!("health: {path} in mod {} lacks {} part(s) the game got since, such as {}", m.id, old.lacks.len(), old.lacks.first().map_or("", String::as_str));
                        found.push(old);
                    }
                }
                (Err(e), _) => log::debug!("health: {path} in mod {} was not checked: {e}", m.id),
                (_, Err(e)) => log::warn!("health: the game's {path} could not be read: {e}"),
            }
        }
        log::debug!("health: {read} layout(s) of mod {} were held against the game's", m.id);
        found.sort_by(|a, b| a.path.cmp(&b.path));
        self.kept.layouts.insert(key, (with, found.clone()));
        self.news = true;
        Ok(found)
    }

    /// The old copies of the game's skeletons in a mod that are to make way
    /// for the game's own.
    fn old_skeletons(&mut self, citadel: &Path, m: &CheckMod) -> HashSet<String> {
        let mut out = HashSet::new();
        for unit in m.units.iter().filter(|u| !u.skeleton_paths.is_empty()) {
            match self.skeletons(citadel, m, unit) {
                Ok(found) => out.extend(found.iter().filter(|s| s.is_fixable()).map(|s| s.path.clone())),
                Err(e) => log::warn!("health: skeletons of mod {} could not be checked: {e}", m.id),
            }
        }
        out
    }

    /// What each hero model in one of a mod's VPKs needs.
    pub(super) fn models(&mut self, citadel: Option<&Path>, m: &CheckMod, unit: &CheckUnit) -> std::result::Result<Models, String> {
        let key = key_of(m, unit);
        let s = sig(&unit.dir_file).ok_or_else(|| format!("{} is missing", unit.dir_file.display()))?;
        let pak = citadel.map(|c| c.join(PAK));
        let game = pak.as_deref().and_then(sig);
        let with: With = (s, game, m.files.len());
        if let Some((_, models)) = self.kept.models.get(&key).filter(|(then, _)| *then == with) {
            return Ok(models.clone());
        }
        let left_over = citadel.map(|citadel| self.left_over(citadel, m, unit)).unwrap_or_default();
        let wanted: HashSet<&str> = unit.model_paths.iter().map(String::as_str).filter(|p| !left_over.contains(*p)).collect();
        let files = vpk::read_files(&unit.dir_file, &unit.chunk_files, |p| wanted.contains(p), MAX_MODEL_BYTES)
            .map_err(|e| e.to_string())?;
        let old = citadel.map(|citadel| self.old_skeletons(citadel, m)).unwrap_or_default();
        let mut reports = Vec::new();
        for (path, bytes) in files {
            let checked = match (citadel, &pak, game) {
                (Some(citadel), Some(pak), Some(_)) => self.beside_the_games(citadel, pak, m, &path, &bytes, &old),
                _ => modelfix::check(&bytes),
            };
            match checked {
                Ok(report) => {
                    if report.is_outdated() {
                        log::info!("health: {path} in mod {} is from before an update of the game: {report:?}", m.id);
                    }
                    reports.push((path, report));
                }
                Err(e) => log::debug!("health: {path} in mod {} was not checked: {e}", m.id),
            }
        }
        self.tables.rest();
        self.kept.models.insert(key, (with, reports.clone()));
        self.news = true;
        Ok(reports)
    }

    /// Which files of one of a mod's VPKs name which.
    fn names(&mut self, m: &CheckMod, unit: &CheckUnit) -> Names {
        let Some(s) = sig(&unit.dir_file) else { return Names::default() };
        let key = key_of(m, unit);
        if let Some((_, names)) = self.kept.names.get(&key).filter(|(then, _)| *then == s) {
            return names.clone();
        }
        let names = needs::of(&unit.dir_file, &unit.chunk_files).unwrap_or_else(|e| {
            log::warn!("health: what the files of mod {} need could not be read: {e}", m.id);
            Names::default()
        });
        self.kept.names.insert(key, (s, names.clone()));
        self.news = true;
        names
    }

    /// The hero models of a mod that the game never loads, such as a copy
    /// that its author kept beside the one in use.
    fn left_over(&mut self, citadel: &Path, m: &CheckMod, unit: &CheckUnit) -> HashSet<String> {
        if unit.model_paths.len() < 2 {
            return HashSet::new();
        }
        let gone = self.tables.missing(citadel, unit.model_paths.clone());
        let there = |path: &str| heromodels::hero_of(path).is_some() || !gone.iter().any(|g| g == path);
        if unit.model_paths.iter().all(|p| there(p)) {
            return HashSet::new();
        }
        let names = self.names(m, unit);
        let out: HashSet<String> = unit.model_paths.iter().filter(|p| names.is_left_over(p, &there)).cloned().collect();
        for path in &out {
            log::info!("health: nothing leads the game to {path} in mod {}, so it is not looked at", m.id);
        }
        out
    }

    /// The files each of these mods names that are not in the VPK that names
    /// them, nor in the game.
    pub fn lost(&mut self, citadel: &Path, mods: &[CheckMod]) -> Vec<Vec<Need>> {
        if mods.is_empty() {
            return Vec::new();
        }
        if gametables::engine(citadel).is_none() {
            // Then it cannot be told of many files.
            log::debug!("health: the engine's own files were not found, so mods are not checked for lost files");
            return vec![Vec::new(); mods.len()];
        }
        let names: Vec<Vec<Names>> = mods.iter().map(|m| m.units.iter().map(|unit| self.names(m, unit)).collect()).collect();
        // Of a VPK that lacks something it also counts which of its own files are in use.
        let lacking = || names.iter().flatten().filter(|n| !n.lacks.is_empty());
        let asked: HashSet<&String> = lacking().flat_map(|n| n.lacks.keys().chain(n.own.keys())).collect();
        let gone: HashSet<String> = self.tables.missing(citadel, asked.into_iter().cloned().collect()).into_iter().collect();
        let there = |path: &str| heromodels::hero_of(path).is_some() || !gone.contains(path);
        let mut all: Vec<Vec<Need>> = names.iter().map(|units| units.iter().flat_map(|n| n.needs(&there)).filter(|n| gone.contains(&n.file)).collect()).collect();

        // Some of the game's own files name what is not there, either.
        let pak = citadel.join(PAK);
        let of = sig(&pak);
        if self.named.0 != of {
            self.named = (of, HashMap::new());
        }
        let known = &mut self.named.1;
        let asked: Vec<String> = all.iter().flatten().map(|n| &n.by).filter(|by| !known.contains_key(*by)).collect::<HashSet<_>>().into_iter().cloned().collect();
        if !asked.is_empty() {
            let theirs = vpk::read_named(&pak, |i| vpk::chunk_beside(&pak, i), &asked, MAX_MODEL_BYTES).unwrap_or_else(|e| {
                log::warn!("health: the game's files could not be read to compare mods with them: {e}");
                Vec::new()
            });
            known.extend(asked.into_iter().map(|by| (by, HashSet::new())));
            known.extend(theirs.into_iter().map(|(by, bytes)| (by, references(&bytes).iter().map(|name| compiled(name)).collect())));
        }
        all.iter_mut().for_each(|needs| needs.retain(|n| !known.get(&n.by).is_some_and(|files| files.contains(&n.file))));
        all
    }

    /// Whether this model is one that its hero had before. Not when the mod
    /// has the present one as well.
    pub(super) fn former(&mut self, citadel: &Path, m: &CheckMod, path: &str) -> Option<Former> {
        heromodels::hero_of(path)?;
        let list = self.tables.current(citadel, heromodels::LIST)?;
        heromodels::former(path, &list.values).filter(|f| !m.files.contains(&f.now))
    }

    /// Checks a hero model, and beside the game's own one when that can tell
    /// more. `old`: the mod's old copies of skeletons.
    fn beside_the_games(&mut self, citadel: &Path, pak: &Path, m: &CheckMod, path: &str, bytes: &[u8], old: &HashSet<String>) -> std::result::Result<ModelReport, String> {
        if let Some(former) = self.former(citadel, m, path) {
            log::debug!("health: {path} in mod {} is the former model of {}, which is {} now", m.id, former.hero, former.now);
            let mut report = match games_model(pak, &former.now) {
                // What moved the former model may still be there, but is for that one.
                Ok(Some(present)) => modelfix::check_beside(bytes, &present, &|f| !m.files.contains(f) && !present.moved_by.iter().any(|p| p == f), false)?,
                other => {
                    log::warn!("health: the game's own {} could not be compared: {other:?}", former.now, other = other.err());
                    let mut report = modelfix::check(bytes)?;
                    report.lack.misfit = Some("the game's present model of this hero could not be read".into());
                    report
                }
            };
            report.former = Some(former);
            return Ok(report);
        }
        let (own, named): (Vec<String>, Vec<String>) = revive::moved_by(bytes)?.into_iter().partition(|f| m.files.contains(f));
        let gone: HashSet<String> = self.tables.missing(citadel, named).into_iter().collect();
        let old: Vec<String> = own.into_iter().filter(|f| old.contains(f)).collect();
        if gone.is_empty() && old.is_empty() && revive::is_whole(bytes)? {
            return modelfix::check(bytes);
        }
        match games_model(pak, path) {
            Ok(Some(present)) => modelfix::check_beside(bytes, &present, &|f| gone.contains(f), present.moved_by.iter().any(|f| old.contains(f))),
            // Not a hero, or one the game does not move that way.
            Ok(None) => modelfix::check(bytes),
            Err(e) => {
                log::warn!("health: the game's own {path} could not be read ({e}); the one in mod {} was looked at by itself", m.id);
                modelfix::check(bytes)
            }
        }
    }

    /// The game's current copy of a text file with its signature, `None` if
    /// the game has no such file or it cannot be read.
    pub(super) fn game_file(&mut self, citadel: &Path, path: &str) -> Option<(Arc<LangFile>, Sig)> {
        let file = citadel.join(path);
        let Some(s) = sig(&file) else {
            self.game.remove(path);
            return None;
        };
        if let Some((cached, parsed)) = self.game.get(path) {
            if *cached == s {
                return parsed.clone().map(|p| (p, s));
            }
        }
        let parsed = match fs::read(&file) {
            Ok(bytes) => match langfile::parse(&bytes) {
                Ok(p) => Some(Arc::new(p)),
                Err(e) => {
                    log::warn!("health: the game's {} could not be read as text ({e}); mods are not compared with it", file.display());
                    None
                }
            },
            Err(e) => {
                log::warn!("health: could not read the game's {}: {e}", file.display());
                None
            }
        };
        log::debug!(
            "health: read the game's {path} ({} bytes, {} lines)",
            s.0,
            parsed.as_ref().map_or(0, |p| p.tokens.len())
        );
        self.game.insert(path.to_string(), (s, parsed.clone()));
        parsed.map(|p| (p, s))
    }

    /// The text copies in one of a mod's VPKs, with the VPK's signature.
    pub(super) fn copies(&mut self, mod_id: &str, unit: &CheckUnit) -> std::result::Result<(Copies, Sig), String> {
        let key = (mod_id.to_string(), unit.unit);
        let s = sig(&unit.dir_file)
            .ok_or_else(|| format!("{} is missing", unit.dir_file.display()))?;
        if let Some((cached, copies)) = self.copies.get(&key) {
            if *cached == s {
                return Ok((copies.clone(), s));
            }
        }
        let wanted: HashSet<&str> = unit.text_paths.iter().map(String::as_str).collect();
        let files = vpk::read_files(
            &unit.dir_file,
            &unit.chunk_files,
            |p| wanted.contains(p),
            MAX_TEXT_BYTES,
        )
        .map_err(|e| e.to_string())?;
        let mut copies = Vec::new();
        for (path, bytes) in files {
            match langfile::parse(&bytes) {
                Ok(p) => copies.push((path, Arc::new(p))),
                Err(e) => log::warn!(
                    "health: {path} in mod {mod_id} could not be read as text ({e}); it is left as it is"
                ),
            }
        }
        log::debug!(
            "health: read {} text file(s) from unit {} of mod {mod_id}",
            copies.len(),
            unit.unit
        );
        let copies: Copies = Arc::new(copies);
        self.copies.insert(key, (s, copies.clone()));
        Ok((copies, s))
    }
}
