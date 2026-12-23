//! Settings > Logging: the troubleshooting bundle and the crash reports
//! Deadlock has written.

use crate::error::{CmdError, CmdResult};
use crate::state::AppState;
use dcmm_core::support::{self, Bundle, Dump, Request};
use serde::Serialize;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager as _, State};
use tauri_plugin_opener::OpenerExt;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Dumps {
    pub count: usize,
    pub newest: Option<Dump>,
    /// A larger crash report does not go into a bundle.
    pub max_bytes: u64,
}

/// The crash reports in the game's folder.
#[tauri::command]
pub async fn crash_dumps(state: State<'_, AppState>) -> CmdResult<Dumps> {
    state
        .run(|m| {
            let found = m.game().ok().map(|game| support::dumps(game.root()).1).unwrap_or_default();
            Ok(Dumps { count: found.len(), newest: found.into_iter().next(), max_bytes: support::MAX_DUMP })
        })
        .await
}

/// Shows the newest crash report in the file manager.
#[tauri::command]
pub async fn show_crash_dump(app: AppHandle, state: State<'_, AppState>) -> CmdResult<()> {
    let newest: Option<PathBuf> = state
        .run(|m| {
            let (folder, found) = support::dumps(m.game()?.root());
            Ok(found.first().map(|dump| folder.join(&dump.name)))
        })
        .await?;
    let Some(path) = newest else {
        return Err(CmdError::invalid("Deadlock has written no crash report."));
    };
    log::info!("showing {} in the file manager", path.display());
    app.opener()
        .reveal_item_in_dir(&path)
        .map_err(|e| CmdError::new("io", format!("could not show {}: {e}", path.display())))
}

/// Writes a troubleshooting bundle into `folder`.
#[tauri::command]
pub async fn support_bundle(app: AppHandle, state: State<'_, AppState>, folder: String, with_dump: bool) -> CmdResult<Bundle> {
    let log_dir = state.log_dir.clone();
    let home = app.path().home_dir().ok();
    let platform = format!(
        "{} {}{}",
        std::env::consts::OS,
        std::env::consts::ARCH,
        if crate::portable_dir().is_some() { ", portable" } else { "" }
    );
    state
        .run(move |m| {
            let request = Request {
                version: env!("CARGO_PKG_VERSION"),
                platform: &platform,
                log_dir: &log_dir,
                home: home.as_deref(),
                with_dump,
            };
            m.write_support_bundle(Path::new(&folder), &request)
        })
        .await
}

/// Whether a path names a bundle DCMM wrote: nothing else is shown.
fn is_bundle(path: &Path) -> bool {
    path.is_absolute()
        && path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|name| name.starts_with("dcmm-troubleshooting-") && name.ends_with(".zip"))
        && path.is_file()
}

/// Shows a bundle that was just written in the file manager.
#[tauri::command]
pub async fn show_bundle(app: AppHandle, path: String) -> CmdResult<()> {
    let path = PathBuf::from(path);
    if !is_bundle(&path) {
        return Err(CmdError::invalid("that is not a troubleshooting bundle"));
    }
    app.opener()
        .reveal_item_in_dir(&path)
        .map_err(|e| CmdError::new("io", format!("could not show {}: {e}", path.display())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_bundle_is_shown() {
        let dir = tempfile::tempdir().unwrap();
        let bundle = dir.path().join("dcmm-troubleshooting-2026-12-23_14-00-00.zip");
        assert!(!is_bundle(&bundle), "it does not exist");
        std::fs::write(&bundle, b"zip").unwrap();
        assert!(is_bundle(&bundle));
        let other = dir.path().join("notes.zip");
        std::fs::write(&other, b"zip").unwrap();
        assert!(!is_bundle(&other));
        assert!(!is_bundle(Path::new("dcmm-troubleshooting-x.zip")));
    }
}
