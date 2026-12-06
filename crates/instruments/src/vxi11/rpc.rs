//! ONC RPC (RFC 5531) as far as VXI-11 needs it: calls without authentication, over
//! TCP with record marking or as UDP datagrams, the port mapper's GETPORT, and XDR
//! (RFC 4506) for arguments and results. Written here from the RFCs.

use std::io::{ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs, UdpSocket};
use std::sync::Arc;
use std::time::Duration;

use crate::clock::Clock;
use crate::link::Fault;
use crate::link::stream::lost;

/// The port mapper's port.
pub const PORTMAP: u16 = 111;
pub const PORTMAP_PROGRAM: u32 = 100_000;
pub const PORTMAP_VERSION: u32 = 2;
pub const GETPORT: u32 = 3;
/// Protocol numbers the port mapper is asked about.
pub const TCP: u32 = 6;
pub const UDP: u32 = 17;

const CALL: u32 = 0;
const REPLY: u32 = 1;
const ACCEPTED: u32 = 0;
const SUCCESS: u32 = 0;
/// Answers to a call of a program the server does not have.
pub const PROGRAM_UNAVAILABLE: u32 = 1;
pub const PROCEDURE_UNAVAILABLE: u32 = 3;
/// The last fragment of a record.
const LAST: u32 = 0x8000_0000;
/// No record is taken longer than this; a longer length means the stream is out of step.
const LONGEST: usize = 64 << 20;
/// How long to wait before reading again when the socket had nothing.
const IDLE: Duration = Duration::from_millis(1);

/// XDR encoding: big-endian 32-bit words, byte strings padded to whole words.
#[derive(Default)]
pub struct Xdr(pub Vec<u8>);

impl Xdr {
    pub fn new() -> Xdr {
        Xdr(Vec::new())
    }

    pub fn u32(mut self, v: u32) -> Xdr {
        self.0.extend_from_slice(&v.to_be_bytes());
        self
    }

    pub fn i32(self, v: i32) -> Xdr {
        self.u32(v as u32)
    }

    pub fn bool(self, v: bool) -> Xdr {
        self.u32(v as u32)
    }

    /// Variable-length bytes (also a string).
    pub fn opaque(mut self, bytes: &[u8]) -> Xdr {
        self = self.u32(bytes.len() as u32);
        self.0.extend_from_slice(bytes);
        self.0.resize(self.0.len().next_multiple_of(4), 0);
        self
    }
}

/// Reading XDR.
pub struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

fn short() -> Fault {
    Fault::Failed("an RPC message ended too soon".into())
}

impl<'a> Reader<'a> {
    pub fn new(bytes: &'a [u8]) -> Reader<'a> {
        Reader { bytes, at: 0 }
    }

    pub fn u32(&mut self) -> Result<u32, Fault> {
        let word = self.bytes.get(self.at..self.at + 4).ok_or_else(short)?;
        self.at += 4;
        Ok(u32::from_be_bytes(word.try_into().unwrap()))
    }

    pub fn i32(&mut self) -> Result<i32, Fault> {
        self.u32().map(|v| v as i32)
    }

    pub fn bool(&mut self) -> Result<bool, Fault> {
        self.u32().map(|v| v != 0)
    }

    pub fn opaque(&mut self) -> Result<&'a [u8], Fault> {
        let len = self.u32()? as usize;
        let bytes = self.bytes.get(self.at..self.at + len).ok_or_else(short)?;
        self.at += len.next_multiple_of(4);
        Ok(bytes)
    }

    /// What has not been read.
    pub fn rest(&self) -> &'a [u8] {
        &self.bytes[self.at.min(self.bytes.len())..]
    }
}

/// A call without authentication.
pub fn call(xid: u32, program: u32, version: u32, procedure: u32, args: &[u8]) -> Vec<u8> {
    let mut m = Xdr::new().u32(xid).u32(CALL).u32(2).u32(program).u32(version).u32(procedure);
    // No credentials and no verifier.
    m = m.u32(0).u32(0).u32(0).u32(0);
    m.0.extend_from_slice(args);
    m.0
}

