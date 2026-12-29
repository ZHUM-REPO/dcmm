use super::*;
use serde_json::Value;

#[test]
fn pasted_addresses_name_their_submission() {
    assert_eq!(parse_item_url("https://gamebanana.com/mods/123456"), Some(("Mod", 123456)));
    assert_eq!(parse_item_url("  https://gamebanana.com/sounds/77  "), Some(("Sound", 77)));
    assert_eq!(parse_item_url("gamebanana.com/wips/100671"), Some(("Wip", 100671)));
    assert_eq!(parse_item_url("gamebanana.com/mods/5/"), Some(("Mod", 5)));
    assert_eq!(parse_item_url("http://www.gamebanana.com/mods/42?tab=files#x"), Some(("Mod", 42)));
    assert_eq!(parse_item_url("HTTPS://GameBanana.com/Mods/9"), Some(("Mod", 9)));
    for bad in [
        "",
        "haze skin",
        "https://gamebanana.com/",
        "https://gamebanana.com/mods/",
        "https://gamebanana.com/mods/abc",
        "https://gamebanana.com/mods/0",
        "https://gamebanana.com/members/123",
        "https://gamebanana.com/mods/12345678901234567890",
        "https://gamebanana.com.evil.test/mods/1",
        "https://evil.test/gamebanana.com/mods/1",
        "https://files.gamebanana.com/mods/1",
    ] {
        assert_eq!(parse_item_url(bad), None, "{bad:?}");
    }
}
use serde_json::json;

fn sample_record() -> Value {
    json!({
        "_idRow": 567890,
        "_sModelName": "Mod",
        "_sName": "Neon Infernus",
        "_sProfileUrl": "https://gamebanana.com/mods/567890",
        "_tsDateAdded": 1790000000,
        "_tsDateModified": 1790500000,
        "_bHasFiles": true,
        "_nLikeCount": 42,
        "_nViewCount": 1234,
        "_aSubmitter": {
            "_idRow": 1,
            "_sName": "modder",
            "_sAvatarUrl": "https://images.gamebanana.com/img/av/abc.png"
        },
        "_aPreviewMedia": {
            "_aImages": [
                {
                    "_sType": "screenshot",
                    "_sBaseUrl": "https://images.gamebanana.com/img/ss/mods",
                    "_sFile": "full.jpg",
                    "_sFile220": "220-90_full.jpg",
                    "_sFile530": "530-90_full.jpg"
                },
                { "_sBaseUrl": "https://images.gamebanana.com/img/ss/mods", "_sFile": "second.jpg" },
                { "_sBaseUrl": "https://evil.example/img", "_sFile": "x.jpg" }
            ]
        },
        "_aRootCategory": { "_sName": "Skins", "_sProfileUrl": "https://gamebanana.com/mods/cats/1" },
        "_aSubCategory": { "_sName": "Infernus" }
    })
}

#[test]
fn list_url_for_browsing() {
    let url = list_url(&ListQuery {
        page: 2,
        per_page: 500,
        sort: Sort::Likes,
        category_id: Some(33295),
        ..ListQuery::default()
    })
    .unwrap();
    assert!(url.starts_with("https://gamebanana.com/apiv11/Mod/Index?"));
    assert!(url.contains("_idGameRow=20948"));
    assert!(url.contains("_aFilters%5BGeneric_Game%5D=20948"));
    assert!(url.contains("_aFilters%5BGeneric_Category%5D=33295"));
    assert!(url.contains("_nPerpage=50"), "page size is capped");
    assert!(url.contains("_nPage=2"));
    assert!(url.contains("_sSort=Generic_MostLiked"));
    assert!(!url.contains("_sSearchString"));
}

#[test]
fn searching_keeps_the_sort_order_and_the_category() {
    // A text is a name filter on the list endpoint, so "most liked" and a
    // category still apply (the search endpoint ignores both).
    let url = list_url(&ListQuery {
        search: Some("  haze  ".into()),
        sort: Sort::Likes,
        category_id: Some(33295),
        ..ListQuery::default()
    })
    .unwrap();
    assert!(url.starts_with("https://gamebanana.com/apiv11/Mod/Index?"), "{url}");
    assert!(url.contains("_aFilters%5BGeneric_Name%5D=contains%2Chaze"), "{url}");
    assert!(url.contains("_aFilters%5BGeneric_Category%5D=33295"));
    assert!(url.contains("_sSort=Generic_MostLiked"));
    assert!(!url.contains("_sSearchString") && !url.contains("_sOrder"));

    // Every order has its token.
    for (sort, token) in [
        (Sort::Newest, "Generic_Newest"),
        (Sort::Updated, "Generic_LatestModified"),
        (Sort::Likes, "Generic_MostLiked"),
        (Sort::Views, "Generic_MostViewed"),
        (Sort::Downloads, "Generic_MostDownloaded"),
    ] {
        let url = list_url(&ListQuery { sort, search: Some("x".into()), ..ListQuery::default() }).unwrap();
        assert!(url.contains(&format!("_sSort={token}")), "{url}");
    }
    let url = list_url(&ListQuery { search: Some("x".into()), ..ListQuery::default() }).unwrap();
    assert!(!url.contains("_sSort"), "the default order sends none");
}

#[test]
fn the_name_filter_is_encoded_and_survives_odd_text() {
    let name = |text: &str| {
        let url = list_url(&ListQuery { search: Some(text.into()), ..ListQuery::default() }).unwrap();
        let start = url.find("Generic_Name%5D=").unwrap() + "Generic_Name%5D=".len();
        url[start..].split('&').next().unwrap().to_string()
    };
    assert_eq!(name("lady geist & co"), "contains%2Clady%20geist%20%26%20co");
    // A comma would end the filter's value: only the part before it counts.
    assert_eq!(name("camera fix, more"), "contains%2Ccamera%20fix");
    assert_eq!(name("mina's"), "contains%2Cmina%27s");
    assert_eq!(name("100%"), "contains%2C100%25");
    // Blank text is no search at all.
    let url = list_url(&ListQuery { search: Some("   ".into()), ..ListQuery::default() }).unwrap();
    assert!(!url.contains("Generic_Name"));
}

