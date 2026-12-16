//! A thin client for instruments that take text: commands that are not answered,
//! questions that are, IEEE 488.2 blocks, `*IDN?` and numbers with units, over any
//! `MessageLink`. Nothing is assumed of any instrument: no pauses, no error queue, no
//! `*OPC?`, and nothing is ever sent again by itself. That is its driver's business,
//! which knows what its instrument was seen to do.
//!
//! There is one connection at a time. When an answer does not come or the connection
//! drops, it is closed, so that a late answer cannot be taken for the next one's, and
//! nothing more goes out until the driver asks for a new one (`reconnect`).
//!
//! (`scpi::Scpi` is the older client, with recovery and quirks built in; the generators,
//! another OWNO Scope and the mock scope are still on it: TODO.md, run 84.)

use std::sync::Arc;
use std::time::Duration;

use crate::clock::Clock;
use crate::link::{Fault, MessageLink};
use crate::scope::Identity;

/// Opens the connection, at the start and again.
pub type Open = Box<dyn FnMut() -> Result<Box<dyn MessageLink>, String> + Send>;

/// Between closing a connection and opening the next: what the survey left
/// (tools/survey), for an instrument that takes one at a time.
const PAUSE: Duration = Duration::from_millis(300);

pub struct Client {
    open: Open,
    link: Option<Box<dyn MessageLink>>,
    clock: Arc<dyn Clock>,
    /// How long an answer may take where nothing else is said.
    pub timeout: Duration,
}

impl Client {
    pub fn new(mut open: Open, clock: Arc<dyn Clock>, timeout: Duration) -> Result<Client, Fault> {
        let link = open().map_err(Fault::Lost)?;
        Ok(Client { open, link: Some(link), clock, timeout })
    }

    /// Close the connection, if it still is there, and open a new one.
    pub fn reconnect(&mut self) -> Result<(), Fault> {
        self.link = None;
        self.clock.sleep(PAUSE);
        self.link = Some((self.open)().map_err(Fault::Lost)?);
        Ok(())
    }

    /// Do it on the connection there is, and close that where it is not fit for more.
    fn on_link<T>(&mut self, what: impl FnOnce(&mut dyn MessageLink) -> Result<T, Fault>) -> Result<T, Fault> {
        let link = self.link.as_mut().ok_or_else(|| Fault::Lost("the connection is closed".into()))?;
        let done = what(link.as_mut());
        if matches!(done, Err(Fault::Timeout | Fault::Lost(_))) {
            self.link = None;
        }
        done
    }

    /// Send a command that is not answered.
    pub fn send(&mut self, command: &str) -> Result<(), Fault> {
        let timeout = self.timeout;
        self.on_link(|link| link.send(command.as_bytes(), timeout))
    }

    /// Ask, and give the answer as it came, without its end. Empty messages are passed
    /// over: some instruments end a waveform with a line feed more than needed.
    pub fn ask_bytes(&mut self, question: &str, timeout: Duration) -> Result<Vec<u8>, Fault> {
        let clock = self.clock.clone();
        self.on_link(|link| {
            let start = clock.now();
            link.send(question.as_bytes(), timeout)?;
            loop {
                let answer = link.receive(timeout.saturating_sub(clock.since(start)))?;
                if !answer.iter().all(u8::is_ascii_whitespace) {
                    return Ok(answer);
                }
            }
        })
    }

    /// The next answer, without asking anything: for one that came late.
    pub fn read_more(&mut self) -> Result<String, Fault> {
        let timeout = self.timeout;
        let answer = self.on_link(|link| {
            loop {
                let answer = link.receive(timeout)?;
                if !answer.iter().all(u8::is_ascii_whitespace) {
                    return Ok(answer);
                }
            }
        })?;
        Ok(String::from_utf8_lossy(&answer).trim().to_string())
    }

    pub fn ask(&mut self, question: &str) -> Result<String, Fault> {
        let answer = self.ask_bytes(question, self.timeout)?;
        Ok(String::from_utf8_lossy(&answer).trim().to_string())
    }

    /// Ask for a block (`#<n><length><bytes>`): what stands before it, and its bytes.
    pub fn ask_block(&mut self, question: &str, timeout: Duration) -> Result<(String, Vec<u8>), Fault> {
        let answer = self.ask_bytes(question, timeout)?;
        let (head, data) = block(&answer)
            .ok_or_else(|| Fault::Failed(format!("\"{question}\" was not answered with a whole block")))?;
        Ok((head, data.to_vec()))
    }

    pub fn identify(&mut self) -> Result<Identity, Fault> {
        let answer = self.ask("*IDN?")?;
        identity(&answer).ok_or_else(|| Fault::Failed(format!("\"*IDN?\" was answered \"{answer}\"")))
    }
}

/// The four fields of an answer to `*IDN?`: maker, model, serial number, firmware.
pub fn identity(answer: &str) -> Option<Identity> {
    let mut fields = answer.splitn(4, ',').map(|f| f.trim().to_string());
    let mut next = || fields.next();
    let (maker, model) = (next()?, next()?);
    let (serial, firmware) = (next().unwrap_or_default(), next().unwrap_or_default());
    (!maker.is_empty() && !model.is_empty()).then_some(Identity {
        maker,
        model,
        serial,
        firmware,
        hardware: String::new(),
    })
}