/// The results in a reply to call `xid`; `None` for a reply to another call.
pub fn results(reply: &[u8], xid: u32) -> Result<Option<&[u8]>, Fault> {
    let mut r = Reader::new(reply);
    if r.u32()? != xid {
        return Ok(None);
    }
    if r.u32()? != REPLY {
        return Err(Fault::Failed("an RPC message that is not a reply".into()));
    }
    if r.u32()? != ACCEPTED {
        return Err(Fault::Failed("the RPC call was refused".into()));
    }
    let _flavour = r.u32()?;
    r.opaque()?;
    match r.u32()? {
        SUCCESS => Ok(Some(r.rest())),
        PROGRAM_UNAVAILABLE => Err(Fault::Failed("the instrument has no such RPC program".into())),
        2 => Err(Fault::Failed("the instrument has another version of the RPC program".into())),
        PROCEDURE_UNAVAILABLE => Err(Fault::Failed("the instrument has no such RPC procedure".into())),
        4 => Err(Fault::Failed("the instrument could not read the RPC call".into())),
        n => Err(Fault::Failed(format!("RPC error {n}"))),
    }
}

/// A call as a server reads it.
#[derive(Debug)]
pub struct Call<'a> {
    pub xid: u32,
    pub program: u32,
    pub version: u32,
    pub procedure: u32,
    pub args: Reader<'a>,
}

impl std::fmt::Debug for Reader<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} bytes left", self.rest().len())
    }
}

/// Read a call (servers: the test servers here, and the mock scope).
pub fn read_call(message: &[u8]) -> Result<Call<'_>, Fault> {
    let mut r = Reader::new(message);
    let xid = r.u32()?;
    if r.u32()? != CALL || r.u32()? != 2 {
        return Err(Fault::Failed("not an RPC call".into()));
    }
    let (program, version, procedure) = (r.u32()?, r.u32()?, r.u32()?);
    for _ in 0..2 {
        r.u32()?;
        r.opaque()?;
    }
    Ok(Call { xid, program, version, procedure, args: r })
}

/// A server's reply: `results` if `status` is 0 (success), else nothing.
pub fn reply(xid: u32, status: u32, results: &[u8]) -> Vec<u8> {
    let mut m = Xdr::new().u32(xid).u32(REPLY).u32(ACCEPTED).u32(0).u32(0).u32(status);
    if status == SUCCESS {
        m.0.extend_from_slice(results);
    }
    m.0
}

/// One message as a single-fragment record, for TCP.
pub fn record(message: &[u8]) -> Vec<u8> {
    let mut r = (LAST | message.len() as u32).to_be_bytes().to_vec();
    r.extend_from_slice(message);
    r
}

/// Take one whole record out of what has arrived, joining its fragments.
pub fn take_record(arrived: &mut Vec<u8>) -> Result<Option<Vec<u8>>, Fault> {
    let mut at = 0;
    let mut body = Vec::new();
    loop {
        let Some(head) = arrived.get(at..at + 4) else { return Ok(None) };
        let head = u32::from_be_bytes(head.try_into().unwrap());
        let len = (head & !LAST) as usize;
        if body.len() + len > LONGEST {
            return Err(Fault::Failed("an RPC record too long to be one".into()));
        }
        let Some(fragment) = arrived.get(at + 4..at + 4 + len) else { return Ok(None) };
        body.extend_from_slice(fragment);
        at += 4 + len;
        if head & LAST != 0 {
            arrived.drain(..at);
            return Ok(Some(body));
        }
    }
}

/// An RPC client on one TCP connection.
pub struct Client {
    stream: TcpStream,
    clock: Arc<dyn Clock>,
    xid: u32,
    arrived: Vec<u8>,
}