#[test]
fn full_text_search_uses_the_search_endpoint_with_its_own_orders() {
    let url = list_url(&ListQuery {
        model: "sound".into(),
        search: Some("  lady geist & co  ".into()),
        full_text: true,
        page: 0,
        category_id: Some(5),
        ..ListQuery::default()
    })
    .unwrap();
    assert!(url.starts_with("https://gamebanana.com/apiv11/Util/Search/Results?"));
    assert!(url.contains("_sSearchString=lady%20geist%20%26%20co"));
    assert!(url.contains("_sModelName=Sound"));
    assert!(url.contains("_nPage=1"));
    assert!(!url.contains("_sSort") && !url.contains("_sOrder"), "best match is the default");
    assert!(!url.contains("Generic_Category"), "the search endpoint cannot filter by category");
    assert!(!url.contains("Generic_Name"));
    for (sort, order) in [
        (Sort::Newest, "date"),
        (Sort::Updated, "udate"),
        (Sort::Likes, "popularity"),
        (Sort::Views, "popularity"),
        (Sort::Downloads, "popularity"),
    ] {
        let url = list_url(&ListQuery { sort, search: Some("x".into()), full_text: true, ..ListQuery::default() }).unwrap();
        assert!(url.contains(&format!("_sOrder={order}")), "{url}");
        assert!(!url.contains("_sSort"));
    }
    // Without a text, "full text" means nothing: it is a plain list.
    let query = ListQuery { full_text: true, sort: Sort::Likes, ..ListQuery::default() };
    assert!(!query.uses_full_text());
    let url = list_url(&query).unwrap();
    assert!(url.contains("/Mod/Index?") && url.contains("_sSort=Generic_MostLiked"));
    assert!(list_url(&ListQuery { model: "../Member".into(), ..ListQuery::default() }).is_err());
}

#[test]
fn other_urls() {
    assert_eq!(
        details_url("Mod", 7).unwrap(),
        "https://gamebanana.com/apiv11/Mod/7/ProfilePage"
    );
    // Only a mod has a version: the question for anything else would be refused.
    assert!(files_url("Mod", 9).unwrap().contains("/Mod/9?_csvProperties=_idRow,_sName,_sVersion,_aFiles,"));
    assert!(files_url("Sound", 9).unwrap().contains("/Sound/9?_csvProperties=_idRow,_sName,_aFiles,"));
    assert!(files_url("Wip", 9).unwrap().contains("/Wip/9?_csvProperties=_idRow,_sName,_aFiles,"));
    // A work in progress has no list of requirements, and asking for it is an error (seen on 26 December 2026).
    assert!(files_url("Mod", 9).unwrap().contains(",_aRequirements,") && files_url("Sound", 9).unwrap().contains(",_aRequirements,") && !files_url("Wip", 9).unwrap().contains("_aRequirements"));
    assert_eq!(
        categories_url("mod").unwrap(),
        "https://gamebanana.com/apiv11/Util/ModCategory/NestedStructure?_idGameRow=20948"
    );
    assert_eq!(download_url(55), "https://gamebanana.com/dl/55");
    assert_eq!(profile_url("Sound", 3), "https://gamebanana.com/sounds/3");
    assert!(details_url("Tool", 1).is_err());
}

#[test]
fn host_checks() {
    assert!(is_gamebanana_url("https://gamebanana.com/dl/1"));
    assert!(is_gamebanana_url("https://files.gamebanana.com/mods/a.zip?x=1"));
    assert!(!is_gamebanana_url("http://gamebanana.com/dl/1"));
    assert!(!is_gamebanana_url("https://gamebanana.com.evil.test/dl/1"));
    assert!(!is_gamebanana_url("https://evilgamebanana.com/dl/1"));
    assert!(!is_gamebanana_url("https://user@gamebanana.com/dl/1"));
    assert!(!is_gamebanana_url("file:///etc/passwd"));
    assert_eq!(https_host("https://Files.GameBanana.com:443/x"), Some("files.gamebanana.com".into()));
}

#[test]
fn parses_a_list_page() {
    let page = parse_page(
        &json!({
            "_aMetadata": { "_nRecordCount": 321, "_nPerpage": 24, "_bIsComplete": false },
            "_aRecords": [sample_record(), { "_sName": "no id, skipped" }]
        }),
        "Mod",
        3,
    );
    assert_eq!((page.total, page.per_page, page.page, page.is_complete), (321, 24, 3, false));
    assert_eq!(page.records.len(), 1);
    let m = &page.records[0];
    assert_eq!(m.id, 567890);
    assert_eq!(m.name, "Neon Infernus");
    assert_eq!(m.author.as_deref(), Some("modder"));
    assert_eq!(
        m.thumbnail.as_deref(),
        Some("https://images.gamebanana.com/img/ss/mods/220-90_full.jpg")
    );
    assert_eq!(
        m.images,
        vec![
            "https://images.gamebanana.com/img/ss/mods/530-90_full.jpg",
            "https://images.gamebanana.com/img/ss/mods/second.jpg"
        ],
        "images from other hosts are dropped"
    );
    assert_eq!(m.root_category.as_deref(), Some("Skins"));
    assert_eq!(m.hero.as_deref(), Some("Infernus"));
    assert!(!m.nsfw && m.has_files);
}

