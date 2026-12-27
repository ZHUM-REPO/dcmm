//! What a community server needs its players to have: asked for, fetched from
//! the address its host named, and put where the game finds it.
//!
//! The server's word is all there is for any of this, so somebody has to say
//! yes to the list of files first ([`server_needs`]), exactly that list is
//! fetched then ([`fetch_server_files`]), and no address in the home network
//! or on this PC is asked for it, unless the server itself is there.

use crate::commands::online::ask;
use crate::error::{CmdError, CmdResult};
use crate::services::cards;
use crate::services::hold;
use crate::services::http::{self, Http, CANCELLED};
use crate::state::AppState;
use dcmm_core::a2s::{self, Response};
use dcmm_core::game::GamePaths;
use dcmm_core::server_card::{self, CardFile};
use dcmm_core::server_files::{self, Kind, Needs, Piece, Record, State, Trust};
use dcmm_core::steamlog::LaunchLog;
use dcmm_core::util;
use serde::Serialize;
use std::collections::HashMap;
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;
use tauri::{AppHandle, Emitter as _, State as TauriState};

pub const EVENT_PROGRESS: &str = "servers://progress";
/// Deadworks' own additions to the game's interface.
const INTERFACE_URL: &str = "https://api.deadworks.net/api/bootstrap";
/// Its file is far smaller.
const MOST_INTERFACE: u64 = 256 << 20;
/// So many servers are asked for their version at a time.
const MOST_ASKED: usize = 60;

/// What a server said when it was asked last; only this is fetched.
#[derive(Clone)]
struct Asked {
    needs: Needs,
    /// The packed file of the interface, on Deadworks' own server.
    interface: Option<String>,
    /// Small mods in the server's card, which are here with it.
    mods: Vec<CardFile>,
    /// The server is in the home network, and so may be its files.
    at_home: bool,
}

#[derive(Default)]
pub struct Visits {
    asked: Mutex<HashMap<String, Asked>>,
    /// One at a time looks at the files or changes them.
    files: tokio::sync::Mutex<()>,
    cancel: AtomicBool,
    /// How many servers were joined: a newer one ends watching the one before.
    pub(crate) joined: AtomicU64,
}

/// What a file is, for the window that lists them.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Shown {
    Map,
    Addon,
    Interface,
    /// A small mod that came with the server's card.
    Mod,
}

