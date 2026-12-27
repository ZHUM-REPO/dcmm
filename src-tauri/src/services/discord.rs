//! Showing in Discord what the player is doing.
//!
//! The Discord app opens a pipe on this PC for programs that want that.
//! DCMM tells it two lines and a picture; nothing goes over the network from
//! here, no account is signed in to, and Discord takes it away by itself when
//! DCMM ends. What is said comes from `dcmm_core::presence`.

use crate::services::game_process::{self, Running};
use crate::state::{lock, AppState};
use dcmm_core::presence::{self, Facts, Follower, InList, Phase, Picture, Scene, Shown};
use dcmm_core::util;
use serde::Serialize;
use serde_json::{json, Value};
use std::io::{self, Read, Write};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager as _};

/// DCMM's own entry at Discord. It is public, and names what is shown.
const APPLICATION: &str = "1585684090903072890";
pub const EVENT_DISCORD: &str = "discord://status";
/// Discord takes five changes in twenty seconds.
const LOOK_EVERY: Duration = Duration::from_secs(5);
/// The same again, to notice that Discord was closed.
const REPEAT_EVERY: Duration = Duration::from_secs(45);
/// Where Discord loads DCMM's own picture from.
const LOGO: &str = "https://raw.githubusercontent.com/ZHUM-REPO/dcmm/main/src-tauri/icons/icon.png";
/// Deadlock's own, as Steam shows it in the library.
pub const GAME: &str = "https://cdn.cloudflare.steamstatic.com/steam/apps/1422450/logo.png";
/// More than this is no answer of Discord's.
const MAX_ANSWER: u32 = 256 * 1024;

const HANDSHAKE: u32 = 0;
const FRAME: u32 = 1;
const CLOSE: u32 = 2;
const PING: u32 = 3;
const PONG: u32 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum State {
    #[default]
    Off,
    /// Discord is not running, or does not answer.
    Waiting,
    Connected,
}

/// For Settings: whether it works, and what is shown right now.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscordStatus {
    pub state: State,
    /// The name of the Discord account that shows it.
    pub user: Option<String>,
    pub scene: Option<Scene>,
    pub shown: Option<Shown>,
    /// Why Discord did not take the last one, in its own words.
    pub refused: Option<String>,
}

/// Wakes the thread when the settings change.
pub struct Discord {
    wake: Mutex<Sender<()>>,
    status: Mutex<DiscordStatus>,
}

impl Discord {
    pub fn new() -> (Discord, Receiver<()>) {
        let (wake, woken) = std::sync::mpsc::channel();
        (Discord { wake: Mutex::new(wake), status: Mutex::default() }, woken)
    }

