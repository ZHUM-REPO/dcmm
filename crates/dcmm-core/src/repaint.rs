//! Writes one of the game's textures again with other colors: every size of
//! it, the tiny picture that stands in while it loads, and its average color.
//! Blocks no color changed in are copied as they are, so the rest of the
//! picture loses nothing.

use crate::bc7::{self, Block};
use crate::ground::{Ground, Place};
use crate::recolor::{to_light, to_screen, Painter, Spot};
use crate::resource::Resource;
use crate::texture::{unpack, Keep, Stored, EXTRA_LENGTHS};
use crate::heropics;
use std::borrow::Cow;
use std::ops::Range;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

const BC1: u8 = 1;
const BC3: u8 = 2;
const RGBA: u8 = 4;
const BC7: u8 = 20;
const BGRA: u8 = 28;

/// The number of the extra with the tiny stand-in picture (BC3).
pub(crate) const EXTRA_STAND_IN: u32 = 1;
/// The number of the extra that says how much of a tiny texture is used.
const EXTRA_USED: u32 = 3;
/// A size this small is enough to work out the average color from.
const AVERAGE_SIDE: usize = 128;
/// So many pixels for each unit of a model give a pattern clean edges, ...
const FINE: f32 = 16.0;
/// ... and no texture becomes larger than this for it.
const LARGEST: usize = 2048;

/// Bytes for a block of 4 x 4 pixels.
fn block_bytes(format: u8) -> Option<usize> {
    match format {
        BC1 => Some(8),
        BC3 | BC7 => Some(16),
        _ => None,
    }
}

fn unpack_block(format: u8, packed: &[u8]) -> Block {
    let mut block: Block = [[0; 4]; 16];
    let pixels = block.as_flattened_mut();
    match format {
        BC1 => bcdec_rs::bc1(packed, pixels, 16),
        BC3 => bcdec_rs::bc3(packed, pixels, 16),
        _ => bcdec_rs::bc7(packed, pixels, 16),
    }
    block
}

/// Paints blocks and packs them as BC7.
fn paint_blocks(raw: &[u8], format: u8, each: usize, painter: &Painter) -> (Vec<u8>, bool) {
    let count = raw.len() / each;
    let mut out = vec![0u8; count * 16];
    // One core stays free for the window.
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get().saturating_sub(1).clamp(1, 16));
    let share = count.div_ceil(threads).max(64);
    let any = AtomicBool::new(false);
    std::thread::scope(|scope| {
        for (from, to) in raw.chunks(share * each).zip(out.chunks_mut(share * 16)) {
            let any = &any;
            scope.spawn(move || {
                let mut touched = false;
                for (old, new) in from.chunks_exact(each).zip(to.chunks_mut(16)) {
                    let mut block = unpack_block(format, old);
                    let changed = painter.paint_block(&mut block);
                    touched |= changed;
                    if changed || format != BC7 {
                        new.copy_from_slice(&bc7::encode(&block));
                    } else {
                        new.copy_from_slice(old);
                    }
                }
                if touched {
                    any.store(true, Ordering::Relaxed);
                }
            });
        }
    });
    (out, any.into_inner())
}

/// Paints pixels that are stored as they are; the order of red and blue differs.
fn paint_pixels(raw: &[u8], format: u8, painter: &Painter) -> (Vec<u8>, bool) {
    let mut out = raw.to_vec();
    let mut any = false;
    for pixel in out.as_chunks_mut::<4>().0 {
        let rgb = if format == BGRA { [pixel[2], pixel[1], pixel[0]] } else { [pixel[0], pixel[1], pixel[2]] };
        if let Some(new) = painter.paint(rgb) {
            pixel[..3].copy_from_slice(&if format == BGRA { [new[2], new[1], new[0]] } else { new });
            any = true;
        }
    }
    (out, any)
}

/// The mean of a picture's colors, which the header holds: of light for a
/// texture on a model, of the plain numbers for a picture of the interface.
fn mean(raw: &[u8], side: (usize, usize), format: u8, of_light: bool) -> Option<[f32; 3]> {
    let picture = unpack(raw, side.0 as u32, side.1 as u32, format, Keep::Color).ok()?;
    let mut sum = [0f64; 3];
    let (pixels, _) = picture.pixels.as_chunks::<4>();
    for pixel in pixels {
        for c in 0..3 {
            sum[c] += f64::from(if of_light { to_light(pixel[c]) } else { f32::from(pixel[c]) / 255.0 });
        }
    }
    Some(sum.map(|s| (s / pixels.len().max(1) as f64) as f32))
}