#[test]
fn list_shapes_and_flags_are_tolerated() {
    // Bare array, numeric strings, content-rating flag as NSFW signal.
    let page = parse_page(
        &json!([{ "_idRow": "12", "_sName": "X", "_nLikeCount": "7", "_bHasContentRatings": true,
                  "_aRootCategory": {"_sName": "HUD"}, "_aSubCategory": null }]),
        "Mod",
        1,
    );
    assert_eq!(page.total, 1);
    let m = &page.records[0];
    assert_eq!((m.id, m.likes), (12, 7));
    assert!(m.nsfw);
    assert_eq!(m.hero, None);
    assert_eq!(m.profile_url, "https://gamebanana.com/mods/12");
    assert!(parse_page(&json!({"_sErrorCode": "X"}), "Mod", 1).records.is_empty());
    assert!(parse_page(&Value::Null, "Mod", 1).records.is_empty());
}

#[test]
fn the_mod_page_extras_are_read_and_only_https_links_are_kept() {
    let v = json!({
        "_idRow": 7, "_sName": "Skin", "_tsDateAdded": 1, "_nUpdatesCount": 3,
        "_aEmbeddedMedia": ["https://www.youtube.com/watch?v=abc", "javascript:alert(1)", "http://plain.example/v", 5],
        "_aRequirements": [
            ["Base pack", "https://gamebanana.com/mods/703045"],
            ["A sound", "https://gamebanana.com/sounds/12"],
            ["Somewhere else", "https://example.com/tool"],
            ["No link"],
            ["Bad link", "javascript:alert(1)"],
            ["", "https://gamebanana.com/mods/1"],
            "not a pair"
        ],
        "_aSubmitter": {"_sName": "author", "_aDonationMethods": [
            {"_sTitle": "Ko-fi Profile", "_sValue": "https://ko-fi.com/someone", "_bIsUrl": true},
            {"_sTitle": "A handle", "_sValue": "someone", "_bIsUrl": false},
            {"_sTitle": "Not https", "_sValue": "http://pay.example/x", "_bIsUrl": true}
        ]},
        "_aLicenseChecklist": {"yes": ["<b>Share</b> it"], "ask": ["Modify it", "Convert it"], "no": []}
    });
    let d = parse_details(&v, "Mod").unwrap();
    assert_eq!(d.videos, vec!["https://www.youtube.com/watch?v=abc"]);
    assert_eq!(d.update_count, 3);
    let req: Vec<_> = d.requirements.iter().map(|r| (r.name.as_str(), r.model.as_deref(), r.item_id, r.url.is_some())).collect();
    assert_eq!(
        req,
        vec![
            ("Base pack", Some("Mod"), Some(703045), true),
            ("A sound", Some("Sound"), Some(12), true),
            ("Somewhere else", None, None, true),
            ("No link", None, None, false),
            ("Bad link", None, None, false),
        ]
    );
    // Only what can be had from GameBanana can be looked for in the library.
    assert_eq!(needed_mods(&d.requirements).iter().map(|n| (n.name.as_str(), n.model.as_str(), n.item_id)).collect::<Vec<_>>(), [("Base pack", "Mod", 703045), ("A sound", "Sound", 12)]);
    assert!(parse_requirements(&json!({"_aRequirements": null})).is_empty());
    assert_eq!(d.support.len(), 1);
    assert_eq!((d.support[0].description.as_str(), d.support[0].url.as_str()), ("Ko-fi Profile", "https://ko-fi.com/someone"));
    assert_eq!(d.license_terms.allowed, vec!["Share it"]);
    assert_eq!(d.license_terms.ask.len(), 2);
    assert!(d.license_terms.forbidden.is_empty());
    // A page without any of this parses to empty lists.
    let plain = parse_details(&json!({"_idRow": 8, "_sName": "Plain", "_tsDateAdded": 1}), "Mod").unwrap();
    // An address can name a mod for any game GameBanana has.
    let game = |game: Value| parse_details(&json!({"_idRow": 8, "_sName": "Plain", "_tsDateAdded": 1, "_aGame": game}), "Mod").unwrap().other_game;
    assert_eq!((plain.other_game.clone(), game(json!({"_idRow": 20948, "_sName": "Deadlock"})), game(json!([]))), (None, None, None));
    assert_eq!(game(json!({"_idRow": 8694, "_sName": "Another Game"})).as_deref(), Some("Another Game"));
    assert_eq!(game(json!({"_idRow": 8694})).as_deref(), Some("another game"));
    assert!(!plain.summary.obsolete && !plain.withheld && !plain.removed);
    // What the notices on a mod's page are built from.
    let flagged = parse_details(&json!({"_idRow": 9, "_sName": "Old", "_tsDateAdded": 1, "_bIsObsolete": true, "_bIsWithheld": true}), "Mod").unwrap();
    assert!(flagged.summary.obsolete && flagged.withheld && flagged.removed);
    assert!(plain.videos.is_empty() && plain.requirements.is_empty() && plain.support.is_empty());
}

