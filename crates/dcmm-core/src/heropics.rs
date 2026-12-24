//! The pictures the game's interface shows of a hero: the large card, also
//! hurt and gloating, the small portrait, the minimap icon, the narrow one at
//! the top of the screen, and the weapon. The game's list of heroes says
//! which files they are.

use crate::bc7;
use crate::preview::Sources;
use crate::resource::Resource;
use crate::texture::{self, Keep, Stored};
use crate::{kv3, repaint};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub const LIST: &str = "scripts/heroes.vdata_c";

/// What a picture is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Card,
    Hurt,
    Gloat,
    Small,
    Minimap,
    TopBar,
    Weapon,
}

/// Where the list of heroes names each picture.
const FIELDS: [(Kind, &[&str]); 7] = [
    (Kind::Card, &["m_strIconHeroCard"]),
    (Kind::Hurt, &["m_strIconHeroCardCritical"]),
    (Kind::Gloat, &["m_strIconHeroCardGloat"]),
    (Kind::Small, &["m_strIconImageSmall"]),
    (Kind::Minimap, &["m_strMinimapImage"]),
    (Kind::TopBar, &["m_strTopBarVertical"]),
    (Kind::Weapon, &["m_ShopStatDisplay", "m_eWeaponStatsDisplay", "m_strWeaponImage"]),
];

/// `file://{images}/heroes/haze_card.psd` is stored as
/// `panorama/images/heroes/haze_card_psd.vtex_c`.
fn stored_as(name: &str) -> Option<String> {
    let path = name.strip_prefix("file://{images}/")?.replace('\\', "/").to_ascii_lowercase();
    let (stem, kind) = path.rsplit_once('.')?;
    // Drawings (.svg) are another kind of file.
    matches!(kind, "psd" | "png" | "tga" | "jpg").then(|| format!("panorama/images/{stem}_{kind}.vtex_c"))
}

/// The files of a hero's pictures. `code` is the name the game has for the
/// hero (`haze`, `ghost` for Lady Geist).
pub fn files(game: &Sources, code: &str) -> Result<Vec<(Kind, String)>, String> {
    let bytes = game.get(&BTreeSet::from([LIST.to_string()])).remove(LIST).ok_or("the game's list of heroes was not found")?.1;
    let list = kv3::read(&Resource::parse(&bytes)?.block("DATA").ok_or("the game's list of heroes has no DATA block")?.data)?;
    let hero = list.at(&format!("hero_{code}"));
    let found: Vec<(Kind, String)> = FIELDS.iter().filter_map(|(kind, way)| Some((*kind, stored_as(way.iter().fold(hero, |at, name| at.at(name)).text())?))).collect();
    if found.is_empty() {
        return Err(format!("the game's list of heroes has no pictures of {code}"));
    }
    Ok(found)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub kind: Kind,
    pub path: String,
    pub width: u32,
    pub height: u32,
    /// It comes from a mod, not from the game.
    pub own: bool,
    /// Red, green, blue and opacity for each pixel, row by row.
    pub pixels: Vec<u8>,
}

/// Pictures a player chose for a hero.
#[derive(Debug, Clone, Default)]
pub struct PicturesRequest {
    pub hero: String,
    pub name: String,
    /// The new ones: red, green, blue and opacity of every pixel, in the size
    /// the game's picture has.
    pub pictures: Vec<(Kind, Vec<u8>)>,
    /// A picture of the mod for the library, as a data URL.
    pub cover: Option<String>,
    /// A mod made this way before, which gets the new ones.
    pub replace: Option<String>,
    /// What goes back to the game's own picture in it.
    pub drop: Vec<Kind>,
}

/// Reads the pictures. The first `own` sources are mods. One that is missing
/// or cannot be read is left out.
pub fn read(sources: &Sources, own: usize, files: &[(Kind, String)]) -> Vec<Picture> {
    let mut found = sources.get(&files.iter().map(|f| f.1.clone()).collect());
    files
        .iter()
        .filter_map(|(kind, path)| {
            let (from, bytes) = found.remove(path)?;
            match texture::read(&bytes, u32::MAX, Keep::Color) {
                Ok(p) => Some(Picture { kind: *kind, path: path.clone(), width: p.width, height: p.height, own: from < own, pixels: p.pixels }),
                Err(e) => {
                    log::warn!("hero pictures: {path} could not be read: {e}");
                    None
                }
            }
        })
        .collect()
}

