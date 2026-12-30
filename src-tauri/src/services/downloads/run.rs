//! One download from its start to its place in the library.

use super::*;

/// On a new mod that "Switch new mods on" left switched off.
const KEPT_OFF_NOTE: &str = "Added switched off, as Settings > Mods > Switch new mods on is off. Switch it on in the Mods Library.";

/// Shown with a download that became another file of a mod in the library.
const JOINED_NOTE: &str = "Added to the mod you already have from this page, as another of its files.";

const JOINED_OFF_NOTE: &str = "Added to the mod you already have from this page, not in use yet: it changes the same things as the file in use. Open the mod and choose \"Use this one\" to switch.";

const JOINED_USED_NOTE: &str = "Added to the mod you already have from this page and put in use. A file that changes the same things stays in the mod, switched off.";

const REMOVED_NOTE: &str = "The mod was removed while its update was on the way, so the update was not installed.";
/// What can be DCMM's own fault when a mod is installed, or the file's: worth a
/// report. The rest (a full library, a locked file) says what to do.
const FAULTS: [&str; 6] = ["io", "internal", "bad_data", "gameinfo", "archive", "invalid_vpk"];
const ONLY_CONFIG_NOTE: &str = "This is a performance config, not a mod: nothing was added to your library.";

fn finish(app: &AppHandle, id: &str, status: Status, error: Option<String>, mod_id: Option<String>) {
    let state = app.state::<AppState>();
    state.downloads.update(id, |item| {
        item.status = status;
        item.error = error;
        item.mod_id = mod_id;
        item.speed = 0;
        // Notices belong to a running download.
        item.quiet = 0;
        item.slow = false;
        item.finished_at = Some(util::now_unix());
    });
    state.downloads.save();
    state.downloads.emit(app);
    state.downloads.pump(app);
}

