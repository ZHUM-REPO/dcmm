//! Things the operating system hands to the app: `dcmm:` links of websites and
//! mod files opened with DCMM (command line, "Open with", second instance).

use crate::services::downloads::EVENT_LIBRARY;
use crate::services::hold;
use crate::state::{apply_if_auto, lock, look_first, snapshot, AppState, FilesComing, LibraryState};
use dcmm_core::archive::Unpacked;
use dcmm_core::gamebanana::{self, OneClick};
use dcmm_core::model::{LocalModRequest, ModMeta};
use dcmm_core::sites::{self, Button};
use serde::Serialize;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Emitter, Manager};

pub const EVENT_LINK: &str = "link://open";
pub const EVENT_TOAST: &str = "app://toast";

#[derive(Debug, Clone, Serialize)]
pub struct Toast {
    pub level: &'static str,
    pub message: String,
    /// The kind of error it tells of: the window decides by it whether there
    /// is something to report.
    pub code: Option<&'static str>,
}

pub fn toast(app: &AppHandle, level: &'static str, message: impl Into<String>) {
    tell(app, Toast { level, message: message.into(), code: None });
}

fn tell(app: &AppHandle, toast: Toast) {
    log::log!(if toast.level == "error" { log::Level::Warn } else { log::Level::Debug }, "told: {}", toast.message);
    if let Err(e) = app.emit(EVENT_TOAST, &toast) {
        log::warn!("could not show a notification in the UI: {e}");
    }
}

/// What a link leads to.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Link {
    /// A mod on GameBanana.
    Item(OneClick),
    /// A mod source, or a mod of one.
    Source(Button),
}

impl Link {
    /// For the log. A source is named by its host: its address may hold a key.
    fn said(&self) -> String {
        match self {
            Link::Item(OneClick { model, item_id, file_id }) => format!("{model} #{item_id} ({})", file_id.map_or("no file chosen".into(), |f| format!("file {f}"))),
            Link::Source(Button { url, wanted }) => {
                let host = url.split('/').nth(2).unwrap_or_default();
                let what = wanted.as_ref().map(|w| format!(", mod {:?}, file {:?}", w.listing, w.file));
                format!("the mod source at {host}{}", what.unwrap_or_default())
            }
        }
    }
}

/// Handles a `dcmm:` link. The link only selects what to show: the UI opens
/// the mod's page and the user still has to press Install.
pub fn handle_link(app: &AppHandle, link: &str) {
    let read = match sites::button(link) {
        Some(button) => button.map(Link::Source),
        None => gamebanana::parse_one_click(link).map(Link::Item).map_err(|e| e.to_string()),
    };
    match read {
        Ok(target) => {
            log::info!("a link leads to {}", target.said());
            let state = app.state::<AppState>();
            if let Ok(mut pending) = state.pending_links.lock() {
                pending.push(target);
            }
            if let Err(e) = app.emit(EVENT_LINK, ()) {
                log::warn!("could not forward the link to the UI: {e}");
            }
            focus_main_window(app);
        }
        Err(e) => {
            log::warn!("ignoring link {link:?}: {e}");
            toast(app, "error", e);
        }
    }
}

/// The links the UI has not taken yet. Each is taken once: a page that has to
/// open again does not show what was clicked long ago.
pub fn take_pending(app: &AppHandle) -> Vec<Link> {
    let state = app.state::<AppState>();
    state
        .pending_links
        .lock()
        .map(|mut pending| std::mem::take(&mut *pending))
        .unwrap_or_default()
}

pub fn focus_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        if let Err(e) = window.unminimize().and_then(|()| window.show()).and_then(|()| window.set_focus()) {
            log::warn!("the window could not be brought to the front: {e}");
        }
    }
}

fn is_mod_file(path: &Path) -> bool {
    path.extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .is_some_and(|e| matches!(e.as_str(), "vpk" | "zip" | "7z" | "rar"))
        && path.is_file()
}

