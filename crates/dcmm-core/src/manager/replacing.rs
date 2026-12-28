//! Putting new files in the place of a mod's old ones, so that a mod is never
//! without files: not when Windows holds one of them, and not when DCMM is
//! ended or the PC goes off in the middle.

use super::*;
use crate::backup::MOD_RECORD;

/// Folders beside the mods' that are no mod: a new version while it is put
/// together, the files it takes the place of, and a kept version on its way
/// back.
pub(crate) const STAGING: &str = ".staging-";
const REPLACED: &str = ".replaced-";
pub(crate) const RESTORING: &str = ".restoring-";
/// The mod as the library had it, beside files that are not to be kept.
const WAS: &str = "was.json";

impl Manager {
    /// Moves a mod's folder out of the way, if there is one. `was` is the mod
    /// as the library has it. With `keep` its files go among the backups later.
    pub(crate) fn move_aside(&self, folder: &Path, was: Option<&InstalledMod>, keep: bool) -> Result<Option<PathBuf>> {
        if !folder.exists() {
            return Ok(None);
        }
        let name = folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let aside = folder.with_file_name(format!("{REPLACED}{name}"));
        util::remove_dir_if_exists(&aside)?;
        util::patiently(|| fs::rename(folder, &aside)).map_err(|e| match e.raw_os_error() {
            // Windows says "access denied" for a folder with an open file in it.
            Some(5) if cfg!(windows) => Error::invalid(format!(
                "Windows does not let DCMM change {}: a program has a file in it open. Close Deadlock, and folders of DCMM you have open, then try again.",
                folder.display()
            )),
            _ => Error::io("move aside", folder, e),
        })?;
        if let Some(old) = was {
            match util::write_json(&aside.join(if keep { MOD_RECORD } else { WAS }), old) {
                Err(e) if keep => {
                    self.move_back(&aside, folder);
                    return Err(e);
                }
                Err(e) => log::warn!("{e}"),
                Ok(()) => {}
            }
        }
        Ok(Some(aside))
    }

    pub(crate) fn move_back(&self, aside: &Path, folder: &Path) {
        if let Err(e) = util::patiently(|| fs::rename(aside, folder)) {
            log::error!("{} could not go back to its place: {e}; DCMM tries again at its next start", aside.display());
            return;
        }
        for record in [MOD_RECORD, WAS] {
            util::discard_file(folder.join(record));
        }
    }

    /// The new files are in the library: the old ones become a backup, or go.
    pub(crate) fn clear_replaced(&self, aside: &Path) {
        let cleared = match util::read_json::<InstalledMod>(&aside.join(MOD_RECORD)) {
            Ok(Some(old)) => self.archive_mod_dir(&old, aside),
            Ok(None) => util::remove_dir_if_exists(aside),
            Err(e) => {
                log::warn!("the files that were replaced are not kept: {e}");
                util::remove_dir_if_exists(aside)
            }
        };
        if let Err(e) = cleared {
            log::warn!("the files that were replaced are still in {}: {e}; DCMM tries again at its next start", aside.display());
        }
    }

    /// What an install, an update or a restore that was cut off left behind.
    /// A mod gets back the files the library knows; half a version goes.
    pub(super) fn tidy_mods_dir(&self) {
        for path in util::entries(&self.paths.mods_dir()).into_iter().map(|f| f.path()) {
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            if name.starts_with(REPLACED) || name.starts_with(RESTORING) {
                util::tidy_temp_files(&path);
            }
            if let Some(folder) = name.strip_prefix(REPLACED) {
                let live = path.with_file_name(folder);
                if !live.exists() && self.damaged.is_empty() && !self.mods.iter().any(|m| self.paths.mod_dir(&m.id) == live) {
                    log::info!("{folder} was removed: the files that were still in use go now");
                    util::discard_dir(&path);
                    continue;
                }
                // Which of the two does the library speak of? The record
                // says so. Without one, the names and sizes of the files.
                let was = [MOD_RECORD, WAS].iter().find_map(|record| {
                    util::read_json::<InstalledMod>(&path.join(record)).unwrap_or_else(|e| {
                        log::warn!("{e}");
                        None
                    })
                });
                let is_known = was.is_some_and(|was| self.mods.contains(&was));
                let bytes = |file: PathBuf| fs::metadata(file).ok().filter(|m| m.is_file()).map(|m| m.len());
                let fits = |dir: &Path| {
                    let whole = |u: &VpkUnit| std::iter::once(&u.file).chain(&u.chunks).map(|f| bytes(dir.join(f))).sum::<Option<u64>>() == Some(u.size);
                    self.mods.iter().find(|m| self.paths.mod_dir(&m.id) == live).is_some_and(|m| m.units.iter().all(whole))
                };
                if !live.exists() || is_known || (!fits(&live) && fits(&path)) {
                    log::warn!("an update of {folder} was cut off: its files before that are back");
                    if let Err(e) = util::remove_dir_if_exists(&live) {
                        log::error!("{e}");
                        continue;
                    }
                    self.move_back(&path, &live);
                } else {
                    self.clear_replaced(&path);
                }
            } else if name.starts_with(RESTORING) {
                match util::read_json::<InstalledMod>(&path.join(MOD_RECORD)) {
                    Ok(Some(m)) => match self.archive_mod_dir(&m, &path) {
                        Ok(()) => log::warn!("putting back a kept version of \"{}\" was cut off: it is among the backups again", m.name),
                        Err(e) => log::error!("{} could not go back among the backups: {e}", path.display()),
                    },
                    _ => log::warn!("{} is left from a restore that was cut off; nothing says which mod it is", path.display()),
                }
            } else if name.starts_with(STAGING) {
                match util::remove_dir_if_exists(&path) {
                    Ok(()) => log::info!("removed {name}, left from an install that was cut off"),
                    Err(e) => log::warn!("{e}"),
                }
            }
        }
    }
}
