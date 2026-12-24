//! Patterns: stripes, camouflage, marble and so on, which take the place of
//! one new color. A pattern says for each place on the model which of its
//! colors is there. Places are those of the model itself, not of its flat
//! textures, so a pattern goes on over the seams and is as large on the arm
//! as on the back.
//!
//! The preview's drawing program does the same (`src/lib/patterns.ts`), and
//! whatever changes here changes there; an interface check compares the two.
//! So everything is made of what both can do alike: whole numbers that are
//! mixed up, and simple sums.

use serde::{Deserialize, Serialize};

/// The most colors a pattern has, with the first one.
pub const MAX_COLORS: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    /// From one color to the next, from the feet to the head.
    Fade,
    Stripes,
    Tiger,
    Camo,
    Spots,
    Dots,
    Marble,
    Liquid,
    Galaxy,
    Cracks,
    Checks,
    Pixels,
}

/// In the order of their numbers in the drawing program.
pub const KINDS: [Kind; 12] =
    [Kind::Fade, Kind::Stripes, Kind::Tiger, Kind::Camo, Kind::Spots, Kind::Dots, Kind::Marble, Kind::Liquid, Kind::Galaxy, Kind::Cracks, Kind::Checks, Kind::Pixels];

impl Kind {
    /// How large its pieces are, in the units of a model (a hero is about 75
    /// of them tall).
    fn unit(self) -> f32 {
        match self {
            Kind::Fade => 1.0,
            Kind::Stripes => 9.0,
            Kind::Tiger => 7.0,
            Kind::Camo => 9.0,
            Kind::Spots => 5.0,
            Kind::Dots => 4.0,
            Kind::Marble => 12.0,
            Kind::Liquid => 12.0,
            Kind::Galaxy => 10.0,
            Kind::Cracks => 7.0,
            Kind::Checks => 6.0,
            Kind::Pixels => 3.0,
        }
    }
}

type Place = [f32; 3];

/// Which color is in a place: from the first to the second by the share.
pub type Mix = (usize, usize, f32);

/// Mixes up a cell's numbers so that nothing regular is left of them.
fn mixed(cell: [i32; 3], seed: u32) -> u32 {
    let [x, y, z] = cell.map(|v| v as u32);
    let mut h = x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA77) ^ z.wrapping_mul(0xC2B2_AE3D) ^ seed.wrapping_mul(0x27D4_EB2F);
    h = (h ^ h >> 15).wrapping_mul(0x2C1B_3C6D);
    h = (h ^ h >> 12).wrapping_mul(0x297A_2D39);
    h ^ h >> 15
}

/// A number from 0 to 1 that belongs to a cell.
fn chance(cell: [i32; 3], seed: u32) -> f32 {
    (mixed(cell, seed) >> 8) as f32 / 16_777_216.0
}

