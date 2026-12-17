//! Where a message-based instrument is reached: a raw socket on the LAN (SCPI over
//! TCP, port 5025 unless another is given), VXI-11, HiSLIP, a serial line, USBTMC
//! (`usbtmc`), or a device file (Linux's `/dev/usbtmc*`, the kernel's own USBTMC
//! driver). An address is written as the user types it
//! (`192.168.1.5`, `scope.lan:5555`, `/dev/ttyUSB0:9600`, `COM3`), as a VISA resource
//! name as instruments show it (`TCPIP0::192.168.1.5::inst0::INSTR`) or as a connection
//! string (`scpi:tcp:192.168.1.5:5025`, `scpi:vxi11:192.168.1.5:inst0`,
//! `scpi:hislip:192.168.1.5:hislip0`, `scpi:serial:/dev/ttyUSB0:9600`,
//! `scpi:usbtmc:1ab1:04ce:DS1ZA1234`; VISA's `USB0::0x1AB1::0x04CE::DS1ZA1234::INSTR`).

use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::time::Duration;

use crate::clock::Clock;
use crate::link::MessageLink;
use crate::link::stream::StreamLink;
use crate::scope::Identity;

/// The port instruments take SCPI on over a raw socket.
pub const SCPI_PORT: u16 = 5025;
/// The port Rigol's instruments take SCPI at.
pub const RIGOL_PORT: u16 = 5555;
/// Where a VXI-11 instrument's port mapper is.
pub const VXI11_PORTMAP: u16 = crate::vxi11::rpc::PORTMAP;
/// A serial line's speed when none is given.
pub const BAUD: u32 = 9600;
/// How long reaching a host may take.
const CONNECT: Duration = Duration::from_secs(3);
/// A read waits at most this long before the link looks at its own clock again.
const READ_STEP: Duration = Duration::from_millis(20);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Address {
    Tcp {
        host: String,
        port: u16,
    },
    Serial {
        path: String,
        baud: u32,
    },
    /// A device of a VXI-11 instrument (`inst0`), whose port mapper is on `portmap`
    /// (111 on instruments).
    Vxi11 {
        host: String,
        portmap: u16,
        device: String,
    },
    /// A device of a HiSLIP instrument (`hislip0`, port 4880).
    Hislip {
        host: String,
        port: u16,
        device: String,
    },
    /// A host on the LAN whose transport is not known: HiSLIP, VXI-11 and the raw
    /// socket are tried in turn (`scpi:lan:host`; `choices`).
    Lan {
        host: String,
    },
    /// A USBTMC instrument by its USB ids and serial number.
    Usbtmc(crate::usbtmc::Target),
    /// A device file that carries whole messages (`/dev/usbtmc0`).
    File(String),
}

