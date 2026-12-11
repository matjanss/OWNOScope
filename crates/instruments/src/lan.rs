//! Finding instruments on the LAN: mDNS (DNS-SD) for the services LXI instruments
//! announce (`_scpi-raw._tcp`, `_hislip._tcp`, `_lxi._tcp`), and the VXI-11 broadcast
//! (a port mapper call sent to every interface's broadcast address). Maker and model
//! come from the mDNS text record, the LXI identification page
//! (`http://<host>/lxi/identification`, which also lists the instrument's other
//! addresses) or, failing those, `*IDN?`.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::clock::{self, Clock};
use crate::link::MessageLink;
use crate::scope::Identity;
use crate::scpi::Scpi;
use crate::transport::{Address, SCPI_PORT};
use crate::vxi11::{self, rpc};

/// How long the search listens for answers.
pub const SEARCH: Duration = Duration::from_secs(3);
/// The services asked for over mDNS.
pub const SERVICES: [&str; 3] = ["_scpi-raw._tcp.local.", "_hislip._tcp.local.", "_lxi._tcp.local."];
/// How long the LXI page and `*IDN?` may take.
const PAGE: Duration = Duration::from_millis(1500);
/// The longest LXI page read.
const LONGEST_PAGE: usize = 256 << 10;

/// How an instrument was found.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum How {
    Mdns,
    Broadcast,
    /// Listed on its LXI identification page.
    LxiPage,
}

impl How {
    pub fn label(self) -> &'static str {
        match self {
            How::Mdns => "mDNS",
            How::Broadcast => "VXI-11 broadcast",
            How::LxiPage => "LXI page",
        }
    }
}

/// An instrument found, one entry for each way it can be reached.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub address: Address,
    pub host: IpAddr,
    /// The name it announces itself under (mDNS).
    pub name: Option<String>,
    pub identity: Option<Identity>,
    pub how: How,
}

/// Where to look.
#[derive(Clone, Debug)]
pub struct Options {
    pub wait: Duration,
    pub mdns: bool,
    /// Where the VXI-11 broadcast goes (port mapper addresses).
    pub broadcast: Vec<SocketAddr>,
    /// The port mapper's port on the instruments.
    pub portmap: u16,
    /// The LXI page's port, where mDNS does not give one.
    pub http: u16,
    /// Ask instruments with no name yet `*IDN?`.
    pub identify: bool,
}

impl Options {
    /// The whole LAN, as the program searches it.
    pub fn lan(wait: Duration) -> Options {
        Options { wait, mdns: true, broadcast: broadcast_addresses(), portmap: rpc::PORTMAP, http: 80, identify: true }
    }
}

/// The broadcast address of each IPv4 interface that has one, and the limited
/// broadcast, at the port mapper's port.
pub fn broadcast_addresses() -> Vec<SocketAddr> {
    let mut to = vec![SocketAddr::from((Ipv4Addr::BROADCAST, rpc::PORTMAP))];
    for interface in if_addrs::get_if_addrs().unwrap_or_default() {
        if let if_addrs::IfAddr::V4(v4) = &interface.addr
            && !v4.ip.is_loopback()
            && let Some(broadcast) = v4.broadcast
        {
            let a = SocketAddr::from((broadcast, rpc::PORTMAP));
            if !to.contains(&a) {
                to.push(a);
            }
        }
    }
    to
}

/// A service seen over mDNS.
#[derive(Clone, Debug, PartialEq)]
pub struct Sighting {
    /// `_scpi-raw._tcp.local.` and so on.
    pub service: String,
    pub instance: String,
    pub host: IpAddr,
    pub port: u16,
    /// From the text record (`Manufacturer`, `Model`, `SerialNumber`, `FirmwareVersion`).
    pub identity: Option<Identity>,
}

