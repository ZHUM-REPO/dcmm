//! Server browser (A2S queries) and Deadlock API statistics.

use crate::commands::game::start_through_steam;
use crate::commands::servers::mods_of;
use crate::error::{CmdError, CmdResult};
use crate::services::opening::{self, Thing};
use crate::services::{cards, hold, http, links};
use crate::state::AppState;
use dcmm_core::a2s::{self, Response, ServerInfo, ServerPlayer};
use dcmm_core::community::{self, CommunityServer};
use dcmm_core::joining::{self, Joining, Outcome};
use dcmm_core::maps::ConsoleLog;
use dcmm_core::manager::PlayableMaps;
use dcmm_core::deadlock_api::{self, Hero, HeroStat, Patch};
use dcmm_core::lineups::{self, Book, Party};
use dcmm_core::place::Place;
use dcmm_core::server_card;
use dcmm_core::{steam, util};
use serde::Serialize;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, State};
use tokio::net::UdpSocket;

const QUERY_TIMEOUT: Duration = Duration::from_millis(1800);

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerStatus {
    pub address: String,
    pub online: bool,
    pub ping_ms: Option<u64>,
    pub info: Option<ServerInfo>,
    /// For one with a card, which says nothing about whether it is on.
    pub card: Option<cards::Read>,
    pub error: Option<String>,
}

/// Sends one kind of question to a server, answers its challenge, and returns
/// the reply with the milliseconds it took; the reason in words otherwise.
/// `strict`: a reply without a challenge before it is not believed (somebody
/// else could have sent it), except from this PC.
pub(super) async fn ask(address: &str, question: fn(Option<[u8; 4]>) -> Vec<u8>, strict: bool) -> Result<(u64, Response), String> {
    let (host, port) = match Place::parse(address).map_err(|e| e.to_string())? {
        Place::Host { host, port } => (host, port),
        Place::Steam(_) => return Err("a server behind Steam's relays answers no questions".into()),
    };
    let lookup = host.trim_matches(['[', ']']);
    let target = tokio::net::lookup_host((lookup, port))
        .await
        .map_err(|e| format!("could not resolve the host name: {e}"))?
        .next()
        .ok_or("the host name has no address")?;
    let bind = if target.is_ipv4() { "0.0.0.0:0" } else { "[::]:0" };
    let attempt = async {
        let socket = UdpSocket::bind(bind).await?;
        socket.connect(target).await?;
        // A list of players can be longer than one ordinary packet.
        let mut buffer = vec![0u8; 16 * 1024];
        let mut challenge = None;
        // At most one challenge round trip.
        for _ in 0..2 {
            let started = Instant::now();
            socket.send(&question(challenge)).await?;
            let len = socket.recv(&mut buffer).await?;
            let elapsed = started.elapsed().as_millis() as u64;
            match a2s::parse_response(&buffer[..len]) {
                Ok(Response::Challenge(c)) => challenge = Some(c),
                Ok(_) if strict && challenge.is_none() && !target.ip().is_loopback() => return Err(std::io::Error::other("the reply did not ask for a challenge first")),
                Ok(reply) => return Ok((elapsed, reply)),
                Err(e) => return Err(std::io::Error::other(e.to_string())),
            }
        }
        Err(std::io::Error::other("the server kept asking for a challenge"))
    };
    match tokio::time::timeout(QUERY_TIMEOUT, attempt).await {
        Ok(answer) => answer.map_err(|e| match e.kind() {
            std::io::ErrorKind::ConnectionRefused => "nothing is listening on that port".to_string(),
            _ => e.to_string(),
        }),
        Err(_) => Err("no reply (offline, or queries are blocked)".into()),
    }
}

/// What the card of a server says.
async fn query_card(state: &AppState, address: String, fresh: bool) -> ServerStatus {
    let (card, error) = match cards::read(state, &address, fresh).await {
        Ok(card) => (Some(card), None),
        Err(e) => (None, Some(e.message)),
    };
    ServerStatus { address, online: false, ping_ms: None, info: None, card, error }
}

