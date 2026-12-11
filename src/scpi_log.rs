//! The log of what is said to network instruments (the instrument layer writes it),
//! switched on in Settings or with `--scpi-log`.

use std::path::Path;

use ownoscope_instruments::link::log;

pub fn start(path: &Path) -> Result<(), String> {
    let header = format!(
        "OWNO Scope {} on {} {}, log of what was said to network instruments",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    log::start(path, &header)
}

/// Start the log the window keeps, unless one is being written already (the command
/// line's).
pub fn start_in_data_folder() -> Result<(), String> {
    if log::path().is_some() {
        return Ok(());
    }
    let folder = ownoscope_core::data_folder::get().ok_or("there is no data folder to keep the log in")?;
    start(&folder.join("scpi-log.txt"))
}
