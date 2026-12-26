//! "Mods only when launched from DCMM": while Deadlock is closed, its
//! gameinfo.gi stays as Steam installed it, so the game started from Steam
//! has no mods. A launch from DCMM puts DCMM's lines in, and they are taken
//! out when the game closes, or the next time DCMM opens.

use crate::services::game_process;
use crate::services::links::toast;
use crate::state::{lock, AppState};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter as _, Manager as _};

/// The state of the game folder changed: what `game_status` answers now.
pub const EVENT_STATUS: &str = "game://status";

/// Steam can take this long to open the game (it may update it first, and the
/// launch window waits 20 minutes). Until then the file belongs to the launch.
const STARTING: Duration = Duration::from_secs(25 * 60);

/// When DCMM last put its lines in for a launch, while the game is not open.
#[derive(Default)]
pub struct Launching(Mutex<Option<Instant>>);

impl Launching {
    fn set(&self, at: Option<Instant>) {
        *self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = at;
    }

    /// The game is about to be started with mods.
    pub fn begin(&self) {
        self.set(Some(Instant::now()));
    }

    /// The game is open and has read the file, or it will not be opened.
    pub fn end(&self) {
        self.set(None);
    }

    fn is_on(&self) -> bool {
        self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner).is_some_and(|at| at.elapsed() < STARTING)
    }
}

/// Gives the closed game its own gameinfo.gi back, if that is what the setting
/// asks for, and ends a visit to a community server. Reads the list of running
/// programs, so call it from a thread that may wait.
pub fn settle(app: &AppHandle, why: &str) {
    let state = app.state::<AppState>();
    let (root, visit) = {
        let mut m = lock(&state.manager);
        let visit = m.is_visiting();
        if !m.settings().vanilla_from_steam && !visit {
            return;
        }
        let Ok(game) = m.game() else { return };
        (game.root().to_path_buf(), visit)
    };
    if state.launching.is_on() {
        log::info!("{why}: gameinfo.gi stays as it is, a launch with mods is under way");
        return;
    }
    if game_process::running(Some(&root)).is_some() {
        log::info!("{why}: Deadlock is running, gameinfo.gi waits until it closes");
        return;
    }
    let mut m = lock(&state.manager);
    match if visit { m.end_visit() } else { m.disable_mods() } {
        Ok(false) => {}
        Ok(true) => {
            log::info!("{why}: gameinfo.gi is {}", if visit { "as before the visit to a server" } else { "the game's own again, so a start from Steam has no mods" });
            if let Err(e) = app.emit(EVENT_STATUS, m.game_status()) {
                log::warn!("the window could not be told about gameinfo.gi: {e}");
            }
        }
        Err(e) => {
            log::warn!("{why}: gameinfo.gi could not be set back: {e}");
            drop(m);
            let still = if visit { "the folders for community servers are still in it" } else { "a start from Steam still has your mods" };
            toast(app, "warning", format!("Deadlock's gameinfo.gi could not be set back, so {still}: {e}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_launch_keeps_the_file_until_the_game_is_open() {
        let launching = Launching::default();
        assert!(!launching.is_on());
        launching.begin();
        assert!(launching.is_on());
        launching.end();
        assert!(!launching.is_on());
        // A game that never came does not keep it for ever.
        if let Some(long_ago) = Instant::now().checked_sub(STARTING) {
            launching.set(Some(long_ago));
            assert!(!launching.is_on());
        }
    }
}
