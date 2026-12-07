//! HiSLIP (IVI-6.1, the High-Speed LAN Instrument Protocol) behind `MessageLink`: two
//! TCP connections to port 4880, the synchronous channel for the messages and the
//! asynchronous one for device clear and the status byte. Each message has a header
//! of 16 bytes: `HS`, its type, a control code, a 32-bit parameter and a 64-bit
//! payload length. Written here from the specification (version 1.0 of the protocol;
//! encrypted connections of 2.0 are not offered).

#[cfg(any(test, feature = "fake"))]
pub mod server;

use std::io::{ErrorKind, Read, Write};
use std::net::TcpStream;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::clock::Clock;
use crate::link::stream::{lost, without_line_end};
use crate::link::{Fault, MessageLink};

/// The port HiSLIP instruments listen on.
pub const PORT: u16 = 4880;
/// The device most instruments are.
pub const DEVICE: &str = "hislip0";

pub const INITIALIZE: u8 = 0;
pub const INITIALIZE_RESPONSE: u8 = 1;
pub const FATAL_ERROR: u8 = 2;
pub const ERROR: u8 = 3;
pub const DATA: u8 = 6;
pub const DATA_END: u8 = 7;
pub const DEVICE_CLEAR_COMPLETE: u8 = 8;
pub const DEVICE_CLEAR_ACKNOWLEDGE: u8 = 9;
pub const INTERRUPTED: u8 = 13;
pub const ASYNC_INTERRUPTED: u8 = 14;
pub const ASYNC_MAXIMUM_MESSAGE_SIZE: u8 = 15;
pub const ASYNC_MAXIMUM_MESSAGE_SIZE_RESPONSE: u8 = 16;
pub const ASYNC_INITIALIZE: u8 = 17;
pub const ASYNC_INITIALIZE_RESPONSE: u8 = 18;
pub const ASYNC_DEVICE_CLEAR: u8 = 19;
pub const ASYNC_SERVICE_REQUEST: u8 = 20;
pub const ASYNC_STATUS_QUERY: u8 = 21;
pub const ASYNC_STATUS_RESPONSE: u8 = 22;
pub const ASYNC_DEVICE_CLEAR_ACKNOWLEDGE: u8 = 23;

/// Protocol version 1.0, in the upper half of `Initialize`'s parameter.
const VERSION: u32 = 0x0100;
/// Our vendor id: two letters.
pub const VENDOR: u16 = u16::from_be_bytes(*b"OW");
/// The first message id of a session and after a device clear.
pub const FIRST_ID: u32 = 0xFFFF_FF00;
/// The longest message we take.
const MOST_TAKEN: u64 = 64 << 20;
const HEADER: usize = 16;
/// How long opening, a device clear and the status byte may take.
const SETUP: Duration = Duration::from_secs(3);
/// How long a read waits before the link looks at its clock again.
const READ_STEP: Duration = Duration::from_millis(20);
const IDLE: Duration = Duration::from_millis(1);

/// One HiSLIP message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub kind: u8,
    pub control: u8,
    pub parameter: u32,
    pub payload: Vec<u8>,
}

impl Message {
    pub fn new(kind: u8, control: u8, parameter: u32, payload: &[u8]) -> Message {
        Message { kind, control, parameter, payload: payload.to_vec() }
    }

    pub fn bytes(&self) -> Vec<u8> {
        let mut b = Vec::with_capacity(HEADER + self.payload.len());
        b.extend_from_slice(b"HS");
        b.push(self.kind);
        b.push(self.control);
        b.extend_from_slice(&self.parameter.to_be_bytes());
        b.extend_from_slice(&(self.payload.len() as u64).to_be_bytes());
        b.extend_from_slice(&self.payload);
        b
    }
}

/// Take one whole message out of what has arrived.
pub fn take_message(arrived: &mut Vec<u8>) -> Result<Option<Message>, Fault> {
    if arrived.len() < HEADER {
        return Ok(None);
    }
    if &arrived[..2] != b"HS" {
        return Err(Fault::Lost("HiSLIP: a message without its HS prologue".into()));
    }
    let length = u64::from_be_bytes(arrived[8..16].try_into().unwrap());
    if length > MOST_TAKEN {
        return Err(Fault::Lost(format!("HiSLIP: a message of {length} bytes")));
    }
    let end = HEADER + length as usize;
    if arrived.len() < end {
        return Ok(None);
    }
    let parameter = u32::from_be_bytes(arrived[4..8].try_into().unwrap());
    let message = Message::new(arrived[2], arrived[3], parameter, &arrived[HEADER..end]);
    arrived.drain(..end);
    Ok(Some(message))
}

