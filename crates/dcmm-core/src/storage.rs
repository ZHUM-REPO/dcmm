//! The big files DCMM keeps (mods, backups, unfinished downloads): how much
//! space they take, and moving them to another folder or drive.
//!
//! ```text
//! <folder the player picks>/DCMM files/
//!   dcmm-files.json    marks the folder as DCMM's (see paths::FILES_MARKER)
//!   mods/  backups/  downloads/
//! ```
//!
//! On the same drive the folders are renamed. To another drive, and when a
//! program holds a folder, every file is copied and compared by size first,
//! then the setting changes, and only then the old files are deleted:
//! whatever goes wrong before that leaves everything where it was. What a move
//! has done is written down ([`Moving`]), so the next start can take it back
//! when the PC goes off in the middle. Files that are hard links to each other
//! (a snapshot and the mod it was taken from) stay links.

use crate::error::{Error, IoContext, Result};
use crate::manager::Manager;
use crate::paths::{AppPaths, FILES_MARKER};
use crate::util;
use serde::{Deserialize, Serialize};
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::hash::{Hash, Hasher};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The folder DCMM makes inside the one the player picks.
pub const FOLDER: &str = "DCMM files";
/// What moves.
const PARTS: [&str; 3] = ["mods", "backups", "downloads"];
/// In the new folder while files are copied into it, and nothing else is in
/// it: what an interrupted move left there can be deleted.
const MOVING: &str = "dcmm-moving.json";
const BUFFER: usize = 1 << 20;

/// Space taken by one kind of files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    pub kind: String,
    pub bytes: u64,
    pub files: usize,
}

/// Where the big files are.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Place {
    pub folder: String,
    /// DCMM's own data folder.
    pub standard: bool,
    /// The folder is there (its drive is connected).
    pub ready: bool,
}

/// How far a move is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub done: u64,
    pub total: u64,
    pub file: String,
}

/// How a move ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Moved {
    pub folder: String,
    pub bytes: u64,
    /// The files went to another drive.
    pub copied: bool,
    /// Old files that could not be deleted yet; DCMM tries again when it
    /// starts the next time.
    pub left_behind: bool,
}

