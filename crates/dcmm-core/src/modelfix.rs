//! Hero models (`*.vmdl_c`) made before the game update of 16 October 2026.
//!
//! Two things changed for them in that update:
//!
//! * Footsteps: a model binds its animation sounds (footsteps, landings,
//!   reloads) in its metadata text, a KV3 text document kept as a string in
//!   the model's `DATA` block (`m_modelInfo.m_keyValueText`). The block that
//!   does it is now called `TaggedSoundSettings_t`; older models call it
//!   `CitadelTaggedSoundSettings_t`, which the game no longer reads, so those
//!   skins make no footstep sounds. DCMM renames the block in place.
//! * Camera and aim: the attachment points the camera and aiming hang off
//!   (`standing_pivot`, `crouching_pivot`, `aim`, the camera poses and the
//!   rest on the `root_motion` bone) moved to a frame turned by 120 degrees
//!   about the diagonal. In older models the two pivots carry the rotation
//!   (-0.5, -0.5, -0.5, 0.5); in current ones none. A real skin from August
//!   2026 converted with the inverse rotation gives exactly the current
//!   game's points (offsets (x, y, z) become (z, x, y)), so DCMM converts
//!   the mod's own points in place, which keeps any custom positioning.
//!
//! The rename keeps the text the same length (the new name is padded with
//! spaces, which KV3 text allows before the `=`), so the KV3 block changes
//! one string and nothing moves; see [`crate::kv3`].

use crate::kv3::{Block, Pos, Value};
use crate::resource::Resource;

pub const LEGACY_SOUNDS: &str = "CitadelTaggedSoundSettings_t";
pub const CURRENT_SOUNDS: &str = "TaggedSoundSettings_t";
const PIVOTS: [&str; 2] = ["standing_pivot", "crouching_pivot"];
const ROOT_BONE: &str = "root_motion";
/// The pivots' rotation in the old frame (x, y, z, w).
const OLD_PIVOT: [f64; 4] = [-0.5, -0.5, -0.5, 0.5];
/// Turns old-frame points into the current frame (the inverse of `OLD_PIVOT`).
const TO_CURRENT: [f64; 4] = [0.5, 0.5, 0.5, 0.5];
const NO_ROTATION: [f64; 4] = [0.0, 0.0, 0.0, 1.0];
/// A pivot this close to a frame's rotation is in that frame; the two
/// frames are 120 degrees apart.
const FRAME_TOLERANCE: f64 = 30.0;

/// Where a model stands. `Err` from [`check`] means it could not be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ModelReport {
    /// The footstep block has its old name and can be renamed.
    pub legacy_footsteps: bool,
    /// The camera pivots are in the frame from before the update.
    pub old_camera: bool,
    /// Every point to convert can be changed in place.
    pub camera_fixable: bool,
}

impl ModelReport {
    pub fn is_outdated(&self) -> bool {
        self.legacy_footsteps || self.old_camera
    }
}

/// Whether a path in a VPK is a hero model DCMM checks.
pub fn is_hero_model(path: &str) -> bool {
    let path = path.to_ascii_lowercase();
    path.starts_with("models/heroes") && path.ends_with(".vmdl_c")
}

pub fn check(bytes: &[u8]) -> Result<ModelReport, String> {
    let resource = Resource::parse(bytes)?;
    let mut report = ModelReport::default();
    if let Some(data) = resource.block("DATA") {
        let (block, root) = Block::decode(&data.data)?;
        if let Some(text) = metadata_text(&block, &root) {
            report.legacy_footsteps = legacy_footstep_span(text).is_some();
        }
    }
    let mut fixable = true;
    for mesh in resource.blocks.iter().filter(|b| b.is("MDAT")) {
        // A mesh this code cannot read is left alone, it is not a finding.
        let Ok((block, root)) = Block::decode(&mesh.data) else { continue };
        let found = mesh_frame(|v| block.text(v), &root);
        if found.frame == Frame::Old {
            report.old_camera = true;
            fixable &= found.points.iter().all(RootPoint::is_patchable);
        }
    }
    report.camera_fixable = report.old_camera && fixable;
    Ok(report)
}

