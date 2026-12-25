//! The game's animations. A model has a skeleton of bones, each of which
//! hangs on another one, and every vertex moves with up to four of them. A
//! clip (`.vnmclip_c`) says for each of its frames how each bone of a
//! skeleton file (`.vnmskel_c`) stands in relation to the bone it hangs on.
//! The two have most bones in common, by name; the others of the model keep
//! their place on the bone above them.
//!
//! What comes out for the preview is one matrix for each bone and frame,
//! which takes a vertex from where it was made to where it is then.

use crate::kv3::{self, Node};
use crate::kv3doc::{Doc, Entry, New};
use crate::resource::Resource;
use std::collections::{HashMap, HashSet};

/// More frames than this are not needed to look at something.
const MAX_FRAMES: usize = 1200;
/// Numbers for a bone in a frame: three rows of a matrix.
pub const MATRIX: usize = 12;

/// How a bone stands: turned (a quaternion x, y, z, w), scaled and moved.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stand {
    pub turn: [f32; 4],
    pub place: [f32; 3],
    pub scale: f32,
}

impl Default for Stand {
    fn default() -> Stand {
        Stand { turn: [0.0, 0.0, 0.0, 1.0], place: [0.0; 3], scale: 1.0 }
    }
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// A quaternion of length one.
fn unit(q: [f32; 4]) -> [f32; 4] {
    let length = q.iter().map(|v| v * v).sum::<f32>().sqrt();
    if length > 1e-6 && length.is_finite() { q.map(|v| v / length) } else { [0.0, 0.0, 0.0, 1.0] }
}

impl Stand {
    /// Where a place seen from here is.
    pub fn at(&self, p: [f32; 3]) -> [f32; 3] {
        let p = p.map(|v| v * self.scale);
        let [x, y, z, w] = self.turn;
        let t = cross([x, y, z], p).map(|v| v * 2.0);
        let u = cross([x, y, z], t);
        std::array::from_fn(|i| p[i] + t[i] * w + u[i] + self.place[i])
    }

    /// Something that stands like `inner` seen from here.
    pub fn with(&self, inner: &Stand) -> Stand {
        let ([ax, ay, az, aw], [bx, by, bz, bw]) = (self.turn, inner.turn);
        let turn = [
            aw * bx + ax * bw + ay * bz - az * by,
            aw * by - ax * bz + ay * bw + az * bx,
            aw * bz + ax * by - ay * bx + az * bw,
            aw * bw - ax * bx - ay * by - az * bz,
        ];
        Stand { turn: unit(turn), place: self.at(inner.place), scale: self.scale * inner.scale }
    }

    /// What undoes it.
    pub fn back(&self) -> Stand {
        let [x, y, z, w] = self.turn;
        let scale = if self.scale.abs() > 1e-6 { 1.0 / self.scale } else { 1.0 };
        let turned = Stand { turn: [-x, -y, -z, w], place: [0.0; 3], scale };
        Stand { place: turned.at(self.place.map(|v| -v)), ..turned }
    }

    /// As a matrix, row by row.
    pub fn matrix(&self) -> [f32; MATRIX] {
        let origin = self.place;
        let along: [[f32; 3]; 3] = std::array::from_fn(|i| {
            let end = self.at(std::array::from_fn(|k| if k == i { 1.0 } else { 0.0 }));
            std::array::from_fn(|k| end[k] - origin[k])
        });
        std::array::from_fn(|i| if i % 4 == 3 { origin[i / 4] } else { along[i % 4][i / 4] })
    }

    /// Position, scale and turn as they stand in the game's files.
    pub(crate) fn read(node: &Node) -> Option<Stand> {
        let n: Vec<f32> = node.list().iter().filter_map(|v| v.number().map(|v| v as f32)).collect();
        let &[x, y, z, scale, a, b, c, d] = &n[..] else { return None };
        Some(Stand { turn: unit([a, b, c, d]), place: [x, y, z], scale })
    }
}

/// A bone, with the number of the one it hangs on.
#[derive(Debug, Clone, PartialEq)]
pub struct Bone {
    pub name: String,
    pub on: Option<usize>,
    /// How it stands there when nothing moves.
    pub rest: Stand,
}

/// The bones of a skeleton file.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Skeleton {
    pub bones: Vec<Bone>,
}

impl Skeleton {
    /// Whether the clips made for one of two skeletons are right for the
    /// other: they go by the numbers of the bones, and by what each hangs on.
    pub fn takes_clips_of(&self, other: &Skeleton) -> bool {
        self.bones.len() == other.bones.len() && self.bones.iter().zip(&other.bones).all(|(a, b)| a.on == b.on && a.name.eq_ignore_ascii_case(&b.name))
    }