impl Address {
    /// Read an address, with `port` for a host given without one.
    pub fn parse(text: &str, port: u16) -> Result<Address, String> {
        let text = text.trim();
        let text = text.strip_prefix("scpi:").unwrap_or(text);
        if text.is_empty() {
            return Err("no address given".into());
        }
        if text.contains("::")
            && !text.starts_with('[')
            && !text.starts_with("tcp:")
            && let Some(address) = visa(text)
        {
            return address;
        }
        if let Some(rest) = text.strip_prefix("vxi11:") {
            let (host, rest) = host_and_rest(rest)?;
            // `host:1111:inst0`: a port mapper on another port.
            let (portmap, device) = match rest.map(|r| r.split_once(':').unwrap_or((r, ""))) {
                Some((p, d)) if !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()) => {
                    (p.parse().map_err(|_| format!("{text}: the port is not a number"))?, d)
                }
                _ => (VXI11_PORTMAP, rest.unwrap_or("")),
            };
            let device = if device.is_empty() { crate::vxi11::DEVICE } else { device };
            return Ok(Address::Vxi11 { host, portmap, device: device.to_string() });
        }
        if let Some(rest) = text.strip_prefix("hislip:") {
            let (host, rest) = host_and_rest(rest)?;
            let (port, device) = match rest.map(|r| r.split_once(':').unwrap_or((r, ""))) {
                Some((p, d)) if !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()) => {
                    (p.parse().map_err(|_| format!("{text}: the port is not a number"))?, d)
                }
                _ => (crate::hislip::PORT, rest.unwrap_or("")),
            };
            let device = if device.is_empty() { crate::hislip::DEVICE } else { device };
            return Ok(Address::Hislip { host, port, device: device.to_string() });
        }
        if let Some(rest) = text.strip_prefix("lan:") {
            let (host, rest) = host_and_rest(rest)?;
            if let Some(rest) = rest {
                return Err(format!("{text}: {rest} after the host; give the transport to name a port"));
            }
            return Ok(Address::Lan { host });
        }
        if let Some(rest) = text.strip_prefix("usbtmc:") {
            return crate::usbtmc::Target::parse(rest).map(Address::Usbtmc);
        }
        if let Some(rest) = text.strip_prefix("serial:") {
            return Ok(serial(rest));
        }
        if let Some(rest) = text.strip_prefix("tcp:") {
            return tcp(rest, port);
        }
        if text.starts_with("/dev/usbtmc") {
            return Ok(Address::File(text.to_string()));
        }
        let upper = text.to_ascii_uppercase();
        if text.starts_with('/') || (upper.starts_with("COM") && upper[3..].starts_with(|c: char| c.is_ascii_digit())) {
            return Ok(serial(text));
        }
        tcp(text, port)
    }

    /// The connection string it is saved as.
    pub fn connection(&self) -> String {
        match self {
            Address::Tcp { host, port } if host.contains(':') => format!("scpi:tcp:[{host}]:{port}"),
            Address::Tcp { host, port } => format!("scpi:tcp:{host}:{port}"),
            Address::Serial { path, baud } => format!("scpi:serial:{path}:{baud}"),
            Address::Vxi11 { host, portmap, device } => crate::vxi11::connection(host, *portmap, device),
            Address::Hislip { host, port, device } => crate::hislip::connection(host, *port, device),
            Address::Lan { host } if host.contains(':') => format!("scpi:lan:[{host}]"),
            Address::Lan { host } => format!("scpi:lan:{host}"),
            Address::Usbtmc(target) => target.connection(),
            Address::File(path) => format!("scpi:{path}"),
        }
    }

    /// The addresses to try for it, the best first: for a host on the LAN HiSLIP,
    /// VXI-11 and the raw socket at its usual ports; any other is itself.
    pub fn choices(&self) -> Vec<Address> {
        match self {
            Address::Lan { host } => vec![
                Address::Hislip { host: host.clone(), port: crate::hislip::PORT, device: crate::hislip::DEVICE.into() },
                Address::Vxi11 { host: host.clone(), portmap: VXI11_PORTMAP, device: crate::vxi11::DEVICE.into() },
                Address::Tcp { host: host.clone(), port: SCPI_PORT },
                Address::Tcp { host: host.clone(), port: RIGOL_PORT },
            ],
            other => vec![other.clone()],
        }
    }

    /// How well an instrument is reached by it, the best first (0): HiSLIP, VXI-11,
    /// then the raw socket. A Rigol's raw socket comes first: over VXI-11 its owner's log
    /// has every answer slower and all the stalls, over the socket none. So does an
    /// SDS1104X-E's, the only way its driver takes.
    pub fn rank(&self, identity: Option<&Identity>) -> u8 {
        let raw = identity
            .is_some_and(|id| id.maker.to_ascii_uppercase().starts_with("RIGOL") || crate::sds1104xe::is_it(id));
        match self {
            Address::Tcp { .. } if raw => 0,
            Address::Hislip { .. } => 1,
            Address::Vxi11 { .. } => 2,
            _ => 3,
        }
    }

    /// The host it is on, for one on the network.
    pub fn host(&self) -> Option<&str> {
        match self {
            Address::Tcp { host, .. }
            | Address::Vxi11 { host, .. }
            | Address::Hislip { host, .. }
            | Address::Lan { host } => Some(host),
            _ => None,
        }
    }

    /// Open it; a lost connection of a socket or a serial line can be opened again.
    /// What is said over it goes in the traffic log, while there is one.
    pub fn open(&self, clock: Arc<dyn Clock>) -> Result<Box<dyn MessageLink>, String> {
        let link: Box<dyn MessageLink> = match self {
            Address::Tcp { host, port } => Box::new(open_tcp(host, *port, clock)?),
            Address::Serial { path, baud } => Box::new(open_serial(path, *baud, false, clock)?),
            Address::Vxi11 { host, portmap, device } => {
                Box::new(crate::vxi11::Vxi11Link::open_at(host, *portmap, device, clock)?)
            }
            Address::Hislip { host, port, device } => {
                Box::new(crate::hislip::HislipLink::open(host, *port, device, clock)?)
            }
            Address::Lan { .. } => {
                let mut why = Vec::new();
                for a in self.choices() {
                    match a.open(clock.clone()) {
                        // Logged already.
                        Ok(link) => return Ok(link),
                        Err(e) => why.push(e),
                    }
                }
                return Err(why.join("; "));
            }
            Address::Usbtmc(target) => Box::new(open_usbtmc(target, clock)?),
            Address::File(path) => {
                let file = std::fs::OpenOptions::new().read(true).write(true).open(path);
                let file = file.map_err(|e| format!("could not open {path}: {e}"))?;
                Box::new(StreamLink::new(file, clock, path.clone()))
            }
        };
        Ok(crate::link::log::wrap(link))
    }
}

