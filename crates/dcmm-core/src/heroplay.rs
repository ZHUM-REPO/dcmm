//! The effects of what a hero does, for looking at them on its model: those
//! that go with an animation, and a list of all to choose from.
//!
//! Some an animation starts itself, and says when. The others the game's code
//! starts. Which ones and in which moment is told by the abilities
//! (`scripts/abilities.vdata_c`): each has its effects under names that say
//! what they are for (`m_CastDelayParticle`), and names what the hero does
//! meanwhile (`flame_dash_casting`). What animation is played for that is
//! known from the hero's animation graphs (`acts.rs`).

use crate::acts::{self, Going, Said, Told};
use crate::herofx::{self, Place};
use crate::heroes::HeroTable;
use crate::herosounds::{self, abilities, data, group_of_slot, word, Words, ABILITIES, HEROES};
use crate::kv3::{self, Node};
use crate::moves::Move;
use crate::particles::Named;
use crate::preview::{self, compiled, references, Shown, Sources, Unit};
use crate::resource::Resource;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

/// When an effect of an ability is seen.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum When {
    /// From its use until it does something.
    Casting,
    /// While it goes on.
    Channeling,
    /// As soon as it does something.
    Done,
    /// When it is over.
    Over,
    /// While the game says this of the hero.
    State(String),
}

/// Words for an effect that is not on the hero, but where something was hit,
/// or that only shows the player something.
const ELSEWHERE: [&str; 61] = [
    "preview", "miss", "impact", "hit", "explode", "explosion", "explodes", "debuff", "target", "enemy", "enemies", "victim", "area", "aoe", "tracer", "projectile", "screen", "indicator", "warning", "status", "npc", "friendly",
    "ally", "allies", "teammate", "team", "destroyed", "destroy", "destruction", "death", "kill", "killed", "bounce", "stuck", "attached", "armed", "skip", "link", "scorch", "ground", "radius", "range", "damage", "stun",
    "stunned", "slow", "silence", "disarm", "burn", "dot", "bleed", "ricochet", "outline", "suppressor", "shred", "amp", "tgt", "icon", "overhead", "tether", "proj",
];
/// The same for things an ability puts somewhere; effects on the hero can be named after those.
const THINGS: [&str; 17] = ["wall", "door", "jar", "skull", "trap", "dome", "rope", "card", "puddle", "grenade", "provided", "dispenser", "sentry", "turret", "grapple", "root", "reload"];
/// Words for the time until an ability does something, for when it does, for
/// as long as it goes on, and for when it is over.
const BEFORE: [&str; 10] = ["precast", "castdelay", "charge", "charging", "chargeup", "windup", "anticipation", "tell", "ready", "glint"];
const AT_ONCE: [&str; 32] = [
    "cast", "casted", "activate", "launch", "shoot", "shot", "fire", "slash", "swing", "attack", "dash", "leap", "jump", "takeoff", "boost", "stomp", "purge", "flash", "swap", "punch", "zap", "shove", "kick", "cone", "spray", "muzzle", "beam", "transform",
    "blink", "start", "dust", "poof",
];
const MEANWHILE: [&str; 28] = [
    "channel", "hover", "trail", "buff", "shield", "self", "glow", "rapidfire", "powerup", "hold", "float", "loop", "active", "form", "invis", "flying", "jetpack", "jetpacking", "rolling", "burrow", "barrier", "armor", "aura", "caster", "laser", "ambient",
    "backblast", "spin",
];
const AFTER: [&str; 4] = ["finish", "end", "ending", "poofout"];
/// What the graphs call fighting by hand, and what the ability for it calls its effects.
const BY_HAND: [(&str, &str); 8] = [
    ("melee_light1", "attack type light"),
    ("melee_light2", "attack type light"),
    ("melee_heavy", "attack type heavy"),
    ("melee_ground_dashing", "attack type heavy"),
    ("melee_air_dashing", "attack type heavy air"),
    ("melee_charging", "hold begin effect"),
    ("parry_active", "parry activate particle"),
    ("parry_successs", "successful parry particle"),
];

/// `m_strAutoCastDelayModifier` as "auto cast delay modifier".
fn words_in(setting: &str) -> Vec<String> {
    let name = setting.strip_prefix("m_").unwrap_or(setting);
    let name = ["str", "sz", "vec", "map", "s", "n"].iter().find_map(|p| name.strip_prefix(p).filter(|rest| rest.starts_with(|c: char| c.is_ascii_uppercase()))).unwrap_or(name);
    name.split('_').flat_map(|part| word(part).split(' ').map(str::to_string).collect::<Vec<_>>()).collect()
}

/// Whether one of these words is among others, also when it was written as two.
fn among(words: &[String], list: &[&str]) -> bool {
    words.iter().any(|w| list.contains(&w.as_str())) || words.windows(2).any(|w| list.contains(&w.concat().as_str()))
}

/// When something with these words in its name is seen.
fn moment_by(words: &[String]) -> Option<When> {
    let all = words.join(" ");
    // What an ability puts on the hero by itself while it is used.
    if all.contains("auto channel") {
        Some(When::Channeling)
    } else if all.contains("auto cast delay") || all.contains("channel start") || among(words, &BEFORE) {
        Some(When::Casting)
    } else if among(words, &AFTER) {
        Some(When::Over)
    } else if among(words, &AT_ONCE) {
        Some(When::Done)
    } else {
        among(words, &MEANWHILE).then_some(When::Channeling)
    }
}

/// When an effect with this way to it is seen; `None`: not on the hero, or it is not known.
fn moment(way: &[&str], state: Option<&str>, path: &str) -> Option<When> {
    let words: Vec<String> = way.iter().flat_map(|w| words_in(w)).collect();
    let file: Vec<String> = path.rsplit('/').next().unwrap_or(path).trim_end_matches(".vpcf").split('_').map(str::to_string).collect();
    if among(&words, &ELSEWHERE) || among(&words, &THINGS) || among(&file, &ELSEWHERE) {
        return None;
    }
    state.map(|state| When::State(state.to_string())).or_else(|| moment_by(&words)).or_else(|| moment_by(&file))
}

