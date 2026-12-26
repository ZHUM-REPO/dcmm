//! Puts together what the 3D preview shows: a model from a mod or from the
//! game, with its materials and textures. Files come from the mod first and
//! from the game's own archive where the mod has none, which is how the game
//! itself looks for them.
//!
//! The result is one block of bytes for the window: `DCM3`, the length of a
//! JSON description, the description, and then the vertices, triangles and
//! pictures it points into.

use crate::cloth::{self, Cloth};
use crate::ground::{self, Ground, Lay};
use crate::heromodels::{self, Former};
use crate::kv3::Node;
use crate::material::{self, Material};
use crate::mesh::{self, Model};
use crate::resource::Resource;
use crate::tables;
use crate::texture::{self, Keep, Picture};
use crate::vpk;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::PathBuf;

/// Larger files are not looked at; the largest hero model has 12 MB, the
/// largest texture 90 MB.
const MAX_FILE: u64 = 256 * 1024 * 1024;
/// Bytes of pictures one preview may hold; they are made smaller until they fit.
const MAX_PICTURES: usize = 96 * 1024 * 1024;

/// A VPK the files are looked for in.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Archive {
    pub dir: PathBuf,
    /// Its numbered parts; empty when they lie beside it under the usual names.
    pub chunks: Vec<PathBuf>,
    /// It is the game's, not a mod's.
    pub game: bool,
}

impl Archive {
    /// One whose numbered parts lie beside it.
    pub fn at(dir: PathBuf) -> Archive {
        Archive { dir, ..Archive::default() }
    }

    /// One of the game itself.
    pub fn of_game(dir: PathBuf) -> Archive {
        Archive { game: true, ..Archive::at(dir) }
    }
}

/// Where the files of a preview come from, the first that has one wins.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sources {
    pub archives: Vec<Archive>,
}

impl Sources {
    /// Those of the game alone, without the ones of mods.
    pub(crate) fn game(&self) -> Sources {
        Sources { archives: self.archives.iter().filter(|a| a.game).cloned().collect() }
    }

    /// Reads one file.
    pub(crate) fn one(&self, name: &str) -> Option<Vec<u8>> {
        self.get(&BTreeSet::from([name.to_string()])).remove(name).map(|f| f.1)
    }

    /// The paths of all files in folders that `folder` accepts (folder, kind).
    pub(crate) fn names(&self, folder: impl Fn(&str, &str) -> bool) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        for archive in &self.archives {
            match vpk::list_in(&archive.dir, &folder) {
                Ok(entries) => out.extend(entries.into_iter().map(|e| e.path)),
                Err(e) => log::warn!("preview: {} could not be read: {e}", archive.dir.display()),
            }
        }
        out
    }

    /// Reads files by path, each with the number of the archive it was in.
    pub(crate) fn get(&self, names: &BTreeSet<String>) -> HashMap<String, (usize, Vec<u8>)> {
        let mut found: HashMap<String, (usize, Vec<u8>)> = HashMap::new();
        for (number, archive) in self.archives.iter().enumerate() {
            let open: Vec<String> = names.iter().filter(|n| !found.contains_key(*n)).cloned().collect();
            if open.is_empty() {
                break;
            }
            let part = |i: u16| if archive.chunks.is_empty() { vpk::chunk_beside(&archive.dir, i) } else { archive.chunks.get(i as usize).cloned() };
            match vpk::read_named(&archive.dir, part, &open, MAX_FILE) {
                Ok(files) => found.extend(files.into_iter().map(|(path, bytes)| (path, (number, bytes)))),
                Err(e) => log::warn!("preview: {} could not be read: {e}", archive.dir.display()),
            }
        }
        found
    }
}

/// What the model is shown with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum With {
    /// The mod alone, on top of the game.
    Mod,
    /// Every mod that is on in the active profile, in load order.
    All,
    /// The game without mods.
    Game,
}

/// One VPK of a mod, as far as models are concerned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unit {
    pub number: usize,
    pub archive: Archive,
    /// Its files below `models/`, `materials/` and `particles/`.
    pub files: Vec<String>,
}

/// A model there is something to see of.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Shown {
    /// `models/heroes_staging/haze/haze.vmdl`
    pub path: String,
    pub name: String,
    /// The VPKs of the mod that change it, by number.
    pub units: Vec<usize>,
    /// The mod brings the model. Otherwise it is the game's, and the mod
    /// changes what is painted on it.
    pub own: bool,
    /// The game has a model of this name, to compare with.
    pub in_game: bool,
    pub hero: bool,
    pub size: u64,
    /// A hero's model that stays as the game has it: the mod changes effects of the hero.
    pub effects_only: bool,
}

/// More are not listed; a pack of props can hold hundreds.
const MAX_SHOWN: usize = 60;
/// Game models looked at to find those a mod without models repaints.
const MAX_REPAINTED: usize = 24;

/// The files a compiled resource refers to (its `RERL` block).
pub(crate) fn references(bytes: &[u8]) -> Vec<String> {
    let Ok(resource) = Resource::parse(bytes) else { return Vec::new() };
    let Some(block) = resource.block("RERL") else { return Vec::new() };
    let b = &block.data;
    let word = |at: usize| b.get(at..at + 4).map(|v| u32::from_le_bytes([v[0], v[1], v[2], v[3]]) as usize);
    let (Some(start), Some(count)) = (word(0), word(4)) else { return Vec::new() };
    (0..count.min(4096))
        .filter_map(|i| {
            // An id of eight bytes, then how far on the name is.
            let at = start + i * 16 + 8;
            let from = at + word(at)?;
            let text = b.get(from..)?;
            let end = text.iter().position(|c| *c == 0)?;
            Some(String::from_utf8_lossy(&text[..end]).replace('\\', "/").to_ascii_lowercase())
        })
        .collect()
}

/// `models/heroes_staging/haze/` for a file anywhere below it.
fn folder_of(path: &str) -> Option<&str> {
    let mut ends = path.match_indices('/').map(|(i, _)| i + 1);
    path.starts_with("models/").then(|| ends.nth(2)).flatten().map(|end| &path[..end])
}

