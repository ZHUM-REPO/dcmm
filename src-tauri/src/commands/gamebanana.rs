//! Browsing GameBanana.

use crate::error::{CmdError, CmdResult};
use crate::state::AppState;
use dcmm_core::gamebanana::{self, Category, ListQuery, ModDetails, ModPage};
use std::time::Duration;
use tauri::State;

const LIST_TTL: Duration = Duration::from_secs(90);
const DETAILS_TTL: Duration = Duration::from_secs(60);
const CATEGORY_TTL: Duration = Duration::from_secs(6 * 60 * 60);

/// One page of submissions (browse or search).
#[tauri::command]
pub async fn gb_list(state: State<'_, AppState>, query: ListQuery) -> CmdResult<ModPage> {
    let url = gamebanana::list_url(&query)?;
    let json = state.http.json(&url, LIST_TTL).await?;
    if let Some(code) = json.get("_sErrorCode").and_then(|c| c.as_str()) {
        let message = json
            .get("_sErrorMessage")
            .and_then(|m| m.as_str())
            .unwrap_or(code);
        return Err(CmdError::new("gamebanana", format!("GameBanana: {message}")));
    }
    Ok(gamebanana::parse_page(&json, &query.model, query.page.max(1)))
}

/// Full details of one submission, including its files.
#[tauri::command]
pub async fn gb_details(state: State<'_, AppState>, model: String, id: u64) -> CmdResult<ModDetails> {
    let url = gamebanana::details_url(&model, id)?;
    let json = state.http.json(&url, DETAILS_TTL).await?;
    Ok(gamebanana::parse_details(&json, gamebanana::check_model(&model)?)?)
}

/// Category tree of a section (Skins > hero, HUD, ...).
#[tauri::command]
pub async fn gb_categories(state: State<'_, AppState>, model: String) -> CmdResult<Vec<Category>> {
    let url = gamebanana::categories_url(&model)?;
    let json = state.http.json(&url, CATEGORY_TTL).await?;
    Ok(gamebanana::parse_categories(&json))
}
