//! Finding devices: the drivers known to the program, what they claim among the devices
//! found, and which of them a saved connection string means.
//!
//! A connection string names a device as the settings keep it: the driver's name
//! first, then how it is reached, then which one (`owon-vds:usb:<serial>`,
//! `scpi:tcp:192.168.1.5:5025`). A shorter string means any device it begins
//! (`owon-vds` is any VDS1022). Some devices cannot be told apart before they are
//! opened (every VDS1022 gives the same USB serial number): their candidates are not
//! `unique`, and the serial number in a saved string is checked against the identity
//! once one is open.
//!
//! An instrument reached by messages is named by its address (`scpi:tcp:host:5025`,
//! `scpi:vxi11:host:inst0`, a VISA name): nothing can be found there without asking,
//! so a search asks the one address wanted for `*IDN?` (`identify`), and the drivers
//! claim it by its answer.

use std::sync::Arc;
use std::time::Duration;

use crate::client::{self, Client};
use crate::clock::Clock;
use crate::driver::{Candidate, Driver, Env, Match, Opening, Port, Scan, ScpiFound};
use crate::scope::{Error, Result};
use crate::transport::{self, Address};

/// How long an instrument may take to say what it is.
const IDENTIFY: Duration = Duration::from_secs(3);

/// The drivers a search goes through.
pub struct Registry {
    drivers: Vec<&'static dyn Driver>,
}

impl Registry {
    /// Every driver of the program.
    pub fn standard() -> Registry {
        Registry::new(vec![
            &crate::owon_vds::device::OwonVdsDriver,
            &crate::owno_scpi::OwnoScpiDriver,
            &crate::sds1104xe::Sds1104xeDriver,
            &crate::mock_scpi::MockScpiDriver,
        ])
    }

    pub fn new(drivers: Vec<&'static dyn Driver>) -> Registry {
        Registry { drivers }
    }

    /// The drivers' names, which begin their connection strings.
    pub fn names(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.drivers.iter().map(|d| d.name())
    }

    /// What is plugged in now.
    pub fn search() -> Scan {
        Scan { usb: crate::usb::list(), ..Scan::default() }
    }

    /// Why no driver claims an instrument that answered: for the log and the status.
    pub fn unclaimed(&self, found: &ScpiFound) -> Option<String> {
        let scan = Scan { scpi: vec![found.clone()], ..Scan::default() };
        let id = &found.identity;
        self.candidates(&scan).is_empty().then(|| {
            format!(
                "{} is a {} {}, which is not supported yet: the program has no driver for it",
                found.address.connection(),
                id.maker,
                id.model
            )
        })
    }

    /// The devices among `found` that a driver claims, in the drivers' order.
    pub fn candidates(&self, found: &Scan) -> Vec<Candidate> {
        self.drivers.iter().flat_map(|d| d.scan(found)).collect()
    }

    /// Open a candidate with the driver that claimed it.
    pub fn open(&self, candidate: Candidate, env: Env) -> Result<Opening> {
        let driver = self
            .drivers
            .iter()
            .find(|d| d.name() == candidate.driver)
            .ok_or_else(|| Error::Unsupported(format!("no driver called {}", candidate.driver)))?;
        driver.open(candidate, env)
    }

    /// The device a driver waits for after `Opening::Reconnect`, if it is back.
    pub fn reappeared(&self, found: &Scan, back: &Match) -> Option<Candidate> {
        self.candidates(found).into_iter().find(|c| match &c.port {
            Port::Usb(d) => {
                d.vendor == back.vendor
                    && d.product == back.product
                    && (back.serial.is_none() || d.serial == back.serial)
            }
            _ => false,
        })
    }
}

/// The address in a connection string that names an instrument reached by messages
/// (`scpi:…` or a VISA resource name); `None` for any other.
pub fn address(wanted: &str) -> Option<Address> {
    let wanted = wanted.trim();
    let visa = wanted.contains("::") && wanted.to_ascii_uppercase().ends_with(['R', 'T']);
    match wanted.starts_with("scpi:") || visa {
        true => Address::parse(wanted, transport::SCPI_PORT).ok(),
        false => None,
    }
}