async fn query_one(address: String) -> ServerStatus {
    let (ping_ms, info, error) = match ask(&address, a2s::info_request, false).await {
        Ok((ping, Response::Info(info))) => (Some(ping), Some(info), None),
        Ok(_) => (None, None, Some("the server answered another question".to_string())),
        Err(reason) => {
            log::debug!("server {address}: {reason}");
            (None, None, Some(reason))
        }
    };
    ServerStatus { address, online: info.is_some(), ping_ms, info, card: None, error }
}

/// The address of a server, or of its card, in what somebody typed or pasted.
#[tauri::command]
pub fn server_address(text: String) -> CmdResult<String> {
    if let Some(address) = server_card::typed(&text) {
        http::may_read_card(&server_card::source(&address)?.url).map_err(CmdError::invalid)?;
        log::info!("the address of a server card: {}", server_card::for_log(&address));
        return Ok(address);
    }
    // One of a secret page that is not whole: what was typed is not repeated.
    if server_card::is_secret(&text) {
        return Err(CmdError::invalid("This is not the whole link of a secret page. It looks like https://gist.github.com/, a name, and a long number."));
    }
    let (address, place) = Place::read(&text).inspect_err(|e| log::info!("not the address of a server: {e}"))?;
    log::info!("the address of a server: {address}{}", if matches!(place, Place::Steam(_)) { ", behind Valve's relays" } else { "" });
    Ok(address.to_string())
}

/// Queries name, map and player count of each server, and reads the cards of
/// those that have one. `fresh`: cards are read again even if that was a
/// moment ago.
#[tauri::command]
pub async fn query_servers(state: State<'_, AppState>, addresses: Vec<String>, fresh: bool) -> CmdResult<Vec<ServerStatus>> {
    let addresses: Vec<String> = addresses.into_iter().take(64).collect();
    let ask = async |address: String| if server_card::is_card(&address) { query_card(&state, address, fresh).await } else { query_one(address).await };
    let results = futures_util::future::join_all(addresses.into_iter().map(ask)).await;
    let online = results.iter().filter(|r| r.online).count();
    let cards = results.iter().filter(|r| server_card::is_card(&r.address)).count();
    log::info!("server query: {online} of {} answered; {cards} card(s), {} read", results.len() - cards, results.iter().filter(|r| r.card.is_some()).count());
    for status in results.iter().filter(|r| !r.online && r.card.is_none()) {
        log::debug!(
            "server {} did not answer: {}",
            server_card::for_log(&status.address),
            status.error.as_deref().unwrap_or("unknown reason")
        );
    }
    Ok(results)
}

/// The public list of community servers. Without the countries, which come
/// from a list of its own, it is as good.
#[tauri::command]
pub async fn community_servers(state: State<'_, AppState>) -> CmdResult<Vec<CommunityServer>> {
    // Deadworks answers for a minute from what it has, too.
    const FRESH: Duration = Duration::from_secs(60);
    let (steam, registered) = tokio::join!(state.http.json(community::STEAM_URL, FRESH), state.http.json(community::REGISTERED_URL, FRESH));
    let registered = registered.map_err(|e| log::warn!("community servers: no countries: {}", e.message)).ok();
    let all = community::list(&*steam?, registered.as_deref());
    log::info!("community servers: {} on the list, {} with players, {} with a country", all.len(), all.iter().filter(|s| s.players > 0).count(), all.iter().filter(|s| s.country.is_some()).count());
    Ok(all)
}

