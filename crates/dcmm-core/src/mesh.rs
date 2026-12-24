//! Reads the shape of a compiled model (`*.vmdl_c`), for looking at it: its
//! corners and triangles in the pose it was made in, which material each
//! part has, and which of its parts belong together (a gun in the hand or on
//! the back, a second face). Only the most detailed version is read.
//!
//! Models come in two layouts, both common in mods: buffers in blocks of
//! their own (`MVTX`, `MIDX`), described by the `CTRL` block, and the older
//! one with all buffers of a mesh in one `MBUF` block.

use crate::anim::{Bone, Stand};
use crate::kv3::{self, Node};
use crate::meshopt;
use crate::resource::Resource;

/// Bytes of a vertex in [`Mesh::vertices`]: place (three 32-bit floats),
/// direction it faces (three signed bytes and one unused), texture
/// coordinate (two 32-bit floats), color (four bytes).
pub const VERTEX_BYTES: usize = 28;
/// Bytes of a vertex in [`Mesh::bones`]: four numbers of 16 bits, four
/// shares of 8 bits that make 255 together.
pub const BONE_BYTES: usize = 12;

/// Far more than any hero has; keeps a broken file from filling the memory.
const MAX_VERTICES: usize = 4_000_000;

#[derive(Debug, Clone, PartialEq)]
pub struct Mesh {
    pub name: String,
    /// The choices that show this mesh, a bit for each ([`Choice`]).
    pub mask: u64,
    pub vertices: Vec<u8>,
    /// The bones each vertex moves with, [`BONE_BYTES`] for each: four
    /// numbers of bones of the model and four shares; empty if none moves.
    pub bones: Vec<u8>,
    /// Three corners for each triangle.
    pub indices: Vec<u32>,
    pub parts: Vec<Part>,
}

/// A run of triangles with one material.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    /// Path of the material, `....vmat`.
    pub material: String,
    pub first: u32,
    pub count: u32,
    /// Color over the material's (red, green, blue, opacity).
    pub tint: [f32; 4],
}

/// One thing about a model that can be shown in several ways.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub name: String,
    /// What it is called and its bit in the masks.
    pub options: Vec<(String, u32)>,
}

/// A set of materials (`default`, `healing`, ...), in the same order in all looks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Look {
    pub name: String,
    pub materials: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Model {
    pub name: String,
    /// What its vertices hang on, and the animations move.
    pub bones: Vec<Bone>,
    pub meshes: Vec<Mesh>,
    pub choices: Vec<Choice>,
    /// The choices the game starts with.
    pub shown: u64,
    pub looks: Vec<Look>,
}

impl Mesh {
    /// Where its vertices are.
    pub fn places(&self) -> Vec<[f32; 3]> {
        let f = |v: &[u8], at: usize| f32::from_le_bytes([v[at], v[at + 1], v[at + 2], v[at + 3]]);
        self.vertices.as_chunks::<VERTEX_BYTES>().0.iter().map(|v| [f(v, 0), f(v, 4), f(v, 8)]).collect()
    }
}

impl Model {
    pub fn vertices(&self) -> usize {
        self.meshes.iter().map(|m| m.vertices.len() / VERTEX_BYTES).sum()
    }

    pub fn triangles(&self) -> usize {
        self.meshes.iter().map(|m| m.indices.len() / 3).sum()
    }

    /// From where to where it reaches in height.
    pub fn span(&self) -> (f32, f32) {
        let (low, high) = self.meshes.iter().flat_map(Mesh::places).fold((f32::INFINITY, f32::NEG_INFINITY), |(low, high), [_, _, z]| (low.min(z), high.max(z)));
        if low <= high { (low, high) } else { (0.0, 0.0) }
    }

    /// The materials of all parts and looks, each once.
    pub fn materials(&self) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        let parts = self.meshes.iter().flat_map(|m| &m.parts).map(|p| &p.material);
        for name in parts.chain(self.looks.iter().flat_map(|l| &l.materials)) {
            if !name.is_empty() && !names.contains(name) {
                names.push(name.clone());
            }
        }
        names
    }
}

/// Numbers stored for each vertex, how they are packed and where.
#[derive(Debug, Clone)]
struct Field {
    name: String,
    index: u64,
    format: u64,
    offset: usize,
}

struct Buffer {
    count: usize,
    size: usize,
    fields: Vec<Field>,
    data: Vec<u8>,
}

impl Buffer {
    fn field(&self, name: &str) -> Option<&Field> {
        self.fields.iter().find(|f| f.name == name && f.index == 0)
    }
}

fn word(b: &[u8], at: usize) -> Result<u32, String> {
    b.get(at..at + 4)
        .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
        .ok_or_else(|| "a buffer's description ends too early".to_string())
}

/// Unpacks a buffer that may be compressed twice.
fn unpack(packed: &[u8], count: usize, size: usize, vertex: bool, meshopt: bool, zstd: bool) -> Result<Vec<u8>, String> {
    let total = count.checked_mul(size).filter(|t| *t <= MAX_VERTICES * 64).ok_or("a buffer of the model is too large")?;
    let plain;
    let packed = if zstd {
        plain = kv3::unzstd(packed, total)?;
        &plain[..]
    } else {
        packed
    };
    if !meshopt {
        return packed.get(..total).map(<[u8]>::to_vec).ok_or_else(|| "a buffer of the model is too short".to_string());
    }
    if vertex {
        return meshopt::vertices(count, size, packed);
    }
    let corners = meshopt::indices(count, packed)?;
    Ok(match size {
        2 => corners.iter().flat_map(|i| (*i as u16).to_le_bytes()).collect(),
        _ => corners.iter().flat_map(|i| i.to_le_bytes()).collect(),
    })
}

