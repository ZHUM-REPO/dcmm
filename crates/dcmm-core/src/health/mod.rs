//! Mod health: whether an installed mod still fits the current game, and the
//! fixes DCMM can make without changing the mod's own files.
//!
//! Version 1 of the rules knows one problem. A mod that changes in-game text
//! usually ships a whole copy of a text file (`resource/localization/...`),
//! taken from the game version it was made for. In the game that copy replaces
//! the current file, so every line Valve added since (a new hero's name, a new
//! item's description) shows up as a raw key.
//!
//! The fix puts the mod's lines onto the game's current file
//! ([`langfile::merge`]) and ships the result in a small VPK of DCMM's own,
//! deployed ahead of every mod. The mod's files are never changed, so "Use
//! original files" simply leaves the fix out, and the fix follows the game: it
//! is built again whenever the game's file or the mod changes.
//!
//! Only the copy that wins in the game is fixed: when two switched-on mods
//! ship the same text file, the one earlier in the load order wins, as it
//! does without the fix.
//!
//! The same goes for the game's tables of heroes and abilities
//! ([`crate::tables`]), where DCMM also knows which values of a copy are only
//! old.
//!
//! Hero models are looked at by themselves ([`modelfix`]) and beside the
//! game's own one ([`revive`]). That is the one at the same place, or for a
//! hero that has got another model since, that one ([`heromodels`]): then the
//! fixed model takes its place.
//!
//! The game's animations go by the numbers of the bones in a skeleton file. A
//! mod that brings an old copy of one has them play on the wrong bones, so
//! the game's own file takes its place.
//!
//! Layouts of the interface are held against the game's ([`crate::layouts`]).
//! What an old one lacks, only its author can put in.

mod look;
mod plan;
#[cfg(test)]
mod tests;

use look::*;
pub use plan::*;

use crate::anim;
use crate::gametables::{self, GameTables, Mark};
use crate::heromodels::{self, Former};
use crate::langfile::{self, LangFile};
use crate::layouts::{self, History, OutdatedLayout};
use crate::modelfix::{self, ModelReport};
use crate::needs::{self, Names, Need};
use crate::preview::{compiled, references};
use crate::revive::{self, Present};
use crate::tables::{self, Compared, Own};
use crate::util;
use crate::vpk;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Bumped when the checks or the fixes change, so fixes are built again.
pub const RULES_VERSION: u32 = 8;

/// The id the fixes VPK is deployed under. Library ids never start with a dot.
pub const FIXES_ID: &str = ".dcmm-fixes";

/// Text files larger than this are not read, so a hostile archive cannot make
/// DCMM allocate without limit. The game's largest is about 6 MB.
const MAX_TEXT_BYTES: u64 = 32 << 20;

/// Models larger than this are not read; the game's largest hero model is
/// about 13 MB.
const MAX_MODEL_BYTES: u64 = 96 << 20;

/// Skeletons and animations larger than this are not read; those of the game
/// have at most a few MB.
const MAX_ANIMATION_BYTES: u64 = 32 << 20;

/// Layouts larger than this are not read; the game's largest has 100 KB.
const MAX_LAYOUT_BYTES: u64 = 8 << 20;

/// How many of the missing lines are named as examples.
const EXAMPLES: usize = 3;

/// How many of the rows a mod changes in a table are named.
const OWN_ROWS: usize = 12;

/// What the user wants done with a mod that DCMM can fix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FixChoice {
    /// Not decided: the mod is shown as fixable (or fixed, when fixing
    /// automatically is switched on).
    #[default]
    Ask,
    Fix,
    /// Keep the mod exactly as it is.
    Original,
}

