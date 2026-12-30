//! Boards, pins, folders and lines: the data behind recolo.
//!
//! Every board is a folder with a `board.json` and an `assets/` folder for
//! pictures, under one data folder that the app, the `recolo` command and the MCP
//! server all share:
//!
//! ```text
//! <data>/boards/<board-id>/board.json
//! <data>/boards/<board-id>/assets/<picture>
//! <data>/config.json            (which board is the default)
//! ```
//!
//! `<data>` is `$RECOLO_DIR` if set, else the system's data folder +
//! `recolo` (Linux: `~/.local/share/recolo`; an old `pinboard` folder is moved there once). Every change goes through
//! [`Store::update`], which takes a file lock, so the app, the CLI and Claude
//! can all write at the same time without losing each other's changes.

mod bundle;
mod model;
pub mod ops;
mod remind;
mod store;
pub mod widget;

pub use bundle::{bundle_name, is_bundle, Exported, BUNDLE_EXT};
pub use model::*;
pub use remind::{wall_time, Remind, Repeat};
pub use store::*;

use std::fmt;

/// Something went wrong; the message is meant for people.
#[derive(Debug, Clone, PartialEq)]
pub struct Error(pub String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error(e.to_string())
    }
}

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error(format!("board file: {e}"))
    }
}

pub type Result<T> = std::result::Result<T, Error>;

pub(crate) fn err<T>(msg: impl Into<String>) -> Result<T> {
    Err(Error(msg.into()))
}

/// Milliseconds since 1970.
pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// A setting from the environment: `RECOLO_<name>`, else the old `PINBOARD_<name>` (the app was
/// called Pinboard before; old setups keep working). Empty values count as unset.
pub fn env(name: &str) -> Option<String> {
    env_os(name).map(|v| v.to_string_lossy().into_owned())
}

/// Like `env`, for paths.
pub fn env_os(name: &str) -> Option<std::ffi::OsString> {
    std::env::var_os(format!("RECOLO_{name}")).filter(|v| !v.is_empty()).or_else(|| std::env::var_os(format!("PINBOARD_{name}")).filter(|v| !v.is_empty()))
}
