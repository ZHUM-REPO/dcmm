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
//!   (`standing_pivot`, `crouching_pivot` and the camera poses, on the
//!   `root_motion` bone) moved to a frame turned by 120 degrees. In the
//!   current hero models the two pivots have no rotation; an older model's
//!   pivots are turned far from that. DCMM reports it and leaves the model
//!   as it is (the conversion needs to be checked against real old skins).
//!
//! The rename keeps the text the same length (the new name is padded with
//! spaces, which KV3 text allows before the `=`), so the KV3 block changes
//! one string and nothing moves; see [`crate::kv3`].

use crate::kv3::{Block, Value};
use crate::resource::Resource;

pub const LEGACY_SOUNDS: &str = "CitadelTaggedSoundSettings_t";
pub const CURRENT_SOUNDS: &str = "TaggedSoundSettings_t";
const PIVOTS: [&str; 2] = ["standing_pivot", "crouching_pivot"];
/// A pivot turned further than this from the current (unrotated) one is in
/// the old frame; the two frames are 120 degrees apart.
const OLD_FRAME_DEGREES: f64 = 60.0;

/// Where a model stands. `Err` from [`check`] means it could not be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ModelReport {
    /// The footstep block has its old name and can be renamed.
    pub legacy_footsteps: bool,
    /// The camera pivots are in the frame from before the update.
    pub old_camera: bool,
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
    for mesh in resource.blocks.iter().filter(|b| b.is("MDAT")) {
        // A mesh this code cannot read is left alone, it is not a finding.
        let Ok((block, root)) = Block::decode(&mesh.data) else { continue };
        if pivots_in_old_frame(|v| block.text(v), &root) {
            report.old_camera = true;
        }
    }
    Ok(report)
}

/// The model with its footstep block renamed. An error says why it was not
/// done (nothing to rename, or a block DCMM does not recognise).
pub fn fix_footsteps(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let mut resource = Resource::parse(bytes)?;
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
    Ok(resource.to_bytes())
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

/// Whether a mesh's camera pivots (on the `root_motion` bone) are turned
/// far from the current, unrotated frame.
fn pivots_in_old_frame<'a>(text: impl Fn(&Value) -> Option<&'a str>, mesh: &Value) -> bool {
    let Some(attachments) = mesh.get("m_attachments").and_then(Value::as_array) else {
        return false;
    };
    attachments.iter().filter_map(|entry| entry.get("value")).any(|attachment| {
        let name = attachment.get("m_name").and_then(&text);
        if !name.is_some_and(|n| PIVOTS.contains(&n)) {
            return false;
        }
        let bone = attachment
            .get("m_influenceNames")
            .and_then(Value::as_array)
            .and_then(|names| names.first())
            .and_then(&text);
        if bone != Some("root_motion") {
            return false;
        }
        let Some(rotation) = attachment
            .get("m_vInfluenceRotations")
            .and_then(Value::as_array)
            .and_then(|r| r.first())
            .and_then(Value::as_array)
        else {
            return false;
        };
        let Some(w) = rotation.get(3).and_then(Value::as_f64) else { return false };
        // Angle of a unit quaternion from no rotation.
        2.0 * w.abs().min(1.0).acos().to_degrees() > OLD_FRAME_DEGREES
    })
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
        let attachment = Value::Object(vec![
            ("m_name".into(), Value::Str(Some(name))),
            ("m_influenceNames".into(), Value::Array(vec![Value::Str(Some(bone)), Value::Str(None)])),
            (
                "m_vInfluenceRotations".into(),
                Value::Array(vec![Value::Array(rotation.iter().map(|f| Value::Float(*f)).collect())]),
            ),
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
    fn camera_pivots_turned_into_the_old_frame_are_found() {
        let half = (60f64).to_radians().sin() / 3f64.sqrt();
        // 120 degrees about the diagonal: the old frame.
        assert!(pivots_in_old_frame(names, &mesh(0, 1, [half, half, half, 0.5])));
        // Unrotated, or a small authored adjustment: current.
        assert!(!pivots_in_old_frame(names, &mesh(0, 1, [0.0, 0.0, 0.0, 1.0])));
        assert!(!pivots_in_old_frame(names, &mesh(0, 1, [0.0, 0.0, 0.17, 0.985])));
        // Another bone, or an attachment that is not a pivot, says nothing.
        assert!(!pivots_in_old_frame(names, &mesh(0, 2, [half, half, half, 0.5])));
        assert!(!pivots_in_old_frame(names, &mesh(3, 1, [half, half, half, 0.5])));
        assert!(!pivots_in_old_frame(names, &Value::Object(Vec::new())));
    }

    #[test]
    fn hero_models_are_recognised_by_their_path() {
        assert!(is_hero_model("models/heroes_staging/haze/haze.vmdl_c"));
        assert!(!is_hero_model("models/props/crate.vmdl_c") && !is_hero_model("models/heroes_staging/haze/haze.vmat_c"));
    }
}