#[derive(Debug, Serialize, Deserialize)]
struct Marker {
    note: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct Cleanup {
    folder: PathBuf,
}

/// What is being moved from where to where. It is written down before the
/// first folder is touched.
#[derive(Debug, Serialize, Deserialize)]
struct Moving {
    from: PathBuf,
    to: PathBuf,
    /// These were renamed, or may have been: what of them is in the new
    /// folder is nowhere else. Of the others there are only copies.
    renamed: Vec<String>,
    /// All of it is in the new folder, and the setting says so.
    done: bool,
}

/// How the parts got to the new folder.
enum Carried {
    Renamed,
    Copied(u64),
    /// The player pressed Cancel.
    Stopped,
}

/// A number that is the same for two names of one file on the disk (hard
/// links) and differs for different files.
fn identity(path: &Path) -> Option<u64> {
    let handle = same_file::Handle::from_path(path).ok()?;
    let mut hasher = DefaultHasher::new();
    handle.hash(&mut hasher);
    Some(hasher.finish())
}

/// Every file below `dir`, as paths relative to it, in a fixed order.
fn files_below(dir: &Path) -> Result<Vec<PathBuf>> {
    fn walk(base: &Path, below: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
        let dir = base.join(below);
        for entry in fs::read_dir(&dir).ctx("list", &dir)? {
            let entry = entry.ctx("list", &dir)?;
            let path = below.join(entry.file_name());
            let kind = entry.file_type().ctx("inspect", entry.path())?;
            if kind.is_dir() {
                walk(base, &path, out)?;
            } else if kind.is_file() {
                out.push(path);
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    if dir.is_dir() {
        walk(dir, Path::new(""), &mut out)?;
    }
    out.sort();
    Ok(out)
}

/// Adds up what is below `dir`. A file that was counted before under another
/// name takes up no space of its own.
fn count(kind: &str, dir: &Path, seen: &mut HashSet<u64>) -> Usage {
    let mut usage = Usage { kind: kind.to_string(), bytes: 0, files: 0 };
    for file in files_below(dir).unwrap_or_default() {
        let path = dir.join(file);
        let Ok(meta) = fs::metadata(&path) else { continue };
        usage.files += 1;
        if identity(&path).is_none_or(|id| seen.insert(id)) {
            usage.bytes += meta.len();
        }
    }
    usage
}

/// What takes up space in DCMM's folders. `more` names folders outside them
/// (logs, the web view's cache).
pub fn usage(paths: &AppPaths, more: &[(&str, PathBuf)]) -> Vec<Usage> {
    let mut seen = HashSet::new();
    let backups = paths.backups_dir();
    let mut out = Vec::new();
    if paths.files_ready() {
        for (kind, dir) in [
            ("mods", paths.mods_dir()),
            ("versions", backups.join("mods")),
            ("snapshots", backups.join("snapshots")),
            ("downloads", paths.downloads_dir()),
        ] {
            out.push(count(kind, &dir, &mut seen));
        }
    }
    out.push(count("cache", &paths.cache_dir(), &mut seen));
    for (kind, dir) in more {
        let part = count(kind, dir, &mut seen);
        match out.iter_mut().find(|u| u.kind == *kind) {
            Some(same) => {
                same.bytes += part.bytes;
                same.files += part.files;
            }
            None => out.push(part),
        }
    }
    out
}

/// Deletes everything in a folder and keeps the folder. Returns how many
/// entries went; what is in use stays and is logged.
pub fn empty_folder(dir: &Path) -> usize {
    let mut gone = 0;
    for entry in util::entries(dir) {
        let path = entry.path();
        let result = if path.is_dir() { util::remove_dir_if_exists(&path) } else { util::remove_file_if_exists(&path) };
        match result {
            Ok(()) => gone += 1,
            Err(e) => log::warn!("could not delete {}: {e}", path.display()),
        }
    }
    gone
}

fn is_empty_dir(dir: &Path) -> bool {
    // quiet: one that cannot be read is not called empty.
    fs::read_dir(dir).is_ok_and(|mut r| r.next().is_none())
}

/// Whether files can be renamed from one folder into the other (they are on
/// the same drive).
fn same_drive(from: &Path, to: &Path) -> bool {
    let name = format!("{}{}", util::PROBE, util::new_id("p"));
    let (a, b) = (from.join(&name), to.join(&name));
    // quiet: whether it works is the question here.
    let ok = fs::write(&a, b"").is_ok() && fs::rename(&a, &b).is_ok();
    util::discard_file(&a);
    util::discard_file(&b);
    ok
}

/// Copies one file in pieces, keeping its modification time: the deploy
/// manifest recognizes a mod's version by size and time.
pub(crate) fn copy_file(from: &Path, to: &Path, report: &mut dyn FnMut(u64) -> bool) -> Result<bool> {
    let mut source = fs::File::open(from).ctx("open", from)?;
    let meta = source.metadata().ctx("inspect", from)?;
    let mut target = fs::File::create(to).ctx("create", to)?;
    let mut buffer = vec![0u8; BUFFER];
    let mut written = 0u64;
    loop {
        let n = source.read(&mut buffer).ctx("read", from)?;
        if n == 0 {
            break;
        }
        target.write_all(&buffer[..n]).ctx("write", to)?;
        written += n as u64;
        if !report(n as u64) {
            return Ok(false);
        }
    }
    target.sync_all().ctx("write", to)?;
    if let Ok(modified) = meta.modified() {
        if let Err(e) = target.set_modified(modified) {
            log::warn!("could not keep the time of {}: {e}", to.display());
        }
    }
    if written != meta.len() {
        return Err(Error::invalid(format!("{} changed while it was copied", from.display())));
    }
    Ok(true)
}

/// Copies the parts from one folder to the other. `Ok(None)`: stopped by the
/// player. Otherwise the number of bytes copied.
fn copy_parts(from: &Path, to: &Path, progress: &mut dyn FnMut(Progress) -> bool) -> Result<Option<u64>> {
    let mut files: Vec<(PathBuf, u64, Option<u64>)> = Vec::new();
    let mut seen = HashSet::new();
    let mut total = 0;
    for part in PARTS {
        for below in files_below(&from.join(part))? {
            let path = Path::new(part).join(below);
            let full = from.join(&path);
            let size = fs::metadata(&full).ctx("inspect", &full)?.len();
            let id = identity(&full);
            if id.is_none_or(|id| seen.insert(id)) {
                total += size;
            }
            files.push((path, size, id));
        }
    }
    let mut done = 0;
    let mut first_name: HashMap<u64, PathBuf> = HashMap::new();
    if !progress(Progress { done, total, file: String::new() }) {
        return Ok(None);
    }
    for (path, size, id) in files {
        let target = to.join(&path);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).ctx("create folder", parent)?;
        }
        if let Some(copied) = id.and_then(|id| first_name.get(&id)) {
            // Another name of a file that is there already.
            util::link_or_copy(copied, &target, true)?;
            continue;
        }
        let name = path.display().to_string();
        let mut report = |n: u64| {
            done += n;
            progress(Progress { done, total, file: name.clone() })
        };
        if !copy_file(&from.join(&path), &target, &mut report)? {
            return Ok(None);
        }
        let there = fs::metadata(&target).ctx("inspect", &target)?.len();
        if there != size {
            return Err(Error::invalid(format!("{} did not arrive complete", target.display())));
        }
        if let Some(id) = id {
            first_name.insert(id, target);
        }
    }
    Ok(Some(done))
}

/// Renames the parts, up to the first that cannot be renamed.
fn rename_parts(from: &Path, to: &Path) -> Result<()> {
    for part in PARTS {
        let (a, b) = (from.join(part), to.join(part));
        if !a.is_dir() {
            continue;
        }
        if is_empty_dir(&b) {
            util::remove_if_empty(&b);
        }
        util::patiently(|| fs::rename(&a, &b)).map_err(|e| Error::io("move", &a, e))?;
    }
    Ok(())
}

/// Renames something that has to get back to its place. A folder that has just
/// been moved is often looked through by a virus scanner, for some seconds.
fn rename_back(from: &Path, to: &Path) -> Result<()> {
    const PAUSE: Duration = Duration::from_millis(if cfg!(test) { 1 } else { 500 });
    for _ in 0..10 {
        // quiet: the last try says what is wrong.
        if util::patiently(|| fs::rename(from, to)).is_ok() {
            return Ok(());
        }
        std::thread::sleep(PAUSE);
    }
    fs::rename(from, to).map_err(|e| Error::io("move back", from, e))
}

/// Moves what is in `away` back to `home`, where new files may be by now. They
/// stay, and so does the old one of the same name where it is.
fn give_back(away: &Path, home: &Path) -> Result<()> {
    if is_empty_dir(home) {
        util::remove_if_empty(home);
    }
    if !home.exists() {
        return rename_back(away, home);
    }
    let inside: Vec<fs::DirEntry> = fs::read_dir(away).and_then(Iterator::collect).ctx("list", away)?;
    for entry in inside {
        let (path, place) = (entry.path(), home.join(entry.file_name()));
        if place.exists() {
            log::warn!("{} stays there: {} is another one", path.display(), place.display());
        } else {
            rename_back(&path, &place)?;
        }
    }
    util::remove_if_empty(away);
    Ok(())
}

impl Moving {
    fn write(&self, record: &Path) -> Result<()> {
        util::write_json(record, self)
    }

    /// Brings the parts into the new folder. What a program holds cannot be
    /// renamed, but nearly always be copied.
    fn carry(&mut self, record: &Path, progress: &mut dyn FnMut(Progress) -> bool) -> Result<Carried> {
        fs::create_dir_all(&self.to).ctx("create folder", &self.to)?;
        if same_drive(&self.from, &self.to) {
            self.renamed = PARTS.map(String::from).to_vec();
            self.write(record)?;
            match rename_parts(&self.from, &self.to) {
                Ok(()) => return Ok(Carried::Renamed),
                Err(e) => log::warn!("renaming the folders did not work ({e}); the rest is copied instead"),
            }
            let (from, to) = (&self.from, &self.to);
            self.renamed.retain(|part| to.join(part).is_dir() && !from.join(part).exists());
        }
        self.write(record)?;
        if self.renamed.is_empty() {
            util::write_json(&self.to.join(MOVING), &Marker::new())?;
        }
        Ok(copy_parts(&self.from, &self.to, progress)?.map_or(Carried::Stopped, Carried::Copied))
    }

    /// Takes the move back: what was renamed gets its place again, copies are
    /// deleted. False: something could not go back yet, and is where it is.
    fn take_back(&self) -> bool {
        let mut whole = true;
        for part in PARTS {
            let (home, away) = (self.from.join(part), self.to.join(part));
            if !away.is_dir() {
                continue;
            }
            if !self.renamed.iter().any(|renamed| renamed == part) {
                if let Err(e) = util::remove_dir_if_exists(&away) {
                    log::warn!("could not delete a copied folder: {e}");
                }
            } else if let Err(e) = give_back(&away, &home) {
                log::error!("{} is not back in its place: {e}", home.display());
                whole = false;
            }
        }
        if whole {
            leave(&self.to);
        }
        whole
    }
}

impl Marker {
    fn new() -> Self {
        Marker { note: "Deadlock Custom Mod Manager keeps its mods in this folder. Move it in DCMM: Settings > Storage.".into() }
    }
}

/// Deletes the parts in a folder DCMM no longer uses, and the folder itself
/// if nothing else is in it. `false`: something is left.
fn delete_parts(folder: &Path, keep_folder: bool) -> bool {
    let mut clean = true;
    for part in PARTS {
        if let Err(e) = util::remove_dir_if_exists(&folder.join(part)) {
            log::warn!("could not delete the old {part} folder yet: {e}");
            clean = false;
        }
    }
    if clean && !keep_folder {
        util::discard_dir(folder.join("tmp"));
        leave(folder);
    }
    clean
}

/// Takes DCMM's marks out of a folder it does not use (any more), and the
/// folder itself if nothing else is in it.
fn leave(folder: &Path) {
    util::discard_file(folder.join(MOVING));
    util::discard_file(folder.join(FILES_MARKER));
    util::tidy_temp_files(folder);
    util::remove_if_empty(folder);
}

/// The folder the files would go to when the player picks `picked`, or why
/// they cannot go there. Creates nothing.
pub fn target_for(paths: &AppPaths, game: Option<&Path>, picked: &Path) -> Result<PathBuf> {
    if !picked.is_absolute() || !picked.is_dir() {
        return Err(Error::invalid(format!("{} is not a folder", picked.display())));
    }
    let picked = util::real_path(picked);
    let target = if picked.file_name().is_some_and(|n| n == FOLDER) { picked } else { picked.join(FOLDER) };
    let files = util::real_path(paths.files());
    if target == files {
        return Err(Error::invalid("the files are in this folder already"));
    }
    if PARTS.iter().any(|part| target.starts_with(files.join(part))) {
        return Err(Error::invalid("choose a folder outside the one the files are in now"));
    }
    if game.is_some_and(|g| target.starts_with(util::real_path(g))) {
        return Err(Error::invalid(
            "choose a folder outside Deadlock's own: Steam can clean that one up, for example when the game is removed",
        ));
    }
    if target.exists() && !reusable(&target) {
        return Err(Error::invalid(format!("{} has other files in it already", target.display())));
    }
    Ok(target)
}

/// Nothing in the folder would be lost: it is empty, has only empty parts, or
/// holds what an interrupted move copied there.
fn reusable(folder: &Path) -> bool {
    let interrupted = folder.join(MOVING).is_file();
    // quiet: one that cannot be read is not used.
    fs::read_dir(folder).is_ok_and(|read| {
        read.flatten().all(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            name == FILES_MARKER || name == MOVING || (PARTS.contains(&name.as_str()) || name == "tmp") && (interrupted || is_empty_dir(&entry.path()))
        })
    })
}

/// Whether two paths are one folder. Windows starts DCMM with the path as it
/// was written somewhere, in capitals or not.
fn same_folder(a: &Path, b: &Path) -> bool {
    a == b || util::real_path(a) == util::real_path(b)
}

/// At start: a move that was cut off is taken back. If it had got to its end,
/// only the files in the former folder are left to delete.
pub(crate) fn finish_move(paths: &AppPaths) {
    if !paths.files_ready() {
        // The drive is not connected. That waits, too.
        return;
    }
    let record = paths.moving_file();
    let read = util::read_json::<Moving>(&record).inspect_err(|e| log::warn!("whether a move of the mod files was cut off is not known: {e}"));
    let Ok(Some(moving)) = read else { return };
    if same_folder(paths.files(), &moving.to) {
        log::info!("the mod files are in {}; the former ones in {} are deleted", moving.to.display(), moving.from.display());
        if let Err(e) = util::write_json(&paths.cleanup_file(), &Cleanup { folder: moving.from }) {
            log::warn!("the former files stay for now: {e}");
            return;
        }
    } else if same_folder(paths.files(), &moving.from) && !moving.done {
        log::warn!("moving the mod files to {} was cut off: everything goes back", moving.to.display());
        if !moving.take_back() {
            log::error!("DCMM tries it again at its next start");
            return;
        }
    } else {
        log::warn!("a move from {} to {} was cut off, but the mod files are in {} now: nothing is changed", moving.from.display(), moving.to.display(), paths.files().display());
    }
    util::discard_file(&record);
}

/// At start: deletes old files an earlier move could not delete.
pub(crate) fn finish_cleanup(paths: &AppPaths) {
    let record = paths.cleanup_file();
    let left = util::read_json::<Cleanup>(&record).inspect_err(|e| log::warn!("what a move of the mod files left behind is not known: {e}"));
    let Ok(Some(cleanup)) = left else { return };
    if same_folder(&cleanup.folder, paths.files()) {
        // Moved back in the meantime: these files are in use again.
        util::discard_file(&record);
        return;
    }
    if !cleanup.folder.exists() || delete_parts(&cleanup.folder, same_folder(&cleanup.folder, paths.root())) {
        log::info!("deleted the files that were left in {} after a move", cleanup.folder.display());
        util::discard_file(&record);
    }
}

impl Manager {
    pub fn files_place(&self) -> Place {
        Place {
            folder: self.paths.files().display().to_string(),
            standard: self.paths.files_at_home(),
            ready: self.paths.files_ready(),
        }
    }