#[test]
fn an_authors_page_is_a_member_profile_plus_a_list_filtered_by_submitter() {
    let q = ListQuery { author_id: Some(1_382_904), sort: Sort::Likes, ..ListQuery::default() };
    let url = list_url(&q).unwrap();
    assert!(url.contains("/Mod/Index?") && url.contains("_aFilters%5BGeneric_Submitter%5D=1382904") && url.contains("_sSort=Generic_MostLiked"), "{url}");
    assert!(!list_url(&ListQuery::default()).unwrap().contains("Generic_Submitter"));
    assert_eq!(member_url(7), format!("{API_BASE}/Member/7/ProfilePage"));

    let summary = parse_summary(&json!({"_idRow": 5, "_sName": "Skin", "_tsDateAdded": 1, "_aSubmitter": {"_idRow": 42, "_sName": "maker"}}), "Mod").unwrap();
    assert_eq!((summary.author.as_deref(), summary.author_id), (Some("maker"), Some(42)));

    let author = parse_author(&json!({
        "_idRow": 42, "_sName": "maker", "_sUserTitle": "Modder", "_tsJoinDate": 1_700_000_000,
        "_sProfileUrl": "https://gamebanana.com/members/42",
        "_sAvatarUrl": "https://images.gamebanana.com/img/av/42.png",
        "_sUpicUrl": "https://evil.example/upic.png",
        "_nSubscriberCount": 46,
        "_aCoreStats": {"_nCurrentSubmissions": 21, "_nCurrentSubscribers": 40, "_nSubmissionsFeatured": 2},
        "_aDonationMethods": [
            {"_sTitle": "Ko-fi Profile", "_sValue": "https://ko-fi.com/maker", "_bIsUrl": true},
            {"_sTitle": "Handle", "_sValue": "maker", "_bIsUrl": false}
        ],
        "_aContactInfo": [
            {"_sTitle": "Twitter/X", "_sValue": "maker_x", "_sInputType": "text", "_sFormattedValue": "<a target=\"_blank\" href=\"https://twitter.com/maker_x\">maker_x</a>"},
            {"_sTitle": "STEAM", "_sValue": "maker", "_sFormattedValue": "<a target=\"_blank\" href=\"http://steamcommunity.com/id/maker\">maker</a>"},
            {"_sTitle": "Discord", "_sValue": "maker", "_sIconClasses": "ContactTypeIcon DiscordIcon"},
            {"_sTitle": "My  shop", "_sValue": "https://shop.example/maker"},
            {"_sTitle": "Odd", "_sValue": "javascript://alert(1)"},
            {"_sTitle": "Empty", "_sValue": " "}
        ]
    }))
    .unwrap();
    let contacts: Vec<_> = author.contacts.iter().map(|c| (c.name.as_str(), c.value.as_str(), c.url.as_deref())).collect();
    assert_eq!(
        contacts,
        [
            ("Twitter/X", "maker_x", Some("https://twitter.com/maker_x")),
            ("STEAM", "maker", Some("https://steamcommunity.com/id/maker")),
            ("Discord", "maker", None),
            ("My shop", "https://shop.example/maker", Some("https://shop.example/maker")),
            ("Odd", "javascript://alert(1)", None),
        ],
        "only https pages are links"
    );
    assert_eq!((author.id, author.name.as_str(), author.joined), (42, "maker", 1_700_000_000));
    assert_eq!((author.subscribers, author.submissions, author.featured), (46, 21, 2));
    assert!(author.avatar.is_some());
    // A picture from another host is not shown.
    assert_eq!(author.picture, None);
    assert_eq!(author.support.len(), 1);
    assert!(!author.banned);
    assert!(parse_author(&json!({"_sErrorCode": "NOT_FOUND", "_sErrorMessage": "no such member"})).is_err());
    assert!(parse_author(&json!({"_idRow": 9})).is_err());
}

#[test]
fn facts_are_asked_for_many_mods_at_once() {
    assert_eq!(
        facts_url("Mod", &[656341, 706883]).unwrap(),
        format!("{API_BASE}/Mod/Multi?_csvRowIds=656341,706883&_csvProperties=_idRow,_nDownloadCount,_aFiles")
    );
    assert!(facts_url("Sound", &(1..=50).collect::<Vec<u64>>()).is_ok());
    assert!(facts_url("Mod", &[]).is_err());
    assert!(facts_url("Mod", &(1..=51).collect::<Vec<u64>>()).is_err());
    assert!(facts_url("Tool", &[1]).is_err());
}

#[test]
fn gamebananas_top_lists_and_its_featured_filter() {
    assert_eq!(top_subs_url(), format!("{API_BASE}/Game/20948/TopSubs"));
    let url = list_url(&ListQuery { featured: true, ..ListQuery::default() }).unwrap();
    assert!(url.contains("_aFilters%5BGeneric_WasFeatured%5D=true"), "{url}");
    assert!(!list_url(&ListQuery::default()).unwrap().contains("WasFeatured"));

    let top = parse_top_subs(&json!([
        {"_idRow": 1, "_sModelName": "Mod", "_sName": "Week one", "_sPeriod": "week", "_nLikeCount": 9,
         "_sImageUrl": "https://images.gamebanana.com/img/ss/mods/a.jpg", "_sThumbnailUrl": "https://images.gamebanana.com/img/ss/mods/100-90_a.jpg",
         "_sDescription": "<b>New</b> look", "_aSubmitter": {"_idRow": 42, "_sName": "maker"}, "_aRootCategory": {"_sName": "Skins"}},
        {"_idRow": 2, "_sModelName": "Mod", "_sName": "Bad picture", "_sPeriod": "today", "_sImageUrl": "https://evil.example/a.jpg"},
        {"_idRow": 3, "_sModelName": "Tool", "_sName": "Not a mod", "_sPeriod": "today"},
        {"_idRow": 4, "_sModelName": "Mod", "_sName": "Odd period", "_sPeriod": "decade"},
        {"_idRow": 5, "_sModelName": "Mod", "_sName": "No period"}
    ]));
    let got: Vec<_> = top.iter().map(|t| (t.period.as_str(), t.summary.id)).collect();
    assert_eq!(got, vec![("week", 1), ("today", 2)]);
    assert_eq!(top[0].description.as_deref(), Some("New look"));
    assert_eq!(top[0].summary.thumbnail.as_deref(), Some("https://images.gamebanana.com/img/ss/mods/100-90_a.jpg"));
    assert_eq!(top[0].summary.images, vec!["https://images.gamebanana.com/img/ss/mods/a.jpg".to_string()]);
    assert_eq!((top[0].summary.author_id, top[0].summary.likes), (Some(42), 9));
    // A picture from another host is not shown.
    assert!(top[1].summary.thumbnail.is_none() && top[1].summary.images.is_empty());
    assert!(parse_top_subs(&json!({"_sErrorCode": "X"})).is_empty());
}

