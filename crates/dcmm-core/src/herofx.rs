//! The colors a hero's abilities and weapon are seen in. The game says itself
//! which effects those are: an ability names them, an effect names others it
//! starts, and each says its colors in a file of its own. Only what belongs
//! to the hero is changed; effects other heroes or items use, too, stay.

use crate::herosounds::{abilities, data, group_of_slot, members, sentence, texts, word, Words, ABILITIES, HEROES};
use crate::heroes::HeroTable;
use crate::kv3::Node;
use crate::kv3doc::{Doc, New};
use crate::preview::{compiled, references, Sources};
use crate::recolor::{main_colors, Painter, Recolor};
use crate::resource::Resource;
use crate::texture::{self, Keep};
use crate::{material, repaint, vpk};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;

/// Below these every hero has a folder.
const FOLDERS: [&str; 2] = ["particles/abilities/", "particles/weapon_fx/"];
/// Where the things lie that effects show; a hero's own model does not count.
const SHOWN: [&str; 5] = ["materials/particle/", "materials/effects/", "models/abilities/", "models/particle/", "models/weapons/"];
const ORDER: [&str; 6] = ["ability1", "ability2", "ability3", "ability4", "weapon", "melee"];
/// What counts for every group that has no colors of its own.
pub const ALL: &str = "all";

/// A color as it is used.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Shade {
    /// `#rrggbb`
    pub color: String,
    /// It says where something is dark, and so not seen: it always stays.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub stays: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Effect,
    /// What a thing an effect shows is made of.
    Material,
    Picture,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Effect {
    pub path: String,
    pub name: String,
    pub kind: Kind,
    /// Colors that belong together: what one becomes as it grows old, or two
    /// between which chance decides.
    pub colors: Vec<Vec<Shade>>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Group {
    /// `ability1` to `ability4`, `weapon`, `melee`, `other`.
    pub id: String,
    pub name: String,
    pub effects: Vec<Effect>,
}

/// A color in a file and where it is.
struct Spot {
    way: Vec<String>,
    rgb: [u8; 3],
    stays: bool,
}

struct Strip {
    /// What comes first in the life of an effect has a lower number.
    order: u8,
    /// Something else is always seen in its place.
    covered: bool,
    spots: Vec<Spot>,
}

/// Three or four whole numbers from 0 to 255.
fn color_of(node: &Node) -> Option<[u8; 3]> {
    let list = node.list();
    let part = |i: usize| list.get(i)?.whole().and_then(|v| u8::try_from(v).ok());
    (3..=4).contains(&list.len()).then(|| Some([part(0)?, part(1)?, part(2)?]))?
}

/// Whether an effect only adds light, so that black in it is not seen.
fn shines(effect: &Node) -> bool {
    let renderers = effect.at("m_Renderers").list();
    let adds = |r: &Node| r.at("m_nOutputBlendMode").text() == "PARTICLE_OUTPUT_BLEND_MODE_ADD" || r.at("_class").text().ends_with("Light");
    !renderers.is_empty() && renderers.iter().all(adds)
}

/// The colors of an effect.
fn colors_of(effect: &Node) -> Vec<Strip> {
    let shining = shines(effect);
    // The first color is not seen when another is given at the start.
    let gives = |n: &Node| {
        let class = n.at("_class").text();
        let value = n.at("m_InputValue").at("m_nType").text();
        class == "C_INIT_RandomColor" || (class.ends_with("Vec") && matches!(value, "PVEC_TYPE_LITERAL_COLOR" | "PVEC_TYPE_FLOAT_INTERP_GRADIENT") && n.at("m_nSetMethod").text().is_empty())
    };
    let covered = ["m_Initializers", "m_Operators"].iter().any(|l| effect.at(l).list().iter().any(gives));
    let mut out = Vec::new();
    visit(effect, &mut Vec::new(), &mut |way, object| {
        let spot = |more: &[&str], node: &Node| {
            let rgb = color_of(node)?;
            Some(Spot { way: way.iter().cloned().chain(more.iter().map(|w| w.to_string())).collect(), rgb, stays: shining && rgb.iter().all(|v| *v < 8) })
        };
        let mut add = |order: u8, covered: bool, spots: Vec<Option<Spot>>| {
            let spots: Vec<Spot> = spots.into_iter().flatten().collect();
            if !spots.is_empty() {
                out.push(Strip { order, covered, spots });
            }
        };
        let named = |names: &[&str]| names.iter().map(|n| spot(&[n], object.at(n))).collect::<Vec<_>>();
        if way.is_empty() {
            add(0, covered, named(&["m_ConstantColor"]));
        }
        let drawn = way.first().is_some_and(|w| w == "m_Renderers");
        add(1, false, named(&["m_ColorMin", "m_ColorMax"]));
        add(3, false, named(&["m_ColorFade"]));
        add(3, false, named(&["m_ColorFadeMin", "m_ColorFadeMax"]));
        add(6, false, named(&["m_OutlineColor"]));
        let kind = object.at("m_nType").text();
        if kind == "PVEC_TYPE_LITERAL_COLOR" {
            add(if drawn { 4 } else { 2 }, false, named(&["m_LiteralColor"]));
        }
        // A picture in shades of gray that gets its colors from a table.
        let table = object.at("m_bReplaceTextureWithGradient").whole() == Some(1);
        if table || kind == "PVEC_TYPE_FLOAT_INTERP_GRADIENT" {
            let stops = object.at("m_Gradient").at("m_Stops").list();
            let mut spots: Vec<Option<Spot>> = stops.iter().enumerate().map(|(i, s)| spot(&["m_Gradient", "m_Stops", &i.to_string(), "m_Color"], s.at("m_Color"))).collect();
            if table {
                // Its grays say where the picture is dark or light.
                for s in spots.iter_mut().flatten() {
                    s.stays |= is_gray(s.rgb);
                }
            }
            add(if table { 5 } else { 2 }, false, spots);
        }
    });
    out.sort_by_key(|s| s.order);
    out
}

fn is_gray(rgb: [u8; 3]) -> bool {
    rgb.iter().max().zip(rgb.iter().min()).is_some_and(|(a, b)| a - b < 10)
}

/// Every object in a value, with the way that leads to it.
fn visit<'a>(node: &'a Node, way: &mut Vec<String>, each: &mut impl FnMut(&[String], &'a Node)) {
    let mut step = |name: String, node: &'a Node| {
        way.push(name);
        visit(node, way, each);
        way.pop();
    };
    match node {
        Node::Object(members) => {
            for (name, value) in members {
                step(name.clone(), value);
            }
            each(way, node);
        }
        Node::List(items) => items.iter().enumerate().for_each(|(i, value)| step(i.to_string(), value)),
        _ => {}
    }
}

