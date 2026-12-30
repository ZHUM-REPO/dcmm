//! Syncing enabled mods into `game/citadel/addons`.
//!
//! The engine mounts `pak01_dir.vpk` .. `pak99_dir.vpk` from the addons folder
//! and the lowest number wins when two archives contain the same file. A
//! deployment therefore assigns consecutive `pakNN` slots to the enabled VPK
//! units in load order (top of the list = lowest number). More than 99 go into
//! more folders, each with 99 of its own, which the game loads one after the
//! other ([`deploy_all`]); each folder is a deployment of its own.
//!
//! DCMM records what it placed in a manifest inside the addons folder and only
//! ever touches files listed there. VPKs put there by hand ("unmanaged") keep
//! their slot and are never modified. That goes as well for one that somebody,
//! or another mod manager, has put in the place of a file of DCMM's since: a
//! VPK of another size than the recorded one is not DCMM's to delete.
//!
//! Re-deploying is incremental: units that only changed position are renamed
//! instead of copied again, and units that are already in place are kept.
//!
//! What is about to be placed is written down before the first file is touched.
//! When DCMM is ended in the middle, or the PC goes off, the next deployment
//! knows by that which files are its own and takes them away.

use crate::error::{Error, IoContext, Result};
use crate::util::{self, Placed};
use crate::vpk;
use crate::MAX_ADDON_SLOTS;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

pub const MANIFEST_NAME: &str = ".dcmm-deploy.json";
const TMP_PREFIX: &str = ".dcmm-moving-";

/// A VPK unit that should be present in the addons folder.
#[derive(Debug, Clone)]
pub struct DesiredUnit {
    pub mod_id: String,
    pub unit: usize,
    /// The `*_dir.vpk` (or single-file VPK) in the mod's storage folder.
    pub dir_file: PathBuf,
    /// Numbered chunk files, in order.
    pub chunk_files: Vec<PathBuf>,
}

/// One unit as recorded in the manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeployedUnit {
    pub slot: u8,
    pub mod_id: String,
    pub unit: usize,
    /// File names inside the addons folder (`pakNN_dir.vpk`, `pakNN_000.vpk`, ...).
    pub files: Vec<String>,
    /// Size and modification time of the source directory file when it was
    /// deployed; a mismatch means the mod was updated and must be re-placed.
    pub src_size: u64,
    pub src_mtime: i64,
    /// Name of that file in the mod's storage folder. VPKs of one mod can be
    /// put in another order, and two of them can have the same size and
    /// time, so the position alone does not say which one is in a slot.
    /// Empty in manifests written before 0.33.0: such a unit is placed again.
    #[serde(default)]
    pub src_file: String,
}

/// A file that a deployment is about to place.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Coming {
    pub file: String,
    pub size: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Manifest {
    pub version: u32,
    pub profile: String,
    pub deployed_at: i64,
    pub units: Vec<DeployedUnit>,
    /// Only there while a deployment is going on, or when one did not get to
    /// its end.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub coming: Vec<Coming>,
}

/// Summary of what a deployment did.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeployReport {
    /// Units present after the deployment.
    pub deployed: usize,
    pub kept: usize,
    pub renamed: usize,
    pub linked: usize,
    pub copied: usize,
    pub removed: usize,
    /// VPKs in the addons folder that DCMM does not manage.
    pub unmanaged: Vec<String>,
}

/// Whether the addons folder matches what the active profile wants.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeployStatus {
    pub in_sync: bool,
    /// Number of units that would be placed, moved or removed.
    pub pending: usize,
    pub deployed: usize,
    pub unmanaged: Vec<String>,
}

pub(crate) fn dir_name(slot: u8) -> String {
    format!("pak{slot:02}_dir.vpk")
}

pub fn chunk_name(slot: u8, chunk: usize) -> String {
    format!("pak{slot:02}_{chunk:03}.vpk")
}

/// `pakNN_dir.vpk` -> `NN` (case-insensitive).
pub fn slot_of(file_name: &str) -> Option<u8> {
    let lower = file_name.to_ascii_lowercase();
    let digits = lower.strip_prefix("pak")?.strip_suffix("_dir.vpk")?;
    if digits.len() == 2 && digits.chars().all(|c| c.is_ascii_digit()) {
        digits.parse().ok().filter(|n| *n >= 1)
    } else {
        None
    }
}

/// What DCMM has placed in the addons folder.
pub fn load_manifest(addons: &Path) -> Manifest {
    let mut manifest = read_manifest(addons);
    let coming = manifest.coming.clone();
    manifest.units.retain(|unit| is_ours(addons, unit, &coming));
    manifest
}

/// The manifest as it was written, with units somebody else's file has taken
/// the place of.
fn read_manifest(addons: &Path) -> Manifest {
    match util::read_json::<Manifest>(&addons.join(MANIFEST_NAME)) {
        Ok(Some(m)) => m,
        Ok(None) => Manifest::default(),
        Err(e) => {
            log::warn!("could not read deploy manifest: {e}");
            Manifest::default()
        }
    }
}

/// Whether what stands in a unit's place can be what DCMM put there: then or
/// in a deployment that did not get to its end. A file that is gone, or that is
/// no VPK (any more), takes nothing with it.
fn is_ours(addons: &Path, unit: &DeployedUnit, coming: &[Coming]) -> bool {
    let Some(first) = unit.files.first() else {
        return true;
    };
    let path = addons.join(first);
    let is_known = |size: u64| size == unit.src_size || coming.iter().any(|c| c.file == *first && c.size == size);
    fs::metadata(&path).map_or(true, |m| is_known(m.len()) || vpk::read_directory(&path).is_err())
}

/// Files of a deployment that did not get to its end: they are in the folder,
/// but the units do not have them yet.
fn left_over(addons: &Path, manifest: &Manifest) -> Vec<String> {
    let known: BTreeSet<&String> = manifest.units.iter().flat_map(|u| &u.files).collect();
    let is_there = |c: &Coming| fs::metadata(addons.join(&c.file)).is_ok_and(|m| m.is_file() && m.len() == c.size);
    manifest.coming.iter().filter(|c| !known.contains(&c.file) && is_there(c)).map(|c| c.file.clone()).collect()
}

