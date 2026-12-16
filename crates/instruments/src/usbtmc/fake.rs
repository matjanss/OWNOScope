//! A USBTMC instrument for tests: the device side of the class (bulk headers, answers
//! cut into several, abort, clear, capabilities, the status byte), answering a few
//! SCPI questions. Clones share one instrument, so a test keeps a handle on what the
//! link was given.

use crate::lock::Locked;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use super::*;

#[derive(Default)]
struct State {
    packet: usize,
    /// The most data one answer carries before the next request is needed.
    most_per_answer: usize,
    interrupt: bool,
    /// The message being received, until its end.
    incoming: Vec<u8>,
    received: Vec<String>,
    /// What is to be answered, not yet asked for.
    outbox: Vec<u8>,
    /// The bytes of the answer being sent.
    transfer: VecDeque<u8>,
    /// Transfers put before the next answer: an old answer, an empty one.
    extra: VecDeque<Vec<u8>>,
    last_request_tag: u8,
    /// An answer is asked for but held back.
    held: bool,
    hold: bool,
    stall_out: bool,
    plugged: bool,
    block: Vec<u8>,
    settings: Vec<(String, String)>,
    status_byte: u8,
    notifications: VecDeque<Vec<u8>>,
    requests: Vec<(u8, u16)>,
    halts: Vec<Direction>,
    clear_pending: bool,
}

#[derive(Clone)]
pub struct FakeTmc(Arc<Mutex<State>>);

impl Default for FakeTmc {
    fn default() -> Self {
        FakeTmc::new()
    }
}

impl FakeTmc {
    pub fn new() -> FakeTmc {
        FakeTmc(Arc::new(Mutex::new(State {
            packet: 512,
            most_per_answer: 1 << 20,
            plugged: true,
            ..State::default()
        })))
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.locked()
    }

    pub fn with_packet(self, packet: usize) -> Self {
        self.state().packet = packet;
        self
    }

    pub fn with_most_per_answer(self, most: usize) -> Self {
        self.state().most_per_answer = most;
        self
    }

    pub fn with_interrupt(self, on: bool) -> Self {
        self.state().interrupt = on;
        self
    }

    /// The messages received, without their line feed.
    pub fn received(&self) -> Vec<String> {
        self.state().received.clone()
    }

    /// The class requests asked, with their `value` (the tag).
    pub fn requests(&self) -> Vec<(u8, u16)> {
        self.state().requests.clone()
    }

    pub fn halts_cleared(&self) -> Vec<Direction> {
        self.state().halts.clone()
    }

    pub fn last_request_tag(&self) -> u8 {
        self.state().last_request_tag
    }

    /// What `:WAV:DATA?` answers, as a block.
    pub fn set_block(&self, bytes: &[u8]) {
        self.state().block = bytes.to_vec();
    }

    pub fn set_status_byte(&self, b: u8) {
        self.state().status_byte = b;
    }

    /// Answers are not sent while this is on (the instrument is busy).
    pub fn hold_answers(&self, on: bool) {
        self.state().hold = on;
    }

    pub fn stall_next_out(&self) {
        self.state().stall_out = true;
    }

    /// An answer to a request given up on (tag 200) before the next answer.
    pub fn put_stale_answer(&self, data: &[u8]) {
        let mut t = header(DEV_DEP_MSG_IN, 200, data.len() as u32, EOM, 0).to_vec();
        t.extend_from_slice(data);
        t.resize(t.len().next_multiple_of(4), 0);
        self.state().extra.push_back(t);
    }

    /// An empty transfer before the next answer.
    pub fn put_empty_transfer(&self) {
        self.state().extra.push_back(Vec::new());
    }

    /// A notification on the interrupt endpoint (a service request: 0x81, then the
    /// status byte).
    pub fn notify(&self, bytes: &[u8]) {
        self.state().notifications.push_back(bytes.to_vec());
    }

    pub fn unplug(&self) {
        self.state().plugged = false;
    }

    pub fn plug_in(&self) {
        let mut s = self.state();
        s.plugged = true;
        s.incoming.clear();
        s.outbox.clear();
        s.transfer.clear();
    }
}

impl State {
    fn answer(&mut self, message: &str) {
        let message = message.trim_end_matches('\n');
        self.received.push(message.to_string());
        for command in message.split(';') {
            let command = command.trim();
            let answer: Vec<u8> = if command == "*IDN?" {
                b"FAKE,TMC1,0001,1.0".to_vec()
            } else if command == "*STB?" {
                self.status_byte.to_string().into_bytes()
            } else if command.eq_ignore_ascii_case(":WAV:DATA?") {
                crate::client::make_block(&self.block)
            } else if let Some(q) = command.strip_suffix('?') {
                let v = self.settings.iter().rev().find(|(k, _)| k == q).map_or("0", |(_, v)| v);
                v.as_bytes().to_vec()
            } else {
                if let Some((k, v)) = command.split_once(' ') {
                    self.settings.push((k.to_string(), v.to_string()));
                }
                continue;
            };
            self.outbox.extend_from_slice(&answer);
            self.outbox.push(b'\n');
        }
    }

    /// Start sending an answer to request `tag` of at most `most` bytes.
    fn start_answer(&mut self, tag: u8, most: usize) {
        let n = self.outbox.len().min(most).min(self.most_per_answer);
        let data: Vec<u8> = self.outbox.drain(..n).collect();
        let end = self.outbox.is_empty();
        let mut t = header(DEV_DEP_MSG_IN, tag, n as u32, if end { EOM } else { 0 }, 0).to_vec();
        t.extend_from_slice(&data);
        t.resize(t.len().next_multiple_of(4), 0);
        self.transfer = t.into();
    }
}

