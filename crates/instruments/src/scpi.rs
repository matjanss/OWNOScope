//! A SCPI client on any `MessageLink`: commands and queries, IEEE 488.2 blocks,
//! `*IDN?`, `*OPC?`, the error queue, timeouts, opening the connection again when it
//! drops, and the quirks of instruments that do not follow the standard all the way.

use std::sync::Arc;
use std::time::Duration;

use crate::clock::Clock;
use crate::link::{Fault, MessageLink};
use crate::scope::Identity;

/// Where instruments differ from the standard.
#[derive(Clone, Debug, PartialEq)]
pub struct Quirks {
    /// It answers `*OPC?` (some generators never do).
    pub opc: bool,
    /// It has an error queue to read with `SYST:ERR?`.
    pub error_queue: bool,
    /// A pause after each command, for instruments that lose commands sent too soon
    /// after another. After an answer it is `AFTER_ANSWER` at most: the instrument has
    /// shown that it is done with what came before.
    pub pause: Duration,
}

impl Default for Quirks {
    fn default() -> Self {
        Quirks { opc: true, error_queue: true, pause: Duration::ZERO }
    }
}

/// An error from the instrument's queue: its number and its text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceError {
    pub code: i32,
    pub text: String,
}

impl std::fmt::Display for DeviceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} ({})", self.text, self.code)
    }
}

/// The most errors read from the queue at one time; a queue that never empties is not
/// read forever.
const MOST_ERRORS: usize = 32;
/// How long answers left over from a query that timed out are waited for, where the
/// instrument's own name is not known to tell them by.
const LEFTOVERS: Duration = Duration::from_millis(100);
/// Times `*IDN?` is asked when something else comes back.
const IDENTIFY: usize = 3;

/// The longest pause after an answer, for instruments that need one after commands.
const AFTER_ANSWER: Duration = Duration::from_millis(10);

pub struct Scpi<L> {
    link: L,
    clock: Arc<dyn Clock>,
    /// How long an answer may take.
    pub timeout: Duration,
    pub quirks: Quirks,
    /// A query timed out, so its answer may still come and must not be taken for the
    /// next one's.
    stale: bool,
    /// What it said it is, to tell its answer to `*IDN?` from late ones.
    known: Option<Identity>,
}

impl<L: MessageLink> Scpi<L> {
    pub fn new(link: L, clock: Arc<dyn Clock>) -> Self {
        Scpi { link, clock, timeout: Duration::from_secs(2), quirks: Quirks::default(), stale: false, known: None }
    }

    pub fn with_quirks(mut self, quirks: Quirks) -> Self {
        self.quirks = quirks;
        self
    }

    pub fn link(&mut self) -> &mut L {
        &mut self.link
    }

    pub fn describe(&self) -> String {
        self.link.describe()
    }

    /// Send a command that has no answer.
    pub fn write(&mut self, command: &str) -> Result<(), Fault> {
        self.again_if_lost(|me| {
            me.recover()?;
            let sent = me.link.send(command.as_bytes(), me.timeout);
            me.stale |= sent == Err(Fault::Timeout);
            sent?;
            me.rest(me.quirks.pause);
            Ok(())
        })
    }

    /// Ask, and give the answer as text without its end.
    pub fn query(&mut self, question: &str) -> Result<String, Fault> {
        let answer = self.query_bytes(question)?;
        Ok(String::from_utf8_lossy(&answer).trim().to_string())
    }

    /// Ask, and give the answer as it came.
    pub fn query_bytes(&mut self, question: &str) -> Result<Vec<u8>, Fault> {
        self.again_if_lost(|me| {
            me.recover()?;
            let sent = me.link.send(question.as_bytes(), me.timeout);
            match sent.and_then(|()| me.link.receive(me.timeout)) {
                Err(Fault::Timeout) => {
                    me.stale = true;
                    Err(Fault::Timeout)
                }
                other => {
                    me.rest(me.quirks.pause.min(AFTER_ANSWER));
                    other
                }
            }
        })
    }

    /// Ask for an IEEE 488.2 block (`#<n><length><bytes>`, or `#0<bytes>`) and give its
    /// bytes.
    pub fn query_block(&mut self, question: &str) -> Result<Vec<u8>, Fault> {
        let answer = self.query_bytes(question)?;
        block(&answer).map(<[u8]>::to_vec)
    }