/// The model with what `report` found fixed: the footstep block renamed
/// and the camera points converted. An error says why it was not done.
pub fn fix_model(bytes: &[u8], report: &ModelReport) -> Result<Vec<u8>, String> {
    let mut resource = Resource::parse(bytes)?;
    if report.legacy_footsteps {
        rename_footsteps(&mut resource)?;
    }
    if report.old_camera {
        if !report.camera_fixable {
            return Err("the camera points cannot be changed in place".into());
        }
        let converted = convert_camera(&mut resource)?;
        log::debug!("health: converted {converted} camera and aim point(s) to the current frame");
    }
    Ok(resource.to_bytes())
}

/// The model with its footstep block renamed. An error says why it was not
/// done (nothing to rename, or a block DCMM does not recognise).
pub fn fix_footsteps(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let mut resource = Resource::parse(bytes)?;
    rename_footsteps(&mut resource)?;
    Ok(resource.to_bytes())
}

fn rename_footsteps(resource: &mut Resource) -> Result<(), String> {
    let index = resource.blocks.iter().position(|b| b.is("DATA")).ok_or("the model has no DATA block")?;
    let (mut block, root) = Block::decode(&resource.blocks[index].data)?;
    let Some(Value::Str(Some(string))) = root.get("m_modelInfo").and_then(|i| i.get("m_keyValueText")) else {
        return Err("the model has no metadata text".into());
    };
    let string = *string;
    let text = block.string(string).ok_or("the metadata text is not readable")?.to_string();
    let (start, end) = legacy_footstep_span(&text).ok_or("there is no old footstep block to rename")?;
    let mut renamed = String::with_capacity(text.len());
    renamed.push_str(&text[..start]);
    renamed.push_str(CURRENT_SOUNDS);
    renamed.push_str(&" ".repeat(LEGACY_SOUNDS.len() - CURRENT_SOUNDS.len()));
    renamed.push_str(&text[end..]);
    block.replace_string(string, &renamed)?;
    let data = block.to_bytes();
    // Read the new block back before it is used.
    let (check_block, check_root) = Block::decode(&data)?;
    let check_text = metadata_text(&check_block, &check_root).ok_or("the renamed text did not read back")?;
    if check_text != renamed || find_key(check_text, CURRENT_SOUNDS).is_none() {
        return Err("the renamed text did not read back".into());
    }
    resource.blocks[index].data = data;
    Ok(())
}

/// Converts the camera points of every mesh in the old frame; returns how
/// many points were converted.
fn convert_camera(resource: &mut Resource) -> Result<usize, String> {
    let mut converted = 0;
    for mesh in resource.blocks.iter_mut().filter(|b| b.is("MDAT")) {
        let (mut block, root) = Block::decode(&mesh.data)?;
        let found = mesh_frame(|v| block.text(v), &root);
        if found.frame != Frame::Old {
            continue;
        }
        for point in &found.points {
            let offset = rotate(TO_CURRENT, point.offset());
            let rotation = multiply(TO_CURRENT, point.rotation());
            for (slot, value) in point.offset.iter().zip(offset) {
                block.set_f32(slot.1.ok_or("a point cannot be changed in place")?, value as f32)?;
            }
            for (slot, value) in point.rotation.iter().zip(rotation) {
                block.set_f32(slot.1.ok_or("a point cannot be changed in place")?, value as f32)?;
            }
            converted += 1;
        }
        let data = block.to_bytes();
        // Read the converted mesh back: its pivots must be current now.
        let (check, check_root) = Block::decode(&data)?;
        if mesh_frame(|v| check.text(v), &check_root).frame != Frame::Current {
            return Err("a converted mesh did not read back in the current frame".into());
        }
        mesh.data = data;
    }
    Ok(converted)
}

/// Hamilton product `a * b` of quaternions (x, y, z, w).
fn multiply(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    [
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
        a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ]
}

