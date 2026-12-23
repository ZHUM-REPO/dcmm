//! Parsers for the community Deadlock API (<https://deadlock-api.com>):
//! hero list, hero win/pick rates and official patch notes.

use serde::Serialize;
use serde_json::Value;

pub const API_BASE: &str = "https://api.deadlock-api.com";

pub fn heroes_url() -> String {
    format!("{API_BASE}/v1/assets/heroes?language=english&only_active=true")
}

/// Hero statistics since `min_unix`, optionally limited to a rank range
/// (badge levels run from 0 to 116).
pub fn hero_stats_url(min_unix: i64, min_badge: Option<u32>, max_badge: Option<u32>) -> String {
    let mut url = format!("{API_BASE}/v1/analytics/hero-stats?min_unix_timestamp={min_unix}");
    if let Some(b) = min_badge {
        url.push_str(&format!("&min_average_badge={}", b.min(116)));
    }
    if let Some(b) = max_badge {
        url.push_str(&format!("&max_average_badge={}", b.min(116)));
    }
    url
}

pub fn patches_url() -> String {
    format!("{API_BASE}/v1/patches")
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hero {
    pub id: u32,
    pub name: String,
    /// Internal name such as `hero_inferno`.
    pub class_name: String,
    pub icon: Option<String>,
    pub card: Option<String>,
    /// The hero looking pleased, and the art behind them (a large picture).
    pub pose: Option<String>,
    pub background: Option<String>,
    /// The hero's color in the game's interface, `#rrggbb`.
    pub color: Option<String>,
    pub role: Option<String>,
}

fn image(images: &Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|k| {
        images
            .get(*k)
            .and_then(Value::as_str)
            .filter(|u| u.starts_with("https://"))
            .map(str::to_string)
    })
}

