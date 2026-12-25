//! The effects a model shows by itself: the glow on a book, the smoke of a
//! backpack, the sparks around a hand. Reads which effects a model names,
//! where on it they hang and what each of them is made of, for the window to
//! play them (`src/lib/effects/`).
//!
//! An effect file (`.vpcf_c`) lists steps: what makes particles, how they
//! start, what moves and changes them, and how they are drawn. The steps keep
//! the game's names; their settings are written here as short as they get.
//!
//! The result is one block of bytes: `DCME`, the length of a JSON
//! description, the description, and then the pictures it points into.

use crate::anim::{self, Bone, Stand};
use crate::kv3::{self, Node};
use crate::kv3text::{self, Tok};
use crate::mesh;
use crate::preview::{self, compiled, Sources};
use crate::resource::Resource;
use crate::texture::{self, Keep, Picture, Stored};
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Effects within effects are followed this deep, and this many in all.
const DEEPEST: usize = 6;
const MOST: usize = 64;
/// Pictures are kept in at most this size; those with many frames in twice that.
const SIDE: u32 = 512;
/// Bytes of pictures all effects of a model may hold together.
const MOST_PIXELS: usize = 48 * 1024 * 1024;
/// More particles than this are in no snapshot.
const MOST_KEPT: usize = 20_000;

/// The kinds of steps, by the names the file and the window have for them.
const STEPS: [(&str, &str); 7] = [
    ("m_PreEmissionOperators", "before"),
    ("m_Emitters", "make"),
    ("m_Initializers", "start"),
    ("m_Operators", "work"),
    ("m_ForceGenerators", "push"),
    ("m_Constraints", "hold"),
    ("m_Renderers", "draw"),
];
/// The steps that look at the shapes of the body.
const BODILY: [&str; 6] = ["C_INIT_CreateOnModel", "C_INIT_CreateOnModelAtHeight", "C_INIT_SetHitboxToClosest", "C_OP_LockToBone", "C_OP_MoveToHitbox", "C_OP_DistanceToHitbox"];
/// What a drawing step without a picture of its own takes.
const PLAIN: [(&str, &str); 2] = [("C_OP_RenderSprites", "materials/particle/base_sprite.vtex"), ("", "materials/particle/base_trail.vtex")];

/// An effect a model or a hero names, and what is said there about where it
/// hangs. Without that its own file says it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Named {
    pub path: String,
    hangs: Vec<Hang>,
    /// Which of the set-ups in its file says it; empty: the one for looking at it.
    set_up: String,
    /// So many seconds after the animation it goes with it begins.
    start: f32,
    /// It begins anew each time that animation starts over.
    again: bool,
}

impl Named {
    /// An effect with the points it hangs on, numbered from 0: the name of
    /// each and how it hangs there (`PATTACH_POINT_FOLLOW`, `point`).
    pub fn hung(path: &str, on: &[(String, String)]) -> Named {
        let hangs = on
            .iter()
            .enumerate()
            .filter(|(_, (point, how))| !point.is_empty() || !how.is_empty() && !how.ends_with("INVALID"))
            .map(|(number, (point, how))| Hang { number, on: point.clone(), stays: !goes_along(how), ..Hang::default() })
            .collect();
        Named { path: path.to_string(), hangs, ..Named::default() }
    }

    /// An effect that hangs where a set-up in its own file says.
    pub fn set_up(path: &str, set_up: &str) -> Named {
        Named { path: path.to_string(), set_up: set_up.to_string(), ..Named::default() }
    }

    /// When it begins, in seconds, and whether it does so with each round of its animation.
    #[cfg(test)]
    pub(crate) fn starts_at(&self) -> f32 {
        self.start
    }
    #[cfg(test)]
    pub(crate) fn again(&self) -> bool {
        self.again
    }

    /// It goes with an animation. `again`: with each round of it.
    pub fn with_round(self, start: f32, again: bool) -> Named {
        Named { start, again, ..self }
    }
}

/// Whether something that hangs this way moves with what it hangs on.
fn goes_along(how: &str) -> bool {
    how.is_empty() || how.to_ascii_lowercase().ends_with("follow")
}

/// A numbered point of an effect that goes along with a part of the model.
#[derive(Debug, Clone, PartialEq, Default)]
struct Hang {
    number: usize,
    /// The name of an attachment point or a bone; empty: the model itself.
    on: String,
    offset: [f32; 3],
    /// Pitch, yaw and roll, in degrees.
    angles: [f32; 3],
    /// It stays where that part was when the effect began.
    stays: bool,
}