/// A vector turned by a unit quaternion.
fn rotate(q: [f64; 4], v: [f64; 3]) -> [f64; 3] {
    let p = multiply(multiply(q, [v[0], v[1], v[2], 0.0]), [-q[0], -q[1], -q[2], q[3]]);
    [p[0], p[1], p[2]]
}

/// Angle between two rotations, in degrees.
fn degrees_between(a: [f64; 4], b: [f64; 4]) -> f64 {
    let dot = (a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3]).abs().min(1.0);
    2.0 * dot.acos().to_degrees()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Frame {
    /// The mesh has no camera pivots: left as authored.
    None,
    Current,
    Old,
    /// Pivots in both frames, or in neither: left alone.
    Mixed,
}

/// An attachment hanging off the root bone alone, with where its numbers lie.
#[derive(Debug, Clone)]
struct RootPoint {
    offset: Vec<(f64, Option<Pos>)>,
    rotation: Vec<(f64, Option<Pos>)>,
}

impl RootPoint {
    fn is_patchable(&self) -> bool {
        self.offset.len() == 3 && self.rotation.len() == 4 && self.offset.iter().chain(&self.rotation).all(|(_, at)| at.is_some())
    }
    fn offset(&self) -> [f64; 3] {
        [self.offset[0].0, self.offset[1].0, self.offset[2].0]
    }
    fn rotation(&self) -> [f64; 4] {
        [self.rotation[0].0, self.rotation[1].0, self.rotation[2].0, self.rotation[3].0]
    }
}

struct MeshFrame {
    frame: Frame,
    points: Vec<RootPoint>,
}

fn numbers(value: Option<&Value>) -> Vec<(f64, Option<Pos>)> {
    value
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|v| match v {
                    Value::F32 { value, at } => Some((*value as f64, Some(*at))),
                    other => other.as_f64().map(|f| (f, None)),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The frame a mesh's camera pivots are in, and its root attachments.
fn mesh_frame<'a>(text: impl Fn(&Value) -> Option<&'a str>, mesh: &Value) -> MeshFrame {
    let mut pivots = Vec::new();
    let mut points = Vec::new();
    let attachments = mesh.get("m_attachments").and_then(Value::as_array).unwrap_or(&[]);
    for attachment in attachments.iter().filter_map(|entry| entry.get("value")) {
        let bones = attachment.get("m_influenceNames").and_then(Value::as_array).unwrap_or(&[]);
        if bones.first().and_then(&text) != Some(ROOT_BONE) {
            continue;
        }
        let first = |name: &str| attachment.get(name).and_then(Value::as_array).and_then(|list| list.first());
        let point = RootPoint { offset: numbers(first("m_vInfluenceOffsets")), rotation: numbers(first("m_vInfluenceRotations")) };
        if point.rotation.len() != 4 || point.offset.len() != 3 {
            continue;
        }
        let name = attachment.get("m_name").and_then(&text);
        if name.is_some_and(|n| PIVOTS.contains(&n)) {
            pivots.push(point.rotation());
        }
        // Blended attachments (more than one bone) are left as they are.
        let influences = attachment.get("m_nInfluences").and_then(Value::as_i64).unwrap_or(1);
        if influences == 1 {
            points.push(point);
        }
    }
    let frame = if pivots.is_empty() {
        Frame::None
    } else if pivots.iter().all(|q| degrees_between(*q, OLD_PIVOT) <= FRAME_TOLERANCE) {
        Frame::Old
    } else if pivots.iter().all(|q| degrees_between(*q, NO_ROTATION) <= FRAME_TOLERANCE) {
        Frame::Current
    } else {
        Frame::Mixed
    };
    MeshFrame { frame, points }
}

fn metadata_text<'a>(block: &'a Block, root: &Value) -> Option<&'a str> {
    block.text(root.get("m_modelInfo")?.get("m_keyValueText")?)
}

