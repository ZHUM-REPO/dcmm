//! GameBanana API v11: request URLs and response parsing.
//!
//! Nothing here performs network I/O; the GUI layer fetches the JSON and
//! hands it to these functions, which keeps the parsing unit-testable. All
//! fields are read defensively because the API is undocumented and records
//! differ between endpoints.

use crate::error::{Error, Result};
use crate::updates::RemoteFile;
use crate::GAMEBANANA_GAME_ID;
use serde::{Deserialize, Serialize};
use serde_json::Value;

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
    // A work in progress has no version of its own; asking for one is an
    // error there (checked against the live API on 17 December 2026).
    let version = if model == "Wip" { "" } else { "_sVersion," };
    Ok(format!(
        "{API_BASE}/{model}/{id}?_csvProperties=_idRow,_sName,{version}_aFiles,_tsDateUpdated,_bIsTrashed,_bIsWithheld,_bIsPrivate"
    ))
}

/// How many submissions one download-count request may name.
pub const COUNTS_PER_REQUEST: usize = 50;

/// URL that asks for the download counts of several submissions of one
/// section at once (checked against the live API, 17 December 2026: up to
/// 50 ids work, and one id that does not exist fails the whole request).
pub fn download_counts_url(model: &str, ids: &[u64]) -> Result<String> {
    let model = check_model(model)?;
    if ids.is_empty() || ids.len() > COUNTS_PER_REQUEST {
        return Err(Error::invalid(format!("between 1 and {COUNTS_PER_REQUEST} ids are needed, not {}", ids.len())));
    }
    let list = ids.iter().map(u64::to_string).collect::<Vec<_>>().join(",");
    Ok(format!("{API_BASE}/{model}/Multi?_csvRowIds={list}&_csvProperties=_idRow,_nDownloadCount"))
}

/// Parses the answer to [`download_counts_url`]: pairs of id and downloads.
pub fn parse_download_counts(v: &Value) -> Vec<(u64, u64)> {
    items(v)
        .into_iter()
        .filter_map(|r| {
            let id = uint(r, "_idRow");
            (id > 0 && r.get("_nDownloadCount").is_some()).then(|| (id, uint(r, "_nDownloadCount")))
        })
        .collect()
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

/// A video that DCMM can play inside a mod's gallery.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoEmbed {
    /// "youtube" or "vimeo".
    pub provider: String,
    pub id: String,
    /// Vimeo's key for an unlisted video.
    pub hash: Option<String>,
    /// The link as the author gave it, for "Open in your browser".
    pub url: String,
}

/// Recognises a YouTube or Vimeo link. The id goes into the player's
/// address, so only ids of the exact shape each site uses are accepted.
pub(crate) fn parse_video(url: &str) -> Option<VideoEmbed> {
    let host = https_host(url)?;
    let rest = url.trim().strip_prefix("https://")?;
    let tail = &rest[rest.find(['/', '?', '#']).unwrap_or(rest.len())..];
    let tail = tail.split('#').next().unwrap_or("");
    let (path, query) = tail.split_once('?').unwrap_or((tail, ""));
    let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    let param = |name: &str| {
        query
            .split('&')
            .find_map(|pair| pair.strip_prefix(name).and_then(|v| v.strip_prefix('=')))
    };
    let youtube = |id: &str| {
        (id.len() == 11 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')).then(|| VideoEmbed {
            provider: "youtube".into(),
            id: id.to_string(),
            hash: None,
            url: url.trim().to_string(),
        })
    };
    let digits = |s: &str| !s.is_empty() && s.len() <= 12 && s.chars().all(|c| c.is_ascii_digit());
    let key = |s: &str| !s.is_empty() && s.len() <= 24 && s.chars().all(|c| c.is_ascii_alphanumeric());
    let vimeo = |id: &str, hash: Option<&str>| {
        (digits(id) && hash.is_none_or(key)).then(|| VideoEmbed {
            provider: "vimeo".into(),
            id: id.to_string(),
            hash: hash.map(str::to_string),
            url: url.trim().to_string(),
        })
    };
    match host.as_str() {
        "youtube.com" | "www.youtube.com" | "m.youtube.com" => match segments.as_slice() {
            ["watch"] => youtube(param("v")?),
            ["embed" | "shorts" | "live" | "v", id] => youtube(id),
            _ => None,
        },
        "youtu.be" => match segments.as_slice() {
            [id] => youtube(id),
            _ => None,
        },
        "youtube-nocookie.com" | "www.youtube-nocookie.com" => match segments.as_slice() {
            ["embed", id] => youtube(id),
            _ => None,
        },
        "vimeo.com" | "www.vimeo.com" => match segments.as_slice() {
            [id] => vimeo(id, None),
            [id, hash] => vimeo(id, Some(hash)),
            _ => None,
        },
        "player.vimeo.com" => match segments.as_slice() {
            ["video", id] => vimeo(id, param("h")),
            _ => None,
        },
        _ => None,
    }
}

/// Downloads are only ever made from GameBanana's own hosts.
pub(crate) fn is_gamebanana_url(url: &str) -> bool {
    https_host(url).is_some_and(|h| h == "gamebanana.com" || h.ends_with(".gamebanana.com"))
}

// ---------------------------------------------------------------------------
// Response types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModSummary {
    pub id: u64,
    pub model: String,
    pub name: String,
    pub profile_url: String,
    pub thumbnail: Option<String>,
    pub images: Vec<String>,
    pub audio_url: Option<String>,
    pub author: Option<String>,
    /// The author's member id on GameBanana, for the author's page.
    pub author_id: Option<u64>,
    pub author_avatar: Option<String>,
    pub likes: u64,
    pub views: u64,
    pub date_added: i64,
    pub date_modified: i64,
    pub date_updated: i64,
    pub nsfw: bool,
    /// Not marked on GameBanana, but its name says so (see [`looks_mature`]).
    pub nsfw_likely: bool,
    /// The author marked it as obsolete (replaced, or no longer working).
    pub obsolete: bool,
    pub has_files: bool,
    /// Top-level category, e.g. `Skins`.
    pub root_category: Option<String>,
    /// Category below the root, e.g. the hero name.
    pub category: Option<String>,
    /// Hero name when the mod is filed under Skins > <hero>.
    pub hero: Option<String>,
    /// Number of comments on the page.
    pub comments: u64,
    /// Works in progress: "In Development", "On Hold", "Completed".
    pub dev_state: Option<String>,
    /// Works in progress: how far along the author says it is, 0 to 100.
    pub progress: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModPage {
    pub records: Vec<ModSummary>,
    pub total: u64,
    pub page: u32,
    pub per_page: u32,
    pub is_complete: bool,
    /// These are full-text search results: no name contained the text (or
    /// full text was asked for), so category and exact sort order are not
    /// applied to them.
    pub full_text: bool,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalLink {
    pub url: String,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModDetails {
    #[serde(flatten)]
    pub summary: ModSummary,
    /// Description as (untrusted) HTML; the UI sanitises it before display.
    pub description_html: String,
    pub short_description: Option<String>,
    pub version: Option<String>,
    pub license: Option<String>,
    pub downloads: u64,
    pub files: Vec<RemoteFile>,
    pub external_links: Vec<ExternalLink>,
    pub credits: Vec<String>,
    /// Trashed, withheld or private on GameBanana.
    pub removed: bool,
    /// GameBanana's staff are withholding it until the author fixes something.
    pub withheld: bool,
    /// Videos the author attached (links, opened in the browser).
    pub videos: Vec<String>,
    /// The videos DCMM can play in the gallery (YouTube, Vimeo), once each.
    pub embeds: Vec<VideoEmbed>,
    /// The author turned comments off: GameBanana refuses to list them.
    pub comments_hidden: bool,
    /// What the author says this needs.
    pub requirements: Vec<Requirement>,
    /// Ways to support the author that are links.
    pub support: Vec<ExternalLink>,
    /// The licence as the author ticked it: what is allowed, what to ask
    /// for, what is not allowed.
    pub license_terms: LicenseTerms,
    /// How many update notes the author has posted.
    pub update_count: u64,
}

/// One thing a submission needs, as its author listed it.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Requirement {
    pub name: String,
    pub url: Option<String>,
    /// Set when the link is a GameBanana mod, sound or work in progress.
    pub model: Option<String>,
    pub item_id: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LicenseTerms {
    pub allowed: Vec<String>,
    pub ask: Vec<String>,
    pub forbidden: Vec<String>,
}

/// One entry of GameBanana's top lists.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TopSub {
    /// "today", "week", "month", "3month", "6month", "year" or "alltime".
    pub period: String,
    /// The first words of the description, as plain text.
    pub description: Option<String>,
    #[serde(rename = "mod")]
    pub summary: ModSummary,
}

/// A collection: a list of submissions a GameBanana member put together.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Collection {
    pub id: u64,
    pub name: String,
    pub profile_url: String,
    pub thumbnail: Option<String>,
    pub author: Option<String>,
    pub author_id: Option<u64>,
    /// How many items it holds, of any kind.
    pub items: u64,
    pub likes: u64,
    pub date_added: i64,
    pub date_updated: i64,
    pub nsfw: bool,
    /// (Untrusted) HTML of the description; only on the collection's own page.
    pub description_html: String,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CollectionPage {
    pub records: Vec<Collection>,
    pub total: u64,
    pub page: u32,
    pub is_complete: bool,
}

/// One page of a collection's items.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CollectionItems {
    /// The mods, sounds and works in progress on this page.
    pub records: Vec<ModSummary>,
    /// Items on this page that DCMM cannot install (requests, tutorials, ...).
    pub other: u64,
    /// All items of the collection, of any kind.
    pub total: u64,
    pub page: u32,
    pub is_complete: bool,
}