#[test]
fn collections_are_listed_searched_and_opened() {
    let url = collections_url(&CollectionQuery { page: 2, sort: Sort::Likes, search: Some(" skin pack, extra ".into()), ..CollectionQuery::default() });
    assert!(url.starts_with(&format!("{API_BASE}/Collection/Index?")), "{url}");
    assert!(url.contains("_aFilters%5BGeneric_Game%5D=20948") && url.contains("_nPerpage=24") && url.contains("_nPage=2"), "{url}");
    assert!(url.contains("_aFilters%5BGeneric_Name%5D=contains%2Cskin%20pack") && url.contains("_sSort=Generic_MostLiked"), "{url}");
    // Collections cannot be ordered by views or downloads.
    assert!(!collections_url(&CollectionQuery { sort: Sort::Downloads, ..CollectionQuery::default() }).contains("_sSort"));
    assert_eq!(collection_url(9), format!("{API_BASE}/Collection/9/ProfilePage"));
    assert_eq!(collection_items_url(9, 0), format!("{API_BASE}/Collection/9/Items?_nPage=1&_nPerpage=15"));

    let page = parse_collections(
        &json!({
            "_aMetadata": {"_nRecordCount": 1551, "_bIsComplete": false, "_nPerpage": 24},
            "_aRecords": [
                {"_idRow": 3, "_sName": "Winter pack", "_nItemCount": 81, "_nLikeCount": 5, "_tsDateAdded": 10, "_tsDateUpdated": 30,
                 "_aSubmitter": {"_idRow": 42, "_sName": "maker"}, "_bHasContentRatings": true,
                 "_aPreviewMedia": {"_aImages": [{"_sBaseUrl": "https://images.gamebanana.com/img/ss/collections", "_sFile": "a.jpg", "_sFile220": "220_a.jpg"}]}},
                {"_idRow": 4, "_sName": "Hidden", "_bIsPrivate": true},
                {"_idRow": 5, "_tsDateAdded": 7, "_aPreviewMedia": {"_aImages": [{"_sBaseUrl": "https://evil.example/x", "_sFile": "a.jpg"}]}}
            ]
        }),
        2,
    );
    assert_eq!((page.total, page.page, page.is_complete, page.records.len()), (1551, 2, false, 2));
    let first = &page.records[0];
    assert_eq!((first.name.as_str(), first.items, first.likes, first.author_id, first.nsfw), ("Winter pack", 81, 5, Some(42), true));
    assert_eq!(first.thumbnail.as_deref(), Some("https://images.gamebanana.com/img/ss/collections/220_a.jpg"));
    assert_eq!(first.date_updated, 30);
    assert_eq!((page.records[1].name.as_str(), page.records[1].thumbnail.as_deref(), page.records[1].date_updated), ("Collection #5", None, 7));

    let details = parse_collection_details(&json!({"_idRow": 3, "_sName": "Winter pack", "_sText": "<p>Cold</p>", "_nItemCount": 81})).unwrap();
    assert_eq!(details.description_html, "<p>Cold</p>");
    assert!(parse_collection_details(&json!({"_idRow": 3, "_sName": "Gone", "_bIsTrashed": true})).is_err());
    assert!(parse_collection_details(&json!({"_sErrorCode": "NOT_FOUND"})).is_err());

    // Only mods, sounds and works in progress for Deadlock are kept.
    let items = parse_collection_items(
        &json!({
            "_aMetadata": {"_nRecordCount": 81, "_nPerpage": 15, "_bIsComplete": false},
            "_aRecords": [
                {"_idRow": 100, "_sModelName": "Mod", "_sName": "A skin", "_tsDateAdded": 1, "_aGame": {"_idRow": 20948}},
                {"_idRow": 101, "_sModelName": "Request", "_sName": "Please make", "_tsDateAdded": 1, "_aGame": {"_idRow": 20948}},
                {"_idRow": 102, "_sModelName": "Sound", "_sName": "A sound", "_tsDateAdded": 1},
                {"_idRow": 103, "_sModelName": "Mod", "_sName": "For another game", "_tsDateAdded": 1, "_aGame": {"_idRow": 1}}
            ]
        }),
        1,
    );
    assert_eq!((items.total, items.other, items.is_complete), (81, 2, false));
    let kept: Vec<_> = items.records.iter().map(|m| (m.model.as_str(), m.id)).collect();
    assert_eq!(kept, vec![("Mod", 100), ("Sound", 102)]);
    assert!(parse_collection_items(&json!({"_aRecords": []}), 3).is_complete);
}

#[test]
fn video_links_are_recognised_strictly() {
    let yt = |u: &str| parse_video(u).map(|v| (v.provider, v.id, v.hash));
    let some = |p: &str, id: &str, h: Option<&str>| Some((p.to_string(), id.to_string(), h.map(str::to_string)));
    assert_eq!(yt("https://www.youtube.com/watch?v=TbjLbQVN2kE"), some("youtube", "TbjLbQVN2kE", None));
    assert_eq!(yt("https://youtube.com/watch?feature=share&v=TbjLbQVN2kE&t=12"), some("youtube", "TbjLbQVN2kE", None));
    assert_eq!(yt("https://m.youtube.com/watch?v=TbjLbQVN2kE#t=3"), some("youtube", "TbjLbQVN2kE", None));
    assert_eq!(yt("https://youtu.be/TbjLbQVN2kE?si=abc"), some("youtube", "TbjLbQVN2kE", None));
    assert_eq!(yt("https://www.youtube.com/shorts/TbjLbQVN2kE"), some("youtube", "TbjLbQVN2kE", None));
    assert_eq!(yt("https://www.youtube-nocookie.com/embed/TbjLbQVN2kE"), some("youtube", "TbjLbQVN2kE", None));
    assert_eq!(yt("https://vimeo.com/1203014251"), some("vimeo", "1203014251", None));
    assert_eq!(yt("https://vimeo.com/1203014251/a1b2c3d4e5"), some("vimeo", "1203014251", Some("a1b2c3d4e5")));
    assert_eq!(yt("https://player.vimeo.com/video/1203014251?h=a1b2c3"), some("vimeo", "1203014251", Some("a1b2c3")));
    for bad in [
        "http://www.youtube.com/watch?v=TbjLbQVN2kE",
        "https://www.youtube.com/watch?v=short",
        "https://www.youtube.com/watch?v=TbjLbQVN2k%22",
        "https://www.youtube.com/watch?v=TbjLbQVN2kE<script>",
        "https://www.youtube.com/channel/UC1234567890",
        "https://evil.example/watch?v=TbjLbQVN2kE",
        "https://youtube.com.evil.example/watch?v=TbjLbQVN2kE",
        "https://vimeo.com/channels/staffpicks",
        "https://vimeo.com/123/<script>",
        "https://player.vimeo.com/video/1203014251?h=a1b2\"x",
        "javascript:alert(1)",
    ] {
        assert_eq!(yt(bad), None, "{bad}");
    }
    assert_eq!(parse_video(" https://youtu.be/TbjLbQVN2kE ").unwrap().url, "https://youtu.be/TbjLbQVN2kE");
}