/// An ability, and what of it is seen on the hero.
#[derive(Debug, Clone, PartialEq)]
struct Ability {
    group: &'static str,
    /// Its name for the player.
    shown: Option<String>,
    /// What the game's code calls it, and what the player does.
    names: BTreeSet<String>,
    /// What the hero does while it is used.
    actions: Vec<(String, When)>,
    shows: Vec<(When, String)>,
    /// Seconds from its use until it does something.
    delay: f32,
}

impl Ability {
    fn read(group: &'static str, name: &str, node: &Node, shown: Option<String>) -> Ability {
        let mut out = Ability { group, names: BTreeSet::from([name.to_lowercase()]), actions: Vec::new(), shows: Vec::new(), delay: 0.0, shown };
        out.names.extend(out.shown.as_ref().map(|s| s.to_lowercase().replace('\'', "")));
        let source = node.at("m_strAG2SourceName").text();
        if !source.is_empty() {
            out.names.insert(source.to_lowercase());
        }
        for (setting, value) in herosounds::members(node) {
            let Some(what) = setting.strip_prefix("m_strAG2").filter(|_| !value.text().is_empty()) else { continue };
            let when = match what {
                "CastingAction" => When::Casting,
                "ChannelingAction" => When::Channeling,
                "CastCompletedAction" | "PostCastAction" | "SuccessPendingAction" | "HeroActionPostCastSuccess" => When::Done,
                _ => continue,
            };
            out.actions.push((value.text().to_lowercase(), when));
        }
        let delay = node.at("m_mapAbilityProperties").at("AbilityCastDelay").at("m_strValue");
        out.delay = delay.number().map(|v| v as f32).or_else(|| delay.text().trim_end_matches('s').parse().ok()).unwrap_or(0.0);
        out.visit(node, &mut Vec::new(), None);
        out
    }

    /// Looks through all settings for effects.
    fn visit<'a>(&mut self, node: &'a Node, way: &mut Vec<&'a str>, state: Option<&'a str>) {
        match node {
            Node::Text(text) if text.ends_with(".vpcf") => {
                let by_hand = || {
                    let all = way.iter().flat_map(|w| words_in(w)).collect::<Vec<_>>().join(" ");
                    let here = BY_HAND.iter().filter(|(_, name)| all.contains(name)).map(|(_, name)| *name).max_by_key(|name| name.len());
                    here.filter(|_| !all.contains("impact")).map(|name| When::State(name.to_string()))
                };
                if let Some(when) = if self.group == "melee" { by_hand() } else { moment(way, state, text) } {
                    let new = (when, compiled(text));
                    if !self.shows.contains(&new) {
                        self.shows.push(new);
                    }
                }
            }
            Node::Object(members) => {
                let named = Some(node.at("m_AG2HeroState").at("m_strParamName").text()).filter(|s| !s.is_empty());
                if let Some(state) = named {
                    self.actions.push((state.to_lowercase(), When::State(state.to_string())));
                }
                for (name, value) in members {
                    way.push(name);
                    self.visit(value, way, named.or(state));
                    way.pop();
                }
            }
            Node::List(list) => list.iter().for_each(|value| self.visit(value, way, state)),
            _ => {}
        }
    }

    /// What of it the hero does when the game says this.
    fn does(&self, said: &Said) -> Vec<When> {
        match (self.group, said.about.as_str()) {
            ("weapon", "shoot") if !said.is.is_empty() => vec![When::Done],
            ("weapon", _) => Vec::new(),
            ("melee", _) => BY_HAND.iter().filter(|(action, _)| *action == said.is).map(|(_, name)| When::State(name.to_string())).collect(),
            _ => self.actions.iter().filter(|(known, _)| *known == said.is).map(|(_, when)| when.clone()).collect(),
        }
    }
}

/// `flame_dash_casting` without what says how far it is.
fn stem(action: &str) -> &str {
    let mut out = action;
    for end in ["_cast_completed", "_cast_complete", "_completed", "_complete", "_casting", "_channeling", "_channel", "_cast", "_start", "_intro", "_loop", "_end"] {
        out = out.strip_suffix(end).unwrap_or(out);
    }
    out
}

/// A part of the use of an ability; without a moment: any of it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Part {
    /// The number of the ability.
    ability: usize,
    when: Option<When>,
}

impl Going for Part {
    fn with(&self, other: &Part) -> Option<Part> {
        let when = match (&self.when, &other.when) {
            (None, when) | (when, None) => when,
            (Some(a), Some(b)) => (a == b).then_some(&self.when)?,
        };
        (self.ability == other.ability).then(|| Part { ability: self.ability, when: when.clone() })
    }
}

/// What is going on when the game says this of the hero.
fn meant(abilities: &[Ability], said: &Said) -> BTreeSet<Part> {
    let parts = abilities.iter().enumerate().flat_map(|(number, ability)| {
        let source = (ability.group.starts_with("ability") && ability.names.contains(&said.is)).then_some(Part { ability: number, when: None });
        source.into_iter().chain(ability.does(said).into_iter().map(move |when| Part { ability: number, when: Some(when) }))
    });
    parts.collect()
}

/// How far something is by the name of its animation, if that says it.
fn named_moment(clip: &str) -> Option<When> {
    let has = |parts: &[&str]| clip.split('_').any(|w| parts.contains(&w));
    if has(&["end", "outro", "exit", "finish", "complete", "completed", "release", "recover"]) {
        Some(When::Done)
    } else if has(&["loop", "idle", "channel", "channeling", "hold"]) {
        Some(When::Channeling)
    } else {
        has(&["start", "intro", "precast", "begin", "draw", "charge", "charging"]).then_some(When::Casting)
    }
}

fn moment_of(clip: &str) -> When {
    named_moment(clip).unwrap_or(When::Casting)
}

/// What the animations begin with that every hero has.
const COMMON: [&str; 31] = [
    "aim", "corner", "dash", "death", "flinch", "hideout", "holster", "idle", "invis", "item", "jump", "knockdown", "land", "landing", "lift", "loco", "mantle", "melee", "out", "parry", "reload", "respawn", "rope", "run", "shoot", "slide", "throw", "turn",
    "unholster", "wall", "zipline",
];

