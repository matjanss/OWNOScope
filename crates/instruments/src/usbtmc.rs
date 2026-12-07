//! USBTMC (the USB Test and Measurement Class, with its USB488 subclass) behind
//! `MessageLink`: SCPI instruments plugged in by USB. Written here from the class
//! specification (USBTMC 1.0, USB488 1.0).
//!
//! Each message goes over the interface's bulk endpoints with a header of 12 bytes:
//! the message id, a tag (1 to 255) and its inverse, then the length and the
//! attributes (end of message). An answer is asked for with a request of its own that
//! carries a new tag; the instrument answers with the same tag, and with more answers
//! to more requests until one is marked as the end. Aborting a transfer, device clear,
//! the capabilities and the status byte are class requests on the control endpoint.
//!
//! The USB side is a `Bus`: `usb::TmcBus` (`nusb`, or the system's libusb on FreeBSD)
//! for a real instrument, `usbtmc::fake` in tests. On Linux the kernel's own driver
//! (`/dev/usbtmc*`) is detached while the program holds the instrument; the device
//! file stays usable as an address of its own (`transport::Address::File`).

#[cfg(any(test, feature = "fake"))]
pub mod fake;

use std::sync::Arc;
use std::time::Duration;

use crate::clock::Clock;
use crate::link::stream::without_line_end;
use crate::link::{Fault, MessageLink};

/// The interface class and subclass of a USBTMC interface; protocol 1 is USB488.
pub const CLASS: u8 = 0xFE;
pub const SUBCLASS: u8 = 0x03;
pub const PROTOCOL_USB488: u8 = 1;

/// Message ids of the bulk headers.
pub const DEV_DEP_MSG_OUT: u8 = 1;
pub const REQUEST_DEV_DEP_MSG_IN: u8 = 2;
pub const DEV_DEP_MSG_IN: u8 = 2;

/// Class requests on the control endpoint.
pub const INITIATE_ABORT_BULK_OUT: u8 = 1;
pub const CHECK_ABORT_BULK_OUT_STATUS: u8 = 2;
pub const INITIATE_ABORT_BULK_IN: u8 = 3;
pub const CHECK_ABORT_BULK_IN_STATUS: u8 = 4;
pub const INITIATE_CLEAR: u8 = 5;
pub const CHECK_CLEAR_STATUS: u8 = 6;
pub const GET_CAPABILITIES: u8 = 7;
/// USB488's request for the status byte.
pub const READ_STATUS_BYTE: u8 = 128;

/// What the class requests answer in their first byte.
pub const STATUS_SUCCESS: u8 = 0x01;
pub const STATUS_PENDING: u8 = 0x02;
pub const STATUS_FAILED: u8 = 0x80;
pub const STATUS_TRANSFER_NOT_IN_PROGRESS: u8 = 0x81;

/// The header's attribute bit for the end of a message.
pub const EOM: u8 = 0x01;
pub const HEADER: usize = 12;

/// The most a single message out carries; longer ones go in several.
pub const MOST_OUT: usize = 64 * 1024;
/// The most an answer is asked for at once; longer ones come in several.
pub const MOST_IN: u32 = 1024 * 1024;
/// One read of the IN endpoint asks for this much (rounded to whole packets).
const READ_CHUNK: usize = 64 * 1024;
/// How long a class request may take.
const CONTROL: Duration = Duration::from_secs(1);
/// How many times a pending abort or clear is asked about.
const PATIENCE: usize = 50;
/// How long between those questions.
const POLL: Duration = Duration::from_millis(10);

/// What went wrong on the USB side.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UsbFault {
    Timeout,
    /// The endpoint stalled (the device refused the transfer).
    Stall,
    /// The device is gone (unplugged).
    Gone(String),
    Other(String),
}

impl From<UsbFault> for Fault {
    fn from(f: UsbFault) -> Fault {
        match f {
            UsbFault::Timeout => Fault::Timeout,
            UsbFault::Stall => Fault::Failed("USBTMC: the instrument stalled the transfer".into()),
            UsbFault::Gone(why) => Fault::Lost(why),
            UsbFault::Other(why) => Fault::Failed(format!("USBTMC: {why}")),
        }
    }
}

/// Who a class request is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Recipient {
    Interface,
    Endpoint,
}

/// Which bulk endpoint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Out,
    In,
}