impl FixChoice {
    /// The choice that applies, given the "fix automatically" setting.
    pub(crate) fn effective(self, auto_fix: bool) -> FixChoice {
        match self {
            FixChoice::Ask if auto_fix => FixChoice::Fix,
            other => other,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum HealthStatus {
    /// Nothing DCMM knows to be out of date.
    Works,
    /// Out of date, and DCMM can fix it.
    Fixable,
    /// Out of date, and DCMM fixes it in the game.
    Fixed,
    /// Out of date, and the user chose to keep the mod as it is.
    OriginalFiles,
    /// Out of date in a way DCMM cannot fix: an update of the mod is needed.
    NeedsUpdate,
    /// Could not be checked (see the note).
    Unchecked,
}

/// A text file whose copy in the mod is older than the game's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OutdatedText {
    /// Path inside the VPK, e.g. `resource/localization/citadel_gc/citadel_gc_english.txt`.
    pub path: String,
    /// Lines the game has and the mod's copy lacks.
    pub missing: usize,
    /// A few of those lines' keys.
    pub examples: Vec<String>,
}

/// A hero model made before one of the game's updates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OutdatedModel {
    pub path: String,
    /// The hero whose former model this is. The game has another one for it
    /// now, at another place, so this one does not show. Nothing more is said
    /// of it then: put in the place of the other, it gets all it lacks.
    pub former: Option<String>,
    /// It is from before the game's present animations: nothing moves it.
    pub animations: bool,
    /// Why DCMM cannot give it those.
    pub misfit: Option<String>,
    /// It names no footstep sounds, or by their old name.
    pub footsteps: bool,
    /// It lacks points or settings of the camera, or has them as they were
    /// before the update of October 2026.
    pub camera: bool,
    /// ...and DCMM can put that right.
    pub camera_fixable: bool,
    /// Its bones hang on others than those of the game do now.
    pub bones: bool,
}

impl OutdatedModel {
    fn new(path: &str, report: &ModelReport) -> OutdatedModel {
        let lack = &report.lack;
        if let Some(former) = &report.former {
            let hero = Some(format!("hero_{}", former.hero));
            return OutdatedModel { path: path.to_string(), former: hero, animations: false, misfit: lack.misfit.clone(), footsteps: false, camera: false, camera_fixable: false, bones: false };
        }
        let silent = lack.settings.iter().any(|name| name == modelfix::CURRENT_SOUNDS);
        // A model that nothing moves gets all it lacks with the animations.
        let bare = !lack.moves && (!lack.points.is_empty() || lack.settings.len() > usize::from(silent));
        OutdatedModel {
            path: path.to_string(),
            former: None,
            animations: lack.moves,
            misfit: lack.misfit.clone(),
            footsteps: report.legacy_footsteps || silent && !lack.moves,
            camera: report.old_camera || bare,
            camera_fixable: report.camera_fixable || bare,
            bones: lack.bones,
        }
    }
}

/// A table of heroes, abilities or items whose copy in the mod is from an
/// older version of the game.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OutdatedTable {
    /// Path inside the VPK, e.g. `scripts/heroes.vdata_c`.
    pub path: String,
    /// The day of the version it was made from, if that can be told.
    pub from: Option<String>,
    /// How many heroes, abilities, ... of the game it lacks, and a few of them.
    pub missing: usize,
    pub examples: Vec<String>,
    /// Values that were changed in the game since.
    pub old: usize,
    /// What the mod itself changes: how much, and where.
    pub own: usize,
    pub own_rows: Vec<String>,
    /// How many of these point to files that are gone.
    pub lost: usize,
}

/// A file a mod needs that neither it nor the game has.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LostFile {
    pub path: String,
    /// One of the mod's files that name it.
    pub by: String,
    /// A mod that has it, but is switched off.
    pub held_by: Option<String>,
}

/// A skeleton of the game that a mod is not up to date with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OutdatedSkeleton {
    /// Path inside a VPK, e.g. `models/heroes_staging/haze/haze.vnmskel_c`.
    pub path: String,
    /// The mod brings a copy of the file with other bones than the game's.
    pub copy: bool,
    /// How many of the game's bones that copy lacks.
    pub lacks: usize,
    /// Animations of the mod's own that are not for the game's bones.
    pub clips: usize,
    /// How many of those cannot be carried over to them.
    pub stuck: usize,
    /// Where those animations are: the number of a VPK, and the path in it.
    #[serde(default)]
    pub own: Vec<(usize, String)>,
}

