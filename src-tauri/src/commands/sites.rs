//! Other mod sites: adding them, looking through what they list, and putting
//! one of their files into the download queue.

use crate::error::{CmdError, CmdResult};
use crate::services::downloads::{DownloadItem, DownloadRequest, FromSite};
use crate::services::sites;
use crate::state::AppState;
use dcmm_core::model::{InstalledMod, ModSource, Remote};
use dcmm_core::sites::{file_number, find, number, Nsfw, Release, Search, Site, SiteFile, SiteMod};
use dcmm_core::util;
use serde::Serialize;
use std::collections::BTreeSet;
use tauri::{AppHandle, State};

/// More are not sent at once.
const MOST: usize = 200;

#[tauri::command]
pub fn sites_list(state: State<'_, AppState>) -> Vec<Site> {
    state.sites().all().to_vec()
}

/// What a site says about itself, for somebody to look at before adding it.
#[tauri::command]
pub async fn site_look(state: State<'_, AppState>, url: String) -> CmdResult<Site> {
    sites::look(&state, &url).await
}

/// Adds the site somebody has looked at: `hosts` are the addresses they saw.
#[tauri::command]
pub async fn site_add(state: State<'_, AppState>, url: String, hosts: Vec<String>) -> CmdResult<Vec<Site>> {
    let site = sites::look(&state, &url).await?;
    if site.hosts.all() != hosts {
        return Err(CmdError::new("site", "The site has just changed which addresses it uses. Look at it again before you add it."));
    }
    log::info!("sites: added \"{}\" ({})", site.name, site.url);
    let mut book = state.sites();
    book.add(site, util::now_unix())?;
    Ok(book.all().to_vec())
}

/// Reads the site's list again.
#[tauri::command]
pub async fn site_refresh(app: AppHandle, key: String) -> CmdResult<Site> {
    sites::refresh(&app, &key).await
}

/// Switches a site off or on, or the question before each of its mods.
#[tauri::command]
pub fn site_set(state: State<'_, AppState>, key: String, enabled: Option<bool>, trusted: Option<bool>) -> CmdResult<Vec<Site>> {
    let mut book = state.sites();
    let site = book.change(&key, |site| {
        site.enabled = enabled.unwrap_or(site.enabled);
        site.trusted = trusted.unwrap_or(site.trusted);
    })?;
    log::info!("sites: \"{}\" is {}, and its mods are installed {}", site.name, if site.enabled { "on" } else { "off" }, if site.trusted { "without a question" } else { "after a question" });
    Ok(book.all().to_vec())
}

/// Forgets a site. Mods from it stay in the library.
#[tauri::command]
pub fn site_remove(state: State<'_, AppState>, key: String) -> CmdResult<Vec<Site>> {
    let mut book = state.sites();
    log::info!("sites: removed \"{}\"", book.get(&key)?.name);
    book.remove(&key)?;
    Ok(book.all().to_vec())
}

/// A mod as the window gets it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Shown {
    #[serde(flatten)]
    entry: SiteMod,
    /// The numbers DCMM has for it and for its files, in their order.
    number: u64,
    file_numbers: Vec<u64>,
}

impl Shown {
    fn new(key: &str, entry: SiteMod) -> Shown {
        let file_numbers = entry.release.iter().flat_map(|r| r.files.iter().map(|f| file_number(key, &entry.id, &f.id, &r.revision))).collect();
        Shown { number: number(&[key, &entry.id]), file_numbers, entry }
    }
}

/// Mods of a site that fit a search.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    total: usize,
    /// Without their long texts.
    mods: Vec<Shown>,
    /// With NSFW mods hidden: how many more fit of which the site does not
    /// say whether they are NSFW.
    unsaid: usize,
    /// What can be chosen from in this list.
    categories: BTreeSet<String>,
    heroes: BTreeSet<String>,
}

#[tauri::command]
pub async fn site_mods(state: State<'_, AppState>, key: String, search: Search, from: usize, count: usize) -> CmdResult<Found> {
    let all = {
        let mut book = state.sites();
        sites::usable(book.get(&key)?, "its mods are not shown")?;
        book.mods(&key)
    };
    let found = find(&all, &search);
    let mods = found.iter().skip(from).take(count.min(MOST)).map(|m| Shown::new(&key, SiteMod { description: None, ..(*m).clone() })).collect();
    let unsaid = if search.nsfw == Nsfw::Hidden { find(&all, &Search { nsfw: Nsfw::Shown, ..search }).iter().filter(|m| m.nsfw.is_none()).count() } else { 0 };
    Ok(Found {
        total: found.len(),
        mods,
        unsaid,
        categories: all.iter().filter_map(|m| m.category.clone()).collect(),
        heroes: all.iter().filter_map(|m| m.hero.clone()).collect(),
    })
}

