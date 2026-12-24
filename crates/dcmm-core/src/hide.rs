//! Takes parts of a model out of sight in the game. A model is drawn part by
//! part, each with a material and a number of corners; one with no corners
//! is not drawn. Its shape stays in the file, so nothing else changes.

use crate::kv3doc::{Doc, New};
use crate::preview::{compiled, Sources};
use crate::resource::Resource;
use crate::{kv3, mesh};
use std::cell::RefCell;
use std::collections::BTreeSet;

/// A model or mesh file without the parts that wear these materials
/// (`models/heroes_staging/haze/materials/haze_backpack.vmat`), in every
/// level of detail. `None`: none of them is in this file.
fn hide(file: &[u8], materials: &BTreeSet<String>) -> Result<Option<Vec<u8>>, String> {
    let mut resource = Resource::parse(file)?;
    let mut hidden = 0;
    for block in resource.blocks.iter_mut().filter(|b| b.is("MDAT") || b.is("DATA")) {
        let values = kv3::read(&block.data)?;
        let mut doc: Option<Doc> = None;
        for (o, object) in values.at("m_sceneObjects").list().iter().enumerate() {
            for (d, call) in object.at("m_drawCalls").list().iter().enumerate() {
                if !materials.contains(&compiled(call.at("m_material").text())) {
                    continue;
                }
                let doc = match &mut doc {
                    Some(doc) => doc,
                    None => doc.insert(Doc::read(&block.data)?),
                };
                // The corners, or the clusters of triangles that large models are drawn by.
                for count in ["m_nIndexCount", "m_nNumMeshlets"] {
                    if call.at(count).whole().unwrap_or(0) > 0 {
                        doc.set(&["m_sceneObjects", &o.to_string(), "m_drawCalls", &d.to_string(), count], New::Int(0))?;
                    }
                }
                hidden += 1;
            }
        }
        if let Some(doc) = doc {
            block.data = doc.to_bytes();
        }
    }
    Ok((hidden > 0).then(|| resource.to_bytes()))
}

/// The files of a model that have to change so that these parts of it are
/// not seen: the model, or meshes it keeps in files of their own.
pub fn without(sources: &Sources, model: &str, parts: &[String]) -> Result<Vec<(String, Vec<u8>)>, String> {
    let materials: BTreeSet<String> = parts.iter().map(|p| compiled(p)).collect();
    let path = compiled(model);
    let get = |path: &str| sources.get(&BTreeSet::from([path.to_string()])).remove(path).map(|f| f.1);
    let bytes = get(&path).ok_or_else(|| format!("{path} is not there"))?;
    let used = RefCell::new(BTreeSet::new());
    let whole = mesh::read(&bytes, |name| {
        used.borrow_mut().insert(compiled(name));
        get(&compiled(name))
    })?;
    let worn: BTreeSet<String> = whole.meshes.iter().flat_map(|m| &m.parts).map(|p| compiled(&p.material)).collect();
    if worn.is_subset(&materials) {
        return Err("Every part is hidden: nothing of the model would be left.".into());
    }
    let mut out = Vec::new();
    for (path, bytes) in std::iter::once((path, Some(bytes))).chain(used.into_inner().into_iter().map(|p| (p.clone(), get(&p)))) {
        let Some(bytes) = bytes else { continue };
        if let Some(new) = hide(&bytes, &materials).map_err(|e| format!("{path}: {e}"))? {
            out.push((path, new));
        }
    }
    log::info!("parts: {} of {} material(s) of {model} hidden, in {} file(s)", materials.intersection(&worn).count(), worn.len(), out.len());
    if out.is_empty() {
        return Err("The model has none of these parts.".into());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::testing::{model, older, Sheet};
    use crate::preview::Archive;
    use crate::vpk;

    fn sources(files: &[(&str, Vec<u8>)]) -> (tempfile::TempDir, Sources) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("pak01_dir.vpk");
        vpk::write_vpk(&path, &files.iter().map(|(p, b)| (p.to_string(), b.clone())).collect::<Vec<_>>()).unwrap();
        (dir, Sources { archives: vec![Archive { dir: path, chunks: Vec::new() }] })
    }

    fn drawn(bytes: &[u8], other: Option<&[u8]>) -> Vec<(String, u32)> {
        mesh::read(bytes, |_| other.map(<[u8]>::to_vec)).unwrap().meshes.iter().flat_map(|m| &m.parts).map(|p| (p.material.clone(), p.count)).collect()
    }

    #[test]
    fn a_part_is_hidden_in_every_level_of_detail() {
        let sheet = |name, detail, material| Sheet { name, mask: 1, detail, material, height: 1.0 };
        let bytes = model(&[sheet("body", 1, "m/Body.vmat"), sheet("hat", 1, "m/hat.vmat"), sheet("hat_far", 2, "m/hat.vmat")], &["default_@0"], 1, &[]);
        let (_dir, s) = sources(&[("models/a.vmdl_c", bytes.clone())]);
        let made = without(&s, "models/a.vmdl", &["m/HAT.vmat".into(), "m/none.vmat".into()]).unwrap();
        assert_eq!(made.iter().map(|m| m.0.as_str()).collect::<Vec<_>>(), ["models/a.vmdl_c"]);
        let left: Vec<(String, u32)> = drawn(&made[0].1, None).into_iter().filter(|p| p.1 > 0).collect();
        assert_eq!(left, [("m/Body.vmat".to_string(), 6)]);
        // Of the far one, too; every other block stays as it was.
        let (old, new) = (Resource::parse(&bytes).unwrap(), Resource::parse(&made[0].1).unwrap());
        let changed: Vec<usize> = (0..old.blocks.len()).filter(|i| old.blocks[*i] != new.blocks[*i]).collect();
        assert_eq!(changed.len(), 2);
        for i in changed {
            let call = |r: &Resource| kv3::read(&r.blocks[i].data).unwrap().at("m_sceneObjects").list()[0].at("m_drawCalls").list()[0].clone();
            assert_eq!((call(&old).at("m_nIndexCount").whole(), call(&new).at("m_nIndexCount").whole(), call(&new).at("m_flAlpha").number()), (Some(6), Some(0), Some(1.0)));
        }

        let refused = |parts: &[&str]| without(&s, "models/a.vmdl", &parts.iter().map(|p| p.to_string()).collect::<Vec<_>>()).unwrap_err();
        assert!(refused(&["m/body.vmat", "m/hat.vmat"]).contains("nothing of the model"));
        assert!(refused(&["m/none.vmat"]).contains("none of these parts"));
        assert!(without(&s, "models/b.vmdl", &["m/hat.vmat".into()]).unwrap_err().contains("not there"));
    }

    #[test]
    fn a_mesh_in_a_file_of_its_own_is_changed_there() {
        let (outside, mesh) = older("m/old.vmat", true);
        let (_dir, s) = sources(&[("models/old.vmdl_c", outside), ("models/old_body.vmesh_c", mesh.clone())]);
        // It is the only part, so only the function under it can hide it.
        assert!(without(&s, "models/old.vmdl", &["m/old.vmat".into()]).is_err());
        let new = hide(&mesh, &BTreeSet::from(["m/old.vmat_c".to_string()])).unwrap().unwrap();
        assert!(hide(&mesh, &BTreeSet::from(["m/new.vmat_c".to_string()])).unwrap().is_none());
        let call = kv3::read(&Resource::parse(&new).unwrap().block("DATA").unwrap().data).unwrap();
        assert_eq!(call.at("m_sceneObjects").list()[0].at("m_drawCalls").list()[0].at("m_nIndexCount").whole(), Some(0));
    }
}
