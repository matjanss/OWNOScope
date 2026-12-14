//! How a scope is found and started. Each family of scopes has a `Driver`; the
//! registry (`registry.rs`) shows it what is plugged in or reachable (`Scan`), takes the
//! `Candidate`s it claims and opens one. Opening can take more than one step: firmware
//! to upload, or a device that comes back under another USB id (`Opening`).

use crate::lock::Locked;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::clock::Clock;
use crate::scope::{Error, Result, Scope};
use crate::usb;

/// A family of scopes, registered statically.
pub trait Driver: Sync {
    /// Its name, the first part of its connection strings: "owon-vds".
    fn name(&self) -> &'static str;
    /// The devices among `found` that it can open.
    fn scan(&self, found: &Scan) -> Vec<Candidate>;
    fn open(&self, candidate: Candidate, env: Env) -> Result<Opening>;
}

/// What a search found.
#[derive(Clone, Debug, Default)]
pub struct Scan {
    pub usb: Vec<UsbDevice>,
    /// Instruments reached by messages (SCPI over the LAN, USBTMC, a serial line) that
    /// answered `*IDN?`: drivers claim them by what they answered.
    pub scpi: Vec<ScpiFound>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ScpiFound {
    pub address: crate::transport::Address,
    pub identity: crate::scope::Identity,
}

#[derive(Clone, Debug)]
pub struct UsbDevice {
    pub vendor: u16,
    pub product: u16,
    pub serial: Option<String>,
    /// How to open it; `None` in tests.
    pub found: Option<usb::Found>,
}

/// A device a driver can open.
#[derive(Clone, Debug)]
pub struct Candidate {
    /// The name of the driver that claimed it.
    pub driver: &'static str,
    /// What the settings keep to find it again: `owon-vds:usb:<serial>`,
    /// `scpi:tcp:192.168.1.5:5025`, `mock:0`.
    pub connection: String,
    /// Whether `connection` names this one device. False where devices of the kind
    /// cannot be told apart before they are opened (`registry::fit`).
    pub unique: bool,
    /// What the user is shown.
    pub label: String,
    pub port: Port,
}

#[derive(Clone, Debug)]
pub enum Port {
    /// Boxed: on Windows the device's description is large.
    Usb(Box<UsbDevice>),
    /// A network address or a serial port's name.
    Address(String),
    /// Made in the program: demo, sound input, the mock scope.
    Virtual,
}

/// What a driver is given to open a device with.
pub struct Env {
    /// Lines for the program's log.
    pub log: Box<dyn FnMut(String) + Send>,
    /// The device's own files, such as its calibration.
    pub store: Box<dyn DeviceStore>,
    pub clock: Arc<dyn Clock>,
}

/// Where opening a device has got to.
pub enum Opening {
    Ready(Box<dyn Scope>),
    /// The device needs firmware the program does not hold. The core gets the user's
    /// consent, fetches and checks it, keeps a copy, and goes on with `Resume`.
    NeedsFirmware(Request, Resume),
    /// The device goes away and comes back as `Match`, within the time given; the
    /// registry then opens what it finds again.
    Reconnect(Match, Duration),
}

impl std::fmt::Debug for Opening {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Opening::Ready(scope) => write!(f, "Ready({:?})", scope.identity()),
            Opening::NeedsFirmware(request, _) => write!(f, "NeedsFirmware({request:?})"),
            Opening::Reconnect(m, wait) => write!(f, "Reconnect({m:?}, {wait:?})"),
        }
    }
}

/// Firmware a device needs: which file, how to check it and where it is published.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub name: String,
    pub size: usize,
    /// Lower-case hexadecimal.
    pub sha256: String,
    pub url: String,
    /// One line for the user: why the device needs it.
    pub why: String,
}

impl Request {
    /// Whether `data` is the file asked for.
    pub fn verify(&self, data: &[u8]) -> std::result::Result<(), String> {
        use sha2::{Digest, Sha256};
        let hash: String = Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect();
        if data.len() == self.size && hash == self.sha256 {
            Ok(())
        } else {
            Err(format!("{} does not match the expected file ({} bytes, SHA-256 {hash})", self.name, data.len()))
        }
    }
}

