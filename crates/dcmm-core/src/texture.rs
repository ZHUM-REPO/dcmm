//! Reads the pictures on the game's models (`*.vtex_c`): a small header in
//! the resource's `DATA` block, then the picture in several sizes, the
//! smallest first, usually block compressed.

use crate::resource::Resource;

/// Nothing in the game is larger than 8192.
const MAX_SIDE: u32 = 16384;

/// Which numbers of a picture are kept, for each pixel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keep {
    /// Red, green, blue and opacity.
    Color,
    /// Red and green (a normal map).
    Two,
    /// One of the four, counted from 0 (a mask).
    One(usize),
}

impl Keep {
    pub fn channels(self) -> usize {
        match self {
            Keep::Color => 4,
            Keep::Two => 2,
            Keep::One(_) => 1,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    /// `channels` bytes for each pixel, row by row from the top.
    pub pixels: Vec<u8>,
    pub channels: usize,
}

impl Picture {
    fn half(&self) -> Picture {
        let (w, h) = ((self.width / 2).max(1), (self.height / 2).max(1));
        let (cw, ch) = (self.width as usize, self.channels);
        let mut pixels = Vec::with_capacity((w * h) as usize * ch);
        for y in 0..h as usize {
            for x in 0..w as usize {
                for c in 0..ch {
                    let at = |dx: usize, dy: usize| {
                        let (px, py) = ((2 * x + dx).min(cw - 1), (2 * y + dy).min(self.height as usize - 1));
                        u16::from(self.pixels[(py * cw + px) * ch + c])
                    };
                    pixels.push(((at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1) + 2) / 4) as u8);
                }
            }
        }
        Picture { width: w, height: h, pixels, channels: ch }
    }
}

/// How the pixels are stored: bytes for a pixel, or for a block of 4 x 4.
enum Layout {
    Pixels(usize),
    Blocks(usize),
}

fn layout(format: u8) -> Result<Layout, String> {
    Ok(match format {
        1 | 27 => Layout::Blocks(8),
        2 | 19 | 20 | 21 => Layout::Blocks(16),
        3 | 32 | 33 => Layout::Pixels(1),
        22 => Layout::Pixels(2),
        4 | 28 => Layout::Pixels(4),
        10 => Layout::Pixels(8),
        other => return Err(format!("texture format {other} is not supported")),
    })
}

/// The average color of a texture, as its compiler worked it out (linear light).
pub fn average(resource: &Resource) -> Option<[f32; 3]> {
    let data = &resource.block("DATA")?.data;
    let f = |at: usize| data.get(at..at + 4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).filter(|v| v.is_finite());
    Some([f(4)?, f(8)?, f(12)?])
}

/// Width and height of a texture file.
pub fn size(bytes: &[u8]) -> Option<(u32, u32)> {
    let resource = Resource::parse(bytes).ok()?;
    let data = &resource.block("DATA")?.data;
    let at = |i: usize| data.get(i..i + 2).map(|b| u32::from(u16::from_le_bytes([b[0], b[1]])));
    Some((at(20)?, at(22)?)).filter(|(w, h)| *w > 0 && *h > 0)
}

/// Reads a texture in the largest stored size of at most `max_side` pixels
/// in each direction.
pub fn read(bytes: &[u8], max_side: u32, keep: Keep) -> Result<Picture, String> {
    let resource = Resource::parse(bytes)?;
    read_from(bytes, &resource, max_side, keep)
}

pub fn read_from(bytes: &[u8], resource: &Resource, max_side: u32, keep: Keep) -> Result<Picture, String> {
    let stored = Stored::of(bytes, resource)?;
    let last = stored.levels.len() - 1;
    let wanted = (0..last).find(|l| stored.side(*l).0.max(stored.side(*l).1) <= max_side).unwrap_or(last);
    let (width, height) = stored.side(wanted);
    let mut picture = unpack(&stored.level(bytes, wanted)?, width, height, stored.format, keep)?;
    while picture.width.max(picture.height) > max_side && picture.width.max(picture.height) > 1 {
        picture = picture.half();
    }
    Ok(picture)
}

/// A texture's header, and where each of its sizes lies in the file.
pub(crate) struct Stored<'a> {
    pub head: &'a [u8],
    pub width: u32,
    pub height: u32,
    pub format: u8,
    /// What else the header holds, by its number.
    pub extras: Vec<(u32, &'a [u8])>,
    /// How the sizes are compressed once more, if they are.
    method: u32,
    /// The largest first: where it lies, and its length unpacked.
    pub levels: Vec<(std::ops::Range<usize>, usize)>,
}

/// The number of the extra that lists the lengths of compressed sizes.
pub(crate) const EXTRA_LENGTHS: u32 = 4;

impl<'a> Stored<'a> {
    pub fn of(bytes: &[u8], resource: &'a Resource) -> Result<Stored<'a>, String> {
        let short = || "the texture ends too early".to_string();
        let head = &resource.block("DATA").ok_or("the texture has no DATA block")?.data;
        let u16_at = |at: usize| head.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]])).ok_or_else(short);
        let u32_at = |at: usize| head.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).ok_or_else(short);
        if u16_at(0)? != 1 {
            return Err(format!("texture version {} is not supported", u16_at(0)?));
        }
        let (width, height) = (u32::from(u16_at(20)?), u32::from(u16_at(22)?));
        let depth = u32::from(u16_at(24)?).max(1);
        let (format, count) = (*head.get(26).ok_or_else(short)?, u32::from(*head.get(27).ok_or_else(short)?).clamp(1, 16));
        if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
            return Err(format!("{width} x {height} is no size for a texture"));
        }
        const SLICES: u16 = 0x08 | 0x20 | 0x10; // a volume, an array or a cube
        if depth > 1 && u16_at(2)? & SLICES != 0 {
            return Err("a texture with several layers is not supported".into());
        }
        let packing = layout(format)?;
        let size = |level: u32| {
            let (w, h) = ((width >> level).max(1) as usize, (height >> level).max(1) as usize);
            match packing {
                Layout::Pixels(n) => w * h * n,
                Layout::Blocks(n) => w.div_ceil(4) * h.div_ceil(4) * n,
            }
        };

        let mut extras = Vec::new();
        let list = 32 + u32_at(32)? as usize;
        for i in 0..u32_at(36)?.min(64) as usize {
            let entry = list + i * 12;
            let from = entry + 4 + u32_at(entry + 4)? as usize;
            let bytes = head.get(from..from.saturating_add(u32_at(entry + 8)? as usize)).ok_or_else(short)?;
            extras.push((u32_at(entry)?, bytes));
        }
        // The sizes can be compressed once more; then their lengths are listed.
        let (mut method, mut lengths) = (0, Vec::new());
        if let Some((_, list)) = extras.iter().find(|e| e.0 == EXTRA_LENGTHS) {
            let word = |at: usize| list.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).ok_or_else(short);
            method = word(0)?;
            let from = 4 + word(4)? as usize;
            for level in 0..word(8)?.min(16) as usize {
                lengths.push(word(from + level * 4)? as usize);
            }
        }

        // The pictures follow the resource, whose length is its first number;
        // the smallest comes first.
        let mut at = u32::from_le_bytes(bytes.get(..4).ok_or_else(short)?.try_into().map_err(|_| short())?) as usize;
        let mut levels = Vec::new();
        for level in (0..count).rev() {
            let whole = size(level);
            let long = lengths.get(level as usize).map_or(whole, |l| whole.min(*l));
            levels.push((at..at + long, whole));
            at += long;
        }
        levels.reverse();
        Ok(Stored { head, width, height, format, extras, method, levels })
    }

    pub fn side(&self, level: usize) -> (u32, u32) {
        ((self.width >> level).max(1), (self.height >> level).max(1))
    }

    /// One of the sizes, unpacked as far as the graphics card wants it.
    pub fn level<'b>(&self, bytes: &'b [u8], level: usize) -> Result<std::borrow::Cow<'b, [u8]>, String> {
        let (place, whole) = self.levels.get(level).ok_or("the texture has no such size")?;
        let raw = bytes.get(place.clone()).ok_or("the texture ends too early")?;
        if raw.len() == *whole {
            return Ok(raw.into());
        }
        Ok(crate::kv3::decompress(self.method, raw, *whole)?.into())
    }
}

