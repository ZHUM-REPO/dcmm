//! Packs pictures for the graphics card: BC7, 16 bytes for a block of 4 x 4
//! pixels, as the game's own textures are. Of the format's eight ways to
//! store a block two are used, and the better one for each block: mode 6,
//! one line of 16 colors with its opacity, and mode 5, where the opacity
//! (in the game's textures often "how metallic") has values of its own.
//!
//! Written from the published description of the format.

pub type Block = [[u8; 4]; 16];

/// How far along the line between two ends an index is, in 64ths.
const STEPS_4: [i32; 16] = [0, 4, 9, 13, 17, 21, 26, 30, 34, 38, 43, 47, 51, 55, 60, 64];
const STEPS_2: [i32; 4] = [0, 21, 43, 64];

fn between(a: i32, b: i32, step: i32) -> i32 {
    ((64 - step) * a + step * b + 32) >> 6
}

/// Writes numbers bit by bit, the lowest first.
#[derive(Default)]
struct Bits {
    value: u128,
    at: u32,
}

impl Bits {
    fn put(&mut self, value: u32, bits: u32) {
        self.value |= u128::from(value) << self.at;
        self.at += bits;
    }
}

/// The two ends of the line that fits the points best, for `N` channels.
fn line<const N: usize>(points: &[[f32; N]; 16]) -> ([f32; N], [f32; N]) {
    let mut mean = [0f32; N];
    for p in points {
        for c in 0..N {
            mean[c] += p[c] / 16.0;
        }
    }
    let mut spread = [[0f32; N]; N];
    for p in points {
        for a in 0..N {
            for b in 0..N {
                spread[a][b] += (p[a] - mean[a]) * (p[b] - mean[b]);
            }
        }
    }
    // The direction they are spread out in most, by repeated multiplication,
    // from the channel that varies most.
    let widest = (0..N).max_by(|a, b| spread[*a][*a].total_cmp(&spread[*b][*b])).unwrap_or(0);
    let mut axis = spread[widest];
    for _ in 0..6 {
        let mut next = [0f32; N];
        for a in 0..N {
            for b in 0..N {
                next[a] += spread[a][b] * axis[b];
            }
        }
        let long = next.iter().fold(0f32, |m, v| m.max(v.abs()));
        if long < 1e-6 {
            break;
        }
        axis = next.map(|v| v / long);
    }
    let length: f32 = axis.iter().map(|v| v * v).sum();
    if length < 1e-9 {
        return (mean, mean);
    }
    let (mut low, mut high) = (f32::MAX, f32::MIN);
    for p in points {
        let along: f32 = (0..N).map(|c| (p[c] - mean[c]) * axis[c]).sum::<f32>() / length;
        low = low.min(along);
        high = high.max(along);
    }
    let end = |t: f32| std::array::from_fn(|c| (mean[c] + axis[c] * t).clamp(0.0, 255.0));
    (end(low), end(high))
}

/// The ends that fit the points best when each point's place on the line is
/// given (least squares). `None` when all are in one place.
fn refit<const N: usize>(points: &[[f32; N]; 16], places: &[usize; 16], steps: &[i32]) -> Option<([f32; N], [f32; N])> {
    let (mut aa, mut ab, mut bb) = (0f32, 0f32, 0f32);
    let (mut pa, mut pb) = ([0f32; N], [0f32; N]);
    for (p, i) in points.iter().zip(places) {
        let b = steps[*i] as f32 / 64.0;
        let a = 1.0 - b;
        aa += a * a;
        ab += a * b;
        bb += b * b;
        for c in 0..N {
            pa[c] += a * p[c];
            pb[c] += b * p[c];
        }
    }
    let whole = aa * bb - ab * ab;
    if whole.abs() < 1e-4 {
        return None;
    }
    let first = std::array::from_fn(|c| ((pa[c] * bb - pb[c] * ab) / whole).clamp(0.0, 255.0));
    let second = std::array::from_fn(|c| ((pb[c] * aa - pa[c] * ab) / whole).clamp(0.0, 255.0));
    Some((first, second))
}