/// Who is playing on a server right now, best score first.
#[tauri::command]
pub async fn server_players(address: String) -> CmdResult<Vec<ServerPlayer>> {
    match ask(&address, a2s::players_request, false).await {
        Ok((_, Response::Players(players))) => {
            log::debug!("server {address}: {} player(s)", players.len());
            Ok(players)
        }
        Ok(_) => Err(CmdError::new("network", "The server does not say who is playing.")),
        Err(reason) => {
            log::info!("server {address}: the players could not be asked for: {reason}");
            Err(CmdError::new("network", format!("The players could not be asked for: {reason}.")))
        }
    }
}

/// The maps that can be played here, for telling whether a server's map is
/// one of them.
#[tauri::command]
pub async fn playable_maps(state: State<'_, AppState>) -> CmdResult<PlayableMaps> {
    state.run(|m| m.playable_maps()).await
}

/// Joins a server through Steam. A closed game is started for it, with the
/// player's launch options. A running one is told by `steam://connect/...`,
/// and so is one for a server with an open port and a password. A server
/// behind Valve's relays cannot be reached that way, and what else Steam has
/// for telling a running game asks the player first or does nothing: for one
/// of those the game has to be closed. `with_mods` puts the mods in place
/// first, for a server whose map comes from one of them. `files`: the server
/// has files of its own, so the game looks into the folders for those until
/// it is closed, and has the mods only `with_mods`. `asked_at`: where it was
/// asked for them, which for one with a card is the card's address. `name` is
/// for messages.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn connect_server(app: AppHandle, state: State<'_, AppState>, address: String, name: String, password: Option<String>, with_mods: bool, files: bool, asked_at: String) -> CmdResult<()> {
    let place = Place::parse(&address)?;
    let password = password.filter(|p| !p.trim().is_empty());
    let relayed = matches!(place, Place::Steam(_));
    if let Some(password) = password.as_deref().filter(|_| relayed) {
        joining::password_fits(password)?;
    }
    let open = hold::game_process_async(&state.manager).await.is_some();
    if open && relayed {
        return Err(CmdError::new("game_running", "Deadlock is open. Only when DCMM starts it, it goes to a server behind Steam's relays: close it first, or type the command into its console (F7)."));
    }
    if with_mods || files {
        if open {
            log::info!("server {place}: Deadlock is open, so what it loads stays as it is");
        } else {
            state.launching.begin();
            let mods = if files { mods_of(&state, &asked_at) } else { Vec::new() };
            let (placed, trouble) = state
                .run(move |m| {
                    if files {
                        return m.visit_server(with_mods, Some((&asked_at, &mods)));
                    }
                    m.enable_mods()?;
                    Ok((m.deploy()?.deployed, None))
                })
                .await?;
            log::info!("server {place}: {placed} mod file(s) in place before joining");
            if let Some(why) = trouble {
                links::toast(&app, "warning", format!("Something that this server brings could not be put in place, so you play without it: {why}"));
            }
        }
    }
    let (citadel, steam_path, options) = state.run(move |m| Ok((m.game().ok().map(|g| g.citadel()), m.game_status().steam_path, m.settings().launch.args(with_mods)))).await?;
    let at = place.to_string();
    // The log is looked at from here on: what it holds now is older.
    let log = citadel.as_deref().map(ConsoleLog::now);
    let with = if password.is_some() { ", with a password" } else { "" };
    match &place {
        Place::Host { host, port } if open || password.is_some() => {
            log::info!("server {at}: Steam is asked to join it{with}, with the game {}", if open { "open" } else { "closed" });
            let url = steam::connect_url(host, *port, password.as_deref());
            opening::open(Thing::Link(url)).await.map_err(|e| CmdError::new("launch", format!("Steam could not be started ({e}). Is Steam installed?")))?;
        }
        _ => {
            log::info!("server {at}: Deadlock is closed and is started for it{with}");
            let options = joining::arguments(options, &at, password.as_deref());
            start_through_steam(steam_path.as_deref(), &options).await?;
            state.sessions.launched(&options);
        }
    }
    if let Some(log) = log {
        let mut written = place.in_the_log();
        // The game writes numbers where the address has a name.
        if let Place::Host { host, port } = &place {
            match tokio::net::lookup_host((host.trim_matches(['[', ']']), *port)).await {
                Ok(found) => written.extend(found.map(|a| a.to_string())),
                Err(e) => log::debug!("server {at}: its address could not be looked up: {e}"),
            }
        }
        watch_joining(&app, log, Joining::new(written), name, relayed);
    }
    Ok(())
}

