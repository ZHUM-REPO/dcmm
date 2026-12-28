//! The lists everybody can fill together: what people say about the files of
//! mods.

use crate::error::{CmdError, CmdResult};
use crate::services::commons;
use crate::state::AppState;
use dcmm_core::commons::{Kind, Said, Votes};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::time::Duration;
use tauri::State;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommonsState {
    /// Where the server is; `None`: there is none.
    pub server: Option<String>,
    /// What was said on this PC, by the number of the file.
    pub said: BTreeMap<u64, Said>,
}

#[tauri::command]
pub fn commons_state(state: State<'_, AppState>) -> CommonsState {
    CommonsState { server: state.commons.address(), said: state.commons.own().said.clone() }
}

/// What people say about these files; nothing unless that is switched on.
#[tauri::command]
pub async fn commons_votes(state: State<'_, AppState>, files: Vec<u64>) -> CmdResult<BTreeMap<u64, Votes>> {
    if state.commons.address().is_none() || !state.run(|m| Ok(m.settings().commons.reports)).await? {
        log::debug!("shared lists: off, {} file(s) not asked about", files.len());
        return Ok(BTreeMap::new());
    }
    commons::votes(&state, &files).await
}

/// The file of a mod that something is said about.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct About {
    pub file: u64,
    pub model: String,
    pub item_id: u64,
    pub mod_name: String,
    pub file_name: String,
}

#[derive(Debug, Serialize)]
pub struct Told {
    pub votes: Votes,
    pub said: BTreeMap<u64, Said>,
}

/// Says how a file works; without a `kind`, what was said is taken back.
#[tauri::command]
pub async fn commons_say(state: State<'_, AppState>, about: About, kind: Option<Kind>) -> CmdResult<Told> {
    if about.file == 0 || about.item_id == 0 {
        return Err(CmdError::new("commons", "This file has no page on GameBanana, so nobody else can know which one is meant."));
    }
    let About { file, model, item_id, mod_name, file_name } = about;
    let said = kind.map(|kind| (kind, Said { kind, model, item_id, mod_name, file_name, build: 0, at: 0 }));
    let votes = commons::say(&state, file, said).await?;
    Ok(Told { votes, said: state.commons.own().said.clone() })
}

/// How often, and how long each time, the server is waited for when it wants
/// a moment: it counts what comes in within a minute.
const WAITS: usize = 5;
const A_MOMENT: Duration = Duration::from_secs(15);

/// Takes back everything that was said. What the server did not take back
/// stays in the list, to be tried again.
#[tauri::command]
pub async fn commons_take_back(state: State<'_, AppState>) -> CmdResult<BTreeMap<u64, Said>> {
    let files: Vec<u64> = state.commons.own().said.keys().copied().collect();
    log::info!("shared lists: taking back what was said about {} file(s)", files.len());
    let mut waits = 0;
    for file in files {
        while let Err(e) = commons::say(&state, file, None).await {
            if e.code != commons::BUSY || waits == WAITS {
                return Err(e);
            }
            waits += 1;
            tokio::time::sleep(A_MOMENT).await;
        }
        waits = 0;
    }
    Ok(state.commons.own().said.clone())
}
