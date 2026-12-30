//! Backups: previous versions of updated mods, and snapshots of the addons folder.
//!
//! ```text
//! backups/
//!   gameinfo/gameinfo_<time>.gi          original gameinfo.gi before each edit
//!   mods/<mod id>/<time>/                files of a mod before it was updated
//!       mod.json                         its library entry at that time
//!   snapshots/<time>[_label]/            copy of every pakNN file in addons
//!       snapshot.json
//! ```

use crate::deploy::{self, MANIFEST_NAME};
use crate::error::{Error, IoContext, Result};
use crate::gameinfo;
use crate::manager::{Manager, RESTORING};
use crate::model::{AutoSnapshot, InstalledMod};
use crate::util;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

pub(crate) const MOD_RECORD: &str = "mod.json";
const SNAPSHOT_RECORD: &str = "snapshot.json";
/// What the label of a snapshot begins with that is taken before another one is restored.
const BEFORE_RESTORING: &str = "Before restoring";

/// A previous version of a mod kept from before an update.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModBackup {
    /// `<mod id>/<time>`; pass it back to restore or delete.
    pub id: String,
    pub mod_id: String,
    pub name: String,
    pub version: Option<String>,
    pub file_name: Option<String>,
    pub created_at: i64,
    pub size: u64,
    /// The mod is still installed (restore replaces the current version).
    pub installed: bool,
}

/// A copy of the addons folder at one point in time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub id: String,
    pub label: String,
    pub created_at: i64,
    pub profile: String,
    /// Every file in the snapshot: the VPKs and DCMM's deploy manifest.
    pub files: Vec<String>,
    /// Bytes taken up by the VPK files.
    pub size: u64,
    /// Taken by DCMM before an update, not by the player.
    #[serde(default)]
    pub auto: bool,
    /// The files in it that DCMM did not make and that restoring a snapshot
    /// took out of the game's folder. While one of them is nowhere else, this
    /// snapshot is not deleted for its age.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub taken_out: Vec<String>,
}

impl Snapshot {
    /// How many of the files are mod files (the manifest is not one).
    pub fn vpk_count(&self) -> usize {
        self.files.iter().filter(|f| !f.ends_with(MANIFEST_NAME)).count()
    }
}

/// Backup ids come back from the UI, so make sure one can never be used to
/// reach outside the backups folder.
fn safe_segment(segment: &str) -> Result<&str> {
    let ok = !segment.is_empty()
        && segment != "."
        && segment != ".."
        && !segment
            .chars()
            .any(|c| matches!(c, '/' | '\\' | ':') || c.is_control());
    if ok {
        Ok(segment)
    } else {
        Err(Error::invalid(format!("invalid backup id: {segment}")))
    }
}

impl Manager {
    fn mod_backups_dir(&self) -> PathBuf {
        self.paths.backups_dir().join("mods")
    }

    fn snapshots_dir(&self) -> PathBuf {
        self.paths.backups_dir().join("snapshots")
    }

    // -- per-mod backups -----------------------------------------------------

    /// Moves the files of a mod's version from a folder into the backups and
    /// prunes older ones.
    pub(crate) fn archive_mod_dir(&self, old: &InstalledMod, source: &Path) -> Result<()> {
        let parent = self.mod_backups_dir().join(util::sanitize_file_name(&old.id));
        fs::create_dir_all(&parent).ctx("create folder", &parent)?;
        let mut target = parent.join(util::timestamp_for_filename(util::now_unix()));
        let mut n = 1;
        while target.exists() {
            n += 1;
            target = parent.join(format!(
                "{}_{n}",
                util::timestamp_for_filename(util::now_unix())
            ));
        }
        // The record goes along: without it nobody knows what the files are.
        util::write_json(&source.join(MOD_RECORD), old)?;
        // quiet: on another drive it is copied, and that says what is wrong.
        if util::patiently(|| fs::rename(source, &target)).is_err() {
            // Different drive: copy, then delete.
            if let Err(e) = util::copy_dir(source, &target) {
                util::discard_dir(&target);
                return Err(e);
            }
            if let Err(e) = util::remove_dir_if_exists(source) {
                log::warn!("what was copied to {} is still there as well: {e}", target.display());
            }
        }
        log::info!(
            "kept previous version of \"{}\" in {}",
            old.name,
            target.display()
        );
        prune_dirs(&parent, self.settings.kept_versions as usize);
        Ok(())
    }