/// One of the two connections.
pub struct Channel {
    stream: TcpStream,
    arrived: Vec<u8>,
}

impl Channel {
    pub fn new(stream: TcpStream) -> Channel {
        Channel { stream, arrived: Vec::new() }
    }

    pub fn send(&mut self, message: &Message) -> Result<(), Fault> {
        self.stream.write_all(&message.bytes()).map_err(lost)
    }

    /// The next message, waiting until `deadline` on `clock`.
    pub fn next(&mut self, clock: &dyn Clock, deadline: Instant) -> Result<Message, Fault> {
        let mut chunk = vec![0u8; 64 << 10];
        loop {
            if let Some(m) = take_message(&mut self.arrived)? {
                return match m.kind {
                    FATAL_ERROR => Err(Fault::Lost(format!(
                        "HiSLIP fatal error {}: {}",
                        m.control,
                        String::from_utf8_lossy(&m.payload)
                    ))),
                    _ => Ok(m),
                };
            }
            if clock.now() >= deadline {
                return Err(Fault::Timeout);
            }
            match self.stream.read(&mut chunk) {
                Ok(0) => return Err(Fault::Lost("closed by the instrument".into())),
                Ok(n) => self.arrived.extend_from_slice(&chunk[..n]),
                Err(e) if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock | ErrorKind::Interrupted) => {
                    clock.sleep(IDLE)
                }
                Err(e) => return Err(lost(e)),
            }
        }
    }

    /// The next message, which must be of type `kind`.
    fn expect(&mut self, kind: u8, clock: &dyn Clock, deadline: Instant) -> Result<Message, Fault> {
        let m = self.next(clock, deadline)?;
        match m.kind {
            k if k == kind => Ok(m),
            ERROR => Err(error(&m)),
            k => Err(Fault::Failed(format!("HiSLIP: message {k} where {kind} was expected"))),
        }
    }
}

fn error(m: &Message) -> Fault {
    Fault::Failed(format!("HiSLIP error {}: {}", m.control, String::from_utf8_lossy(&m.payload)))
}

/// The name a HiSLIP instrument is saved under.
pub fn connection(host: &str, port: u16, device: &str) -> String {
    let host = if host.contains(':') { format!("[{host}]") } else { host.to_string() };
    match port {
        PORT => format!("scpi:hislip:{host}:{device}"),
        port => format!("scpi:hislip:{host}:{port}:{device}"),
    }
}

/// A HiSLIP session with one device.
pub struct HislipLink {
    host: String,
    port: u16,
    device: String,
    clock: Arc<dyn Clock>,
    sync: Channel,
    asynchronous: Channel,
    /// The id of the next message sent.
    id: u32,
    /// A whole answer has come since the last message was sent (RMT delivered).
    delivered: bool,
    /// The most payload bytes the instrument takes in one message.
    most: usize,
    /// The instrument asked for overlapped mode.
    pub overlapped: bool,
}

impl HislipLink {
    pub fn open(host: &str, port: u16, device: &str, clock: Arc<dyn Clock>) -> Result<HislipLink, String> {
        let name = connection(host, port, device);
        let opened = HislipLink::start(host, port, device, clock);
        opened.map_err(|e| format!("{name}: {e}"))
    }

