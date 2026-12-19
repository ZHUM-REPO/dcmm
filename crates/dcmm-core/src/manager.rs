//! The mod library: installing, removing, enabling, ordering and deploying.
//!
//! [`Manager`] owns everything DCMM persists (`settings.json`, `library.json`,
//! `profiles.json` and the per-mod storage folders). The GUI holds one
//! instance behind a mutex and calls these methods from its commands.

use crate::archive::{self, ExtractedVpk, Limits};
use crate::conflicts::{self, Conflict, IndexEntry, ModIndex};
use crate::deploy::{self, DeployReport, DeployStatus, DesiredUnit};
use crate::error::{Error, IoContext, Result};
use crate::game::GamePaths;
use crate::gameinfo::{self, GameInfoStatus};
use crate::health::{self, CheckMod, CheckUnit, FixChoice, FixesState, ModHealth};
use crate::heroes::{self, hero_key, HeroTable};
use crate::model::{
    DeployMethod, InstalledMod, LinkKind, LocalModRequest, LocalPart, LocalPreview, ModMeta, ModSource, ReplaceRequest,
    Settings, UnmanagedFile, UpdateInfo, VpkUnit,
};
use crate::paths::AppPaths;
use crate::profiles::{ProfileEntry, ProfilesState};
use crate::steam::{self, DetectedGame};
use crate::util;
use crate::vpk;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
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
}

