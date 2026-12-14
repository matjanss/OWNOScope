//! VXI-11 (the VXIbus Consortium's TCP/IP instrument protocol): the core channel's
//! calls over ONC RPC (`rpc`), behind `MessageLink`. The port mapper on the
//! instrument says where the core channel is; a link to a device on it (`inst0`, or
//! `gpib0,5` behind a gateway) carries the messages, its end marked with the END flag.
//! The abort channel and service requests are not used. Written here from the
//! specification (VXI-11 rev. 1.0).

pub mod rpc;
#[cfg(any(test, feature = "fake"))]
pub mod server;

use std::sync::Arc;
use std::time::Duration;

use crate::clock::Clock;
use crate::link::stream::without_line_end;
use crate::link::{Fault, MessageLink};
use rpc::{Client, Reader, Xdr};

/// The core channel's RPC program and version.
pub const CORE: u32 = 0x0607AF;
pub const VERSION: u32 = 1;
/// The device most LAN instruments are.
pub const DEVICE: &str = "inst0";

pub const CREATE_LINK: u32 = 10;
pub const DEVICE_WRITE: u32 = 11;
pub const DEVICE_READ: u32 = 12;
pub const DEVICE_READSTB: u32 = 13;
pub const DEVICE_CLEAR: u32 = 15;
pub const DESTROY_LINK: u32 = 23;
/// `Device_Flags`: this write ends the message.
pub const END: u32 = 8;
/// `reason` of a read: the message ended (END), or the end character came.
pub const REASON_CHR: i32 = 2;
pub const REASON_END: i32 = 4;
/// The device's error codes the client acts on.
pub const IO_TIMEOUT: i32 = 15;
pub const INVALID_LINK: i32 = 4;

/// How much one read asks for.
const REQUEST: u32 = 1 << 20;
/// How long the instrument may take beyond the time it was given, before the RPC
/// answer is given up on.
const MARGIN: Duration = Duration::from_secs(1);
/// How long opening a link may take.
const SETUP: Duration = Duration::from_secs(3);
/// How long closing a link may take.
const CLOSING: Duration = Duration::from_millis(500);
/// The device's error when it has no more links to give.
const OUT_OF_RESOURCES: i32 = 9;

/// What the device's error codes mean.
pub fn error_text(code: i32) -> &'static str {
    match code {
        1 => "syntax error",
        3 => "device not accessible",
        4 => "invalid link",
        5 => "parameter error",
        6 => "channel not established",
        8 => "operation not supported",
        9 => "out of resources",
        11 => "device locked by another link",
        12 => "no lock held by this link",
        15 => "I/O timeout",
        17 => "I/O error",
        21 => "invalid address",
        23 => "abort",
        29 => "channel already established",
        _ => "unknown error",
    }
}

fn check(code: i32) -> Result<(), Fault> {
    match code {
        0 => Ok(()),
        IO_TIMEOUT => Err(Fault::Timeout),
        // The instrument started over and forgot the link.
        INVALID_LINK => Err(Fault::Lost("VXI-11: the instrument no longer knows this link".into())),
        _ => Err(Fault::Failed(format!("VXI-11: {} ({code})", error_text(code)))),
    }
}

fn millis(d: Duration) -> u32 {
    d.as_millis().min(u32::MAX as u128) as u32
}

/// The name a VXI-11 instrument is saved under; the port mapper's port is written only
/// where it is not the usual 111.
pub fn connection(host: &str, portmap: u16, device: &str) -> String {
    let host = if host.contains(':') { format!("[{host}]") } else { host.to_string() };
    match portmap {
        rpc::PORTMAP => format!("scpi:vxi11:{host}:{device}"),
        port => format!("scpi:vxi11:{host}:{port}:{device}"),
    }
}

/// A link to one device of a VXI-11 instrument.
pub struct Vxi11Link {
    host: String,
    device: String,
    portmap: u16,
    clock: Arc<dyn Clock>,
    rpc: Client,
    link: i32,
    /// The most bytes the instrument takes in one write.
    most: usize,
    /// What became of the device clear when the link was last made anew.
    cleared: Result<(), Fault>,
}