/// So long it may take: the game may have to start first.
const JOINING: Duration = Duration::from_secs(4 * 60);

/// Looks into the game's console log for what became of joining a server, and
/// tells the player why it did not work.
fn watch_joining(app: &AppHandle, mut log: ConsoleLog, mut joining: Joining, name: String, relayed: bool) {
    let app = app.clone();
    let mine = app.state::<AppState>().visits.joined.fetch_add(1, Ordering::SeqCst) + 1;
    tauri::async_runtime::spawn(async move {
        let begun = Instant::now();
        let mut seen = false;
        while begun.elapsed() < JOINING {
            tokio::time::sleep(Duration::from_secs(2)).await;
            let state = app.state::<AppState>();
            if state.visits.joined.load(Ordering::SeqCst) != mine {
                log::debug!("joining \"{name}\": another server is being joined");
                return;
            }
            let looked = tauri::async_runtime::spawn_blocking(move || {
                let mut outcome = None;
                let read = log.news(|lines| {
                    if outcome.is_none() {
                        outcome = joining.read(&String::from_utf8_lossy(lines));
                    }
                });
                (log, joining, outcome, read)
            })
            .await;
            let (outcome, read);
            (log, joining, outcome, read) = match looked {
                Ok(all) => all,
                Err(e) => return log::error!("joining \"{name}\": reading the console log crashed: {e}"),
            };
            if let Err(e) = read {
                return log::warn!("joining \"{name}\": the console log cannot be read, so nobody knows how it went: {e}");
            }
            match outcome {
                Some(Outcome::There) => return log::info!("joining \"{name}\": the game is on the server, after {} s", begun.elapsed().as_secs()),
                Some(Outcome::Left) => return log::info!("joining \"{name}\": the game went somewhere else"),
                Some(Outcome::Away(why)) => {
                    log::warn!("joining \"{name}\": the game could not stay there: {why:?}");
                    return links::toast(&app, "warning", why.say(&name, relayed));
                }
                None => {}
            }
            let open = hold::game_process_async(&state.manager).await.is_some();
            if seen && !open {
                return log::info!("joining \"{name}\": Deadlock was closed before it was clear how it went");
            }
            seen |= open;
        }
        log::info!("joining \"{name}\": the game's console log says nothing about it. It is only written with the launch option \"Write a console log\", or when DCMM starts the game for a server");
    });
}

/// Hero list (names, icons) from the Deadlock API, cached for the session.
#[tauri::command]
pub async fn get_heroes(state: State<'_, AppState>) -> CmdResult<Vec<Hero>> {
    if let Ok(cached) = state.heroes.lock() {
        if !cached.is_empty() {
            return Ok(cached.clone());
        }
    }
    match crate::fetch_heroes(&state).await {
        Ok(heroes) => Ok(heroes),
        Err(e) => {
            // Offline: the names the app ships with are enough for the skins
            // page (no portraits). Not cached, so the next call tries again.
            log::warn!(
                "hero list unavailable ({}); using the built-in hero names",
                e.message
            );
            let entries = state.run(|m| Ok(m.heroes().entries())).await?;
            Ok(entries
                .into_iter()
                .map(|(code, name)| Hero {
                    id: 0,
                    name,
                    class_name: format!("hero_{code}"),
                    icon: None,
                    card: None,
                    pose: None,
                    background: None,
                    color: None,
                    role: None,
                })
                .collect())
        }
    }
}

