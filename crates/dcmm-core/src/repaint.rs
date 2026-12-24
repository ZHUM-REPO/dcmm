//! Writes one of the game's textures again with other colors: every size of
//! it, the tiny picture that stands in while it loads, and its average color.
//! Blocks no color changed in are copied as they are, so the rest of the
//! picture loses nothing.

use crate::bc7::{self, Block};
use crate::recolor::{to_light, Painter};
use crate::resource::Resource;
use crate::texture::{unpack, Keep, Stored, EXTRA_LENGTHS};
use std::sync::atomic::{AtomicBool, Ordering};

const BC1: u8 = 1;
const BC3: u8 = 2;
const RGBA: u8 = 4;
const BC7: u8 = 20;
const BGRA: u8 = 28;

/// The number of the extra with the tiny stand-in picture (BC3).
pub(crate) const EXTRA_STAND_IN: u32 = 1;
/// A size this small is enough to work out the average color from.
const AVERAGE_SIDE: u32 = 128;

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
fn mean(raw: &[u8], side: (u32, u32), format: u8, of_light: bool) -> Option<[f32; 3]> {
    let picture = unpack(raw, side.0, side.1, format, Keep::Color).ok()?;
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

/// Whether a texture of this format can be painted.
pub fn can_paint(format: u8) -> bool {
    matches!(format, BC1 | BC3 | RGBA | BC7 | BGRA)
}

/// The texture with other colors, ready to be put into a VPK. `None`:
/// nothing on it changes.
pub fn repaint(bytes: &[u8], painter: &Painter) -> Result<Option<Vec<u8>>, String> {
    let resource = Resource::parse(bytes)?;
    let stored = Stored::of(bytes, &resource)?;
    if !can_paint(stored.format) {
        return Err(format!("its format ({}) holds no colors that can be changed", stored.format));
    }
    let blocks = block_bytes(stored.format);
    let format = if blocks.is_some() { BC7 } else { stored.format };
    let mut average: Option<[f32; 3]> = None;
    let mut levels = Vec::with_capacity(stored.levels.len());
    for level in 0..stored.levels.len() {
        let raw = stored.level(bytes, level)?;
        let (painted, changed) = match blocks {
            Some(each) => paint_blocks(&raw, stored.format, each, painter),
            None => paint_pixels(&raw, stored.format, painter),
        };
        if level == 0 && !changed {
            return Ok(None);
        }
        let side = stored.side(level);
        if average.is_none() && (side.0.max(side.1) <= AVERAGE_SIDE || level + 1 == stored.levels.len()) {
            // Which of the two it is shows in which one fits the picture as it was.
            let file = crate::texture::average(&resource).unwrap_or_default();
            let off = |m: Option<[f32; 3]>| m.map_or(f32::MAX, |m| (0..3).map(|c| (m[c] - file[c]).abs()).sum());
            let of_light = off(mean(&raw, side, stored.format, true)) <= off(mean(&raw, side, stored.format, false));
            let (old, new) = (mean(&raw, side, stored.format, of_light), mean(&painted, side, format, of_light));
            average = old.zip(new).map(|(old, new)| std::array::from_fn(|c| new[c] - old[c]));
        }
        levels.push(painted);
    }

    let extra = |kind: u32, data: &[u8]| if kind == EXTRA_STAND_IN { paint_stand_in(data, painter) } else { data.to_vec() };
    let old: [f32; 4] = std::array::from_fn(|c| stored.head.get(4 + c * 4..8 + c * 4).map_or(0.0, |b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])));
    let average = average.map_or(old, |d| [(old[0] + d[0]).max(0.0), (old[1] + d[1]).max(0.0), (old[2] + d[2]).max(0.0), old[3]]);
    write(&resource, &stored, format, &levels, average, extra).map(Some)
}

