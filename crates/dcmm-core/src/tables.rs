//! The game's tables of heroes, abilities and the like (`scripts/*.vdata_c`),
//! and mods that ship a copy of one.
//!
//! In the game such a copy replaces the whole table. Once the game's own
//! table changes, the copy lacks the new heroes, items and values and brings
//! back old ones. [`compare`] tells what a mod changed itself from what is
//! only old in its copy, with the help of [`crate::oldtables`]; [`merge`] puts
//! the mod's own changes onto the game's current table.

use crate::kv3::{self, Node};
use crate::kv3doc::Doc;
use crate::oldtables::{same, value_print, Origin, Prints, Table, Version, Way, GENERATED};
use crate::resource::{Links, Resource};

/// Tables larger than this are not read. The game's largest has 1 MB.
pub const MAX_TABLE_BYTES: u64 = 32 << 20;

const MOST_ROWS_REMOVED: usize = 3;

/// Where each value stood in the source of a table: a list as long as the
/// table has values. A table that was changed is written without it, as the
/// tables of older versions were.
const SOURCE_LINES: &str = "FLCI";

pub fn is_table(path: &str) -> bool {
    path.starts_with("scripts/") && path.ends_with(".vdata_c")
}

/// `heroes` for `scripts/heroes.vdata_c`.
pub fn name(path: &str) -> &str {
    path.trim_start_matches("scripts/").trim_end_matches(".vdata_c")
}

/// The values of a compiled table.
pub fn values(bytes: &[u8]) -> Result<Node, String> {
    kv3::read(&Resource::parse(bytes)?.block("DATA").ok_or("the table has no DATA block")?.data)
}

/// Something in a mod's copy that is the mod's own doing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Own {
    /// The names that lead there: a row, then its fields.
    pub way: Vec<String>,
    pub how: How,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum How {
    /// It has another value than in the game.
    Set,
    /// The game has nothing there. `after`: what stands before it in the copy.
    Add { after: Option<String> },
    /// The mod took it out.
    Remove,
}

/// A mod's copy of a table beside the game's.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Compared {
    /// The version of the game the copy was made from, if it can be told.
    pub version: Option<Version>,
    /// Rows (heroes, abilities, items) the game has and the copy lacks.
    pub rows: Vec<String>,
    /// Values that were changed, added or taken out in the game since.
    pub old: usize,
    pub own: Vec<Own>,
}

impl Compared {
    pub fn is_outdated(&self) -> bool {
        !self.rows.is_empty() || self.old > 0
    }

    /// The rows the mod's own changes are in, each once.
    pub fn own_rows(&self) -> Vec<&str> {
        let mut rows: Vec<&str> = Vec::new();
        for own in &self.own {
            let row = own.way[0].as_str();
            if !rows.contains(&row) {
                rows.push(row);
            }
        }
        rows
    }
}

/// Whether two changes are about the same thing, or one is inside the other.
pub fn clash(a: &Own, b: &Own) -> bool {
    a.way.iter().zip(&b.way).all(|(x, y)| x == y)
}

/// `known`: the table's earlier versions. Without them every difference
/// counts as the mod's own, and only missing rows show that a copy is old.
pub fn compare(game: &Node, copy: &Node, known: Option<&Table>) -> Compared {
    let origin = known.and_then(|t| t.origin(&Prints::of(copy), &Prints::of(game)));
    let mut out = Compared { version: origin.map(|o| o.version), ..Compared::default() };
    if let (Node::Object(rows), Node::Object(copy)) = (game, copy) {
        Walk { known, origin, out: &mut out, way: Vec::new() }.object(rows, copy, Way::TOP);
        // A mod may take out a row or two. A copy that lacks many is only a
        // part of the table, and the rest has to come from the game.
        let removed = |own: &Own| own.how == How::Remove && own.way.len() == 1;
        if out.own.iter().filter(|o| removed(o)).count() > MOST_ROWS_REMOVED.max(rows.len() / 10) {
            let (gone, own) = std::mem::take(&mut out.own).into_iter().partition(removed);
            out.own = own;
            out.rows.extend(gone.into_iter().flat_map(|o: Own| o.way));
        }
    }
    out
}