/// The stand-in with new colors; its opacity stays.
fn paint_stand_in(old: &[u8], painter: &Painter) -> Vec<u8> {
    let mut out = old.to_vec();
    for packed in out.as_chunks_mut::<16>().0 {
        let mut block = unpack_block(BC3, packed);
        if painter.paint_block(&mut block) {
            packed[8..].copy_from_slice(&bc7::encode_bc1(&block));
        }
    }
    out
}

type Side = (usize, usize);

/// The pictures of a texture before they are painted, the largest first.
struct Sizes<'a> {
    format: u8,
    all: Vec<(Side, Cow<'a, [u8]>)>,
}

impl<'a> Sizes<'a> {
    fn of(stored: &Stored<'_>, bytes: &'a [u8]) -> Result<Sizes<'a>, String> {
        let one = |level: usize| {
            let (width, height) = stored.side(level);
            Ok(((width as usize, height as usize), stored.level(bytes, level)?))
        };
        Ok(Sizes { format: stored.format, all: (0..stored.levels.len()).map(one).collect::<Result<_, String>>()? })
    }

    /// The same picture with more pixels, if a pattern on the model needs
    /// them. Many textures of the game are one plain color of 4 x 4 pixels.
    fn enlarged(&self, painter: &Painter, ground: &Ground) -> Option<Sizes<'static>> {
        let ((width, height), raw) = self.all.first()?;
        let (width, height) = (*width, *height);
        let mut by = 1;
        while (width.max(height) * by * 2) as f32 <= ground.side * FINE && width.max(height) * by * 2 <= LARGEST {
            by *= 2;
        }
        if by == 1 {
            return None;
        }
        let old = unpack(raw, width as u32, height as u32, self.format, Keep::Color).ok()?.pixels;
        let old = old.as_chunks::<4>().0;
        if !old.iter().any(|p| painter.patterned([p[0], p[1], p[2]]) > 0.0) {
            return None;
        }
        let (mut w, mut h) = (width * by, height * by);
        // Between the old pixels it goes from one to the next; the picture goes on over its edges.
        let between = |v: usize, count: usize| {
            let at = (v as f32 + 0.5) / by as f32 - 0.5;
            let low = at.floor();
            ((low as i32).rem_euclid(count as i32) as usize, (low as i32 + 1).rem_euclid(count as i32) as usize, at - low)
        };
        let mut pixels = Vec::with_capacity(w * h * 4);
        for y in 0..h {
            let (top, bottom, down) = between(y, height);
            for x in 0..w {
                let (left, right, across) = between(x, width);
                let mixed: [u8; 4] = std::array::from_fn(|c| {
                    let row = |y: usize| f32::from(old[y * width + left][c]) * (1.0 - across) + f32::from(old[y * width + right][c]) * across;
                    (row(top) * (1.0 - down) + row(bottom) * down + 0.5) as u8
                });
                pixels.extend(mixed);
            }
        }
        let mut all = Vec::new();
        loop {
            all.push(((w, h), Cow::Owned(pack(&pixels, (w, h), self.format))));
            if w.min(h) <= 4 {
                break;
            }
            (pixels, w, h) = heropics::half(&pixels, w, h);
        }
        let format = if block_bytes(self.format).is_some() { BC7 } else { self.format };
        Some(Sizes { format, all })
    }
}

/// Packs pixels as BC7, or in the order of a format without blocks.
fn pack(pixels: &[u8], (width, height): (usize, usize), format: u8) -> Vec<u8> {
    let pixels = pixels.as_chunks::<4>().0;
    if block_bytes(format).is_none() {
        return pixels.iter().flat_map(|p| if format == BGRA { [p[2], p[1], p[0], p[3]] } else { *p }).collect();
    }
    let (across, down) = (width.div_ceil(4), height.div_ceil(4));
    let block = |i: usize| -> Block {
        let (left, top) = (i % across * 4, i / across * 4);
        std::array::from_fn(|p| pixels[(top + p / 4).min(height - 1) * width + (left + p % 4).min(width - 1)])
    };
    // Most of it is one plain color.
    let mut last: Option<(Block, [u8; 16])> = None;
    (0..across * down)
        .flat_map(|i| {
            let block = block(i);
            let packed = last.as_ref().filter(|l| l.0 == block).map_or_else(|| bc7::encode(&block), |l| l.1);
            last = Some((block, packed));
            packed
        })
        .collect()
}