/// Writes a texture again with other pictures in it, the largest first, and
/// says what becomes of the extras in its header. The sizes are stored plain,
/// as in the game's own files, so the list of compressed lengths goes.
pub(crate) fn write(resource: &Resource, stored: &Stored<'_>, format: u8, levels: &[Vec<u8>], average: [f32; 4], extra: impl Fn(u32, &[u8]) -> Vec<u8>) -> Result<Vec<u8>, String> {
    let mut head = stored.head.get(..40).ok_or("the texture ends too early")?.to_vec();
    head[26] = format;
    head[27] = levels.len() as u8;
    for (c, value) in average.iter().enumerate() {
        head[4 + c * 4..8 + c * 4].copy_from_slice(&value.to_le_bytes());
    }
    let extras: Vec<(u32, Vec<u8>)> = stored.extras.iter().filter(|(kind, _)| *kind != EXTRA_LENGTHS).map(|(kind, data)| (*kind, extra(*kind, data))).collect();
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
    use crate::recolor::{Change, Recolor, Shift};
    use crate::texture::{self, testing};

    fn painter(from: &str, to: &str) -> Painter {
        Recolor { changes: vec![Change { from: from.into(), to: to.into(), reach: 0.15, only: None }], ..Recolor::default() }.for_texture("x").unwrap()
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
            let new = repaint(&old, &painter("#d9822b", "#2b6fd9")).unwrap().unwrap();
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
        assert_eq!(repaint(&old, &painter("#00ff00", "#ff0000")).unwrap(), None, "no green on it");
    }

    #[test]
    fn other_formats_and_the_stand_in() {
        let paint = painter("#ff0000", "#0000ff");
        // BC1, with a red and a green end point, becomes BC7.
        let red_green = [0x00, 0xf8, 0xe0, 0x07, 0b01_01_00_00, 0b01_01_00_00, 0b01_01_00_00, 0b01_01_00_00];
        let new = repaint(&testing::file(4, 4, 1, &[red_green.to_vec()], false), &paint).unwrap().unwrap();
        let p = texture::read(&new, 4, Keep::Color).unwrap();
        assert!(near(&p.pixels[..4], [0, 0, 255, 255]) && near(&p.pixels[8..12], [0, 255, 0, 255]), "{:?}", &p.pixels[..16]);
        assert_eq!(Resource::parse(&new).unwrap().block("DATA").unwrap().data[26], 20);
        // Plain pixels stay plain, in either order.
        for (format, red, blue) in [(4, [255, 0, 0, 9], [0, 0, 255, 9]), (28, [0, 0, 255, 9], [255, 0, 0, 9])] {
            let new = repaint(&testing::file(2, 1, format, &[[red, [7, 7, 7, 7]].concat()], false), &paint).unwrap().unwrap();
            assert_eq!(&new[new.len() - 8..], [blue, [7, 7, 7, 7]].concat(), "format {format}");
        }
        assert!(repaint(&testing::file(4, 4, 27, &[vec![0; 8]], false), &paint).unwrap_err().contains("format"));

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
        let new = repaint(&file, &paint).unwrap().unwrap();
        let resource = Resource::parse(&new).unwrap();
        let stored = Stored::of(&new, &resource).unwrap();
        assert_eq!(stored.extras[0], (3, &[1u8, 2, 3][..]));
        let (kind, tiny) = stored.extras[1];
        assert_eq!((kind, &tiny[..8]), (1, &stand_in[..8]));
        assert!(near(&unpack_block(BC3, tiny)[5], [0, 0, 255, 255]), "{:?}", unpack_block(BC3, tiny)[5]);
        // Everything at once.
        let gray = Recolor { all: Shift { strength: 0.0, ..Shift::default() }, ..Recolor::default() }.for_texture("x").unwrap();
        let p = texture::read(&repaint(&file, &gray).unwrap().unwrap(), 1, Keep::Color).unwrap();
        assert!(p.pixels[0].abs_diff(p.pixels[2]) <= 2, "{:?}", p.pixels);
    }
}
