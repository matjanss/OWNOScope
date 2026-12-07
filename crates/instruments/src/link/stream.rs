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

pub struct StreamLink<S> {
    stream: S,
    clock: Arc<dyn Clock>,
    /// Put after each message sent: `\n`, or `\r\n` for instruments that want it.
    pub end: &'static [u8],
    received: Vec<u8>,
    reopen: Option<Reopen<S>>,
    name: String,
}

impl<S: Read + Write + Send> StreamLink<S> {
    pub fn new(stream: S, clock: Arc<dyn Clock>, name: impl Into<String>) -> Self {
        StreamLink { stream, clock, end: b"\n", received: Vec::new(), reopen: None, name: name.into() }
    }

    /// How to open the stream again when it is lost.
    pub fn reopen_with(mut self, reopen: Reopen<S>) -> Self {
        self.reopen = Some(reopen);
        self
    }

    pub fn with_end(mut self, end: &'static [u8]) -> Self {
        self.end = end;
        self
    }

    pub fn stream(&mut self) -> &mut S {
        &mut self.stream
    }
}

/// Where the message in `bytes` ends (the index of its line feed), if it is complete.
pub fn message_end(bytes: &[u8]) -> Option<usize> {
    ends(bytes).map(|(end, _)| end)
}

/// The index of the message's line feed, and where its last block ends: a carriage
/// return before that is a block's byte, not part of the message's end.
fn ends(bytes: &[u8]) -> Option<(usize, usize)> {
    // At the start of a value, where a block may begin.
    let mut at_start = true;
    let mut after_block = 0;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\n' => return Some((i, after_block)),
            b'#' if at_start => match bytes.get(i + 1)? {
                // `#0`: a block of unknown length; on a stream it ends at the line feed.
                b'0' => {
                    at_start = false;
                    i += 2;
                    continue;
                }
                d @ b'1'..=b'9' => {
                    let digits = (d - b'0') as usize;
                    let length = bytes.get(i + 2..i + 2 + digits)?;
                    let length: usize = std::str::from_utf8(length).ok()?.parse().ok()?;
                    i += 2 + digits + length;
                    after_block = i;
                    at_start = false;
                    continue;
                }
                // `#H1F` and the like are numbers.
                _ => at_start = false,
            },
            b',' | b';' => at_start = true,
            b' ' | b'\t' | b'\r' => {}
            _ => at_start = false,
        }
        i += 1;
    }
    None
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
        let mut chunk = [0u8; 4096];
        loop {
            if let Some((end, kept)) = ends(&self.received) {
                let mut message: Vec<u8> = self.received.drain(..=end).collect();
                message.pop();
                drop_return(&mut message, kept);
                return Ok(message);
            }
            if self.clock.since(start) >= timeout {
                return Err(Fault::Timeout);
            }
            match self.stream.read(&mut chunk) {
                Ok(0) => return Err(Fault::Lost("closed by the other side".into())),
                Ok(n) => self.received.extend_from_slice(&chunk[..n]),
                Err(e) if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock | ErrorKind::Interrupted) => {
                    self.clock.sleep(IDLE)
                }
                Err(e) => return Err(lost(e)),
            }
        }
    }

    fn clear(&mut self) -> Result<(), Fault> {
        self.received.clear();
        Ok(())
    }

    fn reconnect(&mut self) -> Result<(), Fault> {
        let reopen =
            self.reopen.as_mut().ok_or_else(|| Fault::Failed(format!("{} cannot be opened again", self.name)))?;
        self.stream = reopen().map_err(Fault::Lost)?;
        self.received.clear();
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
}
