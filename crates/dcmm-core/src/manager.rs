//! The mod library: installing, removing, enabling, ordering and deploying.
//!
//! [`Manager`] owns everything DCMM persists (`settings.json`, `library.json`,
//! `profiles.json` and the per-mod storage folders). The GUI holds one
//! instance behind a mutex and calls these methods from its commands.

use crate::archive::{self, ExtractedVpk, Limits};
use crate::conflicts::{self, Conflict, IndexEntry, ModIndex, Overlap};
use crate::deploy::{self, DeployReport, DeployStatus, DesiredUnit};
use crate::error::{Error, IoContext, Result};
use crate::fonts;
use crate::game::GamePaths;
use crate::gameinfo::{self, GameInfoStatus};
use crate::health::{self, CheckMod, CheckUnit, FixChoice, FixesState, ModHealth};
use crate::heroes::{self, hero_key, HeroTable};
use crate::heropics::{self, PicturesRequest};
use crate::live;
use crate::model::{
    DeployMethod, HeroEffects, HeroPictures, HeroSounds, InstalledMod, LinkKind, LocalModRequest, LocalPart, LocalPreview, ModFile, ModKind, ModMeta, ModSource, Recolored, ReplaceRequest, Settings,
    UnmanagedFile, UpdateInfo, VpkUnit,
};
use crate::paths::AppPaths;
use crate::profiles::{ProfileEntry, ProfilesState};
use crate::recolored::{PaintFrom, PaintJob, PaintRequest};
use crate::search::{Search, SearchView, Step};
use crate::sessions;
use crate::steam::{self, DetectedGame};
use crate::util;
use crate::vpk;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

const INDEX_FILE: &str = "index.json";

/// Fields of an installed mod the user may edit.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ModPatch {
    pub name: Option<String>,
    /// `Some("")` clears the hero.
    pub hero: Option<String>,
    /// `Some("")` clears the notes.
    pub notes: Option<String>,
}

/// A map a mod in the library brings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModMap {
    pub map: String,
    pub mod_id: String,
}

/// The maps that can be played on this PC.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayableMaps {
    /// Deadlock's own.
    pub stock: Vec<String>,
    pub mods: Vec<ModMap>,
}

/// Files of one VPK unit, for the file browser.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UnitFiles {
    pub label: String,
    pub enabled: bool,
    pub total: usize,
    /// At most `limit` entries: `(path, size)`.
    pub files: Vec<(String, u64)>,
}

/// Everything the UI needs to know about the game install.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameStatus {
    pub found: bool,
    pub path: Option<String>,
    /// The folder was chosen by hand instead of auto-detected.
    pub manual: bool,
    /// The Steam folder DCMM uses: chosen by hand, the one the game was
    /// found through, or the first one found on this computer.
    pub steam_path: Option<String>,
    /// The Steam folder was chosen by hand.
    pub steam_manual: bool,
    pub addons_path: Option<String>,
    pub gameinfo: Option<GameInfoStatus>,
    /// Why the game or its gameinfo.gi could not be used.
    pub problem: Option<String>,
}

/// A VPK unit staged in the temp folder while installing.
pub(crate) struct StagedUnit {
    pub(crate) label: String,
    dir_file: PathBuf,
    chunks: Vec<PathBuf>,
    pub(crate) entries: Vec<IndexEntry>,
    size: u64,
}

/// What an install does to the library (see [`Manager::install_plan`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallPlan {
    /// A new library entry.
    New,
    /// The whole entry is replaced (a mod from files, or new files for one).
    ReplaceMod { id: String },
    /// One file of the entry is replaced by the download: an update, or the
    /// same file again.
    ReplaceFile { id: String, key: String },
    /// The download joins the entry of its GameBanana page as another file.
    AddFile { id: String },
}

impl InstallPlan {
    /// The entry the install changes; `None` for a new one.
    pub fn mod_id(&self) -> Option<&str> {
        match self {
            InstallPlan::New => None,
            InstallPlan::ReplaceMod { id } | InstallPlan::ReplaceFile { id, .. } | InstallPlan::AddFile { id } => Some(id),
        }
    }

    /// Whether files the game may have open are replaced.
    pub fn replaces_files(&self) -> bool {
        matches!(self, InstallPlan::ReplaceMod { .. } | InstallPlan::ReplaceFile { .. })
    }
}

/// A GameBanana page the user attaches to a mod that was added from a file.
#[derive(Debug, Clone, PartialEq)]
pub struct LinkRequest {
    /// Must be [`ModSource::GameBanana`].
    pub source: ModSource,
    pub kind: LinkKind,
    /// What the page says about the mod.
    pub meta: ModMeta,
}

pub struct Manager {
    pub(crate) paths: AppPaths,
    pub(crate) settings: Settings,
    pub(crate) mods: Vec<InstalledMod>,
    pub(crate) profiles: ProfilesState,
    heroes: HeroTable,
    detected: Option<DetectedGame>,
    detect_attempted: bool,
    index_cache: HashMap<String, ModIndex>,
    health: health::Checker,
    fixes: FixesState,
    /// Entries merged into another one when the library was opened.
    merged_on_open: usize,
    /// The search for a broken mod that is going on.
    pub(crate) search: Option<Search>,
    /// Fonts of mods that could not be put into the game, and why.
    pub(crate) font_problems: Vec<(String, String)>,
    /// The checksum of the top bar's layout in the game's own archive, with
    /// that archive's time and size.
    game_bar: Option<((i64, u64), Option<u32>)>,
}