/// A place on the model as it was made, and the bone it goes along with.
#[derive(Debug, Clone, PartialEq, Serialize)]
struct Point {
    /// The number the effect has for it.
    number: usize,
    /// -1: the model itself.
    bone: i32,
    place: [f32; 12],
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    stays: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
struct Child {
    effect: usize,
    delay: f64,
    /// Only plays when the effect it belongs to is told to end.
    ending: bool,
    group: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
struct Effect {
    path: String,
    own: bool,
    /// Everything that is no list of steps: how many particles there may be, their size and color…
    settings: Value,
    steps: Map<String, Value>,
    children: Vec<Child>,
    /// A cloud of places that was saved for it, by its number in the list.
    kept: Option<usize>,
}

/// An effect that plays on the model, and the points of it that are there.
#[derive(Debug, Clone, PartialEq, Serialize)]
struct Root {
    effect: usize,
    points: Vec<Point>,
    #[serde(skip_serializing_if = "at_once")]
    start: f32,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    again: bool,
}

fn at_once(start: &f32) -> bool {
    *start <= 0.0
}

/// Particles that were saved in a file: one list for each thing known about them.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
struct Kept {
    count: usize,
    #[serde(flatten)]
    lists: BTreeMap<String, Vec<f32>>,
    /// Four bones for each, and how much each counts.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    bones: Vec<i32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    shares: Vec<f32>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
struct Pictured {
    name: String,
    own: bool,
    width: u32,
    height: u32,
    at: usize,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    runs: Vec<Run>,
}

/// A shape that stands for a part of the body: a bar with round ends on a
/// bone, where the model was made.
#[derive(Debug, Clone, PartialEq, Serialize)]
struct Limb {
    bone: i32,
    from: [f32; 3],
    to: [f32; 3],
    radius: f32,
}

/// Frames of a picture that belong together.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Run {
    number: u32,
    /// Stops at its last frame instead of starting over.
    once: bool,
    /// For each frame how long it stands, where it lies in the picture (left,
    /// top, right, bottom) and, where the rest of that was cut off as empty,
    /// what is left of it.
    frames: Vec<Vec<f32>>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
struct Scene {
    roots: Vec<Root>,
    effects: Vec<Effect>,
    pictures: Vec<Pictured>,
    kept: Vec<Kept>,
    /// The shapes of the body, by the names of their sets; only when an effect asks for them.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    body: BTreeMap<String, Vec<Limb>>,
    missing: Vec<String>,
}

fn three(node: &Node) -> [f32; 3] {
    let list = node.list();
    std::array::from_fn(|i| list.get(i).and_then(Node::number).unwrap_or(0.0) as f32)
}

/// The effects the settings of a model name, in the file's text.
fn named_in(text: &str) -> Vec<Named> {
    let mut out: Vec<Named> = Vec::new();
    let mut take = |tokens: &[kv3text::Placed<'_>]| {
        for (token, ..) in tokens {
            if let Tok::Str(path) = token {
                if path.ends_with(".vpcf") && !out.iter().any(|n| n.path == *path) {
                    out.push(Named { path: path.to_string(), ..Named::default() });
                }
            }
        }
    };
    let Some(all) = kv3text::object(text) else { return out };
    if let Some(list) = all.get("particle_cfg_list") {
        take(&list.tokens);
    }
    out
}

/// What the game's list of heroes says about the hero with this model.
fn named_for_hero(list: &Node, model: &str) -> Vec<Named> {
    let Node::Object(heroes) = list else { return Vec::new() };
    let wanted = model.trim_end_matches("_c");
    let hero = heroes.iter().map(|(_, hero)| hero).find(|hero| hero.at("m_strModelName").text().eq_ignore_ascii_case(wanted));
    let Some(hero) = hero else { return Vec::new() };
    let path = hero.at("m_hAmbientParticle").text();
    if !path.ends_with(".vpcf") {
        return Vec::new();
    }
    let hangs = hero
        .at("m_vecAmbientParticleSettings")
        .list()
        .iter()
        .map(|s| Hang {
            number: s.at("m_nCP").whole().unwrap_or(0) as usize,
            on: if s.at("m_eAttachmentType").text().contains("POINT") { s.at("m_strAttachmentName").text().to_string() } else { String::new() },
            ..Hang::default()
        })
        .collect();
    vec![Named { path: path.to_string(), hangs, ..Named::default() }]
}

/// The effects a model shows by itself, by what it and its hero say. `heroes`
/// is the game's list of them.
pub fn of_model(data: &Node, heroes: Option<&Node>, path: &str) -> Vec<Named> {
    let mut out = named_in(data.at("m_modelInfo").at("m_keyValueText").text());
    for more in heroes.map(|list| named_for_hero(list, path)).unwrap_or_default() {
        if !out.iter().any(|n| n.path == more.path) {
            out.push(more);
        }
    }
    out
}

/// A place on a model that things can hang on: its name, the bone it goes
/// along with, and how it stands on that.
type Spot = (String, String, Stand);

/// Adds the places one mesh of a model names, unless they are known already.
fn spots(mesh: &Node, out: &mut Vec<Spot>) {
    for value in mesh.at("m_attachments").list().iter().map(|entry| entry.at("value")) {
        let name = value.at("m_name").text();
        if name.is_empty() || out.iter().any(|(known, ..)| known == name) {
            continue;
        }
        // A few hang on several bones at once; the first counts most.
        let first = |setting: &str| value.at(setting).list().first().unwrap_or(&Node::Null);
        let turn: Vec<f32> = first("m_vInfluenceRotations").list().iter().filter_map(|v| v.number().map(|v| v as f32)).collect();
        let turn = <[f32; 4]>::try_from(turn).unwrap_or(Stand::default().turn);
        let stand = Stand { turn, place: three(first("m_vInfluenceOffsets")), scale: 1.0 };
        out.push((name.to_string(), first("m_influenceNames").text().to_string(), stand));
    }
}

/// All places of a model that things can hang on.
fn spots_of(resource: &Resource, sources: &Sources) -> Vec<Spot> {
    let read = |bytes: &[u8]| kv3::read(bytes).map_err(|e| log::debug!("effects: a mesh was not read for its points: {e}")).ok();
    let mut out: Vec<Spot> = Vec::new();
    for mesh in resource.blocks.iter().filter(|b| &b.kind == b"MDAT").filter_map(|b| read(&b.data)) {
        spots(&mesh, &mut out);
    }
    if out.is_empty() {
        // Older models keep their meshes in files of their own.
        let outside: BTreeSet<String> = resource
            .block("DATA")
            .and_then(|b| read(&b.data))
            .map(|data| data.at("m_refMeshes").list().iter().map(Node::text).filter(|p| !p.is_empty()).map(compiled).collect())
            .unwrap_or_default();
        for (_, bytes) in sources.get(&outside).into_values() {
            if let Some(mesh) = Resource::parse(&bytes).ok().and_then(|r| r.block("DATA").and_then(|b| read(&b.data))) {
                spots(&mesh, &mut out);
            }
        }
    }
    out
}

/// The shapes that stand for the body of a model, by the names of their sets.
fn body_of(resource: &Resource, bones: &[Bone], stands: &[Stand]) -> BTreeMap<String, Vec<Limb>> {
    let mut out: BTreeMap<String, Vec<Limb>> = BTreeMap::new();
    for mesh in resource.blocks.iter().filter(|b| &b.kind == b"MDAT").filter_map(|b| kv3::read(&b.data).ok()) {
        for set in mesh.at("m_hitboxsets").list().iter().map(|entry| if entry.has("value") { entry.at("value") } else { entry }) {
            let limbs = set.at("m_HitBoxes").list().iter().filter_map(|one| {
                let bone = bones.iter().position(|b| b.name.eq_ignore_ascii_case(one.at("m_sBoneName").text()))?;
                let ends = [three(one.at("m_vMinBounds")), three(one.at("m_vMaxBounds"))];
                let radius = one.at("m_flShapeRadius").number().unwrap_or(0.0) as f32;
                // A box has no radius: the bar goes along its longest side.
                let (ends, radius) = if radius > 0.0 { (ends, radius) } else { within(ends) };
                let [from, to] = ends.map(|end| stands[bone].with(&Stand { place: end, ..Stand::default() }).place);
                Some(Limb { bone: bone as i32, from, to, radius: radius * stands[bone].scale })
            });
            let limbs: Vec<Limb> = limbs.collect();
            if !limbs.is_empty() {
                out.entry(set.at("m_name").text().to_string()).or_insert(limbs);
            }
        }
    }
    out
}

/// The bar with round ends that lies in a box.
fn within([low, high]: [[f32; 3]; 2]) -> ([[f32; 3]; 2], f32) {
    let size: [f32; 3] = std::array::from_fn(|k| (high[k] - low[k]).abs());
    let long = (0..3).fold(0, |best, k| if size[k] > size[best] { k } else { best });
    let radius = (0..3).filter(|k| *k != long).map(|k| size[k] / 2.0).fold(f32::MAX, f32::min);
    let middle: [f32; 3] = std::array::from_fn(|k| (high[k] + low[k]) / 2.0);
    let end = |way: f32| std::array::from_fn(|k| if k == long { middle[k] + way * (size[k] / 2.0 - radius) } else { middle[k] });
    ([end(-1.0), end(1.0)], radius)
}

/// A number as short as it was before the file made it one of four bytes.
fn neat(v: f64) -> Value {
    let short = (v as f32).to_string().parse::<f64>().unwrap_or(v);
    if short.fract() == 0.0 && short.abs() < 1e9 {
        json!(short as i64)
    } else {
        json!(short)
    }
}

fn numbers(node: &Node) -> Value {
    Value::Array(node.list().iter().map(|v| neat(v.number().unwrap_or(0.0))).collect())
}

/// How a number is made from what a setting looks at.
fn mapped(node: &Node, out: &mut Map<String, Value>) {
    let n = |name: &str| neat(node.at(name).number().unwrap_or(0.0));
    let around = node.at("m_nInputMode").text().ends_with("LOOPED");
    match node.at("m_nMapType").text().trim_start_matches("PF_MAP_TYPE_") {
        "MULT" => {
            out.insert("times".into(), n("m_flMultFactor"));
        }
        kind @ ("REMAP" | "REMAP_BIASED") => {
            out.insert("from".into(), json!([n("m_flInput0"), n("m_flInput1")]));
            out.insert("to".into(), json!([n("m_flOutput0"), n("m_flOutput1")]));
            if kind == "REMAP_BIASED" {
                out.insert("bias".into(), bias(node));
            }
        }
        "CURVE" => {
            let curve = node.at("m_Curve");
            let line: Vec<Value> = curve.at("m_spline").list().iter().map(|p| {
                Value::Array(["x", "y", "m_flSlopeIncoming", "m_flSlopeOutgoing"].iter().map(|k| neat(p.at(k).number().unwrap_or(0.0))).collect())
            }).collect();
            let (low, high) = (curve.at("m_vDomainMins").list(), curve.at("m_vDomainMaxs").list());
            let end = |list: &[Node], i: usize| neat(list.get(i).and_then(Node::number).unwrap_or(0.0));
            out.insert("curve".into(), Value::Array(line));
            out.insert("least".into(), end(low, 1));
            out.insert("most".into(), end(high, 1));
            if around {
                out.insert("length".into(), end(high, 0));
            }
        }
        "NOTCHED" => {
            out.insert("notch".into(), json!([n("m_flNotchedRangeMin"), n("m_flNotchedRangeMax"), n("m_flNotchedOutputOutside"), n("m_flNotchedOutputInside")]));
        }
        "ROUND" => {
            out.insert("round".into(), json!(node.at("m_nRoundType").text().trim_start_matches("PF_ROUND_TYPE_")));
        }
        kind @ ("MIN" | "MAX" | "MOD") => {
            out.insert(kind.to_ascii_lowercase(), n("m_flCompareValue"));
        }
        _ => {}
    }
    if around && !out.contains_key("curve") {
        out.insert("around".into(), json!(true));
    }
}

fn bias(node: &Node) -> Value {
    json!([node.at("m_nBiasType").text().trim_start_matches("PF_BIAS_TYPE_"), neat(node.at("m_flBiasParameter").number().unwrap_or(0.0))])
}

/// A number that can depend on many things; one that never changes is just itself.
fn number(node: &Node, kind: &str) -> Value {
    let whole = |name: &str| json!(node.at(name).number().unwrap_or(0.0) as i64);
    let mut out = Map::new();
    match kind {
        "LITERAL" => return neat(node.at("m_flLiteralValue").number().unwrap_or(0.0)),
        "INVALID" => return Value::Null,
        // One of four numbers, by how much detail the game is set to show.
        "PARTICLE_DETAIL_LEVEL" => return neat(node.at("m_flLOD3").number().unwrap_or(0.0)),
        "RANDOM_UNIFORM" | "RANDOM_BIASED" => {
            out.insert("is".into(), json!("RANDOM"));
            out.insert("low".into(), neat(node.at("m_flRandomMin").number().unwrap_or(0.0)));
            out.insert("high".into(), neat(node.at("m_flRandomMax").number().unwrap_or(1.0)));
            if kind == "RANDOM_BIASED" {
                out.insert("bias".into(), bias(node));
            }
            if matches!(node.at("m_bHasRandomSignFlip"), Node::Bool(true)) {
                out.insert("either".into(), json!(true));
            }
            if node.at("m_nRandomMode").text().ends_with("VARYING") {
                out.insert("anew".into(), json!(true));
            }
            return Value::Object(out);
        }
        _ => out.insert("is".into(), json!(kind)),
    };
    if kind.starts_with("CONTROL_POINT") {
        out.insert("point".into(), whole("m_nControlPoint"));
    }
    if kind.ends_with("_COMPONENT") {
        out.insert("part".into(), whole("m_nVectorComponent"));
    }
    if kind.contains("PARTICLE") && kind.ends_with("FLOAT") {
        out.insert("field".into(), whole("m_nScalarAttribute"));
    }
    if kind.contains("PARTICLE") && kind.ends_with("VECTOR_COMPONENT") {
        out.insert("field".into(), whole("m_nVectorAttribute"));
    }
    if kind == "PARTICLE_NOISE" {
        out.insert("field".into(), whole("m_nNoiseInputVectorAttribute"));
        for (name, setting) in [("low", "m_flNoiseOutputMin"), ("high", "m_flNoiseOutputMax"), ("scale", "m_flNoiseScale"), ("offset", "m_flNoiseOffset")] {
            out.insert(name.into(), neat(node.at(setting).number().unwrap_or(0.0)));
        }
        out.insert("rate".into(), numbers(node.at("m_vecNoiseOffsetRate")));
    }
    mapped(node, &mut out);
    Value::Object(out)
}

fn stops(gradient: &Node) -> Value {
    Value::Array(
        gradient
            .at("m_Stops")
            .list()
            .iter()
            .map(|stop| {
                let color = stop.at("m_Color").list();
                let part = |i: usize, other: f64| neat(color.get(i).and_then(Node::number).unwrap_or(other));
                json!([neat(stop.at("m_flPosition").number().unwrap_or(0.0)), part(0, 0.0), part(1, 0.0), part(2, 0.0), part(3, 255.0)])
            })
            .collect(),
    )
}

/// Three numbers that can depend on many things.
fn vector(node: &Node, kind: &str) -> Value {
    let whole = |name: &str| json!(node.at(name).number().unwrap_or(0.0) as i64);
    let mut out = Map::new();
    out.insert("is".into(), json!(kind));
    match kind {
        "INVALID" => return Value::Null,
        "LITERAL" => return numbers(node.at("m_vLiteralValue")),
        "LITERAL_COLOR" => return Value::Array(node.at("m_LiteralColor").list().iter().take(3).map(|v| neat(v.number().unwrap_or(0.0) / 255.0)).collect()),
        "PARTICLE_VECTOR" | "PARTICLE_INITIAL_VECTOR" | "PARTICLE_VELOCITY" => {
            out.insert("field".into(), whole("m_nVectorAttribute"));
            out.insert("times".into(), numbers(node.at("m_vVectorAttributeScale")));
        }
        "CP_VALUE" => {
            out.insert("point".into(), whole("m_nControlPoint"));
            out.insert("times".into(), numbers(node.at("m_vCPValueScale")));
        }
        "CP_RELATIVE_POSITION" | "CP_RELATIVE_DIR" => {
            out.insert("point".into(), whole("m_nControlPoint"));
            out.insert("at".into(), numbers(node.at(if kind.ends_with("DIR") { "m_vCPRelativeDir" } else { "m_vCPRelativePosition" })));
        }
        "CP_DELTA" => {
            out.insert("point".into(), whole("m_nControlPoint"));
            out.insert("other".into(), whole("m_nDeltaControlPoint"));
        }
        "FLOAT_COMPONENTS" => {
            for (name, setting) in [("x", "m_FloatComponentX"), ("y", "m_FloatComponentY"), ("z", "m_FloatComponentZ")] {
                out.insert(name.into(), short(node.at(setting)));
            }
        }
        "FLOAT_INTERP_CLAMPED" | "FLOAT_INTERP_OPEN" | "FLOAT_INTERP_GRADIENT" => {
            out.insert("by".into(), short(node.at("m_FloatInterp")));
            out.insert("from".into(), json!([neat(node.at("m_flInterpInput0").number().unwrap_or(0.0)), neat(node.at("m_flInterpInput1").number().unwrap_or(1.0))]));
            if kind.ends_with("GRADIENT") {
                out.insert("stops".into(), stops(node.at("m_Gradient")));
            } else {
                out.insert("to".into(), json!([numbers(node.at("m_vInterpOutput0")), numbers(node.at("m_vInterpOutput1"))]));
            }
        }
        "RANDOM_UNIFORM" | "RANDOM_UNIFORM_OFFSET" | "CP_RELATIVE_RANDOM_DIR" => {
            out.insert("low".into(), numbers(node.at("m_vRandomMin")));
            out.insert("high".into(), numbers(node.at("m_vRandomMax")));
            if kind.ends_with("DIR") {
                out.insert("point".into(), whole("m_nControlPoint"));
            }
            if kind.ends_with("OFFSET") {
                out.insert("field".into(), whole("m_nVectorAttribute"));
                out.insert("times".into(), numbers(node.at("m_vVectorAttributeScale")));
            }
        }
        _ => {}
    }
    Value::Object(out)
}

/// A setting as short as it gets. The file writes a number that could depend
/// on something with some fifty lines about how; most of them never change.
fn short(node: &Node) -> Value {
    match node {
        Node::Null | Node::Blob(_) => Value::Null,
        Node::Bool(b) => json!(b),
        Node::Int(i) => json!(i),
        Node::UInt(u) => json!(u),
        Node::Float(f) => neat(*f),
        Node::Text(t) => json!(t),
        Node::List(list) => Value::Array(list.iter().map(short).collect()),
        Node::Object(members) => {
            let kind = node.at("m_nType").text();
            if let Some(kind) = kind.strip_prefix("PF_TYPE_") {
                return number(node, kind);
            }
            if let Some(kind) = kind.strip_prefix("PVEC_TYPE_") {
                return vector(node, kind);
            }
            if node.has("m_Stops") {
                return stops(node);
            }
            Value::Object(members.iter().map(|(name, value)| (name.clone(), short(value))).filter(|(_, value)| !value.is_null()).collect())
        }
    }
}

/// The frames of a picture that holds several, from what its header keeps besides.
pub(crate) fn runs(extra: &[u8]) -> Option<Vec<Run>> {
    let word = |at: usize| extra.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let float = |at: usize| word(at).map(f32::from_bits).filter(|v| v.is_finite());
    let away = |at: usize| word(at).map(|offset| at + offset as usize);
    let (start, count) = (word(0)? as usize, word(4)?);
    (0..count.min(256) as usize)
        .map(|i| {
            // Number, four switches, where the frames are, how many, how long, its name, and more numbers with names.
            let at = start + i * 32;
            let (list, frames) = (away(at + 8)?, word(at + 12)?);
            let frames = (0..frames.min(1024) as usize)
                .map(|f| {
                    let at = list + f * 12;
                    let image = away(at + 4)?;
                    let sides: Vec<f32> = (0..8).map(|k| float(image + k * 4)).collect::<Option<_>>()?;
                    let mut out = vec![float(at)?];
                    out.extend_from_slice(&sides[4..]);
                    if sides[..4] != sides[4..] {
                        out.extend_from_slice(&sides[..4]);
                    }
                    Some(out)
                })
                .collect::<Option<Vec<_>>>()?;
            Some(Run { number: word(at)?, once: *extra.get(at + 4)? != 0, frames })
        })
        .collect()
}

/// Unpacks what the game stored in blocks of sixteen, each with what is
/// new and what was there before.
fn unblock(bytes: &[u8]) -> Option<Vec<u8>> {
    let &[a, b, c, d] = bytes.get(..4)? else { return None };
    let length = usize::from(a) | usize::from(b) << 8 | usize::from(c) << 16;
    let rest = &bytes[4..];
    if d & 0x80 != 0 {
        return rest.get(..length).map(<[u8]>::to_vec);
    }
    let mut out: Vec<u8> = Vec::with_capacity(length);
    let mut at = 0;
    let pair = |at: usize| rest.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    while out.len() < length {
        let mask = pair(at)?;
        at += 2;
        for bit in 0..16 {
            if out.len() >= length {
                break;
            }
            if mask & (1 << bit) == 0 {
                out.push(*rest.get(at)?);
                at += 1;
                continue;
            }
            let v = usize::from(pair(at)?);
            at += 2;
            let from = out.len().checked_sub((v >> 4) + 1)?;
            for i in 0..(v & 15) + 3 {
                if out.len() < length {
                    out.push(out[from + i]);
                }
            }
        }
    }
    Some(out)
}

/// Particles saved in a file (`.vsnap_c`), with the bones they hang on.
fn kept(bytes: &[u8], bones: &[Bone]) -> Result<Kept, String> {
    let resource = Resource::parse(bytes)?;
    let data = kv3::read(&resource.block("DATA").ok_or("there is no DATA block")?.data)?;
    let raw = unblock(&resource.block("SNAP").ok_or("there is no SNAP block")?.data).ok_or("its numbers could not be unpacked")?;
    let count = data.at("num_particles").whole().unwrap_or(0) as usize;
    if count == 0 || count > MOST_KEPT {
        return Err(format!("it has {count} particles"));
    }
    let names: Vec<&str> = data.at("string_list").list().iter().map(Node::text).collect();
    let bone = |number: usize| names.get(number).and_then(|name| bones.iter().position(|b| b.name.eq_ignore_ascii_case(name))).map_or(-1, |i| i as i32);
    let mut out = Kept { count, ..Kept::default() };
    let mut at = 0;
    for list in data.at("attributes").list() {
        let size = match list.at("type").text() {
            "float3" | "vector" => 12,
            "float" | "int" | "string" | "bone" => 4,
            "skinning" => 24,
            other => return Err(format!("it has a list of {other}")),
        };
        let part = raw.get(at..at + size * count).ok_or("it ends too early")?;
        at += size * count;
        let floats = |b: &[u8]| -> Vec<f32> { b.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect() };
        match list.at("type").text() {
            "float3" | "vector" | "float" => {
                out.lists.insert(list.at("name").text().to_string(), floats(part));
            }
            "int" => {
                out.lists.insert(list.at("name").text().to_string(), part.as_chunks::<4>().0.iter().map(|b| i32::from_le_bytes(*b) as f32).collect());
            }
            "skinning" => {
                for one in part.as_chunks::<24>().0 {
                    out.bones.extend((0..4).map(|k| bone(usize::from(u16::from_le_bytes([one[k * 2], one[k * 2 + 1]])))));
                    out.shares.extend(floats(&one[8..]));
                }
            }
            _ => {}
        }
    }
    if out.lists.values().flatten().chain(&out.shares).any(|v| !v.is_finite()) {
        return Err("it has numbers that are none".into());
    }
    Ok(out)
}

/// Pitch, yaw and roll as the game means them, as a turn.
fn turned([pitch, yaw, roll]: [f32; 3]) -> [f32; 4] {
    let half = |degrees: f32| (degrees.to_radians() / 2.0).sin_cos();
    let ((sp, cp), (sy, cy), (sr, cr)) = (half(pitch), half(yaw), half(roll));
    [sr * cp * cy - cr * sp * sy, cr * sp * cy + sr * cp * sy, cr * cp * sy - sr * sp * cy, cr * cp * cy + sr * sp * sy]
}

/// Collects effects with everything in them.
struct Gathered<'a> {
    sources: &'a Sources,
    own: usize,
    effects: Vec<Effect>,
    /// Where each stands in the list, and `None` for those that are not there.
    known: HashMap<String, Option<usize>>,
    textures: Vec<String>,
    clouds: Vec<String>,
    missing: Vec<String>,
}

impl Gathered<'_> {
    fn number(list: &mut Vec<String>, path: &str) -> usize {
        list.iter().position(|p| p == path).unwrap_or_else(|| {
            list.push(path.to_string());
            list.len() - 1
        })
    }