/// A host (`[…]` around an IPv6 address) and what follows its colon.
fn host_and_rest(text: &str) -> Result<(String, Option<&str>), String> {
    let (host, rest) = match text.strip_prefix('[') {
        Some(inner) => {
            let (host, after) = inner.split_once(']').ok_or_else(|| format!("{text}: no closing ]"))?;
            (host, after.strip_prefix(':'))
        }
        None => match text.split_once(':') {
            Some((host, rest)) => (host, Some(rest)),
            None => (text, None),
        },
    };
    if host.is_empty() {
        return Err(format!("{text}: no host"));
    }
    Ok((host.to_string(), rest.filter(|r| !r.is_empty())))
}

/// A VISA resource name, as instruments show them and other programs take them:
/// `TCPIP[n]::host[::device]::INSTR` (VXI-11), `TCPIP[n]::host::hislip0[,port]::INSTR`
/// (HiSLIP), `TCPIP[n]::host::port::SOCKET`,
/// `ASRL<n>::INSTR` or `ASRL<path>::INSTR`. `None` if it is not one.
fn visa(text: &str) -> Option<Result<Address, String>> {
    let upper = text.to_ascii_uppercase();
    let (kind, rest) = text.split_once("::")?;
    let kind_upper = kind.to_ascii_uppercase();
    let class = upper.rsplit("::").next()?;
    let board = |prefix: &str| kind_upper.strip_prefix(prefix).filter(|n| n.chars().all(|c| c.is_ascii_digit()));
    if board("TCPIP").is_some() {
        // An IPv6 host stands in brackets, as its colons would be read as separators.
        let (host, after) = match rest.strip_prefix('[') {
            Some(inner) => {
                let (host, after) = inner.split_once(']')?;
                (host, after.strip_prefix("::")?)
            }
            None => rest.split_once("::")?,
        };
        let parts: Vec<&str> = after.split("::").collect();
        return Some(match (class, &parts[..]) {
            ("SOCKET", [port, _]) => match port.parse() {
                Ok(port) => Ok(Address::Tcp { host: host.into(), port }),
                Err(_) => Err(format!("{text}: the port is not a number")),
            },
            ("INSTR", [_]) => {
                Ok(Address::Vxi11 { host: host.into(), portmap: VXI11_PORTMAP, device: crate::vxi11::DEVICE.into() })
            }
            ("INSTR", [device, _]) if device.to_ascii_lowercase().starts_with("hislip") => {
                let (device, port) = device.split_once(',').unwrap_or((device, ""));
                match port {
                    "" => Ok(crate::hislip::PORT),
                    p => p.parse().map_err(|_| format!("{text}: the port is not a number")),
                }
                .map(|port| Address::Hislip { host: host.into(), port, device: device.to_string() })
            }
            ("INSTR", [device, _]) => {
                Ok(Address::Vxi11 { host: host.into(), portmap: VXI11_PORTMAP, device: device.to_string() })
            }
            _ => Err(format!("{text}: not a TCPIP resource this program knows")),
        });
    }
    if let Some(port) = kind_upper.strip_prefix("ASRL") {
        if class != "INSTR" || rest.contains("::") && !rest.eq_ignore_ascii_case("INSTR") {
            return Some(Err(format!("{text}: not a serial resource this program knows")));
        }
        let port = &kind[kind.len() - port.len()..];
        let path = match port.parse::<u32>() {
            Ok(n) if cfg!(windows) => format!("COM{n}"),
            Ok(n) => format!("/dev/ttyS{}", n.saturating_sub(1)),
            Err(_) => port.to_string(),
        };
        return Some(Ok(Address::Serial { path, baud: BAUD }));
    }
    if board("USB").is_some() {
        let parts: Vec<&str> = rest.split("::").collect();
        return Some(crate::usbtmc::Target::from_visa(&parts).map(Address::Usbtmc).ok_or_else(|| {
            format!("{text}: not a USB resource this program knows (USB<n>::vendor::product::serial::INSTR)")
        }));
    }
    if board("GPIB").is_some() || board("VXI").is_some() || board("PXI").is_some() {
        return Some(Err(format!("{text}: {kind} instruments are not supported yet")));
    }
    None
}