    pub fn list_mod_backups(&self) -> Vec<ModBackup> {
        let mut out = Vec::new();
        for mod_dir in util::entries(&self.mod_backups_dir()).into_iter().filter(|e| e.path().is_dir()) {
            for version in util::entries(&mod_dir.path()).into_iter().filter(|e| e.path().is_dir()) {
                let record = version.path().join(MOD_RECORD);
                let m = match util::read_json::<InstalledMod>(&record) {
                    Ok(Some(m)) => m,
                    Ok(None) => {
                        log::debug!("{} is not among the kept versions: it has no record that can be read", version.path().display());
                        continue;
                    }
                    Err(e) => {
                        log::warn!("a kept version is not listed: {e}");
                        continue;
                    }
                };
                let created_at = fs::metadata(&record)
                    .map(|meta| util::mtime_millis(&meta) / 1000)
                    .unwrap_or(0);
                out.push(ModBackup {
                    id: format!(
                        "{}/{}",
                        mod_dir.file_name().to_string_lossy(),
                        version.file_name().to_string_lossy()
                    ),
                    installed: self.mods.iter().any(|x| x.id == m.id),
                    file_name: m.source.file().map(|(_, name, _)| name.to_string()),
                    mod_id: m.id,
                    name: m.name,
                    version: m.version,
                    created_at,
                    size: util::dir_size(&version.path()),
                });
            }
        }
        out.sort_by(|a, b| b.created_at.cmp(&a.created_at).then(a.id.cmp(&b.id)));
        out
    }

    fn mod_backup_path(&self, backup_id: &str) -> Result<PathBuf> {
        let (mod_part, time_part) = backup_id
            .split_once('/')
            .ok_or_else(|| Error::invalid(format!("invalid backup id: {backup_id}")))?;
        let path = self
            .mod_backups_dir()
            .join(safe_segment(mod_part)?)
            .join(safe_segment(time_part)?);
        if !path.join(MOD_RECORD).is_file() {
            return Err(Error::invalid(format!("backup {backup_id} no longer exists")));
        }
        Ok(path)
    }

