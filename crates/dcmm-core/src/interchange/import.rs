//! Reading a bundle, and taking its mods into the library.

use super::*;
use std::collections::VecDeque;

// -- reading a bundle -------------------------------------------------------

/// A bundle read for importing.
#[derive(Debug, Clone)]
pub struct Bundle {
    /// The folder the document's file paths are relative to.
    pub folder: PathBuf,
    /// The document, without the entries that could not be read.
    pub document: Document,
    /// What could not be read, and the producer's own warnings.
    pub notes: Vec<String>,
}

/// A file path from a bundle, if it stays inside the bundle's folder: no
/// absolute paths, drive letters, backslashes, `.` or `..`.
pub fn safe_path(folder: &Path, relative: &str) -> Option<PathBuf> {
    if relative.is_empty() || relative.starts_with('/') || relative.contains('\\') {
        return None;
    }
    let mut out = folder.to_path_buf();
    for part in relative.split('/') {
        if part.is_empty() || part == "." || part == ".." || part.contains(':') {
            return None;
        }
        out.push(part);
    }
    Some(out)
}

/// Reads a bundle from its folder or its `mod-interchange.json`. A document
/// of another format, or of a major version DCMM does not know, is refused;
/// otherwise an entry that cannot be read costs only itself, with a note, as
/// do file paths that would leave the bundle folder and profile entries that
/// name no mod. A bundle is outside input: nothing in it is trusted.
pub fn read_bundle(path: &Path) -> Result<Bundle> {
    let manifest = if path.is_dir() { path.join(MANIFEST) } else { path.to_path_buf() };
    let folder = manifest.parent().map(Path::to_path_buf).unwrap_or_default();
    let bytes = fs::read(&manifest).ctx("read", &manifest)?;
    let value: Value = serde_json::from_slice(&bytes)
        .map_err(|e| Error::invalid(format!("{} is not a JSON document: {e}", manifest.display())))?;
    match value.get("format").and_then(Value::as_str) {
        Some(FORMAT) => {}
        other => {
            return Err(Error::invalid(format!(
                "this is not a Mod Interchange document (its format is {})",
                other.map(|f| format!("\"{f}\"")).unwrap_or_else(|| "not given".into())
            )))
        }
    }
    let version = value.get("version").and_then(Value::as_u64).unwrap_or(0);
    if version != u64::from(VERSION) {
        return Err(Error::invalid(format!("this document is version {version}; DCMM reads version {VERSION}")));
    }
    let mut notes: Vec<String> = Vec::new();
    let list = |name: &str| value.get(name).and_then(Value::as_array).cloned().unwrap_or_default();

    let mut mods: Vec<IxMod> = Vec::new();
    for (index, entry) in list("mods").into_iter().enumerate() {
        let label = entry.get("name").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| format!("mod {}", index + 1));
        let mut m: IxMod = match serde_json::from_value(entry) {
            Ok(m) => m,
            Err(e) => {
                notes.push(format!("{label} could not be read and is left out: {e}"));
                continue;
            }
        };
        if mods.iter().any(|o| o.key == m.key) {
            notes.push(format!("{label}: its key {} is used twice; the second one is left out", m.key));
            continue;
        }
        if m.name.trim().is_empty() {
            m.name = fallback_name(&m);
        }
        let before = m.files.len();
        m.files.retain(|f| safe_path(&folder, &f.path).is_some());
        if m.files.len() < before {
            notes.push(format!("{label}: {} file path(s) pointed outside the bundle and were left out", before - m.files.len()));
        }
        mods.push(m);
    }
    let keys: BTreeSet<String> = mods.iter().map(|m| m.key.clone()).collect();
    let mut profiles: Vec<IxProfile> = Vec::new();
    for (index, entry) in list("profiles").into_iter().enumerate() {
        match serde_json::from_value::<IxProfile>(entry) {
            Ok(mut p) => {
                if p.name.trim().is_empty() {
                    p.name = p.key.clone();
                }
                if p.autoexec.as_ref().is_some_and(|lines| lines.iter().any(|l| !l.trim().is_empty())) {
                    notes.push(format!(
                        "Profile {} has console commands of its own: DCMM keeps one autoexec for every profile, so they are not imported (you can add them under Settings, Autoexec.cfg)",
                        p.name
                    ));
                }
                let before = p.mods.len();
                p.mods.retain(|e| keys.contains(&e.mod_key));
                if p.mods.len() < before {
                    notes.push(format!("profile {}: {} entr(ies) named no mod in the bundle and were left out", p.name, before - p.mods.len()));
                }
                profiles.push(p);
            }
            Err(e) => notes.push(format!("profile {} could not be read: {e}", index + 1)),
        }
    }
    let crosshairs: Vec<IxCrosshair> = list("crosshairs")
        .into_iter()
        .filter_map(|c| serde_json::from_value::<IxCrosshair>(c).map_err(|e| notes.push(format!("a crosshair could not be read: {e}"))).ok())
        .enumerate()
        .map(|(index, mut c)| {
            if c.name.trim().is_empty() {
                c.name = format!("Imported crosshair {}", index + 1);
            }
            c
        })
        .collect();
    let warnings: Vec<String> = list("warnings").into_iter().filter_map(|w| w.as_str().map(str::to_string)).collect();
    notes.extend(warnings.iter().map(|w| format!("From the exporting manager: {w}")));
    let contents: Vec<String> = list("contents").into_iter().filter_map(|c| c.as_str().map(str::to_string)).collect();
    let document = Document {
        format: FORMAT.into(),
        version: VERSION,
        created_at: value.get("createdAt").and_then(Value::as_str).map(str::to_string),
        source: value.get("source").cloned().and_then(|s| serde_json::from_value(s).ok()),
        contents,
        mods,
        profiles,
        crosshairs,
        warnings,
    };
    log::info!(
        "interchange: read {} with {} mod(s), {} profile(s), {} crosshair(s), {} note(s)",
        manifest.display(),
        document.mods.len(),
        document.profiles.len(),
        document.crosshairs.len(),
        notes.len()
    );
    notes.iter().for_each(|note| log::info!("interchange: {note}"));
    Ok(Bundle { folder, document, notes })
}