pub(super) async fn run(
    app: AppHandle,
    id: String,
    request: DownloadRequest,
    cancel: Arc<AtomicBool>,
    pause: Arc<AtomicBool>,
) {
    let state = app.state::<AppState>();
    let path = state
        .downloads
        .dir()
        .join(format!("{id}_{}", util::sanitize_file_name(&request.file_name)));

    match fetch(&app, &id, &request, &cancel, &pause, &path).await {
        Ok(()) => {}
        Err(Stop::Cancelled) => {
            log::info!("download \"{}\" cancelled", request.name);
            finish(&app, &id, Status::Cancelled, None, None);
            state.downloads.discard_part(request.file_id);
            return;
        }
        Err(Stop::Paused) => {
            log::info!("download \"{}\" paused", request.name);
            state.downloads.update(&id, |item| {
                item.status = Status::Paused;
                item.speed = 0;
                item.quiet = 0;
                item.slow = false;
            });
            state.downloads.save();
            state.downloads.emit(&app);
            // A paused download does not hold a slot.
            state.downloads.pump(&app);
            return;
        }
        Err(Stop::Failed { message, keep_part }) => {
            log::error!("download \"{}\" failed: {message}", request.name);
            finish(&app, &id, Status::Failed, Some(message), None);
            if !keep_part {
                state.downloads.discard_part(request.file_id);
            }
            return;
        }
    }

    // While Deadlock is running, nothing that arrives reaches the game.
    let manager = state.manager.clone();
    let mut held = hold::must_hold_async(&manager).await;
    if let Some(process) = &held {
        // An update would replace files the game may be using, so it waits
        // until the game has been closed. A new mod has no such files; it is
        // installed right away, switched off (below).
        // (Another file for a mod that is there joins it without replacing
        // anything, so it does not wait either.)
        let wanted = request.clone();
        let replaces = ask(&manager, move |m| {
            let plan = m.install_plan(Some(&wanted.source()), wanted.replace_mod_id.as_deref(), wanted.replaces_file.as_deref());
            let existing = plan.mod_id().filter(|_| plan.replaces_files()).and_then(|id| m.get_mod(id).ok());
            existing.map(|existing| existing.name.clone())
        })
        .await
        .flatten();
        if let Some(existing) = replaces {
            log::info!(
                "Deadlock is running as {process}: the update for \"{existing}\" waits until the game is closed"
            );
            state.downloads.update(&id, |item| {
                item.status = Status::Waiting;
                item.speed = 0;
                item.note = Some(WAITING_NOTE.into());
            });
            state.downloads.emit(&app);
            // A waiting update does not occupy a download slot.
            state.downloads.pump(&app);
            match wait_for_game_to_close(&manager, &cancel).await {
                Waited::Closed => {
                    log::info!("Deadlock is closed; installing the update for \"{existing}\" now");
                    state.downloads.update(&id, |item| item.note = None);
                    held = None;
                }
                Waited::Cancelled => {
                    crate::services::discard_file(&path).await;
                    log::info!("waiting update for \"{existing}\" cancelled");
                    state.downloads.update(&id, |item| item.note = None);
                    finish(&app, &id, Status::Cancelled, None, None);
                    return;
                }
            }
        }
    }

    state.downloads.update(&id, |item| {
        item.status = Status::Installing;
        item.speed = 0;
    });
    state.downloads.emit(&app);

    let meta = ModMeta {
        name: request.name.clone(),
        author: request.author.clone(),
        category: request.category.clone(),
        hero: request.hero.clone(),
        thumbnail: request.thumbnail.clone(),
        images: request.images.clone(),
        description: request.description.clone(),
        version: request.version.clone(),
        nsfw: request.nsfw,
        source: Some(request.source()),
        file_label: request.file_label.clone(),
        requires: state.downloads.entries().iter().find(|e| e.item.id == id).and_then(|e| e.item.requires.clone()),
    };
    let archive = path.clone();
    let replace = request.replace_mod_id.clone();
    let replaces_file = request.replaces_file.clone();
    let file_id = request.file_id;
    let use_after = request.use_after;
    let chosen = request.site.as_ref().and_then(|s| s.vpks.clone());
    let hold = held.clone();
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        // Some mods bring a performance config along, and some downloads are
        // nothing else. An archive that cannot be read says so below.
        let files = perf_files::files_in(&archive).unwrap_or_default();
        // A big one takes a while, and the library is free for others meanwhile.
        let _coming = FilesComing::begin();
        let place = lock(&manager).place_to_unpack()?;
        let unpacked = Unpacked::of(&archive, place);
        let mut m = lock(&manager);
        let game = if files.is_empty() { None } else { m.perf_game_text().ok() };
        // The mod being updated may have been removed in the meantime.
        let was_for = replace.is_some();
        let replace = replace.filter(|id| m.get_mod(id).is_ok());
        let plan = m.install_plan(meta.source.as_ref(), replace.as_deref(), replaces_file.as_deref());
        let is_new = plan == InstallPlan::New;
        if is_new && was_for {
            // It would come back as a new one.
            return Ok(Installed::Unwanted);
        }
        let joins = matches!(plan, InstallPlan::AddFile { .. });
        log::info!("download \"{}\": {}", meta.name, match &plan {
            InstallPlan::New => "a new mod".to_string(),
            InstallPlan::ReplaceMod { id } => format!("replaces the mod {id}"),
            InstallPlan::ReplaceFile { id, key } => format!("replaces file {key} of the mod {id}"),
            InstallPlan::AddFile { id } => format!("joins the mod {id} of the same page as another file"),
        });
        // "Switch new mods on" can be off: then a new mod simply stays off,
        // unless a profile that was just imported waits for it.
        let wanted_on = m.settings().enable_new_mods || m.share_plan_awaits(meta.source.as_ref());
        // Only a new mod is ever held here; updates waited above.
        let held_off = hold.is_some() && is_new && wanted_on;
        let install = |unpacked: Unpacked| m.install_unpacked(&unpacked, meta, replace.as_deref(), replaces_file.as_deref(), wanted_on && !held_off);
        let installed = match unpacked.and_then(install) {
            Err(dcmm_core::Error::NoVpkFound(_)) if is_new && perf_files::choices(&files, game.as_deref()).is_ok() => return Ok(Installed::Config(files)),
            other => other?,
        };
        let config = perf_files::come_with_config(&files, game.as_deref()).then_some(files);
        if held_off {
            m.mark_held(&installed.id)?;
        }
        // "Use this one" on a file that had to be downloaded first.
        let mut used = false;
        let installed = match installed.file_by_id(file_id).map(|f| f.key.clone()).filter(|_| use_after) {
            Some(key) => match m.use_file(&installed.id, &key) {
                Ok(switched) => {
                    used = true;
                    switched
                }
                Err(e) => {
                    log::warn!("\"{}\": the downloaded file could not be put in use: {e}", installed.name);
                    installed
                }
            },
            None => installed,
        };
        // The parts somebody chose from what the author offers.
        let installed = match &chosen {
            Some(vpks) => m.use_vpks(&installed.id, vpks)?,
            None => installed,
        };
        // A file that joined its mod says so, and whether it is in use.
        let joined = joins.then(|| {
            let units = installed.file_by_id(file_id).map(|f| installed.units_of(&f.key)).unwrap_or_default();
            let off = !units.is_empty() && units.iter().all(|i| !installed.units[*i].enabled);
            if off {
                JOINED_OFF_NOTE
            } else if used {
                JOINED_USED_NOTE
            } else {
                JOINED_NOTE
            }
        });
        let release = m.settings().release_held_mods;
        let kept_off = is_new && !wanted_on;
        drop(m);
        look_first(&manager, std::slice::from_ref(&installed.id), &mut |_| ());
        let mut m = lock(&manager);
        let apply_error = if hold.is_some() {
            // The game is running: the game folder is not touched at all.
            log::info!(
                "Deadlock is running as {}: \"{}\" was added {}; the game folder was left alone",
                hold.as_deref().unwrap_or_default(),
                installed.name,
                if held_off { "switched off" } else { "without applying it" }
            );
            None
        } else {
            apply_if_auto(&mut m)
        };
        let library = snapshot(&mut m, apply_error);
        Ok::<_, dcmm_core::Error>(Installed::Mod { id: installed.id, held_off: held_off.then_some(release), kept_off, joined, library: Box::new(library), config })
    })
    .await;
    crate::services::discard_file(&path).await;

    // A config in the file is kept in mind, for when the player looks at it.
    let has_config = |files: Vec<perf_files::File>, only: bool| {
        log::info!("download \"{}\": {}performance config in it ({} file(s))", request.name, if only { "no mod, but a " } else { "a " }, files.len());
        state.seen_configs.remember(file_id, files);
        let config = ConfigIn { author: request.author.clone(), page: request.page(), only };
        state.downloads.update(&id, |item| item.config = Some(config));
    };
    let fault = |is: bool| state.downloads.update(&id, |item| item.fault = is);
    match outcome {
        Ok(Ok(Installed::Unwanted)) => {
            log::info!("download \"{}\": its mod was removed meanwhile, so it was not installed", request.name);
            state.downloads.update(&id, |item| item.note = Some(REMOVED_NOTE.into()));
            finish(&app, &id, Status::Cancelled, None, None);
        }
        Ok(Ok(Installed::Config(files))) => {
            has_config(files, true);
            state.downloads.update(&id, |item| item.note = Some(ONLY_CONFIG_NOTE.into()));
            finish(&app, &id, Status::Done, None, None);
        }
        Ok(Ok(Installed::Mod { id: mod_id, held_off, kept_off, joined, library, config })) => {
            if let Some(files) = config {
                has_config(files, false);
            }
            if let Err(e) = app.emit(EVENT_LIBRARY, &library) {
                log::warn!("could not notify the UI about the new mod: {e}");
            }
            if let Some(release) = held_off {
                // The UI shows this note in place of the usual "Installed".
                state.downloads.update(&id, |item| item.note = Some(hold::held_note(release).into()));
                hold::watch_for_release(&app);
            } else if kept_off {
                state.downloads.update(&id, |item| item.note = Some(KEPT_OFF_NOTE.into()));
            } else if let Some(note) = joined {
                state.downloads.update(&id, |item| item.note = Some(note.into()));
            }
            finish(&app, &id, Status::Done, None, Some(mod_id));
        }
        Ok(Err(e)) => {
            log::error!("\"{}\" is downloaded but could not be installed [{}]: {e}", request.name, e.code());
            fault(FAULTS.contains(&e.code()));
            finish(&app, &id, Status::Failed, Some(e.to_string()), None);
        }
        Err(e) => {
            log::error!("install task for \"{}\" crashed: {e}", request.name);
            fault(true);
            finish(
                &app,
                &id,
                Status::Failed,
                Some("installing it broke off; the log says where".into()),
                None,
            );
        }
    }
}