    /// How many bones of the other one are not in this one.
    pub fn lacks_of(&self, other: &Skeleton) -> usize {
        let has: HashSet<String> = self.bones.iter().map(|b| b.name.to_ascii_lowercase()).collect();
        other.bones.iter().filter(|b| !has.contains(&b.name.to_ascii_lowercase())).count()
    }
}

/// The bones in the order that each comes after the one it hangs on.
fn in_order(on: &[Option<usize>]) -> Vec<usize> {
    let mut order = Vec::with_capacity(on.len());
    let mut done = vec![false; on.len()];
    for start in 0..on.len() {
        // Up to the first one that is done, then down again.
        let mut way = Vec::new();
        let mut at = Some(start);
        while let Some(i) = at.filter(|i| *i < on.len() && !done[*i] && !way.contains(i)) {
            way.push(i);
            at = on[i];
        }
        for i in way.into_iter().rev() {
            done[i] = true;
            order.push(i);
        }
    }
    order
}

/// Where bones are, from how each stands on the one above it.
pub fn placed(bones: &[Bone], stand: impl Fn(usize) -> Stand) -> Vec<Stand> {
    let on: Vec<Option<usize>> = bones.iter().map(|b| b.on).collect();
    let mut out = vec![Stand::default(); bones.len()];
    let mut done = vec![false; bones.len()];
    for i in in_order(&on) {
        out[i] = match on[i].filter(|p| *p < bones.len() && done[*p]) {
            Some(p) => out[p].with(&stand(i)),
            None => stand(i),
        };
        done[i] = true;
    }
    out
}

fn parent(node: &Node) -> Option<usize> {
    node.number().filter(|p| *p >= 0.0).map(|p| p as usize)
}

/// Reads a `.vnmskel_c`.
pub fn skeleton(bytes: &[u8]) -> Result<Skeleton, String> {
    let resource = Resource::parse(bytes)?;
    let data = kv3::read(&resource.block("DATA").ok_or("the skeleton has no DATA block")?.data)?;
    let (names, on, rest) = (data.at("m_boneIDs").list(), data.at("m_parentIndices").list(), data.at("m_parentSpaceReferencePose").list());
    if names.is_empty() || names.len() != on.len() || names.len() != rest.len() {
        return Err("the skeleton's lists do not fit together".into());
    }
    let bones = names.iter().zip(on).zip(rest).map(|((name, on), rest)| Bone { name: name.text().to_string(), on: parent(on), rest: Stand::read(rest).unwrap_or_default() }).collect();
    Ok(Skeleton { bones })
}

/// From where to how far numbers of 16 bits go.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Range {
    from: f32,
    length: f32,
}

impl Range {
    fn read(node: &Node) -> Range {
        let n = |name: &str| node.at(name).number().unwrap_or(0.0) as f32;
        Range { from: n("m_flRangeStart"), length: n("m_flRangeLength") }
    }

    fn at(&self, v: u16) -> f32 {
        self.from + f32::from(v) / 65535.0 * self.length
    }

    fn number(&self, v: f32) -> u16 {
        if self.length > 0.0 { ((v - self.from) / self.length * 65535.0).round().clamp(0.0, 65535.0) as u16 } else { 0 }
    }
}

const PLACES: [&str; 3] = ["m_translationRangeX", "m_translationRangeY", "m_translationRangeZ"];