/// Whether an effect shows something but says no color: then it is white.
fn plain(effect: &Node, strips: &[Strip]) -> bool {
    strips.is_empty() && !effect.at("m_Renderers").list().is_empty() && matches!(effect.at("m_ConstantColor"), Node::Null)
}

/// The tints of a material. White is none: the picture under it is seen as it is.
fn tints(material: &Node) -> Vec<(Vec<String>, [f32; 3])> {
    let list = material.at("m_vectorParams").list();
    list.iter()
        .enumerate()
        .filter(|(_, p)| p.at("m_name").text().contains("Tint"))
        .filter_map(|(i, p)| {
            let value = p.at("m_value").list();
            let part = |k: usize| value.get(k)?.number().filter(|v| v.is_finite() && *v >= 0.0).map(|v| v as f32);
            let rgb = [part(0)?, part(1)?, part(2)?];
            let even = rgb.iter().all(|v| (v - rgb[0]).abs() < 0.02);
            (!even).then(|| (["m_vectorParams", &i.to_string(), "m_value"].map(str::to_string).to_vec(), rgb))
        })
        .collect()
}

/// Such a color as bytes, and what it was divided by: some shine brighter than white.
fn bytes_of(rgb: [f32; 3]) -> ([u8; 3], f32) {
    let over = rgb.iter().copied().fold(1.0, f32::max);
    (rgb.map(|v| (v / over * 255.0).round() as u8), over)
}

/// A file with its block of values changed; `None` when nothing changed.
fn rewrite(bytes: &[u8], change: impl FnOnce(&Node, &mut Doc) -> Result<bool, String>) -> Result<Option<Vec<u8>>, String> {
    let mut resource = Resource::parse(bytes)?;
    let values = data(bytes)?;
    let block = resource.blocks.iter_mut().find(|b| b.is("DATA")).ok_or("it has no DATA block")?;
    let mut doc = Doc::read(&block.data)?;
    if !change(&values, &mut doc)? {
        return Ok(None);
    }
    block.data = doc.to_bytes();
    Ok(Some(resource.to_bytes()))
}