fn serial(text: &str) -> Address {
    match text.rsplit_once(':').and_then(|(path, baud)| Some((path, baud.parse().ok()?))) {
        Some((path, baud)) => Address::Serial { path: path.to_string(), baud },
        None => Address::Serial { path: text.to_string(), baud: BAUD },
    }
}

fn tcp(text: &str, port: u16) -> Result<Address, String> {
    let bad = |_| format!("{text}: the port is not a number");
    // `[::1]:5025`, `[::1]`, `::1`
    if let Some(rest) = text.strip_prefix('[') {
        let (host, after) = rest.split_once(']').ok_or_else(|| format!("{text}: no closing ]"))?;
        let port = match after.strip_prefix(':') {
            Some(p) => p.parse().map_err(bad)?,
            None => port,
        };
        return Ok(Address::Tcp { host: host.to_string(), port });
    }
    Ok(match text.split_once(':') {
        Some((host, p)) if !p.contains(':') => Address::Tcp { host: host.to_string(), port: p.parse().map_err(bad)? },
        _ => Address::Tcp { host: text.to_string(), port },
    })
}

pub(crate) fn reach(host: &str, port: u16) -> Result<TcpStream, String> {
    let name = if host.contains(':') { format!("[{host}]:{port}") } else { format!("{host}:{port}") };
    let found: Vec<SocketAddr> =
        (host, port).to_socket_addrs().map_err(|e| format!("{host}: no such host on the network ({e})"))?.collect();
    let mut why = format!("{name}: no such address");
    for address in found {
        match TcpStream::connect_timeout(&address, CONNECT) {
            Ok(stream) => {
                stream.set_read_timeout(Some(READ_STEP)).map_err(|e| e.to_string())?;
                stream.set_write_timeout(Some(CONNECT)).map_err(|e| e.to_string())?;
                // Commands are short and each waits for its answer.
                let _ = stream.set_nodelay(true);
                return Ok(stream);
            }
            Err(e) => why = unreached(&name, &e),
        }
    }
    Err(why)
}

