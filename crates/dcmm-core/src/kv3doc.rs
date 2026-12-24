//! A binary KV3 block (version 4 or 5) as a tree that can be changed and written
//! again. Unlike [`crate::kv3::Block`], which changes values where they lie,
//! a text or number may take more room here. Every value remembers how it was
//! stored, so that a block nothing was changed in comes out with the same
//! bytes in its buffers; that was checked with the game's own files.

use crate::kv3::{decompress, lanes, put_u16, put_u32, string_ranges, u16_at, u32_at, Lane, Lanes, MAX_DEPTH};
use std::collections::HashMap;

const VERSION_4: u32 = 0x4B56_3304;
const VERSION_5: u32 = 0x4B56_3305;
const TRAILER: u32 = 0xFFEE_DD00;
const LZ4: u32 = 1;
const LZ4_FRAME: u16 = 16384;

const DOUBLE: u8 = 5;
const TEXT: u8 = 6;
const BLOB: u8 = 7;
/// A list whose entries each say what they are.
const LIST: u8 = 8;
const OBJECT: u8 = 9;
/// Lists whose entries share one kind: with a count of four bytes, of one
/// byte, and of one byte with the numbers in the first buffer.
const TYPED: u8 = 10;
const TYPED_SHORT: u8 = 24;
const TYPED_ASIDE: u8 = 25;
const INT32: u8 = 11;
const FLOAT: u8 = 19;
const DOUBLE_ZERO: u8 = 17;
const DOUBLE_ONE: u8 = 18;
/// Longer lists of numbers in the first buffer count like the other lists.
const SHORT_ASIDE: usize = 31;

