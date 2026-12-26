use super::*;
use serde_json::json;

const HOME: &str = "https://mods.example.org/.well-known/dmm-source.json";

fn at(text: &str) -> Url {
    address(text, None).unwrap()
}

fn about(catalog: Value) -> Value {
    json!({
        "format": "dmm-source", "protocolVersion": "1.0", "sourceId": "friends", "name": "Mods of my friends\n", "gameId": "deadlock",
        "catalog": catalog, "description": "What we make.", "homepageUrl": "https://example.org/",
        "networkOrigins": { "api": ["https://mods.example.org"], "downloads": ["https://files.example.org", "https://mods.example.org/"], "media": ["https://pictures.example.org"] },
    })
}

fn site(catalog: Value) -> Site {
    describe(about(catalog).to_string().as_bytes(), &at(HOME)).unwrap()
}

fn files_site() -> Site {
    site(json!({ "kind": "static", "indexUrl": "./catalog.json" }))
}

fn a_mod(id: &str) -> Value {
    json!({
        "id": id, "title": "Winter Geist", "availability": "available", "isNsfw": false, "author": "ann", "hero": "lady-geist", "contentType": "skins",
        "tags": ["snow", "blue"], "images": ["https://pictures.example.org/a.png", "https://elsewhere.example/a.png"], "updatedAt": "2026-12-01T12:00:00Z",
        "release": {
            "id": "r1", "contentRevision": "c1", "version": "1.2",
            "artifacts": [{ "id": "f1", "filename": "winter.zip", "format": "zip", "download": { "url": "https://files.example.org/winter.zip" }, "size": 5, "hashes": { "sha256": "AB".repeat(32) } }],
            "installation": { "mode": "manual" },
        },
    })
}

fn read(site: &Site, pages: &[Value]) -> Result<Vec<Listed>, String> {
    let heroes = HeroTable::builtin();
    let mut reader = Reader::new(site, &heroes);
    let mut url = Some(at(site.list.first()));
    for page in pages {
        let here = url.take().ok_or("a page too many")?;
        url = reader.page(page.to_string().as_bytes(), &here)?;
    }
    if url.is_some() { Err("there is another page".into()) } else { Ok(reader.mods) }
}

#[test]
fn a_site_says_who_it_is_and_which_addresses_it_uses() {
    let s = files_site();
    assert_eq!((s.name.as_str(), s.id.as_str(), s.enabled, s.trusted), ("Mods of my friends", "friends", true, false));
    assert_eq!(s.list.first(), "https://mods.example.org/.well-known/catalog.json");
    assert_eq!(s.hosts.all(), ["https://mods.example.org", "https://files.example.org", "https://pictures.example.org"]);
    // The same name on another host is another site.
    let other = describe(about(json!({ "kind": "static", "indexUrl": "https://mods.example.org/c.json" })).to_string().as_bytes(), &at("https://other.example/x.json")).unwrap();
    assert_ne!(s.key, other.key);
    assert_eq!(s.key.len(), 16);

    let fails = |change: &dyn Fn(&mut Value)| {
        let mut v = about(json!({ "kind": "static", "indexUrl": "./catalog.json" }));
        change(&mut v);
        describe(v.to_string().as_bytes(), &at(HOME)).unwrap_err()
    };
    assert!(fails(&|v| v["format"] = json!("rss")).contains("not the description"));
    assert!(fails(&|v| v["protocolVersion"] = json!("2.0")).contains("version 2.0"));
    assert!(fails(&|v| v["gameId"] = json!("dota")).contains("another game"));
    assert!(fails(&|v| v["sourceId"] = json!("")).contains("sourceId"));
    assert!(fails(&|v| v["networkOrigins"]["downloads"] = json!([])).contains("which addresses"));
    assert!(fails(&|v| v["networkOrigins"]["api"] = json!(["https://mods.example.org/path"])).contains("only https://"));
    // Its list has to be where it says its lists are.
    assert!(fails(&|v| v["catalog"]["indexUrl"] = json!("https://evil.example/c.json")).contains("evil.example is not one"));
    assert!(describe(b"<html>", &at(HOME)).unwrap_err().contains("not JSON"));
}