/// The pictures as one block for the window: `DCMP`, the length of a JSON
/// list, the list, and the pixels it points into.
pub fn pack(pictures: &[Picture]) -> Vec<u8> {
    let mut at = 0;
    let list: Vec<serde_json::Value> = pictures
        .iter()
        .map(|p| {
            let entry = serde_json::json!({ "kind": p.kind, "path": p.path, "width": p.width, "height": p.height, "own": p.own, "at": at });
            at += p.pixels.len();
            entry
        })
        .collect();
    let mut json = serde_json::to_vec(&list).unwrap_or_default();
    json.resize(json.len().div_ceil(4) * 4, b' ');
    let mut out = Vec::with_capacity(8 + json.len() + at);
    out.extend_from_slice(b"DCMP");
    out.extend_from_slice(&(json.len() as u32).to_le_bytes());
    out.extend_from_slice(&json);
    for p in pictures {
        out.extend_from_slice(&p.pixels);
    }
    out
}

/// Half the size; see-through pixels do not darken the edge of the others.
pub(crate) fn half(pixels: &[u8], width: usize, height: usize) -> (Vec<u8>, usize, usize) {
    let (w, h) = ((width / 2).max(1), (height / 2).max(1));
    let mut out = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            let four = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(dx, dy)| ((2 * y + dy).min(height - 1) * width + (2 * x + dx).min(width - 1)) * 4);
            let alpha: u32 = four.iter().map(|at| u32::from(pixels[at + 3])).sum();
            for c in 0..3 {
                let weighted: u32 = four.iter().map(|at| u32::from(pixels[at + c]) * u32::from(pixels[at + 3])).sum();
                let plain: u32 = four.iter().map(|at| u32::from(pixels[at + c])).sum();
                out.push((weighted + alpha / 2).checked_div(alpha).unwrap_or(plain / 4) as u8);
            }
            out.push(((alpha + 2) / 4) as u8);
        }
    }
    (out, w, h)
}

/// The opacity half (8 bytes) of a BC3 block: two ends and eight steps.
fn opacity(block: &bc7::Block) -> [u8; 8] {
    let (mut low, mut high) = (255u8, 0u8);
    for p in block {
        low = low.min(p[3]);
        high = high.max(p[3]);
    }
    let mut bits = 0u64;
    if high > low {
        for (i, p) in block.iter().enumerate() {
            // Step 0 is the first end, 1 the second, 2 to 7 lie between them.
            let way = (u32::from(high - p[3]) * 7 + u32::from(high - low) / 2) / u32::from(high - low);
            let step = match way {
                0 => 0u64,
                7 => 1,
                between => u64::from(between) + 1,
            };
            bits |= step << (i * 3);
        }
    }
    let mut out = [high, low, 0, 0, 0, 0, 0, 0];
    out[2..].copy_from_slice(&bits.to_le_bytes()[..6]);
    out
}

/// The picture in 32 x 32 pixels, packed as BC3: it stands in while the
/// large one loads.
pub(crate) fn stand_in(pixels: &[u8], width: usize, height: usize, blocks: usize) -> Vec<u8> {
    // As many blocks across as down; the game has eight.
    let across = (blocks as f64).sqrt() as usize;
    if across == 0 || across * across != blocks {
        return Vec::new();
    }
    let side = across * 4;
    // Every pixel is the mean of what it stands for.
    let at = |x: usize, y: usize| -> [u8; 4] {
        let span = |i: usize, whole: usize| (i * whole / side, ((i + 1) * whole / side).max(i * whole / side + 1).min(whole));
        let ((left, right), (top, bottom)) = (span(x, width), span(y, height));
        let (mut sum, mut alpha, mut count) = ([0u64; 3], 0u64, 0u64);
        for py in top..bottom {
            for px in left..right {
                let p = &pixels[(py * width + px) * 4..][..4];
                (0..3).for_each(|c| sum[c] += u64::from(p[c]) * u64::from(p[3]));
                alpha += u64::from(p[3]);
                count += 1;
            }
        }
        let [r, g, b] = sum.map(|v| v.checked_div(alpha).unwrap_or(0) as u8);
        [r, g, b, alpha.checked_div(count).unwrap_or(0) as u8]
    };
    let mut out = Vec::with_capacity(blocks * 16);
    for b in 0..blocks {
        let (bx, by) = (b % across * 4, b / across * 4);
        let block: bc7::Block = std::array::from_fn(|p| at(bx + p % 4, by + p / 4));
        out.extend_from_slice(&opacity(&block));
        out.extend_from_slice(&bc7::encode_bc1(&block));
    }
    out
}

