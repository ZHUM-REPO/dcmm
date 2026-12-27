//! The sounds of a hero, sorted the way a player looks for them: by
//! ability, weapon, steps and voice lines. The game itself says which they
//! are: an ability names the events it is heard with, an event names the
//! files of which it plays one, and the events of a hero stand together in
//! one script.

use crate::heroes::HeroTable;
use crate::kv3::{self, Node};
use crate::preview::{compiled, Sources};
use crate::resource::Resource;
use crate::sounds::{self, Own, Put, Sound};
use crate::{langfile, vpk};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

pub(crate) const HEROES: &str = "scripts/heroes.vdata_c";
pub(crate) const ABILITIES: &str = "scripts/abilities.vdata_c";
const VOICES: &str = "sounds/vo/";
/// What stands where an event is to be heard by nobody.
const NOTHING: &str = "sounds/common/null.vsnd_c";
const STEPS: [&str; 2] = ["sounds/player/footsteps/", "sounds/player/movement/"];
/// Where files are used that belong to no hero.
const ITEMS: &str = "items";
const THE_GAME: &str = "the game itself";
const HERO_SCRIPTS: &str = "soundevents/hero/";

/// Something that is heard in the game.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Event {
    pub name: String,
    /// What a voice says, as the game writes it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// The longest of its sounds.
    pub seconds: f64,
    /// Its sounds; the game plays one of them each time. What it plays
    /// together with them is an event of its own here.
    pub files: Vec<String>,
    /// Where else these are heard: other heroes, or the game itself.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub also: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Group {
    /// `ability1` to `ability4`, `weapon`, `melee`, `steps`, `voice` and
    /// what else there is of voices (`ping`, `emote`), `other`.
    pub id: String,
    pub name: String,
    pub events: Vec<Event>,
}

/// The game's English names of abilities, and the text of its voice lines.
#[derive(Debug, Clone, Default)]
pub struct Words(HashMap<String, String>);

impl Words {
    /// `folder`: the game's `citadel/resource/localization`. What is not
    /// there is not known; the sounds are found without it.
    pub fn read(folder: &Path) -> Words {
        Words::of(folder, &["citadel_heroes", "citadel_generated_vo"])
    }

    /// Only the names of abilities; the voice lines take a while to read.
    pub fn names(folder: &Path) -> Words {
        Words::of(folder, &["citadel_heroes"])
    }

    fn of(folder: &Path, groups: &[&str]) -> Words {
        let mut words = HashMap::new();
        for group in groups {
            let path = folder.join(group).join(format!("{group}_english.txt"));
            let read = std::fs::read(&path).map_err(|e| e.to_string()).and_then(|bytes| langfile::parse(&bytes));
            match read {
                Ok(file) => words.extend(file.tokens.into_iter().map(|t| (t.key.to_lowercase(), t.raw_value.trim_matches('"').replace("\\\"", "\"").replace("\\n", " ")))),
                Err(e) => log::warn!("sounds: {} could not be read: {e}", path.display()),
            }
        }
        Words(words)
    }

    pub(crate) fn get(&self, key: &str) -> Option<String> {
        self.0.get(&key.to_lowercase()).filter(|t| !t.trim().is_empty()).cloned()
    }
}

/// One layer of an event: of these files the game plays one each time.
#[derive(Clone)]
struct Scripted {
    name: String,
    /// Which layer it is; empty for the main one.
    layer: String,
    seconds: f64,
    files: Vec<String>,
}

pub(crate) fn data(bytes: &[u8]) -> Result<Node, String> {
    kv3::read(&Resource::parse(bytes)?.block("DATA").ok_or("it has no DATA block")?.data)
}

/// Every text in a value, however deep.
pub(crate) fn texts<'a>(node: &'a Node, out: &mut Vec<&'a str>) {
    match node {
        Node::Text(text) => out.push(text),
        Node::List(items) => items.iter().for_each(|n| texts(n, out)),
        Node::Object(members) => members.iter().for_each(|(_, n)| texts(n, out)),
        _ => {}
    }
}

pub(crate) fn members(node: &Node) -> &[(String, Node)] {
    match node {
        Node::Object(members) => members,
        _ => &[],
    }
}

/// What the game calls a list of files says which layer of an event it is:
/// `vsnd_files_tail` is what follows a shot, `track_2.track_vsnd_files` is
/// heard together with the main sound.
fn layer(list: &str) -> String {
    match list.strip_prefix("vsnd_files") {
        Some(more) => more.trim_start_matches('_').replace('_', " "),
        None => list.split('.').next().unwrap_or(list).replace("track_", "layer "),
    }
}

