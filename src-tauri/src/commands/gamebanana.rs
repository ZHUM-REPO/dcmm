//! Browsing GameBanana.

use crate::error::{CmdError, CmdResult};
use crate::state::AppState;
use dcmm_core::gamebanana::{self, Category, Facts, ListQuery, ModDetails, ModPage, ScanState};
use dcmm_core::model::InstalledMod;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;
use std::time::Duration;
use tauri::State;

const LIST_TTL: Duration = Duration::from_secs(90);
const DETAILS_TTL: Duration = Duration::from_secs(60);
const FACTS_TTL: Duration = Duration::from_secs(600);
const CATEGORY_TTL: Duration = Duration::from_secs(6 * 60 * 60);

async fn fetch_page(state: &AppState, query: &ListQuery) -> CmdResult<ModPage> {
    let url = gamebanana::list_url(query)?;
    let json = state.http.json(&url, LIST_TTL).await?;
    if let Some(code) = json.get("_sErrorCode").and_then(|c| c.as_str()) {
        let message = json
            .get("_sErrorMessage")
            .and_then(|m| m.as_str())
            .unwrap_or(code);
        return Err(CmdError::new("gamebanana", format!("GameBanana: {message}")));
    }
    let mut page = gamebanana::parse_page(&json, &query.model, query.page.max(1));
    page.full_text = query.uses_full_text();
    Ok(page)
}

/// Whether a search by name that found nothing should be repeated as a
/// full-text search: only when no category narrows it, because full-text
/// results cannot be kept inside a category.
fn falls_back_to_full_text(query: &ListQuery, found: &ModPage) -> bool {
    found.total == 0
        && query.search_text().is_some()
        && !query.full_text
        && query.category_id.is_none_or(|c| c == 0)
        // The full-text search knows no author: an author's page stays empty instead.
        && query.author_id.is_none()
        && !query.featured
}

/// One page of submissions (browse or search).
///
/// A search text is matched against names first, which keeps the chosen sort
/// order and category working. If no name contains it, the same page of
/// GameBanana's full-text search is returned instead (`full_text` is set).
#[tauri::command]
pub async fn gb_list(state: State<'_, AppState>, query: ListQuery) -> CmdResult<ModPage> {
    let page = fetch_page(&state, &query).await?;
    if !falls_back_to_full_text(&query, &page) {
        return Ok(page);
    }
    let full_text = ListQuery {
        full_text: true,
        ..query.clone()
    };
    log::debug!(
        "no name contains {:?}; asking GameBanana's full-text search",
        query.search_text().unwrap_or_default()
    );
    fetch_page(&state, &full_text).await
}

/// Full details of one submission, including its files.
pub(crate) async fn details(state: &AppState, model: &str, id: u64) -> CmdResult<ModDetails> {
    let model = gamebanana::check_model(model)?;
    let url = gamebanana::details_url(model, id)?;
    let json = state.http.json(&url, DETAILS_TTL).await?;
    let mut details = gamebanana::parse_details(&json, model)?;
    if model == "Wip" && details.files.is_empty() {
        // The profile page of a work in progress lists no files; they come
        // from a second request. Many works in progress have none at all.
        let url = gamebanana::files_url(model, id)?;
        match state.http.json(&url, DETAILS_TTL).await {
            Ok(json) => {
                details.files = gamebanana::parse_files(&json);
                log::debug!("work in progress {id}: {} file(s)", details.files.len());
            }
            Err(e) => log::warn!("the files of work in progress {id} could not be read: {}", e.message),
        }
    }
    Ok(details)
}

/// Full details of one submission, including its files.
#[tauri::command]
pub async fn gb_details(state: State<'_, AppState>, model: String, id: u64) -> CmdResult<ModDetails> {
    details(&state, &model, id).await
}