impl OutdatedSkeleton {
    /// The game's own file can take the place of the copy, when the mod's own
    /// animations can go along to its bones.
    pub(crate) fn is_fixable(&self) -> bool {
        self.copy && self.stuck == 0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModHealth {
    pub mod_id: String,
    pub status: HealthStatus,
    pub choice: FixChoice,
    pub outdated_text: Vec<OutdatedText>,
    pub outdated_models: Vec<OutdatedModel>,
    pub outdated_tables: Vec<OutdatedTable>,
    pub outdated_skeletons: Vec<OutdatedSkeleton>,
    pub outdated_layouts: Vec<OutdatedLayout>,
    pub lost_files: Vec<LostFile>,
    /// Why the mod could not be checked.
    pub note: Option<String>,
}

/// The user's choices and what the fixes VPK was last built from
/// (`fixes.json` in the data folder).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FixesState {
    /// Mod id -> choice. "Ask" is not stored.
    pub choices: BTreeMap<String, FixChoice>,
    /// What the fixes VPK in the data folder holds (see [`plan_key`]).
    pub built_key: Option<String>,
}

impl FixesState {
    pub fn choice(&self, mod_id: &str) -> FixChoice {
        self.choices.get(mod_id).copied().unwrap_or_default()
    }

    pub fn set(&mut self, mod_id: &str, choice: FixChoice) {
        if choice == FixChoice::Ask {
            self.choices.remove(mod_id);
        } else {
            self.choices.insert(mod_id.to_string(), choice);
        }
    }
}

/// A mod as the checker sees it: its switched-on VPKs, in its own order.
#[derive(Debug, Clone)]
pub struct CheckMod {
    pub id: String,
    pub units: Vec<CheckUnit>,
    /// The models, effects, materials and animations in these VPKs; only
    /// filled in when there are tables or hero models that may name them.
    pub files: HashSet<String>,
}

impl CheckUnit {
    fn has_animation(&self) -> bool {
        !self.skeleton_paths.is_empty() || !self.clip_paths.is_empty()
    }
}

impl CheckMod {
    pub fn has_tables(&self) -> bool {
        self.units.iter().any(|u| !u.table_paths.is_empty())
    }

    pub fn has_models(&self) -> bool {
        self.units.iter().any(|u| !u.model_paths.is_empty())
    }
}

#[derive(Debug, Clone)]
pub struct CheckUnit {
    pub unit: usize,
    pub dir_file: PathBuf,
    pub chunk_files: Vec<PathBuf>,
    /// The in-game text files in this VPK (lower-case paths, from the mod's
    /// file index).
    pub text_paths: Vec<String>,
    /// The hero models in this VPK.
    pub model_paths: Vec<String>,
    /// The game's tables in this VPK.
    pub table_paths: Vec<String>,
    /// The skeletons in this VPK, and the animations.
    pub skeleton_paths: Vec<String>,
    pub clip_paths: Vec<String>,
    /// The layouts of the interface in this VPK.
    pub layout_paths: Vec<String>,
}

/// Size and modification time: enough to notice that a file was replaced.
type Sig = (u64, i64);

fn sig(path: &Path) -> Option<Sig> {
    let meta = fs::metadata(path).ok()?;
    meta.is_file().then(|| (meta.len(), util::mtime_millis(&meta)))
}

type Copies = Arc<Vec<(String, Arc<LangFile>)>>;

/// One file of the fixes VPK.
#[derive(Debug, Clone)]
pub struct PlannedFix {
    pub path: String,
    pub mod_id: String,
    pub unit: usize,
    kind: FixKind,
    copy_sig: Sig,
    game_sig: Sig,
}

/// A copy of a table in a mod, beside the game's.
struct TableCopy {
    path: String,
    /// The game's table it was compared with.
    mark: Mark,
    compared: Compared,
    /// The mod's changes that point to files which are neither in the game
    /// nor in the mod: the change's place in the list, and the files.
    lost: Vec<(usize, Vec<String>)>,
}

type TableCopies = Arc<Vec<TableCopy>>;

#[derive(Debug, Clone)]
enum FixKind {
    /// The winning mod's copy of a text file, put onto the game's current one.
    Text { copy: Arc<LangFile>, game: Arc<LangFile> },
    /// The winning mod's model `from`, with what `report` found put right, if
    /// need be with parts of the game's own model in `pak`.
    Model { from: String, dir_file: PathBuf, chunk_files: Vec<PathBuf>, report: Box<ModelReport>, pak: PathBuf },
    /// The changes of one or more mods, put onto the game's table in `pak`.
    Table { parts: Vec<TablePart>, pak: PathBuf },
    /// The game's own skeleton in `pak` in place of the mod's old copy, and
    /// the mod's own animations for that copy, made for the game's bones.
    Games { pak: PathBuf, copy: Archive, clips: Vec<(Archive, Vec<String>)> },
}

/// A VPK of a mod, as it was when the plan was made.
#[derive(Debug, Clone, PartialEq)]
struct Archive {
    dir_file: PathBuf,
    chunk_files: Vec<PathBuf>,
    sig: Sig,
}

impl Archive {
    fn of(unit: &CheckUnit) -> Archive {
        Archive { dir_file: unit.dir_file.clone(), chunk_files: unit.chunk_files.clone(), sig: sig(&unit.dir_file).unwrap_or_default() }
    }

