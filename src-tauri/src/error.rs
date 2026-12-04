//! Error type shared by every Tauri command: the page receives the message as a rejected promise,
//! matching what ipcRenderer.invoke rejected with in the Electron shell.

use std::fmt::Display;

pub type CmdResult<T> = Result<T, String>;

/// Converts any displayable error into the command error type (`.map_err(cmd_err)`).
pub fn cmd_err(error: impl Display) -> String {
    error.to_string()
}
