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
    /// into [`Error::FileLocked`] so the UI can tell the user to close the game.
    pub fn io(action: &'static str, path: impl AsRef<Path>, source: std::io::Error) -> Self {
        let path = path.as_ref().to_path_buf();
        if is_lock_error(&source) {
            return Error::FileLocked { path };
        }
        Error::Io {
            action,
            path,
            source,
        }
    }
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