/// Goes on opening with the firmware's bytes, checked against the `Request`.
pub type Resume = Box<dyn FnOnce(Vec<u8>) -> Result<Opening> + Send>;

/// What a device that reconnects comes back as.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Match {
    pub vendor: u16,
    pub product: u16,
    pub serial: Option<String>,
}

/// Files the core keeps for one device, under names the driver chooses (plain names,
/// no folders).
pub trait DeviceStore: Send {
    fn read(&self, name: &str) -> Result<Option<Vec<u8>>>;
    fn write(&mut self, name: &str, data: &[u8]) -> Result<()>;
    fn remove(&mut self, name: &str) -> Result<()>;
}

fn plain(name: &str) -> Result<&str> {
    match !name.is_empty() && !name.contains(['/', '\\']) && name != "." && name != ".." {
        true => Ok(name),
        false => Err(Error::Failed(format!("not a plain file name: {name:?}"))),
    }
}

/// A device store in a folder of the user's.
pub struct FolderStore {
    pub folder: PathBuf,
}

impl DeviceStore for FolderStore {
    fn read(&self, name: &str) -> Result<Option<Vec<u8>>> {
        match std::fs::read(self.folder.join(plain(name)?)) {
            Ok(data) => Ok(Some(data)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(Error::Failed(format!("could not read {name}: {e}"))),
        }
    }

    fn write(&mut self, name: &str, data: &[u8]) -> Result<()> {
        let file = self.folder.join(plain(name)?);
        std::fs::create_dir_all(&self.folder)
            .and_then(|_| std::fs::write(&file, data))
            .map_err(|e| Error::Failed(format!("could not write {}: {e}", file.display())))
    }

    fn remove(&mut self, name: &str) -> Result<()> {
        match std::fs::remove_file(self.folder.join(plain(name)?)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                Err(Error::Failed(format!("could not remove {name}: {e}")))
            }
            _ => Ok(()),
        }
    }
}

/// A device store in memory, for tests and devices that keep nothing. Clones share
/// their files.
#[derive(Clone, Default)]
pub struct MemoryStore {
    pub files: Arc<Mutex<HashMap<String, Vec<u8>>>>,
}

impl DeviceStore for MemoryStore {
    fn read(&self, name: &str) -> Result<Option<Vec<u8>>> {
        Ok(self.files.locked().get(plain(name)?).cloned())
    }

    fn write(&mut self, name: &str, data: &[u8]) -> Result<()> {
        self.files.locked().insert(plain(name)?.to_string(), data.to_vec());
        Ok(())
    }

    fn remove(&mut self, name: &str) -> Result<()> {
        self.files.locked().remove(plain(name)?);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_check_size_and_hash() {
        let r = Request {
            name: "x.bin".into(),
            size: 3,
            // SHA-256 of "abc".
            sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".into(),
            url: String::new(),
            why: String::new(),
        };
        assert!(r.verify(b"abc").is_ok());
        assert!(r.verify(b"abd").is_err());
        assert!(r.verify(b"abcd").is_err());
    }

    #[test]
    fn stores_keep_files_by_plain_names_only() {
        let folder = std::env::temp_dir().join(format!("ownoscope-store-{}", std::process::id()));
        let stores: [Box<dyn DeviceStore>; 2] =
            [Box::new(FolderStore { folder: folder.clone() }), Box::new(MemoryStore::default())];
        for mut store in stores {
            assert_eq!(store.read("calibration-X.json").unwrap(), None);
            store.write("calibration-X.json", b"{}").unwrap();
            assert_eq!(store.read("calibration-X.json").unwrap().as_deref(), Some(&b"{}"[..]));
            store.remove("calibration-X.json").unwrap();
            store.remove("calibration-X.json").unwrap();
            assert_eq!(store.read("calibration-X.json").unwrap(), None);
            for bad in ["", "..", "a/b", "a\\b"] {
                assert!(store.write(bad, b"").is_err(), "{bad:?}");
            }
        }
        let _ = std::fs::remove_dir_all(folder);
    }
}