impl From<Kind> for Shown {
    fn from(kind: Kind) -> Self {
        match kind {
            Kind::Map => Shown::Map,
            Kind::Addon => Shown::Addon,
            Kind::Interface => Shown::Interface,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileView {
    pub kind: Shown,
    pub name: String,
    /// Unpacked, if the server said it.
    pub size: Option<u64>,
    pub state: State,
    /// It can be fetched: somebody said from where.
    pub offered: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerNeeds {
    pub files: Vec<FileView>,
    /// Who keeps the files, as `dl.example.com`.
    pub host: Option<String>,
    /// The server uses more than it could name.
    pub incomplete: bool,
    /// The game is open, and it looked into the folders for such files when
    /// it started.
    pub loaded: bool,
    /// Files in the server's card that are not as they should be, and why.
    pub left_out: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Progress {
    address: String,
    name: String,
    index: usize,
    count: usize,
    received: u64,
    total: Option<u64>,
    /// `download` or `unpack`.
    step: &'static str,
}

fn is_home(ip: IpAddr) -> bool {
    !util::is_public(ip)
}

/// Reads the record, works with it away from the interface's thread, and
/// writes it down again.
async fn with_record<T: Send + 'static>(state: &AppState, work: impl FnOnce(&GamePaths, &mut Record) -> dcmm_core::Result<T> + Send + 'static) -> CmdResult<T> {
    let (game, kept): (GamePaths, PathBuf) = state.run(|m| Ok((m.game()?, m.server_record()))).await?;
    tauri::async_runtime::spawn_blocking(move || {
        let mut record = Record::load(&kept);
        let result = work(&game, &mut record);
        // What it learned about the files is right whatever came of the work.
        if let Err(e) = record.save(&kept) {
            log::warn!("the record of files for servers could not be saved: {e}");
        }
        result.map_err(CmdError::from)
    })
    .await
    .map_err(|e| CmdError::new("internal", format!("the work on the files stopped: {e}")))?
}

/// What a server says about files.
#[derive(Default)]
struct Said {
    needs: Needs,
    /// It runs Deadworks, whose additions to the interface its players need.
    deadworks: bool,
    mods: Vec<CardFile>,
    left_out: Vec<String>,
}

impl Said {
    fn by_rules(rules: &[(String, String)]) -> Option<Said> {
        server_files::read(rules).map(|needs| Said { needs, deadworks: true, ..Said::default() })
    }
}

/// What a server says it needs; `None`: it does not say. One with a card
/// says it there.
async fn needs_of(state: &AppState, address: &str) -> Option<Said> {
    if server_card::is_card(address) {
        // quiet: reading a card says itself why it did not work.
        let card = cards::read(state, address, false).await.ok()?.card;
        let said = Said::by_rules(&card.rules);
        if card.files.is_empty() && card.left_out.is_empty() {
            return said;
        }
        return Some(Said { mods: card.files, left_out: card.left_out, ..said.unwrap_or_default() });
    }
    for _ in 0..2 {
        match ask(address, a2s::rules_request, true).await {
            Ok((_, Response::Rules(list))) => return Said::by_rules(&list),
            Ok(_) => return None,
            Err(reason) => log::debug!("server {address}: no rules: {reason}"),
        }
    }
    None
}

/// Which of these servers run another version of the game: they have one of
/// its own maps, and it is not the one that is here. Joining them ends in the
/// hideout again.
#[tauri::command]
pub async fn servers_of_other_versions(state: TauriState<'_, AppState>, addresses: Vec<String>) -> CmdResult<Vec<String>> {
    let addresses: Vec<String> = addresses.into_iter().take(MOST_ASKED).collect();
    let answers = futures_util::future::join_all(addresses.iter().map(|a| needs_of(&state, a))).await;
    let asked = addresses.len();
    let maps: Vec<(String, Vec<Piece>)> = addresses
        .into_iter()
        .zip(answers)
        .filter_map(|(address, said)| Some((address, said?.needs.pieces.into_iter().filter(server_files::is_the_games).collect::<Vec<_>>())))
        .filter(|(_, maps)| !maps.is_empty())
        .collect();
    if maps.is_empty() {
        log::debug!("{asked} server(s) asked for their version: none names a map of the game");
        return Ok(Vec::new());
    }
    let _one = state.visits.files.lock().await;
    let other = with_record(&state, move |game, record| {
        let mut other = Vec::new();
        for (address, maps) in maps {
            // Reading a map takes a moment, once after each update of the game.
            if maps.iter().map(|m| record.state(game, m)).collect::<dcmm_core::Result<Vec<_>>>()?.contains(&State::OtherGame) {
                other.push(address);
            }
        }
        Ok(other)
    })
    .await?;
    log::info!("{asked} server(s) asked for their version: {} run another one than this game", other.len());
    Ok(other)
}

/// Which files a server needs its players to have, and which of them are here.
/// `None`: it does not say, so it is of another kind.
#[tauri::command]
pub async fn server_needs(state: TauriState<'_, AppState>, address: String) -> CmdResult<Option<ServerNeeds>> {
    let shown = server_card::for_log(&address);
    let Some(Said { needs, deadworks, mods, left_out }) = needs_of(&state, &address).await else {
        log::info!("server {shown} does not say which files it needs");
        return Ok(None);
    };
    // A card is on the internet, and what it names has to be there, too.
    let at_home = if server_card::is_card(&address) {
        false
    } else {
        let (host, port) = a2s::parse_address(&address)?;
        tokio::net::lookup_host((host.trim_matches(['[', ']']), port)).await.is_ok_and(|mut found| found.any(|a| is_home(a.ip())))
    };
    let mut asked = Asked { needs, interface: None, mods, at_home };
    if deadworks {
        match state.http.json(INTERFACE_URL, Duration::from_secs(10 * 60)).await {
            Ok(answer) => match server_files::interface(&answer).filter(|(_, url)| http::is_allowed_host(url)) {
                Some((piece, url)) => {
                    asked.needs.pieces.push(piece);
                    asked.interface = Some(url);
                }
                None => log::warn!("server {shown}: Deadworks' answer about its interface files was not understood"),
            },
            Err(e) => log::info!("server {shown}: goes on without Deadworks' interface files: {}", e.message),
        }
    }

    let _one = state.visits.files.lock().await;
    let pieces = asked.needs.pieces.clone();
    let states = with_record(&state, move |game, record| pieces.iter().map(|p| record.state(game, p)).collect::<dcmm_core::Result<Vec<_>>>()).await?;
    let from = asked.needs.from.clone();
    let (card, mods) = (address.clone(), asked.mods.clone());
    let (mod_states, mods_placed) = state.run(move |m| m.server_mods(&card, &mods)).await?;
    let small = asked.mods.iter().zip(mod_states).map(|(f, state)| FileView { kind: Shown::Mod, name: f.name.clone(), size: Some(f.bytes.len() as u64), state, offered: true });
    let files: Vec<FileView> = asked
        .needs
        .pieces
        .iter()
        .zip(&states)
        .map(|(p, s)| FileView { kind: p.kind.into(), name: p.name.clone(), size: p.size, state: *s, offered: if p.kind == Kind::Interface { asked.interface.is_some() } else { from.is_some() } })
        .chain(small)
        .collect();
    log::info!(
        "server {shown} needs {} file(s), {} of them in its card, {} are here; the others come from {}{}{}",
        files.len(),
        asked.mods.len(),
        files.iter().filter(|f| f.state == State::Here).count(),
        from.as_ref().map_or("nowhere", |u| u.as_str()),
        if asked.needs.incomplete { ", and it uses more than it says" } else { "" },
        if files.iter().any(|f| f.state == State::OtherGame) { "; it runs another version of the game" } else { "" }
    );
    let incomplete = asked.needs.incomplete;
    let loaded = mods_placed && state.run(|m| Ok(m.is_visiting())).await? && hold::game_process_async(&state.manager).await.is_some();
    state.visits.asked.lock().unwrap_or_else(PoisonError::into_inner).insert(address, asked);
    Ok(Some(ServerNeeds { files, host: from.and_then(|u| u.host_str().map(str::to_string)), incomplete, loaded, left_out }))
}

/// The small mods in the card of a server that was asked what it needs.
pub(crate) fn mods_of(state: &AppState, address: &str) -> Vec<CardFile> {
    state.visits.asked.lock().unwrap_or_else(PoisonError::into_inner).get(address).map(|a| a.mods.clone()).unwrap_or_default()
}

/// A server left the list: what its card brought is not used any more.
#[tauri::command]
pub async fn forget_server(state: TauriState<'_, AppState>, address: String) -> CmdResult<()> {
    let shown = server_card::for_log(&address);
    state.visits.asked.lock().unwrap_or_else(PoisonError::into_inner).remove(&address);
    let had = state.run(move |m| m.forget_server(&address)).await?;
    log::info!("server {shown} is forgotten{}", if had { ", and so are the small mods in its card" } else { "" });
    Ok(())
}

/// Reads the card of a server again, right before joining it.
#[tauri::command]
pub async fn server_card(state: TauriState<'_, AppState>, address: String) -> CmdResult<cards::Read> {
    cards::read(&state, &address, true).await
}

/// So long Steam may take to notice that the game was closed.
const NOTICE: Duration = Duration::from_secs(12);

/// Closes the running game, so that it can be started for a server. Steam has
/// to know that it is closed: until then it starts nothing.
#[tauri::command]
pub async fn close_for_server(state: TauriState<'_, AppState>) -> CmdResult<()> {
    let steam_path = state.run(|m| Ok(m.game_status().steam_path)).await?;
    let log = steam_path.as_deref().map(|root| LaunchLog::now(std::path::Path::new(root)));
    let begun = std::time::Instant::now();
    match crate::commands::game::stop_game(state.clone()).await {
        Err(e) if e.code != "not_running" => return Err(e),
        _ => {}
    }
    let mut noticed = false;
    while begun.elapsed() < NOTICE && !noticed {
        tokio::time::sleep(Duration::from_millis(500)).await;
        noticed = hold::game_process_async(&state.manager).await.is_none() && log.as_ref().is_none_or(|l| l.closed(dcmm_core::DEADLOCK_APP_ID));
    }
    if hold::game_process_async(&state.manager).await.is_some() {
        return Err(CmdError::new("stop_game", "Deadlock could not be closed. Close it yourself, then join again."));
    }
    log::info!("Deadlock was closed for a server after {} ms{}", begun.elapsed().as_millis(), if noticed { "" } else { "; Steam has not written that it knows" });
    Ok(())
}

/// Fetches what is missing of the list [`server_needs`] gave for this server.
/// `anyway`: files that may be another build than the server's.
#[tauri::command]
pub async fn fetch_server_files(app: AppHandle, state: TauriState<'_, AppState>, address: String, anyway: Vec<String>) -> CmdResult<()> {
    let asked = state.visits.asked.lock().unwrap_or_else(PoisonError::into_inner).get(&address).cloned();
    let Some(asked) = asked else { return Err(CmdError::invalid("Ask the server first what it needs.")) };
    let _one = state.visits.files.lock().await;
    state.visits.cancel.store(false, Ordering::SeqCst);
    let pieces = asked.needs.pieces.clone();
    let states = with_record(&state, move |game, record| pieces.iter().map(|p| record.state(game, p)).collect::<dcmm_core::Result<Vec<_>>>()).await?;
    let wanted: Vec<Piece> = asked.needs.pieces.iter().zip(states).filter(|(_, s)| matches!(s, State::Missing | State::Older)).map(|(p, _)| p.clone()).collect();
    if wanted.iter().filter_map(|p| p.size).sum::<u64>() > server_files::MOST_TOGETHER {
        return Err(CmdError::invalid("The server wants more than 16 GB of files. DCMM does not fetch that much."));
    }
    let (card, mods) = (address.clone(), asked.mods.clone());
    let (proxy, password, tmp) = state.run(|m| Ok((m.settings().proxy.clone(), m.proxy_password(), m.paths().tmp_dir()))).await?;
    let client = Http::for_servers(&proxy, password.as_deref(), asked.at_home).map_err(CmdError::internal)?;
    let errand = Errand { app: &app, state: &state, client, asked, packed: tmp.join(format!("{}.packed", util::new_id("server"))), anyway };
    let mut result = Ok(());
    for (index, piece) in wanted.iter().enumerate() {
        let told = Progress { address: address.clone(), name: piece.name.clone(), index, count: wanted.len(), received: 0, total: None, step: "download" };
        result = errand.fetch(piece, told).await;
        if let Err(e) = &result {
            log::warn!("server {}: {} was not fetched: {}", server_card::for_log(&address), piece.name, e.message);
            break;
        }
    }
    util::discard_file(&errand.packed);
    if result.is_ok() {
        log::info!("server {}: {} file(s) fetched", server_card::for_log(&address), wanted.len());
        if !mods.is_empty() {
            log::info!("server {}: yes to {} from its card", server_card::for_log(&address), mods.iter().map(|m| m.name.as_str()).collect::<Vec<_>>().join(", "));
            state.run(move |m| m.agree_to_server_mods(&card, &mods)).await?;
        }
    }
    result
}

/// The files of one server, on their way.
struct Errand<'a> {
    app: &'a AppHandle,
    state: &'a AppState,
    client: reqwest::Client,
    asked: Asked,
    /// Where each lies until it is unpacked.
    packed: PathBuf,
    /// Those that may be another build.
    anyway: Vec<String>,
}

impl Errand<'_> {
    fn tell(&self, progress: Progress) {
        if let Err(e) = self.app.emit(EVENT_PROGRESS, progress) {
            log::debug!("the progress of a server's files could not be shown: {e}");
        }
    }

    /// Where a file can be had, packed in one way or the other, and how large
    /// it may be.
    fn places(&self, piece: &Piece) -> CmdResult<(Vec<String>, u64)> {
        match (piece.kind, &self.asked.interface, &self.asked.needs.from) {
            (Kind::Interface, Some(url), _) => Ok((vec![url.clone()], MOST_INTERFACE)),
            (Kind::Map | Kind::Addon, _, Some(from)) => Ok((server_files::PACKED.iter().map(|ending| piece.address(from, ending)).collect(), server_files::MOST_BYTES)),
            _ => Err(CmdError::invalid(format!("The server does not say where to get {}.", piece.name))),
        }
    }

    async fn fetch(&self, piece: &Piece, told: Progress) -> CmdResult<()> {
        let (places, most) = self.places(piece)?;
        let cancelled = || self.state.visits.cancel.load(Ordering::SeqCst);
        let mut from = None;
        for url in &places {
            if cancelled() {
                return Err(CmdError::new(CANCELLED, "Cancelled."));
            }
            let address = reqwest::Url::parse(url).map_err(|e| CmdError::invalid(format!("{url}: {e}")))?;
            http::may_fetch(&address, self.asked.at_home).map_err(|why| CmdError::new("network", why))?;
            let response = self.client.get(address.clone()).send().await.map_err(|e| http::describe(&e, url))?;
            // The other way of packing it, if the host does not have this one.
            if matches!(response.status().as_u16(), 403 | 404 | 410) {
                log::debug!("GET {url}: HTTP {}", response.status().as_u16());
                continue;
            }
            let show = |received: u64, total: Option<u64>| self.tell(Progress { received, total, ..told.clone() });
            let received = http::save_response(response, &self.packed, most, &cancelled, &show).await?;
            log::info!("GET {url} -> {received} bytes");
            self.tell(Progress { received, total: Some(received), step: "unpack", ..told });
            from = address.host_str().map(str::to_string);
            break;
        }
        let Some(from) = from else {
            return Err(CmdError::new("not_found", format!("The server's host does not have {} (any more). Tell the people who run the server.", piece.name)));
        };
        let trust = if self.anyway.contains(&piece.name) { Trust::Whatever } else { Trust::Checked };
        let (piece, packed) = (piece.clone(), self.packed.clone());
        with_record(self.state, move |game, record| server_files::install(game, record, &piece, &packed, &from, trust)).await
    }
}

/// Stops [`fetch_server_files`]; files that are in place already stay.
#[tauri::command]
pub fn cancel_server_files(state: TauriState<'_, AppState>) {
    log::info!("fetching a server's files was cancelled");
    state.visits.cancel.store(true, Ordering::SeqCst);
}

#[derive(Debug, Default, Serialize)]
pub struct ServerFilesKept {
    pub files: usize,
    pub bytes: u64,
}

/// How much of what servers needed is still here.
#[tauri::command]
pub async fn server_files_kept(state: TauriState<'_, AppState>) -> CmdResult<ServerFilesKept> {
    let _one = state.visits.files.lock().await;
    with_record(&state, |game, record| {
        let (files, bytes) = record.ours(game);
        Ok(ServerFilesKept { files, bytes })
    })
    .await
}

/// Takes away the files DCMM fetched for servers, and nothing else.
#[tauri::command]
pub async fn clear_server_files(state: TauriState<'_, AppState>) -> CmdResult<usize> {
    if hold::game_process_async(&state.manager).await.is_some() {
        return Err(CmdError::new("game_running", "Deadlock is running and may be using them. Close it first."));
    }
    let _one = state.visits.files.lock().await;
    let gone = with_record(&state, |game, record| record.clear(game)).await?;
    let mods = state.run(|m| m.forget_server_mods()).await?;
    log::info!("{gone} file(s) for community servers were deleted, and {mods} small mod(s) from their cards are not used any more");
    Ok(gone)
}