impl Manager {
    /// Opens (or initialises) the data folder.
    pub fn open(root: impl Into<PathBuf>) -> Result<Self> {
        let mut paths = AppPaths::new(root);
        for dir in [paths.root().to_path_buf(), paths.store_dir(), paths.cache_dir()] {
            fs::create_dir_all(&dir).ctx("create folder", &dir)?;
        }
        let settings = util::read_json::<Settings>(&paths.settings_file())?
            .unwrap_or_default()
            .sanitized();
        paths.set_files(settings.files_folder.as_deref().map(Path::new));
        if paths.files_ready() {
            for dir in [paths.mods_dir(), paths.backups_dir()] {
                fs::create_dir_all(&dir).ctx("create folder", &dir)?;
            }
            // Temp folders never survive a restart.
            let _ = util::remove_dir_if_exists(&paths.tmp_dir());
            crate::storage::finish_cleanup(&paths);
        } else {
            log::error!(
                "the folder with the mod files cannot be reached: {}. Nothing in the game folder changes until it is back.",
                paths.files().display()
            );
        }
        let mods = util::read_json::<Vec<InstalledMod>>(&paths.library_file())?.unwrap_or_default();
        let profiles = util::read_json::<ProfilesState>(&paths.profiles_file())?
            .unwrap_or_default()
            .normalized();
        // Only choices about fixes: a damaged file costs them, not the library.
        let fixes = util::read_json::<FixesState>(&paths.fixes_file())
            .unwrap_or_else(|e| {
                log::warn!("ignoring {}: {e}", paths.fixes_file().display());
                None
            })
            .unwrap_or_default();

        let health = health::Checker::new(&paths.tables_dir(), &paths.health_file());
        let mut manager = Manager {
            paths,
            settings,
            mods,
            profiles,
            heroes: HeroTable::builtin(),
            detected: None,
            detect_attempted: false,
            index_cache: HashMap::new(),
            health,
            fixes,
            merged_on_open: 0,
            search: None,
            font_problems: Vec::new(),
            game_bar: None,
        };
        if manager.paths.files_ready() {
            manager.repair()?;
            manager.merge_pages()?;
            manager.look_again()?;
        }
        manager.load_search();
        log::info!(
            "library opened at {}: {} mod(s), {} profile(s), active profile \"{}\"",
            manager.paths.root().display(),
            manager.mods.len(),
            manager.profiles.profiles.len(),
            manager.profiles.active().name
        );
        Ok(manager)
    }