struct Walk<'a> {
    known: Option<&'a Table>,
    origin: Option<Origin>,
    out: &'a mut Compared,
    way: Vec<String>,
}

fn find<'a>(members: &'a [(String, Node)], name: &str) -> Option<&'a Node> {
    members.iter().rev().find(|(k, _)| k == name).map(|(_, v)| v)
}

impl Walk<'_> {
    fn own(&mut self, name: &str, how: How) {
        let way = self.way.iter().cloned().chain([name.to_string()]).collect();
        self.out.own.push(Own { way, how });
    }

    fn object(&mut self, game: &[(String, Node)], copy: &[(String, Node)], at: Way) {
        let mut before: Option<&str> = None;
        for (name, theirs) in copy.iter().filter(|(name, _)| !GENERATED.contains(&name.as_str())) {
            let here = at.to(name);
            match find(game, name) {
                Some(ours) => {
                    match (ours, theirs) {
                        (Node::Object(a), Node::Object(b)) => {
                            self.way.push(name.clone());
                            self.object(a, b, here);
                            self.way.pop();
                        }
                        _ if same(ours, theirs) => {}
                        _ if self.known.is_some_and(|t| t.was(self.origin, here, value_print(theirs))) => self.out.old += 1,
                        _ => self.own(name, How::Set),
                    }
                    before = Some(name);
                }
                None if self.known.is_some_and(|t| t.went(self.origin, here)) => self.out.old += 1,
                None => {
                    self.own(name, How::Add { after: before.map(str::to_string) });
                    before = Some(name);
                }
            }
        }
        for (name, _) in game.iter().filter(|(name, _)| !GENERATED.contains(&name.as_str())) {
            if find(copy, name).is_some() {
                continue;
            }
            let later = self.known.and_then(|t| t.came_later(self.origin, at.to(name)));
            match later {
                Some(false) => self.own(name, How::Remove),
                _ if self.way.is_empty() => self.out.rows.push(name.clone()),
                Some(true) => self.out.old += 1,
                // Perhaps new, perhaps taken out by the mod. The game's
                // value comes back, but that alone does not make a copy old.
                None => {}
            }
        }
    }
}

/// The kinds of files a table points to that are looked for.
const FILES: [&str; 3] = ["vmdl", "vpcf", "vmat"];

/// Whether a file (`models/x.vmdl_c`) is of such a kind.
pub fn can_point_to(path: &str) -> bool {
    path.rsplit_once('.').is_some_and(|(_, kind)| kind.strip_suffix("_c").is_some_and(|kind| FILES.contains(&kind)))
}