    /// Fails when the folder with the mod files cannot be reached. Changes
    /// that would treat every mod as missing check it first.
    pub(crate) fn files_ready(&self) -> Result<()> {
        if self.paths.files_ready() {
            return Ok(());
        }
        Err(Error::invalid(format!(
            "DCMM cannot reach {}, where your mods are kept. Connect that drive, or say where the folder is now in Settings > Storage.",
            self.paths.files().display()
        )))
    }

    fn save_files_folder(&mut self, folder: Option<&Path>) -> Result<()> {
        self.settings.files_folder = folder.map(|f| f.display().to_string());
        self.save_settings()?;
        self.paths.set_files(folder);
        log::info!("mods, backups and downloads are kept in {}", self.paths.files().display());
        Ok(())
    }

    /// Moves mods, backups and unfinished downloads into a folder of DCMM's
    /// inside `picked`, or back into the data folder with `None`. `progress`
    /// is told about copied bytes and returns `false` to stop.
    pub fn move_files(&mut self, picked: Option<&Path>, progress: &mut dyn FnMut(Progress) -> bool) -> Result<Option<Moved>> {
        self.files_ready()?;
        if self.paths.moving_file().exists() {
            return Err(Error::invalid("An earlier move of the files did not get to its end. Close DCMM and open it again first: it puts everything back when it starts."));
        }
        let from = self.paths.files().to_path_buf();
        let to = match picked {
            Some(picked) => {
                let game = self.game().ok().map(|g| g.root().to_path_buf());
                target_for(&self.paths, game.as_deref(), picked)?
            }
            None if self.paths.files_at_home() => return Err(Error::invalid("the files are in this folder already")),
            None => self.paths.root().to_path_buf(),
        };
        let home = to == self.paths.root();
        if home {
            finish_cleanup(&self.paths);
            if !PARTS.iter().all(|part| !to.join(part).exists() || is_empty_dir(&to.join(part))) {
                return Err(Error::invalid(format!("{} has other mod files in it already", to.display())));
            }
        }
        log::info!("moving the mod files from {} to {}", from.display(), to.display());
        util::discard_dir(self.paths.tmp_dir());
        if to.join(MOVING).is_file() {
            // Copies that an interrupted move left.
            for part in PARTS {
                util::remove_dir_if_exists(&to.join(part))?;
            }
        }

        let record = self.paths.moving_file();
        let mut moving = Moving { from: from.clone(), to: to.clone(), renamed: Vec::new(), done: false };
        moving.write(&record)?;
        let carried = moving.carry(&record, progress).and_then(|carried| {
            if !matches!(carried, Carried::Stopped) {
                if !home {
                    util::write_json(&to.join(FILES_MARKER), &Marker::new())?;
                }
                self.save_files_folder((!home).then_some(to.as_path()))?;
            }
            Ok(carried)
        });
        let bytes = match carried {
            Ok(Carried::Renamed) => None,
            Ok(Carried::Copied(bytes)) => Some(bytes),
            stopped => {
                log::info!("the move is taken back: {}", stopped.as_ref().err().map_or("stopped by the player".into(), Error::to_string));
                if !moving.take_back() {
                    return Err(Error::invalid(format!(
                        "The files could not be moved, and another program does not let go of those in {}. Close programs that look into that folder, then close DCMM and open it again: it puts them back when it starts.",
                        to.display()
                    )));
                }
                util::discard_file(&record);
                return stopped.map(|_| None);
            }
        };
        moving.done = true;
        if let Err(e) = moving.write(&record) {
            log::warn!("{e}");
        }
        util::discard_file(to.join(MOVING));
        for dir in [self.paths.mods_dir(), self.paths.backups_dir()] {
            fs::create_dir_all(&dir).ctx("create folder", &dir)?;
        }
        let clean = delete_parts(&from, from == self.paths.root());
        if !clean {
            util::write_json(&self.paths.cleanup_file(), &Cleanup { folder: from })?;
        }
        util::discard_file(&record);
        Ok(Some(Moved { folder: to.display().to_string(), bytes: bytes.unwrap_or(0), copied: bytes.is_some(), left_behind: !clean }))
    }