    fn start(host: &str, port: u16, device: &str, clock: Arc<dyn Clock>) -> Result<HislipLink, Fault> {
        let reach = || {
            let s = crate::transport::reach(host, port).map_err(Fault::Failed)?;
            s.set_read_timeout(Some(READ_STEP)).map_err(|e| Fault::Failed(e.to_string()))?;
            Ok::<_, Fault>(Channel::new(s))
        };
        let deadline = clock.now() + SETUP;
        let mut sync = reach()?;
        sync.send(&Message::new(INITIALIZE, 0, (VERSION << 16) | VENDOR as u32, device.as_bytes()))?;
        let answer = sync.expect(INITIALIZE_RESPONSE, &*clock, deadline)?;
        let overlapped = answer.control & 1 != 0;
        let session = answer.parameter & 0xFFFF;
        let mut asynchronous = reach()?;
        asynchronous.send(&Message::new(ASYNC_INITIALIZE, 0, session, &[]))?;
        asynchronous.expect(ASYNC_INITIALIZE_RESPONSE, &*clock, deadline)?;
        asynchronous.send(&Message::new(ASYNC_MAXIMUM_MESSAGE_SIZE, 0, 0, &MOST_TAKEN.to_be_bytes()))?;
        let most = asynchronous.expect(ASYNC_MAXIMUM_MESSAGE_SIZE_RESPONSE, &*clock, deadline)?;
        let most = most.payload.get(..8).map(|b| u64::from_be_bytes(b.try_into().unwrap()));
        // The instrument's limit is for the whole message, header included.
        let most = most.map_or(1 << 20, |m| m.saturating_sub(HEADER as u64).clamp(256, 1 << 30)) as usize;
        Ok(HislipLink {
            host: host.into(),
            port,
            device: device.into(),
            clock,
            sync,
            asynchronous,
            id: FIRST_ID,
            delivered: false,
            most,
            overlapped,
        })
    }

    /// The status byte, asked over the asynchronous channel.
    pub fn status_byte(&mut self) -> Result<u8, Fault> {
        let last = self.id.wrapping_sub(2);
        self.asynchronous.send(&Message::new(ASYNC_STATUS_QUERY, self.delivered as u8, last, &[]))?;
        self.delivered = false;
        let deadline = self.clock.now() + SETUP;
        Ok(self.asynchronous.expect(ASYNC_STATUS_RESPONSE, &*self.clock, deadline)?.control)
    }
}

impl MessageLink for HislipLink {
    fn send(&mut self, message: &[u8], _timeout: Duration) -> Result<(), Fault> {
        // DataEnd marks the end; the line feed is the standard's end of a program
        // message, which instruments that read up to one also need.
        let mut all = message.to_vec();
        all.push(b'\n');
        let mut pieces = all.chunks(self.most).peekable();
        while let Some(piece) = pieces.next() {
            let kind = if pieces.peek().is_none() { DATA_END } else { DATA };
            self.sync.send(&Message::new(kind, self.delivered as u8, self.id, piece))?;
            self.delivered = false;
            self.id = self.id.wrapping_add(2);
        }
        Ok(())
    }

    fn receive(&mut self, timeout: Duration) -> Result<Vec<u8>, Fault> {
        let deadline = self.clock.now() + timeout;
        let mut answer = Vec::new();
        loop {
            let m = self.sync.next(&*self.clock, deadline)?;
            match m.kind {
                DATA => answer.extend_from_slice(&m.payload),
                DATA_END => {
                    answer.extend_from_slice(&m.payload);
                    self.delivered = true;
                    return Ok(without_line_end(answer));
                }
                ERROR => return Err(error(&m)),
                // An answer cut short by a new message (overlapped mode): what came is dropped.
                INTERRUPTED => answer.clear(),
                _ => {}
            }
        }
    }

    fn clear(&mut self) -> Result<(), Fault> {
        let deadline = self.clock.now() + SETUP;
        self.asynchronous.send(&Message::new(ASYNC_DEVICE_CLEAR, 0, 0, &[]))?;
        let features = loop {
            let m = self.asynchronous.next(&*self.clock, deadline)?;
            match m.kind {
                ASYNC_DEVICE_CLEAR_ACKNOWLEDGE => break m.control,
                ERROR => return Err(error(&m)),
                // Service requests and the like are not waited for.
                _ => {}
            }
        };
        self.sync.send(&Message::new(DEVICE_CLEAR_COMPLETE, features, 0, &[]))?;
        // Answers already on their way are thrown away.
        loop {
            let m = self.sync.next(&*self.clock, deadline)?;
            if m.kind == DEVICE_CLEAR_ACKNOWLEDGE {
                self.overlapped = m.control & 1 != 0;
                break;
            }
        }
        self.id = FIRST_ID;
        self.delivered = false;
        Ok(())
    }

    fn reconnect(&mut self) -> Result<(), Fault> {
        *self = HislipLink::open(&self.host, self.port, &self.device, self.clock.clone()).map_err(Fault::Lost)?;
        Ok(())
    }

    fn status_byte(&mut self) -> Result<u8, Fault> {
        HislipLink::status_byte(self)
    }

    fn describe(&self) -> String {
        connection(&self.host, self.port, &self.device)
    }
}

#[cfg(test)]
mod tests {
    use super::server::Server;
    use super::*;
    use crate::clock;
    use crate::scpi::Scpi;