    fn read(&self, paths: &[String], most: u64) -> std::result::Result<Vec<(String, Vec<u8>)>, String> {
        vpk::read_files(&self.dir_file, &self.chunk_files, |f| paths.iter().any(|p| p == f), most).map_err(|e| e.to_string())
    }
}

/// What a mod has to do with a table: its copy, and its own changes there.
#[derive(Debug, Clone)]
pub struct TablePart {
    pub mod_id: String,
    unit: usize,
    dir_file: PathBuf,
    chunk_files: Vec<PathBuf>,
    copy_sig: Sig,
    own: Vec<Own>,
}

/// A mod that has a copy of a table.
struct Holder {
    part: TablePart,
    /// Its copy is from an older version of the game.
    outdated: bool,
    /// It may take part: an outdated copy only when it is to be fixed, and
    /// none of a mod whose original files the user chose.
    may: bool,
    mark: Mark,
}

/// Which mods have the same table, in load order, and what each would add.
#[derive(Debug, Clone)]
pub struct SharedTable {
    pub path: String,
    /// The mod, and how many changes of its own nobody before it makes.
    pub mods: Vec<(String, usize)>,
}

/// The hero models in a VPK, and what each needs.
type Models = Vec<(String, ModelReport)>;

/// The skeletons that a VPK of a mod is not up to date with.
type Skeletons = Vec<OutdatedSkeleton>;

/// What a mod's models were checked with: its file as it was, the game's, and
/// how many files the mod had switched on.
type With = (Sig, Option<Sig>, usize);

/// What a mod's layouts were checked with: its file as it was, the game's, and
/// the day until which DCMM knows the game's older layouts.
type Beside = (Sig, Option<Sig>, u16);

/// What was found out about each VPK of a mod, by the mod's id and the VPK's
/// number in it. Reading large models takes a while, so this is kept in a file
/// for the next start.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    rules: u32,
    models: BTreeMap<String, (With, Models)>,
    skeletons: BTreeMap<String, (With, Skeletons)>,
    names: BTreeMap<String, (Sig, Names)>,
    layouts: BTreeMap<String, (Beside, Vec<OutdatedLayout>)>,
}

impl Kept {
    /// Keeps what `is` says of the ids of the mods.
    fn retain(&mut self, is: impl Fn(&str) -> bool) {
        let of = |key: &str| is(key.rsplit_once('#').map_or(key, |(id, _)| id));
        self.models.retain(|key, _| of(key));
        self.skeletons.retain(|key, _| of(key));
        self.names.retain(|key, _| of(key));
        self.layouts.retain(|key, _| of(key));
    }
}

