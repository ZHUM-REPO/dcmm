//! The live view of a match.
//!
//! What a match is like right now, only the game knows. The bar at its top
//! shows it: every player's hero, level, souls and kills. A small mod puts a
//! script (`live.js`) into that bar which writes what the bar shows into the
//! game's console log, and DCMM reads it there. The script sees nothing that
//! the player does not see, changes nothing, and sends nothing anywhere.
//!
//! The game counts kills, deaths and assists in the bar only while the player
//! holds the key for the scoreboard. DCMM says from when they are, and counts
//! the deaths on by itself: who is dead, the bar shows all the time.
//!
//! The bar's layout belongs to the game and changes with its updates, so the
//! mod is made on the player's PC of the layout that is in use: the game's, or
//! that of a HUD mod that is switched on.

use crate::heroes::HeroTable;
use crate::kv3::{self, Node};
use crate::kv3doc::{Doc, Entry};
use crate::logtail::{Step, Tail};
use crate::presence::{Phase, Scene, Seen};
use crate::resource::{Resource, ResourceBlock};
use serde::Serialize;
use serde_json::Value;
use std::path::Path;

/// The part of the bar with one team's players; it is there twice.
pub const LAYOUT: &str = "panorama/layout/citadel_hud_top_bar_team.vxml_c";
/// The script; the layout names it without the `_c`.
pub const SCRIPT_FILE: &str = "panorama/scripts/dcmm_live.vts_c";
const SCRIPT: &str = include_str!("live.js");
/// Who the VPK in the game folder belongs to: no mod of the library.
pub const UNIT_ID: &str = ".dcmm-live";
/// A layout with nothing in it but the script (see the test that makes it).
const INCLUDE: &[u8] = include_bytes!("data/live-include.bin");
/// How the script begins its lines; the number is the form of what follows.
const MARK: &str = "DCMM-LIVE 1 ";

const PARTS: [&str; 3] = ["m_AST", "m_pRoot", "vecChildren"];

/// The layout with the script in it.
fn with_script(layout: &[u8]) -> Result<Vec<u8>, String> {
    let mut resource = Resource::parse(layout)?;
    let block = resource.blocks.iter_mut().find(|b| b.is("LaCo")).ok_or("it has no layout in it")?;
    let tree = kv3::read(&block.data)?;
    let parts: Vec<&str> = tree.at("m_AST").at("m_pRoot").at("vecChildren").list().iter().map(|part: &Node| part.at("eType").text()).collect();
    if !parts.contains(&"PANEL") {
        return Err("its layout has a form DCMM does not know".into());
    }
    // Behind the styles, where the game's own layouts have their scripts.
    let after = parts.iter().rposition(|kind| matches!(*kind, "STYLES" | "SCRIPTS")).map_or(0, |at| at + 1);
    let entries: Vec<Entry> = (0..after).map(Entry::Own).chain([Entry::Other(0)]).chain((after..parts.len()).map(Entry::Own)).collect();
    let mut doc = Doc::read(&block.data)?;
    doc.rebuild(&PARTS, &Doc::read(INCLUDE)?, &entries)?;
    block.data = doc.to_bytes();
    Ok(resource.to_bytes())
}

/// The script as the game's compiler would leave it: its text as it is.
fn script() -> Vec<u8> {
    Resource { header_version: 12, type_version: 2, blocks: vec![ResourceBlock { kind: *b"DATA", data: SCRIPT.as_bytes().to_vec() }] }.to_bytes()
}

/// The name of the VPK made of a layout with this checksum: another layout or
/// another script gives another one.
pub fn file_name(layout: u32) -> String {
    format!("live-{layout:08x}-{:08x}.vpk", crc32fast::hash(SCRIPT.as_bytes()))
}