/// What a clip does with a bone. What does not change is said once, here;
/// the rest follows in every frame.
#[derive(Debug, Clone, PartialEq)]
struct Track {
    turn: Option<[f32; 4]>,
    moves: bool,
    place: [Range; 3],
    grows: bool,
    scale: Range,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Clip {
    /// The skeleton file it is for (`x.vnmskel`).
    pub skeleton: String,
    pub frames: usize,
    pub seconds: f32,
    /// It only says what is added to another one.
    pub additive: bool,
    tracks: Vec<Track>,
    /// Where each frame starts in `data`.
    starts: Vec<usize>,
    data: Vec<u16>,
}

/// Three numbers of 15 bits, and in the two bits left over which of the four
/// is missing: the largest, which follows from the others.
fn turn([a, b, c]: [u16; 3]) -> [f32; 4] {
    let part = |v: u16| f32::from(v & 0x7fff) / 32767.0 * std::f32::consts::SQRT_2 - std::f32::consts::FRAC_1_SQRT_2;
    let three = [part(a), part(b), part(c)];
    let missing = (1.0 - three.iter().map(|v| v * v).sum::<f32>()).max(0.0).sqrt();
    let place = usize::from(a >> 14 & 2 | b >> 15);
    let mut rest = three.into_iter();
    std::array::from_fn(|i| if i == place { missing } else { rest.next().unwrap_or(0.0) })
}

/// The three numbers that [`turn`] makes this quaternion of.
fn squeeze(q: [f32; 4]) -> [u16; 3] {
    let largest = (0..4).max_by(|a, b| q[*a].abs().total_cmp(&q[*b].abs())).unwrap_or(3);
    // A quaternion and its opposite are the same turn, and the one left out
    // is taken to be more than 0.
    let sign = if q[largest] < 0.0 { -1.0 } else { 1.0 };
    let mut rest = (0..4).filter(|i| *i != largest).map(|i| {
        let part = (q[i] * sign + std::f32::consts::FRAC_1_SQRT_2) / std::f32::consts::SQRT_2;
        (part.clamp(0.0, 1.0) * 32767.0).round() as u16
    });
    let mut next = || rest.next().unwrap_or(0);
    let place = largest as u16;
    [next() | (place >> 1) << 15, next() | (place & 1) << 15, next()]
}

/// The skeleton file a clip is for, by its path in a VPK, and how many bones
/// it is for.
pub fn made_for(clip: &[u8]) -> Result<(String, usize), String> {
    let data = kv3::read(&Resource::parse(clip)?.block("DATA").ok_or("the clip has no DATA block")?.data)?;
    let skeleton = data.at("m_skeleton").text().replace('\\', "/").to_ascii_lowercase();
    Ok((format!("{}_c", skeleton.trim_end_matches("_c")), data.at("m_trackCompressionSettings").list().len()))
}

/// Reads a `.vnmclip_c`.
pub fn clip(bytes: &[u8]) -> Result<Clip, String> {
    let resource = Resource::parse(bytes)?;
    let (data, blobs) = kv3::read_whole(&resource.block("DATA").ok_or("the clip has no DATA block")?.data)?;
    let frames = data.at("m_nNumFrames").whole().unwrap_or(0) as usize;
    let starts: Vec<usize> = data.at("m_compressedPoseOffsets").list().iter().map(|v| v.whole().unwrap_or(0) as usize).collect();
    if frames == 0 || starts.len() != frames {
        return Err("the clip has no frames".into());
    }
    let raw = match data.at("m_compressedPoseData") {
        Node::Blob(number) => blobs.get(*number).cloned().unwrap_or_default(),
        list => list.list().iter().map(|v| v.whole().unwrap_or(0) as u8).collect(),
    };
    let tracks = data
        .at("m_trackCompressionSettings")
        .list()
        .iter()
        .map(|t| {
            let still = |name: &str| t.at(name).whole() == Some(1);
            let fixed: Vec<f32> = t.at("m_constantRotation").list().iter().map(|v| v.number().unwrap_or(0.0) as f32).collect();
            Track {
                turn: still("m_bIsRotationStatic").then(|| <[f32; 4]>::try_from(fixed).map_or([0.0, 0.0, 0.0, 1.0], unit)),
                moves: !still("m_bIsTranslationStatic"),
                place: PLACES.map(|n| Range::read(t.at(n))),
                grows: !still("m_bIsScaleStatic"),
                scale: Range::read(t.at("m_scaleRange")),
            }
        })
        .collect();
    Ok(Clip {
        skeleton: data.at("m_skeleton").text().to_string(),
        frames,
        seconds: data.at("m_flDuration").number().unwrap_or(0.0) as f32,
        additive: data.at("m_bIsAdditive").whole() == Some(1),
        tracks,
        starts,
        data: raw.as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes(*b)).collect(),
    })
}

impl Clip {
    /// How many bones it is for.
    pub fn bones(&self) -> usize {
        self.tracks.len()
    }

    /// How each bone of its skeleton stands on the one above it in a frame.
    pub fn frame(&self, number: usize) -> Result<Vec<Stand>, String> {
        let mut rest = self.starts.get(number).and_then(|s| self.data.get(*s..)).ok_or("a frame lies outside the clip")?;
        let mut take = |count: usize| -> Result<&[u16], String> {
            let (now, later) = rest.split_at_checked(count).ok_or("a frame ends too early")?;
            rest = later;
            Ok(now)
        };
        self.tracks
            .iter()
            .map(|t| {
                let turn = match t.turn {
                    Some(turn) => turn,
                    None => {
                        let n = take(3)?;
                        turn([n[0], n[1], n[2]])
                    }
                };
                let place = if t.moves {
                    let n = take(3)?;
                    std::array::from_fn(|i| t.place[i].at(n[i]))
                } else {
                    t.place.map(|r| r.from)
                };
                let scale = if t.grows { t.scale.at(take(1)?[0]) } else { t.scale.from };
                Ok(Stand { turn: unit(turn), place, scale })
            })
            .collect()
    }
}