fn key_of(m: &CheckMod, unit: &CheckUnit) -> String {
    format!("{}#{}", m.id, unit.unit)
}

/// The archive with the game's own files.
const PAK: &str = "pak01_dir.vpk";

/// Checks mods and plans fixes. Parsed files are kept between calls and read
/// again only when they change on disk, so checking is cheap after the first
/// time.
#[derive(Clone, Default)]
pub struct Checker {
    game: HashMap<String, (Sig, Option<Arc<LangFile>>)>,
    copies: HashMap<(String, usize), (Sig, Copies)>,
    kept: Kept,
    /// Where `kept` is written, and whether there is something new in it.
    file: PathBuf,
    news: bool,
    /// What some of the game's files name, while its archive stays the same.
    named: (Option<Sig>, HashMap<String, HashSet<String>>),
    tables: GameTables,
    table_copies: HashMap<(String, usize), (Sig, TableCopies)>,
}

/// A copy of a checker. The checker itself can be used while this one is at
/// work, and takes over what it found at the end ([`Checker::learn`]).
pub struct Twin {
    pub checker: Checker,
    /// What the game's tables had been read from when the copy was made.
    then: gametables::ReadFrom,
}

impl Checker {
    /// `tables`: the folder in which DCMM keeps what it saw of the game's
    /// tables. `file`: where it keeps what it found out about the mods.
    pub fn new(tables: &Path, file: &Path) -> Checker {
        // Other rules may find other things, and write them down differently.
        let read = util::bytes_of(file).and_then(|bytes| {
            let known = serde_json::from_slice::<Kept>(&bytes);
            known.inspect_err(|e| log::warn!("health: what was known about the mods' files cannot be read: {e}")).ok()
        });
        let kept = read.filter(|kept| kept.rules == RULES_VERSION).unwrap_or_else(|| {
            log::info!("health: nothing is known about the mods' files yet, so all are looked at");
            Kept { rules: RULES_VERSION, ..Kept::default() }
        });
        Checker { tables: GameTables::new(tables), kept, file: file.to_path_buf(), ..Checker::default() }
    }

    /// Writes down what was found out since the last time. `mods`: the ids of
    /// all there are.
    pub fn keep(&mut self, mods: &HashSet<&str>) {
        if !std::mem::take(&mut self.news) || self.file.as_os_str().is_empty() {
            return;
        }
        self.kept.retain(|id| mods.contains(id));
        let written = serde_json::to_vec(&self.kept).map_err(|e| e.to_string()).and_then(|bytes| util::atomic_write(&self.file, &bytes).map_err(|e| e.to_string()));
        if let Err(e) = written {
            log::warn!("health: what was found out about the mods could not be kept: {e}");
        }
    }

    /// A copy, for a first look at mods that takes a while.
    pub fn twin(&self) -> Twin {
        Twin { checker: Checker { file: PathBuf::new(), news: false, ..self.clone() }, then: self.tables.read_from().clone() }
    }

    /// Takes over what a twin found out.
    pub fn learn(&mut self, twin: Twin) {
        let Twin { checker: found, then } = twin;
        self.game.extend(found.game);
        self.copies.extend(found.copies);
        self.table_copies.extend(found.table_copies);
        self.kept.models.extend(found.kept.models);
        self.kept.skeletons.extend(found.kept.skeletons);
        self.kept.names.extend(found.kept.names);
        self.kept.layouts.extend(found.kept.layouts);
        self.news |= found.news;
        if found.named.0.is_some() {
            self.named = found.named;
        }
        self.tables.learn(found.tables, &then);
    }

