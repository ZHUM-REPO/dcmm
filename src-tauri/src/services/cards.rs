//! Reads server cards: small files on somebody's web space that say where a
//! server is right now (see [`dcmm_core::server_card`]).

use crate::error::{CmdError, CmdResult};
use crate::services::http::{self, Http};
use crate::state::AppState;
use dcmm_core::server_card::{self, Card, InGist, Source};
use dcmm_core::util;
use reqwest::Url;
use serde::Serialize;
use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

/// A card that was read for the list is good for so long there. Joining
/// always reads it again.
const GOOD_FOR: Duration = Duration::from_secs(60);
const PATIENCE: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Read {
    #[serde(flatten)]
    pub card: Card,
    /// GitHub's API could not be asked, and what it gives out otherwise can
    /// be five minutes old.
    pub may_be_old: bool,
}

/// The cards that were read, by their address.
#[derive(Default)]
pub struct Cards(Mutex<HashMap<String, (Instant, Read)>>);

impl Cards {
    fn kept(&self, address: &str) -> Option<Read> {
        let cards = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        cards.get(address).filter(|(at, _)| at.elapsed() < GOOD_FOR).map(|(_, read)| read.clone())
    }
}

/// Why a card did not come.
enum Trouble {
    /// There is none.
    Missing,
    /// Another place may still have it.
    Other(CmdError),
}

/// Reads the card at an address. `fresh`: what was read a moment ago does not count.
pub async fn read(state: &AppState, address: &str, fresh: bool) -> CmdResult<Read> {
    if let Some(read) = state.cards.kept(address).filter(|_| !fresh) {
        return Ok(read);
    }
    let shown = server_card::for_log(address);
    let source = server_card::source(address)?;
    http::may_read_card(&source.url).map_err(CmdError::invalid)?;
    let (proxy, password) = state.run(|m| Ok((m.settings().proxy.clone(), m.proxy_password()))).await?;
    let client = Http::for_cards(&proxy, password.as_deref()).map_err(CmdError::internal)?;
    let begun = Instant::now();
    let (bytes, may_be_old) = fetch(&client, &source).await.inspect_err(|e| log::warn!("server card {shown}: not read after {} ms: {}", begun.elapsed().as_millis(), e.message))?;
    let card = server_card::read(&bytes).inspect_err(|e| log::warn!("server card {shown}: refused: {e}"))?;
    log::info!(
        "server card {shown}: \"{}\" is {}, started {}, read in {} ms{}",
        card.name,
        card.address.as_deref().map_or("closed".to_string(), |a| format!("at {a}")),
        card.started.map_or("at an unknown time".to_string(), util::local_stamp),
        begun.elapsed().as_millis(),
        if may_be_old { ", maybe from five minutes ago" } else { "" }
    );
    let read = Read { card, may_be_old };
    state.cards.0.lock().unwrap_or_else(PoisonError::into_inner).insert(address.to_string(), (Instant::now(), read.clone()));
    Ok(read)
}

/// What GitHub's API is asked for: the file as it is, instead of a
/// description of it, or all that is on a gist.
const THE_FILE: &str = "application/vnd.github.raw+json";
const THE_GIST: &str = "application/vnd.github+json";

/// The file, and whether it may be an old one.
async fn fetch(client: &reqwest::Client, source: &Source) -> CmdResult<(Vec<u8>, bool)> {
    let found = |answer: Result<Vec<u8>, Trouble>| match answer {
        Ok(bytes) => Ok(bytes),
        Err(Trouble::Missing) => Err(CmdError::new("not_found", "There is no server card at this address (any more). Ask whoever runs the server for the right one.")),
        Err(Trouble::Other(e)) => Err(e),
    };
    let api = source.instead.as_ref().map(|_| if source.gist { THE_GIST } else { THE_FILE });
    match (get(client, &source.url, api).await, &source.instead) {
        (Ok(answer), _) if source.gist => match server_card::in_gist(&answer)? {
            InGist::Card(bytes) => Ok((bytes, false)),
            InGist::At(url) => Ok((found(get(client, &url, None).await)?, false)),
        },
        // GitHub promises that whoever has the address of a secret gist can see
        // it, but says so of its pages and not of its API.
        (Err(trouble), Some(plain)) if source.gist || matches!(trouble, Trouble::Other(_)) => {
            let why = match &trouble {
                Trouble::Missing => "it knows no such page",
                Trouble::Other(e) => &e.message,
            };
            log::info!("GitHub's API did not give a server card ({why}), so the file itself is read");
            Ok((found(get(client, plain, None).await)?, true))
        }
        (answer, _) => Ok((found(answer)?, false)),
    }
}

