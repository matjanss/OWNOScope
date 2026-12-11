//! Messages over a byte stream: SCPI over a raw socket or a serial line, where a line
//! feed ends a message. An IEEE 488.2 block (`#<n><length><bytes>`) may hold line
//! feeds; its bytes are counted, not searched.

use std::io::{ErrorKind, Read, Write};
use std::sync::Arc;
use std::time::Duration;

use super::{Fault, MessageLink};
use crate::clock::Clock;

/// Opens the stream again after it was lost.
pub type Reopen<S> = Box<dyn FnMut() -> Result<S, String> + Send>;

/// How long to wait before reading again when the stream had nothing. Streams that
/// wait themselves (a socket's or a serial port's read timeout) make it a short extra.
const IDLE: Duration = Duration::from_millis(1);
/// Bytes asked for at the first read of a message; more as it grows.
const FIRST_READ: usize = 4096;
/// Most bytes asked for at one read.
const MOST_READ: usize = 256 * 1024;
/// Most room made at once for a block, on the word of its header; a longer one grows
/// as it comes.
const MOST_RESERVED: usize = 64 << 20;

pub struct StreamLink<S> {
    stream: S,
    clock: Arc<dyn Clock>,
    /// Put after each message sent: `\n`, or `\r\n` for instruments that want it.
    pub end: &'static [u8],
    /// The first `filled` bytes have arrived; the rest is room to read into.
    received: Vec<u8>,
    filled: usize,
    /// How far the search for the message's end has got.
    search: Search,
    reopen: Option<Reopen<S>>,
    /// Called on the stream when an answer did not come in time.
    on_timeout: Option<fn(&S)>,
    name: String,
}

impl<S: Read + Write + Send> StreamLink<S> {
    pub fn new(stream: S, clock: Arc<dyn Clock>, name: impl Into<String>) -> Self {
        StreamLink {
            stream,
            clock,
            end: b"\n",
            received: Vec::new(),
            filled: 0,
            search: Search::default(),
            reopen: None,
            on_timeout: None,
            name: name.into(),
        }
    }

    /// How to open the stream again when it is lost.
    pub fn reopen_with(mut self, reopen: Reopen<S>) -> Self {
        self.reopen = Some(reopen);
        self
    }

    /// What to do to the stream when an answer does not come in time.
    pub fn on_timeout(mut self, act: fn(&S)) -> Self {
        self.on_timeout = Some(act);
        self
    }

    pub fn with_end(mut self, end: &'static [u8]) -> Self {
        self.end = end;
        self
    }

    pub fn stream(&mut self) -> &mut S {
        &mut self.stream
    }

    /// Forget what has arrived.
    fn empty(&mut self) {
        self.received = Vec::new();
        self.filled = 0;
        self.search = Search::default();
    }

    /// The first message of what has arrived, if it is complete. It is given the
    /// buffer it was read into: only what came after it is copied.
    fn take_message(&mut self) -> Option<Vec<u8>> {
        let end = self.search.end(&self.received[..self.filled])?;
        let mut message = std::mem::take(&mut self.received);
        message.truncate(self.filled);
        self.received = message.split_off(end + 1);
        self.filled = self.received.len();
        message.pop();
        drop_return(&mut message, self.search.after_block);
        self.search = Search::default();
        // A short answer does not keep the room made for reading it.
        if message.capacity() > 2 * message.len() + 64 {
            message.shrink_to_fit();
        }
        Some(message)
    }

    /// Make room for the next read: up to the end of the block that is coming, or
    /// else as much again as has arrived.
    fn make_room(&mut self) {
        let more = match self.search.block_end(self.filled) {
            Some(end) => {
                // The block and the CR and line feed after it, in one piece.
                let whole = end.saturating_add(2);
                if whole <= MOST_RESERVED {
                    self.received.reserve_exact(whole.saturating_sub(self.received.len()));
                }
                (whole - self.filled).min(MOST_READ)
            }
            None => self.filled.clamp(FIRST_READ, MOST_READ),
        };
        // Only what is new is cleared.
        if self.received.len() < self.filled + more {
            self.received.resize(self.filled + more, 0);
        }
    }
}

