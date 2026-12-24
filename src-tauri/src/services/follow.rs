//! Looks every few seconds at what mods are being made in, and takes each new
//! state into the library (see `dcmm_core::follow`). A state counts once two
//! looks in a row have seen the same: until then a program may still be
//! writing. While Deadlock runs a new state waits, because the game has the
//! files open that would change.

use crate::services::downloads::EVENT_LIBRARY;
use crate::services::hold::game_process;
use crate::state::{apply_if_auto, lock, snapshot, AppState};
use dcmm_core::follow::{self, Follow, Follows, Mark};
use dcmm_core::util;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager as _};

/// Sent with the whole list whenever something about it is new.
pub const EVENT_FOLLOWS: &str = "follow://changed";
const LOOK_EVERY: Duration = Duration::from_secs(2);

/// How something that is followed stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Stands {
    /// Not looked at.
    Paused,
    /// The library has its last state.
    Taken,
    /// It has changed, and may still be written to.
    Changing,
    /// There is a new state, which waits for Deadlock to close.
    Waiting,
    /// There is nothing to take (see `why`).
    Missing,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FollowView {
    #[serde(flatten)]
    pub follow: Follow,
    pub stands: Stands,
    pub why: Option<String>,
}

/// What the last look at one saw.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Seen {
    mark: Option<Mark>,
    stands: Stands,
    why: Option<String>,
}

#[derive(Default)]
pub struct FollowWatch {
    running: AtomicBool,
    list: Mutex<Option<Follows>>,
    seen: Mutex<HashMap<String, Seen>>,
}

fn file(state: &AppState) -> PathBuf {
    state.data_dir.join("store").join("follows.json")
}

fn open<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(|e| e.into_inner())
}

/// Reads the list, changes it and writes it back.
pub fn change<T>(state: &AppState, change: impl FnOnce(&mut Follows) -> T) -> T {
    let mut list = open(&state.follow.list);
    let list = list.get_or_insert_with(|| Follows::read(&file(state)));
    let before = list.clone();
    let out = change(list);
    if *list != before {
        if let Err(e) = list.write(&file(state)) {
            log::warn!("follow: the list of followed mods could not be saved: {e}");
        }
    }
    out
}

/// All that is followed, as the window shows it.
pub fn view(state: &AppState) -> Vec<FollowView> {
    let list = change(state, |all| all.list.clone());
    let seen = open(&state.follow.seen);
    list.into_iter()
        .map(|follow| {
            let (stands, why) = match seen.get(&follow.mod_id) {
                _ if !follow.on => (Stands::Paused, None),
                Some(seen) => (seen.stands, seen.why.clone()),
                None if follow.taken.is_some() => (Stands::Taken, None),
                None => (Stands::Changing, None),
            };
            FollowView { follow, stands, why }
        })
        .collect()
}

pub fn tell(app: &AppHandle) {
    if let Err(e) = app.emit(EVENT_FOLLOWS, view(&app.state::<AppState>())) {
        log::warn!("follow: the window could not be told: {e}");
    }
}

/// Starts to look, unless that goes on already or there is nothing to look
/// at. Safe to call often. Takes the list's lock.
pub fn watch(app: &AppHandle) {
    let state = app.state::<AppState>();
    if !change(&state, |all| all.list.iter().any(|f| f.on)) || state.follow.running.swap(true, Ordering::SeqCst) {
        return;
    }
    log::info!("follow: looking at mods that are being made every {} s", LOOK_EVERY.as_secs());
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            let looking = app.clone();
            match tauri::async_runtime::spawn_blocking(move || look(&looking)).await {
                Ok(Some(pause)) => tokio::time::sleep(pause).await,
                Ok(None) => break,
                Err(e) => {
                    log::error!("follow: a look at the followed mods crashed: {e}");
                    tokio::time::sleep(LOOK_EVERY * 10).await;
                }
            }
        }
        log::info!("follow: nothing is followed any more");
        app.state::<AppState>().follow.running.store(false, Ordering::SeqCst);
        // Something may have been added while this was ending.
        watch(&app);
    });
}

