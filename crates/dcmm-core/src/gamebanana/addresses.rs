//! Addresses of GameBanana's API and pages, and what is asked for with them.

use crate::error::{Error, Result};
use crate::GAMEBANANA_GAME_ID;
use serde::{Deserialize, Serialize};

pub const API_BASE: &str = "https://gamebanana.com/apiv11";

/// Sections of GameBanana that hold installable Deadlock content.
/// GameBanana's sections DCMM lists: mods, sounds and works in progress.
pub(crate) const MODELS: [&str; 3] = ["Mod", "Sound", "Wip"];

/// Fields requested for list views.
const LIST_FIELDS: &str = "_idRow,_sName,_sProfileUrl,_tsDateAdded,_tsDateModified,_tsDateUpdated,\
_nLikeCount,_nViewCount,_bHasFiles,_bIsNsfw,_bHasContentRatings,_aSubmitter,_aPreviewMedia,\
_aRootCategory,_aSubCategory";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Sort {
    /// GameBanana's own ordering (recently modified first).
    #[default]
    Default,
    Newest,
    Updated,
    Likes,
    Views,
    Downloads,
    /// Longest on GameBanana first.
    Oldest,
    /// By name, A to Z.
    Name,
    /// By name, Z to A.
    NameReverse,
    /// Most comments first.
    Comments,
    /// The mods somebody commented on most recently first.
    LatestComment,
}

impl Sort {
    /// `_sSort` of the list endpoint (`Mod/Index`).
    fn token(self) -> Option<&'static str> {
        match self {
            Sort::Default => None,
            Sort::Newest => Some("Generic_Newest"),
            Sort::Updated => Some("Generic_LatestModified"),
            Sort::Likes => Some("Generic_MostLiked"),
            Sort::Views => Some("Generic_MostViewed"),
            Sort::Downloads => Some("Generic_MostDownloaded"),
            Sort::Oldest => Some("Generic_Oldest"),
            Sort::Name => Some("Generic_Alphabetically"),
            Sort::NameReverse => Some("Generic_ReverseAlphabetically"),
            Sort::Comments => Some("Generic_MostCommented"),
            Sort::LatestComment => Some("Generic_LatestComment"),
        }
    }

    /// `_sOrder` of the full-text search endpoint, which knows only four
    /// orders (and ignores `_sSort`): likes, views and downloads all become
    /// its popularity score.
    fn search_order(self) -> Option<&'static str> {
        match self {
            Sort::Default => None,
            Sort::Newest => Some("date"),
            Sort::Updated => Some("udate"),
            Sort::Likes | Sort::Views | Sort::Downloads | Sort::Comments => Some("popularity"),
            // Nothing there orders by name, age or the latest comment.
            Sort::Oldest | Sort::Name | Sort::NameReverse | Sort::LatestComment => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ListQuery {
    pub model: String,
    pub page: u32,
    pub per_page: u32,
    pub sort: Sort,
    pub category_id: Option<u64>,
    /// Text to look for. By default it is matched against submission names,
    /// which keeps the sort order and the category filter working.
    pub search: Option<String>,
    /// Use GameBanana's full-text search for `search` instead: it also looks
    /// at descriptions and authors and ranks by relevance, but it cannot be
    /// narrowed to a category and has its own, coarser orders.
    pub full_text: bool,
    /// Only submissions of this GameBanana member (an author's page).
    pub author_id: Option<u64>,
    /// Only submissions GameBanana's staff featured.
    pub featured: bool,
}

impl Default for ListQuery {
    fn default() -> Self {
        ListQuery {
            model: "Mod".into(),
            page: 1,
            per_page: 24,
            sort: Sort::Default,
            category_id: None,
            search: None,
            full_text: false,
            author_id: None,
            featured: false,
        }
    }
}

impl ListQuery {
    /// The text to look for, trimmed; `None` when there is none.
    pub fn search_text(&self) -> Option<&str> {
        self.search.as_deref().map(str::trim).filter(|s| !s.is_empty())
    }

    /// Whether this query runs against the full-text search endpoint.
    pub fn uses_full_text(&self) -> bool {
        self.full_text && self.search_text().is_some()
    }
}

/// Only known section names may be interpolated into request paths.
pub fn check_model(model: &str) -> Result<&'static str> {
    MODELS
        .iter()
        .copied()
        .find(|m| m.eq_ignore_ascii_case(model))
        .ok_or_else(|| Error::invalid(format!("unknown GameBanana section: {model}")))
}

fn encode(value: &str) -> String {
    crate::util::percent_encode(value, "")
}

fn query(pairs: &[(&str, String)]) -> String {
    pairs
        .iter()
        .map(|(k, v)| format!("{}={}", encode(k), encode(v)))
        .collect::<Vec<_>>()
        .join("&")
}

/// The name filter's own syntax is `contains,<text>`: a comma in the text
/// would end it, so only what stands before the first comma is sent.
fn name_filter(text: &str) -> String {
    let text = text.split(',').next().unwrap_or("").trim();
    format!("contains,{text}")
}