fn smooth(from: f32, to: f32, v: f32) -> f32 {
    let t = ((v - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn floor(p: Place) -> ([i32; 3], Place) {
    let low = p.map(f32::floor);
    (low.map(|v| v as i32), std::array::from_fn(|i| p[i] - low[i]))
}

/// Numbers from 0 to 1 that change softly from place to place.
fn noise(p: Place, seed: u32) -> f32 {
    let (c, t) = floor(p);
    let t = t.map(|v| v * v * (3.0 - 2.0 * v));
    let at = |x: i32, y: i32, z: i32| chance([c[0].wrapping_add(x), c[1].wrapping_add(y), c[2].wrapping_add(z)], seed);
    let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let row = |y: i32, z: i32| mix(at(0, y, z), at(1, y, z), t[0]);
    let side = |z: i32| mix(row(0, z), row(1, z), t[1]);
    mix(side(0), side(1), t[2])
}

/// The same with smaller bumps on the large ones.
fn clouds(p: Place, seed: u32) -> f32 {
    let more = |by: f32, on: f32| p.map(|v| v * by + on);
    noise(p, seed) * 0.55 + noise(more(2.03, 7.3), seed + 1) * 0.3 + noise(more(4.01, 3.1), seed + 2) * 0.15
}

/// Points strewn about, one for each cell: how far the nearest and the
/// second nearest are, and a number that belongs to the nearest.
fn points(p: Place, seed: u32) -> [f32; 3] {
    let (c, t) = floor(p);
    let (mut near, mut next, mut whose) = (9.0f32, 9.0f32, 0.0);
    for z in -1..=1 {
        for y in -1..=1 {
            for x in -1..=1 {
                let cell = [c[0].wrapping_add(x), c[1].wrapping_add(y), c[2].wrapping_add(z)];
                let d = [x as f32 + chance(cell, seed) - t[0], y as f32 + chance(cell, seed + 1) - t[1], z as f32 + chance(cell, seed + 2) - t[2]];
                let far = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
                if far < near {
                    (next, near, whose) = (near, far, chance(cell, seed + 3));
                } else if far < next {
                    next = far;
                }
            }
        }
    }
    [near.sqrt(), next.sqrt(), whose]
}

/// Turned a little, so that straight pieces do not lie along the model's own.
fn turned([x, y, z]: Place) -> Place {
    [x * 0.8 + z * 0.6, y * 0.96 + (z * 0.8 - x * 0.6) * 0.28, (z * 0.8 - x * 0.6) * 0.96 - y * 0.28]
}

/// One color after the other, again and again. `soft`: how much of each is
/// already on the way to the next.
fn cycle(s: f32, count: usize, soft: f32) -> Mix {
    let k = s.floor();
    let n = count as f32;
    // A little more, because the drawing program may divide with a tiny error.
    let a = (k - (k / n + 0.001).floor() * n).min(n - 1.0) as usize;
    (a, (a + 1) % count, smooth(1.0 - soft, 1.0, s - k))
}

/// One of `count` by a number from 0 to 1.
fn pick(chance: f32, count: usize) -> usize {
    ((chance * count as f32) as usize).min(count - 1)
}

/// Which colors of a pattern are in a place of the model. `count`: how many
/// it has, `size`: 1 as usual, `low` and `high`: from where to where the
/// model reaches.
pub fn at(kind: Kind, place: Place, count: usize, size: f32, (low, high): (f32, f32)) -> Mix {
    if count < 2 {
        return (0, 0, 0.0);
    }
    if kind == Kind::Fade {
        let t = ((place[2] - low) / (high - low).max(1.0)).clamp(0.0, 1.0) / size;
        let up = 1.0 - (t - (t / 2.0).floor() * 2.0 - 1.0).abs();
        let v = up * (count - 1) as f32;
        let a = v.floor().min((count - 2) as f32);
        return (a as usize, a as usize + 1, v - a);
    }
    let unit = kind.unit() * size;
    let p = place.map(|v| v / unit);
    let scaled = |by: f32, on: f32| p.map(|v| v * by + on);
    match kind {
        Kind::Fade => (0, 0, 0.0),
        Kind::Stripes => cycle((p[2] + p[0] * 0.35 + p[1] * 0.35) * count as f32, count, 0.06),
        Kind::Tiger => {
            let s = p[2] + p[0] * 0.3 + (noise(scaled(0.7, 0.0), 1) * 2.0 - 1.0) * 1.1;
            let k = s.floor();
            let f = ((s - k) - 0.5).abs() * 2.0;
            let thick = 0.2 + 0.5 * noise(scaled(0.5, 9.0), 2);
            let stripe = 1 + pick(chance([k as i32, 0, 0], 3), count - 1);
            (0, stripe, 1.0 - smooth(thick - 0.06, thick + 0.06, f))
        }
        Kind::Camo => {
            // Each color lies on those before it: the second on half of the
            // first, the third on a third of both, so that all get the same.
            let mut out = (0, 0, 0.0);
            for i in 1..count {
                let v = clouds(scaled(1.0, i as f32 * 17.0), i as u32 * 8);
                let edge = [0.5, 0.554, 0.583][i - 1];
                let w = smooth(edge - 0.01, edge + 0.01, v);
                if w > 0.0 {
                    let under = if out.2 > 0.5 { out.1 } else { out.0 };
                    out = (under, i, w);
                }
            }
            out
        }
        Kind::Spots => {
            let [near, _, whose] = points(p, 4);
            let r = 0.3 + 0.2 * whose;
            // With three colors a rim around each spot, with four spots of two colors.
            let spot = if count == 4 && whose > 0.5 { 3 } else { 1 };
            if count == 2 {
                (0, 1, 1.0 - smooth(r - 0.03, r + 0.03, near))
            } else if near < r * 0.8 {
                (2, spot, 1.0 - smooth(r * 0.6 - 0.03, r * 0.6 + 0.03, near))
            } else {
                (0, 2, 1.0 - smooth(r - 0.03, r + 0.03, near))
            }
        }
        Kind::Dots => {
            let q = turned(p);
            let (c, t) = floor(q);
            let d = t.map(|v| v - 0.5);
            let far = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
            (0, 1 + pick(chance(c, 5), count - 1), 1.0 - smooth(0.36, 0.42, far))
        }
        Kind::Marble => {
            let s = p[2] * 0.6 + p[0] * 0.4 + clouds(scaled(0.9, 0.0), 6) * 4.0;
            let k = s.floor();
            let f = s - k;
            // The vein lies between two bands, which may have different colors.
            let vein = 1.0 - smooth(0.02, 0.3, f.min(1.0 - f) * 2.0);
            let bands = count - 1;
            let band = pick(chance([k as i32, 1, 0], 7), bands);
            (if band == 0 { 0 } else { band + 1 }, 1, vein * vein)
        }
        Kind::Liquid => cycle(clouds(scaled(0.6, 0.0), 8) * count as f32 * 2.5 + p[2] * 0.3, count, 1.0),
        Kind::Galaxy => {
            let [near, _, whose] = points(scaled(3.0, 0.0), 9);
            if near < 0.16 && whose > 0.35 {
                return (count - 1, count - 1, 0.0);
            }
            if count == 2 {
                return (0, 0, 0.0);
            }
            let v = smooth(0.25, 0.75, clouds(p, 10)) * (count - 2) as f32;
            let a = v.floor().min((count - 3) as f32);
            (a as usize, a as usize + 1, v - a)
        }
        Kind::Cracks => {
            let [near, next, whose] = points(p, 11);
            let ground = pick(whose, count - 1);
            (if ground == 0 { 0 } else { ground + 1 }, 1, 1.0 - smooth(0.03, 0.12, next - near))
        }
        Kind::Checks => {
            let (c, _) = floor(turned(p));
            let sum = i64::from(c[0]) + i64::from(c[1]) + i64::from(c[2]);
            let i = sum.rem_euclid(count as i64) as usize;
            (i, i, 0.0)
        }
        Kind::Pixels => {
            let (c, _) = floor(p);
            let i = pick(chance(c, 12), count);
            (i, i, 0.0)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TALL: (f32, f32) = (0.0, 75.0);

    #[test]
    fn every_pattern_uses_its_colors_and_no_others() {
        for kind in KINDS {
            for count in 1..=MAX_COLORS {
                let mut parts = [0u32; MAX_COLORS];
                for i in 0..20_000u32 {
                    let r = |s: u32| chance([i as i32, s as i32, 7], 99);
                    let place = [r(0) * 20.0 - 10.0, r(1) * 60.0 - 30.0, r(2) * 75.0];
                    let (a, b, w) = at(kind, place, count, 1.0, TALL);
                    assert!(a < count && b < count && (0.0..=1.0).contains(&w), "{kind:?} {count} {a} {b} {w}");
                    parts[if w > 0.5 { b } else { a }] += 1;
                }
                let least = parts[..count].iter().min().unwrap();
                assert!(*least > 150, "{kind:?} with {count} colors: {parts:?}");
            }
        }
    }

    #[test]
    fn a_fade_goes_from_the_feet_to_the_head() {
        let at = |z: f32, count: usize, size: f32| at(Kind::Fade, [0.0, 0.0, z], count, size, TALL);
        assert_eq!((at(0.0, 2, 1.0), at(75.0, 2, 1.0), at(37.5, 2, 1.0)), ((0, 1, 0.0), (0, 1, 1.0), (0, 1, 0.5)));
        assert_eq!((at(37.5, 3, 1.0), at(80.0, 3, 1.0), at(-5.0, 3, 1.0)), ((1, 2, 0.0), (1, 2, 1.0), (0, 1, 0.0)));
        // Half as large it goes up and down again.
        assert_eq!((at(37.5, 2, 0.5), at(75.0, 2, 0.5)), ((0, 1, 1.0), (0, 1, 0.0)));
    }

    #[test]
    fn the_size_makes_the_pieces_larger() {
        let changes = |size: f32| {
            let here = |i: i32| at(Kind::Checks, [i as f32 * 0.05, 3.0, 40.0], 2, size, TALL).0;
            (0..2000).filter(|i| here(*i) != here(i + 1)).count()
        };
        let (small, usual, large) = (changes(0.5), changes(1.0), changes(2.0));
        assert!(small > usual * 3 / 2 && usual > large * 3 / 2, "{small} {usual} {large}");
    }
}