/// The events of a script that name sounds of their own, layer by layer.
fn events(script: &Node) -> Vec<Scripted> {
    let mut out: Vec<Scripted> = Vec::new();
    for (name, event) in members(script) {
        let from = out.len();
        for (list, value) in members(event) {
            let mut found = Vec::new();
            texts(value, &mut found);
            let mut files: Vec<String> = Vec::new();
            for file in found.into_iter().filter(|t| t.ends_with(".vsnd")).map(compiled) {
                if file != NOTHING && !files.contains(&file) {
                    files.push(file);
                }
            }
            // Indoors a shot often ends like outdoors.
            if !files.is_empty() && out[from..].iter().all(|e| e.files != files) {
                out.push(Scripted { name: name.clone(), layer: layer(list), seconds: event.at("vsnd_duration").number().unwrap_or(0.0), files });
            }
        }
    }
    out
}

/// The names in heroes.vdata of the abilities a hero has in its slots.
pub(crate) fn abilities(hero: &Node) -> Vec<(&str, &str)> {
    members(hero.at("m_mapBoundAbilities")).iter().map(|(slot, name)| (slot.as_str(), name.text())).filter(|(_, name)| !name.is_empty()).collect()
}

/// Which group an ability's events go to; the slots every hero has the same
/// in (jumping, climbing) have none.
pub(crate) fn group_of_slot(slot: &str) -> Option<&'static str> {
    Some(match slot {
        "ESlot_Signature_1" => "ability1",
        "ESlot_Signature_2" => "ability2",
        "ESlot_Signature_3" => "ability3",
        "ESlot_Signature_4" => "ability4",
        "ESlot_Weapon_Primary" => "weapon",
        "ESlot_Weapon_Melee" => "melee",
        _ => return None,
    })
}

/// `Nurse.Leeches.Cast.Delay`: the words it is made of.
fn parts(name: &str) -> Vec<&str> {
    name.split('.').filter(|p| !p.is_empty()).collect()
}

/// Two words that tell what an event is about: `nurse.leeches`.
fn about(name: &str) -> Option<String> {
    let parts = parts(name);
    (parts.len() > 2).then(|| parts[..2].join(".").to_lowercase())
}

/// `BulletWhizby` is "bullet whizby".
pub(crate) fn word(part: &str) -> String {
    match part.to_ascii_lowercase().as_str() {
        "lp" => "loop".into(),
        "wpn" => "weapon".into(),
        "proj" => "projectile".into(),
        "npc" => "NPC".into(),
        "vo" => "voice".into(),
        "debuff" => "debuff".into(),
        _ => {
            let mut out = String::new();
            let mut small = false;
            for c in part.chars() {
                if c.is_uppercase() && small {
                    out.push(' ');
                }
                small = c.is_lowercase();
                out.extend(c.to_lowercase());
            }
            out
        }
    }
}

pub(crate) fn sentence(words: impl Iterator<Item = String>) -> String {
    let text = words.collect::<Vec<_>>().join(" ");
    let mut letters = text.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}

/// Names for the events of a group, without what they all begin with. Those
/// of other scripts (`Mods.Armor.VeilWalker.Proc`) keep their whole name.
fn name_events(events: Vec<Scripted>, also: &impl Fn(&[String]) -> Vec<String>) -> Vec<Event> {
    let begins = |e: &Scripted| parts(&e.name).first().map(|p| p.to_lowercase()).unwrap_or_default();
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    events.iter().for_each(|e| *counts.entry(begins(e)).or_default() += 1);
    let most = counts.into_iter().max_by_key(|(_, n)| *n).map(|(name, _)| name).unwrap_or_default();
    let ours: Vec<Vec<&str>> = events.iter().filter(|e| begins(e) == most).map(|e| parts(&e.name)).collect();
    let skip = (0..4).take_while(|n| ours.iter().all(|e| e.len() > n + 1 && e[*n].eq_ignore_ascii_case(ours[0][*n]))).count();
    let mut out: Vec<Event> = events
        .iter()
        .map(|e| {
            let skip = if begins(e) == most { skip } else { 0 };
            let name = sentence(parts(&e.name)[skip..].iter().map(|p| word(p)));
            let name = if e.layer.is_empty() { name } else { format!("{name}, {}", e.layer) };
            Event { name, text: None, seconds: e.seconds, also: also(&e.files), files: e.files.clone() }
        })
        .collect();
    out.sort_by_key(|e| e.name.to_lowercase());
    out
}