    /// Whether everything about this mod is known already: it and the game are
    /// as they were when it was last looked at.
    pub fn knows(&self, citadel: &Path, m: &CheckMod) -> bool {
        let (pak, until) = (sig(&citadel.join(PAK)), History::known().until());
        // Without the engine's own files nobody looks for what a mod lacks.
        let names = gametables::engine(citadel).is_some();
        let known = |unit: &CheckUnit| {
            // One that is gone is not read.
            let Some(s) = sig(&unit.dir_file) else { return true };
            let (key, with) = (key_of(m, unit), (s, pak, m.files.len()));
            let place = (m.id.clone(), unit.unit);
            (!names || self.kept.names.get(&key).is_some_and(|(then, _)| *then == s))
                && (unit.model_paths.is_empty() || self.kept.models.get(&key).is_some_and(|(then, _)| *then == with))
                && (!unit.has_animation() || self.kept.skeletons.get(&key).is_some_and(|(then, _)| *then == with))
                && (unit.layout_paths.is_empty() || self.kept.layouts.get(&key).is_some_and(|(then, _)| *then == (s, pak, until)))
                && (unit.text_paths.is_empty() || self.copies.get(&place).is_some_and(|(then, _)| *then == s))
                && (unit.table_paths.is_empty() || self.table_copies.get(&place).is_some_and(|(then, _)| *then == s) && self.tables.is_of(citadel))
        };
        m.units.iter().all(known)
    }

    /// Notes the tables of a new version of the game.
    pub fn note(&mut self, citadel: &Path) {
        self.tables.note_new(citadel);
    }

    /// Drops what is kept about a mod (it was removed).
    pub fn forget(&mut self, mod_id: &str) {
        self.copies.retain(|(id, _), _| id != mod_id);
        self.kept.retain(|id| id != mod_id);
        self.table_copies.retain(|(id, _), _| id != mod_id);
    }

    /// Checks `mods` against the game in `citadel` (`None`: the game folder
    /// is not known).
    pub fn check(
        &mut self,
        citadel: Option<&Path>,
        mods: &[CheckMod],
        state: &FixesState,
        auto_fix: bool,
    ) -> Vec<ModHealth> {
        mods.iter()
            .map(|m| self.check_one(citadel, m, state.choice(&m.id), auto_fix))
            .collect()
    }

