//! The devices the program opens: the scopes the registry finds through their drivers
//! (`ownoscope_instruments::registry`), and the two made in the program, the demo
//! signal and the sound input, which the session opens itself. Opening a scope goes
//! through its driver, with the firmware it asks for (`firmware.rs`) and its own files
//! kept beside the settings.

use std::path::Path;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use ownoscope_instruments::clock::Clock;
use ownoscope_instruments::driver::{Candidate, DeviceStore, Env, FolderStore, Match, Opening, Request, Scan};
use ownoscope_instruments::registry::{self, Registry};
use ownoscope_instruments::scope::{self, Scope};

use crate::{calibration, firmware};

/// A scope found, as the source picker lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub connection: String,
    pub label: String,
    /// Whether the connection string names this one device (`Candidate::unique`).
    pub unique: bool,
}

impl From<&Candidate> for Found {
    fn from(c: &Candidate) -> Found {
        Found { connection: c.connection.clone(), label: c.label.clone(), unique: c.unique }
    }
}

/// Every driver of the program.
pub fn registry() -> &'static Registry {
    static REGISTRY: OnceLock<Registry> = OnceLock::new();
    REGISTRY.get_or_init(Registry::standard)
}

/// The scopes plugged in now.
pub fn scopes() -> Vec<Candidate> {
    registry().candidates(&Registry::search())
}

/// What is plugged in now and, where `want` is the address of an instrument reached by
/// messages (`scpi:tcp:host:5025`), what it says it is; with why it cannot be used if
/// it did not answer or no driver claims it.
pub fn search(want: Option<&str>, clock: Arc<dyn Clock>) -> (Scan, Option<String>) {
    let mut found = Registry::search();
    let Some(address) = want.and_then(registry::address) else { return (found, None) };
    match registry::identify(&address, clock) {
        Ok(instrument) => {
            let trouble = registry().unclaimed(&instrument);
            found.scpi.push(instrument);
            (found, trouble)
        }
        Err(e) => (found, Some(e)),
    }
}

/// What opening came to.
pub enum Got {
    Ready(Box<dyn Scope>),
    /// The firmware asked for has not been downloaded: the scope is let go of, and
    /// opened again once it is there.
    NeedFirmware(Request),
    /// The device goes away and comes back as this, within the time given.
    Reconnect(Match, Duration),
}

/// What a driver is given: the log, the device's files and the clock.
pub fn env(log: impl FnMut(String) + Send + 'static, clock: Arc<dyn Clock>) -> Env {
    Env { log: Box::new(log), store: store(), clock }
}

/// Open a scope through its driver, uploading the firmware it asks for if the file is
/// at hand: the user's own (`override_file`) or the one downloaded before.
pub fn open(candidate: Candidate, env: Env, override_file: Option<&Path>) -> Result<Got, String> {
    let mut opened = registry().open(candidate, env).map_err(text)?;
    // A driver may ask for more than one file in turn.
    loop {
        opened = match opened {
            Opening::Ready(scope) => return Ok(Got::Ready(scope)),
            Opening::Reconnect(back, within) => return Ok(Got::Reconnect(back, within)),
            Opening::NeedsFirmware(request, resume) => match firmware::load(&request, override_file)? {
                Some(data) => resume(data).map_err(text)?,
                None => return Ok(Got::NeedFirmware(request)),
            },
        }
    }
}

/// A device's error as the log and the status show it.
pub fn text(e: scope::Error) -> String {
    e.to_string()
}

/// Where a scope's own files are kept: beside the settings, under the names they have
/// always had.
fn store() -> Box<dyn DeviceStore> {
    match calibration::folder() {
        Some(folder) => Box::new(FolderStore { folder }),
        None => Box::new(NoFolder),
    }
}

/// Where there is no folder for the user's files: nothing is kept.
struct NoFolder;

impl DeviceStore for NoFolder {
    fn read(&self, _: &str) -> scope::Result<Option<Vec<u8>>> {
        Ok(None)
    }

    fn write(&mut self, _: &str, _: &[u8]) -> scope::Result<()> {
        Err(scope::Error::Failed("no folder to keep the calibration in".into()))
    }

    fn remove(&mut self, _: &str) -> scope::Result<()> {
        Ok(())
    }
}
