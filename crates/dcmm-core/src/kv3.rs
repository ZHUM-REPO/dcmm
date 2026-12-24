//! Binary KeyValues3 blocks (versions 4 and 5), the data format inside
//! compiled Source 2 resources such as models.
//!
//! A block keeps its values in separate lanes by size (1, 2, 4 and 8 bytes),
//! a table of strings, and a stream of type bytes that says how to read them.
//! Version 5 splits this into two buffers: the strings and an auxiliary set of
//! lanes in the first, the main lanes, object sizes and types in the second.
//! Both are usually compressed (LZ4, or Zstandard for large blocks).
//!
//! DCMM only needs to read values and to change a string without changing
//! its length: then every lane keeps its exact layout, and the block is
//! written again with only its compressed parts and their sizes changed.

use std::io::Read;

const SIGNATURE: u32 = 0x4B56_3300;
const TRAILER: u32 = 0xFFEE_DD00;
/// The frame size an LZ4 block declares (it matters for binary blobs).
const LZ4_FRAME: u16 = 16384;

/// A decoded value. Strings are kept as indexes into the block's string
/// table so that one can be changed in place; [`Block::string`] reads them.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Int(i64),
    UInt(u64),
    Float(f64),
    /// A 32-bit float stored in a lane, with where it is, so it can be
    /// changed in place ([`Block::set_f32`]).
    F32 { value: f32, at: Pos },
    /// Index into the string table; `None` for the empty string.
    Str(Option<usize>),
    /// Binary data, by its number in the block.
    Blob(usize),
    Array(Vec<Value>),
    Object(Vec<(String, Value)>),
}

impl Value {
    /// The member of an object with this name.
    pub fn get(&self, name: &str) -> Option<&Value> {
        match self {
            Value::Object(members) => members.iter().rev().find(|(k, _)| k == name).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[Value]> {
        match self {
            Value::Array(items) => Some(items),
            _ => None,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Value::Float(f) => Some(*f),
            Value::F32 { value, .. } => Some(*value as f64),
            Value::Int(i) => Some(*i as f64),
            Value::UInt(u) => Some(*u as f64),
            _ => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Value::Int(i) => Some(*i),
            Value::UInt(u) => i64::try_from(*u).ok(),
            _ => None,
        }
    }
}

/// Where a value lies: buffer 1 or 2, and the byte offset in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pos {
    buffer: u8,
    offset: usize,
}

/// A block, decompressed, as it was read.
#[derive(Debug, Clone)]
pub struct Block {
    version: u8,
    /// Header bytes from the magic to the end of the version's fields.
    header: Vec<u8>,
    /// Version 4: the whole data. Version 5: strings and auxiliary lanes.
    buffer1: Vec<u8>,
    /// Version 5 only: the main lanes, object sizes and types.
    buffer2: Vec<u8>,
    /// Byte range of every string in `buffer1`.
    strings: Vec<(usize, usize)>,
    /// How many binary blobs follow the values. Only [`read`] accepts them.
    blobs: usize,
}

/// A value with its text beside it, for reading a block without changing it.
#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Null,
    Bool(bool),
    Int(i64),
    UInt(u64),
    Float(f64),
    Text(String),
    /// Binary data, by its number in the block ([`read_whole`] has its bytes).
    Blob(usize),
    List(Vec<Node>),
    Object(Vec<(String, Node)>),
}

static NOTHING: Node = Node::Null;

impl Node {
    fn from(block: &Block, value: &Value) -> Node {
        match value {
            Value::Null => Node::Null,
            Value::Bool(b) => Node::Bool(*b),
            Value::Int(i) => Node::Int(*i),
            Value::UInt(u) => Node::UInt(*u),
            Value::Float(f) => Node::Float(*f),
            Value::F32 { value, .. } => Node::Float(f64::from(*value)),
            Value::Str(_) => Node::Text(block.text(value).unwrap_or_default().to_string()),
            Value::Blob(number) => Node::Blob(*number),
            Value::Array(items) => Node::List(items.iter().map(|v| Node::from(block, v)).collect()),
            Value::Object(members) => Node::Object(members.iter().map(|(k, v)| (k.clone(), Node::from(block, v))).collect()),
        }
    }

    /// The member with this name; nothing (`Null`) when there is none.
    pub fn at(&self, name: &str) -> &Node {
        match self {
            Node::Object(members) => members.iter().rev().find(|(k, _)| k == name).map_or(&NOTHING, |(_, v)| v),
            _ => &NOTHING,
        }
    }

    pub fn has(&self, name: &str) -> bool {
        matches!(self, Node::Object(members) if members.iter().any(|(k, _)| k == name))
    }

    /// The items of a list, none for anything else.
    pub fn list(&self) -> &[Node] {
        match self {
            Node::List(items) => items,
            _ => &[],
        }
    }

    pub fn text(&self) -> &str {
        match self {
            Node::Text(text) => text,
            _ => "",
        }
    }

    pub fn number(&self) -> Option<f64> {
        match self {
            Node::Float(f) => Some(*f),
            Node::Int(i) => Some(*i as f64),
            Node::UInt(u) => Some(*u as f64),
            Node::Bool(b) => Some(f64::from(u8::from(*b))),
            _ => None,
        }
    }