/// URL for browsing or searching submissions.
///
/// * No text: the list endpoint, with category and sort order.
/// * Text: the same list endpoint with a name filter, so category and sort
///   order still apply. GameBanana matches the text as one piece, anywhere in
///   the name ("haze skin" finds "Thicc Smoke (Haze skin)" but not "Skin for
///   Haze").
/// * Text with [`ListQuery::full_text`]: the search endpoint. It ignores the
///   category and `_sSort`; the order is passed as `_sOrder`.
///
/// (Checked against the live API on 16 December 2026.)
pub fn list_url(q: &ListQuery) -> Result<String> {
    let model = check_model(&q.model)?;
    let game = GAMEBANANA_GAME_ID.to_string();
    let per_page = q.per_page.clamp(1, 50).to_string();
    let page = q.page.max(1).to_string();
    let search = q.search_text();
    let full_text = q.uses_full_text();

    let mut pairs: Vec<(&str, String)> = Vec::new();
    if let (Some(text), true) = (search, full_text) {
        // The search endpoint needs the game and section spelled out twice.
        pairs.push(("_sSearchString", text.to_string()));
        pairs.push(("_sModelName", model.to_string()));
        pairs.push(("_aFilters[itemtype]", model.to_string()));
    }
    pairs.push(("_idGameRow", game.clone()));
    pairs.push(("_aFilters[Generic_Game]", game));
    pairs.push(("_nPerpage", per_page));
    pairs.push(("_nPage", page));
    pairs.push(("_csvProperties", LIST_FIELDS.to_string()));
    if full_text {
        if let Some(order) = q.sort.search_order() {
            pairs.push(("_sOrder", order.to_string()));
        }
    } else {
        if let Some(text) = search {
            pairs.push(("_aFilters[Generic_Name]", name_filter(text)));
        }
        if let Some(category) = q.category_id.filter(|c| *c > 0) {
            pairs.push(("_aFilters[Generic_Category]", category.to_string()));
        }
        if let Some(author) = q.author_id.filter(|a| *a > 0) {
            pairs.push(("_aFilters[Generic_Submitter]", author.to_string()));
        }
        if q.featured {
            pairs.push(("_aFilters[Generic_WasFeatured]", "true".to_string()));
        }
        if let Some(token) = q.sort.token() {
            pairs.push(("_sSort", token.to_string()));
        }
    }

    let path = if full_text {
        "Util/Search/Results".to_string()
    } else {
        format!("{model}/Index")
    };
    Ok(format!("{API_BASE}/{path}?{}", query(&pairs)))
}

/// URL of the full profile of one submission.
pub fn details_url(model: &str, id: u64) -> Result<String> {
    Ok(format!("{API_BASE}/{}/{id}/ProfilePage", check_model(model)?))
}

/// URL returning just the file list (used by the update checker, and for
/// works in progress, whose profile page carries no files).
pub fn files_url(model: &str, id: u64) -> Result<String> {
    let model = check_model(model)?;
    // Only mods have a version of their own. Asking for that of a sound or a
    // work in progress is an error (seen on GameBanana in December 2026).
    let version = if model == "Mod" { "_sVersion," } else { "" };
    // And a work in progress has nothing that it needs.
    let needs = if model == "Wip" { "" } else { "_aRequirements," };
    Ok(format!(
        "{API_BASE}/{model}/{id}?_csvProperties=_idRow,_sName,{version}_aFiles,{needs}_tsDateUpdated,_bIsTrashed,_bIsWithheld,_bIsPrivate"
    ))
}

/// How many submissions one request for [`facts_url`] or [`ratings_url`] may name.
pub const FACTS_PER_REQUEST: usize = 50;

/// URL that asks for the download counts and the files (with what the scan
/// says about them) of several submissions of one section at once. Checked
/// against the live API on 17 and 26 December 2026: up to 50 ids work, and one
/// id that does not exist fails the whole request.
pub fn facts_url(model: &str, ids: &[u64]) -> Result<String> {
    multi_url(model, ids, "_idRow,_nDownloadCount,_aFiles")
}

/// URL that asks which of several submissions have a content rating: what
/// the store's list marks as NSFW. The list calls it `_bHasContentRatings`; here
/// only `_bIsNsfw` is known (checked against the live API on 29 December 2026).
pub fn ratings_url(model: &str, ids: &[u64]) -> Result<String> {
    multi_url(model, ids, "_idRow,_bIsNsfw")
}

fn multi_url(model: &str, ids: &[u64], fields: &str) -> Result<String> {
    let model = check_model(model)?;
    if ids.is_empty() || ids.len() > FACTS_PER_REQUEST {
        return Err(Error::invalid(format!("between 1 and {FACTS_PER_REQUEST} ids are needed, not {}", ids.len())));
    }
    let list = ids.iter().map(u64::to_string).collect::<Vec<_>>().join(",");
    Ok(format!("{API_BASE}/{model}/Multi?_csvRowIds={list}&_csvProperties={fields}"))
}