/// The endpoints of a claimed USBTMC interface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Endpoints {
    pub interface: u8,
    /// The interface's protocol: 1 for USB488.
    pub protocol: u8,
    pub bulk_out: u8,
    pub bulk_in: u8,
    /// The largest packet of the bulk IN endpoint.
    pub in_packet: usize,
    /// The interrupt IN endpoint, if it has one (USB488 sends the status byte there).
    pub interrupt_in: Option<u8>,
}

/// A claimed USBTMC interface: its bulk and interrupt endpoints and the control
/// endpoint's class requests (device to host).
pub trait Bus: Send {
    fn endpoints(&self) -> Endpoints;
    fn bulk_out(&mut self, data: &[u8], timeout: Duration) -> Result<(), UsbFault>;
    /// One transfer of at most `len` bytes (a multiple of the packet size).
    fn bulk_in(&mut self, len: usize, timeout: Duration) -> Result<Vec<u8>, UsbFault>;
    /// One transfer from the interrupt endpoint.
    fn interrupt_in(&mut self, timeout: Duration) -> Result<Vec<u8>, UsbFault>;
    /// A class request with data to the host: `index` is the interface or endpoint.
    fn control_in(
        &mut self,
        recipient: Recipient,
        request: u8,
        value: u16,
        index: u16,
        length: u16,
        timeout: Duration,
    ) -> Result<Vec<u8>, UsbFault>;
    /// Clear a stalled endpoint.
    fn clear_halt(&mut self, which: Direction) -> Result<(), UsbFault>;
}

impl<B: Bus + ?Sized> Bus for Box<B> {
    fn endpoints(&self) -> Endpoints {
        (**self).endpoints()
    }
    fn bulk_out(&mut self, data: &[u8], timeout: Duration) -> Result<(), UsbFault> {
        (**self).bulk_out(data, timeout)
    }
    fn bulk_in(&mut self, len: usize, timeout: Duration) -> Result<Vec<u8>, UsbFault> {
        (**self).bulk_in(len, timeout)
    }
    fn interrupt_in(&mut self, timeout: Duration) -> Result<Vec<u8>, UsbFault> {
        (**self).interrupt_in(timeout)
    }
    fn control_in(
        &mut self,
        recipient: Recipient,
        request: u8,
        value: u16,
        index: u16,
        length: u16,
        timeout: Duration,
    ) -> Result<Vec<u8>, UsbFault> {
        (**self).control_in(recipient, request, value, index, length, timeout)
    }
    fn clear_halt(&mut self, which: Direction) -> Result<(), UsbFault> {
        (**self).clear_halt(which)
    }
}

/// Which instrument: vendor and product id, its serial number (any with those ids
/// when there is none) and the USBTMC interface (the first when none is given).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub vendor: u16,
    pub product: u16,
    pub serial: Option<String>,
    pub interface: Option<u8>,
}

impl Target {
    /// `scpi:usbtmc:1ab1:04ce[:serial][@interface]`.
    pub fn connection(&self) -> String {
        let mut s = format!("scpi:usbtmc:{:04x}:{:04x}", self.vendor, self.product);
        if let Some(serial) = &self.serial {
            s += &format!(":{serial}");
        }
        if let Some(i) = self.interface {
            s += &format!("@{i}");
        }
        s
    }

    /// What follows `usbtmc:` in a connection string.
    pub fn parse(text: &str) -> Result<Target, String> {
        let bad = || format!("usbtmc:{text}: expected vendor:product[:serial] in hexadecimal, as 1ab1:04ce");
        let (rest, interface) = match text.rsplit_once('@') {
            Some((rest, i)) => (rest, Some(i.parse().map_err(|_| format!("usbtmc:{text}: bad interface number"))?)),
            None => (text, None),
        };
        let mut parts = rest.splitn(3, ':');
        let id =
            |p: Option<&str>| p.and_then(|p| u16::from_str_radix(p.trim_start_matches("0x"), 16).ok()).ok_or_else(bad);
        let vendor = id(parts.next())?;
        let product = id(parts.next())?;
        let serial = parts.next().filter(|s| !s.is_empty()).map(str::to_string);
        Ok(Target { vendor, product, serial, interface })
    }

