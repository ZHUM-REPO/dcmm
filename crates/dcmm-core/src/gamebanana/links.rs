//! Links: to a submission, of one-click install buttons, to videos.

use super::*;
use crate::error::{Error, Result};
use serde::Serialize;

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