    /// The status byte, asked aside where the transport can (VXI-11, HiSLIP, USB488),
    /// else with `*STB?`.
    pub fn status_byte(&mut self) -> Result<u8, Fault> {
        match self.link.status_byte() {
            Ok(b) => Ok(b),
            Err(Fault::Failed(_)) => {
                let n = self.query_number("*STB?")?;
                Ok(n as u8)
            }
            Err(e) => Err(e),
        }
    }

    /// Ask a question whose answer is a number.
    pub fn query_number(&mut self, question: &str) -> Result<f64, Fault> {
        let answer = self.query(question)?;
        number(&answer).ok_or_else(|| Fault::Failed(format!("\"{question}\" answered \"{answer}\", not a number")))
    }

    /// `*IDN?`: maker, model, serial number and firmware. An answer of one field, or one
    /// that starts with a number, is taken for a late one, to a question asked over an
    /// earlier connection (a Rigol gives those), and asked again.
    pub fn identify(&mut self) -> Result<Identity, Fault> {
        let mut answer = String::new();
        for _ in 0..IDENTIFY {
            answer = self.query("*IDN?")?;
            if let Some(id) =
                identity(&answer).filter(|id| !id.model.is_empty() && id.maker.contains(char::is_alphabetic))
            {
                self.known = Some(id.clone());
                return Ok(id);
            }
            self.stale = true;
        }
        identity(&answer).ok_or_else(|| Fault::Failed(format!("\"*IDN?\" answered \"{answer}\"")))
    }

    /// Wait until the commands sent have been carried out (`*OPC?`), as long as
    /// `patience`. Without `*OPC?` it can only trust them.
    pub fn wait(&mut self, patience: Duration) -> Result<(), Fault> {
        if !self.quirks.opc {
            return Ok(());
        }
        let usual = std::mem::replace(&mut self.timeout, patience);
        let answer = self.query("*OPC?");
        self.timeout = usual;
        match answer?.as_str() {
            "1" | "+1" => Ok(()),
            other => Err(Fault::Failed(format!("\"*OPC?\" answered \"{other}\""))),
        }
    }

    /// Empty the error queue and give what was in it.
    pub fn errors(&mut self) -> Result<Vec<DeviceError>, Fault> {
        let mut found = Vec::new();
        if !self.quirks.error_queue {
            return Ok(found);
        }
        for _ in 0..MOST_ERRORS {
            let answer = self.query("SYST:ERR?")?;
            let error =
                device_error(&answer).ok_or_else(|| Fault::Failed(format!("\"SYST:ERR?\" answered \"{answer}\"")))?;
            if error.code == 0 {
                break;
            }
            found.push(error);
        }
        Ok(found)
    }

    /// Fail with what is in the error queue, if anything.
    pub fn check(&mut self) -> Result<(), Fault> {
        match self.errors()?.as_slice() {
            [] => Ok(()),
            errors => Err(Fault::Failed(errors.iter().map(ToString::to_string).collect::<Vec<_>>().join("; "))),
        }
    }

    fn rest(&self, pause: Duration) {
        if !pause.is_zero() {
            self.clock.sleep(pause);
        }
    }

    /// After a query that timed out: see that its answer, if it still comes, is not
    /// taken for the next one's. The instrument is asked who it is, and what comes
    /// before that answer is dropped; one that does not say is taken to be lost. What
    /// timed out is not sent again here: whether it was carried out is not known.
    fn recover(&mut self) -> Result<(), Fault> {
        if !std::mem::take(&mut self.stale) {
            return Ok(());
        }
        match self.link.recover() {
            // It has no such thing.
            Ok(()) | Err(Fault::Failed(_)) => {}
            Err(Fault::Timeout) => return Err(Fault::Lost("it stopped answering".into())),
            Err(lost) => return Err(lost),
        }
        let Some(known) = self.known.clone() else {
            loop {
                match self.link.receive(LEFTOVERS) {
                    Ok(_) => continue,
                    Err(Fault::Timeout) => return Ok(()),
                    Err(e) => return Err(e),
                }
            }
        };
        let start = self.clock.now();
        let silent = || Fault::Lost("it stopped answering".into());
        self.link.send(b"*IDN?", self.timeout).map_err(|e| if e == Fault::Timeout { silent() } else { e })?;
        loop {
            let left = self.timeout.saturating_sub(self.clock.since(start));
            match self.link.receive(left) {
                Ok(answer) => {
                    // The maker's field may have a header, by a setting sent since.
                    let id = identity(&String::from_utf8_lossy(&answer));
                    if id.is_some_and(|id| (id.model, id.serial) == (known.model.clone(), known.serial.clone())) {
                        self.rest(self.quirks.pause.min(AFTER_ANSWER));
                        return Ok(());
                    }
                    if left.is_zero() {
                        return Err(silent());
                    }
                }
                Err(Fault::Timeout) => return Err(silent()),
                Err(e) => return Err(e),
            }
        }
    }

