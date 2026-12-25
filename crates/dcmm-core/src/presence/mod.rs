//! What a player shows in Discord: where in Deadlock they are, with which
//! hero, and how many mods are on.
//!
//! Where they are is read from the game's console log ([`seen`]), which the
//! game writes when it is started with `-condebug` (a switch in DCMM's launch
//! options). Without it, only that Deadlock runs is known. Texts, pictures and
//! buttons can be the player's own ([`setup`]); how all of it reaches Discord
//! is the shell's part.

mod seen;
mod setup;

pub use seen::Follower;
pub(crate) use seen::Seen;
pub use setup::{Button, InList, Own, Picture, Preset, Setup};

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Discord cuts longer lines off, and refuses ones of a single character.
const MAX_LINE: usize = 128;
/// What DCMM's logo is called.
const PROGRAM: &str = "Deadlock Custom Mod Manager";

/// What is going on.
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
    /// It is over, and the player looks at how it went.
    After,
    /// A map the player started themselves.
    OwnMap,
    Watching,
}

impl Phase {
    pub const ALL: [Phase; 10] =
        [Phase::Manager, Phase::Playing, Phase::Menu, Phase::Hideout, Phase::Queue, Phase::Practice, Phase::Match, Phase::After, Phase::OwnMap, Phase::Watching];

    /// Its name in the player's setup; the same as in JSON.
    fn id(self) -> &'static str {
        match self {
            Phase::Manager => "manager",
            Phase::Playing => "playing",
            Phase::Menu => "menu",
            Phase::Hideout => "hideout",
            Phase::Queue => "queue",
            Phase::Practice => "practice",
            Phase::Match => "match",
            Phase::After => "after",
            Phase::OwnMap => "ownMap",
            Phase::Watching => "watching",
        }
    }

    /// The two lines a player gets who changes nothing.
    fn words(self) -> (&'static str, &'static str) {
        let top = match self {
            Phase::Manager => "Choosing mods",
            Phase::Playing => "Playing Deadlock",
            Phase::Menu => "In the main menu",
            Phase::Hideout => "In the hideout with {party}",
            Phase::Queue => "Looking for a match with {party}",
            Phase::Practice => "Practicing as {hero}",
            Phase::Match => "In a match as {hero}",
            Phase::After => "After a match as {hero}",
            Phase::OwnMap => "On {map} as {hero}",
            Phase::Watching => "Watching a match",
        };
        (top, "{mods}")
    }

    /// Whether the player plays a hero there.
    fn has_hero(self) -> bool {
        matches!(self, Phase::Practice | Phase::Match | Phase::After | Phase::OwnMap)
    }
}

/// The player's choices.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    /// Off until the player wants it: friends see it.
    pub enabled: bool,
    /// Also while only DCMM is open.
    pub manager: bool,
    /// Whether these may be told, by the usual texts and by the player's own.
    pub hero: bool,
    pub mods: bool,
    pub party: bool,
    #[serde(flatten)]
    pub setup: Setup,
    pub presets: Vec<Preset>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { enabled: false, manager: true, hero: true, mods: true, party: true, setup: Setup::default(), presets: Vec::new() }
    }
}

impl Settings {
    /// Only what can be shown, and no two presets of the same name.
    pub fn sanitized(self) -> Settings {
        Settings { setup: self.setup.sanitized(), presets: setup::tidied(self.presets), ..self }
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
    /// How many play together, the player among them; `None` when alone.
    pub party: Option<usize>,
}

impl Scene {
    pub fn only(phase: Phase) -> Scene {
        Scene { phase, hero: None, map: None, party: None }
    }
}

/// What else a status can tell.
#[derive(Debug, Clone, Default)]
pub struct Facts {
    /// `None` when the game was started without mods.
    pub mods_on: Option<usize>,
    pub profile: String,
    /// There is a picture of the hero on the web.
    pub portrait: bool,
    /// When the present part of the game began. A text with several to choose
    /// from stays the same for as long as that lasts.
    pub since: i64,
}

/// What Discord shows: two lines, and what is around them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Shown {
    pub top: Option<String>,
    pub bottom: Option<String>,
    /// Never `Usual`, and the large one never `None`.
    pub large: Picture,
    pub large_text: Option<String>,
    pub small: Picture,
    pub small_text: Option<String>,
    pub buttons: Vec<Button>,
    pub in_list: InList,
}