/// A buffer described in KV3 with its bytes in a block of the resource.
fn described(resource: &Resource, node: &Node, vertex: bool) -> Result<Buffer, String> {
    let (count, size) = (node.at("m_nElementCount").whole().unwrap_or(0) as usize, node.at("m_nElementSizeInBytes").whole().unwrap_or(0) as usize);
    let fields = node
        .at("m_inputLayoutFields")
        .list()
        .iter()
        .map(|f| Field {
            name: f.at("m_pSemanticName").text().to_ascii_uppercase(),
            index: f.at("m_nSemanticIndex").whole().unwrap_or(0),
            format: f.at("m_Format").whole().unwrap_or(0),
            offset: f.at("m_nOffset").whole().unwrap_or(0) as usize,
        })
        .collect();
    let block = node
        .at("m_nBlockIndex")
        .whole()
        .and_then(|i| resource.blocks.get(i as usize))
        .ok_or("a buffer of the model is not in the file")?;
    let flag = |name: &str| node.at(name).whole() == Some(1);
    let data = unpack(&block.data, count, size, vertex, flag("m_bMeshoptCompressed"), flag("m_bCompressedZSTD"))?;
    Ok(Buffer { count, size, fields, data })
}

/// The older layout: a block that holds all buffers of a mesh.
fn packed_together(block: &[u8]) -> Result<(Vec<Buffer>, Vec<Buffer>), String> {
    let read = |start: usize, count: usize, vertex: bool| -> Result<Vec<Buffer>, String> {
        let mut out = Vec::new();
        for i in 0..count.min(256) {
            let at = start + i * 24;
            let (count, size) = (word(block, at)? as usize, word(block, at + 4)?);
            let (meshopt, zstd) = (size & 0x400_0000 == 0, size & 0x800_0000 != 0);
            let size = (size & 0x3ff_ffff) as usize;
            let (fields_at, field_count) = (at + 8 + word(block, at + 8)? as usize, word(block, at + 12)? as usize);
            let (data_at, length) = (at + 16 + word(block, at + 16)? as usize, word(block, at + 20)? as usize);
            let mut fields = Vec::new();
            for f in 0..field_count.min(64) {
                let at = fields_at + f * 56;
                let name = block.get(at..at + 32).ok_or("a buffer's description ends too early")?;
                let end = name.iter().position(|b| *b == 0).unwrap_or(32);
                fields.push(Field {
                    name: String::from_utf8_lossy(&name[..end]).to_ascii_uppercase(),
                    index: u64::from(word(block, at + 32)?),
                    format: u64::from(word(block, at + 36)?),
                    offset: word(block, at + 40)? as usize,
                });
            }
            let packed = block.get(data_at..data_at + length).ok_or("a buffer of the model is too short")?;
            let smaller = length < count.saturating_mul(size);
            let data = unpack(packed, count, size, vertex, smaller && meshopt, smaller && zstd)?;
            out.push(Buffer { count, size, fields, data });
        }
        Ok(out)
    };
    let vertices = read(word(block, 0)? as usize, word(block, 4)? as usize, true)?;
    let indices = read(8 + word(block, 8)? as usize, word(block, 12)? as usize, false)?;
    Ok((vertices, indices))
}

fn half(v: u16) -> f32 {
    let sign = if v & 0x8000 != 0 { -1.0 } else { 1.0 };
    let (exponent, fraction) = (i32::from(v >> 10 & 0x1f), f32::from(v & 0x3ff));
    sign * match exponent {
        0 => fraction * 2f32.powi(-24),
        31 => 0.0,
        e => (1.0 + fraction / 1024.0) * 2f32.powi(e - 15),
    }
}

/// The direction in 32 bits: x and y of the point on an octahedron, ten bits
/// each (the other twelve turn the texture, which nothing here needs).
fn direction_v2(v: u32) -> [f32; 3] {
    let part = |shift: u32| (v >> shift & 0x3ff) as f32 / 1023.0 * 2.0 - 1.0;
    let (mut x, mut y) = (part(12), part(22));
    let z = 1.0 - x.abs() - y.abs();
    let under = (-z).clamp(0.0, 1.0);
    x += if x >= 0.0 { -under } else { under };
    y += if y >= 0.0 { -under } else { under };
    [x, y, z]
}

/// The older way in two bytes, which hold the signs in their highest bits.
fn direction_v1(x: u8, y: u8) -> [f32; 3] {
    let (mut x, mut y) = (f32::from(x) - 128.0, f32::from(y) - 128.0);
    let below = |v: f32| if v < 0.0 { 1.0 } else { 0.0 };
    let sign = |v: f32| if v < 0.0 { -1.0 } else { 1.0 };
    let (up, turn) = (sign(x), sign(y));
    x = x * up - below(x) - 64.0;
    y = y * turn - below(y) - 64.0;
    let (sx, sy) = (sign(x), sign(y));
    x = (x * sx - below(x)) / 63.0;
    y = (y * sy - below(y)) / 63.0;
    [x * sx, y * sy, (1.0 - x - y) * up]
}