/// The download counts and scan results of several submissions of one section.
/// A list that names a submission GameBanana no longer has is refused as a
/// whole, so a refused list is halved and asked again; what stays unknown is
/// left out.
#[tauri::command]
pub async fn gb_facts(state: State<'_, AppState>, model: String, ids: Vec<u64>) -> CmdResult<HashMap<u64, Facts>> {
    let mut ids = ids;
    ids.sort_unstable();
    ids.dedup();
    ids.truncate(200);
    let (answers, requests) = about_many(&state, &model, &ids, gamebanana::facts_url).await?;
    let facts: HashMap<u64, Facts> = answers.iter().flat_map(|json| gamebanana::parse_facts(json)).collect();
    let worse = facts.values().filter(|f| f.scan.as_ref().is_some_and(|s| s.state != ScanState::Clean)).count();
    log::debug!("facts about {model}: {} of {} id(s) in {requests} request(s), {worse} with a file that was not scanned or not passed", facts.len(), ids.len());
    Ok(facts)
}

/// Asks about many submissions of one section, as many in a request as
/// GameBanana takes, and halves a list it refuses. Returns the answers and how
/// many requests they took.
async fn about_many(state: &AppState, model: &str, ids: &[u64], url: fn(&str, &[u64]) -> dcmm_core::Result<String>) -> CmdResult<(Vec<Arc<Value>>, usize)> {
    let mut answers = Vec::new();
    let mut waiting: Vec<Vec<u64>> = ids.chunks(gamebanana::FACTS_PER_REQUEST).map(<[u64]>::to_vec).collect();
    let mut requests = 0;
    while let Some(chunk) = waiting.pop() {
        // A bound on the halving, whatever GameBanana answers.
        if requests >= 24 {
            log::warn!("asking about {model}: stopped after {requests} requests, {} id(s) unanswered", chunk.len());
            break;
        }
        requests += 1;
        match state.http.json(&url(model, &chunk)?, FACTS_TTL).await {
            Ok(json) => answers.push(json),
            Err(error) if chunk.len() > 1 => {
                log::debug!("asking about {} {model} id(s) at once was refused ({}); asking for each half", chunk.len(), error.message);
                let (left, right) = chunk.split_at(chunk.len() / 2);
                waiting.push(left.to_vec());
                waiting.push(right.to_vec());
            }
            Err(error) => log::debug!("no answer about {model} {}: {}", chunk[0], error.message),
        }
    }
    Ok((answers, requests))
}

/// Which of these mods GameBanana marks as NSFW, by their ids in the library.
/// Nobody waits for it in vain: without an answer there are none.
pub async fn marked_nsfw(state: &AppState, mods: &[InstalledMod]) -> Vec<String> {
    let mut asked: BTreeMap<&str, Vec<u64>> = BTreeMap::new();
    for (model, item) in mods.iter().filter(|m| !m.nsfw).filter_map(|m| m.source.gamebanana_item()) {
        asked.entry(model).or_default().push(item);
    }
    let mut marked = BTreeSet::new();
    for (model, mut ids) in asked {
        ids.sort_unstable();
        ids.dedup();
        match about_many(state, model, &ids, gamebanana::ratings_url).await {
            Ok((answers, requests)) => {
                let found: Vec<u64> = answers.iter().flat_map(|json| gamebanana::parse_ratings(json)).collect();
                log::debug!("NSFW marks: {} of {} {model} id(s) have one, {requests} request(s)", found.len(), ids.len());
                marked.extend(found.into_iter().map(|id| (model.to_string(), id)));
            }
            Err(e) => log::warn!("NSFW marks of {model}: {}", e.message),
        }
    }
    let is_marked = |m: &InstalledMod| m.source.gamebanana_item().is_some_and(|(model, item)| marked.contains(&(model.to_string(), item)));
    mods.iter().filter(|m| !m.nsfw && is_marked(m)).map(|m| m.id.clone()).collect()
}

/// GameBanana's own top lists for Deadlock (today, week, month, ...).
#[tauri::command]
pub async fn gb_top(state: State<'_, AppState>) -> CmdResult<Vec<gamebanana::TopSub>> {
    let json = state.http.json(&gamebanana::top_subs_url(), LIST_TTL).await?;
    let top = gamebanana::parse_top_subs(&json);
    log::debug!("top lists: {} entries", top.len());
    Ok(top)
}

