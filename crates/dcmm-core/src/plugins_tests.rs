use super::*;
use serde_json::json;
use std::io::{Cursor, Write};

fn zip_of(files: &[(&str, &[u8])]) -> Cursor<Vec<u8>> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (path, bytes) in files {
        zip.start_file(*path, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(bytes).unwrap();
    }
    let mut out = zip.finish().unwrap();
    out.set_position(0);
    out
}

fn a_manifest() -> Value {
    json!({ "format": "dcmm-plugin", "api": 1, "id": "soul-diary", "name": "Soul  Diary", "version": "1.0", "author": "ann", "description": "Notes.", "homepage": "https://ann.example/diary", "icon": "pictures/icon.svg", "may": ["game", "library.read", "game"], "hosts": ["https://api.ann.example/"] })
}

fn package(manifest: &Value, more: &[(&str, &[u8])]) -> Result<Package> {
    let manifest = manifest.to_string();
    let mut files: Vec<(&str, &[u8])> = vec![("manifest.json", manifest.as_bytes()), ("plugin.js", b"dcmm.show(1)"), ("pictures/icon.svg", b"<svg/>")];
    files.extend(more);
    read(zip_of(&files))
}

fn refused(manifest: Value) -> String {
    package(&manifest, &[]).unwrap_err().to_string()
}

fn with(name: &str, value: Value) -> Value {
    let mut manifest = a_manifest();
    manifest[name] = value;
    manifest
}

#[test]
fn a_package_says_what_it_is_and_what_it_wants() {
    let p = package(&a_manifest(), &[("js/app.js", b"1")]).unwrap();
    let m = &p.manifest;
    assert_eq!((m.id.as_str(), m.name.as_str(), m.script.as_str(), m.author.as_deref()), ("soul-diary", "Soul Diary", "plugin.js", Some("ann")));
    assert_eq!(m.may, [May::ReadLibrary, May::Game], "each once, in one order");
    assert_eq!(m.hosts, ["https://api.ann.example"]);
    assert_eq!(p.files.keys().map(String::as_str).collect::<Vec<_>>(), ["js/app.js", "manifest.json", "pictures/icon.svg", "plugin.js"]);
}

#[test]
fn the_kinds_of_game_files_are_named_and_no_others_are_read() {
    let m = package(&with("gameFiles", json!([".VDATA_C", "vtex_c", "vdata_c"])), &[]).unwrap().manifest;
    assert_eq!(m.game_files, ["vdata_c", "vtex_c"], "without the dot, each once");
    assert!(m.may_read("vdata_c").is_ok() && m.may_read("vsnd_c").unwrap_err().contains("not one of the kinds"));
    assert!(package(&a_manifest(), &[]).unwrap().manifest.may_read("vdata_c").is_err(), "none without saying so");
    for wrong in [json!(["../x"]), json!(["a.b"]), json!([""]), json!(["x".repeat(17)])] {
        assert!(refused(with("gameFiles", wrong)).contains("no kind of file"));
    }
    let many: Vec<String> = (0..21).map(|i| format!("k{i}")).collect();
    assert!(refused(with("gameFiles", json!(many))).contains("more than 20 kinds"));
}

#[test]
fn what_is_no_plugin_is_not_read() {
    for (manifest, why) in [
        (with("format", json!("other")), "not a plugin for DCMM"),
        (with("api", json!(2)), "newer DCMM"),
        (with("api", json!("1")), "does not say"),
        (with("id", json!("../up")), "small letters"),
        (with("id", json!("con")), "small letters"),
        (with("id", json!("-a-")), "small letters"),
        (with("name", json!(null)), "\"name\" is missing"),
        (with("name", json!("x".repeat(61))), "longer than 60"),
        (with("may", json!(["files.write"])), "\"files.write\", which this DCMM does not know"),
        (with("may", json!("game")), "not a list"),
        (with("hosts", json!(["http://a.example"])), "https:// and a host"),
        (with("hosts", json!(["https://a.example/path"])), "without a path"),
        (with("hosts", json!(["https://192.168.0.1"])), "https:// and a host"),
        (with("script", json!("other.js")), "its script \"other.js\" is not in it"),
        (with("script", json!("pictures/icon.svg")), "is not in it"),
        (with("style", json!("plugin.js")), "its style"),
        (with("icon", json!("plugin.js")), "is not in it"),
    ] {
        let said = refused(manifest);
        assert!(said.contains(why), "{said} / {why}");
    }
    assert!(read(Cursor::new(b"no zip".to_vec())).unwrap_err().to_string().contains("not a .zip"));
    assert!(read(zip_of(&[("a.js", b"")])).unwrap_err().to_string().contains("no manifest.json"));
    assert!(read(zip_of(&[("manifest.json", b"{")])).unwrap_err().to_string().contains("not JSON"));
}