    /// Puts a backed-up version of a mod back. The version that is currently
    /// installed (if any) becomes a backup itself, so this can be undone.
    pub fn restore_mod_backup(&mut self, backup_id: &str) -> Result<InstalledMod> {
        self.files_ready()?;
        let backup_dir = self.mod_backup_path(backup_id)?;
        let mut restored: InstalledMod = util::read_json_strict(&backup_dir.join(MOD_RECORD))?;
        whole(restored.units.iter().flat_map(|u| std::iter::once(&u.file).chain(&u.chunks)).map(|f| backup_dir.join(f)))?;
        restored.update = None;
        restored.updated_at = util::now_unix();
        // A version kept before 0.49.0 has no list of files yet; an update
        // found for a file back then is found again by the next check.
        restored.sync_files();
        for file in &mut restored.files {
            file.update = None;
        }
        restored.sync_files();

        let live_dir = self.paths.mod_dir(&restored.id);
        // Park the backup next to the live folder first so that pruning in
        // archive_mod_dir can never delete the version being restored.
        let parked = self
            .paths
            .mods_dir()
            .join(format!("{RESTORING}{}", util::new_id("r")));
        // quiet: on another drive it is copied, and that says what is wrong.
        if util::patiently(|| fs::rename(&backup_dir, &parked)).is_err() {
            util::copy_dir(&backup_dir, &parked).inspect_err(|_| util::discard_dir(&parked))?;
            util::remove_dir_if_exists(&backup_dir)?;
        }

        // The version that is there goes aside, and among the backups once the
        // library has the other. Until then everything can go back.
        let current = self.mods.iter().find(|m| m.id == restored.id).cloned();
        let swap = || -> Result<Option<PathBuf>> {
            let aside = match &current {
                Some(current) => self.move_aside(&live_dir, Some(current), true)?,
                None => {
                    util::remove_dir_if_exists(&live_dir)?;
                    None
                }
            };
            if let Err(e) = util::patiently(|| fs::rename(&parked, &live_dir)) {
                if let Some(aside) = &aside {
                    self.move_back(aside, &live_dir);
                }
                return Err(Error::io("move into place", &live_dir, e));
            }
            Ok(aside)
        };
        let aside = match swap() {
            Ok(aside) => aside,
            Err(e) => {
                util::put_back(&parked, &backup_dir);
                return Err(e);
            }
        };

        self.forget_index(&restored.id);
        match self.mods.iter_mut().find(|m| m.id == restored.id) {
            Some(slot) => *slot = restored.clone(),
            None => self.mods.push(restored.clone()),
        }
        if let Err(e) = self.save_library() {
            util::put_back(&live_dir, &backup_dir);
            if let Some(aside) = &aside {
                self.move_back(aside, &live_dir);
            }
            return Err(e);
        }
        util::discard_file(live_dir.join(MOD_RECORD));
        if let Some(aside) = &aside {
            self.clear_replaced(aside);
        }
        if current.is_none() {
            for profile in &mut self.profiles.profiles {
                profile.set_enabled(&restored.id, false);
            }
            self.save_profiles()?;
        }
        log::info!("restored backup {backup_id} of \"{}\"", restored.name);
        // A page has one entry: a version that comes back beside the entry
        // of its page (it was an entry of its own before 0.49.0) joins it.
        self.merge_page_of(&restored.id)
    }

    pub fn delete_mod_backup(&mut self, backup_id: &str) -> Result<()> {
        let path = self.mod_backup_path(backup_id)?;
        delete_kept(&path)?;
        if let Some(parent) = path.parent() {
            util::remove_if_empty(parent);
        }
        Ok(())
    }

    // -- addons snapshots ----------------------------------------------------

    /// Copies everything DCMM-relevant in the addons folder (all `pak*.vpk`
    /// files and the deploy manifest) into a new snapshot, and what is in the
    /// further folders of more than 99 VPKs.
    pub fn create_snapshot(&mut self, label: &str) -> Result<Snapshot> {
        self.take_snapshot(label, false, None)
    }

    /// The snapshot before mods are updated, if the settings ask for one and
    /// there is something in the addons folder.
    pub fn snapshot_before_update(&mut self, names: &[String]) -> Result<Option<Snapshot>> {
        let wanted = match self.settings.auto_snapshot {
            AutoSnapshot::Never => false,
            AutoSnapshot::Several => names.len() > 1,
            AutoSnapshot::Always => !names.is_empty(),
        };
        if !wanted {
            return Ok(None);
        }
        self.snapshot_before(&match names {
            [one] => format!("Before updating {one}"),
            more => format!("Before updating {} mods", more.len()),
        })
    }

    /// An automatic snapshot, if there is anything in the addons folder.
    pub fn snapshot_before(&mut self, label: &str) -> Result<Option<Snapshot>> {
        if !self.game().is_ok_and(|g| g.addon_folders().iter().any(|f| snapshot_candidates(f).iter().any(|n| n != MANIFEST_NAME))) {
            return Ok(None);
        }
        self.take_snapshot(label, true, None).map(Some)
    }