impl Vxi11Link {
    /// The device `device` (`inst0`) of the instrument at `host`.
    pub fn open(host: &str, device: &str, clock: Arc<dyn Clock>) -> Result<Vxi11Link, String> {
        Vxi11Link::open_at(host, rpc::PORTMAP, device, clock)
    }

    /// As `open`, with the port mapper on another port.
    pub fn open_at(host: &str, portmap: u16, device: &str, clock: Arc<dyn Clock>) -> Result<Vxi11Link, String> {
        let name = connection(host, portmap, device);
        let port = rpc::getport(host, portmap, CORE, VERSION, clock.clone(), SETUP)
            .map_err(|e| format!("{name}: no VXI-11 core channel: {e}"))?;
        let mut rpc = Client::connect(host, port, clock.clone()).map_err(|e| format!("{name}: {e}"))?;
        let client_id = std::process::id() as i32;
        let args = Xdr::new().i32(client_id).bool(false).u32(0).opaque(device.as_bytes()).0;
        let answer = rpc.call(CORE, VERSION, CREATE_LINK, &args, SETUP).map_err(|e| format!("{name}: {e}"))?;
        let mut r = Reader::new(&answer);
        let created = (|| {
            check(r.i32()?)?;
            let link = r.i32()?;
            let _abort_port = r.u32()?;
            Ok::<_, Fault>((link, r.u32()?))
        })();
        let (link, most) = created.map_err(|e| format!("{name}: {e}"))?;
        // At least 1024, says the standard; 0 would never send anything.
        let most = if most == 0 { 1024 } else { most as usize };
        Ok(Vxi11Link { host: host.into(), device: device.into(), portmap, clock, rpc, link, most, cleared: Ok(()) })
    }

    /// The parameters most calls take: link, flags, lock and I/O timeouts.
    fn generic(&self, timeout: Duration) -> Vec<u8> {
        Xdr::new().i32(self.link).u32(0).u32(0).u32(millis(timeout)).0
    }

    /// Give the link back.
    fn close(&mut self) {
        let _ = self.rpc.call(CORE, VERSION, DESTROY_LINK, &Xdr::new().i32(self.link).0, CLOSING);
    }

    /// The status byte (`*STB?` without a message).
    pub fn status_byte(&mut self, timeout: Duration) -> Result<u8, Fault> {
        let answer = self.rpc.call(CORE, VERSION, DEVICE_READSTB, &self.generic(timeout), timeout + MARGIN)?;
        let mut r = Reader::new(&answer);
        check(r.i32()?)?;
        Ok(r.u32()? as u8)
    }
}

impl MessageLink for Vxi11Link {
    fn send(&mut self, message: &[u8], timeout: Duration) -> Result<(), Fault> {
        // END marks the end; the line feed is the standard's end of a program message,
        // which instruments that read up to one also need.
        let mut all = message.to_vec();
        all.push(b'\n');
        let mut pieces = all.chunks(self.most).peekable();
        while let Some(piece) = pieces.next() {
            let flags = if pieces.peek().is_none() { END } else { 0 };
            let args = Xdr::new().i32(self.link).u32(millis(timeout)).u32(0).u32(flags).opaque(piece).0;
            let answer = self.rpc.call(CORE, VERSION, DEVICE_WRITE, &args, timeout + MARGIN)?;
            let mut r = Reader::new(&answer);
            check(r.i32()?)?;
            let taken = r.u32()? as usize;
            if taken != piece.len() {
                return Err(Fault::Failed(format!("VXI-11: the instrument took {taken} of {} bytes", piece.len())));
            }
        }
        Ok(())
    }