/// Span of the old footstep block's name, when it can be renamed: the
/// current name is absent, the old one appears once with exactly that
/// spelling, and its block holds only a list of tagged sound tables.
fn legacy_footstep_span(text: &str) -> Option<(usize, usize)> {
    let doc = parse(text)?;
    if doc.iter().any(|k| k.name.eq_ignore_ascii_case(CURRENT_SOUNDS)) {
        return None;
    }
    let mut matches = doc.iter().filter(|k| k.name.eq_ignore_ascii_case(LEGACY_SOUNDS));
    let key = matches.next()?;
    if matches.next().is_some() || key.name != LEGACY_SOUNDS || !key.only_tagged_sounds {
        return None;
    }
    Some((key.start, key.end))
}

fn find_key<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    parse(text)?.into_iter().find(|k| k.name == name).map(|k| &text[k.start..k.end])
}

/// A top-level key of a KV3 text document.
struct Key<'a> {
    name: &'a str,
    start: usize,
    end: usize,
    /// Its value is `{ m_taggedSounds = [ resource:"..." , ... ] }` and
    /// nothing else.
    only_tagged_sounds: bool,
}

#[derive(Debug, Clone, PartialEq)]
enum Tok<'a> {
    Ident(&'a str),
    Str(&'a str),
    Punct(char),
}

/// Tokens with their byte spans; `None` for text this scanner declines
/// (multi-line strings, unterminated strings or comments).
fn tokens(text: &str) -> Option<Vec<(Tok<'_>, usize, usize)>> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    // A KV3 header is only recognised at the very start.
    if text.starts_with("<!--") {
        i = text.find("-->")? + 3;
    }
    while i < bytes.len() {
        let c = bytes[i];
        match c {
            b' ' | b'\t' | b'\r' | b'\n' => i += 1,
            b'/' if bytes.get(i + 1) == Some(&b'/') => {
                i = text[i..].find('\n').map_or(bytes.len(), |n| i + n);
            }
            b'/' if bytes.get(i + 1) == Some(&b'*') => {
                i += 2 + text[i + 2..].find("*/")? + 2;
            }
            b'"' => {
                if text[i..].starts_with("\"\"\"") {
                    return None;
                }
                let mut j = i + 1;
                loop {
                    match bytes.get(j)? {
                        b'\\' => j += 2,
                        b'"' => break,
                        b'\n' => return None,
                        _ => j += 1,
                    }
                }
                out.push((Tok::Str(&text[i + 1..j]), i, j + 1));
                i = j + 1;
            }
            b'{' | b'}' | b'[' | b']' | b'=' | b',' | b':' => {
                out.push((Tok::Punct(c as char), i, i + 1));
                i += 1;
            }
            _ => {
                let start = i;
                while i < bytes.len() && !b" \t\r\n{}[]=,:\"".contains(&bytes[i]) {
                    i += 1;
                }
                out.push((Tok::Ident(&text[start..i]), start, i));
            }
        }
    }
    Some(out)
}

/// The top-level keys; `None` when the text is not a single `{ ... }`.
fn parse(text: &str) -> Option<Vec<Key<'_>>> {
    let toks = tokens(text)?;
    if toks.first()?.0 != Tok::Punct('{') || toks.last()?.0 != Tok::Punct('}') {
        return None;
    }
    let mut keys = Vec::new();
    let mut i = 1;
    let last = toks.len() - 1;
    while i < last {
        let (Tok::Ident(name), start, end) = toks[i] else { return None };
        if toks.get(i + 1)?.0 != Tok::Punct('=') {
            return None;
        }
        let value_start = i + 2;
        let value_end = skip_value(&toks, value_start)?;
        if value_end > last {
            return None;
        }
        keys.push(Key { name, start, end, only_tagged_sounds: is_tagged_sounds(&toks[value_start..value_end]) });
        i = value_end;
    }
    Some(keys)
}