#[test]
fn the_gallery_plays_each_video_once_and_hidden_comments_are_noticed() {
    let d = parse_details(
        &json!({
            "_idRow": 7, "_sName": "Skin", "_tsDateAdded": 1, "_sCommentsMode": "hidden",
            "_aEmbeddedMedia": [
                "https://www.youtube.com/watch?v=TbjLbQVN2kE",
                "https://youtu.be/TbjLbQVN2kE",
                "https://vimeo.com/1203014251",
                "https://streamable.example/abc"
            ]
        }),
        "Mod",
    )
    .unwrap();
    assert_eq!(d.videos.len(), 4);
    let embeds: Vec<_> = d.embeds.iter().map(|e| (e.provider.as_str(), e.id.as_str())).collect();
    assert_eq!(embeds, vec![("youtube", "TbjLbQVN2kE"), ("vimeo", "1203014251")]);
    assert!(d.comments_hidden);
    let open = parse_details(&json!({"_idRow": 8, "_sName": "Open", "_tsDateAdded": 1, "_sCommentsMode": "open"}), "Mod").unwrap();
    assert!(!open.comments_hidden && open.embeds.is_empty());
    let posts = parse_posts(&json!({"_aRecords": [{"_idRow": 13650771, "_tsDateAdded": 5, "_sText": "Nice"}]}), 1);
    assert_eq!(posts.records[0].profile_url, "https://gamebanana.com/posts/13650771");
}

#[test]
fn update_notes_and_comments_are_parsed() {
    assert_eq!(updates_url("Mod", 7).unwrap(), format!("{API_BASE}/Mod/7/Updates?_nPage=1&_nPerpage=10"));
    assert_eq!(posts_url("Wip", 7, 0).unwrap(), format!("{API_BASE}/Wip/7/Posts?_nPage=1&_nPerpage=15&_sSort=popular"));
    assert!(posts_url("Tool", 7, 1).is_err());
    let notes = parse_updates(&json!({
        "_aMetadata": {"_nRecordCount": 12, "_nPerpage": 10, "_bIsComplete": false},
        "_aRecords": [
            {"_idRow": 2, "_sName": "Second release", "_sVersion": "4.2", "_tsDateAdded": 200, "_sText": "<p>Fixes</p>",
             "_aChangeLog": [{"text": "Fixed the hat", "cat": "Bugfix"}, {"text": "New colors"}, {"cat": "Addition"}]},
            {"_idRow": 1, "_tsDateAdded": 100, "_bIsTrashed": true},
            {"_idRow": 3, "_tsDateAdded": 50}
        ]
    }));
    assert_eq!(notes.total, 12);
    assert_eq!(notes.records.len(), 2);
    assert_eq!((notes.records[0].name.as_str(), notes.records[0].version.as_deref(), notes.records[0].date), ("Second release", Some("4.2"), 200));
    assert_eq!(notes.records[0].changes.len(), 2);
    assert_eq!(notes.records[0].changes[0].kind.as_deref(), Some("Bugfix"));
    assert_eq!(notes.records[1].name, "Update");

    let posts = parse_posts(
        &json!({
            "_aMetadata": {"_nRecordCount": 242, "_nPerpage": 15, "_bIsComplete": false},
            "_aRecords": [
                {"_idRow": 9, "_tsDateAdded": 5, "_sText": "<p>Nice</p>", "_nReplyCount": 3, "_iPinLevel": 1, "_aPoster": {"_sName": "fan"}},
                {"_idRow": 10, "_tsDateAdded": 6, "_sText": "  "},
                {"_idRow": 11, "_tsDateAdded": 7, "_sText": "Thanks"}
            ]
        }),
        2,
    );
    assert_eq!((posts.total, posts.page, posts.is_complete, posts.records.len()), (242, 2, false, 2));
    assert_eq!((posts.records[0].author.as_deref(), posts.records[0].replies, posts.records[0].pinned), (Some("fan"), 3, true));
    assert_eq!(posts.records[1].author, None);
    // No flag: a short page is the last one.
    assert!(parse_posts(&json!({"_aRecords": []}), 1).is_complete);
}