    /// The folder was moved or its drive has another letter now: uses the one
    /// in (or named by) `picked`, which must carry DCMM's marker.
    pub fn find_files(&mut self, picked: &Path) -> Result<Place> {
        let picked = util::real_path(picked);
        let folder = [picked.clone(), picked.join(FOLDER)]
            .into_iter()
            .find(|f| f.join(FILES_MARKER).is_file())
            .ok_or_else(|| Error::invalid(format!("there are no mod files of DCMM in {} (it would hold a folder named \"{FOLDER}\")", picked.display())))?;
        self.save_files_folder(Some(&folder))?;
        Ok(self.files_place())
    }

    /// Gives up a folder that cannot be reached and goes on in the data
    /// folder. The library stays; its mods have to be downloaded again.
    pub fn forget_files(&mut self) -> Result<Place> {
        if self.paths.files_ready() {
            return Err(Error::invalid("the folder can be reached; move the files instead"));
        }
        self.save_files_folder(None)?;
        for dir in [self.paths.mods_dir(), self.paths.backups_dir()] {
            fs::create_dir_all(&dir).ctx("create folder", &dir)?;
        }
        Ok(self.files_place())
    }

    /// Places every file of the active profile into the game folder again,
    /// from scratch. After a move to the game's drive that turns copies into
    /// links; it also repairs a folder that no longer matches.
    pub fn redeploy(&mut self) -> Result<crate::deploy::DeployReport> {
        self.files_ready()?;
        let game = self.game()?;
        let removed = crate::deploy::undeploy_all(&game.addon_folders())?;
        log::info!("placing the mods again from scratch ({removed} file set(s) taken out first)");
        self.deploy()
    }

