//! What a player shows in Discord: where in Deadlock they are, with which
//! hero, and how many mods are on.
//!
//! Where they are is read from the game's console log, which the game writes
//! when it is started with `-condebug` (a switch in DCMM's launch options).
//! Without it, only that Deadlock runs is known. The text of each line can be
//! changed by the player; how it reaches Discord is the shell's part.

use crate::heroes::HeroTable;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// A log grows to some megabytes in an evening; it is read in pieces.
const CHUNK: u64 = 1 << 20;
/// Discord cuts longer lines off, and refuses ones of a single character.
const MAX_LINE: usize = 128;

/// What is going on. The names are the keys of the player's own texts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Phase {
    /// DCMM is open and the game is not.
    Manager,
    /// The game runs, and it writes no log that says more.
    Playing,
    Menu,
    Hideout,
    Queue,
    /// The sandbox and the practice maps.
    Practice,
    Match,
    /// A map the player started themselves.
    OwnMap,
    Watching,
}

impl Phase {
    pub const ALL: [Phase; 9] = [Phase::Manager, Phase::Playing, Phase::Menu, Phase::Hideout, Phase::Queue, Phase::Practice, Phase::Match, Phase::OwnMap, Phase::Watching];

    /// The two lines a player gets who changes nothing.
    fn words(self) -> (&'static str, &'static str) {
        match self {
            Phase::Manager => ("Choosing mods", "{mods}"),
            Phase::Playing => ("Playing Deadlock", "{mods}"),
            Phase::Menu => ("In the main menu", "{mods}"),
            Phase::Hideout => ("In the hideout", "{mods}"),
            Phase::Queue => ("Looking for a match", "{mods}"),
            Phase::Practice => ("Practicing as {hero}", "{mods}"),
            Phase::Match => ("In a match as {hero}", "{mods}"),
            Phase::OwnMap => ("On {map} as {hero}", "{mods}"),
            Phase::Watching => ("Watching a match", "{mods}"),
        }
    }
}

/// Two lines as the player wrote them. An empty one means the usual text.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Lines {
    pub top: String,
    pub bottom: String,
}

/// The player's choices.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    /// Off until the player wants it: friends see it.
    pub enabled: bool,
    /// Also while only DCMM is open.
    pub manager: bool,
    pub hero: bool,
    pub mods: bool,
    pub texts: BTreeMap<Phase, Lines>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { enabled: false, manager: true, hero: true, mods: true, texts: BTreeMap::new() }
    }
}

impl Settings {
    /// Texts as they can be shown: one line each, not too long, and none that
    /// says what is said anyway.
    pub fn sanitized(mut self) -> Settings {
        for (phase, lines) in &mut self.texts {
            let (top, bottom) = phase.words();
            for (text, usual) in [(&mut lines.top, top), (&mut lines.bottom, bottom)] {
                let clean: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).take(MAX_LINE).collect();
                *text = if clean.trim() == usual { String::new() } else { clean.trim().to_string() };
            }
        }
        self.texts.retain(|_, lines| *lines != Lines::default());
        self
    }
}

/// Where the player is, as far as it is known.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Scene {
    pub phase: Phase,
    /// The hero's name.
    pub hero: Option<String>,
    /// The map as the game calls it (`dl_midtown`).
    pub map: Option<String>,
}

impl Scene {
    pub fn only(phase: Phase) -> Scene {
        Scene { phase, hero: None, map: None }
    }
}

/// The two lines Discord shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Shown {
    pub top: Option<String>,
    pub bottom: Option<String>,
}

/// Fills in a text. A placeholder without a value goes, together with the
/// word that leads to it: "In a match as {hero}" becomes "In a match".
fn fill(text: &str, values: &[(&str, Option<String>)]) -> Option<String> {
    let mut out = text.to_string();
    for (name, value) in values {
        let mark = format!("{{{name}}}");
        while let Some(at) = out.find(&mark) {
            match value {
                Some(value) => out.replace_range(at..at + mark.len(), value),
                None => {
                    let before = out[..at].trim_end();
                    let start = [" as", " with", " on", " in", " ·", ",", " -"].iter().find_map(|word| before.strip_suffix(word)).map_or(before.len(), str::len);
                    out.replace_range(start..at + mark.len(), "");
                }
            }
        }
    }
    let line: String = out.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MAX_LINE).collect();
    (line.chars().count() >= 2).then_some(line)
}

