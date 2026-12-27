//! Asks the mod sites somebody added. What may be asked for, and where, is
//! decided in `dcmm_core::sites`: every address passes its check before
//! anything is sent, also each one an answer redirects to.

use crate::error::{CmdError, CmdResult};
use crate::services::http::{describe, Http};
use crate::state::AppState;
use dcmm_core::heroes::HeroTable;
use dcmm_core::sites::{self, address, Hosts, Listed, Reader, Site, SiteMod, Use};
use dcmm_core::util;
use futures_util::StreamExt;
use reqwest::{Client, Url};
use serde::Serialize;
use std::collections::HashMap;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager};

pub const EVENT_SITES: &str = "sites://progress";

/// So many of a site's documents are read at once.
const AT_ONCE: usize = 6;

/// How far the reading of a list is.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Progress<'a> {
    key: &'a str,
    read: usize,
    of: usize,
}

fn refused(why: impl Into<String>) -> CmdError {
    CmdError::new("site", why)
}

/// A client that goes only where the site said it would, by the user's proxy.
pub async fn client(state: &AppState, hosts: &Hosts, what: Use) -> CmdResult<Client> {
    let (proxy, password) = state.run(|m| Ok((m.settings().proxy.clone(), m.proxy_password()))).await?;
    let hosts = hosts.clone();
    Http::for_site(&proxy, password.as_deref(), move |url| hosts.check(what, url)).map_err(CmdError::internal)
}

/// A document of a site: its bytes, and where it was found in the end.
async fn document(client: &Client, url: &Url, most: u64) -> CmdResult<(Vec<u8>, Url)> {
    let host = url.host_str().unwrap_or("The site").to_string();
    let response = client.get(url.clone()).header(reqwest::header::ACCEPT, "application/json").send().await.map_err(|e| describe(&e, url.as_str()))?;
    if !response.status().is_success() {
        return Err(CmdError::new("network", format!("{host} answered with HTTP {} for {}", response.status().as_u16(), url.path())));
    }
    let at = response.url().clone();
    let too_long = || CmdError::new("network", format!("{host} sends more than DCMM reads ({})", url.path()));
    if response.content_length().is_some_and(|n| n > most) {
        return Err(too_long());
    }
    let mut bytes = Vec::new();
    let mut body = response.bytes_stream();
    while let Some(chunk) = body.next().await {
        bytes.extend_from_slice(&chunk.map_err(|e| describe(&e, url.as_str()))?);
        if bytes.len() as u64 > most {
            return Err(too_long());
        }
    }
    Ok((bytes, at))
}

/// Reads how a site describes itself. Nothing is kept: somebody has to look
/// at it first.
pub async fn look(state: &AppState, text: &str) -> CmdResult<Site> {
    let url = address(text, None).map_err(refused)?;
    // Until it has said more, only its own host is asked.
    let own = Hosts { data: vec![url.origin().ascii_serialization()], ..Hosts::default() };
    own.check(Use::Data, &url).map_err(refused)?;
    let client = client(state, &own, Use::Data).await?;
    let (bytes, at) = document(&client, &url, sites::MOST_DESCRIPTION_BYTES).await?;
    let site = sites::describe(&bytes, &at).map_err(refused)?;
    log::info!("sites: {} calls itself \"{}\" ({}) and uses {}", site.url.split(['?', '#']).next().unwrap_or_default(), site.name, site.id, site.hosts.all().join(", "));
    Ok(site)
}

/// What a site says about the earlier versions of a mod; `mark`: the page
/// after the one that gave it.
pub async fn versions(state: &AppState, site: &Site, about: &SiteMod, mark: Option<&str>) -> CmdResult<sites::Versions> {
    let place = about.history.as_deref().ok_or_else(|| refused("The site has no list of versions for this mod."))?;
    let mut url = address(place, None).map_err(refused)?;
    site.hosts.check(Use::Data, &url).map_err(refused)?;
    if let Some(mark) = mark {
        url.query_pairs_mut().append_pair("cursor", mark);
    }
    let client = client(state, &site.hosts, Use::Data).await?;
    let (bytes, _) = document(&client, &url, sites::MOST_DESCRIPTION_BYTES * 8).await?;
    let found = sites::versions(&bytes).map_err(refused)?;
    log::info!("sites: {} version(s) of \"{}\" from {}", found.items.len(), about.title, site.name);
    Ok(found)
}

/// Reads a site's list again unless that was done a moment ago.
pub async fn refresh_when_old(app: &AppHandle, key: &str, seconds: i64) -> CmdResult<()> {
    let state = app.state::<AppState>();
    let fresh = state.sites().get(key)?.read_at.is_some_and(|at| util::now_unix() - at < seconds);
    if !fresh {
        refresh(app, key).await?;
    }
    Ok(())
}

/// Reads a site's list in whole and keeps it. When something is missing the
/// list from before stays.
pub async fn refresh(app: &AppHandle, key: &str) -> CmdResult<Site> {
    let state = app.state::<AppState>();
    let (site, before) = {
        let mut book = state.sites();
        (usable(book.get(key)?, "its list is not read")?.clone(), book.mods(key))
    };
    let heroes = state.run(|m| Ok(m.heroes().clone())).await?;
    let outcome = match described_again(&state, &site).await {
        Ok(now) => read(app, &state, &now, &heroes, before).await,
        Err(e) => Err(e),
    };
    let mut book = state.sites();
    match outcome {
        Ok(mods) => {
            log::info!("sites: \"{}\" lists {} mod(s)", site.name, mods.len());
            Ok(book.keep(key, &mods, util::now_unix())?)
        }
        Err(e) => {
            log::warn!("sites: the list of \"{}\" could not be read: {}", site.name, e.message);
            book.change(key, |s| s.problem = Some(e.message.clone()))?;
            Err(e)
        }
    }
}