    /// Reads an effect and those in it. `within`: the ones it is part of.
    fn effect(&mut self, path: &str, within: &mut Vec<String>) -> Option<usize> {
        let path = compiled(path);
        if within.contains(&path) || within.len() >= DEEPEST {
            log::debug!("effects: {path} is part of itself or lies too deep");
            return None;
        }
        if let Some(known) = self.known.get(&path) {
            return *known;
        }
        if self.effects.len() >= MOST {
            return None;
        }
        let read = self.sources.get(&BTreeSet::from([path.clone()])).remove(&path).ok_or_else(String::new).and_then(|(from, bytes)| {
            let resource = Resource::parse(&bytes)?;
            Ok((from, kv3::read(&resource.block("DATA").ok_or("it has no DATA block")?.data)?))
        });
        let (from, data) = match read {
            Ok(read) => read,
            Err(e) => {
                if e.is_empty() {
                    self.missing.push(path.clone());
                } else {
                    log::warn!("effects: {path} could not be read: {e}");
                }
                self.known.insert(path, None);
                return None;
            }
        };
        let mut steps = Map::new();
        for (name, mine) in STEPS {
            let on = data.at(name).list().iter().filter(|step| !matches!(step.at("m_bDisableOperator"), Node::Bool(true)));
            let list: Vec<Value> = on.map(|step| if mine == "draw" { self.drawing(step) } else { short(step) }).collect();
            if !list.is_empty() {
                steps.insert(mine.to_string(), Value::Array(list));
            }
        }
        let settings = match &data {
            Node::Object(members) => Value::Object(members.iter().filter(|(_, v)| !matches!(v, Node::List(l) if l.iter().any(|x| matches!(x, Node::Object(_))))).map(|(n, v)| (n.clone(), short(v))).filter(|(_, v)| !v.is_null()).collect()),
            _ => Value::Null,
        };
        let cloud = data.at("m_hSnapshot").text();
        let kept = (!cloud.is_empty()).then(|| Self::number(&mut self.clouds, &compiled(cloud)));
        let at = self.effects.len();
        self.known.insert(path.clone(), Some(at));
        self.effects.push(Effect { path: path.clone(), own: from < self.own, settings, steps, children: Vec::new(), kept });
        within.push(path);
        let mut children = Vec::new();
        for child in data.at("m_Children").list().iter().filter(|c| !matches!(c.at("m_bDisableChild"), Node::Bool(true))) {
            if let Some(effect) = self.effect(child.at("m_ChildRef").text(), within) {
                children.push(Child {
                    effect,
                    delay: child.at("m_flDelay").number().unwrap_or(0.0),
                    ending: matches!(child.at("m_bEndCap"), Node::Bool(true)),
                    group: 0,
                });
            }
        }
        within.pop();
        for child in &mut children {
            child.group = self.effects[child.effect].settings.get("m_nGroupID").and_then(Value::as_i64).unwrap_or(0);
        }
        self.effects[at].children = children;
        Some(at)
    }