/// URL of GameBanana's own top lists for Deadlock: the most popular
/// submissions of today, the week, the month and longer periods.
pub fn top_subs_url() -> String {
    format!("{API_BASE}/Game/{GAMEBANANA_GAME_ID}/TopSubs")
}

/// How many collections one page of the Collections tab holds.
pub(crate) const COLLECTIONS_PER_PAGE: u32 = 24;
/// A collection's items come 15 to a page whatever is asked for (checked
/// against the live API, 17 December 2026).
pub(crate) const COLLECTION_ITEMS_PER_PAGE: u32 = 15;

/// What the Collections tab asks for.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CollectionQuery {
    pub page: u32,
    /// 0 means [`COLLECTIONS_PER_PAGE`].
    pub per_page: u32,
    pub sort: Sort,
    /// Matched against collection names.
    pub search: Option<String>,
}

/// URL of one page of the collections made for Deadlock. Collections know
/// fewer orders than mods: views and downloads fall back to GameBanana's own.
pub fn collections_url(q: &CollectionQuery) -> String {
    let game = GAMEBANANA_GAME_ID.to_string();
    let per_page = if q.per_page == 0 { COLLECTIONS_PER_PAGE } else { q.per_page.clamp(1, 50) };
    let mut pairs: Vec<(&str, String)> = vec![
        ("_aFilters[Generic_Game]", game),
        ("_nPerpage", per_page.to_string()),
        ("_nPage", q.page.max(1).to_string()),
    ];
    if let Some(text) = q.search.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
        pairs.push(("_aFilters[Generic_Name]", name_filter(text)));
    }
    if let Some(token) = q.sort.token().filter(|_| !matches!(q.sort, Sort::Views | Sort::Downloads)) {
        pairs.push(("_sSort", token.to_string()));
    }
    format!("{API_BASE}/Collection/Index?{}", query(&pairs))
}

/// URL of one collection's own page (name, description, author).
pub fn collection_url(id: u64) -> String {
    format!("{API_BASE}/Collection/{id}/ProfilePage")
}

/// URL of one page of a collection's items.
pub fn collection_items_url(id: u64, page: u32) -> String {
    format!(
        "{API_BASE}/Collection/{id}/Items?_nPage={}&_nPerpage={COLLECTION_ITEMS_PER_PAGE}",
        page.clamp(1, 500)
    )
}

/// URL of a member's profile (an author's page).
pub fn member_url(id: u64) -> String {
    format!("{API_BASE}/Member/{id}/ProfilePage")
}

/// How many comments one request returns. GameBanana answers with 15 per
/// page whatever is asked for (checked against the live API, 17 December 2026).
pub(crate) const POSTS_PER_PAGE: u32 = 15;

/// URL of the author's update notes (changelog) of one submission, newest first.
pub fn updates_url(model: &str, id: u64) -> Result<String> {
    Ok(format!("{API_BASE}/{}/{id}/Updates?_nPage=1&_nPerpage=10", check_model(model)?))
}

/// URL of one page of the comments on a submission, the most popular first.
pub fn posts_url(model: &str, id: u64, page: u32) -> Result<String> {
    Ok(format!(
        "{API_BASE}/{}/{id}/Posts?_nPage={}&_nPerpage={POSTS_PER_PAGE}&_sSort=popular",
        check_model(model)?,
        page.clamp(1, 500)
    ))
}

/// URL of the category tree of a section.
pub fn categories_url(model: &str) -> Result<String> {
    Ok(format!(
        "{API_BASE}/Util/{}Category/NestedStructure?_idGameRow={GAMEBANANA_GAME_ID}",
        check_model(model)?
    ))
}

pub fn download_url(file_id: u64) -> String {
    format!("https://gamebanana.com/dl/{file_id}")
}

/// The section of GameBanana's site a submission belongs to; also the folder
/// its files lie in on GameBanana's file servers.
pub fn file_section(model: &str) -> &'static str {
    if model.eq_ignore_ascii_case("Sound") {
        "sounds"
    } else if model.eq_ignore_ascii_case("Wip") {
        "wips"
    } else {
        "mods"
    }
}

pub fn profile_url(model: &str, id: u64) -> String {
    format!("https://gamebanana.com/{}/{id}", file_section(model))
}

/// Host of an `https://` URL, lower-cased, or `None` for anything else.
pub fn https_host(url: &str) -> Option<String> {
    let rest = url.trim().strip_prefix("https://")?;
    let authority = rest.split(['/', '?', '#']).next()?;
    if authority.contains('@') || authority.is_empty() {
        return None;
    }
    let host = authority.split(':').next()?.to_ascii_lowercase();
    let valid = !host.is_empty()
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.');
    valid.then_some(host)
}

/// Downloads are only ever made from GameBanana's own hosts.
pub(crate) fn is_gamebanana_url(url: &str) -> bool {
    https_host(url).is_some_and(|h| h == "gamebanana.com" || h.ends_with(".gamebanana.com"))
}