/// Why a host could not be reached, in words that say what to look at.
pub(crate) fn unreached(name: &str, e: &std::io::Error) -> String {
    use std::io::ErrorKind::*;
    match e.kind() {
        ConnectionRefused => {
            format!("{name} refused the connection: the host is there, but nothing takes it at that port")
        }
        TimedOut | WouldBlock => format!(
            "{name} did not answer within {} s: wrong address, switched off, or a firewall in the way",
            CONNECT.as_secs()
        ),
        HostUnreachable | NetworkUnreachable => format!("{name} cannot be reached from this computer ({e})"),
        _ => format!("could not reach {name}: {e}"),
    }
}

/// Have the socket end with a reset, not by waiting for the other side. After a question
/// that was not answered a Rigol DS1000Z keeps its one raw connection, and takes no
/// other until it is switched off, when that one is closed the ordinary way; a reset
/// frees it (ds1104z-plus-mcp, tried there on a scope).
fn end_with_reset(stream: &TcpStream) {
    let _ = socket2::SockRef::from(stream).set_linger(Some(Duration::ZERO));
}

/// A raw socket to `host` on `port`.
pub fn open_tcp(host: &str, port: u16, clock: Arc<dyn Clock>) -> Result<StreamLink<TcpStream>, String> {
    let stream = reach(host, port)?;
    let name = Address::Tcp { host: host.into(), port }.connection();
    Ok(StreamLink::new(stream, clock, name).on_timeout(end_with_reset))
}

/// A USBTMC instrument.
pub fn open_usbtmc(
    target: &crate::usbtmc::Target,
    clock: Arc<dyn Clock>,
) -> Result<crate::usbtmc::UsbtmcLink<crate::usb::tmc::TmcBus>, String> {
    let bus = crate::usb::tmc::open(target)?;
    Ok(crate::usbtmc::UsbtmcLink::new(bus, clock, target.connection()))
}

pub type SerialPort = Box<dyn serialport::SerialPort>;

fn open_port(path: &str, baud: u32, quiet_lines: bool) -> Result<SerialPort, String> {
    let mut port =
        serialport::new(path, baud).timeout(READ_STEP).open().map_err(|e| format!("could not open {path}: {e}"))?;
    if quiet_lines {
        let _ = port.write_request_to_send(false);
        let _ = port.write_data_terminal_ready(false);
    }
    Ok(port)
}

/// A serial line. With `quiet_lines` RTS and DTR are released at once, which keeps
/// boards like the ESP32 from starting over.
pub fn open_serial(
    path: &str,
    baud: u32,
    quiet_lines: bool,
    clock: Arc<dyn Clock>,
) -> Result<StreamLink<SerialPort>, String> {
    let port = open_port(path, baud, quiet_lines)?;
    let name = Address::Serial { path: path.into(), baud }.connection();
    Ok(StreamLink::new(port, clock, name))
}

/// The USB maker of the CP210x serial adapters, as the test generator's board has.
const CP210X: u16 = 0x10C4;

/// The serial ports there are and what the system says of each, without opening any
/// (opening resets some boards): CP210x first, then other USB adapters. On FreeBSD
/// only the names are known.
pub fn serial_ports() -> Vec<(String, String)> {
    let ports = serialport::available_ports().unwrap_or_default();
    let mut all: Vec<(u8, String, String)> =
        ports.into_iter().filter_map(|p| port_choice(p.port_name, p.port_type)).collect();
    all.sort();
    all.into_iter().map(|(_, path, name)| (path, name)).collect()
}

