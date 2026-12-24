//! Makes a skin out of another one by changing its colors. The textures its
//! model wears are painted (`repaint.rs`) and put into a VPK of their own,
//! which lies above the VPKs of the skin it was made from. The new mod holds
//! all of them, so it works without the other one.

use crate::archive::VpkPart;
use crate::preview::{self, Sources};
use crate::recolor::Recolor;
use crate::repaint;
use crate::texture::Stored;
use serde::Deserialize;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// The skin whose colors are changed.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", tag = "type")]
pub enum PaintFrom {
    /// A mod, with the VPK that is looked at.
    Mod { id: String, unit: usize },
    /// The game's own look of a hero.
    Hero { hero: String },
}

/// What the new skin is made of, collected first so that the painting itself
/// does not keep DCMM waiting.
#[derive(Debug, Clone)]
pub struct PaintJob {
    /// Where the textures come from: the skin's own VPKs, then the game.
    pub sources: Sources,
    /// How many of the sources belong to the skin.
    pub own: usize,
    /// The skin's VPKs, which the new one takes along.
    pub parts: Vec<VpkPart>,
    pub from: Option<String>,
    pub from_name: String,
    pub hero: Option<String>,
    /// The files of the hero's pictures.
    pub pictures: Vec<String>,
    pub nsfw: bool,
}

/// What to make of it.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PaintRequest {
    pub from: PaintFrom,
    /// `models/heroes_staging/haze/haze.vmdl`
    pub model: String,
    pub recolor: Recolor,
    pub name: String,
    /// A picture of it as a data URL.
    #[serde(default)]
    pub cover: Option<String>,
    /// A skin made this way before, whose colors are changed again.
    #[serde(default)]
    pub replace: Option<String>,
    /// Switch the skin it was made from off, and this one on in its place.
    #[serde(default)]
    pub instead: bool,
    /// Give the hero's pictures (card, icons) these colors, too.
    #[serde(default)]
    pub pictures: bool,
}

/// Whether a texture's colors are changed when the model that wears it gets
/// others: only what belongs to the mod or to a model of the game. What the
/// game keeps below `materials/` is shared by many things.
pub fn may_paint(path: &str, own: bool, bytes: &[u8]) -> bool {
    let shared = !own && !path.starts_with("models/");
    let format = || {
        let resource = crate::resource::Resource::parse(bytes).ok()?;
        Stored::of(bytes, &resource).ok().map(|s| s.format)
    };
    !shared && format().is_some_and(repaint::can_paint)
}

/// Paints the textures of a model, in all of its looks. `step` hears how many
/// of them are done, and how many there are. The painted ones are returned
/// with their paths.
pub fn paint(sources: &Sources, own: usize, model: &str, recolor: &Recolor, step: &dyn Fn(usize, usize)) -> Result<Vec<(String, Vec<u8>)>, String> {
    recolor.check()?;
    if recolor.is_none() {
        return Err("No color was changed.".into());
    }
    let begun = std::time::Instant::now();
    let names = preview::color_textures(sources, model)?;
    let mut painted = Vec::new();
    for (i, name) in names.iter().enumerate() {
        step(i, names.len());
        let Some(painter) = recolor.for_texture(name) else { continue };
        let Some((from, bytes)) = sources.get(&BTreeSet::from([name.clone()])).remove(name) else { continue };
        if !may_paint(name, from < own, &bytes) {
            log::debug!("colors: {name} is left as it is");
            continue;
        }
        match repaint::repaint(&bytes, &painter) {
            Ok(Some(new)) => painted.push((name.clone(), new)),
            Ok(None) => log::debug!("colors: nothing changes on {name}"),
            Err(e) => log::warn!("colors: {name} cannot be painted: {e}"),
        }
    }
    step(names.len(), names.len());
    log::info!(
        "colors: {} of {} texture(s) of {model} painted, {} bytes, in {} ms",
        painted.len(),
        names.len(),
        painted.iter().map(|p| p.1.len()).sum::<usize>(),
        begun.elapsed().as_millis()
    );
    if painted.is_empty() {
        return Err("None of these colors is on this model, so nothing would change.".into());
    }
    Ok(painted)
}

/// Paints the hero's pictures (card, icons, weapon) with the same colors.
/// Changes meant for one texture of the model do not count for them.
pub fn paint_pictures(sources: &Sources, files: &[String], recolor: &Recolor) -> Vec<(String, Vec<u8>)> {
    let Some(painter) = recolor.for_texture("") else { return Vec::new() };
    let found = sources.get(&files.iter().cloned().collect());
    let mut painted: Vec<(String, Vec<u8>)> = found
        .into_iter()
        .filter_map(|(path, (_, bytes))| match repaint::repaint(&bytes, &painter) {
            Ok(new) => new.map(|new| (path, new)),
            Err(e) => {
                log::warn!("colors: {path} cannot be painted: {e}");
                None
            }
        })
        .collect();
    painted.sort();
    log::info!("colors: {} of {} picture(s) of the hero painted", painted.len(), files.len());
    painted
}