/// The identity the LXI text record keys give.
pub fn identity_from_text(get: impl Fn(&str) -> Option<String>) -> Option<Identity> {
    let maker = get("Manufacturer").filter(|m| !m.is_empty())?;
    Some(Identity {
        maker,
        model: get("Model").unwrap_or_default(),
        serial: get("SerialNumber").unwrap_or_default(),
        firmware: get("FirmwareVersion").unwrap_or_default(),
        hardware: String::new(),
    })
}

/// What a sighting can be reached by; `_lxi._tcp` gives a page, not an address.
pub fn address_of(s: &Sighting) -> Option<Address> {
    let host = s.host.to_string();
    if s.service.starts_with("_scpi-raw._tcp") {
        Some(Address::Tcp { host, port: s.port })
    } else if s.service.starts_with("_hislip._tcp") {
        Some(Address::Hislip { host, port: s.port, device: crate::hislip::DEVICE.into() })
    } else {
        None
    }
}

/// Browse the services for `wait`.
fn browse(wait: Duration) -> Vec<Sighting> {
    use mdns_sd::{ServiceDaemon, ServiceEvent};
    let Ok(daemon) = ServiceDaemon::new() else { return Vec::new() };
    let receivers: Vec<_> = SERVICES.iter().filter_map(|s| daemon.browse(s).ok()).collect();
    let end = Instant::now() + wait;
    let mut seen = Vec::new();
    while Instant::now() < end {
        let mut any = false;
        for r in &receivers {
            while let Ok(event) = r.try_recv() {
                any = true;
                let ServiceEvent::ServiceResolved(s) = event else { continue };
                // IPv4 first; an IPv6 link-local address needs its interface named, so
                // it is not taken.
                let mut hosts: Vec<IpAddr> = s.addresses.iter().map(|a| a.to_ip_addr()).collect();
                hosts.retain(|ip| match ip {
                    IpAddr::V4(_) => true,
                    IpAddr::V6(v6) => !v6.is_unicast_link_local(),
                });
                hosts.sort_by_key(|ip| ip.is_ipv6());
                let Some(host) = hosts.first().copied() else { continue };
                let text = |key: &str| s.txt_properties.get_property_val_str(key).map(str::to_string);
                let sighting = Sighting {
                    service: s.ty_domain.clone(),
                    instance: mdns_sd::instance_name_unescaped(&s.fullname),
                    host,
                    port: s.port,
                    identity: identity_from_text(text),
                };
                if !seen.contains(&sighting) {
                    seen.push(sighting);
                }
            }
        }
        if !any {
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    let _ = daemon.shutdown();
    seen
}

/// Values of the elements called `name` (with any namespace prefix) in an XML text.
pub fn xml_values(xml: &str, name: &str) -> Vec<String> {
    let mut values = Vec::new();
    let mut rest = xml;
    while let Some(open) = rest.find('<') {
        rest = &rest[open + 1..];
        let Some(close) = rest.find('>') else { break };
        let tag = &rest[..close];
        let tag_name = tag.split(|c: char| c.is_whitespace() || c == '/').next().unwrap_or("");
        let local = tag_name.rsplit(':').next().unwrap_or("");
        if local != name || tag.ends_with('/') {
            continue;
        }
        let body = &rest[close + 1..];
        let end = format!("</{tag_name}>");
        let Some(stop) = body.find(&end) else { break };
        values.push(unescape(body[..stop].trim()));
        rest = &body[stop..];
    }
    values
}

fn unescape(text: &str) -> String {
    text.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

/// What an LXI identification page says.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LxiPage {
    pub identity: Option<Identity>,
    /// The VISA resource names it lists.
    pub addresses: Vec<String>,
}

pub fn read_lxi_page(xml: &str) -> LxiPage {
    let first = |name: &str| xml_values(xml, name).into_iter().next();
    let identity = first("Manufacturer").filter(|m| !m.is_empty()).map(|maker| Identity {
        maker,
        model: first("Model").unwrap_or_default(),
        serial: first("SerialNumber").unwrap_or_default(),
        firmware: first("FirmwareRevision").unwrap_or_default(),
        hardware: String::new(),
    });
    LxiPage { identity, addresses: xml_values(xml, "InstrumentAddressString") }
}

/// Fetch the LXI identification page of `host`.
pub fn fetch_lxi_page(host: IpAddr, port: u16, timeout: Duration) -> Result<LxiPage, String> {
    let to = SocketAddr::from((host, port));
    let mut stream = TcpStream::connect_timeout(&to, timeout).map_err(|e| format!("{to}: {e}"))?;
    stream.set_read_timeout(Some(timeout)).map_err(|e| e.to_string())?;
    stream.set_write_timeout(Some(timeout)).map_err(|e| e.to_string())?;
    let name = if host.is_ipv6() { format!("[{host}]") } else { host.to_string() };
    // HTTP/1.0, so that the answer is neither chunked nor kept open.
    let request = format!("GET /lxi/identification HTTP/1.0\r\nHost: {name}\r\nAccept: text/xml\r\n\r\n");
    stream.write_all(request.as_bytes()).map_err(|e| e.to_string())?;
    let start = Instant::now();
    let mut answer = Vec::new();
    let mut chunk = [0u8; 8192];
    while start.elapsed() < timeout && answer.len() < LONGEST_PAGE {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => answer.extend_from_slice(&chunk[..n]),
            Err(e) => return Err(e.to_string()),
        }
    }
    let answer = String::from_utf8_lossy(&answer);
    let (head, body) = answer.split_once("\r\n\r\n").ok_or("not an HTTP answer")?;
    let status = head.split_whitespace().nth(1).unwrap_or("");
    if status != "200" {
        return Err(format!("HTTP {status}"));
    }
    Ok(read_lxi_page(body))
}

/// The same address with its host replaced by `host` (a page may name the instrument
/// by a name this computer does not resolve).
fn at_host(address: Address, host: IpAddr) -> Address {
    let host = host.to_string();
    match address {
        Address::Tcp { port, .. } => Address::Tcp { host, port },
        Address::Vxi11 { portmap, device, .. } => Address::Vxi11 { host, portmap, device },
        Address::Hislip { port, device, .. } => Address::Hislip { host, port, device },
        other => other,
    }
}

fn open(address: &Address, options: &Options, clock: Arc<dyn Clock>) -> Result<Box<dyn MessageLink>, String> {
    match address {
        Address::Vxi11 { host, device, .. } => {
            Ok(crate::link::log::wrap(Box::new(vxi11::Vxi11Link::open_at(host, options.portmap, device, clock)?)))
        }
        a => a.open(clock),
    }
}

/// Ask `*IDN?` over the first of `addresses` that answers.
fn ask_identity(addresses: &[Address], options: &Options) -> Option<Identity> {
    for address in addresses {
        let Ok(link) = open(address, options, clock::system()) else { continue };
        let mut scpi = Scpi::new(link, clock::system());
        scpi.timeout = PAGE;
        if let Ok(identity) = scpi.identify() {
            return Some(identity);
        }
    }
    None
}

/// Search the LAN.
pub fn search(options: &Options) -> Vec<Found> {
    let wait = options.wait;
    let mdns = options.mdns.then(|| std::thread::spawn(move || browse(wait)));
    let to = options.broadcast.clone();
    let broadcast = std::thread::spawn(move || {
        if to.is_empty() {
            return Vec::new();
        }
        rpc::broadcast_getport(&to, vxi11::CORE, vxi11::VERSION, wait).unwrap_or_default()
    });
    let sightings = mdns.and_then(|t| t.join().ok()).unwrap_or_default();
    let answered = broadcast.join().unwrap_or_default();
    gather(sightings, answered, options)
}

/// Put together what mDNS and the broadcast found, with the LXI pages and `*IDN?`.
pub fn gather(sightings: Vec<Sighting>, answered: Vec<(IpAddr, u16)>, options: &Options) -> Vec<Found> {
    let mut found: Vec<Found> = Vec::new();
    let mut add = |f: Found| {
        if !found.iter().any(|g| g.address == f.address) {
            found.push(f);
        }
    };
    // The page's port for each host; hosts that announced `_lxi._tcp` have one.
    let mut hosts: BTreeMap<IpAddr, u16> = BTreeMap::new();
    let mut names: BTreeMap<IpAddr, (String, Option<Identity>)> = BTreeMap::new();
    for s in &sightings {
        hosts.entry(s.host).or_insert(options.http);
        if s.service.starts_with("_lxi._tcp") {
            hosts.insert(s.host, s.port);
        }
        let name = names.entry(s.host).or_insert((s.instance.clone(), None));
        if name.1.is_none() {
            name.1 = s.identity.clone();
        }
        if let Some(address) = address_of(s) {
            add(Found { address, host: s.host, name: None, identity: None, how: How::Mdns });
        }
    }
    for (host, _port) in answered {
        hosts.entry(host).or_insert(options.http);
        let address = Address::Vxi11 { host: host.to_string(), portmap: options.portmap, device: vxi11::DEVICE.into() };
        add(Found { address, host, name: None, identity: None, how: How::Broadcast });
    }

    // Every host's page at the same time.
    let pages: Vec<_> = hosts
        .iter()
        .map(|(&host, &port)| (host, std::thread::spawn(move || fetch_lxi_page(host, port, PAGE).ok())))
        .collect();
    for (host, page) in pages {
        let Some(page) = page.join().ok().flatten() else { continue };
        if let Some(identity) = page.identity {
            let name = names.entry(host).or_insert((String::new(), None));
            name.1.get_or_insert(identity);
        }
        for text in page.addresses {
            // Only resource names: a bare address (Rigol lists one under an interface
            // of its own) would pass for a raw socket on port 5025.
            if text.contains("::")
                && let Ok(address) = Address::parse(&text, SCPI_PORT)
            {
                let address = at_host(address, host);
                if matches!(address, Address::Tcp { .. } | Address::Vxi11 { .. } | Address::Hislip { .. }) {
                    add(Found { address, host, name: None, identity: None, how: How::LxiPage });
                }
            }
        }
    }

    // `*IDN?` for hosts with no name yet, all at the same time.
    if options.identify {
        let asked: Vec<_> = hosts
            .keys()
            .filter(|h| names.get(h).is_none_or(|n| n.1.is_none()))
            .map(|&host| {
                let mut addresses: Vec<Address> =
                    found.iter().filter(|f| f.host == host).map(|f| f.address.clone()).collect();
                addresses.sort_by_key(|a| a.rank(None));
                let options = options.clone();
                (host, std::thread::spawn(move || ask_identity(&addresses, &options)))
            })
            .collect();
        for (host, identity) in asked {
            if let Some(identity) = identity.join().ok().flatten() {
                names.entry(host).or_insert((String::new(), None)).1 = Some(identity);
            }
        }
    }

    for f in &mut found {
        if let Some((name, identity)) = names.get(&f.host) {
            f.name = Some(name.clone()).filter(|n| !n.is_empty());
            f.identity = identity.clone();
        }
    }
    found.sort_by_key(|f| (f.host, f.address.rank(f.identity.as_ref()), f.how));
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    const PAGE_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<LXIDevice xmlns="http://www.lxistandard.org/InstrumentIdentification/1.0">
  <Manufacturer>OWNO &amp; Co</Manufacturer>
  <Model>Test Scope 100</Model>
  <SerialNumber>SN42</SerialNumber>
  <FirmwareRevision>1.2.3</FirmwareRevision>
  <ManufacturerDescription>A scope for tests</ManufacturerDescription>
  <Interface InterfaceType="LXI" IPType="IPv4" InterfaceName="eth0">
    <InstrumentAddressString>TCPIP::scope.lan::INSTR</InstrumentAddressString>
    <InstrumentAddressString>TCPIP::scope.lan::hislip0::INSTR</InstrumentAddressString>
    <InstrumentAddressString>TCPIP::scope.lan::5025::SOCKET</InstrumentAddressString>
    <InstrumentAddressString>USB0::0x1234::0x5678::SN42::INSTR</InstrumentAddressString>
    <InstrumentAddressString>127.0.0.1</InstrumentAddressString>
    <Hostname/>
  </Interface>
</LXIDevice>"#;

    #[test]
    fn the_lxi_page_gives_maker_model_and_addresses() {
        let page = read_lxi_page(PAGE_XML);
        let id = page.identity.unwrap();
        assert_eq!((id.maker.as_str(), id.model.as_str(), id.serial.as_str()), ("OWNO & Co", "Test Scope 100", "SN42"));
        assert_eq!(id.firmware, "1.2.3");
        assert_eq!(page.addresses.len(), 5);
        assert_eq!(xml_values("<a:Model x='1'>M</a:Model><Model/>", "Model"), vec!["M"]);
        assert_eq!(read_lxi_page("<html>not it</html>"), LxiPage::default());
    }

    #[test]
    fn services_become_addresses() {
        let s = |service: &str| Sighting {
            service: service.into(),
            instance: "Scope".into(),
            host: [10, 0, 0, 7].into(),
            port: 5025,
            identity: None,
        };
        assert_eq!(address_of(&s("_scpi-raw._tcp.local.")), Some(Address::Tcp { host: "10.0.0.7".into(), port: 5025 }));
        let hislip = address_of(&s("_hislip._tcp.local.")).unwrap();
        assert_eq!(hislip.connection(), "scpi:hislip:10.0.0.7:5025:hislip0");
        assert_eq!(address_of(&s("_lxi._tcp.local.")), None);
        let text = |k: &str| match k {
            "Manufacturer" => Some("OWNO".to_string()),
            "Model" => Some("M1".to_string()),
            _ => None,
        };
        assert_eq!(identity_from_text(text).unwrap().model, "M1");
        assert_eq!(identity_from_text(|_| None), None);
    }

    /// An HTTP server on this computer giving `body` once for each request.
    fn web(body: &'static str, status: &'static str) -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let mut request = [0u8; 1024];
                let n = stream.read(&mut request).unwrap_or(0);
                assert!(String::from_utf8_lossy(&request[..n]).starts_with("GET /lxi/identification HTTP/1.0"));
                let answer = format!("HTTP/1.0 {status}\r\nContent-Type: text/xml\r\n\r\n{body}");
                let _ = stream.write_all(answer.as_bytes());
            }
        });
        port
    }

    #[test]
    fn the_page_is_fetched() {
        let port = web(PAGE_XML, "200 OK");
        let page = fetch_lxi_page([127, 0, 0, 1].into(), port, PAGE).unwrap();
        assert_eq!(page.identity.unwrap().model, "Test Scope 100");
        let port = web("", "404 Not Found");
        assert_eq!(fetch_lxi_page([127, 0, 0, 1].into(), port, PAGE).err().unwrap(), "HTTP 404");
    }

    fn quiet(portmap: u16, http: u16) -> Options {
        Options { wait: Duration::from_millis(300), mdns: false, broadcast: Vec::new(), portmap, http, identify: true }
    }

    #[test]
    fn a_broadcast_finds_an_instrument_that_says_who_it_is() {
        let server = vxi11::server::Server::start(
            |m: &[u8]| (m.starts_with(b"*IDN?")).then(|| b"OWNO,Bench VXI,7,1.0\n".to_vec()),
            1024,
        );
        let free = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let mut options = quiet(server.portmap, free);
        options.broadcast = vec![SocketAddr::from(([127, 0, 0, 1], server.portmap_udp))];
        let found = search(&options);
        assert_eq!(found.len(), 1, "{found:?}");
        // Its port mapper is where it was found.
        assert_eq!(found[0].address.connection(), format!("scpi:vxi11:127.0.0.1:{}:inst0", server.portmap));
        assert_eq!(found[0].how, How::Broadcast);
        assert_eq!(found[0].identity.as_ref().unwrap().model, "Bench VXI");
    }

    #[test]
    fn an_lxi_announcement_brings_the_page_and_its_addresses() {
        let http = web(PAGE_XML, "200 OK");
        let host: IpAddr = [127, 0, 0, 1].into();
        let seen = vec![
            Sighting {
                service: "_lxi._tcp.local.".into(),
                instance: "Test Scope 100 SN42".into(),
                host,
                port: http,
                identity: None,
            },
            Sighting {
                service: "_scpi-raw._tcp.local.".into(),
                instance: "x".into(),
                host,
                port: 5025,
                identity: None,
            },
        ];
        let found = gather(seen, Vec::new(), &quiet(1, 1));
        let names: Vec<String> =
            found.iter().map(|f| format!("{} {}", f.address.connection(), f.how.label())).collect();
        assert_eq!(
            names,
            [
                "scpi:hislip:127.0.0.1:hislip0 LXI page",
                "scpi:vxi11:127.0.0.1:inst0 LXI page",
                "scpi:tcp:127.0.0.1:5025 mDNS",
            ]
        );
        assert!(found.iter().all(|f| f.identity.as_ref().unwrap().maker == "OWNO & Co"));
        assert_eq!(found[0].name.as_deref(), Some("Test Scope 100 SN42"));
    }

    #[test]
    fn a_rigols_raw_socket_comes_first() {
        let page = "<LXIDevice><Manufacturer>RIGOL TECHNOLOGIES</Manufacturer><InstrumentAddressString>\
                    TCPIP::10.0.0.9::INSTR</InstrumentAddressString><InstrumentAddressString>\
                    TCPIP::10.0.0.9::5555::SOCKET</InstrumentAddressString></LXIDevice>";
        let seen = vec![Sighting {
            service: "_lxi._tcp.local.".into(),
            instance: "x".into(),
            host: [127, 0, 0, 1].into(),
            port: web(page, "200 OK"),
            identity: None,
        }];
        let found = gather(seen, Vec::new(), &quiet(1, 1));
        let names: Vec<String> = found.iter().map(|f| f.address.connection()).collect();
        assert_eq!(names, ["scpi:tcp:127.0.0.1:5555", "scpi:vxi11:127.0.0.1:inst0"]);
    }

    #[test]
    fn a_bare_address_on_the_page_is_no_socket() {
        let page = "<LXIDevice><Manufacturer>R</Manufacturer><InstrumentAddressString>127.0.0.1\
                    </InstrumentAddressString></LXIDevice>";
        let seen = vec![Sighting {
            service: "_lxi._tcp.local.".into(),
            instance: "x".into(),
            host: [127, 0, 0, 1].into(),
            port: web(page, "200 OK"),
            identity: None,
        }];
        assert_eq!(gather(seen, Vec::new(), &quiet(1, 1)), []);
    }

    /// mDNS needs multicast, which a test machine may not have: `cargo test -- --ignored lan`.
    #[test]
    #[ignore]
    fn mdns_finds_an_announced_instrument() {
        let daemon = mdns_sd::ServiceDaemon::new().unwrap();
        let ip = if_addrs::get_if_addrs()
            .unwrap()
            .into_iter()
            .find(|i| !i.is_loopback() && i.ip().is_ipv4())
            .expect("an IPv4 interface")
            .ip();
        let info = mdns_sd::ServiceInfo::new(
            "_scpi-raw._tcp.local.",
            "OWNO test instrument",
            "ownoscope-test.local.",
            ip,
            5099,
            &[("Manufacturer", "OWNO"), ("Model", "mDNS test")][..],
        )
        .unwrap();
        daemon.register(info).unwrap();
        let seen = browse(Duration::from_secs(3));
        let _ = daemon.shutdown();
        let it = seen.iter().find(|s| s.port == 5099).expect("announced service seen");
        assert_eq!(it.instance, "OWNO test instrument");
        assert_eq!(it.identity.as_ref().unwrap().model, "mDNS test");
        assert_eq!(address_of(it), Some(Address::Tcp { host: ip.to_string(), port: 5099 }));
    }
}