/// How many bytes a number of this kind takes; `None` for what is no number.
fn width(kind: u8) -> Option<usize> {
    match kind {
        1 | 13..=18 | 26 | 27 => Some(0),
        2 | 22 | 23 => Some(1),
        20 | 21 => Some(2),
        11 | 12 | 19 => Some(4),
        3..=5 => Some(8),
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Item {
    /// The bytes that say what it is: the kind and its flags.
    tag: Vec<u8>,
    what: What,
}

#[derive(Debug, Clone, PartialEq)]
enum What {
    /// A number as it is stored; nothing for those the kind says already.
    Number(Vec<u8>),
    /// The place of a text in the table; -1 is the empty text.
    Text(i32),
    /// The place in the list of binary data.
    Blob,
    /// `sub`: the kind all entries of a list share, if they do.
    List { sub: Option<Vec<u8>>, items: Vec<Item> },
    Object(Vec<(i32, Item)>),
}

/// A value to put into a block.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum New<'a> {
    Int(i32),
    Float(f32),
    Text(&'a str),
}

impl New<'_> {
    /// How the value is stored where one of `kind` is. `text`: its place in
    /// the table, if it is one. `shared`: the kind has to stay if it can.
    fn stored(self, kind: u8, text: i32, shared: bool) -> (u8, What) {
        let number = |bytes: &[u8]| What::Number(bytes.to_vec());
        match self {
            New::Text(_) => (TEXT, What::Text(text)),
            New::Int(v) => match kind {
                20 if i16::try_from(v).is_ok() => (kind, number(&(v as i16).to_le_bytes())),
                21 if u16::try_from(v).is_ok() => (kind, number(&(v as u16).to_le_bytes())),
                12 if v >= 0 => (kind, number(&v.to_le_bytes())),
                3 | 4 => (kind, number(&i64::from(v).to_le_bytes())),
                _ => (INT32, number(&v.to_le_bytes())),
            },
            New::Float(v) if kind == FLOAT => (kind, number(&v.to_le_bytes())),
            New::Float(v) if kind == DOUBLE && shared => (kind, number(&f64::from(v).to_le_bytes())),
            New::Float(0.0) => (DOUBLE_ZERO, number(&[])),
            New::Float(1.0) => (DOUBLE_ONE, number(&[])),
            New::Float(v) => (DOUBLE, number(&f64::from(v).to_le_bytes())),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Doc {
    /// Version 4 keeps everything in one buffer, version 5 in two.
    split: bool,
    header: Vec<u8>,
    strings: Vec<Vec<u8>>,
    /// Where each text is in the table, once one has been looked for.
    known: HashMap<Vec<u8>, i32>,
    root: Item,
    /// Binary data is kept as it is packed: its lengths, the lengths of its
    /// packed pieces, and what follows the two buffers.
    blobs: Vec<u8>,
    pieces: Vec<u8>,
    rest: Vec<u8>,
}

struct Reader<'a> {
    types: Lane<'a>,
    /// Version 5 only: how many members each object has.
    sizes: Option<Lane<'a>>,
    main: Lanes<'a>,
    /// Version 5 only.
    aux: Option<Lanes<'a>>,
    depth: usize,
}

impl<'a> Reader<'a> {
    fn tag(&mut self) -> Result<Vec<u8>, String> {
        let first = self.types.u8()?;
        let mut tag = vec![first];
        if first & 0x80 != 0 {
            tag.push(self.types.u8()?);
        }
        if first & 0x40 != 0 {
            tag.push(self.types.u8()?);
        }
        Ok(tag)
    }

    fn item(&mut self, tag: Vec<u8>, aux: bool) -> Result<Item, String> {
        if self.depth > MAX_DEPTH {
            return Err("the values are nested too deeply".into());
        }
        self.depth += 1;
        let what = self.what(tag[0] & 0x3f, aux);
        self.depth -= 1;
        Ok(Item { tag, what: what? })
    }

    fn what(&mut self, kind: u8, aux: bool) -> Result<What, String> {
        if let Some(size) = width(kind) {
            let from = if aux { self.aux.as_mut().unwrap_or(&mut self.main) } else { &mut self.main };
            let lane = match size {
                0 => return Ok(What::Number(Vec::new())),
                1 => &mut from.b1,
                2 => &mut from.b2,
                4 => &mut from.b4,
                _ => &mut from.b8,
            };
            return Ok(What::Number(lane.take(size)?.to_vec()));
        }
        Ok(match kind {
            TEXT => What::Text(self.main.b4.i32()?),
            BLOB => What::Blob,
            OBJECT => {
                let count = self.sizes.as_mut().unwrap_or(&mut self.main.b4).i32()?;
                let mut members = Vec::new();
                for _ in 0..count {
                    let tag = self.tag()?;
                    let name = self.main.b4.i32()?;
                    members.push((name, self.item(tag, false)?));
                }
                What::Object(members)
            }
            LIST => {
                let count = self.main.b4.i32()?;
                let mut items = Vec::new();
                for _ in 0..count {
                    let tag = self.tag()?;
                    items.push(self.item(tag, false)?);
                }
                What::List { sub: None, items }
            }
            TYPED | TYPED_SHORT | TYPED_ASIDE => {
                let count = if kind == TYPED { self.main.b4.i32()? } else { i32::from(self.main.b1.u8()?) };
                let sub = self.tag()?;
                let mut items = Vec::new();
                for _ in 0..count {
                    items.push(self.item(sub.clone(), kind == TYPED_ASIDE)?);
                }
                What::List { sub: Some(sub), items }
            }
            other => return Err(format!("unknown KV3 value type {other}")),
        })
    }
}

/// The lanes of a buffer while they are filled.
#[derive(Default)]
struct Out {
    b1: Vec<u8>,
    b2: Vec<u8>,
    b4: Vec<u8>,
    b8: Vec<u8>,
}

impl Out {
    /// Appends the lanes, each where its size wants it to start.
    fn onto(&self, buffer: &mut Vec<u8>) {
        for (lane, to) in [(&self.b1, 1), (&self.b2, 2), (&self.b4, 4), (&self.b8, 8)] {
            if !lane.is_empty() {
                buffer.resize(buffer.len().div_ceil(to) * to, 0);
                buffer.extend_from_slice(lane);
            }
        }
    }
}

#[derive(Default)]
struct Writer {
    /// How many values say what they are themselves.
    nodes: u32,
    objects: u32,
    /// All lists; those that are more than a few numbers aside; their entries.
    lists: usize,
    long_lists: usize,
    entries: usize,
    types: Vec<u8>,
    /// Version 5 only, as when reading.
    sizes: Option<Vec<u8>>,
    main: Out,
    aux: Option<Out>,
}

impl Writer {
    /// What a value is; the value itself follows later.
    fn tag(&mut self, item: &Item) {
        self.nodes += 1;
        self.types.extend_from_slice(&item.tag);
    }

    fn item(&mut self, item: &Item, aux: bool) {
        match &item.what {
            What::Number(bytes) => {
                let to = if aux { self.aux.as_mut().unwrap_or(&mut self.main) } else { &mut self.main };
                match bytes.len() {
                    0 => return,
                    1 => &mut to.b1,
                    2 => &mut to.b2,
                    4 => &mut to.b4,
                    _ => &mut to.b8,
                }
                .extend_from_slice(bytes);
            }
            What::Text(id) => self.main.b4.extend_from_slice(&id.to_le_bytes()),
            What::Blob => {}
            What::Object(members) => {
                self.objects += 1;
                self.sizes.as_mut().unwrap_or(&mut self.main.b4).extend_from_slice(&(members.len() as i32).to_le_bytes());
                for (name, value) in members {
                    self.tag(value);
                    self.main.b4.extend_from_slice(&name.to_le_bytes());
                    self.item(value, false);
                }
            }
            What::List { sub, items } => {
                let kind = item.tag[0] & 0x3f;
                self.lists += 1;
                if kind != TYPED_ASIDE || items.len() > SHORT_ASIDE {
                    self.long_lists += 1;
                    self.entries += items.len().max(1);
                }
                if matches!(kind, LIST | TYPED) {
                    self.main.b4.extend_from_slice(&(items.len() as i32).to_le_bytes());
                } else {
                    self.main.b1.push(items.len() as u8);
                }
                if let Some(sub) = sub {
                    self.types.extend_from_slice(sub);
                }
                for entry in items {
                    if sub.is_none() {
                        self.tag(entry);
                    }
                    self.item(entry, kind == TYPED_ASIDE);
                }
            }
        }
    }
}

impl Doc {
    pub fn read(bytes: &[u8]) -> Result<Doc, String> {
        let split = match u32_at(bytes, 0)? {
            VERSION_5 => true,
            VERSION_4 => false,
            _ => return Err("only KV3 blocks of version 4 and 5 can be changed".into()),
        };
        let long = if split { 120 } else { 72 };
        let header = bytes.get(..long).ok_or("the block ends inside its header")?.to_vec();
        if u16_at(bytes, 24)? != 0 {
            return Err("a compression dictionary is not supported".into());
        }
        let word = |at: usize| u32_at(bytes, at).map(|v| v as usize);
        let method = u32_at(bytes, 20)?;
        if method != LZ4 && word(60)? != 0 {
            return Err("binary data can only be kept in a block packed with LZ4".into());
        }
        let mut at = long;
        let mut take = |packed: usize, size: usize| -> Result<Vec<u8>, String> {
            let packed = if method == 0 { size } else { packed };
            let input = bytes.get(at..at + packed).ok_or("the block is shorter than it says")?;
            at += packed;
            decompress(method, input, size)
        };
        let version = if split { 5 } else { 4 };
        // The buffer with the texts, and the one with the values.
        let (one, two) = if split { (take(word(76)?, word(72)?)?, take(word(84)?, word(80)?)?) } else { (Vec::new(), take(word(52)?, word(48)?)?) };
        let rest = bytes[at..].to_vec();
        let first = if split { &one } else { &two };
        let (mut lead, end) = lanes(first, 0, [word(28)?, word(64)?, word(32)?, word(36)?], version)?;
        let count = usize::try_from(lead.b4.i32()?).map_err(|_| "a wrong number of texts")?;
        let (ranges, text_end) = string_ranges(first, if split { 0 } else { end }, count)?;
        let strings = ranges.iter().map(|(from, to)| first[*from..*to].to_vec()).collect();

        let (sizes, main, aux, types_at, types_long) = if split {
            if end != one.len() {
                return Err("the first buffer has bytes left over".into());
            }
            lead.b1.take(text_end)?;
            let objects = word(108)?;
            let sizes = Lane { data: two.get(..objects * 4).ok_or("object sizes lie outside the buffer")? };
            let (main, end) = lanes(&two, objects * 4, [word(88)?, word(92)?, word(96)?, word(100)?], 5)?;
            (Some(sizes), main, Some(lead), end, word(40)?)
        } else {
            // Here the texts lie between the values and what they are, and count as such.
            let types = word(40)?.checked_sub(text_end - end).ok_or("the types are cut off")?;
            (None, lead, None, text_end, types)
        };
        let types_end = types_at + types_long;
        let types = Lane { data: two.get(types_at..types_end).ok_or("the types lie outside the buffer")? };
        let blobs = two.get(types_end..types_end + word(56)? * 4).ok_or("the lengths of binary data lie outside the buffer")?.to_vec();
        if u32_at(&two, types_end + blobs.len())? != TRAILER {
            return Err("the types are not followed by the end mark".into());
        }
        let pieces = two[types_end + blobs.len() + 4..].to_vec();
        let mut reader = Reader { types, sizes, main, aux, depth: 0 };
        let tag = reader.tag()?;
        let root = reader.item(tag, false)?;
        let left = |l: &Lanes<'_>| l.b1.data.len() + l.b2.data.len() + l.b4.data.len() + l.b8.data.len();
        if reader.types.data.len() + reader.sizes.map_or(0, |s| s.data.len()) + left(&reader.main) + reader.aux.as_ref().map_or(0, left) != 0 {
            return Err("some values were not read".into());
        }
        Ok(Doc { split, header, strings, known: HashMap::new(), root, blobs, pieces, rest })
    }

    /// The header, with the counts and sizes it gives, and the two buffers
    /// that belong to it, not packed. Version 4 only has the second.
    pub fn buffers(&self) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
        let mut out = if self.split { Writer { sizes: Some(Vec::new()), aux: Some(Out::default()), ..Writer::default() } } else { Writer::default() };
        let count = (self.strings.len() as u32).to_le_bytes();
        if !self.split {
            out.main.b4.extend_from_slice(&count);
        }
        out.tag(&self.root);
        out.item(&self.root, false);
        let texts: Vec<u8> = self.strings.iter().flat_map(|s| s.iter().copied().chain([0])).collect();

        let (mut one, mut two) = (Vec::new(), Vec::new());
        let mut header = self.header.clone();
        let mut say = |fields: &[(usize, usize)]| fields.iter().for_each(|(at, value)| put_u32(&mut header, *at, *value as u32));
        // The lanes that come first are counted in fields of their own.
        let lead = |o: &Out| [(28, o.b1.len()), (64, o.b2.len() / 2), (32, o.b4.len() / 4), (36, o.b8.len() / 8)];
        if let Some(aux) = out.aux.take() {
            let first = Out { b1: [texts, aux.b1].concat(), b2: aux.b2, b4: [&count[..], &aux.b4].concat(), b8: aux.b8 };
            say(&lead(&first));
            first.onto(&mut one);
            two = out.sizes.take().unwrap_or_default();
            out.main.onto(&mut two);
            say(&[(40, out.types.len()), (72, one.len()), (88, out.main.b1.len()), (92, out.main.b2.len() / 2), (96, out.main.b4.len() / 4), (100, out.main.b8.len() / 8), (104, out.nodes as usize), (108, out.objects as usize), (112, out.long_lists), (116, out.entries)]);
        } else {
            say(&lead(&out.main));
            out.main.onto(&mut two);
            // This version makes room for the largest numbers even without any.
            two.resize(two.len().div_ceil(8) * 8, 0);
            say(&[(40, texts.len() + out.types.len())]);
            two.extend_from_slice(&texts);
        }
        two.extend_from_slice(&out.types);
        two.extend_from_slice(&self.blobs);
        two.extend_from_slice(&TRAILER.to_le_bytes());
        two.extend_from_slice(&self.pieces);
        say(&[(48, one.len() + two.len())]);
        if self.split {
            say(&[(80, two.len())]);
        }
        // Larger numbers do not fit there and stay at the most.
        put_u16(&mut header, 44, out.objects.min(0xffff) as u16);
        put_u16(&mut header, 46, out.lists.min(0xffff) as u16);
        (header, one, two)
    }

    /// The block's bytes, packed with LZ4 like almost all of the game's own.
    pub fn to_bytes(&self) -> Vec<u8> {
        let (mut header, one, two) = self.buffers();
        let first = if self.split { lz4_flex::block::compress(&one) } else { Vec::new() };
        let second = lz4_flex::block::compress(&two);
        put_u32(&mut header, 20, LZ4);
        put_u16(&mut header, 26, LZ4_FRAME);
        put_u32(&mut header, 52, (first.len() + second.len()) as u32);
        if self.split {
            put_u32(&mut header, 76, first.len() as u32);
            put_u32(&mut header, 84, second.len() as u32);
        }
        [header, first, second, self.rest.clone()].concat()
    }

    /// The place of a text in the table; it is added when it is new.
    fn text(&mut self, new: New<'_>) -> i32 {
        let New::Text(text) = new else { return -1 };
        self.word(text.as_bytes())
    }

    fn word(&mut self, text: &[u8]) -> i32 {
        if self.known.is_empty() {
            for (i, s) in self.strings.iter().enumerate() {
                self.known.entry(s.clone()).or_insert(i as i32);
            }
        }
        if let Some(id) = self.known.get(text) {
            return *id;
        }
        let id = self.strings.len() as i32;
        self.strings.push(text.to_vec());
        self.known.insert(text.to_vec(), id);
        id
    }

    /// Changes a value that is there. `way`: the names that lead to it, and
    /// the numbers of entries in lists. A number stays the kind it is stored
    /// as when it fits.
    pub fn set(&mut self, way: &[&str], new: New<'_>) -> Result<(), String> {
        let text = self.text(new);
        let (item, shared) = place(&mut self.root, &self.strings, way)?;
        put(item, new, text, shared).map_err(|e| format!("{}: {e}", way.join(".")))
    }

    /// Adds a list of whole numbers to an object, stored the way the game's
    /// own files store a color.
    pub fn add(&mut self, way: &[&str], name: &str, numbers: &[u8]) -> Result<(), String> {
        let id = self.text(New::Text(name));
        let Doc { root, strings, .. } = self;
        let What::Object(members) = &mut place(root, strings, way)?.0.what else { return Err(format!("{} is no object", way.join("."))) };
        let items = numbers.iter().map(|v| Item { tag: vec![INT32], what: What::Number(i32::from(*v).to_le_bytes().to_vec()) }).collect();
        let list = Item { tag: vec![if self.split { TYPED_ASIDE } else { TYPED_SHORT }], what: What::List { sub: Some(vec![INT32]), items } };
        // Members stand in the order of their names.
        let called = |id: i32| usize::try_from(id).ok().and_then(|i| strings.get(i)).map_or(&[][..], Vec::as_slice);
        let at = members.iter().position(|(other, _)| called(*other) >= name.as_bytes()).unwrap_or(members.len());
        if members.get(at).is_some_and(|(other, _)| *other == id) {
            return Err(format!("{name} is there already"));
        }
        members.insert(at, (id, list));
        Ok(())
    }

    /// Takes a value over from another document, with all that is in it: in
    /// place of the one that is there, or as a new member, behind the one
    /// called `after`, or at the end. Returns the texts that came with it.
    pub fn take(&mut self, way: &[&str], from: &Doc, after: Option<&str>) -> Result<Vec<String>, String> {
        let (name, parent) = way.split_last().ok_or("nothing to take")?;
        let mut words = Vec::new();
        let new = self.copy(from.look(way)?, from, &mut words);
        let id = self.word(name.as_bytes());
        let after = after.map(|a| self.word(a.as_bytes()));
        let Doc { root, strings, .. } = self;
        let (at, shared) = place(root, strings, parent)?;
        match &mut at.what {
            What::Object(members) => match members.iter_mut().rev().find(|(other, _)| *other == id) {
                Some((_, old)) => *old = new,
                None => {
                    let behind = after.and_then(|a| members.iter().position(|(other, _)| *other == a));
                    members.insert(behind.map_or(members.len(), |i| i + 1), (id, new));
                }
            },
            What::List { items, .. } if !shared => {
                let slot = name.parse().ok().and_then(|i: usize| items.get_mut(i)).ok_or_else(|| format!("the list has no entry {name}"))?;
                *slot = new;
            }
            _ => return Err(format!("{} cannot take a value", parent.join("."))),
        }
        Ok(words)
    }

    /// Takes a member out of an object.
    pub fn remove(&mut self, way: &[&str]) -> Result<(), String> {
        let (name, parent) = way.split_last().ok_or("nothing to remove")?;
        let Doc { root, strings, .. } = self;
        let What::Object(members) = &mut place(root, strings, parent)?.0.what else { return Err(format!("{} is no object", parent.join("."))) };
        let is = |id: i32| usize::try_from(id).ok().and_then(|i| strings.get(i)).is_some_and(|s| s == name.as_bytes());
        let before = members.len();
        members.retain(|(id, _)| !is(*id));
        if members.len() == before {
            return Err(format!("{name} is not there"));
        }
        Ok(())
    }

    /// A value of another document as it is stored in this one.
    fn copy(&mut self, item: &Item, from: &Doc, words: &mut Vec<String>) -> Item {
        let mut tag = item.tag.clone();
        let text = |id: i32| usize::try_from(id).ok().and_then(|i| from.strings.get(i));
        let what = match &item.what {
            What::Text(id) => What::Text(text(*id).map_or(-1, |t| {
                words.push(String::from_utf8_lossy(t).into_owned());
                self.word(t)
            })),
            What::Object(members) => What::Object(members.iter().map(|(name, value)| (text(*name).map_or(-1, |t| self.word(t)), self.copy(value, from, words))).collect()),
            What::List { sub, items } => {
                // Only version 5 keeps lists of numbers in the first buffer.
                let number = sub.as_ref().is_some_and(|s| width(s[0] & 0x3f).is_some_and(|w| w > 0));
                match tag[0] & 0x3f {
                    TYPED_SHORT if self.split && number => tag[0] = tag[0] & 0xc0 | TYPED_ASIDE,
                    TYPED_ASIDE if !self.split => tag[0] = tag[0] & 0xc0 | TYPED_SHORT,
                    _ => {}
                }
                What::List { sub: sub.clone(), items: items.iter().map(|i| self.copy(i, from, words)).collect() }
            }
            What::Number(bytes) => What::Number(bytes.clone()),
            What::Blob => What::Blob,
        };
        Item { tag, what }
    }

    /// The value `way` leads to.
    fn look(&self, way: &[&str]) -> Result<&Item, String> {
        let mut at = &self.root;
        for name in way {
            let is = |id: i32| usize::try_from(id).ok().and_then(|i| self.strings.get(i)).is_some_and(|s| s == name.as_bytes());
            let next = match &at.what {
                What::Object(members) => members.iter().rev().find(|(id, _)| is(*id)).map(|(_, value)| value),
                What::List { items, .. } => name.parse().ok().and_then(|i: usize| items.get(i)),
                _ => None,
            };
            at = next.ok_or_else(|| format!("{name} is not there"))?;
        }
        Ok(at)
    }

    /// Whether binary data belongs to some of the values.
    pub fn has_blobs(&self) -> bool {
        !self.blobs.is_empty() || !self.rest.is_empty()
    }

    /// Makes a list of objects `count` long. Each is like the list's first
    /// one, with the members changed that `with` gives for its number. An
    /// empty list stays empty: nothing says what its entries look like.
    pub fn fill<'a>(&mut self, way: &[&str], count: usize, with: impl Fn(usize) -> Vec<(&'a str, New<'a>)>) -> Result<(), String> {
        let (list, _) = place(&mut self.root, &self.strings, way)?;
        let kind = list.tag[0] & 0x3f;
        let What::List { items, .. } = &mut list.what else { return Err(format!("{} is not a list", way.join("."))) };
        let Some(first) = items.first().cloned() else { return Ok(()) };
        items.clear();
        for i in 0..count {
            let mut item = first.clone();
            for (name, new) in with(i) {
                let (member, shared) = place(&mut item, &self.strings, &[name])?;
                put(member, new, -1, shared)?;
            }
            items.push(item);
        }
        if count > 255 && matches!(kind, TYPED_SHORT | TYPED_ASIDE) {
            list.tag[0] = list.tag[0] & 0xc0 | TYPED;
        }
        Ok(())
    }
}

/// The value `way` leads to, and whether it shares its kind with the other
/// entries of a list.
fn place<'a>(root: &'a mut Item, strings: &[Vec<u8>], way: &[&str]) -> Result<(&'a mut Item, bool), String> {
    let mut at = root;
    let mut shared = false;
    for name in way {
        at = match &mut at.what {
            What::Object(members) => {
                shared = false;
                let is = |id: i32| usize::try_from(id).ok().and_then(|i| strings.get(i)).is_some_and(|s| s == name.as_bytes());
                &mut members.iter_mut().rev().find(|(id, _)| is(*id)).ok_or_else(|| format!("{name} is not there"))?.1
            }
            What::List { sub, items } => {
                shared = sub.is_some();
                name.parse().ok().and_then(|i: usize| items.get_mut(i)).ok_or_else(|| format!("the list has no entry {name}"))?
            }
            _ => return Err(format!("{name} is not there")),
        };
    }
    Ok((at, shared))
}