    /// The file in DCMM's storage that a file in the addons folder was made
    /// from, if the mod still has the version that was deployed. A snapshot
    /// can be a link to it even when the game is on another drive, and then
    /// takes up no space until the mod changes.
    fn stored_twin(&self, manifest: &deploy::Manifest, addons: &Path, name: &str) -> Option<PathBuf> {
        let deployed = manifest.units.iter().find(|u| u.files.iter().any(|f| f == name))?;
        let place = deployed.files.iter().position(|f| f == name)?;
        let unit = self
            .mods
            .iter()
            .find(|m| m.id == deployed.mod_id)?
            .units
            .iter()
            .find(|u| u.file == deployed.src_file)?;
        let dir = self.paths.mod_dir(&deployed.mod_id);
        let main = fs::metadata(dir.join(&unit.file)).ok()?;
        if (main.len(), util::mtime_millis(&main)) != (deployed.src_size, deployed.src_mtime) {
            return None;
        }
        let stored = dir.join(if place == 0 { &unit.file } else { unit.chunks.get(place - 1)? });
        let size = |p: &Path| fs::metadata(p).map(|m| m.len()).ok();
        (size(&stored)? == size(&addons.join(name))?).then_some(stored)
    }

    /// `restoring` is the snapshot that takes the place of what is there. It
    /// stays, however old it is.
    fn take_snapshot(&mut self, label: &str, auto: bool, restoring: Option<&str>) -> Result<Snapshot> {
        self.files_ready()?;
        let folders = self.game()?.addon_folders();
        let created_at = util::now_unix();
        let label: String = label.trim().chars().take(if auto { 80 } else { 40 }).collect();
        let slug: String = label
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { '-' })
            .collect::<String>()
            .trim_matches('-')
            .to_string();
        let mut id = util::timestamp_for_filename(created_at);
        if !slug.is_empty() {
            id = format!("{id}_{slug}");
        }
        let mut dir = self.snapshots_dir().join(&id);
        let mut n = 1;
        while dir.exists() {
            n += 1;
            dir = self.snapshots_dir().join(format!("{id}-{n}"));
        }
        let id = dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or(id);
        fs::create_dir_all(&dir).ctx("create folder", &dir)?;

