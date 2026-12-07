//! The user's data folder (calibration, firmware), which the front end names once at
//! the start: the window's toolkit knows where it is on each system, and the core
//! keeps to the same place so that users' files stay where they are.

use std::path::PathBuf;
use std::sync::OnceLock;

static FOLDER: OnceLock<Option<PathBuf>> = OnceLock::new();

/// Name the folder; only the first call counts. Every front end calls it before it
/// starts the core.
pub fn set(folder: Option<PathBuf>) {
    let _ = FOLDER.set(folder);
}

/// The folder, if one was named.
pub fn get() -> Option<PathBuf> {
    FOLDER.get().cloned().flatten()
}