    pub fn status(&self) -> DiscordStatus {
        self.status.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn wake(&self) {
        // Without the thread nobody has to be woken.
        // quiet: nobody listens any more when DCMM closes.
        let _ = self.wake.lock().unwrap_or_else(|e| e.into_inner()).send(());
    }
}

#[cfg(windows)]
type Stream = std::fs::File;
#[cfg(not(windows))]
type Stream = std::os::unix::net::UnixStream;

#[cfg(windows)]
fn open(number: u32) -> io::Result<Stream> {
    std::fs::OpenOptions::new().read(true).write(true).open(format!(r"\\.\pipe\discord-ipc-{number}"))
}

#[cfg(not(windows))]
fn open(number: u32) -> io::Result<Stream> {
    let folder = ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"].iter().find_map(std::env::var_os).unwrap_or_else(|| "/tmp".into());
    let folder = std::path::PathBuf::from(folder);
    let places = ["", "app/com.discordapp.Discord", "snap.discord"].map(|sub| folder.join(sub).join(format!("discord-ipc-{number}")));
    let mut last = io::Error::from(io::ErrorKind::NotFound);
    for place in places {
        match Stream::connect(place) {
            Ok(stream) => {
                // A Discord that hangs must not hold the thread for ever.
                stream.set_read_timeout(Some(Duration::from_secs(10)))?;
                stream.set_write_timeout(Some(Duration::from_secs(10)))?;
                return Ok(stream);
            }
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// One message: its kind, its length, and JSON.
fn send(stream: &mut impl Write, kind: u32, body: &Value) -> io::Result<()> {
    let body = body.to_string().into_bytes();
    let mut message = Vec::with_capacity(8 + body.len());
    message.extend(kind.to_le_bytes());
    message.extend((body.len() as u32).to_le_bytes());
    message.extend(body);
    // In one piece: Discord on Windows reads a message at a time.
    stream.write_all(&message)?;
    stream.flush()
}

fn receive(stream: &mut impl Read) -> io::Result<(u32, Value)> {
    let mut head = [0u8; 8];
    stream.read_exact(&mut head)?;
    let [a, b, c, d, e, f, g, h] = head;
    let (kind, length) = (u32::from_le_bytes([a, b, c, d]), u32::from_le_bytes([e, f, g, h]));
    if length > MAX_ANSWER {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "an answer of impossible length"));
    }
    let mut body = vec![0; length as usize];
    stream.read_exact(&mut body)?;
    Ok((kind, serde_json::from_slice(&body).unwrap_or(Value::Null)))
}

/// The next answer to something DCMM asked. The inner error is Discord's: it
/// does not take what it was told, and goes on listening.
fn answer(stream: &mut (impl Read + Write)) -> io::Result<Result<Value, String>> {
    loop {
        match receive(stream)? {
            (PING, body) => send(stream, PONG, &body)?,
            (CLOSE, body) => {
                let why = body["message"].as_str().unwrap_or("Discord closed the connection").to_string();
                return Err(io::Error::other(why));
            }
            (_, body) if body["evt"] == "ERROR" => {
                return Ok(Err(body["data"]["message"].as_str().unwrap_or("no reason given").to_string()));
            }
            (_, body) => return Ok(Ok(body)),
        }
    }
}

struct Connection {
    stream: Stream,
    user: Option<String>,
    number: u64,
}

impl Connection {
    fn open() -> Option<Connection> {
        let mut stream = (0..10).find_map(|number| open(number).ok())?;
        let hello = send(&mut stream, HANDSHAKE, &json!({ "v": 1, "client_id": APPLICATION })).and_then(|()| answer(&mut stream)?.map_err(io::Error::other));
        match hello {
            Ok(ready) => {
                let user = &ready["data"]["user"];
                let name = user["global_name"].as_str().or(user["username"].as_str()).map(str::to_string);
                log::info!("discord: connected");
                Some(Connection { stream, user: name, number: 0 })
            }
            Err(e) => {
                log::warn!("discord: it did not let DCMM in: {e}");
                None
            }
        }
    }

    /// Shows an activity, or nothing any more.
    fn show(&mut self, activity: Option<&Value>) -> io::Result<Result<(), String>> {
        self.number += 1;
        let request = json!({ "cmd": "SET_ACTIVITY", "nonce": self.number.to_string(), "args": { "pid": std::process::id(), "activity": activity } });
        send(&mut self.stream, FRAME, &request)?;
        Ok(answer(&mut self.stream)?.map(drop))
    }
}

/// What Discord gets. What is empty is left out: Discord refuses it.
fn activity(shown: &Shown, since: i64, portrait: Option<&str>) -> Value {
    let mut out = json!({ "timestamps": { "start": since }, "assets": {}, "instance": false });
    for (name, line) in [("details", &shown.top), ("state", &shown.bottom)] {
        if let Some(line) = line {
            out[name] = json!(line);
        }
    }
    for (name, picture, text) in [("large", &shown.large, &shown.large_text), ("small", &shown.small, &shown.small_text)] {
        let address = match picture {
            Picture::Hero => portrait,
            Picture::Logo => Some(LOGO),
            Picture::Game => Some(GAME),
            Picture::Link(link) => Some(link.as_str()),
            Picture::Usual | Picture::None => None,
        };
        if let Some(address) = address {
            out["assets"][format!("{name}_image")] = json!(address);
            if let Some(text) = text {
                out["assets"][format!("{name}_text")] = json!(text);
            }
        }
    }
    if !shown.buttons.is_empty() {
        out["buttons"] = shown.buttons.iter().map(|b| json!({ "label": b.label, "url": b.link })).collect();
    }
    // Older apps do not know this one, so the usual is not said.
    match shown.in_list {
        InList::Name => {}
        InList::Bottom => out["status_display_type"] = json!(1),
        InList::Top => out["status_display_type"] = json!(2),
    }
    out
}

/// What the thread keeps from one look to the next.
#[derive(Default)]
struct Watch {
    game: Option<Running>,
    follower: Option<Follower>,
    /// What is going on, and since when.
    phase: Option<(Phase, i64)>,
}

impl Watch {
    /// Where the player is now, and what else can be told; `None` when nothing
    /// is to be shown.
    fn look(&mut self, app: &AppHandle, settings: &presence::Settings) -> Option<(Scene, Facts)> {
        let state = app.state::<AppState>();
        let still = self.game.as_ref().is_some_and(|game| game_process::is_alive(game.pid, game.started));
        let (citadel, root, heroes, mods_on, profile) = {
            let mut m = lock(&state.manager);
            let game = m.game().ok();
            let modded = m.game_status().gameinfo.is_some_and(|g| g.patched);
            let profile = m.profiles().active();
            (game.as_ref().map(|g| g.citadel()), game.map(|g| g.root().to_path_buf()), m.heroes().clone(), modded.then(|| profile.enabled_count()), profile.name.clone())
        };
        if !still {
            self.game = game_process::running(root.as_deref());
            self.follower = None;
        }
        let scene = match &self.game {
            Some(game) => {
                let follower = citadel.map(|citadel| self.follower.get_or_insert_with(|| Follower::new(&citadel)));
                follower.and_then(|f| f.scene(&heroes, game.started)).unwrap_or(Scene::only(Phase::Playing))
            }
            None if settings.manager => Scene::only(Phase::Manager),
            None => return None,
        };
        // The clock starts anew with a match, and not with every map before it.
        let clock = match scene.phase {
            Phase::Match | Phase::Queue | Phase::Manager => scene.phase,
            _ => Phase::Playing,
        };
        let since = match self.phase {
            Some((phase, since)) if phase == clock => since,
            _ => match (&self.game, clock) {
                (Some(game), Phase::Playing) if game.started > 0 => game.started,
                _ => util::now_unix(),
            },
        };
        self.phase = Some((clock, since));
        Some((scene, Facts { mods_on, profile, portrait: false, since }))
    }
}

fn set_status(app: &AppHandle, next: DiscordStatus) {
    let state = app.state::<AppState>();
    let mut status = state.discord.status.lock().unwrap_or_else(|e| e.into_inner());
    if *status == next {
        return;
    }
    if status.state != next.state {
        log::info!("discord: {}", match next.state { State::Off => "off", State::Waiting => "waiting for the Discord app", State::Connected => "showing" });
    }
    status.clone_from(&next);
    drop(status);
    if let Err(e) = app.emit(EVENT_DISCORD, &next) {
        log::debug!("could not tell the interface about Discord: {e}");
    }
}

/// Runs for as long as DCMM does, and does nothing while it is switched off.
pub fn spawn(app: AppHandle, woken: Receiver<()>) {
    std::thread::spawn(move || {
        let state = app.state::<AppState>();
        let mut watch = Watch::default();
        let mut connection: Option<Connection> = None;
        let mut last: Option<(Value, Instant)> = None;
        let mut refused: Option<String> = None;
        loop {
            let (settings, paused) = {
                let m = lock(&state.manager);
                (m.settings().discord.clone(), m.settings().only_mods)
            };
            if settings.enabled && !paused {
                let seen = watch.look(&app, &settings);
                let portrait = seen.as_ref().and_then(|(scene, _)| scene.hero.clone()).and_then(|name| {
                    let heroes = state.heroes.lock().unwrap_or_else(|e| e.into_inner());
                    heroes.iter().find(|h| h.name == name).and_then(|h| h.card.clone().or(h.icon.clone()))
                });
                let shown = seen.as_ref().map(|(scene, facts)| (presence::shown(&settings, scene, &Facts { portrait: portrait.is_some(), ..facts.clone() }), facts.since));
                let wanted = shown.as_ref().map(|(shown, since)| activity(shown, *since, portrait.as_deref()));
                if connection.is_none() {
                    connection = Connection::open();
                    (last, refused) = (None, None);
                }
                if let Some(discord) = &mut connection {
                    let news = match (&last, &wanted) {
                        (Some((before, at)), Some(now)) => before != now || at.elapsed() >= REPEAT_EVERY,
                        (None, None) => false,
                        _ => true,
                    };
                    if news {
                        match discord.show(wanted.as_ref()) {
                            Ok(taken) => {
                                let new = last.as_ref().map(|(before, _)| before) != wanted.as_ref();
                                refused = taken.err();
                                match &refused {
                                    Some(why) if new => log::warn!("discord: it did not take {}: {why}", wanted.clone().unwrap_or_default()),
                                    None if new => log::debug!("discord: shows {:?}", shown.as_ref().map(|(s, _)| (&s.top, &s.bottom))),
                                    _ => {}
                                }
                                last = wanted.map(|now| (now, Instant::now()));
                            }
                            Err(e) => {
                                log::info!("discord: the connection ended: {e}");
                                connection = None;
                                (last, refused) = (None, None);
                            }
                        }
                    }
                }
                set_status(
                    &app,
                    DiscordStatus {
                        state: if connection.is_some() { State::Connected } else { State::Waiting },
                        user: connection.as_ref().and_then(|c| c.user.clone()),
                        scene: seen.map(|(scene, _)| scene),
                        shown: shown.map(|(shown, _)| shown),
                        refused: refused.clone(),
                    },
                );
            } else {
                // Switched off: what was shown goes at once.
                if let Some(mut discord) = connection.take() {
                    let _ = discord.show(None); // quiet: Discord takes it away itself when DCMM hangs up
                }
                (last, refused) = (None, None);
                watch = Watch::default();
                set_status(&app, DiscordStatus::default());
                // Nothing to do until somebody switches it on.
                if woken.recv().is_err() {
                    return;
                }
                continue;
            }
            match woken.recv_timeout(LOOK_EVERY) {
                Ok(()) | Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            // Several changes in a row count as one.
            while woken.try_recv().is_ok() {}
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    /// What Discord would say, and what it was told.
    struct Fake {
        says: Cursor<Vec<u8>>,
        heard: Vec<u8>,
    }

    impl Read for Fake {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            self.says.read(buffer)
        }
    }

    impl Write for Fake {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.heard.extend(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn fake(says: &[(u32, Value)]) -> Fake {
        let mut bytes = Vec::new();
        for (kind, body) in says {
            send(&mut bytes, *kind, body).unwrap();
        }
        Fake { says: Cursor::new(bytes), heard: Vec::new() }
    }

    #[test]
    fn messages_are_framed_and_pings_are_answered() {
        let mut discord = fake(&[(PING, json!({ "n": 1 })), (FRAME, json!({ "cmd": "SET_ACTIVITY", "evt": null, "nonce": "1" }))]);
        assert_eq!(answer(&mut discord).unwrap().unwrap()["nonce"], "1");
        assert_eq!(receive(&mut Cursor::new(discord.heard)).unwrap(), (PONG, json!({ "n": 1 })));
        let refused = answer(&mut fake(&[(FRAME, json!({ "evt": "ERROR", "data": { "message": "Invalid Client ID" } }))]));
        assert_eq!(refused.unwrap(), Err("Invalid Client ID".to_string()), "refused, and still connected");
        assert!(answer(&mut fake(&[(CLOSE, json!({ "code": 4000, "message": "bye" }))])).unwrap_err().to_string().contains("bye"));
        // Nonsense instead of a length is not believed.
        let mut nonsense = Vec::new();
        nonsense.extend(FRAME.to_le_bytes());
        nonsense.extend(u32::MAX.to_le_bytes());
        assert!(receive(&mut Cursor::new(nonsense)).is_err());
    }

    #[test]
    fn pictures_buttons_and_the_member_list_reach_discord() {
        use dcmm_core::presence::Button;
        let shown = Shown { top: Some("In a match as Haze".into()), large: Picture::Hero, large_text: Some("Haze".into()), small: Picture::Logo, ..Shown::default() };
        let told = activity(&shown, 1_700_000_000, Some("https://example.com/haze.png"));
        assert_eq!(told["details"], "In a match as Haze");
        assert_eq!(told["assets"], json!({ "large_image": "https://example.com/haze.png", "large_text": "Haze", "small_image": LOGO }));
        assert_eq!(told["timestamps"]["start"], 1_700_000_000);
        for left_out in ["state", "buttons", "status_display_type"] {
            assert!(told.get(left_out).is_none(), "{left_out} is empty: Discord refuses that");
        }
        let own = Shown {
            large: Picture::Game,
            small: Picture::Link("https://example.com/me.png".into()),
            buttons: vec![Button { label: "My mods".into(), link: "https://example.com/mods".into() }],
            in_list: InList::Top,
            ..shown
        };
        let told = activity(&own, 1, None);
        assert_eq!((&told["assets"]["large_image"], &told["assets"]["small_image"]), (&json!(GAME), &json!("https://example.com/me.png")));
        assert_eq!((&told["buttons"], &told["status_display_type"]), (&json!([{ "label": "My mods", "url": "https://example.com/mods" }]), &json!(2)));
    }
}