/// A GameBanana member, as shown on an author's page.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Author {
    pub id: u64,
    pub name: String,
    pub profile_url: String,
    pub avatar: Option<String>,
    /// The larger profile picture, when the member has one.
    pub picture: Option<String>,
    pub title: Option<String>,
    /// When the member joined GameBanana (Unix seconds; 0 when unknown).
    pub joined: i64,
    pub subscribers: u64,
    /// Submissions on all of GameBanana, not only for Deadlock.
    pub submissions: u64,
    /// How many of them GameBanana featured.
    pub featured: u64,
    /// Ways to support the author that are links.
    pub support: Vec<ExternalLink>,
    pub banned: bool,
}

/// One update note (changelog entry) of a submission.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateNote {
    pub id: u64,
    pub name: String,
    pub version: Option<String>,
    pub date: i64,
    /// (Untrusted) HTML; the UI sanitises it before display.
    pub text_html: String,
    /// Single changes with their kind ("Addition", "Bugfix", ...), when the author listed them.
    pub changes: Vec<Change>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    pub kind: Option<String>,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateNotes {
    pub total: u64,
    pub records: Vec<UpdateNote>,
}

/// One comment on a submission (replies are counted, not listed).
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Post {
    pub id: u64,
    pub author: Option<String>,
    pub date: i64,
    /// (Untrusted) HTML; the UI sanitises it before display.
    pub text_html: String,
    pub replies: u64,
    /// The comment's own page on GameBanana, where it can be answered.
    pub profile_url: String,
    pub pinned: bool,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PostPage {
    pub total: u64,
    pub page: u32,
    pub is_complete: bool,
    pub records: Vec<Post>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Category {
    pub id: u64,
    pub name: String,
    pub count: u64,
    pub icon: Option<String>,
    pub children: Vec<Category>,
}

// ---------------------------------------------------------------------------
// Parsing
// ---------------------------------------------------------------------------

fn text(v: &Value, key: &str) -> Option<String> {
    v.get(key)?
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn uint(v: &Value, key: &str) -> u64 {
    match v.get(key) {
        Some(Value::Number(n)) => n.as_u64().or_else(|| n.as_f64().map(|f| f.max(0.0) as u64)),
        Some(Value::String(s)) => s.trim().parse().ok(),
        _ => None,
    }
    .unwrap_or(0)
}

fn int(v: &Value, key: &str) -> i64 {
    uint(v, key) as i64
}

/// Words authors put into the name of a mod with mature content. A mod
/// that is not marked on GameBanana but carries one is treated as likely
/// NSFW. Whole words only: "nude" does not match "denuded".
const MATURE_WORDS: [&str; 16] = [
    "nsfw", "nude", "nudes", "nudity", "naked", "topless", "lewd", "r18", "r-18", "18+", "hentai", "ecchi", "futa", "futanari", "xxx", "porn",
];

/// Whether a name says that the mod has mature content.
pub(crate) fn looks_mature(name: &str) -> bool {
    let lower = name.to_lowercase();
    MATURE_WORDS.iter().any(|word| {
        lower.match_indices(word).any(|(at, _)| {
            let before = lower[..at].chars().next_back();
            let after = lower[at + word.len()..].chars().next();
            // "sfw" names the opposite: "SFW version", "non-nsfw".
            let negated = lower[..at].ends_with("non-") || lower[..at].ends_with("non ") || lower[..at].ends_with("not ");
            !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric) && !negated
        })
    })
}

fn flag(v: &Value, key: &str) -> bool {
    match v.get(key) {
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_i64().unwrap_or(0) != 0,
        Some(Value::String(s)) => matches!(s.as_str(), "1" | "true"),
        _ => false,
    }
}

/// GameBanana returns lists either as arrays or as objects keyed by index.
fn items(v: &Value) -> Vec<&Value> {
    match v {
        Value::Array(a) => a.iter().collect(),
        Value::Object(o) => o.values().collect(),
        _ => Vec::new(),
    }
}

fn is_skins(name: &str) -> bool {
    name.to_ascii_lowercase().contains("skin")
}

fn parse_summary(v: &Value, default_model: &str) -> Option<ModSummary> {
    let id = uint(v, "_idRow");
    if id == 0 {
        return None;
    }
    let model = text(v, "_sModelName")
        .and_then(|m| check_model(&m).ok().map(str::to_string))
        .unwrap_or_else(|| default_model.to_string());

    let media = v.get("_aPreviewMedia").unwrap_or(&Value::Null);
    let mut images = Vec::new();
    let mut thumbnail = None;
    for image in media.get("_aImages").map(items).unwrap_or_default() {
        let Some(base) = text(image, "_sBaseUrl") else {
            continue;
        };
        if !is_gamebanana_url(&base) {
            continue;
        }
        let full = text(image, "_sFile530").or_else(|| text(image, "_sFile"));
        let small = text(image, "_sFile220").or_else(|| full.clone());
        if thumbnail.is_none() {
            thumbnail = small.map(|f| format!("{base}/{f}"));
        }
        if let Some(f) = full {
            images.push(format!("{base}/{f}"));
        }
    }

    let submitter = v.get("_aSubmitter").unwrap_or(&Value::Null);
    let root_category = v
        .get("_aRootCategory")
        .or_else(|| v.get("_aSuperCategory"))
        .and_then(|c| text(c, "_sName"));
    let category = v
        .get("_aSubCategory")
        .or_else(|| v.get("_aCategory"))
        .and_then(|c| text(c, "_sName"));
    let hero = match (&root_category, &category) {
        (Some(root), Some(sub)) if is_skins(root) && !is_skins(sub) => Some(sub.clone()),
        _ => None,
    };
    let visibility = text(v, "_sInitialVisibility").unwrap_or_default();
    let name = text(v, "_sName").unwrap_or_else(|| format!("{model} #{id}"));
    let nsfw = flag(v, "_bIsNsfw") || flag(v, "_bHasContentRatings") || matches!(visibility.as_str(), "hide" | "warn");

    Some(ModSummary {
        id,
        nsfw_likely: !nsfw && looks_mature(&name),
        name,
        profile_url: text(v, "_sProfileUrl")
            .filter(|u| is_gamebanana_url(u))
            .unwrap_or_else(|| profile_url(&model, id)),
        model,
        thumbnail,
        images,
        audio_url: media
            .get("_aMetadata")
            .and_then(|m| text(m, "_sAudioUrl"))
            .filter(|u| is_gamebanana_url(u)),
        author: text(submitter, "_sName"),
        author_id: Some(uint(submitter, "_idRow")).filter(|id| *id > 0),
        author_avatar: text(submitter, "_sAvatarUrl").filter(|u| is_gamebanana_url(u)),
        likes: uint(v, "_nLikeCount"),
        views: uint(v, "_nViewCount"),
        comments: uint(v, "_nPostCount"),
        date_added: int(v, "_tsDateAdded"),
        date_modified: int(v, "_tsDateModified"),
        date_updated: int(v, "_tsDateUpdated"),
        nsfw,
        obsolete: flag(v, "_bIsObsolete"),
        has_files: v.get("_bHasFiles").is_none() || flag(v, "_bHasFiles"),
        root_category,
        category,
        hero,
        dev_state: text(v, "_sDevelopmentState"),
        progress: v
            .get("_iCompletionPercentage")
            .and_then(Value::as_u64)
            .map(|p| p.min(100) as u8),
    })
}

/// Parses a list or search response.
pub fn parse_page(v: &Value, model: &str, page: u32) -> ModPage {
    let records_value = v.get("_aRecords").unwrap_or(v);
    let records: Vec<ModSummary> = items(records_value)
        .into_iter()
        .filter_map(|r| parse_summary(r, model))
        .collect();
    let meta = v.get("_aMetadata").unwrap_or(&Value::Null);
    let per_page = uint(meta, "_nPerpage") as u32;
    ModPage {
        total: uint(meta, "_nRecordCount").max(records.len() as u64),
        per_page: if per_page == 0 {
            records.len() as u32
        } else {
            per_page
        },
        is_complete: meta.get("_bIsComplete").is_none() || flag(meta, "_bIsComplete"),
        page,
        full_text: false,
        records,
    }
}

fn parse_file(v: &Value, archived: bool) -> Option<RemoteFile> {
    let id = uint(v, "_idRow");
    if id == 0 {
        return None;
    }
    Some(RemoteFile {
        id,
        name: text(v, "_sFile").unwrap_or_else(|| format!("file-{id}")),
        size: uint(v, "_nFilesize"),
        date_added: int(v, "_tsDateAdded"),
        // Never trust a download URL from the payload; build it from the id.
        download_url: download_url(id),
        downloads: uint(v, "_nDownloadCount"),
        description: text(v, "_sDescription"),
        md5: text(v, "_sMd5Checksum"),
        archived: archived || flag(v, "_bIsArchived"),
    })
}

/// Parses the files of a submission (current and archived).
pub fn parse_files(v: &Value) -> Vec<RemoteFile> {
    let mut files: Vec<RemoteFile> = v
        .get("_aFiles")
        .map(items)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|f| parse_file(f, false))
        .collect();
    files.extend(
        v.get("_aArchivedFiles")
            .map(items)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|f| parse_file(f, true)),
    );
    files.sort_by(|a, b| a.archived.cmp(&b.archived).then(b.date_added.cmp(&a.date_added)));
    files
}

/// `true` when the submission was trashed, withheld or made private.
pub fn is_removed(v: &Value) -> bool {
    flag(v, "_bIsTrashed") || flag(v, "_bIsWithheld") || flag(v, "_bIsPrivate")
}