/// The name of a voice line from that of its file:
/// `haze/haze_ally_astro_killed_in_lane_01` is "Ally Holliday killed in lane
/// 01", `haze/ping/haze_ping_urn` just "Urn".
fn name_line(file: &str, heroes: &HeroTable) -> String {
    let mut stem = file.rsplit('/').next().unwrap_or(file).trim_end_matches(".vsnd_c");
    let folders = file.strip_prefix(VOICES).and_then(|rest| Some(rest.rsplit_once('/')?.0)).unwrap_or("");
    for folder in folders.split('/').filter(|f| !f.is_empty()) {
        stem = stem.strip_prefix(folder).and_then(|rest| rest.strip_prefix('_')).unwrap_or(stem);
    }
    sentence(stem.split('_').map(|part| heroes.name(part).map_or_else(|| part.to_string(), str::to_string)))
}

/// What a hero can do, as far as it is heard.
struct Kit<'a> {
    code: &'a str,
    /// What players call the hero; none for one nobody can play yet.
    who: Option<&'a str>,
    /// The groups with the names (lower case) of the events they use.
    uses: Vec<(&'static str, Vec<String>)>,
    /// The script most of these are in, and how many.
    script: Option<(String, usize)>,
}

fn kits<'a>(list: &'a Node, known: &Node, home: &HashMap<String, String>, heroes: &'a HeroTable) -> Vec<Kit<'a>> {
    let mut out = Vec::new();
    for (name, hero) in members(list) {
        let Some(code) = name.strip_prefix("hero_") else { continue };
        let mut uses = Vec::new();
        for (slot, ability) in abilities(hero) {
            let Some(group) = group_of_slot(slot) else { continue };
            let mut said = Vec::new();
            texts(known.at(ability), &mut said);
            uses.push((group, said.into_iter().map(str::to_lowercase).filter(|e| home.contains_key(e)).collect::<Vec<_>>()));
        }
        // The list also names a script for each hero, but often that of the
        // hero it was copied from.
        let mut hits: BTreeMap<&String, usize> = BTreeMap::new();
        for event in uses.iter().flat_map(|u| &u.1) {
            *hits.entry(&home[event]).or_default() += 1;
        }
        let named = compiled(hero.at("m_hGameSoundEventScript").text());
        let best = hits.into_iter().filter(|(s, _)| s.starts_with(HERO_SCRIPTS) && !s[HERO_SCRIPTS.len()..].starts_with('_')).max_by_key(|(s, n)| (*n, **s == named));
        out.push(Kit { code, who: heroes.name(code), uses, script: best.map(|(s, n)| (s.clone(), n)) });
    }
    out
}