    /// Do it, and once more on a new connection if the old one was lost.
    fn again_if_lost<T>(&mut self, mut what: impl FnMut(&mut Self) -> Result<T, Fault>) -> Result<T, Fault> {
        match what(self) {
            Err(Fault::Lost(why)) => {
                self.link.reconnect().map_err(|e| Fault::Lost(format!("{why}; opening it again: {e}")))?;
                self.stale = false;
                what(self)
            }
            other => other,
        }
    }
}

/// The bytes of an IEEE 488.2 block, which may follow a header (`CURV #14abcd`).
pub fn block(answer: &[u8]) -> Result<&[u8], Fault> {
    let bad = |why: &str| Fault::Failed(format!("not a block: {why}"));
    let start = answer.iter().position(|&b| b == b'#').ok_or_else(|| bad("no #"))?;
    let rest = &answer[start + 1..];
    let digits = match rest.first() {
        Some(b'0') => return Ok(&rest[1..]),
        Some(d @ b'1'..=b'9') => (d - b'0') as usize,
        _ => return Err(bad("no length")),
    };
    let length = rest.get(1..1 + digits).ok_or_else(|| bad("its length is cut off"))?;
    let length: usize = std::str::from_utf8(length)
        .ok()
        .and_then(|l| l.parse().ok())
        .ok_or_else(|| bad("its length is not a number"))?;
    rest.get(1 + digits..1 + digits + length)
        .ok_or_else(|| bad(&format!("{} of {length} bytes", rest.len().saturating_sub(1 + digits))))
}

/// A block's header and bytes, as an instrument sends them.
pub fn make_block(bytes: &[u8]) -> Vec<u8> {
    let length = bytes.len().to_string();
    let mut out = format!("#{}{length}", length.len()).into_bytes();
    out.extend_from_slice(bytes);
    out
}

/// A number in an answer, with or without a header or unit (`C1:FRQ 1000HZ`).
pub fn number(answer: &str) -> Option<f64> {
    let word = answer.split_whitespace().last()?;
    let end = word.rfind(|c: char| c.is_ascii_digit()).map_or(0, |i| i + 1);
    word[..end].parse().ok()
}

/// A number in an answer that may be given with a prefix to its unit, as some scopes
/// do whatever they are asked (`1.00GSa/s`, `28Mpts`, `3.58 ns`, `C1:VDIV 500mV`).
pub fn quantity(answer: &str) -> Option<f64> {
    let starts = |i: usize| {
        let sign = usize::from(matches!(answer.as_bytes()[i], b'+' | b'-'));
        let after_word = i == 0 || answer.as_bytes()[i - 1].is_ascii_whitespace();
        after_word && answer.as_bytes().get(i + sign).is_some_and(|b| b.is_ascii_digit() || *b == b'.')
    };
    let rest = &answer[answer.char_indices().map(|(i, _)| i).find(|&i| starts(i))?..];
    let numeric = rest.bytes().take_while(|b| matches!(b, b'0'..=b'9' | b'+' | b'-' | b'.' | b'e' | b'E')).count();
    let (value, end) = (1..=numeric).rev().find_map(|end| Some((rest[..end].parse::<f64>().ok()?, end)))?;
    let mut unit = rest[end..].trim().chars();
    let prefix = unit.next();
    let unit = unit.as_str();
    let factor = match prefix {
        Some('G') => 1e9,
        Some('M') => 1e6,
        Some('k' | 'K') => 1e3,
        Some('m') if !unit.is_empty() => 1e-3,
        Some('u' | 'µ') if !unit.is_empty() => 1e-6,
        Some('n') if !unit.is_empty() => 1e-9,
        Some('p') if !unit.is_empty() && unit != "ts" => 1e-12,
        _ => 1.0,
    };
    Some(value * factor)
}

/// The four fields of an answer to `*IDN?`.
pub fn identity(answer: &str) -> Option<Identity> {
    let mut fields = answer.split(',').map(|f| f.trim().to_string());
    let maker = fields.next().filter(|m| !m.is_empty())?;
    let model = fields.next().unwrap_or_default();
    let serial = fields.next().unwrap_or_default();
    let firmware = fields.collect::<Vec<_>>().join(",");
    Some(Identity { maker, model, serial, firmware, hardware: String::new() })
}