/// Paths of mod files among command-line arguments. `dcmm:` links are
/// delivered separately by the deep-link plugin and skipped here.
pub fn mod_files_in_args(args: &[String], cwd: Option<&Path>) -> Vec<PathBuf> {
    args.iter()
        .filter(|arg| !arg.starts_with('-') && !arg.to_ascii_lowercase().starts_with("dcmm:"))
        .map(|arg| {
            let path = PathBuf::from(arg);
            match cwd {
                Some(cwd) if path.is_relative() => cwd.join(path),
                _ => path,
            }
        })
        .filter(|path| is_mod_file(path))
        .collect()
}

/// Whether DCMM was started for a link or a mod file.
pub fn brings_something(args: &[String], cwd: Option<&Path>) -> bool {
    args.iter().any(|arg| arg.to_ascii_lowercase().starts_with("dcmm:")) || !mod_files_in_args(args, cwd).is_empty()
}

/// Installs mod files handed over by a second instance ("Open with DCMM").
pub fn handle_args(app: &AppHandle, args: &[String], cwd: Option<&Path>) {
    let files = mod_files_in_args(args, cwd);
    if files.is_empty() {
        return;
    }
    focus_main_window(app);
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        install_files(&app, files).await;
    });
}

/// Installs the mod files DCMM was started with, once.
pub fn install_startup_files(app: &AppHandle) {
    let state = app.state::<AppState>();
    let files = state
        .startup_files
        .lock()
        .map(|mut files| std::mem::take(&mut *files))
        .unwrap_or_default();
    if files.is_empty() {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        install_files(&app, files).await;
    });
}

/// Result of importing local files.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportOutcome {
    pub installed: Vec<String>,
    pub errors: Vec<String>,
    /// The kind of each error.
    #[serde(skip)]
    codes: Vec<&'static str>,
    /// The mods were added switched off because Deadlock is running.
    pub held: bool,
    /// The held mods are switched on by DCMM when the game closes.
    pub release: bool,
    /// "Switch new mods on" is off: the new mods stay off until switched on.
    pub kept_off: bool,
}

impl ImportOutcome {
    fn failed(&mut self, code: &'static str, message: String) {
        self.errors.push(message);
        self.codes.push(code);
    }
}

/// Installs local mod files one after another and tells the UI about it.
pub async fn install_files(app: &AppHandle, files: Vec<PathBuf>) -> ImportOutcome {
    let state = app.state::<AppState>();
    let manager = state.manager.clone();
    // While Deadlock is running, new mods are added switched off and the
    // game folder is left alone.
    let held = hold::must_hold_async(&manager).await;
    let result = tauri::async_runtime::spawn_blocking(move || {
        if let Some(process) = &held {
            log::info!(
                "Deadlock is running as {process}: {} local file(s) are added switched off",
                files.len()
            );
        }
        let (wanted_on, release) = {
            let m = lock(&manager);
            (m.settings().enable_new_mods, m.settings().release_held_mods)
        };
        // With "Switch new mods on" off there is nothing to hold back.
        let mut outcome = ImportOutcome { held: held.is_some() && wanted_on, kept_off: !wanted_on, release, ..ImportOutcome::default() };
        let mut ids = Vec::new();
        let _coming = FilesComing::begin();
        for file in &files {
            log::info!("importing local file {}", file.display());
            // A big one takes a while, and the library is free for others meanwhile.
            let place = lock(&manager).place_to_unpack();
            let unpacked = place.and_then(|place| Unpacked::of(file, place));
            let added = unpacked.and_then(|unpacked| {
                let mut m = lock(&manager);
                let installed = m.install_unpacked(&unpacked, ModMeta::default(), None, None, wanted_on && held.is_none())?;
                if outcome.held {
                    if let Err(e) = m.mark_held(&installed.id) {
                        log::warn!("\"{}\" could not be marked as waiting for the game to close: {e}", installed.name);
                    }
                }
                Ok(installed)
            });
            match added {
                Ok(installed) => {
                    outcome.installed.push(installed.name);
                    ids.push(installed.id);
                }
                Err(e) => {
                    let name = file
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    let message = e.to_string();
                    // Many errors already name the file; do not say it twice.
                    let said = if name.is_empty() || message.contains(&name) { format!("Not installed: {message}") } else { format!("{name} was not installed: {message}") };
                    outcome.failed(e.code(), said);
                }
            }
        }
        look_first(&manager, &ids, &mut |_| ());
        let mut m = lock(&manager);
        let apply_error = if outcome.installed.is_empty() || held.is_some() {
            None
        } else {
            apply_if_auto(&mut m)
        };
        (outcome, snapshot(&mut m, apply_error))
    })
    .await;
    report_import(app, result)
}

