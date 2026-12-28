//! Asking DCMM's own small server for the lists everybody can fill together
//! (`server/` in the repository, and `dcmm_core::commons`).

use crate::error::{CmdError, CmdResult};
use crate::state::AppState;
use dcmm_core::commons::{self, Kind, Own, Said, Votes};
use dcmm_core::{steam, util};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// How long votes are not asked for again.
const FRESH: Duration = Duration::from_secs(30 * 60);
/// It is small and answers at once, or DCMM goes on without it.
const PATIENCE: Duration = Duration::from_secs(12);
const MOST_BYTES: usize = 1024 * 1024;
/// So long after a question that failed, DCMM asks nothing of its own accord:
/// a server that is down, or over its limit for the day, is not helped by it.
const REST: Duration = Duration::from_secs(5 * 60);
/// The code of an error that says: what was asked for is not there any more.
const GONE: &str = "gone";
/// The server wants a moment: too much was sent within a minute.
pub const BUSY: &str = "busy";

/// What DCMM knows about the shared lists while it runs.
pub struct Commons {
    file: PathBuf,
    own: Mutex<Own>,
    /// By file, with when they were asked for.
    votes: Mutex<HashMap<u64, (Instant, Votes)>>,
    /// When the server did not answer last.
    failed: Mutex<Option<Instant>>,
}

impl Commons {
    pub fn open(file: PathBuf) -> Self {
        let own: Own = util::read_json_or_new(&file);
        if !own.said.is_empty() {
            log::info!("shared lists: something was said about {} file(s)", own.said.len());
        }
        Commons { file, own: Mutex::new(own), votes: Mutex::new(HashMap::new()), failed: Mutex::new(None) }
    }

    /// Notes whether the server answered, whatever the answer was.
    fn answered(&self, did: bool) {
        *self.failed.lock().unwrap_or_else(|e| e.into_inner()) = (!did).then(Instant::now);
    }

    /// Whether DCMM leaves the server alone for now, unless somebody presses
    /// a button.
    fn rests(&self) -> bool {
        let failed = *self.failed.lock().unwrap_or_else(|e| e.into_inner());
        let rests = failed.is_some_and(|at| at.elapsed() < REST);
        if rests {
            log::debug!("shared lists: the server did not answer a moment ago, so nothing is asked now");
        }
        rests
    }

    /// Where the server is. Without one, the window shows nothing about the lists.
    pub fn address(&self) -> Option<String> {
        // Trying DCMM with a server on the own computer.
        if let Some(own) = std::env::var("DCMM_SERVER").ok().filter(|_| cfg!(debug_assertions)) {
            return Some(own.trim_end_matches('/').to_string());
        }
        Some(self.own().server.clone()).filter(|url| !url.is_empty())
    }

    /// DCMM's version files say where the server is; an empty text: there is
    /// none any more. Returns whether that is news.
    pub fn learn_address(&self, url: &str) -> CmdResult<bool> {
        if self.own().server == url {
            return Ok(false);
        }
        self.change(|own| own.server = url.to_string())?;
        if url.is_empty() {
            log::info!("shared lists: DCMM has no server any more");
        } else {
            log::info!("shared lists: DCMM's server is at {url}");
        }
        Ok(true)
    }

    pub fn own(&self) -> MutexGuard<'_, Own> {
        self.own.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn votes(&self) -> MutexGuard<'_, HashMap<u64, (Instant, Votes)>> {
        self.votes.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Changes what is kept on this PC. What cannot be written does not change.
    fn change<T>(&self, change: impl FnOnce(&mut Own) -> T) -> CmdResult<T> {
        let mut own = self.own();
        let mut changed = own.clone();
        let result = change(&mut changed);
        util::write_json(&self.file, &changed)?;
        *own = changed;
        Ok(result)
    }

    /// The secret is made when something is said for the first time.
    fn prepare(&self) -> CmdResult<()> {
        if self.own().has_secret() {
            return Ok(());
        }
        let mut random = [0; 32];
        getrandom::fill(&mut random).map_err(|e| CmdError::new("commons", format!("the system gave no random numbers: {e}")))?;
        self.change(|own| own.set_secret(random))?;
        log::info!("shared lists: a new secret for the marks was made; it stays on this PC");
        Ok(())
    }
}