/// Which ability an animation is for by its name, when the graphs do not tell.
fn part_by_name(abilities: &[Ability], clip: &str) -> Vec<Part> {
    if COMMON.iter().any(|begin| clip.split('_').next() == Some(begin)) {
        return Vec::new();
    }
    // The words of what each ability is called, also two of them written as one.
    let words = |name: &str| -> BTreeSet<String> {
        let all: Vec<&str> = name.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| w.len() > 1 && !["ability", "citadel", "the", "of", "and", "in", "air"].contains(w)).collect();
        all.iter().map(|w| w.to_string()).chain(all.windows(2).map(|w| w.concat())).filter(|w| w.len() > 3).collect()
    };
    let known: Vec<(usize, BTreeSet<String>)> = abilities
        .iter()
        .enumerate()
        .filter(|(_, a)| a.group.starts_with("ability"))
        .map(|(number, a)| (number, a.names.iter().map(String::as_str).chain(a.actions.iter().map(|(action, _)| stem(action))).flat_map(words).collect()))
        .collect();
    let of_clip = words(clip);
    // A word that several of them have is the hero's name, or says nothing.
    let alone = |word: &str| known.iter().filter(|(_, words)| words.contains(word)).count() == 1;
    let mut best: Vec<(usize, usize)> = known.iter().map(|(number, words)| (words.iter().filter(|w| of_clip.contains(*w) && alone(w)).map(String::len).sum(), *number)).filter(|(score, _)| *score > 0).collect();
    best.sort();
    let Some((score, ability)) = best.pop() else { return Vec::new() };
    if best.last().is_some_and(|next| next.0 == score) {
        return Vec::new();
    }
    vec![Part { ability, when: Some(moment_of(clip)) }]
}

/// `models/x/clips/ability_flame_dash.vnmclip_c` as `flame_dash`.
fn name_of(clip: &str) -> &str {
    let name = clip.rsplit('/').next().unwrap_or(clip).trim_end_matches(".vnmclip_c");
    name.strip_prefix("ability_").unwrap_or(name)
}

/// How many words an action and an animation share, but for those that only say how far it is.
fn alike(action: &str, clip: &str) -> usize {
    let words: BTreeSet<&str> = clip.split('_').collect();
    stem(action).split('_').filter(|w| w.len() > 1 && !["cast", "loop", "start", "end", "in", "air"].contains(w) && words.contains(w)).count()
}

/// The hero with this model, by what the game calls it: its former model counts, too.
pub(crate) fn hero_with<'a>(list: &'a Node, model: &str) -> Option<(&'a str, &'a Node)> {
    let wanted = compiled(model);
    let now = crate::heromodels::former(&wanted, list).map(|f| compiled(&f.now));
    herosounds::members(list).iter().find_map(|(name, hero)| {
        let path = compiled(hero.at("m_strModelName").text());
        let same = path.eq_ignore_ascii_case(&wanted) || now.as_deref().is_some_and(|now| path.eq_ignore_ascii_case(now));
        same.then_some((name.strip_prefix("hero_")?, hero))
    })
}

/// What is known about the abilities of a hero and its animations.
struct Doing {
    abilities: Vec<Ability>,
    /// The parts of abilities the animations are for.
    parts: BTreeMap<String, BTreeSet<Part>>,
    /// The animations in the graphs, and whether they start over when they are through.
    again: BTreeMap<String, bool>,
}

impl Doing {
    /// `model`: the file of the hero's model. `None`: it is no hero's.
    fn read(sources: &Sources, words: &Words, model: &str) -> Result<Option<Doing>, String> {
        let open = |name: &str| data(&sources.one(name).ok_or_else(|| format!("{name} was not found in the game"))?).map_err(|e| format!("{name}: {e}"));
        let list = open(HEROES)?;
        let Some((_, hero)) = hero_with(&list, model) else { return Ok(None) };
        let known = open(ABILITIES)?;
        let abilities: Vec<Ability> = abilities(hero).into_iter().filter_map(|(slot, name)| Some(Ability::read(group_of_slot(slot)?, name, known.at(name), words.get(name)))).collect();

        // The graphs stand in the game's present model; a mod's may name old ones.
        let present = compiled(hero.at("m_strModelName").text());
        let bytes = sources.game().one(&present).or_else(|| sources.one(&present));
        let mut told: BTreeMap<String, (Told<Part>, bool)> = BTreeMap::new();
        if let Some(model) = bytes.and_then(|b| Resource::parse(&b).ok()).and_then(|r| kv3::read(&r.block("DATA")?.data).ok()) {
            acts::clips(sources, &model, &|said| meant(&abilities, said), &mut |played, now| match told.get_mut(played.clip) {
                // It can be played for the one or for the other.
                Some((known, again)) => {
                    *known = acts::either(known.take(), now.clone());
                    *again |= played.again;
                }
                None => {
                    told.insert(played.clip.to_string(), (now.clone(), played.again));
                }
            });
        }
        let mut parts: BTreeMap<String, BTreeSet<Part>> = BTreeMap::new();
        for (clip, (known, _)) in &told {
            let Some(known) = known else { continue };
            // "throw" is what a hero does for several of them.
            let Some(ability) = known.first().map(|p| p.ability).filter(|a| known.iter().all(|p| p.ability == *a)) else { continue };
            let name = name_of(clip);
            let mut mine: BTreeSet<Part> = known.iter().map(|p| Part { ability, when: p.when.clone().or_else(|| Some(moment_of(name))) }).collect();
            // The graphs put the parts of one use together: their names tell them apart.
            let moments: Vec<Part> = mine.iter().filter(|p| !matches!(p.when, Some(When::State(_)))).cloned().collect();
            if let (Some(last), Some(named)) = (moments.last(), named_moment(name).map(|when| Part { ability, when: Some(when) })) {
                if moments.len() > 1 || named > *last {
                    mine.retain(|p| !moments.contains(p));
                    mine.insert(named);
                }
            }
            // While something goes on, the hero is often in a state of the same name.
            let state = Some(When::State(name.to_string()));
            if abilities[ability].actions.iter().any(|(_, when)| Some(when) == state.as_ref()) {
                mine.insert(Part { ability, when: state });
            }
            parts.insert(clip.clone(), mine);
        }
        // An animation is often reached in several ways. By their names it can belong more to one
        // state of the hero than to others, and a state more to one animation than to others.
        let names = |part: &Part| -> Vec<&str> { abilities[part.ability].actions.iter().filter(|(_, when)| Some(when) == part.when.as_ref()).map(|(name, _)| name.as_str()).collect() };
        let score = |part: &Part, clip: &str| names(part).into_iter().map(|name| alike(name, name_of(clip))).max().unwrap_or(0);
        let mut most: BTreeMap<Part, usize> = BTreeMap::new();
        for (clip, mine) in &parts {
            for part in mine {
                let best = most.entry(part.clone()).or_default();
                *best = score(part, clip).max(*best);
            }
        }
        for (clip, mine) in &mut parts {
            let best = mine.iter().map(|part| score(part, clip)).max().unwrap_or(0);
            let fits = |part: &Part| score(part, clip) == best && (!matches!(part.when, Some(When::State(_))) || best == most[part]);
            if mine.iter().any(fits) {
                mine.retain(fits);
            }
        }
        // What starts over again while an ability is used is what the hero does as long as it goes on.
        for ability in 0..abilities.len() {
            let of = |when: When| Part { ability, when: Some(when) };
            if parts.values().any(|p| p.contains(&of(When::Channeling))) {
                continue;
            }
            for (clip, mine) in &mut parts {
                if told[clip].1 && mine.remove(&of(When::Casting)) {
                    mine.insert(of(When::Channeling));
                }
            }
        }
        let again = told.into_iter().map(|(clip, (_, again))| (clip, again)).collect();
        Ok(Some(Doing { abilities, parts, again }))
    }