/// The matrices of a clip for all bones of a model, frame after frame.
pub fn poses(bones: &[Bone], skeleton: &Skeleton, clip: &Clip) -> Result<Vec<f32>, String> {
    if clip.tracks.len() != skeleton.bones.len() {
        return Err(format!("the clip is for {} bones, its skeleton has {}", clip.tracks.len(), skeleton.bones.len()));
    }
    // Mo & Krill's model writes many names in other letters than the skeleton.
    let numbers: HashMap<String, usize> = skeleton.bones.iter().enumerate().map(|(i, b)| (b.name.to_ascii_lowercase(), i)).collect();
    let same: Vec<Option<usize>> = bones.iter().map(|b| numbers.get(&b.name.to_ascii_lowercase()).copied()).collect();
    if same.iter().all(Option::is_none) {
        return Err("the skeleton is that of another model".into());
    }
    let on: Vec<Option<usize>> = bones.iter().map(|b| b.on).collect();
    let order = in_order(&on);
    // From where a vertex was made to the bone, as it was then.
    let back: Vec<Stand> = placed(bones, |i| bones[i].rest).iter().map(Stand::back).collect();
    let frames = clip.frames.min(MAX_FRAMES);
    let mut out = Vec::with_capacity(frames * bones.len() * MATRIX);
    for number in 0..frames {
        let frame = clip.frame(number)?;
        let theirs = placed(&skeleton.bones, |i| frame[i]);
        let mut now = vec![Stand::default(); bones.len()];
        for &i in &order {
            now[i] = match (same[i], on[i].filter(|p| *p < bones.len())) {
                (Some(k), _) => theirs[k],
                (None, Some(p)) => now[p].with(&bones[i].rest),
                (None, None) => bones[i].rest,
            };
        }
        for (stand, back) in now.iter().zip(&back) {
            out.extend(stand.with(back).matrix().map(|v| if v.is_finite() { v } else { 0.0 }));
        }
    }
    Ok(out)
}

/// What becomes of a bone's track when a clip moves to another skeleton.
enum Carried {
    /// The same bone hangs on the same one: its numbers stay as they are.
    As(usize),
    /// It hangs on another one now, so it stands there differently.
    Anew(usize),
    /// The clip knows nothing of it: it keeps its place.
    Still,
}

const TRACKS: &str = "m_trackCompressionSettings";