/// One mod with everything the site says about it.
#[tauri::command]
pub fn site_mod(state: State<'_, AppState>, key: String, id: String) -> CmdResult<Shown> {
    let mut book = state.sites();
    sites::usable(book.get(&key)?, "its mods are not shown")?;
    let found = book.mods(&key).iter().find(|m| m.id == id).cloned();
    Ok(Shown::new(&key, found.ok_or_else(|| gone("this mod"))?))
}

fn gone(what: &str) -> CmdError {
    CmdError::new("site", format!("The site does not list {what} any more. Read its list again."))
}

/// The download of a file as the site's list has it now. `replaces`: the mod
/// of the library, and the key of its file, that it takes the place of.
fn request(site: &Site, entry: &SiteMod, release: &Release, file: &SiteFile, replaces: Option<(String, String)>) -> DownloadRequest {
    let (replace_mod_id, replaces_file) = replaces.unzip();
    DownloadRequest {
        model: site.key.clone(),
        item_id: number(&[&site.key, &entry.id]),
        file_id: file_number(&site.key, &entry.id, &file.id, &release.revision),
        file_name: file.name.clone(),
        file_size: file.size.unwrap_or(0),
        file_added: release.published_at.or(entry.updated_at).unwrap_or(0),
        name: entry.title.clone(),
        author: entry.author.clone(),
        category: entry.category.clone(),
        hero: entry.hero.clone(),
        thumbnail: entry.images.first().cloned(),
        images: entry.images.clone(),
        description: entry.about(),
        version: release.version.clone(),
        nsfw: entry.nsfw == Some(true),
        replace_mod_id,
        replaces_file,
        file_label: None,
        unscanned: false,
        use_after: false,
        md5: file.md5.clone(),
        site: Some(FromSite {
            site: site.key.clone(),
            site_name: site.name.clone(),
            listing: entry.id.clone(),
            file: Remote { id: file.id.clone(), revision: release.revision.clone() },
            page: entry.homepage.clone(),
        }),
    }
}

/// The downloads that bring a mod of a site up to date: for each of its files
/// with an update (only for `file`, by its key, when one is named) what the
/// site has now.
pub(crate) fn update_requests(state: &AppState, m: &InstalledMod, file: Option<&str>) -> CmdResult<Vec<DownloadRequest>> {
    let ModSource::Site { site, listing, .. } = &m.source else { return Ok(Vec::new()) };
    let wanted: Vec<(&str, &Remote)> =
        m.files.iter().filter(|f| file.is_none_or(|key| f.key == key)).filter_map(|f| Some((f.key.as_str(), f.update.as_ref()?.remote.as_ref()?))).collect();
    if wanted.is_empty() {
        return Ok(Vec::new());
    }
    let mut book = state.sites();
    let site = sites::usable(book.get(site)?, "its mods are not updated")?.clone();
    let list = book.mods(&site.key);
    let entry = list.iter().find(|e| e.id == *listing).ok_or_else(|| gone("this mod"))?;
    let release = offered(entry)?;
    wanted
        .into_iter()
        .map(|(key, remote)| {
            let file = release.files.iter().find(|f| f.id == remote.id).ok_or_else(|| gone("this file"))?;
            Ok(request(&site, entry, release, file, Some((m.id.clone(), key.to_string()))))
        })
        .collect()
}

fn offered(entry: &SiteMod) -> CmdResult<&Release> {
    entry.release.as_ref().filter(|_| entry.available).ok_or_else(|| CmdError::new("site", "The site does not offer this mod at the moment."))
}

/// Downloads files of a mod and installs them. The window has asked by then.
/// A file the library has already, in this version or another, is replaced.
#[tauri::command]
pub async fn site_install(app: AppHandle, state: State<'_, AppState>, key: String, id: String, files: Vec<String>) -> CmdResult<Vec<DownloadItem>> {
    let (site, entry) = {
        let mut book = state.sites();
        let site = sites::usable(book.get(&key)?, "nothing is downloaded from it")?.clone();
        let entry = book.mods(&key).iter().find(|m| m.id == id).cloned().ok_or_else(|| gone("this mod"))?;
        (site, entry)
    };
    let release = offered(&entry)?;
    let (of, listing) = (key.clone(), id.clone());
    let have = state
        .run(move |m| {
            let own = m.mods().iter().find(|m| matches!(&m.source, ModSource::Site { site, listing: at, .. } if *site == of && *at == listing));
            Ok(own.map(|m| (m.id.clone(), m.files.iter().filter_map(|f| f.remote.as_ref().map(|r| (r.id.clone(), f.key.clone()))).collect::<Vec<_>>())))
        })
        .await?;
    for wanted in files {
        let file = release.files.iter().find(|f| f.id == wanted).ok_or_else(|| gone("this file"))?;
        let old = have.as_ref().and_then(|(id, files)| files.iter().find(|(remote, _)| *remote == file.id).map(|(_, key)| (id.clone(), key.clone())));
        state.downloads.enqueue(&app, request(&site, &entry, release, file, old)).map_err(CmdError::invalid)?;
    }
    Ok(state.downloads.list())
}