impl Bus for FakeTmc {
    fn endpoints(&self) -> Endpoints {
        let s = self.state();
        Endpoints {
            interface: 0,
            protocol: PROTOCOL_USB488,
            bulk_out: 0x01,
            bulk_in: 0x82,
            in_packet: s.packet,
            interrupt_in: s.interrupt.then_some(0x83),
        }
    }

    fn bulk_out(&mut self, data: &[u8], _timeout: Duration) -> Result<(), UsbFault> {
        let mut s = self.state();
        if !s.plugged {
            return Err(UsbFault::Gone("unplugged".into()));
        }
        if std::mem::take(&mut s.stall_out) {
            return Err(UsbFault::Stall);
        }
        assert!(data.len() >= HEADER && data.len().is_multiple_of(4), "a transfer of {} bytes", data.len());
        assert_eq!(data[1], !data[2], "tag and its inverse");
        assert_ne!(data[1], 0, "tag 0 is not allowed");
        let size = u32::from_le_bytes([data[4], data[5], data[6], data[7]]) as usize;
        match data[0] {
            DEV_DEP_MSG_OUT => {
                s.incoming.extend_from_slice(&data[HEADER..HEADER + size]);
                if data[8] & EOM != 0 {
                    let message = String::from_utf8_lossy(&std::mem::take(&mut s.incoming)).into_owned();
                    s.answer(&message);
                }
            }
            REQUEST_DEV_DEP_MSG_IN => {
                s.last_request_tag = data[1];
                if s.hold {
                    s.held = true;
                } else {
                    s.start_answer(data[1], size);
                }
            }
            id => panic!("message id {id}"),
        }
        Ok(())
    }

    fn bulk_in(&mut self, len: usize, _timeout: Duration) -> Result<Vec<u8>, UsbFault> {
        let mut s = self.state();
        if !s.plugged {
            return Err(UsbFault::Gone("unplugged".into()));
        }
        assert_eq!(len % s.packet, 0, "reads ask for whole packets");
        if let Some(t) = s.extra.pop_front() {
            return Ok(t);
        }
        if s.transfer.is_empty() {
            return Err(UsbFault::Timeout);
        }
        let n = s.transfer.len().min(len);
        Ok(s.transfer.drain(..n).collect())
    }

    fn interrupt_in(&mut self, _timeout: Duration) -> Result<Vec<u8>, UsbFault> {
        let mut s = self.state();
        assert!(s.interrupt, "no interrupt endpoint");
        s.notifications.pop_front().ok_or(UsbFault::Timeout)
    }

    fn control_in(
        &mut self,
        recipient: Recipient,
        request: u8,
        value: u16,
        index: u16,
        length: u16,
        _timeout: Duration,
    ) -> Result<Vec<u8>, UsbFault> {
        let mut s = self.state();
        if !s.plugged {
            return Err(UsbFault::Gone("unplugged".into()));
        }
        s.requests.push((request, value));
        let want = |r: Recipient, i: u16| {
            assert_eq!((recipient, index), (r, i), "request {request}");
        };
        let mut b = match request {
            GET_CAPABILITIES => {
                want(Recipient::Interface, 0);
                let mut b = vec![STATUS_SUCCESS, 0, 0x00, 0x01, 0, 0];
                b.resize(24, 0);
                b[12] = 0x00;
                b[13] = 0x01;
                b[14] = 0x04;
                b[15] = 0x08;
                b
            }
            INITIATE_ABORT_BULK_IN => {
                want(Recipient::Endpoint, 0x82);
                if s.held && value == u16::from(s.last_request_tag) {
                    s.held = false;
                    s.transfer.clear();
                    s.outbox.clear();
                    vec![STATUS_SUCCESS, value as u8]
                } else {
                    vec![STATUS_FAILED, value as u8]
                }
            }
            CHECK_ABORT_BULK_IN_STATUS => {
                want(Recipient::Endpoint, 0x82);
                vec![STATUS_SUCCESS, 0, 0, 0, 0, 0, 0, 0]
            }
            INITIATE_ABORT_BULK_OUT => {
                want(Recipient::Endpoint, 0x01);
                vec![STATUS_FAILED, value as u8]
            }
            CHECK_ABORT_BULK_OUT_STATUS => {
                want(Recipient::Endpoint, 0x01);
                vec![STATUS_SUCCESS, 0, 0, 0, 0, 0, 0, 0]
            }
            INITIATE_CLEAR => {
                want(Recipient::Interface, 0);
                s.incoming.clear();
                s.outbox.clear();
                s.transfer.clear();
                s.held = false;
                s.clear_pending = true;
                vec![STATUS_SUCCESS]
            }
            CHECK_CLEAR_STATUS => {
                want(Recipient::Interface, 0);
                if std::mem::take(&mut s.clear_pending) { vec![STATUS_PENDING, 0] } else { vec![STATUS_SUCCESS, 0] }
            }
            READ_STATUS_BYTE => {
                want(Recipient::Interface, 0);
                assert!((2..=127).contains(&value), "status tag {value}");
                let stb = s.status_byte;
                if s.interrupt {
                    s.notifications.push_back(vec![0x80 | value as u8, stb]);
                    vec![STATUS_SUCCESS, value as u8, 0]
                } else {
                    vec![STATUS_SUCCESS, value as u8, stb]
                }
            }
            _ => return Err(UsbFault::Stall),
        };
        b.truncate(length.into());
        Ok(b)
    }

    fn clear_halt(&mut self, which: Direction) -> Result<(), UsbFault> {
        self.state().halts.push(which);
        Ok(())
    }
}