impl Manager {
    /// Opens (or initialises) the data folder.
    pub fn open(root: impl Into<PathBuf>) -> Result<Self> {
        let paths = AppPaths::new(root);
        for dir in [
            paths.root().to_path_buf(),
            paths.mods_dir(),
            paths.backups_dir(),
            paths.store_dir(),
            paths.cache_dir(),
        ] {
            fs::create_dir_all(&dir).ctx("create folder", &dir)?;
        }
        // Temp folders never survive a restart.
        let _ = util::remove_dir_if_exists(&paths.tmp_dir());

        let settings = util::read_json::<Settings>(&paths.settings_file())?
            .unwrap_or_default()
            .sanitized();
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

        let mut manager = Manager {
            paths,
            settings,
            mods,
            profiles,
            heroes: HeroTable::builtin(),
            detected: None,
            detect_attempted: false,
            index_cache: HashMap::new(),
            health: health::Checker::default(),
            fixes,
        };
        manager.repair()?;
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

    fn get_mod_mut(&mut self, id: &str) -> Result<&mut InstalledMod> {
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

    fn gameinfo_backup_dir(&self) -> PathBuf {
        self.paths.backups_dir().join("gameinfo")
    }

    /// Patches gameinfo.gi so the game loads the addons folder.
    pub fn enable_mods(&mut self) -> Result<bool> {
        let game = self.game()?;
        gameinfo::ensure_patched(&game, &self.gameinfo_backup_dir())
    }

    /// Restores vanilla search paths (mods stay installed but are not loaded).
    pub fn disable_mods(&mut self) -> Result<bool> {
        let game = self.game()?;
        gameinfo::ensure_unpatched(&game, &self.gameinfo_backup_dir())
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
        self.install_from(InstallFrom::File(source), meta, replace, enable_new)
    }

    /// Installs VPKs chosen by hand as one new mod, in the order given (the
    /// first wins where two change the same file): `(name in the mod, path)`,
    /// each `*_dir.vpk` with the chunk files next to it.
    pub fn install_parts(&mut self, parts: &[(String, PathBuf)], meta: ModMeta, enable_new: bool) -> Result<InstalledMod> {
        self.install_from(InstallFrom::Parts(parts), meta, None, enable_new)
    }

    fn install_from(
        &mut self,
        from: InstallFrom<'_>,
        meta: ModMeta,
        replace: Option<&str>,
        enable_new: bool,
    ) -> Result<InstalledMod> {
        let source = from.origin();
        let tmp = self.paths.tmp_dir().join(util::new_id("install"));
        let result = self.install_inner(from, &tmp, meta, replace, enable_new);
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
        result
    }

    /// The library entry that installing with these arguments would replace:
    /// the mod named by `replace`, or the mod that already holds the same
    /// GameBanana file. `None` means a new mod would be added.
    pub fn install_target(&self, source: Option<&ModSource>, replace: Option<&str>) -> Option<&InstalledMod> {
        if let Some(id) = replace {
            if let Some(found) = self.mods.iter().find(|m| m.id == id) {
                return Some(found);
            }
        }
        let file_id = source.and_then(|s| s.file_id()).filter(|id| *id != 0)?;
        self.mods.iter().find(|m| m.source.file_id() == Some(file_id))
    }

    fn install_inner(
        &mut self,
        from: InstallFrom<'_>,
        tmp: &Path,
        meta: ModMeta,
        replace: Option<&str>,
        enable_new: bool,
    ) -> Result<InstalledMod> {
        let source = from.origin();
        let source = source.as_path();
        // An archive's VPKs that change the same files are alternatives: only
        // the first starts switched on. VPKs chosen by hand are all wanted.
        let pick_one = matches!(from, InstallFrom::File(_));
        let extracted = match from {
            InstallFrom::File(path) => archive::extract_vpks(path, &tmp.join("extract"), Limits::default())?,
            InstallFrom::Parts(parts) => archive::copy_vpk_parts(parts, &tmp.join("extract"), Limits::default())?,
        };
        let staged = stage_units(extracted, source)?;

        // Which library entry (if any) does this install replace?
        let existing_id: Option<String> = match replace {
            Some(id) => Some(self.get_mod(id)?.id.clone()),
            // A file id of 0 means "not known" (a page linked by hand, an
            // imported mod): it identifies nothing.
            None => meta
                .source
                .as_ref()
                .and_then(|s| s.file_id())
                .filter(|file_id| *file_id != 0)
                .and_then(|file_id| {
                    self.mods
                        .iter()
                        .find(|m| m.source.file_id() == Some(file_id))
                        .map(|m| m.id.clone())
                }),
        };
        let previous = existing_id
            .as_deref()
            .and_then(|id| self.mods.iter().find(|m| m.id == id).cloned());
        let id = match &existing_id {
            Some(id) => id.clone(),
            None => self.fresh_id(meta.source.as_ref()),
        };

        // Move the VPKs into a staging folder next to the final one, so a
        // failure never damages the currently installed version.
        let final_dir = self.paths.mod_dir(&id);
        let staging_dir = self
            .paths
            .mods_dir()
            .join(format!(".staging-{}", util::new_id("s")));
        fs::create_dir_all(&staging_dir).ctx("create folder", &staging_dir)?;
        let built = build_units(&staged, &staging_dir, previous.as_ref());
        let (mut units, index) = match built {
            Ok(v) => v,
            Err(e) => {
                let _ = util::remove_dir_if_exists(&staging_dir);
                return Err(e);
            }
        };

        let has_variants = index.units_overlap();
        if has_variants && previous.is_none() && pick_one {
            // "Pick one" variants: enable only the first.
            for unit in units.iter_mut().skip(1) {
                unit.enabled = false;
            }
        }
        if !units.iter().any(|u| u.enabled) {
            units[0].enabled = true;
        }
        if let Err(e) = util::write_json(&staging_dir.join(INDEX_FILE), &index) {
            let _ = util::remove_dir_if_exists(&staging_dir);
            return Err(e);
        }

        // Swap the new files in.
        if final_dir.exists() {
            let keep = previous.is_some() && self.settings.backup_before_update;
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
        let all_paths = index.units.iter().flatten().map(|e| e.0.as_str());
        let detected_hero = self.heroes.detect(all_paths);
        let mut folders: BTreeMap<String, u32> = BTreeMap::new();
        for unit in &units {
            for (folder, count) in &unit.folders {
                *folders.entry(folder.clone()).or_default() += count;
            }
        }
        let now = util::now_unix();
        let fallback_name = source
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Mod".into());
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
        let source_info = meta
            .source
            .or_else(|| previous.as_ref().map(|p| p.source.clone()))
            .unwrap_or_else(|| ModSource::Local {
                original_path: source.display().to_string(),
            });

        let installed = InstalledMod {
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
            kind: heroes::classify(&folders),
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
            version: meta.version,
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
            // An update installed (or another file put in) ends the skip.
            skipped_update: None,
        };

        self.index_cache.insert(id.clone(), index);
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
        let m = self.get_mod_mut(id)?;
        let skipped = update.as_ref().is_some_and(|u| m.skipped_update == Some(u.file_id));
        log::debug!(
            "mod {id}: {}",
            match (&update, skipped) {
                (Some(u), true) => format!("the update to {} was skipped", u.file_name),
                (Some(_), false) => "an update is available".to_string(),
                (None, _) => "no update pending".to_string(),
            }
        );
        m.update = if skipped { None } else { update };
        self.save_library()
    }

    /// Skips a mod's pending update: it is not offered again until the
    /// author publishes a newer file.
    pub fn skip_update(&mut self, id: &str) -> Result<()> {
        let m = self.get_mod_mut(id)?;
        let Some(update) = m.update.take() else {
            return Err(Error::invalid(format!("\"{}\" has no update to skip", m.name)));
        };
        m.skipped_update = Some(update.file_id);
        log::info!("mod \"{}\" ({id}): the update to {} is skipped", m.name, update.file_name);
        self.save_library()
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
        // Two library entries for one GameBanana file would confuse updates.
        if file_id != 0 {
            if let Some(other) = self.mods.iter().find(|m| m.id != id && m.source.file_id() == Some(file_id)) {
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
            let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
            if !stem.trim().is_empty() {
                m.name = stem.to_string();
            }
        }
        if !m.hero_edited {
            m.hero = detected_hero;
        }
        m.source = ModSource::Local { original_path: origin };
        m.link_kind = None;
        m.update = None;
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

    fn index(&mut self, id: &str) -> Result<&ModIndex> {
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

    pub fn delete_profile(&mut self, id: &str) -> Result<()> {
        self.profiles.delete(id)?;
        self.save_profiles()?;
        log::info!("deleted profile {id}");
        Ok(())
    }

    pub fn set_active_profile(&mut self, id: &str) -> Result<()> {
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
        let mut desired = Vec::new();
        match self.fixes_unit(&game, true) {
            Ok(Some((unit, _))) => desired.push(unit),
            Ok(None) => {}
            // The game works without the fixes, so they do not stop the mods.
            Err(e) => log::warn!("health: the fixes could not be built, deploying without them: {e}"),
        }
        desired.extend(self.desired_units());
        let prefer_link = self.settings.deploy_method == DeployMethod::Auto;
        deploy::deploy(
            &game.addons(),
            &self.profiles.active().name,
            &desired,
            prefer_link,
        )
    }

    /// Would [`Manager::deploy`] change anything? `None` if the game is unknown.
    pub fn deploy_status(&mut self) -> Option<DeployStatus> {
        let game = self.game().ok()?;
        let mut desired = Vec::new();
        let mut stale_fixes = false;
        if let Ok(Some((unit, current))) = self.fixes_unit(&game, false) {
            desired.push(unit);
            stale_fixes = !current;
        }
        desired.extend(self.desired_units());
        let mut status = deploy::status(&game.addons(), &desired);
        if stale_fixes && status.in_sync {
            // The fixes VPK has to be built again (the game or a mod changed).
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
        let (text, models): (Vec<Vec<String>>, Vec<Vec<String>>) = self
            .index(id)?
            .units
            .iter()
            .map(|entries| (pick(entries, crate::langfile::is_text_path), pick(entries, crate::modelfix::is_hero_model)))
            .unzip();
        let dir = self.paths.mod_dir(id);
        let units = self
            .get_mod(id)?
            .enabled_units()
            .map(|(i, unit)| CheckUnit {
                unit: i,
                dir_file: dir.join(&unit.file),
                chunk_files: unit.chunks.iter().map(|c| dir.join(c)).collect(),
                text_paths: text.get(i).cloned().unwrap_or_default(),
                model_paths: models.get(i).cloned().unwrap_or_default(),
            })
            .collect();
        Ok(CheckMod { id: id.to_string(), units })
    }

    /// Checks every installed mod against the current game (a mod whose
    /// files are missing cannot be checked).
    pub fn mod_health(&mut self) -> Vec<ModHealth> {
        let citadel = self.game().ok().map(|g| g.citadel());
        let ids: Vec<String> = self.mods.iter().filter(|m| !self.files_missing(m)).map(|m| m.id.clone()).collect();
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            match self.check_mod(&id) {
                Ok(m) => out.extend(self.health.check(
                    citadel.as_deref(),
                    std::slice::from_ref(&m),
                    &self.fixes,
                    self.settings.auto_fix_mods,
                )),
                Err(e) => {
                    log::warn!("health: mod {id} could not be checked: {e}");
                    out.push(ModHealth {
                        mod_id: id.clone(),
                        status: health::HealthStatus::Unchecked,
                        choice: self.fixes.choice(&id),
                        outdated_text: Vec::new(),
                        outdated_models: Vec::new(),
                        note: Some(format!("Its files could not be read: {e}")),
                    });
                }
            }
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
        ids.iter()
            .filter_map(|id| match self.check_mod(id) {
                Ok(m) => Some(m),
                Err(e) => {
                    log::warn!("health: mod {id} is left out of the fixes: {e}");
                    None
                }
            })
            .collect()
    }

    /// The fixes VPK as a unit to deploy, `None` when no switched-on mod
    /// needs a fix. With `build`, the VPK is written if it is missing or out
    /// of date; without, the flag says whether the one on disk is current.
    fn fixes_unit(&mut self, game: &GamePaths, build: bool) -> Result<Option<(DesiredUnit, bool)>> {
        let mods = self.active_check_mods();
        let plan = self
            .health
            .plan(&game.citadel(), &mods, &self.fixes, self.settings.auto_fix_mods);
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
        let lists: Vec<(&str, Vec<&IndexEntry>)> = order
            .iter()
            .map(|(id, units)| {
                let index = &self.index_cache[id];
                let entries = units
                    .iter()
                    .filter_map(|u| index.units.get(*u))
                    .flatten()
                    .collect();
                (id.as_str(), entries)
            })
            .collect();
        Ok(conflicts::find_conflicts(&lists))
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
                file.kind = Some(heroes::classify(&heroes::folder_counts(paths())));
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
                    part.kind = Some(heroes::classify(&heroes::folder_counts(names())));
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
            kind: (!all.is_empty()).then(|| heroes::classify(&heroes::folder_counts(names()))),
            hero: self.heroes.detect(names()),
            parts,
        })
    }

    /// "Add local mod": adds the archive, or the chosen VPKs as one mod in
    /// the order given, or each VPK as a mod of its own (named after its
    /// file), with the details given. Separate mods that cannot be added are
    /// listed in `failed`; the others are still added.
    pub fn add_local(&mut self, request: &LocalModRequest, enable_new: bool) -> Result<LocalAdded> {
        const MAX_COVER: usize = 2 * 1024 * 1024;
        if let Some(cover) = &request.thumbnail {
            if !cover.starts_with("data:image/") || cover.len() > MAX_COVER {
                return Err(Error::invalid("the cover must be a picture of at most 2 MB"));
            }
        }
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
        added.mods.push(self.install_parts(&parts, meta(name, origin), enable_new)?);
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
        let meta = ModMeta {
            source: Some(ModSource::Local { original_path: origin.clone() }),
            ..ModMeta::default()
        };
        match from {
            Some(parts) => self.install_from(InstallFrom::Parts(&parts), meta, Some(&id), true),
            None => self.install_as(Path::new(&origin), meta, Some(&id), true),
        }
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
    fn files_missing(&self, m: &InstalledMod) -> bool {
        let dir = self.paths.mod_dir(&m.id);
        m.units.iter().any(|u| !dir.join(&u.file).is_file() || u.chunks.iter().any(|c| !dir.join(c).is_file()))
    }

    /// The mods whose files were deleted outside DCMM. They are left out of
    /// the game folder until downloaded again (or removed).
    pub fn missing_files(&self) -> Vec<String> {
        self.mods.iter().filter(|m| self.files_missing(m)).map(|m| m.id.clone()).collect()
    }

    /// Bytes used by the mod storage folder.
    pub fn storage_size(&self) -> u64 {
        util::dir_size(&self.paths.mods_dir())
    }
}

/// Where the VPKs of an install come from.
enum InstallFrom<'a> {
    /// A downloaded or chosen archive, or one bare VPK.
    File(&'a Path),
    /// VPKs chosen by hand, in order, with their names in the mod.
    Parts(&'a [(String, PathBuf)]),
}

impl InstallFrom<'_> {
    /// The path errors and the log name.
    fn origin(&self) -> PathBuf {
        match self {
            InstallFrom::File(path) => path.to_path_buf(),
            InstallFrom::Parts(parts) => parts.first().map(|p| p.1.clone()).unwrap_or_default(),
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
fn build_units(
    staged: &[StagedUnit],
    dir: &Path,
    previous: Option<&InstalledMod>,
) -> Result<(Vec<VpkUnit>, ModIndex)> {
    let mut units = Vec::with_capacity(staged.len());
    let mut index = ModIndex::default();
    for (n, unit) in staged.iter().enumerate() {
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
        let enabled = previous
            .and_then(|p| p.units.iter().find(|u| u.label == unit.label))
            .map(|u| u.enabled)
            .unwrap_or(true);
        units.push(VpkUnit {
            label: unit.label.clone(),
            file,
            chunks: chunk_names,
            enabled,
            size: unit.size,
            entry_count: unit.entries.len() as u32,
            folders: heroes::folder_counts(unit.entries.iter().map(|e| e.0.as_str())),
        });
        index.units.push(unit.entries.clone());
    }
    Ok((units, index))
}
