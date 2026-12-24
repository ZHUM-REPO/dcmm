//! The picture behind the app (Settings > Themes > Background picture).
//!
//! The interface scales a picture down and hands it over as a JPEG. It is
//! kept as `background.jpg` in DCMM's data folder and given back as a data
//! URL when the app starts. A picture from a link is fetched once, here, and
//! goes the same way: the web view never asks the other site for it again.

use crate::error::{CmdError, CmdResult};
use crate::services::net;
use crate::state::AppState;
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use futures_util::StreamExt;
use std::path::PathBuf;
use std::time::Duration;
use tauri::State;

const FILE: &str = "background.jpg";
/// The stored picture. The interface sends a JPEG of at most 2560 pixels,
/// which stays far below this.
const MAX_STORED: usize = 6 * 1024 * 1024;
/// A picture from a link, before the interface scales it down.
const MAX_FETCHED: usize = 25 * 1024 * 1024;
const JPEG_URL: &str = "data:image/jpeg;base64,";
const USER_AGENT: &str = concat!("DCMM/", env!("CARGO_PKG_VERSION"), " (background picture)");

fn file(state: &AppState) -> PathBuf {
    state.data_dir.join(FILE)
}

/// What kind of picture these bytes are, by how they start.
fn picture_kind(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0xFF, 0xD8, 0xFF, ..] => Some("image/jpeg"),
        [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, ..] => Some("image/png"),
        [b'G', b'I', b'F', b'8', b'7' | b'9', b'a', ..] => Some("image/gif"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("image/webp"),
        [_, _, _, _, b'f', b't', b'y', b'p', b'a', b'v', b'i', b'f' | b's', ..] => Some("image/avif"),
        [b'B', b'M', ..] => Some("image/bmp"),
        _ => None,
    }
}

/// The JPEG inside a data URL the interface sent, if it is one.
fn stored_jpeg(picture: &str) -> Result<Vec<u8>, &'static str> {
    let encoded = picture.strip_prefix(JPEG_URL).ok_or("the background has to be a JPEG picture")?;
    if encoded.len() > MAX_STORED / 3 * 4 + 4 {
        return Err("the background picture is too large");
    }
    let bytes = STANDARD.decode(encoded).map_err(|_| "the background picture is damaged")?;
    if picture_kind(&bytes) != Some("image/jpeg") {
        return Err("the background has to be a JPEG picture");
    }
    Ok(bytes)
}

/// The link of a picture: https, with a host, without a login in it.
fn picture_link(text: &str) -> Result<url::Url, &'static str> {
    let link = url::Url::parse(text.trim()).map_err(|_| "That is not a link.")?;
    if link.scheme() != "https" {
        return Err("The link has to start with https://");
    }
    if link.host_str().is_none_or(str::is_empty) || !link.username().is_empty() || link.password().is_some() {
        return Err("That link cannot be used.");
    }
    Ok(link)
}

/// Draws everything in the window at this size, in percent of the normal
/// one. It is the web view's own zoom, as in a browser: text, pictures and
/// spacing grow together and the page still fills the window.
pub fn apply_zoom(window: &tauri::WebviewWindow, percent: u32) {
    match window.set_zoom(f64::from(percent) / 100.0) {
        Ok(()) => log::info!("the window's content is drawn at {percent} %"),
        Err(e) => log::warn!("the zoom could not be set to {percent} %: {e}"),
    }
}