    fn receive(&mut self, timeout: Duration) -> Result<Vec<u8>, Fault> {
        let start = self.clock.now();
        let mut message = Vec::new();
        loop {
            let left = timeout.saturating_sub(self.clock.since(start));
            let args = Xdr::new().i32(self.link).u32(REQUEST).u32(millis(left)).u32(0).u32(0).u32(0).0;
            let answer = self.rpc.call(CORE, VERSION, DEVICE_READ, &args, left + MARGIN)?;
            let mut r = Reader::new(&answer);
            check(r.i32()?)?;
            let reason = r.i32()?;
            message.extend_from_slice(r.opaque()?);
            if reason & (REASON_END | REASON_CHR) != 0 {
                return Ok(without_line_end(message));
            }
            if self.clock.since(start) >= timeout {
                return Err(Fault::Timeout);
            }
        }
    }

    fn clear(&mut self) -> Result<(), Fault> {
        let answer = self.rpc.call(CORE, VERSION, DEVICE_CLEAR, &self.generic(SETUP), SETUP + MARGIN)?;
        check(Reader::new(&answer).i32()?)
    }

    /// A new link and a device clear on it. After an answer that did not come a Rigol
    /// DS1000Z takes nothing more over the link, not even the clear; and on a new one it
    /// answers the next question with the late answer, unless cleared first (GPIB-MCP's
    /// issue 186, tried there on a scope).
    fn recover(&mut self) -> Result<(), Fault> {
        self.reconnect()?;
        match self.cleared.clone() {
            // An instrument without a device clear: what comes late has to be told from
            // what is asked for (`Scpi`).
            Ok(()) | Err(Fault::Failed(_)) => Ok(()),
            Err(Fault::Timeout) => Err(Fault::Lost("VXI-11: no answer to a device clear".into())),
            Err(lost) => Err(lost),
        }
    }

    fn reconnect(&mut self) -> Result<(), Fault> {
        let open = |me: &Self| Vxi11Link::open_at(&me.host, me.portmap, &me.device, me.clock.clone());
        let fresh = open(self).or_else(|e| {
            // An instrument with one link to give has to have the old one back first.
            if !e.contains(error_text(OUT_OF_RESOURCES)) {
                return Err(e);
            }
            self.close();
            open(self)
        });
        // The old link is closed as it is dropped. Its answers may still come over the new
        // one; whether the clear worked shows in what is asked next.
        drop(std::mem::replace(self, fresh.map_err(Fault::Lost)?));
        self.cleared = self.clear();
        Ok(())
    }

    fn status_byte(&mut self) -> Result<u8, Fault> {
        Vxi11Link::status_byte(self, SETUP)
    }

    fn describe(&self) -> String {
        connection(&self.host, self.portmap, &self.device)
    }
}

impl Drop for Vxi11Link {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(test)]
mod tests {
    use super::server::Server;
    use super::*;
    use crate::clock;
    use crate::lock::Locked;
    use crate::scpi::Scpi;

    fn answer(message: &[u8]) -> Option<Vec<u8>> {
        let text = String::from_utf8_lossy(message);
        let text = text.trim_end();
        match text {
            "*IDN?" => Some(b"OWNO,VXI test,1,0.1\n".to_vec()),
            "BLOCK?" => {
                let mut block = b"#41500".to_vec();
                block.extend((0..1500).map(|i| (i % 251) as u8));
                block.push(b'\n');
                Some(block)
            }
            "SLEEP?" => None,
            t if t.ends_with('?') => Some(format!("{}\n", t.len()).into_bytes()),
            _ => None,
        }
    }

    const WAIT: Duration = Duration::from_secs(2);

    #[test]
    fn messages_go_both_ways_in_pieces_the_instrument_takes() {
        let server = Server::start(answer, 1024);
        let mut link = Vxi11Link::open_at("127.0.0.1", server.portmap, DEVICE, clock::system()).unwrap();
        assert_eq!(link.describe(), format!("scpi:vxi11:127.0.0.1:{}:inst0", server.portmap));
        link.send(b"*IDN?", WAIT).unwrap();
        assert_eq!(link.receive(WAIT).unwrap(), b"OWNO,VXI test,1,0.1");
        // Longer than the instrument takes in one write; answered in reads of 1024.
        let long = format!("{}?", "A".repeat(3000));
        link.send(long.as_bytes(), WAIT).unwrap();
        assert_eq!(link.receive(WAIT).unwrap(), b"3001");
        assert!(server.writes() >= 3);
        let mut scpi = Scpi::new(link, clock::system());
        let block = scpi.query_block("BLOCK?").unwrap();
        assert_eq!(block.len(), 1500);
        assert_eq!(block[1499], (1499 % 251) as u8);
        assert_eq!(scpi.identify().unwrap().model, "VXI test");
        assert_eq!(scpi.link().status_byte(WAIT).unwrap(), 0);
        drop(scpi);
        assert_eq!(server.links_closed(), 1);
    }