/// The two lines for a scene. `mods_on` is `None` when the game was started
/// without mods.
pub fn shown(settings: &Settings, scene: &Scene, mods_on: Option<usize>) -> Shown {
    let (top, bottom) = scene.phase.words();
    let own = settings.texts.get(&scene.phase);
    let text = |own: Option<&String>, usual: &str| own.filter(|t| !t.trim().is_empty()).cloned().unwrap_or_else(|| usual.to_string());
    let mods = settings.mods.then(|| match mods_on {
        None | Some(0) => "Without mods".to_string(),
        Some(1) => "With 1 mod".to_string(),
        Some(n) => format!("With {n} mods"),
    });
    let values = [("hero", scene.hero.clone().filter(|_| settings.hero)), ("map", scene.map.as_deref().map(map_words)), ("mods", mods)];
    Shown { top: fill(&text(own.map(|l| &l.top), top), &values), bottom: fill(&text(own.map(|l| &l.bottom), bottom), &values) }
}

/// The usual texts, for Settings.
pub fn usual() -> BTreeMap<Phase, Lines> {
    Phase::ALL.into_iter().map(|phase| (phase, phase.words())).map(|(phase, (top, bottom))| (phase, Lines { top: top.into(), bottom: bottom.into() })).collect()
}

/// How each phase would look, with a hero and a map for example.
pub fn examples(settings: &Settings, mods_on: Option<usize>) -> BTreeMap<Phase, Shown> {
    let scene = |phase| Scene {
        phase,
        hero: matches!(phase, Phase::Practice | Phase::Match | Phase::OwnMap).then(|| "Haze".to_string()),
        map: matches!(phase, Phase::Match | Phase::OwnMap).then(|| "dl_midtown".to_string()),
    };
    Phase::ALL.into_iter().map(|phase| (phase, shown(settings, &scene(phase), mods_on))).collect()
}

/// `dl_midtown` → `Midtown`, `my_arena` → `My arena`.
fn map_words(map: &str) -> String {
    let words = map.strip_prefix("dl_").unwrap_or(map).replace(['_', '-'], " ");
    let mut letters = words.trim().chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}

/// What the game's log has said so far in this session.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Seen {
    map: Option<String>,
    /// The folder of the hero whose camera was set up last: the player's own.
    hero: Option<String>,
    queue: bool,
    /// The game runs the server itself.
    own_server: bool,
    watching: bool,
}

/// The value between `before` and `after` in a line.
fn between<'a>(line: &'a str, before: &str, after: &str) -> Option<&'a str> {
    let rest = &line[line.find(before)? + before.len()..];
    Some(&rest[..rest.find(after)?])
}

impl Seen {
    fn line(&mut self, line: &str) {
        if let Some(map) = between(line, "[Client] Map: \"", "\"") {
            let map = (map != "<empty>" && !map.is_empty()).then(|| map.to_string());
            // Another map: another hero, and no queue any more once it is no hideout.
            self.hero = None;
            self.queue &= map.as_deref().is_some_and(is_hideout);
            self.watching &= map.is_some();
            self.map = map;
        } else if line.contains("k_EMsgClientToGCStartMatchmaking") {
            self.queue = true;
        } else if line.contains("k_EMsgClientToGCStopMatchmaking") {
            self.queue = false;
        } else if let Some(address) = between(line, "CL:  Connected to '", "'") {
            self.own_server = address.starts_with("127.0.0.1") || address.starts_with("loopback") || address.starts_with("localhost");
            self.watching = false;
        } else if line.contains("Playing Broadcast") {
            self.watching = true;
        } else if let Some(path) = line.split_once("VMDL Camera Pose Success!").and_then(|(_, rest)| between(rest, "\"models/", "\"")) {
            let mut parts = path.split('/');
            if parts.next().is_some_and(|p| p.starts_with("heroes")) {
                self.hero = parts.next().map(str::to_string);
            }
        } else if line.contains("Host activate: Idle") {
            *self = Seen::default();
        }
    }

    fn scene(&self, heroes: &HeroTable) -> Scene {
        let Some(map) = &self.map else { return Scene::only(if self.queue { Phase::Queue } else { Phase::Menu }) };
        let phase = if self.watching {
            Phase::Watching
        } else if is_hideout(map) {
            if self.queue { Phase::Queue } else { Phase::Hideout }
        } else if ["new_player_basics", "hero_testing", "tutorial", "sandbox"].iter().any(|name| map.contains(name)) {
            Phase::Practice
        } else if self.own_server {
            Phase::OwnMap
        } else {
            Phase::Match
        };
        // In the hideout the hero is only who one looks like.
        let hero = match phase {
            Phase::Practice | Phase::OwnMap | Phase::Match => self.hero.as_deref().and_then(|folder| heroes.hero_in(folder)),
            _ => None,
        };
        Scene { phase, hero, map: Some(map.clone()) }
    }
}

