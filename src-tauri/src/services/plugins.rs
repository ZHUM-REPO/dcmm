//! The plugins' side of the shell: their files for the window, and the hosts
//! they may ask.
//!
//! A plugin's script runs in a worker, behind a page that is DCMM's own
//! (`plugin/stage.js`), in a frame with an origin that is worth nothing
//! (`sandbox="allow-scripts"`). Every file comes from here, with rules that
//! let the frame and the worker load only what is in the plugin's package.
//! There is no way to DCMM's commands; the window answers the messages.

use crate::error::{CmdError, CmdResult};
use crate::services::http::{describe, Http};
use crate::state::AppState;
use dcmm_core::plugins::{Manifest, Plugin};
use futures_util::StreamExt;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue, CONTENT_TYPE};
use reqwest::{Method, Url};
use serde::Deserialize;
use std::collections::BTreeMap;
use tauri::http::{Response, StatusCode, Uri};
use tauri::{AppHandle, Manager};

pub const SCHEME: &str = "dcmm-plugin";

/// Where DCMM's own part of every page is; no plugin can have this id.
const OURS: &str = "-";
const OUR_FILES: [(&str, &str, &[u8]); 3] = [
    ("stage.js", "text/javascript; charset=utf-8", include_bytes!("plugin/stage.js")),
    ("api.js", "text/javascript; charset=utf-8", include_bytes!("plugin/api.js")),
    ("stage.css", "text/css; charset=utf-8", include_bytes!("plugin/stage.css")),
];

/// The most a host may answer a plugin with.
const MOST_ANSWER: usize = 10 * 1024 * 1024;

/// Where the window finds the files of a plugin.
fn base(id: &str) -> String {
    // WebView2 has no schemes of its own for pages; there it is a host.
    if cfg!(windows) { format!("http://{SCHEME}.localhost/{id}/") } else { format!("{SCHEME}://localhost/{id}/") }
}

/// What may be loaded for a plugin: its own files, and nothing from anywhere.
/// The only script of the page is DCMM's; the plugin's worker has these rules too.
fn rules(id: &str) -> String {
    let (own, ours) = (base(id), base(OURS));
    format!(
        "default-src 'none'; script-src {ours}stage.js 'wasm-unsafe-eval'; worker-src blob:; connect-src {own} {ours}api.js; style-src {ours}stage.css {own} 'unsafe-inline'; \
         img-src {own} data:; font-src {own} data:; form-action 'none'; base-uri 'none'; frame-src 'none'; object-src 'none'"
    )
}

/// The page of a plugin.
fn page(plugin: &Manifest) -> String {
    let ours = base(OURS);
    let style = plugin.style.as_ref().map(|s| format!("<link rel=\"stylesheet\" href=\"{}\">", escaped(s))).unwrap_or_default();
    format!(
        "<!doctype html><html lang=\"en\" data-script=\"{}\" data-api=\"{ours}api.js\"><head><meta charset=\"utf-8\"><title>Plugin</title><link rel=\"stylesheet\" href=\"{ours}stage.css\">{style}</head>\
         <body><main id=\"plugin\"></main><script src=\"{ours}stage.js\"></script></body></html>",
        escaped(&plugin.script)
    )
}

/// A path of a package as part of an address, and of a page.
fn escaped(path: &str) -> String {
    path.bytes().map(|b| if b.is_ascii_alphanumeric() || b"/-_.~".contains(&b) { char::from(b).to_string() } else { format!("%{b:02X}") }).collect()
}

/// A file for the frame of a plugin.
pub fn answer(app: &AppHandle, uri: &Uri) -> Response<Vec<u8>> {
    let path = percent(uri.path());
    let found = path.trim_start_matches('/').split_once('/').and_then(|(id, file)| {
        if id == OURS {
            return OUR_FILES.iter().find(|(name, ..)| *name == file).map(|(_, kind, bytes)| (id.to_string(), bytes.to_vec(), *kind));
        }
        let state = app.state::<AppState>();
        let shelf = state.plugins();
        let plugin = shelf.get(id).ok().filter(|p| p.enabled)?;
        let (bytes, kind) = if file.is_empty() { (page(&plugin.manifest).into_bytes(), "text/html; charset=utf-8") } else { shelf.file(id, file)? };
        Some((id.to_string(), bytes, kind))
    });
    // The frame has no origin that counts as the same one, not even with itself.
    let headed = Response::builder().header("X-Content-Type-Options", "nosniff").header("Cache-Control", "no-store").header("Access-Control-Allow-Origin", "*");
    let answer = match found {
        Some((id, bytes, kind)) => headed
            .header("Content-Type", kind)
            .header("Content-Security-Policy", rules(&id))
            .body(bytes),
        None => {
            log::warn!("plugins: there is nothing at {path}");
            headed.status(StatusCode::NOT_FOUND).header("Content-Security-Policy", "default-src 'none'").body(Vec::new())
        }
    };
    answer.unwrap_or_else(|e| {
        log::error!("plugins: {path} could not be answered: {e}");
        Response::new(Vec::new())
    })
}