/// Writes the vertices of a draw call's buffers as [`VERTEX_BYTES`] each.
fn convert(buffers: &[&Buffer], out: &mut Vec<u8>) -> Result<usize, String> {
    let find = |name: &str| buffers.iter().find_map(|b| b.field(name).map(|f| (*b, f)));
    let (place, place_field) = find("POSITION").ok_or("a mesh has no places")?;
    if place_field.format != 6 {
        return Err(format!("places in format {} are not supported", place_field.format));
    }
    let count = place.count;
    if count > MAX_VERTICES || out.len() / VERTEX_BYTES + count > MAX_VERTICES {
        return Err("the model has too many corners".into());
    }
    let normal = find("NORMAL");
    let texture = find("TEXCOORD");
    let color = find("COLOR");
    fn at<'a>(b: &'a Buffer, f: &Field, i: usize, n: usize) -> Option<&'a [u8]> {
        if f.offset + n > b.size {
            return None;
        }
        let at = i * b.size + f.offset;
        b.data.get(at..at + n)
    }
    let float = |b: &[u8], i: usize| f32::from_le_bytes([b[i * 4], b[i * 4 + 1], b[i * 4 + 2], b[i * 4 + 3]]);
    let short = |b: &[u8], i: usize| u16::from_le_bytes([b[i * 2], b[i * 2 + 1]]);
    out.reserve(count * VERTEX_BYTES);
    for i in 0..count {
        let p = at(place, place_field, i, 12).ok_or("a mesh has too few places")?;
        for axis in 0..3 {
            let v = float(p, axis);
            out.extend_from_slice(&(if v.is_finite() { v } else { 0.0 }).to_le_bytes());
        }
        let facing = normal.and_then(|(b, f)| {
            Some(match f.format {
                42 => direction_v2(u32::from_le_bytes(at(b, f, i, 4)?.try_into().ok()?)),
                28 => {
                    let n = at(b, f, i, 4)?;
                    direction_v1(n[0], n[1])
                }
                6 | 2 => {
                    let n = at(b, f, i, 12)?;
                    [float(n, 0), float(n, 1), float(n, 2)]
                }
                _ => return None,
            })
        });
        let n = facing.unwrap_or([0.0, 0.0, 1.0]);
        let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        for axis in n {
            let v = if length > 0.0 && length.is_finite() { axis / length } else { 0.0 };
            out.push((v * 127.0).round() as i8 as u8);
        }
        out.push(0);
        let uv = texture.and_then(|(b, f)| {
            Some(match f.format {
                16 | 6 | 2 => {
                    let t = at(b, f, i, 8)?;
                    [float(t, 0), float(t, 1)]
                }
                34 | 10 => {
                    let t = at(b, f, i, 4)?;
                    [half(short(t, 0)), half(short(t, 1))]
                }
                35 => {
                    let t = at(b, f, i, 4)?;
                    [f32::from(short(t, 0)) / 65535.0, f32::from(short(t, 1)) / 65535.0]
                }
                37 => {
                    let t = at(b, f, i, 4)?;
                    [f32::from(short(t, 0) as i16) / 32767.0, f32::from(short(t, 1) as i16) / 32767.0]
                }
                _ => return None,
            })
        });
        for v in uv.unwrap_or([0.0, 0.0]) {
            out.extend_from_slice(&(if v.is_finite() { v } else { 0.0 }).to_le_bytes());
        }
        let paint = color.and_then(|(b, f)| {
            Some(match f.format {
                28 => {
                    let c = at(b, f, i, 4)?;
                    [c[0], c[1], c[2], c[3]]
                }
                2 => {
                    let c = at(b, f, i, 16)?;
                    std::array::from_fn(|k| (float(c, k).clamp(0.0, 1.0) * 255.0 + 0.5) as u8)
                }
                _ => return None,
            })
        });
        out.extend_from_slice(&paint.unwrap_or([255; 4]));
    }
    Ok(count)
}

/// Writes which bones the vertices of a draw call's buffers move with. A
/// mesh that names none hangs on the first one of its list. `bone` turns a
/// number in the buffer into one of the model's bones.
fn hang(buffers: &[&Buffer], count: usize, bone: &dyn Fn(usize) -> u16, out: &mut Vec<u8>) {
    let find = |name: &str| buffers.iter().find_map(|b| b.field(name).map(|f| (*b, f)));
    let (numbers, shares) = (find("BLENDINDICES"), find("BLENDWEIGHT").or_else(|| find("BLENDWEIGHTS")));
    let bytes = |found: Option<(&Buffer, &Field)>, i: usize| -> [u8; 16] {
        let mut out = [0; 16];
        if let Some((b, f)) = found {
            let from = i * b.size + f.offset;
            let raw = b.data.get(from..((i + 1) * b.size).min(from + 16)).unwrap_or_default();
            out[..raw.len()].copy_from_slice(raw);
        }
        out
    };
    // Two, four or eight bones for each vertex, in one or two bytes.
    let (most, wide) = match numbers.map(|(_, f)| f.format) {
        Some(30) => (4, false),
        Some(12) => (8, false),
        Some(14) => (4, true),
        Some(3 | 4) => (8, true),
        Some(38) => (2, true),
        _ => (0, false),
    };
    let share_format = shares.map(|(_, f)| f.format);
    out.reserve(count * BONE_BYTES);
    for i in 0..count {
        let (n, s) = (bytes(numbers, i), bytes(shares, i));
        let mut all: Vec<(u16, u32)> = (0..most)
            .map(|k| {
                let number = if wide { usize::from(u16::from_le_bytes([n[k * 2], n[k * 2 + 1]])) } else { usize::from(n[k]) };
                let share = match share_format {
                    Some(28) if k < 4 => u32::from(s[k]),
                    Some(11) => u32::from(s[k]),
                    Some(35) if k < 2 => u32::from(s[k * 2 + 1]),
                    None if k == 0 => 255,
                    _ => 0,
                };
                (bone(number), share)
            })
            .filter(|(_, share)| *share > 0)
            .collect();
        if all.is_empty() {
            all.push((bone(0), 255));
        }
        all.sort_by_key(|a| std::cmp::Reverse(a.1));
        all.truncate(4);
        let sum: u32 = all.iter().map(|a| a.1).sum();
        let mut left = 255;
        let mut four = [(0u16, 0u8); 4];
        for (k, (bone, share)) in all.iter().enumerate().rev() {
            // The heaviest comes last here and takes what rounding left over.
            let share = if k == 0 { left } else { share * 255 / sum };
            left -= share;
            four[k] = (*bone, share as u8);
        }
        out.extend(four.iter().flat_map(|f| f.0.to_le_bytes()));
        out.extend(four.iter().map(|f| f.1));
    }
}

