//! Server browser (A2S queries) and Deadlock API statistics.

use crate::error::{CmdError, CmdResult};
use crate::state::AppState;
use dcmm_core::a2s::{self, Response, ServerInfo};
use dcmm_core::deadlock_api::{self, Hero, HeroStat, Patch};
use dcmm_core::{steam, util};
use serde::Serialize;
use std::time::{Duration, Instant};
use tauri::{AppHandle, State};
use tauri_plugin_opener::OpenerExt;
use tokio::net::UdpSocket;

const QUERY_TIMEOUT: Duration = Duration::from_millis(1800);

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerStatus {
    pub address: String,
    pub online: bool,
    pub ping_ms: Option<u64>,
    pub info: Option<ServerInfo>,
    pub error: Option<String>,
}

async fn query_one(address: String) -> ServerStatus {
    let offline = |address: String, error: String| ServerStatus {
        address,
        online: false,
        ping_ms: None,
        info: None,
        error: Some(error),
    };
    let (host, port) = match a2s::parse_address(&address) {
        Ok(parsed) => parsed,
        Err(e) => return offline(address, e.to_string()),
    };
    let lookup = host.trim_matches(['[', ']']).to_string();
    let target = match tokio::net::lookup_host((lookup.as_str(), port)).await {
        Ok(mut found) => match found.next() {
            Some(addr) => addr,
            None => return offline(address, "the host name has no address".into()),
        },
        Err(e) => return offline(address, format!("could not resolve the host name: {e}")),
    };
    let bind = if target.is_ipv4() { "0.0.0.0:0" } else { "[::]:0" };
    let attempt = async {
        let socket = UdpSocket::bind(bind).await?;
        socket.connect(target).await?;
        let mut buffer = [0u8; 1400];
        let mut challenge = None;
        // At most one challenge round trip.
        for _ in 0..2 {
            let started = Instant::now();
            socket.send(&a2s::info_request(challenge)).await?;
            let len = socket.recv(&mut buffer).await?;
            let elapsed = started.elapsed().as_millis() as u64;
            match a2s::parse_response(&buffer[..len]) {
                Ok(Response::Info(info)) => return Ok((elapsed, info)),
                Ok(Response::Challenge(c)) => challenge = Some(c),
                Err(e) => return Err(std::io::Error::other(e.to_string())),
            }
        }
        Err(std::io::Error::other("the server kept asking for a challenge"))
    };
    match tokio::time::timeout(QUERY_TIMEOUT, attempt).await {
        Ok(Ok((ping, info))) => ServerStatus {
            address,
            online: true,
            ping_ms: Some(ping),
            info: Some(info),
            error: None,
        },
        Ok(Err(e)) => {
            let reason = match e.kind() {
                std::io::ErrorKind::ConnectionRefused => {
                    "nothing is listening on that port".to_string()
                }
                _ => e.to_string(),
            };
            offline(address, reason)
        }
        Err(_) => offline(address, "no reply (offline, or queries are blocked)".into()),
    }
}

/// Queries name, map and player count of each server.
#[tauri::command]
pub async fn query_servers(addresses: Vec<String>) -> Vec<ServerStatus> {
    let addresses: Vec<String> = addresses.into_iter().take(64).collect();
    let results = futures_util::future::join_all(addresses.into_iter().map(query_one)).await;
    let online = results.iter().filter(|r| r.online).count();
    log::info!("server query: {online} of {} answered", results.len());
    for status in results.iter().filter(|r| !r.online) {
        log::debug!(
            "server {} did not answer: {}",
            status.address,
            status.error.as_deref().unwrap_or("unknown reason")
        );
    }
    results
}

/// Joins a server through Steam (`steam://connect/...`).
#[tauri::command]
pub fn connect_server(app: AppHandle, address: String, password: Option<String>) -> CmdResult<()> {
    let (host, port) = a2s::parse_address(&address)?;
    let url = steam::connect_url(&host, port, password.as_deref());
    log::info!("connecting to server {host}:{port}");
    app.opener().open_url(url, None::<&str>).map_err(|e| {
        CmdError::new(
            "launch",
            format!("Steam could not be started ({e}). Is Steam installed?"),
        )
    })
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

/// Win and pick rates per hero over the last `days` days.
#[tauri::command]
pub async fn get_hero_stats(
    state: State<'_, AppState>,
    days: u32,
    min_badge: Option<u32>,
    max_badge: Option<u32>,
) -> CmdResult<Vec<HeroStat>> {
    // Round to the hour so repeated requests hit the cache.
    let now = util::now_unix();
    let since = (now - i64::from(days.clamp(1, 90)) * 86_400) / 3600 * 3600;
    let url = deadlock_api::hero_stats_url(since, min_badge, max_badge);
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