    /// From a VISA resource name's parts after `USB[n]::`:
    /// `vendor::product::serial[::interface]::INSTR` (ids in decimal or with 0x).
    pub fn from_visa(parts: &[&str]) -> Option<Target> {
        let id = |p: &str| match p.strip_prefix("0x").or_else(|| p.strip_prefix("0X")) {
            Some(hex) => u16::from_str_radix(hex, 16).ok(),
            None => p.parse().ok(),
        };
        let (vendor, product, serial, interface) = match parts {
            [v, p, s, class] if class.eq_ignore_ascii_case("INSTR") => (v, p, s, None),
            [v, p, s, i, class] if class.eq_ignore_ascii_case("INSTR") => (v, p, s, Some(i.parse().ok()?)),
            _ => return None,
        };
        Some(Target { vendor: id(vendor)?, product: id(product)?, serial: Some(serial.to_string()), interface })
    }

    /// Whether a device with these ids and serial number is this one.
    pub fn matches(&self, vendor: u16, product: u16, serial: Option<&str>) -> bool {
        vendor == self.vendor
            && product == self.product
            && self.serial.as_deref().is_none_or(|want| serial.is_some_and(|s| s == want))
    }
}

/// A USBTMC instrument that is plugged in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub target: Target,
    /// The maker and product as the device names itself, where the system tells.
    pub name: Option<String>,
    /// USB488 (protocol 1) rather than plain USBTMC.
    pub usb488: bool,
}

/// A bulk header: id, tag, its inverse, then eight bytes that depend on the id.
pub fn header(id: u8, tag: u8, size: u32, attributes: u8, term: u8) -> [u8; HEADER] {
    let s = size.to_le_bytes();
    [id, tag, !tag, 0, s[0], s[1], s[2], s[3], attributes, term, 0, 0]
}

/// A message out: header, data, and zeros up to a multiple of four bytes.
pub fn message_out(tag: u8, data: &[u8], end: bool) -> Vec<u8> {
    let mut v = header(DEV_DEP_MSG_OUT, tag, data.len() as u32, if end { EOM } else { 0 }, 0).to_vec();
    v.extend_from_slice(data);
    v.resize(v.len().next_multiple_of(4), 0);
    v
}

/// The header of an answer: its tag, how many bytes it carries and its attributes.
pub fn parse_in_header(b: &[u8]) -> Result<(u8, u32, u8), String> {
    if b.len() < HEADER {
        return Err(format!("an answer of {} bytes, shorter than its header", b.len()));
    }
    if b[0] != DEV_DEP_MSG_IN {
        return Err(format!("an answer with message id {} where {DEV_DEP_MSG_IN} was expected", b[0]));
    }
    if b[1] != !b[2] {
        return Err(format!("an answer whose tag {} does not match its inverse {}", b[1], b[2]));
    }
    Ok((b[1], u32::from_le_bytes([b[4], b[5], b[6], b[7]]), b[8]))
}

/// What GET_CAPABILITIES tells.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Capabilities {
    /// bcdUSBTMC, as 0x0100.
    pub version: u16,
    pub talk_only: bool,
    pub listen_only: bool,
    /// Takes a character that ends an answer (not used here).
    pub term_char: bool,
    /// USB488: bcdUSB488, 0 for a plain USBTMC device.
    pub usb488: u16,
    pub scpi: bool,
}

impl Capabilities {
    pub fn parse(b: &[u8]) -> Option<Capabilities> {
        if b.len() < 6 || b[0] != STATUS_SUCCESS {
            return None;
        }
        let usb488 = if b.len() >= 16 { u16::from_le_bytes([b[12], b[13]]) } else { 0 };
        Some(Capabilities {
            version: u16::from_le_bytes([b[2], b[3]]),
            talk_only: b[4] & 0x02 != 0,
            listen_only: b[4] & 0x01 != 0,
            term_char: b[5] & 0x01 != 0,
            usb488,
            scpi: b.len() >= 16 && b[15] & 0x08 != 0,
        })
    }
}

/// Opens the instrument again after it was lost.
pub type Reopen<B> = Box<dyn FnMut() -> Result<B, String> + Send>;

/// A USBTMC instrument as a `MessageLink`.
pub struct UsbtmcLink<B: Bus> {
    bus: B,
    clock: Arc<dyn Clock>,
    name: String,
    endpoints: Endpoints,
    capabilities: Option<Capabilities>,
    /// The last bulk tag used (1 to 255).
    tag: u8,
    /// The last tag of READ_STATUS_BYTE (2 to 127).
    status_tag: u8,
    reopen: Option<Reopen<B>>,
}