/// Adds a mod from the "Add local mod" form and tells the UI about it, the
/// way `install_files` does (added switched off while Deadlock runs or when
/// "Switch new mods on" is off).
pub async fn add_local(app: &AppHandle, request: LocalModRequest) -> ImportOutcome {
    let state = app.state::<AppState>();
    let manager = state.manager.clone();
    let held = hold::must_hold_async(&manager).await;
    let result = tauri::async_runtime::spawn_blocking(move || {
        let mut m = lock(&manager);
        let wanted_on = m.settings().enable_new_mods;
        let mut outcome = ImportOutcome {
            held: held.is_some() && wanted_on,
            kept_off: !wanted_on,
            release: m.settings().release_held_mods,
            ..ImportOutcome::default()
        };
        log::info!(
            "add local mod \"{}\": {} part(s){}{}",
            request.name.trim(),
            request.parts.len(),
            if request.archive.is_some() { ", an archive" } else { "" },
            if request.separate { ", as separate mods" } else { "" }
        );
        let mut ids = Vec::new();
        match m.add_local(&request, wanted_on && held.is_none()) {
            Ok(added) => {
                for installed in added.mods {
                    if outcome.held {
                        if let Err(e) = m.mark_held(&installed.id) {
                            log::warn!("\"{}\" could not be marked as waiting for the game to close: {e}", installed.name);
                        }
                    }
                    outcome.installed.push(installed.name);
                    ids.push(installed.id);
                }
                for (label, why) in added.failed {
                    outcome.failed("archive", format!("{label} was not added: {why}"));
                }
            }
            Err(e) => outcome.failed(e.code(), format!("Not added: {e}")),
        }
        drop(m);
        look_first(&manager, &ids, &mut |_| ());
        let mut m = lock(&manager);
        let apply_error = if outcome.installed.is_empty() || held.is_some() {
            None
        } else {
            apply_if_auto(&mut m)
        };
        (outcome, snapshot(&mut m, apply_error))
    })
    .await;
    report_import(app, result)
}

/// Sends the library and the notifications of an import to the UI.
fn report_import(
    app: &AppHandle,
    result: Result<(ImportOutcome, LibraryState), tauri::Error>,
) -> ImportOutcome {
    match result {
        Ok((outcome, library)) => {
            if let Err(e) = app.emit(EVENT_LIBRARY, &library) {
                log::warn!("could not notify the UI about imported mods: {e}");
            }
            for name in &outcome.installed {
                if outcome.held {
                    toast(app, "info", format!("\"{name}\": {}", hold::held_note(outcome.release)));
                } else if outcome.kept_off {
                    toast(app, "success", format!("Added \"{name}\" switched off: switch it on in the Mods Library"));
                } else {
                    toast(app, "success", format!("Installed \"{name}\""));
                }
            }
            for (error, code) in outcome.errors.iter().zip(&outcome.codes) {
                tell(app, Toast { level: "error", message: error.clone(), code: Some(code) });
            }
            if outcome.held {
                hold::watch_for_release(app);
            }
            outcome
        }
        Err(e) => {
            log::error!("import task crashed: {e}");
            tell(app, Toast { level: "error", message: "Importing broke off; the log says where.".into(), code: Some("internal") });
            ImportOutcome {
                installed: Vec::new(),
                errors: vec!["importing crashed unexpectedly".into()],
                ..ImportOutcome::default()
            }
        }
    }
}