#[test]
fn parses_details_with_files_links_and_credits() {
    let mut v = sample_record();
    let extra = json!({
        "_sText": "<p>Glowing <b>skin</b></p><script>alert(1)</script>",
        "_sDescription": "A neon recolor",
        "_sVersion": "1.2",
        // The live API sends the licence as HTML: a badge image plus a link.
        "_sLicense": "<a rel=\"license\" href=\"http://creativecommons.org/licenses/by-nc-nd/4.0/\"><img alt=\"Creative Commons License\" src=\"https://i.creativecommons.org/l/by-nc-nd/4.0/88x31.png\" /></a><br />This work is licensed under a <a rel=\"license\" href=\"http://creativecommons.org/licenses/by-nc-nd/4.0/\">Creative Commons Attribution-NonCommercial-NoDerivs 4.0 Unported License</a>.",
        "_aSuperCategory": { "_sName": "Skins" },
        "_aCategory": { "_sName": "Infernus" },
        "_aFiles": [
            { "_idRow": 111, "_sFile": "neon_v1_a1b2c.zip", "_nFilesize": 1048576, "_tsDateAdded": 100,
              "_nDownloadCount": 10, "_sDownloadUrl": "https://evil.example/steal", "_sMd5Checksum": "abc" },
            { "_idRow": 222, "_sFile": "neon_v2_d4e5f.zip", "_nFilesize": 2097152, "_tsDateAdded": 200,
              "_nDownloadCount": 5, "_sDescription": "Fixed hair" }
        ],
        "_aArchivedFiles": [ { "_idRow": 99, "_sFile": "old.zip", "_tsDateAdded": 50 } ],
        "_aAlternateFileSources": [
            { "url": "https://drive.example.com/file", "description": "Mirror" },
            { "url": "javascript:alert(1)", "description": "bad" }
        ],
        "_aCredits": [ { "_sGroupName": "Authors", "_aAuthors": [
            { "_sName": "modder", "_sRole": "Textures" }, { "_sName": "helper" } ] } ]
    });
    v.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    v.as_object_mut().unwrap().remove("_aRootCategory");
    v.as_object_mut().unwrap().remove("_aSubCategory");

    let d = parse_details(&v, "Mod").unwrap();
    assert_eq!(d.summary.hero.as_deref(), Some("Infernus"));
    assert_eq!(d.version.as_deref(), Some("1.2"));
    assert_eq!(
        d.license.as_deref(),
        Some("This work is licensed under a Creative Commons Attribution-NonCommercial-NoDerivs 4.0 Unported License."),
        "the licence is plain text, not markup"
    );
    assert_eq!(d.downloads, 15);
    assert_eq!(d.files.iter().map(|f| f.id).collect::<Vec<_>>(), vec![222, 111, 99]);
    assert!(d.files[2].archived && !d.files[0].archived);
    assert_eq!(d.files[1].download_url, "https://gamebanana.com/dl/111", "URL rebuilt from id");
    assert_eq!(d.files[0].description.as_deref(), Some("Fixed hair"));
    assert_eq!(d.external_links.len(), 1);
    assert_eq!(d.credits, vec!["modder (Textures)", "helper"]);
    assert!(d.description_html.contains("<script>"), "raw HTML is passed on for the UI to sanitise");
    assert!(!d.removed);

    let json = serde_json::to_value(&d).unwrap();
    assert_eq!(json["name"], "Neon Infernus", "summary fields are flattened");
    assert_eq!(json["files"][0]["dateAdded"], 200);
}

#[test]
fn details_errors_and_removed_flags() {
    let err = parse_details(
        &json!({"_sErrorCode": "NOT_FOUND", "_sErrorMessage": "Mod not found"}),
        "Mod",
    )
    .unwrap_err();
    assert!(err.to_string().contains("Mod not found"));
    assert!(parse_details(&json!({}), "Mod").is_err());
    assert!(is_removed(&json!({"_bIsTrashed": true})));
    assert!(is_removed(&json!({"_bIsPrivate": 1})));
    assert!(!is_removed(&json!({"_bIsTrashed": false})));
}

#[test]
fn parses_category_trees_in_both_shapes() {
    let tree = json!([
        { "_idRow": 2, "_sName": "Skins", "_nItemCount": 900, "_aChildren": [
            { "_idRow": 21, "_sName": "Wraith", "_nItemCount": 30 },
            { "_idRow": 20, "_sName": "Abrams", "_nItemCount": 40,
              "_sIconUrl": "https://images.gamebanana.com/img/ico/a.png" }
        ]},
        { "_idRow": 1, "_sName": "HUD", "_nItemCount": 80 },
        { "_sName": "broken" }
    ]);
    let cats = parse_categories(&tree);
    assert_eq!(cats.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), vec!["HUD", "Skins"]);
    assert_eq!(
        cats[1].children.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(),
        vec!["Abrams", "Wraith"]
    );
    assert!(cats[1].children[0].icon.is_some());

    let keyed = json!({ "0": { "_idRow": 5, "_sName": "Maps", "_nItemCount": 3 } });
    assert_eq!(parse_categories(&keyed)[0].id, 5);
    assert!(parse_categories(&Value::Null).is_empty());
}

#[test]
fn one_click_links() {
    let expected = OneClick {
        model: "Mod".into(),
        item_id: 5678,
        file_id: Some(1234),
    };
    for link in [
        "dcmm:https://gamebanana.com/mmdl/1234,Mod,5678",
        "dcmm://https://gamebanana.com/mmdl/1234,Mod,5678/",
        "DCMM://https//gamebanana.com/mmdl/1234,Mod,5678",
        "dcmm:https://gamebanana.com/mmdl/1234,Mod,5678,zip",
        "dcmm://install?model=Mod&id=5678&file=1234",
        "dcmm://install/?id=5678&file=1234",
    ] {
        assert_eq!(parse_one_click(link).unwrap(), expected, "{link}");
    }
    assert_eq!(
        parse_one_click("dcmm:https://files.gamebanana.com/mods/skin.zip,Sound,77").unwrap(),
        OneClick { model: "Sound".into(), item_id: 77, file_id: None }
    );
    for bad in [
        "dcmm:https://evil.example/mmdl/1,Mod,2",
        "dcmm:https://gamebanana.com/mmdl/1,Tool,2",
        "dcmm:https://gamebanana.com/mmdl/1,Mod,abc",
        "dcmm://install?file=3",
        "other:https://gamebanana.com/mmdl/1,Mod,2",
        "dcmm:",
    ] {
        assert!(parse_one_click(bad).is_err(), "{bad}");
    }
}