        let (mut files, mut taken_out) = (Vec::new(), Vec::new());
        let mut size = 0;
        let mut copy = || -> Result<()> {
            for (n, folder) in folders.iter().enumerate() {
                let names = snapshot_candidates(folder);
                if names.is_empty() {
                    continue;
                }
                let manifest = deploy::load_manifest(folder);
                // What is in a further folder lies in one of the same name.
                let (into, prefix) = match folder.file_name().filter(|_| n > 0) {
                    Some(name) => (dir.join(name), format!("{}/", name.to_string_lossy())),
                    None => (dir.clone(), String::new()),
                };
                fs::create_dir_all(&into).ctx("create folder", &into)?;
                if restoring.is_some() {
                    taken_out.extend(not_made_by_dcmm(folder).iter().map(|name| format!("{prefix}{name}")));
                }
                for name in names {
                    let source = self.stored_twin(&manifest, folder, &name).unwrap_or_else(|| folder.join(&name));
                    util::link_or_copy(&source, &into.join(&name), true)?;
                    // The size is what the mods take up; the small manifest
                    // that travels with them is not counted.
                    if name != MANIFEST_NAME {
                        size += fs::metadata(&source).map(|m| m.len()).unwrap_or(0);
                    }
                    files.push(format!("{prefix}{name}"));
                }
            }
            Ok(())
        };
        if let Err(e) = copy() {
            util::discard_dir(&dir);
            return Err(e);
        }
        let snapshot = Snapshot {
            id,
            label,
            created_at,
            profile: self.profiles.active().name.clone(),
            files,
            size,
            auto,
            taken_out,
        };
        util::write_json(&dir.join(SNAPSHOT_RECORD), &snapshot)?;
        log::info!(
            "created addons snapshot {} ({} VPK file(s), {})",
            snapshot.id,
            snapshot.vpk_count(),
            util::human_size(snapshot.size)
        );
        self.prune_snapshots(&folders, &[&snapshot.id, restoring.unwrap_or_default()]);
        Ok(snapshot)
    }

    /// Deletes the oldest snapshots beyond the number that is kept. The
    /// player's own and the automatic ones are counted apart, so neither
    /// pushes the other out. `folders` are the game's.
    fn prune_snapshots(&self, folders: &[PathBuf], stay: &[&str]) {
        let keep = self.settings.max_snapshots as usize;
        let mut all = self.list_snapshots();
        for auto in [false, true] {
            let old: Vec<Snapshot> = all.iter().filter(|s| s.auto == auto).skip(keep).filter(|s| !stay.contains(&s.id.as_str())).cloned().collect();
            for old in old {
                if let Some(file) = self.nowhere_else(&old, &all, folders) {
                    log::info!("the old snapshot {} stays: {file} in it is not from DCMM, and is nowhere else", old.id);
                    continue;
                }
                match delete_kept(&self.snapshots_dir().join(&old.id)) {
                    Ok(()) => {
                        log::info!("removed the old snapshot {}", old.id);
                        all.retain(|s| s.id != old.id);
                    }
                    Err(e) => log::warn!("could not remove the old snapshot {}: {e}", old.id),
                }
            }
        }
    }

    /// A file that restoring a snapshot took out of the game's folder, if `one`
    /// has the only one there is: it is not back in that folder, not a mod in the
    /// library, and in none of the other snapshots.
    fn nowhere_else(&self, one: &Snapshot, all: &[Snapshot], folders: &[PathBuf]) -> Option<String> {
        if one.taken_out.is_empty() {
            return None;
        }
        let of = |s: &Snapshot| self.snapshots_dir().join(&s.id);
        let mut places: Vec<PathBuf> = all.iter().filter(|s| s.id != one.id).flat_map(|s| s.files.iter().map(|f| of(s).join(f))).collect();
        places.extend(folders.iter().flat_map(|f| snapshot_candidates(f).into_iter().map(|name| f.join(name))));
        for m in &self.mods {
            let dir = self.paths.mod_dir(&m.id);
            places.extend(m.units.iter().flat_map(|u| std::iter::once(&u.file).chain(&u.chunks)).map(|file| dir.join(file)));
        }
        let mine = of(one);
        one.taken_out.iter().find(|file| mine.join(file).is_file() && !places.iter().any(|p| util::same_content(&mine.join(file), p))).cloned()
    }

    /// At start: takes away the halves of snapshots that were cut off, and of
    /// records. The record is written last, so what has none was never finished.
    pub(crate) fn tidy_snapshots(&self) {
        for dir in util::entries(&self.snapshots_dir()).iter().map(fs::DirEntry::path).filter(|dir| dir.is_dir()) {
            if dir.join(SNAPSHOT_RECORD).exists() {
                util::tidy_temp_files(&dir);
                continue;
            }
            match util::remove_dir_if_exists(&dir) {
                Ok(()) => log::info!("removed {}, a snapshot that was cut off", dir.display()),
                Err(e) => log::warn!("{e}"),
            }
        }
    }

    /// The newest first.
    pub fn list_snapshots(&self) -> Vec<Snapshot> {
        let record = |e: &fs::DirEntry| util::read_json::<Snapshot>(&e.path().join(SNAPSHOT_RECORD));
        // The time in a record is in whole seconds. When it was written says more.
        let written = |s: &Snapshot| fs::metadata(self.snapshots_dir().join(&s.id).join(SNAPSHOT_RECORD)).map_or(0, |m| util::mtime_millis(&m));
        let mut out: Vec<(i64, Snapshot)> = util::entries(&self.snapshots_dir())
            .iter()
            .filter_map(|e| record(e).inspect_err(|e| log::warn!("a snapshot is not listed: {e}")).ok().flatten())
            .map(|s| (written(&s), self.with_taken_out(s)))
            .collect();
        out.sort_by(|(a_time, a), (b_time, b)| (b.created_at, b_time, &b.id).cmp(&(a.created_at, a_time, &a.id)));
        out.into_iter().map(|(_, s)| s).collect()
    }

    /// Snapshots from before 1.1.2 do not say which files a restored one took
    /// out of the game's folder. DCMM's list of its own files, which each
    /// snapshot has, tells it as well.
    fn with_taken_out(&self, mut s: Snapshot) -> Snapshot {
        if s.auto && s.taken_out.is_empty() && s.label.starts_with(BEFORE_RESTORING) {
            let dir = self.snapshots_dir().join(&s.id);
            let folders: BTreeSet<&str> = s.files.iter().map(|f| f.rsplit_once('/').map_or("", |(folder, _)| folder)).collect();
            s.taken_out = folders
                .into_iter()
                .flat_map(|folder| {
                    let prefix = if folder.is_empty() { String::new() } else { format!("{folder}/") };
                    not_made_by_dcmm(&dir.join(folder)).into_iter().map(move |name| format!("{prefix}{name}"))
                })
                .collect();
        }
        s
    }

    fn snapshot_path(&self, id: &str) -> Result<PathBuf> {
        let path = self.snapshots_dir().join(safe_segment(id)?);
        if !path.join(SNAPSHOT_RECORD).is_file() {
            return Err(Error::invalid(format!("snapshot {id} no longer exists")));
        }
        Ok(path)
    }

    /// Replaces the contents of the addons folder with a snapshot. Other files
    /// in the folder (anything that is not `pak*.vpk`) are left alone. If it
    /// holds VPKs that DCMM did not put there, a snapshot of what is there now
    /// is taken first: they may be nowhere else.
    pub fn restore_snapshot(&mut self, id: &str) -> Result<Snapshot> {
        let dir = self.snapshot_path(id)?;
        let mut snapshot: Snapshot = util::read_json_strict(&dir.join(SNAPSHOT_RECORD))?;
        let game = self.game()?;
        let folders = game.addon_folders();
        // Where each file goes: known before anything is taken away.
        let mut wanted = Vec::new();
        for file in &snapshot.files {
            let (folder, name) = match file.split_once('/') {
                Some((folder, name)) => {
                    let known = folders.iter().skip(1).find(|f| f.file_name().is_some_and(|n| n == folder));
                    (known.ok_or_else(|| Error::invalid(format!("the snapshot has a folder DCMM does not know: {folder}")))?, name)
                }
                None => (&folders[0], file.as_str()),
            };
            wanted.push((dir.join(file), folder, safe_segment(name)?));
        }
        whole(wanted.iter().map(|(source, ..)| source.clone()))?;
        let stamp = |p: &Path| fs::metadata(p).ok().map(|m| (m.len(), util::mtime_millis(&m)));
        let kept_as = |folder: &PathBuf, name: &str| wanted.iter().position(|(source, f, n)| *f == folder && *n == name && stamp(source) == stamp(&folder.join(name)));
        let others: Vec<Option<usize>> = folders.iter().flat_map(|f| not_made_by_dcmm(f).into_iter().map(move |name| (f, name))).map(|(f, name)| kept_as(f, &name)).collect();
        if others.contains(&None) {
            let label = if snapshot.auto || snapshot.label.is_empty() { format!("{BEFORE_RESTORING} a snapshot") } else { format!("{BEFORE_RESTORING} \"{}\"", snapshot.label) };
            self.take_snapshot(&label, true, Some(id))?;
        } else {
            // This one has them, and is the only one that does until they are back.
            let taken_out: Vec<String> = others.iter().flatten().map(|n| snapshot.files[*n].clone()).filter(|file| !snapshot.taken_out.contains(file)).collect();
            if !taken_out.is_empty() {
                snapshot.taken_out.extend(taken_out);
                util::write_json(&dir.join(SNAPSHOT_RECORD), &snapshot)?;
            }
        }
        fs::create_dir_all(&folders[0]).ctx("create folder", &folders[0])?;
        for folder in &folders {
            for name in snapshot_candidates(folder) {
                util::remove_file_if_exists(&folder.join(name))?;
            }
        }
        for (source, folder, name) in wanted {
            fs::create_dir_all(folder).ctx("create folder", folder)?;
            deploy::place(folder, &source, name, true)?;
        }
        for folder in folders.iter().skip(1) {
            util::remove_if_empty(folder);
        }
        gameinfo::follow_folders(&game, &self.gameinfo_backup_dir())?;
        log::info!(
            "restored addons snapshot {id} ({} VPK file(s))",
            snapshot.vpk_count()
        );
        Ok(snapshot)
    }

    pub fn delete_snapshot(&mut self, id: &str) -> Result<()> {
        delete_kept(&self.snapshot_path(id)?)
    }
}

