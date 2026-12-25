//! Error type returned to the UI by every command.

use serde::Serialize;

/// `{ code, message }` as seen by the frontend. `code` is stable and
/// machine-readable (`game_not_found`, `network`, ...); `message` is shown to
/// the user as-is.
#[derive(Debug, Clone, Serialize)]
pub struct CmdError {
    pub code: String,
    pub message: String,
}

pub type CmdResult<T> = Result<T, CmdError>;

impl CmdError {
    /// Every error that reaches the UI is also written to the log file.
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        let error = CmdError {
            code: code.to_string(),
            message: message.into(),
        };
        // What somebody stopped themselves is no fault.
        let level = if code == "cancelled" { log::Level::Info } else { log::Level::Warn };
        log::log!(level, "command error [{}]: {}", error.code, error.message);
        error
    }

    pub fn invalid(message: impl Into<String>) -> Self {
        Self::new("invalid", message)
    }

    pub fn internal(message: impl std::fmt::Display) -> Self {
        Self::new("internal", format!("Unexpected internal error: {message}"))
    }
}

impl std::fmt::Display for CmdError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl From<dcmm_core::Error> for CmdError {
    fn from(e: dcmm_core::Error) -> Self {
        CmdError::new(e.code(), e.to_string())
    }
}

impl From<tauri::Error> for CmdError {
    fn from(e: tauri::Error) -> Self {
        CmdError::internal(e)
    }
}