/// Parses the hero list, keeping only heroes players can actually pick.
///
/// The request asks for active heroes only, so `in_development` is not a
/// reason to drop one: newly released heroes keep that flag for months while
/// being fully playable (and show up in the match statistics).
pub fn parse_heroes(v: &Value) -> Vec<Hero> {
    let Some(list) = v.as_array() else {
        return Vec::new();
    };
    let flag = |h: &Value, key: &str| h.get(key).and_then(Value::as_bool).unwrap_or(false);
    let mut heroes: Vec<Hero> = list
        .iter()
        .filter(|h| !flag(h, "disabled"))
        .filter(|h| h.get("player_selectable").is_none() || flag(h, "player_selectable"))
        .filter_map(|h| {
            let id = h.get("id")?.as_u64()? as u32;
            let name = h.get("name")?.as_str()?.trim().to_string();
            if name.is_empty() {
                return None;
            }
            let images = h.get("images").unwrap_or(&Value::Null);
            Some(Hero {
                id,
                name,
                class_name: h
                    .get("class_name")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                icon: image(
                    images,
                    &["icon_image_small_webp", "icon_image_small", "minimap_image_webp", "minimap_image"],
                ),
                card: image(
                    images,
                    &["icon_hero_card_webp", "icon_hero_card", "top_bar_vertical_image_webp", "top_bar_vertical_image"],
                ),
                pose: image(images, &["hero_card_gloat_webp", "hero_card_gloat", "icon_hero_card_webp", "icon_hero_card"]),
                background: image(images, &["background_image_webp", "background_image"]),
                color: h
                    .get("colors")
                    .and_then(|c| c.get("style_hex"))
                    .and_then(Value::as_str)
                    .filter(|c| c.len() == 7 && c.starts_with('#') && c[1..].bytes().all(|b| b.is_ascii_hexdigit()))
                    .map(str::to_string),
                role: h
                    .get("description")
                    .and_then(|d| d.get("role"))
                    .and_then(Value::as_str)
                    .map(strip_html)
                    .filter(|s| !s.is_empty()),
            })
        })
        .collect();
    heroes.sort_by_key(|h| h.name.to_lowercase());
    heroes
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HeroStat {
    pub hero_id: u32,
    pub matches: u64,
    pub wins: u64,
    pub losses: u64,
    /// 0..1
    pub win_rate: f64,
    /// Share of matches the hero appears in, 0..1.
    pub pick_rate: f64,
    pub avg_kills: f64,
    pub avg_deaths: f64,
    pub avg_assists: f64,
    pub avg_net_worth: f64,
}

/// Players per match (6 v 6); used to turn hero appearances into a pick rate.
const PLAYERS_PER_MATCH: f64 = 12.0;

/// Parses hero statistics, merging rows if the API returned several buckets.
pub fn parse_hero_stats(v: &Value) -> Vec<HeroStat> {
    use std::collections::BTreeMap;
    let Some(rows) = v.as_array() else {
        return Vec::new();
    };
    let num = |row: &Value, key: &str| row.get(key).and_then(Value::as_f64).unwrap_or(0.0);

    // hero id -> [matches, wins, losses, kills, deaths, assists, net worth]
    let mut totals: BTreeMap<u32, [f64; 7]> = BTreeMap::new();
    for row in rows {
        let Some(id) = row.get("hero_id").and_then(Value::as_u64) else {
            continue;
        };
        let t = totals.entry(id as u32).or_insert([0.0; 7]);
        for (slot, key) in [
            "matches",
            "wins",
            "losses",
            "total_kills",
            "total_deaths",
            "total_assists",
            "total_net_worth",
        ]
        .iter()
        .enumerate()
        {
            t[slot] += num(row, key).max(0.0);
        }
    }

    let appearances: f64 = totals.values().map(|t| t[0]).sum();
    let total_matches = appearances / PLAYERS_PER_MATCH;
    let mut stats: Vec<HeroStat> = totals
        .into_iter()
        .filter(|(_, t)| t[0] > 0.0)
        .map(|(hero_id, t)| {
            let matches = t[0];
            HeroStat {
                hero_id,
                matches: matches as u64,
                wins: t[1] as u64,
                losses: t[2] as u64,
                win_rate: t[1] / matches,
                pick_rate: if total_matches > 0.0 {
                    (matches / total_matches).min(1.0)
                } else {
                    0.0
                },
                avg_kills: t[3] / matches,
                avg_deaths: t[4] / matches,
                avg_assists: t[5] / matches,
                avg_net_worth: t[6] / matches,
            }
        })
        .collect();
    stats.sort_by(|a, b| b.win_rate.total_cmp(&a.win_rate));
    stats
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Patch {
    pub title: String,
    /// Publication date as sent by the API (RFC 2822 or ISO 8601).
    pub date: String,
    pub link: String,
    /// Plain-text beginning of the notes.
    pub excerpt: String,
}

/// Parses the patch-notes feed (newest first), keeping at most `limit` entries.
pub fn parse_patches(v: &Value, limit: usize) -> Vec<Patch> {
    let Some(list) = v.as_array() else {
        return Vec::new();
    };
    list.iter()
        .filter_map(|p| {
            let title = p.get("title")?.as_str()?.trim().to_string();
            let link = p.get("link").and_then(Value::as_str).unwrap_or_default();
            let body = p
                .get("content_encoded")
                .or_else(|| p.get("content"))
                .and_then(Value::as_str)
                .unwrap_or_default();
            let mut excerpt: String = strip_html(body).chars().take(280).collect();
            if excerpt.chars().count() == 280 {
                excerpt.push('…');
            }
            Some(Patch {
                title,
                date: p
                    .get("pub_date")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                link: if link.starts_with("https://") {
                    link.to_string()
                } else {
                    String::new()
                },
                excerpt,
            })
        })
        .take(limit)
        .collect()
}

/// Removes tags and collapses whitespace; decodes the few entities that
/// matter for readable plain text.
///
/// Block-level tags and line breaks become a space; inline tags (links, bold,
/// images) vanish without one, so `<a>licence</a>.` stays `licence.`.
pub fn strip_html(html: &str) -> String {
    const BLOCK: &[&str] = &[
        "br", "p", "div", "li", "ul", "ol", "tr", "td", "th", "table", "hr", "blockquote", "pre",
        "h1", "h2", "h3", "h4", "h5", "h6", "section", "article", "header", "footer",
    ];
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        // "a < b" is text, not the start of a tag.
        let opens_tag = after
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '/' || c == '!');
        if !opens_tag {
            out.push('<');
            rest = after;
            continue;
        }
        let Some(end) = after.find('>') else {
            // An unterminated tag swallows the remainder, as a browser would.
            rest = "";
            break;
        };
        let name: String = after[..end]
            .trim_start_matches('/')
            .chars()
            .take_while(char::is_ascii_alphanumeric)
            .collect::<String>()
            .to_ascii_lowercase();
        if BLOCK.contains(&name.as_str()) {
            out.push(' ');
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    let decoded = out
        .replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&amp;", "&");
    decoded.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn urls() {
        assert_eq!(
            hero_stats_url(1_790_000_000, Some(70), Some(999)),
            "https://api.deadlock-api.com/v1/analytics/hero-stats?min_unix_timestamp=1790000000&min_average_badge=70&max_average_badge=116"
        );
        assert!(hero_stats_url(5, None, None).ends_with("min_unix_timestamp=5"));
        assert!(heroes_url().contains("/v1/assets/heroes?"));
    }

    #[test]
    fn parses_selectable_heroes_only() {
        let v = json!([
            { "id": 1, "class_name": "hero_inferno", "name": "Infernus", "player_selectable": true,
              "disabled": false, "in_development": false,
              "description": { "role": "<b>Lights up</b> enemies" },
              "images": { "icon_image_small": "https://assets-bucket.deadlock-api.com/x/inferno_sm.png",
                          "icon_hero_card_webp": "https://assets-bucket.deadlock-api.com/x/inferno_card.webp",
                          "icon_hero_card": "https://assets-bucket.deadlock-api.com/x/inferno_card.png" } },
            { "id": 6, "class_name": "hero_atlas", "name": "Abrams", "player_selectable": true,
              "disabled": false, "in_development": false, "images": { "minimap_image": "http://insecure/x.png" } },
            // Playable but still flagged as in development (seen live: Baba, Violet).
            { "id": 88, "class_name": "hero_baba", "name": "Baba", "player_selectable": true,
              "disabled": false, "in_development": true },
            { "id": 21, "class_name": "hero_kali", "name": "Kali", "disabled": true },
            { "id": 60, "class_name": "hero_dummy", "name": "Dummy", "player_selectable": false },
            { "name": "No id" }
        ]);
        let heroes = parse_heroes(&v);
        assert_eq!(
            heroes.iter().map(|h| h.name.as_str()).collect::<Vec<_>>(),
            vec!["Abrams", "Baba", "Infernus"]
        );
        let inferno = &heroes[2];
        assert_eq!(inferno.class_name, "hero_inferno");
        assert!(inferno.icon.as_deref().unwrap().ends_with("inferno_sm.png"));
        assert!(inferno.card.as_deref().unwrap().ends_with("inferno_card.webp"));
        assert_eq!(inferno.role.as_deref(), Some("Lights up enemies"));
        assert_eq!(heroes[0].icon, None, "non-https images are dropped");
        assert!(parse_heroes(&json!({"error": true})).is_empty());
    }

    #[test]
    fn computes_win_and_pick_rates() {
        // Two matches of 12 players: hero 1 appears in both, hero 2 in one, ...
        let mut rows = vec![
            json!({ "hero_id": 1, "matches": 2, "wins": 2, "losses": 0, "total_kills": 20,
                    "total_deaths": 4, "total_assists": 10, "total_net_worth": 60000 }),
            json!({ "hero_id": 2, "matches": 1, "wins": 0, "losses": 1, "total_kills": 3,
                    "total_deaths": 9, "total_assists": 2, "total_net_worth": 15000 }),
        ];
        // 21 more appearances spread over filler heroes to reach 24 in total.
        for id in 10..31 {
            rows.push(json!({ "hero_id": id, "matches": 1, "wins": 0, "losses": 1 }));
        }
        let stats = parse_hero_stats(&Value::Array(rows));
        let first = &stats[0];
        assert_eq!(first.hero_id, 1, "sorted by win rate");
        assert_eq!((first.matches, first.wins), (2, 2));
        assert!((first.win_rate - 1.0).abs() < 1e-9);
        assert!((first.pick_rate - 1.0).abs() < 1e-9, "in 2 of 2 matches");
        assert!((first.avg_kills - 10.0).abs() < 1e-9);
        assert!((first.avg_net_worth - 30000.0).abs() < 1e-9);
        let second = stats.iter().find(|s| s.hero_id == 2).unwrap();
        assert!((second.pick_rate - 0.5).abs() < 1e-9);
        assert!((second.win_rate - 0.0).abs() < 1e-9);
    }

    #[test]
    fn merges_bucketed_rows_and_skips_bad_ones() {
        let v = json!([
            { "hero_id": 3, "bucket": 1, "matches": 10, "wins": 6, "losses": 4 },
            { "hero_id": 3, "bucket": 2, "matches": 10, "wins": 4, "losses": 6 },
            { "hero_id": 4, "matches": 0, "wins": 0 },
            { "matches": 5 }
        ]);
        let stats = parse_hero_stats(&v);
        assert_eq!(stats.len(), 1);
        assert_eq!((stats[0].matches, stats[0].wins), (20, 10));
        assert!(parse_hero_stats(&json!("oops")).is_empty());
    }

    #[test]
    fn parses_patch_feed() {
        let long = "word ".repeat(200);
        let v = json!([
            { "title": " 12-09-2026 Update ", "pub_date": "Wed, 09 Dec 2026 02:14:00 +0000",
              "link": "https://forums.playdeadlock.com/threads/1/",
              "content_encoded": "<div><b>General</b><br/>- Fixed &amp; improved <i>things</i></div>" },
            { "title": "Older", "pub_date": "x", "link": "javascript:alert(1)", "content": long },
            { "pub_date": "no title" }
        ]);
        let patches = parse_patches(&v, 5);
        assert_eq!(patches.len(), 2);
        assert_eq!(patches[0].title, "12-09-2026 Update");
        assert_eq!(patches[0].excerpt, "General - Fixed & improved things");
        assert_eq!(patches[1].link, "", "only https links survive");
        assert!(patches[1].excerpt.ends_with('…'));
        assert_eq!(parse_patches(&v, 1).len(), 1);
    }

    #[test]
    fn strips_html() {
        assert_eq!(strip_html("<p>a&nbsp;b</p>\n<p>c &lt; d</p>"), "a b c < d");
        assert_eq!(strip_html("plain"), "plain");
        assert_eq!(strip_html("1 > 0"), "1 > 0");
        assert_eq!(strip_html("0 < 1 and 2 > 1"), "0 < 1 and 2 > 1");
        // Inline tags leave no gap; block tags and line breaks do.
        assert_eq!(strip_html("see <a href=\"x\">the <b>licence</b></a>."), "see the licence.");
        assert_eq!(strip_html("<img src=\"b.png\" /><br />one<br>two<div>three</div>"), "one two three");
        assert_eq!(strip_html("<P>UPPER</P><H2>case</H2>"), "UPPER case");
        assert_eq!(strip_html("cut <b off"), "cut");
        // Decoded once only: an escaped entity stays text.
        assert_eq!(strip_html("&amp;lt;b&amp;gt;"), "&lt;b&gt;");
    }
}
