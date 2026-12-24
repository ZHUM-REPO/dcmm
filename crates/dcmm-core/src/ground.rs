//! Where on a model its textures lie: the model's triangles, drawn flat on
//! the texture. Patterns need it, because they belong to the model and not to
//! the picture.
//!
//! Often several pieces of a model share one spot of a texture: both sleeves,
//! the two sides of a gun, all the buttons. Such a spot has one pattern, so
//! one of the pieces says what it is and lends its place to the others. The
//! preview shows them with the place they are lent, or a pattern would look
//! different there from what is saved.
//!
//! On some textures so many pieces lie across each other that hardly any has
//! a spot of its own: strands of hair, strips of metal for all edges of a
//! gun. A pattern lies flat on those, as on a sheet. And a small piece of
//! cloth or wood that is repeated all over a coat or a door has no room for
//! a pattern at all.

use crate::mesh::{Mesh, VERTEX_BYTES};
use std::collections::HashMap;
use std::ops::Range;

pub type Place = [f32; 3];

/// How many pixels around a piece of the texture get the places of its rim.
/// The game mixes neighboring pixels, also across the rim.
const RIM: usize = 8;

/// Nothing of the model lies there.
const NOWHERE: Place = [f32::NAN; 3];

/// Pixels in a row of the small picture that says which piece has which spot.
const SKETCH: usize = 512;

/// Of two pieces on one spot the one further this way has it. Nothing on a
/// model stands exactly across this direction, and of a sleeve and its mirror
/// image always the same side wins.
const WAY: Place = [0.29, 0.91, 0.3];

#[derive(Debug, Clone, PartialEq)]
pub struct Triangle {
    /// Where its corners are on the texture; 0 to 1 is once across it.
    pub flat: [[f32; 2]; 3],
    /// Where they are on the model.
    pub place: [Place; 3],
}

/// A texture that is a sheet by itself: where its middle is on the model, and
/// how much of the model it is as wide as; 0 if that is not enough for a
/// pattern.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sheet {
    pub middle: Place,
    pub side: f32,
}

/// The smallest side of a sheet that can have a pattern.
const LEAST_SIDE: f32 = 8.0;

/// Where a texture lies on a model.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Ground {
    pub sheet: Option<Sheet>,
    /// How much of the model the texture is as wide as.
    pub side: f32,
    /// Where two lie on one spot, the later one has it.
    pub triangles: Vec<Triangle>,
    /// How far down and up the whole model reaches.
    pub span: (f32, f32),
    /// Both sides of the model are to look alike.
    pub mirrored: bool,
}

impl Ground {
    /// The places of the pixels in some rows of a texture, `None` where
    /// nothing of the model is near.
    pub fn rows(&self, (width, height): (usize, usize), rows: Range<usize>) -> Vec<Option<Place>> {
        if let Some(Sheet { middle: [x, y, z], side }) = self.sheet {
            if side <= 0.0 {
                return vec![None; width * rows.len()];
            }
            let of = |i: usize, count: usize| (i as f32 + 0.5) / count as f32 - 0.5;
            return rows.flat_map(|v| (0..width).map(move |u| Some([x, y + of(u, width) * side, z - of(v, height) * side]))).collect();
        }
        let wide = rows.start.saturating_sub(RIM)..(rows.end + RIM).min(height);
        let mut places = vec![NOWHERE; width * wide.len()];
        for t in &self.triangles {
            draw(&t.flat, (width, height), &wide, |i, share| places[i] = mixed(&t.place, share));
        }
        spread(&mut places, width);
        let from = (rows.start - wide.start) * width;
        places[from..from + width * rows.len()].iter().map(|p| (!p[0].is_nan()).then_some(self.seen(*p))).collect()
    }

    /// The place as a pattern takes it.
    fn seen(&self, [x, y, z]: Place) -> Place {
        [x, if self.mirrored { y.abs() } else { y }, z]
    }
}

fn mixed(place: &[Place; 3], share: [f32; 3]) -> Place {
    std::array::from_fn(|i| place[0][i] * share[0] + place[1][i] * share[1] + place[2][i] * share[2])
}