/// Ask the instrument at `address` what it is. A host whose transport is not known
/// (`scpi:lan:host`) is asked over each at once; the best that answered is taken.
pub fn identify(address: &Address, clock: Arc<dyn Clock>) -> std::result::Result<ScpiFound, String> {
    let choices = address.choices();
    if choices.len() == 1 {
        return identify_at(address, clock);
    }
    let asking: Vec<_> = choices
        .into_iter()
        .map(|a| {
            let clock = clock.clone();
            std::thread::spawn(move || identify_at(&a, clock))
        })
        .collect();
    let answers: Vec<_> = asking.into_iter().map(|t| t.join().unwrap_or_else(|_| Err("failed".into()))).collect();
    let (found, why): (Vec<_>, Vec<_>) = answers.into_iter().partition(|a| a.is_ok());
    let best = found.into_iter().flatten().min_by_key(|f| f.address.rank(Some(&f.identity)));
    let why: Vec<String> = why.into_iter().filter_map(|a| a.err()).collect();
    best.ok_or_else(|| lan_failure(address.host().unwrap_or_default(), &why))
}

/// Why no transport reached a host, in one sentence where all failed alike.
fn lan_failure(host: &str, why: &[String]) -> String {
    let all = |words: &[&str]| why.iter().all(|e| words.iter().any(|w| e.contains(w)));
    if all(&["no such host", "lookup"]) {
        format!("{host}: no such host on the network")
    } else if all(&["did not answer", "no answer", "timed out"]) {
        format!("{host} did not answer: wrong address, switched off, or a firewall in the way")
    } else if all(&["refused"]) {
        format!("{host} is there, but takes none of HiSLIP (4880), VXI-11 or a raw socket (5025, 5555): give its port")
    } else {
        format!("{host} did not answer over HiSLIP, VXI-11 or a raw socket ({})", why.join("; "))
    }
}

/// Ask a USBTMC instrument plugged in what it is, only if its interface is free:
/// nothing is taken from a driver of the system (another program may be using the
/// instrument through it), and nothing is reopened. For listing what is there.
pub fn identify_usbtmc(
    target: &crate::usbtmc::Target,
    clock: Arc<dyn Clock>,
) -> std::result::Result<ScpiFound, String> {
    let bus = crate::usb::tmc::open_if_free(target)?;
    let link = crate::usbtmc::UsbtmcLink::new(bus, clock.clone(), target.connection());
    let identity = Client::new(client::once(Box::new(link)), clock, IDENTIFY)
        .and_then(|mut c| c.identify())
        .map_err(|e| format!("{}: {e}", target.connection()))?;
    Ok(ScpiFound { address: Address::Usbtmc(target.clone()), identity })
}

/// Ask the instrument at this one address what it is.
fn identify_at(address: &Address, clock: Arc<dyn Clock>) -> std::result::Result<ScpiFound, String> {
    let link = address.open(clock.clone())?;
    let identity = Client::new(client::once(link), clock, IDENTIFY)
        .and_then(|mut c| c.identify())
        .map_err(|e| format!("{}: {e}", address.connection()))?;
    Ok(ScpiFound { address: address.clone(), identity })
}

/// Whether a candidate is the device a connection string asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fit {
    No,
    Yes,
    /// If, once open, its serial number is this.
    Serial(String),
}

/// How a candidate's connection string fits the one wanted.
pub fn fit(wanted_text: &str, candidate: &Candidate) -> Fit {
    // An address as the user typed it, or as a VISA name, is the same instrument.
    let wanted = address(wanted_text).map(|a| a.connection());
    let wanted = wanted.as_deref().unwrap_or(wanted_text);
    let have = candidate.connection.as_str();
    // The same, or what is wanted is a part of it ("any VDS1022").
    if have == wanted || have.strip_prefix(wanted).is_some_and(|rest| rest.starts_with(':')) {
        return Fit::Yes;
    }
    // A host whose transport was left open: any way it was reached.
    if let Some(Address::Lan { host }) = address(wanted_text)
        && address(have).as_ref().and_then(Address::host) == Some(host.as_str())
    {
        return Fit::Yes;
    }
    // The candidate does not say which device it is; the rest is its serial number.
    match wanted.strip_prefix(have).and_then(|rest| rest.strip_prefix(':')) {
        Some(serial) if !candidate.unique && !serial.is_empty() => Fit::Serial(serial.to_string()),
        _ => Fit::No,
    }
}