impl<B: Bus> UsbtmcLink<B> {
    /// Start talking to a claimed interface; `name` is its connection string.
    pub fn new(bus: B, clock: Arc<dyn Clock>, name: String) -> UsbtmcLink<B> {
        let endpoints = bus.endpoints();
        let mut link =
            UsbtmcLink { bus, clock, name, endpoints, capabilities: None, tag: 0, status_tag: 1, reopen: None };
        link.capabilities = link.ask_capabilities();
        link
    }

    /// How to open it again when it is lost (unplugged and plugged in again).
    pub fn reopen_with(mut self, reopen: Reopen<B>) -> Self {
        self.reopen = Some(reopen);
        self
    }

    pub fn capabilities(&self) -> Option<Capabilities> {
        self.capabilities
    }

    pub fn bus(&mut self) -> &mut B {
        &mut self.bus
    }

    fn ask_capabilities(&mut self) -> Option<Capabilities> {
        let index = u16::from(self.endpoints.interface);
        let b = self.bus.control_in(Recipient::Interface, GET_CAPABILITIES, 0, index, 0x18, CONTROL).ok()?;
        Capabilities::parse(&b)
    }

    fn next_tag(&mut self) -> u8 {
        self.tag = if self.tag == 255 { 1 } else { self.tag + 1 };
        self.tag
    }

    /// A class request; its first byte is the status.
    fn control(&mut self, recipient: Recipient, request: u8, value: u16, length: u16) -> Result<Vec<u8>, Fault> {
        let index = match recipient {
            Recipient::Interface => u16::from(self.endpoints.interface),
            Recipient::Endpoint if matches!(request, INITIATE_ABORT_BULK_OUT | CHECK_ABORT_BULK_OUT_STATUS) => {
                u16::from(self.endpoints.bulk_out)
            }
            Recipient::Endpoint => u16::from(self.endpoints.bulk_in),
        };
        let b = self.bus.control_in(recipient, request, value, index, length, CONTROL)?;
        if b.is_empty() {
            return Err(Fault::Failed(format!("USBTMC: request {request} answered with nothing")));
        }
        Ok(b)
    }

    /// Read the IN endpoint until a short transfer, throwing it away.
    fn drain(&mut self) {
        let len = self.read_len();
        for _ in 0..PATIENCE {
            match self.bus.bulk_in(len, POLL) {
                Ok(b) if b.len() == len => {}
                _ => return,
            }
        }
    }

    fn read_len(&self) -> usize {
        let packet = self.endpoints.in_packet.max(1);
        READ_CHUNK.next_multiple_of(packet)
    }

    /// After an answer did not come: tell the instrument to drop it.
    fn abort_in(&mut self, tag: u8) {
        let Ok(b) = self.control(Recipient::Endpoint, INITIATE_ABORT_BULK_IN, u16::from(tag), 2) else { return };
        if b[0] != STATUS_SUCCESS {
            // Nothing in progress (FAILED) or the answer had gone already.
            return;
        }
        self.drain();
        for _ in 0..PATIENCE {
            match self.control(Recipient::Endpoint, CHECK_ABORT_BULK_IN_STATUS, 0, 8) {
                Ok(b) if b[0] == STATUS_PENDING => {
                    if b.get(1).is_some_and(|f| f & 1 != 0) {
                        self.drain();
                    } else {
                        self.clock.sleep(POLL);
                    }
                }
                _ => return,
            }
        }
    }

    /// After a message did not go out: tell the instrument to drop what came of it.
    fn abort_out(&mut self, tag: u8) {
        let Ok(b) = self.control(Recipient::Endpoint, INITIATE_ABORT_BULK_OUT, u16::from(tag), 2) else { return };
        if b[0] == STATUS_SUCCESS {
            for _ in 0..PATIENCE {
                match self.control(Recipient::Endpoint, CHECK_ABORT_BULK_OUT_STATUS, 0, 8) {
                    Ok(b) if b[0] == STATUS_PENDING => self.clock.sleep(POLL),
                    _ => break,
                }
            }
        }
        let _ = self.bus.clear_halt(Direction::Out);
    }