/// The clip `bytes`, made for the bones `from`, made for the bones `to`. The
/// two go by numbers, so every track moves to the bone of the same name.
/// Each bone is where it was in every frame, also one that hangs on another
/// one now. A bone the clip knows nothing of keeps its place on the one above.
pub fn carry(bytes: &[u8], from: &Skeleton, to: &Skeleton) -> Result<Vec<u8>, String> {
    let clip = clip(bytes)?;
    if clip.tracks.len() != from.bones.len() {
        return Err(format!("the animation is for {} bones, its skeleton has {}", clip.tracks.len(), from.bones.len()));
    }
    let mut resource = Resource::parse(bytes)?;
    let block = resource.blocks.iter_mut().find(|b| b.is("DATA")).ok_or("the clip has no DATA block")?;
    let (data, _) = kv3::read_whole(&block.data)?;
    // These go by the numbers of bones as well; no clip at hand has any.
    if let Some(name) = ["m_modelSpaceSamplingChain", "m_modelSpaceBoneSamplingIndices", "m_secondaryAnimations"].iter().find(|n| !data.at(n).list().is_empty()) {
        return Err(format!("it has {name}, which DCMM cannot carry over"));
    }
    let low = |b: &Bone| b.name.to_ascii_lowercase();
    let above = |s: &Skeleton, i: usize| s.bones[i].on.and_then(|p| s.bones.get(p)).map(low);
    let old: HashMap<String, usize> = from.bones.iter().enumerate().map(|(i, b)| (low(b), i)).collect();
    let plan: Vec<Carried> = (0..to.bones.len())
        .map(|i| match old.get(&low(&to.bones[i])) {
            Some(&was) if above(from, was) == above(to, i) => Carried::As(was),
            Some(&was) => Carried::Anew(was),
            None => Carried::Still,
        })
        .collect();
    if plan.iter().all(|p| matches!(p, Carried::Still)) {
        return Err("the two skeletons have no bone in common".into());
    }
    let anew = plan.iter().any(|p| matches!(p, Carried::Anew(_)));
    if anew && clip.additive {
        return Err("bones hang on others now, and the animation only says what is added to another one".into());
    }
    // How the bones that hang elsewhere stand there, frame after frame.
    let mut stands: Vec<Vec<Stand>> = vec![Vec::new(); if anew { to.bones.len() } else { 0 }];
    if anew {
        let order = in_order(&to.bones.iter().map(|b| b.on).collect::<Vec<_>>());
        for number in 0..clip.frames {
            let frame = clip.frame(number)?;
            let were = placed(&from.bones, |i| frame[i]);
            let mut now = vec![Stand::default(); to.bones.len()];
            for &i in &order {
                let on = to.bones[i].on.filter(|p| *p < now.len()).map_or(Stand::default(), |p| now[p]);
                now[i] = match plan[i] {
                    Carried::As(was) | Carried::Anew(was) => were[was],
                    Carried::Still => on.with(&to.bones[i].rest),
                };
                if matches!(plan[i], Carried::Anew(_)) {
                    stands[i].push(on.back().with(&now[i]));
                }
            }
        }
    }
    // Where the numbers of each old track are in a frame.
    let mut at = 0;
    let spans: Vec<(usize, usize)> = clip
        .tracks
        .iter()
        .map(|t| {
            let start = at;
            at += t.numbers();
            (start, at)
        })
        .collect();
    if clip.starts.iter().any(|start| start + at > clip.data.len()) {
        return Err("a frame ends too early".into());
    }
    let mut doc = Doc::read(&block.data)?;
    let was = doc.clone();
    let entries: Vec<Entry> = plan.iter().map(|p| Entry::Own(if let Carried::As(was) | Carried::Anew(was) = p { *was } else { 0 })).collect();
    doc.rebuild(&[TRACKS], &was, &entries)?;
    let mut frames: Vec<Vec<u16>> = vec![Vec::new(); clip.frames];
    for (i, plan) in plan.iter().enumerate() {
        let number = i.to_string();
        doc.set(&[TRACKS, &number, "m_nTrackReadOffset"], New::Int(frames[0].len() as i32))?;
        let track = match plan {
            Carried::As(was) => {
                let (start, end) = spans[*was];
                for (frame, first) in frames.iter_mut().zip(&clip.starts) {
                    frame.extend_from_slice(&clip.data[first + start..first + end]);
                }
                continue;
            }
            Carried::Anew(_) => Track::of(&stands[i], &mut frames),
            // What adds nothing also makes nothing larger.
            Carried::Still if clip.additive => Track::of(&[Stand { scale: 0.0, ..Stand::default() }], &mut []),
            Carried::Still => Track::of(&[to.bones[i].rest], &mut []),
        };
        track.write(&mut doc, &number)?;
    }
    let size = frames[0].len();
    let starts: Vec<Entry> = (0..clip.frames).map(|f| Entry::New(New::Int((f * size) as i32))).collect();
    doc.rebuild(&["m_compressedPoseOffsets"], &was, &starts)?;
    doc.replace_blob(&frames.iter().flatten().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>())?;
    block.data = doc.to_bytes();
    Ok(resource.to_bytes())
}

impl Track {
    /// How many numbers it has in a frame.
    fn numbers(&self) -> usize {
        3 * usize::from(self.turn.is_none()) + 3 * usize::from(self.moves) + usize::from(self.grows)
    }

    /// A track for a bone that stands like this, one frame after the other.
    /// What changes goes into the frames.
    fn of(stands: &[Stand], frames: &mut [Vec<u16>]) -> Track {
        let first = stands[0];
        let span = |of: &dyn Fn(&Stand) -> f32| -> Range {
            let (low, high) = stands.iter().map(of).fold((f32::MAX, f32::MIN), |(low, high), v| (low.min(v), high.max(v)));
            Range { from: low, length: high - low }
        };
        let place: [Range; 3] = std::array::from_fn(|axis| span(&|s| s.place[axis]));
        let scale = span(&|s| s.scale);
        let turns = stands.iter().any(|s| s.turn.iter().zip(&first.turn).any(|(a, b)| (a - b).abs() > 1e-5 && (a + b).abs() > 1e-5));
        let track = Track { turn: (!turns).then_some(first.turn), moves: place.iter().any(|r| r.length > 1e-4), place, grows: scale.length > 1e-5, scale };
        for (frame, stand) in frames.iter_mut().zip(stands) {
            if turns {
                frame.extend(squeeze(stand.turn));
            }
            if track.moves {
                frame.extend((0..3).map(|axis| place[axis].number(stand.place[axis])));
            }
            if track.grows {
                frame.push(scale.number(stand.scale));
            }
        }
        track
    }

