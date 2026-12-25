//! The cloth of a model. The game lets coats, hair and straps swing by
//! throwing points about that are tied to each other and to the body; the
//! model's `PHYS` block says which (`m_pFeModel`). This reads what a preview
//! needs to let them hang: where each point starts, which bones it goes with
//! while nothing swings, what ties the points together, and the shapes of the
//! body they have to stay out of.
//!
//! The points ("nodes") come in this order: first those that go where the
//! animation has them, then those that are thrown about, then those that are
//! put where others are. A node is a bone of the model, or only a point
//! between bones. The bones of a piece of cloth hang on nothing and no
//! animation moves them: without this they stay where the model was made
//! while the body walks away.

use crate::anim::{Bone, Stand};
use crate::kv3::{self, Node};
use crate::resource::Resource;
use serde::Serialize;

/// A round bar with two ends of their own width, on a bone. Places are where
/// they were when the model was made; the fourth number is the width.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Capsule {
    pub bone: u32,
    pub mask: u32,
    pub ends: [[f32; 4]; 2],
}

/// A ball on a bone.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Ball {
    pub bone: u32,
    pub mask: u32,
    pub at: [f32; 4],
}

/// A box on a bone: its middle, the three ways it lies and how far it reaches
/// along each.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Block {
    pub bone: u32,
    pub mask: u32,
    pub middle: [f32; 3],
    pub along: [[f32; 3]; 3],
    pub half: [f32; 3],
}

/// A node that lies and turns as a handful of others do together.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Fit {
    pub node: u32,
    /// The others, each with its weight.
    pub members: Vec<(u32, f32)>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Cloth {
    pub nodes: usize,
    /// The first so many go where the animation has them,
    pub fixed: usize,
    /// and the first so many of those turn with it as well.
    pub steady: usize,
    /// From here on a node is put where others are (`fits`, `locks`).
    pub led: usize,
    /// The bone of the model a node is, or -1.
    pub bone: Vec<i32>,
    /// Where each node is as the model was made.
    pub rest: Vec<[f32; 3]>,
    /// For a node no animation moves: the bones it goes with, each with its
    /// share (node, bone, share).
    pub follows: Vec<(u32, u32, f32)>,
    /// How hard a node is drawn to where the animation would have it,
    pub spring: Vec<f32>,
    /// which part of the way there it is put with every step,
    pub tie: Vec<f32>,
    /// how fast it falls,
    pub fall: Vec<f32>,
    /// how much of its speed it loses in a second,
    pub damp: Vec<f32>,
    /// how thick it is against the shapes of the body,
    pub radius: Vec<f32>,
    /// and which of those shapes it minds.
    pub mask: Vec<u32>,
    /// Two nodes, the least and the most they are apart, and the part of
    /// the way the first one gives.
    pub rods: Vec<(u32, u32, f32, f32, f32)>,
    /// Chains, from where they hang to their ends.
    pub ropes: Vec<Vec<u32>>,
    /// A node, the one it stays near (where the animation has that), and how
    /// near.
    pub strays: Vec<(u32, u32, f32)>,
    /// A node and four others: it turns as the line from the second to the
    /// third and the one from the fourth to the fifth do.
    pub bases: Vec<[u32; 5]>,
    /// A node that points at another.
    pub aims: Vec<(u32, u32)>,
    /// A node and one that is fixed to it.
    pub locks: Vec<(u32, u32)>,
    /// Nodes that stay with the animation although they come later.
    pub held: Vec<u32>,
    pub fits: Vec<Fit>,
    pub capsules: Vec<Capsule>,
    pub balls: Vec<Ball>,
    pub blocks: Vec<Block>,
    /// Nodes that stay above the ground, by so much.
    pub ground: Vec<u32>,
    pub ground_radius: f32,
}

fn whole(node: &Node) -> Option<usize> {
    match node {
        Node::Int(i) => usize::try_from(*i).ok(),
        Node::UInt(u) => usize::try_from(*u).ok(),
        _ => None,
    }
}

fn number(node: &Node) -> Option<f32> {
    node.number().map(|v| v as f32).filter(|v| v.is_finite())
}

fn numbers<const N: usize>(node: &Node) -> Option<[f32; N]> {
    let all: Vec<f32> = node.list().iter().filter_map(number).collect();
    all.get(..N).filter(|_| node.list().len() >= N).and_then(|s| s.try_into().ok())
}