/// The game's (or a mod's) file with another picture of the same size in it.
pub fn replace(file: &[u8], pixels: &[u8]) -> Result<Vec<u8>, String> {
    const BGRA: u8 = 28;
    let resource = Resource::parse(file)?;
    let stored = Stored::of(file, &resource)?;
    let (width, height) = (stored.width as usize, stored.height as usize);
    if pixels.len() != width * height * 4 {
        return Err(format!("the picture has to be {width} x {height} pixels large"));
    }
    let mut levels = Vec::with_capacity(stored.levels.len());
    let (mut size, mut w, mut h) = (pixels.to_vec(), width, height);
    for level in 0..stored.levels.len() {
        if level > 0 {
            (size, w, h) = half(&size, w, h);
        }
        levels.push(size.as_chunks::<4>().0.iter().flat_map(|p| [p[2], p[1], p[0], p[3]]).collect());
    }
    let count = (pixels.len() / 4) as f64;
    let average = std::array::from_fn(|c| (pixels.as_chunks::<4>().0.iter().map(|p| f64::from(p[c])).sum::<f64>() / count / 255.0) as f32);
    repaint::write(&resource, &stored, BGRA, (width, height), &levels, average, |kind, data| {
        let new = if kind == repaint::EXTRA_STAND_IN { stand_in(pixels, width, height, data.len() / 16) } else { Vec::new() };
        Some(if new.len() == data.len() { new } else { data.to_vec() })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kv3::testing::{encode, T};
    use crate::preview::Archive;
    use crate::resource::ResourceBlock;
    use crate::vpk;

    /// The game's list with one hero, whose card, minimap icon and weapon it names.
    pub fn list(code: &str) -> Vec<u8> {
        let name: &'static str = Box::leak(format!("hero_{code}").into_boxed_str());
        let hero = T::Obj(vec![
            ("m_strIconHeroCard", T::S("file://{images}/heroes/Haze_card.psd")),
            ("m_strMinimapImage", T::S("file://{images}/heroes/haze_mm.psd")),
            ("m_strIconImageSmall", T::S("file://{images}/heroes/haze_sm.svg")),
            ("m_ShopStatDisplay", T::Obj(vec![("m_eWeaponStatsDisplay", T::Obj(vec![("m_strWeaponImage", T::S("file://{images}/heroes/guns/haze_gun.psd"))]))])),
        ]);
        Resource { header_version: 12, type_version: 1, blocks: vec![ResourceBlock { kind: *b"DATA", data: encode(&T::Obj(vec![(name, hero)])) }] }.to_bytes()
    }

    #[test]
    fn a_heros_pictures_are_found_and_read() {
        let dir = tempfile::tempdir().unwrap();
        let archive = |name: &str, files: &[(&str, Vec<u8>)]| {
            let path = dir.path().join(name).join("pak01_dir.vpk");
            vpk::write_vpk(&path, &files.iter().map(|(p, b)| (p.to_string(), b.clone())).collect::<Vec<_>>()).unwrap();
            Archive { dir: path, chunks: Vec::new() }
        };
        let blue = texture::testing::file(2, 1, 28, &[vec![200, 100, 0, 255, 1, 2, 3, 4]], false);
        let game = archive("game", &[(LIST, list("haze")), ("panorama/images/heroes/haze_card_psd.vtex_c", blue.clone()), ("panorama/images/heroes/haze_mm_psd.vtex_c", b"broken".to_vec())]);
        let skin = archive("mod", &[("panorama/images/heroes/guns/haze_gun_psd.vtex_c", blue)]);
        let sources = Sources { archives: vec![skin, game] };
        let files = files(&sources, "haze").unwrap();
        assert_eq!(files.iter().map(|f| f.0).collect::<Vec<_>>(), [Kind::Card, Kind::Minimap, Kind::Weapon], "a drawing is no picture");
        let found = read(&sources, 1, &files);
        // The broken one is left out; the weapon is the mod's.
        assert_eq!(found.iter().map(|p| (p.kind, p.own, p.width, p.height)).collect::<Vec<_>>(), [(Kind::Card, false, 2, 1), (Kind::Weapon, true, 2, 1)]);
        assert_eq!(found[0].pixels, [0, 100, 200, 255, 3, 2, 1, 4]);
        assert!(super::files(&sources, "ghost").unwrap_err().contains("no pictures"));

        let block = pack(&found);
        let length = u32::from_le_bytes(block[4..8].try_into().unwrap()) as usize;
        let json: serde_json::Value = serde_json::from_slice(&block[8..8 + length]).unwrap();
        assert_eq!((&block[..4], json[1]["kind"].as_str(), json[1]["at"].as_u64()), (&b"DCMP"[..], Some("weapon"), Some(8)));
        assert_eq!(&block[8 + length + 8..], &found[1].pixels[..]);
    }

    #[test]
    fn another_picture_in_every_size() {
        // The game's: 8 x 4 in three sizes, packed once more, with a stand-in.
        let old = texture::testing::file(8, 4, 28, &[vec![9; 128], vec![9; 32], vec![9; 8]], true);
        let mut resource = Resource::parse(&old).unwrap();
        let size = u32::from_le_bytes(old[..4].try_into().unwrap()) as usize;
        let rest = old[size..].to_vec();
        // A second extra after the list of lengths that is there.
        let head = &mut resource.blocks[0].data;
        let lengths = head.split_off(52);
        head[36] = 2;
        head[44..48].copy_from_slice(&20u32.to_le_bytes());
        for v in [1u32, 8 + lengths.len() as u32, 1024] {
            head.extend_from_slice(&v.to_le_bytes());
        }
        head.extend_from_slice(&lengths);
        head.extend_from_slice(&[7; 1024]);
        let mut old = resource.to_bytes();
        old.extend_from_slice(&rest);

        // Red on the left, see-through green on the right.
        let pixels: Vec<u8> = (0..32).flat_map(|i| if i % 8 < 4 { [250, 10, 20, 255] } else { [0, 255, 0, 0] }).collect();
        let new = replace(&old, &pixels).unwrap();
        for (side, w) in [(8, 8), (4, 4), (2, 2)] {
            let p = texture::read(&new, side, Keep::Color).unwrap();
            assert_eq!((p.width, &p.pixels[..4], p.pixels[(w - 1) * 4 + 3]), (side, &[250, 10, 20, 255][..], 0), "{side}");
        }
        let resource = Resource::parse(&new).unwrap();
        let stored = Stored::of(&new, &resource).unwrap();
        assert_eq!(stored.extras.len(), 1, "nothing is compressed once more");
        let mut block = [0u8; 64];
        bcdec_rs::bc3(&stored.extras[0].1[..16], &mut block, 16);
        assert!(block[0] > 240 && block[1] < 20 && block[3] == 255, "{:?}", &block[..4]);
        bcdec_rs::bc3(&stored.extras[0].1[7 * 16..8 * 16], &mut block, 16);
        assert_eq!(block[3], 0);
        let [r, g, b] = texture::average(&resource).unwrap();
        assert!((r - 125.0 / 255.0).abs() < 0.001 && (g - 132.5 / 255.0).abs() < 0.001 && (b - 10.0 / 255.0).abs() < 0.001, "{r} {g} {b}");
        assert!(replace(&old, &pixels[4..]).unwrap_err().contains("8 x 4"));
    }

    #[test]
    fn opacity_in_eight_steps() {
        let block: bc7::Block = std::array::from_fn(|i| [0, 0, 0, (i * 17) as u8]);
        let mut packed = [0u8; 16];
        packed[..8].copy_from_slice(&opacity(&block));
        let mut out = [0u8; 64];
        bcdec_rs::bc3(&packed, &mut out, 16);
        for i in 0..16 {
            assert!(out[i * 4 + 3].abs_diff((i * 17) as u8) <= 19, "{i}: {}", out[i * 4 + 3]);
        }
        assert_eq!(opacity(&[[1, 2, 3, 255]; 16]), [255, 255, 0, 0, 0, 0, 0, 0]);
    }
}