/// What became of a finished download.
enum Installed {
    Mod {
        id: String,
        /// Kept off because the game runs; whether it is switched on later.
        held_off: Option<bool>,
        kept_off: bool,
        joined: Option<&'static str>,
        library: Box<crate::state::LibraryState>,
        /// The config files that came with it, if they change settings.
        config: Option<Vec<perf_files::File>>,
    },
    /// No mod, only a performance config.
    Config(Vec<perf_files::File>),
    /// An update for a mod that was removed meanwhile.
    Unwanted,
}

enum Waited {
    Closed,
    Cancelled,
}

/// Returns once Deadlock is no longer running (or the setting was switched
/// off), or the download was cancelled.
async fn wait_for_game_to_close(manager: &crate::state::SharedManager, cancel: &AtomicBool) -> Waited {
    // Cancelling should feel immediate; the process list is read less often.
    const TICK: Duration = Duration::from_millis(400);
    const TICKS_PER_LOOK: u32 = 10;
    let mut ticks = 0;
    loop {
        tokio::time::sleep(TICK).await;
        if cancel.load(Ordering::SeqCst) {
            return Waited::Cancelled;
        }
        ticks += 1;
        if ticks % TICKS_PER_LOOK == 0 && hold::must_hold_async(manager).await.is_none() {
            return Waited::Closed;
        }
    }
}