/// Asks the server; `sent` makes it something that changes a list.
async fn ask(state: &AppState, path: &str, sent: Option<&Value>) -> CmdResult<Value> {
    let Some(server) = state.commons.address() else {
        return Err(CmdError::new("commons", "There is no server for the shared lists yet."));
    };
    let url = format!("{server}{path}");
    let started = Instant::now();
    let client = state.http.client();
    let request = match sent {
        None => client.get(&url),
        Some(sent) => client.post(&url).json(sent),
    };
    // Not the whole address: it names files.
    let what = path.split('?').next().unwrap_or(path);
    let unreachable = |e: reqwest::Error| {
        state.commons.answered(false);
        log::warn!("shared lists: {what} failed: {}", e.without_url());
        CmdError::new("network", "DCMM's server for the shared lists could not be reached. Everything else works without it.")
    };
    let mut answer = request.timeout(PATIENCE).send().await.map_err(unreachable)?;
    let status = answer.status();
    let mut bytes = Vec::new();
    while let Some(piece) = answer.chunk().await.map_err(unreachable)? {
        bytes.extend_from_slice(&piece);
        if bytes.len() > MOST_BYTES {
            break;
        }
    }
    log::debug!("shared lists: {what}: HTTP {} after {} ms, {} bytes", status.as_u16(), started.elapsed().as_millis(), bytes.len());
    let read = if bytes.len() > MOST_BYTES { None } else { serde_json::from_slice::<Value>(&bytes).ok() };
    if status.is_success() {
        state.commons.answered(read.is_some());
        return read.ok_or_else(|| {
            log::warn!("shared lists: {what}: the answer cannot be read ({} bytes)", bytes.len());
            CmdError::new("network", "DCMM's server for the shared lists sent something DCMM cannot read.")
        });
    }
    // Too much at once, over the limit of the day, or broken: that passes.
    let busy = status == reqwest::StatusCode::TOO_MANY_REQUESTS;
    state.commons.answered(!busy && !status.is_server_error());
    // What the server says about it, else (over the day's limit, for example)
    // only the number.
    let said = read.as_ref().and_then(|v| v.get("error")).and_then(Value::as_str).map(|s| s.chars().take(200).collect::<String>());
    log::warn!("shared lists: {what}: HTTP {}: {}", status.as_u16(), said.as_deref().unwrap_or("no reason"));
    let code = if status == reqwest::StatusCode::NOT_FOUND {
        GONE
    } else if busy {
        BUSY
    } else {
        "network"
    };
    Err(CmdError::new(code, said.unwrap_or_else(|| format!("DCMM's server for the shared lists does not answer at the moment (HTTP {}). Everything else works without it.", status.as_u16()))))
}

/// The version of the game that is installed; 0: not known.
async fn build(state: &AppState) -> u64 {
    state.run(|m| Ok(m.game().ok().and_then(|game| steam::read_manifest(&game)).and_then(|manifest| manifest.build))).await.ok().flatten().unwrap_or(0)
}

/// How many people said what about these files. Files nobody said anything
/// about are there as well, without votes; those that could not be asked about
/// now are not.
pub async fn votes(state: &AppState, files: &[u64]) -> CmdResult<BTreeMap<u64, Votes>> {
    let (mut found, mut open) = (BTreeMap::new(), Vec::new());
    {
        let known = state.commons.votes();
        for file in files {
            match known.get(file).filter(|(asked, _)| asked.elapsed() < FRESH) {
                Some((_, votes)) => drop(found.insert(*file, *votes)),
                None => open.push(*file),
            }
        }
    }
    if open.is_empty() || state.commons.rests() {
        return Ok(found);
    }
    let mut answered = BTreeMap::new();
    for question in commons::questions(&open, build(state).await) {
        answered.extend(commons::votes(&ask(state, &question, None).await?));
    }
    log::info!("shared lists: asked about {} file(s), something was said about {}", open.len(), answered.len());
    let mut known = state.commons.votes();
    for file in open {
        let votes = answered.get(&file).copied().unwrap_or_default();
        known.insert(file, (Instant::now(), votes));
        found.insert(file, votes);
    }
    Ok(found)
}

/// Says how a file works (`said`), or takes back what was said about it. The
/// answer is what everybody said about it now.
pub async fn say(state: &AppState, file: u64, said: Option<(Kind, Said)>) -> CmdResult<Votes> {
    let commons = &state.commons;
    commons.prepare()?;
    let build = build(state).await;
    let said = said.map(|(kind, said)| Said { kind, build, at: util::now_unix(), ..said });
    let sent = commons.own().answer_about(file, said.as_ref(), build)?;
    let answer = ask(state, "/v1/broken", Some(&sent)).await?;
    let votes = commons::votes(&answer).get(&file).copied().unwrap_or_default();
    commons.votes().insert(file, (Instant::now(), votes));
    commons.change(|own| match said {
        Some(said) => {
            log::info!("shared lists: said about \"{}\" of \"{}\": {:?}", said.file_name, said.mod_name, said.kind);
            own.said.insert(file, said);
        }
        None => {
            let was = own.said.remove(&file);
            log::info!("shared lists: took back what was said about {}", was.map_or_else(|| format!("file {file}"), |s| format!("\"{}\" of \"{}\"", s.file_name, s.mod_name)));
        }
    })?;
    Ok(votes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_that_did_not_answer_is_left_alone_until_it_does() {
        let folder = tempfile::tempdir().unwrap();
        let commons = Commons::open(folder.path().join("commons.json"));
        assert!(!commons.rests(), "nothing was asked yet");
        commons.answered(false);
        assert!(commons.rests());
        // Somebody pressed a button, and that went well.
        commons.answered(true);
        assert!(!commons.rests());
        // Long ago.
        *commons.failed.lock().unwrap() = Instant::now().checked_sub(REST);
        assert!(!commons.rests());
    }
}
