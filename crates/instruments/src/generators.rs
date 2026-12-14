//! Signal generators the program sets: the test generator of `tools/siggen` (serial),
//! a Siglent SDG (SCPI over the LAN or USBTMC) and a JDS6600 (serial). The frequency
//! sweep sets them through `Source`; the bench talks to the test generator directly.
//!
//! Only the test generator has been tried on hardware. The commands of the two bench
//! generators are from their makers' and users' descriptions of the protocols.

pub mod jds6600;
pub mod siggen;
pub mod siglent;

/// A generator's first output, as a sweep sets it.
pub trait Source {
    /// Put out `hz` at `level` (volts; for the test generator, the DAC's full 3.3 V
    /// attenuated to the nearest step). Returns the frequency set.
    fn set(&mut self, hz: f64, sine: bool, level: f64) -> Result<f64, String>;
    fn off(&mut self) -> Result<(), String>;
}

#[cfg(test)]
mod fake {
    use crate::lock::Locked;
    use std::collections::VecDeque;
    use std::io::{ErrorKind, Read, Write};
    use std::sync::{Arc, Mutex};

    use crate::clock::Clock;
    use crate::link::stream::StreamLink;

    /// A generator on the other end of a byte stream: keeps the lines written and
    /// answers each (with `asks`, only those ending in `?`, as SCPI has it) with the
    /// next reply, in small pieces as a serial port delivers them.
    pub struct Fake {
        sent: Arc<Mutex<Vec<String>>>,
        replies: VecDeque<&'static str>,
        pending: Vec<u8>,
        asks: bool,
    }

    pub type Sent = Arc<Mutex<Vec<String>>>;

    pub fn link(replies: &[&'static str], asks: bool, clock: Arc<dyn Clock>) -> (StreamLink<Fake>, Sent) {
        let sent: Sent = Default::default();
        let fake = Fake { sent: sent.clone(), replies: replies.iter().copied().collect(), pending: Vec::new(), asks };
        (StreamLink::new(fake, clock, "fake"), sent)
    }

    impl Read for Fake {
        fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
            if self.pending.is_empty() {
                return Err(ErrorKind::TimedOut.into());
            }
            let n = self.pending.len().min(3).min(buffer.len());
            buffer[..n].copy_from_slice(&self.pending[..n]);
            self.pending.drain(..n);
            Ok(n)
        }
    }

    impl Write for Fake {
        fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
            let line = String::from_utf8_lossy(data).into_owned();
            if !self.asks || line.trim_end().ends_with('?') {
                self.pending.extend(self.replies.pop_front().unwrap_or_default().bytes());
            }
            self.sent.locked().push(line);
            Ok(data.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
}