    /// A bulk transfer out; a stalled endpoint is cleared, a timeout aborted.
    fn out(&mut self, data: &[u8], tag: u8, timeout: Duration) -> Result<(), Fault> {
        match self.bus.bulk_out(data, timeout) {
            Ok(()) => Ok(()),
            Err(UsbFault::Timeout) => {
                self.abort_out(tag);
                Err(Fault::Timeout)
            }
            Err(UsbFault::Stall) => {
                let _ = self.bus.clear_halt(Direction::Out);
                Err(UsbFault::Stall.into())
            }
            Err(e) => Err(e.into()),
        }
    }

    /// A bulk transfer in; as `out`.
    fn read_in(&mut self, tag: u8, timeout: Duration) -> Result<Vec<u8>, Fault> {
        let len = self.read_len();
        match self.bus.bulk_in(len, timeout) {
            Ok(b) => Ok(b),
            Err(UsbFault::Timeout) => {
                self.abort_in(tag);
                Err(Fault::Timeout)
            }
            Err(UsbFault::Stall) => {
                let _ = self.bus.clear_halt(Direction::In);
                Err(UsbFault::Stall.into())
            }
            Err(e) => Err(e.into()),
        }
    }

    /// One answer to one request: its data and whether it ends the message.
    fn one_answer(&mut self, tag: u8, timeout: Duration) -> Result<(Vec<u8>, bool), Fault> {
        let start = self.clock.now();
        let left = |link: &Self| timeout.saturating_sub(link.clock.since(start));
        // Answers to requests given up on earlier (another tag) and empty transfers
        // that end one exactly at a packet's end are passed over.
        let mut passed = 0;
        let (size, attributes, mut data) = loop {
            passed += 1;
            if passed > PATIENCE || passed > 1 && left(self).is_zero() {
                return Err(Fault::Timeout);
            }
            let b = self.read_in(tag, left(self))?;
            if b.is_empty() {
                continue;
            }
            let (got, size, attributes) = parse_in_header(&b).map_err(|e| Fault::Failed(format!("USBTMC: {e}")))?;
            if got == tag {
                break (size as usize, attributes, b[HEADER..].to_vec());
            }
            // The rest of that old answer, if it did not fit in one read.
            let mut seen = b.len() - HEADER;
            while seen < size as usize {
                let more = self.read_in(tag, left(self))?;
                if more.is_empty() {
                    break;
                }
                seen += more.len();
            }
        };
        while data.len() < size {
            let more = self.read_in(tag, left(self))?;
            if more.is_empty() {
                return Err(Fault::Failed(format!("USBTMC: an answer ended after {} of {size} bytes", data.len())));
            }
            data.extend_from_slice(&more);
        }
        // What is left is the padding to four bytes.
        data.truncate(size);
        Ok((data, attributes & EOM != 0))
    }

    /// The status byte (`*STB?` without a message), asked with USB488's request; on
    /// an instrument with an interrupt endpoint it comes from there.
    pub fn status_byte(&mut self) -> Result<u8, Fault> {
        self.status_tag = if self.status_tag >= 127 { 2 } else { self.status_tag + 1 };
        let tag = self.status_tag;
        let b = self.control(Recipient::Interface, READ_STATUS_BYTE, u16::from(tag), 3)?;
        if b[0] != STATUS_SUCCESS {
            return Err(Fault::Failed(format!("USBTMC: the status byte was refused (status {:#04x})", b[0])));
        }
        if self.endpoints.interrupt_in.is_none() {
            return b.get(2).copied().ok_or_else(|| Fault::Failed("USBTMC: no status byte in the answer".into()));
        }
        let start = self.clock.now();
        while self.clock.since(start) < CONTROL {
            let n = self.bus.interrupt_in(CONTROL.saturating_sub(self.clock.since(start)))?;
            // Other notifications (service requests) have their top bit set and another tag.
            if n.len() >= 2 && n[0] == 0x80 | tag {
                return Ok(n[1]);
            }
        }
        Err(Fault::Timeout)
    }
}

impl<B: Bus> MessageLink for UsbtmcLink<B> {
    fn send(&mut self, message: &[u8], timeout: Duration) -> Result<(), Fault> {
        // The header marks the end; the line feed is the standard's end of a program
        // message, which instruments that read up to one also need.
        let mut all = message.to_vec();
        all.push(b'\n');
        let start = self.clock.now();
        let mut pieces = all.chunks(MOST_OUT).peekable();
        while let Some(piece) = pieces.next() {
            let tag = self.next_tag();
            let transfer = message_out(tag, piece, pieces.peek().is_none());
            self.out(&transfer, tag, timeout.saturating_sub(self.clock.since(start)))?;
        }
        Ok(())
    }