fn half_float(v: u16) -> f32 {
    let sign = if v & 0x8000 != 0 { -1.0 } else { 1.0 };
    let (exponent, fraction) = (i32::from(v >> 10 & 0x1f), f32::from(v & 0x3ff));
    sign * match exponent {
        0 => fraction * 2f32.powi(-24),
        31 => 65504.0,
        e => (1.0 + fraction / 1024.0) * 2f32.powi(e - 15),
    }
}

/// A number of any brightness as a byte a screen shows.
fn to_screen(v: f32) -> u8 {
    let v = (v / (1.0 + v.max(0.0))).clamp(0.0, 1.0);
    (v.powf(1.0 / 2.2) * 255.0 + 0.5) as u8
}

pub(crate) fn unpack(raw: &[u8], width: u32, height: u32, format: u8, keep: Keep) -> Result<Picture, String> {
    let (w, h) = (width as usize, height as usize);
    let channels = keep.channels();
    let mut pixels = vec![0u8; w * h * channels];
    let mut put = |x: usize, y: usize, rgba: [u8; 4]| {
        if x < w && y < h {
            let at = (y * w + x) * channels;
            match keep {
                Keep::Color => pixels[at..at + 4].copy_from_slice(&rgba),
                Keep::Two => pixels[at..at + 2].copy_from_slice(&rgba[..2]),
                Keep::One(c) => pixels[at] = rgba[c.min(3)],
            }
        }
    };
    match layout(format)? {
        Layout::Pixels(n) => {
            for (i, p) in raw.chunks_exact(n).take(w * h).enumerate() {
                let rgba = match format {
                    4 => [p[0], p[1], p[2], p[3]],
                    28 => [p[2], p[1], p[0], p[3]],
                    22 => [p[0], p[0], p[0], p[1]],
                    32 => [255, 255, 255, p[0]],
                    10 => {
                        let f = |c: usize| half_float(u16::from_le_bytes([p[c * 2], p[c * 2 + 1]]));
                        [to_screen(f(0)), to_screen(f(1)), to_screen(f(2)), (f(3).clamp(0.0, 1.0) * 255.0) as u8]
                    }
                    _ => [p[0], p[0], p[0], 255],
                };
                put(i % w, i / w, rgba);
            }
        }
        Layout::Blocks(n) => {
            let across = w.div_ceil(4);
            let mut block = [0u8; 64];
            for (i, packed) in raw.chunks_exact(n).take(across * h.div_ceil(4)).enumerate() {
                let (bx, by) = (i % across * 4, i / across * 4);
                let mut few = [0u8; 32];
                let mut bright = [0f32; 48];
                match format {
                    1 => bcdec_rs::bc1(packed, &mut block, 16),
                    2 => bcdec_rs::bc3(packed, &mut block, 16),
                    20 => bcdec_rs::bc7(packed, &mut block, 16),
                    27 => bcdec_rs::bc4(packed, &mut few[..16], 4, false),
                    21 => bcdec_rs::bc5(packed, &mut few, 8, false),
                    _ => bcdec_rs::bc6h_float(packed, &mut bright, 12, false),
                }
                for p in 0..16 {
                    let rgba = match format {
                        27 => [few[p], few[p], few[p], 255],
                        21 => [few[p * 2], few[p * 2 + 1], 0, 255],
                        19 => [to_screen(bright[p * 3]), to_screen(bright[p * 3 + 1]), to_screen(bright[p * 3 + 2]), 255],
                        _ => [block[p * 4], block[p * 4 + 1], block[p * 4 + 2], block[p * 4 + 3]],
                    };
                    put(bx + p % 4, by + p / 4, rgba);
                }
            }
        }
    }
    Ok(Picture { width, height, pixels, channels })
}

