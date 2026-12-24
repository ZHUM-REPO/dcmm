//! Hero models (`*.vmdl_c`) made before the game update of 22 January 2026.
//!
//! In that update Valve took the heroes' old animation files (`.vanmgrph`) out
//! of the game. Since then a hero moves by the animation graphs and the
//! skeleton its model names: `m_animGraph2Refs` and `m_vecNmSkeletonRefs` in
//! its `DATA` block. A skin from before that names neither, so nothing moves
//! it: it slides over the ground in the pose it was built in, and as it lacks
//! the camera's present settings and points, too, the camera is stuck.
//!
//! DCMM gives such a model what the game's own one at the same place has: the
//! names of the animations, the settings it lacks, and the points the camera,
//! the health bar and the like hang on. Its shape, materials and bones stay as
//! they are. That works because the animations are for bones by their names,
//! and Valve kept those: the bones of a skin of Haze from December 2024 are
//! those of today, but for four hoses that are turned by up to 14 degrees and
//! one bone nothing hangs on. For other heroes some bones hang on others now;
//! then the skin's are put together anew ([`crate::rig`]). Whether the skin
//! fits is checked for every model ([`misfit`]); when not, it needs an update
//! by its author.

use crate::anim::{self, placed, Bone, Stand};
use crate::kv3::{self, Node};
use crate::kv3doc::{Doc, Entry, New};
use crate::kv3text::{self, Object};
use crate::mesh::{self, Model, BONE_BYTES};
use crate::modelfix::{CURRENT_SOUNDS, LEGACY_SOUNDS};
use crate::resource::{Links, Resource, ResourceBlock};
use crate::rig::{self, From, Rig};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::ops::Range;

const GRAPHS: &str = "m_animGraph2Refs";
const SKELETONS: &str = "m_vecNmSkeletonRefs";
const TEXT: [&str; 2] = ["m_modelInfo", "m_keyValueText"];
const POINTS: &str = "m_attachments";
/// The bones of the model, and in each mesh those it lists.
const MODEL_BONES: &str = "m_modelSkeleton";
const LISTED: [&str; 2] = ["m_skeleton", "m_bones"];
/// For each mesh the numbers of its listed bones in the model, then those of
/// the bones its hitboxes are on; and where each mesh's part starts.
const TABLE: &str = "m_remappingTable";
const STARTS: &str = "m_remappingTableStarts";

const CAMERA: &str = "CitadelCameraSettings_t";
const CAMERAS: &str = "AttachmentCameraData";
/// How a hero turns, how wide it is, ...: here single settings are added, too.
const HERO: &str = "CCitadelHeroModelGameData_t";
/// The settings a hero needs, by the names of their blocks.
const SETTINGS: [&str; 7] = [CAMERA, CAMERAS, HERO, CURRENT_SOUNDS, "CitadelMuzzleSettings_t", "CitadelUnitStatusSettings_t", "CitadelModelParticleSettings_t"];
/// Where a model named its animation files before.
const OLD_GRAPHS: [&str; 5] = ["anim_graph_resource", "m_UIAnimGraph", "m_UIShopAnimGraph", "m_sAG2HeroPawnAnimGraph", "m_sAG2UIAnimGraph"];

/// The bone all others hang on. What hangs on it was turned in the updates
/// since: the camera, the aim, the zipline.
const ROOT: &str = "root_motion";
/// The camera turns around these.
const PIVOTS: [&str; 2] = ["standing_pivot", "crouching_pivot"];

/// How much of its surface may get longer by which share of its height when a
/// skin is on the bones of the game's hero (see [`rig::stretched`]). Of the
/// heroes Valve made anew, Dynamo's old body gives 0.1%, McGinnis' 0.35% and
/// Sinclair's 0.6%, which looks right in all of them.
const MOST_STRETCHED: f32 = 0.012;

/// A place on a model that something hangs on: a camera, the fire of a
/// weapon, an effect.
#[derive(Debug, Clone, PartialEq)]
struct Point {
    name: String,
    /// The bones it moves with, and how it stands seen from each.
    on: Vec<(String, Stand)>,
}

/// The points of a mesh, in the order it lists them.
fn points(mesh: &Node) -> Vec<Point> {
    let numbers = |node: &Node| node.list().iter().filter_map(|v| v.number().map(|v| v as f32)).collect::<Vec<f32>>();
    let list = mesh.at(POINTS).list().iter().map(|entry| {
        let point = entry.at("value");
        let (names, places, turns) = (point.at("m_influenceNames").list(), point.at("m_vInfluenceOffsets").list(), point.at("m_vInfluenceRotations").list());
        let count = point.at("m_nInfluences").whole().unwrap_or(1) as usize;
        let on = names.iter().zip(places).zip(turns).take(count).filter_map(|((name, place), turn)| {
            let (place, turn) = (numbers(place).try_into().ok()?, numbers(turn).try_into().ok()?);
            Some((name.text().to_string(), Stand { place, turn, scale: 1.0 }))
        });
        Point { name: point.at("m_name").text().to_string(), on: on.collect() }
    });
    list.collect()
}

/// The bones a mesh lists. A point has to hang on one of these: in every file
/// of the game each does, and not on others the model has. A mesh that lists
/// none (Infernus' flasks in his hands) has no points either.
fn listed(mesh: &Node) -> Vec<String> {
    mesh.at(LISTED[0]).at(LISTED[1]).list().iter().map(|b| b.at("m_boneName").text().to_string()).collect()
}

/// The game's own model at the same place, for a mod's to be compared with.
pub struct Present {
    data: Doc,
    links: Links,
    /// The files that move it, by their paths.
    pub moved_by: Vec<String>,
    bones: Vec<Bone>,
    /// The names of the bones its animations move, in lower case.
    moved: HashSet<String>,
    text: String,
    /// One of its meshes; all have the same points, and list their bones.
    mesh: Doc,
    points: Vec<Point>,
    listed: Vec<String>,
}

impl Present {
    /// Reads it. `other` gets the files it names, by path; `None`: this model
    /// is not one that moves by the present animations.
    pub fn read(bytes: &[u8], other: impl Fn(&str) -> Option<Vec<u8>>) -> Result<Option<Present>, String> {
        let resource = Resource::parse(bytes)?;
        let block = &resource.block("DATA").ok_or("the model has no DATA block")?.data;
        let root = kv3::read(block)?;
        let [skeleton] = root.at(SKELETONS).list() else { return Ok(None) };
        if root.at(GRAPHS).list().is_empty() {
            return Ok(None);
        }
        let path = format!("{}_c", skeleton.text());
        let skeleton = anim::skeleton(&other(&path).ok_or_else(|| format!("{path} is missing"))?)?;
        let mesh = resource.blocks.iter().filter(|b| b.is("MDAT")).find_map(|b| {
            let node = kv3::read(&b.data).ok()?;
            let points = points(&node);
            (!points.is_empty()).then(|| Some((Doc::read(&b.data).ok()?, points, listed(&node))))?
        });
        let (mesh, points, listed) = mesh.ok_or("none of the model's meshes has points")?;
        let bones = mesh::bones_of(bytes)?;
        // The skeleton may have bones that this model does without.
        let has: HashSet<String> = bones.iter().map(|b| b.name.to_ascii_lowercase()).collect();
        let moved = skeleton.bones.iter().map(|b| b.name.to_ascii_lowercase()).filter(|name| has.contains(name)).collect();
        Ok(Some(Present {
            data: Doc::read(block)?,
            links: Links::read(&resource.block("RERL").map(|b| b.data.clone()).unwrap_or_default())?,
            moved_by: Present::files(&root),
            bones,
            moved,
            text: root.at(TEXT[0]).at(TEXT[1]).text().to_string(),
            mesh,
            points,
            listed,
        }))
    }