#[test]
fn a_package_holds_only_files_of_pages_at_places_of_its_own() {
    for (path, why) in [("../out.js", "cannot be used"), ("/etc/x.js", "cannot be used"), ("a/../../x.js", "cannot be used"), ("C:/x.js", "cannot be used"), ("nul.js", "cannot be used"), ("run.exe", "no kind of file"), ("noending", "no kind of file"), ("index.html", "no kind of file"), ("PLUGIN.js", "same name")] {
        let said = package(&a_manifest(), &[(path, b"")]).unwrap_err().to_string();
        assert!(said.contains(why), "{path}: {said}");
    }
    // What systems leave in archives is passed over.
    assert!(!package(&a_manifest(), &[("__MACOSX/plugin.js", b""), (".gitignore", b""), ("js/.DS_Store", b"")]).unwrap().files.keys().any(|p| p.contains('.') && p.contains("DS_Store")));
    // A folder that was zipped as a whole.
    let text = a_manifest().to_string();
    let deep = read(zip_of(&[("diary-main/manifest.json", text.as_bytes()), ("diary-main/plugin.js", b""), ("diary-main/pictures/icon.svg", b"")])).unwrap();
    assert!(deep.files.contains_key("plugin.js"));
}

#[test]
fn plugins_are_kept_replaced_and_removed() {
    let dir = tempfile::tempdir().unwrap();
    let mut shelf = Shelf::open(dir.path().to_path_buf());
    shelf.add(package(&a_manifest(), &[("old.js", b"old")]).unwrap(), 7).unwrap();
    assert_eq!(shelf.file("soul-diary", "old.js"), Some((b"old".to_vec(), "text/javascript; charset=utf-8")));
    assert_eq!(shelf.file("soul-diary", "../../plugins.json"), None);
    assert_eq!(shelf.file("other", "plugin.js"), None);
    shelf.keep("soul-diary", &json!({ "n": 1 })).unwrap();
    assert!(shelf.keep("soul-diary", &json!([1])).is_err());
    assert!(shelf.keep("soul-diary", &json!({ "n": "x".repeat(MOST_KEPT) })).is_err());
    // A newer version takes the place of the old one, whose files go; what it kept stays.
    shelf.add(package(&with("version", json!("2.0")), &[("new.js", b"new")]).unwrap(), 9).unwrap();
    let mut shelf = Shelf::open(dir.path().to_path_buf());
    assert_eq!(shelf.all().iter().map(|p| (p.manifest.version.as_str(), p.added_at, p.enabled)).collect::<Vec<_>>(), [("2.0", 7, true)]);
    assert_eq!((shelf.file("soul-diary", "old.js"), shelf.kept_of("soul-diary").unwrap()), (None, json!({ "n": 1 })));
    let ask = |url: &str| shelf.get("soul-diary").unwrap().manifest.may_ask(&Url::parse(url).unwrap());
    assert!(ask("https://api.ann.example/x?y=1").is_ok());
    assert!(ask("https://ann.example/").unwrap_err().contains("not one of the hosts"));
    assert!(ask("http://api.ann.example/").is_err());
    // Switched off, nothing of it is given out.
    shelf.enable("soul-diary", false).unwrap();
    assert_eq!(shelf.file("soul-diary", "new.js"), None);
    shelf.remove("soul-diary").unwrap();
    assert!(shelf.all().is_empty() && !dir.path().join("files/soul-diary").exists() && !dir.path().join("kept/soul-diary.json").exists());
    assert!(shelf.remove("soul-diary").is_err());
}

/// The package in the documents is what lies beside it.
#[test]
fn the_example_in_the_documents_is_a_plugin() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/plugins/session-log");
    let package = read_file(Path::new(&format!("{folder}.zip"))).unwrap();
    assert_eq!((package.manifest.id.as_str(), package.manifest.style.as_deref()), ("session-log", Some("look.css")));
    // Git may have given the files the line ends of Windows.
    let plain = |bytes: Vec<u8>| String::from_utf8(bytes).unwrap().replace("\r\n", "\n");
    let beside = std::fs::read_dir(folder).unwrap().map(|e| e.unwrap()).map(|e| (e.file_name().into_string().unwrap(), plain(std::fs::read(e.path()).unwrap())));
    assert_eq!(package.files.into_iter().map(|(name, bytes)| (name, plain(bytes))).collect::<BTreeMap<_, _>>(), beside.collect());
}
