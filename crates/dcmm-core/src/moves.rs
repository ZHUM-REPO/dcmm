//! The animations a model can be shown in: which there are, and one of them
//! as the matrices the window moves the vertices with (see `anim.rs`).

use crate::anim::{self, Clip, Skeleton};
use crate::kv3;
use crate::mesh;
use crate::preview::{self, compiled, Sources};
use crate::resource::Resource;
use crate::revive::{self, Present};
use serde::Serialize;
use std::collections::BTreeSet;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Move {
    /// `models/heroes_staging/haze/clips/weapon_run_n.vnmclip_c`
    pub path: String,
    /// `weapon_run_n`
    pub name: String,
    /// The ability it belongs to, by its name for the player.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ability: Option<String>,
}

/// What a model can be shown in.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Moves {
    pub list: Vec<Move>,
    /// The model itself names no animations. These are the game's, which it
    /// gets when DCMM fixes it.
    pub lent: bool,
}

/// The skeleton files a model's animations are for, and whether they are lent.
fn skeletons(sources: &Sources, model: &str) -> Result<(Vec<String>, bool), String> {
    let named = |bytes: &[u8]| -> Result<Vec<String>, String> {
        let data = kv3::read(&Resource::parse(bytes)?.block("DATA").ok_or("the model has no DATA block")?.data)?;
        Ok(data.at("m_vecNmSkeletonRefs").list().iter().map(|s| s.text()).filter(|s| !s.is_empty()).map(compiled).collect())
    };
    let path = compiled(model);
    let bytes = sources.one(&path).ok_or_else(|| format!("{model} is not there"))?;
    let own = named(&bytes)?;
    if !own.is_empty() {
        return Ok((own, false));
    }
    // A skin from before the present animations: those of the game's own
    // model, if they fit. For a hero's former model that is the present one.
    let game = sources.game();
    let place = preview::former(&game, &path).map_or(path, |former| former.now);
    let Some(theirs) = game.one(&place) else { return Ok((own, false)) };
    let fits = Present::read(&theirs, |name| game.one(name)).and_then(|present| present.map_or(Ok(false), |p| Ok(revive::compare(&bytes, &p, &|_| false, false)?.misfit.is_none())));
    match fits {
        Ok(true) => Ok((named(&theirs)?, true)),
        Ok(false) => Ok((own, false)),
        Err(e) => {
            log::debug!("preview: {model} was not compared with the game's own: {e}");
            Ok((own, false))
        }
    }
}

/// What a model can do. The clips of a hero lie beside its skeleton, in
/// folders with several names, so all of the hero's folder is looked through
/// for those that belong to one of the model's skeletons. `only`: the names
/// of those that are of interest, to be quick; empty for all.
pub fn list(sources: &Sources, model: &str, only: &[String]) -> Result<Moves, String> {
    let begun = std::time::Instant::now();
    let (skeletons, lent) = skeletons(sources, model)?;
    if skeletons.is_empty() {
        return Ok(Moves::default());
    }
    // `models/heroes_staging/haze`
    let homes: BTreeSet<String> = skeletons.iter().map(|s| s.split('/').take(3).collect::<Vec<_>>().join("/")).filter(|h| h.matches('/').count() == 2).collect();
    let inside = |folder: &str| homes.iter().any(|h| folder.strip_prefix(h.as_str()).is_some_and(|rest| rest.is_empty() || rest.starts_with('/')));
    let mut names: BTreeSet<String> = sources.names(|folder, kind| kind == "vnmclip_c" && inside(folder));
    // `x.vnmclip+non_additive.vnmclip_c` is another version of a clip.
    let name_of = |path: &str| path.rsplit('/').next().unwrap_or(path).trim_end_matches(".vnmclip_c").to_string();
    names.retain(|n| !n.rsplit('/').next().unwrap_or(n).contains('+') && (only.is_empty() || only.contains(&name_of(n))));
    let found = sources.get(&names);
    let looked = found.len();
    let mut moves: Vec<Move> = found
        .into_iter()
        .filter_map(|(path, (_, bytes))| match anim::clip(&bytes) {
            Ok(clip) => (!clip.additive && skeletons.contains(&compiled(&clip.skeleton))).then_some(path),
            Err(e) => {
                log::debug!("preview: {path} cannot be shown: {e}");
                None
            }
        })
        .map(|path| Move { name: name_of(&path), path, ability: None })
        .collect();
    moves.sort_by(|a, b| (&a.name, &a.path).cmp(&(&b.name, &b.path)));
    log::info!("preview: {model} can be shown in {} of {looked} animation(s){}, found in {} ms", moves.len(), if lent { " of the game's own model" } else { "" }, begun.elapsed().as_millis());
    Ok(Moves { list: moves, lent })
}