    /// A whole number that can be a count, an index or a mask.
    pub fn whole(&self) -> Option<u64> {
        match self {
            Node::Int(i) => u64::try_from(*i).ok(),
            Node::UInt(u) => Some(*u),
            Node::Bool(b) => Some(u64::from(*b)),
            _ => None,
        }
    }
}

/// Reads a block's values, for looking only: blocks with binary blobs are
/// accepted (the blobs themselves are passed over).
pub fn read(bytes: &[u8]) -> Result<Node, String> {
    let (block, root) = Block::open(bytes, true)?;
    Ok(Node::from(&block, &root))
}

/// Reads a block's values together with its binary blobs.
pub fn read_whole(bytes: &[u8]) -> Result<(Node, Vec<Vec<u8>>), String> {
    let (block, root) = Block::open(bytes, true)?;
    Ok((Node::from(&block, &root), block.read_blobs(bytes)?))
}

pub(crate) fn u32_at(b: &[u8], at: usize) -> Result<u32, String> {
    b.get(at..at + 4)
        .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
        .ok_or_else(|| "the block ends inside its header".to_string())
}

pub(crate) fn u16_at(b: &[u8], at: usize) -> Result<u16, String> {
    b.get(at..at + 2)
        .map(|s| u16::from_le_bytes([s[0], s[1]]))
        .ok_or_else(|| "the block ends inside its header".to_string())
}

pub(crate) fn put_u32(b: &mut [u8], at: usize, v: u32) {
    b[at..at + 4].copy_from_slice(&v.to_le_bytes());
}

pub(crate) fn put_u16(b: &mut [u8], at: usize, v: u16) {
    b[at..at + 2].copy_from_slice(&v.to_le_bytes());
}

fn align(offset: usize, to: usize) -> usize {
    offset.div_ceil(to) * to
}

/// Lists in lists: real files go about ten deep.
pub(crate) const MAX_DEPTH: usize = 100;

/// The largest block (or picture) unpacked in one go.
const MAX_UNPACKED: usize = 1024 * 1024 * 1024;

/// Values of one size, read front to back.
#[derive(Clone, Copy, Default)]
pub(crate) struct Lane<'a> {
    pub(crate) data: &'a [u8],
}

impl<'a> Lane<'a> {
    pub(crate) fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        if self.data.len() < n {
            return Err("a value lies outside its lane".into());
        }
        let (head, rest) = self.data.split_at(n);
        self.data = rest;
        Ok(head)
    }
    pub(crate) fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }
    pub(crate) fn i32(&mut self) -> Result<i32, String> {
        let b = self.take(4)?;
        Ok(i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Lanes<'a> {
    pub(crate) b1: Lane<'a>,
    pub(crate) b2: Lane<'a>,
    pub(crate) b4: Lane<'a>,
    pub(crate) b8: Lane<'a>,
}

/// Cuts a buffer into its four lanes from `offset`; returns where they end.
pub(crate) fn lanes(buf: &[u8], mut offset: usize, counts: [usize; 4], version: u8) -> Result<(Lanes<'_>, usize), String> {
    let slice = |start: usize, len: usize| -> Result<Lane<'_>, String> {
        buf.get(start..start + len)
            .map(|data| Lane { data })
            .ok_or_else(|| "a lane lies outside the buffer".to_string())
    };
    let b1 = slice(offset, counts[0])?;
    offset += counts[0];
    if counts[1] > 0 {
        offset = align(offset, 2);
    }
    let b2 = slice(offset, counts[1] * 2)?;
    offset += counts[1] * 2;
    if counts[2] > 0 {
        offset = align(offset, 4);
    }
    let b4 = slice(offset, counts[2] * 4)?;
    offset += counts[2] * 4;
    // Before version 5 the 8-byte lane is aligned even when it is empty.
    if counts[3] > 0 || version < 5 {
        offset = align(offset, 8);
    }
    let b8 = slice(offset, counts[3] * 8)?;
    offset += counts[3] * 8;
    Ok((Lanes { b1, b2, b4, b8 }, offset))
}

pub(crate) fn decompress(method: u32, input: &[u8], size: usize) -> Result<Vec<u8>, String> {
    // The size stands in the file and may be wrong; nothing real is this large.
    if size > MAX_UNPACKED || (method == 1 && size / 256 > input.len()) {
        return Err(format!("{size} bytes are too many for this block"));
    }
    match method {
        0 => {
            if input.len() < size {
                return Err("the block is shorter than it says".into());
            }
            Ok(input[..size].to_vec())
        }
        1 => {
            let out = lz4_flex::block::decompress(input, size).map_err(|e| format!("LZ4: {e}"))?;
            if out.len() != size {
                return Err(format!("LZ4 gave {} bytes, {size} expected", out.len()));
            }
            Ok(out)
        }
        2 => {
            let mut decoder = ruzstd::decoding::StreamingDecoder::new(input).map_err(|e| format!("Zstandard: {e}"))?;
            let mut out = Vec::with_capacity(size.min(16 * 1024 * 1024));
            (&mut decoder).take(size as u64 + 1).read_to_end(&mut out).map_err(|e| format!("Zstandard: {e}"))?;
            if out.len() != size {
                return Err(format!("Zstandard gave {} bytes, {size} expected", out.len()));
            }
            Ok(out)
        }
        other => Err(format!("compression method {other} is not supported")),
    }
}