fn put(doc: &mut Doc, way: &[String], values: [New<'_>; 3]) -> Result<(), String> {
    for (i, value) in values.into_iter().enumerate() {
        let i = i.to_string();
        let way: Vec<&str> = way.iter().map(String::as_str).chain([i.as_str()]).collect();
        doc.set(&way, value)?;
    }
    Ok(())
}

/// An effect with other colors; `None`: nothing changes.
pub(crate) fn paint_effect(bytes: &[u8], painter: &Painter) -> Result<Option<Vec<u8>>, String> {
    rewrite(bytes, |effect, doc| {
        let strips = colors_of(effect);
        let mut any = false;
        for spot in strips.iter().flat_map(|s| &s.spots).filter(|s| !s.stays) {
            if let Some(new) = painter.paint(spot.rgb) {
                put(doc, &spot.way, new.map(|v| New::Int(i32::from(v))))?;
                any = true;
            }
        }
        if plain(effect, &strips) {
            if let Some([r, g, b]) = painter.paint([255; 3]) {
                doc.add(&[], "m_ConstantColor", &[r, g, b, 255])?;
                any = true;
            }
        }
        Ok(any)
    })
}

fn paint_material(bytes: &[u8], painter: &Painter) -> Result<Option<Vec<u8>>, String> {
    rewrite(bytes, |material, doc| {
        let mut any = false;
        for (way, rgb) in tints(material) {
            let (old, over) = bytes_of(rgb);
            if let Some(new) = painter.paint(old) {
                put(doc, &way, new.map(|v| New::Float(f32::from(v) / 255.0 * over)))?;
                any = true;
            }
        }
        Ok(any)
    })
}

/// Pictures an effect draws; those that only say which way a surface faces
/// or how something is bent have no color.
fn pictures_of(effect: &Node) -> Vec<String> {
    let mut out = Vec::new();
    visit(effect, &mut Vec::new(), &mut |_, object| {
        let path = object.at("m_hTexture").text();
        let kind = object.at("m_nTextureType").text();
        if !path.is_empty() && (kind.is_empty() || kind.contains("COLOR")) {
            out.push(compiled(path));
        }
    });
    out
}

/// The main colors of a picture; none when it is gray.
fn colors_in(picture: &[u8]) -> Vec<[u8; 3]> {
    let Ok(p) = texture::read(picture, 64, Keep::Color) else { return Vec::new() };
    let pixels = p.pixels.as_chunks::<4>().0.iter().map(|[r, g, b, a]| ([*r, *g, *b], f32::from(*a) * f32::from(*r.max(g).max(b))));
    let found = main_colors(pixels, 4);
    if found.iter().all(|c| is_gray(*c)) {
        return Vec::new();
    }
    found
}

/// `particles/abilities/haze` for an effect in or below it.
fn folder_of(path: &str) -> Option<&str> {
    let base = FOLDERS.iter().find(|f| path.starts_with(**f))?;
    path[base.len()..].find('/').map(|end| &path[..base.len() + end])
}

fn stem(path: &str) -> &str {
    let file = path.rsplit('/').next().unwrap_or(path);
    file.split('.').next().unwrap_or(file)
}

/// The words of a path: `models/abilities/haze_dagger.vmdl_c` has `haze`.
fn words_of(path: &str) -> impl Iterator<Item = &str> {
    path.split(['/', '_', '.'])
}

/// A file that belongs to the hero.
struct Member {
    path: String,
    kind: Kind,
    bytes: Vec<u8>,
}

/// Where a hero's effects are looked for.
#[derive(Debug, Clone)]
pub struct Place {
    pub game: Sources,
    /// The game's folder of texts.
    pub words: PathBuf,
    pub heroes: HeroTable,
    /// The name the game has for the hero.
    pub code: String,
}

/// The files of a hero's effects, by group.
struct Found {
    groups: Vec<(String, Vec<Member>)>,
    /// What the game calls the hero in the names of files.
    names: BTreeSet<String>,
    abilities: HashMap<&'static str, String>,
}

impl Found {
    /// The name of a group for the player.
    fn title(&self, id: &str) -> String {
        match id {
            "weapon" => "Weapon".to_string(),
            "melee" => "Melee".into(),
            "other" => "Other".into(),
            _ => self.abilities.get(id).cloned().unwrap_or_else(|| id.replace("ability", "Ability ")),
        }
    }
}

/// The effects a hero's abilities name, ability by ability. `known`: all abilities.
fn named(known: &Node, hero: &Node) -> Vec<(&'static str, Vec<String>)> {
    let mut out = Vec::new();
    for (slot, ability) in abilities(hero) {
        let Some(group) = group_of_slot(slot) else { continue };
        let mut found = Vec::new();
        texts(known.at(ability), &mut found);
        let mut found: Vec<String> = found.into_iter().filter(|t| t.ends_with(".vpcf")).map(compiled).collect();
        found.sort();
        found.dedup();
        out.push((group, found));
    }
    out.sort_by_key(|g| ORDER.iter().position(|o| *o == g.0));
    out
}

/// What the abilities of each hero name in the folders of effects. Heroes
/// that cannot be played do not count, but for `also`.
fn users<'a>(list: &'a Node, known: &Node, heroes: &HeroTable, also: &str) -> HashMap<String, BTreeMap<&'a str, BTreeSet<String>>> {
    let mut out: HashMap<String, BTreeMap<&str, BTreeSet<String>>> = HashMap::new();
    for (name, hero) in members(list) {
        let Some(code) = name.strip_prefix("hero_").filter(|c| *c == also || heroes.name(c).is_some()) else { continue };
        for path in named(known, hero).into_iter().flat_map(|g| g.1) {
            if let Some(folder) = folder_of(&path) {
                out.entry(folder.to_string()).or_default().entry(code).or_default().insert(path);
            }
        }
    }
    out
}

/// The heroes these effects belong to, by the names the game has for them:
/// the one whose abilities name the effect, or else most in its folder.
pub(crate) fn heroes_with(list: &Node, known: &Node, heroes: &HeroTable, effects: &BTreeSet<String>) -> BTreeSet<String> {
    let users = users(list, known, heroes, "");
    let mut out = BTreeSet::new();
    for path in effects {
        let Some(by) = folder_of(path).and_then(|folder| users.get(folder)) else { continue };
        let mut naming = by.iter().filter(|(_, paths)| paths.contains(path)).map(|(code, _)| *code).peekable();
        if naming.peek().is_some() {
            out.extend(naming.map(str::to_string));
            continue;
        }
        let most = by.values().map(BTreeSet::len).max().unwrap_or(0);
        let mut first = by.iter().filter(|(_, paths)| paths.len() == most);
        if let (Some((code, _)), None) = (first.next(), first.next()) {
            out.insert(code.to_string());
        }
    }
    out
}

/// An effect of a hero that no other one of the hero starts.
pub(crate) struct Top {
    pub path: String,
    pub name: String,
    pub bytes: Vec<u8>,
}

/// Those of one ability, or of the weapon.
pub(crate) struct Tops {
    pub name: String,
    pub effects: Vec<Top>,
}

impl Place {
    /// The effects of the hero that are started by something else than an
    /// effect, ability by ability.
    pub(crate) fn tops(&self) -> Result<Vec<Tops>, String> {
        let mut found = self.find()?;
        let inner: BTreeSet<String> = found.groups.iter().flat_map(|g| &g.1).flat_map(|m| references(&m.bytes)).filter(|r| r.ends_with(".vpcf")).map(|r| compiled(&r)).collect();
        let mut out = Vec::new();
        for (id, files) in std::mem::take(&mut found.groups) {
            let mut bytes: HashMap<String, Vec<u8>> = HashMap::new();
            let mut effects: Vec<Effect> = Vec::new();
            for file in files.into_iter().filter(|f| f.kind == Kind::Effect && !inner.contains(&f.path)) {
                effects.push(Effect { path: file.path.clone(), name: String::new(), kind: file.kind, colors: Vec::new() });
                bytes.insert(file.path, file.bytes);
            }
            name(&mut effects, &found.names);
            let effects: Vec<Top> = effects.into_iter().map(|e| Top { bytes: bytes.remove(&e.path).unwrap_or_default(), path: e.path, name: e.name }).collect();
            if !effects.is_empty() {
                out.push(Tops { name: found.title(&id), effects });
            }
        }
        Ok(out)
    }