/// The model's own bones.
fn bones(node: &Node) -> Vec<Bone> {
    let numbers = |node: &Node| node.list().iter().map(|v| v.number().unwrap_or(0.0) as f32).collect::<Vec<f32>>();
    let (on, places, turns, scales) = (node.at("m_nParent").list(), node.at("m_bonePosParent").list(), node.at("m_boneRotParent").list(), node.at("m_boneScaleParent").list());
    node.at("m_boneName")
        .list()
        .iter()
        .enumerate()
        .map(|(i, name)| Bone {
            name: name.text().to_string(),
            on: on.get(i).and_then(Node::number).filter(|p| *p >= 0.0).map(|p| p as usize),
            rest: Stand {
                place: places.get(i).and_then(|v| numbers(v).try_into().ok()).unwrap_or([0.0; 3]),
                turn: turns.get(i).and_then(|v| numbers(v).try_into().ok()).unwrap_or([0.0, 0.0, 0.0, 1.0]),
                scale: scales.get(i).and_then(Node::number).unwrap_or(1.0) as f32,
            },
        })
        .collect()
}

fn handle(node: &Node) -> usize {
    node.at("m_hBuffer").whole().unwrap_or(0) as usize
}

/// Puts a mesh together from its description (`m_sceneObjects`) and buffers.
fn assemble(name: &str, mask: u64, data: &Node, vertex: &[Buffer], index: &[Buffer], bone: Option<&dyn Fn(usize) -> u16>) -> Result<Mesh, String> {
    let mut mesh = Mesh { name: name.to_string(), mask, vertices: Vec::new(), bones: Vec::new(), indices: Vec::new(), parts: Vec::new() };
    // Where the corners of a set of buffers start, and how many there are.
    let mut placed: Vec<(Vec<usize>, usize, usize)> = Vec::new();
    for call in data.at("m_sceneObjects").list().iter().flat_map(|o| o.at("m_drawCalls").list()) {
        let kind = call.at("m_nPrimitiveType");
        // Without corners it is not drawn (see `hide.rs`).
        if !(kind.text() == "RENDER_PRIM_TRIANGLES" || kind.whole() == Some(5)) || call.at("m_nIndexCount").whole() == Some(0) {
            continue;
        }
        let handles: Vec<usize> = call.at("m_vertexBuffers").list().iter().map(handle).collect();
        let used: Vec<&Buffer> = handles.iter().filter_map(|h| vertex.get(*h)).collect();
        let (start, corners) = match placed.iter().find(|(h, _, _)| *h == handles) {
            Some((_, start, corners)) => (*start, *corners),
            None => {
                let start = mesh.vertices.len() / VERTEX_BYTES;
                let corners = convert(&used, &mut mesh.vertices)?;
                if let Some(bone) = bone {
                    hang(&used, corners, bone, &mut mesh.bones);
                }
                placed.push((handles, start, corners));
                (start, corners)
            }
        };
        let buffer = index.get(handle(call.at("m_indexBuffer"))).ok_or("a mesh has no triangles")?;
        let whole = |name: &str| call.at(name).whole().unwrap_or(0) as usize;
        let (first, count) = (whole("m_nStartIndex"), whole("m_nIndexCount") / 3 * 3);
        let base = call.at("m_nBaseVertex").number().unwrap_or(0.0) as i64;
        let raw = buffer
            .data
            .get(first * buffer.size..(first + count) * buffer.size)
            .ok_or("a part's triangles lie outside their buffer")?;
        let from = mesh.indices.len();
        for corner in raw.chunks_exact(buffer.size.max(1)) {
            let corner = match corner {
                [a, b] => i64::from(u16::from_le_bytes([*a, *b])),
                [a, b, c, d] => i64::from(u32::from_le_bytes([*a, *b, *c, *d])),
                _ => return Err("triangles of an unknown size".into()),
            } + base;
            if corner < 0 || corner >= corners as i64 {
                return Err("a triangle has a corner that is not there".into());
            }
            mesh.indices.push(start as u32 + corner as u32);
        }
        let tint = call.at("m_vTintColor").list();
        let shade = |i: usize| tint.get(i).and_then(Node::number).unwrap_or(1.0) as f32;
        mesh.parts.push(Part {
            material: call.at("m_material").text().to_string(),
            first: from as u32,
            count: count as u32,
            tint: [shade(0), shade(1), shade(2), call.at("m_flAlpha").number().unwrap_or(1.0) as f32],
        });
    }
    Ok(mesh)
}

/// `gun_@1_#&gun_on_hip`: the second option of "gun", called "gun_on_hip".
fn choices(names: &[Node]) -> Vec<Choice> {
    let mut out: Vec<Choice> = Vec::new();
    for (bit, name) in names.iter().enumerate().take(64) {
        let (group, rest) = name.text().split_once("_@").unwrap_or(("", name.text()));
        let option = rest.split_once("_#&").map_or(rest, |(_, o)| o);
        let option = (option.to_string(), bit as u32);
        match out.iter_mut().find(|c| c.name == group) {
            Some(choice) => choice.options.push(option),
            None => out.push(Choice { name: group.to_string(), options: vec![option] }),
        }
    }
    out
}