/// The nearest step for every point, and the error of all of them.
fn places<const N: usize>(points: &[[f32; N]; 16], ends: ([i32; N], [i32; N]), steps: &[i32]) -> ([usize; 16], f32) {
    let colors: Vec<[f32; N]> = steps.iter().map(|s| std::array::from_fn(|c| between(ends.0[c], ends.1[c], *s) as f32)).collect();
    let along: [f32; N] = std::array::from_fn(|c| (ends.1[c] - ends.0[c]) as f32);
    let length: f32 = along.iter().map(|v| v * v).sum();
    let last = steps.len() - 1;
    let mut error = 0.0;
    let out = std::array::from_fn(|i| {
        let p = &points[i];
        let distance = |k: usize| -> f32 { (0..N).map(|c| (p[c] - colors[k][c]).powi(2)).sum() };
        // Where it falls on the line, then the neighbours there.
        let guess = if length < 1.0 { 0 } else { ((0..N).map(|c| (p[c] - ends.0[c] as f32) * along[c]).sum::<f32>() / length * last as f32).round().clamp(0.0, last as f32) as usize };
        let (best, miss) = (guess.saturating_sub(1)..=(guess + 1).min(last)).map(|k| (k, distance(k))).min_by(|a, b| a.1.total_cmp(&b.1)).expect("there is one");
        error += miss;
        best
    });
    (out, error)
}

struct Packed {
    bytes: [u8; 16],
    error: f32,
}

/// Mode 6: ends of seven bits for each channel and one bit shared by the
/// four, 16 steps.
fn mode_6(block: &Block) -> Packed {
    let points: [[f32; 4]; 16] = block.map(|p| p.map(f32::from));
    // The number as it can be stored with a shared lowest bit.
    let round = |end: &[f32; 4], low: i32| -> [i32; 4] { std::array::from_fn(|c| (((end[c] - low as f32) / 2.0).round() as i32).clamp(0, 127) * 2 + low) };
    let miss = |end: &[f32; 4], stored: &[i32; 4]| -> f32 { (0..4).map(|c| (end[c] - stored[c] as f32).powi(2)).sum() };
    let stored = |end: &[f32; 4]| -> [i32; 4] {
        let (a, b) = (round(end, 0), round(end, 1));
        if miss(end, &a) <= miss(end, &b) { a } else { b }
    };
    let (first, second) = line(&points);
    let mut ends = (stored(&first), stored(&second));
    let (mut at, mut error) = places(&points, ends, &STEPS_4);
    for _ in 0..2 {
        if error < 1.0 {
            break;
        }
        let Some((a, b)) = refit(&points, &at, &STEPS_4) else { break };
        let next = (stored(&a), stored(&b));
        let (next_at, next_error) = places(&points, next, &STEPS_4);
        if next_error >= error {
            break;
        }
        (ends, at, error) = (next, next_at, next_error);
    }
    // The first pixel's highest bit is not stored: it has to be 0.
    if at[0] >= 8 {
        ends = (ends.1, ends.0);
        at = at.map(|i| 15 - i);
    }
    let mut bits = Bits::default();
    bits.put(1 << 6, 7);
    for c in 0..4 {
        bits.put((ends.0[c] >> 1) as u32, 7);
        bits.put((ends.1[c] >> 1) as u32, 7);
    }
    bits.put((ends.0[0] & 1) as u32, 1);
    bits.put((ends.1[0] & 1) as u32, 1);
    for (i, step) in at.iter().enumerate() {
        bits.put(*step as u32, if i == 0 { 3 } else { 4 });
    }
    Packed { bytes: bits.value.to_le_bytes(), error }
}