/// What a texture is on, which a pattern has to know.
#[derive(Clone, Copy)]
pub enum On<'a> {
    /// Nobody knows. A pattern becomes one color, its first one.
    Nothing,
    /// On a model, at these places.
    Model(&'a Ground),
    /// It is a picture by itself; a pattern lies flat on it, as large as on
    /// a model that is as tall as the picture.
    Picture,
}

/// How tall a picture is taken to be, in the units of a model.
const PICTURE_TALL: f32 = 75.0;
/// So many rows of blocks are painted at once.
const BAND: usize = 64;

impl On<'_> {
    fn spots(&self, side: (usize, usize), rows: Range<usize>) -> Vec<Option<Spot>> {
        match self {
            On::Nothing => vec![None; side.0 * rows.len()],
            On::Model(ground) => ground.rows(side, rows).into_iter().map(|p| p.map(|place| Spot { place, span: ground.span })).collect(),
            On::Picture => {
                let unit = PICTURE_TALL / side.1.max(1) as f32;
                let place = |x: usize, y: usize| -> Place { [0.0, (x as f32 + 0.5) * unit, PICTURE_TALL - (y as f32 + 0.5) * unit] };
                rows.flat_map(|y| (0..side.0).map(move |x| (x, y))).map(|(x, y)| Some(Spot { place: place(x, y), span: (0.0, PICTURE_TALL) })).collect()
            }
        }
    }
}

/// A size of a texture that was painted: packed, whether anything on it
/// changed, and its pixels.
struct Painted {
    packed: Vec<u8>,
    changed: bool,
    side: (usize, usize),
    pixels: Vec<[u8; 4]>,
}

/// Paints a size of a texture, a band of rows at a time. `brush` is asked for
/// each band what paints its pixels: that gives a new color for a column, a
/// row and the old color.
fn paint_bands<B, F>(raw: &[u8], format: u8, side: (usize, usize), brush: F) -> Painted
where
    B: Fn(usize, usize, [u8; 3]) -> Option<[u8; 3]>,
    F: Fn(Range<usize>) -> B + Sync,
{
    let (width, height) = side;
    // Pixels that are stored as they are count as blocks of one.
    let (block, each, out) = block_bytes(format).map_or((1, 4, 4), |each| (4, each, 16));
    let across = width.div_ceil(block);
    let tall = BAND * 4 / block;
    let mut packed = vec![0u8; raw.len() / each * out];
    let mut pixels = vec![[0u8; 4]; width * height];
    let changed = AtomicBool::new(false);
    let work = Mutex::new(raw.chunks(across * tall * each).zip(packed.chunks_mut(across * tall * out)).zip(pixels.chunks_mut(width * tall * block)).enumerate());
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get().saturating_sub(1).clamp(1, 16));
    let paint = &|| loop {
        let Some((band, ((raw, packed), pixels))) = work.lock().ok().and_then(|mut w| w.next()) else { return };
        let top = band * tall * block;
        let brush = brush(top..top + pixels.len() / width.max(1));
        let mut any = false;
        for (i, (old, new)) in raw.chunks_exact(each).zip(packed.chunks_mut(out)).enumerate() {
            let (left, up) = (i % across * block, i / across * block);
            let mut colors: Block = [[0; 4]; 16];
            match block {
                1 => colors[0] = if format == BGRA { [old[2], old[1], old[0], old[3]] } else { [old[0], old[1], old[2], old[3]] },
                _ => colors = unpack_block(format, old),
            }
            let mut touched = false;
            for (j, color) in colors.iter_mut().take(block * block).enumerate() {
                // Blocks go over the edge of sizes that are no multiple of four.
                let (x, y) = ((left + j % block).min(width - 1), up + j / block);
                let rgb = [color[0], color[1], color[2]];
                if let Some(to) = brush(x, (top + y).min(height - 1), rgb) {
                    color[..3].copy_from_slice(&to);
                    touched = true;
                }
                if left + j % block < width {
                    if let Some(pixel) = pixels.get_mut(y * width + x) {
                        *pixel = *color;
                    }
                }
            }
            any |= touched;
            match block {
                1 => new.copy_from_slice(&if format == BGRA { [colors[0][2], colors[0][1], colors[0][0], colors[0][3]] } else { colors[0] }),
                _ if touched || format != BC7 => new.copy_from_slice(&bc7::encode(&colors)),
                _ => new.copy_from_slice(old),
            }
        }
        if any {
            changed.store(true, Ordering::Relaxed);
        }
    };
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(paint);
        }
    });
    Painted { packed, changed: changed.into_inner(), side, pixels }
}