/// Writes the manifest, or removes it when nothing is deployed any more: an
/// empty manifest says the same as none, and removing the last mod should
/// leave nothing of DCMM in the game folder.
fn save_manifest(addons: &Path, manifest: &Manifest) -> Result<()> {
    let path = addons.join(MANIFEST_NAME);
    if manifest.units.is_empty() && manifest.coming.is_empty() {
        return util::remove_file_if_exists(&path);
    }
    util::write_json(&path, manifest)
}

/// The files in the addons folder that are DCMM's, in lower case.
fn owned(addons: &Path, manifest: &Manifest) -> BTreeSet<String> {
    let left = left_over(addons, manifest);
    manifest.units.iter().flat_map(|u| &u.files).chain(&left).map(|f| f.to_ascii_lowercase()).collect()
}

/// The names of the files in a folder.
fn files_in(folder: &Path) -> impl Iterator<Item = String> {
    let files = util::entries(folder).into_iter().filter(|e| e.file_type().is_ok_and(|t| t.is_file()));
    files.map(|e| e.file_name().to_string_lossy().into_owned())
}

/// `pakNN_dir.vpk` files in the addons folder that are not in the manifest.
pub fn unmanaged_files(addons: &Path, manifest: &Manifest) -> Vec<String> {
    let owned = owned(addons, manifest);
    let mut out: Vec<String> = files_in(addons).filter(|name| slot_of(name).is_some() && !owned.contains(&name.to_ascii_lowercase())).collect();
    out.sort();
    out
}

/// The chunk files (`pakNN_000.vpk`, `pakNN_001.vpk`, ...) that go with an
/// unmanaged `pakNN_dir.vpk`: files of that number the manifest does not own.
pub fn unmanaged_chunks(addons: &Path, manifest: &Manifest, slot: u8) -> Vec<String> {
    let owned = owned(addons, manifest);
    let prefix = format!("pak{slot:02}_");
    let mut out: Vec<String> = files_in(addons)
        .filter(|name| {
            let lower = name.to_ascii_lowercase();
            let is_chunk = lower
                .strip_prefix(&prefix)
                .and_then(|rest| rest.strip_suffix(".vpk"))
                .is_some_and(|n| n.len() == 3 && n.chars().all(|c| c.is_ascii_digit()));
            is_chunk && !owned.contains(&lower)
        })
        .collect();
    out.sort();
    out
}

/// A manifest unit is trusted only if all its files are still there and the
/// directory file still has the recorded size.
fn is_intact(addons: &Path, unit: &DeployedUnit, coming: &[Coming]) -> bool {
    let Some(first) = unit.files.first() else {
        return false;
    };
    // Another unit was to take its place, and may have done so.
    if coming.iter().any(|c| unit.files.contains(&c.file)) {
        return false;
    }
    let size_ok = fs::metadata(addons.join(first))
        .map(|m| m.len() == unit.src_size)
        .unwrap_or(false);
    size_ok && unit.files.iter().all(|f| addons.join(f).is_file())
}

struct Target<'a> {
    slot: u8,
    unit: &'a DesiredUnit,
    src_size: u64,
    src_mtime: i64,
    src_file: String,
}

impl Target<'_> {
    fn matches(&self, deployed: &DeployedUnit) -> bool {
        deployed.mod_id == self.unit.mod_id
            && deployed.unit == self.unit.unit
            && deployed.src_file == self.src_file
            && deployed.src_size == self.src_size
            && deployed.src_mtime == self.src_mtime
            && deployed.files.len() == 1 + self.unit.chunk_files.len()
    }

    fn file_names(&self) -> Vec<String> {
        let mut names = vec![dir_name(self.slot)];
        names.extend((0..self.unit.chunk_files.len()).map(|i| chunk_name(self.slot, i)));
        names
    }

    fn coming(&self) -> impl Iterator<Item = Coming> + '_ {
        let sizes = std::iter::once(self.src_size).chain(self.unit.chunk_files.iter().map(|c| fs::metadata(c).map_or(0, |m| m.len())));
        self.file_names().into_iter().zip(sizes).map(|(file, size)| Coming { file, size })
    }
}

fn plan_targets<'a>(
    desired: &'a [DesiredUnit],
    unmanaged: &[String],
) -> Result<Vec<Target<'a>>> {
    let taken: BTreeSet<u8> = unmanaged.iter().filter_map(|f| slot_of(f)).collect();
    let free: Vec<u8> = (1..=MAX_ADDON_SLOTS as u8)
        .filter(|n| !taken.contains(n))
        .collect();
    if desired.len() > free.len() {
        return Err(Error::TooManyMods {
            needed: desired.len(),
            available: free.len(),
        });
    }
    desired
        .iter()
        .zip(free)
        .map(|(unit, slot)| {
            let meta = fs::metadata(&unit.dir_file).map_err(|e| {
                if e.kind() == std::io::ErrorKind::NotFound {
                    Error::invalid(format!(
                        "files of mod {} are missing from DCMM's storage ({}); reinstall it",
                        unit.mod_id,
                        unit.dir_file.display()
                    ))
                } else {
                    Error::io("inspect", &unit.dir_file, e)
                }
            })?;
            Ok(Target {
                slot,
                unit,
                src_size: meta.len(),
                src_mtime: util::mtime_millis(&meta),
                src_file: file_name_of(&unit.dir_file),
            })
        })
        .collect()
}

/// The file name of a mod's VPK in its storage folder.
fn file_name_of(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Cuts the units into what each folder takes, in load order: as many as it
/// has room for beside the files that are not DCMM's.
fn shares<'a>(folders: &[PathBuf], desired: &'a [DesiredUnit]) -> Result<Vec<&'a [DesiredUnit]>> {
    let mut rest = desired;
    let mut available = 0;
    let mut out = Vec::with_capacity(folders.len());
    for folder in folders {
        let taken: BTreeSet<u8> = unmanaged_files(folder, &load_manifest(folder)).iter().filter_map(|f| slot_of(f)).collect();
        let room = MAX_ADDON_SLOTS.saturating_sub(taken.len());
        available += room;
        let (here, later) = rest.split_at(room.min(rest.len()));
        out.push(here);
        rest = later;
    }
    if rest.is_empty() {
        Ok(out)
    } else {
        Err(Error::TooManyMods { needed: desired.len(), available })
    }
}

