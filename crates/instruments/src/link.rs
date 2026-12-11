//! What a driver talks to a device through: bytes out and bytes in. `usb::Link` is
//! the real one; `link::fake` holds the ones tests use (the `fake` feature).

use std::time::Duration;

#[cfg(any(test, feature = "fake"))]
pub mod fake;
pub mod log;
pub mod stream;

/// A connection that carries bytes both ways, as USB bulk endpoints do.
pub trait Link: Send {
    /// Send all of `data`.
    fn write(&mut self, data: &[u8], timeout: Duration) -> Result<(), String>;
    /// One transfer of at most `len` bytes (a multiple of `in_packet`).
    fn read(&mut self, len: usize, timeout: Duration) -> Result<Vec<u8>, String>;
    /// Largest packet that arrives in one piece; reads ask for a multiple of it.
    fn in_packet(&self) -> usize;
    /// What to say about it in the log when it is opened.
    fn describe(&self) -> String {
        format!("{}-byte packets", self.in_packet())
    }
}

/// Why a message did not get through.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fault {
    /// Nothing came in time; the connection may still be good.
    Timeout,
    /// The connection is gone (closed, reset, unplugged); `reconnect` may bring it back.
    Lost(String),
    /// Anything else: refused, an answer that makes no sense, an error the device reported.
    Failed(String),
}

impl std::fmt::Display for Fault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Fault::Timeout => write!(f, "no answer in time"),
            Fault::Lost(why) => write!(f, "connection lost: {why}"),
            Fault::Failed(why) => write!(f, "{why}"),
        }
    }
}

impl From<Fault> for String {
    fn from(f: Fault) -> String {
        f.to_string()
    }
}

/// A connection that carries whole messages, each with its end marked: SCPI over a raw
/// socket or a serial line (a line feed ends it: `link::stream`), USBTMC, VXI-11,
/// HiSLIP.
pub trait MessageLink: Send {
    /// Send one message; the transport marks its end.
    fn send(&mut self, message: &[u8], timeout: Duration) -> Result<(), Fault>;
    /// The next whole message, without its end mark.
    fn receive(&mut self, timeout: Duration) -> Result<Vec<u8>, Fault>;
    /// Throw away what has arrived and not been taken (device clear where the transport
    /// has one).
    fn clear(&mut self) -> Result<(), Fault> {
        Ok(())
    }
    /// Make the connection fit for use after an answer did not come: drop it if it
    /// still comes, as far as the transport can. The message it was for is not sent
    /// again.
    fn recover(&mut self) -> Result<(), Fault> {
        self.clear()
    }
    /// Open the connection again after it was lost.
    fn reconnect(&mut self) -> Result<(), Fault> {
        Err(Fault::Failed("this connection cannot be opened again".into()))
    }
    /// The status byte without a message (`*STB?` asked aside), where the transport
    /// has a way: VXI-11, HiSLIP, USB488.
    fn status_byte(&mut self) -> Result<u8, Fault> {
        Err(Fault::Failed("this connection has no status byte of its own; ask *STB?".into()))
    }
    /// What to say about it in the log when it is opened.
    fn describe(&self) -> String;
}

impl<L: MessageLink + ?Sized> MessageLink for Box<L> {
    fn send(&mut self, message: &[u8], timeout: Duration) -> Result<(), Fault> {
        (**self).send(message, timeout)
    }
    fn receive(&mut self, timeout: Duration) -> Result<Vec<u8>, Fault> {
        (**self).receive(timeout)
    }
    fn clear(&mut self) -> Result<(), Fault> {
        (**self).clear()
    }
    fn recover(&mut self) -> Result<(), Fault> {
        (**self).recover()
    }
    fn reconnect(&mut self) -> Result<(), Fault> {
        (**self).reconnect()
    }
    fn status_byte(&mut self) -> Result<u8, Fault> {
        (**self).status_byte()
    }
    fn describe(&self) -> String {
        (**self).describe()
    }
}