/// The largest size with patterns on it: each pixel by its place.
fn paint_placed(raw: &[u8], format: u8, side: (usize, usize), painter: &Painter, on: On<'_>) -> Painted {
    paint_bands(raw, format, side, |rows| {
        let (from, spots) = (rows.start, on.spots(side, rows));
        move |x: usize, y: usize, rgb| painter.paint_at(rgb, spots.get((y - from) * side.0 + x).copied().flatten())
    })
}

/// A smaller size: where a pattern is, it shows the larger one's from further
/// away.
fn paint_smaller(raw: &[u8], format: u8, side: (usize, usize), painter: &Painter, larger: &Painted) -> Painted {
    let from = larger.side;
    let seen = |x: usize, y: usize| -> [u8; 3] {
        let cut = |v: usize, side: usize, from: usize| (v * from / side, ((v + 1) * from / side).max(v * from / side + 1).min(from));
        let ((left, right), (top, bottom)) = (cut(x, side.0, from.0), cut(y, side.1, from.1));
        let mut sum = [0f32; 3];
        let mut count = 0f32;
        for y in top..bottom {
            for pixel in &larger.pixels[y * from.0 + left..y * from.0 + right] {
                (0..3).for_each(|c| sum[c] += to_light(pixel[c]));
                count += 1.0;
            }
        }
        sum.map(|s| to_screen(s / count.max(1.0)))
    };
    paint_bands(raw, format, side, |_| |x, y, rgb| if painter.patterned(rgb) > 0.0 { Some(seen(x, y)) } else { painter.paint(rgb) })
}

/// Whether a texture of this format can be painted.
pub fn can_paint(format: u8) -> bool {
    matches!(format, BC1 | BC3 | RGBA | BC7 | BGRA)
}

/// The texture with other colors, ready to be put into a VPK. `None`:
/// nothing on it changes.
pub fn repaint(bytes: &[u8], painter: &Painter, on: On<'_>) -> Result<Option<Vec<u8>>, String> {
    let resource = Resource::parse(bytes)?;
    let stored = Stored::of(bytes, &resource)?;
    if !can_paint(stored.format) {
        return Err(format!("its format ({}) holds no colors that can be changed", stored.format));
    }
    let patterned = painter.needs_places() && !matches!(on, On::Nothing);
    let mut sizes = Sizes::of(&stored, bytes)?;
    let enlarged = match on {
        On::Model(ground) if patterned => sizes.enlarged(painter, ground),
        _ => None,
    };
    let grown = enlarged.is_some();
    if let Some(new) = enlarged {
        sizes = new;
    }
    let blocks = block_bytes(sizes.format);
    let format = if blocks.is_some() { BC7 } else { sizes.format };
    let mut average: Option<[f32; 3]> = None;
    let mut levels = Vec::with_capacity(sizes.all.len());
    let mut larger: Option<Painted> = None;
    let mut stand_in = None;
    for (level, (side, raw)) in sizes.all.iter().enumerate() {
        let side = *side;
        let (painted, changed) = if patterned {
            let new = match &larger {
                None => paint_placed(raw, sizes.format, side, painter, on),
                Some(larger) => paint_smaller(raw, sizes.format, side, painter, larger),
            };
            let done = (new.packed, new.changed);
            if side.0.max(side.1) <= AVERAGE_SIDE && stand_in.is_none() {
                stand_in = Some((new.pixels.as_flattened().to_vec(), side));
            }
            larger = Some(Painted { packed: Vec::new(), ..new });
            done
        } else {
            match blocks {
                Some(each) => paint_blocks(raw, sizes.format, each, painter),
                None => paint_pixels(raw, sizes.format, painter),
            }
        };
        if level == 0 && !changed {
            return Ok(None);
        }
        if average.is_none() && (side.0.max(side.1) <= AVERAGE_SIDE || level + 1 == sizes.all.len()) {
            // Which of the two it is shows in which one fits the picture as it was.
            let file = crate::texture::average(&resource).unwrap_or_default();
            let off = |m: Option<[f32; 3]>| m.map_or(f32::MAX, |m| (0..3).map(|c| (m[c] - file[c]).abs()).sum());
            let of_light = off(mean(raw, side, sizes.format, true)) <= off(mean(raw, side, sizes.format, false));
            let (old, new) = (mean(raw, side, sizes.format, of_light), mean(&painted, side, format, of_light));
            average = old.zip(new).map(|(old, new)| std::array::from_fn(|c| new[c] - old[c]));
        }
        levels.push(painted);
    }

    // The stand-in shows a pattern as the picture itself does.
    let small = |blocks: usize| stand_in.as_ref().map(|(pixels, side)| heropics::stand_in(pixels, side.0, side.1, blocks)).filter(|new| !new.is_empty());
    let extra = |kind: u32, data: &[u8]| match kind {
        EXTRA_STAND_IN => Some(small(data.len() / 16).unwrap_or_else(|| paint_stand_in(data, painter))),
        EXTRA_USED if grown => None,
        _ => Some(data.to_vec()),
    };
    let old: [f32; 4] = std::array::from_fn(|c| stored.head.get(4 + c * 4..8 + c * 4).map_or(0.0, |b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])));
    let average = average.map_or(old, |d| [(old[0] + d[0]).max(0.0), (old[1] + d[1]).max(0.0), (old[2] + d[2]).max(0.0), old[3]]);
    let side = sizes.all.first().map(|s| s.0).ok_or("the texture has no picture")?;
    write(&resource, &stored, format, side, &levels, average, extra).map(Some)
}