/// The mod's VPKs as parts of a new mod, each under a name of its own.
pub fn parts_of(units: &[&crate::model::VpkUnit], dir: &Path) -> Vec<VpkPart> {
    let mut seen: BTreeSet<String> = BTreeSet::new();
    units
        .iter()
        .enumerate()
        .map(|(i, unit)| {
            let mut label = unit.label.clone();
            if !seen.insert(label.to_ascii_lowercase()) {
                label = format!("{}/{label}", i + 1);
                seen.insert(label.to_ascii_lowercase());
            }
            let chunks: Vec<PathBuf> = unit.chunks.iter().map(|c| dir.join(c)).collect();
            VpkPart { label, path: dir.join(&unit.file), chunks, size: unit.size }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preview::testing::{color, haze, material, HAZE};
    use crate::preview::Archive;
    use crate::recolor::{Change, Shift};
    use crate::vpk;
    use std::cell::RefCell;

    const ORANGE: [u8; 3] = [0xd9, 0x82, 0x2b];

    fn blue() -> Recolor {
        Recolor { changes: vec![Change { from: "#d9822b".into(), to: "#2b6fd9".into(), reach: 0.15, only: None }], ..Recolor::default() }
    }

    #[test]
    fn only_what_belongs_to_the_model_is_painted() {
        let dir = tempfile::tempdir().unwrap();
        let archive = |name: &str, files: &[(&str, Vec<u8>)]| {
            let path = dir.path().join(name).join("pak01_dir.vpk");
            vpk::write_vpk(&path, &files.iter().map(|(p, b)| (p.to_string(), b.clone())).collect::<Vec<_>>()).unwrap();
            Archive { dir: path, chunks: Vec::new() }
        };
        let game = archive(
            "game",
            &[
                (HAZE, haze(1.0)),
                ("models/heroes_staging/haze/materials/skin.vmat_c", material("models/heroes_staging/haze/skin.vtex", "")),
                ("models/heroes_staging/haze/materials/gun.vmat_c", material("materials/steel.vtex", "")),
                ("m/gold.vmat_c", material("models/heroes_staging/haze/gold.vtex", "")),
                ("models/heroes_staging/haze/skin.vtex_c", color(ORANGE)),
                ("materials/steel.vtex_c", color(ORANGE)),
                ("models/heroes_staging/haze/gold.vtex_c", color([90, 90, 90])),
            ],
        );
        let sources = Sources { archives: vec![game.clone()] };
        let steps = RefCell::new(Vec::new());
        let painted = paint(&sources, 0, "models/heroes_staging/haze/haze.vmdl", &blue(), &|done, of| steps.borrow_mut().push((done, of))).unwrap();
        // The gun's steel is the game's and used elsewhere; the gold look is gray.
        assert_eq!(painted.iter().map(|p| p.0.as_str()).collect::<Vec<_>>(), ["models/heroes_staging/haze/skin.vtex_c"]);
        let blue_of = |bytes: &[u8]| crate::texture::read(bytes, 4, crate::texture::Keep::Color).unwrap().pixels[2];
        assert!(blue_of(&painted[0].1) > 200, "it is blue now");
        assert_eq!(steps.into_inner(), [(0, 3), (1, 3), (2, 3), (3, 3)]);

        // The same steel in a mod is the mod's own.
        let skin = archive("mod", &[("materials/steel.vtex_c", color(ORANGE))]);
        let both = Sources { archives: vec![skin, game] };
        let painted = paint(&both, 1, "models/heroes_staging/haze/haze.vmdl", &blue(), &|_, _| {}).unwrap();
        assert_eq!(painted.len(), 2);

        let none = |r: &Recolor| paint(&sources, 0, "models/heroes_staging/haze/haze.vmdl", r, &|_, _| {}).unwrap_err();
        assert_eq!(none(&Recolor::default()), "No color was changed.");
        // Pictures of the interface get the same colors, but not those meant for one texture.
        let card = "panorama/images/heroes/haze_card_psd.vtex_c".to_string();
        let cards = Sources { archives: vec![archive("cards", &[(&card, color(ORANGE))])] };
        let painted = paint_pictures(&cards, &[card.clone(), "panorama/images/heroes/none.vtex_c".into()], &blue());
        assert!(painted.len() == 1 && painted[0].0 == card && blue_of(&painted[0].1) > 200);
        let mut only = blue();
        only.changes[0].only = Some("models/x.vtex_c".into());
        assert!(paint_pictures(&cards, &[card], &only).is_empty());
        assert!(none(&Recolor { changes: vec![Change { from: "#00ff00".into(), ..blue().changes[0].clone() }], ..Recolor::default() }).contains("nothing would change"));
        assert!(none(&Recolor { all: Shift { light: -1.0, ..Shift::default() }, ..Recolor::default() }).contains("cannot be used"));
    }

    #[test]
    fn every_part_gets_a_name_of_its_own() {
        let unit = |label: &str, file: &str, chunks: usize| crate::model::VpkUnit {
            label: label.into(),
            file: file.into(),
            chunks: (0..chunks).map(|i| format!("{file}-{i}")).collect(),
            enabled: true,
            size: 5,
            entry_count: 1,
            folders: Default::default(),
            part: None,
        };
        let units = [unit("pak01_dir.vpk", "u00", 2), unit("Pak01_dir.vpk", "u01", 0), unit("Red/pak01_dir.vpk", "u02", 0)];
        let parts = parts_of(&units.iter().collect::<Vec<_>>(), Path::new("/mods/x"));
        assert_eq!(parts.iter().map(|p| p.label.as_str()).collect::<Vec<_>>(), ["pak01_dir.vpk", "2/Pak01_dir.vpk", "Red/pak01_dir.vpk"]);
        assert_eq!((parts[0].path.as_path(), parts[0].chunks[1].as_path()), (Path::new("/mods/x/u00"), Path::new("/mods/x/u00-1")));
    }
}