#[test]
fn works_in_progress_are_a_section_with_a_state_and_no_version() {
    assert_eq!(check_model("wip").unwrap(), "Wip");
    assert_eq!(profile_url("Wip", 100671), "https://gamebanana.com/wips/100671");
    assert_eq!(
        categories_url("Wip").unwrap(),
        "https://gamebanana.com/apiv11/Util/WipCategory/NestedStructure?_idGameRow=20948"
    );
    // The profile page of a work in progress has no files; this request has.
    let files = files_url("Wip", 9).unwrap();
    assert!(files.starts_with("https://gamebanana.com/apiv11/Wip/9?"), "{files}");
    assert!(files.contains("_aFiles") && !files.contains("_sVersion"), "{files}");
    assert!(files_url("Mod", 9).unwrap().contains("_sVersion"));
    let url = list_url(&ListQuery {
        model: "Wip".into(),
        sort: Sort::Likes,
        category_id: Some(2976),
        ..ListQuery::default()
    })
    .unwrap();
    assert!(url.starts_with("https://gamebanana.com/apiv11/Wip/Index?"), "{url}");

    let page = parse_page(
        &serde_json::json!({
            "_aMetadata": { "_nRecordCount": 1 },
            "_aRecords": [{
                "_idRow": 100671,
                "_sModelName": "Wip",
                "_sName": "Unfinished skin",
                "_sDevelopmentState": "In Development",
                "_iCompletionPercentage": 44,
                "_bHasFiles": true,
                "_aRootCategory": { "_sName": "Skins" }
            }]
        }),
        "Wip",
        1,
    );
    let wip = &page.records[0];
    assert_eq!(wip.model, "Wip");
    assert_eq!(wip.dev_state.as_deref(), Some("In Development"));
    assert_eq!(wip.progress, Some(44));
    assert_eq!(wip.profile_url, "https://gamebanana.com/wips/100671");
    // A mod has neither.
    let page = parse_page(&serde_json::json!({ "_aRecords": [{ "_idRow": 5, "_sName": "Mod" }] }), "Mod", 1);
    assert_eq!((page.records[0].dev_state.clone(), page.records[0].progress), (None, None));
}

#[test]
fn every_sort_order_names_one_of_gamebananas() {
    let url = |sort| list_url(&ListQuery { sort, ..ListQuery::default() }).unwrap();
    for (sort, token) in [
        (Sort::Oldest, "Generic_Oldest"),
        (Sort::Name, "Generic_Alphabetically"),
        (Sort::NameReverse, "Generic_ReverseAlphabetically"),
        (Sort::Comments, "Generic_MostCommented"),
        (Sort::LatestComment, "Generic_LatestComment"),
    ] {
        assert!(url(sort).ends_with(&format!("_sSort={token}")), "{}", url(sort));
    }
    // The interface names them in camelCase.
    assert_eq!(serde_json::from_str::<Sort>("\"nameReverse\"").unwrap(), Sort::NameReverse);
    assert_eq!(serde_json::from_str::<Sort>("\"latestComment\"").unwrap(), Sort::LatestComment);
    let page = parse_page(&serde_json::json!({ "_aRecords": [{ "_idRow": 5, "_sName": "Mod", "_nPostCount": 12 }] }), "Mod", 1);
    assert_eq!(page.records[0].comments, 12);
}

#[test]
fn a_page_names_the_ratings_a_list_only_counts() {
    let page = |ratings: Value, visibility: &str| parse_summary(&json!({ "_idRow": 5, "_sName": "Ivy", "_aContentRatings": ratings, "_sInitialVisibility": visibility }), "Mod").unwrap().nsfw;
    assert!(!page(json!({}), "show") && !page(json!([]), "show") && !page(Value::Null, "show"));
    // Some ratings veil the page, others only stand on it. The list marks both.
    assert!(page(json!({ "nu": "Nudity" }), "hide") && page(json!({ "sa": "Skimpy Attire" }), "show") && page(json!({}), "warn"));
    let answer = json!([{ "_idRow": 7, "_bIsNsfw": true }, { "_idRow": 8, "_bIsNsfw": false }, { "_idRow": "9", "_bIsNsfw": true }, { "_bIsNsfw": true }]);
    assert_eq!(parse_ratings(&answer), [7, 9]);
    assert!(parse_ratings(&json!({ "_sErrorCode": "NOPE" })).is_empty());
    assert_eq!(ratings_url("Sound", &[7, 9]).unwrap(), "https://gamebanana.com/apiv11/Sound/Multi?_csvRowIds=7,9&_csvProperties=_idRow,_bIsNsfw");
    assert!(ratings_url("Mod", &[]).is_err());
}

#[test]
fn a_name_can_say_that_a_mod_is_mature() {
    for name in ["Ivy NSFW", "Nude Haze (18+)", "haze r-18 skin", "Lewd Lash", "[R18] Vindicta", "Topless Abrams!", "x 18+"] {
        assert!(looks_mature(name), "{name}");
    }
    for name in ["Denuded Forest Map", "Haze Noir", "Non-NSFW Ivy", "Not nsfw version", "R1800 crosshair", "Skin 18", "218+ FPS config", "Sexy Seven", "Futaba Lash"] {
        assert!(!looks_mature(name), "{name}");
    }
    let marked = parse_summary(&json!({ "_idRow": 5, "_sName": "Nude Ivy", "_sModelName": "Mod", "_bIsNsfw": true }), "Mod").unwrap();
    assert!(marked.nsfw && !marked.nsfw_likely, "marked is not merely likely");
    let unmarked = parse_summary(&json!({ "_idRow": 6, "_sName": "Nude Ivy", "_sModelName": "Mod" }), "Mod").unwrap();
    assert!(!unmarked.nsfw && unmarked.nsfw_likely);
}