    /// Brings library and profiles back in line with what is on disk. A mod
    /// whose files were deleted outside DCMM stays in the library, marked
    /// (see `missing_files`), so it can be downloaded again or removed; an
    /// entry without any VPK is dropped.
    fn repair(&mut self) -> Result<()> {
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
    fn look_again(&mut self) -> Result<()> {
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
    fn merge_pages(&mut self) -> Result<()> {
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
    fn drop_merged_folders(&self, ids: &[String]) {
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
    fn merge_entries(&mut self, ids: &[String]) -> Result<InstalledMod> {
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

    // -- accessors -----------------------------------------------------------

    pub fn paths(&self) -> &AppPaths {
        &self.paths
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn mods(&self) -> &[InstalledMod] {
        &self.mods
    }

    pub fn profiles(&self) -> &ProfilesState {
        &self.profiles
    }

    pub fn heroes(&self) -> &HeroTable {
        &self.heroes
    }

    /// Adds hero codenames learned from the Deadlock API.
    pub fn extend_heroes<I, A, B>(&mut self, heroes: I)
    where
        I: IntoIterator<Item = (A, B)>,
        A: AsRef<str>,
        B: AsRef<str>,
    {
        self.heroes.extend(heroes);
    }

    pub fn get_mod(&self, id: &str) -> Result<&InstalledMod> {
        self.mods
            .iter()
            .find(|m| m.id == id)
            .ok_or_else(|| Error::ModNotFound(id.to_string()))
    }

    pub(crate) fn get_mod_mut(&mut self, id: &str) -> Result<&mut InstalledMod> {
        self.mods
            .iter_mut()
            .find(|m| m.id == id)
            .ok_or_else(|| Error::ModNotFound(id.to_string()))
    }

    pub(crate) fn save_library(&self) -> Result<()> {
        util::write_json(&self.paths.library_file(), &self.mods)
    }

    pub(crate) fn save_profiles(&self) -> Result<()> {
        util::write_json(&self.paths.profiles_file(), &self.profiles)
    }

    fn save_fixes(&self) -> Result<()> {
        util::write_json(&self.paths.fixes_file(), &self.fixes)
    }

    // -- settings ------------------------------------------------------------

    pub fn update_settings(&mut self, settings: Settings) -> Result<()> {
        let mut settings = settings.sanitized();
        // Changes only together with the files (see `move_files`).
        settings.files_folder = self.settings.files_folder.clone();
        settings.proxy.check()?;
        if let Some(path) = &settings.steam_path {
            let path = PathBuf::from(path);
            if !steam::is_steam_root(&path) {
                return Err(Error::invalid(format!(
                    "{} is not a Steam folder: it has no steamapps folder. Choose the folder Steam is installed in.",
                    path.display()
                )));
            }
            settings.steam_path = Some(util::real_path(&path).display().to_string());
        }
        if settings.steam_path != self.settings.steam_path {
            log::info!(
                "Steam folder: {}",
                settings.steam_path.as_deref().unwrap_or("found automatically")
            );
            // The game is looked for again with the new Steam folder first.
            self.detect_attempted = false;
            self.detected = None;
        }
        if let Some(path) = &settings.game_path {
            // Store the normalised install folder, or fail loudly now.
            let game = GamePaths::new(path)?;
            let normalized = game.root().display().to_string();
            self.settings = Settings {
                game_path: Some(normalized),
                ..settings
            };
        } else {
            self.settings = settings;
        }
        util::write_json(&self.paths.settings_file(), &self.settings)?;
        log::info!("settings saved");
        Ok(())
    }

    /// The password for the player's proxy, if one is saved.
    pub fn proxy_password(&self) -> Option<String> {
        util::read_json::<Secrets>(&self.paths.secrets_file())
            .unwrap_or_else(|e| {
                log::warn!("the saved proxy password could not be read: {e}");
                None
            })
            .and_then(|s| s.proxy_password)
    }

    pub fn set_proxy_password(&mut self, password: Option<String>) -> Result<()> {
        let path = self.paths.secrets_file();
        match password.filter(|p| !p.is_empty()) {
            Some(password) => util::write_json(&path, &Secrets { proxy_password: Some(password) }),
            None => util::remove_file_if_exists(&path),
        }
    }

    // -- game ----------------------------------------------------------------

    /// The game install to work on: the manual folder if one is set,
    /// otherwise whatever Steam detection finds (cached after the first call).
    pub fn game(&mut self) -> Result<GamePaths> {
        if let Some(path) = &self.settings.game_path {
            return GamePaths::new(path);
        }
        if !self.detect_attempted {
            self.redetect();
        }
        self.detected
            .as_ref()
            .map(|d| d.game.clone())
            .ok_or(Error::GameNotFound)
    }

    /// Runs Steam detection again (e.g. after the user installed the game),
    /// looking at a Steam folder chosen by hand first.
    pub fn redetect(&mut self) -> Option<GamePaths> {
        self.detect_attempted = true;
        let custom = self.settings.steam_path.clone().map(PathBuf::from);
        self.detected = steam::detect_deadlock_with(custom.as_deref());
        self.detected.as_ref().map(|d| d.game.clone())
    }

    /// The Steam folder in use: chosen by hand, else the one the game was
    /// found through.
    pub fn steam_root(&self) -> Option<PathBuf> {
        if let Some(path) = &self.settings.steam_path {
            return Some(PathBuf::from(path));
        }
        self.detected.as_ref().map(|d| d.steam_root.clone())
    }

    /// The Steam folder to show: [`Manager::steam_root`], else the first
    /// Steam installation found on this computer.
    fn steam_shown(&self) -> Option<String> {
        self.steam_root()
            .or_else(|| steam::candidate_steam_roots().into_iter().next())
            .map(|p| p.display().to_string())
    }

    pub fn game_status(&mut self) -> GameStatus {
        let manual = self.settings.game_path.is_some();
        match self.game() {
            Ok(game) => {
                let (gameinfo, problem) = match gameinfo::read_status(&game) {
                    Ok(status) => (Some(status), None),
                    Err(e) => {
                        log::warn!("gameinfo.gi could not be inspected: {e}");
                        (None, Some(e.to_string()))
                    }
                };
                GameStatus {
                    found: true,
                    path: Some(game.root().display().to_string()),
                    manual,
                    steam_path: self.steam_shown(),
                    steam_manual: self.settings.steam_path.is_some(),
                    addons_path: Some(game.addons().display().to_string()),
                    gameinfo,
                    problem,
                }
            }
            Err(e) => GameStatus {
                found: false,
                path: self.settings.game_path.clone(),
                manual,
                steam_path: self.steam_shown(),
                steam_manual: self.settings.steam_path.is_some(),
                addons_path: None,
                gameinfo: None,
                problem: Some(e.to_string()),
            },
        }
    }

    pub(crate) fn gameinfo_backup_dir(&self) -> PathBuf {
        self.paths.backups_dir().join("gameinfo")
    }

    /// Patches gameinfo.gi so the game loads the addons folder.
    pub fn enable_mods(&mut self) -> Result<bool> {
        let game = self.game()?;
        let changed = gameinfo::ensure_patched(&game, &self.gameinfo_backup_dir())?;
        self.sync_fonts(&game);
        Ok(changed)
    }

    /// Restores vanilla search paths (mods stay installed but are not loaded).
    pub fn disable_mods(&mut self) -> Result<bool> {
        let game = self.game()?;
        let changed = gameinfo::ensure_unpatched(&game, &self.gameinfo_backup_dir())?;
        self.sync_fonts(&game);
        Ok(changed)
    }

    /// What a check of the game's gameinfo.gi finds.
    pub fn gameinfo_check(&mut self) -> Result<Vec<gameinfo::Finding>> {
        let game = self.game()?;
        let findings = gameinfo::check(&game);
        log::info!(
            "gameinfo.gi checked: {}",
            findings.iter().map(|f| format!("{}: {}", f.level, f.message)).collect::<Vec<_>>().join(" | ")
        );
        Ok(findings)
    }

    /// The copies of gameinfo.gi DCMM kept, newest first.
    pub fn gameinfo_backups(&self) -> Vec<gameinfo::Backup> {
        gameinfo::backups(&self.gameinfo_backup_dir())
    }

    /// Keeps a copy of the game's gameinfo.gi now.
    pub fn gameinfo_back_up(&mut self) -> Result<gameinfo::Backup> {
        let game = self.game()?;
        gameinfo::back_up_now(&game, &self.gameinfo_backup_dir())
    }

    /// Puts a kept copy of gameinfo.gi back (the current file is kept first).
    pub fn gameinfo_restore(&mut self, name: &str) -> Result<()> {
        let game = self.game()?;
        gameinfo::restore(&game, &self.gameinfo_backup_dir(), name)
    }

    // -- installing ----------------------------------------------------------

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

    fn install_from(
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
        let page = source.and_then(|s| match s {
            ModSource::GameBanana { model, item_id, file_id, file_name, .. } => {
                Some((model.as_str(), *item_id, *file_id, file_name.as_str()))
            }
            ModSource::Local { .. } => None,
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

    fn install_inner(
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
            .join(format!(".staging-{}", util::new_id("s")));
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
                let _ = util::remove_dir_if_exists(&staging_dir);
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
        if final_dir.exists() {
            let keep = previous.is_some() && !build && self.settings.backup_before_update && !matches!(plan, InstallPlan::AddFile { .. });
            let swapped = match (&previous, keep) {
                (Some(old), true) => self.archive_mod_dir(old),
                _ => util::remove_dir_if_exists(&final_dir),
            };
            if let Err(e) = swapped {
                let _ = util::remove_dir_if_exists(&staging_dir);
                return Err(e);
            }
        }
        if let Err(e) = fs::rename(&staging_dir, &final_dir) {
            let _ = util::remove_dir_if_exists(&staging_dir);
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
        let files: Vec<ModFile> = match &meta.source {
            Some(ModSource::GameBanana { file_id, file_name, file_added, .. }) => {
                let others: Vec<&ModFile> = old_files.iter().filter(|f| keeps_units && Some(&f.key) != replaced_key.as_ref()).collect();
                let replaced = replaced_key.as_ref().and_then(|key| old_files.iter().find(|f| &f.key == key));
                let file = ModFile {
                    key: ModFile::key_for(*file_id, others.iter().map(|f| f.key.as_str())),
                    file_id: *file_id,
                    file_name: file_name.clone(),
                    file_added: *file_added,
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
            None => {
                self.mods.push(installed.clone());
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
        }
        self.save_library()?;
        Ok(installed)
    }

    fn fresh_id(&self, source: Option<&ModSource>) -> String {
        let base = match source {
            Some(ModSource::GameBanana {
                item_id, file_id, ..
            }) => format!("gb-{item_id}-{file_id}"),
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

    // -- library edits ---------------------------------------------------------

    /// Deletes a mod's files and forgets it everywhere.
    pub fn remove_mod(&mut self, id: &str) -> Result<()> {
        let name = self.get_mod(id)?.name.clone();
        if self.search.as_ref().is_some_and(|s| s.mods.iter().any(|m| m.id == id)) {
            return Err(Error::invalid(format!(
                "\"{name}\" is part of the search for the broken mod. Finish or stop the search first."
            )));
        }
        self.files_ready()?;
        util::remove_dir_if_exists(&self.paths.mod_dir(id))?;
        self.mods.retain(|m| m.id != id);
        self.index_cache.remove(id);
        self.health.forget(id);
        for profile in &mut self.profiles.profiles {
            profile.remove(id);
        }
        self.save_library()?;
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
        let path = self.paths.mod_dir(id).join(INDEX_FILE);
        match index {
            Some(mut index) if index.units.len() == count => {
                let entries = index.units.remove(from);
                index.units.insert(to, entries);
                util::write_json(&path, &index)?;
                self.index_cache.insert(id.to_string(), index);
            }
            _ => {
                // Rebuilt from the VPKs the next time it is needed.
                util::remove_file_if_exists(&path)?;
                self.forget_index(id);
            }
        }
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
        for i in &gone {
            for name in std::iter::once(&m.units[*i].file).chain(m.units[*i].chunks.iter()) {
                util::remove_file_if_exists(&dir.join(name))?;
            }
        }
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
        match reduced {
            Some(index) => {
                util::write_json(&dir.join(INDEX_FILE), &index)?;
                self.index_cache.insert(id.to_string(), index);
            }
            None => {
                util::remove_file_if_exists(&dir.join(INDEX_FILE))?;
                self.forget_index(id);
            }
        }
        self.health.forget(id);
        log::info!("mod \"{}\" ({id}): file {} removed with {} VPK(s)", updated.name, file.file_name, gone.len());
        Ok(updated)
    }

    /// What is packed in each VPK of a mod: path, checksum and size.
    pub fn mod_index(&mut self, id: &str) -> Result<ModIndex> {
        self.index(id).cloned()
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
        let updated = m.clone();
        self.save_library()?;
        log::info!("mod \"{}\" ({id}) unlinked from GameBanana", updated.name);
        Ok(updated)
    }

    pub(crate) fn index(&mut self, id: &str) -> Result<&ModIndex> {
        if !self.index_cache.contains_key(id) {
            let m = self.get_mod(id)?;
            let dir = self.paths.mod_dir(id);
            let index = match util::read_json::<ModIndex>(&dir.join(INDEX_FILE))? {
                Some(index) if index.units.len() == m.units.len() => index,
                _ => {
                    // Missing or stale: rebuild from the VPKs themselves.
                    log::info!("rebuilding file index for mod {id}");
                    let mut index = ModIndex::default();
                    for unit in &m.units {
                        let directory = vpk::read_directory(&dir.join(&unit.file))?;
                        index
                            .units
                            .push(directory.entries.iter().map(IndexEntry::from).collect());
                    }
                    util::write_json(&dir.join(INDEX_FILE), &index)?;
                    index
                }
            };
            self.index_cache.insert(id.to_string(), index);
        }
        Ok(&self.index_cache[id])
    }

    pub(crate) fn forget_index(&mut self, id: &str) {
        self.index_cache.remove(id);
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
        let visual = |path: &str| path.starts_with("models/") || path.starts_with("materials/");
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

    fn preview_archives(&self, id: &str) -> Result<Vec<crate::preview::Archive>> {
        let dir = self.paths.mod_dir(id);
        let units = &self.get_mod(id)?.units;
        Ok(units.iter().map(|u| crate::preview::Archive { dir: dir.join(&u.file), chunks: u.chunks.iter().map(|c| dir.join(c)).collect() }).collect())
    }

    /// The VPKs a mod is shown with, the first one wins: the one looked at,
    /// then the others that are on. One that is off is shown in place of
    /// those that bring the same model, as if it had been chosen instead.
    /// `plain` leaves out what DCMM changed, to show what is underneath.
    fn shown_units(&mut self, id: &str, unit: usize, plain: bool) -> Result<Vec<usize>> {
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
                files.filter(|f| f.is_file()).map(|dir| crate::preview::Archive { dir, chunks: Vec::new() }).collect()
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

    // -- skins with other colors, or without some of their parts -------------

    /// The name the game has for a hero (`ghost` for Lady Geist).
    pub fn hero_code(&self, hero: &str) -> Option<String> {
        let key = heroes::hero_key(hero);
        self.heroes.entries().into_iter().find(|(_, name)| heroes::hero_key(name) == key).map(|(code, _)| code)
    }

    /// Collects what a changed skin is made of.
    pub fn paint_job(&mut self, from: &PaintFrom) -> Result<PaintJob> {
        let (sources, own) = self.preview_sources(from, crate::preview::With::Mod, true)?;
        Ok(match from {
            PaintFrom::Hero { hero } => {
                let pictures = self.hero_picture_files(hero);
                PaintJob { sources, own, parts: Vec::new(), from: None, from_name: hero.clone(), hero: Some(hero.clone()), pictures, nsfw: false }
            }
            PaintFrom::Mod { id, unit } => {
                let units = self.shown_units(id, *unit, true)?;
                let hero = self.get_mod(id)?.hero.clone();
                let pictures = hero.as_deref().map(|h| self.hero_picture_files(h)).unwrap_or_default();
                let m = self.get_mod(id)?;
                let parts = crate::recolored::parts_of(&units.iter().map(|i| &m.units[*i]).collect::<Vec<_>>(), &self.paths.mod_dir(id));
                // A second change still starts from the first skin.
                let (from, from_name) = match &m.recolored {
                    Some(r) if m.changes_unit().is_some() => (r.from.clone(), r.from_name.clone()),
                    _ => (Some(m.id.clone()), m.name.clone()),
                };
                PaintJob { sources, own, parts, from, from_name, hero, pictures, nsfw: m.nsfw }
            }
        })
    }

    /// Adds a skin with other colors or fewer parts to the library, or changes
    /// one made this way again. `changes` is the VPK with what differs.
    pub fn add_painted(&mut self, job: &PaintJob, changes: &Path, request: &PaintRequest, enable_new: bool) -> Result<InstalledMod> {
        check_cover(request.cover.as_deref())?;
        let name = request.name.trim();
        if name.is_empty() {
            return Err(Error::invalid("the skin needs a name"));
        }
        if let Some(id) = &request.replace {
            if self.get_mod(id)?.recolored.is_none() {
                return Err(Error::invalid("only a skin changed with DCMM can be changed again"));
            }
        }
        let colors = !request.recolor.is_none();
        let hidden: Vec<String> = request.hidden.iter().map(|p| p.to_ascii_lowercase()).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
        let size = fs::metadata(changes).ctx("inspect", changes)?.len();
        let label = crate::model::changes_label(colors, !hidden.is_empty());
        let mut parts = vec![archive::VpkPart { label: label.into(), path: changes.to_path_buf(), chunks: Vec::new(), size }];
        parts.extend(job.parts.iter().cloned());
        let meta = ModMeta {
            name: name.to_string(),
            category: Some("Skins".into()),
            hero: job.hero.clone(),
            thumbnail: request.cover.clone(),
            description: Some({
                let what = if hidden.is_empty() { "with other colors" } else if !colors { "without some of its parts" } else { "with other colors and without some of its parts" };
                match &job.from {
                    Some(_) => format!("\"{}\" {what}, made with DCMM.", job.from_name),
                    None => format!("{} {what}, made with DCMM.", job.from_name),
                }
            }),
            nsfw: job.nsfw,
            source: Some(ModSource::Local { original_path: String::new() }),
            ..ModMeta::default()
        };
        let made = self.install_from(InstallFrom::Own(&parts), meta, request.replace.as_deref(), None, enable_new)?;
        let id = made.id.clone();
        let m = self.get_mod_mut(&id)?;
        m.recolored = Some(Recolored {
            from: job.from.clone(),
            from_name: job.from_name.clone(),
            model: request.model.clone(),
            recolor: request.recolor.clone(),
            pictures: request.pictures && colors,
            hidden: hidden.clone(),
        });
        if request.replace.is_some() {
            // The name can be changed along with the skin.
            m.name = name.to_string();
        }
        self.save_library()?;

        let source = match &request.from {
            PaintFrom::Mod { id: source, .. } if request.replace.is_none() => Some(source.clone()),
            _ => None,
        };
        if let Some(source) = source {
            // Next to the skin it was made from, just above it.
            let profile = self.profiles.active_mut();
            let mut order: Vec<String> = profile.entries.iter().map(|e| e.mod_id.clone()).filter(|e| *e != id).collect();
            let at = order.iter().position(|e| *e == source).unwrap_or(0);
            order.insert(at, id.clone());
            profile.reorder(&order);
            if request.instead {
                profile.set_enabled(&source, false);
            }
            self.save_profiles()?;
            if request.instead {
                self.forget_held(&[&source])?;
            }
        }
        log::info!(
            "\"{name}\" ({id}): {} with {} change(s) of color and {} hidden part(s){}{}",
            job.from_name,
            request.recolor.changes.len(),
            hidden.len(),
            if request.replace.is_some() { ", in place of what was changed before" } else { "" },
            if request.instead { "; it takes the place of the skin it was made from" } else { "" }
        );
        self.get_mod(&id).cloned()
    }

    // -- pictures of a hero --------------------------------------------------

    /// The files of a hero's pictures; empty when the game does not say.
    fn hero_picture_files(&mut self, hero: &str) -> Vec<String> {
        self.hero_pictures(hero).map(|files| files.into_iter().map(|f| f.1).collect()).unwrap_or_else(|e| {
            log::warn!("the pictures of {hero} were not found: {e}");
            Vec::new()
        })
    }

    fn hero_pictures(&mut self, hero: &str) -> Result<Vec<(heropics::Kind, String)>> {
        let code = self.hero_code(hero).ok_or_else(|| Error::invalid(format!("{hero} is not a hero DCMM knows")))?;
        heropics::files(&self.preview_game(), &code).map_err(Error::invalid)
    }

    /// The pictures the game's interface shows of a hero: as the game has
    /// them, or as a mod of the library (`id`) shows them.
    pub fn read_hero_pictures(&mut self, hero: &str, id: Option<&str>) -> Result<Vec<heropics::Picture>> {
        let files = self.hero_pictures(hero)?;
        let mut archives = match id {
            Some(id) => self.preview_archives(id)?,
            None => Vec::new(),
        };
        let own = archives.len();
        archives.extend(self.preview_game().archives);
        let pictures = heropics::read(&crate::preview::Sources { archives }, own, &files);
        if pictures.is_empty() {
            return Err(Error::invalid(format!("the game's pictures of {hero} could not be read")));
        }
        Ok(pictures)
    }

    /// Makes a mod out of pictures the player chose for a hero, or changes
    /// one made this way: what is not named in the request stays.
    pub fn save_hero_pictures(&mut self, request: &PicturesRequest, enable_new: bool) -> Result<InstalledMod> {
        check_cover(request.cover.as_deref())?;
        let name = request.name.trim();
        if name.is_empty() {
            return Err(Error::invalid("the mod needs a name"));
        }
        let files = self.hero_pictures(&request.hero)?;
        let game = self.preview_game();
        let mut kept: Vec<(heropics::Kind, String, Vec<u8>)> = Vec::new();
        if let Some(id) = &request.replace {
            if self.get_mod(id)?.pictures.as_ref().is_none_or(|p| p.hero != request.hero) {
                return Err(Error::invalid(format!("this mod does not hold pictures of {}", request.hero)));
            }
            let mine = crate::preview::Sources { archives: self.preview_archives(id)? };
            let mut found = mine.get(&files.iter().map(|f| f.1.clone()).collect());
            let stays = |kind: &heropics::Kind| !request.drop.contains(kind) && !request.pictures.iter().any(|(k, _)| k == kind);
            kept.extend(files.iter().filter(|(kind, _)| stays(kind)).filter_map(|(kind, path)| Some((*kind, path.clone(), found.remove(path)?.1))));
        }
        for (kind, pixels) in &request.pictures {
            let Some((_, path)) = files.iter().find(|f| f.0 == *kind) else {
                return Err(Error::invalid(format!("the game has no such picture of {}", request.hero)));
            };
            let (_, original) = game.get(&std::collections::BTreeSet::from([path.clone()])).remove(path).ok_or_else(|| Error::invalid(format!("{path} was not found in the game")))?;
            kept.push((*kind, path.clone(), heropics::replace(&original, pixels).map_err(Error::invalid)?));
        }
        if kept.is_empty() {
            return Err(Error::invalid("no picture was chosen"));
        }
        kept.sort_by_key(|k| k.0);
        let kinds: Vec<heropics::Kind> = kept.iter().map(|k| k.0).collect();
        let folder = self.paths.tmp_dir().join(util::new_id("pictures"));
        let file = folder.join("pictures.vpk");
        let made = vpk::write_vpk(&file, &kept.into_iter().map(|(_, path, bytes)| (path, bytes)).collect::<Vec<_>>()).and_then(|()| {
            let meta = made_for(&request.hero, name, request.cover.as_deref(), "Pictures of {} for the game's interface, made with DCMM.");
            self.add_own_file(crate::model::PICTURES_LABEL, &file, meta, request.replace.as_deref(), enable_new)
        });
        if let Err(e) = util::remove_dir_if_exists(&folder) {
            log::warn!("could not clean up {}: {e}", folder.display());
        }
        let id = made?;
        self.get_mod_mut(&id)?.pictures = Some(HeroPictures { hero: request.hero.clone(), kinds: kinds.clone() });
        self.save_library()?;
        log::info!("\"{name}\" ({id}): {} picture(s) of {}: {kinds:?}", kinds.len(), request.hero);
        self.get_mod(&id).cloned()
    }

    /// Puts a VPK made here into the library: as a new mod, or as the only
    /// file of one that was made this way before.
    fn add_own_file(&mut self, label: &str, file: &Path, meta: ModMeta, replace: Option<&str>, enable_new: bool) -> Result<String> {
        let size = fs::metadata(file).ctx("inspect", file)?.len();
        let parts = [archive::VpkPart { label: label.into(), path: file.to_path_buf(), chunks: Vec::new(), size }];
        let name = meta.name.clone();
        let id = self.install_from(InstallFrom::Own(&parts), meta, replace, None, enable_new)?.id;
        self.get_mod_mut(&id)?.name = name;
        Ok(id)
    }

    // -- sounds of a hero ----------------------------------------------------

    /// Where the sounds of a hero are found, with those of a mod (`id`) made
    /// for this hero before.
    pub fn sound_place(&mut self, hero: &str, id: Option<&str>) -> Result<crate::herosounds::Place> {
        let code = self.hero_code(hero).ok_or_else(|| Error::invalid(format!("{hero} is not a hero DCMM knows")))?;
        let own = match id {
            Some(id) if self.get_mod(id)?.sounds.as_ref().is_none_or(|s| s.hero != hero) => return Err(Error::invalid(format!("this mod does not hold sounds of {hero}"))),
            Some(id) => self.preview_archives(id)?,
            None => Vec::new(),
        };
        let words = self.game()?.citadel().join("resource").join("localization");
        Ok(crate::herosounds::Place { game: self.preview_game(), own: crate::preview::Sources { archives: own }, words, heroes: self.heroes.clone(), code })
    }

    /// Puts a VPK with sounds the player chose for a hero into the library.
    /// `count`: how many it holds.
    pub fn add_hero_sounds(&mut self, request: &crate::herosounds::SoundsRequest, file: &Path, count: usize, enable_new: bool) -> Result<InstalledMod> {
        check_cover(request.cover.as_deref())?;
        let name = request.name.trim();
        if name.is_empty() {
            return Err(Error::invalid("the mod needs a name"));
        }
        let meta = made_for(&request.hero, name, request.cover.as_deref(), "Sounds of {}, made with DCMM.");
        let id = self.add_own_file(crate::model::SOUNDS_LABEL, file, meta, request.replace.as_deref(), enable_new)?;
        self.get_mod_mut(&id)?.sounds = Some(HeroSounds { hero: request.hero.clone(), count });
        self.save_library()?;
        log::info!("\"{name}\" ({id}): {count} sound(s) of {}", request.hero);
        self.get_mod(&id).cloned()
    }

    // -- colors of a hero's effects ------------------------------------------

    /// Where the effects of a hero's abilities are found.
    pub fn effects_place(&mut self, hero: &str) -> Result<crate::herofx::Place> {
        let code = self.hero_code(hero).ok_or_else(|| Error::invalid(format!("{hero} is not a hero DCMM knows")))?;
        let words = self.game()?.citadel().join("resource").join("localization");
        Ok(crate::herofx::Place { game: self.preview_game(), words, heroes: self.heroes.clone(), code })
    }

    /// Puts effects in other colors into the library: as a new mod, or in
    /// place of what one made this way had. `file` is the VPK with them.
    pub fn add_hero_effects(&mut self, request: &crate::herofx::EffectsRequest, file: &Path, count: usize, enable_new: bool) -> Result<InstalledMod> {
        check_cover(request.cover.as_deref())?;
        let name = request.name.trim();
        if name.is_empty() {
            return Err(Error::invalid("the mod needs a name"));
        }
        if let Some(id) = &request.replace {
            if self.get_mod(id)?.effects.as_ref().is_none_or(|e| e.hero != request.hero) {
                return Err(Error::invalid(format!("this mod does not hold effects of {}", request.hero)));
            }
        }
        let meta = made_for(&request.hero, name, request.cover.as_deref(), "The abilities of {} in other colors, made with DCMM.");
        let id = self.add_own_file(crate::model::EFFECTS_LABEL, file, meta, request.replace.as_deref(), enable_new)?;
        let colors = request.colors.iter().map(|(group, recolor)| (group.clone(), recolor.clone())).collect();
        self.get_mod_mut(&id)?.effects = Some(HeroEffects { hero: request.hero.clone(), count, colors });
        self.save_library()?;
        log::info!("\"{name}\" ({id}): {count} effect file(s) of {} in other colors", request.hero);
        self.get_mod(&id).cloned()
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

    // -- profiles ------------------------------------------------------------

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
    fn forget_held(&mut self, ids: &[&str]) -> Result<()> {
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

    // -- searching for a broken mod -------------------------------------------

    /// Takes up a search from an earlier run, if everything it needs is
    /// still there.
    fn load_search(&mut self) {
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
    fn set_up_round(&mut self) -> Result<()> {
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
    fn skins_beside(&self, id: &str) -> Result<Vec<String>> {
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

    // -- deployment ----------------------------------------------------------

    /// Enabled VPK units of the active profile, in load order.
    pub fn desired_units(&self) -> Vec<DesiredUnit> {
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
        let report = deploy::deploy(&game.addons(), &self.profiles.active().name, &desired, prefer_link)?;
        self.sync_fonts(&game);
        Ok(report)
    }

    /// Would [`Manager::deploy`] change anything? `None` if the game is unknown.
    pub fn deploy_status(&mut self) -> Option<DeployStatus> {
        let game = self.game().ok()?;
        if !self.paths.files_ready() {
            // Nothing can be applied until the files are back.
            let manifest = deploy::load_manifest(&game.addons());
            return Some(DeployStatus {
                in_sync: true,
                pending: 0,
                deployed: manifest.units.len(),
                unmanaged: deploy::unmanaged_files(&game.addons(), &manifest),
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
        let mut status = deploy::status(&game.addons(), &desired);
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

    // -- mod health ------------------------------------------------------------

    /// What the checker needs to know about a mod: its switched-on VPKs and
    /// the in-game text files in each.
    fn check_mod(&mut self, id: &str) -> Result<CheckMod> {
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
    fn name_files(&mut self, m: &mut CheckMod) {
        let on: Vec<usize> = m.units.iter().map(|u| u.unit).collect();
        if let Ok(index) = self.index(&m.id) {
            let entries = on.iter().filter_map(|i| index.units.get(*i)).flatten();
            m.files = entries.filter(|IndexEntry(path, _, _)| crate::tables::can_point_to(path) || crate::revive::moves_models(path)).map(|IndexEntry(path, _, _)| path.clone()).collect();
        }
    }

    /// Notes how the game's tables changed, when there is a new version of
    /// the game. Then a copy of one is recognized later, whichever version
    /// it is from.
    pub fn note_tables(&mut self) {
        if let Ok(game) = self.game() {
            self.health.note(&game.citadel());
        }
    }

    /// Checks every installed mod against the current game (a mod whose
    /// files are missing cannot be checked).
    pub fn mod_health(&mut self) -> Vec<ModHealth> {
        let citadel = self.game().ok().map(|g| g.citadel());
        let ids: Vec<String> = self.mods.iter().filter(|m| !self.files_missing(m)).map(|m| m.id.clone()).collect();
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

    /// Adds the files that the mods need and that neither they, nor the game,
    /// nor another mod that is on have.
    fn find_lost_files(&mut self, citadel: &Path, mods: &[CheckMod], out: &mut [ModHealth]) {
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
    /// checker sees them.
    fn active_check_mods(&mut self) -> Vec<CheckMod> {
        let ids: Vec<String> = self
            .profiles
            .active()
            .entries
            .iter()
            .filter(|e| e.enabled)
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
    fn fixes_unit(&mut self, game: &GamePaths, build: bool) -> Result<Option<(DesiredUnit, bool)>> {
        let mods = self.active_check_mods();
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
        Ok(Some((
            DesiredUnit {
                mod_id: health::FIXES_ID.to_string(),
                unit: 0,
                dir_file: file,
                chunk_files: Vec::new(),
            },
            current,
        )))
    }

    /// The VPK that makes the game's top bar write down what it shows, `None`
    /// while the live view is switched off. With `build`, it is made if it is
    /// missing; without, the flag says whether it is there.
    fn live_unit(&mut self, game: &GamePaths, build: bool) -> Result<Option<(DesiredUnit, bool)>> {
        let folder = self.paths.live_dir();
        let others = |but: Option<&str>| {
            let files = fs::read_dir(&folder).into_iter().flatten().flatten();
            files.filter(|f| but != f.file_name().to_str()).filter_map(|f| util::remove_file_if_exists(&f.path()).err()).for_each(|e| log::warn!("live view: {e}"));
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
    fn top_bar(&mut self, game: &GamePaths) -> Option<(u32, Option<String>, Vec<crate::preview::Archive>)> {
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
            let entries = vpk::list_in(&dir, |folder, kind| folder == "panorama/layout" && kind == "vxml_c").unwrap_or_default();
            self.game_bar = Some((stamp, entries.iter().find(|e| e.path == live::LAYOUT).map(|e| e.crc)));
        }
        let crc = self.game_bar?.1?;
        Some((crc, None, vec![crate::preview::Archive { dir, chunks: Vec::new() }]))
    }

    /// Files that fixes put where the mod itself has none, by mod: a hero's
    /// former model in the place of the present one.
    fn placed_files(&mut self) -> Vec<(String, IndexEntry)> {
        let Ok(citadel) = self.game().map(|g| g.citadel()) else { return Vec::new() };
        let mods = self.active_check_mods();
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
    fn mark_tables(&mut self, found: &mut [Conflict]) {
        if found.is_empty() {
            return;
        }
        let Ok(citadel) = self.game().map(|g| g.citadel()) else { return };
        let mods = self.active_check_mods();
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
        let autoexec = fs::read(game.autoexec()).map_or_else(|_| String::new(), |b| format!("{:08x}-{}", crc32fast::hash(&b), b.len()));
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
            // A mod removed since then cannot be looked into.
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

    fn describe_unmanaged(&self, addons: &Path, manifest: &deploy::Manifest, name: String) -> UnmanagedFile {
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

    /// Where a mod's VPKs are in the game's addons folder now (its first
    /// VPK's `pakNN_dir.vpk` first), from the deploy manifest. Empty when the
    /// mod is not placed there (switched off, or changes not applied yet).
    pub fn deployed_paths(&mut self, id: &str) -> Result<Vec<PathBuf>> {
        let id = self.get_mod(id)?.id.clone();
        let addons = self.game()?.addons();
        let manifest = deploy::load_manifest(&addons);
        let mut units: Vec<&deploy::DeployedUnit> = manifest.units.iter().filter(|u| u.mod_id == id).collect();
        units.sort_by_key(|u| u.unit);
        Ok(units
            .iter()
            .flat_map(|u| u.files.first())
            .map(|f| addons.join(f))
            .filter(|p| p.is_file())
            .collect())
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

    /// Bytes used by the mod storage folder.
    pub fn storage_size(&self) -> u64 {
        util::dir_size(&self.paths.mods_dir())
    }
}

/// What `secrets.json` holds.
#[derive(serde::Serialize, serde::Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct Secrets {
    proxy_password: Option<String>,
}

/// What the library says about a mod made here for a hero.
fn made_for(hero: &str, name: &str, cover: Option<&str>, about: &str) -> ModMeta {
    ModMeta {
        name: name.to_string(),
        hero: Some(hero.to_string()),
        thumbnail: cover.map(str::to_string),
        description: Some(about.replace("{}", hero)),
        source: Some(ModSource::Local { original_path: String::new() }),
        ..ModMeta::default()
    }
}

/// A cover is stored with the library, so it has to be a small picture.
fn check_cover(cover: Option<&str>) -> Result<()> {
    const MAX_COVER: usize = 2 * 1024 * 1024;
    match cover {
        Some(cover) if !cover.starts_with("data:image/") || cover.len() > MAX_COVER => Err(Error::invalid("the cover must be a picture of at most 2 MB")),
        _ => Ok(()),
    }
}

/// Where the VPKs of an install come from.
enum InstallFrom<'a> {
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
fn suggested_name(path: &Path) -> String {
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
fn storage_number(name: &str) -> Option<usize> {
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