    /// Deletes the previous versions of every mod, or every snapshot.
    pub fn delete_backups(&mut self, snapshots: bool) -> Result<usize> {
        self.files_ready()?;
        let folder = self.paths.backups_dir().join(if snapshots { "snapshots" } else { "mods" });
        // The records of all of them first: see `backup::delete_kept`.
        for entry in util::entries(&folder) {
            let kept = if snapshots { vec![entry] } else { util::entries(&entry.path()) };
            for dir in kept {
                if let Err(e) = crate::backup::forget_kept(&dir.path()) {
                    log::warn!("{e}");
                }
            }
        }
        let gone = empty_folder(&folder);
        log::info!("deleted {gone} {}", if snapshots { "snapshot(s)" } else { "mod(s)' previous versions" });
        Ok(gone)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ModMeta;
    use crate::testutil::{build_vpk, fake_game};

    struct World {
        dir: tempfile::TempDir,
        manager: Manager,
    }

    impl World {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let game = fake_game(&dir.path().join("steam"));
            let mut manager = Manager::open(dir.path().join("data")).unwrap();
            let settings = crate::model::Settings { game_path: Some(game.root().display().to_string()), ..Default::default() };
            manager.update_settings(settings).unwrap();
            let mut world = World { dir, manager };
            for name in ["One", "Two"] {
                let file = world.dir.path().join(format!("{name}.vpk"));
                fs::write(&file, build_vpk(&[("a.txt", name.as_bytes())])).unwrap();
                world.manager.install(&file, ModMeta { name: name.to_string(), ..Default::default() }, None).unwrap();
            }
            world.manager.deploy().unwrap();
            world.manager.create_snapshot("mine").unwrap();
            world
        }

        fn folder(&self, name: &str) -> PathBuf {
            let folder = self.dir.path().join(name);
            fs::create_dir_all(&folder).unwrap();
            util::real_path(&folder)
        }

        /// Every file below the folder with the mod files, by its path.
        fn listing(&self) -> Vec<(PathBuf, u64)> {
            let base = self.manager.paths().files().to_path_buf();
            ["mods", "backups"]
                .iter()
                .flat_map(|part| files_below(&base.join(part)).unwrap().into_iter().map(move |f| Path::new(part).join(f)))
                .map(|f| (f.clone(), fs::metadata(base.join(&f)).unwrap().len()))
                .collect()
        }

        fn reopen(&mut self) {
            self.manager = Manager::open(self.dir.path().join("data")).unwrap();
        }
    }