/// `-113,"Undefined header"`; some instruments leave out the quotes or the text.
pub fn device_error(answer: &str) -> Option<DeviceError> {
    let (code, text) = answer.split_once(',').unwrap_or((answer, ""));
    let code = code.trim().trim_start_matches('+').parse().ok()?;
    Some(DeviceError { code, text: text.trim().trim_matches('"').to_string() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::Stepping;
    use std::collections::VecDeque;

    /// An instrument that answers each message from a list; `None` stands for a
    /// connection that drops.
    #[derive(Default)]
    struct Fake {
        answers: VecDeque<(&'static str, Option<&'static [u8]>)>,
        waiting: VecDeque<Vec<u8>>,
        sent: Vec<String>,
        reconnects: usize,
        late: bool,
    }

    impl MessageLink for Fake {
        fn send(&mut self, message: &[u8], _: Duration) -> Result<(), Fault> {
            let message = String::from_utf8(message.to_vec()).unwrap();
            self.sent.push(message.clone());
            if !message.contains('?') {
                return Ok(());
            }
            let (asked, answer) = self.answers.pop_front().expect("an answer prepared");
            assert_eq!(asked, message);
            match answer {
                Some(a) => self.waiting.push_back(a.to_vec()),
                None => return Err(Fault::Lost("reset".into())),
            }
            Ok(())
        }
        fn receive(&mut self, _: Duration) -> Result<Vec<u8>, Fault> {
            if self.late {
                // The answer arrives only after the client gave up on it.
                self.late = false;
                return Err(Fault::Timeout);
            }
            self.waiting.pop_front().ok_or(Fault::Timeout)
        }
        fn reconnect(&mut self) -> Result<(), Fault> {
            self.reconnects += 1;
            Ok(())
        }
        fn describe(&self) -> String {
            "fake".into()
        }
    }

    fn scpi(answers: &[(&'static str, Option<&'static [u8]>)]) -> Scpi<Fake> {
        let fake = Fake { answers: answers.iter().copied().collect(), ..Fake::default() };
        Scpi::new(fake, Stepping::new(0.0))
    }

    #[test]
    fn identity_numbers_and_blocks_are_read() {
        let mut s = scpi(&[
            ("*IDN?", Some(b"Siglent Technologies,SDG1032X,SDG1XABC123,1.01.01.33R1\n")),
            ("C1:FRQ?", Some(b"C1:FRQ 1000HZ")),
            ("CURV?", Some(b"CURV #15a\nb\rc")),
        ]);
        let id = s.identify().unwrap();
        assert_eq!((id.maker.as_str(), id.model.as_str()), ("Siglent Technologies", "SDG1032X"));
        assert_eq!((id.serial.as_str(), id.firmware.as_str()), ("SDG1XABC123", "1.01.01.33R1"));
        assert_eq!(s.query_number("C1:FRQ?").unwrap(), 1000.0);
        assert_eq!(s.query_block("CURV?").unwrap(), b"a\nb\rc");
    }

    #[test]
    fn blocks_are_checked() {
        assert_eq!(block(b"#0abc").unwrap(), b"abc");
        assert_eq!(block(&make_block(&[7; 300])).unwrap(), &[7; 300]);
        assert!(block(b"#15abc").is_err());
        assert!(block(b"#").is_err());
        assert!(block(b"12").is_err());
        assert_eq!(number("-1.5E-3"), Some(-1.5e-3));
        assert_eq!(number("+1"), Some(1.0));
        assert_eq!(number("ON"), None);
    }

    #[test]
    fn units_with_a_prefix_are_read() {
        for (text, want) in [
            ("1.00GSa/s", 1e9),
            ("1.00 GSa/s", 1e9),
            ("SARA 5.00E+08Sa/s", 5e8),
            ("28Mpts", 28e6),
            ("1.40E+06pts", 1.4e6),
            ("1600pts", 1600.0),
            ("3.58 ns", 3.58e-9),
            ("C1:VDIV 500mV", 0.5),
            ("C1:OFST -2.5E-01V", -0.25),
            ("TDIV 1.00E-04S", 1e-4),
            ("10k", 1e4),
            ("10", 10.0),
            ("1.400000e+00", 1.4),
        ] {
            let got = quantity(text).unwrap();
            assert!((got / want - 1.0).abs() < 1e-12, "{text}: {got}");
        }
        assert_eq!(quantity("ON"), None);
        assert_eq!(quantity("****"), None);
        assert_eq!(quantity(""), None);
    }

    #[test]
    fn the_error_queue_is_emptied() {
        let mut s = scpi(&[
            ("SYST:ERR?", Some(b"-113,\"Undefined header\"")),
            ("SYST:ERR?", Some(b"+0,\"No error\"")),
            ("SYST:ERR?", Some(b"0,No error")),
        ]);
        assert_eq!(s.check().unwrap_err(), Fault::Failed("Undefined header (-113)".into()));
        assert_eq!(s.errors().unwrap(), []);
        s.quirks.error_queue = false;
        assert_eq!(s.errors().unwrap(), []);
    }

    #[test]
    fn opc_waits_unless_the_instrument_has_none() {
        let mut s = scpi(&[("*OPC?", Some(b"1"))]);
        s.write("C1:OUTP ON").unwrap();
        s.wait(Duration::from_secs(10)).unwrap();
        s.quirks.opc = false;
        s.wait(Duration::from_secs(10)).unwrap();
        assert_eq!(s.link().sent, ["C1:OUTP ON", "*OPC?"]);
        assert_eq!(s.timeout, Duration::from_secs(2));
    }

    #[test]
    fn a_lost_connection_is_opened_again_and_the_question_asked_again() {
        let mut s = scpi(&[("*IDN?", None), ("*IDN?", Some(b"A,B,C,D"))]);
        assert_eq!(s.identify().unwrap().model, "B");
        assert_eq!(s.link().reconnects, 1);
    }

    #[test]
    fn a_late_answer_is_not_taken_for_the_next_one() {
        let mut s = scpi(&[("A?", Some(b"a")), ("B?", Some(b"b"))]);
        s.link().late = true;
        assert_eq!(s.query("A?"), Err(Fault::Timeout));
        // "a" arrives now and is thrown away.
        assert_eq!(s.query("B?").unwrap(), "b");
    }

    /// Once the instrument's name is known, however late the answer comes; and a
    /// command waits for that too.
    #[test]
    fn late_answers_are_dropped_up_to_the_instruments_name() {
        let idn = Some(b"RIGOL,DS1,SN,1\n".as_slice());
        let mut s = scpi(&[("*IDN?", idn), ("A?", Some(b"a")), ("*IDN?", idn), ("B?", Some(b"b"))]);
        s.identify().unwrap();
        s.link().late = true;
        assert_eq!(s.query("A?"), Err(Fault::Timeout));
        s.write("C").unwrap();
        assert_eq!(s.query("B?").unwrap(), "b");
        // Nothing is asked twice.
        assert_eq!(s.link().sent, ["*IDN?", "A?", "*IDN?", "C", "B?"]);
        assert_eq!(s.link().reconnects, 0);
    }

    #[test]
    fn an_instrument_that_stops_answering_gets_a_new_connection() {
        let idn = Some(b"RIGOL,DS1,SN,1".as_slice());
        let mut s = scpi(&[("*IDN?", idn), ("A?", Some(b"a")), ("*IDN?", Some(b"0")), ("B?", Some(b"b"))]);
        s.identify().unwrap();
        s.link().late = true;
        assert_eq!(s.query("A?"), Err(Fault::Timeout));
        assert_eq!(s.query("B?").unwrap(), "b");
        assert_eq!(s.link().reconnects, 1);
    }

    #[test]
    fn a_late_answer_is_not_taken_for_the_instruments_name() {
        for late in [b"STOP".as_slice(), b"0,\"No error\""] {
            let mut s = scpi(&[("*IDN?", Some(late)), ("*IDN?", Some(b"RIGOL,DS1104Z,SN,1"))]);
            assert_eq!(s.identify().unwrap().model, "DS1104Z");
        }
        // One that gives its maker only is taken at its word in the end.
        let mut s = scpi(&[("*IDN?", Some(b"Bench".as_slice())); 3]);
        assert_eq!(s.identify().unwrap().maker, "Bench");
    }

    #[test]
    fn a_pause_follows_each_command() {
        let clock = Stepping::new(0.0);
        let mut s = Scpi::new(Fake::default(), clock.clone())
            .with_quirks(Quirks { pause: Duration::from_millis(30), ..Quirks::default() });
        s.write("A").unwrap();
        s.write("B").unwrap();
        assert_eq!(clock.passed(), Duration::from_millis(60));
        // An answer shows that the instrument is ready again.
        s.link().answers.push_back(("C?", Some(b"1")));
        s.query("C?").unwrap();
        assert_eq!(clock.passed(), Duration::from_millis(70));
    }
}