impl Client {
    pub fn connect(host: &str, port: u16, clock: Arc<dyn Clock>) -> Result<Client, String> {
        let stream = crate::transport::reach(host, port)?;
        // Different from the last run's, so that late replies to it are not taken.
        let xid = (clock.unix() * 1000.0) as u64 as u32 ^ std::process::id().rotate_left(16);
        Ok(Client { stream, clock, xid, arrived: Vec::new() })
    }

    /// Call a procedure and wait for its results.
    pub fn call(
        &mut self,
        program: u32,
        version: u32,
        procedure: u32,
        args: &[u8],
        timeout: Duration,
    ) -> Result<Vec<u8>, Fault> {
        self.xid = self.xid.wrapping_add(1);
        let message = record(&call(self.xid, program, version, procedure, args));
        self.stream.write_all(&message).map_err(lost)?;
        let start = self.clock.now();
        let mut chunk = vec![0u8; 64 << 10];
        loop {
            while let Some(reply) = take_record(&mut self.arrived)? {
                if let Some(results) = results(&reply, self.xid)? {
                    return Ok(results.to_vec());
                }
            }
            if self.clock.since(start) >= timeout {
                return Err(Fault::Timeout);
            }
            match self.stream.read(&mut chunk) {
                Ok(0) => return Err(Fault::Lost("closed by the instrument".into())),
                Ok(n) => self.arrived.extend_from_slice(&chunk[..n]),
                Err(e) if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock | ErrorKind::Interrupted) => {
                    self.clock.sleep(IDLE)
                }
                Err(e) => return Err(lost(e)),
            }
        }
    }
}

fn getport_args(program: u32, version: u32) -> Vec<u8> {
    Xdr::new().u32(program).u32(version).u32(TCP).u32(0).0
}

fn port_from(results: &[u8]) -> Result<u16, Fault> {
    match Reader::new(results).u32()? {
        0 => Err(Fault::Failed("the instrument does not offer it (port mapper)".into())),
        p => u16::try_from(p).map_err(|_| Fault::Failed(format!("port mapper gave port {p}"))),
    }
}

/// The TCP port of an RPC program on `host`, asked of its port mapper (at `portmap`)
/// over TCP, else over UDP.
pub fn getport(
    host: &str,
    portmap: u16,
    program: u32,
    version: u32,
    clock: Arc<dyn Clock>,
    timeout: Duration,
) -> Result<u16, Fault> {
    let args = getport_args(program, version);
    match Client::connect(host, portmap, clock.clone()) {
        Ok(mut c) => port_from(&c.call(PORTMAP_PROGRAM, PORTMAP_VERSION, GETPORT, &args, timeout)?),
        Err(tcp) => {
            let to = (host, portmap).to_socket_addrs().map_err(|e| Fault::Failed(format!("{host}: {e}")))?;
            let mut why = Fault::Failed(tcp);
            for to in to {
                match udp_getport(to, &args, timeout) {
                    Ok(port) => return Ok(port),
                    Err(e) => why = e,
                }
            }
            Err(why)
        }
    }
}

fn udp_getport(to: SocketAddr, args: &[u8], timeout: Duration) -> Result<u16, Fault> {
    let any: SocketAddr =
        if to.is_ipv4() { ([0, 0, 0, 0], 0).into() } else { (std::net::Ipv6Addr::UNSPECIFIED, 0).into() };
    let socket = UdpSocket::bind(any).map_err(|e| Fault::Failed(e.to_string()))?;
    socket.set_read_timeout(Some(timeout.max(Duration::from_millis(1)))).map_err(|e| Fault::Failed(e.to_string()))?;
    let xid = std::process::id() ^ 0x5a5a_0000;
    let message = call(xid, PORTMAP_PROGRAM, PORTMAP_VERSION, GETPORT, args);
    // Connected, so that a closed port is reported at once.
    let no_mapper = |e: std::io::Error| Fault::Failed(format!("no port mapper at {to}: {e}"));
    socket.connect(to).and_then(|_| socket.send(&message)).map_err(no_mapper)?;
    let mut buffer = [0u8; 1500];
    loop {
        match socket.recv(&mut buffer) {
            Ok(n) => {
                if let Some(results) = results(&buffer[..n], xid)? {
                    return port_from(results);
                }
            }
            Err(e) if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock) => return Err(Fault::Timeout),
            Err(e) => return Err(no_mapper(e)),
        }
    }
}