    #[test]
    fn files_move_to_another_folder_and_back() {
        let mut w = World::new();
        let before = w.listing();
        assert!(before.len() >= 6, "{before:?}");
        let target = w.folder("other drive");
        let moved = w.manager.move_files(Some(&target), &mut |_| true).unwrap().unwrap();
        assert_eq!(moved.folder, target.join(FOLDER).display().to_string());
        assert!(!moved.copied && !moved.left_behind, "one drive: renamed");
        assert_eq!(w.listing(), before);
        let data = w.dir.path().join("data");
        assert!(!data.join("mods").exists() && !data.join("backups").exists());
        let place = w.manager.files_place();
        assert!(!place.standard && place.ready);
        assert!(w.manager.deploy_status().unwrap().in_sync, "nothing has to be placed again");
        // Another start finds them, and new mods go there.
        w.reopen();
        assert!(w.manager.missing_files().is_empty());
        let file = w.dir.path().join("Three.vpk");
        fs::write(&file, build_vpk(&[("b.txt", b"3")])).unwrap();
        let three = w.manager.install(&file, ModMeta::default(), None).unwrap();
        assert!(target.join(FOLDER).join("mods").join(&three.id).is_dir());
        assert!(!data.join("mods").exists());
        // The interface cannot change the folder by saving settings.
        let settings = crate::model::Settings { files_folder: Some("/nowhere".into()), ..w.manager.settings().clone() };
        w.manager.update_settings(settings).unwrap();
        assert!(w.manager.files_place().ready);

        assert!(w.manager.move_files(Some(&target), &mut |_| true).is_err(), "they are there already");
        let back = w.manager.move_files(None, &mut |_| true).unwrap().unwrap();
        assert_eq!(back.folder, data.display().to_string());
        assert!(w.manager.files_place().standard && !target.join(FOLDER).exists(), "the empty folder goes");
        assert!(w.manager.move_files(None, &mut |_| true).is_err());
        w.reopen();
        assert_eq!(w.manager.mods().len(), 3);
        assert!(w.manager.missing_files().is_empty());
    }

    #[test]
    fn copying_keeps_links_sizes_and_times_and_can_be_stopped() {
        let w = World::new();
        let from = w.manager.paths().files().to_path_buf();
        let to = w.folder("copy");
        let mut last = Progress { done: 0, total: 0, file: String::new() };
        let bytes = copy_parts(&from, &to, &mut |p| {
            assert!(p.done >= last.done && p.done <= p.total);
            last = p;
            true
        })
        .unwrap()
        .unwrap();
        assert_eq!((last.done, last.total), (bytes, bytes));
        let list = |base: &Path| -> Vec<(PathBuf, u64, i64)> {
            PARTS
                .iter()
                .flat_map(|part| files_below(&base.join(part)).unwrap().into_iter().map(move |f| Path::new(part).join(f)))
                .map(|f| {
                    let meta = fs::metadata(base.join(&f)).unwrap();
                    (f, meta.len(), util::mtime_millis(&meta))
                })
                .collect()
        };
        assert_eq!(list(&from), list(&to));
        // A snapshot's files are links to the mods' files, before and after.
        let sizes = |base: &Path| {
            let mut paths = AppPaths::new(w.dir.path().join("elsewhere"));
            fs::write(base.join(FILES_MARKER), "{}").unwrap();
            paths.set_files(Some(base));
            usage(&paths, &[])
        };
        let (a, b) = (sizes(&from), sizes(&to));
        assert_eq!(a, b);
        let of = |kind: &str| a.iter().find(|u| u.kind == kind).unwrap().clone();
        assert!(of("mods").bytes > 0);
        assert_eq!(of("snapshots").files, 4, "two VPKs, the manifest and the record");
        let own: u64 = list(&to).iter().filter(|(f, ..)| f.starts_with("backups/snapshots") && f.extension().is_none_or(|e| e != "vpk")).map(|f| f.1).sum();
        assert_eq!(of("snapshots").bytes, own, "the VPKs are not counted twice: {a:?}");

        let stopped = w.folder("stopped");
        let mut calls = 0;
        let result = copy_parts(&from, &stopped, &mut |_| {
            calls += 1;
            calls < 3
        });
        assert_eq!(result.unwrap(), None);
    }