/// For trials: a debug build asks this PC instead of the internet.
fn for_trials(url: &Url) -> Url {
    let here = std::env::var("DCMM_CARDS").ok().filter(|_| cfg!(debug_assertions));
    here.and_then(|here| Url::parse(&format!("{here}/{}{}", url.host_str()?, &url[url::Position::BeforePath..])).ok()).unwrap_or_else(|| url.clone())
}

/// `api`: what GitHub's API is asked for; `None` for any other address.
async fn get(client: &reqwest::Client, url: &Url, api: Option<&str>) -> Result<Vec<u8>, Trouble> {
    let host = url.host_str().unwrap_or_default();
    let fail = |message: String| Trouble::Other(CmdError::new("network", message));
    // Without the address, which can be a secret.
    let lost = |e: reqwest::Error| Trouble::Other(http::describe(&e.without_url(), url.as_str()));
    let mut address = url.clone();
    if api.is_some() {
        // For a minute GitHub gives everybody without a login the answer it
        // gave last, unless the address is another one: after a start of the
        // server that would be the old card.
        address.query_pairs_mut().append_pair("now", &std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis().to_string());
    }
    let mut request = client.get(for_trials(&address)).timeout(PATIENCE).header("Cache-Control", "no-cache");
    if let Some(what) = api {
        request = request.header("Accept", what).header("X-GitHub-Api-Version", "2022-11-28");
    }
    let mut response = request.send().await.map_err(lost)?;
    match response.status().as_u16() {
        200..=299 => {}
        404 | 410 => return Err(Trouble::Missing),
        403 | 429 => return Err(fail(format!("{host} does not want to be asked again right now. Try again later."))),
        code => return Err(fail(format!("{host} answered with HTTP {code}."))),
    }
    let too_large = || fail("The file at this address is far too large for a server card.".into());
    if response.content_length().is_some_and(|n| n > server_card::MOST_BYTES) {
        return Err(too_large());
    }
    let mut bytes = Vec::new();
    while let Some(piece) = response.chunk().await.map_err(lost)? {
        bytes.extend_from_slice(&piece);
        if bytes.len() as u64 > server_card::MOST_BYTES {
            return Err(too_large());
        }
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use dcmm_core::proxy::Proxy;
    use std::io::{Read as _, Write as _};

    /// The internet on this PC: each host is a folder.
    fn answer(path: &str, asked: &str) -> String {
        // Each question to GitHub is one of its own.
        assert_eq!(path.starts_with("/api.github.com/"), path.contains("now=1"), "{path}");
        let path = path.split(['&', '?']).filter(|p| !p.starts_with("now=")).collect::<Vec<_>>().join("?");
        let file = |body: &str| format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
        match path.as_str() {
            "/api.github.com/gists/11111111111111111111" if asked.contains("application/vnd.github+json") => file(r#"{"files":{"server.json":{"content":"the card","truncated":false},"README.md":{"content":"x"}}}"#),
            "/api.github.com/gists/22222222222222222222" => file(r#"{"files":{"server.json":{"content":"the","truncated":true,"raw_url":"https://gist.githubusercontent.com/me/22222222222222222222/raw/3/server.json"}}}"#),
            "/gist.githubusercontent.com/me/22222222222222222222/raw/3/server.json" => file("the large card"),
            "/api.github.com/gists/33333333333333333333" => "HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".into(),
            "/gist.githubusercontent.com/me/33333333333333333333/raw/server.json" => file("a while ago"),
            "/gist.githubusercontent.com/me/66666666666666666666/raw/server.json" => file("only on its page"),
            "/api.github.com/gists/44444444444444444444" => file(r#"{"files":{}}"#),
            "/api.github.com/repos/a/b/contents/now.json?ref=main" if asked.contains("application/vnd.github.raw+json") => file("now"),
            "/api.github.com/repos/a/b/contents/often.json?ref=main" => "HTTP/1.1 403 Forbidden\r\nX-RateLimit-Remaining: 0\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".into(),
            "/raw.githubusercontent.com/a/b/main/often.json" => file("a while ago"),
            "/cards.example.com/large.json" => file(&"x".repeat(server_card::MOST_BYTES as usize + 1)),
            // Without saying how much it is.
            "/cards.example.com/endless.json" => format!("HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n{}", "x".repeat(server_card::MOST_BYTES as usize + 1)),
            "/cards.example.com/moved.json" => "HTTP/1.1 302 Found\r\nLocation: http://cards.example.com/x.json\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".into(),
            _ => "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".into(),
        }
    }

    #[test]
    fn a_card_is_read_in_the_way_that_shows_changes_at_once_and_never_too_much_of_it() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        std::env::set_var("DCMM_CARDS", format!("http://{}", listener.local_addr().unwrap()));
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut asked = [0u8; 4096];
                let n = stream.read(&mut asked).unwrap();
                let asked = String::from_utf8_lossy(&asked[..n]).into_owned();
                let path = asked.split(' ').nth(1).unwrap_or_default();
                // quiet: who has enough of it closes the connection.
                let _ = stream.write_all(answer(path, &asked).as_bytes());
            }
        });
        let client = Http::for_cards(&Proxy::default(), None).unwrap();
        let read = |address: &str| tauri::async_runtime::block_on(fetch(&client, &server_card::source(address).unwrap()));
        assert_eq!(read("https://github.com/a/b/blob/main/now.json").unwrap(), (b"now".to_vec(), false));
        assert_eq!(read("https://github.com/a/b/blob/main/often.json").unwrap(), (b"a while ago".to_vec(), true));
        assert_eq!(read("https://gist.github.com/11111111111111111111").unwrap(), (b"the card".to_vec(), false));
        assert_eq!(read("https://gist.github.com/me/22222222222222222222").unwrap(), (b"the large card".to_vec(), false));
        assert_eq!(read("https://gist.github.com/me/33333333333333333333").unwrap(), (b"a while ago".to_vec(), true));
        assert_eq!(read("https://gist.github.com/me/66666666666666666666").unwrap(), (b"only on its page".to_vec(), true));
        for (address, why) in [
            ("https://gist.github.com/me/44444444444444444444", "no server.json on this page"),
            ("https://gist.github.com/me/55555555555555555555", "no server card at this address"),
            ("https://github.com/a/b/blob/main/gone.json", "no server card at this address"),
            ("https://cards.example.com/gone.json", "no server card at this address"),
            ("https://cards.example.com/large.json", "far too large"),
            ("https://cards.example.com/endless.json", "far too large"),
            ("https://cards.example.com/moved.json", "a location that is not allowed"),
        ] {
            let e = read(address).unwrap_err();
            assert!(e.message.contains(why), "{address}: {}", e.message);
        }
    }

    #[test]
    fn a_card_is_only_read_over_https_and_never_at_home() {
        for (address, may) in [("https://cards.example.com/a", true), ("http://cards.example.com/a", false), ("https://192.168.0.5/a", false), ("https://localhost/a", false), ("https://[::1]/a", false)] {
            assert_eq!(http::may_read_card(&Url::parse(address).unwrap()).is_ok(), may, "{address}");
        }
    }
}