/// Ask every port mapper that hears `to` (a broadcast address) for `program`: a
/// GETPORT datagram, then the hosts that answered with a port, until `wait` has passed.
pub fn broadcast_getport(
    to: &[SocketAddr],
    program: u32,
    version: u32,
    wait: Duration,
) -> Result<Vec<(std::net::IpAddr, u16)>, String> {
    let socket = UdpSocket::bind(("0.0.0.0", 0)).map_err(|e| e.to_string())?;
    socket.set_broadcast(true).map_err(|e| e.to_string())?;
    let xid = std::process::id() ^ 0xa5a5_0000;
    let message = call(xid, PORTMAP_PROGRAM, PORTMAP_VERSION, GETPORT, &getport_args(program, version));
    let mut sent = false;
    for address in to {
        sent |= socket.send_to(&message, address).is_ok();
    }
    if !sent {
        return Err("could not send the VXI-11 broadcast".into());
    }
    let start = std::time::Instant::now();
    let mut found = Vec::new();
    let mut buffer = [0u8; 1500];
    while let Some(left) = wait.checked_sub(start.elapsed()).filter(|d| !d.is_zero()) {
        socket.set_read_timeout(Some(left)).map_err(|e| e.to_string())?;
        match socket.recv_from(&mut buffer) {
            Ok((n, from)) => {
                if let Ok(Some(results)) = results(&buffer[..n], xid)
                    && let Ok(port) = port_from(results)
                    && !found.iter().any(|(ip, _)| *ip == from.ip())
                {
                    found.push((from.ip(), port));
                }
            }
            Err(e) if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock) => break,
            Err(e) => return Err(e.to_string()),
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xdr_pads_to_words_and_reads_back() {
        let m = Xdr::new().u32(7).i32(-1).bool(true).opaque(b"inst0").0;
        assert_eq!(m.len(), 4 + 4 + 4 + 4 + 8);
        let mut r = Reader::new(&m);
        assert_eq!(r.u32().unwrap(), 7);
        assert_eq!(r.i32().unwrap(), -1);
        assert!(r.bool().unwrap());
        assert_eq!(r.opaque().unwrap(), b"inst0");
        assert!(r.rest().is_empty());
        assert_eq!(r.u32(), Err(short()));
    }

    #[test]
    fn a_call_and_its_reply_go_round() {
        let c = call(9, 0x0607AF, 1, 10, &Xdr::new().u32(5).0);
        let mut read = read_call(&c).unwrap();
        assert_eq!((read.xid, read.program, read.version, read.procedure), (9, 0x0607AF, 1, 10));
        assert_eq!(read.args.u32().unwrap(), 5);
        let r = reply(9, SUCCESS, &Xdr::new().u32(42).0);
        assert_eq!(results(&r, 9).unwrap(), Some(&42u32.to_be_bytes()[..]));
        assert_eq!(results(&r, 8).unwrap(), None);
        assert!(results(&reply(9, PROGRAM_UNAVAILABLE, &[]), 9).is_err());
    }

    #[test]
    fn records_are_joined_from_fragments_and_wait_for_their_end() {
        let mut arrived = 3u32.to_be_bytes().to_vec();
        arrived.extend_from_slice(b"abc");
        arrived.extend_from_slice(&(LAST | 2).to_be_bytes());
        arrived.extend_from_slice(b"d");
        assert_eq!(take_record(&mut arrived).unwrap(), None);
        arrived.extend_from_slice(b"e");
        arrived.extend_from_slice(&record(b"next")[..3]);
        assert_eq!(take_record(&mut arrived).unwrap().unwrap(), b"abcde");
        assert_eq!(arrived.len(), 3);
        assert_eq!(take_record(&mut arrived).unwrap(), None);
    }
}