    fn answer(message: &[u8]) -> Option<Vec<u8>> {
        let text = String::from_utf8_lossy(message);
        match text.trim_end() {
            "*IDN?" => Some(b"OWNO,HiSLIP test,2,0.1\n".to_vec()),
            "BLOCK?" => {
                let mut block = b"#43000".to_vec();
                block.extend((0..3000).map(|i| (i % 253) as u8));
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
    fn a_message_is_its_header_and_payload() {
        let m = Message::new(DATA_END, 1, FIRST_ID, b"*IDN?");
        let mut bytes = m.bytes();
        assert_eq!(&bytes[..4], b"HS\x07\x01");
        assert_eq!(bytes.len(), 16 + 5);
        bytes.extend_from_slice(b"HS");
        assert_eq!(take_message(&mut bytes).unwrap(), Some(m));
        assert_eq!(take_message(&mut bytes).unwrap(), None);
        assert!(take_message(&mut b"XS\x07\x01000000000000".to_vec()).is_err());
    }

    #[test]
    fn messages_go_both_ways_in_pieces_the_instrument_takes() {
        // At most 1000 bytes a message, header included.
        let server = Server::start(answer, 1000);
        let mut link = HislipLink::open("127.0.0.1", server.port, DEVICE, clock::system()).unwrap();
        assert_eq!(link.describe(), format!("scpi:hislip:127.0.0.1:{}:hislip0", server.port));
        link.send(b"*IDN?", WAIT).unwrap();
        assert_eq!(link.receive(WAIT).unwrap(), b"OWNO,HiSLIP test,2,0.1");
        let long = format!("{}?", "A".repeat(2500));
        link.send(long.as_bytes(), WAIT).unwrap();
        assert_eq!(link.receive(WAIT).unwrap(), b"2501");
        let mut scpi = Scpi::new(link, clock::system());
        let block = scpi.query_block("BLOCK?").unwrap();
        assert_eq!(block.len(), 3000);
        assert_eq!(block[2999], (2999 % 253) as u8);
        assert_eq!(scpi.link().status_byte().unwrap(), 0x10);
        // Ids go up by two from 0xFFFFFF00, also over pieces; RMT delivered is set on
        // the first message after each whole answer.
        let seen = server.received();
        assert_eq!(seen[0], (DATA_END, 0, FIRST_ID));
        assert_eq!(seen[1], (DATA, 1, FIRST_ID + 2));
        assert_eq!(seen[2], (DATA, 0, FIRST_ID + 4));
        assert_eq!(seen[3], (DATA_END, 0, FIRST_ID + 6));
        assert_eq!(seen[4], (DATA_END, 1, FIRST_ID + 8));
    }

    #[test]
    fn no_answer_is_a_timeout_and_clear_throws_away_what_is_coming() {
        let server = Server::start(answer, 1 << 20);
        let mut link = HislipLink::open("127.0.0.1", server.port, DEVICE, clock::system()).unwrap();
        link.send(b"SLEEP?", WAIT).unwrap();
        assert_eq!(link.receive(Duration::from_millis(150)), Err(Fault::Timeout));
        // The answer is on its way when the clear comes.
        link.send(b"*IDN?", WAIT).unwrap();
        std::thread::sleep(Duration::from_millis(50));
        link.clear().unwrap();
        assert_eq!(server.clears(), 1);
        assert_eq!(link.receive(Duration::from_millis(100)), Err(Fault::Timeout));
        link.send(b"AB?", WAIT).unwrap();
        assert_eq!(link.receive(WAIT).unwrap(), b"3");
        assert_eq!(server.received().last().unwrap().2, FIRST_ID, "ids start again after a clear");
    }

    #[test]
    fn a_dropped_connection_is_opened_again_and_errors_are_told() {
        let server = Server::start(answer, 1 << 20);
        let link = HislipLink::open("127.0.0.1", server.port, DEVICE, clock::system()).unwrap();
        let mut scpi = Scpi::new(link, clock::system());
        assert_eq!(scpi.query("AB?").unwrap(), "3");
        server.cut();
        assert_eq!(scpi.query("ABC?").unwrap(), "4");
        assert_eq!(server.sessions(), 2);
        let e = HislipLink::open("127.0.0.1", server.port, "hislip7", clock::system()).err().unwrap();
        assert!(e.contains("no such device"), "{e}");
    }
}