/// The best four steps between two ends for some channels.
fn four_steps<const N: usize>(points: &[[f32; N]; 16], stored: impl Fn(f32) -> i32) -> (([i32; N], [i32; N]), [usize; 16], f32) {
    let (first, second) = line(points);
    let mut ends = (first.map(&stored), second.map(&stored));
    let (mut at, mut error) = places(points, ends, &STEPS_2);
    for _ in 0..3 {
        if error < 1.0 {
            break;
        }
        let Some((a, b)) = refit(points, &at, &STEPS_2) else { break };
        let next = (a.map(&stored), b.map(&stored));
        let (next_at, next_error) = places(points, next, &STEPS_2);
        if next_error >= error {
            break;
        }
        (ends, at, error) = (next, next_at, next_error);
    }
    if at[0] >= 2 {
        ends = (ends.1, ends.0);
        at = at.map(|i| 3 - i);
    }
    (ends, at, error)
}

/// Mode 5: color with ends of seven bits and four steps, opacity with ends
/// of eight bits and four steps of its own.
fn mode_5(block: &Block) -> Packed {
    let seven = |v: f32| {
        let short = (v * 127.0 / 255.0).round() as i32;
        short << 1 | short >> 6
    };
    let (color, color_at, color_error) = four_steps(&block.map(|p| [f32::from(p[0]), f32::from(p[1]), f32::from(p[2])]), seven);
    let (alpha, alpha_at, alpha_error) = four_steps(&block.map(|p| [f32::from(p[3])]), |v| v.round() as i32);
    let mut bits = Bits::default();
    bits.put(1 << 5, 6);
    bits.put(0, 2); // no channel takes another one's place
    for c in 0..3 {
        bits.put((color.0[c] >> 1) as u32, 7);
        bits.put((color.1[c] >> 1) as u32, 7);
    }
    bits.put(alpha.0[0] as u32, 8);
    bits.put(alpha.1[0] as u32, 8);
    for list in [color_at, alpha_at] {
        for (i, step) in list.iter().enumerate() {
            bits.put(*step as u32, if i == 0 { 1 } else { 2 });
        }
    }
    Packed { bytes: bits.value.to_le_bytes(), error: color_error + alpha_error }
}

/// Packs a block of 4 x 4 pixels, row by row.
pub fn encode(block: &Block) -> [u8; 16] {
    let one = mode_6(block);
    // Without a change in opacity the one line has the finer steps.
    let flat = block.iter().all(|p| p[3] == block[0][3]);
    if one.error < 16.0 || flat && one.error < 400.0 {
        return one.bytes;
    }
    let two = mode_5(block);
    if two.error < one.error { two.bytes } else { one.bytes }
}