/// The bones of a model, without the rest of it.
pub fn bones_of(bytes: &[u8]) -> Result<Vec<Bone>, String> {
    let resource = Resource::parse(bytes)?;
    let data = kv3::read(&resource.block("DATA").ok_or("the model has no DATA block")?.data)?;
    Ok(bones(data.at("m_modelSkeleton")))
}

/// Reads a model. `other` gets the files it refers to (older models keep
/// their meshes in files of their own), by path, `None` when there is none.
pub fn read(bytes: &[u8], other: impl Fn(&str) -> Option<Vec<u8>>) -> Result<Model, String> {
    let resource = Resource::parse(bytes)?;
    let data = kv3::read(&resource.block("DATA").ok_or("the model has no DATA block")?.data)?;
    let masks = |name: &str| data.at(name).list().iter().map(|m| m.whole().unwrap_or(0)).collect::<Vec<u64>>();
    let (groups, details) = (masks("m_refMeshGroupMasks"), masks("m_refLODGroupMasks"));
    // The most detailed version that has a mesh.
    let finest = details.iter().filter(|m| **m != 0).map(|m| m.trailing_zeros()).min().unwrap_or(0);
    let wanted = |i: usize| details.get(i).is_none_or(|m| m >> finest & 1 == 1);
    let mask = |i: usize| groups.get(i).copied().unwrap_or(u64::MAX);
    let bones = bones(data.at("m_modelSkeleton"));
    // Which bone of the model a number in the buffers of a mesh means.
    let (table, starts) = (data.at("m_remappingTable").list(), data.at("m_remappingTableStarts").list());
    let bone = |mesh: usize, number: usize| -> u16 {
        let start = starts.get(mesh).and_then(Node::whole).map(|s| s as usize);
        let found = start.map_or(Some(number), |s| table.get(s + number).and_then(Node::whole).map(|b| b as usize));
        found.filter(|b| *b < bones.len()).unwrap_or(0) as u16
    };
    let moves = !bones.is_empty();

    let mut meshes = Vec::new();
    let mut trouble = None;
    let mut keep = |mesh: Result<Mesh, String>| match mesh {
        Ok(mesh) if mesh.indices.is_empty() => {}
        Ok(mesh) => meshes.push(mesh),
        Err(e) => {
            log::warn!("preview: a mesh was left out: {e}");
            trouble = Some(e);
        }
    };
    let control = match resource.block("CTRL") {
        Some(block) => kv3::read(&block.data)?,
        None => Node::Null,
    };
    let block = |index: Option<u64>| index.and_then(|i| resource.blocks.get(i as usize)).ok_or_else(|| "a mesh is not in the file".to_string());
    for (i, entry) in control.at("embedded_meshes").list().iter().enumerate() {
        let new = !entry.has("vbib_block");
        let number = entry.at(if new { "m_nMeshIndex" } else { "mesh_index" }).whole().map_or(i, |n| n as usize);
        if !wanted(number) {
            continue;
        }
        let name = entry.at(if new { "m_Name" } else { "name" }).text();
        keep((|| {
            let node = kv3::read(&block(entry.at(if new { "m_nDataBlock" } else { "data_block" }).whole())?.data)?;
            let (vertex, index) = if new {
                let list = |name: &str, vertex: bool| entry.at(name).list().iter().map(|b| described(&resource, b, vertex)).collect::<Result<Vec<_>, _>>();
                (list("m_vertexBuffers", true)?, list("m_indexBuffers", false)?)
            } else {
                packed_together(&block(entry.at("vbib_block").whole())?.data)?
            };
            assemble(name, mask(number), &node, &vertex, &index, moves.then_some(&|n| bone(number, n)))
        })());
    }
    for (i, path) in data.at("m_refMeshes").list().iter().enumerate() {
        let path = path.text();
        if path.is_empty() || !wanted(i) {
            continue;
        }
        keep((|| {
            let bytes = other(&format!("{path}_c")).ok_or_else(|| format!("{path} is missing"))?;
            let file = Resource::parse(&bytes)?;
            let node = kv3::read(&file.block("DATA").ok_or("a mesh has no DATA block")?.data)?;
            let (vertex, index) = match file.block("VBIB") {
                Some(block) => packed_together(&block.data)?,
                None => {
                    let list = |name: &str, vertex: bool| node.at(name).list().iter().map(|b| described(&file, b, vertex)).collect::<Result<Vec<_>, _>>();
                    (list("m_vertexBuffers", true)?, list("m_indexBuffers", false)?)
                }
            };
            let name = path.rsplit('/').next().unwrap_or(path).trim_end_matches(".vmesh");
            assemble(name, mask(i), &node, &vertex, &index, moves.then_some(&|n| bone(i, n)))
        })());
    }
    if meshes.is_empty() {
        return Err(trouble.unwrap_or_else(|| "the model has no shape to show".into()));
    }
    let looks = data
        .at("m_materialGroups")
        .list()
        .iter()
        .map(|g| Look { name: g.at("m_name").text().to_string(), materials: g.at("m_materials").list().iter().map(|m| m.text().to_string()).collect() })
        .collect();
    Ok(Model {
        name: data.at("m_name").text().to_string(),
        bones,
        meshes,
        choices: choices(data.at("m_meshGroups").list()),
        shown: data.at("m_nDefaultMeshGroupMask").whole().unwrap_or(u64::MAX),
        looks,
    })
}

#[cfg(test)]
pub(crate) mod testing {
    use crate::kv3::testing::{encode, T};
    use crate::resource::{Resource, ResourceBlock};