fn put(item: &mut Item, new: New<'_>, text: i32, shared: bool) -> Result<(), String> {
    let old = item.tag[0] & 0x3f;
    if matches!(item.what, What::List { .. } | What::Object(_) | What::Blob) {
        return Err("no single value is there".into());
    }
    let (kind, what) = new.stored(old, text, shared);
    if shared && kind != old {
        return Err("the entries of this list are of another kind".into());
    }
    item.tag[0] = item.tag[0] & 0xc0 | kind;
    item.what = what;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kv3::{self, testing::{encode, T}};

    fn block() -> Vec<u8> {
        encode(&T::Obj(vec![
            ("name", T::S("MP3")),
            ("numbers", T::List(vec![T::I(-3), T::F(0.5), T::S("")])),
            ("sound", T::Obj(vec![("rate", T::I(44100)), ("long", T::F(0.25)), ("header", T::Blob(&[])), ("format", T::S("MP3"))])),
        ]))
    }

    #[test]
    fn a_block_nothing_changed_in_stays_the_same() {
        let bytes = block();
        let doc = Doc::read(&bytes).unwrap();
        let (header, one, two) = doc.buffers();
        assert_eq!([header, one, two].concat(), bytes);
        let packed = doc.to_bytes();
        assert_eq!(kv3::read(&packed).unwrap(), kv3::read(&bytes).unwrap());
        assert_eq!((u32_at(&packed, 20), u16_at(&packed, 26)), (Ok(LZ4), Ok(LZ4_FRAME)));
        assert_eq!(Doc::read(&packed).unwrap().buffers().1, doc.buffers().1);
    }

    #[test]
    fn binary_data_is_kept_as_it_is_packed() {
        let mut doc = Doc::read(&block()).unwrap();
        put_u32(&mut doc.header, 60, 9);
        (doc.pieces, doc.rest) = (vec![5, 0], vec![1, 2, 3, 4, 5, 0x00, 0xDD, 0xEE, 0xFF]);
        doc.set(&["name"], New::Text("a longer name")).unwrap();
        let bytes = doc.to_bytes();
        let again = Doc::read(&bytes).unwrap();
        assert_eq!((&again.pieces, &again.rest), (&doc.pieces, &doc.rest));
        // Packed another way it could not be written again.
        let mut other = bytes.clone();
        put_u32(&mut other, 20, 2);
        assert!(Doc::read(&other).unwrap_err().contains("LZ4"));
    }

    #[test]
    fn values_change_and_the_others_stay() {
        let mut doc = Doc::read(&block()).unwrap();
        doc.set(&["sound", "format"], New::Text("PCM16")).unwrap();
        doc.set(&["sound", "rate"], New::Int(48000)).unwrap();
        doc.set(&["sound", "long"], New::Float(12.5)).unwrap();
        doc.set(&["numbers", "0"], New::Int(9)).unwrap();
        let root = kv3::read(&doc.to_bytes()).unwrap();
        let sound = root.at("sound");
        assert_eq!((sound.at("format").text(), sound.at("rate").number(), sound.at("long").number()), ("PCM16", Some(48000.0), Some(12.5)));
        assert_eq!((root.at("name").text(), root.at("numbers").list()[0].number()), ("MP3", Some(9.0)), "the same text elsewhere stays");
        for (way, new) in [(&["sound"][..], New::Int(1)), (&["none"], New::Int(1)), (&["name", "x"], New::Int(1)), (&["numbers"], New::Text("x")), (&["numbers", "3"], New::Int(1)), (&["sound", "header"], New::Int(1))] {
            assert!(doc.set(way, new).is_err(), "{way:?}");
        }
        // A number its kind says already gets room of its own.
        doc.root = Item { tag: vec![OBJECT], what: What::Object(vec![(0, Item { tag: vec![16], what: What::Number(Vec::new()) })]) };
        doc.blobs.clear();
        put_u32(&mut doc.header, 56, 0);
        doc.set(&["name"], New::Int(7)).unwrap();
        assert_eq!(kv3::read(&doc.to_bytes()).unwrap().at("name").number(), Some(7.0));
    }

    #[test]
    fn a_list_grows_and_shrinks() {
        let point = |x: f32| T::Obj(vec![("x", T::F(x)), ("name", T::S("point"))]);
        let bytes = encode(&T::Obj(vec![("points", T::List(vec![point(1.0), point(2.0)])), ("none", T::List(Vec::new()))]));
        let read = |doc: &Doc| {
            let bytes = doc.to_bytes();
            let said = [u32::from(u16_at(&bytes, 44).unwrap()), u32_at(&bytes, 104).unwrap(), u32_at(&bytes, 116).unwrap()];
            (kv3::read(&bytes).unwrap().at("points").list().iter().map(|p| (p.at("x").number().unwrap(), p.at("name").text().to_string())).collect::<Vec<_>>(), said)
        };
        let mut doc = Doc::read(&bytes).unwrap();
        assert_eq!(read(&doc).1, [3, 9, 3]);
        doc.fill(&["points"], 300, |i| vec![("x", New::Float(i as f32 / 4.0))]).unwrap();
        let (points, said) = read(&doc);
        assert_eq!((points.len(), &points[7]), (300, &(1.75, "point".to_string())));
        // Objects, values that say what they are, and entries of lists.
        assert_eq!(said, [301, 3 + 300 * 3, 301]);
        doc.fill(&["points"], 1, |_| Vec::new()).unwrap();
        assert_eq!(read(&doc), (vec![(0.0, "point".to_string())], [2, 6, 2]));
        doc.fill(&["none"], 5, |_| Vec::new()).unwrap();
        assert_eq!(read(&doc).1, [2, 6, 2], "an empty list stays empty");
        assert!(doc.fill(&["points", "0"], 1, |_| Vec::new()).is_err());

        // Entries that share a kind keep it, and their count gets more room.
        let shared = |n: usize| What::List { sub: Some(vec![FLOAT]), items: vec![Item { tag: vec![FLOAT], what: What::Number(vec![0, 0, 128, 63]) }; n] };
        doc.root = Item { tag: vec![OBJECT], what: What::Object(vec![(0, Item { tag: vec![TYPED_ASIDE], what: shared(2) })]) };
        doc.set(&["points", "1"], New::Float(1.0)).unwrap();
        assert!(doc.set(&["points", "1"], New::Int(1)).is_err());
        doc.fill(&["points"], 256, |_| Vec::new()).unwrap();
        assert_eq!(kv3::read(&doc.to_bytes()).unwrap().at("points").list().len(), 256);
    }

    #[test]
    fn a_color_is_added_where_it_belongs() {
        let bytes = encode(&T::Obj(vec![("a", T::I(1)), ("c", T::Obj(vec![("x", T::I(1))]))]));
        let mut doc = Doc::read(&bytes).unwrap();
        doc.add(&[], "b", &[200, 0, 255, 255]).unwrap();
        doc.add(&["c"], "y", &[1]).unwrap();
        assert!(doc.add(&[], "b", &[1]).unwrap_err().contains("already") && doc.add(&["a"], "z", &[1]).is_err());
        let out = doc.to_bytes();
        assert_eq!(u16_at(&out, 46), Ok(u16_at(&bytes, 46).unwrap() + 2));
        let root = kv3::read(&out).unwrap();
        let crate::kv3::Node::Object(members) = &root else { panic!() };
        assert_eq!(members.iter().map(|m| m.0.as_str()).collect::<Vec<_>>(), ["a", "b", "c"]);
        assert_eq!(root.at("b").list().iter().map(|v| v.whole().unwrap()).collect::<Vec<_>>(), [200, 0, 255, 255]);
        assert_eq!(root.at("c").at("y").list().len(), 1);
        // One of the numbers can be changed like any other.
        doc.set(&["b", "1"], New::Int(7)).unwrap();
        assert_eq!(kv3::read(&doc.to_bytes()).unwrap().at("b").list()[1].whole(), Some(7));
    }

    #[test]
    fn values_are_taken_from_another_document() {
        let row = |speed: f32, model: &'static str| T::Obj(vec![("speed", T::F(speed)), ("model", T::S(model)), ("colors", T::List(vec![T::I(1), T::S(model)]))]);
        let game = encode(&T::Obj(vec![("a", row(1.0, "a.vmdl")), ("b", row(2.0, "b.vmdl"))]));
        let other = encode(&T::Obj(vec![("a", row(1.5, "mine.vmdl")), ("new", row(3.0, "new.vmdl")), ("b", row(2.0, "b.vmdl"))]));
        let (mut doc, other) = (Doc::read(&game).unwrap(), Doc::read(&other).unwrap());
        // One value, a whole row behind another, and one more at the end.
        assert_eq!(doc.take(&["a", "model"], &other, None).unwrap(), ["mine.vmdl"]);
        assert_eq!(doc.take(&["new"], &other, Some("a")).unwrap(), ["new.vmdl", "new.vmdl"]);
        doc.take(&["a", "colors", "1"], &other, None).unwrap();
        doc.remove(&["b", "speed"]).unwrap();
        let out = doc.to_bytes();
        let root = kv3::read(&out).unwrap();
        let crate::kv3::Node::Object(rows) = &root else { panic!() };
        assert_eq!(rows.iter().map(|m| m.0.as_str()).collect::<Vec<_>>(), ["a", "new", "b"]);
        assert_eq!((root.at("a").at("model").text(), root.at("a").at("speed").number(), root.at("a").at("colors").list()[1].text()), ("mine.vmdl", Some(1.0), "mine.vmdl"));
        assert_eq!((root.at("new").at("speed").number(), root.at("b").has("speed"), root.at("b").at("model").text()), (Some(3.0), false, "b.vmdl"));
        // Objects, lists, and what the header says of them.
        assert_eq!((u16_at(&out, 44), u16_at(&out, 46), u32_at(&out, 112), u32_at(&out, 116)), (Ok(4), Ok(3), Ok(3), Ok(6)));
        assert!(doc.take(&["a", "none"], &other, None).is_err() && doc.take(&["none", "speed"], &other, None).is_err() && doc.take(&[], &other, None).is_err());
        assert!(doc.remove(&["b", "speed"]).is_err() && doc.remove(&["b", "model", "x"]).is_err());
        assert!(!doc.has_blobs() && Doc::read(&block()).unwrap().has_blobs());
    }

    #[test]
    fn lists_of_numbers_move_between_the_versions() {
        let list = |kind: u8, n: usize| Item { tag: vec![kind], what: What::List { sub: Some(vec![INT32]), items: vec![Item { tag: vec![INT32], what: What::Number(vec![7, 0, 0, 0]) }; n] } };
        let doc = |split: bool, item: Item| {
            let mut doc = Doc::read(&encode(&T::Obj(vec![("list", T::I(1))]))).unwrap();
            if !split {
                (doc.split, doc.header) = (false, doc.header[..72].to_vec());
                put_u32(&mut doc.header, 0, VERSION_4);
            }
            let What::Object(members) = &mut doc.root.what else { panic!() };
            members[0].1 = item;
            doc
        };
        for (from, kind) in [(false, TYPED_SHORT), (true, TYPED_ASIDE)] {
            for n in [4, 40] {
                let mut to = doc(!from, list(if from { TYPED_SHORT } else { TYPED_ASIDE }, 1));
                to.take(&["list"], &doc(from, list(kind, n)), None).unwrap();
                let bytes = to.to_bytes();
                assert_eq!(kv3::read(&bytes).unwrap().at("list").list().len(), n);
                assert_eq!(Doc::read(&bytes).unwrap().root, to.root);
                if !from {
                    // Many numbers count like any other list, a few do not.
                    assert_eq!((u32_at(&bytes, 112), u32_at(&bytes, 116)), if n > SHORT_ASIDE { (Ok(1), Ok(n as u32)) } else { (Ok(0), Ok(0)) });
                }
            }
        }
    }

    #[test]
    fn damaged_blocks_are_refused() {
        let bytes = block();
        assert!(Doc::read(&bytes[..100]).is_err() && Doc::read(b"no").is_err());
        for at in 0..bytes.len() {
            for value in [0u8, 0x7f, 0xff] {
                let mut bad = bytes.clone();
                bad[at] = value;
                if let Ok(doc) = Doc::read(&bad) {
                    let _ = doc.to_bytes();
                }
            }
        }
    }
}