/// What the site says about itself today. Its name, its texts and the place of
/// its list may be other ones; new addresses have to be looked at by somebody.
async fn described_again(state: &AppState, site: &Site) -> CmdResult<Site> {
    let now = look(state, &site.url).await?;
    if now.key != site.key {
        return Err(refused("There is another site at this address now. Remove this one, and look at the new one before you add it."));
    }
    if now.hosts != site.hosts {
        log::warn!("sites: \"{}\" used {} and wants to use {}", site.name, site.hosts.all().join(", "), now.hosts.all().join(", "));
        return Err(refused("The site uses other web addresses now. Look at it again under Settings > Mod sources; until you take them over, its list is not read."));
    }
    let mut book = state.sites();
    book.add(now, util::now_unix())?;
    Ok(book.get(&site.key)?.clone())
}

async fn read(app: &AppHandle, state: &AppState, site: &Site, heroes: &HeroTable, before: Arc<Vec<SiteMod>>) -> CmdResult<Vec<SiteMod>> {
    let client = client(state, &site.hosts, Use::Data).await?;
    let mut reader = Reader::new(site, heroes);
    let mut next = Some(address(site.list.first(), None).map_err(refused)?);
    let mut pages = 0;
    while let Some(url) = next {
        let (bytes, at) = document(&client, &url, sites::MOST_PAGE_BYTES).await?;
        next = reader.page(&bytes, &at).map_err(refused)?;
        pages += 1;
    }
    let Reader { mods: listed, mut skipped, mut why, .. } = reader;
    // What did not change since the last time need not be asked for again.
    let known: HashMap<&str, &SiteMod> = before.iter().map(|m| (m.id.as_str(), m)).collect();
    let of = listed.len();
    let more = listed.iter().filter(|entry| entry.wants().is_some() && unchanged(entry, &known).is_none()).count();
    if pages + more > sites::MOST_DOCUMENTS {
        return Err(refused(format!("The site would have to be asked {} times for its list, and DCMM asks at most {} times. Its maker has to put more into the list itself.", pages + more, sites::MOST_DOCUMENTS)));
    }
    let mut read = 0;
    let mut mods = Vec::with_capacity(of);
    let mut coming = futures_util::stream::iter(listed.into_iter().map(|entry| whole(&client, site, heroes, entry, &known))).buffered(AT_ONCE);
    while let Some(entry) = coming.next().await {
        match entry? {
            Ok(entry) => mods.push(entry),
            Err(e) => {
                skipped += 1;
                why.get_or_insert(e);
            }
        }
        read += 1;
        if read % 10 == 0 || read == of {
            // quiet: how far it is, for the eye only.
            let _ = app.emit(EVENT_SITES, Progress { key: &site.key, read, of });
        }
    }
    if let Some(why) = why {
        log::warn!("sites: {skipped} mod(s) of \"{}\" were left out; the first: {why}", site.name);
        if mods.is_empty() {
            return Err(refused(format!("None of its mods could be read. The first one: {why}")));
        }
    }
    Ok(mods)
}

/// The mod as it was read before, if nothing about it changed since.
fn unchanged<'a>(entry: &Listed, known: &HashMap<&str, &'a SiteMod>) -> Option<&'a SiteMod> {
    let now = &entry.entry;
    known.get(now.id.as_str()).copied().filter(|k| k.updated_at.is_some() && k.updated_at == now.updated_at && k.available == now.available)
}

/// Asks for the rest of an entry. The outer error ends the reading of the
/// list (the connection failed), the inner one leaves this mod out.
async fn whole(client: &Client, site: &Site, heroes: &HeroTable, mut entry: Listed, known: &HashMap<&str, &SiteMod>) -> CmdResult<Result<SiteMod, String>> {
    let named = entry.entry.id.clone();
    if let Some(same) = unchanged(&entry, known).filter(|_| entry.wants().is_some()) {
        // Whether there are earlier versions stands in the list itself.
        return Ok(Ok(SiteMod { history: entry.entry.history.clone().or_else(|| same.history.clone()), ..same.clone() }));
    }
    while let Some(url) = entry.wants() {
        let url = match address(url, None) {
            Ok(url) => url,
            Err(e) => return Ok(Err(e)),
        };
        let (bytes, at) = document(client, &url, sites::MOST_PAGE_BYTES).await?;
        entry = match entry.take(site, heroes, &bytes, &at) {
            Ok(entry) => entry,
            Err(e) => return Ok(Err(format!("\"{named}\": {e}"))),
        };
    }
    Ok(entry.done().map_err(|e| format!("\"{named}\": {e}")))
}

/// The address a file is to be fetched from now.
pub async fn file_address(state: &AppState, site: &Site, place: &sites::FilePlace) -> CmdResult<Url> {
    match place {
        sites::FilePlace::Url(url) => address(url, None).map_err(refused),
        sites::FilePlace::Ask(url) => {
            let url = address(url, None).map_err(refused)?;
            let client = client(state, &site.hosts, Use::Data).await?;
            let (bytes, at) = document(&client, &url, sites::MOST_DESCRIPTION_BYTES).await?;
            sites::answered(site, &bytes, &at).map_err(refused)
        }
    }
}

/// Whether anything of a site may be used now.
pub fn usable<'a>(site: &'a Site, what: &str) -> CmdResult<&'a Site> {
    if site.enabled {
        Ok(site)
    } else {
        Err(refused(format!("\"{}\" is switched off under Settings > Mod sources, so {what}.", site.name)))
    }
}