fn note(out: &mut Vec<Shown>, path: &str, unit: usize, own: bool) {
    let path = path.trim_end_matches("_c").to_string();
    if let Some(shown) = out.iter_mut().find(|m| m.path == path) {
        shown.own |= own;
        if !shown.units.contains(&unit) {
            shown.units.push(unit);
        }
        return;
    }
    let name = path.rsplit('/').next().unwrap_or(&path).trim_end_matches(".vmdl").to_string();
    let hero = crate::modelfix::is_hero_model(&format!("{path}_c"));
    out.push(Shown { path, name, units: vec![unit], own, in_game: false, hero, size: 0, effects_only: false });
}

/// The models a mod changes: those it brings, and for the folders it has only
/// materials or textures for, the game's models that wear them.
pub fn models(units: &[Unit], game: &Sources) -> Vec<Shown> {
    let mut out: Vec<Shown> = Vec::new();
    let mut painted: Vec<(usize, HashSet<&str>, HashSet<&str>)> = Vec::new();
    for unit in units {
        let models: Vec<&String> = unit.files.iter().filter(|f| f.ends_with(".vmdl_c")).collect();
        let with_models: HashSet<&str> = models.iter().filter_map(|m| folder_of(m)).collect();
        for model in models {
            note(&mut out, model, unit.number, true);
        }
        let paint = || unit.files.iter().filter(|f| f.ends_with(".vmat_c") || f.ends_with(".vtex_c")).map(String::as_str);
        let folders: HashSet<&str> = paint().filter_map(folder_of).filter(|f| !with_models.contains(f)).collect();
        if !folders.is_empty() {
            painted.push((unit.number, folders, paint().collect()));
        }
    }

    // What the game has in the folders in question.
    let own: Vec<String> = out.iter().map(|m| format!("{}_c", m.path)).collect();
    let folders: HashSet<&str> = own.iter().filter_map(|m| folder_of(m)).chain(painted.iter().flat_map(|p| p.1.iter().copied())).collect();
    let mut stock: HashMap<String, u64> = HashMap::new();
    if let (Some(archive), false) = (game.archives.first(), folders.is_empty()) {
        let below = |folder: &str, ext: &str| ext == "vmdl_c" && folder_of(&format!("{folder}/")).is_some_and(|f| folders.contains(f));
        match vpk::list_in(&archive.dir, below) {
            Ok(list) => stock = list.into_iter().map(|e| (e.path, e.size)).collect(),
            Err(e) => log::warn!("preview: the game's files could not be listed: {e}"),
        }
    }
    if !painted.is_empty() {
        let mut candidates: Vec<(&String, u64)> = stock.iter().filter(|(p, _)| folder_of(p).is_some_and(|f| painted.iter().any(|u| u.1.contains(f)))).map(|(p, s)| (p, *s)).collect();
        candidates.sort_by_key(|(path, size)| (std::cmp::Reverse(*size), path.to_string()));
        candidates.truncate(MAX_REPAINTED);
        let models = game.get(&candidates.iter().map(|c| c.0.clone()).collect());
        let worn: HashMap<&String, Vec<String>> = models.iter().map(|(p, (_, b))| (p, references(b).into_iter().filter(|r| r.ends_with(".vmat")).map(|r| compiled(&r)).collect())).collect();
        let materials = game.get(&worn.values().flatten().cloned().collect());
        let pictures: HashMap<&String, Vec<String>> = materials.iter().map(|(p, (_, b))| (p, references(b).iter().map(|r| compiled(r)).collect())).collect();
        for (path, _) in &candidates {
            let Some(materials) = worn.get(path) else { continue };
            for (unit, _, files) in &painted {
                let wears = materials.iter().any(|m| files.contains(m.as_str()) || pictures.get(m).is_some_and(|p| p.iter().any(|t| files.contains(t.as_str()))));
                if wears {
                    note(&mut out, path, *unit, false);
                }
            }
        }
    }
    for shown in &mut out {
        if let Some(size) = stock.get(&format!("{}_c", shown.path)) {
            shown.in_game = true;
            shown.size = *size;
        }
    }
    // Heroes first, the largest models before small props.
    out.sort_by(|a, b| b.hero.cmp(&a.hero).then(b.own.cmp(&a.own)).then(b.size.cmp(&a.size)).then(a.path.cmp(&b.path)));
    if out.len() > MAX_SHOWN {
        log::info!("preview: {} models, the first {MAX_SHOWN} are listed", out.len());
        out.truncate(MAX_SHOWN);
    }
    out
}

pub(crate) fn hero_list(game: &Sources) -> Result<Node, String> {
    tables::values(&game.one(heromodels::LIST).ok_or("the game's list of heroes was not found")?)
}

/// Whether the model at a path in a VPK is one its hero had before.
pub(crate) fn former(game: &Sources, path: &str) -> Option<Former> {
    heromodels::hero_of(path)?;
    match hero_list(game) {
        Ok(list) => heromodels::former(path, &list),
        Err(e) => {
            log::debug!("preview: {e}");
            None
        }
    }
}

/// A hero's model in the game, from the game's list of heroes. `code` is
/// the name the game has for the hero (`haze`, `ghost` for Lady Geist).
pub fn hero_model(game: &Sources, code: &str) -> Result<Shown, String> {
    let list = hero_list(game)?;
    let path = heromodels::model_of(&list, code).ok_or_else(|| format!("the game's list of heroes has no model for {code}"))?;
    let name = path.rsplit('/').next().unwrap_or(&path).trim_end_matches(".vmdl").to_string();
    Ok(Shown { path, name, units: Vec::new(), own: false, in_game: true, hero: true, size: 0, effects_only: false })
}

/// The color textures a model wears in any of its looks.
pub(crate) struct Worn {
    model: Model,
    /// Material (`x.vmat_c`) to the file of its color texture.
    colors: BTreeMap<String, String>,
}