    fn check_one(
        &mut self,
        citadel: Option<&Path>,
        m: &CheckMod,
        choice: FixChoice,
        auto_fix: bool,
    ) -> ModHealth {
        let unchecked = |note: String| ModHealth {
            mod_id: m.id.clone(),
            status: HealthStatus::Unchecked,
            choice,
            outdated_text: Vec::new(),
            outdated_models: Vec::new(),
            outdated_tables: Vec::new(),
            outdated_skeletons: Vec::new(),
            outdated_layouts: Vec::new(),
            lost_files: Vec::new(),
            note: Some(note),
        };
        let mut outdated: Vec<OutdatedText> = Vec::new();
        let mut models: Vec<OutdatedModel> = Vec::new();
        let mut model_fix = false;
        let mut old_tables: Vec<OutdatedTable> = Vec::new();
        let mut skeletons: Vec<OutdatedSkeleton> = Vec::new();
        let mut old_layouts: Vec<OutdatedLayout> = Vec::new();
        for unit in m.units.iter().filter(|u| !u.model_paths.is_empty()) {
            match self.models(citadel, m, unit) {
                Ok(reports) => {
                    for (path, report) in reports.iter().filter(|(_, r)| r.is_outdated()) {
                        if !models.iter().any(|o| &o.path == path) {
                            models.push(OutdatedModel::new(path, report));
                            model_fix |= report.fixable().is_some();
                        }
                    }
                }
                Err(e) => {
                    log::warn!("health: models of mod {} could not be checked: {e}", m.id);
                    return unchecked(format!("Its files could not be read: {e}"));
                }
            }
        }
        if let Some(citadel) = citadel {
            for unit in m.units.iter().filter(|u| u.has_animation()) {
                match self.skeletons(citadel, m, unit) {
                    Ok(found) => skeletons.extend(found.iter().filter(|s| !skeletons.iter().any(|o| o.path == s.path)).cloned().collect::<Vec<_>>()),
                    Err(e) => {
                        log::warn!("health: skeletons of mod {} could not be checked: {e}", m.id);
                        return unchecked(format!("Its files could not be read: {e}"));
                    }
                }
            }
            // The first copy of a layout is the one the game reads.
            let mut seen: HashSet<&str> = HashSet::new();
            for unit in m.units.iter().filter(|u| !u.layout_paths.is_empty()) {
                let first: Vec<&str> = unit.layout_paths.iter().map(String::as_str).filter(|p| seen.insert(p)).collect();
                match self.layouts(citadel, m, unit) {
                    Ok(found) => old_layouts.extend(found.into_iter().filter(|l| first.contains(&l.path.as_str()))),
                    Err(e) => {
                        log::warn!("health: layouts of mod {} could not be checked: {e}", m.id);
                        return unchecked(format!("Its files could not be read: {e}"));
                    }
                }
            }
        }
        let has_text = m.units.iter().any(|u| !u.text_paths.is_empty());
        if has_text || m.has_tables() {
            let Some(citadel) = citadel else {
                return unchecked("Deadlock's folder is not known, so the mod could not be compared with the game.".into());
            };
            let mut seen: HashSet<&str> = HashSet::new();
            for unit in m.units.iter().filter(|u| !u.table_paths.is_empty()) {
                let copies = match self.table_copies(citadel, m, unit) {
                    Ok(copies) => copies,
                    Err(e) => {
                        log::warn!("health: tables of mod {} could not be checked: {e}", m.id);
                        return unchecked(format!("Its files could not be read: {e}"));
                    }
                };
                // The first copy of a table is the one the game reads.
                let first: Vec<&str> = unit.table_paths.iter().map(String::as_str).filter(|p| seen.insert(p)).collect();
                for copy in copies.iter().filter(|c| c.compared.is_outdated() && first.contains(&c.path.as_str())) {
                    let c = &copy.compared;
                    old_tables.push(OutdatedTable {
                        path: copy.path.clone(),
                        from: c.version.map(|v| gametables::day_text(v.day)),
                        missing: c.rows.len(),
                        examples: c.rows.iter().take(EXAMPLES).cloned().collect(),
                        old: c.old,
                        own: c.own.len(),
                        own_rows: c.own_rows().into_iter().take(OWN_ROWS).map(str::to_string).collect(),
                        lost: copy.lost.len(),
                    });
                }
            }
            for unit in m.units.iter().filter(|u| !u.text_paths.is_empty()) {
                let copies = match self.copies(&m.id, unit) {
                    Ok((copies, _)) => copies,
                    Err(e) => {
                        log::warn!("health: mod {} could not be checked: {e}", m.id);
                        return unchecked(format!("Its files could not be read: {e}"));
                    }
                };
                for (path, copy) in copies.iter() {
                    if outdated.iter().any(|o| &o.path == path) {
                        continue;
                    }
                    // A file the game does not have cannot be out of date.
                    let Some((game, _)) = self.game_file(citadel, path) else {
                        continue;
                    };
                    let missing = langfile::missing_from(&game, copy);
                    if !missing.is_empty() {
                        outdated.push(OutdatedText {
                            path: path.clone(),
                            missing: missing.len(),
                            examples: missing.into_iter().take(EXAMPLES).collect(),
                        });
                    }
                }
            }
        }
        let fixable = !outdated.is_empty() || !old_tables.is_empty() || model_fix || skeletons.iter().any(OutdatedSkeleton::is_fixable);
        let status = if fixable {
            match choice.effective(auto_fix) {
                FixChoice::Ask => HealthStatus::Fixable,
                FixChoice::Fix => HealthStatus::Fixed,
                FixChoice::Original => HealthStatus::OriginalFiles,
            }
        } else if !models.is_empty() || !skeletons.is_empty() || !old_layouts.is_empty() {
            HealthStatus::NeedsUpdate
        } else {
            HealthStatus::Works
        };
        ModHealth {
            mod_id: m.id.clone(),
            status,
            choice,
            outdated_text: outdated,
            outdated_models: models,
            outdated_tables: old_tables,
            outdated_skeletons: skeletons,
            outdated_layouts: old_layouts,
            lost_files: Vec::new(),
            note: None,
        }
    }
}
