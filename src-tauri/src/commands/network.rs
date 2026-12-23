//! Settings > Network: the proxy, the file server to download from first, and
//! the connection check.

use crate::error::{CmdError, CmdResult};
use crate::services::net::{self, Finding};
use crate::state::AppState;
use dcmm_core::fileservers;
use dcmm_core::proxy::Proxy;
use serde::Serialize;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, State};

/// One finding of the connection check, as soon as it is known.
const EVENT_CHECK: &str = "network://check";

/// Gives every client the proxy that is set now.
pub async fn use_proxy(state: &AppState) -> CmdResult<()> {
    let (proxy, password) = state.run(|m| Ok((m.settings().proxy.clone(), m.proxy_password()))).await?;
    log::info!("connecting {}", proxy.describe());
    let built = state
        .http
        .set_proxy(&proxy, password.as_deref())
        .and_then(|()| state.updater.set_proxy(&proxy, password.as_deref()));
    built.map_err(|e| CmdError::new("network", format!("this proxy cannot be used: {e}")))
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkState {
    /// A password for the proxy is saved. The password itself is never sent
    /// to the interface.
    pub has_password: bool,
    /// GameBanana's file servers that are up, by name.
    pub servers: Vec<String>,
}

#[tauri::command]
pub async fn network_state(state: State<'_, AppState>) -> CmdResult<NetworkState> {
    let has_password = state.run(|m| Ok(m.proxy_password().is_some())).await?;
    // Without the list the page still works; only the choice is missing.
    let servers = match state.http.json(fileservers::LIST_URL, Duration::from_secs(3600)).await {
        Ok(list) => {
            let mut names: Vec<String> = fileservers::parse(&list).into_iter().map(|s| s.name).collect();
            names.sort();
            names
        }
        Err(_) => Vec::new(),
    };
    Ok(NetworkState { has_password, servers })
}

/// The proxy with the password typed now, else the saved one.
async fn password_for(state: &AppState, typed: Option<String>) -> CmdResult<Option<String>> {
    match typed {
        Some(typed) => Ok(Some(typed).filter(|p| !p.is_empty())),
        None => state.run(|m| Ok(m.proxy_password())).await,
    }
}

/// Saves the proxy and uses it from now on. `password`: `None` keeps the
/// saved one, an empty one removes it.
#[tauri::command]
pub async fn network_save(state: State<'_, AppState>, proxy: Proxy, password: Option<String>) -> CmdResult<dcmm_core::model::Settings> {
    let password = password_for(&state, password).await?;
    let settings = state
        .run(move |m| {
            let settings = dcmm_core::model::Settings { proxy, ..m.settings().clone() };
            m.update_settings(settings)?;
            let keep = password.filter(|_| !m.settings().proxy.user.is_empty());
            m.set_proxy_password(keep)?;
            Ok(m.settings().clone())
        })
        .await?;
    use_proxy(&state).await?;
    Ok(settings)
}

/// Reaches GameBanana with settings that are not saved yet. Returns how long
/// it took in milliseconds.
#[tauri::command]
pub async fn network_test(state: State<'_, AppState>, proxy: Proxy, password: Option<String>) -> CmdResult<u64> {
    let proxy = proxy.sanitized();
    proxy.check()?;
    let password = password_for(&state, password).await?;
    let client = net::with_proxy(reqwest::Client::builder(), &proxy, password.as_deref())
        .and_then(|b| b.connect_timeout(Duration::from_secs(10)).timeout(Duration::from_secs(15)).build())
        .map_err(|e| CmdError::new("network", format!("this proxy cannot be used: {e}")))?;
    let started = Instant::now();
    let answer = client.get(fileservers::LIST_URL).send().await.map_err(|e| crate::services::http::describe(&e, fileservers::LIST_URL))?;
    let ms = started.elapsed().as_millis() as u64;
    match answer.status().as_u16() {
        407 => Err(CmdError::new("network", "The proxy wants a user name and password, or refused the ones entered.")),
        200..=299 => {
            log::info!("connection test {}: GameBanana answered in {ms} ms", proxy.describe());
            Ok(ms)
        }
        status => Err(CmdError::new("network", format!("GameBanana answered with HTTP {status}."))),
    }
}

/// Checks the services DCMM uses one after another.
#[tauri::command]
pub async fn network_check(app: AppHandle, state: State<'_, AppState>) -> CmdResult<Vec<Finding>> {
    let proxy = state.run(|m| Ok(m.settings().proxy.clone())).await?;
    let client = state.http.client();
    log::info!("connection check: starting, {}", proxy.describe());
    let report = move |finding: &Finding| {
        if let Err(e) = app.emit(EVENT_CHECK, finding) {
            log::debug!("could not report a finding: {e}");
        }
    };
    Ok(net::check(&client, &proxy, &report).await)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerTime {
    pub name: String,
    /// `None`: it did not answer.
    pub ms: Option<u64>,
}

/// Measures how long each of GameBanana's file servers takes to answer.
#[tauri::command]
pub async fn network_servers(state: State<'_, AppState>) -> CmdResult<Vec<ServerTime>> {
    let list = state.http.json(fileservers::LIST_URL, Duration::from_secs(600)).await?;
    let servers = fileservers::parse(&list);
    let client = state.http.client();
    let timed = net::time_servers(&client, servers).await;
    log::info!(
        "file servers: {}",
        timed.iter().map(|(name, ms)| format!("{name} {}", ms.map_or("no answer".into(), |ms| format!("{ms} ms")))).collect::<Vec<_>>().join(", ")
    );
    Ok(timed.into_iter().map(|(name, ms)| ServerTime { name, ms }).collect())
}