/// Unpacks Zstandard data of at most `most` bytes.
pub(crate) fn unzstd(input: &[u8], most: usize) -> Result<Vec<u8>, String> {
    let decoder = ruzstd::decoding::StreamingDecoder::new(input).map_err(|e| format!("Zstandard: {e}"))?;
    let mut out = Vec::new();
    decoder.take(most as u64 + 1).read_to_end(&mut out).map_err(|e| format!("Zstandard: {e}"))?;
    if out.len() > most {
        return Err("Zstandard gave more bytes than expected".into());
    }
    Ok(out)
}

/// Strings: zero-terminated, one after another, from the start of `lane`.
pub(crate) fn string_ranges(buf: &[u8], start: usize, count: usize) -> Result<(Vec<(usize, usize)>, usize), String> {
    // Every string takes a byte at least; a damaged count must not fill the memory.
    if count > buf.len().saturating_sub(start) {
        return Err("more strings than there is room for".into());
    }
    let mut ranges = Vec::with_capacity(count);
    let mut at = start;
    for _ in 0..count {
        let end = buf[at..]
            .iter()
            .position(|&b| b == 0)
            .map(|p| at + p)
            .ok_or("a string has no end")?;
        ranges.push((at, end));
        at = end + 1;
    }
    Ok((ranges, at))
}

impl Block {
    /// Reads a block and decodes its values. Versions 4 and 5, without
    /// binary blobs (which DCMM has no use for and would have to keep as
    /// they are when it writes the block); anything else is an error saying
    /// why. [`read`] is for looking only and takes blobs too.
    pub fn decode(bytes: &[u8]) -> Result<(Block, Value), String> {
        Block::open(bytes, false)
    }

    fn open(bytes: &[u8], with_blobs: bool) -> Result<(Block, Value), String> {
        let magic = u32_at(bytes, 0)?;
        if magic & 0xFFFF_FF00 != SIGNATURE {
            return Err("not a binary KV3 block".into());
        }
        let version = (magic & 0xFF) as u8;
        if !(4..=5).contains(&version) {
            return Err(format!("KV3 version {version} is not supported"));
        }
        let header_len = if version == 5 { 120 } else { 72 };
        if bytes.len() < header_len {
            return Err("the block ends inside its header".into());
        }
        let compression = u32_at(bytes, 20)?;
        if u16_at(bytes, 24)? != 0 {
            return Err("a compression dictionary is not supported".into());
        }
        let count1 = u32_at(bytes, 28)? as usize;
        let count4 = u32_at(bytes, 32)? as usize;
        let count8 = u32_at(bytes, 36)? as usize;
        let count_types = u32_at(bytes, 40)? as usize;
        let size_total = u32_at(bytes, 48)? as usize;
        let size_compressed_total = u32_at(bytes, 52)? as usize;
        let blobs = u32_at(bytes, 56)? as usize;
        if !with_blobs && (blobs != 0 || u32_at(bytes, 60)? != 0) {
            return Err("blocks with binary blobs are not supported".into());
        }
        let count2 = u32_at(bytes, 64)? as usize;

        let mut at = header_len;
        let mut take = |compressed: usize, size: usize| -> Result<Vec<u8>, String> {
            // A block that is not packed says 0 there.
            let compressed = if compression == 0 { size } else { compressed };
            let input = bytes.get(at..at + compressed).ok_or("the block is shorter than it says")?;
            at += compressed;
            decompress(compression, input, size)
        };
        let block = if version == 5 {
            let size1 = u32_at(bytes, 72)? as usize;
            let compressed1 = u32_at(bytes, 76)? as usize;
            let size2 = u32_at(bytes, 80)? as usize;
            let compressed2 = u32_at(bytes, 84)? as usize;
            let buffer1 = take(compressed1, size1)?;
            let buffer2 = take(compressed2, size2)?;
            let (_, end) = lanes(&buffer1, 0, [count1, count2, count4, count8], 5)?;
            if end != buffer1.len() {
                return Err("the first buffer has bytes left over".into());
            }
            let string_count = u32_at(&buffer1, align(align(count1, 2) + count2 * 2, 4))? as usize;
            let (strings, _) = string_ranges(&buffer1, 0, string_count)?;
            Block { version, header: bytes[..header_len].to_vec(), buffer1, buffer2, strings, blobs }
        } else {
            let buffer1 = take(size_compressed_total, size_total)?;
            let (_, end) = lanes(&buffer1, 0, [count1, count2, count4, count8], 4)?;
            let string_count = u32_at(&buffer1, align(align(count1, 2) + count2 * 2, 4))? as usize;
            let (strings, _) = string_ranges(&buffer1, end, string_count)?;
            let _ = count_types;
            Block { version, header: bytes[..header_len].to_vec(), buffer1, buffer2: Vec::new(), strings, blobs }
        };
        let root = block.values()?;
        Ok((block, root))
    }

    pub fn version(&self) -> u8 {
        self.version
    }