/// Where a port comes in the list, its path and its name; `None` if it is not listed.
fn port_choice(path: String, kind: serialport::SerialPortType) -> Option<(u8, String, String)> {
    use serialport::SerialPortType::UsbPort;
    // macOS lists each twice; the one to call out on is `cu`.
    if path.starts_with("/dev/tty.") {
        return None;
    }
    Some(match kind {
        UsbPort(usb) => {
            let name = [usb.manufacturer, usb.product].into_iter().flatten().collect::<Vec<_>>().join(" ");
            let name = if name.is_empty() { format!("USB {:04x}:{:04x}", usb.vid, usb.pid) } else { name };
            (u8::from(usb.vid != CP210X), path, name)
        }
        // A PC's own ports, mostly with nothing behind them.
        _ if path.starts_with("/dev/ttyS") => return None,
        _ => (2, path, String::new()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::link::Fault;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;

    fn parse(text: &str) -> Address {
        Address::parse(text, SCPI_PORT).unwrap()
    }

    #[test]
    fn serial_ports_are_listed_with_their_usb_names_the_generator_s_kind_first() {
        let usb = |vid, product: Option<&str>| {
            serialport::SerialPortType::UsbPort(serialport::UsbPortInfo {
                vid,
                pid: 0xEA60,
                serial_number: None,
                manufacturer: None,
                product: product.map(Into::into),
            })
        };
        let choice = |path: &str, kind| port_choice(path.into(), kind);
        let cp = choice("/dev/ttyUSB1", usb(CP210X, Some("CP2102 Bridge"))).unwrap();
        let other = choice("/dev/ttyUSB0", usb(0x1A86, None)).unwrap();
        assert!(cp < other);
        assert_eq!(cp.2, "CP2102 Bridge");
        assert_eq!(other.2, "USB 1a86:ea60");
        assert_eq!(choice("/dev/ttyS0", serialport::SerialPortType::Unknown), None);
        assert_eq!(choice("/dev/tty.usbserial-1", usb(CP210X, None)), None);
        assert!(choice("COM3", serialport::SerialPortType::Unknown).is_some());
    }

    #[test]
    fn addresses_are_read_as_typed_and_as_connection_strings() {
        let tcp = |h: &str, p| Address::Tcp { host: h.into(), port: p };
        assert_eq!(parse("192.168.1.5"), tcp("192.168.1.5", 5025));
        assert_eq!(parse(" scope.lan:5555 "), tcp("scope.lan", 5555));
        assert_eq!(parse("scpi:tcp:192.168.1.5:5025"), tcp("192.168.1.5", 5025));
        assert_eq!(parse("[::1]:6000"), tcp("::1", 6000));
        assert_eq!(parse("::1"), tcp("::1", 5025));
        assert_eq!(parse("/dev/ttyUSB0"), Address::Serial { path: "/dev/ttyUSB0".into(), baud: 9600 });
        assert_eq!(parse("/dev/ttyUSB0:115200"), Address::Serial { path: "/dev/ttyUSB0".into(), baud: 115_200 });
        assert_eq!(parse("COM3"), Address::Serial { path: "COM3".into(), baud: 9600 });
        assert_eq!(parse("/dev/usbtmc0"), Address::File("/dev/usbtmc0".into()));
        assert_eq!(
            parse("scpi:vxi11:10.0.0.7"),
            Address::Vxi11 { host: "10.0.0.7".into(), portmap: 111, device: "inst0".into() }
        );
        assert_eq!(
            parse("scpi:vxi11:[fe80::1]:gpib0,5"),
            Address::Vxi11 { host: "fe80::1".into(), portmap: 111, device: "gpib0,5".into() }
        );
        assert!(Address::parse("host:port", 5025).is_err());
        assert_eq!(parse("scpi:lan:10.0.0.7"), Address::Lan { host: "10.0.0.7".into() });
        assert_eq!(parse("scpi:lan:[fe80::1]").connection(), "scpi:lan:[fe80::1]");
        assert!(Address::parse("scpi:lan:10.0.0.7:5025", 5025).is_err());
        let tried: Vec<String> = parse("scpi:lan:h").choices().iter().map(Address::connection).collect();
        assert_eq!(tried, ["scpi:hislip:h:hislip0", "scpi:vxi11:h:inst0", "scpi:tcp:h:5025", "scpi:tcp:h:5555"]);
        // A Rigol is better reached over its raw socket.
        let rigol = Identity { maker: "RIGOL TECHNOLOGIES".into(), ..Identity::default() };
        let mut ranked = parse("scpi:lan:h").choices();
        let siglent = Identity { maker: "Siglent Technologies".into(), model: "SDS1104X-E".into(), ..rigol.clone() };
        ranked.sort_by_key(|a| a.rank(Some(&siglent)));
        assert!(matches!(ranked[0], Address::Tcp { port: SCPI_PORT, .. }), "{ranked:?}");
        ranked.sort_by_key(|a| a.rank(Some(&rigol)));
        assert_eq!(ranked[0].connection(), "scpi:tcp:h:5025");
        assert_eq!(ranked[1].connection(), "scpi:tcp:h:5555");
        ranked.sort_by_key(|a| a.rank(None));
        assert_eq!(ranked[0].connection(), "scpi:hislip:h:hislip0");
        assert!(Address::parse("scpi:vxi11:", 5025).is_err());
        let hislip = |h: &str, p, d: &str| Address::Hislip { host: h.into(), port: p, device: d.into() };
        assert_eq!(parse("scpi:hislip:10.0.0.7"), hislip("10.0.0.7", 4880, "hislip0"));
        assert_eq!(parse("scpi:hislip:10.0.0.7:hislip1"), hislip("10.0.0.7", 4880, "hislip1"));
        assert_eq!(parse("scpi:hislip:[::1]:4881:hislip0"), hislip("::1", 4881, "hislip0"));
        assert_eq!(parse("scpi:hislip:host:4881"), hislip("host", 4881, "hislip0"));
        assert!(Address::parse("", 5025).is_err());
        for a in [
            "scpi:tcp:192.168.1.5:5025",
            "scpi:tcp:[::1]:5025",
            "scpi:serial:/dev/ttyUSB0:9600",
            "scpi:/dev/usbtmc0",
            "scpi:vxi11:scope.lan:inst0",
            "scpi:vxi11:[::1]:inst1",
            "scpi:vxi11:host:1111:inst0",
            "scpi:hislip:scope.lan:hislip0",
            "scpi:hislip:[::1]:4881:hislip0",
            "scpi:usbtmc:1ab1:04ce",
            "scpi:usbtmc:1ab1:04ce:DS1ZA1234",
            "scpi:usbtmc:0957:1755:MY123@1",
        ] {
            assert_eq!(parse(a).connection(), a);
        }
    }

    #[test]
    fn visa_resource_names_are_read() {
        let vxi = |h: &str, d: &str| Address::Vxi11 { host: h.into(), portmap: 111, device: d.into() };
        assert_eq!(parse("TCPIP0::192.168.1.5::inst0::INSTR"), vxi("192.168.1.5", "inst0"));
        assert_eq!(parse("tcpip::scope.lan::INSTR"), vxi("scope.lan", "inst0"));
        assert_eq!(parse("TCPIP::10.1.1.1::gpib0,5::INSTR"), vxi("10.1.1.1", "gpib0,5"));
        assert_eq!(parse("TCPIP0::[fe80::1]::inst0::INSTR"), vxi("fe80::1", "inst0"));
        let hislip = |h: &str, p, d: &str| Address::Hislip { host: h.into(), port: p, device: d.into() };
        assert_eq!(parse("TCPIP0::192.168.1.5::hislip0::INSTR"), hislip("192.168.1.5", 4880, "hislip0"));
        assert_eq!(parse("TCPIP::scope.lan::hislip0,4881::INSTR"), hislip("scope.lan", 4881, "hislip0"));
        assert_eq!(parse("TCPIP0::192.168.1.5::5025::SOCKET"), Address::Tcp { host: "192.168.1.5".into(), port: 5025 });
        assert_eq!(parse("ASRL/dev/ttyUSB0::INSTR"), Address::Serial { path: "/dev/ttyUSB0".into(), baud: 9600 });
        let first = if cfg!(windows) { "COM1" } else { "/dev/ttyS0" };
        assert_eq!(parse("ASRL1::INSTR"), Address::Serial { path: first.into(), baud: 9600 });
        let usb = |v, p, s: &str, i| {
            Address::Usbtmc(crate::usbtmc::Target { vendor: v, product: p, serial: Some(s.into()), interface: i })
        };
        assert_eq!(parse("USB0::0x1AB1::0x04CE::DS1ZA1234::INSTR"), usb(0x1ab1, 0x04ce, "DS1ZA1234", None));
        assert_eq!(parse("usb::1689::872::C012345::0::INSTR"), usb(0x0699, 0x0368, "C012345", Some(0)));
        for bad in [
            "USB0::0x1AB1::0x04CE::DS1Z::RAW",
            "USB0::0x1AB1::INSTR",
            "GPIB0::5::INSTR",
            "TCPIP0::host::port::SOCKET",
            "TCPIP0::host::a::b::INSTR",
        ] {
            assert!(Address::parse(bad, 5025).is_err(), "{bad}");
        }
        // IPv6 addresses are not taken for VISA names.
        assert_eq!(parse("[fe80::1]:5025"), Address::Tcp { host: "fe80::1".into(), port: 5025 });
        assert_eq!(parse("fe80::1"), Address::Tcp { host: "fe80::1".into(), port: 5025 });
    }

    /// A server on this computer that answers each line with its upper case, and
    /// drops the first connection after one answer.
    fn server() -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for (n, stream) in listener.incoming().enumerate() {
                let mut stream = stream.unwrap();
                let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
                while let Some(Ok(line)) = lines.next() {
                    stream.write_all(format!("{}\n", line.to_uppercase()).as_bytes()).unwrap();
                    if n == 0 {
                        break;
                    }
                }
            }
        });
        port
    }

    #[test]
    fn a_socket_carries_messages_and_is_opened_again_by_the_client() {
        let port = server();
        let address = Address::parse(&format!("127.0.0.1:{port}"), 1).unwrap();
        let wait = Duration::from_secs(2);
        let open = crate::client::to(address, crate::clock::system());
        let mut c = crate::client::Client::new(open, crate::clock::system(), wait).unwrap();
        assert_eq!(c.ask("one").unwrap(), "ONE");
        // The server has closed this connection.
        assert_eq!(c.again_if_lost(|c| c.ask("two")).unwrap(), "TWO");
    }

    #[test]
    fn a_socket_whose_question_was_not_answered_ends_with_a_reset() {
        use std::io::Read;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        for wait in [Some(Duration::from_millis(50)), None] {
            let mut link = open_tcp("127.0.0.1", port, crate::clock::system()).unwrap();
            let (mut stream, _) = listener.accept().unwrap();
            link.send(b"A?", Duration::from_secs(1)).unwrap();
            stream.read_exact(&mut [0; 3]).unwrap();
            if let Some(wait) = wait {
                assert_eq!(link.receive(wait), Err(Fault::Timeout));
            }
            drop(link);
            let end = stream.read(&mut [0]).map_err(|e| e.kind());
            match wait {
                Some(_) => assert_eq!(end, Err(std::io::ErrorKind::ConnectionReset)),
                None => assert_eq!(end, Ok(0)),
            }
        }
    }

    #[test]
    fn a_closed_port_is_refused() {
        // Another test's server may take the freed port at once (seen on FreeBSD), so
        // a few ports are tried.
        let refused = (0..20).any(|_| {
            let free = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
            match open_tcp("127.0.0.1", free, crate::clock::system()) {
                Err(e) => {
                    assert!(e.contains("refused the connection"), "{e}");
                    true
                }
                Ok(_) => false,
            }
        });
        assert!(refused, "no closed port was refused");
    }
}