#[cfg(test)]
pub(crate) mod testing {
    use crate::resource::{Resource, ResourceBlock};

    /// A texture file. `levels` are the pictures from the largest to the
    /// smallest; `packed` says that they are compressed once more with LZ4.
    pub fn file(width: u16, height: u16, format: u8, levels: &[Vec<u8>], packed: bool) -> Vec<u8> {
        let mut head = vec![0u8; 40];
        head[0] = 1;
        for (i, v) in [0.5f32, 0.25, 0.125, 0.0].iter().enumerate() {
            head[4 + i * 4..8 + i * 4].copy_from_slice(&v.to_le_bytes());
        }
        head[20..22].copy_from_slice(&width.to_le_bytes());
        head[22..24].copy_from_slice(&height.to_le_bytes());
        head[24] = 1;
        head[26] = format;
        head[27] = levels.len() as u8;
        head[32] = 8; // the list of extras follows
        let stored: Vec<Vec<u8>> = levels.iter().map(|l| if packed { lz4_flex::block::compress(l) } else { l.clone() }).collect();
        if packed {
            head[36] = 1;
            // One extra, number 4, right after its entry: method, where the lengths are, how many.
            for v in [4u32, 8, 12 + levels.len() as u32 * 4, 1, 8, levels.len() as u32] {
                head.extend_from_slice(&v.to_le_bytes());
            }
            for (l, s) in levels.iter().zip(&stored) {
                head.extend_from_slice(&(s.len().min(l.len()) as u32).to_le_bytes());
            }
        }
        let mut out = Resource { header_version: 12, type_version: 1, blocks: vec![ResourceBlock { kind: *b"DATA", data: head }] }.to_bytes();
        for (l, s) in levels.iter().zip(&stored).rev() {
            out.extend_from_slice(if packed && s.len() < l.len() { s } else { l });
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_largest_size_that_fits_is_read() {
        let level = |side: usize, v: u8| [v, v, v, 255].repeat(side * side);
        let levels = [level(8, 10), level(4, 20), level(2, 30), level(1, 40)];
        for packed in [false, true] {
            let bytes = testing::file(8, 8, 4, &levels, packed);
            for (most, side, value) in [(4096, 8, 10), (8, 8, 10), (7, 4, 20), (2, 2, 30), (1, 1, 40)] {
                let p = read(&bytes, most, Keep::Color).unwrap();
                assert_eq!((p.width, p.height, p.pixels[0], p.pixels.len()), (side, side, value, (side * side * 4) as usize), "{most}, packed: {packed}");
            }
            assert_eq!(size(&bytes), Some((8, 8)));
            assert_eq!(average(&Resource::parse(&bytes).unwrap()), Some([0.5, 0.25, 0.125]));
        }
        // One without smaller sizes is made smaller here.
        let mut only = level(4, 0);
        only[..4].copy_from_slice(&[200, 100, 40, 255]);
        let p = read(&testing::file(4, 4, 4, &[only], false), 2, Keep::Color).unwrap();
        assert_eq!((p.width, &p.pixels[..8]), (2, &[50, 25, 10, 255, 0, 0, 0, 255][..]));
    }

    #[test]
    fn blocks_and_single_numbers() {
        // BC1: a red and a blue end point, the first row from one to the other.
        let mut red_blue = vec![0x00, 0xf8, 0x1f, 0x00];
        red_blue.extend([0b01_11_10_00, 0, 0, 0b01_01_01_01]);
        let p = read(&testing::file(4, 4, 1, &[red_blue.clone()], false), 4096, Keep::Color).unwrap();
        let at = |x: usize, y: usize| &p.pixels[(y * 4 + x) * 4..][..4];
        assert_eq!((at(0, 0), at(3, 0), at(0, 1), at(2, 3)), (&[255, 0, 0, 255][..], &[0, 0, 255, 255][..], &[255, 0, 0, 255][..], &[0, 0, 255, 255][..]));
        assert_eq!((at(1, 0)[0] / 10, at(1, 0)[2] / 10), (17, 8), "a third of the way");
        // Only what is asked for is kept, and a picture need not fill its last block.
        let p = read(&testing::file(3, 2, 1, &[red_blue], false), 4096, Keep::One(2)).unwrap();
        assert_eq!((p.width, p.height, p.channels, p.pixels.len(), p.pixels[0]), (3, 2, 1, 6, 0));
        // BC4 (one number) and BC5 (two): all pixels at the first end point.
        let p = read(&testing::file(4, 4, 27, &[vec![200, 100, 0, 0, 0, 0, 0, 0]], false), 64, Keep::One(0)).unwrap();
        assert_eq!(p.pixels, [200; 16]);
        let p = read(&testing::file(4, 4, 21, &[vec![200, 100, 0, 0, 0, 0, 0, 0, 40, 10, 0, 0, 0, 0, 0, 0]], false), 64, Keep::Two).unwrap();
        assert_eq!(p.pixels, [200, 40].repeat(16));
        // Blue comes first here.
        let p = read(&testing::file(1, 1, 28, &[vec![1, 2, 3, 4]], false), 64, Keep::Color).unwrap();
        assert_eq!(p.pixels, [3, 2, 1, 4]);
        // Brighter than white is still white.
        assert_eq!((to_screen(0.0), to_screen(1e9), half_float(0x3c00), half_float(0xc000)), (0, 255, 1.0, -2.0));
    }

    #[test]
    fn odd_files_are_refused() {
        let good = testing::file(4, 4, 4, &[vec![0; 64]], false);
        assert!(read(&good[..good.len() - 1], 64, Keep::Color).unwrap_err().contains("too early"));
        assert!(read(&testing::file(0, 4, 4, &[vec![]], false), 64, Keep::Color).is_err());
        assert!(read(&testing::file(4, 4, 23, &[vec![0; 8]], false), 64, Keep::Color).unwrap_err().contains("format 23"));
        assert!(read(b"nothing", 64, Keep::Color).is_err() && size(b"nothing").is_none());
        for at in 0..good.len().min(120) {
            for value in [0u8, 0x7f, 0xff] {
                let mut bytes = good.clone();
                bytes[at] = value;
                let _ = read(&bytes, 64, Keep::Color);
            }
        }
    }
}
