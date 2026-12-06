//! What a driver talks to a device through: bytes out and bytes in. `usb::Link` is
//! the real one; `link::fake` holds the ones tests use (the `fake` feature).

use std::time::Duration;

#[cfg(any(test, feature = "fake"))]
pub mod fake;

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

/// A connection that carries whole messages, each with its end marked: SCPI over a raw
/// socket (a line feed ends it), USBTMC, VXI-11, HiSLIP. Implemented from run 53 on.
pub trait MessageLink: Send {
    /// Send one message; the transport marks its end.
    fn send(&mut self, message: &[u8], timeout: Duration) -> Result<(), String>;
    /// The next whole message, without its end mark.
    fn receive(&mut self, timeout: Duration) -> Result<Vec<u8>, String>;
    /// Throw away what is in progress on both sides (device clear where the transport
    /// has one).
    fn clear(&mut self) -> Result<(), String> {
        Ok(())
    }
    /// What to say about it in the log when it is opened.
    fn describe(&self) -> String;
}