/// What stands before a block of definite length, and its bytes; `None` where there is
/// none or it is cut short.
pub fn block(answer: &[u8]) -> Option<(String, &[u8])> {
    let at = answer.iter().position(|&b| b == b'#')?;
    let digits = (*answer.get(at + 1)? as char).to_digit(10).filter(|&d| d > 0)? as usize;
    let length = std::str::from_utf8(answer.get(at + 2..at + 2 + digits)?).ok()?.parse::<usize>().ok()?;
    let data = answer.get(at + 2 + digits..)?.get(..length)?;
    Some((String::from_utf8_lossy(&answer[..at]).into_owned(), data))
}

/// The number a value begins with, and its unit as it stands: `5.00E-04S` is 0.0005 and
/// `S`, `7.00E+03pts` is 7000 and `pts`. Letters before the unit (`1.4M`) stay with it.
pub fn number(value: &str) -> Option<(f64, &str)> {
    let value = value.trim();
    let of = |c: char| c.is_ascii_digit() || matches!(c, '+' | '-' | '.' | 'E' | 'e');
    let most = value.find(|c| !of(c)).unwrap_or(value.len());
    // "5E" alone is no number, but "5" and "E" are.
    (1..=most).rev().find_map(|end| Some((value[..end].parse::<f64>().ok()?, value[end..].trim())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::Stepping;
    use crate::link::stream::StreamLink;
    use crate::lock::Locked;
    use crate::sds1104xe::fake::{FakeScope, Trouble};
    use std::sync::Mutex;

    fn client() -> (Client, FakeScope, Arc<Mutex<u32>>) {
        let clock = Stepping::new(0.0);
        let scope = FakeScope::new(clock.clone());
        let opened = Arc::new(Mutex::new(0));
        let (s, c, n) = (scope.clone(), clock.clone(), opened.clone());
        let open: Open = Box::new(move || {
            *n.locked() += 1;
            Ok(Box::new(StreamLink::new(s.connect(), c.clone(), "fake")))
        });
        (Client::new(open, clock, Duration::from_secs(5)).unwrap(), scope, opened)
    }

    #[test]
    fn numbers_come_with_their_units() {
        assert_eq!(number("5.00E-04S"), Some((5e-4, "S")));
        assert_eq!(number("1.50E-03s"), Some((1.5e-3, "s")));
        assert_eq!(number("-0.00E+00S"), Some((0.0, "S")));
        assert_eq!(number("7.00E+03pts"), Some((7e3, "pts")));
        assert_eq!(number("2.50E+08Sa/s"), Some((2.5e8, "Sa/s")));
        assert_eq!(number("10"), Some((10.0, "")));
        assert_eq!(number("1.4M"), Some((1.4, "M")));
        assert_eq!(number("OFF"), None);
        assert_eq!(number(""), None);
    }

    #[test]
    fn blocks_are_whole_or_none() {
        assert_eq!(block(b"C1:WF DAT2,#14a\nb#"), Some(("C1:WF DAT2,".into(), &b"a\nb#"[..])));
        assert_eq!(block(b"#9000000000"), Some((String::new(), &b""[..])));
        for bad in [&b"C1:WF"[..], b"#", b"#0abc", b"#2", b"#15abc", b"#1x"] {
            assert_eq!(block(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn it_asks_and_passes_over_the_second_line_feed() {
        let (mut c, _, _) = client();
        assert_eq!(c.identify().unwrap().model, "SDS1104X-E");
        c.send("TRMD SINGLE").unwrap();
        c.clock.sleep(Duration::from_secs(1));
        let (head, data) = c.ask_block("C1:WF? DAT2", Duration::from_secs(5)).unwrap();
        assert_eq!((head.as_str(), data.len()), ("C1:WF DAT2,", 1_750_000));
        assert_eq!(c.ask("TDIV?").unwrap(), "TDIV 5.00E-04S");
    }

    /// Nothing goes out again by itself, and nothing at all on a doubtful connection.
    #[test]
    fn a_lost_answer_closes_the_connection_until_a_new_one_is_asked_for() {
        let (mut c, scope, opened) = client();
        for trouble in [Trouble::Lose("TDIV?".into()), Trouble::Close("TDIV?".into())] {
            let lost = matches!(trouble, Trouble::Close(_));
            scope.trouble(trouble);
            let before = (scope.heard().len(), *opened.locked());
            let fault = c.ask("TDIV?").unwrap_err();
            assert_eq!(matches!(fault, Fault::Lost(_)), lost, "{fault:?}");
            assert!(matches!(c.send("STOP"), Err(Fault::Lost(_))));
            assert_eq!((scope.heard().len(), *opened.locked()), (before.0 + 1, before.1));
            c.reconnect().unwrap();
            assert_eq!(c.ask("TDIV?").unwrap(), "TDIV 5.00E-04S");
        }
        scope.with(|s| assert_eq!(s.most_connections, 1));
    }
}