    fn ability_of(&self, clip: &str) -> Option<&Ability> {
        let part = self.parts.get(clip).and_then(|parts| parts.first().cloned()).or_else(|| part_by_name(&self.abilities, name_of(clip)).pop())?;
        self.abilities.get(part.ability)
    }

    /// Whether an animation is one the hero stays in for a while.
    fn goes_on(&self, clip: &str) -> bool {
        self.again.get(clip).copied().unwrap_or_else(|| moment_of(name_of(clip)) == When::Channeling)
    }

    /// The effects of abilities that go with an animation of this length,
    /// and after how many seconds each begins.
    fn shown_with(&self, clip: &str, seconds: f32) -> Vec<(String, f32)> {
        let parts: Vec<Part> = match self.parts.get(clip) {
            Some(parts) => parts.iter().cloned().collect(),
            None => part_by_name(&self.abilities, name_of(clip)),
        };
        let mut out: Vec<(String, f32)> = Vec::new();
        for part in parts {
            let ability = &self.abilities[part.ability];
            let Some(now) = part.when else { continue };
            // Whether other animations of the ability show another part of its use.
            let other = |which: &dyn Fn(&When) -> bool| self.parts.iter().any(|(other, parts)| other != clip && parts.iter().any(|p| p.ability == part.ability && p.when.as_ref().is_some_and(which)));
            let (channels, does, stays) = (other(&|w| *w == When::Channeling), other(&|w| *w == When::Done), other(&|w| matches!(w, When::State(_))));
            let late = seconds * 0.7;
            // What of it is seen in this animation, and from when on.
            let seen: Vec<(When, f32)> = match &now {
                When::Casting if channels || does || stays => vec![(When::Casting, 0.0)],
                When::Casting => vec![(When::Casting, 0.0), (When::Done, ability.delay), (When::Channeling, ability.delay), (When::Over, late)],
                When::Channeling if does => vec![(When::Done, 0.0), (When::Channeling, 0.0)],
                When::Channeling => vec![(When::Done, 0.0), (When::Channeling, 0.0), (When::Over, late)],
                When::Done if channels => vec![(When::Over, 0.0)],
                When::Done => vec![(When::Done, 0.0), (When::Channeling, 0.0), (When::Over, late)],
                When::State(_) if channels || does || ability.group == "melee" => vec![(now.clone(), 0.0)],
                When::State(_) => vec![(now.clone(), 0.0), (When::Done, 0.0), (When::Channeling, 0.0), (When::Over, late)],
                When::Over => Vec::new(),
            };
            // What belongs to a state no animation is for goes on meanwhile.
            let stateless = |when: &When| matches!(when, When::State(_)) && *when != now && !other(&|w| w == when);
            for (when, start) in seen {
                for (_, path) in ability.shows.iter().filter(|(w, _)| *w == when || when == When::Channeling && stateless(w)) {
                    if !out.iter().any(|(known, _)| known == path) {
                        out.push((path.clone(), start.min(late)));
                    }
                }
            }
        }
        out
    }
}

/// An effect of a hero to choose from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Choice {
    pub path: String,
    pub name: String,
    /// A mod changes it, or something it is made of.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub own: bool,
}

/// Those of one ability, or of the weapon.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Choices {
    pub name: String,
    pub effects: Vec<Choice>,
}

/// What each of these files is made of, and the files in them.
fn made_of(game: &Sources, files: impl IntoIterator<Item = (String, Vec<u8>)>) -> BTreeMap<String, Vec<String>> {
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut next: Vec<(String, Vec<u8>)> = files.into_iter().collect();
    while !next.is_empty() {
        let mut asked: BTreeSet<String> = BTreeSet::new();
        for (path, bytes) in next {
            let uses: Vec<String> = references(&bytes).iter().map(|r| compiled(r)).collect();
            asked.extend(uses.iter().filter(|r| r.ends_with(".vpcf_c") || r.ends_with(".vmat_c")).cloned());
            out.insert(path, uses);
        }
        asked.retain(|path| !out.contains_key(path));
        next = if asked.is_empty() { Vec::new() } else { game.get(&asked).into_iter().map(|(path, (_, bytes))| (path, bytes)).collect() };
        // What is not there is not asked for again.
        out.extend(asked.into_iter().map(|path| (path, Vec::new())));
    }
    out
}