    /// The files on their way to a new folder.
    fn moving(w: &World, renamed: &[&str]) -> Moving {
        let to = w.folder("new").join(FOLDER);
        fs::create_dir_all(&to).unwrap();
        Moving { from: w.manager.paths().files().to_path_buf(), to, renamed: renamed.iter().map(|p| p.to_string()).collect(), done: false }
    }

    #[test]
    fn a_folder_that_cannot_be_renamed_is_copied_and_all_of_it_can_go_back() {
        let w = World::new();
        let (before, record) = (w.listing(), w.manager.paths().moving_file());
        for stop in [false, true] {
            let mut m = moving(&w, &[]);
            // No folder takes the place of one with something in it.
            fs::create_dir_all(m.to.join("backups/in the way")).unwrap();
            let mut calls = 0;
            let carried = m.carry(&record, &mut |_| {
                calls += 1;
                !stop || calls < 3
            });
            assert!(matches!((carried.unwrap(), stop), (Carried::Copied(1..), false) | (Carried::Stopped, true)));
            assert_eq!(m.renamed, ["mods"], "the mods are nowhere else now");
            assert_eq!(util::read_json::<Moving>(&record).unwrap().unwrap().renamed, m.renamed);
            assert!(!m.from.join("mods").exists() && m.to.join("mods").is_dir() && !m.to.join(MOVING).exists());
            assert!(m.take_back());
            assert_eq!(w.listing(), before);
            assert!(!m.to.exists());
        }
    }

    #[test]
    fn a_move_that_was_cut_off_is_taken_back_at_the_next_start() {
        let mut w = World::new();
        let (before, record) = (w.listing(), w.manager.paths().moving_file());
        // The PC went off after the first folder was renamed, and DCMM was
        // started with another spelling of its folder then.
        let m = moving(&w, &PARTS);
        Moving { from: w.dir.path().join("data/store/.."), to: m.to.clone(), renamed: m.renamed.clone(), done: false }.write(&record).unwrap();
        fs::rename(m.from.join("mods"), m.to.join("mods")).unwrap();
        assert!(w.manager.move_files(Some(&w.folder("another")), &mut |_| true).unwrap_err().to_string().contains("did not get to its end"));
        w.reopen();
        assert_eq!(w.listing(), before);
        assert!(!m.to.exists() && !record.exists() && w.manager.missing_files().is_empty());
        // While it was copied: what is there is a copy.
        let m = moving(&w, &[]);
        m.write(&record).unwrap();
        fs::create_dir_all(m.to.join("mods/half")).unwrap();
        fs::write(m.to.join("mods/half/x.vpk"), "half").unwrap();
        fs::write(m.to.join(MOVING), "{}").unwrap();
        w.reopen();
        assert_eq!(w.listing(), before);
        assert!(!m.to.exists() && !record.exists());
        // Another mod was added before the others are back.
        let m = moving(&w, &PARTS);
        m.write(&record).unwrap();
        fs::rename(m.from.join("mods"), m.to.join("mods")).unwrap();
        fs::create_dir_all(m.from.join("mods/added")).unwrap();
        fs::write(m.from.join("mods/added/x.vpk"), "added").unwrap();
        w.reopen();
        assert_eq!(w.listing().len(), before.len() + 1);
        assert!(!m.to.exists() && w.manager.missing_files().is_empty());
    }

    #[test]
    fn a_move_is_brought_to_its_end_when_the_setting_was_saved() {
        let mut w = World::new();
        let (before, record) = (w.listing(), w.manager.paths().moving_file());
        let target = w.folder("new");
        w.manager.move_files(Some(&target), &mut |_| true).unwrap().unwrap();
        assert!(!record.exists());
        let data = w.dir.path().join("data");
        fs::create_dir_all(data.join("mods/old")).unwrap();
        fs::write(data.join("mods/old/x.vpk"), "x").unwrap();
        Moving { from: util::real_path(&data), to: w.manager.paths().files().to_path_buf(), renamed: Vec::new(), done: true }.write(&record).unwrap();
        w.reopen();
        assert_eq!(w.listing(), before);
        assert!(!data.join("mods").exists() && !record.exists());
        // The settings were lost after that: nothing is deleted on a guess.
        Moving { from: util::real_path(&data), to: target.join(FOLDER), renamed: Vec::new(), done: true }.write(&record).unwrap();
        let mut paths = AppPaths::new(&data);
        paths.set_files(None);
        finish_move(&paths);
        assert!(target.join(FOLDER).join("mods").is_dir() && !record.exists());
    }

    #[test]
    fn what_cannot_go_back_yet_stays_where_it_is() {
        let w = World::new();
        let (before, record) = (w.listing(), w.manager.paths().moving_file());
        let m = moving(&w, &PARTS);
        m.write(&record).unwrap();
        fs::rename(m.from.join("mods"), m.to.join("mods")).unwrap();
        // Something is in the way that is no folder.
        fs::write(m.from.join("mods"), "").unwrap();
        finish_move(w.manager.paths());
        assert!(record.exists() && !files_below(&m.to.join("mods")).unwrap().is_empty());
        fs::remove_file(m.from.join("mods")).unwrap();
        finish_move(w.manager.paths());
        assert_eq!(w.listing(), before);
        assert!(!record.exists() && !m.to.exists());
        // A drive that is not connected says nothing about it.
        m.write(&record).unwrap();
        let mut paths = w.manager.paths().clone();
        paths.set_files(Some(&w.dir.path().join("away")));
        finish_move(&paths);
        assert!(record.exists());
    }

