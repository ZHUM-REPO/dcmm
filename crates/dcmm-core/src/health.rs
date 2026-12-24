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

use crate::anim;
use crate::gametables::{self, GameTables, Mark};
use crate::heromodels::{self, Former};
use crate::langfile::{self, LangFile};
use crate::layouts::{self, History, OutdatedLayout};
use crate::modelfix::{self, ModelReport};
use crate::needs::{self, Need};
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
pub const RULES_VERSION: u32 = 7;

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

/// The game's own model at a place; `None`: there is none that the present
/// animations move.
fn games_model(pak: &Path, path: &str) -> std::result::Result<Option<Present>, String> {
    let read = |name: &str| -> std::result::Result<Option<Vec<u8>>, String> {
        let files = vpk::read_named(pak, |i| vpk::chunk_beside(pak, i), &[name.to_string()], MAX_MODEL_BYTES).map_err(|e| e.to_string())?;
        Ok(files.into_iter().next().map(|(_, bytes)| bytes))
    };
    match read(path)? {
        Some(bytes) => Present::read(&bytes, |name| read(name).ok().flatten()),
        None => Ok(None),
    }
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
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    rules: u32,
    models: BTreeMap<String, (With, Models)>,
    skeletons: BTreeMap<String, (With, Skeletons)>,
    needs: BTreeMap<String, (Sig, Vec<Need>)>,
    layouts: BTreeMap<String, (Beside, Vec<OutdatedLayout>)>,
}