/// The saved background picture as a data URL, if there is one.
#[tauri::command]
pub async fn background_get(state: State<'_, AppState>) -> CmdResult<Option<String>> {
    let path = file(&state);
    tauri::async_runtime::spawn_blocking(move || match std::fs::read(&path) {
        Ok(bytes) if bytes.len() <= MAX_STORED && picture_kind(&bytes) == Some("image/jpeg") => Ok(Some(format!("{JPEG_URL}{}", STANDARD.encode(bytes)))),
        Ok(bytes) => {
            log::warn!("{} is not a picture DCMM saved ({} bytes); no background picture is shown", path.display(), bytes.len());
            Ok(None)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(CmdError::new("io", format!("could not read {}: {e}", path.display()))),
    })
    .await
    .map_err(CmdError::internal)?
}

/// Keeps the picture the interface made (a JPEG as a data URL).
#[tauri::command]
pub async fn background_set(state: State<'_, AppState>, picture: String) -> CmdResult<()> {
    let bytes = stored_jpeg(&picture).map_err(CmdError::invalid)?;
    let path = file(&state);
    tauri::async_runtime::spawn_blocking(move || {
        dcmm_core::util::atomic_write(&path, &bytes)?;
        log::info!("background picture saved ({} KB)", bytes.len() / 1024);
        Ok(())
    })
    .await
    .map_err(CmdError::internal)?
}

/// Removes the saved picture.
#[tauri::command]
pub async fn background_clear(state: State<'_, AppState>) -> CmdResult<()> {
    let path = file(&state);
    match std::fs::remove_file(&path) {
        Ok(()) => {
            log::info!("background picture removed");
            Ok(())
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(CmdError::new("io", format!("could not remove {}: {e}", path.display()))),
    }
}

/// Fetches a picture from a link, once, and hands it to the interface as a
/// data URL. Only https; a login in the link, a file that is no picture and
/// anything larger than 25 MB are refused. The proxy from Settings > Network
/// is used.
#[tauri::command]
pub async fn background_fetch(state: State<'_, AppState>, url: String) -> CmdResult<String> {
    let link = picture_link(&url).map_err(CmdError::invalid)?;
    let host = link.host_str().unwrap_or_default().to_string();
    let (proxy, password) = state.run(|m| Ok((m.settings().proxy.clone(), m.proxy_password()))).await?;
    let network = |what: &str, e: &dyn std::fmt::Display| {
        log::warn!("background picture from {host}: {what}: {e}");
        CmdError::new("network", format!("The picture could not be fetched from {host}: {what}."))
    };
    let builder = reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .https_only(true)
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(60))
        .redirect(reqwest::redirect::Policy::limited(5));
    let client = net::with_proxy(builder, &proxy, password.as_deref()).and_then(reqwest::ClientBuilder::build).map_err(|e| network("no connection could be set up", &e))?;
    let response = client.get(link).header(reqwest::header::ACCEPT, "image/*").send().await.map_err(|e| network("the site did not answer", &e))?;
    if !response.status().is_success() {
        return Err(network("the site refused", &response.status()));
    }
    if response.content_length().is_some_and(|n| n > MAX_FETCHED as u64) {
        return Err(CmdError::invalid("That picture is larger than 25 MB."));
    }
    let mut bytes = Vec::new();
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| network("the download broke off", &e))?;
        if bytes.len() + chunk.len() > MAX_FETCHED {
            return Err(CmdError::invalid("That picture is larger than 25 MB."));
        }
        bytes.extend_from_slice(&chunk);
    }
    let Some(kind) = picture_kind(&bytes) else {
        log::warn!("background picture from {host}: {} bytes that are no picture", bytes.len());
        return Err(CmdError::invalid("That link does not lead to a picture (JPEG, PNG, WebP, GIF, AVIF or BMP). A page that shows a picture is not the picture itself."));
    };
    log::info!("background picture fetched from {host} ({} KB, {kind})", bytes.len() / 1024);
    Ok(format!("data:{kind};base64,{}", STANDARD.encode(bytes)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_are_known_by_their_first_bytes() {
        assert_eq!(picture_kind(&[0xFF, 0xD8, 0xFF, 0xE0, 0, 16]), Some("image/jpeg"));
        assert_eq!(picture_kind(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"), Some("image/png"));
        assert_eq!(picture_kind(b"GIF89a\x01\0"), Some("image/gif"));
        assert_eq!(picture_kind(b"RIFF\x24\0\0\0WEBPVP8 "), Some("image/webp"));
        assert_eq!(picture_kind(b"\0\0\0\x1cftypavif\0\0"), Some("image/avif"));
        assert_eq!(picture_kind(b"BM\x36\0"), Some("image/bmp"));
        assert_eq!(picture_kind(b"<!doctype html><html>"), None);
        assert_eq!(picture_kind(b"<svg xmlns=\"http://www.w3.org/2000/svg\">"), None, "no drawings with code in them");
        assert_eq!(picture_kind(b"RIFF\x24\0\0\0WAVEfmt "), None);
        assert_eq!(picture_kind(&[]), None);
    }

    #[test]
    fn only_a_jpeg_from_the_interface_is_kept() {
        let jpeg = format!("{JPEG_URL}{}", STANDARD.encode([0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3]));
        assert_eq!(stored_jpeg(&jpeg).unwrap(), [0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3]);
        // Another kind under a JPEG's name, another kind of data URL, broken text.
        let png = format!("{JPEG_URL}{}", STANDARD.encode(b"\x89PNG\r\n\x1a\n"));
        assert!(stored_jpeg(&png).is_err());
        assert!(stored_jpeg("data:image/png;base64,iVBORw0KGgo=").is_err());
        assert!(stored_jpeg(&format!("{JPEG_URL}not base64!")).is_err());
        assert!(stored_jpeg("https://example.org/picture.jpg").is_err());
        let huge = format!("{JPEG_URL}{}", "A".repeat(MAX_STORED / 3 * 4 + 8));
        assert_eq!(stored_jpeg(&huge), Err("the background picture is too large"));
    }

    #[test]
    fn a_picture_link_is_https_and_carries_no_login() {
        assert_eq!(picture_link("  https://images.example.org/a/b.jpg?size=big ").unwrap().host_str(), Some("images.example.org"));
        assert!(picture_link("http://images.example.org/b.jpg").is_err(), "not without encryption");
        assert!(picture_link("https://me:secret@example.org/b.jpg").is_err());
        assert!(picture_link("file:///C:/Users/me/picture.jpg").is_err());
        assert!(picture_link("data:image/png;base64,iVBORw0KGgo=").is_err());
        assert!(picture_link("javascript:alert(1)").is_err());
        assert!(picture_link("just some words").is_err());
        assert!(picture_link("").is_err());
    }
}
