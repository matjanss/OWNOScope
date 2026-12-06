//! Where a message-based instrument is reached: a raw socket on the LAN (SCPI over
//! TCP, port 5025 unless another is given), a serial line, or a device file (Linux's
//! `/dev/usbtmc*`). An address is written as the user types it (`192.168.1.5`,
//! `scope.lan:5555`, `/dev/ttyUSB0:9600`, `COM3`) or as a connection string
//! (`scpi:tcp:192.168.1.5:5025`, `scpi:serial:/dev/ttyUSB0:9600`).

use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::time::Duration;

use crate::clock::Clock;
use crate::link::MessageLink;
use crate::link::stream::StreamLink;

/// The port instruments take SCPI on over a raw socket.
pub const SCPI_PORT: u16 = 5025;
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
            Address::File(path) => format!("scpi:{path}"),
        }
    }

    /// Open it; a lost connection of a socket or a serial line can be opened again.
    pub fn open(&self, clock: Arc<dyn Clock>) -> Result<Box<dyn MessageLink>, String> {
        Ok(match self {
            Address::Tcp { host, port } => Box::new(open_tcp(host, *port, clock)?),
            Address::Serial { path, baud } => Box::new(open_serial(path, *baud, false, clock)?),
            Address::File(path) => {
                let file = std::fs::OpenOptions::new().read(true).write(true).open(path);
                let file = file.map_err(|e| format!("could not open {path}: {e}"))?;
                Box::new(StreamLink::new(file, clock, path.clone()))
            }
        })
    }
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

fn reach(host: &str, port: u16) -> Result<TcpStream, String> {
    let name = if host.contains(':') { format!("[{host}]:{port}") } else { format!("{host}:{port}") };
    let found: Vec<SocketAddr> = (host, port).to_socket_addrs().map_err(|e| format!("{name}: {e}"))?.collect();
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
            Err(e) => why = format!("could not reach {name}: {e}"),
        }
    }
    Err(why)
}

/// A raw socket to `host` on `port`.
pub fn open_tcp(host: &str, port: u16, clock: Arc<dyn Clock>) -> Result<StreamLink<TcpStream>, String> {
    let stream = reach(host, port)?;
    let (h, name) = (host.to_string(), Address::Tcp { host: host.into(), port }.connection());
    Ok(StreamLink::new(stream, clock, name).reopen_with(Box::new(move || reach(&h, port))))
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
    let p = path.to_string();
    let name = Address::Serial { path: path.into(), baud }.connection();
    Ok(StreamLink::new(port, clock, name).reopen_with(Box::new(move || open_port(&p, baud, quiet_lines))))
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
        assert!(Address::parse("host:port", 5025).is_err());
        assert!(Address::parse("", 5025).is_err());
        for a in
            ["scpi:tcp:192.168.1.5:5025", "scpi:tcp:[::1]:5025", "scpi:serial:/dev/ttyUSB0:9600", "scpi:/dev/usbtmc0"]
        {
            assert_eq!(parse(a).connection(), a);
        }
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
    fn a_socket_carries_messages_and_is_opened_again() {
        let port = server();
        let mut link = Address::parse(&format!("127.0.0.1:{port}"), 1).unwrap().open(crate::clock::system()).unwrap();
        let wait = Duration::from_secs(2);
        link.send(b"one", wait).unwrap();
        assert_eq!(link.receive(wait).unwrap(), b"ONE");
        // The server has closed this connection.
        assert!(matches!(link.receive(wait), Err(Fault::Lost(_))));
        link.reconnect().unwrap();
        link.send(b"two", wait).unwrap();
        assert_eq!(link.receive(wait).unwrap(), b"TWO");
    }

    #[test]
    fn a_closed_port_is_refused() {
        let free = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let e = open_tcp("127.0.0.1", free, crate::clock::system()).err().unwrap();
        assert!(e.contains("could not reach"), "{e}");
    }
}