/// Parses a `ProfilePage` response.
pub fn parse_details(v: &Value, model: &str) -> Result<ModDetails> {
    if let Some(code) = text(v, "_sErrorCode") {
        let message = text(v, "_sErrorMessage").unwrap_or(code);
        return Err(Error::invalid(format!("GameBanana: {message}")));
    }
    let summary = parse_summary(v, model)
        .ok_or_else(|| Error::invalid("GameBanana returned no data for this mod"))?;
    let files = parse_files(v);

    let external_links = v
        .get("_aAlternateFileSources")
        .map(items)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|l| {
            let url = text(l, "url")?;
            https_host(&url)?;
            Some(ExternalLink {
                description: text(l, "description").unwrap_or_else(|| url.clone()),
                url,
            })
        })
        .collect();

    let mut credits = Vec::new();
    for group in v.get("_aCredits").map(items).unwrap_or_default() {
        for author in group.get("_aAuthors").map(items).unwrap_or_default() {
            if let Some(name) = text(author, "_sName") {
                credits.push(match text(author, "_sRole") {
                    Some(role) => format!("{name} ({role})"),
                    None => name,
                });
            }
        }
    }

    let downloads = match uint(v, "_nDownloadCount") {
        0 => files.iter().map(|f| f.downloads).sum(),
        n => n,
    };

    // Videos: only links to an https page. YouTube and Vimeo play in the
    // gallery (`embeds`); others open in the browser.
    let videos: Vec<String> = v
        .get("_aEmbeddedMedia")
        .map(items)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|m| m.as_str().map(str::trim).map(str::to_string))
        .filter(|url| https_host(url).is_some())
        .take(8)
        .collect();

    // Requirements are pairs of a name and, usually, a link.
    let requirements = v
        .get("_aRequirements")
        .map(items)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|pair| {
            let pair = pair.as_array()?;
            let name = pair.first()?.as_str()?.trim().to_string();
            if name.is_empty() {
                return None;
            }
            let url = pair
                .get(1)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|u| https_host(u).is_some())
                .map(str::to_string);
            let item = url.as_deref().and_then(parse_item_url);
            Some(Requirement {
                name,
                model: item.map(|(model, _)| model.to_string()),
                item_id: item.map(|(_, id)| id),
                url,
            })
        })
        .take(20)
        .collect();

    let support = v.get("_aSubmitter").map(support_links).unwrap_or_default();

    let terms = |key: &str| -> Vec<String> {
        v.get("_aLicenseChecklist")
            .and_then(|c| c.get(key))
            .map(items)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|t| t.as_str().map(crate::deadlock_api::strip_html))
            .filter(|t| !t.is_empty())
            .collect()
    };
    let license_terms = LicenseTerms {
        allowed: terms("yes"),
        ask: terms("ask"),
        forbidden: terms("no"),
    };
    Ok(ModDetails {
        description_html: text(v, "_sText").unwrap_or_default(),
        short_description: text(v, "_sDescription"),
        version: text(v, "_sVersion"),
        // GameBanana stores the licence as an HTML snippet (badge image + link).
        license: text(v, "_sLicense")
            .map(|html| crate::deadlock_api::strip_html(&html))
            .filter(|plain| !plain.is_empty()),
        downloads,
        files,
        external_links,
        credits,
        removed: is_removed(v),
        withheld: flag(v, "_bIsWithheld"),
        embeds: {
            let mut embeds: Vec<VideoEmbed> = Vec::new();
            for video in videos.iter().filter_map(|u| parse_video(u)) {
                if !embeds.iter().any(|e| e.provider == video.provider && e.id == video.id) {
                    embeds.push(video);
                }
            }
            embeds
        },
        comments_hidden: text(v, "_sCommentsMode").is_some_and(|m| matches!(m.as_str(), "hidden" | "disabled" | "off")),
        videos,
        requirements,
        support,
        license_terms,
        update_count: uint(v, "_nUpdatesCount"),
        summary,
    })
}

/// Parses `Game/<id>/TopSubs`: a flat list, three entries per period. These
/// records carry their picture as two plain URLs and no dates.
pub fn parse_top_subs(v: &Value) -> Vec<TopSub> {
    const PERIODS: [&str; 7] = ["today", "week", "month", "3month", "6month", "year", "alltime"];
    items(v)
        .into_iter()
        .filter_map(|r| {
            let period = text(r, "_sPeriod").filter(|p| PERIODS.contains(&p.as_str()))?;
            // Only what DCMM can show a page for.
            text(r, "_sModelName").filter(|m| check_model(m).is_ok())?;
            let mut summary = parse_summary(r, "Mod")?;
            let image = text(r, "_sImageUrl").filter(|u| is_gamebanana_url(u));
            let small = text(r, "_sThumbnailUrl").filter(|u| is_gamebanana_url(u));
            if summary.thumbnail.is_none() {
                summary.thumbnail = small.or_else(|| image.clone());
            }
            if summary.images.is_empty() {
                summary.images.extend(image);
            }
            Some(TopSub {
                period,
                description: text(r, "_sDescription").map(|d| crate::deadlock_api::strip_html(&d)).filter(|d| !d.is_empty()),
                summary,
            })
        })
        .collect()
}

fn parse_collection(v: &Value) -> Option<Collection> {
    let id = uint(v, "_idRow");
    if id == 0 || flag(v, "_bIsPrivate") {
        return None;
    }
    let media = v.get("_aPreviewMedia").unwrap_or(&Value::Null);
    let thumbnail = media.get("_aImages").map(items).unwrap_or_default().into_iter().find_map(|image| {
        let base = text(image, "_sBaseUrl").filter(|b| is_gamebanana_url(b))?;
        let file = text(image, "_sFile220").or_else(|| text(image, "_sFile530")).or_else(|| text(image, "_sFile"))?;
        Some(format!("{base}/{file}"))
    });
    let submitter = v.get("_aSubmitter").unwrap_or(&Value::Null);
    let added = int(v, "_tsDateAdded");
    Some(Collection {
        id,
        name: text(v, "_sName").unwrap_or_else(|| format!("Collection #{id}")),
        profile_url: text(v, "_sProfileUrl")
            .filter(|u| is_gamebanana_url(u))
            .unwrap_or_else(|| format!("https://gamebanana.com/collections/{id}")),
        thumbnail,
        author: text(submitter, "_sName"),
        author_id: Some(uint(submitter, "_idRow")).filter(|a| *a > 0),
        items: uint(v, "_nItemCount"),
        likes: uint(v, "_nLikeCount"),
        date_added: added,
        date_updated: int(v, "_tsDateUpdated").max(int(v, "_tsDateModified")).max(added),
        nsfw: flag(v, "_bHasContentRatings"),
        description_html: text(v, "_sText").unwrap_or_default(),
    })
}

/// Parses one page of `Collection/Index`. Private collections are left out.
pub fn parse_collections(v: &Value, page: u32) -> CollectionPage {
    let records: Vec<Collection> = v.get("_aRecords").map(items).unwrap_or_default().into_iter().filter_map(parse_collection).collect();
    let meta = v.get("_aMetadata").unwrap_or(&Value::Null);
    CollectionPage {
        total: uint(meta, "_nRecordCount").max(records.len() as u64),
        is_complete: meta.get("_bIsComplete").is_none() || flag(meta, "_bIsComplete"),
        page,
        records,
    }
}

/// Parses a collection's own page.
pub fn parse_collection_details(v: &Value) -> Result<Collection> {
    if let Some(code) = text(v, "_sErrorCode") {
        let message = text(v, "_sErrorMessage").unwrap_or(code);
        return Err(Error::invalid(format!("GameBanana: {message}")));
    }
    if is_removed(v) {
        return Err(Error::invalid("This collection was removed from GameBanana or made private."));
    }
    parse_collection(v).ok_or_else(|| Error::invalid("GameBanana returned no data for this collection"))
}

/// Parses one page of a collection's items. Only what DCMM can install is
/// kept; a collection can also hold requests, tutorials and the like, and
/// items for other games.
pub fn parse_collection_items(v: &Value, page: u32) -> CollectionItems {
    let all = v.get("_aRecords").map(items).unwrap_or_default();
    let records: Vec<ModSummary> = all
        .iter()
        .filter(|r| {
            let known = text(r, "_sModelName").is_some_and(|m| check_model(&m).is_ok());
            let deadlock = u64::from(GAMEBANANA_GAME_ID);
            let game = r.get("_aGame").map(|g| uint(g, "_idRow")).unwrap_or(deadlock);
            known && game == deadlock
        })
        .filter_map(|r| parse_summary(r, "Mod"))
        .collect();
    let meta = v.get("_aMetadata").unwrap_or(&Value::Null);
    CollectionItems {
        other: (all.len() - records.len()) as u64,
        total: uint(meta, "_nRecordCount").max(all.len() as u64),
        is_complete: match meta.get("_bIsComplete") {
            Some(_) => flag(meta, "_bIsComplete"),
            None => (all.len() as u32) < COLLECTION_ITEMS_PER_PAGE,
        },
        page,
        records,
    }
}

/// The donation methods of a member that are `https` links.
fn support_links(member: &Value) -> Vec<ExternalLink> {
    member
        .get("_aDonationMethods")
        .map(items)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|m| {
            let url = text(m, "_sValue")?;
            if !flag(m, "_bIsUrl") {
                return None;
            }
            https_host(&url)?;
            Some(ExternalLink {
                description: text(m, "_sTitle").unwrap_or_else(|| url.clone()),
                url,
            })
        })
        .take(8)
        .collect()
}

/// Parses a member's profile page (`Member/<id>/ProfilePage`).
pub fn parse_author(v: &Value) -> Result<Author> {
    if let Some(code) = text(v, "_sErrorCode") {
        let message = text(v, "_sErrorMessage").unwrap_or(code);
        return Err(Error::invalid(format!("GameBanana: {message}")));
    }
    let id = uint(v, "_idRow");
    let name = text(v, "_sName").ok_or_else(|| Error::invalid("GameBanana returned no data for this author"))?;
    let stats = v.get("_aCoreStats");
    let count = |key: &str| stats.map(|s| uint(s, key)).unwrap_or(0);
    Ok(Author {
        id,
        profile_url: text(v, "_sProfileUrl")
            .filter(|u| is_gamebanana_url(u))
            .unwrap_or_else(|| format!("https://gamebanana.com/members/{id}")),
        avatar: text(v, "_sAvatarUrl").filter(|u| is_gamebanana_url(u)),
        picture: text(v, "_sUpicUrl").filter(|u| is_gamebanana_url(u)),
        title: text(v, "_sUserTitle"),
        joined: int(v, "_tsJoinDate"),
        subscribers: uint(v, "_nSubscriberCount").max(count("_nCurrentSubscribers")),
        submissions: count("_nCurrentSubmissions"),
        featured: count("_nSubmissionsFeatured"),
        support: support_links(v),
        banned: flag(v, "_bIsBanned"),
        name,
    })
}