/// The connection string of a device once open, with its serial number where the
/// candidate's own string could not name it.
pub fn named(candidate: &Candidate, serial: &str) -> String {
    match candidate.unique || serial.is_empty() {
        true => candidate.connection.clone(),
        false => format!("{}:{serial}", candidate.connection),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::driver::UsbDevice;

    /// Claims 1:2, which goes away when opened and comes back as 1:3.
    struct Twice;

    impl Driver for Twice {
        fn name(&self) -> &'static str {
            "twice"
        }

        fn scan(&self, found: &Scan) -> Vec<Candidate> {
            let ours = found.usb.iter().filter(|d| d.vendor == 1 && (d.product == 2 || d.product == 3));
            ours.map(|d| Candidate {
                driver: "twice",
                connection: format!("twice:usb:{}", d.product),
                unique: true,
                label: "Twice".into(),
                port: Port::Usb(Box::new(d.clone())),
            })
            .collect()
        }

        fn open(&self, candidate: Candidate, _: Env) -> Result<Opening> {
            match candidate.port {
                Port::Usb(d) if d.product == 2 => Ok(Opening::Reconnect(
                    Match { vendor: 1, product: 3, serial: None },
                    std::time::Duration::from_secs(5),
                )),
                _ => Err(Error::Failed("opened again".into())),
            }
        }
    }

    fn usb(vendor: u16, product: u16) -> UsbDevice {
        UsbDevice { vendor, product, serial: None, found: None }
    }

    fn env() -> Env {
        Env {
            log: Box::new(|_| {}),
            store: Box::new(crate::driver::MemoryStore::default()),
            clock: std::sync::Arc::new(crate::clock::System),
        }
    }

    #[test]
    fn drivers_claim_theirs_and_reconnect() {
        let registry = Registry::new(vec![&Twice, &crate::owon_vds::device::OwonVdsDriver]);
        let found = Scan { usb: vec![usb(9, 9), usb(1, 2), usb(0x5345, 0x1234)], ..Scan::default() };
        let all = registry.candidates(&found);
        let names: Vec<&str> = all.iter().map(|c| c.connection.as_str()).collect();
        assert_eq!(names, ["twice:usb:2", "owon-vds:usb"]);
        let Ok(Opening::Reconnect(back, _)) = registry.open(all[0].clone(), env()) else { panic!() };
        assert!(registry.reappeared(&found, &back).is_none());
        let later = Scan { usb: vec![usb(1, 3)], ..Scan::default() };
        let again = registry.reappeared(&later, &back).unwrap();
        assert_eq!(again.connection, "twice:usb:3");
        assert!(registry.open(again, env()).is_err());
        let stray = Candidate { driver: "none", ..all[0].clone() };
        assert!(registry.open(stray, env()).is_err());
    }

    #[test]
    fn connection_strings_fit() {
        let vds = Candidate {
            driver: "owon-vds",
            connection: "owon-vds:usb".into(),
            unique: false,
            label: String::new(),
            port: Port::Virtual,
        };
        assert_eq!(fit("owon-vds:usb", &vds), Fit::Yes);
        assert_eq!(fit("owon-vds", &vds), Fit::Yes);
        assert_eq!(fit("owon-vds:usb:ABC123", &vds), Fit::Serial("ABC123".into()));
        assert_eq!(fit("owon-vdsx", &vds), Fit::No);
        assert_eq!(fit("owon", &vds), Fit::No);
        assert_eq!(fit("owon-vds:usb:", &vds), Fit::No);
        assert_eq!(named(&vds, "ABC123"), "owon-vds:usb:ABC123");
        let tcp = Candidate { connection: "scpi:tcp:host:5025".into(), unique: true, ..vds };
        assert_eq!(fit("scpi:tcp:host:5025", &tcp), Fit::Yes);
        assert_eq!(fit("scpi:tcp:host:5025:x", &tcp), Fit::No);
        assert_eq!(fit("scpi:tcp:host:50", &tcp), Fit::No);
        assert_eq!(named(&tcp, "X"), "scpi:tcp:host:5025");
        // The same address written another way.
        assert_eq!(fit("scpi:host", &tcp), Fit::Yes);
        assert_eq!(fit("TCPIP0::host::5025::SOCKET", &tcp), Fit::Yes);
        // A host whose transport was left open fits any way to it.
        assert_eq!(fit("scpi:lan:host", &tcp), Fit::Yes);
        assert_eq!(fit("scpi:lan:other", &tcp), Fit::No);
        let vxi = Candidate { connection: "scpi:vxi11:host:inst0".into(), ..tcp.clone() };
        assert_eq!(fit("scpi:lan:host", &vxi), Fit::Yes);
        let said = lan_failure("h", &["h:4880 refused the connection".into(), "connection refused".into()]);
        assert!(said.contains("give its port"), "{said}");
        let said = lan_failure("h", &["h:4880 did not answer within 3 s".into(), "no answer in time".into()]);
        assert!(said.starts_with("h did not answer: wrong"), "{said}");
        assert!(lan_failure("h", &["x".into(), "refused".into()]).contains("(x; refused)"));
        assert_eq!(address("owon-vds:usb"), None);
        assert_eq!(address("mock:0"), None);
        assert!(address("TCPIP0::host::inst0::INSTR").is_some());
    }
}