    fn receive(&mut self, timeout: Duration) -> Result<Vec<u8>, Fault> {
        let start = self.clock.now();
        let mut message = Vec::new();
        loop {
            let left = timeout.saturating_sub(self.clock.since(start));
            let tag = self.next_tag();
            let request = header(REQUEST_DEV_DEP_MSG_IN, tag, MOST_IN, 0, 0);
            self.out(&request, tag, left)?;
            let (data, end) = self.one_answer(tag, timeout.saturating_sub(self.clock.since(start)))?;
            message.extend_from_slice(&data);
            if end {
                return Ok(without_line_end(message));
            }
            if self.clock.since(start) >= timeout {
                return Err(Fault::Timeout);
            }
        }
    }

    /// Device clear: INITIATE_CLEAR, waiting until it is done, then the OUT
    /// endpoint's halt cleared, as the class asks.
    fn clear(&mut self) -> Result<(), Fault> {
        let b = self.control(Recipient::Interface, INITIATE_CLEAR, 0, 1)?;
        if b[0] != STATUS_SUCCESS {
            return Err(Fault::Failed(format!("USBTMC: device clear refused (status {:#04x})", b[0])));
        }
        let mut done = false;
        for _ in 0..PATIENCE {
            let b = self.control(Recipient::Interface, CHECK_CLEAR_STATUS, 0, 2)?;
            if b[0] != STATUS_PENDING {
                done = b[0] == STATUS_SUCCESS;
                break;
            }
            if b.get(1).is_some_and(|f| f & 1 != 0) {
                self.drain();
            } else {
                self.clock.sleep(POLL);
            }
        }
        self.bus.clear_halt(Direction::Out)?;
        if done { Ok(()) } else { Err(Fault::Failed("USBTMC: device clear did not finish".into())) }
    }

    fn reconnect(&mut self) -> Result<(), Fault> {
        let Some(reopen) = self.reopen.as_mut() else {
            return Err(Fault::Failed("this connection cannot be opened again".into()));
        };
        let bus = reopen().map_err(Fault::Lost)?;
        // The old interface is released as it is dropped.
        self.bus = bus;
        self.endpoints = self.bus.endpoints();
        self.tag = 0;
        self.capabilities = self.ask_capabilities();
        Ok(())
    }

    fn status_byte(&mut self) -> Result<u8, Fault> {
        UsbtmcLink::status_byte(self)
    }

    fn describe(&self) -> String {
        let e = &self.endpoints;
        let kind = match self.capabilities {
            Some(c) if c.usb488 != 0 => "USB488",
            _ if e.protocol == PROTOCOL_USB488 => "USB488",
            _ => "USBTMC",
        };
        format!(
            "{} ({kind}, interface {}, endpoints out {:#04x} in {:#04x}, {}-byte packets)",
            self.name, e.interface, e.bulk_out, e.bulk_in, e.in_packet
        )
    }
}

#[cfg(test)]
mod tests {
    use super::fake::FakeTmc;
    use super::*;
    use crate::clock;
    use crate::scpi::Scpi;

    const WAIT: Duration = Duration::from_secs(2);

    fn link(fake: &FakeTmc) -> UsbtmcLink<FakeTmc> {
        UsbtmcLink::new(fake.clone(), clock::Stepping::new(0.0), "scpi:usbtmc:1234:5678".into())
    }

    #[test]
    fn headers_are_laid_out_as_the_class_says() {
        assert_eq!(
            message_out(1, b"*IDN?\n", true),
            [1, 1, 0xFE, 0, 6, 0, 0, 0, 1, 0, 0, 0, b'*', b'I', b'D', b'N', b'?', b'\n', 0, 0]
        );
        assert_eq!(message_out(7, b"ABCD", false).len(), 16);
        assert_eq!(header(REQUEST_DEV_DEP_MSG_IN, 2, 0x0010_0000, 0, 0), [2, 2, 0xFD, 0, 0, 0, 0x10, 0, 0, 0, 0, 0]);
        assert_eq!(parse_in_header(&[2, 9, 0xF6, 0, 5, 0, 0, 0, 1, 0, 0, 0]), Ok((9, 5, 1)));
        assert!(parse_in_header(&[2, 9, 0xF5, 0, 5, 0, 0, 0, 1, 0, 0, 0]).is_err());
        assert!(parse_in_header(&[1, 9, 0xF6, 0, 5, 0, 0, 0, 1, 0, 0, 0]).is_err());
        assert!(parse_in_header(&[2, 9]).is_err());
    }