/// The sounds of a hero. `code` is the name the game has for the hero.
pub(crate) fn catalog(game: &Sources, words: &Words, heroes: &HeroTable, code: &str) -> Result<Vec<Group>, String> {
    // Every script but those of the voices, which are large and name no other hero's sounds.
    let mut names = BTreeSet::from([HEROES.to_string(), ABILITIES.to_string()]);
    for archive in &game.archives {
        match vpk::list_in(&archive.dir, |folder, kind| kind == "vsndevts_c" && folder.starts_with("soundevents") && !folder.ends_with("/vo")) {
            Ok(found) => names.extend(found.into_iter().map(|f| f.path)),
            Err(e) => log::warn!("sounds: {} could not be read: {e}", archive.dir.display()),
        }
    }
    let mut read = game.get(&names);
    let mut open = |name: &str| read.remove(name).ok_or_else(|| format!("{name} was not found in the game")).and_then(|(_, bytes)| data(&bytes).map_err(|e| format!("{name}: {e}")));
    let list = open(HEROES)?;
    let known = open(ABILITIES).unwrap_or_else(|e| {
        log::warn!("sounds: the abilities could not be read: {e}");
        Node::Null
    });
    names.remove(HEROES);
    names.remove(ABILITIES);
    let mut scripts: BTreeMap<&String, Vec<Scripted>> = BTreeMap::new();
    for name in &names {
        match open(name) {
            Ok(script) => {
                scripts.insert(name, events(&script));
            }
            Err(e) => log::warn!("sounds: {e}"),
        }
    }
    let home: HashMap<String, String> = scripts.iter().flat_map(|(script, events)| events.iter().map(|e| (e.name.to_lowercase(), script.to_string()))).collect();
    let kits = kits(&list, &known, &home, heroes);
    let kit = kits.iter().find(|k| k.code == code).ok_or_else(|| format!("the game's list of heroes has no {code}"))?;
    let hero = list.at(&format!("hero_{code}"));

    // Who is heard with which file: by the scripts, and by the abilities.
    let mut owners: HashMap<&str, (usize, &str)> = HashMap::new();
    for kit in &kits {
        if let (Some((script, hits)), Some(who)) = (&kit.script, kit.who) {
            let owner = owners.entry(script).or_insert((*hits, who));
            if *hits > owner.0 {
                *owner = (*hits, who);
            }
        }
    }
    let mut users: HashMap<&String, BTreeSet<&str>> = HashMap::new();
    let mut files_of: HashMap<String, Vec<&String>> = HashMap::new();
    for (name, events) in &scripts {
        let who = match owners.get(name.as_str()) {
            Some((_, who)) => Some(*who),
            None if name.contains("/mods/") => Some(ITEMS),
            // A script of a hero nobody can play yet belongs to nobody.
            None => (!name.starts_with(HERO_SCRIPTS) || name[HERO_SCRIPTS.len()..].starts_with('_')).then_some(THE_GAME),
        };
        for event in events {
            for file in &event.files {
                users.entry(file).or_default().extend(who);
            }
            files_of.entry(event.name.to_lowercase()).or_default().extend(&event.files);
        }
    }
    for kit in &kits {
        let Some(who) = kit.who else { continue };
        for file in kit.uses.iter().flat_map(|u| &u.1).filter_map(|e| files_of.get(e)).flatten() {
            users.entry(file).or_default().insert(who);
        }
    }

    // The events of the hero's own script, and those of others that its
    // four abilities are heard with.
    let own_script = kit.script.as_ref().map(|s| &s.0);
    let mut mine: Vec<Scripted> = own_script.and_then(|s| scripts.get(s)).cloned().unwrap_or_default();
    let mut own_slots: HashMap<String, &'static str> = HashMap::new();
    for (group, events) in &kit.uses {
        for event in events {
            // The first slot that uses an event keeps it.
            if own_slots.contains_key(event) {
                continue;
            }
            own_slots.insert(event.clone(), group);
            if group.starts_with("ability") && Some(&home[event]) != own_script {
                mine.extend(scripts[&home[event]].iter().filter(|e| e.name.eq_ignore_ascii_case(event)).cloned());
            }
        }
    }
    let ability_names: BTreeMap<&str, String> = abilities(hero).into_iter().filter_map(|(slot, ability)| Some((group_of_slot(slot)?, words.get(ability)?))).collect();
    let me = heroes.name(code).unwrap_or("");
    let also = |files: &[String]| -> Vec<String> {
        let others: BTreeSet<&str> = files.iter().filter_map(|f| users.get(f)).flatten().copied().filter(|who| *who != me).collect();
        others.into_iter().map(str::to_string).collect()
    };

    // Voices: one line for each file. The game's own files that are not
    // there any more, or that lie elsewhere, are left out.
    let voices = compiled(hero.at("m_hGeneratedVOEventScript").text());
    let spoken = game.get(&BTreeSet::from([voices.clone()])).remove(&voices).and_then(|(_, bytes)| data(&bytes).map_err(|e| log::warn!("sounds: {voices}: {e}")).ok());
    let (lines, mine): (Vec<Scripted>, Vec<Scripted>) = mine.into_iter().partition(|e| e.files.iter().all(|f| f.starts_with(VOICES)));
    let lines: Vec<Scripted> = spoken.as_ref().map(events).unwrap_or_default().into_iter().chain(lines).collect();
    let folders: HashSet<String> = lines.iter().chain(&mine).flat_map(|e| &e.files).filter_map(|f| Some(f.rsplit_once('/')?.0.to_string())).collect();
    let mut there: HashSet<String> = HashSet::new();
    for archive in &game.archives {
        match vpk::list_in(&archive.dir, |folder, kind| kind == "vsnd_c" && folders.contains(folder)) {
            Ok(found) => there.extend(found.into_iter().map(|f| f.path)),
            Err(e) => log::warn!("sounds: {e}"),
        }
    }

    let mut groups: BTreeMap<String, Vec<Scripted>> = BTreeMap::new();
    let mut topics: HashMap<String, BTreeSet<&'static str>> = HashMap::new();
    for (event, group) in &own_slots {
        if let Some(topic) = about(event) {
            topics.entry(topic).or_default().insert(group);
        }
    }
    for mut event in mine {
        event.files.retain(|f| there.contains(f));
        if event.files.is_empty() {
            continue;
        }
        let topic = about(&event.name).and_then(|t| topics.get(&t)).filter(|g| g.len() == 1).and_then(|g| g.first().copied());
        let steps = event.files.iter().all(|f| STEPS.iter().any(|s| f.starts_with(s)));
        let second = parts(&event.name).get(1).map(|p| p.to_lowercase()).unwrap_or_default();
        let group = own_slots.get(&event.name.to_lowercase()).copied().or(topic).unwrap_or(match second.as_str() {
            "wpn" | "weapon" => "weapon",
            "melee" => "melee",
            _ if steps => "steps",
            _ => "other",
        });
        groups.entry(group.to_string()).or_default().push(event);
    }
    let mut voice: BTreeMap<String, Vec<Event>> = BTreeMap::new();
    let mut heard: HashSet<String> = HashSet::new();
    for event in lines {
        for file in &event.files {
            if !there.contains(file) || !heard.insert(file.clone()) {
                continue;
            }
            // sounds/vo/haze/ping/haze_ping_... is a ping.
            let deep: Vec<&str> = file[VOICES.len()..].split('/').collect();
            let group = if deep.len() > 2 { deep[1] } else { "voice" };
            voice.entry(group.to_string()).or_default().push(Event { name: name_line(file, heroes), text: words.get(&event.name), seconds: event.seconds, files: vec![file.clone()], also: Vec::new() });
        }
    }

    let mut out = Vec::new();
    let titled = |id: &str| match id {
        "weapon" => "Weapon".to_string(),
        "melee" => "Melee".into(),
        "steps" => "Steps and movement".into(),
        "voice" => "Voice lines".into(),
        "ping" => "Pings".into(),
        "emote" => "Emotes".into(),
        "other" => "Other".into(),
        _ => match ability_names.get(id) {
            Some(name) => name.clone(),
            None => sentence(std::iter::once(id.replace("ability", "ability ").replace('_', " "))),
        },
    };
    for id in ["ability1", "ability2", "ability3", "ability4", "weapon", "melee"] {
        if let Some(events) = groups.remove(id) {
            out.push(Group { id: id.into(), name: titled(id), events: name_events(events, &also) });
        }
    }
    let spoken = ["voice", "ping", "emote"].map(str::to_string);
    let more: Vec<String> = voice.keys().filter(|k| !spoken.contains(k)).cloned().collect();
    for id in spoken.into_iter().chain(more) {
        if let Some(mut events) = voice.remove(&id) {
            events.sort_by_key(|e| e.name.to_lowercase());
            out.push(Group { name: titled(&id), id, events });
        }
    }
    for id in ["steps", "other"] {
        if let Some(events) = groups.remove(id) {
            out.push(Group { id: id.into(), name: titled(id), events: name_events(events, &also) });
        }
    }
    if out.is_empty() {
        return Err(format!("no sounds of {code} were found in the game"));
    }
    Ok(out)
}