/// The moment so many days ago, to the hour, so that repeated requests hit the
/// cache.
fn since(days: u32) -> i64 {
    (util::now_unix() - i64::from(days.clamp(1, 90)) * 86_400) / 3600 * 3600
}

/// How the line-ups do that a party can get: for each player the heroes they
/// offer in the queue.
#[tauri::command]
pub async fn party_rate(state: State<'_, AppState>, offers: Vec<Vec<u32>>, days: u32, min_badge: Option<u32>) -> CmdResult<Party> {
    let since = since(days);
    let (heroes_url, pairs_url) = (deadlock_api::hero_stats_url(since, min_badge, None), lineups::pairs_url(since, min_badge));
    let ttl = Duration::from_secs(60 * 60);
    let (heroes, pairs) = futures_util::join!(state.http.json(&heroes_url, ttl), state.http.json(&pairs_url, ttl));
    let (heroes, pairs) = (deadlock_api::parse_hero_stats(&*heroes?), lineups::parse_pairs(&*pairs?));
    if heroes.is_empty() || pairs.is_empty() {
        return Err(CmdError::new("network", "The Deadlock API has no matches for this choice. Try a longer time or a wider range of ranks."));
    }
    let party = lineups::rate(&Book::new(&heroes, &pairs), &offers);
    log::info!("party: {} line-up(s) of {} player(s), rated by {} hero(es) and {} pair(s)", party.lineups.len(), offers.len(), heroes.len(), pairs.len());
    Ok(party)
}

/// Win and pick rates per hero over the last `days` days.
#[tauri::command]
pub async fn get_hero_stats(
    state: State<'_, AppState>,
    days: u32,
    min_badge: Option<u32>,
    max_badge: Option<u32>,
) -> CmdResult<Vec<HeroStat>> {
    let url = deadlock_api::hero_stats_url(since(days), min_badge, max_badge);
    let json = state.http.json(&url, Duration::from_secs(15 * 60)).await?;
    Ok(deadlock_api::parse_hero_stats(&json))
}

/// Latest official patch notes.
#[tauri::command]
pub async fn get_patches(state: State<'_, AppState>) -> CmdResult<Vec<Patch>> {
    let json = state
        .http
        .json(&deadlock_api::patches_url(), Duration::from_secs(30 * 60))
        .await?;
    Ok(deadlock_api::parse_patches(&json, 8))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A server that wants its challenge answered first, as most do.
    #[test]
    fn a_challenge_is_answered_before_the_players_come() {
        let server = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        server.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let address = server.local_addr().unwrap().to_string();
        let worker = std::thread::spawn(move || {
            let mut buffer = [0u8; 64];
            let (len, from) = server.recv_from(&mut buffer).unwrap();
            assert_eq!(buffer[..len], a2s::players_request(None)[..]);
            server.send_to(&[0xff, 0xff, 0xff, 0xff, 0x41, 1, 2, 3, 4], from).unwrap();
            let (len, from) = server.recv_from(&mut buffer).unwrap();
            assert_eq!(buffer[..len], a2s::players_request(Some([1, 2, 3, 4]))[..]);
            let mut reply = vec![0xff, 0xff, 0xff, 0xff, 0x44, 1, 0];
            reply.extend_from_slice(b"Ada\0\x07\0\0\0");
            reply.extend_from_slice(&90.0f32.to_le_bytes());
            server.send_to(&reply, from).unwrap();
        });
        let (_, reply) = tauri::async_runtime::block_on(ask(&address, a2s::players_request, true)).unwrap();
        worker.join().unwrap();
        assert_eq!(reply, Response::Players(vec![ServerPlayer { name: "Ada".into(), score: 7, seconds: 90 }]));
    }

    #[test]
    fn a_wrong_address_is_said_in_words() {
        let status = tauri::async_runtime::block_on(query_one("not an address".into()));
        assert!(!status.online && status.error.unwrap().contains("is not the address of a server"));
    }
}
