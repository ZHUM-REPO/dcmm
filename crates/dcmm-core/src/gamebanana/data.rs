//! What GameBanana answers with, as the rest of DCMM uses it.

use crate::updates::RemoteFile;
use serde::Serialize;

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
    /// The game it is for, if that is not Deadlock: GameBanana has mods for
    /// thousands of games, and an address or a link can name any of them.
    pub other_game: Option<String>,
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
    /// Where the author can be found, as they wrote it on their profile.
    pub contacts: Vec<Contact>,
    pub banned: bool,
}

/// One way to reach an author.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Contact {
    /// "Discord", "Twitter/X", or what the author called it.
    pub name: String,
    /// A name there, or an address.
    pub value: String,
    /// The page it leads to, if it leads to one.
    pub url: Option<String>,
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