/// Index just past the value that starts at `i`.
fn skip_value(toks: &[(Tok<'_>, usize, usize)], i: usize) -> Option<usize> {
    match toks.get(i)?.0 {
        Tok::Punct('{') | Tok::Punct('[') => {
            let mut depth = 0i32;
            for (j, (tok, _, _)) in toks.iter().enumerate().skip(i) {
                match tok {
                    Tok::Punct('{') | Tok::Punct('[') => depth += 1,
                    Tok::Punct('}') | Tok::Punct(']') => {
                        depth -= 1;
                        if depth == 0 {
                            return Some(j + 1);
                        }
                    }
                    _ => {}
                }
            }
            None
        }
        // `resource:"path"` and the like: a flag, a colon and a string.
        Tok::Ident(_) if toks.get(i + 1).map(|t| &t.0) == Some(&Tok::Punct(':')) => Some(i + 3),
        Tok::Ident(_) | Tok::Str(_) => Some(i + 1),
        _ => None,
    }
}

/// `{ m_taggedSounds = [ resource:"scripts/tagged_sounds/x.vdata", resource:"" ] }`
fn is_tagged_sounds(value: &[(Tok<'_>, usize, usize)]) -> bool {
    let toks: Vec<&Tok<'_>> = value.iter().map(|(t, _, _)| t).collect();
    let [Tok::Punct('{'), Tok::Ident("m_taggedSounds"), Tok::Punct('='), Tok::Punct('['), rest @ ..] = toks.as_slice() else {
        return false;
    };
    let [items @ .., Tok::Punct(']'), Tok::Punct('}')] = rest else { return false };
    let mut i = 0;
    while i < items.len() {
        match &items[i..] {
            [Tok::Ident("resource"), Tok::Punct(':'), Tok::Str(path), ..]
                if path.is_empty() || (path.starts_with("scripts/tagged_sounds/") && path.ends_with(".vdata")) =>
            {
                i += 3;
                if items.get(i) == Some(&&Tok::Punct(',')) {
                    i += 1;
                }
            }
            _ => return false,
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    const CURRENT: &str = "<!-- kv3 encoding:text:version{e21c7f3c-8a33-41c5-9977-a76d3a32aa0d} format:vmdlkeys4:version{9f5c1002-f19f-470c-bd42-c3c26c063d33} -->\n{\n\tCitadelUnitStatusSettings_t = \n\t{\n\t\tm_strUnitStatusAttachmentName = \"healthbar\"\n\t}\n\tTaggedSoundSettings_t = \n\t{\n\t\tm_taggedSounds = \n\t\t[\n\t\t\tresource:\"scripts/tagged_sounds/haze_anim_sounds.vdata\",\n\t\t]\n\t}\n}\n";

    fn legacy() -> String {
        CURRENT.replace("\tTaggedSoundSettings_t", "\tCitadelTaggedSoundSettings_t")
    }

    #[test]
    fn the_old_footstep_block_is_found_only_when_it_can_be_renamed() {
        assert!(legacy_footstep_span(CURRENT).is_none(), "a current model has nothing to rename");
        let old = legacy();
        let (start, end) = legacy_footstep_span(&old).unwrap();
        assert_eq!(&old[start..end], LEGACY_SOUNDS);
        // Both names: the current one is used by the game already.
        let both = old.replace("}\n}\n", "}\n\tTaggedSoundSettings_t = \n\t{\n\t}\n}\n");
        assert!(legacy_footstep_span(&both).is_none());
        // Anything but a list of tagged sound tables is left alone.
        let extra = old.replace("m_taggedSounds = ", "m_flVolume = 1.0\n\t\tm_taggedSounds = ");
        assert!(legacy_footstep_span(&extra).is_none());
        let elsewhere = old.replace("scripts/tagged_sounds/", "sounds/");
        assert!(legacy_footstep_span(&elsewhere).is_none());
        // A spelling that differs only in case, or a multi-line string, is declined.
        assert!(legacy_footstep_span(&old.replace(LEGACY_SOUNDS, "citadelTaggedSoundSettings_t")).is_none());
        assert!(legacy_footstep_span(&old.replace("\"healthbar\"", "\"\"\"healthbar\"\"\"")).is_none());
        // An empty slot in the list is fine.
        let empty_slot = old.replace("anim_sounds.vdata\",", "anim_sounds.vdata\",\n\t\t\tresource:\"\",");
        assert!(legacy_footstep_span(&empty_slot).is_some());
    }

    /// A mesh with one attachment; strings are indexes into `NAMES`.
    fn mesh(name: usize, bone: usize, rotation: [f64; 4]) -> Value {
        let floats = |v: &[f64]| Value::Array(v.iter().map(|f| Value::Float(*f)).collect());
        let attachment = Value::Object(vec![
            ("m_name".into(), Value::Str(Some(name))),
            ("m_influenceNames".into(), Value::Array(vec![Value::Str(Some(bone)), Value::Str(None)])),
            ("m_vInfluenceRotations".into(), Value::Array(vec![floats(&rotation)])),
            ("m_vInfluenceOffsets".into(), Value::Array(vec![floats(&[0.0, 86.25, 0.0])])),
            ("m_nInfluences".into(), Value::Int(1)),
        ]);
        Value::Object(vec![(
            "m_attachments".into(),
            Value::Array(vec![Value::Object(vec![("key".into(), Value::Str(Some(name))), ("value".into(), attachment)])]),
        )])
    }

    const NAMES: [&str; 4] = ["standing_pivot", "root_motion", "spine_1", "near_00"];

    fn names(v: &Value) -> Option<&'static str> {
        match v {
            Value::Str(Some(i)) => NAMES.get(*i).copied(),
            _ => None,
        }
    }

    #[test]
    fn camera_pivots_say_which_frame_a_mesh_is_in() {
        let frame = |m: &Value| mesh_frame(names, m).frame;
        assert_eq!(frame(&mesh(0, 1, OLD_PIVOT)), Frame::Old);
        assert_eq!(frame(&mesh(0, 1, [-0.45, -0.55, -0.5, 0.5])), Frame::Old, "a small authored adjustment stays old");
        assert_eq!(frame(&mesh(0, 1, NO_ROTATION)), Frame::Current);
        let quarter = std::f64::consts::FRAC_1_SQRT_2;
        assert_eq!(frame(&mesh(0, 1, [0.0, quarter, 0.0, quarter])), Frame::Mixed, "neither frame");
        // Another bone, or a mesh without pivots, has no frame to convert.
        assert_eq!(frame(&mesh(0, 2, OLD_PIVOT)), Frame::None);
        assert_eq!(frame(&mesh(3, 1, OLD_PIVOT)), Frame::None);
        // Numbers that are not stored in a lane cannot be changed in place.
        assert!(!mesh_frame(names, &mesh(0, 1, OLD_PIVOT)).points[0].is_patchable());
    }

    #[test]
    fn old_points_convert_to_the_current_games() {
        // Pairs read from a real skin of August 2026 and the current game's
        // Haze model: the old offset turns into the new one, (x, y, z) -> (z, x, y).
        let close = |a: &[f64], b: &[f64]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-3);
        assert!(close(&rotate(TO_CURRENT, [-16.1, 86.25, -16.1]), &[-16.1, -16.1, 86.25]));
        assert!(close(&rotate(TO_CURRENT, [-95.767, 28.318, 255.129]), &[255.129, -95.767, 28.318]));
        // The pivots lose their rotation; the camera poses turn with them.
        assert!(close(&multiply(TO_CURRENT, OLD_PIVOT), &NO_ROTATION));
        let h = std::f64::consts::FRAC_1_SQRT_2;
        assert!(close(&multiply(TO_CURRENT, [0.0, 0.0, -h, h]), &[0.0, h, 0.0, h]));
        assert!(close(&multiply(TO_CURRENT, [-0.5848, 0.3935, 0.3883, 0.5936]), &[0.0019, 0.007, 0.9801, 0.1983]));
    }

    #[test]
    fn hero_models_are_recognised_by_their_path() {
        assert!(is_hero_model("models/heroes_staging/haze/haze.vmdl_c"));
        assert!(!is_hero_model("models/props/crate.vmdl_c") && !is_hero_model("models/heroes_staging/haze/haze.vmat_c"));
    }
}
