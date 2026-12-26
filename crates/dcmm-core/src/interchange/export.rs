//! Writing a bundle.

use super::*;

/// A lower-case, file-name-safe form of a mod's name for its folder in the
/// bundle (`Haze: Noir!` -> `haze_noir`).
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('_') && !out.is_empty() {
            out.push('_');
        }
    }
    let out = out.trim_end_matches('_');
    let out: String = out.chars().take(40).collect();
    if out.is_empty() { "mod".to_string() } else { out }
}

/// What goes into a bundle besides the mods.
#[derive(Debug, Clone, Default)]
pub struct ExportOptions {
    pub profiles: bool,
    /// The crosshairs to include; `None` leaves the section out.
    pub crosshairs: Option<Vec<IxCrosshair>>,
    pub manager_version: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportSummary {
    /// The bundle folder that was written.
    pub folder: String,
    pub mods: usize,
    pub profiles: usize,
    pub crosshairs: usize,
    /// Mods left out, with why.
    pub skipped: Vec<String>,
}

/// Writes the library as a bundle in a new `deadlock-mods-export-<time>`
/// folder inside `destination`: the mods in the active profile's order with
/// their on/off state, every VPK (switched-off ones as unselected variants),
/// optionally the profiles and crosshairs. The document is written last, and
/// a bundle that fails halfway is deleted.
pub fn export(manager: &Manager, destination: &Path, options: &ExportOptions) -> Result<ExportSummary> {
    let now = chrono::Local::now();
    let folder = destination.join(format!("deadlock-mods-export-{}", now.format("%Y%m%d-%H%M%S")));
    if folder.exists() {
        return Err(Error::invalid(format!("{} already exists", folder.display())));
    }
    fs::create_dir_all(folder.join("files")).ctx("create folder", &folder)?;
    log::info!("interchange: exporting to {}", folder.display());
    let result = write_bundle(manager, &folder, options, now.with_timezone(&chrono::Utc));
    match &result {
        Ok(summary) => log::info!(
            "interchange: exported {} mod(s), {} profile(s), {} crosshair(s); {} left out",
            summary.mods,
            summary.profiles,
            summary.crosshairs,
            summary.skipped.len()
        ),
        Err(e) => {
            log::warn!("interchange: the export failed, removing {}: {e}", folder.display());
            util::discard_dir(&folder);
        }
    }
    result
}

fn write_bundle(
    manager: &Manager,
    folder: &Path,
    options: &ExportOptions,
    now: chrono::DateTime<chrono::Utc>,
) -> Result<ExportSummary> {
    let profiles = manager.profiles();
    let active = profiles.active();
    let missing: BTreeSet<String> = manager.missing_files().into_iter().collect();
    // The library in the active profile's order, then mods it does not hold.
    let mut ordered: Vec<(&InstalledMod, bool)> = active
        .entries
        .iter()
        .filter_map(|e| manager.mods().iter().find(|m| m.id == e.mod_id).map(|m| (m, e.enabled)))
        .collect();
    for m in manager.mods() {
        if !ordered.iter().any(|(o, _)| o.id == m.id) {
            ordered.push((m, false));
        }
    }

    let mut keys: BTreeMap<String, String> = BTreeMap::new();
    let mut mods: Vec<IxMod> = Vec::new();
    let mut skipped = Vec::new();
    for (m, enabled) in ordered {
        if missing.contains(&m.id) {
            skipped.push(format!("{}: its files are missing", m.name));
            continue;
        }
        let key = key_for(m, &keys);
        let dir = manager.paths().mod_dir(&m.id);
        let base = format!("files/{:04}-{}", mods.len(), slug(&m.name));
        let mut files = Vec::new();
        for (u, unit) in m.units.iter().enumerate() {
            let name = unit.label.rsplit('/').next().unwrap_or(&unit.label).to_string();
            // Variants often share a name (`pak01_dir.vpk`): each gets a folder.
            let place = if m.units.len() > 1 { format!("{base}/{u:02}") } else { base.clone() };
            files.push(copy_file(&dir.join(&unit.file), folder, &format!("{place}/{name}"), &name, unit.enabled)?);
            let stem = name.get(..name.len().saturating_sub("_dir.vpk".len())).unwrap_or(&name);
            for (c, chunk) in unit.chunks.iter().enumerate() {
                let chunk_name = format!("{stem}_{c:03}.vpk");
                files.push(copy_file(&dir.join(chunk), folder, &format!("{place}/{chunk_name}"), &chunk_name, unit.enabled)?);
            }
        }
        let mut extensions = Map::new();
        let labels: Vec<&str> = m.units.iter().map(|u| u.label.as_str()).collect();
        let mut own = serde_json::json!({ "modId": m.id, "labels": labels });
        if !m.files.is_empty() && m.source.gamebanana_item().is_some() {
            // Which GameBanana file each VPK came with (a page's files are
            // one entry in DCMM); the format itself knows one file per mod.
            let files: Vec<OwnFile> = m.files.iter().map(OwnFile::from).collect();
            let parts: Vec<Option<&str>> = m.units.iter().map(|u| u.part.as_deref()).collect();
            own["files"] = serde_json::json!(files);
            own["parts"] = serde_json::json!(parts);
        }
        extensions.insert(MANAGER_ID.into(), own);
        let (origin, link) = match &m.source {
            ModSource::GameBanana { model, item_id, file_id, file_name, profile_url, .. } => (
                Origin::GameBanana {
                    submission_type: if model.eq_ignore_ascii_case("sound") { "sound" } else { "mod" }.into(),
                    submission_id: item_id.to_string(),
                    file_id: (*file_id != 0).then_some(*file_id),
                    file_name: (!file_name.is_empty()).then(|| file_name.clone()),
                },
                Some(profile_url.clone()),
            ),
            // The format knows no other sites: a file, with a link to its page.
            ModSource::Site { page, .. } => (Origin::Local { local_id: Some(m.id.clone()) }, page.clone()),
            ModSource::Local { .. } => (Origin::Local { local_id: Some(m.id.clone()) }, None),
        };
        keys.insert(m.id.clone(), key.clone());
        mods.push(IxMod {
            key,
            name: m.name.clone(),
            enabled,
            order: mods.len() as i64,
            origin,
            author: m.author.clone(),
            description: m.description.clone(),
            category: m.category.clone(),
            hero: m.hero.clone(),
            // A cover made in DCMM is a data URL; only web addresses go out.
            thumbnail_url: m.thumbnail.clone().filter(|t| t.starts_with("https://") || t.starts_with("http://")),
            link,
            nsfw: m.nsfw,
            files,
            extensions,
        });
    }

    let exported_profiles: Vec<IxProfile> = if options.profiles {
        profiles
            .profiles
            .iter()
            .map(|p| IxProfile {
                key: format!("profile:{}", p.id),
                name: p.name.clone(),
                active: p.id == profiles.active,
                description: Some(p.description.clone()).filter(|d| !d.is_empty()),
                mods: p
                    .entries
                    .iter()
                    .filter_map(|e| keys.get(&e.mod_id).map(|key| (key, e.enabled)))
                    .enumerate()
                    .map(|(order, (key, enabled))| IxProfileMod { mod_key: key.clone(), enabled, order: order as i64 })
                    .collect(),
                crosshair_key: None,
                autoexec: None,
            })
            .collect()
    } else {
        Vec::new()
    };
    let crosshairs = options.crosshairs.clone().unwrap_or_default();
    let mut contents = vec!["mods".to_string()];
    if options.profiles {
        contents.push("profiles".into());
    }
    if options.crosshairs.is_some() {
        contents.push("crosshairs".into());
    }
    let warnings = if skipped.is_empty() {
        Vec::new()
    } else {
        vec![format!("{} mod(s) were left out because their files are missing: {}", skipped.len(), skipped.join("; "))]
    };
    let document = Document {
        format: FORMAT.into(),
        version: VERSION,
        created_at: Some(now.to_rfc3339_opts(chrono::SecondsFormat::Millis, true)),
        source: Some(Source {
            manager: MANAGER_ID.into(),
            manager_version: Some(options.manager_version.clone()),
            profile_name: Some(active.name.clone()),
        }),
        contents,
        mods,
        profiles: exported_profiles,
        crosshairs,
        warnings,
    };
    // Last, so a folder with a document is always complete.
    util::write_json(&folder.join(MANIFEST), &document)?;
    Ok(ExportSummary {
        folder: folder.display().to_string(),
        mods: document.mods.len(),
        profiles: document.profiles.len(),
        crosshairs: document.crosshairs.len(),
        skipped,
    })
}

/// One GameBanana file of a mod, as DCMM's extension carries it.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OwnFile {
    key: String,
    #[serde(default)]
    file_id: u64,
    #[serde(default)]
    file_name: String,
    #[serde(default)]
    file_added: i64,
    #[serde(default)]
    label: Option<String>,
}