    #[test]
    fn targets_are_written_and_read() {
        let t = Target { vendor: 0x1ab1, product: 0x04ce, serial: Some("DS1ZA1234".into()), interface: None };
        assert_eq!(t.connection(), "scpi:usbtmc:1ab1:04ce:DS1ZA1234");
        assert_eq!(Target::parse("1ab1:04ce:DS1ZA1234").unwrap(), t);
        let any = Target::parse("0x0699:0368@1").unwrap();
        assert_eq!(any, Target { vendor: 0x0699, product: 0x0368, serial: None, interface: Some(1) });
        assert_eq!(any.connection(), "scpi:usbtmc:0699:0368@1");
        assert!(Target::parse("1ab1").is_err());
        assert!(Target::parse("zz:04ce").is_err());
        assert!(t.matches(0x1ab1, 0x04ce, Some("DS1ZA1234")));
        assert!(!t.matches(0x1ab1, 0x04ce, Some("other")));
        assert!(!t.matches(0x1ab1, 0x04ce, None));
        assert!(any.matches(0x0699, 0x0368, None));
        assert_eq!(Target::from_visa(&["0x1AB1", "0x04CE", "DS1ZA1234", "INSTR"]), Some(t));
        assert_eq!(
            Target::from_visa(&["1689", "872", "C01", "0", "INSTR"]),
            Some(Target { vendor: 1689, product: 872, serial: Some("C01".into()), interface: Some(0) })
        );
        assert_eq!(Target::from_visa(&["0x1AB1", "0x04CE", "DS1ZA1234", "RAW"]), None);
    }

    #[test]
    fn a_query_goes_out_and_its_answer_comes_back() {
        let fake = FakeTmc::new();
        let mut scpi = Scpi::new(link(&fake), clock::Stepping::new(0.0));
        let id = scpi.identify().unwrap();
        assert_eq!((id.maker.as_str(), id.model.as_str()), ("FAKE", "TMC1"));
        scpi.write(":CHAN1:SCAL 0.5").unwrap();
        assert_eq!(scpi.query(":CHAN1:SCAL?").unwrap(), "0.5");
        assert_eq!(fake.received(), ["*IDN?", ":CHAN1:SCAL 0.5", ":CHAN1:SCAL?"]);
        let caps = scpi.link().capabilities().unwrap();
        assert_eq!((caps.version, caps.usb488, caps.scpi), (0x0100, 0x0100, true));
        assert!(scpi.link().describe().contains("USB488"));
    }

    #[test]
    fn long_answers_come_in_pieces_and_long_messages_go_in_pieces() {
        for packet in [64, 512] {
            let fake = FakeTmc::new().with_packet(packet).with_most_per_answer(1000);
            let mut scpi = Scpi::new(link(&fake), clock::Stepping::new(0.0));
            // Line feeds inside a block do not end it; sizes on and off packet ends.
            for n in [0, 1, 51, 52, 500, 1000, 4096, 100_000] {
                let bytes: Vec<u8> = (0..n).map(|i| (i % 251) as u8 ^ 0x0A).collect();
                fake.set_block(&bytes);
                assert_eq!(scpi.query_block(":WAV:DATA?").unwrap(), bytes, "{n} bytes, {packet}-byte packets");
            }
            let long = format!(":DATA {}", "x".repeat(3 * MOST_OUT + 5));
            scpi.write(&long).unwrap();
            assert_eq!(fake.received().last().unwrap(), &long);
        }
    }

    #[test]
    fn answers_to_earlier_requests_and_empty_transfers_are_passed_over() {
        let fake = FakeTmc::new();
        let mut link = link(&fake);
        link.send(b"*IDN?", WAIT).unwrap();
        fake.put_stale_answer(b"old\n");
        fake.put_empty_transfer();
        assert_eq!(link.receive(WAIT).unwrap(), b"FAKE,TMC1,0001,1.0");
    }

