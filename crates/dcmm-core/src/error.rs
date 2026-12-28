use std::path::{Path, PathBuf};

/// Every failure the core can report. The messages are written for end users:
/// the window shows them, with a capital letter in front and a period behind, and
/// they are written to the log file.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("could not {action} {path}: {source}")]
    Io {
        action: &'static str,
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("Deadlock was not found. Set the game folder in Settings.")]
    GameNotFound,

    #[error("{0} is not a Deadlock install (game/citadel/gameinfo.gi is missing)")]
    InvalidGamePath(String),

    #[error("gameinfo.gi: {0}")]
    GameInfo(String),

    #[error("{path} is not a valid VPK file: {reason}")]
    Vpk { path: PathBuf, reason: String },

    #[error("could not read archive {path}: {reason}")]
    Archive { path: PathBuf, reason: String },

    #[error("unsupported file type: {0} (expected .vpk, .zip, .7z or .rar)")]
    UnsupportedFile(String),

    #[error("no .vpk files were found in {0}")]
    NoVpkFound(String),

    #[error("that mod is not in the library any more ({0})")]
    ModNotFound(String),

    #[error("that profile does not exist any more ({0})")]
    ProfileNotFound(String),

    #[error(
        "{needed} VPK files are enabled, but only {available} fit into the game's \
         addon folders. Disable some mods."
    )]
    TooManyMods { needed: usize, available: usize },

    #[error("{path} is in use. Close Deadlock and try again.")]
    FileLocked { path: PathBuf },

    #[error("the disk is full: there is no room left {place}. Make some room on it and try again.")]
    DiskFull { place: String },

    #[error("{} does not let DCMM {action} {path}. Look whether it is write-protected{}.", SYSTEM.0, SYSTEM.1)]
    Denied { action: &'static str, path: PathBuf },

    #[error("invalid data in {path}: {source}")]
    Json {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },

    #[error("{0} is another build than the one the server runs")]
    Mismatch(String),

    #[error("{0}")]
    Invalid(String),
}

/// Who refuses, and what else there can be the reason.
const SYSTEM: (&str, &str) = if cfg!(windows) {
    ("Windows", ", and whether Windows' protection against ransomware (\"Controlled folder access\") or a virus scanner keeps DCMM out")
} else {
    ("the system", "")
};

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    /// Stable machine-readable code so the UI can react to specific failures.
    pub fn code(&self) -> &'static str {
        match self {
            Error::Io { .. } => "io",
            Error::GameNotFound => "game_not_found",
            Error::InvalidGamePath(_) => "invalid_game_path",
            Error::GameInfo(_) => "gameinfo",
            Error::Vpk { .. } => "invalid_vpk",
            Error::Archive { .. } => "archive",
            Error::UnsupportedFile(_) => "unsupported_file",
            Error::NoVpkFound(_) => "no_vpk_found",
            Error::ModNotFound(_) => "mod_not_found",
            Error::ProfileNotFound(_) => "profile_not_found",
            Error::TooManyMods { .. } => "too_many_mods",
            Error::FileLocked { .. } => "file_locked",
            Error::DiskFull { .. } => "disk_full",
            Error::Denied { .. } => "denied",
            Error::Json { .. } => "bad_data",
            Error::Mismatch(_) => "mismatch",
            Error::Invalid(_) => "invalid",
        }
    }

    pub fn invalid(msg: impl Into<String>) -> Self {
        Error::Invalid(msg.into())
    }

    /// Builds an I/O error that remembers what we were doing and to which path.
    /// Sharing violations (the game holding a VPK open on Windows) are turned
    /// into [`Error::FileLocked`] so the UI can tell the user to close the game;
    /// a full disk and missing rights are said in plain words.
    pub fn io(action: &'static str, path: impl AsRef<Path>, source: std::io::Error) -> Self {
        let path = path.as_ref().to_path_buf();
        if is_lock_error(&source) {
            return Error::FileLocked { path };
        }
        if is_full(&source) {
            log::warn!("could not {action} {}: {source}", path.display());
            return Error::DiskFull { place: place_of(&path) };
        }
        if is_kept_out(action, &path, &source) {
            log::warn!("could not {action} {}: {source}", path.display());
            return Error::Denied { action, path };
        }
        Error::Io {
            action,
            path,
            source,
        }
    }
}