impl Kept {
    /// Keeps what `is` says of the ids of the mods.
    fn retain(&mut self, is: impl Fn(&str) -> bool) {
        let of = |key: &str| is(key.rsplit_once('#').map_or(key, |(id, _)| id));
        self.models.retain(|key, _| of(key));
        self.skeletons.retain(|key, _| of(key));
        self.needs.retain(|key, _| of(key));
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
#[derive(Default)]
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

impl Checker {
    /// `tables`: the folder in which DCMM keeps what it saw of the game's
    /// tables. `file`: where it keeps what it found out about the mods.
    pub fn new(tables: &Path, file: &Path) -> Checker {
        // Other rules may find other things, and write them down differently.
        let read = fs::read(file).ok().and_then(|bytes| serde_json::from_slice::<Kept>(&bytes).ok());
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

    /// The tables in one of a mod's VPKs beside those of the game. What the
    /// game has no table for, or what cannot be read, is left out.
    fn table_copies(&mut self, citadel: &Path, m: &CheckMod, unit: &CheckUnit) -> std::result::Result<TableCopies, String> {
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
    fn skeletons(&mut self, citadel: &Path, m: &CheckMod, unit: &CheckUnit) -> std::result::Result<Skeletons, String> {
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
    fn layouts(&mut self, citadel: &Path, m: &CheckMod, unit: &CheckUnit) -> std::result::Result<Vec<OutdatedLayout>, String> {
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
    fn models(&mut self, citadel: Option<&Path>, m: &CheckMod, unit: &CheckUnit) -> std::result::Result<Models, String> {
        let key = key_of(m, unit);
        let s = sig(&unit.dir_file).ok_or_else(|| format!("{} is missing", unit.dir_file.display()))?;
        let pak = citadel.map(|c| c.join(PAK));
        let game = pak.as_deref().and_then(sig);
        let with: With = (s, game, m.files.len());
        if let Some((_, models)) = self.kept.models.get(&key).filter(|(then, _)| *then == with) {
            return Ok(models.clone());
        }
        let wanted: HashSet<&str> = unit.model_paths.iter().map(String::as_str).collect();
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

    /// The files each of these mods names that are not in the VPK that names
    /// them, nor in the game.
    pub fn lost(&mut self, citadel: &Path, mods: &[CheckMod]) -> Vec<Vec<Need>> {
        if gametables::engine(citadel).is_none() {
            // Then it cannot be told of many files.
            log::debug!("health: the engine's own files were not found, so mods are not checked for lost files");
            return vec![Vec::new(); mods.len()];
        }
        let mut all: Vec<Vec<Need>> = Vec::with_capacity(mods.len());
        for m in mods {
            let mut needs: Vec<Need> = Vec::new();
            for unit in &m.units {
                let Some(s) = sig(&unit.dir_file) else { continue };
                let key = key_of(m, unit);
                let kept = self.kept.needs.get(&key).filter(|(then, _)| *then == s).map(|(_, needs)| needs.clone());
                let found = match kept {
                    Some(found) => found,
                    None => {
                        let found = needs::of(&unit.dir_file, &unit.chunk_files).unwrap_or_else(|e| {
                            log::warn!("health: what the files of mod {} need could not be read: {e}", m.id);
                            Vec::new()
                        });
                        self.kept.needs.insert(key, (s, found.clone()));
                        self.news = true;
                        found
                    }
                };
                needs.extend(found);
            }
            all.push(needs);
        }
        let asked: HashSet<&String> = all.iter().flatten().map(|n| &n.file).collect();
        let gone: HashSet<String> = self.tables.missing(citadel, asked.into_iter().cloned().collect()).into_iter().collect();
        all.iter_mut().for_each(|needs| needs.retain(|n| gone.contains(&n.file)));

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
    fn former(&mut self, citadel: &Path, m: &CheckMod, path: &str) -> Option<Former> {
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
    fn game_file(&mut self, citadel: &Path, path: &str) -> Option<(Arc<LangFile>, Sig)> {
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
    fn copies(&mut self, mod_id: &str, unit: &CheckUnit) -> std::result::Result<(Copies, Sig), String> {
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A game text file with the given lines.
    pub(crate) fn text(lines: &[(&str, &str)]) -> String {
        let mut s = String::from("\u{feff}\"lang\"\r\n{\r\n\t\"Language\"\t\t\"english\"\r\n\t\"Tokens\"\r\n\t{\r\n");
        for (k, v) in lines {
            s.push_str(&format!("\t\t\"{k}\"\t\t\"{v}\"\r\n"));
        }
        s.push_str("\t}\r\n}\r\n");
        s
    }

    const NAMES: &str = "resource/localization/citadel_gc_hero_names/citadel_gc_hero_names_english.txt";
    const MODS: &str = "resource/localization/citadel_mods/citadel_mods_english.txt";

    struct World {
        _tmp: tempfile::TempDir,
        citadel: PathBuf,
        store: PathBuf,
    }

    impl World {
        fn new() -> World {
            let tmp = tempfile::tempdir().unwrap();
            let citadel = tmp.path().join("game/citadel");
            let store = tmp.path().join("store");
            fs::create_dir_all(&store).unwrap();
            World { _tmp: tmp, citadel, store }
        }

        fn game(&self, path: &str, lines: &[(&str, &str)]) {
            let file = self.citadel.join(path);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text(lines)).unwrap();
        }

        /// A mod with one VPK holding the given text files.
        fn vpk(&self, name: &str, files: &[(&str, &[(&str, &str)])]) -> CheckUnit {
            let dir_file = self.store.join(format!("{name}.vpk"));
            let contents: Vec<(String, Vec<u8>)> = files
                .iter()
                .map(|(p, lines)| (p.to_string(), text(lines).into_bytes()))
                .collect();
            vpk::write_vpk(&dir_file, &contents).unwrap();
            CheckUnit {
                unit: 0,
                dir_file,
                chunk_files: Vec::new(),
                text_paths: files.iter().map(|(p, _)| p.to_string()).collect(),
                model_paths: Vec::new(),
                table_paths: Vec::new(),
                skeleton_paths: Vec::new(),
                clip_paths: Vec::new(),
                layout_paths: Vec::new(),
            }
        }
    }

    fn one(id: &str, unit: CheckUnit) -> CheckMod {
        CheckMod { id: id.into(), units: vec![unit], files: HashSet::new() }
    }

    #[test]
    fn an_old_copy_of_a_text_file_is_found_and_a_current_one_is_not() {
        let w = World::new();
        w.game(NAMES, &[("hero_a:n", "A"), ("hero_b:n", "B"), ("hero_new:n", "New")]);
        let old = one("old", w.vpk("old", &[(NAMES, &[("hero_a:n", "Renamed"), ("hero_b:n", "B")])]));
        let current = one("current", w.vpk("current", &[(NAMES, &[("hero_a:n", "X"), ("hero_b:n", "B"), ("HERO_NEW:n", "N")])]));
        let other = one("skin", CheckUnit { text_paths: Vec::new(), ..w.vpk("skin", &[]) });
        let mut checker = Checker::default();
        let state = FixesState::default();
        let health = checker.check(Some(&w.citadel), &[old, current, other], &state, false);

        assert_eq!(health[0].status, HealthStatus::Fixable);
        assert_eq!(health[0].outdated_text, vec![OutdatedText {
            path: NAMES.into(),
            missing: 1,
            examples: vec!["hero_new:n".into()],
        }]);
        // Keys are compared without regard to case, as the game does.
        assert_eq!(health[1].status, HealthStatus::Works);
        assert_eq!(health[2].status, HealthStatus::Works);
        // Without the game folder a mod with text cannot be compared.
        let unknown = checker.check(None, &[one("old", w.vpk("old2", &[(NAMES, &[("a", "b")])]))], &state, false);
        assert_eq!(unknown[0].status, HealthStatus::Unchecked);
        assert!(unknown[0].note.as_deref().unwrap().contains("folder is not known"));
    }

    #[test]
    fn the_choice_decides_between_fixable_fixed_and_original_files() {
        let w = World::new();
        w.game(MODS, &[("a", "1"), ("b", "2")]);
        let m = one("m", w.vpk("m", &[(MODS, &[("a", "x")])]));
        let mut checker = Checker::default();
        let mut state = FixesState::default();
        let status = |c: &mut Checker, s: &FixesState, auto| c.check(Some(&w.citadel), std::slice::from_ref(&m), s, auto)[0].status;

        assert_eq!(status(&mut checker, &state, false), HealthStatus::Fixable);
        assert_eq!(status(&mut checker, &state, true), HealthStatus::Fixed);
        state.set("m", FixChoice::Fix);
        assert_eq!(status(&mut checker, &state, false), HealthStatus::Fixed);
        state.set("m", FixChoice::Original);
        assert_eq!(status(&mut checker, &state, true), HealthStatus::OriginalFiles);
        state.set("m", FixChoice::Ask);
        assert!(state.choices.is_empty(), "\"ask\" is not stored");
    }

    #[test]
    fn a_layout_from_before_an_update_of_the_game_is_found() {
        use crate::layouts::testing::layout;
        const HUD: &str = "panorama/layout/hud.vxml_c";
        const TOP: &str = "panorama/layout/hud_perfstats_basics.vxml_c";
        let w = World::new();
        let pack = |path: &Path, files: &[(&str, Vec<u8>)]| vpk::write_vpk(path, &files.iter().map(|(p, b)| (p.to_string(), b.clone())).collect::<Vec<_>>()).unwrap();
        let game = |ids: &[&str]| pack(&w.citadel.join(PAK), &[(HUD, layout(ids, &[]))]);
        // Two parts that the list of DCMM knows, and one that came after it.
        game(&["PingIndicator", "ModifierMessages", "NewOfTomorrow"]);
        let core = w.citadel.with_file_name("core");
        fs::create_dir_all(&core).unwrap();
        pack(&core.join(PAK), &[(TOP, layout(&["Fps"], &[]))]);
        let hud = |name: &str, files: &[(&str, Vec<u8>)]| {
            let unit = w.vpk(name, &[]);
            pack(&unit.dir_file, files);
            one(name, CheckUnit { text_paths: Vec::new(), layout_paths: files.iter().map(|(p, _)| p.to_string()).collect(), ..unit })
        };
        let old = hud("old", &[(HUD, layout(&["PingIndicator", "ModifierMessages", "Mine"], &[])), ("panorama/layout/mine.vxml_c", layout(&["A"], &[])), (TOP, layout(&["Fps", "Mine"], &[]))]);
        let present = hud("present", &[(HUD, layout(&["PingIndicator", "ModifierMessages", "NewOfTomorrow"], &[]))]);
        let bare = hud("bare", &[(HUD, layout(&[], &[]))]);
        let broken = hud("broken", &[(HUD, b"no layout".to_vec())]);
        let file = w.store.join("health.json");
        let mods = [old, present, bare, broken];
        let check = |checker: &mut Checker| checker.check(Some(&w.citadel), &mods, &FixesState::default(), true);
        let mut checker = Checker::new(&w.store.join("tables"), &file);
        let found = check(&mut checker);
        assert_eq!(found.iter().map(|h| h.status).collect::<Vec<_>>(), [HealthStatus::NeedsUpdate, HealthStatus::Works, HealthStatus::Works, HealthStatus::Works]);
        assert_eq!(found[0].outdated_layouts, [OutdatedLayout { path: HUD.into(), lacks: vec!["NewOfTomorrow".into()], since: None }]);
        // Kept for the next start, until the game changes.
        checker.keep(&HashSet::from(["old", "present", "bare", "broken"]));
        assert!(fs::read_to_string(&file).unwrap().contains("NewOfTomorrow"));
        let mut next = Checker::new(&w.store.join("tables"), &file);
        assert_eq!(check(&mut next), found);
        game(&["PingIndicator", "ModifierMessages"]);
        assert_eq!(check(&mut next)[0].status, HealthStatus::Works);
    }

    #[test]
    fn a_game_update_is_noticed_without_being_told() {
        let w = World::new();
        w.game(MODS, &[("a", "1")]);
        let m = one("m", w.vpk("m", &[(MODS, &[("a", "x")])]));
        let mut checker = Checker::default();
        let state = FixesState::default();
        assert_eq!(checker.check(Some(&w.citadel), std::slice::from_ref(&m), &state, false)[0].status, HealthStatus::Works);
        // The game adds a line: the file grows, so the cached copy is stale.
        w.game(MODS, &[("a", "1"), ("b_added_by_valve", "2")]);
        let after = checker.check(Some(&w.citadel), &[m], &state, false);
        assert_eq!(after[0].status, HealthStatus::Fixable);
        assert_eq!(after[0].outdated_text[0].examples, vec!["b_added_by_valve".to_string()]);
    }

    #[test]
    fn only_the_winning_copy_is_fixed_and_only_when_its_mod_is_to_be_fixed() {
        let w = World::new();
        w.game(NAMES, &[("hero_a:n", "A"), ("hero_new:n", "New")]);
        w.game(MODS, &[("item", "Item"), ("item_new", "New item")]);
        let first = one("first", w.vpk("first", &[(NAMES, &[("hero_a:n", "First")])]));
        let second = one("second", w.vpk("second", &[(NAMES, &[("hero_a:n", "Second")]), (MODS, &[("item", "Renamed")])]));
        let mut checker = Checker::default();
        let mut state = FixesState::default();
        state.set("second", FixChoice::Fix);

        // "first" wins the names file but is not to be fixed: its copy stays
        // as it is, and "second" only gets its items file fixed.
        let plan = checker.plan(&w.citadel, &[first.clone(), second.clone()], &state, false, false);
        let paths: Vec<(&str, &str)> = plan.iter().map(|p| (p.path.as_str(), p.mod_id.as_str())).collect();
        assert_eq!(paths, vec![(MODS, "second")]);

        state.set("first", FixChoice::Fix);
        let plan = checker.plan(&w.citadel, &[first.clone(), second.clone()], &state, false, false);
        let paths: Vec<(&str, &str)> = plan.iter().map(|p| (p.path.as_str(), p.mod_id.as_str())).collect();
        assert_eq!(paths, vec![(NAMES, "first"), (MODS, "second")]);

        // "Original files" on the winner keeps the fix out of the names file.
        state.set("first", FixChoice::Original);
        let plan = checker.plan(&w.citadel, &[first, second], &state, true, false);
        assert_eq!(plan.iter().map(|p| p.path.as_str()).collect::<Vec<_>>(), vec![MODS]);
    }

    #[test]
    fn the_fixed_file_has_the_mods_text_and_the_games_new_lines() {
        let w = World::new();
        w.game(NAMES, &[("hero_a:n", "A"), ("hero_new:n", "New")]);
        let m = one("m", w.vpk("m", &[(NAMES, &[("hero_a:n", "Renamed"), ("mod_only", "Mine")])]));
        let mut checker = Checker::default();
        let mut state = FixesState::default();
        state.set("m", FixChoice::Fix);
        let plan = checker.plan(&w.citadel, &[m], &state, false, false);
        let files = build(&plan);
        assert_eq!(files.len(), 1);
        let fixed = langfile::parse(&files[0].1).unwrap();
        let lines: Vec<(String, String)> = fixed.tokens.iter().map(|t| (t.key.clone(), t.raw_value.clone())).collect();
        assert_eq!(lines, vec![
            ("hero_a:n".to_string(), "\"Renamed\"".to_string()),
            ("hero_new:n".to_string(), "\"New\"".to_string()),
            ("mod_only".to_string(), "\"Mine\"".to_string()),
        ]);
        assert_eq!(fixed.language.as_deref(), Some("english"));
    }

    #[test]
    fn the_plan_key_changes_with_the_game_and_with_the_mod() {
        let w = World::new();
        w.game(MODS, &[("a", "1"), ("b", "2")]);
        let m = one("m", w.vpk("m", &[(MODS, &[("a", "x")])]));
        let mut checker = Checker::default();
        let mut state = FixesState::default();
        state.set("m", FixChoice::Fix);
        let key = plan_key(&checker.plan(&w.citadel, std::slice::from_ref(&m), &state, false, false));
        assert_eq!(key, plan_key(&checker.plan(&w.citadel, std::slice::from_ref(&m), &state, false, false)));
        w.game(MODS, &[("a", "1"), ("b", "2"), ("c", "3")]);
        let after_update = plan_key(&checker.plan(&w.citadel, std::slice::from_ref(&m), &state, false, false));
        assert_ne!(key, after_update);
        assert!(plan_key(&[]).starts_with("rules "));
    }
}
