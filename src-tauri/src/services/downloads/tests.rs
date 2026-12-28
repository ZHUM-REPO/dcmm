use super::*;

#[test]
fn the_start_up_cleanup_keeps_only_the_saved_parts() {
    let dir = tempfile::tempdir().unwrap();
    let parts = dir.path().join("parts");
    std::fs::create_dir_all(&parts).unwrap();
    for name in ["5.part", "5.part.json", "5.part.0", "5.part.3", "6.part", "6.part.json", "6.part.1", "junk.tmp", "5.part.9"] {
        std::fs::write(parts.join(name), b"x").unwrap();
    }
    std::fs::write(dir.path().join("queue.json"), b"[]").unwrap();
    std::fs::write(dir.path().join("dl_abc_mod.zip"), b"zip").unwrap();
    std::fs::create_dir_all(dir.path().join("stale")).unwrap();
    clean_downloads_dir(dir.path(), &HashSet::from([5]));
    let mut left: Vec<String> = std::fs::read_dir(&parts)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .collect();
    left.sort();
    assert_eq!(left, ["5.part", "5.part.0", "5.part.3", "5.part.json"]);
    assert!(dir.path().join("queue.json").exists());
    assert!(!dir.path().join("dl_abc_mod.zip").exists());
    assert!(!dir.path().join("stale").exists());
}

fn request(file_id: u64, name: &str) -> DownloadRequest {
    DownloadRequest {
        model: "Mod".into(),
        item_id: 1000 + file_id,
        file_id,
        file_name: format!("{name}.zip"),
        file_size: 1000,
        file_added: 0,
        name: name.into(),
        author: None,
        category: None,
        hero: None,
        thumbnail: None,
        images: Vec::new(),
        description: None,
        version: None,
        nsfw: false,
        replace_mod_id: None,
        replaces_file: None,
        file_label: None,
        unscanned: false,
        use_after: false,
        md5: None,
        site: None,
    }
}

#[test]
fn a_saved_queue_comes_back_paused_with_its_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let downloads = Downloads::new(dir.path().to_path_buf());
    let saved = vec![
        SavedDownload { request: request(5, "Paused one"), started_at: 10, paused: true },
        SavedDownload { request: request(6, "Running one"), started_at: 20, paused: false },
        SavedDownload { request: request(5, "Same file again"), started_at: 30, paused: true },
        SavedDownload { request: DownloadRequest { model: "Bogus".into(), ..request(7, "Bad") }, started_at: 40, paused: true },
    ];
    util::write_json(&dir.path().join("queue.json"), &saved).unwrap();
    let parts = dir.path().join("parts");
    std::fs::create_dir_all(&parts).unwrap();
    std::fs::write(parts.join("5.part"), vec![1u8; 400]).unwrap();
    let record = PartRecord { file_id: 5, total: 900, etag: Some("\"e\"".into()), ..PartRecord::default() };
    util::write_json(&parts.join("5.part.json"), &record).unwrap();

    assert_eq!(downloads.restore(), 2);
    let list = downloads.list();
    let one = list.iter().find(|d| d.file_id == 5).unwrap();
    assert_eq!((one.status, one.received, one.total, one.note.is_none()), (Status::Paused, 400, 900, true));
    let two = list.iter().find(|d| d.file_id == 6).unwrap();
    assert_eq!((two.status, two.received, two.total), (Status::Paused, 0, 1000));
    assert_eq!(two.note.as_deref(), Some(INTERRUPTED_NOTE));
    // The queue file now lists the two that came back.
    let again: Vec<SavedDownload> = util::read_json(&dir.path().join("queue.json")).unwrap().unwrap();
    assert_eq!(again.len(), 2);
    assert!(parts.join("5.part").exists());
}

#[test]
fn a_download_in_pieces_comes_back_with_what_its_pieces_hold() {
    let dir = tempfile::tempdir().unwrap();
    let downloads = Downloads::new(dir.path().to_path_buf());
    let saved = vec![SavedDownload { request: request(8, "In pieces"), started_at: 10, paused: true }];
    util::write_json(&dir.path().join("queue.json"), &saved).unwrap();
    let parts = dir.path().join("parts");
    std::fs::create_dir_all(&parts).unwrap();
    let pieces = resume::split(1000, 4, 1);
    std::fs::write(resume::piece_path(&parts, 8, 0), vec![1u8; 250]).unwrap();
    std::fs::write(resume::piece_path(&parts, 8, 2), vec![1u8; 100]).unwrap();
    // Longer than its piece: only the piece's size counts.
    std::fs::write(resume::piece_path(&parts, 8, 3), vec![1u8; 300]).unwrap();
    let record = PartRecord { file_id: 8, total: 1000, pieces, ..PartRecord::default() };
    util::write_json(&parts.join("8.part.json"), &record).unwrap();

    assert_eq!(downloads.restore(), 1);
    let item = &downloads.list()[0];
    assert_eq!((item.received, item.total), (250 + 100 + 250, 1000));
    assert!(resume::piece_path(&parts, 8, 2).exists(), "the cleanup keeps the pieces");
    // A listed download keeps its pieces; a file nothing needs loses them.
    downloads.discard_part(8);
    assert!(resume::piece_path(&parts, 8, 0).exists());
    for index in 0..2 {
        std::fs::write(resume::piece_path(&parts, 9, index), b"x").unwrap();
    }
    std::fs::write(parts.join("9.part.json"), b"{}").unwrap();
    downloads.discard_part(9);
    assert!((0..4).all(|i| !resume::piece_path(&parts, 9, i).exists()));
    assert!(!parts.join("9.part.json").exists());
}

/// Downloads start, pause and arrive at the same time, each in a thread of its
/// own, and each writes the queue.
#[test]
fn the_queue_on_the_disk_is_the_last_one() {
    let dir = tempfile::tempdir().unwrap();
    let downloads = Downloads::new(dir.path().to_path_buf());
    let saved = (1..=8).map(|n| SavedDownload { request: request(n, &format!("Mod {n}")), started_at: 10, paused: true }).collect::<Vec<_>>();
    util::write_json(&dir.path().join("queue.json"), &saved).unwrap();
    assert_eq!(downloads.restore(), 8);
    let ids: Vec<String> = downloads.list().into_iter().map(|d| d.id).collect();
    for round in 0..20 {
        std::thread::scope(|threads| {
            for id in &ids {
                threads.spawn(|| {
                    downloads.update(id, |d| d.status = if round % 2 == 0 { Status::Queued } else { Status::Paused });
                    downloads.save();
                });
            }
        });
        let there: Vec<SavedDownload> = util::read_json(&dir.path().join("queue.json")).unwrap().unwrap();
        assert!(there.iter().all(|d| d.paused == (round % 2 == 1)), "round {round}: {:?}", there.iter().map(|d| d.paused).collect::<Vec<_>>());
    }
}