/// Draws a triangle: `put` gets each pixel of `rows` it covers, counted from
/// the first row, and how near the pixel is to each corner.
fn draw(flat: &[[f32; 2]; 3], (width, height): (usize, usize), rows: &Range<usize>, mut put: impl FnMut(usize, [f32; 3])) {
    let least = |i: usize| flat.iter().map(|c| c[i]).fold(f32::INFINITY, f32::min);
    let most = |i: usize| flat.iter().map(|c| c[i]).fold(f32::NEG_INFINITY, f32::max);
    let (left, right, top, bottom) = (least(0), most(0), least(1), most(1));
    // A piece that goes many times around is no picture with places of its own.
    if !(right - left <= 4.0 && bottom - top <= 4.0) || ![left, right, top, bottom].iter().all(|v| v.abs() < 1.0e4) {
        return;
    }
    // The texture goes on and on in both directions, and so may the triangle.
    for v in top.floor() as i32..=bottom.floor() as i32 {
        for u in left.floor() as i32..=right.floor() as i32 {
            let corners = flat.map(|c| [(c[0] - u as f32) * width as f32 - 0.5, (c[1] - v as f32) * height as f32 - 0.5]);
            fill(corners, width, rows, &mut put);
        }
    }
}

fn fill([a, b, c]: [[f32; 2]; 3], width: usize, rows: &Range<usize>, put: &mut impl FnMut(usize, [f32; 3])) {
    let double = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    if double == 0.0 {
        return;
    }
    let span = |i: usize, low: usize, high: usize| {
        let least = a[i].min(b[i]).min(c[i]).ceil().max(low as f32);
        let most = a[i].max(b[i]).max(c[i]).floor().min(high as f32 - 1.0);
        (least <= most).then_some((least as usize, most as usize))
    };
    let (Some((left, right)), Some((top, bottom))) = (span(0, 0, width), span(1, rows.start, rows.end)) else { return };
    for y in top..=bottom {
        for x in left..=right {
            let p = [x as f32, y as f32];
            let part = |m: [f32; 2], n: [f32; 2]| ((m[0] - p[0]) * (n[1] - p[1]) - (m[1] - p[1]) * (n[0] - p[0])) / double;
            let share = [part(b, c), part(c, a), part(a, b)];
            // A little more than the triangle, so that no gap is left between two.
            if share.iter().all(|s| *s >= -0.001) {
                put((y - rows.start) * width + x, share);
            }
        }
    }
}

/// A texture on the parts of a model that wear it.
#[derive(Debug, Default)]
pub struct Lay {
    pub triangles: Vec<Triangle>,
    /// Pieces whose spot another one has: mesh, part, vertex, and the place it is lent.
    pub lent: Vec<(usize, usize, u32, Place)>,
    /// It is a sheet by itself, and nothing above counts.
    pub sheet: Option<Sheet>,
    /// How much of the model the texture is as wide as.
    pub side: f32,
    /// How large all of it is on the model, and how much of it is there once
    /// more as in a mirror.
    pub area: f32,
    pub twice: f32,
}

/// Triangles that hang together, on the model as well as on the texture.
struct Piece {
    mesh: usize,
    part: usize,
    triangles: Vec<[u32; 3]>,
}

fn corner(mesh: &Mesh, i: u32) -> ([f32; 2], Place) {
    let v = &mesh.vertices[i as usize * VERTEX_BYTES..][..VERTEX_BYTES];
    let f = |at: usize| f32::from_le_bytes([v[at], v[at + 1], v[at + 2], v[at + 3]]);
    ([f(16), f(20)], [f(0), f(4), f(8)])
}

fn pieces(meshes: &[Mesh], parts: &[(usize, usize)]) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::new();
    for &(at, number) in parts {
        let mesh = &meshes[at];
        let Some(part) = mesh.parts.get(number) else { continue };
        let corners = mesh.indices.get(part.first as usize..(part.first + part.count) as usize).unwrap_or_default();
        let triangles = corners.as_chunks::<3>().0;
        // Each vertex points to another one of its piece, the last one to itself.
        let mut next: Vec<u32> = (0..(mesh.vertices.len() / VERTEX_BYTES) as u32).collect();
        fn last(next: &mut [u32], mut v: u32) -> u32 {
            while next[v as usize] != v {
                next[v as usize] = next[next[v as usize] as usize];
                v = next[v as usize];
            }
            v
        }
        for t in triangles {
            let end = last(&mut next, t[0]);
            for v in [t[1], t[2]] {
                let other = last(&mut next, v);
                next[other as usize] = end;
            }
        }
        let mut of: HashMap<u32, usize> = HashMap::new();
        for t in triangles {
            let i = *of.entry(last(&mut next, t[0])).or_insert_with(|| {
                out.push(Piece { mesh: at, part: number, triangles: Vec::new() });
                out.len() - 1
            });
            out[i].triangles.push(*t);
        }
    }
    out
}