#[test]
fn only_sites_on_the_internet_have_an_address() {
    for good in ["https://example.org/a?b=c", " https://a.b.example.org ", "https://example.org:8443/"] {
        assert!(address(good, None).is_ok(), "{good}");
    }
    for bad in ["http://example.org/", "file:///C:/x", "https://ann:pw@example.org/", "https://192.168.0.1/", "https://[::1]/", "https://router/", "javascript:alert(1)", "example.org", ""] {
        assert!(address(bad, None).is_err(), "{bad}");
    }
    let base = at("https://example.org/a/b.json");
    assert_eq!(address("../c.zip", Some(&base)).unwrap().as_str(), "https://example.org/c.zip");
    assert!(address("//evil.example/c.zip", Some(&base)).unwrap().as_str().starts_with("https://evil.example/"), "the host is checked where it is used");
    let s = files_site();
    assert!(s.hosts.check(Use::Files, &at("https://files.example.org/x.zip")).is_ok());
    for (what, url) in [(Use::Files, "https://pictures.example.org/x.zip"), (Use::Data, "https://files.example.org/x.json"), (Use::Files, "https://files.example.org:444/x.zip"), (Use::Files, "https://files.example.org.evil.example/x.zip")] {
        assert!(s.hosts.check(what, &at(url)).is_err(), "{url}");
    }
}

#[test]
fn a_list_of_files_is_read_page_after_page() {
    let s = files_site();
    let mods = read(&s, &[
        json!({ "snapshotId": "s1", "items": [a_mod("one"), { "id": "gone", "availability": "removed" }], "nextUrl": "page-2.json" }),
        json!({ "snapshotId": "s1", "items": [a_mod("two")], "nextUrl": null }),
    ])
    .unwrap();
    assert_eq!(mods.iter().map(|m| m.entry.id.as_str()).collect::<Vec<_>>(), ["one", "two"]);
    let m = mods[0].clone().done().unwrap();
    assert_eq!((m.hero.as_deref(), m.category.as_deref(), m.kind, m.nsfw), (Some("Lady Geist"), Some("Skins"), ModKind::Skin, Some(false)));
    assert_eq!(m.images, ["https://pictures.example.org/a.png"], "a picture from elsewhere is left out");
    let file = &m.release.as_ref().unwrap().files[0];
    assert_eq!((file.name.as_str(), file.sha256.as_deref()), ("winter.zip", Some("ab".repeat(32).as_str())));
    assert_eq!(file.place, FilePlace::Url("https://files.example.org/winter.zip".into()));

    let page = |state: &str, id: &str, next: Value| json!({ "snapshotId": state, "items": [a_mod(id)], "nextUrl": next });
    assert!(read(&s, &[page("s1", "one", json!("2.json")), page("s2", "two", Value::Null)]).unwrap_err().contains("changed while"));
    assert!(read(&s, &[page("s1", "one", json!("2.json")), page("s1", "one", Value::Null)]).unwrap_err().contains("twice"));
    assert!(read(&s, &[page("s1", "one", json!("2.json")), page("s1", "two", json!("2.json"))]).unwrap_err().contains("circle"));
    assert!(read(&s, &[page("s1", "one", json!("https://evil.example/2.json"))]).unwrap_err().contains("not one of the addresses"));
    assert!(read(&s, &[json!({ "items": [], "nextUrl": null })]).unwrap_err().contains("snapshotId"));
}