/// Whether a path can be one of the game's sounds.
pub(crate) fn is_sound(path: &str) -> bool {
    path.starts_with("sounds/") && path.ends_with(".vsnd_c") && !path.split('/').any(|p| p.is_empty() || p == "." || p == "..") && !path.contains('\\')
}

/// Where the sounds of a hero are looked for.
#[derive(Debug, Clone)]
pub struct Place {
    pub game: Sources,
    /// The VPKs of a mod whose sounds are to be heard instead.
    pub own: Sources,
    /// The game's folder of texts.
    pub words: PathBuf,
    pub heroes: HeroTable,
    /// The name the game has for the hero.
    pub code: String,
}

/// A sound a mod has for the hero.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct OwnSound {
    pub path: String,
    pub seconds: f64,
    pub muted: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Listed {
    pub groups: Vec<Group>,
    /// Which of them the mod replaces.
    pub own: Vec<OwnSound>,
}

impl Place {
    pub fn list(&self) -> Result<Listed, String> {
        let groups = catalog(&self.game, &Words::read(&self.words), &self.heroes, &self.code)?;
        let own = own_files(&self.own)
            .into_iter()
            .filter_map(|(path, bytes)| match sounds::read(&bytes) {
                Ok(s) => Some(OwnSound { path, seconds: s.seconds, muted: s.muted }),
                Err(e) => {
                    log::warn!("sounds: {path} of the mod could not be read: {e}");
                    None
                }
            })
            .collect();
        Ok(Listed { groups, own })
    }

    /// One sound to play: the mod's, or the game's.
    pub fn sound(&self, path: &str) -> Result<Sound, String> {
        if !is_sound(path) {
            return Err(format!("{path} is not a sound of the game"));
        }
        let name = BTreeSet::from([path.to_string()]);
        let (_, bytes) = self.own.get(&name).remove(path).or_else(|| self.game.get(&name).remove(path)).ok_or_else(|| format!("{path} was not found in the game"))?;
        sounds::read(&bytes)
    }

    /// The files for a mod: what the player chose, in the game's files, and
    /// what stays of the mod they change.
    pub fn build(&self, request: &SoundsRequest) -> Result<Vec<(String, Vec<u8>)>, String> {
        let wanted: BTreeSet<String> = request.sounds.iter().flat_map(|s| s.files.iter().cloned()).collect();
        if let Some(bad) = wanted.iter().find(|p| !is_sound(p)) {
            return Err(format!("{bad} is not a sound of the game"));
        }
        let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        if request.replace.is_some() {
            files.extend(own_files(&self.own).into_iter().filter(|(path, _)| !wanted.contains(path) && !request.drop.contains(path)));
        }
        let mut stock = self.game.get(&wanted);
        for chosen in &request.sounds {
            let put = chosen.own.as_ref().map_or(Put::Silence, Put::Own);
            for path in &chosen.files {
                let (_, bytes) = stock.remove(path).ok_or_else(|| format!("{path} was not found in the game"))?;
                files.insert(path.clone(), sounds::replace(&bytes, put).map_err(|e| format!("{path}: {e}"))?);
            }
        }
        if files.is_empty() {
            return Err("no sound was chosen".into());
        }
        Ok(files.into_iter().collect())
    }
}

