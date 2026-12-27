//! Giving a mod that was added from a file its GameBanana page.
//!
//! GameBanana cannot be asked which submission a file belongs to, so this
//! works in two steps the user drives: pick a candidate (search results from
//! [`link_suggest`]'s words, or a pasted address), then let DCMM download the
//! candidate's files and compare what is packed inside them with the local
//! mod ([`link_compare`]). [`link_mod`] attaches the page; how sure the link
//! is comes from the comparison DCMM ran itself, not from the UI.

use crate::commands::downloads::update_info;
use crate::commands::gamebanana::details;
use crate::error::{CmdError, CmdResult};
use crate::services::http::CANCELLED;
use crate::services::scans;
use crate::state::{apply_if_auto, snapshot, AppState, LibraryState};
use dcmm_core::deadlock_api::strip_html;
use dcmm_core::gamebanana::{self, ModDetails};
use dcmm_core::linking::{self, Comparison, Skip, Verdict, MAX_COMPARE_FILE_BYTES};
use dcmm_core::manager::LinkRequest;
use dcmm_core::model::{InstalledMod, LinkKind, ModKind, ModMeta, ModSource};
use dcmm_core::updates::{pick_update, RemoteFile};
use dcmm_core::util;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Instant;
use tauri::{AppHandle, Emitter, State};

pub const EVENT_LINK_PROGRESS: &str = "link://progress";

/// How many comparison results are remembered.
const FINDINGS_KEPT: usize = 40;

/// What a finished comparison found, kept until the mod is linked.
#[derive(Debug, Clone)]
struct Finding {
    mod_id: String,
    model: String,
    item_id: u64,
    verdict: Verdict,
    file: RemoteFile,
}

/// Bookkeeping for comparisons. Only one runs at a time: starting another,
/// or cancelling, makes the running one stop at its next step.
#[derive(Default)]
pub struct Comparisons {
    generation: AtomicU64,
    /// Newest last; at most one per mod and page.
    findings: Mutex<Vec<Finding>>,
}

impl Comparisons {
    fn begin(&self) -> u64 {
        self.generation.fetch_add(1, Ordering::SeqCst) + 1
    }

    fn cancel(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
    }

    fn is_stale(&self, generation: u64) -> bool {
        self.generation.load(Ordering::SeqCst) != generation
    }

    /// Forgets what was found for this mod and page; a new comparison of
    /// the two is about to say something else.
    fn forget(&self, mod_id: &str, model: &str, item_id: u64) {
        if let Ok(mut findings) = self.findings.lock() {
            findings.retain(|f| !(f.mod_id == mod_id && f.model == model && f.item_id == item_id));
        }
    }

    /// Forgets everything found for a mod (it was linked or unlinked).
    fn forget_mod(&self, mod_id: &str) {
        if let Ok(mut findings) = self.findings.lock() {
            findings.retain(|f| f.mod_id != mod_id);
        }
    }

    fn remember(&self, finding: Finding) {
        self.forget(&finding.mod_id, &finding.model, finding.item_id);
        if let Ok(mut findings) = self.findings.lock() {
            if findings.len() >= FINDINGS_KEPT {
                findings.remove(0);
            }
            findings.push(finding);
        }
    }

    /// What the comparison of exactly this mod with this page found. The UI
    /// may show several results side by side; each link uses its own.
    fn finding_for(&self, mod_id: &str, model: &str, item_id: u64) -> Option<Finding> {
        let findings = self.findings.lock().ok()?;
        findings
            .iter()
            .find(|f| f.mod_id == mod_id && f.model == model && f.item_id == item_id)
            .cloned()
    }
}

/// Names that say which download a local mod came from: the file it was
/// added from first, then its VPKs.
fn local_names(m: &InstalledMod) -> Vec<String> {
    let origin = m.local_origin.as_deref().or(match &m.source {
        ModSource::Local { original_path } => Some(original_path.as_str()),
        ModSource::GameBanana { .. } | ModSource::Site { .. } => None,
    });
    let mut names: Vec<String> = Vec::new();
    if let Some(name) = origin
        .and_then(|path| path.rsplit(['/', '\\']).next())
        .filter(|name| !name.is_empty())
    {
        names.push(name.to_string());
    }
    for unit in &m.units {
        if !names.contains(&unit.label) {
            names.push(unit.label.clone());
        }
    }
    names
}