/// Parses the update notes of a submission (`<Model>/<id>/Updates`).
pub fn parse_updates(v: &Value) -> UpdateNotes {
    let records: Vec<UpdateNote> = v
        .get("_aRecords")
        .map(items)
        .unwrap_or_default()
        .into_iter()
        .filter(|r| !flag(r, "_bIsTrashed") && !flag(r, "_bIsPrivate"))
        .map(|r| UpdateNote {
            id: uint(r, "_idRow"),
            name: text(r, "_sName").unwrap_or_else(|| "Update".into()),
            version: text(r, "_sVersion"),
            date: int(r, "_tsDateAdded"),
            text_html: text(r, "_sText").unwrap_or_default(),
            changes: r
                .get("_aChangeLog")
                .map(items)
                .unwrap_or_default()
                .into_iter()
                .filter_map(|c| {
                    Some(Change {
                        text: text(c, "text")?,
                        kind: text(c, "cat"),
                    })
                })
                .collect(),
        })
        .collect();
    let total = v.get("_aMetadata").map(|m| uint(m, "_nRecordCount")).unwrap_or(0);
    UpdateNotes {
        total: total.max(records.len() as u64),
        records,
    }
}

/// Parses one page of comments (`<Model>/<id>/Posts`).
pub fn parse_posts(v: &Value, page: u32) -> PostPage {
    let records: Vec<Post> = v
        .get("_aRecords")
        .map(items)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|r| {
            let text_html = text(r, "_sText")?;
            Some(Post {
                id: uint(r, "_idRow"),
                author: r.get("_aPoster").and_then(|p| text(p, "_sName")),
                date: int(r, "_tsDateAdded"),
                text_html,
                replies: uint(r, "_nReplyCount"),
                profile_url: format!("https://gamebanana.com/posts/{}", uint(r, "_idRow")),
                pinned: uint(r, "_iPinLevel") > 0,
            })
        })
        .collect();
    let meta = v.get("_aMetadata");
    PostPage {
        total: meta.map(|m| uint(m, "_nRecordCount")).unwrap_or(0).max(records.len() as u64),
        page,
        // Without the flag, a short page is the last one.
        is_complete: match meta.and_then(|m| m.get("_bIsComplete")) {
            Some(_) => meta.is_some_and(|m| flag(m, "_bIsComplete")),
            None => (records.len() as u32) < POSTS_PER_PAGE,
        },
        records,
    }
}

/// Parses a category tree (`NestedStructure`).
pub fn parse_categories(v: &Value) -> Vec<Category> {
    fn node(v: &Value, depth: usize) -> Option<Category> {
        let id = uint(v, "_idRow");
        let name = text(v, "_sName")?;
        if id == 0 {
            return None;
        }
        let children = if depth < 6 {
            v.get("_aChildren")
                .map(items)
                .unwrap_or_default()
                .into_iter()
                .filter_map(|c| node(c, depth + 1))
                .collect()
        } else {
            Vec::new()
        };
        Some(Category {
            id,
            name,
            count: uint(v, "_nItemCount"),
            icon: text(v, "_sIconUrl").filter(|u| is_gamebanana_url(u)),
            children,
        })
    }
    let mut out: Vec<Category> = items(v).into_iter().filter_map(|c| node(c, 0)).collect();
    out.sort_by_key(|c| c.name.to_lowercase());
    for category in &mut out {
        category.children.sort_by_key(|c| c.name.to_lowercase());
    }
    out
}

// ---------------------------------------------------------------------------
// One-click install links
// ---------------------------------------------------------------------------

/// Reads which submission a GameBanana address points at:
/// `https://gamebanana.com/mods/123456` is `("Mod", 123456)`, `/sounds/77` is
/// `("Sound", 77)`. The scheme and `www.` may be missing and anything after
/// the number (a tab, a query) is ignored. Addresses on other hosts, and
/// GameBanana pages that are not a mod or sound, yield `None`.
pub fn parse_item_url(text: &str) -> Option<(&'static str, u64)> {
    let text = text.trim();
    let lower = text.to_ascii_lowercase();
    let rest = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"))
        .unwrap_or(&lower);
    let rest = rest.strip_prefix("www.").unwrap_or(rest);
    let rest = rest.strip_prefix("gamebanana.com/")?;
    let mut segments = rest.split(['/', '?', '#']);
    let model = match segments.next()? {
        "mods" => "Mod",
        "sounds" => "Sound",
        "wips" => "Wip",
        _ => return None,
    };
    let id = segments.next()?;
    if id.is_empty() || id.len() > 12 || !id.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    id.parse::<u64>().ok().filter(|id| *id > 0).map(|id| (model, id))
}

/// A request to install something, received through the `dcmm:` URL scheme.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OneClick {
    pub model: String,
    pub item_id: u64,
    pub file_id: Option<u64>,
}

