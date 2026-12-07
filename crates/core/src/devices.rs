//! The devices the program opens: the scopes the registry finds through their drivers
//! (`ownoscope_instruments::registry`), and the two made in the program, the demo
//! signal and the sound input, which the session opens itself. Opening a scope goes
//! through its driver, with the firmware it asks for (`firmware.rs`) and its own files
//! kept beside the settings.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use ownoscope_instruments::clock::Clock;
use ownoscope_instruments::driver::{
    Candidate, DeviceStore, Env, FolderStore, Match, Opening, Request, Scan, ScpiFound,
};
use ownoscope_instruments::lan;
use ownoscope_instruments::registry::{self, Registry};
use ownoscope_instruments::scope::{self, Scope};
use ownoscope_instruments::transport::Address;
use ownoscope_instruments::usbtmc;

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

/// An instrument found on the LAN or plugged in by USBTMC, as the source picker lists
/// it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Instrument {
    pub connection: String,
    /// Maker and model where known, how it was found.
    pub label: String,
    /// Whether a driver of the program takes it. Not known for one that did not say
    /// what it is: it is asked when chosen.
    pub claimed: Option<bool>,
}

/// Look for instruments on the LAN (mDNS, the VXI-11 broadcast, LXI pages): this
/// takes some seconds. Those a driver takes come first.
pub fn search_lan() -> Vec<Instrument> {
    on_lan(lan::search(&lan::Options::lan(lan::SEARCH)))
}

/// Whether a driver of the program takes the instrument that answered so.
fn claimed(found: &ScpiFound) -> bool {
    let scan = Scan { scpi: vec![found.clone()], ..Scan::default() };
    !registry().candidates(&scan).is_empty()
}

/// What the source picker lists of the USBTMC instruments plugged in: by what they
/// answered to `*IDN?` where they were asked (`asked`, by connection string), else by
/// the name in their USB descriptor. Those a driver takes come first.
pub fn on_usb(found: &[usbtmc::Found], asked: &HashMap<String, ScpiFound>) -> Vec<Instrument> {
    let mut all: Vec<Instrument> = found
        .iter()
        .map(|f| {
            let connection = f.target.connection();
            let answer = asked.get(&connection);
            let what = match (answer, &f.name) {
                (Some(a), _) => format!("{} {}", a.identity.maker, a.identity.model),
                (None, Some(name)) => name.clone(),
                (None, None) => format!("{:04x}:{:04x}", f.target.vendor, f.target.product),
            };
            let kind = if f.usb488 { "USB488" } else { "USBTMC" };
            Instrument { connection, label: format!("{what} ({kind})"), claimed: answer.map(claimed) }
        })
        .collect();
    all.sort_by_key(|f| f.claimed != Some(true));
    all
}

/// The USBTMC instruments plugged in, each asked `*IDN?` once (`asked` keeps the
/// answers) unless it is in `leave` (the one open or being opened) or its interface
/// is held by a driver of the system or another program.
pub fn search_usb(
    asked: &mut HashMap<String, Option<ScpiFound>>,
    leave: &[String],
    clock: Arc<dyn Clock>,
) -> Vec<Instrument> {
    let found = ownoscope_instruments::usb::tmc::list();
    for f in &found {
        let connection = f.target.connection();
        if asked.contains_key(&connection)
            || leave.iter().any(|l| registry::address(l).is_some_and(|a| a.connection() == connection))
        {
            continue;
        }
        asked.insert(connection, registry::identify_usbtmc(&f.target, clock.clone()).ok());
    }
    // Asked again once plugged in again.
    asked.retain(|c, _| found.iter().any(|f| f.target.connection() == *c));
    let answers = asked.iter().filter_map(|(c, a)| Some((c.clone(), a.clone()?))).collect();
    on_usb(&found, &answers)
}

/// What the source picker lists of the instruments found.
pub fn on_lan(found: Vec<lan::Found>) -> Vec<Instrument> {
    let mut all: Vec<Instrument> = found
        .into_iter()
        .map(|f| {
            let claimed =
                f.identity.as_ref().map(|id| claimed(&ScpiFound { address: f.address.clone(), identity: id.clone() }));
            let what = match (&f.identity, &f.name) {
                (Some(id), _) => format!("{} {}", id.maker, id.model),
                (None, Some(name)) => name.clone(),
                (None, None) => f.host.to_string(),
            };
            Instrument { connection: f.address.connection(), label: format!("{what} ({})", f.how.label()), claimed }
        })
        .collect();
    all.sort_by_key(|f| f.claimed != Some(true));
    all
}