    fn get(&self, names: impl IntoIterator<Item = String>) -> HashMap<String, Vec<u8>> {
        self.game.get(&names.into_iter().collect()).into_iter().map(|(path, (_, bytes))| (path, bytes)).collect()
    }

    fn find(&self) -> Result<Found, String> {
        let mut read = self.get([HEROES.to_string(), ABILITIES.to_string()]);
        let mut open = |name: &str| read.remove(name).ok_or_else(|| format!("{name} was not found in the game")).and_then(|bytes| data(&bytes).map_err(|e| format!("{name}: {e}")));
        let (list, known) = (open(HEROES)?, open(ABILITIES)?);
        let hero = list.at(&format!("hero_{}", self.code));
        if matches!(hero, Node::Null) {
            return Err(format!("the game's list of heroes has no {}", self.code));
        }
        // A folder belongs to the hero that can be played whose abilities name most in it.
        let users = users(&list, &known, &self.heroes, &self.code);
        let mut mine: BTreeSet<&str> = BTreeSet::new();
        let mut home: BTreeSet<&str> = BTreeSet::new();
        for (folder, by) in &users {
            let count = by.get(self.code.as_str()).map_or(0, BTreeSet::len);
            if count > 0 && by.iter().all(|(code, paths)| *code == self.code || paths.len() < count) {
                mine.insert(folder);
                // One effect out of an old hero's folder does not bring the rest along.
                if count > 2 || folder.ends_with(&format!("/{}", self.code)) {
                    home.insert(folder);
                }
            }
        }
        let own = |path: &str| folder_of(path).is_some_and(|f| mine.contains(f));

        // What they start, ability by ability; the first one that uses an effect keeps it.
        let mut groups: Vec<(String, Vec<Member>)> = Vec::new();
        let mut taken: BTreeSet<String> = BTreeSet::new();
        for (group, roots) in named(&known, hero) {
            let mut files: Vec<Member> = Vec::new();
            let mut next: BTreeSet<String> = roots.into_iter().filter(|p| own(p)).collect();
            while !next.is_empty() {
                next.retain(|p| taken.insert(p.clone()));
                let found = self.get(std::mem::take(&mut next));
                for bytes in found.values() {
                    next.extend(references(bytes).iter().filter(|r| r.ends_with(".vpcf")).map(|r| compiled(r)).filter(|p| own(p)));
                }
                files.extend(found.into_iter().map(|(path, bytes)| Member { path, kind: Kind::Effect, bytes }));
            }
            groups.push((group.to_string(), files));
        }
        // The rest of the hero's folders: the game's code starts those itself.
        // By its name an effect often belongs to an ability.
        let mut rest: BTreeSet<String> = BTreeSet::new();
        for archive in &self.game.archives {
            let within = |folder: &str, kind: &str| kind == "vpcf_c" && home.iter().any(|h| folder == *h || folder.starts_with(&format!("{h}/")));
            match vpk::list_in(&archive.dir, within) {
                Ok(list) => rest.extend(list.into_iter().map(|f| f.path).filter(|p| !taken.contains(p))),
                Err(e) => log::warn!("effects: {} could not be read: {e}", archive.dir.display()),
            }
        }
        let names: BTreeSet<String> = home.iter().filter_map(|h| h.rsplit('/').next()).map(str::to_string).collect();
        let parts = |path: &str| -> Vec<String> { stem(path).split('_').skip_while(|w| names.contains(*w)).map(str::to_string).collect() };
        let known_as: Vec<(usize, Vec<String>)> = groups.iter().enumerate().flat_map(|(i, g)| g.1.iter().map(move |m| (i, &m.path))).map(|(i, p)| (i, parts(p))).collect();
        let mut other: Vec<Member> = Vec::new();
        for (path, bytes) in self.get(rest) {
            let mine = parts(&path);
            let same = |theirs: &[String]| mine.iter().zip(theirs).take_while(|(a, b)| a == b).count();
            let best = known_as.iter().map(|(_, p)| same(p)).max().unwrap_or(0);
            let at: BTreeSet<usize> = known_as.iter().filter(|(_, p)| same(p) == best).map(|k| k.0).collect();
            let member = Member { path, kind: Kind::Effect, bytes };
            match at.first() {
                Some(i) if best > 0 && at.len() == 1 => groups[*i].1.push(member),
                _ => other.push(member),
            }
        }
        groups.push(("other".into(), other));

        // The materials and pictures these show, if by their names they are the hero's.
        let theirs = |path: &str| SHOWN.iter().any(|s| path.starts_with(s)) && words_of(path).any(|w| names.contains(w));
        let mut taken: BTreeSet<String> = BTreeSet::new();
        for (_, files) in &mut groups {
            files.sort_by(|a, b| a.path.cmp(&b.path));
            let (mut materials, mut pictures, mut models) = (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
            for file in files.iter() {
                for used in references(&file.bytes).iter().map(|r| compiled(r)) {
                    if used.ends_with(".vmat_c") {
                        materials.insert(used);
                    } else if used.ends_with(".vmdl_c") && theirs(&used) {
                        models.insert(used);
                    }
                }
                if let Ok(effect) = data(&file.bytes) {
                    pictures.extend(pictures_of(&effect));
                }
            }
            for bytes in self.get(models).values() {
                materials.extend(references(bytes).iter().filter(|r| r.ends_with(".vmat")).map(|r| compiled(r)));
            }
            materials.retain(|p| theirs(p) && taken.insert(p.clone()));
            let mut materials: Vec<Member> = self.get(materials).into_iter().map(|(path, bytes)| Member { path, kind: Kind::Material, bytes }).collect();
            materials.sort_by(|a, b| a.path.cmp(&b.path));
            pictures.extend(materials.iter().filter_map(|m| material::read(&m.bytes).ok()).filter(|m| !m.color.is_empty()).map(|m| compiled(&m.color)));
            pictures.retain(|p| theirs(p) && taken.insert(p.clone()));
            let mut pictures: Vec<Member> = self.get(pictures).into_iter().map(|(path, bytes)| Member { path, kind: Kind::Picture, bytes }).collect();
            pictures.sort_by(|a, b| a.path.cmp(&b.path));
            files.extend(materials.into_iter().chain(pictures));
        }
        groups.retain(|g| !g.1.is_empty());
        let words = Words::names(&self.words);
        let abilities = abilities(hero).into_iter().filter_map(|(slot, ability)| Some((group_of_slot(slot)?, words.get(ability)?))).collect();
        Ok(Found { groups, names, abilities })
    }

    /// The effects of the hero that have a color.
    pub fn list(&self) -> Result<Vec<Group>, String> {
        let begun = std::time::Instant::now();
        let found = self.find()?;
        let hex = |[r, g, b]: [u8; 3]| format!("#{r:02x}{g:02x}{b:02x}");
        let shade = |rgb, stays| Shade { color: hex(rgb), stays };
        let mut out = Vec::new();
        for (id, files) in &found.groups {
            let mut effects = Vec::new();
            for file in files {
                let colors: Vec<Vec<Shade>> = match file.kind {
                    Kind::Picture => vec![colors_in(&file.bytes).into_iter().map(|c| shade(c, false)).collect()],
                    _ => match data(&file.bytes) {
                        Err(e) => {
                            log::warn!("effects: {} could not be read: {e}", file.path);
                            continue;
                        }
                        Ok(material) if file.kind == Kind::Material => tints(&material).into_iter().map(|(_, rgb)| vec![shade(bytes_of(rgb).0, false)]).collect(),
                        Ok(effect) => {
                            let strips = colors_of(&effect);
                            if plain(&effect, &strips) {
                                vec![vec![shade([255; 3], false)]]
                            } else {
                                strips.into_iter().filter(|s| !s.covered).map(|s| s.spots.into_iter().map(|s| shade(s.rgb, s.stays)).collect()).collect()
                            }
                        }
                    },
                };
                let colors: Vec<Vec<Shade>> = colors.into_iter().filter(|s| s.iter().any(|c| !c.stays)).collect();
                if !colors.is_empty() {
                    effects.push(Effect { path: file.path.clone(), name: String::new(), kind: file.kind, colors });
                }
            }
            name(&mut effects, &found.names);
            if !effects.is_empty() {
                out.push(Group { id: id.clone(), name: found.title(id), effects });
            }
        }
        log::info!("effects: {} of {} in {} group(s), in {} ms", out.iter().map(|g| g.effects.len()).sum::<usize>(), self.code, out.len(), begun.elapsed().as_millis());
        if out.is_empty() {
            return Err("the game has no effects that belong to this hero alone".into());
        }
        Ok(out)
    }

    /// The files with other colors. `colors`: by group, and [`ALL`] for those
    /// without colors of their own. `step` hears how many of the files are
    /// done, and how many there are.
    pub fn build(&self, colors: &BTreeMap<String, Recolor>, step: &dyn Fn(usize, usize)) -> Result<Vec<(String, Vec<u8>)>, String> {
        for recolor in colors.values() {
            recolor.check()?;
        }
        if colors.values().all(Recolor::is_none) {
            return Err("No color was changed.".into());
        }
        let found = self.find()?;
        let count: usize = found.groups.iter().map(|g| g.1.len()).sum();
        let mut done = 0;
        let mut out = Vec::new();
        for (id, files) in found.groups {
            let painter = colors.get(&id).or_else(|| colors.get(ALL)).and_then(|r| r.for_texture(""));
            for file in files {
                step(done, count);
                done += 1;
                let Some(painter) = &painter else { continue };
                let painted = match file.kind {
                    Kind::Effect => paint_effect(&file.bytes, painter),
                    Kind::Material => paint_material(&file.bytes, painter),
                    Kind::Picture if colors_in(&file.bytes).is_empty() => Ok(None),
                    Kind::Picture => repaint::repaint(&file.bytes, painter, repaint::On::Nothing),
                };
                match painted {
                    Ok(Some(new)) => out.push((file.path, new)),
                    Ok(None) => {}
                    Err(e) => log::warn!("effects: {} stays as it is: {e}", file.path),
                }
            }
        }
        step(count, count);
        log::info!("effects: {} of {count} file(s) of {} got other colors", out.len(), self.code);
        if out.is_empty() {
            return Err("None of these colors is in the hero's effects, so nothing would change.".into());
        }
        Ok(out)
    }
}

/// Names for the effects of a group, without the hero's name and without
/// what all of them begin with.
fn name(effects: &mut [Effect], hero: &BTreeSet<String>) {
    let words: Vec<Vec<&str>> = effects.iter().map(|e| stem(&e.path).split('_').skip_while(|w| hero.contains(*w)).filter(|w| !w.is_empty()).collect()).collect();
    let ours: Vec<&Vec<&str>> = words.iter().zip(effects.iter()).filter(|(_, e)| e.kind == Kind::Effect).map(|w| w.0).collect();
    let same = |n: usize| ours.iter().all(|w| w.len() > n + 1 && w[n] == ours[0][n]);
    let begin: Vec<&str> = if ours.len() < 2 { Vec::new() } else { (0..6).take_while(|n| same(*n)).map(|n| ours[0][n]).collect() };
    let names: Vec<String> = words
        .iter()
        .zip(effects.iter())
        .map(|(w, e)| {
            // `haze_tracer_self_illum_vmat_g_tcolor_52a5b2da` belongs to a material.
            let end = w.iter().position(|w| *w == "vmat").unwrap_or(w.len());
            let skip = if end > begin.len() && w.starts_with(&begin) { begin.len() } else { 0 };
            let text = sentence(w[skip..end].iter().map(|w| word(w)));
            if text.is_empty() { stem(&e.path).replace('_', " ") } else { text }
        })
        .collect();
    effects.iter_mut().zip(names).for_each(|(e, name)| e.name = name);
    effects.sort_by_key(|e| (e.kind as u8, e.name.to_lowercase()));
}

/// Colors a player chose for a hero's effects.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EffectsRequest {
    pub hero: String,
    pub name: String,
    /// By group, and [`ALL`].
    pub colors: BTreeMap<String, Recolor>,
    /// A picture for the library as a data URL.
    #[serde(default)]
    pub cover: Option<String>,
    /// A mod made this way before that gets these colors instead of its own.
    #[serde(default)]
    pub replace: Option<String>,
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::kv3::testing::{encode, T};
    use crate::preview::testing::{color, file};
    use crate::preview::Archive;
    use crate::recolor::{Change, Shift};
    use crate::resource::ResourceBlock;

