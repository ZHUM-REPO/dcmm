//! The page in DCMM's window is drawn by the web view (WebView2 on Windows,
//! WebKitGTK on Linux), in processes of its own. When one of them crashes,
//! DCMM itself goes on: no download is lost, and nothing in the game folder is
//! half done. Only the window would stay empty. So DCMM loads its page again,
//! or starts itself again when the whole web view is gone, and says what
//! happened.

use crate::services::ending;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager as _, WebviewWindow};

/// A page that crashes at once would be loaded for ever.
const TRIES: usize = 3;
const WITHIN: Duration = Duration::from_secs(60);
/// The web view has to finish telling about a crash first.
const BREATH: Duration = Duration::from_millis(300);
/// A page that hangs is told about every few seconds: once is enough.
const HANGS_AGAIN: Duration = Duration::from_secs(60);

static CRASHES: Mutex<Vec<Instant>> = Mutex::new(Vec::new());
static HUNG: Mutex<Option<Instant>> = Mutex::new(None);
static WATCHED_SINCE: OnceLock<Instant> = OnceLock::new();

/// What the web view tells about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gone {
    /// What draws the page: the window is empty.
    Page,
    /// The web view as a whole: the window has none any more.
    #[cfg_attr(not(windows), allow(dead_code))]
    View,
    /// Something the web view starts again by itself.
    #[cfg_attr(not(windows), allow(dead_code))]
    Helper,
    /// Nothing ended, but the page has not answered for some seconds.
    #[cfg_attr(not(windows), allow(dead_code))]
    Hangs,
}

/// Listens for as long as the window is there.
pub fn watch(window: &WebviewWindow) {
    let _ = WATCHED_SINCE.set(Instant::now()); // quiet: there is one window
    let app = window.app_handle().clone();
    let asked = window.with_webview(move |view| {
        #[cfg(windows)]
        if let Err(e) = crate::services::windows::on_view_failed(&view.controller(), move |gone, why| after(&app, gone, why)) {
            log::warn!("a crash of the window's page would not be noticed: {e}");
        }
        #[cfg(target_os = "linux")]
        {
            use webkit2gtk::{WebProcessTerminationReason as Reason, WebViewExt as _};
            view.inner().connect_web_process_terminated(move |_, reason| {
                let why = match reason {
                    Reason::Crashed => "its process crashed",
                    Reason::ExceededMemoryLimit => "it needed too much memory",
                    _ => "its process was ended from outside",
                };
                after(&app, Gone::Page, why);
            });
        }
    });
    if let Err(e) = asked {
        log::warn!("a crash of the window's page would not be noticed: {e}");
    }
}

/// Whether the page is loaded once more after it crashed at `now`.
fn once_more(crashes: &mut Vec<Instant>, now: Instant) -> bool {
    crashes.retain(|at| now.duration_since(*at) < WITHIN);
    crashes.push(now);
    crashes.len() <= TRIES
}

/// Called by the web view, on the thread that draws the window.
fn after(app: &AppHandle, gone: Gone, why: &str) {
    let now = Instant::now();
    match gone {
        Gone::Helper => log::warn!("the web view starts a part of it again: {why}"),
        Gone::Hangs => {
            let mut hung = HUNG.lock().unwrap_or_else(|e| e.into_inner());
            if hung.is_none_or(|at| now.duration_since(at) > HANGS_AGAIN) {
                log::warn!("the window's page does not answer: {why}");
                *hung = Some(now);
            }
        }
        Gone::Page => {
            ending::page_crashed(why, env!("DCMM_VERSION"));
            if !once_more(&mut CRASHES.lock().unwrap_or_else(|e| e.into_inner()), now) {
                return log::error!("the window's page crashed again and again, so it is not loaded any more: {why}");
            }
            log::error!("the window's page crashed and is loaded again: {why}");
            let app = app.clone();
            std::thread::spawn(move || {
                std::thread::sleep(BREATH);
                match app.get_webview_window(crate::MAIN_WINDOW).map(|window| window.reload()) {
                    Some(Ok(())) => log::info!("the window's page is loaded again"),
                    Some(Err(e)) => log::error!("the window's page could not be loaded again: {e}"),
                    None => log::info!("the window is closed already"),
                }
            });
        }
        Gone::View => {
            ending::page_crashed(why, env!("DCMM_VERSION"));
            let lasted = WATCHED_SINCE.get().is_some_and(|since| now.duration_since(*since) > WITHIN);
            log::error!("the web view is gone, {}: {why}", if lasted { "so DCMM starts itself again" } else { "right after DCMM was opened" });
            let (app, why) = (app.clone(), why.to_string());
            std::thread::spawn(move || {
                std::thread::sleep(BREATH);
                if lasted {
                    return app.request_restart();
                }
                crate::commands::support::cannot_start(Some(&app), &format!("Its window crashed: {why}"));
                app.exit(1);
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_that_crashes_at_once_is_not_loaded_for_ever() {
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        let mut crashes = Vec::new();
        assert!([0, 1, 2].iter().all(|s| once_more(&mut crashes, at(*s))));
        assert!(!once_more(&mut crashes, at(3)), "four times in a minute");
        assert!(once_more(&mut crashes, at(70)), "a minute later it may again");
        assert_eq!(crashes.len(), 1);
    }
}