    /// A string of the table.
    pub fn string(&self, index: usize) -> Option<&str> {
        let (start, end) = *self.strings.get(index)?;
        std::str::from_utf8(&self.buffer1[start..end]).ok()
    }

    /// Text of a string value (empty for the empty string).
    pub fn text<'a>(&'a self, value: &Value) -> Option<&'a str> {
        match value {
            Value::Str(Some(i)) => self.string(*i),
            Value::Str(None) => Some(""),
            _ => None,
        }
    }

    /// Changes a string of the table. The new text must have exactly the
    /// same length in bytes, so that nothing else in the block moves.
    pub fn replace_string(&mut self, index: usize, text: &str) -> Result<(), String> {
        let (start, end) = *self.strings.get(index).ok_or("no such string")?;
        if text.len() != end - start {
            return Err(format!("the new text is {} bytes, the old one {}", text.len(), end - start));
        }
        if text.as_bytes().contains(&0) {
            return Err("a string cannot hold a zero byte".into());
        }
        self.buffer1[start..end].copy_from_slice(text.as_bytes());
        Ok(())
    }

    fn bases(&self) -> [(usize, usize); 2] {
        [
            (self.buffer1.as_ptr() as usize, self.buffer1.len()),
            (self.buffer2.as_ptr() as usize, self.buffer2.len()),
        ]
    }

    /// Changes a 32-bit float where it lies; nothing else moves.
    pub fn set_f32(&mut self, at: Pos, value: f32) -> Result<(), String> {
        let buffer = if at.buffer == 1 { &mut self.buffer1 } else { &mut self.buffer2 };
        let slot = buffer.get_mut(at.offset..at.offset + 4).ok_or("no such value")?;
        slot.copy_from_slice(&value.to_le_bytes());
        Ok(())
    }

    /// Decodes the values again (after changes).
    pub fn decode_again(&self) -> Result<Value, String> {
        self.values()
    }

    /// The block's bytes, compressed with LZ4 like almost all of the game's
    /// own, however it was compressed before.
    pub fn to_bytes(&self) -> Vec<u8> {
        let pack = lz4_flex::block::compress;
        let mut header = self.header.clone();
        put_u32(&mut header, 20, 1);
        put_u16(&mut header, 26, LZ4_FRAME);
        let mut out;
        if self.version == 5 {
            let one = pack(&self.buffer1);
            let two = pack(&self.buffer2);
            put_u32(&mut header, 52, (one.len() + two.len()) as u32);
            put_u32(&mut header, 76, one.len() as u32);
            put_u32(&mut header, 84, two.len() as u32);
            out = header;
            out.extend_from_slice(&one);
            out.extend_from_slice(&two);
        } else {
            let one = pack(&self.buffer1);
            put_u32(&mut header, 52, one.len() as u32);
            out = header;
            out.extend_from_slice(&one);
        }
        out
    }

    /// What follows the types: how long each blob is, the end mark, and for
    /// LZ4 how long each packed piece of the blobs is.
    fn behind_types(&self) -> Result<&[u8], String> {
        let number = |at: usize| u32_at(&self.header, at).map(|v| v as usize);
        let (buffer, end) = if self.version == 5 {
            let (_, end) = lanes(&self.buffer2, number(108)? * 4, [number(88)?, number(92)?, number(96)?, number(100)?], 5)?;
            (&self.buffer2, end + number(40)?)
        } else {
            let (_, end) = lanes(&self.buffer1, 0, [number(28)?, number(64)?, number(32)?, number(36)?], 4)?;
            // The strings count as types there.
            let strings_end = self.strings.last().map_or(end, |&(_, e)| e + 1);
            (&self.buffer1, strings_end + number(40)?.saturating_sub(strings_end - end))
        };
        buffer.get(end..).ok_or_else(|| "the types lie outside the buffer".to_string())
    }

    fn end_mark(&self) -> Result<u32, String> {
        u32_at(self.behind_types()?, self.blobs * 4)
    }

    /// The binary blobs of the block, which `bytes` is, in their order.
    fn read_blobs(&self, bytes: &[u8]) -> Result<Vec<Vec<u8>>, String> {
        if self.blobs == 0 {
            return Ok(Vec::new());
        }
        let number = |at: usize| u32_at(&self.header, at).map(|v| v as usize);
        let table = self.behind_types()?;
        let lengths = (0..self.blobs).map(|i| Ok(u32_at(table, i * 4)? as usize)).collect::<Result<Vec<usize>, String>>()?;
        let total = lengths.iter().try_fold(0usize, |sum, l| sum.checked_add(*l)).filter(|t| *t <= MAX_UNPACKED).ok_or("the binary blobs are too large")?;
        // They follow the buffers.
        let compression = number(20)?;
        let packed = match (self.version, compression) {
            (5, 0) => number(72)? + number(80)?,
            (5, _) => number(76)? + number(84)?,
            (_, 0) => number(48)?,
            _ => number(52)?,
        };
        let mut input = bytes.get(self.header.len() + packed..).ok_or("the binary blobs are missing")?;
        let all = match compression {
            0 => input.get(..total).ok_or("the binary blobs are shorter than the block says")?.to_vec(),
            1 => {
                // Pieces of at most a frame each, which may refer to all that came before them.
                let mut sizes = Lane { data: table.get(self.blobs * 4 + 4..).unwrap_or_default() };
                let mut all = vec![0u8; total];
                let mut done = 0;
                for length in &lengths {
                    let end = done + length;
                    while done < end {
                        let size = u16_at(sizes.take(2)?, 0)? as usize;
                        let (piece, rest) = input.split_at_checked(size).ok_or("the binary blobs are shorter than the block says")?;
                        input = rest;
                        let (before, now) = all.split_at_mut(done);
                        let before = &before[done.saturating_sub(65536)..];
                        let now = &mut now[..(end - done).min(LZ4_FRAME as usize)];
                        let wanted = now.len();
                        let got = lz4_flex::block::decompress_into_with_dict(piece, now, before).map_err(|e| format!("LZ4: {e}"))?;
                        if got != wanted {
                            return Err(format!("LZ4 gave {got} bytes of a blob, {wanted} expected"));
                        }
                        done += got;
                    }
                }
                all
            }
            // Before version 5 they are packed in another way.
            method if self.version == 5 => decompress(method as u32, input, total)?,
            method => return Err(format!("binary blobs with compression method {method} are not supported")),
        };
        let mut rest = &all[..];
        Ok(lengths
            .iter()
            .map(|l| {
                let (one, others) = rest.split_at(*l);
                rest = others;
                one.to_vec()
            })
            .collect())
    }

    /// Decodes the values from the buffers as they are now.
    fn values(&self) -> Result<Value, String> {
        let h = &self.header;
        let count1 = u32_at(h, 28)? as usize;
        let count4 = u32_at(h, 32)? as usize;
        let count8 = u32_at(h, 36)? as usize;
        let count_types = u32_at(h, 40)? as usize;
        let count2 = u32_at(h, 64)? as usize;
        let strings: Vec<&str> = (0..self.strings.len()).map(|i| self.string(i).unwrap_or("")).collect();

        let mut reader = if self.version == 5 {
            let (mut aux, _) = lanes(&self.buffer1, 0, [count1, count2, count4, count8], 5)?;
            // The strings open the first lane, their count the 4-byte lane.
            let strings_end = self.strings.last().map_or(0, |&(_, end)| end + 1);
            aux.b1.take(strings_end)?;
            aux.b4.take(4)?;
            let objects2 = u32_at(h, 108)? as usize;
            let counts2 = [
                u32_at(h, 88)? as usize,
                u32_at(h, 92)? as usize,
                u32_at(h, 96)? as usize,
                u32_at(h, 100)? as usize,
            ];
            let object_sizes = Lane {
                data: self.buffer2.get(..objects2 * 4).ok_or("object sizes lie outside the buffer")?,
            };
            let (main, end) = lanes(&self.buffer2, objects2 * 4, counts2, 5)?;
            let types = Lane {
                data: self.buffer2.get(end..end + count_types).ok_or("the types lie outside the buffer")?,
            };
            if self.end_mark()? != TRAILER {
                return Err("the types are not followed by the end mark".into());
            }
            Reader { version: 5, blobs: self.blobs, seen: 0, depth: 0, buffers: self.bases(), strings: &strings, types, object_sizes, main, aux }
        } else {
            let (mut main, end) = lanes(&self.buffer1, 0, [count1, count2, count4, count8], 4)?;
            main.b4.take(4)?;
            let strings_end = self.strings.last().map_or(end, |&(_, e)| e + 1);
            let strings_len = strings_end - end;
            let types_len = count_types.saturating_sub(strings_len);
            let types = Lane {
                data: self.buffer1.get(strings_end..strings_end + types_len).ok_or("the types lie outside the buffer")?,
            };
            if self.end_mark()? != TRAILER {
                return Err("the types are not followed by the end mark".into());
            }
            Reader { version: 4, blobs: self.blobs, seen: 0, depth: 0, buffers: self.bases(), strings: &strings, types, object_sizes: Lane::default(), main, aux: main }
        };
        let (kind, _) = reader.kind()?;
        let root = reader.value(kind, Which::Main)?;
        // Every byte read and none missing: the layout was understood.
        let lanes_left = |l: &Lanes| l.b1.data.len() + l.b2.data.len() + l.b4.data.len() + l.b8.data.len();
        let left = reader.types.data.len()
            + reader.object_sizes.data.len()
            + lanes_left(&reader.main)
            + if self.version >= 5 { lanes_left(&reader.aux) } else { 0 };
        if left != 0 {
            return Err(format!("{left} byte(s) of values were not read"));
        }
        Ok(root)
    }
}