    /// A place with a packed direction, a texture coordinate in two shorts and a color.
    pub fn corner(place: [f32; 3], direction: u32, uv: [i16; 2], color: [u8; 4]) -> Vec<u8> {
        let mut out: Vec<u8> = place.iter().flat_map(|v| v.to_le_bytes()).collect();
        out.extend(uv.iter().flat_map(|v| v.to_le_bytes()));
        out.extend(direction.to_le_bytes());
        out.extend(color);
        out
    }

    /// Straight up: the middle of both numbers of the octahedron.
    pub(crate) const UP: u32 = 512 << 12 | 512 << 22;

    pub struct Sheet<'a> {
        pub name: &'a str,
        /// Which choices show it, and which levels of detail it is in.
        pub mask: i32,
        pub detail: i32,
        pub material: &'a str,
        pub height: f32,
    }

    fn buffer<'a>(block: i32, count: i32, size: i32, fields: &[(&'a str, i32, i32)]) -> T<'a> {
        T::Obj(vec![
            ("m_nBlockIndex", T::I(block)),
            ("m_nElementCount", T::I(count)),
            ("m_nElementSizeInBytes", T::I(size)),
            ("m_bMeshoptCompressed", T::I(0)),
            ("m_inputLayoutFields", T::List(fields.iter().map(|(n, f, o)| T::Obj(vec![("m_pSemanticName", T::S(n)), ("m_nSemanticIndex", T::I(0)), ("m_Format", T::I(*f)), ("m_nOffset", T::I(*o))])).collect())),
        ])
    }

    fn description<'a>(material: &'a str, corners: i32) -> T<'a> {
        let zero = || T::Obj(vec![("m_hBuffer", T::I(0)), ("m_nBindOffsetBytes", T::I(0))]);
        T::Obj(vec![(
            "m_sceneObjects",
            T::List(vec![T::Obj(vec![(
                "m_drawCalls",
                T::List(vec![T::Obj(vec![
                    ("m_nPrimitiveType", T::S("RENDER_PRIM_TRIANGLES")),
                    ("m_material", T::S(material)),
                    ("m_nStartIndex", T::I(0)),
                    ("m_nIndexCount", T::I(corners)),
                    ("m_nBaseVertex", T::I(0)),
                    ("m_vTintColor", T::List(vec![T::F(1.0), T::F(0.5), T::F(1.0)])),
                    ("m_flAlpha", T::F(1.0)),
                    ("m_indexBuffer", zero()),
                    ("m_vertexBuffers", T::List(vec![zero()])),
                ])]),
            )])]),
        )])
    }

    pub const LAYOUT: [(&str, i32, i32); 4] = [("position", 6, 0), ("texcoord", 37, 12), ("normal", 42, 16), ("COLOR", 28, 20)];

    fn square(height: f32) -> Vec<u8> {
        [[0.0, 0.0], [8.0, 0.0], [8.0, 4.0], [0.0, 4.0]].iter().enumerate().flat_map(|(i, p)| corner([p[0], p[1], height], UP, [32767, i as i16 * -8191], [255, 0, 0, 255])).collect()
    }

    /// A model of flat squares, in the layout with a block for each buffer.
    pub fn model(sheets: &[Sheet], groups: &[&str], shown: i32, looks: &[(&str, &[&str])]) -> Vec<u8> {
        let block = |kind: &[u8; 4], data: Vec<u8>| ResourceBlock { kind: *kind, data };
        let mut blocks = Vec::new();
        let mut entries = Vec::new();
        for (i, sheet) in sheets.iter().enumerate() {
            let at = blocks.len() as i32;
            blocks.push(block(b"MVTX", square(sheet.height)));
            blocks.push(block(b"MIDX", [0u16, 1, 2, 0, 2, 3].iter().flat_map(|v| v.to_le_bytes()).collect()));
            blocks.push(block(b"MDAT", encode(&description(sheet.material, 6))));
            entries.push(T::Obj(vec![
                ("m_Name", T::S(sheet.name)),
                ("m_nMeshIndex", T::I(i as i32)),
                ("m_nDataBlock", T::I(at + 2)),
                ("m_vertexBuffers", T::List(vec![buffer(at, 4, 24, &LAYOUT)])),
                ("m_indexBuffers", T::List(vec![buffer(at + 1, 6, 2, &[])])),
            ]));
        }
        blocks.push(block(b"CTRL", encode(&T::Obj(vec![("embedded_meshes", T::List(entries))]))));
        blocks.push(block(
            b"DATA",
            encode(&T::Obj(vec![
                ("m_name", T::S("models/test.vmdl")),
                ("m_refMeshes", T::List(vec![])),
                ("m_refMeshGroupMasks", T::List(sheets.iter().map(|s| T::I(s.mask)).collect())),
                ("m_refLODGroupMasks", T::List(sheets.iter().map(|s| T::I(s.detail)).collect())),
                ("m_meshGroups", T::List(groups.iter().map(|g| T::S(g)).collect())),
                ("m_nDefaultMeshGroupMask", T::I(shown)),
                ("m_materialGroups", T::List(looks.iter().map(|(n, m)| T::Obj(vec![("m_name", T::S(n)), ("m_materials", T::List(m.iter().map(|m| T::S(m)).collect()))])).collect())),
            ])),
        ));
        Resource { header_version: 12, type_version: 1, blocks }.to_bytes()
    }

    /// The same square in the older layout: all buffers in one block, the
    /// mesh in the model or (`apart`) in a file of its own.
    pub fn older(material: &str, apart: bool) -> (Vec<u8>, Vec<u8>) {
        let vertices = square(1.0);
        let indices: Vec<u8> = [0u16, 1, 2, 0, 2, 3].iter().flat_map(|v| v.to_le_bytes()).collect();
        let (fields_at, data_at) = (16 + 48, 16 + 48 + LAYOUT.len() * 56);
        let mut buffers: Vec<u8> = Vec::new();
        let put = |b: &mut Vec<u8>, v: usize| b.extend_from_slice(&(v as u32).to_le_bytes());
        // Where the lists of buffers are (each counted from its own number).
        for v in [16, 1, 16 + 24 - 8, 1] {
            put(&mut buffers, v);
        }
        for v in [4, 24, fields_at - 24, LAYOUT.len(), data_at - 32, vertices.len()] {
            put(&mut buffers, v);
        }
        for v in [6, 2, 0, 0, data_at + vertices.len() - 56, indices.len()] {
            put(&mut buffers, v);
        }
        for (name, format, offset) in LAYOUT {
            let mut text = [0u8; 32];
            text[..name.len()].copy_from_slice(name.as_bytes());
            buffers.extend_from_slice(&text);
            for v in [0, format as usize, offset as usize, 0, 0, 0] {
                put(&mut buffers, v);
            }
        }
        buffers.extend(vertices);
        buffers.extend(indices);
        let block = |kind: &[u8; 4], data: Vec<u8>| ResourceBlock { kind: *kind, data };
        let file = |blocks: Vec<ResourceBlock>| Resource { header_version: 12, type_version: 1, blocks }.to_bytes();
        let data = |meshes: T<'static>| encode(&T::Obj(vec![("m_name", T::S("models/old.vmdl")), ("m_refMeshes", T::List(vec![meshes])), ("m_refLODGroupMasks", T::List(vec![T::I(255)]))]));
        if apart {
            let mesh = file(vec![block(b"DATA", encode(&description(material, 6))), block(b"VBIB", buffers)]);
            return (file(vec![block(b"DATA", data(T::S("models/Old_body.vmesh")))]), mesh);
        }
        let control = encode(&T::Obj(vec![("embedded_meshes", T::List(vec![T::Obj(vec![("name", T::S("body")), ("mesh_index", T::I(0)), ("data_block", T::I(0)), ("vbib_block", T::I(1))])]))]));
        (file(vec![block(b"MDAT", encode(&description(material, 6))), block(b"MBUF", buffers), block(b"CTRL", control), block(b"DATA", data(T::S("")))]), Vec::new())
    }
}

