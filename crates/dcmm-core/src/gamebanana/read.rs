//! Reads GameBanana's answers. All fields are read defensively because the
//! API is undocumented and records differ between endpoints.

use super::*;
use crate::error::{Error, Result};
use crate::model::NeededMod;
use crate::updates::RemoteFile;
use crate::GAMEBANANA_GAME_ID;
use serde_json::Value;

pub(super) fn text(v: &Value, key: &str) -> Option<String> {
    v.get(key)?
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

pub(super) fn uint(v: &Value, key: &str) -> u64 {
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
pub fn looks_mature(name: &str) -> bool {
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

/// Whether GameBanana marks a submission as NSFW. A list says that it has
/// content ratings; its page names them instead (`{"nu": "Nudity"}`, empty
/// when there are none), and is veiled for some of them only.
fn is_rated(v: &Value) -> bool {
    let named = match v.get("_aContentRatings") {
        Some(Value::Object(ratings)) => !ratings.is_empty(),
        Some(Value::Array(ratings)) => !ratings.is_empty(),
        _ => false,
    };
    named || flag(v, "_bIsNsfw") || flag(v, "_bHasContentRatings") || matches!(text(v, "_sInitialVisibility").as_deref(), Some("hide" | "warn"))
}

/// The answer to [`super::ratings_url`]: which of the submissions are marked.
pub fn parse_ratings(v: &Value) -> Vec<u64> {
    items(v).into_iter().filter(|v| is_rated(v)).map(|v| uint(v, "_idRow")).filter(|id| *id > 0).collect()
}

pub(super) fn flag(v: &Value, key: &str) -> bool {
    match v.get(key) {
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_i64().unwrap_or(0) != 0,
        Some(Value::String(s)) => matches!(s.as_str(), "1" | "true"),
        _ => false,
    }
}

/// GameBanana returns lists either as arrays or as objects keyed by index.
pub(super) fn items(v: &Value) -> Vec<&Value> {
    match v {
        Value::Array(a) => a.iter().collect(),
        Value::Object(o) => o.values().collect(),
        _ => Vec::new(),
    }
}

fn is_skins(name: &str) -> bool {
    name.to_ascii_lowercase().contains("skin")
}

pub(super) fn parse_summary(v: &Value, default_model: &str) -> Option<ModSummary> {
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
    let name = text(v, "_sName").unwrap_or_else(|| format!("{model} #{id}"));
    let nsfw = is_rated(v);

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
        .filter(|r| !is_removed(r))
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
        scan: Scan::of(v),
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

/// What a submission needs, as its author listed it: pairs of a name and,
/// usually, a link.
pub fn parse_requirements(v: &Value) -> Vec<Requirement> {
    v.get("_aRequirements")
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
        .collect()
}

/// The other mods, sounds and works in progress among what a submission needs.
pub fn needed_mods(requirements: &[Requirement]) -> Vec<NeededMod> {
    let needed = requirements.iter().filter_map(|r| Some(NeededMod { model: r.model.clone()?, item_id: r.item_id?, name: r.name.clone() }));
    needed.take(12).collect()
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

    let requirements = parse_requirements(v);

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
        other_game: v.get("_aGame").filter(|game| !matches!(uint(game, "_idRow"), 0) && uint(game, "_idRow") != u64::from(GAMEBANANA_GAME_ID)).map(|game| text(game, "_sName").unwrap_or_else(|| "another game".into())),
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
        .filter(|r| !is_removed(r))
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

/// Where a member can be found. GameBanana makes links of names at the sites
/// it knows; somebody can also give a whole address, or only a name.
fn contacts(member: &Value) -> Vec<Contact> {
    let short = |t: String| t.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(80).collect::<String>();
    let page = |address: &str| {
        let secure = address.strip_prefix("http://").map_or_else(|| address.to_string(), |rest| format!("https://{rest}"));
        https_host(&secure).map(|_| secure)
    };
    // `<a target="_blank" href="https://...">name</a>`
    let linked = |html: String| page(html.split_once("href=\"")?.1.split_once('"')?.0);
    let one = |c: &Value| {
        let value = text(c, "_sValue")?;
        let url = if value.contains("://") { page(&value) } else { text(c, "_sFormattedValue").and_then(linked) };
        Some(Contact { name: short(text(c, "_sTitle")?), value: short(value), url })
    };
    let found = member.get("_aContactInfo").map(items).unwrap_or_default().into_iter().filter_map(one);
    found.filter(|c| !c.name.is_empty() && !c.value.is_empty()).take(12).collect()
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
        contacts: contacts(v),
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