/// The skeleton file a clip is for. A mod may bring an old copy of one with
/// other bones; the clips of the game are for the game's own.
fn skeleton_of(sources: &Sources, clip: &Clip) -> Result<Skeleton, String> {
    let path = compiled(&clip.skeleton);
    let mut first = None;
    for archive in &sources.archives {
        let Some(bytes) = (Sources { archives: vec![archive.clone()] }).one(&path) else { continue };
        let skeleton = anim::skeleton(&bytes)?;
        if skeleton.bones.len() == clip.bones() {
            return Ok(skeleton);
        }
        first.get_or_insert(skeleton);
    }
    first.ok_or_else(|| format!("{path} is not there"))
}

/// An animation for a model: `DCMA`, the number of frames and of bones, how
/// many seconds it takes, and for each frame and bone the matrix as 32-bit
/// numbers.
pub fn poses(sources: &Sources, model: &str, path: &str) -> Result<Vec<u8>, String> {
    let begun = std::time::Instant::now();
    let bones = mesh::bones_of(&sources.one(&compiled(model)).ok_or_else(|| format!("{model} is not there"))?)?;
    let clip = anim::clip(&sources.one(&compiled(path)).ok_or_else(|| format!("{path} is not there"))?)?;
    let skeleton = skeleton_of(sources, &clip)?;
    let matrices = anim::poses(&bones, &skeleton, &clip)?;
    let frames = matrices.len() / (bones.len() * anim::MATRIX).max(1);
    // A clip cut short ends earlier.
    let seconds = clip.seconds * frames.saturating_sub(1).max(1) as f32 / clip.frames.saturating_sub(1).max(1) as f32;
    let mut out = Vec::with_capacity(16 + matrices.len() * 4);
    out.extend_from_slice(b"DCMA");
    out.extend_from_slice(&(frames as u32).to_le_bytes());
    out.extend_from_slice(&(bones.len() as u32).to_le_bytes());
    out.extend_from_slice(&seconds.to_le_bytes());
    out.extend(matrices.iter().flat_map(|v| v.to_le_bytes()));
    log::info!("preview: {path}: {frames} frame(s) of {} bones, {seconds:.2} s, {} bytes in {} ms", bones.len(), out.len(), begun.elapsed().as_millis());
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::anim::testing::{clip, skeleton};
    use crate::heromodels;
    use crate::kv3::testing::{encode, T};
    use crate::preview::Archive;
    use crate::resource::ResourceBlock;
    use crate::vpk;

    const MODEL: &str = "models/heroes/haze/haze.vmdl_c";

    fn model(skeletons: &[&str]) -> Vec<u8> {
        let numbers = |all: &[f32]| T::List(all.iter().map(|v| T::F(*v)).collect());
        let data = T::Obj(vec![
            ("m_vecNmSkeletonRefs", T::List(skeletons.iter().map(|s| T::S(s)).collect())),
            (
                "m_modelSkeleton",
                T::Obj(vec![
                    ("m_boneName", T::List(vec![T::S("root"), T::S("arm")])),
                    ("m_nParent", T::List(vec![T::I(-1), T::I(0)])),
                    ("m_bonePosParent", T::List(vec![numbers(&[0.0, 0.0, 0.0]), numbers(&[0.0, 0.0, 5.0])])),
                    ("m_boneRotParent", T::List(vec![numbers(&[0.0, 0.0, 0.0, 1.0]), numbers(&[0.0, 0.0, 0.0, 1.0])])),
                    ("m_boneScaleParent", numbers(&[1.0, 1.0])),
                ]),
            ),
        ]);
        Resource { header_version: 12, type_version: 1, blocks: vec![ResourceBlock { kind: *b"DATA", data: encode(&data) }] }.to_bytes()
    }

    #[test]
    fn the_animations_of_a_model_are_found_and_shown() {
        let dir = tempfile::tempdir().unwrap();
        let archive = |name: &str, files: &[(&str, Vec<u8>)]| {
            let path = dir.path().join(name).join("pak01_dir.vpk");
            vpk::write_vpk(&path, &files.iter().map(|(p, b)| (p.to_string(), b.clone())).collect::<Vec<_>>()).unwrap();
            Archive::at(path)
        };
        let own = "models/heroes/haze/haze.vnmskel";
        let game = archive(
            "game",
            &[
                (MODEL, model(&[own])),
                ("models/heroes/haze/haze.vnmskel_c", skeleton(&[("root", -1, [0.0; 3]), ("arm", 0, [0.0, 0.0, 5.0])])),
                ("models/heroes/haze/clips/weapon_run_n.vnmclip_c", clip(own, false)),
                ("models/heroes/haze/clips/weapon_run_n.vnmclip+other.vnmclip_c", clip(own, false)),
                ("models/heroes/haze/clips/aim_idle.vnmclip_c", clip(own, true)),
                ("models/heroes/haze/clips/broken.vnmclip_c", b"broken".to_vec()),
                ("models/heroes/haze/knife/clips/spin.vnmclip_c", clip("models/heroes/haze/knife/knife.vnmskel", false)),
                ("models/heroes/hazel/clips/run.vnmclip_c", clip(own, false)),
                ("models/props/lamp.vmdl_c", model(&[])),
            ],
        );
        // A mod that brings a pose of its own.
        let skin = archive("mod", &[("models/heroes/haze/clips/ui_pose.vnmclip_c", clip("Models/Heroes/Haze/haze.vnmskel", false))]);
        let sources = Sources { archives: vec![skin, game] };
        let Moves { list: moves, lent } = list(&sources, "models/heroes/haze/haze.vmdl", &[]).unwrap();
        assert!(!lent);
        assert_eq!(moves.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(), ["ui_pose", "weapon_run_n"], "not what is only added to others, nor what is for other bones");
        assert!(list(&sources, "models/props/lamp.vmdl", &[]).unwrap().list.is_empty() && list(&sources, "models/none.vmdl", &[]).is_err());
        let some = list(&sources, "models/heroes/haze/haze.vmdl", &["weapon_run_n".into(), "none".into()]).unwrap();
        assert_eq!(some.list, moves[1..]);

        let bytes = poses(&sources, MODEL, &moves[1].path).unwrap();
        let number = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        assert_eq!((&bytes[..4], number(4), number(8), f32::from_bits(number(12)), bytes.len()), (&b"DCMA"[..], 2, 2, 0.5, 16 + 2 * 2 * 48));
        // The root is ten units further in the second frame.
        assert!((f32::from_bits(number(16 + 2 * 48 + 12)) - 10.0).abs() < 0.001);
        assert!(poses(&sources, MODEL, "models/heroes/haze/knife/clips/spin.vnmclip_c").unwrap_err().contains("knife.vnmskel_c is not there"));
    }

    #[test]
    fn a_skin_without_animations_is_shown_in_those_of_the_game() {
        use crate::revive::testing as hero;
        let dir = tempfile::tempdir().unwrap();
        let archive = |name: &str, files: &[(&str, Vec<u8>)]| {
            let path = dir.path().join(name).join("pak01_dir.vpk");
            vpk::write_vpk(&path, &files.iter().map(|(p, b)| (p.to_string(), b.clone())).collect::<Vec<_>>()).unwrap();
            Archive { dir: path, chunks: Vec::new(), game: name.starts_with("game") }
        };
        let (path, skeleton) = ("models/heroes_staging/haze/haze.vmdl_c", format!("{}_c", hero::SKELETON));
        // Behind the game's archive is the one its engine comes with.
        let engine = archive("game-core", &[("materials/default.vmat_c", b"grey".to_vec())]);
        let game = archive("game", &[(path, hero::today()), (&skeleton, hero::skeleton()), ("models/heroes_staging/haze/clips/run.vnmclip_c", clip(hero::SKELETON, false))]);
        let shown = |name: &str, bytes: Vec<u8>| list(&Sources { archives: vec![archive(name, &[(path, bytes)]), game.clone(), engine.clone()] }, path, &[]).unwrap();
        let old = shown("old", hero::yesterday());
        assert_eq!((old.list.len(), old.lent), (1, true));
        assert_eq!(shown("new", hero::today()), Moves { lent: false, ..old });
        // Another body stands still.
        assert_eq!(shown("other", hero::hero(&[("bip01", -1, [0.0; 3])], false, hero::YESTERDAY, &[])), Moves::default());

        // A hero's former model is shown in the animations of the present one.
        let (was, now) = ("models/heroes_staging/ghost/ghost.vmdl_c", "models/heroes_wip/geist/geist.vmdl_c");
        let list_of = preview::testing::heroes("ghost", "models/heroes_wip/geist/geist.vmdl");
        let game = archive("game-moved", &[(heromodels::LIST, list_of), (now, hero::today()), (&skeleton, hero::skeleton()), ("models/heroes_staging/haze/clips/run.vnmclip_c", clip(hero::SKELETON, false))]);
        let moves = list(&Sources { archives: vec![archive("former", &[(was, hero::yesterday())]), game, engine] }, was, &[]).unwrap();
        assert_eq!((moves.list.len(), moves.lent), (1, true));
    }
}