    #[test]
    fn a_folder_is_checked_before_anything_moves() {
        let mut w = World::new();
        let game = w.manager.game().unwrap().root().to_path_buf();
        let paths = w.manager.paths().clone();
        let check = |folder: &Path| target_for(&paths, Some(&game), folder).map_err(|e| e.to_string());
        assert!(check(Path::new("relative")).is_err());
        assert!(check(&w.dir.path().join("missing")).is_err());
        assert!(check(&game).unwrap_err().contains("Steam can clean"));
        assert!(check(&paths.mods_dir()).unwrap_err().contains("outside the one"));
        let used = w.folder("used");
        fs::create_dir_all(used.join(FOLDER)).unwrap();
        assert_eq!(check(&used).unwrap(), used.join(FOLDER), "an empty folder is fine");
        assert_eq!(check(&used.join(FOLDER)).unwrap(), used.join(FOLDER), "picking it itself, too");
        fs::write(used.join(FOLDER).join("holiday.jpg"), "x").unwrap();
        assert!(check(&used).unwrap_err().contains("other files"));
        assert!(w.manager.move_files(Some(&used), &mut |_| true).is_err());
        assert!(w.manager.files_place().standard);
        assert!(used.join(FOLDER).join("holiday.jpg").is_file());
        // What an interrupted move left does not count as other files.
        let half = w.folder("half");
        fs::create_dir_all(half.join(FOLDER).join("mods/x")).unwrap();
        fs::write(half.join(FOLDER).join("mods/x/y.vpk"), "half").unwrap();
        assert!(check(&half).is_err());
        fs::write(half.join(FOLDER).join(MOVING), "{}").unwrap();
        assert!(check(&half).is_ok());
    }

    #[test]
    fn a_missing_drive_changes_nothing_until_it_is_back() {
        let mut w = World::new();
        let target = w.folder("usb");
        w.manager.move_files(Some(&target), &mut |_| true).unwrap().unwrap();
        let deployed = files_below(&w.manager.game().unwrap().addons()).unwrap();
        let away = w.dir.path().join("away");
        fs::rename(&target, &away).unwrap();

        w.reopen();
        let place = w.manager.files_place();
        assert!(!place.ready && !place.standard);
        assert!(!target.exists(), "no folder is made in its place");
        assert_eq!(w.manager.mods().len(), 2);
        assert!(w.manager.missing_files().is_empty());
        assert!(w.manager.deploy_status().unwrap().in_sync);
        for error in [
            w.manager.deploy().map(|_| ()),
            w.manager.create_snapshot("x").map(|_| ()),
            w.manager.move_files(None, &mut |_| true).map(|_| ()),
            {
                let id = w.manager.mods()[0].id.clone();
                w.manager.remove_mod(&id)
            },
            w.manager.install(&w.dir.path().join("One.vpk"), ModMeta::default(), None).map(|_| ()),
        ] {
            assert!(error.unwrap_err().to_string().contains("cannot reach"));
        }
        assert_eq!(files_below(&w.manager.game().unwrap().addons()).unwrap(), deployed, "the game keeps its mods");

        // The drive has another letter now.
        assert!(w.manager.find_files(w.dir.path()).is_err());
        assert!(w.manager.find_files(&away).unwrap().ready);
        assert!(w.manager.missing_files().is_empty());
        assert!(w.manager.deploy_status().unwrap().in_sync);
        assert!(w.manager.forget_files().is_err(), "it can be reached");

        // Or it is gone for good.
        fs::remove_dir_all(&away).unwrap();
        w.reopen();
        assert!(w.manager.forget_files().unwrap().standard);
        assert_eq!(w.manager.missing_files().len(), 2, "the mods stay listed, to be downloaded again");
    }

    #[test]
    fn old_files_that_could_not_be_deleted_go_at_the_next_start() {
        let mut w = World::new();
        let target = w.folder("new");
        w.manager.move_files(Some(&target), &mut |_| true).unwrap().unwrap();
        let data = w.dir.path().join("data");
        fs::create_dir_all(data.join("mods/old")).unwrap();
        fs::write(data.join("mods/old/x.vpk"), "x").unwrap();
        util::write_json(&w.manager.paths().cleanup_file(), &Cleanup { folder: data.clone() }).unwrap();
        w.reopen();
        assert!(!data.join("mods").exists() && !w.manager.paths().cleanup_file().exists());
        assert!(data.join("settings.json").is_file() && w.manager.missing_files().is_empty());
    }

    #[test]
    fn redeploying_places_every_file_again() {
        let mut w = World::new();
        let addons = w.manager.game().unwrap().addons();
        let before = files_below(&addons).unwrap();
        fs::write(addons.join("pak01_dir.vpk"), "damaged, same size?").unwrap();
        w.manager.redeploy().unwrap();
        assert_eq!(files_below(&addons).unwrap(), before);
        assert!(w.manager.deploy_status().unwrap().in_sync);
        assert_eq!(w.manager.delete_backups(true).unwrap(), 1);
        assert!(w.manager.list_snapshots().is_empty());
    }
}