    /// A drawing step, with its textures as numbers in the list of pictures.
    fn drawing(&mut self, step: &Node) -> Value {
        let mut out = short(step);
        let class = step.at("_class").text();
        let plain = PLAIN.iter().find(|(kind, _)| kind.is_empty() || *kind == class).map_or("", |(_, path)| path);
        let one = step.at("m_hTexture").text();
        let Some(settings) = out.as_object_mut() else { return out };
        let list = settings.entry("m_vecTexturesInput").or_insert_with(|| json!([]));
        if let Some(list) = list.as_array_mut() {
            if list.is_empty() && class.starts_with("C_OP_Render") {
                list.push(json!({ "m_hTexture": if one.is_empty() { plain } else { one } }));
            }
            for layer in list {
                let Some(layer) = layer.as_object_mut() else { continue };
                // A layer that names no texture has the usual one: a soft dot, which gives a card its round shape.
                let named = layer.remove("m_hTexture");
                let path = named.as_ref().map_or(Some(plain), Value::as_str).unwrap_or_default();
                if !path.is_empty() && layer.get("m_bReplaceTextureWithGradient") != Some(&json!(true)) {
                    layer.insert("picture".into(), json!(Self::number(&mut self.textures, &compiled(path))));
                }
            }
        }
        out
    }
}

type Unpacked = Result<(Picture, Vec<Run>), String>;

/// Unpacks the pictures, smaller until all of them fit.
fn pictures(sources: &Sources, own: usize, paths: &[String], missing: &mut Vec<String>) -> (Vec<Pictured>, Vec<u8>) {
    let files = sources.get(&paths.iter().cloned().collect());
    let unpack = |path: &String, side: u32| -> Unpacked {
        let (_, bytes) = files.get(path).ok_or_else(String::new)?;
        let resource = Resource::parse(bytes)?;
        let sheet = Stored::of(bytes, &resource)?.extras.iter().find(|(kind, _)| *kind == 2).and_then(|(_, extra)| runs(extra)).unwrap_or_default();
        let many = sheet.iter().map(|r| r.frames.len()).sum::<usize>() > 1;
        Ok((texture::read_from(bytes, &resource, if many { side * 2 } else { side }, Keep::Color)?, sheet))
    };
    let mut side = SIDE;
    let read = loop {
        let read: Vec<Unpacked> = preview::in_parallel(paths, |path| unpack(path, side)).into_iter().map(|p| p.unwrap_or_else(|| Err("it was not unpacked".into()))).collect();
        let size: usize = read.iter().flatten().map(|(p, _)| p.pixels.len()).sum();
        if size <= MOST_PIXELS || side <= 32 {
            break read;
        }
        side /= 2;
    };
    let mut data = Vec::new();
    let list = paths
        .iter()
        .zip(read)
        .map(|(name, picture)| {
            let (picture, runs) = picture.unwrap_or_else(|e| {
                if e.is_empty() {
                    missing.push(name.clone());
                } else {
                    log::warn!("effects: {name} could not be unpacked: {e}");
                }
                // Nothing to be seen, so that a layer without its picture does not become a white square.
                (Picture { width: 1, height: 1, pixels: vec![0; 4], channels: 4 }, Vec::new())
            });
            let at = data.len();
            data.extend_from_slice(&picture.pixels);
            Pictured { name: name.clone(), own: files.get(name).is_some_and(|(from, _)| *from < own), width: picture.width, height: picture.height, at, runs }
        })
        .collect();
    (list, data)
}

/// The effects a model shows by itself, as the bytes the window plays them
/// from. `own` is how many of the sources belong to the mod (they come first).
pub fn play(sources: &Sources, own: usize, model: &str) -> Result<Vec<u8>, String> {
    these(sources, own, model, None)
}

/// The same for effects that something else names, played on a model.
pub fn these(sources: &Sources, own: usize, model: &str, named: Option<&[Named]>) -> Result<Vec<u8>, String> {
    let begun = std::time::Instant::now();
    let path = compiled(model);
    let bytes = sources.one(&path).ok_or_else(|| format!("{path} is not there"))?;
    let resource = Resource::parse(&bytes)?;
    let named = match named {
        Some(named) => named.to_vec(),
        None => {
            let data = kv3::read(&resource.block("DATA").ok_or("the model has no DATA block")?.data)?;
            // Only a hero's model is in the game's list of heroes.
            let list = if path.starts_with("models/heroes") { preview::hero_list(sources).map_err(|e| log::debug!("effects: {e}")).ok() } else { None };
            of_model(&data, list.as_ref(), &path)
        }
    };
    let bones = mesh::bones_of(&bytes)?;
    let stands = anim::placed(&bones, |i| bones[i].rest);
    let points = if named.is_empty() { Vec::new() } else { spots_of(&resource, sources) };

    let mut all = Gathered { sources, own, effects: Vec::new(), known: HashMap::new(), textures: Vec::new(), clouds: Vec::new(), missing: Vec::new() };
    let mut roots = Vec::new();
    for effect in &named {
        let Some(number) = all.effect(&effect.path, &mut Vec::new()) else { continue };
        let hangs = if effect.hangs.is_empty() { hangs_of(sources, &effect.path, &effect.set_up) } else { effect.hangs.clone() };
        let on = hangs.iter().map(|hang| point(hang, &points, &bones, &stands)).collect();
        roots.push(Root { effect: number, points: on, start: effect.start, again: effect.again });
    }
    let files = sources.get(&all.clouds.iter().cloned().collect());
    let kept = all
        .clouds
        .iter()
        .map(|path| match files.get(path).map(|(_, bytes)| kept(bytes, &bones)) {
            Some(Ok(kept)) => kept,
            Some(Err(e)) => {
                log::warn!("effects: {path} could not be read: {e}");
                Kept::default()
            }
            None => {
                all.missing.push(path.clone());
                Kept::default()
            }
        })
        .collect();
    let bodily = all.effects.iter().flat_map(|e| e.steps.values()).filter_map(Value::as_array).flatten().filter_map(|step| step.get("_class")?.as_str()).any(|class| BODILY.contains(&class));
    let body = if bodily { body_of(&resource, &bones, &stands) } else { BTreeMap::new() };
    let (pictures, pixels) = pictures(sources, own, &all.textures, &mut all.missing);
    let scene = Scene { roots, effects: all.effects, pictures, kept, body, missing: all.missing };
    let mut json = serde_json::to_vec(&scene).map_err(|e| e.to_string())?;
    json.resize(json.len().div_ceil(4) * 4, b' ');
    let mut out = Vec::with_capacity(8 + json.len() + pixels.len());
    out.extend_from_slice(b"DCME");
    out.extend_from_slice(&(json.len() as u32).to_le_bytes());
    out.extend_from_slice(&json);
    out.extend_from_slice(&pixels);
    log::info!(
        "effects: {path} shows {}, {} with those in them, {} picture(s), {} missing file(s), {} bytes of description and {} of pictures in {} ms",
        scene.roots.len(),
        scene.effects.len(),
        scene.pictures.len(),
        scene.missing.len(),
        json.len(),
        pixels.len(),
        begun.elapsed().as_millis()
    );
    for file in &scene.missing {
        log::debug!("effects: neither the mod nor the game has {file}");
    }
    Ok(out)
}

/// Where an effect hangs by what its own file says: in the set-up with a
/// name, or in the one for looking at it.
fn hangs_of(sources: &Sources, path: &str, set_up: &str) -> Vec<Hang> {
    let data = sources.one(&compiled(path)).and_then(|bytes| Resource::parse(&bytes).ok()).and_then(|r| kv3::read(&r.block("DATA")?.data).ok()).unwrap_or(Node::Null);
    let list = data.at("m_controlPointConfigurations").list();
    let called = |name: &str| list.iter().find(|c| c.at("m_name").text() == name);
    let Some(chosen) = called(set_up).or_else(|| called("preview")).or_else(|| list.first()) else { return Vec::new() };
    chosen
        .at("m_drivers")
        .list()
        .iter()
        .map(|d| Hang {
            number: d.at("m_iControlPoint").whole().unwrap_or(0) as usize,
            on: if d.at("m_iAttachType").text().contains("POINT") || d.at("m_iAttachType").text().contains("BONE") { d.at("m_attachmentName").text().to_string() } else { String::new() },
            offset: three(d.at("m_vecOffset")),
            angles: three(d.at("m_angOffset")),
            stays: !goes_along(d.at("m_iAttachType").text()),
        })
        .collect()
}

/// Where that is on the model as it was made.
fn point(hang: &Hang, points: &[Spot], bones: &[Bone], stands: &[Stand]) -> Point {
    let bone_of = |name: &str| bones.iter().position(|b| b.name.eq_ignore_ascii_case(name));
    let (bone, stand) = match points.iter().find(|(name, ..)| name.eq_ignore_ascii_case(&hang.on)) {
        Some((_, bone, on_it)) => match bone_of(bone) {
            Some(i) => (Some(i), stands[i].with(on_it)),
            None => (None, *on_it),
        },
        None => match bone_of(&hang.on).filter(|_| !hang.on.is_empty()) {
            Some(i) => (Some(i), stands[i]),
            None => {
                if !hang.on.is_empty() {
                    log::debug!("effects: the model has no point {}, so what hangs there is shown at its feet", hang.on);
                }
                (None, Stand::default())
            }
        },
    };
    let stand = stand.with(&Stand { turn: turned(hang.angles), place: hang.offset, scale: 1.0 });
    // The model itself never goes anywhere.
    Point { number: hang.number, bone: bone.map_or(-1, |i| i as i32), place: stand.matrix(), stays: hang.stays && bone.is_some() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kv3::testing::{encode, T};
    use crate::preview::testing::{color, file};
    use crate::preview::Archive;
    use crate::resource::ResourceBlock;
    use crate::testutil::build_vpk;

    const MODEL: &str = "models/heroes_wip/imp/imp.vmdl_c";
    const TEXT: &str = "{\n\tparticle_cfg_list = \n\t[\n\t\t{\n\t\t\tname = resource:\"particles/imp/glow.vpcf\"\n\t\t\tconfig = \"preview\"\n\t\t},\n\t\t{\n\t\t\tname = resource:\"particles/imp/glow.vpcf\"\n\t\t},\n\t]\n\tother = resource:\"particles/imp/unused.vpcf\"\n}";

    fn data(value: T) -> Vec<u8> {
        file(&[], vec![ResourceBlock { kind: *b"DATA", data: encode(&value) }])
    }

    fn node(value: T) -> Node {
        kv3::read(&encode(&value)).unwrap()
    }

    fn numbers_of(list: &[f32]) -> T<'static> {
        T::List(list.iter().map(|v| T::F(*v)).collect())
    }

    /// A model with two bones, and a point on the second one that is turned a quarter around what is up.
    fn imp() -> Vec<u8> {
        let words = |list: &[&'static str]| T::List(list.iter().map(|v| T::S(v)).collect());
        let skeleton = T::Obj(vec![
            ("m_boneName", words(&["root", "hand"])),
            ("m_nParent", T::List(vec![T::I(-1), T::I(0)])),
            ("m_bonePosParent", T::List(vec![numbers_of(&[0.0, 0.0, 10.0]), numbers_of(&[5.0, 0.0, 0.0])])),
            ("m_boneRotParent", T::List(vec![numbers_of(&[0.0, 0.0, 0.0, 1.0]), numbers_of(&[0.0, 0.0, 0.0, 1.0])])),
        ]);
        let model = T::Obj(vec![("m_modelInfo", T::Obj(vec![("m_keyValueText", T::S(TEXT))])), ("m_modelSkeleton", skeleton)]);
        let half = std::f32::consts::FRAC_1_SQRT_2;
        let palm = T::Obj(vec![(
            "value",
            T::Obj(vec![
                ("m_name", T::S("palm")),
                ("m_influenceNames", words(&["hand"])),
                ("m_vInfluenceRotations", T::List(vec![numbers_of(&[0.0, 0.0, half, half])])),
                ("m_vInfluenceOffsets", T::List(vec![numbers_of(&[1.0, 0.0, 0.0])])),
            ]),
        )]);
        let hit = |bone: &'static str, low: [f32; 3], high: [f32; 3], radius: f32| T::Obj(vec![("m_sBoneName", T::S(bone)), ("m_vMinBounds", numbers_of(&low)), ("m_vMaxBounds", numbers_of(&high)), ("m_flShapeRadius", T::F(radius))]);
        // A bar, a box, and one on a bone that is not there.
        let boxes = vec![hit("Hand", [0.0, 0.0, -2.0], [0.0, 0.0, 2.0], 1.5), hit("root", [-1.0, -1.0, 0.0], [1.0, 1.0, 8.0], 0.0), hit("tail", [0.0; 3], [1.0; 3], 1.0)];
        let sets = vec![T::Obj(vec![("value", T::Obj(vec![("m_name", T::S("default")), ("m_HitBoxes", T::List(boxes))]))]), T::Obj(vec![("m_name", T::S("empty")), ("m_HitBoxes", T::List(vec![]))])];
        let mesh = T::Obj(vec![("m_attachments", T::List(vec![palm])), ("m_hitboxsets", T::List(sets))]);
        file(&[], vec![ResourceBlock { kind: *b"DATA", data: encode(&model) }, ResourceBlock { kind: *b"MDAT", data: encode(&mesh) }])
    }

    fn step(class: &'static str, more: Vec<(&'static str, T<'static>)>) -> T<'static> {
        T::Obj(std::iter::once(("_class", T::S(class))).chain(more).collect())
    }

    fn glow(child: &'static str) -> Vec<u8> {
        let layer = |path, more: Vec<(&'static str, T<'static>)>| T::Obj(std::iter::once(("m_hTexture", T::S(path))).chain(more).collect());
        let sprites = step("C_OP_RenderSprites", vec![("m_vecTexturesInput", T::List(vec![layer("materials/imp/glow.vtex", vec![]), layer("materials/imp/lost.vtex", vec![]), T::Obj(vec![("m_flTextureBlend", T::F(0.5))])]))]);
        let driver = T::Obj(vec![("m_iControlPoint", T::I(1)), ("m_iAttachType", T::S("PATTACH_POINT_FOLLOW")), ("m_attachmentName", T::S("palm")), ("m_vecOffset", numbers_of(&[2.0, 0.0, 0.0])), ("m_angOffset", numbers_of(&[0.0, 0.0, 0.0]))]);
        let children = T::List(vec![T::Obj(vec![("m_ChildRef", T::S(child)), ("m_flDelay", T::F(0.5))]), T::Obj(vec![("m_ChildRef", T::S("particles/imp/not_there.vpcf"))])]);
        data(T::Obj(vec![
            ("m_nMaxParticles", T::I(32)),
            ("m_Emitters", T::List(vec![step("C_OP_ContinuousEmitter", vec![("m_flEmitRate", T::F(4.0))])])),
            ("m_Renderers", T::List(vec![sprites])),
            ("m_Children", children),
            ("m_controlPointConfigurations", T::List(vec![T::Obj(vec![("m_name", T::S("preview")), ("m_drivers", T::List(vec![driver]))])])),
        ]))
    }

    fn open(bytes: &[u8]) -> (Value, &[u8]) {
        assert_eq!(&bytes[..4], b"DCME");
        let length = u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize;
        (serde_json::from_slice(&bytes[8..8 + length]).unwrap(), &bytes[8 + length..])
    }

    #[test]
    fn a_model_and_its_hero_name_their_effects_once() {
        let named = |list: &[Named]| list.iter().map(|n| n.path.clone()).collect::<Vec<_>>();
        let model = node(T::Obj(vec![("m_modelInfo", T::Obj(vec![("m_keyValueText", T::S(TEXT))]))]));
        assert_eq!(named(&of_model(&model, None, MODEL)), ["particles/imp/glow.vpcf"]);
        let point = |number, kind, name| T::Obj(vec![("m_nCP", T::I(number)), ("m_eAttachmentType", T::S(kind)), ("m_strAttachmentName", T::S(name))]);
        let hero = |model: &'static str, effect: &'static str| {
            T::Obj(vec![
                ("m_strModelName", T::S(model)),
                ("m_hAmbientParticle", T::S(effect)),
                ("m_vecAmbientParticleSettings", T::List(vec![point(0, "PATTACH_ABSORIGIN_FOLLOW", ""), point(1, "PATTACH_POINT_FOLLOW", "palm")])),
            ])
        };
        let heroes = node(T::Obj(vec![("hero_other", hero("models/other.vmdl", "particles/other.vpcf")), ("hero_imp", hero("models/heroes_wip/imp/imp.vmdl", "particles/imp/flame.vpcf"))]));
        let all = of_model(&model, Some(&heroes), MODEL);
        assert_eq!(named(&all), ["particles/imp/glow.vpcf", "particles/imp/flame.vpcf"]);
        let hangs: Vec<_> = all[1].hangs.iter().map(|h| (h.number, h.on.as_str())).collect();
        assert_eq!(hangs, [(0, ""), (1, "palm")]);
        // The same effect named by both plays once, and a hero without one adds nothing.
        let again = node(T::Obj(vec![("hero_imp", hero("models/heroes_wip/imp/imp.vmdl", "particles/imp/glow.vpcf"))]));
        assert_eq!(of_model(&model, Some(&again), MODEL).len(), 1);
        assert_eq!(of_model(&Node::Null, Some(&again), "models/nobody.vmdl_c"), []);
        assert_eq!(named_in("not a list at all"), []);
    }

    #[test]
    fn settings_get_as_short_as_they_go() {
        let one = |value: T| short(&node(value));
        let float = |kind: &'static str, more: Vec<(&'static str, T<'static>)>| T::Obj(std::iter::once(("m_nType", T::S(kind))).chain(more).collect());
        assert_eq!(one(float("PF_TYPE_LITERAL", vec![("m_flLiteralValue", T::F(0.1))])), json!(0.1));
        assert_eq!(one(float("PF_TYPE_PARTICLE_DETAIL_LEVEL", vec![("m_flLOD0", T::F(1.0)), ("m_flLOD3", T::F(9.0))])), json!(9));
        assert_eq!(
            one(float("PF_TYPE_RANDOM_BIASED", vec![("m_flRandomMin", T::F(1.0)), ("m_flRandomMax", T::F(2.5)), ("m_nBiasType", T::S("PF_BIAS_TYPE_GAIN")), ("m_flBiasParameter", T::F(-0.25)), ("m_nRandomMode", T::S("PF_RANDOM_MODE_VARYING"))])),
            json!({ "is": "RANDOM", "low": 1, "high": 2.5, "bias": ["GAIN", -0.25], "anew": true })
        );
        let spot = |x: f32, y: f32| T::Obj(vec![("x", T::F(x)), ("y", T::F(y)), ("m_flSlopeIncoming", T::F(1.0)), ("m_flSlopeOutgoing", T::F(2.0))]);
        let curve = T::Obj(vec![("m_spline", T::List(vec![spot(0.0, 0.5), spot(1.0, 1.0)])), ("m_vDomainMins", numbers_of(&[0.0, 0.25])), ("m_vDomainMaxs", numbers_of(&[2.0, 4.0]))]);
        assert_eq!(
            one(float("PF_TYPE_PARTICLE_AGE_NORMALIZED", vec![("m_nMapType", T::S("PF_MAP_TYPE_CURVE")), ("m_nInputMode", T::S("PF_INPUT_MODE_LOOPED")), ("m_Curve", curve)])),
            json!({ "is": "PARTICLE_AGE_NORMALIZED", "curve": [[0, 0.5, 1, 2], [1, 1, 1, 2]], "least": 0.25, "most": 4, "length": 2 })
        );
        assert_eq!(
            one(float("PF_TYPE_CONTROL_POINT_COMPONENT", vec![("m_nControlPoint", T::I(5)), ("m_nVectorComponent", T::I(2)), ("m_nMapType", T::S("PF_MAP_TYPE_REMAP")), ("m_flInput1", T::F(1.0)), ("m_flOutput0", T::F(3.0)), ("m_flOutput1", T::F(6.0))])),
            json!({ "is": "CONTROL_POINT_COMPONENT", "point": 5, "part": 2, "from": [0, 1], "to": [3, 6] })
        );
        // Colors come from 0 to 1, and what is not set is left out.
        let rgb = T::List(vec![T::I(255), T::I(51), T::I(0)]);
        assert_eq!(one(float("PVEC_TYPE_LITERAL_COLOR", vec![("m_LiteralColor", rgb)])), json!([1, 0.2, 0]));
        assert_eq!(one(float("PF_TYPE_INVALID", vec![])), Value::Null);
        let stop = |at: f32, r: i32| T::Obj(vec![("m_flPosition", T::F(at)), ("m_Color", T::List(vec![T::I(r), T::I(0), T::I(0)]))]);
        assert_eq!(one(T::Obj(vec![("m_Gradient", T::Obj(vec![("m_Stops", T::List(vec![stop(0.0, 9), stop(1.0, 200)]))])), ("m_flGone", float("PF_TYPE_INVALID", vec![]))])), json!({ "m_Gradient": [[0, 9, 0, 0, 255], [1, 200, 0, 0, 255]] }));
    }

    #[test]
    fn frames_of_a_picture_are_found() {
        // One run with two frames; the second has empty edges, so what is left of it is given too.
        let mut bytes: Vec<u8> = Vec::new();
        let mut word = |v: u32| bytes.extend_from_slice(&v.to_le_bytes());
        [8, 1].into_iter().for_each(&mut word);
        // Number, switches, how far to the list of frames, how many, how long, the name and more.
        [7, 1, 32 - 8, 2, 1.0f32.to_bits(), 0, 0, 0].into_iter().for_each(&mut word);
        // Each frame: how long it stands, how far to its place, how many places.
        [0.5f32.to_bits(), 24 - 4, 1, 0.25f32.to_bits(), 24 + 32 - 16, 1].into_iter().for_each(&mut word);
        for v in [0.0f32, 0.0, 0.5, 1.0, 0.0, 0.0, 0.5, 1.0, 0.6, 0.1, 0.9, 0.9, 0.5, 0.0, 1.0, 1.0] {
            word(v.to_bits());
        }
        let found = runs(&bytes).unwrap();
        assert_eq!((found.len(), found[0].number, found[0].once), (1, 7, true));
        assert_eq!(found[0].frames, [vec![0.5, 0.0, 0.0, 0.5, 1.0], vec![0.25, 0.5, 0.0, 1.0, 1.0, 0.6, 0.1, 0.9, 0.9]]);
        // Cut short, it is no list at all.
        assert_eq!(runs(&bytes[..bytes.len() - 4]).map(|r| r.len()), None);
        assert_eq!(runs(&[1, 2, 3]).map(|r| r.len()), None);
    }

    #[test]
    fn packed_numbers_are_unpacked() {
        // Three as they are, then six more from three back.
        assert_eq!(unblock(&[9, 0, 0, 0, 0b1000, 0, 1, 2, 3, 0x23, 0]).unwrap(), [1, 2, 3, 1, 2, 3, 1, 2, 3]);
        assert_eq!(unblock(&[2, 0, 0, 0x80, 5, 6, 7]).unwrap(), [5, 6]);
        // From before the beginning, or cut short.
        assert_eq!(unblock(&[9, 0, 0, 0, 1, 0, 0x23, 0]), None);
        assert_eq!(unblock(&[9, 0, 0, 0, 0, 0, 1]), None);
    }

    #[test]
    fn saved_particles_know_their_bones() {
        let list = |name: &'static str, kind: &'static str| T::Obj(vec![("name", T::S(name)), ("type", T::S(kind))]);
        let head = |lists: Vec<T<'static>>| encode(&T::Obj(vec![("num_particles", T::I(1)), ("string_list", T::List(vec![T::S("HAND"), T::S("tail")])), ("attributes", T::List(lists))]));
        let mut raw: Vec<u8> = [1.0f32, 2.0, 3.0].iter().flat_map(|v| v.to_le_bytes()).collect();
        raw.extend([0u16, 1, 0, 0].iter().flat_map(|v| v.to_le_bytes()));
        raw.extend([0.75f32, 0.25, 0.0, 0.0].iter().flat_map(|v| v.to_le_bytes()));
        let stored = |raw: &[u8]| [&(raw.len() as u32 | 0x8000_0000).to_le_bytes()[..], raw].concat();
        let snapshot = |lists, raw: &[u8]| file(&[], vec![ResourceBlock { kind: *b"DATA", data: head(lists) }, ResourceBlock { kind: *b"SNAP", data: stored(raw) }]);
        let bones = mesh::bones_of(&imp()).unwrap();
        let found = kept(&snapshot(vec![list("position", "float3"), list("skinning", "skinning")], &raw), &bones).unwrap();
        assert_eq!((found.count, found.lists["position"].as_slice()), (1, &[1.0, 2.0, 3.0][..]));
        assert_eq!((found.bones, found.shares), (vec![1, -1, 1, 1], vec![0.75, 0.25, 0.0, 0.0]));
        assert!(kept(&snapshot(vec![list("position", "float3")], &raw[..8]), &bones).unwrap_err().contains("too early"));
        let none = f32::NAN.to_le_bytes().repeat(3);
        assert!(kept(&snapshot(vec![list("position", "float3")], &none), &bones).unwrap_err().contains("numbers that are none"));
    }

    #[test]
    fn a_model_comes_with_its_effects_where_they_hang() {
        let folder = tempfile::tempdir().unwrap();
        let archive = |name: &str, files: &[(&str, &[u8])]| {
            let dir = folder.path().join(name);
            std::fs::write(&dir, build_vpk(files)).unwrap();
            Archive { dir, chunks: Vec::new() }
        };
        // The effect has one in it that has the first in it again; that one is left out.
        let game = archive("game_dir.vpk", &[(MODEL, &imp()), ("particles/imp/glow.vpcf_c", &glow("particles/imp/spark.vpcf")), ("particles/imp/spark.vpcf_c", &glow("particles/imp/glow.vpcf")), ("materials/imp/glow.vtex_c", &color([10, 20, 30]))]);
        let own = archive("mod_dir.vpk", &[("materials/imp/glow.vtex_c", &color([200, 0, 0]))]);
        let bytes = play(&Sources { archives: vec![own, game] }, 1, "models/heroes_wip/imp/imp.vmdl").unwrap();
        let (scene, pixels) = open(&bytes);
        // The hand is at 5/0/10, the palm 1 further and turned to the left, and the effect hangs 2 ahead of it.
        assert_eq!(scene["roots"][0]["points"][0]["number"], 1);
        assert_eq!(scene["roots"][0]["points"][0]["bone"], 1);
        let place: Vec<f64> = scene["roots"][0]["points"][0]["place"].as_array().unwrap().iter().map(|v| (v.as_f64().unwrap() * 1000.0).round() / 1000.0).collect();
        assert_eq!(place, [0.0, -1.0, 0.0, 6.0, 1.0, 0.0, 0.0, 2.0, 0.0, 0.0, 1.0, 10.0]);
        let names: Vec<&str> = scene["effects"].as_array().unwrap().iter().map(|e| e["path"].as_str().unwrap()).collect();
        assert_eq!(names, ["particles/imp/glow.vpcf_c", "particles/imp/spark.vpcf_c"]);
        assert_eq!(scene["effects"][0]["children"], json!([{ "effect": 1, "delay": 0.5, "ending": false, "group": 0 }]));
        assert_eq!(scene["effects"][1]["children"], json!([]));
        assert_eq!(scene["effects"][0]["steps"]["make"], json!([{ "_class": "C_OP_ContinuousEmitter", "m_flEmitRate": 4 }]));
        assert_eq!(scene["effects"][0]["steps"]["draw"][0]["m_vecTexturesInput"], json!([{ "picture": 0 }, { "picture": 1 }, { "m_flTextureBlend": 0.5, "picture": 2 }]));
        assert_eq!(scene["effects"][0]["settings"]["m_nMaxParticles"], 32);
        // The mod's picture is the one that is shown; the one nobody has shows nothing.
        assert_eq!((scene["pictures"][0]["own"].clone(), &pixels[..4]), (json!(true), &[200, 0, 0, 255][..]));
        assert_eq!((scene["pictures"][1]["width"].clone(), &pixels[pixels.len() - 4..]), (json!(1), &[0, 0, 0, 0][..]));
        // A layer that names none has the usual soft dot.
        assert_eq!(scene["pictures"][2]["name"], "materials/particle/base_sprite.vtex_c");
        assert_eq!(scene["missing"], json!(["particles/imp/not_there.vpcf_c", "materials/imp/lost.vtex_c", "materials/particle/base_sprite.vtex_c"]));
        assert!(scene["body"].is_null() && scene["roots"][0]["start"].is_null(), "nothing of it needs the shapes of the body, and it begins at once");
        assert!(play(&Sources { archives: Vec::new() }, 0, "models/nobody.vmdl").unwrap_err().contains("is not there"));
    }

    #[test]
    fn effects_know_the_body_and_when_they_begin() {
        let folder = tempfile::tempdir().unwrap();
        let driver = |number: i32, how: &'static str, on: &'static str, up: f32| T::Obj(vec![("m_iControlPoint", T::I(number)), ("m_iAttachType", T::S(how)), ("m_attachmentName", T::S(on)), ("m_vecOffset", numbers_of(&[0.0, 0.0, up]))]);
        let set_up = |name: &'static str, drivers: Vec<T<'static>>| T::Obj(vec![("m_name", T::S(name)), ("m_drivers", T::List(drivers))]);
        let skin = data(T::Obj(vec![
            ("m_Initializers", T::List(vec![step("C_INIT_CreateOnModel", vec![])])),
            ("m_controlPointConfigurations", T::List(vec![set_up("preview", vec![driver(0, "PATTACH_WORLDORIGIN", "", 3.0)]), set_up("anim", vec![driver(0, "PATTACH_POINT", "palm", 1.0), driver(2, "PATTACH_BONE_FOLLOW", "root", 0.0)])])),
        ]));
        let dir = folder.path().join("game_dir.vpk");
        std::fs::write(&dir, build_vpk(&[(MODEL, &imp()), ("particles/imp/skin.vpcf_c", &skin)])).unwrap();
        let sources = Sources { archives: vec![Archive { dir, chunks: Vec::new() }] };
        let effect = "particles/imp/skin.vpcf";
        let nowhere = (String::new(), "PATTACH_INVALID".to_string());
        let named = [
            Named::set_up(effect, ""),
            Named::set_up(effect, "anim").with_round(0.5, true),
            Named::hung(effect, &[(String::new(), "point".into()), ("palm".into(), "point_follow".into()), nowhere.clone()]),
            Named::hung(effect, &[nowhere]),
        ];
        let bytes = these(&sources, 0, MODEL, Some(&named)).unwrap();
        let (scene, _) = open(&bytes);
        assert_eq!(scene["body"], json!({ "default": [{ "bone": 1, "from": [5.0, 0.0, 8.0], "to": [5.0, 0.0, 12.0], "radius": 1.5 }, { "bone": 0, "from": [0.0, 0.0, 11.0], "to": [0.0, 0.0, 17.0], "radius": 1.0 }] }));
        // Number, bone, how high, and whether it stays where it was put.
        let points = |root: usize| -> Vec<(i64, i64, f64, bool)> { scene["roots"][root]["points"].as_array().unwrap().iter().map(|p| (p["number"].as_i64().unwrap(), p["bone"].as_i64().unwrap(), p["place"][11].as_f64().unwrap(), p["stays"] == json!(true))).collect() };
        assert_eq!(points(0), [(0, -1, 3.0, false)], "without a name it is the one for looking at it");
        assert_eq!(points(1), [(0, 1, 11.0, true), (2, 0, 10.0, false)]);
        assert_eq!(points(2), [(0, -1, 0.0, false), (1, 1, 10.0, false)]);
        assert_eq!(points(3), points(0), "nothing was said about where it hangs");
        let times: Vec<(Value, Value)> = (0..4).map(|i| (scene["roots"][i]["start"].clone(), scene["roots"][i]["again"].clone())).collect();
        assert_eq!(times[1], (json!(0.5), json!(true)));
        assert!(times[0].0.is_null() && times[0].1.is_null());
        assert_eq!(scene["effects"].as_array().unwrap().len(), 1, "it is the same one each time");
    }
}