/// The mod's files, made of the layout that is in use.
pub fn files(layout: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    Ok(vec![(LAYOUT.to_string(), with_script(layout)?), (SCRIPT_FILE.to_string(), script())])
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LivePlayer {
    /// As the game writes it, in its language.
    pub hero: String,
    pub name: String,
    pub level: Option<u32>,
    pub souls: Option<u32>,
    pub kills: Option<u32>,
    pub deaths: Option<u32>,
    pub assists: Option<u32>,
    pub objective_damage: Option<u32>,
    /// The player themselves.
    pub me: bool,
    pub dead: bool,
    /// Seconds until a dead player is back.
    pub back_in: Option<u32>,
    pub disconnected: bool,
    /// The deaths in the game's count, without those seen since.
    #[serde(skip)]
    counted_deaths: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveTeam {
    pub players: Vec<LivePlayer>,
    pub souls: u32,
    pub kills: u32,
}

/// One moment of the match, for the chart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Moment {
    /// Seconds on the game's clock.
    pub at: u32,
    /// How many souls the player's team is ahead; less than 0: behind.
    pub lead: i64,
    /// The player's own souls.
    pub mine: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveMatch {
    pub clock: Option<u32>,
    /// The clock when the game last counted kills, deaths and assists.
    pub counted: Option<u32>,
    pub friends: LiveTeam,
    pub enemies: LiveTeam,
    pub moments: Vec<Moment>,
    /// The player has left it: this is how it was at last.
    pub over: bool,
}

/// What the page shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Live {
    pub scene: Scene,
    pub game: Option<LiveMatch>,
}

/// `12.3<span class="demote">k</span>` → 12300; `1,204` → 1204.
fn souls(text: &str) -> Option<u32> {
    let mut plain = String::new();
    let mut tag = false;
    for c in text.chars() {
        match c {
            '<' => tag = true,
            '>' => tag = false,
            c if !tag => plain.push(c.to_ascii_lowercase()),
            _ => {}
        }
    }
    let plain = plain.trim();
    let (number, thousand) = plain.strip_suffix('k').map_or((plain, 1.0), |n| (n.trim_end(), 1000.0));
    let number: String = number.chars().filter(|c| !matches!(c, ' ' | '\u{a0}' | '\'')).collect();
    // A comma is a point before a "k", and stands between thousands without one.
    let number = if thousand > 1.0 { number.replace(',', ".") } else { number.replace([',', '.'], "") };
    let value = number.parse::<f64>().ok()? * thousand;
    (0.0..=10_000_000.0).contains(&value).then_some(value.round() as u32)
}

/// The souls of a team. The bar gives them in whole thousands, cut off, and
/// each player's rounded: what the players have together, held to that.
fn together(players: &[LivePlayer], shown: &str) -> u32 {
    let sum: u32 = players.iter().filter_map(|p| p.souls).sum();
    match souls(shown) {
        Some(low) if low >= 1000 && low % 1000 == 0 => sum.clamp(low, low + 999),
        _ => sum,
    }
}

/// `12:34` → 754; `1:02:03` → 3723.
fn seconds(clock: &str) -> Option<u32> {
    let parts: Vec<u32> = clock.trim().split(':').map(|p| p.trim().parse().ok()).collect::<Option<_>>()?;
    match parts[..] {
        [minutes, seconds] if seconds < 60 => Some(minutes * 60 + seconds),
        [hours, minutes, seconds] if minutes < 60 && seconds < 60 && hours < 24 => Some((hours * 60 + minutes) * 60 + seconds),
        _ => None,
    }
}

/// One line of the script.
struct Report {
    /// Of the player's own team.
    friends: bool,
    clock: Option<u32>,
    /// The scoreboard is open: the game counts everything right now.
    open: bool,
    team: LiveTeam,
}

fn read_line(line: &str) -> Option<Report> {
    let rest = &line[line.find(MARK)? + MARK.len()..];
    let (side, rest) = rest.split_once(' ')?;
    let friends = match side {
        "TeamFriendly" => true,
        "TeamEnemy" => false,
        _ => return None,
    };
    let (clock, rest) = rest.split_once(' ')?;
    let (open, shown, players): (u8, String, Vec<Value>) = serde_json::from_str(rest.trim()).ok()?;
    // "#" and what follows is a name the game has not looked up yet.
    let text = |v: &Value| -> String { v.as_str().filter(|t| !t.starts_with('#')).unwrap_or_default().chars().filter(|c| !c.is_control()).take(64).collect() };
    let number = |v: &Value| v.as_u64().and_then(|n| u32::try_from(n).ok());
    let players: Vec<LivePlayer> = players
        .iter()
        .take(12)
        .map(|p| {
            let marks = p[8].as_str().unwrap_or_default();
            let dead = marks.contains('d');
            LivePlayer {
                hero: text(&p[0]),
                name: text(&p[1]),
                level: number(&p[2]),
                souls: souls(p[3].as_str().unwrap_or_default()),
                kills: number(&p[4]),
                deaths: number(&p[5]),
                assists: number(&p[6]),
                objective_damage: number(&p[7]),
                me: marks.contains('m'),
                dead,
                back_in: number(&p[9]).filter(|_| dead),
                disconnected: marks.contains('x'),
                counted_deaths: number(&p[5]),
            }
        })
        .collect();
    let team = LiveTeam { souls: together(&players, &shown), kills: players.iter().filter_map(|p| p.kills).sum(), players };
    Some(Report { friends, clock: seconds(clock), open: open == 1, team })
}

/// Between two moments of the chart, in seconds.
const STEP: u32 = 5;

/// Follows the log of a running game.
#[derive(Debug, Clone)]
pub struct Follower {
    log: Tail,
    seen: Seen,
    game: Option<LiveMatch>,
}

impl Follower {
    /// `citadel` is the game's folder of that name.
    pub fn new(citadel: &Path) -> Follower {
        Follower { log: Tail::new(citadel.join("console.log")), seen: Seen::default(), game: None }
    }

    /// Reads on. `None`: the game writes no log, or this one is older than
    /// `started` (seconds since 1970) and belongs to an earlier session.
    pub fn look(&mut self, heroes: &HeroTable, started: i64) -> Option<Live> {
        let (seen, game) = (&mut self.seen, &mut self.game);
        self.log.read(started, |step| match step {
            Step::Anew => (*seen, *game) = (Seen::default(), None),
            Step::Line(line) => {
                if let Some(report) = read_line(line) {
                    let phase = seen.scene(heroes).phase;
                    if !matches!(phase, Phase::Menu | Phase::Hideout | Phase::Queue) {
                        if game.as_ref().is_some_and(|g| !g.goes_on(&report)) {
                            *game = None;
                        }
                        game.get_or_insert_default().take(report);
                    }
                    return;
                }
                let map = seen.map.clone();
                seen.line(line);
                // Left, for good or for a moment: how it was stays to be seen
                // until there is more of it, or another one.
                if seen.map != map {
                    if let Some(game) = game {
                        game.end();
                    }
                }
            }
        })?;
        Some(Live { scene: self.seen.scene(heroes), game: self.game.clone() })
    }
}

impl LiveMatch {
    /// Whether the report is of this match, and not of another one.
    fn goes_on(&self, report: &Report) -> bool {
        // The clock can stand still or go back a little, but not to the start.
        let back = self.clock.zip(report.clock).is_some_and(|(before, now)| now + if self.over { 0 } else { 60 } < before);
        let before = if report.friends { &self.friends } else { &self.enemies };
        // After a break, only with the same players.
        !back && (!self.over || !before.players.is_empty() && report.team.players.iter().all(|p| before.players.iter().any(|q| q.name == p.name)))
    }

    /// The player has left it, or the game was closed.
    pub fn end(&mut self) {
        self.over = true;
        if let Some(at) = self.clock {
            self.moment(at);
        }
    }

    /// A point of the chart for this time of the clock, when the last one is
    /// long enough ago.
    fn moment(&mut self, at: u32) {
        if self.friends.players.is_empty() || self.moments.last().is_some_and(|last| at < last.at + STEP) {
            return;
        }
        let mine = self.friends.players.iter().find(|p| p.me).and_then(|p| p.souls);
        self.moments.push(Moment { at, lead: i64::from(self.friends.souls) - i64::from(self.enemies.souls), mine });
    }

    fn take(&mut self, Report { friends, clock, open, mut team }: Report) {
        self.over = false;
        // The two teams write one after the other. Once the clock has gone
        // on, both have said how it was before.
        if let Some(was) = self.clock.filter(|was| clock.is_some_and(|now| now != *was)) {
            self.moment(was);
        }
        self.clock = clock.or(self.clock);
        if open {
            self.counted = self.clock;
        }
        let before = if friends { &mut self.friends } else { &mut self.enemies };
        for player in team.players.iter_mut().filter(|_| !open) {
            // Nobody has looked at the scoreboard since: whoever has died was
            // seen lying there.
            if let Some(was) = before.players.iter().find(|q| q.name == player.name && q.counted_deaths == player.counted_deaths) {
                player.deaths = was.deaths.map(|n| n + u32::from(player.dead && !was.dead));
            }
        }
        *before = team;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kv3::testing::{encode, T};
    use crate::layouts::testing::layout;
    use std::fs;

    fn include() -> Vec<u8> {
        let of = |kind, child| T::Obj(vec![("eType", T::S(kind)), ("child", child)]);
        let script = of("SCRIPTS", of("INCLUDE", T::Obj(vec![("eType", T::S("REFERENCE_COMPILED")), ("name", T::S(&SCRIPT_FILE[..SCRIPT_FILE.len() - 2]))])));
        encode(&T::Obj(vec![("m_AST", T::Obj(vec![("m_pRoot", T::Obj(vec![("eType", T::S("ROOT")), ("vecChildren", T::List(vec![script]))]))]))]))
    }

    /// `DCMM_WRITE_DATA=1 cargo test -p dcmm-core live_include` writes it.
    #[test]
    fn the_live_include_is_the_one_in_the_source() {
        if std::env::var_os("DCMM_WRITE_DATA").is_some() {
            fs::write(concat!(env!("CARGO_MANIFEST_DIR"), "/src/data/live-include.bin"), include()).unwrap();
            return;
        }
        assert!(INCLUDE == include(), "data/live-include.bin has to be written again");
    }

    #[test]
    fn the_script_is_put_behind_the_styles() {
        let game = layout(&["PlayerContents", "PlayersContainer"], &[("Row", &["Name"])]);
        let made = files(&game).unwrap();
        assert_eq!(made.iter().map(|(path, _)| path.as_str()).collect::<Vec<_>>(), [LAYOUT, SCRIPT_FILE]);
        let block = Resource::parse(&made[0].1).unwrap().block("LaCo").unwrap().data.clone();
        let tree = kv3::read(&block).unwrap();
        let parts = tree.at("m_AST").at("m_pRoot").at("vecChildren").list().to_vec();
        assert_eq!(parts.iter().map(|p| p.at("eType").text()).collect::<Vec<_>>(), ["SCRIPTS", "SNIPPETS", "PANEL"]);
        assert_eq!(parts[0].at("child").at("child").at("name").text(), "panorama/scripts/dcmm_live.vts");
        assert_eq!(crate::layouts::parts(&made[0].1).unwrap(), crate::layouts::parts(&game).unwrap(), "nothing else is different");
        // Once more on top of it: the script of another mod stays.
        let twice = files(&made[0].1).unwrap();
        let block = Resource::parse(&twice[0].1).unwrap().block("LaCo").unwrap().data.clone();
        assert_eq!(kv3::read(&block).unwrap().at("m_AST").at("m_pRoot").at("vecChildren").list().len(), 4);
        assert!(Resource::parse(&made[1].1).unwrap().block("DATA").unwrap().data.starts_with(b"\"use strict\";"));
        assert!(files(b"nothing").is_err() && files(&crate::preview::testing::file(&[], vec![])).is_err());
    }

    #[test]
    fn a_team_has_what_its_players_have_within_what_the_bar_says() {
        let team = |souls: &[u32]| -> Vec<LivePlayer> { souls.iter().map(|&n| LivePlayer { souls: Some(n), ..Default::default() }).collect() };
        // 600 each, exactly; the bar says "3k".
        assert_eq!(together(&team(&[600; 6]), "3<span class=\"demote\">k</span>"), 3600);
        // 18,846 is "19k" for the player and "18k" for the team.
        assert_eq!(together(&team(&[19000]), "18k"), 18999);
        // Six times rounded down: 61.8k or more.
        assert_eq!(together(&team(&[10000; 6]), "61 k"), 61000);
        assert_eq!((together(&team(&[900]), ""), together(&team(&[900]), "950"), together(&team(&[2500]), "2.4k")), (900, 900, 2500));
    }

    #[test]
    fn numbers_are_read_as_the_bar_writes_them() {
        for (text, value) in [("950", 950), ("1,204", 1204), ("12.3<span class=\"demote\">k</span>", 12300), ("12,3k", 12300), ("4K", 4000), ("0", 0), ("1 204", 1204)] {
            assert_eq!(souls(text), Some(value), "{text}");
        }
        assert_eq!((souls(""), souls("many"), souls("-5"), souls("1e99k")), (None, None, None, None));
        assert_eq!((seconds("12:34"), seconds("0:05"), seconds("1:02:03"), seconds(""), seconds("a:b"), seconds("5:99")), (Some(754), Some(5), Some(3723), None, None, None));
    }

    fn line(side: &str, clock: &str, players: &[(&str, &str, &str)]) -> String {
        counted(side, clock, false, 2, players)
    }

    /// The players are called like their heroes, in small letters.
    fn counted(side: &str, clock: &str, open: bool, deaths: u32, players: &[(&str, &str, &str)]) -> String {
        let players: Vec<Value> = players.iter().map(|(hero, gold, marks)| serde_json::json!([hero, hero.to_lowercase(), 7, gold, 1, deaths, 3, 450, marks, 12])).collect();
        format!("12/24 20:01:00 [PanoramaScript] {MARK}{side} {clock} {}\n", serde_json::json!([u8::from(open), "", players]))
    }

    #[test]
    fn a_match_is_followed_from_its_start_to_its_end() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("console.log");
        let heroes = HeroTable::builtin();
        let mut follower = Follower::new(dir.path());
        assert_eq!(follower.look(&heroes, 0), None, "no log");
        let mut text = String::from("12/24 20:00:00 [Client] CL:  Connected to '=[A:1:3695290372:49365]'\n12/24 20:00:01 [Client] Map: \"dl_midtown\"\n");
        fs::write(&log, &text).unwrap();
        let live = follower.look(&heroes, 0).unwrap();
        assert_eq!((live.scene.phase, live.game), (Phase::Match, None), "nothing from the bar yet");

        text += &line("TeamFriendly", "0:10", &[("Haze", "500", "m"), ("Abrams", "400", "")]);
        text += &line("TeamEnemy", "0:10", &[("Dynamo", "1.2k", "d")]);
        text += &line("TeamFriendly", "0:12", &[("Haze", "700", "m"), ("Abrams", "400", "x")]);
        text += &line("TeamFriendly", "0:20", &[("Haze", "2.0k", "m"), ("Abrams", "400", "x")]);
        text += "12/24 20:01:00 [PanoramaScript] DCMM-LIVE 1 TeamEnemy 0:21 [broken\n";
        fs::write(&log, &text).unwrap();
        let game = follower.look(&heroes, 0).unwrap().game.unwrap();
        assert_eq!((game.clock, game.friends.souls, game.enemies.souls, game.friends.kills), (Some(20), 2400, 1200, 2));
        let (me, gone, enemy) = (&game.friends.players[0], &game.friends.players[1], &game.enemies.players[0]);
        assert!(me.me && me.back_in.is_none() && gone.disconnected && enemy.dead && enemy.back_in == Some(12), "{game:?}");
        assert_eq!((me.hero.as_str(), me.level, me.assists, me.objective_damage), ("Haze", Some(7), Some(3), Some(450)));
        assert_eq!(game.moments, [Moment { at: 10, lead: -300, mine: Some(500) }], "one every few seconds, once both teams have said how it was");

        // Back in the hideout: how it was at last stays to be seen, whoever
        // stands around there.
        text += "12/24 20:40:00 [Client] Map: \"dl_hideout\"\n";
        text += &line("TeamFriendly", "0:30", &[("Haze", "600", "m")]);
        fs::write(&log, &text).unwrap();
        let live = follower.look(&heroes, 0).unwrap();
        assert!(live.scene.phase == Phase::Hideout && live.game.as_ref().is_some_and(|g| g.over && g.friends.souls == 2400));
        assert_eq!(live.game.unwrap().moments.last(), Some(&Moment { at: 20, lead: 1200, mine: Some(2000) }), "how it ended is the last point");
        // Coming back into the same match goes on with it.
        text += "12/24 20:41:00 [Client] Map: \"dl_midtown\"\n";
        fs::write(&log, &text).unwrap();
        assert!(follower.look(&heroes, 0).unwrap().game.unwrap().over, "nothing of it yet");
        text += &line("TeamFriendly", "1:30", &[("Haze", "4.0k", "m"), ("Abrams", "400", "x")]);
        fs::write(&log, &text).unwrap();
        let game = follower.look(&heroes, 0).unwrap().game.unwrap();
        assert_eq!((game.over, game.moments.len(), game.enemies.souls), (false, 2, 1200));
        // The next one begins at nothing.
        text += "12/24 20:49:00 [Client] Map: \"<empty>\"\n12/24 20:50:00 [Client] Map: \"dl_midtown\"\n";
        text += &line("TeamFriendly", "0:05", &[("Ivy", "10", "m")]);
        fs::write(&log, &text).unwrap();
        let game = follower.look(&heroes, 0).unwrap().game.unwrap();
        assert!(!game.over && game.moments.is_empty() && game.enemies.players.is_empty(), "{game:?}");
        // Later, but with others: another one as well.
        text += "12/24 20:58:00 [Client] Map: \"dl_hideout\"\n12/24 20:59:00 [Client] Map: \"dl_midtown\"\n";
        text += &line("TeamFriendly", "0:20", &[("Haze", "10", "m")]);
        fs::write(&log, &text).unwrap();
        let game = follower.look(&heroes, 0).unwrap().game.unwrap();
        assert_eq!((game.moments.len(), game.friends.players[0].hero.as_str()), (0, "Haze"));
    }

    #[test]
    fn deaths_are_counted_between_two_looks_at_the_scoreboard() {
        let mut game = LiveMatch::default();
        let mut say = |clock: &str, open, deaths, marks: &str| {
            game.take(read_line(&counted("TeamEnemy", clock, open, deaths, &[("Wraith", "1.2k", marks), ("Bebop", "900", "")])).unwrap());
            (game.enemies.players[0].deaths, game.enemies.players[1].deaths, game.counted)
        };
        assert_eq!(say("0:10", false, 0, ""), (Some(0), Some(0), None));
        assert_eq!(say("2:00", false, 0, "d"), (Some(1), Some(0), None), "lies there, and the game has not counted it");
        assert_eq!(say("2:02", false, 0, "d"), (Some(1), Some(0), None), "the same death");
        assert_eq!(say("2:20", false, 0, ""), (Some(1), Some(0), None));
        assert_eq!(say("5:00", false, 0, "d"), (Some(2), Some(0), None));
        assert_eq!(say("5:04", true, 2, "d"), (Some(2), Some(2), Some(304)), "the scoreboard says the same");
        assert_eq!(say("5:20", false, 2, ""), (Some(2), Some(2), Some(304)));
        assert_eq!(say("8:00", false, 2, "d"), (Some(3), Some(2), Some(304)));
        assert_eq!(say("8:10", false, 5, "d"), (Some(5), Some(5), Some(304)), "open for less than two looks: the game's count holds");
        // A name that is not looked up yet is none.
        let bot = read_line("[PanoramaScript] DCMM-LIVE 1 TeamEnemy 1:49 [0,\"0\",[[\"#\",\"Bot2\",-1,\"0\",0,0,0,null,\"\",0]]]").unwrap();
        let bot = &bot.team.players[0];
        assert_eq!((bot.hero.as_str(), bot.name.as_str(), bot.level, bot.objective_damage), ("", "Bot2", None, None));
    }
}