/// Deletes a snapshot or a kept version of a mod. The record goes first: what
/// has none is not listed, so nothing that looks whole and is not stays when
/// the PC goes off in the middle.
fn delete_kept(folder: &Path) -> Result<()> {
    forget_kept(folder)?;
    util::remove_dir_if_exists(folder)
}

pub(crate) fn forget_kept(folder: &Path) -> Result<()> {
    [SNAPSHOT_RECORD, MOD_RECORD].iter().try_for_each(|record| util::remove_file_if_exists(&folder.join(record)))
}

/// Nothing is changed for something that is not all there.
fn whole(mut files: impl Iterator<Item = PathBuf>) -> Result<()> {
    match files.find(|f| !f.is_file()) {
        Some(gone) => Err(Error::invalid(format!("It is not whole any more, so nothing was changed: {} is missing.", gone.display()))),
        None => Ok(()),
    }
}

/// The VPKs in an addons folder, or in the copy of one, that DCMM did not make.
fn not_made_by_dcmm(folder: &Path) -> Vec<String> {
    let manifest = deploy::load_manifest(folder);
    let mut out = deploy::unmanaged_files(folder, &manifest);
    let parts: Vec<String> = out.iter().filter_map(|name| deploy::slot_of(name)).flat_map(|slot| deploy::unmanaged_chunks(folder, &manifest, slot)).collect();
    out.extend(parts);
    out
}