impl Worn {
    /// Their files, each once.
    pub fn textures(&self) -> Vec<String> {
        self.colors.values().collect::<BTreeSet<_>>().into_iter().cloned().collect()
    }

    /// Its color texture in any look, for the parts of a mesh: mesh, part and
    /// file. Another look puts the material in the same place of its list.
    fn everywhere(&self) -> BTreeMap<&str, Vec<(usize, usize)>> {
        let looks = &self.model.looks;
        let mut out: BTreeMap<&str, Vec<(usize, usize)>> = BTreeMap::new();
        for (m, mesh) in self.model.meshes.iter().enumerate() {
            for (p, part) in mesh.parts.iter().enumerate() {
                let place = looks.first().and_then(|l| l.materials.iter().position(|m| *m == part.material));
                let others = place.into_iter().flat_map(|at| looks.iter().filter_map(move |l| l.materials.get(at)));
                for texture in std::iter::once(&part.material).chain(others).filter_map(|m| self.colors.get(&compiled(m))) {
                    let parts = out.entry(texture).or_default();
                    if parts.last() != Some(&(m, p)) {
                        parts.push((m, p));
                    }
                }
            }
        }
        out
    }

    /// How all its color textures lie on the model.
    pub fn lay_out(&self) -> Laid {
        let jobs: Vec<(&str, Vec<(usize, usize)>)> = self.everywhere().into_iter().collect();
        let lays = in_parallel(&jobs, |(_, parts)| ground::lay(&self.model.meshes, parts));
        let (area, twice) = lays.iter().flatten().fold((0.0, 0.0), |(a, t), l| (a + l.area, t + l.twice));
        // Where much of a model shows the same on both sides, a pattern only
        // goes on without a break if all of it does.
        let mirrored = twice > area * 0.2;
        let lays = jobs.iter().zip(lays).filter_map(|((name, _), lay)| Some((name.to_string(), lay?))).collect();
        Laid { lays, mirrored, span: self.model.span() }
    }
}

/// How the color textures of a model lie on it.
pub(crate) struct Laid {
    lays: BTreeMap<String, Lay>,
    pub mirrored: bool,
    span: (f32, f32),
}

impl Laid {
    /// For each mesh the places its vertices show the pattern of, if some of
    /// them are lent one. `dressed` gives a part's material in a look.
    fn lent(&self, whole: &Worn, dressed: &impl Fn(&str) -> String) -> Vec<Option<Vec<ground::Place>>> {
        let meshes = &whole.model.meshes;
        let wears: Vec<Vec<Option<&String>>> = meshes.iter().map(|m| m.parts.iter().map(|p| whole.colors.get(&dressed(&p.material))).collect()).collect();
        let mut out = vec![None; meshes.len()];
        for (name, lay) in &self.lays {
            for (m, _, v, place) in lay.lent.iter().filter(|(m, p, ..)| wears[*m][*p] == Some(name)) {
                out[*m].get_or_insert_with(|| meshes[*m].places())[*v as usize] = *place;
            }
        }
        out
    }

    /// For each texture where it lies on the model.
    pub fn grounds(self) -> BTreeMap<String, Ground> {
        self.lays.into_iter().map(|(name, lay)| (name, Ground { sheet: lay.sheet, side: lay.side, triangles: lay.triangles, span: self.span, mirrored: self.mirrored })).collect()
    }
}

/// Does something with each of `jobs`, on all processor cores.
pub(crate) fn in_parallel<T: Sync, R: Send>(jobs: &[T], one: impl Fn(&T) -> R + Sync) -> Vec<Option<R>> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let done = std::sync::Mutex::new((0..jobs.len()).map(|_| None).collect::<Vec<Option<R>>>());
    std::thread::scope(|scope| {
        for _ in 0..std::thread::available_parallelism().map_or(2, usize::from).min(8).min(jobs.len()) {
            scope.spawn(|| loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(job) = jobs.get(i) else { break };
                let result = one(job);
                if let Ok(mut done) = done.lock() {
                    done[i] = Some(result);
                }
            });
        }
    });
    done.into_inner().unwrap_or_default()
}

pub(crate) fn worn(sources: &Sources, path: &str) -> Result<Worn, String> {
    let path = compiled(path);
    let (_, bytes) = sources.get(&BTreeSet::from([path.clone()])).remove(&path).ok_or_else(|| format!("{path} is not there"))?;
    let model = mesh::read(&bytes, |name| {
        let name = compiled(name);
        sources.get(&BTreeSet::from([name.clone()])).remove(&name).map(|f| f.1)
    })?;
    Ok(with_colors(sources, model))
}