    fn write(&self, doc: &mut Doc, number: &str) -> Result<(), String> {
        // What does not change has no length; the game's own files say 0.1.
        let mut range = |name: &str, range: Range, still: bool| -> Result<(), String> {
            doc.set(&[TRACKS, number, name, "m_flRangeStart"], New::Float(range.from))?;
            doc.set(&[TRACKS, number, name, "m_flRangeLength"], New::Float(if still { 0.1 } else { range.length }))
        };
        for (name, place) in PLACES.iter().zip(self.place) {
            range(name, place, !self.moves)?;
        }
        range("m_scaleRange", self.scale, !self.grows)?;
        doc.numbers(&[TRACKS, number, "m_constantRotation"], &self.turn.unwrap_or([0.0, 0.0, 0.0, 1.0]))?;
        doc.set(&[TRACKS, number, "m_bIsRotationStatic"], New::Bool(self.turn.is_some()))?;
        doc.set(&[TRACKS, number, "m_bIsTranslationStatic"], New::Bool(!self.moves))?;
        doc.set(&[TRACKS, number, "m_bIsScaleStatic"], New::Bool(!self.grows))
    }
}

#[cfg(test)]
pub(crate) mod testing {
    use crate::kv3::testing::{encode, T};
    use crate::resource::{Resource, ResourceBlock};

    fn file(data: T) -> Vec<u8> {
        Resource { header_version: 12, type_version: 1, blocks: vec![ResourceBlock { kind: *b"DATA", data: encode(&data) }] }.to_bytes()
    }

    fn numbers<'a>(all: &[f32]) -> T<'a> {
        T::List(all.iter().map(|v| T::F(*v)).collect())
    }

    /// A skeleton: name, the bone it hangs on, and where it is on that one.
    pub fn skeleton(bones: &[(&str, i32, [f32; 3])]) -> Vec<u8> {
        file(T::Obj(vec![
            ("m_boneIDs", T::List(bones.iter().map(|b| T::S(b.0)).collect())),
            ("m_parentIndices", T::List(bones.iter().map(|b| T::I(b.1)).collect())),
            ("m_parentSpaceReferencePose", T::List(bones.iter().map(|b| numbers(&[b.2[0], b.2[1], b.2[2], 1.0, 0.0, 0.0, 0.0, 1.0])).collect())),
        ]))
    }

    /// A clip of two bones: the first one goes from 0 to 10 along x, and the
    /// second one, 5 above it, turns by a quarter around z.
    pub fn clip(skeleton: &str, additive: bool) -> Vec<u8> {
        let range = |from: f32, length: f32| T::Obj(vec![("m_flRangeStart", T::F(from)), ("m_flRangeLength", T::F(length))]);
        let track = |turns: bool, moves: bool, x: T<'static>, z: f32| {
            T::Obj(vec![
                ("m_nTrackReadOffset", T::I(if turns { 3 } else { 0 })),
                ("m_translationRangeX", x),
                ("m_translationRangeY", range(0.0, 0.0)),
                ("m_translationRangeZ", range(z, 0.0)),
                ("m_scaleRange", range(1.0, 0.0)),
                ("m_constantRotation", numbers(&[0.0, 0.0, 0.0, 1.0])),
                ("m_bIsRotationStatic", T::I(i32::from(!turns))),
                ("m_bIsTranslationStatic", T::I(i32::from(!moves))),
                ("m_bIsScaleStatic", T::I(1)),
            ])
        };
        // x, y and z of a turn around z are 0, 0 and its sine; the cosine is the largest and left out.
        let part = |v: f32| ((v + std::f32::consts::FRAC_1_SQRT_2) / std::f32::consts::SQRT_2 * 32767.0).round() as u16;
        let turned = |sine: f32| [part(0.0) | 0x8000, part(0.0) | 0x8000, part(sine)];
        let frames = [[vec![0, 0, 0], turned(0.0).to_vec()], [vec![65535, 0, 0], turned(std::f32::consts::FRAC_PI_4.sin() - 1.0e-4).to_vec()]];
        let data: Vec<u8> = frames.iter().flatten().flatten().flat_map(|v: &u16| v.to_le_bytes()).collect();
        file(T::Obj(vec![
            ("m_skeleton", T::S(skeleton)),
            ("m_nNumFrames", T::I(2)),
            ("m_flDuration", T::F(0.5)),
            ("m_bIsAdditive", T::I(i32::from(additive))),
            ("m_compressedPoseOffsets", T::List(vec![T::I(0), T::I(6)])),
            ("m_compressedPoseData", T::Blob(&data)),
            ("m_trackCompressionSettings", T::List(vec![track(false, true, range(0.0, 10.0), 0.0), track(true, false, range(0.0, 0.0), 5.0)])),
        ]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: &[f32], b: &[f32]) -> bool {
        a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.01)
    }