/// Where the message in `bytes` ends (the index of its line feed), if it is complete.
pub fn message_end(bytes: &[u8]) -> Option<usize> {
    ends(bytes).map(|(end, _)| end)
}

/// The index of the message's line feed, and where its last block ends: a carriage
/// return before that is a block's byte, not part of the message's end.
fn ends(bytes: &[u8]) -> Option<(usize, usize)> {
    let mut search = Search::default();
    search.end(bytes).map(|end| (end, search.after_block))
}

/// The search for a message's end, taken up where it stopped when more bytes have
/// come, so that a long message is looked through only once.
#[derive(Clone, Copy)]
struct Search {
    /// The next byte to look at; beyond what has arrived while a block is coming.
    at: usize,
    /// At the start of a value, where a block may begin.
    at_start: bool,
    /// Where the last block ends.
    after_block: usize,
}

impl Default for Search {
    fn default() -> Self {
        Search { at: 0, at_start: true, after_block: 0 }
    }
}

impl Search {
    /// The index of the line feed that ends the message, if `bytes` has it. `bytes`
    /// begins as it did the time before.
    fn end(&mut self, bytes: &[u8]) -> Option<usize> {
        while self.at < bytes.len() {
            let i = self.at;
            match bytes[i] {
                b'\n' => return Some(i),
                b'#' if self.at_start => match bytes.get(i + 1)? {
                    // `#0`: a block of unknown length; on a stream it ends at the line feed.
                    b'0' => {
                        self.at_start = false;
                        self.at += 2;
                        continue;
                    }
                    d @ b'1'..=b'9' => {
                        let digits = (d - b'0') as usize;
                        let length = bytes.get(i + 2..i + 2 + digits)?;
                        let length: usize = std::str::from_utf8(length).ok()?.parse().ok()?;
                        self.at += 2 + digits + length;
                        self.after_block = self.at;
                        self.at_start = false;
                        continue;
                    }
                    // `#H1F` and the like are numbers.
                    _ => self.at_start = false,
                },
                b',' | b';' => self.at_start = true,
                b' ' | b'\t' | b'\r' => {}
                _ => self.at_start = false,
            }
            self.at += 1;
        }
        None
    }

    /// Where the block ends that is still coming, or whose line end is, with
    /// `arrived` bytes in hand.
    fn block_end(&self, arrived: usize) -> Option<usize> {
        (self.after_block > 0 && self.after_block + 2 > arrived).then_some(self.after_block)
    }
}

/// A message from a transport that marks its ends itself (VXI-11, HiSLIP, USBTMC),
/// without the line feed instruments still put after it (and a CR before that). A line
/// feed that is a block's last byte stays.
pub fn without_line_end(mut message: Vec<u8>) -> Vec<u8> {
    if message.last() == Some(&b'\n')
        && let Some((_, kept)) = ends(&message)
    {
        message.pop();
        drop_return(&mut message, kept);
    }
    message
}

/// A carriage return at the end, unless it is a block's last byte (before `kept`).
fn drop_return(message: &mut Vec<u8>, kept: usize) {
    if message.len() > kept && message.last() == Some(&b'\r') {
        message.pop();
    }
}

pub(crate) fn lost(e: std::io::Error) -> Fault {
    match e.kind() {
        ErrorKind::BrokenPipe
        | ErrorKind::ConnectionReset
        | ErrorKind::ConnectionAborted
        | ErrorKind::NotConnected
        | ErrorKind::UnexpectedEof => Fault::Lost(e.to_string()),
        // The other side takes nothing more (the socket's write timeout).
        ErrorKind::TimedOut | ErrorKind::WouldBlock => Fault::Timeout,
        // An unplugged USB serial adapter.
        _ if cfg!(unix) && matches!(e.raw_os_error(), Some(5 | 19)) => Fault::Lost(e.to_string()),
        _ => Fault::Failed(e.to_string()),
    }
}

impl<S: Read + Write + Send> MessageLink for StreamLink<S> {
    fn send(&mut self, message: &[u8], _timeout: Duration) -> Result<(), Fault> {
        let mut all = Vec::with_capacity(message.len() + self.end.len());
        all.extend_from_slice(message);
        all.extend_from_slice(self.end);
        self.stream.write_all(&all).and_then(|_| self.stream.flush()).map_err(lost)
    }