/// Which disk a file is on, in people's words: the drive's letter, or the folder
/// where there are none. The file's own name is often one that only DCMM knows.
fn place_of(path: &Path) -> String {
    use std::path::{Component, Prefix};
    let letter = match path.components().next() {
        Some(Component::Prefix(prefix)) => match prefix.kind() {
            Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => Some(char::from(letter).to_ascii_uppercase()),
            _ => None,
        },
        _ => None,
    };
    match letter {
        Some(letter) => format!("on drive {letter}:"),
        None => format!("in {}", path.parent().unwrap_or(path).display()),
    }
}

/// No room left on the disk, or in what an account may use of it.
pub(crate) fn is_full(err: &std::io::Error) -> bool {
    matches!(err.kind(), std::io::ErrorKind::StorageFull | std::io::ErrorKind::QuotaExceeded)
}

/// The system refuses. Windows' protection against ransomware does that with
/// "file not found" where something new is to be made, seen on a real Windows.
fn is_kept_out(action: &str, path: &Path, err: &std::io::Error) -> bool {
    use std::io::ErrorKind::{NotFound, PermissionDenied};
    let makes = matches!(action, "write" | "create" | "create folder");
    err.kind() == PermissionDenied || (makes && err.kind() == NotFound && path.parent().is_some_and(Path::is_dir))
}

/// `ERROR_SHARING_VIOLATION` (32) and `ERROR_LOCK_VIOLATION` (33) on Windows,
/// `ETXTBSY` on Unix.
fn is_lock_error(err: &std::io::Error) -> bool {
    match err.raw_os_error() {
        #[cfg(windows)]
        Some(32) | Some(33) => true,
        #[cfg(unix)]
        Some(26) => true,
        _ => false,
    }
}

/// Small extension trait: `fs::read(p).ctx("read", p)?`.
pub(crate) trait IoContext<T> {
    fn ctx(self, action: &'static str, path: impl AsRef<Path>) -> Result<T>;
}

impl<T> IoContext<T> for std::io::Result<T> {
    fn ctx(self, action: &'static str, path: impl AsRef<Path>) -> Result<T> {
        self.map_err(|e| Error::io(action, path, e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_disk_is_named_by_its_letter_or_by_the_folder() {
        let (path, place) = if cfg!(windows) { (r"\\?\d:\Mods\a\.index.json.1-2.tmp", "on drive D:") } else { ("/mods/a/.index.json.1-2.tmp", "in /mods/a") };
        let full = Error::io("write", path, std::io::ErrorKind::StorageFull.into());
        assert_eq!((full.code(), full.to_string()), ("disk_full", format!("the disk is full: there is no room left {place}. Make some room on it and try again.")));
        let denied = Error::io("write", path, std::io::ErrorKind::PermissionDenied.into());
        assert!(denied.code() == "denied" && denied.to_string().contains("does not let DCMM write") && denied.to_string().contains("write-protected"), "{denied}");
        // The folder is there, and what is to be made in it is "not found": something keeps DCMM out.
        let dir = tempfile::tempdir().unwrap();
        let not_found = |action, path: PathBuf| Error::io(action, path, std::io::ErrorKind::NotFound.into()).code();
        assert_eq!((not_found("create folder", dir.path().join("addons")), not_found("write", dir.path().join("a.json"))), ("denied", "denied"));
        assert_eq!((not_found("write", dir.path().join("gone/a.json")), not_found("read", dir.path().join("a.json"))), ("io", "io"));
        assert_eq!(Error::io("write", path, std::io::ErrorKind::UnexpectedEof.into()).code(), "io");
    }
}