    /// Where a matrix puts a place.
    fn put(m: &[f32], p: [f32; 3]) -> [f32; 3] {
        std::array::from_fn(|r| m[r * 4] * p[0] + m[r * 4 + 1] * p[1] + m[r * 4 + 2] * p[2] + m[r * 4 + 3])
    }

    #[test]
    fn stands_follow_each_other_and_can_be_undone() {
        let half = std::f32::consts::FRAC_1_SQRT_2;
        // A quarter to the left, twice as large, one step ahead.
        let a = Stand { turn: [0.0, 0.0, half, half], place: [1.0, 0.0, 0.0], scale: 2.0 };
        assert!(near(&a.at([1.0, 0.0, 0.0]), &[1.0, 2.0, 0.0]) && near(&put(&a.matrix(), [1.0, 0.0, 0.0]), &[1.0, 2.0, 0.0]));
        let b = Stand { turn: unit([0.3, -0.2, 0.5, 0.7]), place: [4.0, 5.0, -6.0], scale: 0.5 };
        for p in [[0.0, 0.0, 0.0], [3.0, -1.0, 2.0]] {
            assert!(near(&a.with(&b).at(p), &a.at(b.at(p))));
            assert!(near(&b.back().at(b.at(p)), &p) && near(&put(&b.with(&b.back()).matrix(), p), &p));
        }
    }

    #[test]
    fn a_turn_in_three_numbers() {
        // The largest number is left out, wherever it stands.
        for want in [[0.1, -0.2, 0.3, 0.9], [0.9, 0.1, -0.2, 0.3], [0.1, 0.9, -0.2, 0.3], [0.1, -0.2, 0.9, 0.3]].map(unit) {
            let largest = (0..4).max_by(|a, b| want[*a].total_cmp(&want[*b])).unwrap();
            let part = |v: f32| ((v + std::f32::consts::FRAC_1_SQRT_2) / std::f32::consts::SQRT_2 * 32767.0).round() as u16;
            let mut three = (0..4).filter(|i| *i != largest).map(|i| part(want[i]));
            let mut raw = [0u16; 3].map(|_| three.next().unwrap());
            raw[0] |= ((largest >> 1) as u16) << 15;
            raw[1] |= ((largest & 1) as u16) << 15;
            assert!(turn(raw).iter().zip(want).all(|(a, b)| (a - b).abs() < 1.0e-4), "{:?} {want:?}", turn(raw));
        }
    }

    #[test]
    fn a_turn_becomes_the_same_three_numbers_again() {
        for q in [[0.0, 0.0, 0.0, 1.0], [1.0, 0.0, 0.0, 0.0], [0.5, -0.5, 0.5, -0.5], [0.1, 0.9, -0.3, 0.2], [-0.6, 0.1, 0.7, 0.3]] {
            let q = unit(q);
            let back = turn(squeeze(q));
            let same: f32 = q.iter().zip(&back).map(|(a, b)| a * b).sum();
            assert!(same.abs() > 0.999_999, "{q:?} came back as {back:?}");
        }
    }

    #[test]
    fn a_clip_goes_along_to_a_newer_skeleton() {
        let read = |bones: &[(&str, i32, [f32; 3])]| skeleton(&testing::skeleton(bones)).unwrap();
        let old = read(&[("root", -1, [0.0; 3]), ("arm", 0, [0.0, 0.0, 5.0])]);
        let bytes = testing::clip("models/x/x.vnmskel", false);
        let before = clip(&bytes).unwrap();
        let world = |clip: &Clip, on: &Skeleton, frame: usize| -> HashMap<String, Stand> {
            let stands = clip.frame(frame).unwrap();
            on.bones.iter().map(|b| b.name.to_lowercase()).zip(placed(&on.bones, |i| stands[i])).collect()
        };
        let same = |a: &Stand, b: &Stand| near(&a.matrix(), &b.matrix());
        for (what, now) in [
            ("another order", read(&[("ARM", 1, [0.0, 0.0, 5.0]), ("root", -1, [0.0; 3])])),
            ("a new bone in between the numbers", read(&[("root", -1, [0.0; 3]), ("belt", 0, [0.0, 3.0, 0.0]), ("arm", 0, [0.0, 0.0, 5.0])])),
            ("a new bone the arm hangs on", read(&[("root", -1, [0.0; 3]), ("belt", 0, [0.0, 3.0, 0.0]), ("arm", 1, [0.0, -3.0, 5.0])])),
        ] {
            let carried = clip(&carry(&bytes, &old, &now).unwrap()).unwrap();
            assert_eq!((carried.bones(), carried.frames, carried.seconds, carried.skeleton.as_str()), (now.bones.len(), 2, 0.5, "models/x/x.vnmskel"), "{what}");
            for frame in 0..2 {
                let (was, is) = (world(&before, &old, frame), world(&carried, &now, frame));
                assert!(same(&was["root"], &is["root"]) && same(&was["arm"], &is["arm"]), "{what}: {is:?}");
                assert!(is.get("belt").is_none_or(|belt| near(&belt.place, &[was["root"].place[0], 3.0, 0.0])), "{what}: a new bone goes along with the one it hangs on");
            }
        }
        // The same skeleton: the same clip.
        assert_eq!(clip(&carry(&bytes, &old, &old).unwrap()).unwrap(), before);
        // One that is added to another adds nothing to a new bone, and cannot follow a bone to another place.
        let adds = testing::clip("models/x/x.vnmskel", true);
        let carried = clip(&carry(&adds, &old, &read(&[("belt", -1, [0.0, 3.0, 0.0]), ("root", -1, [0.0; 3]), ("arm", 1, [0.0; 3])])).unwrap()).unwrap();
        assert_eq!(carried.frame(1).unwrap()[0], Stand { scale: 0.0, ..Stand::default() });
        assert!(carry(&adds, &old, &read(&[("root", -1, [0.0; 3]), ("belt", 0, [0.0; 3]), ("arm", 1, [0.0; 3])])).unwrap_err().contains("hang on others"));
        assert!(carry(&bytes, &read(&[("root", -1, [0.0; 3])]), &old).unwrap_err().contains("is for 2 bones"));
        assert!(carry(&bytes, &old, &read(&[("other", -1, [0.0; 3])])).unwrap_err().contains("no bone in common"));
    }