/// Which lanes a number is read from.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Which {
    Main,
    Aux,
}

struct Reader<'a> {
    version: u8,
    /// How many binary blobs there are, and how many were come across.
    blobs: usize,
    seen: usize,
    /// How many lists and objects the value being read is inside of.
    depth: usize,
    /// Address and length of each buffer, to say where a value was read.
    buffers: [(usize, usize); 2],
    strings: &'a [&'a str],
    types: Lane<'a>,
    object_sizes: Lane<'a>,
    main: Lanes<'a>,
    /// Version 5: the auxiliary lanes. Version 4 has one set, `main`.
    aux: Lanes<'a>,
}

impl<'a> Reader<'a> {
    fn kind(&mut self) -> Result<(u8, Option<u8>), String> {
        let byte = self.types.u8()?;
        let mut flag = None;
        if byte & 0x80 != 0 {
            flag = Some(self.types.u8()?);
        }
        if byte & 0x40 != 0 {
            self.types.u8()?;
        }
        Ok((byte & 0x3F, flag))
    }

    fn pos(&self, bytes: &[u8]) -> Result<Pos, String> {
        let address = bytes.as_ptr() as usize;
        for (i, (base, len)) in self.buffers.iter().enumerate() {
            if address >= *base && address + bytes.len() <= base + len {
                return Ok(Pos { buffer: i as u8 + 1, offset: address - base });
            }
        }
        Err("a value lies outside the buffers".into())
    }