fn is_hideout(map: &str) -> bool {
    map.contains("hideout")
}

/// Follows the console log of a running game.
#[derive(Debug, Clone)]
pub struct Follower {
    path: PathBuf,
    from: u64,
    /// How the file began: the game starts it anew with every session.
    head: Vec<u8>,
    seen: Seen,
    /// The end of the last piece, when its line was not finished.
    rest: String,
}

impl Follower {
    /// `citadel` is the game's folder of that name. The log is read from its
    /// beginning: the game empties it when it starts.
    pub fn new(citadel: &Path) -> Follower {
        Follower { path: citadel.join("console.log"), from: 0, head: Vec::new(), seen: Seen::default(), rest: String::new() }
    }

    /// Reads on. `None`: the game writes no log, or this one is older than
    /// `started` (seconds since 1970) and belongs to an earlier session.
    pub fn scene(&mut self, heroes: &HeroTable, started: i64) -> Option<Scene> {
        let mut file = File::open(&self.path).ok()?;
        let about = file.metadata().ok()?;
        if crate::util::mtime_millis(&about) / 1000 < started {
            return None;
        }
        let length = about.len();
        let mut head = vec![0; 64.min(length as usize)];
        file.read_exact(&mut head).ok()?;
        if length < self.from || !head.starts_with(&self.head) {
            (self.from, self.seen, self.rest) = (0, Seen::default(), String::new());
        }
        self.head = head;
        file.seek(SeekFrom::Start(self.from)).ok()?;
        while self.from < length {
            let mut piece = Vec::new();
            let read = (&mut file).take(CHUNK.min(length - self.from)).read_to_end(&mut piece).ok()?;
            if read == 0 {
                break;
            }
            self.from += read as u64;
            let text = std::mem::take(&mut self.rest) + &String::from_utf8_lossy(&piece);
            let (whole, rest) = text.rsplit_once('\n').unwrap_or(("", &text));
            for line in whole.lines() {
                self.seen.line(line);
            }
            // A line without an end is no line of a log.
            self.rest = if rest.len() > 4096 { String::new() } else { rest.to_string() };
        }
        Some(self.seen.scene(heroes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn lines(settings: &Settings, scene: &Scene, mods: Option<usize>) -> (String, String) {
        let shown = shown(settings, scene, mods);
        (shown.top.unwrap_or_default(), shown.bottom.unwrap_or_default())
    }

    #[test]
    fn a_session_is_followed_through_its_places() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("console.log");
        let heroes = HeroTable::builtin();
        let mut follower = Follower::new(dir.path());
        assert_eq!(follower.scene(&heroes, 0), None, "no log");
        let mut text = String::new();
        let mut say = |more: &str| {
            text.push_str(more);
            fs::write(&log, &text).unwrap();
        };
        say("12/24 19:22:10 [HostStateManager] Host activate: Idle (levelload)\n12/24 19:22:11 [Client] Map: \"<empty>\"\n");
        assert_eq!(follower.scene(&heroes, 0), Some(Scene::only(Phase::Menu)));
        say("12/24 19:22:14 [Client] Map: \"dl_hideout\"\n12/24 19:22:14 [Client] VMDL Camera Pose Success! \"models/heroes_wip/wraith/wraith.vmdl\" has loaded camera poses\n");
        let scene = follower.scene(&heroes, 0).unwrap();
        assert_eq!((scene.phase, scene.hero), (Phase::Hideout, None), "in the hideout the hero says nothing");
        say("12/24 19:23:00 [GCClient] Send msg 9010 (k_EMsgClientToGCStartMatchmaking), 88 bytes\n");
        assert_eq!(follower.scene(&heroes, 0).unwrap().phase, Phase::Queue);
        say("12/24 19:23:05 [GCClient] Send msg 9012 (k_EMsgClientToGCStopMatchmaking), 8 bytes\n");
        assert_eq!(follower.scene(&heroes, 0).unwrap().phase, Phase::Hideout);
        // A line that is still being written waits for its end.
        say("12/24 19:23:10 [GCClient] Send msg 9010 (k_EMsgClientToGCStart");
        assert_eq!(follower.scene(&heroes, 0).unwrap().phase, Phase::Hideout);
        say("Matchmaking), 88 bytes\n12/24 19:25:00 [Client] CL:  Connected to '=[A:1:3695290372:49365]'\n12/24 19:25:01 [Client] Map: \"dl_midtown\"\n");
        assert_eq!(follower.scene(&heroes, 0).unwrap(), Scene { phase: Phase::Match, hero: None, map: Some("dl_midtown".into()) });
        say("12/24 19:25:09 [Client] VMDL Camera Pose Success! \"models/heroes_wip/abrams/abrams.vmdl\" has loaded camera poses\n");
        assert_eq!(follower.scene(&heroes, 0).unwrap().hero.as_deref(), Some("Abrams"));
        say("12/24 20:01:00 [Client] Map: \"dl_hideout\"\n");
        assert_eq!(follower.scene(&heroes, 0).unwrap().phase, Phase::Hideout, "back, and no longer looking");
        // A map of one's own, and practice.
        say("12/24 20:02:00 [Client] CL:  Connected to '127.0.0.1:27015'\n12/24 20:02:01 [Client] Map: \"my_arena\"\n");
        assert_eq!(follower.scene(&heroes, 0).unwrap().phase, Phase::OwnMap);
        say("12/24 20:03:01 [Client] Map: \"new_player_basics\"\n12/24 20:03:02 VMDL Camera Pose Success! \"models/heroes_staging/inferno_v4/inferno.vmdl\" has loaded camera poses\n");
        let scene = follower.scene(&heroes, 0).unwrap();
        assert_eq!((scene.phase, scene.hero.as_deref()), (Phase::Practice, Some("Infernus")));
        // The next session begins its log anew; one from before it is no news.
        fs::write(&log, "12/25 10:00:00 [Client] Map: \"dl_hideout\"\n").unwrap();
        assert_eq!(follower.scene(&heroes, 0).unwrap().phase, Phase::Hideout);
        assert_eq!(follower.scene(&heroes, i64::MAX / 2), None, "written before the game was started");
    }

    #[test]
    fn what_is_not_known_or_not_wanted_leaves_no_gap() {
        let scene = Scene { phase: Phase::Match, hero: Some("Haze".into()), map: Some("dl_midtown".into()) };
        let mut settings = Settings::default();
        assert_eq!(lines(&settings, &scene, Some(12)), ("In a match as Haze".into(), "With 12 mods".into()));
        assert_eq!(lines(&settings, &Scene { hero: None, ..scene.clone() }, Some(1)), ("In a match".into(), "With 1 mod".into()));
        assert_eq!(lines(&settings, &scene, None).1, "Without mods");
        settings.hero = false;
        settings.mods = false;
        assert_eq!(shown(&settings, &scene, Some(12)), Shown { top: Some("In a match".into()), bottom: None });
        let own_map = Scene { phase: Phase::OwnMap, hero: None, map: Some("my_arena".into()) };
        assert_eq!(lines(&settings, &own_map, None).0, "On My arena");
    }

    #[test]
    fn the_players_own_texts_are_used_and_kept_in_order() {
        let mut settings = Settings::default();
        settings.texts.insert(Phase::Match, Lines { top: "  Losing on {map}\nwith {hero} ".into(), bottom: "{mods}".into() });
        settings.texts.insert(Phase::Menu, Lines { top: "In the main menu".into(), bottom: String::new() });
        settings.texts.insert(Phase::Hideout, Lines { top: "x".repeat(500), bottom: String::new() });
        let settings = settings.sanitized();
        assert_eq!(settings.texts[&Phase::Match], Lines { top: "Losing on {map} with {hero}".into(), bottom: String::new() }, "the usual text is not kept");
        assert!(!settings.texts.contains_key(&Phase::Menu));
        assert_eq!(settings.texts[&Phase::Hideout].top.len(), MAX_LINE);
        let scene = Scene { phase: Phase::Match, hero: Some("Haze".into()), map: Some("dl_midtown".into()) };
        assert_eq!(lines(&settings, &scene, Some(3)), ("Losing on Midtown with Haze".into(), "With 3 mods".into()));
        assert_eq!(lines(&settings, &Scene { hero: None, ..scene }, Some(3)).0, "Losing on Midtown");
        // Saved and read again.
        let text = serde_json::to_string(&settings).unwrap();
        assert!(text.contains("\"match\""), "{text}");
        assert_eq!(serde_json::from_str::<Settings>(&text).unwrap(), settings);
        for phase in Phase::ALL {
            let (top, bottom) = phase.words();
            assert!(top.len() < MAX_LINE && bottom.contains("{mods}"));
        }
    }
}