    #[test]
    fn no_answer_is_a_timeout_and_clear_drops_an_answer_not_read() {
        let server = Server::start(answer, 1024);
        let mut link = Vxi11Link::open_at("127.0.0.1", server.portmap, DEVICE, clock::system()).unwrap();
        link.send(b"SLEEP?", WAIT).unwrap();
        let start = std::time::Instant::now();
        assert_eq!(link.receive(Duration::from_millis(200)), Err(Fault::Timeout));
        assert!(start.elapsed() < Duration::from_secs(1));
        link.send(b"*IDN?", WAIT).unwrap();
        link.clear().unwrap();
        assert_eq!(server.clears(), 1);
        assert_eq!(link.receive(Duration::from_millis(100)), Err(Fault::Timeout));
    }

    #[test]
    fn a_dropped_connection_is_opened_again() {
        let server = Server::start(answer, 1024);
        let link = Vxi11Link::open_at("127.0.0.1", server.portmap, DEVICE, clock::system()).unwrap();
        let mut scpi = Scpi::new(link, clock::system());
        assert_eq!(scpi.query("AB?").unwrap(), "3");
        server.cut();
        // The client finds the connection gone, opens a new link and asks again.
        assert_eq!(scpi.query("ABC?").unwrap(), "4");
        assert_eq!(server.links_opened(), 2);
    }

    /// What a Rigol DS1000Z does (GPIB-MCP's issue 186): a new link and a device clear,
    /// then nothing is asked twice and no late answer is taken for another.
    #[test]
    fn a_link_dead_after_a_timeout_is_replaced_and_its_late_answer_dropped() {
        let heard = Arc::new(std::sync::Mutex::new(Vec::new()));
        let h = heard.clone();
        let server = Server::start(
            move |m| {
                h.locked().push(String::from_utf8_lossy(m).trim_end().to_string());
                answer(m)
            },
            1024,
        );
        let link = Vxi11Link::open_at("127.0.0.1", server.portmap, DEVICE, clock::system()).unwrap();
        let mut scpi = Scpi::new(link, clock::system());
        scpi.identify().unwrap();
        server.answer_late(b"STOP\n");
        scpi.timeout = Duration::from_millis(100);
        assert_eq!(scpi.query("SLEEP?"), Err(Fault::Timeout));
        scpi.timeout = WAIT;
        assert_eq!(scpi.query("ABC?").unwrap(), "4");
        assert_eq!((server.links_opened(), server.clears()), (2, 1));
        assert_eq!(*heard.locked(), ["*IDN?", "SLEEP?", "*IDN?", "ABC?"]);
    }

    #[test]
    fn an_instrument_without_vxi11_says_so() {
        let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let e = Vxi11Link::open_at("127.0.0.1", free, DEVICE, clock::system()).err().unwrap();
        assert!(e.contains("no VXI-11 core channel"), "{e}");
        let server = Server::start(answer, 1024);
        let e = Vxi11Link::open_at("127.0.0.1", server.portmap, "gpib0,5", clock::system()).err().unwrap();
        assert!(e.contains("invalid address"), "{e}");
    }

    #[test]
    fn port_mappers_answer_a_broadcast() {
        let server = Server::start(answer, 1024);
        let to = [std::net::SocketAddr::from(([127, 0, 0, 1], server.portmap_udp))];
        let found = rpc::broadcast_getport(&to, CORE, VERSION, Duration::from_millis(300)).unwrap();
        assert_eq!(found, vec![([127, 0, 0, 1].into(), server.core)]);
    }
}