/// The cloth of the model in `bytes`, whose bones are `bones`. Nothing when
/// it has none, or when what it says does not hold together.
pub fn read(bytes: &[u8], bones: &[Bone]) -> Option<Cloth> {
    let resource = Resource::parse(bytes).ok()?;
    let root = kv3::read(&resource.block("PHYS")?.data).ok()?;
    let fe = root.at("m_pFeModel");
    let nodes = whole(fe.at("m_nNodeCount"))?;
    let fixed = whole(fe.at("m_nStaticNodes"))?;
    if nodes == 0 || fixed > nodes || nodes > 60_000 {
        return None;
    }
    match gather(fe, bones, nodes, fixed) {
        Some(cloth) => Some(cloth),
        None => {
            log::warn!("preview: the cloth of the model ({nodes} nodes) does not hold together and is left out");
            None
        }
    }
}

fn gather(fe: &Node, bones: &[Bone], nodes: usize, fixed: usize) -> Option<Cloth> {
    let steady = whole(fe.at("m_nRotLockStaticNodes")).unwrap_or(fixed).min(fixed);
    let led = whole(fe.at("m_nFirstPositionDrivenNode")).unwrap_or(nodes).clamp(fixed, nodes);
    let names = fe.at("m_CtrlName").list();
    let starts: Vec<Stand> = fe.at("m_InitPose").list().iter().map(Stand::read).collect::<Option<_>>()?;
    if names.len() != nodes || starts.len() != nodes {
        return None;
    }
    let node = |n: &Node| whole(n).filter(|i| *i < nodes).map(|i| i as u32);
    let bone: Vec<i32> = names.iter().map(|n| bones.iter().position(|b| b.name.eq_ignore_ascii_case(n.text())).map_or(-1, |i| i as i32)).collect();
    let rest: Vec<[f32; 3]> = starts.iter().map(|s| s.place).collect();
    if rest.iter().flatten().any(|v| !v.is_finite()) {
        return None;
    }

    // Where a node goes that no animation moves: with one bone, and by
    // parts with others. Each of the others takes its part of the way from
    // where the ones before it left the node.
    let mut shares: Vec<Vec<(u32, f32)>> = vec![Vec::new(); nodes];
    for entry in fe.at("m_CtrlOffsets").list() {
        let (child, parent) = (node(entry.at("nCtrlChild"))? as usize, node(entry.at("nCtrlParent"))? as usize);
        if bone[parent] >= 0 {
            shares[child] = vec![(bone[parent] as u32, 1.0)];
        }
    }
    for entry in fe.at("m_CtrlSoftOffsets").list() {
        let (child, parent) = (node(entry.at("nCtrlChild"))? as usize, node(entry.at("nCtrlParent"))? as usize);
        let stays = number(entry.at("flAlpha"))?.clamp(0.0, 1.0);
        if bone[parent] < 0 || shares[child].is_empty() {
            continue;
        }
        for share in &mut shares[child] {
            share.1 *= stays;
        }
        match shares[child].iter_mut().find(|s| s.0 == bone[parent] as u32) {
            Some(share) => share.1 += 1.0 - stays,
            None => shares[child].push((bone[parent] as u32, 1.0 - stays)),
        }
    }
    let follows: Vec<(u32, u32, f32)> = shares.iter().enumerate().flat_map(|(i, all)| all.iter().filter(|s| s.1 > 0.0).map(move |(b, share)| (i as u32, *b, *share))).collect();
    // The bone a shape on this node goes with.
    let carrier = |i: usize| -> Option<u32> {
        if bone[i] >= 0 && shares[i].is_empty() {
            return Some(bone[i] as u32);
        }
        shares[i].iter().max_by(|a, b| a.1.total_cmp(&b.1)).map(|s| s.0)
    };

    let moving = nodes - fixed;
    let per_node = |list: &str, name: &str, otherwise: f32| -> Vec<f32> {
        let all = fe.at(list).list();
        (0..nodes).map(|i| all.get(i).and_then(|e| number(e.at(name))).unwrap_or(otherwise)).collect()
    };
    let weight = number(fe.at("m_flDefaultGravityScale")).unwrap_or(1.0);
    let fall: Vec<f32> = per_node("m_NodeIntegrator", "flGravity", 360.0).iter().map(|v| v * weight).collect();
    // These two lists are only as long as the nodes that are thrown about.
    let radii = fe.at("m_NodeCollisionRadii").list();
    let radius: Vec<f32> = (0..nodes).map(|i| i.checked_sub(fixed).and_then(|k| radii.get(k)).and_then(number).unwrap_or(0.0).max(0.0)).collect();
    let masks = fe.at("m_TreeCollisionMasks").list();
    let mask: Vec<u32> = (0..nodes).map(|i| i.checked_sub(fixed).filter(|k| *k < moving).and_then(|k| masks.get(k)).and_then(whole).map_or(0xffff, |m| m as u32)).collect();

    let mut rods = Vec::new();
    for entry in fe.at("m_Rods").list() {
        let ends = entry.at("nNode").list();
        let (a, b) = (node(ends.first()?)?, node(ends.get(1)?)?);
        let (least, most) = (number(entry.at("flMinDist"))?, number(entry.at("flMaxDist"))?);
        if a != b && least <= most {
            rods.push((a, b, least.max(0.0), most, number(entry.at("flWeight0")).unwrap_or(0.5).clamp(0.0, 1.0)));
        }
    }
    // A fixed child keeps its distance to the node it is fixed to.
    let mut locks = Vec::new();
    for entry in fe.at("m_LockToParent").list() {
        locks.push((node(entry.at("nCtrlParent"))?, node(entry.at("nCtrlChild"))?));
    }

    let mut ropes = Vec::new();
    let listed: Vec<usize> = fe.at("m_Ropes").list().iter().map(whole).collect::<Option<_>>()?;
    let count = whole(fe.at("m_nRopeCount")).unwrap_or(0);
    let mut from = count;
    for k in 0..count {
        let to = *listed.get(k)?;
        let rope: Vec<u32> = listed.get(from..to)?.iter().map(|i| Some(*i).filter(|i| *i < nodes).map(|i| i as u32)).collect::<Option<_>>()?;
        if rope.len() > 1 {
            ropes.push(rope);
        }
        from = to;
    }

    let mut strays = Vec::new();
    for entry in fe.at("m_AnimStrayRadii").list() {
        let ends = entry.at("nNode").list();
        strays.push((node(ends.first()?)?, node(ends.get(1)?)?, number(entry.at("flMaxDist"))?.max(0.0)));
    }
    let mut bases = Vec::new();
    for entry in fe.at("m_NodeBases").list() {
        bases.push([node(entry.at("nNode"))?, node(entry.at("nNodeX0"))?, node(entry.at("nNodeX1"))?, node(entry.at("nNodeY0"))?, node(entry.at("nNodeY1"))?]);
    }
    let mut aims = Vec::new();
    for entry in fe.at("m_ReverseOffsets").list() {
        aims.push((node(entry.at("nBoneCtrl"))?, node(entry.at("nTargetNode"))?));
    }
    let held: Vec<u32> = fe.at("m_LockToGoal").list().iter().map(node).collect::<Option<_>>()?;

    let mut fits = Vec::new();
    let weights = fe.at("m_FitWeights").list();
    let mut from = 0;
    for entry in fe.at("m_FitMatrices").list() {
        let to = whole(entry.at("nEnd"))?;
        let mut members = Vec::new();
        for w in weights.get(from..to)? {
            members.push((node(w.at("nNode"))?, number(w.at("flWeight"))?.max(0.0)));
        }
        from = to;
        if members.iter().map(|m| m.1).sum::<f32>() > 0.0 {
            fits.push(Fit { node: node(entry.at("nNode"))?, members });
        }
    }

    // The shapes are given as the node sees them.
    let place = |i: usize, at: [f32; 3]| starts[i].at(at);
    let shape = |entry: &Node| -> Option<(usize, u32, u32)> {
        let i = node(entry.at("nNode"))? as usize;
        Some((i, carrier(i)?, whole(entry.at("nCollisionMask")).map_or(0xffff, |m| m as u32)))
    };
    let mut capsules = Vec::new();
    for entry in fe.at("m_TaperedCapsuleRigids").list() {
        let Some((i, bone, mask)) = shape(entry) else { continue };
        let ends = entry.at("vSphere").list();
        let (a, b): ([f32; 4], [f32; 4]) = (numbers(ends.first()?)?, numbers(ends.get(1)?)?);
        let (pa, pb) = (place(i, [a[0], a[1], a[2]]), place(i, [b[0], b[1], b[2]]));
        capsules.push(Capsule { bone, mask, ends: [[pa[0], pa[1], pa[2], a[3].max(0.0)], [pb[0], pb[1], pb[2], b[3].max(0.0)]] });
    }
    let mut balls = Vec::new();
    for entry in fe.at("m_SphereRigids").list() {
        let Some((i, bone, mask)) = shape(entry) else { continue };
        let a: [f32; 4] = numbers(entry.at("vSphere"))?;
        let p = place(i, [a[0], a[1], a[2]]);
        balls.push(Ball { bone, mask, at: [p[0], p[1], p[2], a[3].max(0.0)] });
    }
    let mut blocks = Vec::new();
    for entry in fe.at("m_BoxRigids").list() {
        let Some((i, bone, mask)) = shape(entry) else { continue };
        let lies = starts[i].with(&Stand::read(entry.at("tmFrame2"))?);
        let half: [f32; 3] = numbers(entry.at("vSize"))?;
        let m = lies.matrix();
        blocks.push(Block { bone, mask, middle: lies.place, along: std::array::from_fn(|k| [m[k], m[4 + k], m[8 + k]]), half: half.map(f32::abs) });
    }

    let ground: Vec<u32> = fe.at("m_WorldCollisionNodes").list().iter().map(node).collect::<Option<_>>()?;
    Some(Cloth {
        nodes,
        fixed,
        steady,
        led,
        bone,
        rest,
        follows,
        spring: per_node("m_NodeIntegrator", "flAnimationForceAttraction", 0.0),
        tie: per_node("m_NodeIntegrator", "flAnimationVertexAttraction", 0.0).iter().map(|v| v.clamp(0.0, 1.0)).collect(),
        fall,
        damp: per_node("m_NodeIntegrator", "flPointDamping", 0.0),
        radius,
        mask,
        rods,
        ropes,
        strays,
        bases,
        aims,
        locks,
        held,
        fits,
        capsules,
        balls,
        blocks,
        ground,
        ground_radius: number(fe.at("m_flAddWorldCollisionRadius")).unwrap_or(0.0).max(0.0),
    })
}