/// Whether one of these files is the effect, or something it shows or starts.
fn takes_part(uses: &BTreeMap<String, Vec<String>>, files: &BTreeSet<String>, path: &str) -> bool {
    let mut seen: BTreeSet<&str> = BTreeSet::from([path]);
    let mut next = vec![path];
    while let Some(path) = next.pop() {
        if files.contains(path) {
            return true;
        }
        next.extend(uses.get(path).into_iter().flatten().map(String::as_str).filter(|used| seen.insert(used)));
    }
    false
}

/// Where the preview of a hero looks things up.
#[derive(Debug, Clone)]
pub struct Shelf {
    /// What the model is shown from, the first `own` of them from mods.
    pub sources: Sources,
    pub own: usize,
    pub game: Sources,
    /// The game's folder of texts.
    pub words: PathBuf,
    pub heroes: HeroTable,
}

/// All effects the hero with this model can be shown with, ability by
/// ability; those a mod changes come first. None for a model of no hero.
pub fn choices(shelf: &Shelf, model: &str) -> Result<Vec<Choices>, String> {
    let begun = std::time::Instant::now();
    let list = preview::hero_list(&shelf.game)?;
    let Some((code, _)) = hero_with(&list, model) else { return Ok(Vec::new()) };
    let mods = Sources { archives: shelf.sources.archives.iter().take(shelf.own).cloned().collect() };
    let changed = mods.names(|folder, _| ["particles", "materials", "models"].contains(&folder.split('/').next().unwrap_or(folder)));
    let groups = Place { game: shelf.game.clone(), words: shelf.words.clone(), heroes: shelf.heroes.clone(), code: code.to_string() }.tops()?;
    let uses = if changed.is_empty() { BTreeMap::new() } else { made_of(&shelf.game, groups.iter().flat_map(|g| &g.effects).map(|top| (top.path.clone(), top.bytes.clone()))) };
    let out: Vec<Choices> = groups
        .into_iter()
        .map(|group| {
            let mut effects: Vec<Choice> = group.effects.into_iter().map(|top| Choice { own: takes_part(&uses, &changed, &top.path), path: top.path, name: top.name }).collect();
            effects.sort_by_key(|e| !e.own);
            Choices { name: group.name, effects }
        })
        .collect();
    let all = || out.iter().flat_map(|g| &g.effects);
    log::info!("effects: {} of {code} to choose from, {} of them changed by a mod, found in {} ms", all().count(), all().filter(|e| e.own).count(), begun.elapsed().as_millis());
    Ok(out)
}

/// Tells for the animations of a hero which ability they belong to.
pub fn name_moves(shelf: &Shelf, model: &str, moves: &mut [Move]) {
    let words = Words::names(&shelf.words);
    let doing = match Doing::read(&shelf.sources, &words, model) {
        Ok(Some(doing)) => doing,
        Ok(None) => return,
        Err(e) => return log::warn!("preview: the abilities of the hero with {model} were not read: {e}"),
    };
    for one in moves {
        one.ability = doing.ability_of(&one.path).filter(|a| a.group.starts_with("ability")).and_then(|a| a.shown.clone());
    }
}

/// Adds the heroes whose effects a mod changes to the models there is
/// something to see of. It changes nothing on their models themselves.
pub fn add_heroes(models: &mut Vec<Shown>, units: &[Unit], game: &Sources, heroes: &HeroTable) {
    let by_unit: Vec<(usize, BTreeSet<String>)> = units.iter().map(|unit| (unit.number, unit.files.iter().filter(|f| f.ends_with(".vpcf_c")).cloned().collect::<BTreeSet<String>>())).filter(|(_, files)| !files.is_empty()).collect();
    if by_unit.is_empty() {
        return;
    }
    let open = |name: &str| data(&game.one(name).ok_or_else(|| format!("{name} was not found in the game"))?).map_err(|e| format!("{name}: {e}"));
    let (list, known) = match (open(HEROES), open(ABILITIES)) {
        (Ok(list), Ok(known)) => (list, known),
        (Err(e), _) | (_, Err(e)) => return log::warn!("preview: the heroes a mod's effects belong to were not found: {e}"),
    };
    for (number, files) in by_unit {
        for code in herofx::heroes_with(&list, &known, heroes, &files) {
            let Some(path) = crate::heromodels::model_of(&list, &code) else { continue };
            let shown = match models.iter().position(|m| m.path == path) {
                Some(at) => &mut models[at],
                None => {
                    let name = path.rsplit('/').next().unwrap_or(&path).trim_end_matches(".vmdl").to_string();
                    models.push(Shown { path, name, units: Vec::new(), own: false, in_game: true, hero: true, size: 0, effects_only: true });
                    models.last_mut().unwrap()
                }
            };
            if !shown.units.contains(&number) {
                shown.units.push(number);
                shown.units.sort_unstable();
            }
        }
    }
}

/// The effects an animation starts itself.
fn started_by(clip: &Node, seconds: f32) -> Vec<Named> {
    let mut out = Vec::new();
    for event in clip.at("m_events").list() {
        let share = event.at("m_flStartTime").at("m_flValue").number().unwrap_or(0.0) as f32;
        let start = (share * seconds).clamp(0.0, seconds.max(0.0));
        let text = |node: &Node, name: &str| node.at(name).text().to_string();
        let old = event.at("m_KV");
        let named = match (event.at("_class").text(), event.at("m_type").text(), event.at("m_animEventClassName").text()) {
            ("CNmParticleEvent", "Create", _) => Named::hung(&text(event, "m_hParticleSystem"), &[(text(event, "m_attachmentPoint0"), text(event, "m_attachmentType0")), (text(event, "m_attachmentPoint1"), text(event, "m_attachmentType1"))]),
            ("CNmParticleEvent", "Create_CFG", _) => Named::set_up(&text(event, "m_hParticleSystem"), &text(event, "m_config")),
            ("CNmLegacyEvent", _, "AE_CL_CREATE_PARTICLE_EFFECT") => Named::hung(&text(old, "name"), &[(text(old, "attachment_point"), text(old, "attachment_type")), (text(old, "attachment_point_cp1"), text(old, "attachment_type_cp1"))]),
            ("CNmLegacyEvent", _, "AE_CL_CREATE_PARTICLE_EFFECT_CFG") => Named::set_up(&text(old, "name"), &text(old, "config")),
            _ => continue,
        };
        if named.path.ends_with(".vpcf") {
            out.push(named.with_round(start, true));
        }
    }
    out
}

