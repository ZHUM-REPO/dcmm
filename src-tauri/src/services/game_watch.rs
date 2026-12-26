//! Deadlock opening and closing, whoever started it, and also while DCMM's
//! window is minimized: the interface asks for the game only while it can be
//! seen.

use crate::services::game_process::{self, Running};
use crate::services::{match_data, sessions, updater, vanilla};
use crate::state::{lock, AppState};
use std::time::Duration;
use tauri::{AppHandle, Emitter as _, Manager as _};

/// Deadlock was opened (`true`) or closed.
pub const EVENT_RUNNING: &str = "game://running";

/// Soon enough for what hangs on it. Looking means reading the list of
/// running programs, and while the game runs only whether it is still there.
const LOOK_EVERY: Duration = Duration::from_secs(10);

/// What happened to the game between two looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Event {
    Opened,
    Closed,
}

/// By the numbers of the game's process. One that was closed and opened again
/// in between was opened.
fn event(before: Option<u32>, now: Option<u32>) -> Option<Event> {
    match (before, now) {
        (None, Some(_)) => Some(Event::Opened),
        (Some(before), Some(now)) if before != now => Some(Event::Opened),
        (Some(_), None) => Some(Event::Closed),
        _ => None,
    }
}

fn look(app: &AppHandle) -> Option<Running> {
    let root = lock(&app.state::<AppState>().manager).game().ok().map(|game| game.root().to_path_buf());
    game_process::running(root.as_deref())
}

fn say(app: &AppHandle, running: bool) {
    if let Err(e) = app.emit(EVENT_RUNNING, running) {
        log::warn!("the window could not be told that Deadlock was {}: {e}", if running { "opened" } else { "closed" });
    }
}

/// Watches for as long as DCMM runs. A game that is running already is not
/// news: DCMM was just opened itself.
pub fn spawn(app: AppHandle) {
    // A thread of its own: reading the list blocks, and so can the manager.
    std::thread::spawn(move || {
        let mut before = look(&app);
        loop {
            std::thread::sleep(LOOK_EVERY);
            if before.as_ref().is_some_and(|game| game_process::is_alive(game.pid, game.started)) {
                continue;
            }
            let now = look(&app);
            match event(before.as_ref().map(|game| game.pid), now.as_ref().map(|game| game.pid)) {
                Some(Event::Opened) => {
                    if let Some(game) = &now {
                        log::info!("Deadlock was opened: {game}");
                        sessions::saw(&app, game);
                    }
                    app.state::<AppState>().launching.end();
                    say(&app, true);
                    updater::look(&app, "Deadlock was opened");
                }
                Some(Event::Closed) => {
                    log::info!("Deadlock was closed");
                    vanilla::settle(&app, "Deadlock was closed");
                    say(&app, false);
                    updater::look(&app, "Deadlock was closed");
                    match_data::look_soon(&app, "Deadlock was closed");
                }
                None => {}
            }
            before = now;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opening_and_closing_are_seen_once() {
        assert_eq!(event(None, None), None);
        assert_eq!(event(None, Some(100)), Some(Event::Opened));
        assert_eq!(event(Some(100), Some(100)), None, "still the same");
        assert_eq!(event(Some(100), Some(200)), Some(Event::Opened), "closed and opened again between two looks");
        assert_eq!(event(Some(100), None), Some(Event::Closed));
    }
}