/// A page that is typed in can be one for any game GameBanana has.
fn not_for_another_game(page: &ModDetails) -> CmdResult<()> {
    match &page.other_game {
        Some(game) => Err(CmdError::new("gamebanana", format!("This page is for {game}, not for Deadlock."))),
        None => Ok(()),
    }
}

/// A mod can be linked while it is a local file, or to correct a link made
/// by hand. Mods installed from GameBanana already know their page.
fn check_linkable(m: &InstalledMod) -> CmdResult<()> {
    let local = matches!(m.source, ModSource::Local { .. });
    if local || m.link_kind.is_some() {
        Ok(())
    } else {
        Err(CmdError::invalid(format!(
            "\"{}\" was installed from GameBanana by DCMM and already has its page",
            m.name
        )))
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkSuggestion {
    /// Search texts worth trying on GameBanana, most specific first.
    pub terms: Vec<String>,
    /// Section of GameBanana the mod most likely belongs to.
    pub model: &'static str,
}

/// Search words for finding a local mod on GameBanana.
#[tauri::command]
pub async fn link_suggest(state: State<'_, AppState>, id: String) -> CmdResult<LinkSuggestion> {
    state
        .run(move |m| {
            let installed = m.get_mod(&id)?;
            let terms = linking::search_terms(&installed.name, &local_names(installed), installed.hero.as_deref());
            log::debug!("search words for \"{}\": {terms:?}", installed.name);
            Ok(LinkSuggestion {
                terms,
                model: if installed.kind == ModKind::Sound { "Sound" } else { "Mod" },
            })
        })
        .await
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemRef {
    pub model: &'static str,
    pub id: u64,
}

/// The submission a pasted GameBanana address points at, if it is one.
#[tauri::command]
pub fn gb_parse_url(text: String) -> Option<ItemRef> {
    gamebanana::parse_item_url(&text).map(|(model, id)| ItemRef { model, id })
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompareProgress {
    pub mod_id: String,
    /// `details`, `download` or `read`.
    pub step: &'static str,
    pub file_name: Option<String>,
    /// Which download is being looked at (1-based) of how many.
    pub index: usize,
    pub count: usize,
    pub received: u64,
    pub total: u64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileComparison {
    pub file: RemoteFile,
    /// `None` when the file was not compared (`skipped` or `error` says why).
    pub comparison: Option<Comparison>,
    pub skipped: Option<Skip>,
    pub error: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompareReport {
    pub model: String,
    pub item_id: u64,
    /// Name of the page that was compared with.
    pub name: String,
    /// Compared files in the order they were looked at, then skipped ones.
    pub files: Vec<FileComparison>,
    /// Index into `files` of the download that fits best.
    pub best: Option<usize>,
    pub verdict: Option<Verdict>,
}

fn send(app: &AppHandle, progress: CompareProgress) {
    if let Err(e) = app.emit(EVENT_LINK_PROGRESS, &progress) {
        log::debug!("could not send comparison progress to the UI: {e}");
    }
}

/// Downloads the files of a GameBanana page and compares what is packed
/// inside them with an installed mod. Stops at the first identical file.
#[tauri::command]
pub async fn link_compare(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    model: String,
    item_id: u64,
) -> CmdResult<CompareReport> {
    let model = gamebanana::check_model(&model)?.to_string();
    let generation = state.comparisons.begin();
    state.comparisons.forget(&id, &model, item_id);
    let started = Instant::now();

    let (installed, index, tmp_root) = {
        let id = id.clone();
        state
            .run(move |m| {
                let installed = m.get_mod(&id)?.clone();
                let index = m.mod_index(&id)?;
                Ok((installed, index, m.paths().tmp_dir()))
            })
            .await?
    };
    check_linkable(&installed)?;
    log::info!(
        "comparing \"{}\" ({} VPK(s), {} packed file(s)) with GameBanana {model} #{item_id}",
        installed.name,
        index.units.len(),
        index.units.iter().map(Vec::len).sum::<usize>()
    );

    let progress = |step: &'static str, file: Option<&RemoteFile>, n: usize, count: usize, received: u64, total: u64| {
        send(
            &app,
            CompareProgress {
                mod_id: id.clone(),
                step,
                file_name: file.map(|f| f.name.clone()),
                index: n,
                count,
                received,
                total,
            },
        );
    };
    progress("details", None, 0, 0, 0, 0);
    let page = details(&state, &model, item_id).await?;
    if page.removed {
        return Err(CmdError::new("gamebanana", "This page was removed from GameBanana."));
    }
    not_for_another_game(&page)?;
    if page.files.is_empty() {
        return Err(CmdError::new("gamebanana", "This page has no files to compare with."));
    }

    let names = local_names(&installed);
    let plan = linking::plan_compare(&page.files, &names);
    let work_dir: PathBuf = tmp_root.join(util::new_id("compare"));
    let cancelled = || state.comparisons.is_stale(generation);
    let stopped = || CmdError::new(CANCELLED, "The comparison was cancelled.");

    let mut files: Vec<FileComparison> = Vec::new();
    let mut best: Option<usize> = None;
    let count = plan.fetch.len();
    for (n, file) in plan.fetch.iter().enumerate() {
        if cancelled() {
            util::discard_dir(&work_dir);
            return Err(stopped());
        }
        if let Some(why) = scans::refusal(&file.scan, &file.name, false) {
            log::warn!("comparison: {why}");
            files.push(FileComparison { file: (*file).clone(), comparison: None, skipped: None, error: Some(why) });
            continue;
        }
        // The address is rebuilt from the file's id; nothing else is trusted
        // as a download location.
        let url = gamebanana::download_url(file.id);
        let archive = work_dir.join(format!("{n}_{}", util::sanitize_file_name(&file.name)));
        let report = |received: u64, total: Option<u64>| {
            progress("download", Some(file), n + 1, count, received, total.unwrap_or(file.size));
        };
        let fetched = state
            .http
            .download_to(&url, &archive, MAX_COMPARE_FILE_BYTES, &cancelled, &report)
            .await;
        if let Err(e) = fetched {
            if e.code == CANCELLED {
                util::discard_dir(&work_dir);
                return Err(stopped());
            }
            log::warn!("comparison: {} could not be downloaded: {}", file.name, e.message);
            files.push(FileComparison {
                file: (*file).clone(),
                comparison: None,
                skipped: None,
                error: Some(e.message),
            });
            continue;
        }

        progress("read", Some(file), n + 1, count, 0, 0);
        let extract_dir = work_dir.join(format!("x{n}"));
        let read = {
            let archive = archive.clone();
            let extract_dir = extract_dir.clone();
            tauri::async_runtime::spawn_blocking(move || linking::read_units(&archive, &extract_dir))
                .await
                .map_err(CmdError::internal)?
        };
        // Downloads can be large; each is removed as soon as it has been read.
        util::discard_file(&archive);
        util::discard_dir(&extract_dir);
        match read {
            Ok(units) => {
                let comparison = linking::compare(&index.units, &units);
                log::info!(
                    "comparison: {} -> {:?} ({} of {} packed file(s) identical, {} with the same path)",
                    file.name,
                    comparison.verdict,
                    comparison.same_files,
                    comparison.local_files,
                    comparison.shared_paths
                );
                let better = best
                    .and_then(|i| files[i].comparison.as_ref())
                    .is_none_or(|current| comparison.score() > current.score());
                let identical = comparison.verdict == Verdict::Identical;
                files.push(FileComparison {
                    file: (*file).clone(),
                    comparison: Some(comparison),
                    skipped: None,
                    error: None,
                });
                if better {
                    best = Some(files.len() - 1);
                }
                if identical {
                    break;
                }
            }
            Err(e) => {
                log::warn!("comparison: {} could not be read: {e}", file.name);
                files.push(FileComparison {
                    file: (*file).clone(),
                    comparison: None,
                    skipped: None,
                    error: Some(e.to_string()),
                });
            }
        }
    }
    util::discard_dir(&work_dir);
    if cancelled() {
        return Err(stopped());
    }
    for (file, why) in &plan.skipped {
        files.push(FileComparison {
            file: (*file).clone(),
            comparison: None,
            skipped: Some(*why),
            error: None,
        });
    }

    let verdict = best.and_then(|i| files[i].comparison.as_ref()).map(|c| c.verdict);
    if let Some((i, verdict)) = best.zip(verdict) {
        state.comparisons.remember(Finding {
            mod_id: id.clone(),
            model: model.clone(),
            item_id,
            verdict,
            file: files[i].file.clone(),
        });
    }
    log::info!(
        "comparison of \"{}\" with \"{}\" finished in {} ms: {}",
        installed.name,
        page.summary.name,
        started.elapsed().as_millis(),
        match verdict {
            Some(v) => format!("{v:?}"),
            None => "nothing could be compared".to_string(),
        }
    );
    Ok(CompareReport {
        model,
        item_id,
        name: page.summary.name.clone(),
        files,
        best,
        verdict,
    })
}

/// Stops the running comparison, if there is one.
#[tauri::command]
pub fn link_compare_cancel(state: State<'_, AppState>) {
    log::info!("comparison cancelled by the user");
    state.comparisons.cancel();
}

/// What a GameBanana page says about a mod, in the shape the library keeps.
fn meta_from(page: &ModDetails) -> ModMeta {
    let summary = &page.summary;
    let description = page
        .short_description
        .clone()
        .filter(|text| !text.trim().is_empty())
        .or_else(|| {
            let text = strip_html(&page.description_html);
            let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
            if text.is_empty() {
                None
            } else if text.chars().count() > 240 {
                Some(format!("{}…", text.chars().take(239).collect::<String>()))
            } else {
                Some(text)
            }
        });
    ModMeta {
        name: summary.name.clone(),
        author: summary.author.clone(),
        category: summary.root_category.clone().or_else(|| summary.category.clone()),
        hero: summary.hero.clone(),
        thumbnail: summary.thumbnail.clone(),
        images: summary.images.iter().take(6).cloned().collect(),
        description,
        version: page.version.clone(),
        nsfw: summary.nsfw,
        source: None,
        file_label: None,
        requires: Some(dcmm_core::gamebanana::needed_mods(&page.requirements)),
    }
}

/// How a link is recorded, given what the comparison found.
///
/// * identical: the exact file and its upload date are known, so update
///   checks work as for a mod installed from GameBanana;
/// * another version: the file is unknown (id 0) but its name is, so the
///   newest upload of that download is offered as an update;
/// * anything else: linked on the user's word; the newest file is offered.
fn link_source(finding: Option<&Finding>, names: &[String]) -> (LinkKind, u64, String, i64) {
    match finding {
        Some(f) if f.verdict == Verdict::Identical => {
            (LinkKind::Identical, f.file.id, f.file.name.clone(), f.file.date_added)
        }
        Some(f) if f.verdict == Verdict::MostlySame => (LinkKind::OtherVersion, 0, f.file.name.clone(), 0),
        _ => (LinkKind::Unverified, 0, names.first().cloned().unwrap_or_default(), 0),
    }
}

/// Attaches a GameBanana page to a local mod. The mod's files stay as they
/// are; it gets the page's name, picture and description and takes part in
/// update checks from now on.
#[tauri::command]
pub async fn link_mod(
    state: State<'_, AppState>,
    id: String,
    model: String,
    item_id: u64,
) -> CmdResult<LibraryState> {
    let model = gamebanana::check_model(&model)?.to_string();
    let installed = {
        let id = id.clone();
        state.run(move |m| Ok(m.get_mod(&id)?.clone())).await?
    };
    check_linkable(&installed)?;
    let page = details(&state, &model, item_id).await?;
    if page.removed {
        return Err(CmdError::new("gamebanana", "This page was removed from GameBanana."));
    }
    not_for_another_game(&page)?;

    let finding = state.comparisons.finding_for(&id, &model, item_id);
    let names = local_names(&installed);
    let (kind, file_id, file_name, file_added) = link_source(finding.as_ref(), &names);
    let update = pick_update(file_id, &file_name, file_added, &page.files)
        .map(|file| update_info(file, page.version.clone(), util::now_unix()));
    log::info!(
        "linking \"{}\" to GameBanana {model} #{item_id} \"{}\" as {kind:?}{}",
        installed.name,
        page.summary.name,
        match &update {
            Some(u) => format!("; update offered: {}", u.file_name),
            None => String::new(),
        }
    );
    let request = LinkRequest {
        source: ModSource::GameBanana {
            profile_url: gamebanana::profile_url(&model, item_id),
            model,
            item_id,
            file_id,
            file_name,
            file_added,
        },
        kind,
        meta: meta_from(&page),
    };
    let library = {
        let id = id.clone();
        state
            .run(move |m| {
                m.link_mod(&id, request)?;
                m.set_update(&id, update)?;
                // A page has one entry: if the library already has one for
                // this page, the linked file joins it as another file.
                let entry = m.merge_page_of(&id)?;
                if entry.files.len() < 2 {
                    // Nothing about the game folder changes, so nothing is applied.
                    return Ok(snapshot(m, None));
                }
                log::info!("\"{}\" joined the entry its page already had ({}), which holds {} files now", entry.name, entry.id, entry.files.len());
                let error = apply_if_auto(m);
                Ok(snapshot(m, error))
            })
            .await?
    };
    state.comparisons.forget_mod(&id);
    Ok(library)
}

/// Undoes [`link_mod`]: the mod is a plain local file again.
#[tauri::command]
pub async fn unlink_mod(state: State<'_, AppState>, id: String) -> CmdResult<LibraryState> {
    state.comparisons.forget_mod(&id);
    state
        .run(move |m| {
            m.unlink_mod(&id)?;
            Ok(snapshot(m, None))
        })
        .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn finding(verdict: Verdict) -> Finding {
        Finding {
            mod_id: "local-1".into(),
            model: "Mod".into(),
            item_id: 900,
            verdict,
            file: RemoteFile {
                id: 7001,
                name: "haze_miku_9f8e7.zip".into(),
                date_added: 500,
                ..RemoteFile::default()
            },
        }
    }

    #[test]
    fn a_link_is_only_as_sure_as_the_comparison_behind_it() {
        let names = vec!["Haze Miku.zip".to_string(), "pak01_dir.vpk".to_string()];
        assert_eq!(
            link_source(Some(&finding(Verdict::Identical)), &names),
            (LinkKind::Identical, 7001, "haze_miku_9f8e7.zip".to_string(), 500)
        );
        // Another version: the file itself is unknown, its name is kept so
        // the newest upload of that download is found.
        assert_eq!(
            link_source(Some(&finding(Verdict::MostlySame)), &names),
            (LinkKind::OtherVersion, 0, "haze_miku_9f8e7.zip".to_string(), 0)
        );
        for weak in [Verdict::SamePaths, Verdict::Different] {
            assert_eq!(
                link_source(Some(&finding(weak)), &names),
                (LinkKind::Unverified, 0, "Haze Miku.zip".to_string(), 0)
            );
        }
        assert_eq!(link_source(None, &names), (LinkKind::Unverified, 0, "Haze Miku.zip".to_string(), 0));
        assert_eq!(link_source(None, &[]), (LinkKind::Unverified, 0, String::new(), 0));
    }

    #[test]
    fn a_finding_only_counts_for_its_own_mod_and_page() {
        let comparisons = Comparisons::default();
        assert!(comparisons.finding_for("local-1", "Mod", 900).is_none());
        comparisons.remember(finding(Verdict::Identical));
        assert!(comparisons.finding_for("local-1", "Mod", 900).is_some());
        assert!(comparisons.finding_for("local-2", "Mod", 900).is_none());
        assert!(comparisons.finding_for("local-1", "Mod", 901).is_none());
        assert!(comparisons.finding_for("local-1", "Sound", 900).is_none());

        // Comparing another page afterwards does not replace the first result:
        // the UI shows both and either can be linked.
        let other = Finding {
            item_id: 901,
            verdict: Verdict::Different,
            ..finding(Verdict::Different)
        };
        comparisons.remember(other);
        assert_eq!(comparisons.finding_for("local-1", "Mod", 900).unwrap().verdict, Verdict::Identical);
        assert_eq!(comparisons.finding_for("local-1", "Mod", 901).unwrap().verdict, Verdict::Different);

        // Comparing the same page again replaces its result.
        comparisons.remember(finding(Verdict::MostlySame));
        assert_eq!(comparisons.finding_for("local-1", "Mod", 900).unwrap().verdict, Verdict::MostlySame);
        comparisons.forget("local-1", "Mod", 900);
        assert!(comparisons.finding_for("local-1", "Mod", 900).is_none());
        assert!(comparisons.finding_for("local-1", "Mod", 901).is_some());
        comparisons.forget_mod("local-1");
        assert!(comparisons.finding_for("local-1", "Mod", 901).is_none());
    }

    #[test]
    fn only_so_many_findings_are_kept() {
        let comparisons = Comparisons::default();
        for item_id in 0..(FINDINGS_KEPT as u64 + 5) {
            comparisons.remember(Finding {
                item_id,
                ..finding(Verdict::Different)
            });
        }
        assert!(comparisons.finding_for("local-1", "Mod", 0).is_none(), "the oldest went first");
        assert!(comparisons.finding_for("local-1", "Mod", 5).is_some());
        assert!(comparisons.finding_for("local-1", "Mod", FINDINGS_KEPT as u64 + 4).is_some());
    }

    #[test]
    fn starting_or_cancelling_stops_the_comparison_before() {
        let comparisons = Comparisons::default();
        let first = comparisons.begin();
        assert!(!comparisons.is_stale(first));
        let second = comparisons.begin();
        assert!(comparisons.is_stale(first));
        assert!(!comparisons.is_stale(second));
        comparisons.cancel();
        assert!(comparisons.is_stale(second));
    }

    #[test]
    fn the_page_describes_the_mod() {
        let page = ModDetails {
            summary: gamebanana::ModSummary {
                id: 900,
                model: "Mod".into(),
                name: "Miku Haze".into(),
                author: Some("someone".into()),
                root_category: Some("Skins".into()),
                category: Some("Haze".into()),
                hero: Some("Haze".into()),
                images: (0..9).map(|n| format!("https://images.gamebanana.com/{n}.jpg")).collect(),
                ..gamebanana::ModSummary::default()
            },
            description_html: format!("<p>Hello <b>there</b></p>\n<p>{}</p>", "word ".repeat(100)),
            short_description: Some("  ".into()),
            version: Some("1.2".into()),
            ..ModDetails::default()
        };
        let meta = meta_from(&page);
        assert_eq!(meta.name, "Miku Haze");
        assert_eq!(meta.category.as_deref(), Some("Skins"));
        assert_eq!(meta.hero.as_deref(), Some("Haze"));
        assert_eq!(meta.images.len(), 6);
        assert_eq!(meta.version.as_deref(), Some("1.2"));
        let description = meta.description.unwrap();
        assert!(description.starts_with("Hello there word word"), "{description}");
        assert_eq!(description.chars().count(), 240);
        assert!(description.ends_with('…'));
        // A short description on the page wins.
        let page = ModDetails {
            short_description: Some("A skin.".into()),
            ..page
        };
        assert_eq!(meta_from(&page).description.as_deref(), Some("A skin."));
    }

    #[test]
    fn local_names_start_with_the_file_the_mod_was_added_from() {
        let unit = |label: &str| dcmm_core::model::VpkUnit {
            label: label.into(),
            file: "pak_dir.vpk".into(),
            chunks: Vec::new(),
            enabled: true,
            size: 1,
            entry_count: 1,
            folders: Default::default(),
            part: None,
        };
        let m: InstalledMod = serde_json::from_value(serde_json::json!({
            "id": "local-1",
            "name": "Haze Miku",
            "source": { "type": "local", "originalPath": "C:\\Users\\u\\Downloads\\Haze Miku.zip" },
            "installedAt": 1,
            "updatedAt": 1,
            "size": 1,
            "units": [],
        }))
        .unwrap();
        let m = InstalledMod {
            units: vec![unit("Red/pak01_dir.vpk"), unit("Blue/pak01_dir.vpk")],
            ..m
        };
        assert_eq!(local_names(&m), vec!["Haze Miku.zip", "Red/pak01_dir.vpk", "Blue/pak01_dir.vpk"]);
        assert!(check_linkable(&m).is_ok());
    }
}
