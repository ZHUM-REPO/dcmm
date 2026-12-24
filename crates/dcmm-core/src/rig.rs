//! The bones of a skin, put together the way the game's animations need them.
//!
//! An animation sets how a bone stands on the one it hangs on. So it only
//! looks right on a model whose bones hang on the same ones as the game's do.
//! Valve changed that for many heroes: Abrams' hips hang on the first bone
//! now, his gun on two new ones. Here a skin's bones that the animations move
//! are hung on what those of the game hang on, and bones it lacks for that are
//! added. Where a bone is does not change, so the skin looks the same as
//! before when nothing moves.

use crate::anim::{placed, Bone, Stand};
use crate::mesh::{Model, BONE_BYTES};
use std::collections::HashMap;

/// Where a bone comes from, with its number there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum From {
    Skin(usize),
    Game(usize),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Joint {
    pub from: From,
    pub bone: Bone,
    /// It hangs on another bone than in the skin's own file, or is new.
    pub moved: bool,
}

/// All bones in their new order, each behind the one it hangs on.
#[derive(Debug, Clone, PartialEq)]
pub struct Rig {
    pub joints: Vec<Joint>,
}

/// Bones by their names, in whatever case those are written.
struct Names(HashMap<String, usize>);

impl Names {
    fn of(bones: &[Bone]) -> Names {
        let mut all = HashMap::new();
        for (i, bone) in bones.iter().enumerate() {
            all.entry(bone.name.to_ascii_lowercase()).or_insert(i);
        }
        Names(all)
    }

    fn get(&self, name: &str) -> Option<usize> {
        self.0.get(&name.to_ascii_lowercase()).copied()
    }
}

/// The name of the bone this one hangs on.
fn above(bones: &[Bone], i: usize) -> Option<&str> {
    bones[i].on.and_then(|p| bones.get(p)).map(|b| b.name.as_str())
}

