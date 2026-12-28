//! One DCMM for each data folder. A second start hands over to the DCMM that
//! is open and ends (the single-instance plugin). But Windows does not let it
//! reach one that was started as administrator, or in another account: it
//! would go on, and two DCMMs would write over each other's library and clear
//! away each other's downloads. So the folder is locked while DCMM is open.
//! The system takes the lock back when DCMM ends, however it ends.
//!
//! Before that, [`before_all`] looks after a first DCMM that nothing can be
//! handed over to although its name is still taken: the plugin would end this
//! start without a word, and to whoever clicked it, nothing happened.

use std::fs::{File, OpenOptions, TryLockError};
use std::path::Path;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

const NAME: &str = "in-use.lock";
/// After some updates and crashes DCMM starts itself again, and the one before
/// needs a moment to end.
const PATIENCE: Duration = Duration::from_secs(10);

/// Windows lets go of a program that was ended only when what it wrote last is
/// on the disk. With a mod of a gigabyte that takes a while.
#[cfg(windows)]
const LEAVING: Duration = Duration::from_secs(30);
/// How long a DCMM that is open may take to answer.
#[cfg(windows)]
const ANSWERS_WITHIN: Duration = Duration::from_secs(12);

static HELD: OnceLock<File> = OnceLock::new();
/// What happened before there was a log to say it in.
static BEFORE: OnceLock<String> = OnceLock::new();

/// Whether this start can go on, or hand over to the DCMM that is open. One
/// that was ended and is not quite gone is waited for, and one that does not
/// answer is ended if the player says so.
#[cfg(windows)]
pub fn before_all(identifier: &str) -> bool {
    use super::windows::{ask, end, tell, the_first, First};
    const TITLE: &str = "Deadlock Custom Mod Manager";
    let mut began = Instant::now();
    let mut ended = false;
    loop {
        match the_first(identifier, ANSWERS_WITHIN) {
            First::None | First::Open => break,
            First::Fleeting if began.elapsed() < LEAVING => std::thread::sleep(Duration::from_millis(100)),
            First::Fleeting => {
                tell(TITLE, "The DCMM that was open before has not come to its end yet: Windows is still busy with its last files.\n\nWait a moment, then open DCMM again.");
                return false;
            }
            First::Stuck(process) => {
                let question = "DCMM is open, but it does not answer.\n\nEnd it and open it again? Your mods and settings stay as they are, and downloads go on where they were.";
                if !ask(TITLE, question) {
                    return false;
                }
                // It may have come back to life, or ended, while the question was open.
                if the_first(identifier, Duration::from_secs(1)) == First::Stuck(process) {
                    if let Err(e) = end(process) {
                        tell(TITLE, &format!("DCMM could not be ended: {e}\n\nEnd it in Windows' Task Manager, or restart the PC."));
                        return false;
                    }
                    ended = true;
                }
                began = Instant::now();
            }
        }
    }
    let waited = began.elapsed().as_millis();
    let text = match ended {
        true => format!("the DCMM that was open did not answer; it was ended, and gone after {waited} ms"),
        false if waited >= 100 => format!("waited {waited} ms for the DCMM before this one to come to its end"),
        false => return true,
    };
    BEFORE.get_or_init(|| text);
    true
}

/// What [`before_all`] did, for the log.
pub fn before() -> Option<&'static str> {
    BEFORE.get().map(String::as_str)
}

/// Takes the data folder for as long as this DCMM runs. False: another one has
/// it.
pub fn take(data_dir: &Path) -> bool {
    match lock(data_dir, PATIENCE) {
        Ok(file) => {
            let _ = HELD.set(file); // quiet: it is taken once, at the start
            true
        }
        Err(TryLockError::WouldBlock) => false,
        // Some drives in a network know no locks.
        Err(TryLockError::Error(e)) => {
            log::info!("whether another DCMM uses the data folder is not known: {e}");
            true
        }
    }
}

fn lock(folder: &Path, patience: Duration) -> Result<File, TryLockError> {
    let open = std::fs::create_dir_all(folder).and_then(|()| OpenOptions::new().create(true).truncate(false).write(true).open(folder.join(NAME)));
    let file = open.map_err(TryLockError::Error)?;
    let began = Instant::now();
    let mut told = false;
    loop {
        match file.try_lock() {
            Err(TryLockError::WouldBlock) if began.elapsed() < patience => {
                if !std::mem::replace(&mut told, true) {
                    log::info!("another DCMM has the data folder; waiting for it to end");
                }
                std::thread::sleep(Duration::from_millis(200));
            }
            result => return result.map(|()| file),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_is_taken_by_one_and_free_again_after_it() {
        let folder = tempfile::tempdir().unwrap();
        let data = folder.path().join("not there yet");
        let first = lock(&data, Duration::ZERO).unwrap();
        assert!(matches!(lock(&data, Duration::from_millis(250)), Err(TryLockError::WouldBlock)));
        // One that is about to end is waited for.
        let ends = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(400));
            drop(first);
        });
        assert!(lock(&data, Duration::from_secs(5)).is_ok());
        ends.join().unwrap();
        // A folder that cannot be written to is another matter.
        std::fs::write(folder.path().join("file"), "").unwrap();
        assert!(matches!(lock(&folder.path().join("file"), Duration::ZERO), Err(TryLockError::Error(_))));
    }
}