/// Files in the addons folder that belong in a snapshot.
fn snapshot_candidates(addons: &Path) -> Vec<String> {
    let mut out: Vec<String> = util::entries(addons)
        .into_iter()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| name == MANIFEST_NAME || deploy::slot_of(name).is_some() || is_chunk_name(&name.to_ascii_lowercase()))
        .collect();
    out.sort();
    out
}

/// `pakNN_NNN.vpk`
fn is_chunk_name(lower: &str) -> bool {
    lower
        .strip_prefix("pak")
        .and_then(|r| r.strip_suffix(".vpk"))
        .and_then(|r| r.split_once('_'))
        .is_some_and(|(slot, chunk)| {
            slot.len() == 2
                && chunk.len() == 3
                && slot.chars().chain(chunk.chars()).all(|c| c.is_ascii_digit())
        })
}

/// Keeps the `keep` newest sub-folders (by modification time, then name) and
/// deletes the rest.
fn prune_dirs(parent: &Path, keep: usize) {
    let mut dirs: Vec<(i64, PathBuf)> = util::entries(parent)
        .into_iter()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .map(|p| {
            let modified = fs::metadata(&p)
                .map(|m| util::mtime_millis(&m))
                .unwrap_or(0);
            (modified, p)
        })
        .collect();
    dirs.sort();
    while dirs.len() > keep.max(1) {
        let (_, oldest) = dirs.remove(0);
        match delete_kept(&oldest) {
            Ok(()) => log::info!("pruned old backup {}", oldest.display()),
            Err(e) => log::warn!("could not prune {}: {e}", oldest.display()),
        }
    }
}