#[cfg(test)]
mod tests {
    use super::testing::{corner, model, older, Sheet, UP};
    use super::*;

    fn floats(b: &[u8]) -> Vec<f32> {
        b.as_chunks::<4>().0.iter().map(|c| f32::from_le_bytes(*c)).collect()
    }

    #[test]
    fn the_bones_a_vertex_moves_with() {
        let wide = |all: &[u16]| all.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>();
        let read = |numbers: (u64, Vec<u8>), shares: Option<(u64, Vec<u8>)>| -> Vec<(u16, u8)> {
            let field = |name: &str, format: u64, offset: usize| Field { name: name.into(), index: 0, format, offset };
            let mut fields = vec![field("POSITION", 6, 0), field("BLENDINDICES", numbers.0, 12)];
            let mut one = [vec![0; 12], numbers.1].concat();
            if let Some((format, bytes)) = shares {
                fields.push(field("BLENDWEIGHT", format, one.len()));
                one.extend(bytes);
            }
            let buffer = Buffer { count: 2, size: one.len(), fields, data: [one.clone(), one].concat() };
            let mut out = Vec::new();
            hang(&[&buffer], 2, &|n| n as u16 + 100, &mut out);
            assert!(out.len() == 2 * BONE_BYTES && out[..BONE_BYTES] == out[BONE_BYTES..], "both vertices are the same");
            let four: Vec<(u16, u8)> = (0..4).map(|k| (u16::from_le_bytes([out[k * 2], out[k * 2 + 1]]), out[8 + k])).filter(|f| f.1 > 0).collect();
            assert_eq!(four.iter().map(|f| u32::from(f.1)).sum::<u32>(), 255);
            four
        };
        // Four bones in bytes, the heaviest first, and one of them without a share.
        assert_eq!(read((30, vec![1, 2, 3, 4]), Some((28, vec![55, 0, 150, 50]))), [(103, 150), (101, 55), (104, 50)]);
        // Eight of them: the four heaviest share what the others had.
        assert_eq!(read((12, vec![1, 2, 3, 4, 5, 6, 7, 8]), Some((11, vec![40, 40, 5, 5, 40, 40, 45, 40]))), [(107, 71), (101, 61), (102, 61), (105, 61)].map(|(b, s)| (b, if b == 107 { 255 - 3 * (40 * 255 / 165) as u8 } else { s })));
        // Numbers of two bytes, four or eight or two of them.
        assert_eq!(read((14, wide(&[300, 2, 0, 0])), Some((28, vec![200, 55, 0, 0]))), [(400, 200), (102, 55)]);
        assert_eq!(read((4, wide(&[300, 2, 3, 4, 5, 6, 7, 8])), Some((11, vec![0, 0, 0, 0, 0, 0, 0, 255]))), [(108, 255)]);
        assert_eq!(read((38, wide(&[7, 9])), Some((35, wide(&[0x4000, 0xbfff])))), [(109, 191), (107, 64)]);
        // Only one bone, or none that is named.
        assert_eq!((read((30, vec![5, 0, 0, 0]), None), read((99, vec![5, 0, 0, 0]), None)), (vec![(105, 255)], vec![(100, 255)]));
    }

