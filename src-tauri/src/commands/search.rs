//! "Find a broken mod": the rounds of the search (see `dcmm_core::search`).

use crate::error::{CmdError, CmdResult};
use crate::state::{running_game_of, snapshot, AppState, LibraryState};
use dcmm_core::search::SearchView;
use dcmm_core::Manager;
use serde::Serialize;
use tauri::State;

/// Error code of a step that needs the game closed.
const GAME_RUNNING: &str = "game_running";

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchChanged {
    search: Option<SearchView>,
    library: LibraryState,
    /// The answer did not count: mods were switched by hand, and the round
    /// was set up again.
    again: bool,
}

/// Changes the search and puts its round into the game folder. Always, not
/// only with "Apply changes automatically": a round that is not in the game
/// would get a wrong answer.
async fn step(state: &AppState, change: impl FnOnce(&mut Manager) -> dcmm_core::Result<bool> + Send + 'static) -> CmdResult<SearchChanged> {
    let outcome = state
        .run(move |m| {
            if running_game_of(m).is_some() {
                return Ok(None);
            }
            let counted = change(m)?;
            m.deploy()?;
            Ok(Some(SearchChanged {
                search: m.search(),
                library: snapshot(m, None),
                again: !counted,
            }))
        })
        .await?;
    outcome.ok_or_else(|| CmdError::new(GAME_RUNNING, "Close Deadlock first: mods cannot be switched while it runs."))
}

#[tauri::command]
pub async fn search_state(state: State<'_, AppState>) -> CmdResult<Option<SearchView>> {
    state.run(|m| Ok(m.search())).await
}

#[tauri::command]
pub async fn search_start(state: State<'_, AppState>, ids: Vec<String>) -> CmdResult<SearchChanged> {
    step(&state, move |m| m.start_search(&ids).map(|()| true)).await
}

/// Is the problem still there?
#[tauri::command]
pub async fn search_answer(state: State<'_, AppState>, broken: bool) -> CmdResult<SearchChanged> {
    step(&state, move |m| m.answer_search(broken)).await
}

#[tauri::command]
pub async fn search_undo(state: State<'_, AppState>) -> CmdResult<SearchChanged> {
    step(&state, |m| m.undo_search().map(|()| true)).await
}

/// Ends the search and puts the mods back; `keep_off`: without the ones
/// that were found.
#[tauri::command]
pub async fn search_end(state: State<'_, AppState>, keep_off: bool) -> CmdResult<SearchChanged> {
    step(&state, move |m| m.end_search(keep_off).map(|()| true)).await
}