/// Looks up the color textures of a model's materials.
fn with_colors(sources: &Sources, model: Model) -> Worn {
    let names: BTreeSet<String> = model.materials().iter().map(|m| compiled(m)).collect();
    let mut colors = BTreeMap::new();
    for (name, (_, bytes)) in sources.get(&names) {
        match material::read(&bytes) {
            Ok(m) if !m.color.is_empty() => {
                colors.insert(name, compiled(&m.color));
            }
            Ok(_) => {}
            Err(e) => log::warn!("preview: {name} could not be read: {e}"),
        }
    }
    Worn { model, colors }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SceneMesh {
    name: String,
    /// Options (by number) that show it; `None`: it is always shown.
    options: Option<Vec<u32>>,
    vertices: usize,
    vertices_at: usize,
    /// For each vertex the place whose pattern it shows, if others share
    /// their spot of the texture (see `ground.rs`).
    grounds_at: Option<usize>,
    /// The bones each vertex moves with (`mesh::BONE_BYTES`).
    bones_at: Option<usize>,
    indices: usize,
    indices_at: usize,
    parts: Vec<ScenePart>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ScenePart {
    material: usize,
    /// The material the model itself names for it, by which it is hidden
    /// (see `hide.rs`). A look can put another one in its place.
    wears: String,
    first: u32,
    count: u32,
    tint: [f32; 4],
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SceneChoice {
    name: String,
    options: Vec<SceneOption>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SceneOption {
    name: String,
    number: u32,
    on: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SceneMaterial {
    name: String,
    /// The material's file is in the mod, not in the game.
    own: bool,
    color: Option<usize>,
    normal: Option<usize>,
    occlusion: Option<usize>,
    glow: Option<usize>,
    tint_mask: Option<usize>,
    tint: [f32; 3],
    adjust: [f32; 3],
    /// The color texture's average, which the contrast works around.
    average: [f32; 3],
    glow_tint: [f32; 3],
    glow_scale: f32,
    glow_color: f32,
    cut: Option<f32>,
    blend: material::Blend,
    opacity: f32,
    two_sided: bool,
    unlit: bool,
    paint: f32,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ScenePicture {
    name: String,
    own: bool,
    /// Its colors can be changed (see `recolored.rs`).
    paint: bool,
    /// For a pattern it is a sheet by itself (see `ground.rs`): where its
    /// middle is, and how wide it is there.
    sheet: Option<[f32; 4]>,
    width: u32,
    height: u32,
    channels: usize,
    at: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Scene {
    name: String,
    /// The model's file is in the mod.
    own: bool,
    triangles: usize,
    /// From where to where the model reaches in height.
    span: (f32, f32),
    /// A pattern is the same on both sides.
    mirrored: bool,
    /// How many bones the model has.
    bones: usize,
    /// What of it hangs and swings (see `cloth.rs`).
    cloth: Option<Cloth>,
    meshes: Vec<SceneMesh>,
    choices: Vec<SceneChoice>,
    /// Sets of materials that look different, by number.
    looks: Vec<(usize, String)>,
    look: usize,
    materials: Vec<SceneMaterial>,
    pictures: Vec<ScenePicture>,
    /// Files neither the mod nor the game has.
    missing: Vec<String>,
}

/// `models/x.vmdl` is stored as `models/x.vmdl_c`.
pub(crate) fn compiled(path: &str) -> String {
    let path = path.replace('\\', "/").to_ascii_lowercase();
    if path.ends_with("_c") {
        path
    } else {
        format!("{path}_c")
    }
}

/// The looks worth offering: the first, and those with other materials.
fn looks(model: &Model) -> Vec<(usize, String)> {
    let mut seen: Vec<&Vec<String>> = Vec::new();
    let mut out = Vec::new();
    for (i, look) in model.looks.iter().enumerate() {
        if !seen.contains(&&look.materials) {
            seen.push(&look.materials);
            out.push((i, look.name.clone()));
        }
    }
    out
}

/// Loads a model with everything on it. `own` is how many of the sources
/// belong to the mod (they come first).
pub fn scene(sources: &Sources, own: usize, path: &str, look: usize) -> Result<Vec<u8>, String> {
    let begun = std::time::Instant::now();
    let path = compiled(path);
    let mut files = sources.get(&BTreeSet::from([path.clone()]));
    let (from, bytes) = files.remove(&path).ok_or_else(|| format!("{path} is not there"))?;
    let model = mesh::read(&bytes, |name| {
        let name = compiled(name);
        sources.get(&BTreeSet::from([name.clone()])).remove(&name).map(|f| f.1)
    })?;
    let cloth = cloth::read(&bytes, &model.bones);
    drop(bytes);
    let whole = with_colors(sources, model);
    let laid = whole.lay_out();
    let model = &whole.model;
    let spread = begun.elapsed();

    // The material of a part in the look asked for.
    let base = model.looks.first().map(|l| l.materials.as_slice()).unwrap_or_default();
    let worn = model.looks.get(look).map(|l| l.materials.as_slice()).unwrap_or_default();
    let dressed = |name: &str| -> String {
        let place = base.iter().position(|m| m == name);
        compiled(place.and_then(|i| worn.get(i)).map_or(name, String::as_str))
    };
    let mut names: Vec<String> = Vec::new();
    for part in model.meshes.iter().flat_map(|m| &m.parts) {
        let name = dressed(&part.material);
        if !names.contains(&name) {
            names.push(name);
        }
    }
    let files = sources.get(&names.iter().cloned().collect());
    let mut missing: Vec<String> = Vec::new();
    let materials: Vec<(Option<usize>, Material)> = names
        .iter()
        .map(|name| match files.get(name) {
            Some((from, bytes)) => match material::read(bytes) {
                Ok(m) => (Some(*from), m),
                Err(e) => {
                    log::warn!("preview: {name} could not be read: {e}");
                    (Some(*from), Material { tint: [1.0; 3], adjust: [1.0; 3], opacity: 1.0, ..Material::default() })
                }
            },
            None => {
                missing.push(name.clone());
                (None, Material { tint: [1.0; 3], adjust: [1.0; 3], opacity: 1.0, ..Material::default() })
            }
        })
        .collect();
    drop(files);

    // Every texture once for each way it is used.
    let mut wanted: BTreeMap<(String, usize), Keep> = BTreeMap::new();
    let uses = |m: &Material| {
        let glow = if m.glow_scale > 0.0 { m.glow.as_str() } else { "" };
        let mask = if m.tint == [1.0; 3] { "" } else { m.tint_mask.as_str() };
        [(m.color.clone(), Keep::Color), (m.normal.clone(), Keep::Two), (m.occlusion.clone(), Keep::One(0)), (glow.to_string(), Keep::One(0)), (mask.to_string(), Keep::One(0))]
    };
    let key = |path: &str, keep: Keep| (compiled(path), keep.channels());
    for (_, m) in &materials {
        for (path, keep) in uses(m) {
            if !path.is_empty() {
                wanted.insert(key(&path, keep), keep);
            }
        }
    }
    let files = sources.get(&wanted.keys().map(|k| k.0.clone()).collect());
    let read = begun.elapsed();

    // Colors matter most and get twice the size of the others.
    let mut side = 2048;
    let need = |side: u32| -> usize {
        wanted
            .iter()
            .filter_map(|((path, _), keep)| {
                let (w, h) = texture::size(&files.get(path)?.1)?;
                let most = if *keep == Keep::Color { side } else { side / 2 };
                let shrink = w.max(h).div_ceil(most).next_power_of_two();
                Some((w / shrink).max(1) as usize * (h / shrink).max(1) as usize * keep.channels())
            })
            .sum()
    };
    while side > 256 && need(side) > MAX_PICTURES {
        side /= 2;
    }
    let jobs: Vec<(&(String, usize), Keep)> = wanted.iter().map(|(k, keep)| (k, *keep)).collect();
    let decoded = decode(&jobs, &files, side);

    let mut data: Vec<u8> = Vec::new();
    let mut place = |bytes: &[u8]| {
        data.resize(data.len().div_ceil(4) * 4, 0);
        let at = data.len();
        data.extend_from_slice(bytes);
        at
    };
    let mut pictures: Vec<ScenePicture> = Vec::new();
    let mut number: HashMap<&(String, usize), (usize, [f32; 3])> = HashMap::new();
    for ((job, _), result) in jobs.iter().zip(decoded) {
        match result {
            Ok((picture, average)) => {
                number.insert(job, (pictures.len(), average));
                pictures.push(ScenePicture {
                    name: job.0.clone(),
                    own: files.get(&job.0).is_some_and(|f| f.0 < own),
                    paint: job.1 == Keep::Color.channels() && files.get(&job.0).is_some_and(|f| crate::recolored::may_paint(&job.0, f.0 < own, &f.1)),
                    sheet: laid.lays.get(&job.0).and_then(|l| l.sheet).map(|s| [s.middle[0], s.middle[1], s.middle[2], s.side]),
                    width: picture.width,
                    height: picture.height,
                    channels: picture.channels,
                    at: place(&picture.pixels),
                });
            }
            Err(e) if e.is_empty() => missing.push(job.0.clone()),
            Err(e) => log::warn!("preview: {} could not be read: {e}", job.0),
        }
    }

    let scene_materials = names
        .iter()
        .zip(&materials)
        .map(|(name, (from, m))| {
            let get = |(path, keep): (String, Keep)| if path.is_empty() { None } else { number.get(&key(&path, keep)).copied() };
            let [color, normal, occlusion, glow, mask] = uses(m).map(get);
            SceneMaterial {
                name: name.trim_end_matches("_c").to_string(),
                own: from.is_some_and(|f| f < own),
                color: color.map(|c| c.0),
                normal: normal.map(|c| c.0),
                occlusion: occlusion.map(|c| c.0),
                glow: glow.map(|c| c.0),
                tint_mask: mask.map(|c| c.0),
                tint: m.tint,
                adjust: m.adjust,
                average: color.map_or([0.2; 3], |c| c.1),
                glow_tint: m.glow_tint,
                glow_scale: m.glow_scale,
                glow_color: m.glow_color,
                cut: m.cut,
                blend: m.blend,
                opacity: m.opacity,
                two_sided: m.two_sided,
                unlit: m.unlit,
                paint: m.paint,
            }
        })
        .collect();
    let options: Vec<u32> = model.choices.iter().flat_map(|c| c.options.iter().map(|o| o.1)).collect();
    let meshes = model
        .meshes
        .iter()
        .zip(laid.lent(&whole, &dressed))
        .map(|(m, lent)| SceneMesh {
            name: m.name.clone(),
            options: (!options.is_empty() && m.mask != u64::MAX).then(|| options.iter().copied().filter(|o| m.mask >> o & 1 == 1).collect()),
            vertices: m.vertices.len() / mesh::VERTEX_BYTES,
            vertices_at: place(&m.vertices),
            grounds_at: lent.map(|places| place(&places.iter().flatten().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>())),
            bones_at: (!m.bones.is_empty()).then(|| place(&m.bones)),
            indices: m.indices.len(),
            indices_at: place(&m.indices.iter().flat_map(|i| i.to_le_bytes()).collect::<Vec<u8>>()),
            parts: m
                .parts
                .iter()
                .map(|p| ScenePart {
                    material: names.iter().position(|n| *n == dressed(&p.material)).unwrap_or(0),
                    wears: compiled(&p.material).trim_end_matches("_c").to_string(),
                    first: p.first,
                    count: p.count,
                    tint: p.tint,
                })
                .collect(),
        })
        .collect();
    let scene = Scene {
        name: path.trim_end_matches("_c").to_string(),
        own: from < own,
        triangles: model.triangles(),
        span: model.span(),
        mirrored: laid.mirrored,
        bones: model.bones.len(),
        cloth,
        meshes,
        choices: model
            .choices
            .iter()
            .filter(|c| c.options.len() > 1)
            .map(|c| SceneChoice { name: c.name.clone(), options: c.options.iter().map(|(name, number)| SceneOption { name: name.clone(), number: *number, on: model.shown >> number & 1 == 1 }).collect() })
            .collect(),
        looks: looks(model),
        look,
        materials: scene_materials,
        pictures,
        missing,
    };
    let mut json = serde_json::to_vec(&scene).map_err(|e| e.to_string())?;
    json.resize(json.len().div_ceil(4) * 4, b' ');
    let mut out = Vec::with_capacity(8 + json.len() + data.len());
    out.extend_from_slice(b"DCM3");
    out.extend_from_slice(&(json.len() as u32).to_le_bytes());
    out.extend_from_slice(&json);
    out.extend_from_slice(&data);
    log::info!(
        "preview: {path}: {} vertices, {} triangles, {} material(s), {} picture(s) of at most {side} pixels, {} missing file(s), {} bytes in {} ms ({} ms for the model and where its textures lie, then {} ms reading)",
        model.vertices(),
        scene.triangles,
        scene.materials.len(),
        scene.pictures.len(),
        scene.missing.len(),
        out.len(),
        begun.elapsed().as_millis(),
        spread.as_millis(),
        (read - spread).as_millis()
    );
    for file in &scene.missing {
        log::debug!("preview: neither the mod nor the game has {file}");
    }
    Ok(out)
}

type Decoded = Result<(Picture, [f32; 3]), String>;

/// Unpacks the textures on all processor cores. An empty error: the file is missing.
fn decode(jobs: &[(&(String, usize), Keep)], files: &HashMap<String, (usize, Vec<u8>)>, side: u32) -> Vec<Decoded> {
    let one = |(key, keep): &(&(String, usize), Keep)| -> Decoded {
        let (_, bytes) = files.get(&key.0).ok_or_else(String::new)?;
        let resource = Resource::parse(bytes)?;
        let average = texture::average(&resource).unwrap_or([0.2; 3]);
        let most = if *keep == Keep::Color { side } else { side / 2 };
        Ok((texture::read_from(bytes, &resource, most, *keep)?, average))
    };
    in_parallel(jobs, one).into_iter().map(|d| d.unwrap_or_else(|| Err("the picture was not unpacked".into()))).collect()
}

/// Reads a finished scene again, for tests here and in the manager.
#[cfg(test)]
pub(crate) mod testing {
    use crate::kv3::testing::{encode, T};
    use crate::mesh::testing::{model, Sheet};
    use crate::resource::{Resource, ResourceBlock};

    pub const HAZE: &str = "models/heroes_staging/haze/haze.vmdl_c";
    pub const SKIN: &str = "models/heroes_staging/haze/materials/skin.vmat";
    pub(crate) const GUN: &str = "models/heroes_staging/haze/materials/gun.vmat";

    /// A model with a body and a gun, and a second look with other materials.
    pub fn haze(height: f32) -> Vec<u8> {
        let sheets = [Sheet { name: "body", mask: 1, detail: 1, material: SKIN, height }, Sheet { name: "gun", mask: 2, detail: 1, material: GUN, height }, Sheet { name: "hip", mask: 4, detail: 1, material: GUN, height }];
        let bytes = model(&sheets, &["default_@0_#&body", "gun_@0_#&hand", "gun_@1_#&hip"], 3, &[("default", &[SKIN, GUN]), ("same", &[SKIN, GUN]), ("gold", &["m/gold.vmat", GUN])]);
        file(&[SKIN, GUN, "m/gold.vmat"], Resource::parse(&bytes).unwrap().blocks)
    }

    /// The game's list of heroes, with the model of one.
    pub fn heroes(code: &str, model: &str) -> Vec<u8> {
        let name: &'static str = Box::leak(format!("hero_{code}").into_boxed_str());
        let data = encode(&T::Obj(vec![(name, T::Obj(vec![("m_HeroID", T::I(13)), ("m_strModelName", T::S(model))]))]));
        Resource { header_version: 12, type_version: 1, blocks: vec![ResourceBlock { kind: *b"DATA", data }] }.to_bytes()
    }

    /// A picture of one color.
    pub fn color(rgb: [u8; 3]) -> Vec<u8> {
        crate::texture::testing::file(4, 4, 4, &[[rgb[0], rgb[1], rgb[2], 255].repeat(16)], false)
    }

    /// A material with a color texture; `glow` makes it shine with a second one.
    pub fn material(color: &str, glow: &str) -> Vec<u8> {
        let named = |name, key, value| T::Obj(vec![("m_name", T::S(name)), (key, value)]);
        let mut textures = vec![named("g_tColor", "m_pValue", T::S(color))];
        let (mut flags, mut numbers) = (vec![named("F_USE_NPR_LIGHTING", "m_nValue", T::I(1))], Vec::new());
        if !glow.is_empty() {
            textures.push(named("g_tSelfIllumMask", "m_pValue", T::S(glow)));
            flags.push(named("F_SELF_ILLUM", "m_nValue", T::I(1)));
            numbers.push(named("g_flSelfIllumScale1", "m_flValue", T::F(2.0)));
        }
        let data = encode(&T::Obj(vec![("m_intParams", T::List(flags)), ("m_floatParams", T::List(numbers)), ("m_textureParams", T::List(textures))]));
        let list: Vec<&str> = [color, glow].into_iter().filter(|t| !t.is_empty()).collect();
        file(&list, vec![ResourceBlock { kind: *b"DATA", data }])
    }

    /// Adds the list of files a resource refers to.
    pub fn file(references: &[&str], mut blocks: Vec<ResourceBlock>) -> Vec<u8> {
        let mut list: Vec<u8> = Vec::new();
        list.extend(8u32.to_le_bytes());
        list.extend((references.len() as u32).to_le_bytes());
        let mut text = Vec::new();
        for (i, name) in references.iter().enumerate() {
            list.extend((i as u64 + 1).to_le_bytes());
            let from = (references.len() - i) * 16 - 8 + text.len();
            list.extend((from as u64).to_le_bytes());
            text.extend(name.as_bytes());
            text.push(0);
        }
        list.extend(text);
        // At the end: the other blocks are referred to by their place.
        blocks.push(ResourceBlock { kind: *b"RERL", data: list });
        Resource { header_version: 12, type_version: 1, blocks }.to_bytes()
    }

    pub fn picture(value: u8) -> Vec<u8> {
        crate::texture::testing::file(4, 4, 4, &[[value, value, value, 255].repeat(16)], false)
    }

    /// The description at the start of a scene, and what follows it.
    pub fn open(scene: &[u8]) -> (serde_json::Value, &[u8]) {
        assert_eq!(&scene[..4], b"DCM3");
        let length = u32::from_le_bytes(scene[4..8].try_into().unwrap()) as usize;
        (serde_json::from_slice(&scene[8..8 + length]).unwrap(), &scene[8 + length..])
    }
}

#[cfg(test)]
mod tests {
    use super::testing::{file, haze, heroes, material, open, picture, GUN, HAZE, SKIN};
    use super::*;

    struct World {
        _dir: tempfile::TempDir,
        archives: Vec<Archive>,
    }

    impl World {
        fn new(archives: &[&[(&str, Vec<u8>)]]) -> World {
            let dir = tempfile::tempdir().unwrap();
            let archives = archives
                .iter()
                .enumerate()
                .map(|(i, files)| {
                    let path = dir.path().join(format!("{i}")).join("pak01_dir.vpk");
                    vpk::write_vpk(&path, &files.iter().map(|(p, b)| (p.to_string(), b.clone())).collect::<Vec<_>>()).unwrap();
                    Archive::at(path)
                })
                .collect();
            World { _dir: dir, archives }
        }

        fn sources(&self, which: &[usize]) -> Sources {
            Sources { archives: which.iter().map(|i| self.archives[*i].clone()).collect() }
        }

        fn unit(&self, number: usize, archive: usize) -> Unit {
            let archive = self.archives[archive].clone();
            let files = vpk::read_directory(&archive.dir).unwrap().entries.into_iter().map(|e| e.path).collect();
            Unit { number, archive, files }
        }
    }

    fn world() -> World {
        World::new(&[
            // The game.
            &[
                (HAZE, haze(1.0)),
                ("models/heroes_staging/haze/knife.vmdl_c", file(&["m/knife.vmat"], vec![])),
                ("models/heroes_staging/haze/materials/skin.vmat_c", material("t/skin.vtex", "")),
                ("models/heroes_staging/haze/materials/gun.vmat_c", material("t/gun.vtex", "t/shine.vtex")),
                ("t/skin.vtex_c", picture(10)),
                ("t/gun.vtex_c", picture(20)),
                ("t/shine.vtex_c", picture(30)),
            ],
            // A mod that repaints the gun's shine and nothing else.
            &[("t/shine.vtex_c", picture(99)), ("models/heroes_staging/haze/materials/other.vtex_c", picture(1))],
            // One with a model and a skin of its own.
            &[(HAZE, haze(7.0)), ("t/skin.vtex_c", picture(77)), ("models/props/lamp.vmdl_c", haze(1.0))],
        ])
    }

    #[test]
    fn a_heros_model_and_what_it_wears_in_all_looks() {
        let w = World::new(&[
            &[
                ("scripts/heroes.vdata_c", heroes("ghost", "models/heroes_staging/ghost/ghost.vmdl")),
                (HAZE, haze(1.0)),
                ("models/heroes_staging/haze/materials/skin.vmat_c", material("t/skin.vtex", "")),
                ("models/heroes_staging/haze/materials/gun.vmat_c", material("T\\Gun.vtex", "t/shine.vtex")),
                ("m/gold.vmat_c", material("t/gold.vtex", "")),
            ],
            &[],
        ]);
        let found = hero_model(&w.sources(&[0]), "ghost").unwrap();
        assert_eq!((found.path.as_str(), found.name.as_str(), found.in_game, found.own), ("models/heroes_staging/ghost/ghost.vmdl", "ghost", true, false));
        assert!(hero_model(&w.sources(&[0]), "haze").unwrap_err().contains("no model"));
        assert!(hero_model(&w.sources(&[1]), "ghost").unwrap_err().contains("not found"));
        // The second look's texture counts, the glow of the gun does not.
        let all = worn(&w.sources(&[0]), "models/heroes_staging/haze/haze.vmdl").unwrap();
        assert_eq!(all.textures(), ["t/gold.vtex_c", "t/gun.vtex_c", "t/skin.vtex_c"]);
        assert!(worn(&w.sources(&[1]), "models/heroes_staging/haze/haze.vmdl").is_err());
        // The gold is worn where the skin is, only in another look.
        let on = all.everywhere();
        assert!(on["t/gold.vtex_c"] == on["t/skin.vtex_c"] && on["t/gun.vtex_c"] != on["t/skin.vtex_c"], "{on:?}");
        let grounds = all.lay_out().grounds();
        assert!(grounds.keys().eq(all.textures().iter()) && grounds.values().all(|g| g.span == all.model.span() && !g.mirrored));
    }

    #[test]
    fn pieces_on_one_spot_show_the_pattern_of_the_one_that_has_it() {
        // Two sleeves on one spot of the texture, and a coat that has its own.
        let sleeve = |y: f32| ([[0.0, 0.0], [0.4, 0.4]], [[0.0, y, 40.0], [0.0, y * 1.5, 45.0]]);
        let coat = ([[0.5, 0.5], [0.95, 0.95]], [[0.0, -8.0, 20.0], [0.0, 8.0, 36.0]]);
        let model = Model {
            meshes: vec![ground::testing::mesh(&[coat]), ground::testing::mesh(&[sleeve(10.0), sleeve(-10.0)])],
            looks: ["x", "gold"].map(|m| mesh::Look { name: m.into(), materials: vec![format!("{m}.vmat")] }).to_vec(),
            ..Model::default()
        };
        let whole = Worn { model, colors: ["x", "gold"].map(|m| (format!("{m}.vmat_c"), format!("{m}.vtex_c"))).into() };
        let laid = whole.lay_out();
        // Of 306 square units 50 are there twice.
        assert!(!laid.mirrored && laid.lays.len() == 2, "too little of it to make all of it the same on both sides");
        for look in ["x", "gold"] {
            let lent = laid.lent(&whole, &|_| format!("{look}.vmat_c"));
            let own = whole.model.meshes[1].places();
            assert!(lent[0].is_none() && lent[1].as_ref().is_some_and(|l| l[..4] == own[..4] && l[4..] == own[..4]), "{lent:?}");
        }
        assert!(laid.lent(&whole, &|_| "other.vmat_c".into()).iter().all(Option::is_none), "nothing is lent on a texture it does not wear");
        let grounds = laid.grounds();
        assert!(grounds["x.vtex_c"].triangles.len() == 6 && grounds["x.vtex_c"].side > 20.0 && grounds["x.vtex_c"].sheet.is_none());
    }

    #[test]
    fn a_scene_takes_the_mods_files_first() {
        let w = world();
        let bytes = scene(&w.sources(&[2, 0]), 1, "models/heroes_staging/haze/haze.vmdl", 0).unwrap();
        let (info, data) = open(&bytes);
        assert_eq!((info["own"].as_bool(), info["triangles"].as_u64(), info["name"].as_str()), (Some(true), Some(6), Some("models/heroes_staging/haze/haze.vmdl")));
        // The place of the first corner of the mod's model: 7 high.
        let at = info["meshes"][0]["verticesAt"].as_u64().unwrap() as usize;
        assert_eq!(f32::from_le_bytes(data[at + 8..at + 12].try_into().unwrap()), 7.0);
        assert_eq!(info["meshes"][1]["options"], serde_json::json!([1]));
        assert_eq!(info["choices"], serde_json::json!([{ "name": "gun", "options": [{ "name": "hand", "number": 1, "on": true }, { "name": "hip", "number": 2, "on": false }] }]));
        assert_eq!(info["looks"], serde_json::json!([[0, "default"], [2, "gold"]]), "the second look is the first again");
        let value = |material: usize, kind: &str| {
            let picture = &info["pictures"][info["materials"][material][kind].as_u64().unwrap() as usize];
            (data[picture["at"].as_u64().unwrap() as usize], picture["own"].as_bool().unwrap(), picture["channels"].as_u64().unwrap())
        };
        // The skin's picture is the mod's, the gun's are the game's.
        assert_eq!((value(0, "color"), value(1, "color"), value(1, "glow")), ((77, true, 4), (20, false, 4), (30, false, 1)));
        assert_eq!((info["materials"][1]["glowScale"].as_f64(), info["materials"][0]["glowScale"].as_f64(), info["materials"][0]["average"][0].as_f64()), (Some(2.0), Some(0.0), Some(0.5)));
        assert_eq!(info["missing"], serde_json::json!([]));
        // All corners of its squares wear one pixel, so there is no room for a pattern.
        assert_eq!((&info["span"], info["mirrored"].as_bool(), &info["meshes"][0]["groundsAt"]), (&serde_json::json!([7.0, 7.0]), Some(false), &serde_json::Value::Null));
        assert_eq!(info["pictures"][info["materials"][0]["color"].as_u64().unwrap() as usize]["sheet"], serde_json::json!([4.0, 2.0, 7.0, 0.0]));
        // The game alone.
        let bytes = scene(&w.sources(&[0]), 0, HAZE, 0).unwrap();
        let (info, data) = open(&bytes);
        let at = info["meshes"][0]["verticesAt"].as_u64().unwrap() as usize;
        assert_eq!((info["own"].as_bool(), f32::from_le_bytes(data[at + 8..at + 12].try_into().unwrap())), (Some(false), 1.0));
    }

    #[test]
    fn a_scene_says_what_hangs_on_the_model() {
        // The game's model has nothing of the kind.
        let w = world();
        let (info, _) = open(&scene(&w.sources(&[0]), 0, HAZE, 0).unwrap());
        assert_eq!(info["cloth"], serde_json::Value::Null);
        // One with a strap: the model's file says so in a block of its own.
        let mut blocks = Resource::parse(&haze(1.0)).unwrap().blocks;
        blocks.retain(|b| &b.kind != b"RERL");
        blocks.extend(Resource::parse(&crate::cloth::testing::strap(Vec::new())).unwrap().blocks);
        let with = World::new(&[&[(HAZE, file(&[SKIN, GUN, "m/gold.vmat"], blocks))]]);
        let (info, _) = open(&scene(&with.sources(&[0]), 0, HAZE, 0).unwrap());
        let cloth = &info["cloth"];
        assert_eq!((cloth["nodes"].as_u64(), cloth["fixed"].as_u64(), cloth["rods"].as_array().map(Vec::len)), (Some(4), Some(2), Some(3)));
        // The test model has no bones of these names: the nodes are points only.
        assert_eq!(cloth["bone"], serde_json::json!([-1, -1, -1, -1]));
        assert_eq!(cloth["rest"][3], serde_json::json!([2.0, 0.0, 30.0]));
    }

    #[test]
    fn another_look_wears_other_materials() {
        let w = world();
        let bytes = scene(&w.sources(&[0]), 0, HAZE, 2).unwrap();
        let (info, _) = open(&bytes);
        assert_eq!((info["look"].as_u64(), info["materials"][0]["name"].as_str(), info["materials"][1]["name"].as_str()), (Some(2), Some("m/gold.vmat"), Some("models/heroes_staging/haze/materials/gun.vmat")));
        // A part keeps its own name, whatever it is dressed in.
        assert_eq!(info["meshes"][0]["parts"][0]["wears"], "models/heroes_staging/haze/materials/skin.vmat");
        assert_eq!(info["missing"], serde_json::json!(["m/gold.vmat_c"]), "it is shown without it");
        assert!(info["materials"][0]["color"].is_null());
        assert!(scene(&w.sources(&[0]), 0, "models/none.vmdl", 0).unwrap_err().contains("not there"));
    }

    #[test]
    fn the_models_a_mod_changes() {
        let w = world();
        let shown = models(&[w.unit(0, 1), w.unit(1, 2)], &w.sources(&[0]));
        let list: Vec<_> = shown.iter().map(|m| (m.name.as_str(), m.units.as_slice(), m.own, m.in_game, m.hero)).collect();
        // The first VPK has no model, but the game's Haze wears one of its
        // textures; the knife does not. The lamp is no hero, so it comes last.
        assert_eq!(list, [("haze", &[1, 0][..], true, true, true), ("lamp", &[1][..], true, false, false)]);
        assert_eq!(shown[0].path, "models/heroes_staging/haze/haze.vmdl");
        // Without the game there is still what the mod brings.
        assert_eq!(models(&[w.unit(0, 2)], &Sources::default()).len(), 2);
        assert!(models(&[w.unit(0, 1)], &Sources::default()).is_empty());
        assert_eq!(references(&haze(1.0)), [SKIN, GUN, "m/gold.vmat"]);
        assert_eq!((folder_of("models/a/b/c/d.vtex_c"), folder_of("models/a/b.vmdl_c"), folder_of("sounds/a/b/c")), (Some("models/a/b/"), None, None));
    }
}