/// [`status`] for all folders together. Files that are not DCMM's are listed
/// for the first one, where people and other programs put them.
pub fn status_all(folders: &[PathBuf], desired: &[DesiredUnit]) -> DeployStatus {
    let Ok(shares) = shares(folders, desired) else {
        return DeployStatus { in_sync: false, pending: desired.len(), ..status(&folders[0], &[]) };
    };
    let mut all: Option<DeployStatus> = None;
    for (folder, share) in folders.iter().zip(shares) {
        let one = status(folder, share);
        all = Some(match all {
            None => one,
            Some(sum) => DeployStatus { in_sync: sum.in_sync && one.in_sync, pending: sum.pending + one.pending, deployed: sum.deployed + one.deployed, unmanaged: sum.unmanaged },
        });
    }
    all.unwrap_or_default()
}

/// [`deploy`] into as many folders as it takes.
pub fn deploy_all(folders: &[PathBuf], profile: &str, desired: &[DesiredUnit], prefer_link: bool) -> Result<DeployReport> {
    let mut all: Option<DeployReport> = None;
    for (folder, share) in folders.iter().zip(shares(folders, desired)?) {
        let one = deploy(folder, profile, share, prefer_link)?;
        all = Some(match all {
            None => one,
            Some(sum) => DeployReport {
                deployed: sum.deployed + one.deployed,
                kept: sum.kept + one.kept,
                renamed: sum.renamed + one.renamed,
                linked: sum.linked + one.linked,
                copied: sum.copied + one.copied,
                removed: sum.removed + one.removed,
                unmanaged: sum.unmanaged,
            },
        });
    }
    Ok(all.unwrap_or_default())
}

/// Reports whether a deployment would change anything, without touching files.
pub fn status(addons: &Path, desired: &[DesiredUnit]) -> DeployStatus {
    let manifest = load_manifest(addons);
    let unmanaged = unmanaged_files(addons, &manifest);
    let intact: Vec<&DeployedUnit> = manifest
        .units
        .iter()
        .filter(|u| is_intact(addons, u, &manifest.coming))
        .collect();
    let targets = match plan_targets(desired, &unmanaged) {
        Ok(t) => t,
        Err(_) => {
            return DeployStatus {
                in_sync: false,
                pending: desired.len().max(1),
                deployed: intact.len(),
                unmanaged,
            }
        }
    };
    // Units that still have to be placed or moved...
    let not_in_place = targets
        .iter()
        .filter(|t| !intact.iter().any(|d| d.slot == t.slot && t.matches(d)))
        .count();
    // ...plus deployed units nobody wants any more.
    let orphaned = manifest
        .units
        .iter()
        .filter(|d| !targets.iter().any(|t| t.matches(d)))
        .count();
    let pending = (not_in_place + orphaned).max(usize::from(!manifest.coming.is_empty()));
    DeployStatus {
        in_sync: pending == 0,
        pending,
        deployed: intact.len(),
        unmanaged,
    }
}

/// Makes the addons folder contain exactly `desired` (in that priority order)
/// next to any unmanaged files.
pub fn deploy(
    addons: &Path,
    profile: &str,
    desired: &[DesiredUnit],
    prefer_link: bool,
) -> Result<DeployReport> {
    if desired.is_empty() && !addons.exists() {
        // Nothing to place and nothing to tidy: do not create the folder.
        return Ok(DeployReport::default());
    }
    fs::create_dir_all(addons).ctx("create folder", addons)?;
    let mut manifest = read_manifest(addons);
    let had_manifest = addons.join(MANIFEST_NAME).is_file();
    let previous = manifest.clone();
    manifest.units.retain(|unit| {
        let ours = is_ours(addons, unit, &previous.coming);
        if !ours {
            log::warn!("{} was put there by somebody else since: it stays, and {} gets another place", unit.files[0], unit.mod_id);
        }
        ours
    });
    let unmanaged = unmanaged_files(addons, &manifest);
    let targets = plan_targets(desired, &unmanaged)?;

    let mut report = DeployReport {
        unmanaged: unmanaged.clone(),
        ..DeployReport::default()
    };

    // What is on disk right now, kept up to date as we go so that the
    // manifest can be written truthfully even if a later step fails.
    let mut current: Vec<DeployedUnit> = Vec::new();
    let mut broken: Vec<DeployedUnit> = Vec::new();
    for unit in manifest.units {
        if is_intact(addons, &unit, &previous.coming) {
            current.push(unit);
        } else {
            broken.push(unit);
        }
    }

    let left = left_over(addons, &Manifest { units: current.iter().chain(&broken).cloned().collect(), ..previous.clone() });
    if !left.is_empty() {
        log::warn!("the deployment before this one did not get to its end; taking away what it had placed: {}", left.join(", "));
        remove_files(addons, &left)?;
    }
    let coming: Vec<Coming> = targets.iter().filter(|t| !current.iter().any(|d| d.slot == t.slot && t.matches(d))).flat_map(|t| t.coming()).collect();
    let places_something = !coming.is_empty();
    // What goes makes room on a full disk, so it goes first.
    let result = take_away(addons, &targets, &mut current, &broken, &mut report).and_then(|()| {
        if places_something {
            save_manifest(addons, &Manifest { coming, units: current.clone(), ..previous.clone() })?;
        }
        bring(addons, &targets, &mut current, prefer_link, &mut report)
    });

    current.sort_by_key(|u| u.slot);
    let new_manifest = Manifest {
        version: 1,
        profile: profile.to_string(),
        deployed_at: util::now_unix(),
        units: current,
        coming: Vec::new(),
    };
    report.deployed = new_manifest.units.len();
    // A deployment that changed nothing leaves the folder exactly as it was,
    // manifest and its time included. (One that puts back files which were
    // gone ends with the same units, but wrote what was coming in between.)
    let unchanged = had_manifest && !places_something && !new_manifest.units.is_empty() && previous == Manifest { version: previous.version, deployed_at: previous.deployed_at, ..new_manifest.clone() };
    let saved = if unchanged {
        Ok(())
    } else {
        save_manifest(addons, &new_manifest)
    };
    result?;
    saved?;

    log::info!(
        "deployed {} unit(s) to {}: kept {}, renamed {}, linked {}, copied {}, removed {}, unmanaged {}",
        report.deployed,
        addons.display(),
        report.kept,
        report.renamed,
        report.linked,
        report.copied,
        report.removed,
        report.unmanaged.len()
    );
    if report.deployed == 0 {
        // Nothing of DCMM is left in the folder. If nothing else is in it
        // either, the folder goes as well, like the manifest above; removing
        // a folder only succeeds when it is empty.
        if fs::remove_dir(addons).is_ok() {
            log::info!("removed the now empty {}", addons.display());
        }
    }
    Ok(report)
}