    #[test]
    fn meshes_choices_and_looks() {
        let sheet = |name, mask, detail, material| Sheet { name, mask, detail, material, height: 2.0 };
        let bytes = model(
            &[sheet("body", 0b001, 1, "m/body.vmat"), sheet("gun", 0b010, 1, "m/gun.vmat"), sheet("hip", 0b100, 1, "m/gun.vmat"), sheet("body_far", 0b001, 2, "m/body.vmat")],
            &["default_@0_#&body", "gun_@0_#&in_hand", "gun_@1_#&on_hip"],
            0b011,
            &[("default", &["m/body.vmat", "m/gun.vmat"]), ("gold", &["m/gold.vmat", "m/gun.vmat"])],
        );
        let m = read(&bytes, |_| None).unwrap();
        // The far version is left out.
        assert_eq!(m.meshes.iter().map(|m| (m.name.as_str(), m.mask)).collect::<Vec<_>>(), [("body", 1), ("gun", 2), ("hip", 4)]);
        assert_eq!((m.vertices(), m.triangles(), m.shown, m.name.as_str()), (12, 6, 3, "models/test.vmdl"));
        let option = |n: &str, b: u32| (n.to_string(), b);
        assert_eq!(m.choices, [Choice { name: "default".into(), options: vec![option("body", 0)] }, Choice { name: "gun".into(), options: vec![option("in_hand", 1), option("on_hip", 2)] }]);
        assert_eq!(m.materials(), ["m/body.vmat", "m/gun.vmat", "m/gold.vmat"]);
        let body = &m.meshes[0];
        assert_eq!(body.indices, [0, 1, 2, 0, 2, 3]);
        assert_eq!(body.parts, [Part { material: "m/body.vmat".into(), first: 0, count: 6, tint: [1.0, 0.5, 1.0, 1.0] }]);
        let third = &body.vertices[2 * VERTEX_BYTES..3 * VERTEX_BYTES];
        assert_eq!(floats(&third[..12]), [8.0, 4.0, 2.0]);
        assert_eq!((&third[12..16], &third[24..]), (&[0, 0, 127, 0][..], &[255, 0, 0, 255][..]), "it faces up and is red");
        let uv = floats(&third[16..24]);
        assert!(uv[0] == 1.0 && (uv[1] + 0.5).abs() < 0.001, "{uv:?}");
    }

    #[test]
    fn the_older_layouts() {
        let (inside, _) = older("m/old.vmat", false);
        let (outside, mesh) = older("m/old.vmat", true);
        let one = read(&inside, |_| None).unwrap();
        let two = read(&outside, |path| (path == "models/Old_body.vmesh_c").then(|| mesh.clone())).unwrap();
        assert_eq!((one.meshes[0].name.as_str(), two.meshes[0].name.as_str()), ("body", "Old_body"));
        for m in [&one, &two] {
            assert_eq!((m.vertices(), m.meshes[0].indices.as_slice(), m.meshes[0].parts[0].material.as_str()), (4, &[0, 1, 2, 0, 2, 3][..], "m/old.vmat"));
            assert_eq!(floats(&m.meshes[0].vertices[VERTEX_BYTES..VERTEX_BYTES + 12]), [8.0, 0.0, 1.0]);
        }
        assert!(read(&outside, |_| None).unwrap_err().contains("missing"));
    }

    #[test]
    fn directions_in_both_packings() {
        let near = |a: [f32; 3], b: [f32; 3]| {
            let l = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
            (0..3).all(|i| (a[i] / l - b[i]).abs() < 0.02)
        };
        assert!(near(direction_v2(UP), [0.0, 0.0, 1.0]));
        assert!(near(direction_v2(1023 << 12 | 512 << 22), [1.0, 0.0, 0.0]));
        assert!(near(direction_v2(512 << 12), [0.0, -1.0, 0.0]));
        assert!(near(direction_v2(1023 << 12 | 1023 << 22), [0.0, 0.0, -1.0]), "{:?}", direction_v2(1023 << 12 | 1023 << 22));
        // 128 + 64 is nothing to either side, the halves below 128 turn it over.
        assert!(near(direction_v1(192, 192), [0.0, 0.0, 1.0]) && near(direction_v1(63, 192), [0.0, 0.0, -1.0]));
        assert!(near(direction_v1(255, 192), [1.0, 0.0, 0.0]) && near(direction_v1(192, 129), [0.0, -1.0, 0.0]), "{:?}", direction_v1(192, 129));
        assert_eq!((half(0x3800), half(0xbc00), half(0)), (0.5, -1.0, 0.0));
    }

    #[test]
    fn broken_models_give_an_error() {
        assert!(read(b"nothing", |_| None).is_err());
        let sheet = Sheet { name: "body", mask: 1, detail: 1, material: "m/body.vmat", height: 0.0 };
        let good = model(&[sheet], &[], 1, &[]);
        assert!(read(&good, |_| None).is_ok());
        // Anything may be wrong in a file from the internet; the answer is an error or a model, not a crash.
        for at in (0..good.len()).step_by(3) {
            for value in [0u8, 0x7f, 0xff] {
                let mut bytes = good.clone();
                bytes[at] = value;
                let _ = read(&bytes, |_| None);
            }
        }
        // A corner that is not there.
        let b = Buffer { count: 1, size: 24, fields: vec![Field { name: "POSITION".into(), index: 0, format: 6, offset: 0 }], data: corner([1.0; 3], UP, [0; 2], [0; 4]) };
        let mut out = Vec::new();
        assert_eq!(convert(&[&b], &mut out), Ok(1));
        assert!(convert(&[], &mut out).is_err());
    }
}
