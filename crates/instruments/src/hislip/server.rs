//! A small HiSLIP instrument on this computer, for tests (and the mock scope later):
//! one port for both channels, synchronized mode, one device (`hislip0`) answering
//! each message with what `answer` gives.

use std::collections::HashMap;
use std::io::Read;
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use super::*;

type Answer = Box<dyn FnMut(&[u8]) -> Option<Vec<u8>> + Send>;

#[derive(Default)]
struct State {
    /// The synchronous channel of each session, for its asynchronous one to answer on.
    sessions: HashMap<u32, TcpStream>,
    /// Type, control code and id of each data message received.
    received: Vec<(u8, u8, u32)>,
    connections: Vec<TcpStream>,
}

pub struct Server {
    pub port: u16,
    state: Arc<Mutex<State>>,
    clears: Arc<AtomicUsize>,
    opened: Arc<AtomicUsize>,
}

/// Read whole messages from a connection, blocking.
struct Reader {
    stream: TcpStream,
    arrived: Vec<u8>,
}

impl Reader {
    fn next(&mut self) -> Option<Message> {
        let mut chunk = [0u8; 8192];
        loop {
            if let Some(m) = take_message(&mut self.arrived).ok()? {
                return Some(m);
            }
            let n = self.stream.read(&mut chunk).ok().filter(|n| *n > 0)?;
            self.arrived.extend_from_slice(&chunk[..n]);
        }
    }
}

fn send(stream: &TcpStream, m: Message) -> Option<()> {
    let mut s = stream;
    std::io::Write::write_all(&mut s, &m.bytes()).ok()
}

impl Server {
    /// Start it; `most` is the longest message it takes, header included.
    pub fn start(answer: impl FnMut(&[u8]) -> Option<Vec<u8>> + Send + 'static, most: u64) -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let answer: Arc<Mutex<Answer>> = Arc::new(Mutex::new(Box::new(answer)));
        let state = Arc::new(Mutex::new(State::default()));
        let clears = Arc::new(AtomicUsize::new(0));
        let opened = Arc::new(AtomicUsize::new(0));
        let (s, c, o) = (state.clone(), clears.clone(), opened.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                s.lock().unwrap().connections.push(stream.try_clone().unwrap());
                let (s, c, o, answer) = (s.clone(), c.clone(), o.clone(), answer.clone());
                std::thread::spawn(move || {
                    let mut reader = Reader { stream: stream.try_clone().unwrap(), arrived: Vec::new() };
                    let Some(first) = reader.next() else { return };
                    match first.kind {
                        INITIALIZE => synchronous(reader, first, &s, &o, &answer, most),
                        ASYNC_INITIALIZE => asynchronous(reader, first, &s, &c, most),
                        _ => {}
                    }
                });
            }
        });
        Server { port, state, clears, opened }
    }

    /// Close every connection, as a network that drops would.
    pub fn cut(&self) {
        for stream in self.state.lock().unwrap().connections.drain(..) {
            let _ = stream.shutdown(Shutdown::Both);
        }
    }

    pub fn received(&self) -> Vec<(u8, u8, u32)> {
        self.state.lock().unwrap().received.clone()
    }

    pub fn clears(&self) -> usize {
        self.clears.load(Ordering::SeqCst)
    }

    pub fn sessions(&self) -> usize {
        self.opened.load(Ordering::SeqCst)
    }
}

fn synchronous(
    mut reader: Reader,
    first: Message,
    state: &Mutex<State>,
    opened: &AtomicUsize,
    answer: &Mutex<Answer>,
    most: u64,
) {
    let stream = reader.stream.try_clone().unwrap();
    if first.payload != DEVICE.as_bytes() {
        send(&stream, Message::new(FATAL_ERROR, 0, 0, b"no such device"));
        return;
    }
    let session = opened.fetch_add(1, Ordering::SeqCst) as u32 + 1;
    state.lock().unwrap().sessions.insert(session, stream.try_clone().unwrap());
    send(&stream, Message::new(INITIALIZE_RESPONSE, 0, (VERSION << 16) | session, &[]));
    let piece = (most as usize).saturating_sub(16).max(1);
    let mut incoming = Vec::new();
    while let Some(m) = reader.next() {
        match m.kind {
            DATA | DATA_END => {
                state.lock().unwrap().received.push((m.kind, m.control, m.parameter));
                incoming.extend_from_slice(&m.payload);
                if m.kind == DATA {
                    continue;
                }
                let message = std::mem::take(&mut incoming);
                let Some(reply) = (answer.lock().unwrap())(&message) else { continue };
                let mut pieces = reply.chunks(piece).peekable();
                while let Some(p) = pieces.next() {
                    let kind = if pieces.peek().is_none() { DATA_END } else { DATA };
                    send(&stream, Message::new(kind, 0, m.parameter, p));
                }
            }
            DEVICE_CLEAR_COMPLETE => {
                incoming.clear();
                send(&stream, Message::new(DEVICE_CLEAR_ACKNOWLEDGE, 0, 0, &[]));
            }
            _ => {
                send(&stream, Message::new(ERROR, 0, 0, b"unexpected message"));
            }
        }
    }
}

fn asynchronous(mut reader: Reader, first: Message, state: &Mutex<State>, clears: &AtomicUsize, most: u64) {
    let stream = reader.stream.try_clone().unwrap();
    if !state.lock().unwrap().sessions.contains_key(&first.parameter) {
        send(&stream, Message::new(FATAL_ERROR, 2, 0, b"no such session"));
        return;
    }
    send(&stream, Message::new(ASYNC_INITIALIZE_RESPONSE, 0, VENDOR as u32, &[]));
    while let Some(m) = reader.next() {
        let reply = match m.kind {
            ASYNC_MAXIMUM_MESSAGE_SIZE => Message::new(ASYNC_MAXIMUM_MESSAGE_SIZE_RESPONSE, 0, 0, &most.to_be_bytes()),
            ASYNC_DEVICE_CLEAR => {
                clears.fetch_add(1, Ordering::SeqCst);
                Message::new(ASYNC_DEVICE_CLEAR_ACKNOWLEDGE, 0, 0, &[])
            }
            ASYNC_STATUS_QUERY => Message::new(ASYNC_STATUS_RESPONSE, 0x10, 0, &[]),
            _ => Message::new(ERROR, 0, 0, b"unexpected message"),
        };
        send(&stream, reply);
    }
}