/// The effects that go with an animation: those it starts itself, and those
/// of the ability it is for.
pub fn with_move(shelf: &Shelf, model: &str, clip: &str) -> Result<Vec<Named>, String> {
    let sources = &shelf.sources;
    let path = compiled(clip);
    let bytes = sources.one(&path).ok_or_else(|| format!("{path} is not there"))?;
    let resource = Resource::parse(&bytes)?;
    let values = kv3::read(&resource.block("DATA").ok_or("the animation has no DATA block")?.data)?;
    let seconds = values.at("m_flDuration").number().unwrap_or(0.0) as f32;
    let mut out = started_by(&values, seconds);
    match Doing::read(sources, &Words::names(&shelf.words), model) {
        Ok(Some(doing)) => {
            for (effect, start) in doing.shown_with(&path, seconds) {
                if !out.iter().any(|n| compiled(&n.path) == effect) {
                    out.push(Named::set_up(&effect, "").with_round(start, !doing.goes_on(&path)));
                }
            }
        }
        Ok(None) => {}
        Err(e) => log::warn!("effects: the abilities of the hero with {model} were not read: {e}"),
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::acts::testing::{asks, graph, node, state};
    use crate::kv3::testing::{encode, T};
    use crate::preview::testing::file;
    use crate::preview::Archive;
    use crate::resource::ResourceBlock;
    use crate::vpk;

    const MODEL: &str = "models/heroes_wip/imp/imp.vmdl";

    fn values(references: &[&str], value: T) -> Vec<u8> {
        file(references, vec![ResourceBlock { kind: *b"DATA", data: encode(&value) }])
    }

    fn named(name: &'static str, value: &'static str) -> (&'static str, T<'static>) {
        (name, T::S(value))
    }

    /// A hero who dashes while it holds a shield, throws a jar, and shoots.
    fn heroes() -> T<'static> {
        let slots = T::Obj(vec![named("ESlot_Signature_1", "ability_imp_dash"), named("ESlot_Signature_2", "ability_imp_jar"), named("ESlot_Weapon_Primary", "imp_gun"), named("ESlot_Weapon_Melee", "imp_fists")]);
        T::Obj(vec![("hero_imp", T::Obj(vec![named("m_strModelName", MODEL), ("m_mapBoundAbilities", slots)])), ("hero_other", T::Obj(vec![named("m_strModelName", "models/other.vmdl")]))])
    }

    fn abilities_of_imp() -> T<'static> {
        let state = |name: &'static str| ("m_AG2HeroState", T::Obj(vec![named("m_strParamName", name)]));
        T::Obj(vec![
            (
                "ability_imp_dash",
                T::Obj(vec![
                    named("m_strAG2CastingAction", "Imp_Rush_casting"),
                    named("m_strAG2CastCompletedAction", "imp_rush_completed"),
                    ("m_mapAbilityProperties", T::Obj(vec![("AbilityCastDelay", T::Obj(vec![named("m_strValue", "0.25s")]))])),
                    ("m_AutoCastDelayModifier", T::Obj(vec![named("m_strParticleEffect", "particles/abilities/imp/imp_rush_glow.vpcf")])),
                    ("m_RushModifier", T::Obj(vec![named("m_strParticleEffect", "particles/abilities/imp/imp_rush_fire.vpcf"), state("imp_rush")])),
                    // A state no animation is for.
                    ("m_LateModifier", T::Obj(vec![named("m_strParticleEffect", "particles/abilities/imp/imp_rush_late.vpcf"), state("imp_late")])),
                    named("m_CastParticle", "particles/abilities/imp/imp_rush_cast.vpcf"),
                    named("m_FinishParticle", "particles/abilities/imp/imp_rush_out.vpcf"),
                    // Where something was hit, for the one who was hit, and before anything happens.
                    named("m_ImpactParticle", "particles/abilities/imp/imp_rush_crack.vpcf"),
                    ("m_SlowModifier", T::Obj(vec![named("m_strParticleEffect", "particles/abilities/imp/imp_mud.vpcf")])),
                    named("m_CastParticleTwo", "particles/abilities/imp/imp_rush_preview.vpcf"),
                    // Nothing says when.
                    named("m_strOddParticle", "particles/abilities/imp/imp_odd.vpcf"),
                ]),
            ),
            ("ability_imp_jar", T::Obj(vec![named("m_strAG2CastingAction", "throw"), named("m_LaunchParticle", "particles/abilities/imp/imp_jar_toss.vpcf"), ("m_mapAbilityProperties", T::Obj(vec![("AbilityCastDelay", T::Obj(vec![("m_strValue", T::F(0.5))]))]))])),
            ("imp_gun", T::Obj(vec![("m_WeaponInfo", T::Obj(vec![named("m_szMuzzleFlashEffectName", "particles/weapon_fx/imp/imp_muzzle_flash.vpcf"), named("m_szBulletTravelTracerParticle", "particles/weapon_fx/imp/imp_tracer.vpcf")]))])),
            (
                "imp_fists",
                T::Obj(vec![
                    named("m_HoldBeginEffect", "particles/abilities/melee/charge.vpcf"),
                    ("m_mapAttacks", T::Obj(vec![("EAttackType_Light", T::Obj(vec![named("m_MeleeSwingParticle", "particles/abilities/melee/quick.vpcf"), named("m_MeleeImpactParticle", "particles/abilities/melee/thud.vpcf")])), ("EAttackType_HeavyAir", T::Obj(vec![named("m_MeleeSwingParticle", "particles/abilities/melee/swoop.vpcf")]))])),
                ]),
            ),
        ])
    }

    fn event(start: f32, mut rest: Vec<(&'static str, T<'static>)>) -> T<'static> {
        rest.push(("m_flStartTime", T::Obj(vec![("m_flValue", T::F(start))])));
        T::Obj(rest)
    }

    /// The names of the animations in the graph, by the numbers their nodes ask for.
    const CLIPS: [&str; 9] = ["stand", "rush_windup", "rush", "rush_stop", "toss_quickly", "shoot_idle", "melee_quick_1", "melee_dash", "emote"];

    /// The game with this hero: what it does is asked for in one graph.
    fn game(dir: &std::path::Path) -> Sources {
        let clip_path = |name: &str| format!("models/heroes_wip/imp/clips/{name}.vnmclip");
        // One state for each animation; from standing to all of them, and back when something else is asked for.
        let questions = ["hero_action", "hero_state", "base_action", "shoot"];
        let asked: [(i32, &str); 8] = [(0, "imp_rush_casting"), (1, "imp_rush"), (0, "imp_rush_completed"), (0, "throw"), (3, "shoot_first"), (2, "melee_light1"), (2, "melee_air_dashing"), (1, "emote")];
        let count = CLIPS.len() as i32;
        let to: Vec<(i32, i32)> = (1..count).map(|i| (i, 1 + 2 * count + i - 1)).collect();
        let states = (0..count).map(|i| state(1 + i, -1, if i == 0 { &to } else { &[] })).collect();
        let mut nodes = vec![node("CNmStateMachineNode", vec![("m_nDefaultStateIndex", T::I(0)), ("m_stateDefinitions", T::List(states))])];
        nodes.extend((0..count).map(|i| node("CNmStateNode", vec![("m_nChildNodeIdx", T::I(1 + count + i))])));
        nodes.extend((0..count).map(|i| node("CNmClipNode", vec![("m_nDataSlotIdx", T::I(i)), ("m_bAllowLooping", T::I(i32::from(CLIPS[i as usize] == "rush")))])));
        nodes.extend(asked.iter().map(|(about, id)| asks(*about, "Matches", &[Box::leak(id.to_string().into_boxed_str())])));
        let plays: Vec<&'static str> = CLIPS.iter().map(|c| &*Box::leak(clip_path(c).into_boxed_str())).collect();
        let clip = |events: Vec<T<'static>>| values(&[], T::Obj(vec![("m_flDuration", T::F(2.0)), ("m_events", T::List(events))]));
        let sparks = || {
            clip(vec![
                event(0.25, vec![named("_class", "CNmParticleEvent"), named("m_type", "Create"), named("m_hParticleSystem", "particles/abilities/imp/imp_step.vpcf"), named("m_attachmentPoint0", "foot"), named("m_attachmentType0", "PATTACH_POINT"), named("m_attachmentPoint1", ""), named("m_attachmentType1", "PATTACH_INVALID")]),
                event(0.5, vec![named("_class", "CNmLegacyEvent"), named("m_animEventClassName", "AE_CL_CREATE_PARTICLE_EFFECT_CFG"), ("m_KV", T::Obj(vec![named("name", "particles/abilities/imp/imp_puff.vpcf"), named("config", "anim")]))]),
                event(0.5, vec![named("_class", "CNmTaggedSoundEvent")]),
            ])
        };
        let mut files = vec![
            (HEROES.to_string(), values(&[], heroes())),
            (ABILITIES.to_string(), values(&[], abilities_of_imp())),
            (compiled(MODEL), values(&[], T::Obj(vec![("m_animGraph2Refs", T::List(vec![T::Obj(vec![named("m_hGraph", "g/imp.vnmgraph")])]))]))),
            ("g/imp.vnmgraph_c".to_string(), graph(&questions, &plays, 0, nodes)),
        ];
        files.extend(CLIPS.iter().chain(&["ability_imp_rush_flip", "dash_ground"]).map(|name| (compiled(&clip_path(name)), if *name == "rush_windup" { sparks() } else { clip(vec![]) })));
        let pak = dir.join("pak01_dir.vpk");
        vpk::write_vpk(&pak, &files).unwrap();
        Sources { archives: vec![Archive::of_game(pak)] }
    }

    #[test]
    fn an_animation_comes_with_the_effects_of_its_ability() {
        let dir = tempfile::tempdir().unwrap();
        let sources = game(dir.path());
        let shelf = Shelf { sources: sources.clone(), own: 0, game: sources, words: dir.path().into(), heroes: HeroTable::builtin() };
        let with = |name: &str| -> Vec<String> {
            let named = with_move(&shelf, MODEL, &format!("models/heroes_wip/imp/clips/{name}.vnmclip")).unwrap();
            named.iter().map(|n| format!("{} {:.2}{}", n.path.rsplit('/').next().unwrap().split('.').next().unwrap(), n.starts_at(), if n.again() { " again" } else { "" })).collect()
        };
        assert!(with("stand").is_empty() && with("emote").is_empty());
        // What the animation says itself, and what is seen before the ability does something.
        assert_eq!(with("rush_windup"), ["imp_step 0.50 again", "imp_puff 1.00 again", "imp_rush_glow 0.00 again"]);
        assert_eq!(with("rush"), ["imp_rush_fire 0.00"], "it goes on, so its effect does not begin anew");
        assert_eq!(with("rush_stop"), ["imp_rush_cast 0.00 again", "imp_rush_late 0.00 again", "imp_rush_out 1.40 again"]);
        assert_eq!(with("toss_quickly"), ["imp_jar_toss 0.50 again"], "nothing else is played for it, so it is thrown after a moment");
        assert_eq!(with("shoot_idle"), ["imp_muzzle_flash 0.00 again"]);
        assert_eq!(with("melee_quick_1"), ["quick 0.00 again"]);
        assert_eq!(with("melee_dash"), ["swoop 0.00 again"]);
        // Not in the graphs: by its name. What every hero has is not taken for an ability.
        assert_eq!(with("ability_imp_rush_flip"), ["imp_rush_glow 0.00 again"]);
        assert!(with("dash_ground").is_empty());
        // Another model has no abilities.
        assert_eq!(with_move(&shelf, "models/lamp.vmdl", "models/heroes_wip/imp/clips/rush_windup.vnmclip").unwrap().len(), 2);
        assert!(with_move(&shelf, MODEL, "models/lost.vnmclip").is_err());

        // An old skin names graphs that are gone: those of the game count. Behind
        // the game's archive is the one its engine comes with.
        let write = |name: &str, files: &[(String, Vec<u8>)]| {
            let path = dir.path().join(name);
            vpk::write_vpk(&path, files).unwrap();
            path
        };
        let skin = Archive::at(write("skin_dir.vpk", &[(compiled(MODEL), values(&[], T::Obj(vec![("m_animGraph2Refs", T::List(vec![T::Obj(vec![named("m_hGraph", "g/gone.vnmgraph")])]))])))]));
        let engine = Archive::of_game(write("core_dir.vpk", &[("materials/default.vmat_c".into(), b"grey".to_vec())]));
        let with_skin = Shelf { sources: Sources { archives: [vec![skin], shelf.game.archives.clone(), vec![engine]].concat() }, own: 1, ..shelf.clone() };
        let shown = with_move(&with_skin, MODEL, "models/heroes_wip/imp/clips/toss_quickly.vnmclip").unwrap();
        assert_eq!(shown.len(), 1, "the effect of its ability goes with it");
    }

    #[test]
    fn animations_are_named_after_their_abilities() {
        let dir = tempfile::tempdir().unwrap();
        let sources = game(dir.path());
        let folder = dir.path().join("citadel_heroes");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("citadel_heroes_english.txt"), "\u{feff}\"lang\"\n{\n\"Tokens\"\n{\n\"ability_imp_dash\" \"Imp's Rush\"\n}\n}\n").unwrap();
        let shelf = Shelf { sources: sources.clone(), own: 0, game: sources, words: dir.path().into(), heroes: HeroTable::builtin() };
        let mut moves: Vec<Move> = ["stand", "rush", "toss_quickly", "shoot_idle"].iter().map(|n| Move { path: format!("models/heroes_wip/imp/clips/{n}.vnmclip_c"), name: n.to_string(), ability: None }).collect();
        name_moves(&shelf, MODEL, &mut moves);
        let names: Vec<Option<&str>> = moves.iter().map(|m| m.ability.as_deref()).collect();
        assert_eq!(names, [None, Some("Imp's Rush"), None, None], "one without a name for the player stays as it is");
    }

    #[test]
    fn what_a_mod_changes_comes_first_and_brings_its_hero() {
        let dir = tempfile::tempdir().unwrap();
        let write = |name: &str, files: &[(String, Vec<u8>)]| {
            let path = dir.path().join(name);
            vpk::write_vpk(&path, files).unwrap();
            Archive::at(path)
        };
        let game = Sources { archives: vec![write("pak01_dir.vpk", &herofx::tests::game())] };
        let haze = "models/heroes_staging/haze/haze.vmdl";
        // The mod paints a picture that a material of the tracer shows, and has an effect of its own.
        let skin = write("mod_dir.vpk", &[("materials/particle/abilities/haze/haze_tracer_vmat_g_tcolor_1.vtex_c".to_string(), b"x".to_vec()), ("particles/abilities/haze/haze_dagger_hit_flash.vpcf_c".to_string(), b"x".to_vec())]);
        let sources = Sources { archives: [vec![skin.clone()], game.archives.clone()].concat() };
        let shelf = Shelf { sources, own: 1, game: game.clone(), words: dir.path().into(), heroes: HeroTable::builtin() };
        let told = |shelf: &Shelf| -> Vec<String> { choices(shelf, haze).unwrap().iter().map(|g| format!("{}: {}", g.name, g.effects.iter().map(|e| format!("{}{}", e.name, if e.own { "!" } else { "" })).collect::<Vec<_>>().join(", "))).collect() };
        // One starts the flash, so that is not offered by itself.
        assert_eq!(told(&shelf), ["Ability 1: Hit!, Fly, Timer", "Weapon: Tracer!", "Other: Broken, Old"]);
        assert_eq!(told(&Shelf { sources: game.clone(), own: 0, ..shelf.clone() }), ["Ability 1: Fly, Hit, Timer", "Weapon: Tracer", "Other: Broken, Old"]);
        assert!(choices(&shelf, "models/lamp.vmdl").unwrap().is_empty());

        let unit = |number: usize, files: &[&str]| Unit { number, archive: skin.clone(), files: files.iter().map(|f| f.to_string()).collect() };
        let units = [unit(0, &["particles/abilities/haze/haze_dagger_hit.vpcf_c"]), unit(1, &["particles/abilities/haze/new.vpcf_c", "particles/ui/menu.vpcf_c"]), unit(2, &["models/lamp.vmdl_c"])];
        let mut models = Vec::new();
        add_heroes(&mut models, &units, &game, &HeroTable::builtin());
        assert!(models.iter().all(|m: &Shown| m.effects_only && m.hero && m.in_game && !m.own));
        let of: Vec<(&str, &[usize])> = models.iter().map(|m| (m.path.as_str(), m.units.as_slice())).collect();
        // Haze and Shiv both use the first; the folder is Haze's.
        assert_eq!(of, [(haze, &[0, 1][..]), ("models/heroes_staging/shiv/shiv.vmdl", &[0][..])]);
        // A model that is listed already stays what it is.
        let mut models = vec![Shown { path: haze.into(), name: "haze".into(), units: vec![2], own: true, in_game: true, hero: true, size: 5, effects_only: false }];
        add_heroes(&mut models, &units[..1], &game, &HeroTable::builtin());
        assert!(models[0].units == [0, 2] && !models[0].effects_only && models.len() == 2);
        add_heroes(&mut models, &units[2..], &game, &HeroTable::builtin());
        assert_eq!(models.len(), 2, "nothing is looked up for a mod without effects");
    }
}