/// Parses a one-click link.
///
/// Two forms are understood:
///
/// * GameBanana's mod-manager format `dcmm:<archive url>,<ModType>,<item id>`,
///   e.g. `dcmm:https://gamebanana.com/mmdl/1234,Mod,5678`
/// * `dcmm://install?model=Mod&id=5678&file=1234`
///
/// The link only identifies what to show; nothing is downloaded until the
/// user confirms, and the download URL is always rebuilt from the file id.
pub fn parse_one_click(link: &str) -> Result<OneClick> {
    let bad = || Error::invalid(format!("unrecognised install link: {link}"));
    let lower = link.trim().to_ascii_lowercase();
    let payload = lower.strip_prefix("dcmm:").ok_or_else(bad)?;
    let payload = &link.trim()[link.trim().len() - payload.len()..];
    let payload = payload.trim_start_matches('/').trim_end_matches('/');

    if let Some(rest) = payload.strip_prefix("install") {
        let query = rest.trim_start_matches('/').trim_start_matches('?');
        let mut model = "Mod".to_string();
        let mut item_id = None;
        let mut file_id = None;
        for pair in query.split('&') {
            let Some((key, value)) = pair.split_once('=') else {
                continue;
            };
            match key {
                "model" => model = check_model(value)?.to_string(),
                "id" => item_id = value.parse::<u64>().ok(),
                "file" => file_id = value.parse::<u64>().ok(),
                _ => {}
            }
        }
        return Ok(OneClick {
            model,
            item_id: item_id.filter(|id| *id > 0).ok_or_else(bad)?,
            file_id,
        });
    }

    let mut parts = payload.split(',');
    let url = parts.next().ok_or_else(bad)?;
    let model = check_model(parts.next().ok_or_else(bad)?.trim())?.to_string();
    let item_id = parts
        .next()
        .and_then(|id| id.trim().parse::<u64>().ok())
        .filter(|id| *id > 0)
        .ok_or_else(bad)?;

    // Some launchers deliver `https//host/...` (colon eaten by URL parsing).
    let url = match url.strip_prefix("https//") {
        Some(rest) => format!("https://{rest}"),
        None => url.to_string(),
    };
    if !is_gamebanana_url(&url) {
        return Err(Error::invalid(
            "install links are only accepted for gamebanana.com downloads",
        ));
    }
    let file_id = url
        .split(['?', '#'])
        .next()
        .and_then(|path| path.trim_end_matches('/').rsplit('/').next())
        .and_then(|last| last.parse::<u64>().ok());
    Ok(OneClick {
        model,
        item_id,
        file_id,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pasted_addresses_name_their_submission() {
        assert_eq!(parse_item_url("https://gamebanana.com/mods/123456"), Some(("Mod", 123456)));
        assert_eq!(parse_item_url("  https://gamebanana.com/sounds/77  "), Some(("Sound", 77)));
        assert_eq!(parse_item_url("gamebanana.com/wips/100671"), Some(("Wip", 100671)));
        assert_eq!(parse_item_url("gamebanana.com/mods/5/"), Some(("Mod", 5)));
        assert_eq!(parse_item_url("http://www.gamebanana.com/mods/42?tab=files#x"), Some(("Mod", 42)));
        assert_eq!(parse_item_url("HTTPS://GameBanana.com/Mods/9"), Some(("Mod", 9)));
        for bad in [
            "",
            "haze skin",
            "https://gamebanana.com/",
            "https://gamebanana.com/mods/",
            "https://gamebanana.com/mods/abc",
            "https://gamebanana.com/mods/0",
            "https://gamebanana.com/members/123",
            "https://gamebanana.com/mods/12345678901234567890",
            "https://gamebanana.com.evil.test/mods/1",
            "https://evil.test/gamebanana.com/mods/1",
            "https://files.gamebanana.com/mods/1",
        ] {
            assert_eq!(parse_item_url(bad), None, "{bad:?}");
        }
    }
    use serde_json::json;

    fn sample_record() -> Value {
        json!({
            "_idRow": 567890,
            "_sModelName": "Mod",
            "_sName": "Neon Infernus",
            "_sProfileUrl": "https://gamebanana.com/mods/567890",
            "_tsDateAdded": 1790000000,
            "_tsDateModified": 1790500000,
            "_bHasFiles": true,
            "_nLikeCount": 42,
            "_nViewCount": 1234,
            "_aSubmitter": {
                "_idRow": 1,
                "_sName": "modder",
                "_sAvatarUrl": "https://images.gamebanana.com/img/av/abc.png"
            },
            "_aPreviewMedia": {
                "_aImages": [
                    {
                        "_sType": "screenshot",
                        "_sBaseUrl": "https://images.gamebanana.com/img/ss/mods",
                        "_sFile": "full.jpg",
                        "_sFile220": "220-90_full.jpg",
                        "_sFile530": "530-90_full.jpg"
                    },
                    { "_sBaseUrl": "https://images.gamebanana.com/img/ss/mods", "_sFile": "second.jpg" },
                    { "_sBaseUrl": "https://evil.example/img", "_sFile": "x.jpg" }
                ]
            },
            "_aRootCategory": { "_sName": "Skins", "_sProfileUrl": "https://gamebanana.com/mods/cats/1" },
            "_aSubCategory": { "_sName": "Infernus" }
        })
    }

    #[test]
    fn list_url_for_browsing() {
        let url = list_url(&ListQuery {
            page: 2,
            per_page: 500,
            sort: Sort::Likes,
            category_id: Some(33295),
            ..ListQuery::default()
        })
        .unwrap();
        assert!(url.starts_with("https://gamebanana.com/apiv11/Mod/Index?"));
        assert!(url.contains("_idGameRow=20948"));
        assert!(url.contains("_aFilters%5BGeneric_Game%5D=20948"));
        assert!(url.contains("_aFilters%5BGeneric_Category%5D=33295"));
        assert!(url.contains("_nPerpage=50"), "page size is capped");
        assert!(url.contains("_nPage=2"));
        assert!(url.contains("_sSort=Generic_MostLiked"));
        assert!(!url.contains("_sSearchString"));
    }

    #[test]
    fn searching_keeps_the_sort_order_and_the_category() {
        // A text is a name filter on the list endpoint, so "most liked" and a
        // category still apply (the search endpoint ignores both).
        let url = list_url(&ListQuery {
            search: Some("  haze  ".into()),
            sort: Sort::Likes,
            category_id: Some(33295),
            ..ListQuery::default()
        })
        .unwrap();
        assert!(url.starts_with("https://gamebanana.com/apiv11/Mod/Index?"), "{url}");
        assert!(url.contains("_aFilters%5BGeneric_Name%5D=contains%2Chaze"), "{url}");
        assert!(url.contains("_aFilters%5BGeneric_Category%5D=33295"));
        assert!(url.contains("_sSort=Generic_MostLiked"));
        assert!(!url.contains("_sSearchString") && !url.contains("_sOrder"));

        // Every order has its token.
        for (sort, token) in [
            (Sort::Newest, "Generic_Newest"),
            (Sort::Updated, "Generic_LatestModified"),
            (Sort::Likes, "Generic_MostLiked"),
            (Sort::Views, "Generic_MostViewed"),
            (Sort::Downloads, "Generic_MostDownloaded"),
        ] {
            let url = list_url(&ListQuery { sort, search: Some("x".into()), ..ListQuery::default() }).unwrap();
            assert!(url.contains(&format!("_sSort={token}")), "{url}");
        }
        let url = list_url(&ListQuery { search: Some("x".into()), ..ListQuery::default() }).unwrap();
        assert!(!url.contains("_sSort"), "the default order sends none");
    }

    #[test]
    fn the_name_filter_is_encoded_and_survives_odd_text() {
        let name = |text: &str| {
            let url = list_url(&ListQuery { search: Some(text.into()), ..ListQuery::default() }).unwrap();
            let start = url.find("Generic_Name%5D=").unwrap() + "Generic_Name%5D=".len();
            url[start..].split('&').next().unwrap().to_string()
        };
        assert_eq!(name("lady geist & co"), "contains%2Clady%20geist%20%26%20co");
        // A comma would end the filter's value: only the part before it counts.
        assert_eq!(name("camera fix, more"), "contains%2Ccamera%20fix");
        assert_eq!(name("mina's"), "contains%2Cmina%27s");
        assert_eq!(name("100%"), "contains%2C100%25");
        // Blank text is no search at all.
        let url = list_url(&ListQuery { search: Some("   ".into()), ..ListQuery::default() }).unwrap();
        assert!(!url.contains("Generic_Name"));
    }

    #[test]
    fn full_text_search_uses_the_search_endpoint_with_its_own_orders() {
        let url = list_url(&ListQuery {
            model: "sound".into(),
            search: Some("  lady geist & co  ".into()),
            full_text: true,
            page: 0,
            category_id: Some(5),
            ..ListQuery::default()
        })
        .unwrap();
        assert!(url.starts_with("https://gamebanana.com/apiv11/Util/Search/Results?"));
        assert!(url.contains("_sSearchString=lady%20geist%20%26%20co"));
        assert!(url.contains("_sModelName=Sound"));
        assert!(url.contains("_nPage=1"));
        assert!(!url.contains("_sSort") && !url.contains("_sOrder"), "best match is the default");
        assert!(!url.contains("Generic_Category"), "the search endpoint cannot filter by category");
        assert!(!url.contains("Generic_Name"));
        for (sort, order) in [
            (Sort::Newest, "date"),
            (Sort::Updated, "udate"),
            (Sort::Likes, "popularity"),
            (Sort::Views, "popularity"),
            (Sort::Downloads, "popularity"),
        ] {
            let url = list_url(&ListQuery { sort, search: Some("x".into()), full_text: true, ..ListQuery::default() }).unwrap();
            assert!(url.contains(&format!("_sOrder={order}")), "{url}");
            assert!(!url.contains("_sSort"));
        }
        // Without a text, "full text" means nothing: it is a plain list.
        let query = ListQuery { full_text: true, sort: Sort::Likes, ..ListQuery::default() };
        assert!(!query.uses_full_text());
        let url = list_url(&query).unwrap();
        assert!(url.contains("/Mod/Index?") && url.contains("_sSort=Generic_MostLiked"));
        assert!(list_url(&ListQuery { model: "../Member".into(), ..ListQuery::default() }).is_err());
    }

    #[test]
    fn other_urls() {
        assert_eq!(
            details_url("Mod", 7).unwrap(),
            "https://gamebanana.com/apiv11/Mod/7/ProfilePage"
        );
        assert!(files_url("Sound", 9).unwrap().contains("/Sound/9?_csvProperties=_idRow"));
        assert_eq!(
            categories_url("mod").unwrap(),
            "https://gamebanana.com/apiv11/Util/ModCategory/NestedStructure?_idGameRow=20948"
        );
        assert_eq!(download_url(55), "https://gamebanana.com/dl/55");
        assert_eq!(profile_url("Sound", 3), "https://gamebanana.com/sounds/3");
        assert!(details_url("Tool", 1).is_err());
    }

    #[test]
    fn host_checks() {
        assert!(is_gamebanana_url("https://gamebanana.com/dl/1"));
        assert!(is_gamebanana_url("https://files.gamebanana.com/mods/a.zip?x=1"));
        assert!(!is_gamebanana_url("http://gamebanana.com/dl/1"));
        assert!(!is_gamebanana_url("https://gamebanana.com.evil.test/dl/1"));
        assert!(!is_gamebanana_url("https://evilgamebanana.com/dl/1"));
        assert!(!is_gamebanana_url("https://user@gamebanana.com/dl/1"));
        assert!(!is_gamebanana_url("file:///etc/passwd"));
        assert_eq!(https_host("https://Files.GameBanana.com:443/x"), Some("files.gamebanana.com".into()));
    }

    #[test]
    fn parses_a_list_page() {
        let page = parse_page(
            &json!({
                "_aMetadata": { "_nRecordCount": 321, "_nPerpage": 24, "_bIsComplete": false },
                "_aRecords": [sample_record(), { "_sName": "no id, skipped" }]
            }),
            "Mod",
            3,
        );
        assert_eq!((page.total, page.per_page, page.page, page.is_complete), (321, 24, 3, false));
        assert_eq!(page.records.len(), 1);
        let m = &page.records[0];
        assert_eq!(m.id, 567890);
        assert_eq!(m.name, "Neon Infernus");
        assert_eq!(m.author.as_deref(), Some("modder"));
        assert_eq!(
            m.thumbnail.as_deref(),
            Some("https://images.gamebanana.com/img/ss/mods/220-90_full.jpg")
        );
        assert_eq!(
            m.images,
            vec![
                "https://images.gamebanana.com/img/ss/mods/530-90_full.jpg",
                "https://images.gamebanana.com/img/ss/mods/second.jpg"
            ],
            "images from other hosts are dropped"
        );
        assert_eq!(m.root_category.as_deref(), Some("Skins"));
        assert_eq!(m.hero.as_deref(), Some("Infernus"));
        assert!(!m.nsfw && m.has_files);
    }

    #[test]
    fn list_shapes_and_flags_are_tolerated() {
        // Bare array, numeric strings, content-rating flag as NSFW signal.
        let page = parse_page(
            &json!([{ "_idRow": "12", "_sName": "X", "_nLikeCount": "7", "_bHasContentRatings": true,
                      "_aRootCategory": {"_sName": "HUD"}, "_aSubCategory": null }]),
            "Mod",
            1,
        );
        assert_eq!(page.total, 1);
        let m = &page.records[0];
        assert_eq!((m.id, m.likes), (12, 7));
        assert!(m.nsfw);
        assert_eq!(m.hero, None);
        assert_eq!(m.profile_url, "https://gamebanana.com/mods/12");
        assert!(parse_page(&json!({"_sErrorCode": "X"}), "Mod", 1).records.is_empty());
        assert!(parse_page(&Value::Null, "Mod", 1).records.is_empty());
    }

    #[test]
    fn the_mod_page_extras_are_read_and_only_https_links_are_kept() {
        let v = json!({
            "_idRow": 7, "_sName": "Skin", "_tsDateAdded": 1, "_nUpdatesCount": 3,
            "_aEmbeddedMedia": ["https://www.youtube.com/watch?v=abc", "javascript:alert(1)", "http://plain.example/v", 5],
            "_aRequirements": [
                ["Base pack", "https://gamebanana.com/mods/703045"],
                ["A sound", "https://gamebanana.com/sounds/12"],
                ["Somewhere else", "https://example.com/tool"],
                ["No link"],
                ["Bad link", "javascript:alert(1)"],
                ["", "https://gamebanana.com/mods/1"],
                "not a pair"
            ],
            "_aSubmitter": {"_sName": "author", "_aDonationMethods": [
                {"_sTitle": "Ko-fi Profile", "_sValue": "https://ko-fi.com/someone", "_bIsUrl": true},
                {"_sTitle": "A handle", "_sValue": "someone", "_bIsUrl": false},
                {"_sTitle": "Not https", "_sValue": "http://pay.example/x", "_bIsUrl": true}
            ]},
            "_aLicenseChecklist": {"yes": ["<b>Share</b> it"], "ask": ["Modify it", "Convert it"], "no": []}
        });
        let d = parse_details(&v, "Mod").unwrap();
        assert_eq!(d.videos, vec!["https://www.youtube.com/watch?v=abc"]);
        assert_eq!(d.update_count, 3);
        let req: Vec<_> = d.requirements.iter().map(|r| (r.name.as_str(), r.model.as_deref(), r.item_id, r.url.is_some())).collect();
        assert_eq!(
            req,
            vec![
                ("Base pack", Some("Mod"), Some(703045), true),
                ("A sound", Some("Sound"), Some(12), true),
                ("Somewhere else", None, None, true),
                ("No link", None, None, false),
                ("Bad link", None, None, false),
            ]
        );
        assert_eq!(d.support.len(), 1);
        assert_eq!((d.support[0].description.as_str(), d.support[0].url.as_str()), ("Ko-fi Profile", "https://ko-fi.com/someone"));
        assert_eq!(d.license_terms.allowed, vec!["Share it"]);
        assert_eq!(d.license_terms.ask.len(), 2);
        assert!(d.license_terms.forbidden.is_empty());
        // A page without any of this parses to empty lists.
        let plain = parse_details(&json!({"_idRow": 8, "_sName": "Plain", "_tsDateAdded": 1}), "Mod").unwrap();
        assert!(!plain.summary.obsolete && !plain.withheld && !plain.removed);
        // What the notices on a mod's page are built from.
        let flagged = parse_details(&json!({"_idRow": 9, "_sName": "Old", "_tsDateAdded": 1, "_bIsObsolete": true, "_bIsWithheld": true}), "Mod").unwrap();
        assert!(flagged.summary.obsolete && flagged.withheld && flagged.removed);
        assert!(plain.videos.is_empty() && plain.requirements.is_empty() && plain.support.is_empty());
    }

    #[test]
    fn an_authors_page_is_a_member_profile_plus_a_list_filtered_by_submitter() {
        let q = ListQuery { author_id: Some(1_382_904), sort: Sort::Likes, ..ListQuery::default() };
        let url = list_url(&q).unwrap();
        assert!(url.contains("/Mod/Index?") && url.contains("_aFilters%5BGeneric_Submitter%5D=1382904") && url.contains("_sSort=Generic_MostLiked"), "{url}");
        assert!(!list_url(&ListQuery::default()).unwrap().contains("Generic_Submitter"));
        assert_eq!(member_url(7), format!("{API_BASE}/Member/7/ProfilePage"));

        let summary = parse_summary(&json!({"_idRow": 5, "_sName": "Skin", "_tsDateAdded": 1, "_aSubmitter": {"_idRow": 42, "_sName": "maker"}}), "Mod").unwrap();
        assert_eq!((summary.author.as_deref(), summary.author_id), (Some("maker"), Some(42)));

        let author = parse_author(&json!({
            "_idRow": 42, "_sName": "maker", "_sUserTitle": "Modder", "_tsJoinDate": 1_700_000_000,
            "_sProfileUrl": "https://gamebanana.com/members/42",
            "_sAvatarUrl": "https://images.gamebanana.com/img/av/42.png",
            "_sUpicUrl": "https://evil.example/upic.png",
            "_nSubscriberCount": 46,
            "_aCoreStats": {"_nCurrentSubmissions": 21, "_nCurrentSubscribers": 40, "_nSubmissionsFeatured": 2},
            "_aDonationMethods": [
                {"_sTitle": "Ko-fi Profile", "_sValue": "https://ko-fi.com/maker", "_bIsUrl": true},
                {"_sTitle": "Handle", "_sValue": "maker", "_bIsUrl": false}
            ]
        }))
        .unwrap();
        assert_eq!((author.id, author.name.as_str(), author.joined), (42, "maker", 1_700_000_000));
        assert_eq!((author.subscribers, author.submissions, author.featured), (46, 21, 2));
        assert!(author.avatar.is_some());
        // A picture from another host is not shown.
        assert_eq!(author.picture, None);
        assert_eq!(author.support.len(), 1);
        assert!(!author.banned);
        assert!(parse_author(&json!({"_sErrorCode": "NOT_FOUND", "_sErrorMessage": "no such member"})).is_err());
        assert!(parse_author(&json!({"_idRow": 9})).is_err());
    }

    #[test]
    fn download_counts_are_asked_for_many_mods_at_once() {
        assert_eq!(
            download_counts_url("Mod", &[656341, 706883]).unwrap(),
            format!("{API_BASE}/Mod/Multi?_csvRowIds=656341,706883&_csvProperties=_idRow,_nDownloadCount")
        );
        assert!(download_counts_url("Sound", &(1..=50).collect::<Vec<u64>>()).is_ok());
        assert!(download_counts_url("Mod", &[]).is_err());
        assert!(download_counts_url("Mod", &(1..=51).collect::<Vec<u64>>()).is_err());
        assert!(download_counts_url("Tool", &[1]).is_err());
        let counts = parse_download_counts(&json!([
            {"_idRow": 656341, "_nDownloadCount": 1100519},
            {"_idRow": 706883, "_nDownloadCount": 0},
            {"_idRow": 5},
            {"_nDownloadCount": 9}
        ]));
        assert_eq!(counts, vec![(656341, 1100519), (706883, 0)]);
        assert!(parse_download_counts(&json!({"_sErrorCode": "INPUT_ERRORS"})).is_empty());
    }

    #[test]
    fn gamebananas_top_lists_and_its_featured_filter() {
        assert_eq!(top_subs_url(), format!("{API_BASE}/Game/20948/TopSubs"));
        let url = list_url(&ListQuery { featured: true, ..ListQuery::default() }).unwrap();
        assert!(url.contains("_aFilters%5BGeneric_WasFeatured%5D=true"), "{url}");
        assert!(!list_url(&ListQuery::default()).unwrap().contains("WasFeatured"));

        let top = parse_top_subs(&json!([
            {"_idRow": 1, "_sModelName": "Mod", "_sName": "Week one", "_sPeriod": "week", "_nLikeCount": 9,
             "_sImageUrl": "https://images.gamebanana.com/img/ss/mods/a.jpg", "_sThumbnailUrl": "https://images.gamebanana.com/img/ss/mods/100-90_a.jpg",
             "_sDescription": "<b>New</b> look", "_aSubmitter": {"_idRow": 42, "_sName": "maker"}, "_aRootCategory": {"_sName": "Skins"}},
            {"_idRow": 2, "_sModelName": "Mod", "_sName": "Bad picture", "_sPeriod": "today", "_sImageUrl": "https://evil.example/a.jpg"},
            {"_idRow": 3, "_sModelName": "Tool", "_sName": "Not a mod", "_sPeriod": "today"},
            {"_idRow": 4, "_sModelName": "Mod", "_sName": "Odd period", "_sPeriod": "decade"},
            {"_idRow": 5, "_sModelName": "Mod", "_sName": "No period"}
        ]));
        let got: Vec<_> = top.iter().map(|t| (t.period.as_str(), t.summary.id)).collect();
        assert_eq!(got, vec![("week", 1), ("today", 2)]);
        assert_eq!(top[0].description.as_deref(), Some("New look"));
        assert_eq!(top[0].summary.thumbnail.as_deref(), Some("https://images.gamebanana.com/img/ss/mods/100-90_a.jpg"));
        assert_eq!(top[0].summary.images, vec!["https://images.gamebanana.com/img/ss/mods/a.jpg".to_string()]);
        assert_eq!((top[0].summary.author_id, top[0].summary.likes), (Some(42), 9));
        // A picture from another host is not shown.
        assert!(top[1].summary.thumbnail.is_none() && top[1].summary.images.is_empty());
        assert!(parse_top_subs(&json!({"_sErrorCode": "X"})).is_empty());
    }

    #[test]
    fn collections_are_listed_searched_and_opened() {
        let url = collections_url(&CollectionQuery { page: 2, sort: Sort::Likes, search: Some(" skin pack, extra ".into()), ..CollectionQuery::default() });
        assert!(url.starts_with(&format!("{API_BASE}/Collection/Index?")), "{url}");
        assert!(url.contains("_aFilters%5BGeneric_Game%5D=20948") && url.contains("_nPerpage=24") && url.contains("_nPage=2"), "{url}");
        assert!(url.contains("_aFilters%5BGeneric_Name%5D=contains%2Cskin%20pack") && url.contains("_sSort=Generic_MostLiked"), "{url}");
        // Collections cannot be ordered by views or downloads.
        assert!(!collections_url(&CollectionQuery { sort: Sort::Downloads, ..CollectionQuery::default() }).contains("_sSort"));
        assert_eq!(collection_url(9), format!("{API_BASE}/Collection/9/ProfilePage"));
        assert_eq!(collection_items_url(9, 0), format!("{API_BASE}/Collection/9/Items?_nPage=1&_nPerpage=15"));

        let page = parse_collections(
            &json!({
                "_aMetadata": {"_nRecordCount": 1551, "_bIsComplete": false, "_nPerpage": 24},
                "_aRecords": [
                    {"_idRow": 3, "_sName": "Winter pack", "_nItemCount": 81, "_nLikeCount": 5, "_tsDateAdded": 10, "_tsDateUpdated": 30,
                     "_aSubmitter": {"_idRow": 42, "_sName": "maker"}, "_bHasContentRatings": true,
                     "_aPreviewMedia": {"_aImages": [{"_sBaseUrl": "https://images.gamebanana.com/img/ss/collections", "_sFile": "a.jpg", "_sFile220": "220_a.jpg"}]}},
                    {"_idRow": 4, "_sName": "Hidden", "_bIsPrivate": true},
                    {"_idRow": 5, "_tsDateAdded": 7, "_aPreviewMedia": {"_aImages": [{"_sBaseUrl": "https://evil.example/x", "_sFile": "a.jpg"}]}}
                ]
            }),
            2,
        );
        assert_eq!((page.total, page.page, page.is_complete, page.records.len()), (1551, 2, false, 2));
        let first = &page.records[0];
        assert_eq!((first.name.as_str(), first.items, first.likes, first.author_id, first.nsfw), ("Winter pack", 81, 5, Some(42), true));
        assert_eq!(first.thumbnail.as_deref(), Some("https://images.gamebanana.com/img/ss/collections/220_a.jpg"));
        assert_eq!(first.date_updated, 30);
        assert_eq!((page.records[1].name.as_str(), page.records[1].thumbnail.as_deref(), page.records[1].date_updated), ("Collection #5", None, 7));

        let details = parse_collection_details(&json!({"_idRow": 3, "_sName": "Winter pack", "_sText": "<p>Cold</p>", "_nItemCount": 81})).unwrap();
        assert_eq!(details.description_html, "<p>Cold</p>");
        assert!(parse_collection_details(&json!({"_idRow": 3, "_sName": "Gone", "_bIsTrashed": true})).is_err());
        assert!(parse_collection_details(&json!({"_sErrorCode": "NOT_FOUND"})).is_err());

        // Only mods, sounds and works in progress for Deadlock are kept.
        let items = parse_collection_items(
            &json!({
                "_aMetadata": {"_nRecordCount": 81, "_nPerpage": 15, "_bIsComplete": false},
                "_aRecords": [
                    {"_idRow": 100, "_sModelName": "Mod", "_sName": "A skin", "_tsDateAdded": 1, "_aGame": {"_idRow": 20948}},
                    {"_idRow": 101, "_sModelName": "Request", "_sName": "Please make", "_tsDateAdded": 1, "_aGame": {"_idRow": 20948}},
                    {"_idRow": 102, "_sModelName": "Sound", "_sName": "A sound", "_tsDateAdded": 1},
                    {"_idRow": 103, "_sModelName": "Mod", "_sName": "For another game", "_tsDateAdded": 1, "_aGame": {"_idRow": 1}}
                ]
            }),
            1,
        );
        assert_eq!((items.total, items.other, items.is_complete), (81, 2, false));
        let kept: Vec<_> = items.records.iter().map(|m| (m.model.as_str(), m.id)).collect();
        assert_eq!(kept, vec![("Mod", 100), ("Sound", 102)]);
        assert!(parse_collection_items(&json!({"_aRecords": []}), 3).is_complete);
    }

    #[test]
    fn video_links_are_recognised_strictly() {
        let yt = |u: &str| parse_video(u).map(|v| (v.provider, v.id, v.hash));
        let some = |p: &str, id: &str, h: Option<&str>| Some((p.to_string(), id.to_string(), h.map(str::to_string)));
        assert_eq!(yt("https://www.youtube.com/watch?v=TbjLbQVN2kE"), some("youtube", "TbjLbQVN2kE", None));
        assert_eq!(yt("https://youtube.com/watch?feature=share&v=TbjLbQVN2kE&t=12"), some("youtube", "TbjLbQVN2kE", None));
        assert_eq!(yt("https://m.youtube.com/watch?v=TbjLbQVN2kE#t=3"), some("youtube", "TbjLbQVN2kE", None));
        assert_eq!(yt("https://youtu.be/TbjLbQVN2kE?si=abc"), some("youtube", "TbjLbQVN2kE", None));
        assert_eq!(yt("https://www.youtube.com/shorts/TbjLbQVN2kE"), some("youtube", "TbjLbQVN2kE", None));
        assert_eq!(yt("https://www.youtube-nocookie.com/embed/TbjLbQVN2kE"), some("youtube", "TbjLbQVN2kE", None));
        assert_eq!(yt("https://vimeo.com/1203014251"), some("vimeo", "1203014251", None));
        assert_eq!(yt("https://vimeo.com/1203014251/a1b2c3d4e5"), some("vimeo", "1203014251", Some("a1b2c3d4e5")));
        assert_eq!(yt("https://player.vimeo.com/video/1203014251?h=a1b2c3"), some("vimeo", "1203014251", Some("a1b2c3")));
        for bad in [
            "http://www.youtube.com/watch?v=TbjLbQVN2kE",
            "https://www.youtube.com/watch?v=short",
            "https://www.youtube.com/watch?v=TbjLbQVN2k%22",
            "https://www.youtube.com/watch?v=TbjLbQVN2kE<script>",
            "https://www.youtube.com/channel/UC1234567890",
            "https://evil.example/watch?v=TbjLbQVN2kE",
            "https://youtube.com.evil.example/watch?v=TbjLbQVN2kE",
            "https://vimeo.com/channels/staffpicks",
            "https://vimeo.com/123/<script>",
            "https://player.vimeo.com/video/1203014251?h=a1b2\"x",
            "javascript:alert(1)",
        ] {
            assert_eq!(yt(bad), None, "{bad}");
        }
        assert_eq!(parse_video(" https://youtu.be/TbjLbQVN2kE ").unwrap().url, "https://youtu.be/TbjLbQVN2kE");
    }

    #[test]
    fn the_gallery_plays_each_video_once_and_hidden_comments_are_noticed() {
        let d = parse_details(
            &json!({
                "_idRow": 7, "_sName": "Skin", "_tsDateAdded": 1, "_sCommentsMode": "hidden",
                "_aEmbeddedMedia": [
                    "https://www.youtube.com/watch?v=TbjLbQVN2kE",
                    "https://youtu.be/TbjLbQVN2kE",
                    "https://vimeo.com/1203014251",
                    "https://streamable.example/abc"
                ]
            }),
            "Mod",
        )
        .unwrap();
        assert_eq!(d.videos.len(), 4);
        let embeds: Vec<_> = d.embeds.iter().map(|e| (e.provider.as_str(), e.id.as_str())).collect();
        assert_eq!(embeds, vec![("youtube", "TbjLbQVN2kE"), ("vimeo", "1203014251")]);
        assert!(d.comments_hidden);
        let open = parse_details(&json!({"_idRow": 8, "_sName": "Open", "_tsDateAdded": 1, "_sCommentsMode": "open"}), "Mod").unwrap();
        assert!(!open.comments_hidden && open.embeds.is_empty());
        let posts = parse_posts(&json!({"_aRecords": [{"_idRow": 13650771, "_tsDateAdded": 5, "_sText": "Nice"}]}), 1);
        assert_eq!(posts.records[0].profile_url, "https://gamebanana.com/posts/13650771");
    }

    #[test]
    fn update_notes_and_comments_are_parsed() {
        assert_eq!(updates_url("Mod", 7).unwrap(), format!("{API_BASE}/Mod/7/Updates?_nPage=1&_nPerpage=10"));
        assert_eq!(posts_url("Wip", 7, 0).unwrap(), format!("{API_BASE}/Wip/7/Posts?_nPage=1&_nPerpage=15&_sSort=popular"));
        assert!(posts_url("Tool", 7, 1).is_err());
        let notes = parse_updates(&json!({
            "_aMetadata": {"_nRecordCount": 12, "_nPerpage": 10, "_bIsComplete": false},
            "_aRecords": [
                {"_idRow": 2, "_sName": "Second release", "_sVersion": "4.2", "_tsDateAdded": 200, "_sText": "<p>Fixes</p>",
                 "_aChangeLog": [{"text": "Fixed the hat", "cat": "Bugfix"}, {"text": "New colours"}, {"cat": "Addition"}]},
                {"_idRow": 1, "_tsDateAdded": 100, "_bIsTrashed": true},
                {"_idRow": 3, "_tsDateAdded": 50}
            ]
        }));
        assert_eq!(notes.total, 12);
        assert_eq!(notes.records.len(), 2);
        assert_eq!((notes.records[0].name.as_str(), notes.records[0].version.as_deref(), notes.records[0].date), ("Second release", Some("4.2"), 200));
        assert_eq!(notes.records[0].changes.len(), 2);
        assert_eq!(notes.records[0].changes[0].kind.as_deref(), Some("Bugfix"));
        assert_eq!(notes.records[1].name, "Update");

        let posts = parse_posts(
            &json!({
                "_aMetadata": {"_nRecordCount": 242, "_nPerpage": 15, "_bIsComplete": false},
                "_aRecords": [
                    {"_idRow": 9, "_tsDateAdded": 5, "_sText": "<p>Nice</p>", "_nReplyCount": 3, "_iPinLevel": 1, "_aPoster": {"_sName": "fan"}},
                    {"_idRow": 10, "_tsDateAdded": 6, "_sText": "  "},
                    {"_idRow": 11, "_tsDateAdded": 7, "_sText": "Thanks"}
                ]
            }),
            2,
        );
        assert_eq!((posts.total, posts.page, posts.is_complete, posts.records.len()), (242, 2, false, 2));
        assert_eq!((posts.records[0].author.as_deref(), posts.records[0].replies, posts.records[0].pinned), (Some("fan"), 3, true));
        assert_eq!(posts.records[1].author, None);
        // No flag: a short page is the last one.
        assert!(parse_posts(&json!({"_aRecords": []}), 1).is_complete);
    }

    #[test]
    fn parses_details_with_files_links_and_credits() {
        let mut v = sample_record();
        let extra = json!({
            "_sText": "<p>Glowing <b>skin</b></p><script>alert(1)</script>",
            "_sDescription": "A neon recolour",
            "_sVersion": "1.2",
            // The live API sends the licence as HTML: a badge image plus a link.
            "_sLicense": "<a rel=\"license\" href=\"http://creativecommons.org/licenses/by-nc-nd/4.0/\"><img alt=\"Creative Commons License\" src=\"https://i.creativecommons.org/l/by-nc-nd/4.0/88x31.png\" /></a><br />This work is licensed under a <a rel=\"license\" href=\"http://creativecommons.org/licenses/by-nc-nd/4.0/\">Creative Commons Attribution-NonCommercial-NoDerivs 4.0 Unported License</a>.",
            "_aSuperCategory": { "_sName": "Skins" },
            "_aCategory": { "_sName": "Infernus" },
            "_aFiles": [
                { "_idRow": 111, "_sFile": "neon_v1_a1b2c.zip", "_nFilesize": 1048576, "_tsDateAdded": 100,
                  "_nDownloadCount": 10, "_sDownloadUrl": "https://evil.example/steal", "_sMd5Checksum": "abc" },
                { "_idRow": 222, "_sFile": "neon_v2_d4e5f.zip", "_nFilesize": 2097152, "_tsDateAdded": 200,
                  "_nDownloadCount": 5, "_sDescription": "Fixed hair" }
            ],
            "_aArchivedFiles": [ { "_idRow": 99, "_sFile": "old.zip", "_tsDateAdded": 50 } ],
            "_aAlternateFileSources": [
                { "url": "https://drive.example.com/file", "description": "Mirror" },
                { "url": "javascript:alert(1)", "description": "bad" }
            ],
            "_aCredits": [ { "_sGroupName": "Authors", "_aAuthors": [
                { "_sName": "modder", "_sRole": "Textures" }, { "_sName": "helper" } ] } ]
        });
        v.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        v.as_object_mut().unwrap().remove("_aRootCategory");
        v.as_object_mut().unwrap().remove("_aSubCategory");

        let d = parse_details(&v, "Mod").unwrap();
        assert_eq!(d.summary.hero.as_deref(), Some("Infernus"));
        assert_eq!(d.version.as_deref(), Some("1.2"));
        assert_eq!(
            d.license.as_deref(),
            Some("This work is licensed under a Creative Commons Attribution-NonCommercial-NoDerivs 4.0 Unported License."),
            "the licence is plain text, not markup"
        );
        assert_eq!(d.downloads, 15);
        assert_eq!(d.files.iter().map(|f| f.id).collect::<Vec<_>>(), vec![222, 111, 99]);
        assert!(d.files[2].archived && !d.files[0].archived);
        assert_eq!(d.files[1].download_url, "https://gamebanana.com/dl/111", "URL rebuilt from id");
        assert_eq!(d.files[0].description.as_deref(), Some("Fixed hair"));
        assert_eq!(d.external_links.len(), 1);
        assert_eq!(d.credits, vec!["modder (Textures)", "helper"]);
        assert!(d.description_html.contains("<script>"), "raw HTML is passed on for the UI to sanitise");
        assert!(!d.removed);

        let json = serde_json::to_value(&d).unwrap();
        assert_eq!(json["name"], "Neon Infernus", "summary fields are flattened");
        assert_eq!(json["files"][0]["dateAdded"], 200);
    }

    #[test]
    fn details_errors_and_removed_flags() {
        let err = parse_details(
            &json!({"_sErrorCode": "NOT_FOUND", "_sErrorMessage": "Mod not found"}),
            "Mod",
        )
        .unwrap_err();
        assert!(err.to_string().contains("Mod not found"));
        assert!(parse_details(&json!({}), "Mod").is_err());
        assert!(is_removed(&json!({"_bIsTrashed": true})));
        assert!(is_removed(&json!({"_bIsPrivate": 1})));
        assert!(!is_removed(&json!({"_bIsTrashed": false})));
    }

    #[test]
    fn parses_category_trees_in_both_shapes() {
        let tree = json!([
            { "_idRow": 2, "_sName": "Skins", "_nItemCount": 900, "_aChildren": [
                { "_idRow": 21, "_sName": "Wraith", "_nItemCount": 30 },
                { "_idRow": 20, "_sName": "Abrams", "_nItemCount": 40,
                  "_sIconUrl": "https://images.gamebanana.com/img/ico/a.png" }
            ]},
            { "_idRow": 1, "_sName": "HUD", "_nItemCount": 80 },
            { "_sName": "broken" }
        ]);
        let cats = parse_categories(&tree);
        assert_eq!(cats.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), vec!["HUD", "Skins"]);
        assert_eq!(
            cats[1].children.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(),
            vec!["Abrams", "Wraith"]
        );
        assert!(cats[1].children[0].icon.is_some());

        let keyed = json!({ "0": { "_idRow": 5, "_sName": "Maps", "_nItemCount": 3 } });
        assert_eq!(parse_categories(&keyed)[0].id, 5);
        assert!(parse_categories(&Value::Null).is_empty());
    }

    #[test]
    fn one_click_links() {
        let expected = OneClick {
            model: "Mod".into(),
            item_id: 5678,
            file_id: Some(1234),
        };
        for link in [
            "dcmm:https://gamebanana.com/mmdl/1234,Mod,5678",
            "dcmm://https://gamebanana.com/mmdl/1234,Mod,5678/",
            "DCMM://https//gamebanana.com/mmdl/1234,Mod,5678",
            "dcmm:https://gamebanana.com/mmdl/1234,Mod,5678,zip",
            "dcmm://install?model=Mod&id=5678&file=1234",
            "dcmm://install/?id=5678&file=1234",
        ] {
            assert_eq!(parse_one_click(link).unwrap(), expected, "{link}");
        }
        assert_eq!(
            parse_one_click("dcmm:https://files.gamebanana.com/mods/skin.zip,Sound,77").unwrap(),
            OneClick { model: "Sound".into(), item_id: 77, file_id: None }
        );
        for bad in [
            "dcmm:https://evil.example/mmdl/1,Mod,2",
            "dcmm:https://gamebanana.com/mmdl/1,Tool,2",
            "dcmm:https://gamebanana.com/mmdl/1,Mod,abc",
            "dcmm://install?file=3",
            "other:https://gamebanana.com/mmdl/1,Mod,2",
            "dcmm:",
        ] {
            assert!(parse_one_click(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn works_in_progress_are_a_section_with_a_state_and_no_version() {
        assert_eq!(check_model("wip").unwrap(), "Wip");
        assert_eq!(profile_url("Wip", 100671), "https://gamebanana.com/wips/100671");
        assert_eq!(
            categories_url("Wip").unwrap(),
            "https://gamebanana.com/apiv11/Util/WipCategory/NestedStructure?_idGameRow=20948"
        );
        // The profile page of a work in progress has no files; this request has.
        let files = files_url("Wip", 9).unwrap();
        assert!(files.starts_with("https://gamebanana.com/apiv11/Wip/9?"), "{files}");
        assert!(files.contains("_aFiles") && !files.contains("_sVersion"), "{files}");
        assert!(files_url("Mod", 9).unwrap().contains("_sVersion"));
        let url = list_url(&ListQuery {
            model: "Wip".into(),
            sort: Sort::Likes,
            category_id: Some(2976),
            ..ListQuery::default()
        })
        .unwrap();
        assert!(url.starts_with("https://gamebanana.com/apiv11/Wip/Index?"), "{url}");

        let page = parse_page(
            &serde_json::json!({
                "_aMetadata": { "_nRecordCount": 1 },
                "_aRecords": [{
                    "_idRow": 100671,
                    "_sModelName": "Wip",
                    "_sName": "Unfinished skin",
                    "_sDevelopmentState": "In Development",
                    "_iCompletionPercentage": 44,
                    "_bHasFiles": true,
                    "_aRootCategory": { "_sName": "Skins" }
                }]
            }),
            "Wip",
            1,
        );
        let wip = &page.records[0];
        assert_eq!(wip.model, "Wip");
        assert_eq!(wip.dev_state.as_deref(), Some("In Development"));
        assert_eq!(wip.progress, Some(44));
        assert_eq!(wip.profile_url, "https://gamebanana.com/wips/100671");
        // A mod has neither.
        let page = parse_page(&serde_json::json!({ "_aRecords": [{ "_idRow": 5, "_sName": "Mod" }] }), "Mod", 1);
        assert_eq!((page.records[0].dev_state.clone(), page.records[0].progress), (None, None));
    }

    #[test]
    fn every_sort_order_names_one_of_gamebananas() {
        let url = |sort| list_url(&ListQuery { sort, ..ListQuery::default() }).unwrap();
        for (sort, token) in [
            (Sort::Oldest, "Generic_Oldest"),
            (Sort::Name, "Generic_Alphabetically"),
            (Sort::NameReverse, "Generic_ReverseAlphabetically"),
            (Sort::Comments, "Generic_MostCommented"),
            (Sort::LatestComment, "Generic_LatestComment"),
        ] {
            assert!(url(sort).ends_with(&format!("_sSort={token}")), "{}", url(sort));
        }
        // The interface names them in camelCase.
        assert_eq!(serde_json::from_str::<Sort>("\"nameReverse\"").unwrap(), Sort::NameReverse);
        assert_eq!(serde_json::from_str::<Sort>("\"latestComment\"").unwrap(), Sort::LatestComment);
        let page = parse_page(&serde_json::json!({ "_aRecords": [{ "_idRow": 5, "_sName": "Mod", "_nPostCount": 12 }] }), "Mod", 1);
        assert_eq!(page.records[0].comments, 12);
    }

    #[test]
    fn a_name_can_say_that_a_mod_is_mature() {
        for name in ["Ivy NSFW", "Nude Haze (18+)", "haze r-18 skin", "Lewd Lash", "[R18] Vindicta", "Topless Abrams!", "x 18+"] {
            assert!(looks_mature(name), "{name}");
        }
        for name in ["Denuded Forest Map", "Haze Noir", "Non-NSFW Ivy", "Not nsfw version", "R1800 crosshair", "Skin 18", "218+ FPS config", "Sexy Seven", "Futaba Lash"] {
            assert!(!looks_mature(name), "{name}");
        }
        let marked = parse_summary(&json!({ "_idRow": 5, "_sName": "Nude Ivy", "_sModelName": "Mod", "_bIsNsfw": true }), "Mod").unwrap();
        assert!(marked.nsfw && !marked.nsfw_likely, "marked is not merely likely");
        let unmarked = parse_summary(&json!({ "_idRow": 6, "_sName": "Nude Ivy", "_sModelName": "Mod" }), "Mod").unwrap();
        assert!(!unmarked.nsfw && unmarked.nsfw_likely);
    }
}