    fn lanes(&mut self, which: Which) -> &mut Lanes<'a> {
        if which == Which::Aux && self.version >= 5 {
            &mut self.aux
        } else {
            &mut self.main
        }
    }

    fn string_index(&mut self) -> Result<Option<usize>, String> {
        let id = self.main.b4.i32()?;
        Ok(usize::try_from(id).ok().filter(|i| *i < self.strings.len()))
    }

    /// One value of `kind`. Numbers come from `which` lanes (the auxiliary
    /// ones for elements of an auxiliary typed array); strings, sizes and
    /// nested values always come from the main lanes.
    fn value(&mut self, kind: u8, which: Which) -> Result<Value, String> {
        if self.depth > MAX_DEPTH {
            return Err("the values are nested too deeply".into());
        }
        self.depth += 1;
        let value = self.one(kind, which);
        self.depth -= 1;
        value
    }

    fn one(&mut self, kind: u8, which: Which) -> Result<Value, String> {
        let f4 = |b: &[u8]| f32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f64;
        Ok(match kind {
            1 => Value::Null,
            13 => Value::Bool(true),
            14 => Value::Bool(false),
            15 => Value::Int(0),
            16 => Value::Int(1),
            17 => Value::Float(0.0),
            18 => Value::Float(1.0),
            26 => Value::UInt(0),
            27 => Value::UInt(1),
            2 => Value::Bool(self.lanes(which).b1.u8()? != 0),
            22 => Value::Int(self.lanes(which).b1.u8()? as i8 as i64),
            23 => Value::UInt(self.lanes(which).b1.u8()? as u64),
            20 => {
                let b = self.lanes(which).b2.take(2)?;
                Value::Int(i16::from_le_bytes([b[0], b[1]]) as i64)
            }
            21 => {
                let b = self.lanes(which).b2.take(2)?;
                Value::UInt(u16::from_le_bytes([b[0], b[1]]) as u64)
            }
            11 => Value::Int(self.lanes(which).b4.i32()? as i64),
            12 => {
                let b = self.lanes(which).b4.take(4)?;
                Value::UInt(u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as u64)
            }
            19 => {
                let b = self.lanes(which).b4.take(4)?;
                Value::F32 { value: f4(b) as f32, at: self.pos(b)? }
            }
            3..=5 => {
                let b = self.lanes(which).b8.take(8)?;
                let raw = [b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]];
                match kind {
                    3 => Value::Int(i64::from_le_bytes(raw)),
                    4 => Value::UInt(u64::from_le_bytes(raw)),
                    _ => Value::Float(f64::from_le_bytes(raw)),
                }
            }
            6 => Value::Str(self.string_index()?),
            7 => {
                if self.seen == self.blobs {
                    return Err("a binary blob is missing".into());
                }
                self.seen += 1;
                Value::Blob(self.seen - 1)
            }
            8 => {
                let len = self.main.b4.i32()?;
                let mut items = Vec::with_capacity(len.clamp(0, 1 << 16) as usize);
                for _ in 0..len {
                    let (k, _) = self.kind()?;
                    items.push(self.value(k, Which::Main)?);
                }
                Value::Array(items)
            }
            10 | 24 | 25 => {
                let len = if kind == 10 { self.main.b4.i32()? as i64 } else { self.main.b1.u8()? as i64 };
                let (sub, _) = self.kind()?;
                let lanes = if kind == 25 { Which::Aux } else { Which::Main };
                let mut items = Vec::with_capacity(len.clamp(0, 1 << 16) as usize);
                for _ in 0..len {
                    items.push(self.value(sub, lanes)?);
                }
                Value::Array(items)
            }
            9 => {
                let len = if self.version >= 5 { self.object_sizes.i32()? } else { self.main.b4.i32()? };
                let mut members = Vec::with_capacity(len.clamp(0, 1 << 16) as usize);
                for _ in 0..len {
                    let (k, _) = self.kind()?;
                    let name = self.string_index()?.and_then(|i| self.strings.get(i)).map_or_else(String::new, |s| s.to_string());
                    members.push((name, self.value(k, Which::Main)?));
                }
                Value::Object(members)
            }
            other => return Err(format!("unknown KV3 value type {other}")),
        })
    }
}