/// Writes a texture again with other pictures in it, the largest first and
/// `side` pixels large, and says what becomes of the extras in its header. The
/// sizes are stored plain, as in the game's own files, so the list of
/// compressed lengths goes.
pub(crate) fn write(resource: &Resource, stored: &Stored<'_>, format: u8, side: (usize, usize), levels: &[Vec<u8>], average: [f32; 4], extra: impl Fn(u32, &[u8]) -> Option<Vec<u8>>) -> Result<Vec<u8>, String> {
    let mut head = stored.head.get(..40).ok_or("the texture ends too early")?.to_vec();
    head[20..22].copy_from_slice(&(side.0 as u16).to_le_bytes());
    head[22..24].copy_from_slice(&(side.1 as u16).to_le_bytes());
    head[26] = format;
    head[27] = levels.len() as u8;
    for (c, value) in average.iter().enumerate() {
        head[4 + c * 4..8 + c * 4].copy_from_slice(&value.to_le_bytes());
    }
    let extras: Vec<(u32, Vec<u8>)> = stored.extras.iter().filter(|(kind, _)| *kind != EXTRA_LENGTHS).filter_map(|(kind, data)| Some((*kind, extra(*kind, data)?))).collect();
    head[32..36].copy_from_slice(&8u32.to_le_bytes());
    head[36..40].copy_from_slice(&(extras.len() as u32).to_le_bytes());
    let mut at = 40 + extras.len() * 12;
    for (i, (kind, data)) in extras.iter().enumerate() {
        // Where its bytes are counts from the field that says so.
        let field = 40 + i * 12 + 4;
        for value in [*kind, (at - field) as u32, data.len() as u32] {
            head.extend_from_slice(&value.to_le_bytes());
        }
        at = (at + data.len()).div_ceil(4) * 4;
    }
    for (_, data) in &extras {
        head.extend_from_slice(data);
        head.resize(head.len().div_ceil(4) * 4, 0);
    }

    let mut written = resource.clone();
    if let Some(block) = written.blocks.iter_mut().find(|b| b.is("DATA")) {
        block.data = head;
    }
    let mut out = written.to_bytes();
    out.reserve(levels.iter().map(Vec::len).sum());
    for level in levels.iter().rev() {
        out.extend_from_slice(level);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ground::Triangle;
    use crate::pattern::Kind;
    use crate::recolor::{Change, Pattern, Recolor, Shift};
    use crate::texture::{self, testing};

    fn painter(from: &str, to: &str) -> Painter {
        Recolor { changes: vec![Change { from: from.into(), to: to.into(), reach: 0.15, only: None, pattern: None }], ..Recolor::default() }.for_texture("x").unwrap()
    }
    fn near(a: &[u8], b: [u8; 4]) -> bool {
        a.iter().zip(b).all(|(x, y)| x.abs_diff(y) <= 3)
    }
    /// A block of one color, with an opacity that changes.
    fn flat(rgb: [u8; 3]) -> [u8; 16] {
        bc7::encode(&std::array::from_fn(|i| [rgb[0], rgb[1], rgb[2], i as u8 * 16]))
    }

    #[test]
    fn every_size_is_painted_and_the_rest_is_copied() {
        // Orange on the left, gray on the right, in three sizes.
        let (orange, gray) = (flat([0xd9, 0x82, 0x2b]), flat([90, 90, 90]));
        let level = |side: usize| -> Vec<u8> { (0..side * side).flat_map(|i| if i % side < side / 2 { orange } else { gray }).collect() };
        for packed in [false, true] {
            let levels = [level(4), level(2), orange.to_vec()];
            let old = testing::file(16, 16, 20, &levels, packed);
            let new = repaint(&old, &painter("#d9822b", "#2b6fd9"), On::Nothing).unwrap().unwrap();
            for side in [16, 8, 4] {
                let p = texture::read(&new, side, Keep::Color).unwrap();
                let at = |x: u32, y: u32| &p.pixels[((y * p.width + x) * 4) as usize..][..4];
                assert!(near(at(0, 0), [0x2b, 0x6f, 0xd9, 0]) && near(at(1, 1), [0x2b, 0x6f, 0xd9, 80]), "{side}: {:?} {:?}", at(0, 0), at(1, 1));
                if side > 4 {
                    assert!(near(at(p.width - 1, 0), [90, 90, 90, 48]), "{side}: {:?}", at(p.width - 1, 0));
                }
            }
            // The gray blocks are the very same bytes.
            let resource = Resource::parse(&new).unwrap();
            let stored = Stored::of(&new, &resource).unwrap();
            assert_eq!((stored.format, stored.levels.len(), &stored.level(&new, 0).unwrap()[48..64]), (20, 3, &gray[..]));
            assert!(stored.extras.iter().all(|e| e.0 != EXTRA_LENGTHS), "nothing is compressed once more");
            // Less red and more blue on average.
            let before = texture::average(&Resource::parse(&old).unwrap()).unwrap();
            let after = texture::average(&resource).unwrap();
            assert!(after[0] < before[0] && after[2] > before[2], "{before:?} {after:?}");
        }
        let old = testing::file(16, 16, 20, &[level(4)], false);
        assert_eq!(repaint(&old, &painter("#00ff00", "#ff0000"), On::Nothing).unwrap(), None, "no green on it");
    }

    /// Blue at the feet, red at the head.
    fn fading() -> Painter {
        let pattern = Pattern { kind: Kind::Fade, colors: vec!["#ff0000".into()], size: 1.0 };
        Recolor { changes: vec![Change { from: "#d9822b".into(), to: "#0000ff".into(), reach: 0.15, only: None, pattern: Some(pattern) }], ..Recolor::default() }.for_texture("x").unwrap()
    }

    #[test]
    fn a_pattern_follows_the_model_and_smaller_sizes_show_it_from_further_away() {
        // Orange on the left, gray on the right; the texture stands on its
        // head on the model, which is as tall as 40 units.
        let corner = |u: f32, v: f32| ([u, v], [0.0, u * 40.0, v * 40.0]);
        let square = [[(0.0, 0.0), (1.0, 0.0), (1.0, 1.0)], [(0.0, 0.0), (1.0, 1.0), (0.0, 1.0)]];
        let triangles = square.map(|t| t.map(|(u, v)| corner(u, v))).map(|t| Triangle { flat: t.map(|c| c.0), place: t.map(|c| c.1) });
        let ground = Ground { triangles: triangles.to_vec(), span: (0.0, 40.0), ..Ground::default() };
        let (orange, gray) = ([0xd9, 0x82, 0x2b, 200], [90, 90, 90, 100]);
        let pixels = |side: usize| -> Vec<u8> { (0..side * side).flat_map(|i| if i % side < side / 2 { orange } else { gray }).collect() };
        let blocks = |side: usize| -> Vec<u8> { (0..side * side / 16).flat_map(|i| if i % (side / 4) < side / 8 { flat([0xd9, 0x82, 0x2b]) } else { flat([90, 90, 90]) }).collect() };
        for old in [testing::file(512, 512, 4, &[pixels(512), pixels(256), pixels(128)], true), testing::file(512, 512, 20, &[blocks(512), blocks(256), blocks(128)], false)] {
            let read = |on: On<'_>, side: u32| texture::read(&repaint(&old, &fading(), on).unwrap().unwrap(), side, Keep::Color).unwrap();
            for side in [512u32, 256, 128] {
                let at = |p: &texture::Picture, x: u32, y: u32| -> [u8; 3] { std::array::from_fn(|c| p.pixels[((y * p.width + x) * 4) as usize + c]) };
                let model = read(On::Model(&ground), side);
                assert_eq!((model.width, model.height), (side, side));
                let [first, middle, last] = [1, side / 2, side - 2].map(|y| at(&model, 3, y));
                assert!(first[2] > 235 && first[0] < 45 && last[0] > 235 && last[2] < 45, "{side}: {first:?} {last:?}");
                assert!(middle[0] > 90 && middle[2] > 90, "{side}: {middle:?}");
                assert!((0..side).all(|y| at(&model, side - 2, y).iter().all(|v| v.abs_diff(90) <= 1)), "the gray stays");
                // As a picture by itself it stands the right way up.
                let picture = read(On::Picture, side);
                let [first, last] = [1, side - 2].map(|y| at(&picture, 3, y));
                assert!(first[0] > 235 && first[2] < 45 && last[2] > 235 && last[0] < 45, "{side}: {first:?} {last:?}");
                let nowhere = read(On::Nothing, side);
                assert!([1, side - 2].iter().all(|y| near(&at(&nowhere, 3, *y), [0, 0, 255, 0])), "{side}: {:?}", at(&nowhere, 3, 1));
            }
        }
    }

    #[test]
    fn a_plain_color_of_a_few_pixels_becomes_large_enough_for_a_pattern() {
        // A gun of one color: 4 x 4 pixels, of which one is said to be used.
        let mut resource = Resource::parse(&testing::file(4, 4, 20, &[flat([0xd9, 0x82, 0x2b]).to_vec()], false)).unwrap();
        let tail = flat([0xd9, 0x82, 0x2b]);
        let head = &mut resource.blocks[0].data;
        head[36] = 2;
        for v in [1u32, 20, 16, 3, 24, 4] {
            head.extend_from_slice(&v.to_le_bytes());
        }
        head.extend_from_slice(&[0; 8]);
        head.extend_from_slice(&[0, 0, 0xe0, 0xd3, 0, 0, 0, 0]);
        head.extend_from_slice(&[1, 0, 1, 0]);
        let mut file = resource.to_bytes();
        file.extend_from_slice(&tail);
        let sheet = crate::ground::Sheet { middle: [0.0, 0.0, 20.0], side: 20.0 };
        let ground = |side: f32| Ground { sheet: Some(crate::ground::Sheet { side, ..sheet }), side, span: (0.0, 40.0), ..Ground::default() };
        let new = repaint(&file, &fading(), On::Model(&ground(20.0))).unwrap().unwrap();
        let resource = Resource::parse(&new).unwrap();
        let stored = Stored::of(&new, &resource).unwrap();
        assert_eq!((stored.width, stored.height, stored.levels.len()), (256, 256, 7), "down to 4 x 4 pixels");
        assert_eq!(stored.extras.iter().map(|e| (e.0, e.1.len())).collect::<Vec<_>>(), [(1, 16)], "all of it is used now");
        // From three quarters of the way up to one quarter.
        let of = |side: u32| texture::read(&new, side, Keep::Color).unwrap().pixels.chunks_exact(side as usize * 4).map(|row| [row[0], row[1], row[2]]).collect::<Vec<_>>();
        for side in [256, 32] {
            let rows = of(side);
            assert!(rows[0][0] > rows[0][2] && rows[side as usize - 1][2] > rows[side as usize - 1][0], "{side}: {:?} {:?}", rows[0], rows[side as usize - 1]);
        }
        // Without room for a pattern, for one color only and for a color that is not on it the size stays.
        let side = |bytes: Vec<u8>| texture::size(&bytes);
        assert_eq!(side(repaint(&file, &fading(), On::Model(&ground(0.0))).unwrap().unwrap()), Some((4, 4)));
        assert_eq!(side(repaint(&file, &painter("#d9822b", "#0000ff"), On::Model(&ground(20.0))).unwrap().unwrap()), Some((4, 4)));
        let green = testing::file(4, 4, 20, &[flat([0, 200, 0]).to_vec()], false);
        assert_eq!(repaint(&green, &fading(), On::Model(&ground(20.0))).unwrap(), None);
    }

    #[test]
    fn smaller_sizes_mix_what_is_beside_each_other() {
        // Stripes one pixel high become one color in half the size.
        let corner = |u: f32, v: f32| ([u, v], [0.0, 0.0, v * 72.0]);
        let triangles = [[(0.0, 0.0), (2.0, 0.0), (0.0, 2.0)]].map(|t| t.map(|(u, v)| corner(u, v))).map(|t| Triangle { flat: t.map(|c| c.0), place: t.map(|c| c.1) });
        let ground = Ground { triangles: triangles.to_vec(), span: (0.0, 72.0), ..Ground::default() };
        let pattern = Pattern { kind: Kind::Stripes, colors: vec!["#00ff00".into()], size: 1.0 };
        let painter = Recolor { changes: vec![Change { from: "#d9822b".into(), to: "#ff0000".into(), reach: 0.15, only: None, pattern: Some(pattern) }], ..Recolor::default() }.for_texture("x").unwrap();
        let level = |side: usize| [0xd9u8, 0x82, 0x2b, 255].repeat(side * side);
        let new = repaint(&testing::file(16, 16, 4, &[level(16), level(8)], false), &painter, On::Model(&ground)).unwrap().unwrap();
        let of = |side: u32| texture::read(&new, side, Keep::Color).unwrap().pixels.chunks_exact(side as usize * 4).map(|row| [row[0], row[1], row[2]]).collect::<Vec<_>>();
        let (large, small) = (of(16), of(8));
        assert!(large.iter().enumerate().all(|(y, c)| (c[0] > 200) == (y % 2 == 0) && (c[1] > 200) == (y % 2 == 1)), "{large:?}");
        // Half of each in light, which is brighter than half the number.
        assert!(small.iter().all(|c| c[0] > 170 && c[1] > 170 && c[0] < 200 && c[1] < 200), "{small:?}");
    }

    #[test]
    fn other_formats_and_the_stand_in() {
        let paint = painter("#ff0000", "#0000ff");
        // BC1, with a red and a green end point, becomes BC7.
        let red_green = [0x00, 0xf8, 0xe0, 0x07, 0b01_01_00_00, 0b01_01_00_00, 0b01_01_00_00, 0b01_01_00_00];
        let new = repaint(&testing::file(4, 4, 1, &[red_green.to_vec()], false), &paint, On::Nothing).unwrap().unwrap();
        let p = texture::read(&new, 4, Keep::Color).unwrap();
        assert!(near(&p.pixels[..4], [0, 0, 255, 255]) && near(&p.pixels[8..12], [0, 255, 0, 255]), "{:?}", &p.pixels[..16]);
        assert_eq!(Resource::parse(&new).unwrap().block("DATA").unwrap().data[26], 20);
        // Plain pixels stay plain, in either order.
        for (format, red, blue) in [(4, [255, 0, 0, 9], [0, 0, 255, 9]), (28, [0, 0, 255, 9], [255, 0, 0, 9])] {
            let new = repaint(&testing::file(2, 1, format, &[[red, [7, 7, 7, 7]].concat()], false), &paint, On::Nothing).unwrap().unwrap();
            assert_eq!(&new[new.len() - 8..], [blue, [7, 7, 7, 7]].concat(), "format {format}");
        }
        assert!(repaint(&testing::file(4, 4, 27, &[vec![0; 8]], false), &paint, On::Nothing).unwrap_err().contains("format"));

        // An extra picture is painted, too, and others are left alone.
        let mut resource = Resource::parse(&testing::file(1, 1, 4, &[vec![255, 0, 0, 255]], false)).unwrap();
        let head = &mut resource.blocks[0].data;
        let stand_in = [[0xffu8, 0, 0, 0, 0, 0, 0, 0], [0x00, 0xf8, 0x00, 0xf8, 0, 0, 0, 0]].concat();
        head[36] = 2;
        for v in [3u32, 20, 3, 1, 12, 16] {
            head.extend_from_slice(&v.to_le_bytes());
        }
        head.extend_from_slice(&[1, 2, 3, 0]);
        head.extend_from_slice(&stand_in);
        let mut file = resource.to_bytes();
        file.extend_from_slice(&[255, 0, 0, 255]);
        let new = repaint(&file, &paint, On::Nothing).unwrap().unwrap();
        let resource = Resource::parse(&new).unwrap();
        let stored = Stored::of(&new, &resource).unwrap();
        assert_eq!(stored.extras[0], (3, &[1u8, 2, 3][..]));
        let (kind, tiny) = stored.extras[1];
        assert_eq!((kind, &tiny[..8]), (1, &stand_in[..8]));
        assert!(near(&unpack_block(BC3, tiny)[5], [0, 0, 255, 255]), "{:?}", unpack_block(BC3, tiny)[5]);
        // Everything at once.
        let gray = Recolor { all: Shift { strength: 0.0, ..Shift::default() }, ..Recolor::default() }.for_texture("x").unwrap();
        let p = texture::read(&repaint(&file, &gray, On::Nothing).unwrap().unwrap(), 1, Keep::Color).unwrap();
        assert!(p.pixels[0].abs_diff(p.pixels[2]) <= 2, "{:?}", p.pixels);
    }
}