/// Takes one of several out of `{this|that}`: always the same one for the same
/// time, and not always the first.
fn choose(text: &str, since: i64) -> String {
    let mix = (since as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 24;
    let mut out = String::new();
    let mut rest = text;
    let mut number = 0;
    while let Some(start) = rest.find('{') {
        // To the brace that closes this one; there can be placeholders inside.
        let mut depth = 0;
        let mut cuts = vec![start];
        let end = rest[start..].char_indices().find_map(|(at, c)| {
            match c {
                '{' => depth += 1,
                '}' => depth -= 1,
                '|' if depth == 1 => cuts.push(start + at),
                _ => {}
            }
            (depth == 0).then_some(start + at)
        });
        let Some(end) = end else { break };
        out.push_str(&rest[..start]);
        if cuts.len() == 1 {
            out.push_str(&rest[start..=end]);
        } else {
            let pick = (mix >> (number * 5)) as usize % cuts.len();
            number = (number + 1) % 8;
            let to = cuts.get(pick + 1).copied().unwrap_or(end);
            // One of them can be a choice itself.
            out.push_str(&choose(rest[cuts[pick] + 1..to].trim(), since));
        }
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out
}

/// Fills in a text. A placeholder without a value goes, together with the
/// word that leads to it: "In a match as {hero}" becomes "In a match".
fn fill(text: &str, values: &[(&str, Option<String>)]) -> Option<String> {
    let mut out = text.to_string();
    for (name, value) in values {
        let mark = format!("{{{name}}}");
        while let Some(at) = out.find(&mark) {
            match value {
                Some(value) => out.replace_range(at..at + mark.len(), &value.replace('{', "(").replace('}', ")")),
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

/// What to show for a scene.
pub fn shown(settings: &Settings, scene: &Scene, facts: &Facts) -> Shown {
    let (top, bottom) = scene.phase.words();
    let own = settings.setup.for_scene(scene);
    let hero = scene.hero.clone().filter(|_| settings.hero);
    let mods = settings.mods.then(|| match facts.mods_on {
        None | Some(0) => "Without mods".to_string(),
        Some(1) => "With 1 mod".to_string(),
        Some(n) => format!("With {n} mods"),
    });
    let values = [
        ("hero", hero.clone()),
        ("map", scene.map.as_deref().map(map_words)),
        ("party", scene.party.filter(|n| settings.party && *n > 1).map(|n| format!("a party of {n}"))),
        ("profile", Some(facts.profile.clone()).filter(|name| !name.is_empty())),
        ("mods", mods),
    ];
    let filled = |text: &str| fill(&choose(text, facts.since), &values);
    let text = |of: fn(&Own) -> &String| own.iter().map(|o| of(o)).find(|t| !t.is_empty()).map(String::as_str);
    let picture = |of: fn(&Own) -> &Picture| own.iter().map(|o| of(o)).find(|p| **p != Picture::Usual).cloned().unwrap_or_default();

    // A hero that is not known, or not to be told, leaves the logo.
    let there = |picture: Picture| if picture == Picture::Hero && !(facts.portrait && hero.is_some()) { Picture::Logo } else { picture };
    let large = there(match picture(|o| &o.large) {
        Picture::Usual | Picture::None => Picture::Hero,
        own => own,
    });
    let small = match picture(|o| &o.small) {
        Picture::Usual => Picture::Logo,
        own => there(own),
    };
    // The same picture twice says nothing.
    let small = if small == large { Picture::None } else { small };
    let about = |picture: &Picture| match picture {
        Picture::Hero => hero.clone(),
        Picture::Logo => Some(PROGRAM.to_string()),
        Picture::Game => Some("Deadlock".to_string()),
        Picture::Usual | Picture::None | Picture::Link(_) => None,
    };
    let (top, bottom) = (filled(text(|o| &o.top).unwrap_or(top)), filled(text(|o| &o.bottom).unwrap_or(bottom)));
    Shown {
        large_text: text(|o| &o.large_text).and_then(&filled).or_else(|| about(&large)),
        small_text: text(|o| &o.small_text).filter(|_| small != Picture::None).and_then(&filled).or_else(|| about(&small)),
        buttons: settings.setup.buttons.clone(),
        // A line that is not there cannot stand in the list.
        in_list: match settings.setup.in_list {
            InList::Top if top.is_none() => InList::Name,
            InList::Bottom if bottom.is_none() => InList::Name,
            wanted => wanted,
        },
        top,
        bottom,
        large,
        small,
    }
}

/// The usual two lines of a part of the game.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Usual {
    pub top: &'static str,
    pub bottom: &'static str,
}

pub fn usual() -> BTreeMap<Phase, Usual> {
    Phase::ALL.into_iter().map(|phase| (phase, phase.words())).map(|(phase, (top, bottom))| (phase, Usual { top, bottom })).collect()
}

/// How every part of the game would look, with this hero, a map and a party
/// for example.
pub fn examples(settings: &Settings, hero: &str, facts: &Facts) -> BTreeMap<Phase, Shown> {
    let scene = |phase: Phase| Scene {
        phase,
        hero: phase.has_hero().then(|| hero.to_string()),
        map: matches!(phase, Phase::Match | Phase::After | Phase::OwnMap).then(|| "dl_midtown".to_string()),
        party: matches!(phase, Phase::Hideout | Phase::Queue | Phase::Match | Phase::After).then_some(3),
    };
    Phase::ALL.into_iter().map(|phase| (phase, shown(settings, &scene(phase), facts))).collect()
}

/// `dl_midtown` → `Midtown`, `my_arena` → `My arena`.
fn map_words(map: &str) -> String {
    let words = map.strip_prefix("dl_").unwrap_or(map).replace(['_', '-'], " ");
    let mut letters = words.trim().chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}

#[cfg(test)]
mod tests;