#[test]
fn a_program_is_asked_with_the_mark_it_gave() {
    let s = site(json!({ "kind": "api", "listUrl": "https://mods.example.org/v1/mods?lang=en", "detailUrlTemplate": "https://mods.example.org/v1/mods/{listingId}" }));
    let heroes = HeroTable::builtin();
    let mut reader = Reader::new(&s, &heroes);
    let first = at(s.list.first());
    let next = reader.page(json!({ "items": [{ "id": "a b/ä", "title": "One", "availability": "available" }], "nextCursor": "x&y=1" }).to_string().as_bytes(), &first).unwrap().unwrap();
    assert_eq!(next.as_str(), "https://mods.example.org/v1/mods?lang=en&cursor=x%26y%3D1&limit=100");
    assert!(reader.page(br#"{ "items": [] }"#, &next).unwrap_err().contains("another one follows"));
    assert_eq!(reader.page(br#"{ "items": [], "nextCursor": null }"#, &next).unwrap(), None);
    // What is missing is on the mod's own page.
    let entry = reader.mods.remove(0);
    assert_eq!(entry.wants(), Some("https://mods.example.org/v1/mods/a%20b%2F%C3%A4"));
    assert!(entry.clone().done().unwrap_err().contains("names no file"));
    let mut full = a_mod("a b/ä");
    full["release"] = Value::Null;
    full["releaseUrl"] = json!("a/current");
    let page = at("https://mods.example.org/v1/mods/a");
    let entry = entry.take(&s, &heroes, full.to_string().as_bytes(), &page).unwrap();
    assert_eq!((entry.entry.title.as_str(), entry.wants()), ("Winter Geist", Some("https://mods.example.org/v1/mods/a/current")));
    let entry = entry.take(&s, &heroes, a_mod("x")["release"].to_string().as_bytes(), &page).unwrap();
    assert_eq!(entry.wants(), None);
    assert_eq!(entry.done().unwrap().release.unwrap().revision, "c1");
    // Another mod's page is not this one's.
    let entry = Listed { detail: Some(String::new()), ..read(&files_site(), &[json!({ "snapshotId": "s", "items": [a_mod("one")] })]).unwrap().remove(0) };
    assert!(entry.take(&s, &heroes, a_mod("two").to_string().as_bytes(), &page).unwrap_err().contains("is about"));
}

#[test]
fn an_entry_that_cannot_be_read_does_not_take_the_others_with_it() {
    let s = files_site();
    let heroes = HeroTable::builtin();
    let broken = |change: &dyn Fn(&mut Value)| {
        let mut v = a_mod("bad");
        change(&mut v);
        let mut reader = Reader::new(&s, &heroes);
        reader.page(json!({ "snapshotId": "s", "items": [a_mod("good"), v] }).to_string().as_bytes(), &at(s.list.first())).unwrap();
        assert_eq!((reader.mods.len(), reader.skipped), (1, 1));
        reader.why.unwrap()
    };
    assert!(broken(&|v| v["title"] = json!(5)).contains("\"bad\": \"title\" is not a text"));
    assert!(broken(&|v| v["availability"] = json!("maybe")).contains("whether it can be had"));
    assert!(broken(&|v| v["release"]["dependencies"] = json!([1])).contains("other mods"));
    assert!(broken(&|v| v["release"]["artifacts"] = json!([])).contains("1 to 100 files"));
    let file = |name: &'static str, value: Value| broken(&move |v| v["release"]["artifacts"][0][name] = value.clone());
    assert!(file("filename", json!("../winter.zip")).contains("not a name"));
    assert!(file("filename", json!("winter.vpk")).contains("not a name for a .zip"));
    assert!(file("filename", json!("con.zip")).contains("not a name"));
    assert!(file("format", json!("exe")).contains("not a .vpk"));
    assert!(file("download", json!({ "url": "https://evil.example/w.zip" })).contains("not one of the addresses"));
    assert!(file("download", json!({ "url": "https://files.example.org/w.zip", "resolverUrl": "https://mods.example.org/w" })).contains("one address"));
    assert!(file("hashes", json!({ "sha256": "12" })).contains("checksum"));
    assert!(file("hashes", json!({ "crc32": "12345678" })).contains("does not know"));
    // One that cannot be had is listed without a file.
    let mut v = a_mod("later");
    v["availability"] = json!("unavailable");
    let m = read(&s, &[json!({ "snapshotId": "s", "items": [v] })]).unwrap().remove(0).done().unwrap();
    assert!(!m.available && m.release.is_none());
}

#[test]
fn an_authors_choices_have_to_fit_together() {
    let s = files_site();
    let plan = json!({
        "mode": "components",
        "components": [
            { "id": "base", "label": "Base", "files": [{ "artifactId": "f1", "path": "base/pak01_dir.vpk" }] },
            { "id": "blue", "label": "Blue", "files": [{ "artifactId": "f1", "path": "blue/pak01_dir.vpk" }] },
            { "id": "red", "label": "Red", "files": [{ "artifactId": "f1", "path": "red/pak01_dir.vpk" }] },
        ],
        "requiredComponents": ["base"],
        "choiceGroups": [{ "id": "color", "label": "Color", "minSelections": 1, "maxSelections": 1, "componentIds": ["blue", "red"], "defaultComponentIds": ["blue"] }],
    });
    let with = |change: &dyn Fn(&mut Value)| {
        let mut plan = plan.clone();
        change(&mut plan);
        let mut release = a_mod("x")["release"].clone();
        release["installation"] = plan;
        super::release(&s, &release, &at(HOME)).map(|r| r.choices.unwrap())
    };
    let good = with(&|_| {}).unwrap();
    assert_eq!((good.parts.len(), good.always.as_slice(), good.groups[0].usual.as_slice()), (3, &["base".to_string()][..], &["blue".to_string()][..]));
    assert_eq!(good.parts[1].vpks, [("f1".to_string(), "blue/pak01_dir.vpk".to_string())]);
    assert!(with(&|p| p["choiceGroups"][0]["defaultComponentIds"] = json!([])).is_ok(), "then somebody has to choose");
    type Change = Box<dyn Fn(&mut Value)>;
    let faults: Vec<Change> = vec![
        Box::new(|p| p["components"] = json!([])),
        Box::new(|p| p["components"][0]["files"][0]["path"] = json!("../pak01_dir.vpk")),
        Box::new(|p| p["components"][0]["files"][0]["path"] = json!("base/run.exe")),
        Box::new(|p| p["components"][0]["files"][0]["artifactId"] = json!("f2")),
        Box::new(|p| p["components"][1]["id"] = json!("base")),
        Box::new(|p| p["requiredComponents"] = json!([])),
        Box::new(|p| p["requiredComponents"] = json!(["base", "blue"])),
        Box::new(|p| p["requiredComponents"] = json!(["base", "green"])),
        Box::new(|p| p["choiceGroups"][0]["minSelections"] = json!(2)),
        Box::new(|p| p["choiceGroups"][0]["maxSelections"] = json!(3)),
        Box::new(|p| p["choiceGroups"][0]["defaultComponentIds"] = json!(["blue", "red"])),
    ];
    for (i, fault) in faults.iter().enumerate() {
        assert!(with(fault).unwrap_err().contains("do not fit together"), "fault {i}");
    }
}

#[test]
fn a_site_answers_with_an_address_for_its_files() {
    let s = files_site();
    let asked = at("https://mods.example.org/resolve/1");
    assert_eq!(answered(&s, br#"{ "url": "https://files.example.org/x.zip?key=1" }"#, &asked).unwrap().as_str(), "https://files.example.org/x.zip?key=1");
    assert!(answered(&s, br#"{ "url": "https://evil.example/x.zip" }"#, &asked).is_err());
    assert!(answered(&s, b"{}", &asked).is_err());
}

#[test]
fn sites_and_their_lists_are_kept() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sites");
    let mut book = Book::open(path.clone());
    let s = files_site();
    book.add(s.clone(), 100).unwrap();
    let mods: Vec<SiteMod> = read(&s, &[json!({ "snapshotId": "s", "items": [a_mod("one"), a_mod("two")] })]).unwrap().into_iter().map(|m| m.done().unwrap()).collect();
    book.keep(&s.key, &mods, 200).unwrap();
    book.change(&s.key, |s| s.trusted = true).unwrap();
    let mut book = Book::open(path.clone());
    let kept = book.get(&s.key).unwrap().clone();
    assert_eq!((kept.added_at, kept.read_at, kept.mods, kept.trusted), (100, Some(200), 2, true));
    assert_eq!(*book.mods(&s.key), mods);
    // Looked at again: what was set stays, unless it uses other addresses.
    book.add(Site { name: "New name".into(), ..s.clone() }, 300).unwrap();
    let kept = book.get(&s.key).unwrap();
    assert_eq!((kept.name.as_str(), kept.added_at, kept.mods, kept.trusted), ("New name", 100, 2, true));
    let mut moved = s.clone();
    moved.hosts.files.push("https://cdn.example.net".into());
    book.add(moved, 300).unwrap();
    assert!(!book.get(&s.key).unwrap().trusted, "somebody has to look at them");
    book.remove(&s.key).unwrap();
    assert!(book.all().is_empty() && book.mods(&s.key).is_empty() && book.get(&s.key).is_err());
    assert!(!path.join(format!("{}.json", s.key)).exists());
}

#[test]
fn earlier_versions_are_read_where_a_site_has_them() {
    // Without the site saying so, an address for them is not looked at.
    let mut entry = a_mod("a");
    entry["releaseHistoryUrl"] = json!("./history/a.json");
    let list = |s: &Site| read(s, &[json!({ "snapshotId": "s", "items": [entry.clone()] })]).unwrap().remove(0).done().unwrap().history;
    let mut s = files_site();
    assert_eq!(list(&s), None);
    s.history = true;
    assert!(list(&s).unwrap().ends_with("/history/a.json"));

    let page = json!({ "items": [
        { "id": "r2", "contentRevision": "c2", "version": "2.0", "publishedAt": "2026-12-01T00:00:00Z", "changelog": "more", "artifacts": [{ "size": 3 }, { "size": 4 }] },
        { "version": "without an id" },
        { "id": "r1", "artifacts": [{ "size": 3 }, {}] },
        { "id": "r2" }
    ], "nextCursor": "p2" });
    let found = versions(page.to_string().as_bytes()).unwrap();
    assert_eq!(found.items.iter().map(|v| (v.id.as_str(), v.revision.as_deref(), v.size)).collect::<Vec<_>>(), [("r2", Some("c2"), Some(7)), ("r1", None, None)], "one that cannot be read is left out");
    assert_eq!(found.next.as_deref(), Some("p2"));
    assert_eq!(versions(br#"{ "items": [], "nextCursor": null }"#).unwrap(), Versions::default());
    assert!(versions(b"{}").unwrap_err().contains("not a list of versions"));
}

#[test]
fn a_list_can_be_searched() {
    let s = files_site();
    let mut mods: Vec<SiteMod> = read(&s, &[json!({ "snapshotId": "s", "items": [a_mod("b"), a_mod("a"), a_mod("c")] })]).unwrap().into_iter().map(|m| m.done().unwrap()).collect();
    (mods[1].title, mods[1].nsfw, mods[1].hero, mods[1].updated_at) = ("Aurora".into(), None, None, Some(9_999_999_999));
    (mods[2].title, mods[2].nsfw) = ("Zebra".into(), Some(true));
    let ids = |search: Search| find(&mods, &search).iter().map(|m| m.id.clone()).collect::<Vec<_>>().join("");
    assert_eq!(ids(Search::default()), "abc", "newest first, then as the site has them");
    assert_eq!(ids(Search { order: Order::Name, ..Search::default() }), "abc");
    assert_eq!(ids(Search { text: "SNOW ann winter".into(), ..Search::default() }), "b");
    assert_eq!(ids(Search { hero: Some("Lady Geist".into()), ..Search::default() }), "bc");
    assert_eq!(ids(Search { nsfw: Nsfw::Hidden, ..Search::default() }), "b", "what the site does not say is out");
    assert_eq!(ids(Search { nsfw: Nsfw::Only, ..Search::default() }), "c");
    assert_eq!(ids(Search { category: Some("Maps".into()), ..Search::default() }), "");
}

#[test]
fn heroes_go_by_the_names_of_the_format() {
    let heroes = HeroTable::builtin();
    for (id, name) in [("lady-geist", "Lady Geist"), ("mo-and-krill", "Mo & Krill"), ("abrams", "Abrams"), ("the-doorman", "Doorman"), ("nurse-harrow", "Nurse Harrow")] {
        assert_eq!(hero_name(&heroes, id).as_deref(), Some(name), "{id}");
    }
    assert_eq!(hero_name(&heroes, "nobody"), None);
}

#[test]
fn the_library_gets_the_beginning_of_a_description() {
    let s = files_site();
    let entry = read(&s, &[json!({ "snapshotId": "s", "items": [a_mod("a")] })]).unwrap().remove(0).done().unwrap();
    let about = |text: &str, markdown: bool| SiteMod { description: Some(text.into()), markdown, ..entry.clone() }.about();
    assert_eq!(about("# Red *Haze*\n\n![shot](https://a.example/1.png)\n- by [Ann](https://a.example/ann), with `glow`", true).as_deref(), Some("Red Haze by Ann, with glow"));
    // A bracket that is no link stays, and so does everything of a plain text.
    assert_eq!(about("a [b] c", true).as_deref(), Some("a [b] c"));
    assert_eq!(about("2 * 3\n# 4", false).as_deref(), Some("2 * 3 # 4"));
    let long = about(&"wörd ".repeat(100), false).unwrap();
    assert_eq!((long.chars().count(), long.ends_with('…')), (240, true));
    assert_eq!(about(" \n ", false), None);
}

#[test]
fn the_example_in_the_documents_is_a_source() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/mod-source/");
    let bytes = |name: &str| std::fs::read(format!("{folder}{name}")).unwrap();
    let url = at("https://raw.githubusercontent.com/ZHUM-REPO/dcmm/main/docs/mod-source/source.json");
    let site = describe(&bytes("source.json"), &url).unwrap();
    let heroes = HeroTable::builtin();
    let mut reader = Reader::new(&site, &heroes);
    assert_eq!(reader.page(&bytes("list.json"), &at(site.list.first())), Ok(None));
    assert_eq!((reader.skipped, reader.mods.len()), (0, 2), "{:?}", reader.why);
    for found in reader.mods {
        let entry = found.done().unwrap();
        let release = entry.release.unwrap();
        let file = &release.files[0];
        let (sum, size) = crate::selfupdate::hash_file(std::path::Path::new(&format!("{folder}files/{}", file.name))).unwrap();
        assert_eq!((file.sha256.as_deref(), file.size), (Some(sum.as_str()), Some(size)));
        assert_eq!(file.place, FilePlace::Url(format!("https://raw.githubusercontent.com/ZHUM-REPO/dcmm/main/docs/mod-source/files/{}", file.name)));
        assert!(std::path::Path::new(&format!("{folder}pictures/{}", entry.images[0].rsplit('/').next().unwrap())).exists());
        // The VPKs its parts name are in the file.
        let mut zip = zip::ZipArchive::new(std::fs::File::open(format!("{folder}files/{}", file.name)).unwrap()).unwrap();
        for (_, path) in release.choices.iter().flat_map(|c| &c.parts).flat_map(|p| &p.vpks) {
            assert!(zip.by_name(path).is_ok(), "{path}");
        }
    }
}

/// A mod of the library with files of the listing "m", as (id, revision, name).
fn held(files: &[(&str, &str, &str)]) -> InstalledMod {
    let files: Vec<Value> = files.iter().map(|(id, revision, name)| json!({ "key": format!("{id}@{revision}"), "fileId": 1, "fileName": name, "fileAdded": 1, "installedAt": 1, "remote": { "id": id, "revision": revision } })).collect();
    let source = json!({ "type": "site", "site": "k", "siteName": "S", "listing": "m", "itemId": 1, "fileId": 1, "fileName": "x.zip", "fileAdded": 1, "file": { "id": "f1", "revision": "c0" } });
    serde_json::from_value(json!({ "id": "x", "name": "x", "source": source, "installedAt": 1, "updatedAt": 1, "size": 1, "units": [], "files": files })).unwrap()
}

#[test]
fn a_mod_of_a_site_is_out_of_date_when_the_site_says_its_files_changed() {
    let s = files_site();
    let with = |files: &[(&str, &str)]| {
        let mut entry = a_mod("m");
        let artifact = entry["release"]["artifacts"][0].clone();
        entry["release"]["artifacts"] = files.iter().map(|(id, name)| { let mut f = artifact.clone(); (f["id"], f["filename"]) = (json!(id), json!(name)); f }).collect();
        read(&s, &[json!({ "snapshotId": "s", "items": [entry] })]).unwrap().remove(0).done().unwrap()
    };
    // The present revision of all is "c1".
    let found = |entry: &SiteMod, files: &[(&str, &str, &str)]| {
        updates("k", Some(entry), &held(files), 7).into_iter().map(|(_, u)| u.map_or("-".to_string(), |u| u.remote.unwrap().id)).collect::<Vec<_>>().join(" ")
    };
    let one = with(&[("f1", "winter.zip")]);
    assert_eq!(found(&one, &[("f1", "c1", "winter.zip")]), "-", "the one it holds");
    assert_eq!(found(&one, &[("f1", "c0", "other name.zip")]), "f1", "the same name for programs");
    assert_eq!(found(&one, &[("old", "c0", "other name.zip")]), "f1", "the only one for the only one");
    let two = with(&[("n1", "winter_v2.zip"), ("n2", "summer_v2.zip")]);
    assert_eq!(found(&two, &[("o2", "c0", "summer.zip"), ("o1", "c0", "winter.zip")]), "n2 n1", "by their names");
    assert_eq!(found(&two, &[("o3", "c0", "autumn.zip")]), "-", "nothing says which it became");
    assert_eq!(found(&two, &[("n1", "c1", "winter_v2.zip"), ("o1", "c0", "winter.zip")]), "- -", "the newer one is there already");
    let (_, update) = updates("k", Some(&one), &held(&[("f1", "c0", "winter.zip")]), 7).remove(0);
    let update = update.unwrap();
    assert_eq!((update.file_name.as_str(), update.version.as_deref(), update.file_size, update.checked_at), ("winter.zip", Some("1.2"), 5, 7));
    assert_eq!(update.file_id, file_number("k", "m", "f1", "c1"));
    // Taken out of the list, or not to be had: nothing to update to.
    assert_eq!(updates("k", None, &held(&[("f1", "c0", "winter.zip")]), 7), [("f1@c0".to_string(), None)]);
    let away = SiteMod { available: false, ..one };
    assert_eq!(updates("k", Some(&away), &held(&[("f1", "c0", "winter.zip")]), 7)[0].1, None);
}

#[test]
fn a_button_on_a_website_names_a_source_and_a_mod() {
    let read = |link: &str| button(link).map(|r| r.map(|b| (b.url, b.wanted.map(|w| (w.site, w.listing, w.file)))));
    let source = "https%3A%2F%2Fmods.example.org%2F.well-known%2Fdmm-source.json";
    let url = "https://mods.example.org/.well-known/dmm-source.json".to_string();
    assert_eq!(read(&format!("dcmm://sources/add?url={source}")), Some(Ok((url.clone(), None))));
    let site = key("https://mods.example.org", "my+community");
    let full = format!("DCMM:sources/install?url={source}&source=my+community&listing=red%20%26%20blue&release=r-1&artifact=a%2Bb");
    assert_eq!(read(&full), Some(Ok((url.clone(), Some((site.clone(), "red & blue".into(), Some("a+b".into())))))));
    assert_eq!(read(&format!("dcmm://sources/install/?url={source}&source=my%2Bcommunity&listing=x")), Some(Ok((url, Some((site, "x".into(), None))))));
    // Other links are not for this, and what is not whole is refused.
    for other in ["dcmm://install?model=Mod&id=5", "dcmm:https://gamebanana.com/mmdl/1,Mod,2", "https://sources/add?url=x", "", "dcmm"] {
        assert_eq!(read(other), None, "{other}");
    }
    for broken in ["dcmm://sources/add", "dcmm://sources/add?url=http%3A%2F%2Fa.example%2Fx.json", "dcmm://sources/add?url=https%3A%2F%2F192.168.0.1%2F", &format!("dcmm://sources/install?url={source}&source=a"), &format!("dcmm://sources/install?url={source}&listing=a"), &format!("dcmm://sources/wipe?url={source}")] {
        assert!(matches!(read(broken), Some(Err(_))), "{broken}");
    }
}

#[test]
fn a_choice_of_parts_becomes_vpks_and_can_be_read_back() {
    let part = |id: &str, vpks: &[(&str, &str)]| Part { id: id.into(), label: id.into(), vpks: vpks.iter().map(|(f, p)| (f.to_string(), p.to_string())).collect() };
    let group = |id: &str, least, most, parts: &[&str]| Group { id: id.into(), label: id.into(), least, most, parts: parts.iter().map(|p| p.to_string()).collect(), usual: Vec::new() };
    let choices = Choices {
        parts: vec![part("base", &[("f1", "base/a.vpk")]), part("blue", &[("f1", "blue/a.vpk"), ("f2", "blue.vpk")]), part("red", &[("f1", "red/a.vpk")]), part("hat", &[("f3", "hat.vpk")]), part("bow", &[("f3", "bow.vpk")])],
        always: vec!["base".into()],
        groups: vec![group("Color", 1, 1, &["blue", "red"]), group("Extras", 0, 2, &["hat", "bow"])],
    };
    let vpks = |parts: &[&str]| choices.vpks(&parts.iter().map(|p| p.to_string()).collect::<Vec<_>>()).map(|v| v.into_iter().map(|(f, p)| format!("{f}:{p}")).collect::<Vec<_>>().join(" "));
    assert_eq!(vpks(&["blue"]).unwrap(), "f1:base/a.vpk f1:blue/a.vpk f2:blue.vpk");
    assert_eq!(vpks(&["bow", "red", "base"]).unwrap(), "f1:base/a.vpk f1:red/a.vpk f3:bow.vpk");
    assert_eq!(vpks(&[]).unwrap_err(), "\"Color\" needs 1 of its parts, not 0");
    assert_eq!(vpks(&["blue", "red"]).unwrap_err(), "\"Color\" needs 1 of its parts, not 2");
    assert_eq!(vpks(&["blue", "green"]).unwrap_err(), "the mod has no part \"green\" any more");
    // What is in use in the library says what was chosen.
    let unit = |label: &str, part: &str, on: bool| json!({ "label": label, "file": label.replace('/', "_"), "enabled": on, "size": 1, "entryCount": 1, "part": part });
    let file = |key: &str, id: &str| json!({ "key": key, "fileId": 1, "fileName": "x.zip", "fileAdded": 0, "remote": { "id": id, "revision": "1" } });
    let m: InstalledMod = serde_json::from_value(json!({
        "id": "m", "name": "m", "source": { "type": "local", "originalPath": "" }, "installedAt": 0, "updatedAt": 0, "size": 1,
        "files": [file("k1", "f1"), file("k2", "f2"), file("k3", "f3")],
        "units": [unit("Base/a.vpk", "k1", true), unit("blue/a.vpk", "k1", true), unit("red/a.vpk", "k1", true), unit("blue.vpk", "k2", false), unit("hat.vpk", "k3", false), unit("bow.vpk", "k3", true)],
    }))
    .unwrap();
    assert_eq!(choices.chosen(&m), ["red", "bow"]);
}