/// A name for a mod the document left unnamed: its source file's name.
fn fallback_name(m: &IxMod) -> String {
    let from_origin = match &m.origin {
        Origin::GameBanana { file_name: Some(f), .. } => Some(f.as_str()),
        _ => None,
    };
    from_origin
        .or_else(|| m.files.first().map(|f| f.name.as_str()))
        .map(|f| Path::new(f).file_stem().map_or_else(|| f.to_string(), |s| s.to_string_lossy().into_owned()))
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| m.key.clone())
}

// -- importing ----------------------------------------------------------------

/// Which bundle key became which library entry, and which bundle profile
/// went into which DCMM profile, so importing the same bundle again
/// duplicates nothing. Kept in DCMM's data folder.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Ledger {
    pub mods: BTreeMap<String, String>,
    pub profiles: BTreeMap<String, String>,
}

/// The ledger's file in DCMM's data folder.
pub(crate) fn ledger_path(manager: &Manager) -> PathBuf {
    manager.paths().root().join("interchange-ledger.json")
}

fn load_ledger(path: &Path) -> Ledger {
    util::read_json_or_new(path)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ImportStatus {
    /// Not in the library yet.
    New,
    /// Already in the library (imported before, the same GameBanana file, or
    /// DCMM's own export of this library).
    InLibrary,
    /// Some of its files are not in the bundle.
    Missing,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportMod {
    pub key: String,
    pub name: String,
    pub enabled: bool,
    /// "GameBanana" or "Local file".
    pub origin: String,
    pub link: Option<String>,
    pub hero: Option<String>,
    pub files: usize,
    pub size: u64,
    pub status: ImportStatus,
    /// Why it cannot be imported, or the library entry it is.
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportProfile {
    pub key: String,
    pub name: String,
    pub active: bool,
    pub mods: usize,
    /// The DCMM profile it goes into, or `None` for a new one.
    pub into: Option<String>,
}

/// What a bundle holds and what importing it would do.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportPreview {
    pub path: String,
    /// "deadlock-mod-manager 2.0.0, profile Default".
    pub source: Option<String>,
    pub mods: Vec<ImportMod>,
    pub profiles: Vec<ImportProfile>,
    pub crosshairs: usize,
    pub notes: Vec<String>,
}

/// The library entry a bundle mod already is, if any. `before` holds the
/// library's mods from before the import: only those count as the same
/// GameBanana submission, so two mods of one submission in a bundle (DCMM
/// before 0.49.0 kept each GameBanana file as an entry of its own) both come
/// in; the second joins the first's entry as another file.
fn existing_entry(manager: &Manager, ledger: &Ledger, m: &IxMod, before: &BTreeSet<String>) -> Option<String> {
    let mods = manager.mods();
    if let Some(id) = ledger.mods.get(&m.key).filter(|id| mods.iter().any(|x| &x.id == *id)) {
        return Some(id.clone());
    }
    if let Some(id) = m.extensions.get(MANAGER_ID).and_then(|e| e.get("modId")).and_then(Value::as_str) {
        if mods.iter().any(|x| x.id == id) {
            return Some(id.to_string());
        }
    }
    // A GameBanana file belongs to one submission, so the same file is the
    // same mod whatever the document says the submission is (installing it
    // would otherwise replace that entry).
    if let Origin::GameBanana { file_id: Some(file), .. } = &m.origin {
        if let Some(x) = mods.iter().find(|x| x.file_by_id(*file).is_some()) {
            return Some(x.id.clone());
        }
    }
    // The same GameBanana submission is the same mod, whichever file.
    if let Origin::GameBanana { submission_type, submission_id, .. } = &m.origin {
        let item: u64 = submission_id.parse().ok()?;
        return mods
            .iter()
            .filter(|x| before.contains(&x.id))
            .find(|x| match &x.source {
                ModSource::GameBanana { item_id, model, .. } => *item_id == item && model.eq_ignore_ascii_case(submission_type),
                _ => false,
            })
            .map(|x| x.id.clone());
    }
    None
}

/// What a bundle holds, mod by mod, and what importing it would do.
pub fn preview_import(manager: &Manager, bundle: &Bundle) -> ImportPreview {
    let ledger = load_ledger(&ledger_path(manager));
    let doc = &bundle.document;
    let mut mods: Vec<&IxMod> = doc.mods.iter().collect();
    mods.sort_by_key(|m| m.order);
    let names: BTreeMap<&str, &str> = manager.mods().iter().map(|m| (m.id.as_str(), m.name.as_str())).collect();
    let before: BTreeSet<String> = manager.mods().iter().map(|m| m.id.clone()).collect();
    let listed = mods
        .into_iter()
        .map(|m| {
            let missing = m.files.iter().filter(|f| !safe_path(&bundle.folder, &f.path).is_some_and(|p| p.is_file())).count();
            let existing = existing_entry(manager, &ledger, m, &before);
            let (status, reason) = match (&existing, missing) {
                (Some(id), _) => (ImportStatus::InLibrary, Some(format!("In your library as \"{}\"", names.get(id.as_str()).unwrap_or(&id.as_str())))),
                (None, 0) if m.files.is_empty() => (ImportStatus::Missing, Some("It has no files in the bundle".to_string())),
                (None, 0) => (ImportStatus::New, None),
                (None, 1) => (ImportStatus::Missing, Some("1 of its files is not in the bundle".to_string())),
                (None, n) => (ImportStatus::Missing, Some(format!("{n} of its files are not in the bundle"))),
            };
            ImportMod {
                key: m.key.clone(),
                name: m.name.clone(),
                enabled: m.enabled,
                origin: match m.origin {
                    Origin::GameBanana { .. } => "GameBanana",
                    Origin::Local { .. } => "Local file",
                    Origin::Other => "Other source",
                }
                .to_string(),
                link: m.link.clone(),
                hero: m.hero.clone(),
                files: m.files.len(),
                size: m.files.iter().filter_map(|f| f.size).sum(),
                status,
                reason,
            }
        })
        .collect();
    let profiles = doc
        .profiles
        .iter()
        .map(|p| ImportProfile {
            key: p.key.clone(),
            name: p.name.clone(),
            active: p.active,
            mods: p.mods.len(),
            into: target_profile(manager, &ledger, p).map(|id| {
                manager.profiles().profiles.iter().find(|x| x.id == id).map(|x| x.name.clone()).unwrap_or(id)
            }),
        })
        .collect();
    let source = doc.source.as_ref().map(|s| {
        let mut text = s.manager.clone();
        if let Some(v) = &s.manager_version {
            text.push_str(&format!(" {v}"));
        }
        if let Some(p) = &s.profile_name {
            text.push_str(&format!(", profile {p}"));
        }
        text
    });
    ImportPreview {
        path: bundle.folder.display().to_string(),
        source,
        mods: listed,
        profiles,
        crosshairs: doc.crosshairs.len(),
        notes: bundle.notes.clone(),
    }
}

/// The DCMM profile a bundle profile goes into: the one it went into last
/// time, else one of the same name.
fn target_profile(manager: &Manager, ledger: &Ledger, p: &IxProfile) -> Option<String> {
    let profiles = &manager.profiles().profiles;
    ledger
        .profiles
        .get(&p.key)
        .filter(|id| profiles.iter().any(|x| &x.id == *id))
        .cloned()
        .or_else(|| profiles.iter().find(|x| x.name.eq_ignore_ascii_case(p.name.trim())).map(|x| x.id.clone()))
}

/// What to bring over from a bundle.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ImportOptions {
    /// The mods to import, by key (others are left alone).
    pub keys: Vec<String>,
    pub profiles: bool,
    pub crosshairs: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportResult {
    pub imported: Vec<String>,
    /// Mods not imported, with why.
    pub skipped: Vec<String>,
    pub failed: Vec<String>,
    pub profiles_created: Vec<String>,
    pub profiles_updated: Vec<String>,
    /// Crosshairs to add to the saved presets (the interface keeps those).
    pub crosshairs: Vec<IxCrosshair>,
    /// How many of the imported mods are local files, which can be linked to
    /// their GameBanana pages afterwards.
    pub local: usize,
    /// VPKs in the game's addons folder that DCMM did not put there and that
    /// are the same files as imported ones: copies the other mod manager left,
    /// which the game would load besides DCMM's.
    pub strays: Vec<String>,
}

/// A bundle mod's VPKs as parts to install: each directory file (with the
/// chunk files beside it) or VPK on its own, named by its file name, with
/// the folder in front when two share a name; and whether each is used.
fn parts_of(bundle: &Bundle, m: &IxMod) -> Vec<(String, PathBuf, bool)> {
    let lower: Vec<String> = m.files.iter().map(|f| f.name.to_ascii_lowercase()).collect();
    let mut heads: Vec<(&IxFile, PathBuf)> = Vec::new();
    for (index, file) in m.files.iter().enumerate() {
        let Some(path) = safe_path(&bundle.folder, &file.path) else { continue };
        let name = &lower[index];
        // `x_000.vpk` next to `x_dir.vpk` comes with that file.
        let carried = name
            .strip_suffix(".vpk")
            .and_then(|base| base.rsplit_once('_'))
            .is_some_and(|(stem, n)| {
                n.len() == 3 && n.chars().all(|c| c.is_ascii_digit()) && path.with_file_name(format!("{stem}_dir.vpk")).is_file()
            });
        if !carried && name.ends_with(".vpk") {
            heads.push((file, path));
        }
    }
    // DCMM's own export names each part as it was in DCMM (`Red/pak01_dir.vpk`).
    let own: Vec<String> = m
        .extensions
        .get(MANAGER_ID)
        .and_then(|e| e.get("labels"))
        .and_then(Value::as_array)
        .map(|labels| labels.iter().filter_map(|l| l.as_str().map(str::to_string)).collect())
        .unwrap_or_default();
    let own_fits = own.len() == heads.len()
        && own.iter().collect::<BTreeSet<_>>().len() == own.len()
        && own.iter().zip(&heads).all(|(label, (file, _))| tidy_label(label, &file.name));
    let mut out: Vec<(String, PathBuf, bool)> = Vec::new();
    for (index, (file, path)) in heads.iter().enumerate() {
        if own_fits {
            out.push((own[index].clone(), path.clone(), file.is_selected()));
            continue;
        }
        let twice = heads.iter().filter(|(o, _)| o.name.eq_ignore_ascii_case(&file.name)).count() > 1;
        let label = if twice {
            let folder = path.parent().and_then(Path::file_name).map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
            format!("{folder}/{}", file.name)
        } else {
            file.name.clone()
        };
        out.push((label, path.clone(), file.is_selected()));
    }
    out
}

/// A part's name from DCMM's own export is used when it ends in the file's
/// own name and is a plain relative name (it is shown, never used as a path).
fn tidy_label(label: &str, file_name: &str) -> bool {
    label.len() <= 260
        && !label.chars().any(char::is_control)
        && !label.contains('\\')
        && label.rsplit('/').next().is_some_and(|last| last.eq_ignore_ascii_case(file_name))
        && label.split('/').all(|part| !part.is_empty() && part != "." && part != "..")
}

/// Imports the chosen mods of a bundle (and, if asked, its profiles): each
/// new mod is installed from the bundle's files with its details, origin and
/// on/off state, the VPKs that were unused switched off, after the mods
/// already in the active profile, keeping the bundle's order. Mods already in
/// the library or with files missing are skipped with the reason, a mod that
/// fails costs only itself, and the ledger remembers what became what. The
/// bundle itself is never changed.
///
/// One mod at a time: whoever waits for the library gets it in between.
pub struct Import<'a> {
    bundle: &'a Bundle,
    options: &'a ImportOptions,
    /// Those that are left, in the bundle's order.
    left: VecDeque<&'a IxMod>,
    ledger_file: PathBuf,
    ledger: Ledger,
    result: ImportResult,
    placed: BTreeMap<String, String>,
    new_ids: Vec<String>,
    imported_files: Vec<PathBuf>,
    /// The mods the library had.
    before: BTreeSet<String>,
}

/// [`Import`], all of it at once.
pub fn import(manager: &mut Manager, bundle: &Bundle, options: &ImportOptions) -> Result<ImportResult> {
    let mut import = Import::begin(manager, bundle, options);
    while import.bring_next(manager)? {}
    import.finish(manager)
}

impl<'a> Import<'a> {
    pub fn begin(manager: &Manager, bundle: &'a Bundle, options: &'a ImportOptions) -> Import<'a> {
        let mut mods: Vec<&IxMod> = bundle.document.mods.iter().collect();
        mods.sort_by_key(|m| m.order);
        let ledger_file = ledger_path(manager);
        Import {
            bundle,
            options,
            left: mods.into(),
            ledger: load_ledger(&ledger_file),
            ledger_file,
            result: ImportResult::default(),
            placed: BTreeMap::new(),
            new_ids: Vec::new(),
            imported_files: Vec::new(),
            before: manager.mods().iter().map(|m| m.id.clone()).collect(),
        }
    }

    /// The mods that came in so far.
    pub fn new_ids(&self) -> &[String] {
        &self.new_ids
    }

    /// How many mods were chosen, and the bytes of their files.
    pub fn all(&self) -> (usize, u64) {
        self.chosen(self.bundle.document.mods.iter())
    }

    /// How many of them are done, and the bytes of their files.
    pub fn done(&self) -> (usize, u64) {
        let ((of, total), (count, bytes)) = (self.all(), self.chosen(self.left.iter().copied()));
        (of - count, total - bytes)
    }

    fn chosen<'m>(&self, mods: impl Iterator<Item = &'m IxMod>) -> (usize, u64) {
        let size = |m: &IxMod| m.files.iter().filter_map(|f| f.size).sum::<u64>();
        mods.filter(|m| self.options.keys.contains(&m.key)).fold((0, 0), |(count, bytes), m| (count + 1, bytes + size(m)))
    }

    /// Brings the next mod. False: there was none left.
    pub fn bring_next(&mut self, manager: &mut Manager) -> Result<bool> {
        let Some(m) = self.left.pop_front() else { return Ok(false) };
        if let Some(id) = existing_entry(manager, &self.ledger, m, &self.before) {
            self.placed.insert(m.key.clone(), id);
            if self.options.keys.contains(&m.key) {
                self.result.skipped.push(format!("{}: already in your library", m.name));
            }
            return Ok(true);
        }
        if !self.options.keys.contains(&m.key) {
            return Ok(true);
        }
        let parts = parts_of(self.bundle, m);
        let missing = m.files.iter().any(|f| !safe_path(&self.bundle.folder, &f.path).is_some_and(|p| p.is_file()));
        if parts.is_empty() || missing {
            self.result.skipped.push(format!("{}: its files are not all in the bundle", m.name));
            return Ok(true);
        }
        let source = match &m.origin {
            Origin::GameBanana { submission_type, submission_id, file_id, file_name } => match submission_id.parse::<u64>() {
                Ok(item_id) => {
                    let section = if submission_type.eq_ignore_ascii_case("sound") { "sounds" } else { "mods" };
                    ModSource::GameBanana {
                        model: if submission_type.eq_ignore_ascii_case("sound") { "Sound" } else { "Mod" }.into(),
                        item_id,
                        file_id: file_id.unwrap_or(0),
                        file_name: file_name.clone().unwrap_or_default(),
                        file_added: 0,
                        profile_url: m.link.clone().filter(|l| l.starts_with("https://")).unwrap_or_else(|| format!("https://gamebanana.com/{section}/{item_id}")),
                    }
                }
                Err(_) => ModSource::Local { original_path: self.bundle.folder.display().to_string() },
            },
            Origin::Local { .. } | Origin::Other => ModSource::Local { original_path: self.bundle.folder.display().to_string() },
        };
        let meta = ModMeta {
            name: m.name.clone(),
            author: m.author.clone(),
            category: m.category.clone(),
            hero: m.hero.clone(),
            thumbnail: m.thumbnail_url.clone().filter(|t| t.starts_with("https://") || t.starts_with("http://")),
            images: Vec::new(),
            description: m.description.clone(),
            version: None,
            nsfw: m.nsfw,
            source: Some(source),
            file_label: None,
            requires: None,
        };
        let files: Vec<(String, PathBuf)> = parts.iter().map(|(label, path, _)| (label.clone(), path.clone())).collect();
        let had: BTreeSet<String> = manager.mods().iter().map(|x| x.id.clone()).collect();
        let installed = match manager.install_parts(&files, meta, false) {
            Ok(installed) => installed,
            Err(e) => {
                log::warn!("interchange: {} could not be imported: {e}", m.name);
                self.result.failed.push(format!("{}: {e}", m.name));
                return Ok(true);
            }
        };
        let used: Vec<bool> = parts.iter().map(|(_, _, used)| *used).collect();
        let this_on = m.enabled && used.iter().any(|u| *u);
        if had.contains(&installed.id) {
            // Another mod of the same GameBanana page came in self.before it (a
            // bundle that lists a page's files as separate mods): this one
            // joined that entry as another file. Its VPKs are in use as the
            // bundle says, and the entry is on if either of them was.
            let mine: Vec<usize> = installed.files.last().map(|f| installed.units_of(&f.key)).unwrap_or_default();
            let entry_on = manager.profiles().active().is_enabled(&installed.id);
            let current: Vec<bool> = installed.units.iter().map(|u| u.enabled).collect();
            let mut flags = current.clone();
            for (n, i) in mine.iter().enumerate() {
                let wanted = used.get(n).copied().unwrap_or(true);
                flags[*i] = match (entry_on, this_on) {
                    (true, false) => false,
                    (false, true) => wanted,
                    _ => flags[*i] && wanted,
                };
            }
            if !entry_on && this_on {
                // The files that came first belonged to a mod that was off.
                for (i, flag) in flags.iter_mut().enumerate() {
                    *flag = *flag && mine.contains(&i);
                }
            }
            if flags != current && flags.iter().any(|f| *f) {
                manager.set_units(&installed.id, &flags)?;
            }
            if this_on && !entry_on {
                manager.set_enabled(&installed.id, true)?;
            }
            log::info!("interchange: {} is another file of a page already imported: it joined \"{}\"", m.name, installed.name);
        } else {
            if used.iter().any(|u| *u) && used.iter().any(|u| !*u) {
                manager.set_units(&installed.id, &used)?;
            }
            manager.set_enabled(&installed.id, this_on)?;
            // DCMM's own export says which GameBanana file each VPK came with.
            if let Some((own, of)) = own_files(m, installed.units.len()) {
                if let Err(e) = manager.restore_files(&installed.id, own, of) {
                    log::warn!("interchange: {} keeps one file, its files could not be told apart: {e}", m.name);
                }
            }
            self.new_ids.push(installed.id.clone());
        }
        if matches!(installed.source, ModSource::Local { .. }) {
            self.result.local += 1;
        }
        self.imported_files.extend(parts.iter().map(|(_, path, _)| path.clone()));
        self.ledger.mods.insert(m.key.clone(), installed.id.clone());
        self.placed.insert(m.key.clone(), installed.id.clone());
        self.result.imported.push(m.name.clone());
        Ok(true)
    }

    /// Puts the new mods in order and brings the profiles, if asked.
    pub fn finish(mut self, manager: &mut Manager) -> Result<ImportResult> {
        // The new mods go after the ones the active profile already had.
        if !self.new_ids.is_empty() {
            let mut order: Vec<String> = manager
                .profiles()
                .active()
                .entries
                .iter()
                .map(|e| e.mod_id.clone())
                .filter(|id| !self.new_ids.contains(id))
                .collect();
            order.extend(self.new_ids.iter().cloned());
            manager.reorder(&order)?;
        }

        if self.options.profiles {
            for p in &self.bundle.document.profiles {
                let mut entries: Vec<&IxProfileMod> = p.mods.iter().collect();
                entries.sort_by_key(|e| e.order);
                // Two mods of the bundle can be one entry here (files of one
                // GameBanana page): it is listed once, on if either was.
                let mut wanted: Vec<(String, bool)> = Vec::new();
                for (id, enabled) in entries.iter().filter_map(|e| self.placed.get(&e.mod_key).map(|id| (id.clone(), e.enabled))) {
                    match wanted.iter_mut().find(|(known, _)| *known == id) {
                        Some(entry) => entry.1 |= enabled,
                        None => wanted.push((id, enabled)),
                    }
                }
                let (target, created) = match target_profile(manager, &self.ledger, p) {
                    Some(id) => (id, false),
                    None => (manager.create_profile(&p.name, None)?, true),
                };
                // Only mods of this import move; the profile's own mods stay first.
                let moving: Vec<(String, bool)> = wanted.into_iter().filter(|(id, _)| self.new_ids.contains(id) || created).collect();
                manager.place_in_profile(&target, &moving)?;
                self.ledger.profiles.insert(p.key.clone(), target.clone());
                if created {
                    // A new profile brings what it is for; one of the player's own keeps its words.
                    if let Some(about) = p.description.as_deref().filter(|d| !d.trim().is_empty()) {
                        manager.edit_profile(&target, &p.name, about)?;
                    }
                    self.result.profiles_created.push(p.name.clone());
                } else {
                    self.result.profiles_updated.push(p.name.clone());
                }
            }
        }
        if self.options.crosshairs {
            self.result.crosshairs = self.bundle.document.crosshairs.clone();
        }
        util::write_json(&self.ledger_file, &self.ledger)?;
        self.result.strays = unmanaged_copies(manager, &self.imported_files);
        if !self.result.strays.is_empty() {
            log::info!("interchange: {} unmanaged VPK(s) in the addons folder are copies of imported files: {}", self.result.strays.len(), self.result.strays.join(", "));
        }
        log::info!(
            "interchange: imported {} mod(s) from {}; {} skipped, {} failed, {} profile(s) created, {} updated",
            self.result.imported.len(),
            self.bundle.folder.display(),
            self.result.skipped.len(),
            self.result.failed.len(),
            self.result.profiles_created.len(),
            self.result.profiles_updated.len()
        );
        Ok(self.result)
    }
}