/// The connection string for what was typed into the source picker: a connection
/// string or VISA name as it is, `host:port` a raw socket, a serial line by its name,
/// and a host alone with its transport left open (`scpi:lan:host`: HiSLIP, VXI-11 and
/// the raw socket are tried). Empty is any scope.
pub fn typed(text: &str) -> Result<String, String> {
    let text = text.trim();
    let lower = text.to_ascii_lowercase();
    if text.is_empty() {
        return Ok("scope".into());
    }
    if ["auto", "scope", "demo", "sound"].contains(&lower.as_str()) {
        return Ok(lower);
    }
    if registry().names().any(|n| lower == n || lower.starts_with(&format!("{n}:"))) {
        return Ok(text.into());
    }
    if let Some(address) = registry::address(text) {
        return Ok(address.connection());
    }
    if text.starts_with("scpi:") {
        return Address::parse(text, 0).map(|a| a.connection());
    }
    // Parsed without a port, a host alone has port 0.
    match Address::parse(text, 0)? {
        Address::Tcp { host, port: 0 } => Ok(Address::Lan { host }.connection()),
        other => Ok(other.connection()),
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

#[cfg(test)]
mod tests {
    use super::*;
    use ownoscope_instruments::scope::Identity;

    #[test]
    fn what_is_typed_becomes_a_connection_string() {
        let t = |text: &str| typed(text).unwrap();
        assert_eq!(t(""), "scope");
        assert_eq!(t(" Demo "), "demo");
        assert_eq!(t("owon-vds:usb:ABC"), "owon-vds:usb:ABC");
        // A host alone: its transport is tried.
        assert_eq!(t("192.168.1.5"), "scpi:lan:192.168.1.5");
        assert_eq!(t("scope.lan"), "scpi:lan:scope.lan");
        assert_eq!(t("fe80::1"), "scpi:lan:[fe80::1]");
        // With a port, a raw socket.
        assert_eq!(t("192.168.1.5:5555"), "scpi:tcp:192.168.1.5:5555");
        assert_eq!(t("scpi:tcp:host"), "scpi:tcp:host:5025");
        assert_eq!(t("scpi:vxi11:host"), "scpi:vxi11:host:inst0");
        assert_eq!(t("TCPIP0::10.0.0.7::hislip0::INSTR"), "scpi:hislip:10.0.0.7:hislip0");
        assert_eq!(t("/dev/ttyUSB0"), "scpi:serial:/dev/ttyUSB0:9600");
        assert!(typed("host:port").is_err());
        assert!(typed("scpi:lan:host:5025").is_err());
    }

    #[test]
    fn usbtmc_instruments_are_listed_by_their_answer_or_their_descriptor() {
        let id = |maker: &str, model: &str| Identity {
            maker: maker.into(),
            model: model.into(),
            serial: "1".into(),
            hardware: String::new(),
            firmware: String::new(),
        };
        let at = |product: u16, serial: Option<&str>, name: Option<&str>, usb488: bool| usbtmc::Found {
            target: usbtmc::Target { vendor: 0x1ab1, product, serial: serial.map(str::to_string), interface: None },
            name: name.map(str::to_string),
            usb488,
        };
        let found = vec![
            at(0x04ce, Some("DS1"), Some("Rigol DS1054Z"), true),
            at(0x0001, Some("M1"), None, true),
            at(0x0002, None, None, false),
            at(0x0003, Some("K1"), Some("Keysight"), true),
        ];
        let answer = |f: &usbtmc::Found, id: Identity| {
            (f.target.connection(), ScpiFound { address: Address::Usbtmc(f.target.clone()), identity: id })
        };
        let asked = HashMap::from([
            answer(&found[1], id(ownoscope_instruments::mock_scpi::MAKER, ownoscope_instruments::mock_scpi::MODEL)),
            answer(&found[3], id("Keysight", "DSOX1204G")),
        ]);
        let listed = on_usb(&found, &asked);
        let rows: Vec<(&str, &str, Option<bool>)> =
            listed.iter().map(|f| (f.connection.as_str(), f.label.as_str(), f.claimed)).collect();
        // The one a driver takes first, then in the order found.
        assert_eq!(rows[0].0, "scpi:usbtmc:1ab1:0001:M1");
        assert_eq!(rows[0].2, Some(true));
        assert_eq!(rows[1], ("scpi:usbtmc:1ab1:04ce:DS1", "Rigol DS1054Z (USB488)", None));
        assert_eq!(rows[2], ("scpi:usbtmc:1ab1:0002", "1ab1:0002 (USBTMC)", None));
        assert_eq!(rows[3], ("scpi:usbtmc:1ab1:0003:K1", "Keysight DSOX1204G (USB488)", Some(false)));
    }

    #[test]
    fn instruments_on_the_lan_are_listed_those_with_a_driver_first() {
        let id = |maker: &str, model: &str| Identity {
            maker: maker.into(),
            model: model.into(),
            serial: "1".into(),
            firmware: String::new(),
            hardware: String::new(),
        };
        let at = |host: &str| Address::Tcp { host: host.into(), port: 5025 };
        let found = vec![
            lan::Found {
                address: at("10.0.0.2"),
                host: "10.0.0.2".parse().unwrap(),
                name: None,
                identity: Some(id("Keysight", "34465A")),
                how: lan::How::Mdns,
            },
            lan::Found {
                address: at("10.0.0.3"),
                host: "10.0.0.3".parse().unwrap(),
                name: Some("bench".into()),
                identity: None,
                how: lan::How::Broadcast,
            },
            lan::Found {
                address: at("10.0.0.4"),
                host: "10.0.0.4".parse().unwrap(),
                name: None,
                identity: Some(id(ownoscope_instruments::mock_scpi::MAKER, ownoscope_instruments::mock_scpi::MODEL)),
                how: lan::How::LxiPage,
            },
        ];
        let listed = on_lan(found);
        let rows: Vec<(&str, &str, Option<bool>)> =
            listed.iter().map(|f| (f.connection.as_str(), f.label.as_str(), f.claimed)).collect();
        assert_eq!(rows[0].0, "scpi:tcp:10.0.0.4:5025");
        assert_eq!(rows[0].2, Some(true));
        assert_eq!(rows[1], ("scpi:tcp:10.0.0.2:5025", "Keysight 34465A (mDNS)", Some(false)));
        assert_eq!(rows[2], ("scpi:tcp:10.0.0.3:5025", "bench (VXI-11 broadcast)", None));
    }
}