    fn receive(&mut self, timeout: Duration) -> Result<Vec<u8>, Fault> {
        let start = self.clock.now();
        loop {
            if let Some(message) = self.take_message() {
                return Ok(message);
            }
            if self.clock.since(start) >= timeout {
                if let Some(act) = self.on_timeout {
                    act(&self.stream);
                }
                return Err(Fault::Timeout);
            }
            self.make_room();
            match self.stream.read(&mut self.received[self.filled..]) {
                Ok(0) => return Err(Fault::Lost("closed by the other side".into())),
                Ok(n) => self.filled += n,
                Err(e) if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock | ErrorKind::Interrupted) => {
                    self.clock.sleep(IDLE)
                }
                Err(e) => return Err(lost(e)),
            }
        }
    }

    fn clear(&mut self) -> Result<(), Fault> {
        self.empty();
        Ok(())
    }

    /// Nothing: what has arrived of a late answer is kept, so that the rest of it is
    /// not taken for messages of its own.
    fn recover(&mut self) -> Result<(), Fault> {
        Ok(())
    }

    fn reconnect(&mut self) -> Result<(), Fault> {
        let reopen =
            self.reopen.as_mut().ok_or_else(|| Fault::Failed(format!("{} cannot be opened again", self.name)))?;
        self.stream = reopen().map_err(Fault::Lost)?;
        self.empty();
        Ok(())
    }

    fn describe(&self) -> String {
        self.name.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::Stepping;

    #[test]
    fn a_line_feed_ends_a_message_but_not_inside_a_block() {
        assert_eq!(message_end(b"1.5\n"), Some(3));
        assert_eq!(message_end(b"1.5"), None);
        // Four bytes, the second a line feed.
        assert_eq!(message_end(b"#14a\nbc\n"), Some(7));
        assert_eq!(message_end(b"#14a\nb"), None);
        assert_eq!(message_end(b"#2"), None);
        // After a comma, a block may start again.
        assert_eq!(message_end(b"1,#12\n\n\n"), Some(7));
        // Inside a word, # is a character.
        assert_eq!(message_end(b"\"a#1\"\n"), Some(5));
        assert_eq!(message_end(b"#HFF\n"), Some(4));
        assert_eq!(message_end(b"#0ab\n"), Some(4));
    }

    #[test]
    fn only_a_line_end_outside_a_block_is_taken_off() {
        assert_eq!(without_line_end(b"1.5\r\n".to_vec()), b"1.5");
        assert_eq!(without_line_end(b"1.5".to_vec()), b"1.5");
        assert_eq!(without_line_end(b"#11\n".to_vec()), b"#11\n");
        assert_eq!(without_line_end(b"#11\n\n".to_vec()), b"#11\n");
        // A block's last byte may be a carriage return.
        assert_eq!(without_line_end(b"#12a\r\n".to_vec()), b"#12a\r");
        assert_eq!(without_line_end(b"#12a\r\r\n".to_vec()), b"#12a\r");
    }

    /// Bytes that arrive in pieces of three.
    struct Pieces(Vec<u8>, Vec<u8>);
    impl Read for Pieces {
        fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
            if self.0.is_empty() {
                return Err(ErrorKind::TimedOut.into());
            }
            let n = self.0.len().min(3).min(b.len());
            b[..n].copy_from_slice(&self.0[..n]);
            self.0.drain(..n);
            Ok(n)
        }
    }
    impl Write for Pieces {
        fn write(&mut self, d: &[u8]) -> std::io::Result<usize> {
            self.1.extend_from_slice(d);
            Ok(d.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn messages_are_put_together_and_time_out_on_the_clock() {
        let clock = Stepping::new(0.0);
        let mut link =
            StreamLink::new(Pieces(b"one\r\n#15\n\n\n\n\n\n#12a\r\n".to_vec(), vec![]), clock.clone(), "test")
                .with_end(b"\r\n");
        link.send(b"*IDN?", Duration::from_secs(1)).unwrap();
        assert_eq!(link.stream().1, b"*IDN?\r\n");
        assert_eq!(link.receive(Duration::from_secs(1)).unwrap(), b"one");
        assert_eq!(link.receive(Duration::from_secs(1)).unwrap(), b"#15\n\n\n\n\n");
        // Its last byte a carriage return, kept.
        assert_eq!(link.receive(Duration::from_secs(1)).unwrap(), b"#12a\r");
        assert_eq!(link.receive(Duration::from_secs(1)), Err(Fault::Timeout));
        assert!(clock.passed() >= Duration::from_secs(1));
        assert!(matches!(link.reconnect(), Err(Fault::Failed(_))));
    }

    /// A stream that has everything there at once, and counts the reads.
    struct AtOnce {
        bytes: std::io::Cursor<Vec<u8>>,
        reads: usize,
    }
    impl Read for AtOnce {
        fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
            self.reads += 1;
            self.bytes.read(b)
        }
    }
    impl Write for AtOnce {
        fn write(&mut self, d: &[u8]) -> std::io::Result<usize> {
            Ok(d.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_big_block_is_read_in_large_pieces_into_the_message_itself() {
        let mut block = b"#810000000".to_vec();
        block.extend((0..10_000_000u32).map(|i| i as u8));
        let mut sent = block.clone();
        sent.extend_from_slice(b"\r\nnext\n");
        let stream = AtOnce { bytes: std::io::Cursor::new(sent), reads: 0 };
        let mut link = StreamLink::new(stream, Stepping::new(0.0), "test");
        let message = link.receive(Duration::from_secs(1)).unwrap();
        assert_eq!(message, block);
        // Room made once from the header, with nothing much to spare.
        assert!(message.capacity() < block.len() + 100, "{}", message.capacity());
        let reads = link.stream().reads;
        assert!(reads < 50, "{reads} reads");
        // What came with it is the next message, which keeps no spare room.
        let next = link.receive(Duration::from_secs(1)).unwrap();
        assert_eq!(next, b"next");
        assert!(next.capacity() < 100);
    }

    #[test]
    fn a_long_answer_of_numbers_and_a_header_that_lies() {
        // Numbers with commas, longer than several reads, and a block after them.
        let mut numbers = "1.25,".repeat(300_000).into_bytes();
        numbers.extend_from_slice(b"#3200");
        numbers.extend([b'\n'; 200]);
        let mut sent = numbers.clone();
        sent.extend_from_slice(b"\n#9999999999abc");
        let stream = AtOnce { bytes: std::io::Cursor::new(sent), reads: 0 };
        let mut link = StreamLink::new(stream, Stepping::new(0.0), "test");
        assert_eq!(link.receive(Duration::from_secs(1)).unwrap(), numbers);
        // A block far longer than what comes: no such room is made for it.
        assert!(matches!(link.receive(Duration::from_secs(1)), Err(Fault::Lost(_))));
        assert!(link.received.capacity() < MOST_RESERVED);
        link.clear().unwrap();
        assert_eq!(link.filled, 0);
    }

    #[test]
    fn a_line_end_that_comes_after_its_block_moves_nothing() {
        /// Gives the pieces one at a time.
        struct Parts(std::collections::VecDeque<Vec<u8>>);
        impl Read for Parts {
            fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
                let Some(part) = self.0.front_mut() else { return Ok(0) };
                let n = part.len().min(b.len());
                b[..n].copy_from_slice(&part[..n]);
                part.drain(..n);
                if part.is_empty() {
                    self.0.pop_front();
                }
                Ok(n)
            }
        }
        impl Write for Parts {
            fn write(&mut self, d: &[u8]) -> std::io::Result<usize> {
                Ok(d.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let mut block = b"#71000000".to_vec();
        block.resize(block.len() + 1_000_000, 7);
        let parts = [block.clone(), b"\r".to_vec(), b"\n".to_vec()];
        let mut link = StreamLink::new(Parts(parts.into()), Stepping::new(0.0), "test");
        let message = link.receive(Duration::from_secs(1)).unwrap();
        assert_eq!(message, block);
        assert!(message.capacity() < block.len() + 100, "{}", message.capacity());
    }
}