/// The files (`models/x.vmdl`) the changes of a mod point to.
pub fn files_of(copy: &Node, own: &Own) -> Vec<String> {
    fn walk(value: &Node, out: &mut Vec<String>) {
        match value {
            Node::Text(text) => {
                let kind = text.rsplit_once('.').map_or("", |(_, kind)| kind);
                if text.contains('/') && !text.contains(':') && FILES.contains(&kind) {
                    out.push(text.replace('\\', "/").to_ascii_lowercase());
                }
            }
            Node::List(items) => items.iter().for_each(|v| walk(v, out)),
            Node::Object(members) => members.iter().for_each(|(_, v)| walk(v, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    if own.how != How::Remove {
        walk(at(copy, &own.way), &mut out);
    }
    out
}

fn at<'a>(root: &'a Node, way: &[String]) -> &'a Node {
    way.iter().fold(root, |v, name| v.at(name))
}

/// How a picture that is named in a table is listed among the files it needs.
fn picture(text: &str) -> Option<String> {
    let path = text.strip_prefix("file://{images}/")?.replace('\\', "/").to_ascii_lowercase();
    let (stem, kind) = path.rsplit_once('.')?;
    Some(match kind {
        "svg" => format!("panorama/images/{stem}.vsvg"),
        _ => format!("panorama/images/{stem}_{kind}.vtex"),
    })
}

/// The game's table with the mods' own changes. `mods`: each mod's copy and
/// what it changed; where two changed the same thing, the first counts.
/// Returns the new table and how many changes are in it.
pub fn merge(game: &[u8], mods: &[(&[u8], &[Own])]) -> Result<(Vec<u8>, usize), String> {
    let mut resource = Resource::parse(game)?;
    let block = resource.blocks.iter().position(|b| b.is("DATA")).ok_or("the game's table has no DATA block")?;
    let links = resource.blocks.iter().position(|b| b.is("RERL"));
    let mut doc = Doc::read(&resource.blocks[block].data)?;
    let mut needed = links.map(|i| Links::read(&resource.blocks[i].data)).transpose()?.unwrap_or_default();
    let mut done: Vec<&Own> = Vec::new();
    for (bytes, own) in mods {
        let copy = Resource::parse(bytes)?;
        let from = Doc::read(&copy.block("DATA").ok_or("the mod's table has no DATA block")?.data)?;
        if from.has_blobs() {
            return Err("tables with binary data cannot be put together".into());
        }
        let theirs = copy.block("RERL").and_then(|b| Links::read(&b.data).ok()).unwrap_or_default();
        let earlier = done.len();
        for change in *own {
            if done[..earlier].iter().any(|d| clash(d, change)) {
                continue;
            }
            let way: Vec<&str> = change.way.iter().map(String::as_str).collect();
            let words = match &change.how {
                How::Remove => doc.remove(&way).map(|()| Vec::new()),
                How::Set => doc.take(&way, &from, None),
                How::Add { after } => doc.take(&way, &from, after.as_deref()),
            }
            .map_err(|e| format!("{}: {e}", change.way.join("/")))?;
            for word in words {
                let picture = picture(&word);
                needed.add_from(&theirs, &word);
                if let Some(picture) = picture {
                    needed.add_from(&theirs, &picture);
                }
            }
            done.push(change);
        }
    }
    let data = doc.to_bytes();
    let ways: Vec<&[String]> = done.iter().map(|d| d.way.as_slice()).collect();
    check(&kv3::read(&resource.blocks[block].data)?, &kv3::read(&data)?, &ways)?;
    resource.blocks[block].data = data;
    if let Some(i) = links {
        resource.blocks[i].data = needed.write();
    }
    resource.blocks.retain(|b| !b.is(SOURCE_LINES));
    Ok((resource.to_bytes(), done.len()))
}

/// Nothing may differ from the game's table but what was changed on purpose.
fn check(game: &Node, new: &Node, changed: &[&[String]]) -> Result<(), String> {
    let found = compare(game, new, None);
    let known = |way: &[String]| changed.iter().any(|c| c.iter().zip(way).all(|(a, b)| a == b) && c.len() <= way.len());
    if let Some(own) = found.own.iter().find(|o| !known(&o.way)) {
        return Err(format!("{} would be changed, too", own.way.join("/")));
    }
    if let Some(row) = found.rows.iter().find(|r| !known(&[(*r).clone()])) {
        return Err(format!("{row} would be lost"));
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::kv3::testing::{encode, T};
    use crate::oldtables::Maker;
    use crate::resource::ResourceBlock;

    /// A compiled table with these values.
    pub(crate) fn compiled(table: &Node) -> Vec<u8> {
        fn t(value: &Node) -> T<'_> {
            match value {
                Node::Object(members) => T::Obj(members.iter().map(|(k, v)| (k.as_str(), t(v))).collect()),
                Node::List(items) => T::List(items.iter().map(t).collect()),
                Node::Text(text) => T::S(text),
                Node::Float(f) => T::F(*f as f32),
                other => T::I(other.number().unwrap_or_default() as i32),
            }
        }
        with_links(encode(&t(table)), &[])
    }

    fn with_links(data: Vec<u8>, links: &[(u64, &str)]) -> Vec<u8> {
        let links = Links(links.iter().map(|(id, name)| (*id, (*name).to_string())).collect());
        let block = |kind: &[u8; 4], data: Vec<u8>| ResourceBlock { kind: *kind, data };
        Resource { header_version: 12, type_version: 0, blocks: vec![block(b"RERL", links.write()), block(b"DATA", data), block(b"FLCI", vec![1, 2, 3])] }.to_bytes()
    }

    fn own(way: &str, how: How) -> Own {
        Own { way: way.split('/').map(str::to_string).collect(), how }
    }

    fn hero<'a>(speed: f32, model: &'a str, more: Vec<(&'a str, T<'a>)>) -> T<'a> {
        let mut members = vec![("speed", T::F(speed)), ("model", T::S(model)), ("card", T::S("file://{images}/heroes/haze_card.psd"))];
        members.extend(more);
        T::Obj(members)
    }

    #[test]
    fn a_mods_changes_are_told_from_what_is_only_old() {
        let read = |t: &T| kv3::read(&encode(t)).unwrap();
        let old = T::Obj(vec![("haze", hero(6.5, "haze.vmdl", vec![("gone", T::I(1)), ("kept", T::I(5))])), ("bebop", hero(6.0, "bebop.vmdl", vec![]))]);
        let game = T::Obj(vec![
            ("haze", hero(7.0, "haze.vmdl", vec![("kept", T::I(5)), ("new", T::I(2)), ("m_PopularItems", T::I(9))])),
            ("bebop", hero(6.0, "bebop.vmdl", vec![])),
            ("lash", hero(6.0, "lash.vmdl", vec![])),
        ]);
        let mut maker = Maker::default();
        for (build, t) in [(1, &old), (2, &game)] {
            maker.add(Version { build, day: 20_740 }, &Prints::of(&read(t)));
        }
        let table = maker.done();
        // The mod renames the model, takes a value out, adds one and a row.
        let copy = T::Obj(vec![
            ("haze", hero(6.5, "mine.vmdl", vec![("mine", T::I(3)), ("gone", T::I(1)), ("m_PopularItems", T::I(1))])),
            ("me", hero(1.0, "me.vmdl", vec![])),
            ("bebop", hero(6.0, "bebop.vmdl", vec![])),
        ]);
        let found = compare(&read(&game), &read(&copy), Some(&table));
        assert_eq!((found.version.map(|v| v.build), &found.rows, found.old), (Some(1), &vec!["lash".to_string()], 3), "the speed, the value that went and the new one");
        assert_eq!(found.own, [own("haze/model", How::Set), own("haze/mine", How::Add { after: Some("card".into()) }), own("haze/kept", How::Remove), own("me", How::Add { after: Some("haze".into()) })]);
        assert!(found.is_outdated());
        assert_eq!(found.own_rows(), ["haze", "me"]);
        assert_eq!(files_of(&read(&copy), &found.own[0]), Vec::<String>::new(), "no folder, no file");

        // Made from the game as it is, nothing is old.
        let current = T::Obj(vec![
            ("haze", hero(9.0, "haze.vmdl", vec![("kept", T::I(5)), ("new", T::I(2))])),
            ("bebop", hero(6.0, "bebop.vmdl", vec![])),
            ("lash", hero(6.0, "lash.vmdl", vec![])),
        ]);
        let found = compare(&read(&game), &read(&current), Some(&table));
        assert_eq!((found.is_outdated(), found.own), (false, vec![own("haze/speed", How::Set)]));

        // A row or two may be missing on purpose, not most of them.
        let rows = |names: std::ops::Range<usize>| Node::Object(names.map(|i| (format!("row{i}"), read(&T::Obj(vec![("v", T::I(i as i32)), ("w", T::S("same"))])))).collect());
        let mut maker = Maker::default();
        let mut before = rows(0..40);
        if let Node::Object(members) = &mut before {
            members[1].1 = read(&T::Obj(vec![("v", T::I(100)), ("w", T::S("same"))]));
        }
        maker.add(Version { build: 1, day: 1 }, &Prints::of(&before));
        maker.add(Version { build: 2, day: 2 }, &Prints::of(&rows(0..40)));
        let list = maker.done();
        let found = |copy: Node| {
            let c = compare(&rows(0..40), &copy, Some(&list));
            (c.version.map(|v| v.build), c.own.len(), c.rows.len())
        };
        assert_eq!((found(rows(0..38)), found(rows(0..20))), ((Some(2), 2, 0), (Some(2), 0, 20)));

        // Without the earlier versions only a missing row shows an old copy.
        let found = compare(&read(&game), &read(&copy), None);
        assert_eq!((found.version, found.rows.len(), found.old, found.own.len()), (None, 1, 0, 5));
        assert!(found.is_outdated());
    }

    #[test]
    fn the_changes_are_put_onto_the_games_table() {
        let game = with_links(
            encode(&T::Obj(vec![("haze", hero(7.0, "haze.vmdl", vec![("new", T::List(vec![T::I(1), T::I(2)]))])), ("lash", hero(6.0, "lash.vmdl", vec![]))])),
            &[(1, "panorama/images/heroes/haze_card_psd.vtex"), (2, "panorama/images/z.vsvg")],
        );
        let mut mine = hero(6.5, "models/mine.vmdl", vec![("extra", T::S("file://{images}/mine.svg"))]);
        if let T::Obj(members) = &mut mine {
            members[2].1 = T::S("file://{images}/Heroes/Mine.psd");
        }
        let copy = with_links(encode(&T::Obj(vec![("haze", mine)])), &[(7, "panorama/images/heroes/mine_psd.vtex"), (8, "panorama/images/mine.vsvg"), (9, "panorama/images/unused.vsvg")]);
        let changes = [own("haze/model", How::Set), own("haze/card", How::Set), own("haze/extra", How::Add { after: Some("model".into()) })];
        // A second mod changes the same model, and takes Lash out.
        let second = with_links(encode(&T::Obj(vec![("haze", hero(6.5, "second.vmdl", vec![]))])), &[]);
        let more = [own("haze/model", How::Set), own("lash", How::Remove)];
        let (bytes, count) = merge(&game, &[(&copy, &changes), (&second, &more)]).unwrap();
        assert_eq!(count, 4);
        let root = values(&bytes).unwrap();
        let haze = root.at("haze");
        assert_eq!((haze.at("model").text(), haze.at("speed").number(), haze.at("new").list().len(), root.has("lash")), ("models/mine.vmdl", Some(7.0), 2, false));
        let Node::Object(members) = haze else { panic!() };
        assert_eq!(members.iter().map(|m| m.0.as_str()).collect::<Vec<_>>(), ["speed", "model", "extra", "card", "new"]);
        let resource = Resource::parse(&bytes).unwrap();
        assert!(resource.block("FLCI").is_none(), "where each value stood is not true any more");
        let links: Vec<(u64, String)> = Links::read(&resource.block("RERL").unwrap().data).unwrap().0;
        assert_eq!(links.iter().map(|l| l.0).collect::<Vec<_>>(), [1, 7, 8, 2], "the new pictures, in the order of their names");
        assert_eq!(files_of(&values(&copy).unwrap(), &changes[0]), ["models/mine.vmdl"]);

        // Nothing to change gives the game's table; what is not there is an error.
        assert_eq!(values(&merge(&game, &[]).unwrap().0).unwrap(), values(&game).unwrap());
        assert!(merge(&game, &[(&copy, &[own("haze/none", How::Set)])]).unwrap_err().contains("haze/none"));
        assert!(merge(b"no", &[]).is_err());
    }

    #[test]
    fn only_what_was_changed_may_differ() {
        let read = |t: &T| kv3::read(&encode(t)).unwrap();
        let (a, b) = (read(&T::Obj(vec![("x", T::Obj(vec![("y", T::I(1)), ("z", T::I(1))]))])), read(&T::Obj(vec![("x", T::Obj(vec![("y", T::I(2)), ("z", T::I(2))]))])));
        let way = |w: &str| w.split('/').map(str::to_string).collect::<Vec<_>>();
        assert!(check(&a, &b, &[&way("x/y"), &way("x/z")]).is_ok() && check(&a, &b, &[&way("x")]).is_ok());
        assert!(check(&a, &b, &[&way("x/y")]).unwrap_err().contains("x/z"));
        assert!(check(&a, &read(&T::Obj(vec![])), &[]).is_err());
    }

    #[test]
    fn tables_and_the_files_they_point_to_are_known_by_their_names() {
        assert!(is_table("scripts/heroes.vdata_c") && is_table("scripts/tagged_sounds/haze_anim_sounds.vdata_c"));
        assert!(!is_table("scripts/heroes.vdata") && !is_table("models/a.vdata_c"));
        assert_eq!((name("scripts/heroes.vdata_c"), name("scripts/bots/x.vdata_c")), ("heroes", "bots/x"));
        assert!(can_point_to("models/a.vmdl_c") && !can_point_to("models/a.vmdl") && !can_point_to("sounds/a.vsnd_c"));
    }
}