/// The color half (8 bytes) of a BC1 or BC3 block, for the tiny picture a
/// texture carries to be shown while it loads. Always with four steps.
pub fn encode_bc1(block: &Block) -> [u8; 8] {
    let points = block.map(|p| [f32::from(p[0]), f32::from(p[1]), f32::from(p[2])]);
    let short = |end: &[f32; 3]| -> u16 {
        let part = |v: f32, most: f32| (v / 255.0 * most).round() as u16;
        part(end[0], 31.0) << 11 | part(end[1], 63.0) << 5 | part(end[2], 31.0)
    };
    let long = |v: u16| -> [f32; 3] {
        let (r, g, b) = (v >> 11, v >> 5 & 63, v & 31);
        [f32::from(r << 3 | r >> 2), f32::from(g << 2 | g >> 4), f32::from(b << 3 | b >> 2)]
    };
    let (low, high) = line(&points);
    let (a, b) = (short(&high), short(&low));
    // The larger number first means four steps instead of three.
    let (a, b) = (a.max(b), a.min(b));
    let (x, y) = (long(a), long(b));
    let colors: [[f32; 3]; 4] = [x, y, std::array::from_fn(|c| (2.0 * x[c] + y[c]) / 3.0), std::array::from_fn(|c| (x[c] + 2.0 * y[c]) / 3.0)];
    let mut at = 0u32;
    if a != b {
        for (i, p) in points.iter().enumerate() {
            let nearest = (0..4).min_by(|m, n| {
                let miss = |k: usize| -> f32 { (0..3).map(|c| (p[c] - colors[k][c]).powi(2)).sum() };
                miss(*m).total_cmp(&miss(*n))
            });
            at |= (nearest.unwrap_or(0) as u32) << (i * 2);
        }
    }
    let mut out = [0u8; 8];
    out[..2].copy_from_slice(&a.to_le_bytes());
    out[2..4].copy_from_slice(&b.to_le_bytes());
    out[4..].copy_from_slice(&at.to_le_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unpack(bytes: &[u8; 16]) -> Block {
        let mut out = [0u8; 64];
        bcdec_rs::bc7(bytes, &mut out, 16);
        std::array::from_fn(|i| std::array::from_fn(|c| out[i * 4 + c]))
    }

    /// The root of the mean squared error.
    fn miss(a: &Block, b: &Block) -> f32 {
        let sum: f32 = a.iter().zip(b).flat_map(|(p, q)| (0..4).map(move |c| (f32::from(p[c]) - f32::from(q[c])).powi(2))).sum();
        (sum / 64.0).sqrt()
    }

    /// Numbers that look random and are the same every time.
    fn noise(seed: &mut u32) -> u8 {
        *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (*seed >> 24) as u8
    }

    #[test]
    fn single_colors_and_lines_come_back() {
        for color in [[0, 0, 0, 0], [255, 255, 255, 255], [255, 128, 0, 255], [12, 200, 77, 3], [1, 2, 3, 4]] {
            let block = [color; 16];
            assert!(miss(&block, &unpack(&encode(&block))) <= 1.0, "{color:?}");
        }
        // A color getting darker, once in each direction (the first pixel decides which end comes first).
        let ramp: Block = std::array::from_fn(|i| [(250 - i * 12) as u8, (130 - i * 6) as u8, (30 + i) as u8, 255]);
        let mut back = ramp;
        back.reverse();
        for block in [ramp, back] {
            assert!(miss(&block, &unpack(&encode(&block))) < 2.0, "{}", miss(&block, &unpack(&encode(&block))));
        }
    }

    #[test]
    fn an_opacity_of_its_own_is_kept_apart_from_the_color() {
        // Metal and cloth in one block, on a color that changes otherwise.
        let block: Block = std::array::from_fn(|i| [if i % 4 < 2 { 200 } else { 60 }, 90, 40, if i < 8 { 255 } else { 0 }]);
        let packed = encode(&block);
        assert_eq!(packed[0].trailing_zeros(), 5, "mode 5");
        assert!(miss(&block, &unpack(&packed)) < 2.0);
        let mut seed = 7;
        for _ in 0..2000 {
            let base: [u8; 4] = std::array::from_fn(|_| noise(&mut seed));
            let block: Block = std::array::from_fn(|_| std::array::from_fn(|c| base[c].saturating_add(noise(&mut seed) / 16)));
            assert!(miss(&block, &unpack(&encode(&block))) < 6.0);
        }
        // The worst there is: every pixel another color.
        let wild: Block = std::array::from_fn(|_| std::array::from_fn(|_| noise(&mut seed)));
        assert!(miss(&wild, &unpack(&encode(&wild))) < 90.0);
    }

    #[test]
    fn the_small_picture_is_packed_as_bc1() {
        let ramp: Block = std::array::from_fn(|i| [(240 - i * 9) as u8, (90 + i * 3) as u8, 40, 255]);
        for block in [ramp, [[255, 0, 0, 255]; 16], [[0; 4]; 16]] {
            let mut out = [0u8; 64];
            bcdec_rs::bc1(&encode_bc1(&block), &mut out, 16);
            for (p, q) in block.iter().zip(out.as_chunks::<4>().0) {
                assert!((0..3).all(|c| p[c].abs_diff(q[c]) <= 22), "{p:?} {q:?}");
            }
        }
    }
}