/// Every sound in the VPKs of a mod.
fn own_files(own: &Sources) -> Vec<(String, Vec<u8>)> {
    let mut names = BTreeSet::new();
    for archive in &own.archives {
        match vpk::list_in(&archive.dir, |_, kind| kind == "vsnd_c") {
            Ok(found) => names.extend(found.into_iter().map(|f| f.path)),
            Err(e) => log::warn!("sounds: {} could not be read: {e}", archive.dir.display()),
        }
    }
    let mut files: Vec<(String, Vec<u8>)> = own.get(&names).into_iter().map(|(path, (_, bytes))| (path, bytes)).collect();
    files.sort();
    files
}

/// What a player chose for some of the game's sounds.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Chosen {
    pub files: Vec<String>,
    /// `None`: silence.
    pub own: Option<Own>,
}

/// Sounds a player chose for a hero.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SoundsRequest {
    pub hero: String,
    pub name: String,
    pub sounds: Vec<Chosen>,
    /// A picture of the mod for the library, as a data URL.
    pub cover: Option<String>,
    /// A mod made this way before, which gets the new ones.
    pub replace: Option<String>,
    /// What goes back to the game's own sound in it.
    pub drop: Vec<String>,
}

impl SoundsRequest {
    /// Reads what the window sends: `DCMS`, the length of a JSON text, the
    /// text, and the sounds it points into.
    pub fn unpack(bytes: &[u8]) -> Result<SoundsRequest, String> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Said {
            hero: String,
            name: String,
            cover: Option<String>,
            replace: Option<String>,
            #[serde(default)]
            drop: Vec<String>,
            sounds: Vec<SaidSound>,
        }
        #[derive(Deserialize)]
        struct SaidSound {
            files: Vec<String>,
            own: Option<SaidOwn>,
        }
        /// Where the samples and the MP3 are: the first byte, and how many.
        #[derive(Deserialize)]
        struct SaidOwn {
            channels: u16,
            samples: [usize; 2],
            mp3: Option<[usize; 2]>,
        }
        const CUT: &str = "the sounds did not arrive whole";
        let length = match bytes.get(..8) {
            Some([b'D', b'C', b'M', b'S', a, b, c, d]) => u32::from_le_bytes([*a, *b, *c, *d]) as usize,
            _ => return Err(CUT.into()),
        };
        let said: Said = serde_json::from_slice(bytes.get(8..8 + length).ok_or(CUT)?).map_err(|e| format!("{CUT}: {e}"))?;
        let data = &bytes[8 + length..];
        let part = |[from, long]: [usize; 2]| from.checked_add(long).and_then(|to| data.get(from..to)).ok_or(CUT);
        let sounds = said
            .sounds
            .into_iter()
            .map(|s| {
                let own = match s.own {
                    Some(o) if matches!(o.channels, 1 | 2) => Some(Own {
                        channels: o.channels,
                        samples: part(o.samples)?.as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b)).collect(),
                        mp3: o.mp3.map(part).transpose()?.map(<[u8]>::to_vec),
                    }),
                    Some(o) => return Err(format!("a sound with {} channels cannot be used", o.channels)),
                    None => None,
                };
                Ok(Chosen { files: s.files, own })
            })
            .collect::<Result<_, String>>()?;
        Ok(SoundsRequest { hero: said.hero, name: said.name, sounds, cover: said.cover, replace: said.replace, drop: said.drop })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::kv3::testing::{encode, T};
    use crate::preview::Archive;
    use crate::resource::ResourceBlock;

    fn file(value: T) -> Vec<u8> {
        Resource { header_version: 12, type_version: 1, blocks: vec![ResourceBlock { kind: *b"DATA", data: encode(&value) }] }.to_bytes()
    }

    fn one(sound: &'static str) -> T<'static> {
        T::Obj(vec![("vsnd_duration", T::F(1.5)), ("vsnd_files", T::S(sound))])
    }

    /// A small game: Haze with two abilities, a weapon and a voice, and Shiv,
    /// whom the list of heroes gives Haze's script. `stock` is a sound.
    pub fn game(stock: &[u8]) -> Vec<(String, Vec<u8>)> {
        let hero = |abilities: Vec<(&'static str, &'static str)>, voice: &'static str| {
            T::Obj(vec![
                ("m_hGameSoundEventScript", T::S("soundevents/hero/haze.vsndevts")),
                ("m_hGeneratedVOEventScript", T::S(voice)),
                ("m_mapBoundAbilities", T::Obj(abilities.into_iter().map(|(slot, name)| (slot, T::S(name))).collect())),
            ])
        };
        let heroes = T::Obj(vec![
            ("hero_haze", hero(vec![("ESlot_Signature_1", "ability_sleep_dagger"), ("ESlot_Signature_2", "ability_smoke_bomb"), ("ESlot_Weapon_Primary", "citadel_weapon_haze_set"), ("ESlot_Ability_Jump", "jump")], "soundevents/vo/generated_vo_hero_haze.vsndevts")),
            ("hero_shiv", hero(vec![("ESlot_Signature_1", "shiv_dagger")], "")),
        ]);
        let abilities = T::Obj(vec![
            ("ability_sleep_dagger", T::Obj(vec![("m_strCastSound", T::S("Haze.SleepDagger.Cast")), ("m_Modifier", T::Obj(vec![("m_sStartSound", T::S("StatusEffects.Sleep"))]))])),
            ("ability_smoke_bomb", T::Obj(vec![("m_strCastSound", T::S("haze.smokebomb.cast"))])),
            ("citadel_weapon_haze_set", T::Obj(vec![("m_strShootSound", T::S("Haze.Wpn.Fire")), ("m_strZoomInSound", T::S("StatusEffects.Sleep"))])),
            ("shiv_dagger", T::Obj(vec![("m_strCastSound", T::S("Shiv.Dagger.Cast"))])),
            ("jump", T::Obj(vec![("m_strCastSound", T::S("Haze.Jumpland"))])),
        ]);
        let haze = T::Obj(vec![
            ("Haze.SleepDagger.Cast", one("sounds/abilities/haze/cast.vsnd")),
            ("Haze.SleepDagger.BulletWhizby.Lp", one("sounds/abilities/haze/fly_lp.vsnd")),
            ("Haze.SmokeBomb.Cast", one("sounds/common/null.vsnd")),
            (
                "Haze.Wpn.Fire",
                T::Obj(vec![
                    ("vsnd_duration", T::F(0.5)),
                    ("vsnd_files", T::List(vec![T::S("sounds/weapons/haze/fire_01.vsnd"), T::S("sounds/weapons/haze/fire_02.vsnd"), T::S("sounds/weapons/haze/gone.vsnd")])),
                    ("vsnd_files_tail", T::List(vec![T::S("sounds/weapons/haze/tail.vsnd")])),
                    ("vsnd_files_tail_interior", T::List(vec![T::S("sounds/weapons/haze/tail.vsnd")])),
                ]),
            ),
            ("Haze.Jumpland", one("sounds/player/footsteps/haze/land.vsnd")),
            ("Haze.Shared", one("sounds/abilities/haze/shared.vsnd")),
            ("Haze.Win.VO", one("sounds/vo/haze/haze_win_01.vsnd")),
        ]);
        let voices = T::Obj(vec![
            ("haze_ally_astro_seen_01_hero_3d", one("sounds/vo/haze/haze_ally_astro_seen_01.vsnd")),
            ("haze_ping_urn_hero_3d", one("sounds/vo/haze/ping/haze_ping_urn.vsnd")),
        ]);
        let mut files = vec![
            (HEROES.to_string(), file(heroes)),
            (ABILITIES.to_string(), file(abilities)),
            ("soundevents/hero/haze.vsndevts_c".into(), file(haze)),
            ("soundevents/hero/shiv.vsndevts_c".into(), file(T::Obj(vec![("Shiv.Dagger.Cast", one("sounds/abilities/haze/shared.vsnd"))]))),
            ("soundevents/status.vsndevts_c".into(), file(T::Obj(vec![("StatusEffects.Sleep", one("sounds/gameplay/sleep.vsnd"))]))),
            ("soundevents/vo/generated_vo_hero_haze.vsndevts_c".into(), file(voices)),
            ("soundevents/broken.vsndevts_c".into(), b"broken".to_vec()),
        ];
        let sounds = ["abilities/haze/cast", "abilities/haze/fly_lp", "abilities/haze/shared", "weapons/haze/fire_01", "weapons/haze/fire_02", "weapons/haze/tail", "player/footsteps/haze/land", "gameplay/sleep", "vo/haze/haze_ally_astro_seen_01", "vo/haze/haze_win_01", "vo/haze/ping/haze_ping_urn"];
        files.extend(sounds.iter().map(|s| (format!("sounds/{s}.vsnd_c"), stock.to_vec())));
        files
    }

    pub const NAMES: &str = "\u{feff}\"lang\"\n{\n\"Tokens\"\n{\n\"ability_sleep_dagger\" \"Sleep Dagger\"\n\"haze_ally_astro_seen_01_hero_3d\" \"Look, \\\"Holliday\\\".\"\n}\n}\n";

    #[test]
    fn a_heros_sounds_come_in_groups() {
        let dir = tempfile::tempdir().unwrap();
        let pak = dir.path().join("pak01_dir.vpk");
        vpk::write_vpk(&pak, &game(b"a sound")).unwrap();
        for group in ["citadel_heroes", "citadel_generated_vo"] {
            std::fs::create_dir_all(dir.path().join(group)).unwrap();
            std::fs::write(dir.path().join(group).join(format!("{group}_english.txt")), NAMES).unwrap();
        }
        let sources = Sources { archives: vec![Archive::of_game(pak)] };
        let heroes = HeroTable::builtin();
        let groups = catalog(&sources, &Words::read(dir.path()), &heroes, "haze").unwrap();
        let shown: Vec<String> = groups.iter().flat_map(|g| g.events.iter().map(move |e| format!("{} | {} | {}{}", g.name, e.name, e.files.len(), if e.also.is_empty() { String::new() } else { format!(" | {}", e.also.join(", ")) }))).collect();
        assert_eq!(
            shown,
            [
                "Sleep Dagger | Bullet whizby loop | 1",
                "Sleep Dagger | Cast | 1",
                "Sleep Dagger | Status effects sleep | 1 | the game itself",
                "Weapon | Fire | 2",
                "Weapon | Fire, tail | 1",
                "Voice lines | Ally Holliday seen 01 | 1",
                "Voice lines | Win 01 | 1",
                "Pings | Urn | 1",
                "Steps and movement | Jumpland | 1",
                "Other | Shared | 1 | Shiv",
            ]
        );
        let line = &groups[2].events[0];
        assert_eq!((line.text.as_deref(), line.seconds, line.files[0].as_str()), (Some("Look, \"Holliday\"."), 1.5, "sounds/vo/haze/haze_ally_astro_seen_01.vsnd_c"));

        // Without the texts the names are the game's own; Shiv has a script of his own.
        let shiv = catalog(&sources, &Words::default(), &heroes, "shiv").unwrap();
        assert_eq!((shiv.len(), shiv[0].name.as_str(), &shiv[0].events[0].also), (1, "Ability 1", &vec!["Haze".to_string()]));
        assert!(catalog(&sources, &Words::default(), &heroes, "ghost").unwrap_err().contains("ghost"));
        assert!(catalog(&Sources::default(), &Words::default(), &heroes, "haze").is_err());
    }

    /// The block the window sends.
    pub fn request(json: &str, data: &[u8]) -> Vec<u8> {
        [b"DCMS", &(json.len() as u32).to_le_bytes()[..], json.as_bytes(), data].concat()
    }

    #[test]
    fn a_request_is_read() {
        let json = r#"{"hero":"Haze","name":"My Haze","cover":null,"replace":"m1","drop":["sounds/a.vsnd_c"],"sounds":[{"files":["sounds/b.vsnd_c"],"own":{"channels":2,"samples":[0,8],"mp3":[8,3]}},{"files":["sounds/c.vsnd_c"],"own":null}]}"#;
        let whole = request(json, &[1, 0, 255, 255, 3, 0, 0, 1, 7, 8, 9]);
        let r = SoundsRequest::unpack(&whole).unwrap();
        assert_eq!((r.hero.as_str(), r.name.as_str(), r.replace.as_deref(), r.drop.len(), r.sounds.len()), ("Haze", "My Haze", Some("m1"), 1, 2));
        assert_eq!(r.sounds[0].own, Some(Own { channels: 2, samples: vec![1, -1, 3, 256], mp3: Some(vec![7, 8, 9]) }));
        assert_eq!(r.sounds[1].own, None);
        for bad in [&whole[..whole.len() - 1], &whole[..40], &b"DCMP\0\0\0\0"[..], b""] {
            assert!(SoundsRequest::unpack(bad).unwrap_err().contains("whole"));
        }
        assert!(SoundsRequest::unpack(&request(&json.replace("\"channels\":2", "\"channels\":6"), &[0; 11])).unwrap_err().contains("6 channels"));
    }

    #[test]
    fn only_paths_of_sounds() {
        assert!(is_sound("sounds/vo/haze/a.vsnd_c"));
        for bad in ["sounds/a.vsnd", "models/a.vsnd_c", "sounds/../a.vsnd_c", "sounds//a.vsnd_c", "sounds\\a.vsnd_c", "sounds/./a.vsnd_c"] {
            assert!(!is_sound(bad), "{bad}");
        }
    }
}