/// One page of the collections made for Deadlock.
#[tauri::command]
pub async fn gb_collections(state: State<'_, AppState>, query: gamebanana::CollectionQuery) -> CmdResult<gamebanana::CollectionPage> {
    let url = gamebanana::collections_url(&query);
    let json = state.http.json(&url, LIST_TTL).await?;
    let page = gamebanana::parse_collections(&json, query.page.max(1));
    log::debug!("collections page {}: {} of {}", page.page, page.records.len(), page.total);
    Ok(page)
}

/// One collection's own page: name, description, author.
#[tauri::command]
pub async fn gb_collection(state: State<'_, AppState>, id: u64) -> CmdResult<gamebanana::Collection> {
    let json = state.http.json(&gamebanana::collection_url(id), DETAILS_TTL).await?;
    Ok(gamebanana::parse_collection_details(&json)?)
}

/// One page of a collection's items (15 to a page).
#[tauri::command]
pub async fn gb_collection_items(state: State<'_, AppState>, id: u64, page: u32) -> CmdResult<gamebanana::CollectionItems> {
    let json = state.http.json(&gamebanana::collection_items_url(id, page), DETAILS_TTL).await?;
    let items = gamebanana::parse_collection_items(&json, page.max(1));
    log::debug!("collection {id} page {page}: {} usable, {} other, {} in all", items.records.len(), items.other, items.total);
    Ok(items)
}

/// A GameBanana member's profile, for an author's page.
#[tauri::command]
pub async fn gb_author(state: State<'_, AppState>, id: u64) -> CmdResult<gamebanana::Author> {
    let json = state.http.json(&gamebanana::member_url(id), DETAILS_TTL).await?;
    let author = gamebanana::parse_author(&json)?;
    log::debug!("author {id}: {} ({} submissions)", author.name, author.submissions);
    Ok(author)
}

/// The author's update notes (changelog) of one submission.
#[tauri::command]
pub async fn gb_updates(state: State<'_, AppState>, model: String, id: u64) -> CmdResult<gamebanana::UpdateNotes> {
    let url = gamebanana::updates_url(&model, id)?;
    let json = state.http.json(&url, DETAILS_TTL).await?;
    let notes = gamebanana::parse_updates(&json);
    log::debug!("{model} {id}: {} of {} update note(s) read", notes.records.len(), notes.total);
    Ok(notes)
}

/// One page of the comments on a submission, the most popular first.
#[tauri::command]
pub async fn gb_posts(state: State<'_, AppState>, model: String, id: u64, page: u32) -> CmdResult<gamebanana::PostPage> {
    let url = gamebanana::posts_url(&model, id, page)?;
    let json = state.http.json(&url, DETAILS_TTL).await?;
    let posts = gamebanana::parse_posts(&json, page.max(1));
    log::debug!("{model} {id}: comments page {page}: {} of {}", posts.records.len(), posts.total);
    Ok(posts)
}

/// Category tree of a section (Skins > hero, HUD, ...).
#[tauri::command]
pub async fn gb_categories(state: State<'_, AppState>, model: String) -> CmdResult<Vec<Category>> {
    let url = gamebanana::categories_url(&model)?;
    let json = state.http.json(&url, CATEGORY_TTL).await?;
    Ok(gamebanana::parse_categories(&json))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_unnarrowed_name_search_without_results_falls_back() {
        let empty = ModPage::default();
        let some = ModPage {
            total: 3,
            ..ModPage::default()
        };
        let search = |text: &str| ListQuery {
            search: Some(text.into()),
            ..ListQuery::default()
        };
        assert!(falls_back_to_full_text(&search("skin haze"), &empty));
        assert!(!falls_back_to_full_text(&search("haze"), &some), "names matched");
        assert!(!falls_back_to_full_text(&ListQuery::default(), &empty), "nothing was searched");
        assert!(!falls_back_to_full_text(&search("   "), &empty));
        // Full-text results cannot be kept inside a category.
        let narrowed = ListQuery {
            category_id: Some(33295),
            ..search("skin haze")
        };
        assert!(!falls_back_to_full_text(&narrowed, &empty));
        // Already a full-text query: nothing left to fall back to.
        let full = ListQuery {
            full_text: true,
            ..search("skin haze")
        };
        assert!(!falls_back_to_full_text(&full, &empty));
    }
}