/// Puts the bones of a skin together anew. `moved`: those the animations
/// move, by their names; they hang on what they hang on in the `game`'s model.
/// `wanted`: other bones of the game to be there as well.
pub fn build(skin: &[Bone], game: &[Bone], moved: impl Fn(&str) -> bool, wanted: &[String]) -> Result<Rig, String> {
    let (mine, theirs) = (Names::of(skin), Names::of(game));
    // A bone and what it is to hang on; first the skin's own, then new ones.
    let mut nodes: Vec<(From, Option<String>)> = skin
        .iter()
        .enumerate()
        .map(|(i, bone)| {
            let there = theirs.get(&bone.name).filter(|_| moved(&bone.name) && mine.get(&bone.name) == Some(i));
            let on = there.map_or_else(|| above(skin, i), |k| above(game, k));
            (From::Skin(i), on.map(str::to_string))
        })
        .collect();
    let mut place: HashMap<String, usize> = mine.0;
    let mut asked: Vec<String> = nodes.iter().filter_map(|n| n.1.clone()).chain(wanted.iter().cloned()).collect();
    while let Some(name) = asked.pop() {
        if place.contains_key(&name.to_ascii_lowercase()) {
            continue;
        }
        let k = theirs.get(&name).ok_or_else(|| format!("neither the skin nor the game has the bone {name}"))?;
        place.insert(name.to_ascii_lowercase(), nodes.len());
        let on = above(game, k).map(str::to_string);
        asked.extend(on.clone());
        nodes.push((From::Game(k), on));
    }

    let on: Vec<Option<usize>> = nodes.iter().map(|n| n.1.as_ref().and_then(|name| place.get(&name.to_ascii_lowercase()).copied())).collect();
    let mut number: Vec<Option<usize>> = vec![None; nodes.len()];
    let mut order = Vec::with_capacity(nodes.len());
    for start in 0..nodes.len() {
        // Up to one that has its place, then down again.
        let mut way = Vec::new();
        let mut at = Some(start);
        while let Some(i) = at.filter(|i| number[*i].is_none()) {
            if way.contains(&i) {
                return Err("its bones hang on each other in a circle".into());
            }
            way.push(i);
            at = on[i];
        }
        for i in way.into_iter().rev() {
            number[i] = Some(order.len());
            order.push(i);
        }
    }

    let was = placed(skin, |i| skin[i].rest);
    let mut now: Vec<Stand> = Vec::with_capacity(order.len());
    let mut joints: Vec<Joint> = Vec::with_capacity(order.len());
    for i in order {
        let up = on[i].and_then(|p| number[p]);
        let from = nodes[i].0;
        let (bone, moved, stands) = match from {
            From::Skin(k) => {
                let same = match (above(skin, k), &nodes[i].1) {
                    (None, None) => true,
                    (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
                    _ => false,
                };
                // It stays where it is, seen from what it hangs on now.
                let rest = if same { skin[k].rest } else { up.map_or(was[k], |p| now[p].back().with(&was[k])) };
                (Bone { name: skin[k].name.clone(), on: up, rest }, !same, was[k])
            }
            From::Game(k) => {
                let rest = game[k].rest;
                (Bone { name: game[k].name.clone(), on: up, rest }, true, up.map_or(rest, |p| now[p].with(&rest)))
            }
        };
        now.push(stands);
        joints.push(Joint { from, bone, moved });
    }
    Ok(Rig { joints })
}

impl Rig {
    /// Nothing is other than in the skin's own file.
    pub fn is_same(&self) -> bool {
        self.joints.iter().enumerate().all(|(i, j)| !j.moved && j.from == From::Skin(i))
    }

    /// For each bone of the skin its new number.
    pub fn numbers(&self) -> Vec<usize> {
        let mut out = vec![0; self.joints.iter().filter(|j| matches!(j.from, From::Skin(_))).count()];
        for (i, joint) in self.joints.iter().enumerate() {
            if let From::Skin(k) = joint.from {
                out[k] = i;
            }
        }
        out
    }

    pub fn find(&self, name: &str) -> Option<usize> {
        self.joints.iter().position(|j| j.bone.name.eq_ignore_ascii_case(name))
    }

    /// The next bone up, or this one itself, that `is` accepts.
    pub fn up(&self, from: usize, is: impl Fn(&str) -> bool) -> Option<usize> {
        let mut at = Some(from);
        // Each stands behind the one it hangs on, so this ends.
        while let Some(i) = at {
            if is(&self.joints[i].bone.name) {
                return Some(i);
            }
            at = self.joints[i].bone.on;
        }
        None
    }
}

/// How much a skin is stretched when its bones stand where the game's do, as
/// a share of its height: 99 of 100 edges of its surface get no longer than
/// by this. A skin made for the same body, in whatever pose, is not.
pub fn stretched(model: &Model, game: &[Bone], moved: impl Fn(&str) -> bool) -> f32 {
    let theirs = Names::of(game);
    let (was, there) = (placed(&model.bones, |i| model.bones[i].rest), placed(game, |i| game[i].rest));
    let mut now: Vec<Option<Stand>> = model.bones.iter().map(|b| theirs.get(&b.name).filter(|_| moved(&b.name)).map(|k| there[k])).collect();
    for i in 0..now.len() {
        // The others keep their place on the next one up that has one.
        let mut way = Vec::new();
        let mut at = i;
        while now[at].is_none() && way.len() <= now.len() {
            way.push(at);
            match model.bones[at].on.filter(|p| *p < model.bones.len()) {
                Some(p) => at = p,
                None => {
                    now[at] = Some(model.bones[at].rest);
                    way.pop();
                }
            }
        }
        for k in way.into_iter().rev() {
            now[k] = model.bones[k].on.and_then(|p| now.get(p).copied().flatten()).map(|p| p.with(&model.bones[k].rest));
        }
    }
    let way: Vec<Stand> = now.iter().zip(&was).map(|(now, was)| now.map_or(Stand::default(), |now| now.with(&was.back()))).collect();
    let far = |a: [f32; 3], b: [f32; 3]| a.iter().zip(b).map(|(a, b)| (a - b).powi(2)).sum::<f32>().sqrt();
    let mut longer: Vec<f32> = Vec::new();
    for mesh in &model.meshes {
        let before = mesh.places();
        let after: Vec<[f32; 3]> = before
            .iter()
            .zip(mesh.bones.as_chunks::<BONE_BYTES>().0)
            .map(|(place, bones)| {
                let mut to = [0.0f32; 3];
                for k in 0..4 {
                    let (bone, share) = (u16::from_le_bytes([bones[k * 2], bones[k * 2 + 1]]) as usize, f32::from(bones[8 + k]) / 255.0);
                    if let Some(way) = way.get(bone).filter(|_| share > 0.0) {
                        let at = way.with(&Stand { place: *place, ..Stand::default() }).place;
                        (0..3).for_each(|i| to[i] += at[i] * share);
                    }
                }
                to
            })
            .collect();
        for corners in mesh.indices.as_chunks::<3>().0 {
            for (a, b) in [(0, 1), (1, 2), (2, 0)] {
                let (a, b) = (corners[a] as usize, corners[b] as usize);
                if a < after.len() && b < after.len() {
                    longer.push(far(after[a], after[b]) - far(before[a], before[b]));
                }
            }
        }
    }
    if longer.is_empty() {
        return 0.0;
    }
    let (low, high) = model.span();
    let at = (longer.len() * 99 / 100).min(longer.len() - 1);
    let (_, most, _) = longer.select_nth_unstable_by(at, f32::total_cmp);
    (*most / (high - low).max(1.0)).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bone(name: &str, on: Option<usize>, place: [f32; 3]) -> Bone {
        Bone { name: name.into(), on, rest: Stand { place, ..Stand::default() } }
    }

    fn game() -> Vec<Bone> {
        vec![bone("root", None, [0.0; 3]), bone("pelvis", Some(0), [0.0, 0.0, 40.0]), bone("weapon", Some(0), [5.0, 0.0, 0.0]), bone("grip", Some(2), [1.0, 0.0, 0.0]), bone("Hand", Some(3), [0.0, 2.0, 0.0]), bone("world", Some(0), [0.0; 3])]
    }

    fn shown(rig: &Rig) -> Vec<(String, String, [f32; 3])> {
        rig.joints.iter().map(|j| (j.bone.name.clone(), j.bone.on.map(|p| rig.joints[p].bone.name.clone()).unwrap_or_default(), j.bone.rest.place)).collect()
    }

    #[test]
    fn a_skin_like_the_games_stays_as_it_is() {
        let mut skin = game();
        skin.push(bone("braid", Some(1), [0.0, 0.0, 9.0]));
        let rig = build(&skin, &game(), |_| true, &["World".into()]).unwrap();
        assert!(rig.is_same() && rig.numbers() == [0, 1, 2, 3, 4, 5, 6]);
        assert_eq!((rig.find("hand"), rig.up(6, |n| n == "root"), rig.up(6, |n| n == "x")), (Some(4), Some(0), None));
        // What the animations do not move hangs where the skin has it.
        skin[1].on = None;
        assert!(build(&skin, &game(), |n| n != "pelvis", &[]).unwrap().is_same());
    }

    #[test]
    fn bones_hang_on_what_the_games_hang_on_and_stay_where_they_are() {
        // The hips are on their own, the hand is on them, and there is no weapon.
        let skin = vec![bone("pelvis", None, [0.0, 0.0, 40.0]), bone("hand", Some(0), [7.0, 0.0, 1.0]), bone("finger", Some(1), [0.0, 0.0, 1.0]), bone("root", None, [0.0; 3])];
        let rig = build(&skin, &game(), |n| n != "finger", &["world".into()]).unwrap();
        let all = shown(&rig);
        let at = |name: &str| all.iter().find(|j| j.0 == name).unwrap();
        assert_eq!((at("pelvis"), at("hand")), (&("pelvis".into(), "root".into(), [0.0, 0.0, 40.0]), &("hand".into(), "grip".into(), [1.0, 0.0, 41.0])));
        assert_eq!((at("grip"), at("weapon"), at("finger")), (&("grip".into(), "weapon".into(), [1.0, 0.0, 0.0]), &("weapon".into(), "root".into(), [5.0, 0.0, 0.0]), &("finger".into(), "hand".into(), [0.0, 0.0, 1.0])));
        assert_eq!(all.len(), 7, "{all:?}");
        // Each stands behind the one it hangs on, and nothing went anywhere.
        assert!(rig.joints.iter().enumerate().all(|(i, j)| j.bone.on.is_none_or(|p| p < i)));
        let bones: Vec<Bone> = rig.joints.iter().map(|j| j.bone.clone()).collect();
        let (was, now) = (placed(&skin, |i| skin[i].rest), placed(&bones, |i| bones[i].rest));
        assert!(rig.numbers().iter().enumerate().all(|(i, n)| was[i] == now[*n]), "{was:?} {now:?}");
        assert!(!rig.is_same());
    }

    #[test]
    fn what_cannot_be_put_together_is_refused() {
        let skin = vec![bone("a", None, [0.0; 3]), bone("b", Some(0), [0.0; 3])];
        assert!(build(&skin, &game(), |_| true, &["nowhere".into()]).unwrap_err().contains("nowhere"));
        // In the game `a` hangs on `b`, which it does not move.
        let game = vec![bone("b", None, [0.0; 3]), bone("a", Some(0), [0.0; 3])];
        assert!(build(&skin, &game, |n| n == "a", &[]).unwrap_err().contains("circle"));
        assert!(build(&skin, &game, |_| true, &[]).is_ok());
    }
}