impl From<&ModFile> for OwnFile {
    fn from(f: &ModFile) -> Self {
        OwnFile { key: f.key.clone(), file_id: f.file_id, file_name: f.file_name.clone(), file_added: f.file_added, label: f.label.clone() }
    }
}

/// The files and, per VPK, the file it came with, from DCMM's extension of
/// a bundle mod: only when they fit together and the mod has `units` VPKs.
pub(super) fn own_files(m: &IxMod, units: usize) -> Option<(Vec<ModFile>, Vec<String>)> {
    let own = m.extensions.get(MANAGER_ID)?;
    let files: Vec<OwnFile> = serde_json::from_value(own.get("files")?.clone()).ok()?;
    let parts: Vec<Option<String>> = serde_json::from_value(own.get("parts")?.clone()).ok()?;
    let parts: Vec<String> = parts.into_iter().collect::<Option<_>>()?;
    let tidy = |text: &str| !text.is_empty() && text.len() <= 260 && !text.chars().any(char::is_control);
    let fits = parts.len() == units
        && (1..=64).contains(&files.len())
        && files.iter().all(|f| tidy(&f.key) && f.file_name.len() <= 260 && !f.file_name.chars().any(char::is_control))
        && files.iter().all(|f| f.label.as_deref().is_none_or(tidy));
    if !fits {
        return None;
    }
    let files = files
        .into_iter()
        .map(|f| ModFile {
            key: f.key,
            file_id: f.file_id,
            file_name: f.file_name,
            file_added: f.file_added,
            label: f.label,
            installed_at: 0,
            update: None,
            skipped_update: None,
            remote: None,
        })
        .collect();
    Some((files, parts))
}