    /// Whether the animations move the bone with this name.
    fn moves(&self, name: &str) -> bool {
        self.moved.contains(&name.to_ascii_lowercase())
    }

    /// The graphs and the skeleton the model names.
    fn names(root: &Node) -> Vec<String> {
        let graphs = root.at(GRAPHS).list().iter().map(|g| g.at("m_hGraph").text());
        graphs.chain(root.at(SKELETONS).list().iter().map(Node::text)).filter(|n| !n.is_empty()).map(str::to_string).collect()
    }

    fn files(root: &Node) -> Vec<String> {
        Present::names(root).into_iter().map(|name| format!("{}_c", name.to_ascii_lowercase())).collect()
    }
}

/// Whether a file is one that models name for how they move.
pub fn moves_models(path: &str) -> bool {
    path.ends_with(".vnmgraph_c") || path.ends_with(".vnmskel_c")
}

/// The files that move a model, by their paths.
pub fn moved_by(bytes: &[u8]) -> Result<Vec<String>, String> {
    let resource = Resource::parse(bytes)?;
    let root = kv3::read(&resource.block("DATA").ok_or("the model has no DATA block")?.data)?;
    Ok(Present::files(&root))
}

/// Whether a model has all a hero needs by itself: animations, the camera
/// with its points, and footsteps. Then the game's own need not be read.
pub fn is_whole(bytes: &[u8]) -> Result<bool, String> {
    let resource = Resource::parse(bytes)?;
    let root = kv3::read(&resource.block("DATA").ok_or("the model has no DATA block")?.data)?;
    let text = root.at(TEXT[0]).at(TEXT[1]).text();
    let Some(own) = kv3text::object(text) else { return Ok(false) };
    if Present::names(&root).is_empty() || own.get(CAMERA).is_none() || own.get(CAMERAS).is_none() || own.get(CURRENT_SOUNDS).is_none() && own.get(LEGACY_SOUNDS).is_none() {
        return Ok(false);
    }
    let asked = cameras(text, &own);
    for mesh in resource.blocks.iter().filter(|b| b.is("MDAT")) {
        let mesh = kv3::read(&mesh.data)?;
        if listed(&mesh).is_empty() {
            continue;
        }
        let have = points(&mesh);
        let has = |name: &str| have.iter().any(|p| p.name.eq_ignore_ascii_case(name));
        if !PIVOTS.iter().all(|p| has(p)) || asked.iter().any(|p| !p.starts_with("portrait_") && !has(p)) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// What a mod's model lacks of what the game's own one has.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Lack {
    /// It names no animations the game has.
    pub moves: bool,
    /// Blocks of settings, by their names.
    pub settings: Vec<String>,
    pub points: Vec<String>,
    /// Its bones hang on others than the game's do now.
    pub bones: bool,
    /// Why the game's animations do not fit it.
    pub misfit: Option<String>,
}

impl Lack {
    pub fn is_something(&self) -> bool {
        self.moves || self.bones || !self.settings.is_empty() || !self.points.is_empty()
    }
}

/// Compares a mod's model with the game's own. `gone` says of a file, by its
/// path, that neither the game nor the mod has it. `old`: it was made for an
/// older skeleton, so its bones may hang elsewhere. Otherwise other bones are
/// taken for the author's choice.
pub fn compare(bytes: &[u8], present: &Present, gone: &dyn Fn(&str) -> bool, old: bool) -> Result<Lack, String> {
    let resource = Resource::parse(bytes)?;
    let root = kv3::read(&resource.block("DATA").ok_or("the model has no DATA block")?.data)?;
    let named = Present::names(&root);
    let moves = named.is_empty() || named.iter().any(|n| gone(&format!("{n}_c")));
    let mut lack = Lack { moves, ..Lack::default() };

    let text = root.at(TEXT[0]).at(TEXT[1]).text();
    let own = if text.is_empty() { None } else { Some(kv3text::object(text).ok_or("its settings are not understood")?) };
    let has = |name: &str| own.as_ref().is_some_and(|o| o.get(name).is_some());
    let theirs = kv3text::object(&present.text).ok_or("the game's settings are not understood")?;
    let silent = !has(CURRENT_SOUNDS) && !has(LEGACY_SOUNDS);
    for name in SETTINGS.into_iter().filter(|n| theirs.get(n).is_some()) {
        let lacks = if name == CURRENT_SOUNDS { silent } else { !has(name) };
        // A model that moves gets along without most of them.
        if lacks && (moves || matches!(name, CAMERA | CURRENT_SOUNDS)) {
            lack.settings.push(name.to_string());
        }
    }

    // The points its own settings speak of, or else those of the game's.
    let asked = own.as_ref().filter(|o| o.get(CAMERAS).is_some()).map_or_else(|| cameras(&present.text, &theirs), |o| cameras(text, o));
    let needed = |name: &str| moves || PIVOTS.contains(&name) || (asked.contains(name) && !name.starts_with("portrait_"));
    let mut missing = BTreeSet::new();
    for mesh in resource.blocks.iter().filter(|b| b.is("MDAT")) {
        let mesh = kv3::read(&mesh.data)?;
        if listed(&mesh).is_empty() {
            continue;
        }
        let have = points(&mesh);
        let lacking = present.points.iter().filter(|p| needed(&p.name) && !have.iter().any(|h| h.name.eq_ignore_ascii_case(&p.name)));
        missing.extend(lacking.map(|p| p.name.clone()));
    }
    lack.points = missing.into_iter().collect();
    if old && !moves {
        lack.bones = !rig::build(&mesh::bones_of(bytes)?, &present.bones, |name| present.moves(name), &[]).is_ok_and(|rig| rig.is_same());
    }
    if moves || lack.bones {
        lack.misfit = match mesh::read(bytes, |_| None) {
            Ok(model) => misfit(&model, present),
            Err(e) => Some(format!("its shape could not be read: {e}")),
        };
    }
    Ok(lack)
}

/// The model with what it lacks.
pub fn revive(bytes: &[u8], lack: &Lack, present: &Present) -> Result<Vec<u8>, String> {
    if let Some(why) = &lack.misfit {
        return Err(why.clone());
    }
    let mut resource = Resource::parse(bytes)?;
    let place = resource.blocks.iter().position(|b| b.is("DATA")).ok_or("the model has no DATA block")?;
    let root = kv3::read(&resource.blocks[place].data)?;
    let mine = root.at(TEXT[0]).at(TEXT[1]).text();
    let text = settings(mine, &present.text, lack).ok_or("its settings are not understood")?;
    let mut data = Doc::read(&resource.blocks[place].data)?;
    data.renew()?;
    data.set(&TEXT, New::Text(&text))?;

    let skin = mesh::bones_of(bytes)?;
    let mut meshes = meshes(&resource, &root, lack, present)?;
    // Bones that its points hang on and it lacks come along.
    let wanted: Vec<String> = meshes.iter().flat_map(|m| m.new.iter().flat_map(|i| present.points[*i].on.iter().map(|(bone, _)| bone.clone()))).filter(|bone| !bone.is_empty()).collect();
    let rig = rig::build(&skin, &present.bones, |name| (lack.moves || lack.bones) && present.moves(name), &wanted)?;
    if !rig.is_same() {
        put_bones(&mut data, &rig, present)?;
    }
    let bones: Vec<Bone> = rig.joints.iter().map(|j| j.bone.clone()).collect();
    let stands = placed(&bones, |i| bones[i].rest);
    for mesh in &mut meshes {
        let block = &mut resource.blocks[mesh.block];
        let mut doc = Doc::read(&block.data)?;
        doc.renew()?;
        list_bones(&mut doc, mesh, &rig, &stands, present)?;
        hang(&mut doc, mesh, &rig, lack.moves, present)?;
        block.data = doc.to_bytes();
    }
    put_table(&mut data, &root, &meshes, &rig)?;

    let list = resource.blocks.iter().position(|b| b.is("RERL"));
    let mut links = Links::read(list.map_or(&[], |i| &resource.blocks[i].data))?;
    if lack.moves {
        data.take(&[GRAPHS], &present.data, None)?;
        data.take(&[SKELETONS], &present.data, None)?;
        links.0.retain(|(_, name)| !name.to_ascii_lowercase().ends_with(".vanmgrph"));
    }
    resource.blocks[place].data = data.to_bytes();
    let named = Present::names(&kv3::read(&resource.blocks[place].data)?);
    for (_, name) in &present.links.0 {
        let new = |text: &str| text.contains(&format!("\"{name}\""));
        if named.contains(name) || new(&text) && !new(mine) {
            links.add_from(&present.links, name);
        }
    }
    match list {
        Some(i) => resource.blocks[i].data = links.write(),
        // Other blocks are called by their number, so a new one goes last.
        None => resource.blocks.push(ResourceBlock { kind: *b"RERL", data: links.write() }),
    }

    // Read it back before it is used: nothing of this is missing any more,
    // and what it looks like is the same.
    let out = resource.to_bytes();
    let left = compare(&out, present, &|_| false, lack.bones)?;
    let still = |left: &[String], was: &[String]| left.iter().any(|name| was.contains(name));
    if left.moves || left.bones || still(&left.settings, &lack.settings) || still(&left.points, &lack.points) {
        return Err(format!("something would still be missing: {left:?}"));
    }
    if let Some(what) = difference(&mesh::read(bytes, |_| None)?, &mesh::read(&out, |_| None)?) {
        return Err(format!("the skin would not look the same: {what}"));
    }
    log::debug!(
        "health: gave a model the game's {}{} settings and {} points; {} of its bones hang elsewhere, {} are new",
        if lack.moves { "animations, " } else { "" },
        lack.settings.len(),
        lack.points.len(),
        rig.joints.iter().filter(|j| j.moved && matches!(j.from, From::Skin(_))).count(),
        rig.joints.len() - skin.len()
    );
    Ok(out)
}

/// A mesh in the file of its model.
struct Meshed {
    /// Its block, and its number in the lists of the model.
    block: usize,
    number: usize,
    points: Vec<Point>,
    /// The bones it lists, by name; those it gets are put behind them.
    listed: Vec<String>,
    /// How many of them it had.
    had: usize,
    /// The points of the game's it is to get: new ones, and those that take
    /// the place of its own (which one).
    new: Vec<usize>,
    instead: Vec<(usize, usize)>,
}

/// The meshes in a model's file, and what each is to get. When the model is
/// from before the present animations, its points on the first bone, which are
/// about the camera and the aim, become the game's own.
fn meshes(resource: &Resource, root: &Node, lack: &Lack, present: &Present) -> Result<Vec<Meshed>, String> {
    let control = resource.block("CTRL").map(|b| kv3::read(&b.data)).transpose()?.unwrap_or(Node::Null);
    let mut numbers: HashMap<usize, usize> = HashMap::new();
    for (i, entry) in control.at("embedded_meshes").list().iter().enumerate() {
        let new = !entry.has("vbib_block");
        let block = entry.at(if new { "m_nDataBlock" } else { "data_block" }).whole();
        let number = entry.at(if new { "m_nMeshIndex" } else { "mesh_index" }).whole().map_or(i, |n| n as usize);
        numbers.extend(block.map(|b| (b as usize, number)));
    }
    if root.at("m_refMeshes").list().iter().any(|path| !path.text().is_empty()) {
        return Err("its meshes are in files of their own".into());
    }
    let mut out = Vec::new();
    for (i, block) in resource.blocks.iter().enumerate().filter(|(_, b)| b.is("MDAT")) {
        let node = kv3::read(&block.data)?;
        let (points, listed) = (points(&node), listed(&node));
        if listed.is_empty() {
            continue;
        }
        let number = *numbers.get(&i).ok_or("a mesh is not in the model's list")?;
        let (mut new, mut instead) = (Vec::new(), Vec::new());
        for (k, theirs) in present.points.iter().enumerate() {
            match called(&points, &theirs.name) {
                None if lack.moves || !lack.points.is_empty() => new.push(k),
                Some(mine) if lack.moves && on_root(theirs) && on_root(&points[mine]) => instead.push((k, mine)),
                _ => {}
            }
        }
        out.push(Meshed { block: i, number, points, had: listed.len(), listed, new, instead });
    }
    Ok(out)
}

fn on_root(point: &Point) -> bool {
    !point.on.is_empty() && point.on.iter().all(|(bone, _)| bone.eq_ignore_ascii_case(ROOT))
}

fn called(points: &[Point], name: &str) -> Option<usize> {
    points.iter().position(|p| p.name.eq_ignore_ascii_case(name))
}

/// Puts the bones of a model together as `rig` says.
fn put_bones(data: &mut Doc, rig: &Rig, present: &Present) -> Result<(), String> {
    let entry = |from: From| match from {
        From::Skin(k) => Entry::Own(k),
        From::Game(k) => Entry::Other(k),
    };
    let entries: Vec<Entry> = rig.joints.iter().map(|j| entry(j.from)).collect();
    let on: Vec<Entry> = rig.joints.iter().map(|j| Entry::New(New::Int(j.bone.on.map_or(-1, |p| p as i32)))).collect();
    data.rebuild(&[MODEL_BONES, "m_nParent"], &present.data, &on)?;
    for list in ["m_boneName", "m_boneSphere", "m_nFlag", "m_bonePosParent", "m_boneRotParent", "m_boneScaleParent"] {
        data.rebuild(&[MODEL_BONES, list], &present.data, &entries)?;
    }
    for (i, joint) in rig.joints.iter().enumerate().filter(|(_, j)| j.moved && matches!(j.from, From::Skin(_))) {
        let (number, rest) = (i.to_string(), &joint.bone.rest);
        data.numbers(&[MODEL_BONES, "m_bonePosParent", &number], &rest.place)?;
        data.numbers(&[MODEL_BONES, "m_boneRotParent", &number], &rest.turn)?;
        data.set(&[MODEL_BONES, "m_boneScaleParent", &number], New::Float(rest.scale))?;
    }
    Ok(())
}

/// Adds the bones to a mesh's list that its new points hang on. `stands`:
/// where each bone of the model is.
fn list_bones(doc: &mut Doc, mesh: &mut Meshed, rig: &Rig, stands: &[Stand], present: &Present) -> Result<(), String> {
    let has = |listed: &[String], name: &str| listed.iter().any(|l| l.eq_ignore_ascii_case(name));
    let asked = mesh.new.iter().chain(mesh.instead.iter().map(|(k, _)| k)).flat_map(|k| &present.points[*k].on);
    let mut names: Vec<&str> = Vec::new();
    for (name, _) in asked.filter(|(name, _)| !name.is_empty()) {
        if !has(&mesh.listed, name) && !names.iter().any(|n| n.eq_ignore_ascii_case(name)) {
            names.push(name);
        }
    }
    if names.is_empty() && rig.is_same() {
        return Ok(());
    }
    for name in names {
        let joint = rig.find(name).ok_or_else(|| format!("it has no bone {name}"))?;
        let theirs = present.listed.iter().position(|l| l.eq_ignore_ascii_case(name)).ok_or_else(|| format!("the game's mesh does not list the bone {name}"))?;
        doc.list_take(&LISTED, None, &present.mesh, &[LISTED[0], LISTED[1], &theirs.to_string()])?;
        let number = mesh.listed.len().to_string();
        let name = &rig.joints[joint].bone.name;
        doc.set(&[LISTED[0], LISTED[1], &number, "m_boneName"], New::Text(name))?;
        doc.numbers(&[LISTED[0], LISTED[1], &number, "m_invBindPose"], &stands[joint].back().matrix())?;
        mesh.listed.push(name.clone());
    }
    // Each says which of the others is the next one up.
    for (i, name) in mesh.listed.iter().enumerate() {
        let Some(joint) = rig.find(name) else { continue };
        let up = rig.joints[joint].bone.on.and_then(|p| rig.up(p, |n| has(&mesh.listed, n)));
        doc.set(&[LISTED[0], LISTED[1], &i.to_string(), "m_parentName"], New::Text(up.map_or("", |p| &rig.joints[p].bone.name)))?;
    }
    Ok(())
}

/// Writes the numbers that the bones listed in the meshes have in the model.
fn put_table(data: &mut Doc, root: &Node, meshes: &[Meshed], rig: &Rig) -> Result<(), String> {
    if rig.is_same() && meshes.iter().all(|m| m.listed.len() == m.had) {
        return Ok(());
    }
    let whole = |list: &str| root.at(list).list().iter().map(|v| v.whole().map(|v| v as usize)).collect::<Option<Vec<usize>>>().ok_or("the model's list of bones is not understood");
    let (table, starts, now) = (whole(TABLE)?, whole(STARTS)?, rig.numbers());
    let (mut out, mut at): (Vec<usize>, Vec<usize>) = (Vec::new(), Vec::new());
    for (i, start) in starts.iter().enumerate() {
        let part = table.get(*start..starts.get(i + 1).copied().unwrap_or(table.len())).ok_or("the model's list of bones is cut off")?;
        let mut part = part.iter().map(|b| now.get(*b).copied()).collect::<Option<Vec<usize>>>().ok_or("a mesh lists a bone the model does not have")?;
        if let Some(mesh) = meshes.iter().find(|m| m.number == i) {
            if part.len() < mesh.had {
                return Err("the model's list of bones is shorter than that of a mesh".into());
            }
            // Behind its bones come those its hitboxes are on.
            let more = mesh.listed[mesh.had..].iter().map(|name| rig.find(name)).collect::<Option<Vec<usize>>>().ok_or("a new bone got lost")?;
            part.splice(mesh.had..mesh.had, more);
        }
        at.push(out.len());
        out.extend(part);
    }
    if meshes.iter().any(|m| m.number >= starts.len()) {
        return Err("a mesh is not in the model's list of bones".into());
    }
    let numbers = |all: &[usize]| all.iter().map(|v| Entry::New(New::Int(*v as i32))).collect::<Vec<_>>();
    let nothing = data.clone();
    data.rebuild(&[TABLE], &nothing, &numbers(&out))?;
    data.rebuild(&[STARTS], &nothing, &numbers(&at))
}

/// What is other about a model that is to look like this one when nothing
/// moves: the same shapes, each corner on bones of the same names that are in
/// the same places. Nothing when it does.
fn difference(one: &Model, other: &Model) -> Option<String> {
    let names = |model: &Model, mesh: &mesh::Mesh| -> Vec<(String, u8)> {
        let of = |b: &[u8; BONE_BYTES], k: usize| (u16::from_le_bytes([b[k * 2], b[k * 2 + 1]]) as usize, b[8 + k]);
        let all = mesh.bones.as_chunks::<BONE_BYTES>().0.iter().flat_map(|b| (0..4).map(|k| of(b, k)).collect::<Vec<_>>());
        all.map(|(bone, share)| (if share == 0 { String::new() } else { model.bones.get(bone).map_or_else(String::new, |b| b.name.to_ascii_lowercase()) }, share)).collect()
    };
    let (was, now) = (placed(&one.bones, |i| one.bones[i].rest), placed(&other.bones, |i| other.bones[i].rest));
    let near = |a: &Stand, b: &Stand| a.matrix().iter().zip(b.matrix()).all(|(a, b)| (a - b).abs() < 0.01);
    let there: HashMap<String, usize> = other.bones.iter().enumerate().rev().map(|(i, b)| (b.name.to_ascii_lowercase(), i)).collect();
    for (i, bone) in one.bones.iter().enumerate() {
        match there.get(&bone.name.to_ascii_lowercase()) {
            None => return Some(format!("its bone {} is gone", bone.name)),
            Some(k) if !near(&was[i], &now[*k]) => return Some(format!("its bone {} is at {:?} instead of {:?}", bone.name, now[*k].place, was[i].place)),
            Some(_) => {}
        }
    }
    if one.meshes.len() != other.meshes.len() || (&one.choices, one.shown, &one.looks) != (&other.choices, other.shown, &other.looks) {
        return Some("it has other meshes or looks".into());
    }
    let changed = one.meshes.iter().zip(&other.meshes).find(|(a, b)| (&a.name, a.mask, &a.vertices, &a.indices, &a.parts) != (&b.name, b.mask, &b.vertices, &b.indices, &b.parts) || names(one, a) != names(other, b));
    changed.map(|(mesh, _)| format!("its mesh {} is not the same", mesh.name))
}

/// The turn of the points on the first bone before the update of October 2026,
/// undone.
const TURNED: Stand = Stand { turn: [0.5; 4], place: [0.0; 3], scale: 1.0 };

/// Adds the points a mesh lacks to it. `moves`: as for [`meshes`].
fn hang(doc: &mut Doc, mesh: &Meshed, rig: &Rig, moves: bool, present: &Present) -> Result<(), String> {
    let have = &mesh.points;
    if have.is_empty() {
        // Nothing says how a list of points is stored here.
        doc.take(&[POINTS], &present.mesh, None)?;
    } else {
        for (theirs, mine) in &mesh.instead {
            doc.list_take(&[POINTS], Some(*mine), &present.mesh, &[POINTS, &theirs.to_string()])?;
        }
        for theirs in &mesh.new {
            doc.list_take(&[POINTS], None, &present.mesh, &[POINTS, &theirs.to_string()])?;
        }
    }
    // The skin may write the name of a bone in other letters.
    for (i, theirs) in mesh.new.iter().enumerate() {
        for (k, (bone, _)) in present.points[*theirs].on.iter().enumerate().filter(|(_, (bone, _))| !bone.is_empty()) {
            let own = &rig.joints[rig.find(bone).ok_or_else(|| format!("it has no bone {bone}"))?].bone.name;
            if own != bone {
                doc.set(&[POINTS, &(have.len() + i).to_string(), "value", "m_influenceNames", &k.to_string()], New::Text(own))?;
            }
        }
    }
    if moves {
        // Points only the mod has are turned with the others, if those were.
        let pairs = || have.iter().filter(|p| on_root(p)).filter_map(|p| Some((p.on[0].1, present.points[called(&present.points, &p.name)?].on.first()?.1)));
        let off = |turn: &Stand| pairs().map(|(mine, theirs)| turn.with(&mine).place.iter().zip(theirs.place).map(|(a, b)| (a - b).abs()).sum::<f32>()).sum::<f32>();
        if off(&TURNED) < off(&Stand::default()) {
            for (i, point) in have.iter().enumerate().filter(|(_, p)| on_root(p) && called(&present.points, &p.name).is_none()) {
                for (k, (_, stand)) in point.on.iter().enumerate() {
                    let (stand, point, k) = (TURNED.with(stand), i.to_string(), k.to_string());
                    doc.numbers(&[POINTS, &point, "value", "m_vInfluenceOffsets", &k], &stand.place)?;
                    doc.numbers(&[POINTS, &point, "value", "m_vInfluenceRotations", &k], &stand.turn)?;
                }
            }
        }
    }
    Ok(())
}

/// The points that the cameras of a model stand on.
fn cameras(text: &str, settings: &Object<'_>) -> BTreeSet<String> {
    let Some(list) = settings.get(CAMERAS) else { return BTreeSet::new() };
    let mut names = BTreeSet::new();
    // `attachment_name = "near_00"` in each of the list's objects.
    let tokens: Vec<&str> = list.tokens.iter().map(|(_, from, to)| &text[*from..*to]).collect();
    for part in tokens.windows(3) {
        if let ["attachment_name", "=", name] = part {
            names.insert(name.trim_matches('"').to_string());
        }
    }
    names
}

/// Why the game's animations cannot move this skin; nothing when they can.
fn misfit(model: &Model, present: &Present) -> Option<String> {
    if !model.bones.iter().any(|b| present.moves(&b.name)) {
        return Some("its bones have other names than those of the game".into());
    }
    if let Err(why) = rig::build(&model.bones, &present.bones, |name| present.moves(name), &[]) {
        return Some(why);
    }
    let longer = rig::stretched(model, &present.bones, |name| present.moves(name));
    log::debug!("health: on the game's bones the skin {} is stretched by {longer:.4} of its height", model.name);
    (longer > MOST_STRETCHED).then(|| format!("the hero's body was changed since: the skin would be stretched by {:.1}% of its height at the joints", longer * 100.0))
}

/// The settings text of a model with what it lacks added. When nothing moved
/// it, it uses the game's animations from now on, and no others.
fn settings(mine: &str, games: &str, lack: &Lack) -> Option<String> {
    let (theirs, moves) = (kv3text::object(games)?, lack.moves);
    let lacks = |name: &str| lack.settings.iter().any(|s| s == name);
    if mine.is_empty() {
        // The game's own heading, and only the settings a hero needs.
        let blocks: String = SETTINGS.iter().filter(|n| lacks(n)).filter_map(|n| theirs.get(n)).map(|m| format!("\t{}\n", &games[m.whole()])).collect();
        return Some(format!("{}{{\n{blocks}}}\n", &games[..games.find('{').filter(|_| !games.starts_with("<!--")).or_else(|| Some(games.find("-->")? + 4))?]));
    }
    let own = kv3text::object(mine)?;
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    let old = |name: &str| moves && OLD_GRAPHS.iter().any(|g| g.eq_ignore_ascii_case(name));
    // Out with the whole line, so that no empty one stays.
    let line = |from: usize, to: usize| {
        let start = mine[..from].trim_end_matches([' ', '\t']).len();
        let start = if mine[..start].ends_with('\n') { start - 1 } else { start };
        (start..to, String::new())
    };
    edits.extend(own.members.iter().filter(|m| old(m.name)).map(|m| line(m.key.start, m.value.end)));
    let mut more = String::new();
    for name in SETTINGS {
        let Some(their) = theirs.get(name) else { continue };
        let same = own.get(name).or_else(|| own.get(LEGACY_SOUNDS).filter(|_| name == CURRENT_SOUNDS));
        let Some(same) = same else {
            if lacks(name) {
                more.push_str(&format!("\t{}\n", &games[their.whole()]));
            }
            continue;
        };
        if name != HERO || !moves {
            continue;
        }
        let (at, from) = (same.value.start, their.value.start);
        let (inner, wanted) = (kv3text::object(&mine[same.value.clone()])?, kv3text::object(&games[their.value.clone()])?);
        edits.extend(inner.members.iter().filter(|m| old(m.name)).map(|m| line(at + m.key.start, at + m.value.end)));
        let added: String = wanted
            .members
            .iter()
            .filter(|w| old(w.name) || inner.get(w.name).is_none())
            .map(|w| format!("\t\t{}\n", &games[from + w.key.start..from + w.value.end]))
            .collect();
        edits.push(before(mine, at + inner.end, added));
    }
    edits.push(before(mine, own.end, more));
    edits.sort_by_key(|(range, _)| std::cmp::Reverse(range.start));
    let mut text = mine.to_string();
    for (range, new) in edits.into_iter().filter(|(range, new)| !range.is_empty() || !new.is_empty()) {
        text.replace_range(range, &new);
    }
    let fine = kv3text::object(&text).is_some();
    fine.then_some(text)
}

/// Lines to be put above the one a closing bracket stands in.
fn before(text: &str, bracket: usize, lines: String) -> (Range<usize>, String) {
    let start = text[..bracket].trim_end_matches([' ', '\t']).len();
    if text[..start].ends_with('\n') || lines.is_empty() {
        (start..start, lines)
    } else {
        (bracket..bracket, format!("\n{lines}"))
    }
}

/// Small heroes for tests here and in the manager.
#[cfg(test)]
pub(crate) mod testing {
    use super::*;
    use crate::kv3::testing::{encode, T};
    use crate::mesh::testing::{model, Sheet};
    use crate::preview::testing::file;

    pub const GRAPH: &str = "animgraphs/hero.vnmgraph+haze.vnmgraph";
    pub const SKELETON: &str = "models/heroes_staging/haze/haze.vnmskel";
    pub(crate) const SOUNDS: &str = "scripts/tagged_sounds/haze_anim_sounds.vdata";
    /// Name, the one it hangs on, where it is on that one.
    pub const BONES: [Boned; 5] = [("root_motion", -1, [0.0; 3]), ("pelvis", 0, [0.0, 0.0, 40.0]), ("head", 1, [0.0, 0.0, 30.0]), ("attachWorld", 0, [0.0, 0.0, 2.0]), ("hand_R", 1, [10.0, 0.0, 0.0])];

    pub type Boned<'a> = (&'a str, i32, [f32; 3]);
    pub type Hung<'a> = (&'a str, &'a str, [f32; 3], [f32; 4]);
    pub const STRAIGHT: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
    /// How the points on the first bone were turned before.
    pub(crate) const BEFORE: [f32; 4] = [-0.5, -0.5, -0.5, 0.5];

    fn numbers<'a>(all: &[f32]) -> T<'a> {
        T::List(all.iter().map(|v| T::F(*v)).collect())
    }

    /// A model with a body. `moves`: it names the animations of today.
    pub fn hero(bones: &[Boned], moves: bool, text: &str, points: &[Hung]) -> Vec<u8> {
        let sheets = [("body", 0.0), ("hat", 80.0)].map(|(name, height)| Sheet { name, mask: 1, detail: 1, material: "m/skin.vmat", height });
        let bytes = model(&sheets, &["default_@0"], 1, &[("default", &["m/skin.vmat"])]);
        let mut resource = Resource::parse(&bytes).unwrap();
        let list = |each: &dyn Fn(&Boned) -> T<'static>| T::List(bones.iter().map(each).collect());
        let hung = points.iter().map(|(name, bone, place, turn)| {
            let value = vec![
                ("m_name", T::S(name)),
                ("m_influenceNames", T::List(vec![T::S(bone), T::S("")])),
                ("m_vInfluenceOffsets", T::List(vec![numbers(place), numbers(&[0.0; 3])])),
                ("m_vInfluenceRotations", T::List(vec![numbers(turn), numbers(&STRAIGHT)])),
                ("m_nInfluences", T::I(1)),
            ];
            T::Obj(vec![("key", T::S(name)), ("value", T::Obj(value))])
        });
        // Only those are listed that something hangs on. Behind them in the
        // table comes the bone of a hitbox.
        let used: Vec<usize> = (0..bones.len()).filter(|i| bones[*i].1 < 0 || points.iter().any(|p| p.1 == bones[*i].0)).collect();
        let listed = used.iter().map(|i| T::Obj(vec![("m_boneName", T::S(bones[*i].0)), ("m_parentName", T::S("")), ("m_invBindPose", numbers(&[0.0; 12])), ("m_flSphereRadius", T::F(0.0))]));
        let mesh = Doc::read(&encode(&T::Obj(vec![(POINTS, T::List(hung.collect())), ("m_skeleton", T::Obj(vec![("m_bones", T::List(listed.collect()))]))]))).unwrap();
        let part: Vec<usize> = used.iter().copied().chain([bones.len() - 1]).collect();
        let mut members = vec![
            (TABLE, T::List(part.iter().chain(&part).map(|v| T::I(*v as i32)).collect())),
            (STARTS, T::List(vec![T::I(0), T::I(part.len() as i32)])),
            (
                "m_modelSkeleton",
                T::Obj(vec![
                    ("m_boneName", T::List(bones.iter().map(|b| T::S(b.0)).collect())),
                    ("m_nParent", list(&|b| T::I(b.1))),
                    ("m_bonePosParent", list(&|b| numbers(&b.2))),
                    ("m_boneRotParent", list(&|_| numbers(&STRAIGHT))),
                    ("m_boneScaleParent", list(&|_| T::F(1.0))),
                    ("m_boneSphere", list(&|_| T::F(0.0))),
                    ("m_nFlag", list(&|b| T::I(b.0.len() as i32))),
                ]),
            ),
            ("m_modelInfo", T::Obj(vec![("m_keyValueText", T::S(text))])),
        ];
        if moves {
            members.push((GRAPHS, T::List(vec![T::Obj(vec![("m_sIdentifier", T::S("")), ("m_hGraph", T::S(GRAPH))])])));
            members.push((SKELETONS, T::List(vec![T::S(SKELETON)])));
        }
        let names: Vec<&str> = members.iter().map(|m| m.0).collect();
        let data = Doc::read(&encode(&T::Obj(members))).unwrap();
        for block in &mut resource.blocks {
            let mut doc = match &block.kind {
                b"MDAT" | b"DATA" => Doc::read(&block.data).unwrap(),
                _ => continue,
            };
            if block.is("MDAT") {
                doc.take(&[POINTS], &mesh, None).unwrap();
                doc.take(&["m_skeleton"], &mesh, None).unwrap();
            } else {
                names.iter().for_each(|name| drop(doc.take(&[*name], &data, None).unwrap()));
            }
            block.data = doc.to_bytes();
        }
        let mut names = vec!["m/skin.vmat"];
        names.extend(if moves { vec![GRAPH, SKELETON, SOUNDS] } else { vec!["models/heroes_staging/haze/haze.vanmgrph"] });
        file(&names, resource.blocks)
    }

    pub fn skeleton() -> Vec<u8> {
        // The game's own model lacks the last one.
        anim::testing::skeleton(&[&BONES[..], &[("weapon", 4, [1.0, 0.0, 0.0])]].concat())
    }

    /// The settings of the game's own model.
    pub const TODAY: &str = "<!-- kv3 encoding:text -->\n{\n\tCitadelUnitStatusSettings_t = \n\t{\n\t\tm_strUnitStatusAttachmentName = \"healthbar\"\n\t}\n\tTaggedSoundSettings_t = \n\t{\n\t\tm_taggedSounds = \n\t\t[\n\t\t\tresource:\"scripts/tagged_sounds/haze_anim_sounds.vdata\",\n\t\t]\n\t}\n\tCitadelCameraSettings_t = \n\t{\n\t\tm_flCameraBackOffset = 103.0\n\t}\n\tparticle_cfg_list = [  ]\n\tCCitadelHeroModelGameData_t = \n\t{\n\t\tm_UIAnimGraph = resource:\"\"\n\t\tm_flTurnDuration = 0.5\n\t\tm_flStepHeight = 32.0\n\t}\n\tAttachmentCameraData = \n\t[\n\t\t{\n\t\t\tcamera_name = \"\"\n\t\t\tattachment_name = \"near_00\"\n\t\t\tfov = 90\n\t\t},\n\t\t{\n\t\t\tcamera_name = \"\"\n\t\t\tattachment_name = \"portrait_camera_attach\"\n\t\t\tfov = 54\n\t\t},\n\t]\n}\n";
    pub const POINTS_TODAY: [Hung; 7] = [
        ("aim", "root_motion", [0.0, 0.0, 60.0], STRAIGHT),
        ("standing_pivot", "root_motion", [0.0, 0.0, 86.0], STRAIGHT),
        ("crouching_pivot", "root_motion", [0.0, 0.0, 57.0], STRAIGHT),
        ("near_00", "root_motion", [-16.0, -17.0, 86.0], STRAIGHT),
        ("healthbar", "head", [0.0, 0.0, 9.0], STRAIGHT),
        ("palm_R", "hand_R", [1.0, 0.0, 0.0], STRAIGHT),
        ("portrait_camera_attach", "attachWorld", [5.0, 0.0, 1.0], STRAIGHT),
    ];
    /// The settings of a skin from December 2024.
    pub const YESTERDAY: &str = "<!-- kv3 encoding:text -->\n{\n\tcamera_settings = { camera_back_offset = 135.0 }\n\tCCitadelHeroModelGameData_t = \n\t{\n\t\tm_UIAnimgraph = resource:\"models/heroes_staging/haze/ui_haze.vanmgrph\"\n\t\tm_flTurnDuration = 1.0\n\t}\n\tanim_graph_resource = resource:\"models/heroes_staging/haze/haze.vanmgrph\"\n}\n";

    pub fn today() -> Vec<u8> {
        hero(&BONES, true, TODAY, &POINTS_TODAY)
    }

    /// A skin from before the present animations: it lacks a bone nothing
    /// hangs on, and has one, a point on the first bone and one in its hand
    /// that the game's model does not have. Its meshes do not list its head.
    pub fn yesterday() -> Vec<u8> {
        let bones = [BONES[0], BONES[1], BONES[2], ("hand_R", 1, BONES[4].2), ("braid", 2, [0.0, -3.0, 0.0])];
        hero(&bones, false, YESTERDAY, &[("Aim", "root_motion", [0.0, 60.0, 0.0], BEFORE), ("sparkle", "root_motion", [1.0, 2.0, 3.0], STRAIGHT), ("palm_R", "hand_R", [2.0, 0.0, 0.0], STRAIGHT)])
    }

    pub fn present() -> Present {
        Present::read(&today(), |path| (path == format!("{SKELETON}_c")).then(skeleton)).unwrap().unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::testing::*;
    use super::*;

    fn part(bytes: &[u8], kind: &str) -> Node {
        kv3::read(&Resource::parse(bytes).unwrap().block(kind).unwrap().data).unwrap()
    }

    fn text(bytes: &[u8]) -> String {
        part(bytes, "DATA").at(TEXT[0]).at(TEXT[1]).text().to_string()
    }

    fn point(bytes: &[u8], name: &str) -> (String, Vec<f32>, Vec<f32>) {
        let found = points(&part(bytes, "MDAT")).into_iter().find(|p| p.name.eq_ignore_ascii_case(name)).unwrap_or_else(|| panic!("no {name}"));
        let tidy = |all: &[f32]| all.iter().map(|v| (v * 1000.0).round() / 1000.0 + 0.0).collect();
        (found.on[0].0.clone(), tidy(&found.on[0].1.place), tidy(&found.on[0].1.turn))
    }

    #[test]
    fn a_skin_that_nothing_moves_gets_the_games_animations() {
        let (old, present) = (yesterday(), present());
        assert_eq!((is_whole(&old), is_whole(&today()), moved_by(&old)), (Ok(false), Ok(true), Ok(Vec::new())));
        assert_eq!(moved_by(&today()).unwrap(), [format!("{GRAPH}_c"), format!("{SKELETON}_c")]);
        let lack = compare(&old, &present, &|_| false, false).unwrap();
        assert!(lack.moves && lack.misfit.is_none(), "{lack:?}");
        assert_eq!(lack.settings, [CAMERA, CAMERAS, CURRENT_SOUNDS, "CitadelUnitStatusSettings_t"]);
        assert_eq!(lack.points, ["crouching_pivot", "healthbar", "near_00", "portrait_camera_attach", "standing_pivot"]);

        let new = revive(&old, &lack, &present).unwrap();
        assert!(!compare(&new, &present, &|_| false, false).unwrap().is_something() && is_whole(&new).unwrap());
        assert_eq!(moved_by(&new), moved_by(&today()));
        // Its settings: those of the game it lacked, its own as they were, and no files that are gone.
        let settings = text(&new);
        for has in ["camera_settings = { camera_back_offset = 135.0 }", "\t\tm_flTurnDuration = 1.0\n\t\tm_UIAnimGraph = resource:\"\"\n\t\tm_flStepHeight = 32.0\n\t}\n", "\tCitadelCameraSettings_t = \n\t{\n\t\tm_flCameraBackOffset = 103.0\n\t}\n", "attachment_name = \"near_00\""] {
            assert!(settings.contains(has), "{has} is not in {settings}");
        }
        assert!(!settings.contains("vanmgrph") && !settings.contains("particle_cfg_list") && settings.ends_with("}\n}\n"), "{settings}");
        // What is about the camera and the aim is the game's, what is only its own is turned with it.
        assert_eq!(point(&new, "aim"), ("root_motion".into(), vec![0.0, 0.0, 60.0], STRAIGHT.to_vec()));
        assert_eq!(point(&new, "sparkle"), ("root_motion".into(), vec![3.0, 1.0, 2.0], vec![0.5; 4]));
        assert_eq!(point(&new, "palm_R").1, [2.0, 0.0, 0.0], "its own hand");
        assert_eq!(point(&new, "healthbar"), ("head".into(), vec![0.0, 0.0, 9.0], STRAIGHT.to_vec()));
        assert_eq!(point(&new, "portrait_camera_attach"), ("attachWorld".into(), vec![5.0, 0.0, 1.0], STRAIGHT.to_vec()));
        // The skin got the bone it lacked, and its meshes list what their
        // points hang on, in front of the bones their hitboxes are on.
        let skeleton = part(&new, "DATA").at(MODEL_BONES).clone();
        let texts = |list: &Node| list.list().iter().map(|v| v.text().to_string()).collect::<Vec<_>>();
        let whole = |list: &Node| list.list().iter().map(|v| v.number().unwrap() as i64).collect::<Vec<_>>();
        assert_eq!(texts(skeleton.at("m_boneName")), ["root_motion", "pelvis", "head", "hand_R", "braid", "attachWorld"]);
        assert_eq!((whole(skeleton.at("m_nParent")), whole(skeleton.at("m_nFlag"))), (vec![-1, 0, 1, 1, 2, 0], vec![11, 6, 4, 6, 5, 11]));
        assert_eq!(listed(&part(&new, "MDAT")), ["root_motion", "hand_R", "head", "attachWorld"]);
        assert_eq!((whole(part(&new, "DATA").at(TABLE)), whole(part(&new, "DATA").at(STARTS))), (vec![0, 3, 2, 5, 4, 0, 3, 2, 5, 4], vec![0, 5]));
        let head = part(&new, "MDAT").at("m_skeleton").at("m_bones").list()[2].clone();
        assert_eq!((head.at("m_parentName").text(), whole(head.at("m_invBindPose"))), ("root_motion", vec![1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, -70]));
        // Every mesh has them, and the list of files names the new ones.
        let resource = Resource::parse(&new).unwrap();
        assert!(resource.blocks.iter().filter(|b| b.is("MDAT")).all(|b| points(&kv3::read(&b.data).unwrap()).len() == 8));
        let files: Vec<String> = Links::read(&resource.block("RERL").unwrap().data).unwrap().0.into_iter().map(|l| l.1).collect();
        assert_eq!(files.len(), 4, "{files:?}");
        assert!([GRAPH, SKELETON, SOUNDS, "m/skin.vmat"].iter().all(|f| files.iter().any(|n| n == f)), "{files:?}");
        assert_eq!(difference(&mesh::read(&old, |_| None).unwrap(), &mesh::read(&new, |_| None).unwrap()), None);
    }

    #[test]
    fn animations_that_are_gone_are_replaced() {
        let (skin, present) = (hero(&BONES, true, TODAY, &POINTS_TODAY), present());
        assert!(!compare(&skin, &present, &|_| false, false).unwrap().is_something());
        let lack = compare(&skin, &present, &|f| f.ends_with(".vnmskel_c"), false).unwrap();
        assert!(lack.moves && lack.settings.is_empty() && lack.points.is_empty() && lack.misfit.is_none(), "{lack:?}");
        assert_eq!(text(&revive(&skin, &lack, &present).unwrap()).matches("m_UIAnimGraph").count(), 1);
    }

    #[test]
    fn a_skin_that_moves_only_gets_what_the_camera_and_the_footsteps_need() {
        let present = present();
        let settings = "{ CCitadelHeroModelGameData_t = { m_flTurnDuration = 1.0 } }";
        let skin = hero(&BONES, true, settings, &POINTS_TODAY[..2]);
        assert_eq!(is_whole(&skin), Ok(false));
        let lack = compare(&skin, &present, &|_| false, false).unwrap();
        assert_eq!(lack, Lack { settings: vec![CAMERA.into(), CURRENT_SOUNDS.into()], points: vec!["crouching_pivot".into(), "near_00".into()], ..Lack::default() });
        let new = revive(&skin, &lack, &present).unwrap();
        let text = text(&new);
        assert!(text.contains("{ m_flTurnDuration = 1.0 }") && text.contains("m_flCameraBackOffset = 103.0") && text.contains(SOUNDS), "{text}");
        assert_eq!(point(&new, "crouching_pivot").1, [0.0, 0.0, 57.0]);
        // The cameras it speaks of itself are the ones it has to have.
        let own = "{ CitadelCameraSettings_t = {} TaggedSoundSettings_t = {} AttachmentCameraData = [ { attachment_name = \"far_00\" }, { attachment_name = \"portrait_camera\" } ] }";
        let skin = hero(&BONES, true, own, &[POINTS_TODAY[1], POINTS_TODAY[2], ("far_00", "head", [0.0; 3], STRAIGHT)]);
        assert_eq!((is_whole(&skin), compare(&skin, &present, &|_| false, false).unwrap()), (Ok(true), Lack::default()));
        // What cannot be put right with the rest is left as it is.
        let some = Lack { settings: vec![CURRENT_SOUNDS.into()], ..Lack::default() };
        let skin = hero(&BONES, true, settings, &POINTS_TODAY[..2]);
        let new = revive(&skin, &some, &present).unwrap();
        assert_eq!(points(&part(&new, "MDAT")).len(), 2);
        assert_eq!(compare(&new, &present, &|_| false, false).unwrap(), Lack { settings: vec![CAMERA.into()], points: lack.points, ..Lack::default() });
        // Without any points all of the game's come in.
        let bare = hero(&BONES, true, own, &[]);
        let new = revive(&bare, &compare(&bare, &present, &|_| false, false).unwrap(), &present).unwrap();
        assert_eq!(points(&part(&new, "MDAT")).len(), POINTS_TODAY.len());
    }

    #[test]
    fn bones_that_do_not_fit_are_named() {
        let present = present();
        let why = |bones: &[Boned]| {
            let skin = hero(bones, false, YESTERDAY, &[]);
            let lack = compare(&skin, &present, &|_| false, false).unwrap();
            if let Some(why) = &lack.misfit {
                assert_eq!(revive(&skin, &lack, &present).unwrap_err(), *why);
            }
            lack.misfit.unwrap_or_default()
        };
        assert_eq!(why(&BONES), "");
        assert!(why(&[("bip01", -1, [0.0; 3])]).contains("other names"));
        // A name in other letters is the same one.
        let mut bones = BONES;
        bones[2].0 = "Head";
        assert_eq!(why(&bones), "");
        // The head hangs on the braid, and in the game the braid's end on the head.
        let mut round = present;
        round.bones.push(Bone { name: "braid".into(), on: Some(2), rest: Stand::default() });
        round.moved.insert("braid".into());
        let skin = hero(&[BONES[0], BONES[1], ("braid", 1, [0.0; 3]), ("head", 2, [0.0; 3])], false, YESTERDAY, &[]);
        assert!(compare(&skin, &round, &|_| false, false).unwrap().misfit.is_none(), "both hang where the game's do");
        round.moved.remove("head");
        assert!(compare(&skin, &round, &|_| false, false).unwrap().misfit.unwrap().contains("circle"));
    }

    #[test]
    fn bones_are_hung_where_the_games_hang() {
        let present = present();
        // The head hangs on the first bone, the hips are on their own, and it writes the hand in other letters.
        let bones = [("pelvis", -1, [0.0, 0.0, 40.0]), ("Hand_R", 0, [10.0, 0.0, 0.0]), ("root_motion", -1, [0.0; 3]), ("head", 2, [0.0, 0.0, 70.0]), ("braid", 3, [0.0, -3.0, 0.0])];
        let skin = hero(&bones, false, YESTERDAY, &[("aim", "root_motion", [0.0, 60.0, 0.0], BEFORE), ("spark", "braid", [1.0, 0.0, 0.0], STRAIGHT)]);
        let lack = compare(&skin, &present, &|_| false, false).unwrap();
        assert_eq!(lack.misfit, None);
        let new = revive(&skin, &lack, &present).unwrap();
        let skeleton = part(&new, "DATA").at(MODEL_BONES).clone();
        let names: Vec<String> = skeleton.at("m_boneName").list().iter().map(|v| v.text().to_string()).collect();
        assert_eq!(names, ["root_motion", "pelvis", "Hand_R", "head", "braid", "attachWorld"]);
        let numbers = |list: &str| skeleton.at(list).list().iter().map(|v| v.number().unwrap() as i64).collect::<Vec<_>>();
        assert_eq!((numbers("m_nParent"), numbers("m_nFlag")), (vec![-1, 0, 1, 1, 3, 0], vec![11, 6, 6, 4, 5, 11]));
        let place = |i: usize| skeleton.at("m_bonePosParent").list()[i].list().iter().map(|v| v.number().unwrap()).collect::<Vec<_>>();
        assert_eq!((place(1), place(3), place(4)), (vec![0.0, 0.0, 40.0], vec![0.0, 0.0, 30.0], vec![0.0, -3.0, 0.0]));
        // The meshes and their hitboxes still speak of the same bones.
        let table: Vec<String> = part(&new, "DATA").at(TABLE).list().iter().map(|v| names[v.whole().unwrap() as usize].clone()).collect();
        assert_eq!(table[..6], ["pelvis", "root_motion", "braid", "head", "Hand_R", "attachWorld"].map(String::from)[..]);
        assert_eq!((table[6].as_str(), table.len()), ("braid", 14));
        assert_eq!(point(&new, "palm_R").0, "Hand_R");
        let up: Vec<String> = part(&new, "MDAT").at("m_skeleton").at("m_bones").list().iter().map(|b| b.at("m_parentName").text().to_string()).collect();
        assert_eq!(up, ["root_motion", "", "head", "pelvis", "pelvis", "root_motion"]);
        assert_eq!(difference(&mesh::read(&skin, |_| None).unwrap(), &mesh::read(&new, |_| None).unwrap()), None);
        // Another place of a bone, or another shape, is no longer the same.
        let mut moved = mesh::read(&new, |_| None).unwrap();
        moved.bones[3].rest.place[2] += 0.1;
        assert!(difference(&mesh::read(&skin, |_| None).unwrap(), &moved).unwrap().contains("bone head"));
    }

    #[test]
    fn settings_are_put_together_in_any_shape() {
        // No settings at all: the game's own, under its heading.
        let lack = |moves: bool| Lack { moves, settings: SETTINGS.map(String::from).to_vec(), ..Lack::default() };
        let all = settings("", TODAY, &lack(true)).unwrap();
        assert!(all.starts_with("<!-- kv3 encoding:text -->\n{\n\tCitadelCameraSettings_t") && !all.contains("particle_cfg_list"), "{all}");
        assert!(kv3text::object(&all).unwrap().members.len() == 5);
        // On a single line; the sounds under their old name stay, they are renamed elsewhere.
        let line = settings("{ CitadelTaggedSoundSettings_t = { m_taggedSounds = [] } anim_graph_resource = null }", TODAY, &lack(true)).unwrap();
        assert!(line.starts_with("{ CitadelTaggedSoundSettings_t = { m_taggedSounds = [] }") && !line.contains("anim_graph") && line.matches("TaggedSoundSettings_t").count() == 1, "{line}");
        // One that moves keeps the files it names.
        let kept = settings("{\n\tanim_graph_resource = null\n}\n", TODAY, &lack(false)).unwrap();
        assert!(kept.contains("anim_graph_resource = null\n\tCitadelCameraSettings_t"), "{kept}");
        assert_eq!(settings("{ a = \"\"\"b\"\"\" }", TODAY, &lack(true)), None);
        assert_eq!(settings(TODAY, TODAY, &lack(false)).as_deref(), Some(TODAY));
    }

    #[test]
    fn other_models_of_the_game_are_not_compared_with() {
        let plain = hero(&BONES, false, YESTERDAY, &POINTS_TODAY);
        assert!(Present::read(&plain, |_| None).unwrap().is_none());
        assert!(Present::read(&today(), |_| None).err().unwrap().contains("haze.vnmskel_c is missing"));
        assert!(moves_models("a/b.vnmgraph+c.vnmgraph_c") && moves_models("a/b.vnmskel_c") && !moves_models("a/b.vmdl_c"));
    }
}