/// How large a triangle is.
fn area(p: [Place; 3]) -> f32 {
    let (a, b): (Place, Place) = (std::array::from_fn(|i| p[1][i] - p[0][i]), std::array::from_fn(|i| p[2][i] - p[0][i]));
    let c = [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt() / 2.0
}

/// Twice how large a triangle is on the texture.
fn spread_of(flat: [[f32; 2]; 3]) -> f32 {
    ((flat[1][0] - flat[0][0]) * (flat[2][1] - flat[0][1]) - (flat[1][1] - flat[0][1]) * (flat[2][0] - flat[0][0])).abs()
}

/// Above this many layers of pieces on the texture it is a sheet, ...
const MOST_LAYERS: f32 = 3.0;
/// ... and if this much of the model shows what belongs to other pieces.
const MOST_STRANGE: f32 = 0.2;

/// Spreads a texture out on the parts that wear it, given as mesh and part.
pub fn lay(meshes: &[Mesh], parts: &[(usize, usize)]) -> Lay {
    let mut pieces = pieces(meshes, parts);
    // How large it is on the model and on the texture, and where its middle is.
    let (mut whole, mut layers, mut middle) = (0.0f32, 0.0f32, [0.0f32; 3]);
    for piece in &pieces {
        for t in &piece.triangles {
            let t = t.map(|v| corner(&meshes[piece.mesh], v));
            let (size, flat) = (area(t.map(|c| c.1)), spread_of(t.map(|c| c.0)) / 2.0);
            if size.is_finite() && flat.is_finite() {
                whole += size;
                layers += flat;
                (0..3).for_each(|i| middle[i] += (t[0].1[i] + t[1].1[i] + t[2].1[i]) / 3.0 * size);
            }
        }
    }
    let side = (whole / layers.max(f32::MIN_POSITIVE)).sqrt().min(1000.0);
    // Where all of a part wears the same pixel there is no room, either.
    let room = side >= LEAST_SIDE && layers > 0.001;
    let sheet = Sheet { middle: middle.map(|v| v / whole.max(f32::MIN_POSITIVE)), side: if room { side } else { 0.0 } };
    let as_sheet = Lay { sheet: Some(sheet), side: sheet.side, area: whole, ..Lay::default() };
    if layers > MOST_LAYERS {
        return as_sheet;
    }
    pieces.sort_by_cached_key(|p| {
        let sum: f64 = p.triangles.iter().flatten().map(|v| corner(&meshes[p.mesh], *v).1.iter().zip(WAY).map(|(a, b)| f64::from(a * b)).sum::<f64>()).sum();
        // In steps, because numbers with a point have no order of their own.
        (sum / (p.triangles.len() * 3) as f64 * 1000.0) as i64
    });
    let mut owner = vec![u32::MAX; SKETCH * SKETCH];
    let mut places = vec![NOWHERE; SKETCH * SKETCH];
    let mut out = Lay { side, area: whole, ..Lay::default() };
    for (i, piece) in pieces.iter().enumerate() {
        for t in &piece.triangles {
            let t = t.map(|v| corner(&meshes[piece.mesh], v));
            let t = Triangle { flat: t.map(|c| c.0), place: t.map(|c| c.1) };
            draw(&t.flat, (SKETCH, SKETCH), &(0..SKETCH), |at, share| {
                owner[at] = i as u32;
                places[at] = mixed(&t.place, share);
            });
            out.triangles.push(t);
        }
    }
    let spot = |flat: [f32; 2], count: usize| flat.map(|v| ((v.rem_euclid(1.0) * count as f32).round() as usize) % count);
    let mut known: HashMap<u32, HashMap<[usize; 2], Place>> = HashMap::new();
    // How much of the model shows a place that is not the one it is painted with.
    let mut strange = 0.0;
    for (i, piece) in pieces.iter().enumerate() {
        let mesh = &meshes[piece.mesh];
        let middle = |t: &[u32; 3]| {
            let f = t.map(|v| corner(mesh, v).0);
            let [x, y] = [0, 1].map(|k| ((f[0][k] + f[1][k] + f[2][k]) / 3.0).rem_euclid(1.0) * SKETCH as f32).map(|v| (v as usize).min(SKETCH - 1));
            (y * SKETCH + x, spread_of(f))
        };
        // Who has most of the spots it lies on.
        let mut votes: HashMap<u32, f32> = HashMap::new();
        for (at, size) in piece.triangles.iter().map(middle).filter(|(at, _)| owner[*at] != u32::MAX) {
            *votes.entry(owner[at]).or_default() += size;
        }
        let winner = votes.into_iter().max_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0))).map_or(i as u32, |v| v.0);
        let mut lent: HashMap<u32, Place> = HashMap::new();
        if winner != i as u32 {
            let theirs = known.entry(winner).or_insert_with(|| {
                let from = &pieces[winner as usize];
                from.triangles.iter().flatten().map(|v| corner(&meshes[from.mesh], *v)).map(|(flat, place)| (spot(flat, 8192), place)).collect()
            });
            for v in piece.triangles.iter().flatten() {
                let flat = corner(mesh, *v).0;
                let Some(place) = theirs.get(&spot(flat, 8192)).copied().or_else(|| near(&owner, &places, winner, flat)) else {
                    // One that lies there only in part keeps its own places.
                    lent.clear();
                    break;
                };
                lent.insert(*v, place);
            }
        }
        for t in &piece.triangles {
            let own = t.map(|v| corner(mesh, v).1);
            let shown = t.map(|v| lent.get(&v).copied().unwrap_or_else(|| corner(mesh, v).1));
            let painted = places[middle(t).0];
            // How far the middle of a triangle is from there; no number if nothing is painted there at all.
            let apart = |of: [Place; 3], mirrored: bool| -> f32 {
                let seen = |[x, y, z]: Place| [x, if mirrored { y.abs() } else { y }, z];
                let (here, there) = (seen(mixed(&of, [1.0 / 3.0; 3])), seen(painted));
                (0..3).map(|k| (here[k] - there[k]).abs()).sum()
            };
            if apart(own, false) > 2.0 && apart(own, true) < 2.0 {
                out.twice += 2.0 * area(own);
            }
            let off = apart(shown, true);
            if off.is_nan() || off > 2.0 {
                strange += area(own);
            }
        }
        out.lent.extend(lent.into_iter().map(|(v, place)| (piece.mesh, piece.part, v, place)));
    }
    if strange > whole * MOST_STRANGE {
        return as_sheet;
    }
    out
}