/// The mod's key: its GameBanana submission, or a local key with DCMM's id
/// (also for a second library entry of the same submission, which a library
/// has only where merging its entries failed).
fn key_for(m: &InstalledMod, taken: &BTreeMap<String, String>) -> String {
    if let ModSource::GameBanana { model, item_id, .. } = &m.source {
        let kind = if model.eq_ignore_ascii_case("sound") { "sound" } else { "mod" };
        let key = format!("gamebanana:{kind}:{item_id}");
        if !taken.values().any(|k| *k == key) {
            return key;
        }
    }
    format!("local:{}", m.id)
}

/// Copies one file into the bundle, with its SHA-256 and size.
fn copy_file(source: &Path, folder: &Path, relative: &str, name: &str, selected: bool) -> Result<IxFile> {
    let mut target = PathBuf::from(folder);
    for part in relative.split('/') {
        target.push(part);
    }
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).ctx("create folder", parent)?;
    }
    let mut input = File::open(source).ctx("open", source)?;
    let mut output = File::create(&target).ctx("create", &target)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 256 * 1024];
    let mut size = 0u64;
    loop {
        let read = input.read(&mut buffer).ctx("read", source)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        output.write_all(&buffer[..read]).ctx("write", &target)?;
        size += read as u64;
    }
    output.flush().ctx("write", &target)?;
    let sha256 = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
    Ok(IxFile { name: name.to_string(), path: relative.to_string(), sha256: Some(sha256), size: Some(size), selected: Some(selected) })
}