/// Writes small blocks for tests: version 5, uncompressed, laid out as the
/// game's compiler lays them out.
#[cfg(test)]
pub(crate) mod testing {
    pub enum T<'a> {
        Obj(Vec<(&'a str, T<'a>)>),
        List(Vec<T<'a>>),
        S(&'a str),
        I(i32),
        F(f32),
        /// Binary data.
        Blob(&'a [u8]),
    }

    impl T<'_> {
        fn kind(&self) -> u8 {
            match self {
                T::S(_) => 6,
                T::Blob(_) => 7,
                T::List(_) => 8,
                T::Obj(_) => 9,
                T::I(_) => 11,
                T::F(_) => 19,
            }
        }
    }

    pub fn encode(root: &T) -> Vec<u8> {
        fn walk<'a>(t: &T<'a>, strings: &mut Vec<&'a str>, sizes: &mut Vec<i32>, b4: &mut Vec<i32>, types: &mut Vec<u8>, blobs: &mut Vec<&'a [u8]>) {
            let index = |s: &'a str, strings: &mut Vec<&'a str>| -> i32 {
                let i = strings.iter().position(|x| *x == s).unwrap_or_else(|| {
                    strings.push(s);
                    strings.len() - 1
                });
                i as i32
            };
            match t {
                T::S(text) => {
                    let i = index(text, strings);
                    b4.push(i);
                }
                T::I(number) => b4.push(*number),
                T::F(number) => b4.push(number.to_bits() as i32),
                T::Blob(bytes) => blobs.push(bytes),
                T::List(items) => {
                    b4.push(items.len() as i32);
                    for item in items {
                        types.push(item.kind());
                        walk(item, strings, sizes, b4, types, blobs);
                    }
                }
                T::Obj(members) => {
                    sizes.push(members.len() as i32);
                    for (name, value) in members {
                        types.push(value.kind());
                        let i = index(name, strings);
                        b4.push(i);
                        walk(value, strings, sizes, b4, types, blobs);
                    }
                }
            }
        }
        /// The number of lists, and of their entries (an empty one counts as one).
        fn lists(t: &T<'_>) -> (u32, u32) {
            let add = |a: (u32, u32), b: (u32, u32)| (a.0 + b.0, a.1 + b.1);
            match t {
                T::List(items) => items.iter().map(lists).fold((1, items.len().max(1) as u32), add),
                T::Obj(members) => members.iter().map(|m| lists(&m.1)).fold((0, 0), add),
                _ => (0, 0),
            }
        }
        let (mut strings, mut sizes, mut b4, mut types, mut blobs) = (Vec::new(), Vec::new(), Vec::new(), vec![9u8], Vec::new());
        walk(root, &mut strings, &mut sizes, &mut b4, &mut types, &mut blobs);
        let (lists, entries) = lists(root);
        let mut buffer1: Vec<u8> = Vec::new();
        for s in &strings {
            buffer1.extend_from_slice(s.as_bytes());
            buffer1.push(0);
        }
        let count1 = buffer1.len();
        while !buffer1.len().is_multiple_of(4) {
            buffer1.push(0);
        }
        buffer1.extend_from_slice(&(strings.len() as u32).to_le_bytes());
        let mut buffer2: Vec<u8> = sizes.iter().flat_map(|v| v.to_le_bytes()).collect();
        buffer2.extend(b4.iter().flat_map(|v| v.to_le_bytes()));
        buffer2.extend_from_slice(&types);
        buffer2.extend(blobs.iter().flat_map(|v| (v.len() as u32).to_le_bytes()));
        buffer2.extend_from_slice(&0xFFEE_DD00u32.to_le_bytes());
        let fields: [(usize, u32); 23] = [
            (112, lists),
            (116, entries),
            (56, blobs.len() as u32),
            (60, blobs.iter().map(|b| b.len() as u32).sum()),
            (0, 0x4B56_3305),
            (28, count1 as u32),
            (32, 1),
            (40, types.len() as u32),
            (44, sizes.len() as u32 | lists << 16),
            (48, (buffer1.len() + buffer2.len()) as u32),
            (52, (buffer1.len() + buffer2.len()) as u32),
            (72, buffer1.len() as u32),
            (76, buffer1.len() as u32),
            (80, buffer2.len() as u32),
            (84, buffer2.len() as u32),
            (96, b4.len() as u32),
            (104, (types.len()) as u32),
            (108, sizes.len() as u32),
            (20, 0),
            (36, 0),
            (64, 0),
            (88, 0),
            (100, 0),
        ];
        let mut out = vec![0u8; 120];
        for (at, v) in fields {
            out[at..at + 4].copy_from_slice(&v.to_le_bytes());
        }
        out.extend_from_slice(&buffer1);
        out.extend_from_slice(&buffer2);
        out.extend(blobs.concat());
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_reads_and_a_string_changes_in_place() {
        use testing::T;
        let bytes = testing::encode(&T::Obj(vec![
            ("m_name", T::S("haze")),
            ("m_modelInfo", T::Obj(vec![("m_keyValueText", T::S("{ a = 1 }"))])),
        ]));
        let (mut block, root) = Block::decode(&bytes).unwrap();
        assert_eq!(block.text(root.get("m_name").unwrap()), Some("haze"));
        let text = root.get("m_modelInfo").and_then(|m| m.get("m_keyValueText")).unwrap().clone();
        let Value::Str(Some(i)) = text else { panic!("{text:?}") };
        assert!(block.replace_string(i, "{ b = 22 }").is_err(), "a different length is refused");
        block.replace_string(i, "{ b = 2 }").unwrap();
        let (again, root) = Block::decode(&block.to_bytes()).unwrap();
        assert_eq!(again.text(root.get("m_modelInfo").unwrap().get("m_keyValueText").unwrap()), Some("{ b = 2 }"));
        // A truncated block is refused, not misread.
        assert!(Block::decode(&bytes[..bytes.len() - 6]).is_err());
    }

    /// The same block packed with LZ4, its blobs in pieces of a frame that
    /// refer to those before them.
    fn packed(plain: &[u8], blobs: &[&[u8]]) -> Vec<u8> {
        let number = |at: usize| u32_at(plain, at).unwrap() as usize;
        let (size1, size2) = (number(72), number(80));
        let mut second = plain[120 + size1..120 + size1 + size2].to_vec();
        let all = blobs.concat();
        let (mut done, mut pieces) = (0, Vec::new());
        for blob in blobs {
            for piece in blob.chunks(LZ4_FRAME as usize) {
                let packed = lz4_flex::block::compress_with_dict(piece, &all[done.max(65536) - 65536..done]);
                second.extend((packed.len() as u16).to_le_bytes());
                pieces.extend(packed);
                done += piece.len();
            }
        }
        let (one, two) = (lz4_flex::block::compress(&plain[120..120 + size1]), lz4_flex::block::compress(&second));
        let mut out = plain[..120].to_vec();
        for (at, v) in [(20, 1), (52, one.len() + two.len()), (76, one.len()), (80, second.len()), (84, two.len())] {
            put_u32(&mut out, at, v as u32);
        }
        [out, one, two, pieces].concat()
    }

    #[test]
    fn packed_blobs_are_put_together_again() {
        use testing::T;
        // Longer than a frame, and the second one is much like the first.
        let long: Vec<u8> = (0..40_000u32).map(|i| (i * i / 7 % 251) as u8).collect();
        let mut other = long.clone();
        other[20_000] ^= 1;
        let root = T::Obj(vec![("a", T::Blob(&long)), ("none", T::Blob(&[])), ("b", T::Blob(&other)), ("last", T::I(7))]);
        let plain = testing::encode(&root);
        let packed = packed(&plain, &[&long, &[], &other]);
        assert!(packed.len() < plain.len() / 2, "{} of {}", packed.len(), plain.len());
        for bytes in [&plain, &packed] {
            let (root, blobs) = read_whole(bytes).unwrap();
            assert_eq!((root.at("b"), root.at("last").whole(), blobs.len()), (&Node::Blob(2), Some(7), 3));
            assert!(blobs[0] == long && blobs[1].is_empty() && blobs[2] == other);
        }
        assert!(read_whole(&packed[..packed.len() - 9]).is_err());
    }

    #[test]
    fn a_block_with_blobs_can_be_read_but_not_changed() {
        use testing::T;
        let bytes = testing::encode(&T::Obj(vec![
            ("name", T::S("glow")),
            ("numbers", T::List(vec![T::I(-3), T::F(0.5), T::S("")])),
            ("formula", T::Blob(&[1, 2, 3, 4, 5])),
            ("inner", T::Obj(vec![("more", T::Blob(&[8, 9])), ("last", T::I(7))])),
        ]));
        assert!(Block::decode(&bytes).unwrap_err().contains("binary blobs"));
        let root = read(&bytes).unwrap();
        assert_eq!(root.at("name").text(), "glow");
        assert_eq!(root.at("numbers").list(), [Node::Int(-3), Node::Float(0.5), Node::Text(String::new())]);
        assert_eq!((root.at("formula"), root.at("inner").at("last").whole()), (&Node::Blob(0), Some(7)));
        let (same, blobs) = read_whole(&bytes).unwrap();
        assert_eq!((&same, same.at("inner").at("more"), &blobs), (&root, &Node::Blob(1), &vec![vec![1, 2, 3, 4, 5], vec![8, 9]]));
        assert!(read_whole(&bytes[..bytes.len() - 1]).unwrap_err().contains("shorter"));
        // What is not there is nothing, however deep one looks.
        assert_eq!((root.at("inner").at("no").at("such").number(), root.at("name").list().len(), root.has("formula"), root.has("x")), (None, 0, true, false));
        assert_eq!((Node::Int(-1).whole(), Node::Bool(true).whole(), Node::UInt(u64::MAX).whole()), (None, Some(1), Some(u64::MAX)));
        // One that is cut short is refused.
        assert!(read(&bytes[..bytes.len() - 12]).is_err());
    }

    #[test]
    fn other_data_is_refused_with_a_reason() {
        assert!(Block::decode(b"not kv3 at all, just some bytes").unwrap_err().contains("not a binary KV3 block"));
        let mut v3 = vec![0u8; 120];
        v3[..4].copy_from_slice(&0x4B56_3303u32.to_le_bytes());
        assert!(Block::decode(&v3).unwrap_err().contains("version 3"));
    }
}