/// The place `who` has nearest to a spot.
fn near(owner: &[u32], places: &[Place], who: u32, flat: [f32; 2]) -> Option<Place> {
    let [x, y] = flat.map(|v| (v.rem_euclid(1.0) * SKETCH as f32) as i32);
    let mut best: Option<(i32, Place)> = None;
    for dy in -3..=3i32 {
        for dx in -3..=3i32 {
            let [nx, ny] = [x + dx, y + dy].map(|v| v.rem_euclid(SKETCH as i32) as usize);
            let (at, far) = (ny * SKETCH + nx, dx * dx + dy * dy);
            if owner[at] == who && best.is_none_or(|(b, _)| far < b) {
                best = Some((far, places[at]));
            }
        }
    }
    best.map(|b| b.1)
}

/// Gives pixels near a drawn one its place: the nearest one's, as good as.
fn spread(places: &mut [Place], width: usize) {
    if width == 0 {
        return;
    }
    let height = places.len() / width;
    // How far right and down the pixel is that lends its place.
    const FAR: (i16, i16) = (i16::MAX, i16::MAX);
    let mut from: Vec<(i16, i16)> = places.iter().map(|p| if p[0].is_nan() { FAR } else { (0, 0) }).collect();
    let long = |(x, y): (i16, i16)| if (x, y) == FAR { i32::MAX } else { i32::from(x) * i32::from(x) + i32::from(y) * i32::from(y) };
    let ask = |from: &mut Vec<(i16, i16)>, x: usize, y: usize, dx: isize, dy: isize| {
        let (Some(nx), Some(ny)) = (x.checked_add_signed(dx).filter(|v| *v < width), y.checked_add_signed(dy).filter(|v| *v < height)) else { return };
        let other = from[ny * width + nx];
        if other == FAR {
            return;
        }
        let way = (other.0 + dx as i16, other.1 + dy as i16);
        if long(way) < long(from[y * width + x]) {
            from[y * width + x] = way;
        }
    };
    for y in 0..height {
        for x in 0..width {
            for (dx, dy) in [(-1, 0), (0, -1), (-1, -1), (1, -1)] {
                ask(&mut from, x, y, dx, dy);
            }
        }
        for x in (0..width).rev() {
            ask(&mut from, x, y, 1, 0);
        }
    }
    for y in (0..height).rev() {
        for x in (0..width).rev() {
            for (dx, dy) in [(1, 0), (0, 1), (1, 1), (-1, 1)] {
                ask(&mut from, x, y, dx, dy);
            }
        }
        for x in 0..width {
            ask(&mut from, x, y, -1, 0);
        }
    }
    let rim = (RIM * RIM) as i32;
    for (i, way) in from.iter().enumerate() {
        if *way != (0, 0) && long(*way) <= rim {
            let at = i.checked_add_signed(isize::from(way.1) * width as isize + isize::from(way.0));
            // Only pixels that were drawn lend theirs, so the order does not matter.
            if let Some(place) = at.map(|at| places[at]) {
                places[i] = place;
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod testing {
    use super::*;

    /// Squares of four vertices, each at a spot of the texture and at two
    /// opposite corners on the model, standing upright along y.
    pub fn mesh(squares: &[([[f32; 2]; 2], [Place; 2])]) -> Mesh {
        let mut mesh = Mesh { name: "m".into(), mask: 1, vertices: Vec::new(), bones: Vec::new(), indices: Vec::new(), parts: Vec::new() };
        for ([[u0, v0], [u1, v1]], [a, b]) in squares {
            let first = (mesh.vertices.len() / VERTEX_BYTES) as u32;
            for (flat, place) in [([u0, v0], [a[0], a[1], a[2]]), ([u1, v0], [b[0], b[1], a[2]]), ([u1, v1], [b[0], b[1], b[2]]), ([u0, v1], [a[0], a[1], b[2]])] {
                mesh.vertices.extend(place.iter().flat_map(|v| v.to_le_bytes()));
                mesh.vertices.extend([0; 4]);
                mesh.vertices.extend(flat.iter().flat_map(|v| v.to_le_bytes()));
                mesh.vertices.extend([255; 4]);
            }
            mesh.indices.extend([0, 1, 2, 0, 2, 3].map(|i| first + i));
        }
        mesh.parts.push(crate::mesh::Part { material: "x.vmat".into(), first: 0, count: mesh.indices.len() as u32, tint: [1.0; 4] });
        mesh
    }
}

#[cfg(test)]
mod tests {
    use super::testing::mesh;
    use super::*;

    /// A square of two triangles from one corner of the texture to another;
    /// on the model it is ten times as large and lies at x = 5.
    fn square(from: [f32; 2], to: [f32; 2]) -> Vec<Triangle> {
        let corner = |u: f32, v: f32| ([u, v], [5.0, u * 10.0, v * 10.0]);
        let (a, b, c, d) = (corner(from[0], from[1]), corner(to[0], from[1]), corner(to[0], to[1]), corner(from[0], to[1]));
        [[a, b, c], [a, c, d]].map(|t| Triangle { flat: t.map(|c| c.0), place: t.map(|c| c.1) }).to_vec()
    }

    fn near(a: Option<Place>, b: Place) -> bool {
        a.is_some_and(|a| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.02))
    }

    #[test]
    fn each_pixel_gets_the_place_that_lies_on_it() {
        let ground = Ground { triangles: square([0.25, 0.25], [0.5, 0.75]), ..Ground::default() };
        let side = 64;
        let all = ground.rows((side, side), 0..side);
        let at = |x: usize, y: usize| all[y * side + x];
        // The middle of a pixel counts.
        assert!(near(at(20, 30), [5.0, 20.5 / 6.4, 30.5 / 6.4]), "{:?}", at(20, 30));
        assert!(near(at(16, 16), [5.0, 16.5 / 6.4, 16.5 / 6.4]) && near(at(31, 47), [5.0, 31.5 / 6.4, 47.5 / 6.4]));
        // Around it the rim is lent, and further away there is nothing.
        assert!(near(at(12, 30), [5.0, 16.5 / 6.4, 30.5 / 6.4]), "{:?}", at(12, 30));
        assert!(near(at(35, 51), [5.0, 31.5 / 6.4, 47.5 / 6.4]), "{:?}", at(35, 51));
        assert_eq!((at(5, 30), at(50, 50), at(0, 0)), (None, None, None));
        // The same in pieces, whatever lies on the edge between them.
        for (from, to) in [(0, 13), (13, 20), (20, 64)] {
            assert_eq!(ground.rows((side, side), from..to), all[from * side..to * side]);
        }
    }

    #[test]
    fn what_goes_over_the_edge_comes_in_on_the_other_side() {
        let ground = Ground { triangles: square([0.75, -0.25], [1.25, 0.25]), ..Ground::default() };
        let all = ground.rows((16, 16), 0..16);
        let at = |x: usize, y: usize| all[y * 16 + x];
        assert!(near(at(14, 1), [5.0, 14.5 / 1.6, 1.5 / 1.6]) && near(at(1, 1), [5.0, 17.5 / 1.6, 1.5 / 1.6]) && near(at(14, 14), [5.0, 14.5 / 1.6, -1.5 / 1.6]), "{:?} {:?} {:?}", at(14, 1), at(1, 1), at(14, 14));
        // Broken numbers and pieces far too large are passed over.
        let bad = |flat: [[f32; 2]; 3]| Ground { triangles: vec![Triangle { flat, place: [[0.0; 3]; 3] }], ..Ground::default() };
        for flat in [[[f32::NAN, 0.0], [1.0, 0.0], [0.0, 1.0]], [[0.0, 0.0], [900.0, 0.0], [0.0, 1.0]], [[0.1, 0.1], [0.1, 0.1], [0.1, 0.1]], [[1.0e9, 0.0], [1.0e9, 1.0], [1.0e9, 1.0]]] {
            assert!(bad(flat).rows((8, 8), 0..8).iter().all(Option::is_none));
        }
        assert!(Ground::default().rows((0, 0), 0..0).is_empty());
    }

    const SPOT: [[f32; 2]; 2] = [[0.1, 0.1], [0.4, 0.6]];

    #[test]
    fn of_two_pieces_on_one_spot_one_lends_its_place_to_the_other() {
        // Three guns side by side, the middle one written last; one of them lies a texture further.
        let further = SPOT.map(|[u, v]| [u + 1.0, v]);
        let own = [[0.6, 0.1], [0.9, 0.3]];
        let m = mesh(&[(SPOT, [[0.0, 20.0, 0.0], [5.0, 20.0, 5.0]]), (own, [[0.0, 0.0, 9.0], [5.0, 0.0, 14.0]]), (further, [[0.0, -12.0, 0.0], [5.0, -12.0, 5.0]]), (SPOT, [[0.0, 3.0, 0.0], [5.0, 3.0, 5.0]])]);
        let lay = lay(std::slice::from_ref(&m), &[(0, 0)]);
        let mut lent: Vec<(u32, Place)> = lay.lent.iter().map(|(mesh, part, v, place)| { assert_eq!((*mesh, *part), (0, 0)); (*v, *place) }).collect();
        lent.sort_by_key(|l| l.0);
        let left = [[0.0, 20.0, 0.0], [5.0, 20.0, 0.0], [5.0, 20.0, 5.0], [0.0, 20.0, 5.0]];
        assert_eq!(lent, [left, left].concat().into_iter().enumerate().map(|(i, p)| (8 + i as u32, p)).collect::<Vec<_>>());
        assert_eq!((lay.triangles.len(), lay.area, lay.twice), (8, 100.0, 0.0));
        // What is painted is what the lent places say.
        let ground = Ground { triangles: lay.triangles, ..Ground::default() };
        let all = ground.rows((40, 40), 0..40);
        assert!(near(all[14 * 40 + 10], [(10.5 / 40.0 - 0.1) / 0.3 * 5.0, 20.0, (14.5 / 40.0 - 0.1) / 0.5 * 5.0]), "{:?}", all[14 * 40 + 10]);
    }

    #[test]
    fn a_texture_many_pieces_share_is_a_sheet() {
        // Five strands on the same strip, each a little further along it.
        let strands: Vec<_> = (0..5).map(|i| ([[0.1 + 0.1 * i as f32, 0.0], [0.5 + 0.1 * i as f32, 1.0]], [[i as f32 * 9.0, 4.0, 70.0], [i as f32 * 9.0 + 8.0, 4.0, 90.0]])).collect();
        let lay = |m: &Mesh| lay(std::slice::from_ref(m), &[(0, 0)]);
        let hair = lay(&mesh(&strands));
        let sheet = hair.sheet.unwrap();
        assert!((sheet.side - 20.0).abs() < 0.1 && near(Some(sheet.middle), [22.0, 4.0, 80.0]) && hair.lent.is_empty() && hair.triangles.is_empty(), "{sheet:?}");
        // The pattern goes over it as over a wall.
        let ground = Ground { sheet: Some(sheet), ..Ground::default() };
        let all = ground.rows((10, 10), 2..4);
        assert!(all.len() == 20 && near(all[0], [22.0, -5.0, 85.0]) && near(all[19], [22.0, 13.0, 83.0]), "{:?} {:?}", all[0], all[19]);
        // Cloth that is repeated every two units has no room for one.
        let coat = lay(&mesh(&[([[0.0, 0.0], [20.0, 10.0]], [[0.0; 3], [40.0, 0.0, 20.0]])]));
        assert_eq!(coat.sheet.map(|s| s.side), Some(0.0));
        assert!(Ground { sheet: coat.sheet, ..Ground::default() }.rows((4, 4), 0..4).iter().all(Option::is_none));
        // Nor is there any if all of it wears one pixel.
        assert_eq!(lay(&mesh(&[([[0.5, 0.5], [0.5, 0.5]], [[0.0; 3], [4.0, 0.0, 4.0]])])).sheet.map(|s| s.side), Some(0.0));
    }

    #[test]
    fn a_mirror_image_is_told_from_a_copy() {
        let sleeves = mesh(&[(SPOT, [[0.0, 10.0, 0.0], [0.0, 15.0, 5.0]]), (SPOT, [[0.0, -10.0, 0.0], [0.0, -15.0, 5.0]])]);
        let lay = lay(std::slice::from_ref(&sleeves), &[(0, 0)]);
        assert_eq!((lay.lent.len(), lay.area, lay.twice), (4, 50.0, 50.0));
        assert!(lay.lent.iter().all(|(_, _, v, place)| *v >= 4 && place[1] >= 10.0));
        let ground = Ground { triangles: vec![Triangle { flat: [[0.0, 0.0], [2.0, 0.0], [0.0, 2.0]], place: [[1.0, -3.0, 2.0]; 3] }], mirrored: true, ..Ground::default() };
        assert!(near(ground.rows((8, 8), 0..8)[9], [1.0, 3.0, 2.0]));
    }

    #[test]
    fn what_lies_on_another_piece_only_in_part_keeps_its_own_place() {
        let m = mesh(&[(SPOT, [[0.0, 20.0, 0.0], [5.0, 20.0, 5.0]]), ([[0.0, 0.05], [0.35, 0.65]], [[0.0, -20.0, 0.0], [5.0, -20.0, 5.0]])]);
        assert!(lay(std::slice::from_ref(&m), &[(0, 0)]).lent.is_empty());
        // Nothing, broken numbers and parts that are not there.
        let bad = mesh(&[([[f32::NAN, 0.0], [1.0, 1.0]], [[f32::NAN; 3], [1.0; 3]])]);
        assert!(lay(std::slice::from_ref(&bad), &[(0, 0), (0, 7)]).lent.is_empty() && lay(&[], &[]).triangles.is_empty());
    }
}