/// Makes a VPK that is in the folder already DCMM's: `unit` was made of it, and
/// `files` are its names there. The game goes on loading it from its place.
/// False when DCMM would name the files differently, or they are not the same.
pub fn adopt(addons: &Path, profile: &str, unit: &DesiredUnit, files: Vec<String>) -> Result<bool> {
    let Some(slot) = files.first().and_then(|name| slot_of(name)) else { return Ok(false) };
    let named: Vec<String> = std::iter::once(dir_name(slot)).chain((0..unit.chunk_files.len()).map(|i| chunk_name(slot, i))).collect();
    if named.len() != files.len() || named.iter().zip(&files).any(|(a, b)| !a.eq_ignore_ascii_case(b)) {
        return Ok(false);
    }
    let of = |path: &Path| fs::metadata(path).ctx("inspect", path);
    for (source, name) in std::iter::once(&unit.dir_file).chain(&unit.chunk_files).zip(&files) {
        if of(source)?.len() != of(&addons.join(name))?.len() {
            return Ok(false);
        }
    }
    let source = of(&unit.dir_file)?;
    let mut manifest = load_manifest(addons);
    if manifest.units.iter().any(|u| u.slot == slot) {
        return Ok(false);
    }
    manifest.units.push(DeployedUnit {
        slot,
        mod_id: unit.mod_id.clone(),
        unit: unit.unit,
        files,
        src_size: source.len(),
        src_mtime: util::mtime_millis(&source),
        src_file: file_name_of(&unit.dir_file),
    });
    manifest.units.sort_by_key(|u| u.slot);
    if manifest.version == 0 {
        manifest = Manifest { version: 1, profile: profile.to_string(), ..manifest };
    }
    manifest.deployed_at = util::now_unix();
    save_manifest(addons, &manifest)?;
    Ok(true)
}

fn remove_files(addons: &Path, files: &[String]) -> Result<()> {
    for file in files {
        util::remove_file_if_exists(&addons.join(file))?;
    }
    Ok(())
}

/// A unit that only changes slot.
struct Move {
    from: DeployedUnit,
    temp: Vec<String>,
    to: DeployedUnit,
}

/// Matches every target with the deployed unit that already holds its content
/// (same mod, unit, source size and time), wherever it sits.
fn reused(targets: &[Target<'_>], current: &[DeployedUnit]) -> Vec<Option<DeployedUnit>> {
    let mut claimed = vec![false; current.len()];
    let claim = |target: &Target<'_>| {
        let index = (0..current.len()).find(|&i| !claimed[i] && target.matches(&current[i]))?;
        claimed[index] = true;
        Some(current[index].clone())
    };
    targets.iter().map(claim).collect()
}