/// Looks at everything once. How long to wait for the next time; nothing when
/// there is nothing left to look at.
fn look(app: &AppHandle) -> Option<Duration> {
    let state = app.state::<AppState>();
    let begun = Instant::now();
    let mods: HashSet<String> = lock(&state.manager).mods().iter().map(|m| m.id.clone()).collect();
    let mut news = change(&state, |all| all.retain(&mods));
    let on: Vec<Follow> = change(&state, |all| all.list.iter().filter(|f| f.on).cloned().collect());
    for follow in &on {
        news |= look_at(app, &state, follow);
    }
    if news {
        tell(app);
    }
    // A large folder takes longer to go through; it is not to keep the disk busy.
    (!on.is_empty()).then(|| LOOK_EVERY.max(begun.elapsed() * 10))
}

/// Looks at one, and takes its state when it is new. Whether there is
/// something to tell.
fn look_at(app: &AppHandle, state: &AppState, follow: &Follow) -> bool {
    let path = Path::new(&follow.path);
    let last = open(&state.follow.seen).get(&follow.mod_id).cloned();
    let now = follow::mark(follow.kind, path);
    let mark = now.as_ref().ok().copied();
    let mut why = now.as_ref().err().map(ToString::to_string);
    let stands = match mark {
        None => Stands::Missing,
        Some(mark) if follow.taken == Some(mark) => Stands::Taken,
        Some(mark) if last.as_ref().and_then(|l| l.mark) != Some(mark) => Stands::Changing,
        Some(_) if game_process(&state.manager).is_some() => Stands::Waiting,
        Some(mark) => {
            match take(app, state, follow, mark) {
                // It is being written to again.
                Taken::Changed => Stands::Changing,
                Taken::Done => Stands::Taken,
                Taken::Failed(e) => {
                    why = Some(e);
                    Stands::Taken
                }
            }
        }
    };
    let next = Seen { mark, stands, why };
    if last.as_ref() == Some(&next) {
        return false;
    }
    if last.as_ref().map(|l| (l.stands, &l.why)) != Some((next.stands, &next.why)) {
        log::info!("follow: {} for mod {}: {stands:?}{}", follow.path, follow.mod_id, next.why.as_ref().map_or_else(String::new, |w| format!(" ({w})")));
    }
    open(&state.follow.seen).insert(follow.mod_id.clone(), next);
    true
}

enum Taken {
    Done,
    Changed,
    Failed(String),
}

/// Puts the state into the library and the game.
fn take(app: &AppHandle, state: &AppState, follow: &Follow, mark: Mark) -> Taken {
    let begun = Instant::now();
    let path = Path::new(&follow.path);
    let work = state.data_dir.join("tmp").join(util::new_id("follow"));
    let packed = follow::pack(follow.kind, path, &work);
    if follow::mark(follow.kind, path).ok() != Some(mark) {
        let _ = util::remove_dir_if_exists(&work);
        return Taken::Changed;
    }
    let done = packed.and_then(|vpk| {
        let mut m = lock(&state.manager);
        m.take_build(Some(&follow.mod_id), "", &vpk, path)?;
        let apply_error = apply_if_auto(&mut m);
        Ok(snapshot(&mut m, apply_error))
    });
    if let Err(e) = util::remove_dir_if_exists(&work) {
        log::warn!("follow: {} could not be cleaned up: {e}", work.display());
    }
    let problem = match done {
        Ok(library) => {
            log::info!("follow: {} files, {} from {} are in mod {} now, after {} ms", mark.files, util::human_size(mark.bytes), follow.path, follow.mod_id, begun.elapsed().as_millis());
            if let Err(e) = app.emit(EVENT_LIBRARY, &library) {
                log::warn!("follow: the window could not be told of the changed mod: {e}");
            }
            library.apply_error.clone().map(|e| format!("it is in the library, but not in the game: {e}"))
        }
        Err(e) => Some(e.to_string()),
    };
    if let Some(e) = &problem {
        log::warn!("follow: {} could not be taken over: {e}", follow.path);
    }
    change(state, |all| {
        if let Some(follow) = all.get(&follow.mod_id) {
            follow.note(mark, util::now_unix(), problem.clone());
        }
    });
    problem.map_or(Taken::Done, Taken::Failed)
}
