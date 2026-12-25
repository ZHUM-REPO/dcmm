//! Where the player is, read from the game's console log.

use super::{Phase, Scene};
use crate::heroes::HeroTable;
use crate::logtail::{Step, Tail};
use crate::player::account_of;
use std::collections::BTreeSet;
use std::path::Path;

/// More do not play together.
const MAX_PARTY: usize = 6;
/// What a Steam ID of a person begins with; a game server's begins with 9.
const PERSON: &str = "7656119";
/// `EGameState`: the match is over (8), and what follows until it is left (11).
const OVER: std::ops::RangeInclusive<u32> = 8..=11;

/// What the game's log has said so far in this session.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Seen {
    pub(crate) map: Option<String>,
    /// The folder of the hero whose camera was set up last: the player's own.
    hero: Option<String>,
    queue: bool,
    /// The match on this map is over.
    over: bool,
    /// The game runs the server itself.
    own_server: bool,
    watching: bool,
    party: Party,
}

/// Who plays together with the player.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Party {
    /// The player's own account, from the start of the log.
    me: Option<u32>,
    others: BTreeSet<u32>,
    /// People who were counted in the hideout and never named.
    unnamed: usize,
}

impl Party {
    fn size(&self) -> Option<usize> {
        let size = (1 + self.others.len() + self.unnamed).min(MAX_PARTY);
        (size > 1).then_some(size)
    }

    fn alone(&mut self) {
        self.others.clear();
        self.unnamed = 0;
    }

    /// So many people are in the hideout, the player among them.
    fn counted(&mut self, people: usize) {
        self.unnamed = people.min(MAX_PARTY).saturating_sub(1 + self.others.len());
    }

    fn event(&mut self, event: &str, who: u32) {
        let me = self.me == Some(who);
        match event {
            // Into somebody else's: at least they are there.
            "k_eJoinedParty" if me => {
                self.alone();
                self.unnamed = 1;
            }
            "k_eJoinedParty" => drop(self.others.insert(who)),
            "k_eLeftParty" | "k_ePlayerKicked" if me => self.alone(),
            "k_eLeftParty" | "k_ePlayerKicked" => {
                let named = self.others.remove(&who);
                self.unnamed = self.unnamed.saturating_sub(usize::from(!named));
            }
            _ => {}
        }
    }
}

/// The text between `before` and `after` in a line.
fn between<'a>(line: &'a str, before: &str, after: &str) -> Option<&'a str> {
    let rest = &line[line.find(before)? + before.len()..];
    Some(&rest[..rest.find(after)?])
}

impl Seen {
    pub(crate) fn line(&mut self, line: &str) {
        if let Some(map) = between(line, "[Client] Map: \"", "\"") {
            let map = (map != "<empty>" && !map.is_empty()).then(|| map.to_string());
            // Another map: another hero, and no queue any more once it is no hideout.
            self.hero = None;
            self.over = false;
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
        } else if let Some(state) = line.split_once("GameStateChanged: ").and_then(|(_, rest)| between(rest, "(", ")")).and_then(|n| n.parse::<u32>().ok()) {
            self.over = OVER.contains(&state);
        } else if let Some(people) = between(line, "[Client] Players: ", " ").and_then(|n| n.parse().ok()) {
            if self.map.as_deref().is_some_and(is_hideout) {
                self.party.counted(people);
            }
        } else if let Some(event) = line.split_once("CMsgGCToClientPartyEvent: {").map(|(_, rest)| rest) {
            let mut words = event.split_whitespace();
            let mut after = |name: &str| words.find(|w| *w == name).and_then(|_| words.next());
            if let (Some(event), Some(who)) = (after("event:"), after("initiator_account_id:").and_then(|n| n.parse().ok())) {
                self.party.event(event, who);
            }
        } else if line.contains("Hideout Lobby Connection State: NoLobby") {
            self.party.alone();
        } else if let Some(id) = between(line, "AuthStatus (steamid:", ")").filter(|id| self.party.me.is_none() && id.starts_with(PERSON)) {
            self.party.me = id.parse().ok().and_then(account_of);
        } else if line.contains("Host activate: Idle") {
            // On no server any more. That ends no party.
            *self = Seen { party: std::mem::take(&mut self.party), ..Seen::default() };
        }
    }

    pub(crate) fn scene(&self, heroes: &HeroTable) -> Scene {
        let party = self.party.size();
        let Some(map) = &self.map else { return Scene { party, ..Scene::only(if self.queue { Phase::Queue } else { Phase::Menu }) } };
        let phase = if self.watching {
            Phase::Watching
        } else if is_hideout(map) {
            if self.queue { Phase::Queue } else { Phase::Hideout }
        } else if ["new_player_basics", "hero_testing", "tutorial", "sandbox"].iter().any(|name| map.contains(name)) {
            Phase::Practice
        } else if self.own_server {
            Phase::OwnMap
        } else if self.over {
            Phase::After
        } else {
            Phase::Match
        };
        // In the hideout the hero is only who one looks like.
        let hero = self.hero.as_deref().filter(|_| phase.has_hero()).and_then(|folder| heroes.hero_in(folder));
        Scene { phase, hero, map: Some(map.clone()), party }
    }
}

fn is_hideout(map: &str) -> bool {
    map.contains("hideout")
}

/// Follows the console log of a running game.
#[derive(Debug, Clone)]
pub struct Follower {
    log: Tail,
    seen: Seen,
}

impl Follower {
    /// `citadel` is the game's folder of that name.
    pub fn new(citadel: &Path) -> Follower {
        Follower { log: Tail::new(citadel.join("console.log")), seen: Seen::default() }
    }

    /// Reads on. `None`: the game writes no log, or this one is older than
    /// `started` (seconds since 1970) and belongs to an earlier session.
    pub fn scene(&mut self, heroes: &HeroTable, started: i64) -> Option<Scene> {
        let seen = &mut self.seen;
        self.log.read(started, |step| match step {
            Step::Anew => *seen = Seen::default(),
            Step::Line(line) => seen.line(line),
        })?;
        Some(self.seen.scene(heroes))
    }
}