/// Deletes what is no longer wanted. `current` is updated after every
/// successful step so it always mirrors the disk.
fn take_away(addons: &Path, targets: &[Target<'_>], current: &mut Vec<DeployedUnit>, broken: &[DeployedUnit], report: &mut DeployReport) -> Result<()> {
    // Leftovers of units whose files were tampered with, and of interrupted runs.
    for unit in broken {
        remove_files(addons, &unit.files)?;
        report.removed += 1;
    }
    clean_temp_files(addons);
    let stay: Vec<DeployedUnit> = reused(targets, current).into_iter().flatten().collect();
    for unit in current.clone().iter().filter(|unit| !stay.contains(unit)) {
        remove_files(addons, &unit.files)?;
        current.retain(|u| u != unit);
        report.removed += 1;
    }
    Ok(())
}

/// Puts what stays into its place, and what is new beside it.
fn bring(addons: &Path, targets: &[Target<'_>], current: &mut Vec<DeployedUnit>, prefer_link: bool, report: &mut DeployReport) -> Result<()> {
    let reuse = reused(targets, current);

    // 1. Units that only change slot are renamed. Going through temporary
    //    names first makes swaps (1 <-> 2) work.
    let mut moves: Vec<Move> = Vec::new();
    for (target, reused) in targets.iter().zip(&reuse) {
        match reused {
            Some(existing) if existing.slot == target.slot => report.kept += 1,
            Some(existing) => moves.push(Move {
                from: existing.clone(),
                temp: (0..existing.files.len())
                    .map(|i| format!("{TMP_PREFIX}{:02}-{i}.tmp", target.slot))
                    .collect(),
                to: DeployedUnit {
                    slot: target.slot,
                    files: target.file_names(),
                    ..existing.clone()
                },
            }),
            None => {}
        }
    }

    let mut first_error: Option<Error> = None;
    let mut in_temp: Vec<&Move> = Vec::new();
    for mv in &moves {
        match rename_all(addons, &mv.from.files, &mv.temp) {
            Ok(()) => {
                current.retain(|u| u != &mv.from);
                in_temp.push(mv);
            }
            Err(e) => {
                // Put back whatever part of this unit already moved.
                for (from, temp) in mv.from.files.iter().zip(&mv.temp) {
                    let (original, moved) = (addons.join(from), addons.join(temp));
                    if moved.exists() && !original.exists() {
                        util::put_back(&moved, &original);
                    }
                }
                first_error = Some(e);
                break;
            }
        }
    }
    // Always finish the units that are parked under temporary names, even
    // after a failure, so no deployed file is lost.
    for mv in in_temp {
        match rename_all(addons, &mv.temp, &mv.to.files) {
            Ok(()) => {
                current.push(mv.to.clone());
                report.renamed += 1;
            }
            Err(e) => {
                for temp in &mv.temp {
                    util::discard_file(addons.join(temp));
                }
                first_error.get_or_insert(e);
            }
        }
    }
    if let Some(e) = first_error {
        return Err(e);
    }

    // 2. Place everything that is new or changed.
    for (target, reused) in targets.iter().zip(&reuse) {
        if reused.is_some() {
            continue;
        }
        let names = target.file_names();
        let sources =
            std::iter::once(&target.unit.dir_file).chain(target.unit.chunk_files.iter());
        let mut placed: Vec<&String> = Vec::new();
        let mut any_copied = false;
        for (source, name) in sources.zip(&names) {
            match place(addons, source, name, prefer_link) {
                Ok(how) => {
                    any_copied |= how == Placed::Copied;
                    placed.push(name);
                }
                Err(e) => {
                    for name in placed {
                        util::discard_file(addons.join(name));
                    }
                    return Err(e);
                }
            }
        }
        if any_copied {
            report.copied += 1;
        } else {
            report.linked += 1;
        }
        current.push(DeployedUnit {
            slot: target.slot,
            mod_id: target.unit.mod_id.clone(),
            unit: target.unit.unit,
            files: names,
            src_size: target.src_size,
            src_mtime: target.src_mtime,
            src_file: target.src_file.clone(),
        });
    }
    Ok(())
}

/// Links or copies a file into the folder. A copy has another name until it is
/// whole, so that the game never sees half a VPK.
pub(crate) fn place(addons: &Path, source: &Path, name: &str, prefer_link: bool) -> Result<Placed> {
    let temp = addons.join(format!("{TMP_PREFIX}{name}.tmp"));
    let target = addons.join(name);
    let placed = util::link_or_copy(source, &temp, prefer_link).and_then(|how| {
        util::remove_file_if_exists(&target)?;
        util::patiently(|| fs::rename(&temp, &target)).ctx("rename", &temp)?;
        Ok(how)
    });
    if placed.is_err() {
        util::discard_file(&temp);
    }
    placed
}

fn rename_all(addons: &Path, from: &[String], to: &[String]) -> Result<()> {
    for (from, to) in from.iter().zip(to) {
        let (a, b) = (addons.join(from), addons.join(to));
        util::remove_file_if_exists(&b)?;
        util::patiently(|| fs::rename(&a, &b)).ctx("rename", &a)?;
    }
    Ok(())
}

fn clean_temp_files(addons: &Path) {
    for entry in util::entries(addons) {
        if entry.file_name().to_string_lossy().starts_with(TMP_PREFIX) {
            util::discard_file(entry.path());
        }
    }
}

/// [`undeploy`] for all folders; those of DCMM's own go when nothing is left
/// in them.
pub fn undeploy_all(folders: &[PathBuf]) -> Result<usize> {
    let mut count = 0;
    for (n, folder) in folders.iter().enumerate().filter(|(_, folder)| folder.is_dir()) {
        count += undeploy(folder)?;
        if n > 0 && fs::remove_dir(folder).is_ok() {
            log::info!("removed the now empty {}", folder.display());
        }
    }
    Ok(count)
}

/// Removes every file DCMM deployed (unmanaged files stay). Returns the
/// number of units removed.
pub fn undeploy(addons: &Path) -> Result<usize> {
    let manifest = load_manifest(addons);
    let count = manifest.units.len();
    remove_files(addons, &left_over(addons, &manifest))?;
    for unit in &manifest.units {
        remove_files(addons, &unit.files)?;
    }
    util::remove_file_if_exists(&addons.join(MANIFEST_NAME))?;
    clean_temp_files(addons);
    if count > 0 {
        log::info!("removed {count} deployed unit(s) from {}", addons.display());
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::build_vpk;

    struct Fixture {
        _dir: tempfile::TempDir,
        store: PathBuf,
        addons: PathBuf,
    }

    impl Fixture {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let store = dir.path().join("store");
            let addons = dir.path().join("game/citadel/addons");
            fs::create_dir_all(&store).unwrap();
            Fixture {
                _dir: dir,
                store,
                addons,
            }
        }

        /// Creates a stored unit whose content is unique to `id`.
        fn unit(&self, id: &str) -> DesiredUnit {
            let file = self.store.join(format!("{id}.vpk"));
            if !file.exists() {
                fs::write(&file, build_vpk(&[("id.txt", id.as_bytes())])).unwrap();
            }
            DesiredUnit {
                mod_id: id.to_string(),
                unit: 0,
                dir_file: file,
                chunk_files: Vec::new(),
            }
        }

        fn units(&self, ids: &[&str]) -> Vec<DesiredUnit> {
            ids.iter().map(|id| self.unit(id)).collect()
        }

        /// Which mod id each deployed slot contains, read back from the files.
        fn slots(&self) -> Vec<(String, String)> {
            // The folder is removed when the last unit leaves it.
            let mut out: Vec<(String, String)> = fs::read_dir(&self.addons)
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| slot_of(n).is_some())
                .map(|n| {
                    let dir = crate::vpk::read_directory(&self.addons.join(&n)).unwrap();
                    assert_eq!(dir.entries.len(), 1);
                    let bytes = fs::read(self.addons.join(&n)).unwrap();
                    let size = dir.entries[0].size as usize;
                    let id = String::from_utf8(bytes[bytes.len() - size..].to_vec()).unwrap();
                    (n, id)
                })
                .collect();
            out.sort();
            out
        }

        fn deploy(&self, ids: &[&str]) -> DeployReport {
            deploy(&self.addons, "default", &self.units(ids), true).unwrap()
        }
    }

    fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect()
    }

    #[test]
    fn slot_names_round_trip() {
        assert_eq!(dir_name(7), "pak07_dir.vpk");
        assert_eq!(chunk_name(12, 3), "pak12_003.vpk");
        assert_eq!(slot_of("pak07_dir.vpk"), Some(7));
        assert_eq!(slot_of("PAK99_DIR.VPK"), Some(99));
        assert_eq!(slot_of("pak00_dir.vpk"), None);
        assert_eq!(slot_of("pak7_dir.vpk"), None);
        assert_eq!(slot_of("pak07_000.vpk"), None);
        assert_eq!(slot_of("skin_dir.vpk"), None);
    }

    #[test]
    fn more_than_99_go_into_the_next_folder() {
        let fx = Fixture::new();
        let folders: Vec<PathBuf> = std::iter::once(fx.addons.clone()).chain((2..=3).map(|n| fx.addons.with_file_name(format!("addons_dcmm{n}")))).collect();
        let ids: Vec<String> = (0..250).map(|n| format!("m{n:03}")).collect();
        let named = |ids: &[String]| ids.iter().map(|id| fx.unit(id)).collect::<Vec<_>>();
        // The mod in a slot of a folder.
        let at = |folder: usize, slot: u8| load_manifest(&folders[folder]).units.iter().find(|u| u.slot == slot).map(|u| u.mod_id.clone());
        let desired = named(&ids[..100]);
        assert!(!status_all(&folders, &desired).in_sync);
        let report = deploy_all(&folders, "Test", &desired, true).unwrap();
        assert_eq!((report.deployed, status_all(&folders, &desired).in_sync), (100, true));
        assert_eq!((at(0, 1), at(0, 99), at(1, 1)), (Some("m000".into()), Some("m098".into()), Some("m099".into())));
        assert!(!folders[2].exists(), "only as many folders as it takes");
        // One more at the top pushes the last of the first folder into the next.
        let mut desired = named(&["new".to_string()]);
        desired.extend(named(&ids[..100]));
        let report = deploy_all(&folders, "Test", &desired, true).unwrap();
        assert_eq!((report.deployed, report.renamed, report.linked + report.copied, report.removed), (101, 99, 2, 1));
        assert_eq!((at(0, 1), at(0, 99), at(1, 1), at(1, 2)), (Some("new".into()), Some("m097".into()), Some("m098".into()), Some("m099".into())));
        // A file that is not DCMM's keeps its slot, and one less fits beside it.
        fs::write(folders[0].join("pak99_dir.vpk"), build_vpk(&[("mine.txt", b"by hand, and longer")])).unwrap();
        deploy_all(&folders, "Test", &desired, true).unwrap();
        assert_eq!((at(0, 99), at(1, 1)), (None, Some("m097".into())));
        assert_eq!(status_all(&folders, &desired), DeployStatus { in_sync: true, pending: 0, deployed: 101, unmanaged: vec!["pak99_dir.vpk".into()] });
        // Too many for all folders: nothing is touched, and it says how many fit.
        let all = named(&ids);
        let more: Vec<DesiredUnit> = all.iter().chain(&desired).cloned().collect();
        assert!(matches!(deploy_all(&folders, "Test", &more, true), Err(Error::TooManyMods { needed: 351, available: 296 })));
        assert!(!status_all(&folders, &more).in_sync);
        assert_eq!(status_all(&folders, &desired).deployed, 101);
        // Fewer again: the further folder goes with its last file.
        deploy_all(&folders, "Test", &named(&ids[..98]), true).unwrap();
        assert!(!folders[1].exists());
        deploy_all(&folders, "Test", &all, true).unwrap();
        assert_eq!(undeploy_all(&folders).unwrap(), 250);
        assert!(!folders[1].exists() && !folders[2].exists());
        assert!(folders[0].join("pak99_dir.vpk").is_file());
    }

    #[test]
    fn first_deploy_assigns_slots_in_priority_order() {
        let fx = Fixture::new();
        let report = fx.deploy(&["a", "b", "c"]);
        assert_eq!(report.deployed, 3);
        assert_eq!(report.linked + report.copied, 3);
        assert_eq!(
            fx.slots(),
            pairs(&[("pak01_dir.vpk", "a"), ("pak02_dir.vpk", "b"), ("pak03_dir.vpk", "c")])
        );
        assert!(status(&fx.addons, &fx.units(&["a", "b", "c"])).in_sync);
    }

    #[test]
    fn redeploy_is_a_noop_when_nothing_changed() {
        let fx = Fixture::new();
        fx.deploy(&["a", "b"]);
        // The manifest is left as it was too, its time included (it used to
        // be written again, so the folder changed whenever a second passed).
        let path = fx.addons.join(MANIFEST_NAME);
        let mut manifest = load_manifest(&fx.addons);
        manifest.deployed_at = 1;
        util::write_json(&path, &manifest).unwrap();
        let before = fs::read(&path).unwrap();
        let report = fx.deploy(&["a", "b"]);
        assert_eq!(
            (report.kept, report.renamed, report.linked, report.copied, report.removed),
            (2, 0, 0, 0, 0)
        );
        assert_eq!(fs::read(&path).unwrap(), before, "the manifest is not written again");
        // A change is recorded, with the time of the deployment.
        fx.deploy(&["b", "a"]);
        assert!(load_manifest(&fx.addons).deployed_at > 1);
    }

    #[test]
    fn two_vpks_of_one_mod_trade_places_even_when_they_look_alike() {
        // Two VPKs of one mod, the same size and the same time to the
        // millisecond (archives carry coarse times): only the file name tells
        // them apart once their order inside the mod changes.
        let fx = Fixture::new();
        let when = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_790_000_000);
        let mut files = Vec::new();
        for name in ["aa", "bb"] {
            let path = fx.store.join(format!("{name}.vpk"));
            fs::write(&path, build_vpk(&[("id.txt", name.as_bytes())])).unwrap();
            fs::File::options().write(true).open(&path).unwrap().set_modified(when).unwrap();
            files.push(path);
        }
        let unit = |index: usize, file: &PathBuf| DesiredUnit {
            mod_id: "m".into(),
            unit: index,
            dir_file: file.clone(),
            chunk_files: Vec::new(),
        };
        deploy(&fx.addons, "default", &[unit(0, &files[0]), unit(1, &files[1])], true).unwrap();
        assert_eq!(fx.slots(), pairs(&[("pak01_dir.vpk", "aa"), ("pak02_dir.vpk", "bb")]));
        let report = deploy(&fx.addons, "default", &[unit(0, &files[1]), unit(1, &files[0])], true).unwrap();
        assert_eq!(fx.slots(), pairs(&[("pak01_dir.vpk", "bb"), ("pak02_dir.vpk", "aa")]));
        assert_eq!(report.kept, 0, "nothing may stay where it was");
    }

    #[test]
    fn a_manifest_from_before_file_names_places_its_units_once_more() {
        let fx = Fixture::new();
        fx.deploy(&["a", "b"]);
        let path = fx.addons.join(MANIFEST_NAME);
        let mut manifest = load_manifest(&fx.addons);
        for unit in &mut manifest.units {
            unit.src_file.clear();
        }
        util::write_json(&path, &manifest).unwrap();
        let report = fx.deploy(&["a", "b"]);
        assert_eq!(report.kept, 0);
        assert_eq!(fx.slots(), pairs(&[("pak01_dir.vpk", "a"), ("pak02_dir.vpk", "b")]));
        assert!(load_manifest(&fx.addons).units.iter().all(|u| !u.src_file.is_empty()));
        // From then on nothing moves.
        assert_eq!(fx.deploy(&["a", "b"]).kept, 2);
    }

    #[test]
    fn reordering_renames_instead_of_copying() {
        let fx = Fixture::new();
        fx.deploy(&["a", "b", "c"]);
        let wanted = fx.units(&["c", "a", "b"]);
        let st = status(&fx.addons, &wanted);
        assert!(!st.in_sync);
        assert_eq!(st.pending, 3);

        let report = deploy(&fx.addons, "default", &wanted, true).unwrap();
        assert_eq!((report.renamed, report.linked, report.copied), (3, 0, 0));
        assert_eq!(
            fx.slots(),
            pairs(&[("pak01_dir.vpk", "c"), ("pak02_dir.vpk", "a"), ("pak03_dir.vpk", "b")])
        );
        // A plain swap.
        let report = fx.deploy(&["a", "c", "b"]);
        assert_eq!((report.kept, report.renamed), (1, 2));
        assert_eq!(
            fx.slots(),
            pairs(&[("pak01_dir.vpk", "a"), ("pak02_dir.vpk", "c"), ("pak03_dir.vpk", "b")])
        );
    }

    #[test]
    fn disabling_and_adding_mods_shifts_slots() {
        let fx = Fixture::new();
        fx.deploy(&["a", "b", "c"]);
        let report = fx.deploy(&["a", "c", "d"]);
        assert_eq!(report.removed, 1);
        assert_eq!(report.renamed, 1, "c moves from slot 3 to 2");
        assert_eq!(report.linked + report.copied, 1, "d is new");
        assert_eq!(
            fx.slots(),
            pairs(&[("pak01_dir.vpk", "a"), ("pak02_dir.vpk", "c"), ("pak03_dir.vpk", "d")])
        );
        let report = fx.deploy(&[]);
        assert_eq!(report.removed, 3);
        assert!(fx.slots().is_empty());
        assert!(status(&fx.addons, &[]).in_sync);
    }

    #[test]
    fn unmanaged_files_keep_their_slot_and_are_never_touched() {
        let fx = Fixture::new();
        fs::create_dir_all(&fx.addons).unwrap();
        fs::write(fx.addons.join("pak01_dir.vpk"), build_vpk(&[("id.txt", b"manual")])).unwrap();
        fs::write(fx.addons.join("PAK03_DIR.VPK"), build_vpk(&[("id.txt", b"manual3")])).unwrap();
        fs::write(fx.addons.join("notes.txt"), b"keep me").unwrap();

        let report = fx.deploy(&["a", "b", "c"]);
        assert_eq!(report.unmanaged, vec!["PAK03_DIR.VPK", "pak01_dir.vpk"]);
        assert_eq!(
            fx.slots(),
            pairs(&[
                ("PAK03_DIR.VPK", "manual3"),
                ("pak01_dir.vpk", "manual"),
                ("pak02_dir.vpk", "a"),
                ("pak04_dir.vpk", "b"),
                ("pak05_dir.vpk", "c"),
            ])
        );
        fx.deploy(&[]);
        assert_eq!(
            fx.slots(),
            pairs(&[("PAK03_DIR.VPK", "manual3"), ("pak01_dir.vpk", "manual")])
        );
        assert_eq!(fs::read(fx.addons.join("notes.txt")).unwrap(), b"keep me");
    }

    #[test]
    fn updated_source_file_is_replaced() {
        let fx = Fixture::new();
        fx.deploy(&["a"]);
        // Simulate a mod update: new content (different size) in the store.
        let unit = fx.unit("a");
        fs::remove_file(&unit.dir_file).unwrap();
        fs::write(&unit.dir_file, build_vpk(&[("id.txt", b"a-version-2")])).unwrap();

        assert!(!status(&fx.addons, std::slice::from_ref(&unit)).in_sync);
        let report = deploy(&fx.addons, "default", &[unit], true).unwrap();
        assert_eq!(report.removed, 1);
        assert_eq!(report.linked + report.copied, 1);
        assert_eq!(fx.slots(), pairs(&[("pak01_dir.vpk", "a-version-2")]));
    }

    #[test]
    fn deleted_or_tampered_deployed_files_are_repaired() {
        let fx = Fixture::new();
        fx.deploy(&["a", "b"]);
        fs::remove_file(fx.addons.join("pak01_dir.vpk")).unwrap();
        let wanted = fx.units(&["a", "b"]);
        assert!(!status(&fx.addons, &wanted).in_sync);
        let report = deploy(&fx.addons, "default", &wanted, true).unwrap();
        assert_eq!(report.kept, 1);
        assert_eq!(report.linked + report.copied, 1);
        assert_eq!(
            fx.slots(),
            pairs(&[("pak01_dir.vpk", "a"), ("pak02_dir.vpk", "b")])
        );
        assert!(status(&fx.addons, &wanted).in_sync, "and that is all there was to do");
    }

    #[test]
    fn chunked_units_are_deployed_and_renamed_together() {
        let fx = Fixture::new();
        let mut big = fx.unit("big");
        let c0 = fx.store.join("big_000.vpk");
        let c1 = fx.store.join("big_001.vpk");
        fs::write(&c0, b"chunk-zero").unwrap();
        fs::write(&c1, b"chunk-one").unwrap();
        big.chunk_files = vec![c0, c1];

        deploy(&fx.addons, "default", &[big.clone()], false).unwrap();
        assert_eq!(fs::read(fx.addons.join("pak01_000.vpk")).unwrap(), b"chunk-zero");
        assert_eq!(fs::read(fx.addons.join("pak01_001.vpk")).unwrap(), b"chunk-one");

        let report = deploy(&fx.addons, "default", &[fx.unit("first"), big], false).unwrap();
        assert_eq!(report.renamed, 1);
        assert!(!fx.addons.join("pak01_000.vpk").exists());
        assert_eq!(fs::read(fx.addons.join("pak02_001.vpk")).unwrap(), b"chunk-one");
        assert_eq!(fx.slots()[1], ("pak02_dir.vpk".to_string(), "big".to_string()));
    }

    #[test]
    fn copy_mode_produces_independent_files() {
        let fx = Fixture::new();
        let units = fx.units(&["a"]);
        let report = deploy(&fx.addons, "default", &units, false).unwrap();
        assert_eq!((report.copied, report.linked), (1, 0));
        // Deleting the stored file must not affect the deployed copy.
        fs::remove_file(&units[0].dir_file).unwrap();
        assert_eq!(fx.slots(), pairs(&[("pak01_dir.vpk", "a")]));
    }

    #[test]
    fn too_many_units_is_rejected_before_touching_anything() {
        let fx = Fixture::new();
        fx.deploy(&["keep"]);
        let ids: Vec<String> = (0..100).map(|i| format!("m{i}")).collect();
        let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
        let err = deploy(&fx.addons, "default", &fx.units(&refs), true).unwrap_err();
        assert_eq!(err.code(), "too_many_mods");
        assert_eq!(fx.slots(), pairs(&[("pak01_dir.vpk", "keep")]));
    }

    #[test]
    fn exactly_99_units_fit() {
        let fx = Fixture::new();
        let ids: Vec<String> = (0..99).map(|i| format!("m{i:02}")).collect();
        let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
        let report = fx.deploy(&refs);
        assert_eq!(report.deployed, 99);
        assert!(fx.addons.join("pak99_dir.vpk").exists());
    }

    #[test]
    fn missing_source_reports_a_clear_error() {
        let fx = Fixture::new();
        let mut unit = fx.unit("a");
        unit.dir_file = fx.store.join("nope.vpk");
        let err = deploy(&fx.addons, "default", &[unit], true).unwrap_err();
        assert!(err.to_string().contains("reinstall"));
    }

    #[test]
    fn undeploy_removes_only_managed_files() {
        let fx = Fixture::new();
        fs::create_dir_all(&fx.addons).unwrap();
        fs::write(fx.addons.join("pak05_dir.vpk"), build_vpk(&[("id.txt", b"manual")])).unwrap();
        fx.deploy(&["a", "b"]);
        assert_eq!(undeploy(&fx.addons).unwrap(), 2);
        assert_eq!(fx.slots(), pairs(&[("pak05_dir.vpk", "manual")]));
        assert!(!fx.addons.join(MANIFEST_NAME).exists());
    }

    #[test]
    fn a_file_somebody_else_put_in_the_place_of_one_of_ours_stays() {
        let fx = Fixture::new();
        fx.deploy(&["a", "b"]);
        // Another mod manager, or a person, that takes the same name.
        fs::remove_file(fx.addons.join("pak01_dir.vpk")).unwrap();
        fs::write(fx.addons.join("pak01_dir.vpk"), build_vpk(&[("id.txt", b"theirs")])).unwrap();
        let wanted = fx.units(&["a", "b"]);
        let found = status(&fx.addons, &wanted);
        assert!(!found.in_sync);
        assert_eq!((found.deployed, found.unmanaged), (1, vec!["pak01_dir.vpk".to_string()]));

        let report = fx.deploy(&["a", "b"]);
        assert_eq!((report.unmanaged.len(), report.removed), (1, 0));
        assert_eq!(fx.slots(), pairs(&[("pak01_dir.vpk", "theirs"), ("pak02_dir.vpk", "a"), ("pak03_dir.vpk", "b")]));
        assert!(status(&fx.addons, &wanted).in_sync);

        // Nor does taking everything out delete it.
        fs::remove_file(fx.addons.join("pak02_dir.vpk")).unwrap();
        fs::write(fx.addons.join("pak02_dir.vpk"), build_vpk(&[("id.txt", b"theirs too")])).unwrap();
        assert_eq!(undeploy(&fx.addons).unwrap(), 1);
        assert_eq!(fx.slots(), pairs(&[("pak01_dir.vpk", "theirs"), ("pak02_dir.vpk", "theirs too")]));
    }

    #[test]
    fn a_deployment_that_was_cut_off_leaves_nothing_behind() {
        let fx = Fixture::new();
        let place = |id: &str, name: &str| {
            fs::copy(&fx.unit(id).dir_file, fx.addons.join(name)).unwrap();
            Coming { file: name.into(), size: fs::metadata(fx.addons.join(name)).unwrap().len() }
        };
        fx.deploy(&["a", "b"]);
        assert!(load_manifest(&fx.addons).coming.is_empty());
        // The PC went off when "c" had taken the first place and "long" the
        // third, and before the fourth was there.
        fs::remove_file(fx.addons.join("pak01_dir.vpk")).unwrap();
        let mut cut = load_manifest(&fx.addons);
        cut.coming = vec![place("c", "pak01_dir.vpk"), place("long", "pak03_dir.vpk"), Coming { file: "pak04_dir.vpk".into(), size: 7 }];
        save_manifest(&fx.addons, &cut).unwrap();
        fs::write(fx.addons.join("pak04_dir.vpk"), build_vpk(&[("id.txt", b"by hand")])).unwrap();

        let wanted = fx.units(&["a", "b"]);
        let found = status(&fx.addons, &wanted);
        assert!(!found.in_sync);
        assert_eq!(found.unmanaged, ["pak04_dir.vpk"], "the others are DCMM's own");
        fx.deploy(&["a", "b"]);
        assert_eq!(fx.slots(), pairs(&[("pak01_dir.vpk", "a"), ("pak02_dir.vpk", "b"), ("pak04_dir.vpk", "by hand")]));
        assert!(load_manifest(&fx.addons).coming.is_empty());
        assert!(status(&fx.addons, &wanted).in_sync);
    }

    #[test]
    fn stray_temp_files_from_an_interrupted_run_are_cleaned_up() {
        let fx = Fixture::new();
        fx.deploy(&["a"]);
        fs::write(fx.addons.join(format!("{TMP_PREFIX}02-0.tmp")), b"leftover").unwrap();
        fx.deploy(&["a", "b"]);
        let leftovers = fs::read_dir(&fx.addons)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with(TMP_PREFIX))
            .count();
        assert_eq!(leftovers, 0);
    }
}
