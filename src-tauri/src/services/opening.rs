//! Pages, folders and links for Steam that DCMM gives to the system to open.
//!
//! Windows does not always come back at once. When no program takes such a
//! link, or an administrator has to agree, it shows a window of its own first
//! and answers when that is closed. On the thread that draws DCMM's window,
//! all of DCMM would stand still until then: this is how it was found, on a
//! computer without Steam. So the asking happens beside that thread, and
//! nobody waits for the answer longer than a few seconds.

use std::path::PathBuf;
use std::time::Duration;

/// Longer than this, and the system is asking somebody something. DCMM goes
/// on; what is opened then no longer depends on it.
const PATIENCE: Duration = Duration::from_secs(5);

/// What is to be opened.
#[derive(Debug, Clone)]
pub enum Thing {
    /// A web page, or a link that another program takes, like `steam://`.
    Link(String),
    /// A folder, in the file manager.
    Folder(PathBuf),
    /// A file, selected in its folder.
    Shown(PathBuf),
    /// A file, in the program that is named or else in the one chosen for it.
    File(PathBuf, Option<&'static str>),
}

impl Thing {
    fn open(self) -> Result<(), String> {
        let done = match self {
            Self::Link(url) if url.starts_with("steam:") && !dcmm_core::steam::takes_links() => return Err("no program on this PC takes links for Steam".into()),
            Self::Link(url) => tauri_plugin_opener::open_url(url, None::<&str>),
            Self::Folder(folder) => tauri_plugin_opener::open_path(folder, None::<&str>),
            Self::Shown(file) => tauri_plugin_opener::reveal_item_in_dir(file),
            Self::File(file, program) => tauri_plugin_opener::open_path(file, program),
        };
        done.map_err(|e| e.to_string())
    }
}

/// Has the system open something. An error says what the system said.
pub async fn open(thing: Thing) -> Result<(), String> {
    patiently(PATIENCE, move || thing.open()).await
}

async fn patiently(patience: Duration, work: impl FnOnce() -> Result<(), String> + Send + 'static) -> Result<(), String> {
    match tokio::time::timeout(patience, tauri::async_runtime::spawn_blocking(work)).await {
        Ok(Ok(done)) => done,
        Ok(Err(e)) => {
            log::error!("opening it crashed: {e}");
            Err("it broke off".into())
        }
        Err(_) => {
            log::warn!("the system has not opened it after {} s: it may be asking which program to use, or for an administrator", patience.as_secs());
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn now<T>(work: impl std::future::Future<Output = T>) -> T {
        tauri::async_runtime::block_on(work)
    }

    #[test]
    fn a_question_of_the_system_does_not_hold_dcmm_up() {
        let (answer, question) = std::sync::mpsc::channel::<()>();
        let began = Instant::now();
        let asked = patiently(Duration::from_millis(80), move || question.recv().map_err(|e| e.to_string()));
        assert_eq!(now(asked), Ok(()), "it is not an error that somebody is being asked");
        assert!(began.elapsed() < Duration::from_secs(5), "{:?}", began.elapsed());
        drop(answer); // the question is closed long after
    }

    #[test]
    fn what_the_system_says_at_once_is_told() {
        assert_eq!(now(patiently(PATIENCE, || Ok(()))), Ok(()));
        assert_eq!(now(patiently(PATIENCE, || Err("no program for it".into()))), Err("no program for it".to_string()));
        assert_eq!(now(patiently(PATIENCE, || panic!("on purpose"))), Err("it broke off".to_string()));
    }

    #[test]
    fn a_folder_that_is_gone_is_an_error() {
        let gone = std::env::temp_dir().join("dcmm-no-such-folder-here");
        assert!(now(open(Thing::Folder(gone.clone()))).is_err());
        assert!(now(open(Thing::Shown(gone.join("file.vpk")))).is_err());
    }
}
