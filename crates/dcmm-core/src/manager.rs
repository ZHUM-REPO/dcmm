//! The mod library: installing, removing, enabling, ordering and deploying.
//!
//! [`Manager`] owns everything DCMM persists (`settings.json`, `library.json`,
//! `profiles.json` and the per-mod storage folders). The GUI holds one
//! instance behind a mutex and calls these methods from its commands.

mod applying;
mod checking;
mod contents;
mod entries;
mod game;
mod install;
mod making;
mod order;
mod pages;
mod replacing;
mod searching;
mod taking;
mod visits;

pub use checking::FirstLook;
pub use install::LocalAdded;
pub use taking::Taking;
pub(crate) use install::stage_units;
use install::{storage_number, suggested_name, InstallFrom};
use making::check_cover;
use replacing::STAGING;
pub(crate) use replacing::RESTORING;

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
use crate::keeping::{self, Damage};
use crate::live;
use crate::model::{
    DeployMethod, HeroEffects, HeroPictures, HeroSounds, InstalledMod, LinkKind, LocalModRequest, LocalPart, LocalPreview, ModFile, ModKind, ModMeta, ModSource, NeededMod, Recolored, ReplaceRequest, Settings,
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
    /// The lists as they are in their files; none while the library is opened.
    saved: Option<Saved>,
    heroes: HeroTable,
    detected: Option<DetectedGame>,
    detect_attempted: bool,
    index_cache: HashMap<String, ModIndex>,
    /// Mods whose files could not be read, so that this is said once.
    index_failed: HashSet<String>,
    health: health::Checker,
    /// Mods that were taken over and wait for their first look: until then
    /// nothing is said about them.
    unseen: HashSet<String>,
    pub(crate) fixes: FixesState,
    /// Entries merged into another one when the library was opened.
    merged_on_open: usize,
    /// Files that could not be read when the library was opened.
    damaged: Vec<Damage>,
    /// The search for a broken mod that is going on.
    pub(crate) search: Option<Search>,
    /// Fonts of mods that could not be put into the game, and why.
    pub(crate) font_problems: Vec<(String, String)>,
    /// The checksum of the top bar's layout in the game's own archive, with
    /// that archive's time and size.
    game_bar: Option<((i64, u64), Option<u32>)>,
}

/// What a new start would find. A change that cannot be saved is taken back to
/// this, so that DCMM never shows, and never puts into the game, what it was
/// not able to keep.
struct Saved {
    settings: Settings,
    mods: Vec<InstalledMod>,
    profiles: ProfilesState,
    fixes: FixesState,
}

impl Manager {
    /// Opens (or initialises) the data folder.
    pub fn open(root: impl Into<PathBuf>) -> Result<Self> {
        let mut paths = AppPaths::new(root);
        for dir in [paths.root().to_path_buf(), paths.store_dir(), paths.cache_dir()] {
            fs::create_dir_all(&dir).ctx("create folder", &dir)?;
        }
        for dir in [paths.root(), &paths.store_dir()] {
            util::tidy_temp_files(dir);
        }
        util::keep_reserve(paths.root());
        let mut damaged = Vec::new();
        let settings = keeping::read::<Settings>(&paths.settings_file(), "settings", &mut damaged)?
            .unwrap_or_default()
            .sanitized();
        paths.set_files(settings.files_folder.as_deref().map(Path::new));
        // Without the settings nobody knows how far a move had got.
        if damaged.is_empty() {
            crate::storage::finish_move(&paths);
        }
        if paths.files_ready() {
            for dir in [paths.mods_dir(), paths.backups_dir()] {
                fs::create_dir_all(&dir).ctx("create folder", &dir)?;
            }
            // Temp folders never survive a restart.
            util::discard_dir(paths.tmp_dir());
            util::tidy_temp_files(paths.files());
            crate::storage::finish_cleanup(&paths);
        } else {
            log::error!(
                "the folder with the mod files cannot be reached: {}. Nothing in the game folder changes until it is back.",
                paths.files().display()
            );
        }
        let mods = keeping::read_list::<InstalledMod>(&paths.library_file(), "mods", &mut damaged)?.unwrap_or_default();
        let profiles = keeping::read::<ProfilesState>(&paths.profiles_file(), "profiles", &mut damaged)?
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
            saved: None,
            heroes: HeroTable::builtin(),
            detected: None,
            detect_attempted: false,
            index_cache: HashMap::new(),
            index_failed: HashSet::new(),
            health,
            fixes,
            merged_on_open: 0,
            damaged,
            search: None,
            font_problems: Vec::new(),
            game_bar: None,
            unseen: HashSet::new(),
        };
        if manager.paths.files_ready() {
            manager.tidy_mods_dir();
            manager.tidy_snapshots();
            // What is put right here is put right again at the next start, so
            // that it cannot be saved now is no reason not to open.
            for step in [Manager::repair, Manager::merge_pages, Manager::look_again] {
                if let Err(e) = step(&mut manager) {
                    log::error!("the library is open, but a repair of it could not be saved: {e}");
                }
            }
        }
        manager.saved = Some(Saved {
            settings: manager.settings.clone(),
            mods: manager.mods.clone(),
            profiles: manager.profiles.clone(),
            fixes: manager.fixes.clone(),
        });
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

    // -- accessors -----------------------------------------------------------

    pub fn damaged(&self) -> &[Damage] {
        &self.damaged
    }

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

    pub(crate) fn save_library(&mut self) -> Result<()> {
        util::write_json(&self.paths.library_file(), &self.mods).inspect_err(|_| self.take_back())?;
        if let Some(saved) = &mut self.saved {
            saved.mods.clone_from(&self.mods);
        }
        Ok(())
    }

    pub(crate) fn save_profiles(&mut self) -> Result<()> {
        util::write_json(&self.paths.profiles_file(), &self.profiles).inspect_err(|_| self.take_back())?;
        if let Some(saved) = &mut self.saved {
            saved.profiles.clone_from(&self.profiles);
        }
        Ok(())
    }

    fn save_fixes(&mut self) -> Result<()> {
        util::write_json(&self.paths.fixes_file(), &self.fixes).inspect_err(|_| self.take_back())?;
        if let Some(saved) = &mut self.saved {
            saved.fixes.clone_from(&self.fixes);
        }
        Ok(())
    }

    pub(crate) fn save_settings(&mut self) -> Result<()> {
        util::write_json(&self.paths.settings_file(), &self.settings).inspect_err(|_| self.take_back())?;
        if let Some(saved) = &mut self.saved {
            saved.settings.clone_from(&self.settings);
        }
        Ok(())
    }

    /// Takes back what was changed and is not in the files: a change that
    /// failed, in the middle or while it was saved, leaves nothing behind.
    pub fn take_back(&mut self) {
        let Some(saved) = &self.saved else { return };
        let changed = self.mods != saved.mods || self.profiles != saved.profiles || self.settings != saved.settings || self.fixes != saved.fixes;
        if changed {
            log::warn!("a change that did not get to its end is taken back");
            self.settings.clone_from(&saved.settings);
            self.mods.clone_from(&saved.mods);
            self.profiles.clone_from(&saved.profiles);
            self.fixes.clone_from(&saved.fixes);
            // As at a start: the library may have got further than the profiles.
            self.reconcile();
        }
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
        self.save_settings()?;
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
}

/// What `secrets.json` holds.
#[derive(serde::Serialize, serde::Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct Secrets {
    proxy_password: Option<String>,
}