#[cfg(test)]
pub(crate) mod testing {
    use crate::kv3::testing::{encode, T};
    use crate::resource::{Resource, ResourceBlock};

    fn list(all: &[f32]) -> T<'static> {
        T::List(all.iter().map(|v| T::F(*v)).collect())
    }

    /// A strap of three nodes below a bone: the bone, a point beside it that
    /// goes with two bones, and two bones that swing. `also` are more parts
    /// of the setup.
    pub fn strap(also: Vec<(&'static str, T<'static>)>) -> Vec<u8> {
        let start = |x: f32, z: f32| list(&[x, 0.0, z, 1.0, 0.0, 0.0, 0.0, 1.0]);
        let rod = |a: i32, b: i32, least: f32, most: f32, give: f32| T::Obj(vec![("nNode", T::List(vec![T::I(a), T::I(b)])), ("flMaxDist", T::F(most)), ("flMinDist", T::F(least)), ("flWeight0", T::F(give)), ("flRelaxationFactor", T::F(1.0))]);
        let drawn = |spring: f32, tie: f32| T::Obj(vec![("flPointDamping", T::F(0.0)), ("flAnimationForceAttraction", T::F(spring)), ("flAnimationVertexAttraction", T::F(tie)), ("flGravity", T::F(360.0))]);
        let mut parts = vec![
            ("m_nNodeCount", T::I(4)),
            ("m_nStaticNodes", T::I(2)),
            ("m_nRotLockStaticNodes", T::I(2)),
            ("m_nFirstPositionDrivenNode", T::I(4)),
            ("m_CtrlName", T::List(vec![T::S("Hip"), T::S("$cloth_m0p0"), T::S("strap_1"), T::S("$cloth_m0p1")])),
            ("m_InitPose", T::List(vec![start(0.0, 40.0), start(2.0, 40.0), start(0.0, 30.0), start(2.0, 30.0)])),
            ("m_CtrlOffsets", T::List(vec![
                T::Obj(vec![("vOffset", list(&[2.0, 0.0, 0.0])), ("nCtrlParent", T::I(0)), ("nCtrlChild", T::I(1))]),
                T::Obj(vec![("vOffset", list(&[2.0, 0.0, -10.0])), ("nCtrlParent", T::I(0)), ("nCtrlChild", T::I(3))]),
            ])),
            ("m_CtrlSoftOffsets", T::List(vec![T::Obj(vec![("nCtrlParent", T::I(2)), ("nCtrlChild", T::I(3)), ("vOffset", list(&[2.0, 0.0, 0.0])), ("flAlpha", T::F(0.75))])])),
            ("m_NodeIntegrator", T::List(vec![drawn(1.0, 0.0), drawn(1.0, 0.0), drawn(0.1, 0.05), drawn(0.1, 0.05)])),
            ("m_NodeCollisionRadii", list(&[0.0, 1.5])),
            ("m_TreeCollisionMasks", T::List(vec![T::I(15), T::I(3), T::I(15)])),
            ("m_Rods", T::List(vec![rod(0, 2, 7.5, 10.0, 0.0), rod(1, 3, 7.5, 10.0, 0.0), rod(2, 3, 2.0, 2.0, 0.5)])),
            ("m_NodeBases", T::List(vec![T::Obj(vec![("nNode", T::I(3)), ("nNodeX0", T::I(2)), ("nNodeX1", T::I(3)), ("nNodeY0", T::I(1)), ("nNodeY1", T::I(3))])])),
            ("m_flDefaultGravityScale", T::F(1.5)),
            ("m_flAddWorldCollisionRadius", T::F(2.0)),
        ];
        parts.extend(also);
        let phys = T::Obj(vec![("m_pFeModel", T::Obj(parts))]);
        Resource { header_version: 12, type_version: 1, blocks: vec![ResourceBlock { kind: *b"PHYS", data: encode(&phys) }] }.to_bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kv3::testing::T;

    fn bones() -> Vec<Bone> {
        let bone = |name: &str, on: Option<usize>, z: f32| Bone { name: name.into(), on, rest: Stand { place: [0.0, 0.0, z], ..Stand::default() } };
        vec![bone("root", None, 0.0), bone("hip", Some(0), 40.0), bone("strap_1", Some(1), -10.0), bone("$cloth_m0p1", None, 30.0)]
    }

    fn list(all: &[f32]) -> T<'static> {
        T::List(all.iter().map(|v| T::F(*v)).collect())
    }

    #[test]
    fn the_cloth_of_a_model_is_read() {
        let cloth = read(&testing::strap(Vec::new()), &bones()).unwrap();
        assert_eq!((cloth.nodes, cloth.fixed, cloth.steady, cloth.led), (4, 2, 2, 4));
        // Names are told from the bones whatever the letters; a point between bones is none.
        assert_eq!(cloth.bone, [1, -1, 2, 3]);
        assert_eq!(cloth.rest[3], [2.0, 0.0, 30.0]);
        // The point goes with the hip alone; the cloth's bone gives a quarter of the way to the strap.
        assert_eq!(cloth.follows, [(1, 1, 1.0), (3, 1, 0.75), (3, 2, 0.25)]);
        assert_eq!((cloth.spring[2], cloth.tie[3], cloth.fall[2]), (0.1, 0.05, 540.0));
        // Width and mask are listed for the nodes that are thrown about only.
        assert_eq!((&cloth.radius[..], &cloth.mask[..]), (&[0.0, 0.0, 0.0, 1.5][..], &[0xffff, 0xffff, 15, 3][..]));
        assert_eq!(cloth.rods, [(0, 2, 7.5, 10.0, 0.0), (1, 3, 7.5, 10.0, 0.0), (2, 3, 2.0, 2.0, 0.5)]);
        assert_eq!(cloth.bases, [[3, 2, 3, 1, 3]]);
        assert_eq!(cloth.ground_radius, 2.0);
        assert!(cloth.ropes.is_empty() && cloth.capsules.is_empty() && cloth.fits.is_empty());
        let json = serde_json::to_value(&cloth).unwrap();
        assert_eq!(json["groundRadius"], 2.0);
        assert_eq!(json["follows"][2], serde_json::json!([3, 2, 0.25]));
    }

    #[test]
    fn shapes_ropes_and_the_rest_are_read() {
        let turned = [0.0, 0.0, std::f32::consts::FRAC_1_SQRT_2, std::f32::consts::FRAC_1_SQRT_2];
        let on = |i: i32, more: Vec<(&'static str, T<'static>)>| {
            let mut all = vec![("nNode", T::I(i)), ("nCollisionMask", T::I(15))];
            all.extend(more);
            T::Obj(all)
        };
        let cloth = read(
            &testing::strap(vec![
                // Two chains: the numbers where each ends come first.
                ("m_nRopeCount", T::I(2)),
                ("m_Ropes", T::List([4, 6, 0, 2, 1, 3].into_iter().map(T::I).collect())),
                ("m_AnimStrayRadii", T::List(vec![T::Obj(vec![("nNode", T::List(vec![T::I(2), T::I(2)])), ("flMaxDist", T::F(6.0))])])),
                ("m_ReverseOffsets", T::List(vec![T::Obj(vec![("nBoneCtrl", T::I(0)), ("nTargetNode", T::I(2))])])),
                ("m_LockToParent", T::List(vec![T::Obj(vec![("nCtrlParent", T::I(2)), ("nCtrlChild", T::I(3))])])),
                ("m_LockToGoal", T::List(vec![T::I(2)])),
                ("m_FitMatrices", T::List(vec![T::Obj(vec![("nEnd", T::I(2)), ("nNode", T::I(3))])])),
                ("m_FitWeights", T::List(vec![T::Obj(vec![("flWeight", T::F(1.0)), ("nNode", T::I(2))]), T::Obj(vec![("flWeight", T::F(0.5)), ("nNode", T::I(3))])])),
                ("m_WorldCollisionNodes", T::List(vec![T::I(3)])),
                // On the hip, which is 40 up; on the point beside it, which goes with the hip.
                ("m_TaperedCapsuleRigids", T::List(vec![on(0, vec![("vSphere", T::List(vec![list(&[1.0, 0.0, 0.0, 3.0]), list(&[1.0, 0.0, -8.0, 2.0])]))])])),
                ("m_SphereRigids", T::List(vec![on(1, vec![("vSphere", list(&[0.0, 1.0, 0.0, 4.0]))])])),
                ("m_BoxRigids", T::List(vec![on(0, vec![("tmFrame2", list(&[0.0, 5.0, 0.0, 1.0, turned[0], turned[1], turned[2], turned[3]])), ("vSize", list(&[3.0, 2.0, 1.0]))])])),
            ]),
            &bones(),
        )
        .unwrap();
        assert_eq!(cloth.ropes, [vec![0, 2], vec![1, 3]]);
        assert_eq!(cloth.strays, [(2, 2, 6.0)]);
        assert_eq!((&cloth.aims[..], &cloth.locks[..], &cloth.held[..], &cloth.ground[..]), (&[(0, 2)][..], &[(2, 3)][..], &[2][..], &[3][..]));
        assert_eq!(cloth.fits, [Fit { node: 3, members: vec![(2, 1.0), (3, 0.5)] }]);
        assert_eq!(cloth.capsules, [Capsule { bone: 1, mask: 15, ends: [[1.0, 0.0, 40.0, 3.0], [1.0, 0.0, 32.0, 2.0]] }]);
        assert_eq!(cloth.balls, [Ball { bone: 1, mask: 15, at: [2.0, 1.0, 40.0, 4.0] }]);
        // The box lies a quarter turn about the axis that points up.
        let b = &cloth.blocks[0];
        assert_eq!((b.bone, b.middle, b.half), (1, [0.0, 5.0, 40.0], [3.0, 2.0, 1.0]));
        let near = |a: [f32; 3], b: [f32; 3]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-5);
        assert!(near(b.along[0], [0.0, 1.0, 0.0]) && near(b.along[1], [-1.0, 0.0, 0.0]) && near(b.along[2], [0.0, 0.0, 1.0]), "{:?}", b.along);
    }

    #[test]
    fn a_model_without_cloth_or_with_a_broken_one_has_none() {
        use crate::kv3::testing::encode;
        use crate::resource::ResourceBlock;
        let file = |blocks: Vec<ResourceBlock>| Resource { header_version: 12, type_version: 1, blocks }.to_bytes();
        assert_eq!(read(&file(Vec::new()), &bones()), None);
        assert_eq!(read(&file(vec![ResourceBlock { kind: *b"PHYS", data: encode(&T::Obj(vec![("m_parts", T::List(Vec::new()))])) }]), &bones()), None);
        // A rod to a node that is not there.
        let rod = T::Obj(vec![("nNode", T::List(vec![T::I(0), T::I(9)])), ("flMaxDist", T::F(1.0)), ("flMinDist", T::F(1.0))]);
        assert_eq!(read(&testing::strap(vec![("m_Rods", T::List(vec![rod]))]), &bones()), None);
        // A chain that ends beyond the list.
        assert_eq!(read(&testing::strap(vec![("m_nRopeCount", T::I(1)), ("m_Ropes", T::List([7, 0, 2].into_iter().map(T::I).collect()))]), &bones()), None);
        assert!(read(b"not a model", &bones()).is_none());
    }
}
