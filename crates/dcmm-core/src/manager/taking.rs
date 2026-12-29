//! Taking over the VPKs that somebody, or another mod manager, put into the
//! game's folder: they become mods of the library, and the game goes on
//! loading them from where they are.
//!
//! Big mods on a slow drive take a while. So the files are brought in a step
//! that needs nothing of the library ([`Taking::bring`]): others can use it
//! meanwhile, and DCMM can say how far it is.

use super::*;

/// A VPK of the game's folder on its way into the library.
#[derive(Debug, Clone)]
pub struct Taking {
    /// Its name there, such as `pak03_dir.vpk`.
    pub name: String,
    /// Its size, with the numbered files that go with it.
    pub size: u64,
    /// Its files there with their size and time, the one with the list first.
    files: Vec<(PathBuf, u64, i64)>,
    /// A folder of its own, where they wait until the library takes them.
    dir: PathBuf,
    /// Files that go by two names are fine (the setting for the game's folder).
    link: bool,
}

/// A file's size and time.
fn mark_of(path: &Path) -> Result<(u64, i64)> {
    let meta = fs::metadata(path).ctx("inspect", path)?;
    Ok((meta.len(), util::mtime_millis(&meta)))
}

impl Taking {
    /// Brings the files to where the library takes them from: a second name for
    /// each on the same drive, which costs nothing, or else a copy. `said`
    /// hears how many bytes are there.
    pub fn bring(&self, said: &mut dyn FnMut(u64)) -> Result<()> {
        fs::create_dir_all(&self.dir).ctx("create folder", &self.dir)?;
        let mut there = 0;
        for (from, size, _) in &self.files {
            let to = self.dir.join(from.file_name().unwrap_or_default());
            // quiet: without a second name it is copied.
            if self.link && fs::hard_link(from, &to).is_ok() {
                there += size;
                said(there);
                continue;
            }
            let mut more = |bytes: u64| {
                there += bytes;
                said(there);
                true
            };
            crate::storage::copy_file(from, &to, &mut more)?;
        }
        Ok(())
    }

    /// Lets go of what was brought.
    pub fn done(&self) {
        util::discard_dir(&self.dir);
    }
}

impl Manager {
    /// What it takes to take over these VPKs of the game's folder.
    pub fn taking(&mut self, names: &[String]) -> Result<Vec<Taking>> {
        let addons = self.game()?.addons();
        self.files_ready()?;
        let manifest = deploy::load_manifest(&addons);
        let unmanaged = deploy::unmanaged_files(&addons, &manifest);
        let one = |name: &String| {
            if !unmanaged.contains(name) {
                return Err(Error::invalid(format!("{name} is not an unmanaged VPK in the addons folder")));
            }
            let chunks = deploy::unmanaged_chunks(&addons, &manifest, deploy::slot_of(name).unwrap_or(0));
            let files = std::iter::once(name)
                .chain(&chunks)
                .map(|file| {
                    let path = addons.join(file);
                    mark_of(&path).map(|(size, time)| (path, size, time))
                })
                .collect::<Result<Vec<_>>>()?;
            Ok(Taking {
                name: name.clone(),
                size: files.iter().map(|f| f.1).sum(),
                files,
                dir: self.paths.tmp_dir().join(util::new_id("taking")),
                link: self.settings.deploy_method == DeployMethod::Auto,
            })
        };
        names.iter().map(one).collect()
    }

    /// Makes a mod of a VPK whose files were brought. The one in the game's
    /// folder stays there, as the file of that mod, and it gets the place in
    /// the load order that the game gave it. What is wrong with it is told
    /// after its first look ([`Manager::first_look`]).
    pub fn take_over(&mut self, one: &Taking) -> Result<InstalledMod> {
        let addons = self.game()?.addons();
        for (file, size, time) in &one.files {
            // quiet: it is gone, then.
            if mark_of(file).ok() != Some((*size, *time)) {
                return Err(Error::invalid(format!("{} was changed or taken away while DCMM read it. Try it again", one.name)));
            }
        }
        let slot = deploy::slot_of(&one.name).unwrap_or(0);
        let meta = ModMeta {
            name: format!("Imported pak{slot:02}"),
            source: Some(ModSource::Local { original_path: addons.join(&one.name).display().to_string() }),
            ..ModMeta::default()
        };
        let installed = self.install_from(InstallFrom::Ready(&one.dir.join(&one.name)), meta, None, None, true)?;
        if let Err(e) = self.keep_in_place(&addons, one, &installed) {
            // Both the mod and the file nobody knows would be in the game: it is one or the other.
            log::warn!("{} stays what it was: {e}", one.name);
            self.remove_mod(&installed.id)?;
            return Err(e);
        }
        self.unseen.insert(installed.id.clone());
        self.order_as_in_game(&addons, &installed.id)?;
        log::info!("took over {} from the addons folder as mod \"{}\" ({})", one.name, installed.name, installed.id);
        Ok(installed)
    }

    /// The files in the game's folder become those of the mod that was made of
    /// them. Where DCMM would name them in another way they go, and the next
    /// "Apply" brings the mod's.
    fn keep_in_place(&self, addons: &Path, one: &Taking, installed: &InstalledMod) -> Result<()> {
        let names: Vec<String> = one.files.iter().map(|(path, ..)| path.file_name().unwrap_or_default().to_string_lossy().into_owned()).collect();
        let dir = self.paths.mod_dir(&installed.id);
        let unit = installed.units.first().map(|unit| DesiredUnit {
            mod_id: installed.id.clone(),
            unit: 0,
            dir_file: dir.join(&unit.file),
            chunk_files: unit.chunks.iter().map(|c| dir.join(c)).collect(),
        });
        if let Some(unit) = unit {
            if deploy::adopt(addons, &self.profiles.active().name, &unit, names)? {
                return Ok(());
            }
        }
        for (file, ..) in &one.files {
            util::remove_file_if_exists(file)?;
        }
        Ok(())
    }

    /// Puts a mod that was taken over where the game had it in the load order:
    /// before those with a higher number.
    fn order_as_in_game(&mut self, addons: &Path, id: &str) -> Result<()> {
        let manifest = deploy::load_manifest(addons);
        let slot_of = |id: &str| manifest.units.iter().filter(|u| u.mod_id == id).map(|u| u.slot).min();
        let Some(slot) = slot_of(id) else { return Ok(()) };
        let entries = &mut self.profiles.active_mut().entries;
        let Some(from) = entries.iter().position(|e| e.mod_id == id) else { return Ok(()) };
        let entry = entries.remove(from);
        let behind = entries.iter().position(|e| slot_of(&e.mod_id).is_some_and(|other| other > slot));
        // With none behind it, it comes after the last one the game has.
        let last = || entries.iter().rposition(|e| slot_of(&e.mod_id).is_some()).map_or(0, |i| i + 1);
        let at = behind.unwrap_or_else(last);
        entries.insert(at, entry);
        self.save_profiles()
    }

    /// All of it in one go.
    #[cfg(test)]
    pub(crate) fn import_unmanaged(&mut self, names: &[String]) -> Result<Vec<InstalledMod>> {
        let mut taken = Vec::new();
        for one in self.taking(names)? {
            one.bring(&mut |_| ())?;
            taken.push(self.take_over(&one)?);
            one.done();
        }
        let ids: Vec<String> = taken.iter().map(|m| m.id.clone()).collect();
        if let Some(mut look) = self.first_look(&ids) {
            look.look(&mut |_| ());
            self.learn(look);
        }
        Ok(taken)
    }
}
