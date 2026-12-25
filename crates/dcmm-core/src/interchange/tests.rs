use super::*;

#[test]
fn a_document_reads_and_writes_the_shape_of_the_format() {
    let text = r#"{
      "format": "deadlock-mod-interchange",
      "version": 1,
      "createdAt": "2026-10-07T12:25:01.000Z",
      "source": { "manager": "some-manager", "managerVersion": "2.0.0", "profileName": "Default" },
      "contents": ["mods", "profiles", "crosshairs"],
      "mods": [{
        "key": "gamebanana:mod:650634", "name": "QOL", "enabled": true, "order": 0,
        "origin": { "provider": "gamebanana", "submissionType": "mod", "submissionId": "650634", "fileId": 1720039, "fileName": "qol.zip" },
        "author": "someone", "description": null, "category": "Fixes", "hero": null,
        "thumbnailUrl": null, "link": "https://gamebanana.com/mods/650634", "nsfw": false,
        "files": [{ "name": "qol_dir.vpk", "path": "files/0000-qol/qol_dir.vpk", "sha256": "ab", "size": 3, "selected": true }],
        "extensions": { "some-manager": { "modId": "650634" } },
        "unknownField": 1
      }, {
        "key": "local:abc", "name": "Mine", "enabled": false, "order": 1,
        "origin": { "provider": "local" },
        "files": [{ "name": "a.vpk", "path": "files/0001-mine/a.vpk", "selected": false }]
      }],
      "profiles": [{ "key": "profile:default", "name": "Default", "active": true,
        "mods": [{ "modKey": "gamebanana:mod:650634", "enabled": true, "order": 0 }] }],
      "crosshairs": [{ "key": "crosshair:1", "name": "Dot", "convars": { "citadel_crosshair_pip_gap": "4" } }]
    }"#;
    let doc: Document = serde_json::from_str(text).unwrap();
    assert_eq!(doc.format, FORMAT);
    assert_eq!(doc.mods.len(), 2);
    assert!(matches!(&doc.mods[0].origin, Origin::GameBanana { submission_id, file_id: Some(1720039), .. } if submission_id == "650634"));
    assert!(matches!(&doc.mods[1].origin, Origin::Local { local_id: None }));
    assert!(!doc.mods[1].files[0].is_selected());
    assert_eq!(doc.crosshairs[0].convars["citadel_crosshair_pip_gap"], "4");
    // Written again, the same names come out.
    let back = serde_json::to_value(&doc).unwrap();
    assert_eq!(back["mods"][0]["origin"]["provider"], "gamebanana");
    assert_eq!(back["mods"][0]["origin"]["submissionId"], "650634");
    assert_eq!(back["mods"][0]["thumbnailUrl"], Value::Null);
    assert_eq!(back["profiles"][0]["mods"][0]["modKey"], "gamebanana:mod:650634");
    assert_eq!(back["mods"][1]["origin"], serde_json::json!({ "provider": "local" }));
    // The smallest valid document.
    let small: Document = serde_json::from_str(r#"{ "format": "deadlock-mod-interchange", "version": 1, "mods": [] }"#).unwrap();
    assert!(small.mods.is_empty() && small.profiles.is_empty());
}

#[test]
fn slugs_are_short_and_safe() {
    assert_eq!(slug("Haze: Noir Detective!"), "haze_noir_detective");
    assert_eq!(slug("  ---  "), "mod");
    assert_eq!(slug("Ünïcode Skin"), "n_code_skin");
    assert_eq!(slug(&"x".repeat(80)).len(), 40);
}