    #[test]
    fn an_answer_that_does_not_come_is_aborted() {
        let fake = FakeTmc::new();
        let mut link = link(&fake);
        fake.hold_answers(true);
        link.send(b"*IDN?", WAIT).unwrap();
        assert_eq!(link.receive(WAIT), Err(Fault::Timeout));
        let tag = fake.last_request_tag();
        assert!(fake.requests().contains(&(INITIATE_ABORT_BULK_IN, u16::from(tag))), "{:?}", fake.requests());
        assert!(fake.requests().iter().any(|r| r.0 == CHECK_ABORT_BULK_IN_STATUS));
        // The instrument dropped the answer; the next question works.
        fake.hold_answers(false);
        link.send(b"*IDN?", WAIT).unwrap();
        assert_eq!(link.receive(WAIT).unwrap(), b"FAKE,TMC1,0001,1.0");
    }

    #[test]
    fn a_stalled_message_out_clears_the_endpoint() {
        let fake = FakeTmc::new();
        let mut link = link(&fake);
        fake.stall_next_out();
        assert!(matches!(link.send(b"*RST", WAIT), Err(Fault::Failed(_))));
        assert_eq!(fake.halts_cleared(), [Direction::Out]);
        link.send(b"*IDN?", WAIT).unwrap();
        assert_eq!(link.receive(WAIT).unwrap(), b"FAKE,TMC1,0001,1.0");
    }

    #[test]
    fn device_clear_waits_until_it_is_done() {
        let fake = FakeTmc::new();
        let mut link = link(&fake);
        link.send(b"*IDN?", WAIT).unwrap();
        link.clear().unwrap();
        let asked: Vec<u8> = fake.requests().iter().map(|r| r.0).filter(|&r| r != GET_CAPABILITIES).collect();
        // The fake says "pending" once.
        assert_eq!(asked, [INITIATE_CLEAR, CHECK_CLEAR_STATUS, CHECK_CLEAR_STATUS]);
        assert_eq!(fake.halts_cleared(), [Direction::Out]);
        // The answer waiting was thrown away.
        fake.hold_answers(true);
        assert_eq!(link.receive(WAIT), Err(Fault::Timeout));
    }

    #[test]
    fn the_status_byte_is_read_with_and_without_an_interrupt_endpoint() {
        for interrupt in [false, true] {
            let fake = FakeTmc::new().with_interrupt(interrupt);
            fake.set_status_byte(0x50);
            let mut scpi = Scpi::new(link(&fake), clock::Stepping::new(0.0));
            assert_eq!(scpi.status_byte().unwrap(), 0x50, "interrupt endpoint {interrupt}");
            let tags: Vec<u16> = fake.requests().iter().filter(|r| r.0 == READ_STATUS_BYTE).map(|r| r.1).collect();
            assert_eq!(tags, [2]);
            assert_eq!(scpi.status_byte().unwrap(), 0x50);
        }
    }

    #[test]
    fn a_service_request_before_the_status_byte_is_passed_over() {
        let fake = FakeTmc::new().with_interrupt(true);
        fake.set_status_byte(0x40);
        fake.notify(&[0x81, 0x60]);
        assert_eq!(link(&fake).status_byte().unwrap(), 0x40);
    }

    #[test]
    fn the_client_opens_an_unplugged_instrument_again_and_asks_once_more() {
        let fake = FakeTmc::new();
        let again = fake.clone();
        let link = link(&fake).reopen_with(Box::new(move || {
            again.plug_in();
            Ok(again.clone())
        }));
        let mut scpi = Scpi::new(link, clock::Stepping::new(0.0));
        fake.unplug();
        assert_eq!(scpi.query("*IDN?").unwrap(), "FAKE,TMC1,0001,1.0");
    }

    #[test]
    fn an_unplugged_instrument_is_lost_and_opened_again() {
        let fake = FakeTmc::new();
        let again = fake.clone();
        let mut link = link(&fake).reopen_with(Box::new(move || {
            again.plug_in();
            Ok(again.clone())
        }));
        fake.unplug();
        assert!(matches!(link.send(b"*IDN?", WAIT), Err(Fault::Lost(_))));
        link.reconnect().unwrap();
        link.send(b"*IDN?", WAIT).unwrap();
        assert_eq!(link.receive(WAIT).unwrap(), b"FAKE,TMC1,0001,1.0");
    }
}