    fn values(references: &[&str], value: T) -> Vec<u8> {
        file(references, vec![ResourceBlock { kind: *b"DATA", data: encode(&value) }])
    }

    fn rgb(r: i32, g: i32, b: i32) -> T<'static> {
        T::List(vec![T::I(r), T::I(g), T::I(b)])
    }

    fn sprites(adds: bool) -> T<'static> {
        T::Obj(vec![("_class", T::S("C_OP_RenderSprites")), ("m_nOutputBlendMode", T::S(if adds { "PARTICLE_OUTPUT_BLEND_MODE_ADD" } else { "" }))])
    }

    fn stops(colors: &[(i32, i32, i32)]) -> T<'static> {
        T::Obj(vec![("m_Stops", T::List(colors.iter().map(|c| T::Obj(vec![("m_flPosition", T::F(0.5)), ("m_Color", rgb(c.0, c.1, c.2))])).collect()))])
    }

    /// Haze with a dagger and a weapon, and Shiv with one of her effects.
    pub fn game() -> Vec<(String, Vec<u8>)> {
        let hero = |model: &'static str, abilities: Vec<(&'static str, &'static str)>| T::Obj(vec![("m_strModelName", T::S(model)), ("m_mapBoundAbilities", T::Obj(abilities.into_iter().map(|(slot, name)| (slot, T::S(name))).collect()))]);
        let heroes = T::Obj(vec![
            ("hero_haze", hero("models/heroes_staging/haze/haze.vmdl", vec![("ESlot_Weapon_Primary", "gun"), ("ESlot_Signature_1", "ability_sleep_dagger"), ("ESlot_Ability_Jump", "jump")])),
            ("hero_shiv", hero("models/heroes_staging/shiv/shiv.vmdl", vec![("ESlot_Signature_1", "shiv_dagger")])),
            // Nobody can play this one, so it owns nothing.
            ("hero_nobody", hero("models/nobody.vmdl", vec![("ESlot_Signature_1", "copy")])),
            ("hero_lash", hero("models/heroes_wip/lash/lash.vmdl", vec![("ESlot_Signature_1", "slam")])),
        ]);
        let names = |list: &[&'static str]| T::Obj(vec![("m_Particles", T::List(list.iter().map(|p| T::S(p)).collect()))]);
        let abilities = T::Obj(vec![
            ("ability_sleep_dagger", names(&["particles/abilities/haze/haze_dagger_hit.vpcf", "particles/abilities/haze/haze_dagger_fly.vpcf", "particles/generic/slow.vpcf", "particles/abilities/shiv/shiv_cut.vpcf"])),
            ("gun", names(&["particles/weapon_fx/haze/haze_tracer.vpcf"])),
            ("jump", names(&["particles/abilities/haze/haze_jump.vpcf"])),
            ("slam", names(&["particles/generic/slow.vpcf", "particles/abilities/shiv/shiv_cut.vpcf"])),
            ("shiv_dagger", names(&["particles/abilities/shiv/shiv_cut.vpcf", "particles/abilities/shiv/shiv_bleed.vpcf", "particles/abilities/haze/haze_dagger_hit.vpcf", "particles/generic/slow.vpcf"])),
            ("copy", names(&["particles/abilities/haze/haze_dagger_hit.vpcf", "particles/abilities/haze/haze_dagger_fly.vpcf", "particles/abilities/haze/haze_jump.vpcf", "particles/abilities/haze/haze_old.vpcf"])),
        ]);
        let orange = || rgb(240, 130, 40);
        let fx = |name: &str| format!("particles/abilities/haze/{name}.vpcf_c");
        vec![
            (HEROES.into(), values(&[], heroes)),
            (ABILITIES.into(), values(&[], abilities)),
            // It starts two others, and one that many use.
            (fx("haze_dagger_hit"), values(&["particles/abilities/haze/haze_dagger_hit_flash.vpcf", "particles/abilities/haze/haze_dagger_hit_dark.vpcf", "particles/generic/slow.vpcf"], T::Obj(vec![("m_Children", T::List(vec![]))]))),
            (
                fx("haze_dagger_hit_flash"),
                values(
                    &[],
                    T::Obj(vec![
                        ("m_ConstantColor", T::List(vec![T::I(9), T::I(9), T::I(9), T::I(255)])),
                        ("m_Initializers", T::List(vec![T::Obj(vec![("_class", T::S("C_INIT_RandomColor")), ("m_ColorMin", orange()), ("m_ColorMax", rgb(200, 90, 30))])])),
                        ("m_Operators", T::List(vec![T::Obj(vec![("_class", T::S("C_OP_ColorInterpolate")), ("m_ColorFade", rgb(0, 0, 0))]), T::Obj(vec![("_class", T::S("C_OP_SetVec")), ("m_InputValue", T::Obj(vec![("m_nType", T::S("PVEC_TYPE_LITERAL")), ("m_LiteralColor", rgb(1, 2, 3))]))])])),
                        ("m_Renderers", T::List(vec![sprites(true)])),
                    ]),
                ),
            ),
            (
                fx("haze_dagger_hit_dark"),
                values(
                    &[],
                    T::Obj(vec![
                        ("m_ConstantColor", T::List(vec![T::I(0), T::I(0), T::I(0), T::I(200)])),
                        ("m_Renderers", T::List(vec![T::Obj(vec![("_class", T::S("C_OP_RenderSprites")), ("m_vecTexturesInput", T::List(vec![T::Obj(vec![("m_hTexture", T::S("materials/particle/glow.vtex")), ("m_bReplaceTextureWithGradient", T::I(1)), ("m_Gradient", stops(&[(0, 0, 0), (240, 130, 40), (255, 255, 255)]))])]))])])),
                    ]),
                ),
            ),
            (fx("haze_dagger_fly"), values(&["models/abilities/haze_dagger.vmdl", "models/heroes_staging/haze/haze.vmdl"], T::Obj(vec![("m_Renderers", T::List(vec![T::Obj(vec![("_class", T::S("C_OP_RenderModels")), ("m_vecColorScale", T::Obj(vec![("m_nType", T::S("PVEC_TYPE_FLOAT_INTERP_GRADIENT")), ("m_Gradient", stops(&[(240, 130, 40), (90, 40, 10)]))]))])]))]))),
            // The game's code starts these itself.
            (fx("haze_dagger_timer"), values(&[], T::Obj(vec![("m_Renderers", T::List(vec![sprites(false)]))]))),
            (fx("haze_old"), values(&[], T::Obj(vec![("m_ConstantColor", orange())]))),
            (fx("haze_broken"), b"broken".to_vec()),
            ("particles/generic/slow.vpcf_c".into(), values(&[], T::Obj(vec![("m_ConstantColor", orange())]))),
            ("particles/abilities/shiv/shiv_cut.vpcf_c".into(), values(&[], T::Obj(vec![("m_ConstantColor", orange())]))),
            ("particles/weapon_fx/haze/haze_tracer.vpcf_c".into(), values(&["materials/particle/abilities/haze/haze_tracer.vmat"], T::Obj(vec![("m_ConstantColor", orange())]))),
            (
                "materials/particle/abilities/haze/haze_tracer.vmat_c".into(),
                values(
                    &["materials/particle/abilities/haze/haze_tracer_vmat_g_tcolor_1.vtex"],
                    T::Obj(vec![
                        ("m_textureParams", T::List(vec![T::Obj(vec![("m_name", T::S("g_tColor")), ("m_pValue", T::S("materials/particle/abilities/haze/haze_tracer_vmat_g_tcolor_1.vtex"))])])),
                        (
                            "m_vectorParams",
                            T::List(vec![
                                T::Obj(vec![("m_name", T::S("g_vColorTint1")), ("m_value", T::List(vec![T::F(1.0), T::F(1.0), T::F(1.0), T::F(0.0)]))]),
                                T::Obj(vec![("m_name", T::S("g_vSelfIllumTint1")), ("m_value", T::List(vec![T::F(2.0), T::F(1.0), T::F(0.25), T::F(0.0)]))]),
                                T::Obj(vec![("m_name", T::S("g_vScrollSpeed1")), ("m_value", T::List(vec![T::F(0.0), T::F(1.0), T::F(0.0), T::F(0.0)]))]),
                            ]),
                        ),
                    ]),
                ),
            ),
            ("materials/particle/abilities/haze/haze_tracer_vmat_g_tcolor_1.vtex_c".into(), color([240, 130, 40])),
            ("models/abilities/haze_dagger.vmdl_c".into(), values(&["models/abilities/materials/haze_blade.vmat", "models/abilities/materials/steel.vmat"], T::Obj(vec![]))),
            ("models/abilities/materials/haze_blade.vmat_c".into(), values(&[], T::Obj(vec![("m_vectorParams", T::List(vec![T::Obj(vec![("m_name", T::S("g_vColorTint")), ("m_value", T::List(vec![T::F(0.5), T::F(0.25), T::F(0.0)]))])]))]))),
        ]
    }

    fn place(code: &str) -> (tempfile::TempDir, Place) {
        let dir = tempfile::tempdir().unwrap();
        let pak = dir.path().join("pak01_dir.vpk");
        vpk::write_vpk(&pak, &game()).unwrap();
        let place = Place { game: Sources { archives: vec![Archive { dir: pak, chunks: Vec::new() }] }, words: dir.path().into(), heroes: HeroTable::builtin(), code: code.into() };
        (dir, place)
    }

    fn turned(hue: f32) -> Recolor {
        Recolor { all: Shift { hue, one: true, ..Shift::default() }, ..Recolor::default() }
    }

    #[test]
    fn a_heros_effects_come_with_their_colors() {
        let (_dir, place) = place("haze");
        let shown: Vec<String> = place
            .list()
            .unwrap()
            .iter()
            .flat_map(|g| {
                g.effects.iter().map(move |e| {
                    let colors: Vec<String> = e.colors.iter().map(|s| s.iter().map(|c| format!("{}{}", c.color, if c.stays { "!" } else { "" })).collect::<Vec<_>>().join(" ")).collect();
                    format!("{} | {} {:?} | {}", g.name, e.name, e.kind, colors.join(" / "))
                })
            })
            .collect();
        assert_eq!(
            shown,
            [
                // What the slot is called without the game's texts.
                "Ability 1 | Fly Effect | #f08228 #5a280a",
                // Black is seen here, but not in what only adds light.
                "Ability 1 | Hit dark Effect | #000000 / #000000! #f08228 #ffffff!",
                "Ability 1 | Hit flash Effect | #f08228 #c85a1e",
                "Ability 1 | Timer Effect | #ffffff",
                "Ability 1 | Blade Material | #804000",
                "Weapon | Tracer Effect | #f08228",
                "Weapon | Tracer Material | #ff8020",
                "Weapon | Tracer Picture | #f08228",
                "Other | Old Effect | #f08228",
            ]
        );
        // This one only uses what belongs to others.
        assert!(Place { code: "lash".into(), ..place }.list().unwrap_err().contains("no effects"));
    }

    #[test]
    fn each_ability_gets_colors_of_its_own() {
        let (_dir, place) = place("haze");
        let steps = std::cell::RefCell::new(Vec::new());
        // The dagger turns green, all else blue.
        let colors = BTreeMap::from([("ability1".to_string(), turned(145.0)), (ALL.to_string(), turned(260.0))]);
        let made: BTreeMap<String, Vec<u8>> = place.build(&colors, &|done, of| steps.borrow_mut().push((done, of))).unwrap().into_iter().collect();
        assert_eq!(steps.borrow().last(), Some(&(11, 11)));
        let value = |path: &str| data(&made[path]).unwrap();
        let most = |c: [u8; 3]| (0..3).max_by_key(|i| c[*i]).unwrap();
        let fx = |name: &str| value(&format!("particles/abilities/haze/{name}.vpcf_c"));
        let flash = fx("haze_dagger_hit_flash");
        assert_eq!(most(color_of(flash.at("m_Initializers").list()[0].at("m_ColorMin")).unwrap()), 1, "green");
        assert_eq!(color_of(flash.at("m_Operators").list()[0].at("m_ColorFade")), Some([0; 3]), "it still goes out");
        assert_eq!(color_of(flash.at("m_Operators").list()[1].at("m_InputValue").at("m_LiteralColor")), Some([1, 2, 3]), "that is no color");
        let table: Vec<[u8; 3]> = fx("haze_dagger_hit_dark").at("m_Renderers").list()[0].at("m_vecTexturesInput").list()[0].at("m_Gradient").at("m_Stops").list().iter().map(|s| color_of(s.at("m_Color")).unwrap()).collect();
        assert_eq!((table[0], most(table[1]), table[2]), ([0; 3], 1, [255; 3]));
        assert_eq!(most(color_of(fx("haze_old").at("m_ConstantColor")).unwrap()), 2, "blue");
        let glow: Vec<f64> = value("materials/particle/abilities/haze/haze_tracer.vmat_c").at("m_vectorParams").list()[1].at("m_value").list().iter().filter_map(Node::number).collect();
        assert!(glow[2] > 1.2 && glow[2] > glow[0] && glow[3] == 0.0, "as bright as before: {glow:?}");
        assert!(made.contains_key("materials/particle/abilities/haze/haze_tracer_vmat_g_tcolor_1.vtex_c") && made.contains_key("models/abilities/materials/haze_blade.vmat_c"));
        // Gray has no hue, and what others use stays.
        assert!(!made.keys().any(|p| p.contains("timer") || p.contains("slow") || p.contains("shiv") || p.contains("steel")));

        // White becomes pink where an effect says no color, too.
        let pink = Recolor { changes: vec![Change { from: "#ffffff".into(), to: "#ff80c0".into(), reach: 0.12, only: None, pattern: None }], ..Recolor::default() };
        let made = place.build(&BTreeMap::from([("ability1".to_string(), pink)]), &|_, _| {}).unwrap();
        assert_eq!(made.iter().map(|m| m.0.as_str()).collect::<Vec<_>>(), ["particles/abilities/haze/haze_dagger_timer.vpcf_c"]);
        let new = data(&made[0].1).unwrap();
        assert_eq!((color_of(new.at("m_ConstantColor")), new.at("m_ConstantColor").list().len()), (Some([255, 128, 192]), 4));

        let refused = |group: &str, recolor: Recolor| place.build(&BTreeMap::from([(group.to_string(), recolor)]), &|_, _| {}).unwrap_err();
        assert_eq!(refused(ALL, Recolor::default()), "No color was changed.");
        assert!(refused("ability3", turned(10.0)).contains("nothing would change"));
        assert!(refused(ALL, Recolor { all: Shift { light: f32::NAN, ..Shift::default() }, ..Recolor::default() }).contains("cannot be used"));
        assert!(Place { code: "ghost".into(), ..place }.list().unwrap_err().contains("ghost"));
    }
}