/// The VPKs in the addons folder that DCMM did not put there and that are
/// byte for byte the same as one of `files`. Sizes are compared first, so
/// only likely matches are read. Nothing is found when the game has not been
/// located.
pub(crate) fn unmanaged_copies(manager: &mut Manager, files: &[PathBuf]) -> Vec<String> {
    if files.is_empty() {
        return Vec::new();
    }
    let Ok(game) = manager.game() else { return Vec::new() };
    let addons = game.addons();
    let manifest = crate::deploy::load_manifest(&addons);
    let sizes: Vec<(PathBuf, u64)> = files.iter().filter_map(|f| fs::metadata(f).ok().map(|m| (f.clone(), m.len()))).collect();
    let mut hashes: BTreeMap<PathBuf, Option<String>> = BTreeMap::new();
    let mut hash = |path: &Path| hashes.entry(path.to_path_buf()).or_insert_with(|| crate::selfupdate::hash_file(path).ok().map(|(h, _)| h)).clone();
    let mut found = Vec::new();
    for name in crate::deploy::unmanaged_files(&addons, &manifest) {
        let path = addons.join(&name);
        let Ok(size) = fs::metadata(&path).map(|m| m.len()) else { continue };
        let candidates: Vec<PathBuf> = sizes.iter().filter(|(_, s)| *s == size).map(|(f, _)| f.clone()).collect();
        if candidates.is_empty() {
            continue;
        }
        let Some(theirs) = hash(&path) else { continue };
        if candidates.iter().any(|c| hash(c).as_deref() == Some(theirs.as_str())) {
            found.push(name);
        }
    }
    found
}