/// `%20` and the like as what they stand for; anything else stays.
fn percent(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = (bytes[i] == b'%').then(|| text.get(i + 1..i + 3)).flatten().and_then(|h| u8::from_str_radix(h, 16).ok());
        out.push(hex.unwrap_or(bytes[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Something a plugin asks one of its hosts.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Asked {
    pub url: String,
    #[serde(default)]
    pub method: Option<String>,
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    #[serde(default)]
    pub body: Option<String>,
}

/// What came back: the status, the kind of content, and the content.
pub struct Answered {
    pub status: u16,
    pub kind: String,
    pub bytes: Vec<u8>,
}

fn refused(why: impl Into<String>) -> CmdError {
    CmdError::new("plugin", why)
}

/// Headers a plugin has no say in: who is asking, and as whom.
fn is_ours(name: &str) -> bool {
    ["cookie", "host", "origin", "referer", "user-agent", "connection", "content-length", "transfer-encoding", "upgrade", "te", "trailer", "expect"].contains(&name) || name.starts_with("proxy-") || name.starts_with("sec-")
}

fn headers(given: &BTreeMap<String, String>) -> Result<HeaderMap, String> {
    let mut out = HeaderMap::new();
    if given.len() > 40 {
        return Err("more than 40 headers".into());
    }
    for (name, value) in given {
        let name = HeaderName::from_bytes(name.to_ascii_lowercase().as_bytes()).map_err(|_| format!("\"{name}\" is not the name of a header"))?;
        if is_ours(name.as_str()) {
            return Err(format!("the header \"{name}\" is not a plugin's to set"));
        }
        out.insert(name, HeaderValue::from_str(value).map_err(|_| "a header has a value that cannot be sent")?);
    }
    Ok(out)
}

/// Asks a host for a plugin. Only the ones its manifest names, also when the
/// answer is a redirect, and without anything that is DCMM's or the user's.
pub async fn ask(state: &AppState, plugin: &Plugin, asked: Asked) -> CmdResult<Answered> {
    let id = &plugin.manifest.id;
    let url = Url::parse(&asked.url).map_err(|e| refused(format!("\"{}\" is not a web address: {e}", asked.url.chars().take(200).collect::<String>())))?;
    plugin.manifest.may_ask(&url).map_err(refused)?;
    let manifest = plugin.manifest.clone();
    let method = match asked.method.as_deref().unwrap_or("GET").to_ascii_uppercase().as_str() {
        "GET" => Method::GET,
        "HEAD" => Method::HEAD,
        "POST" => Method::POST,
        "PUT" => Method::PUT,
        "PATCH" => Method::PATCH,
        "DELETE" => Method::DELETE,
        other => return Err(refused(format!("\"{other}\" is not a way to ask"))),
    };
    let headers = headers(&asked.headers).map_err(refused)?;
    let (proxy, password) = state.run(|m| Ok((m.settings().proxy.clone(), m.proxy_password()))).await?;
    let client = Http::for_site(&proxy, password.as_deref(), move |url| manifest.may_ask(url)).map_err(CmdError::internal)?;
    let mut request = client.request(method.clone(), url.clone()).headers(headers);
    if let Some(body) = asked.body {
        request = request.body(body);
    }
    let response = request.send().await.map_err(|e| describe(&e, url.as_str()))?;
    let status = response.status().as_u16();
    let kind = response.headers().get(CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or_default().to_string();
    let mut bytes = Vec::new();
    let mut body = response.bytes_stream();
    while let Some(chunk) = body.next().await {
        bytes.extend_from_slice(&chunk.map_err(|e| describe(&e, url.as_str()))?);
        if bytes.len() > MOST_ANSWER {
            return Err(refused(format!("{} answers with more than a plugin can take ({})", url.host_str().unwrap_or_default(), dcmm_core::util::human_size(MOST_ANSWER as u64))));
        }
    }
    log::info!("plugins: {id} asked {method} {}{}: {status}, {} bytes", url.origin().ascii_serialization(), url.path(), bytes.len());
    Ok(Answered { status, kind, bytes })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plugin_loads_its_own_files_and_nothing_else() {
        let rules = rules("soul-diary");
        let (own, ours) = (base("soul-diary"), base(OURS));
        assert!(rules.starts_with("default-src 'none'") && own.ends_with("/soul-diary/"));
        for part in rules.split(';').map(str::trim) {
            let (what, from) = part.split_once(' ').unwrap();
            let words = ["'none'", "'unsafe-inline'", "'wasm-unsafe-eval'", "data:", "blob:"];
            assert!(from.split_whitespace().all(|f| f == own || f.starts_with(&ours) || words.contains(&f)), "{what} {from}");
            // The page has no script but DCMM's.
            assert!(what != "script-src" || from == format!("{ours}stage.js 'wasm-unsafe-eval'"), "{from}");
        }
    }

    #[test]
    fn the_page_names_the_files_of_a_plugin() {
        let mut plugin: Manifest = serde_json::from_value(serde_json::json!({ "id": "a-b", "name": "x", "version": "1", "script": "js/a \"b\"<&#?.js" })).unwrap();
        let text = page(&plugin);
        assert!(text.contains("data-script=\"js/a%20%22b%22%3C%26%23%3F.js\"") && text.matches("stylesheet").count() == 1 && text.matches("<script").count() == 1, "{text}");
        plugin.style = Some("look.css".into());
        assert!(page(&plugin).contains("href=\"look.css\""));
    }

    #[test]
    fn paths_come_as_they_are_meant() {
        assert_eq!(percent("/a/b%20c%2Fd%"), "/a/b c/d%");
        assert_eq!(percent("/a/%C3%A9%zz"), "/a/é%zz");
    }

    #[test]
    fn a_plugin_cannot_say_who_is_asking() {
        let given = |name: &str| headers(&BTreeMap::from([(name.to_string(), "x".to_string())]));
        for name in ["Cookie", "Host", "ORIGIN", "User-Agent", "Proxy-Authorization", "Sec-Fetch-Site", "not a header"] {
            assert!(given(name).is_err(), "{name}");
        }
        assert_eq!(given("X-Api-Key").unwrap().get("x-api-key").unwrap(), "x");
        assert!(headers(&BTreeMap::from([("a".to_string(), "b\r\nc: d".to_string())])).is_err());
    }
}