    #[test]
    fn a_model_follows_the_bones_it_shares_with_a_clip() {
        let skeleton = skeleton(&testing::skeleton(&[("root", -1, [0.0; 3]), ("arm", 0, [0.0, 0.0, 5.0])])).unwrap();
        let clip = clip(&testing::clip("models/x/x.vnmskel", false)).unwrap();
        assert_eq!((clip.skeleton.as_str(), clip.frames, clip.seconds, clip.additive), ("models/x/x.vnmskel", 2, 0.5, false));
        // The model has its bones in another order, and a hand the clip knows nothing of.
        let bone = |name: &str, on: Option<usize>, place: [f32; 3]| Bone { name: name.into(), on, rest: Stand { place, ..Stand::default() } };
        let bones = [bone("hand", Some(1), [2.0, 0.0, 0.0]), bone("Arm", Some(2), [0.0, 0.0, 5.0]), bone("root", None, [0.0; 3])];
        let all = poses(&bones, &skeleton, &clip).unwrap();
        assert_eq!(all.len(), 2 * 3 * MATRIX);
        let at = |frame: usize, bone: usize, p: [f32; 3]| put(&all[(frame * 3 + bone) * MATRIX..], p);
        // At first everything is where it was made.
        for bone in 0..3 {
            assert!(near(&at(0, bone, [2.0, 1.0, 5.0]), &[2.0, 1.0, 5.0]), "{:?}", at(0, bone, [2.0, 1.0, 5.0]));
        }
        // Then the root has gone ahead, and the hand has turned around the arm.
        assert!(near(&at(1, 2, [0.0, 0.0, 0.0]), &[10.0, 0.0, 0.0]), "{:?}", at(1, 2, [0.0; 3]));
        assert!(near(&at(1, 0, [2.0, 0.0, 5.0]), &[10.0, 2.0, 5.0]), "{:?}", at(1, 0, [2.0, 0.0, 5.0]));
        // A clip for other bones is refused.
        let other = Skeleton { bones: vec![bone("root", None, [0.0; 3])] };
        assert!(poses(&bones, &other, &clip).unwrap_err().contains("2 bones"));
        assert!(poses(&bones[..1], &Skeleton { bones: vec![bone("a", None, [0.0; 3]), bone("b", None, [0.0; 3])] }, &clip).unwrap_err().contains("another model"));
        assert!(super::clip(b"nothing").is_err() && super::skeleton(b"nothing").is_err());
    }

    #[test]
    fn bones_that_hang_on_each_other_in_a_circle_do_no_harm() {
        assert_eq!(in_order(&[Some(1), Some(2), None]), [2, 1, 0]);
        let mut all = in_order(&[Some(1), Some(0), Some(9), Some(3)]);
        all.sort_unstable();
        assert_eq!(all, [0, 1, 2, 3]);
        let bones = [0, 1].map(|i| Bone { name: format!("{i}"), on: Some(1 - i), rest: Stand { place: [1.0, 0.0, 0.0], ..Stand::default() } });
        assert_eq!(placed(&bones, |i| bones[i].rest).len(), 2);
    }
}

