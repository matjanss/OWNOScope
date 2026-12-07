//! The mock SCPI scope (feature `fake`; `--mock-scpi-scope` in builds with the app's
//! `mock` feature): the in-program mock scope (`scope::mock`) behind a SCPI command
//! set, served over a raw socket and VXI-11, for trying the reference driver
//! (`mock_scpi`) and the program's connections over a real network. Not for users.
//!
//! It rounds what it is sent to its own lists, as a scope does, and holds a capture
//! after `:SINGle` until it is read. Commands typed "on its front panel"
//! (`MockScpiScope::panel`) change it as the network's do. `Options::delay` and
//! `Options::rate` make it a slow instrument on a slow network.
//!
//! Commands, in long or short form, case ignored, several in one message separated by
//! `;` (answers likewise):
//! - `*IDN?`, `*RST`, `*CLS`, `*OPC?`, `*OPC`, `*WAI`, `*ESR?`, `*STB?`,
//!   `:SYSTem:ERRor?`
//! - `:CHANnel<n>:DISPlay ON|OFF`, `:COUPling DC|AC|GND`, `:SCALe <V/div>`,
//!   `:OFFSet <V>`
//! - `:ACQuire:SRATe <S/s>`, `:ACQuire:PEAK ON|OFF`, `:ACQuire:POINts?`,
//!   `:ACQuire:COUNt?`
//! - `:TRIGger:POSition <0..1>`, `:SWEep AUTO|NORMal|SINGle`, `:SOURce CHAN<n>|EXT`,
//!   `:TYPE EDGE|PULSe`, `:SLOPe POSitive|NEGative`, `:LEVel <V>`, `:HOLDoff <s>`,
//!   `:PULSe:CONDition GT|EQ|LT`, `:PULSe:WIDTh <s>`, `:STATus?` (`STOP`, `WAIT`,
//!   `RUN`), `:FORCe`
//! - `:RUN`, `:STOP`, `:SINGle`
//! - `:WAVeform:SOURce CHAN<n>`, `:FORMat BYTE`, `:PREamble?` (`mock_scpi::Preamble`),
//!   `:DATA?` (an IEEE 488.2 block of signed bytes, the converter's steps)
//!
//! Every setting query has its question form (`:CHAN1:SCAL?`).

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use super::{MAKER, MODEL, Preamble};
use crate::clock;
use crate::scope::mock::{self, MockScope, Panel, Wave};
use crate::scope::setup::{Condition, Coupling, Kind, Slope, Sweep, TriggerOn, WidthIs};
use crate::scope::{Acquisition, Capture, Error, Event, Scope, Setup};
use crate::scpi::make_block;
use crate::vxi11;

pub const SERIAL: &str = "MOCK0001";

/// How it is served.
#[derive(Clone, Debug)]
pub struct Options {
    /// The address it listens on: `127.0.0.1`, or `0.0.0.0` for the LAN.
    pub ip: String,
    /// The raw socket's port (5025 as on instruments; 0 for any free one).
    pub tcp: u16,
    /// The VXI-11 port mapper's port (111 as on instruments, which needs root; 0 for
    /// any free one).
    pub portmap: u16,
    /// The most bytes one VXI-11 read or write carries.
    pub most: u32,
    /// Before each answer, as a slow instrument or network.
    pub delay: Duration,
    /// Bytes a second an answer goes out at; `None` for as fast as it can.
    pub rate: Option<f64>,
    /// What each channel's input sees.
    pub waves: Vec<Wave>,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            ip: "127.0.0.1".into(),
            tcp: 0,
            portmap: 0,
            most: 64 * 1024,
            delay: Duration::ZERO,
            rate: None,
            waves: mock::MockDriver::default().waves,
        }
    }
}

/// The mock running: it serves as long as this is kept.
pub struct MockScpiScope {
    instrument: Arc<Mutex<Instrument>>,
    /// The raw socket's port.
    pub tcp: u16,
    pub vxi11: vxi11::server::Server,
    messages: Arc<AtomicUsize>,
}

impl MockScpiScope {
    pub fn start(options: Options) -> std::io::Result<MockScpiScope> {
        let instrument = Arc::new(Mutex::new(Instrument::new(options.waves.clone())));
        let messages = Arc::new(AtomicUsize::new(0));

        // Everything bound before anything serves, so that a port refused leaves none
        // taken.
        let listener = TcpListener::bind((options.ip.as_str(), options.tcp))?;
        let tcp = listener.local_addr()?.port();
        let (weak, count, o) = (Arc::downgrade(&instrument), messages.clone(), options.clone());
        let answer = move |message: &[u8]| {
            count.fetch_add(1, Ordering::SeqCst);
            let answer = weak.upgrade()?.lock().unwrap().message(&String::from_utf8_lossy(message))?;
            std::thread::sleep(o.delay + transfer_time(answer.len(), o.rate));
            Some(answer)
        };
        let vxi11 = vxi11::server::Server::start_at(&options.ip, options.portmap, answer, options.most)?;

        let (weak, count, o) = (Arc::downgrade(&instrument), messages.clone(), options.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (weak, count, o) = (weak.clone(), count.clone(), o.clone());
                std::thread::spawn(move || serve_socket(stream, weak, count, o));
            }
        });
        // The scope captures on its own, whether anyone asks or not.
        let weak = Arc::downgrade(&instrument);
        std::thread::spawn(move || {
            while let Some(i) = weak.upgrade() {
                i.lock().unwrap().step();
                drop(i);
                std::thread::sleep(Duration::from_millis(1));
            }
        });

        Ok(MockScpiScope { instrument, tcp, vxi11, messages })
    }

    /// Carry out a message as if typed on the scope's front panel, and give the answer.
    pub fn panel(&self, message: &str) -> Option<String> {
        let answer = self.instrument.lock().unwrap().message(message)?;
        Some(String::from_utf8_lossy(&answer).trim_end().to_string())
    }

    /// Messages that came over the network.
    pub fn messages(&self) -> usize {
        self.messages.load(Ordering::SeqCst)
    }

    /// Captures taken since it started.
    pub fn captures(&self) -> u64 {
        self.instrument.lock().unwrap().count
    }

    /// What it is set to.
    pub fn setup(&self) -> Setup {
        self.instrument.lock().unwrap().setup.clone()
    }
}

fn transfer_time(bytes: usize, rate: Option<f64>) -> Duration {
    rate.map_or(Duration::ZERO, |r| Duration::from_secs_f64(bytes as f64 / r.max(1.0)))
}

/// One client on the raw socket: a line feed ends each message.
fn serve_socket(stream: TcpStream, instrument: Weak<Mutex<Instrument>>, count: Arc<AtomicUsize>, o: Options) {
    let _ = stream.set_nodelay(true);
    let Ok(mut out) = stream.try_clone() else { return };
    let mut lines = BufReader::new(stream);
    let mut line = Vec::new();
    loop {
        line.clear();
        match lines.read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        count.fetch_add(1, Ordering::SeqCst);
        let Some(i) = instrument.upgrade() else { return };
        let answer = i.lock().unwrap().message(&String::from_utf8_lossy(&line));
        drop(i);
        let Some(answer) = answer else { continue };
        std::thread::sleep(o.delay);
        // Slowly where a rate is set: a piece at a time.
        let piece = o.rate.map_or(answer.len(), |r| (r / 50.0).max(1.0) as usize);
        for part in answer.chunks(piece.max(1)) {
            if out.write_all(part).is_err() {
                return;
            }
            std::thread::sleep(transfer_time(part.len(), o.rate));
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Stopped,
    Running,
    /// Waiting for one capture, then stopped.
    Single,
}

/// An error for the queue: its number and text.
type Fail = (i32, &'static str);

const UNDEFINED: Fail = (-113, "Undefined header");
const ILLEGAL: Fail = (-224, "Illegal parameter value");
const MISSING: Fail = (-109, "Missing parameter");
const CONFLICT: Fail = (-221, "Settings conflict");
const NO_DATA: Fail = (-230, "Data corrupt or stale");

/// The trigger settings the scope keeps, also those its present trigger does not use.
#[derive(Clone, Copy, Debug)]
struct Memory {
    /// `None` for the external input.
    source: Option<usize>,
    pulse: bool,
    slope: Slope,
    level: f64,
    holdoff: f64,
    width_is: WidthIs,
    width: f64,
}

impl Memory {
    fn on(&self) -> TriggerOn {
        let kind = match self.pulse {
            true => Kind::Pulse { width_is: self.width_is, width: self.width },
            false => Kind::Edge,
        };
        match self.source {
            Some(channel) => TriggerOn::Channel {
                channel,
                condition: Condition { kind, slope: self.slope, level: self.level, holdoff: self.holdoff },
            },
            None => TriggerOn::External { slope: self.slope, holdoff: self.holdoff },
        }
    }

    /// Take what the scope made of it.
    fn took(&mut self, on: &TriggerOn) {
        match *on {
            TriggerOn::Channel { channel, condition } => {
                self.source = Some(channel);
                (self.slope, self.level, self.holdoff) = (condition.slope, condition.level, condition.holdoff);
                self.pulse = matches!(condition.kind, Kind::Pulse { .. });
                if let Kind::Pulse { width_is, width } = condition.kind {
                    (self.width_is, self.width) = (width_is, width);
                }
            }
            TriggerOn::External { slope, holdoff } => {
                (self.source, self.slope, self.holdoff) = (None, slope, holdoff);
            }
            TriggerOn::Alternate(_) => {}
        }
    }
}

struct Instrument {
    scope: MockScope,
    setup: Setup,
    trigger: Memory,
    mode: Mode,
    last: Option<Capture>,
    count: u64,
    errors: VecDeque<Fail>,
    /// `:WAVeform:SOURce`, from 0.
    source: usize,
}

impl Instrument {
    fn new(waves: Vec<Wave>) -> Instrument {
        let scope = MockScope::new(waves, Panel::default(), clock::system());
        let mut i = Instrument {
            scope,
            setup: mock::default_setup(),
            trigger: Memory {
                source: Some(0),
                pulse: false,
                slope: Slope::Rising,
                level: 0.0,
                holdoff: 100e-9,
                width_is: WidthIs::Longer,
                width: 1e-6,
            },
            mode: Mode::Stopped,
            last: None,
            count: 0,
            errors: VecDeque::new(),
            source: 0,
        };
        i.reset();
        i
    }

    fn reset(&mut self) {
        let _ = self.scope.stop();
        self.mode = Mode::Stopped;
        let setup = mock::default_setup();
        self.setup = self.scope.apply(&setup).unwrap_or(setup);
        self.trigger.took(&self.setup.trigger.on);
        self.source = 0;
    }

    /// Take a capture when one is due.
    fn step(&mut self) {
        if self.mode == Mode::Stopped {
            return;
        }
        if let Ok(Event::Capture(c)) = self.scope.poll(Duration::ZERO) {
            self.last = Some(c);
            self.count += 1;
            if self.mode == Mode::Single || self.setup.trigger.sweep == Sweep::Single {
                let _ = self.scope.stop();
                self.mode = Mode::Stopped;
            }
        }
    }

    /// Carry out a message; its answers, joined, with their end.
    fn message(&mut self, text: &str) -> Option<Vec<u8>> {
        let mut answers: Vec<Vec<u8>> = Vec::new();
        let mut path: Vec<String> = Vec::new();
        for part in text.trim().split(';') {
            let part = part.trim();
            if part.is_empty() {
                continue;
            }
            let (header, argument) = part.split_once(char::is_whitespace).unwrap_or((part, ""));
            let (header, query) = match header.strip_suffix('?') {
                Some(h) => (h, true),
                None => (header, false),
            };
            // A header without its leading colon is taken below the one before it.
            let words: Vec<String> = match header.strip_prefix(':') {
                Some(h) => h.split(':').map(str::to_string).collect(),
                None if header.starts_with('*') => vec![header.to_string()],
                None => path.iter().cloned().chain(header.split(':').map(str::to_string)).collect(),
            };
            if !header.starts_with('*') {
                path = words[..words.len() - 1].to_vec();
            }
            match self.command(&words, argument.trim(), query) {
                Ok(Some(answer)) => answers.push(answer),
                Ok(None) => {}
                Err(fail) => self.fail(fail),
            }
        }
        if answers.is_empty() {
            return None;
        }
        let mut out = answers.join(&b';');
        out.push(b'\n');
        Some(out)
    }

    fn fail(&mut self, fail: Fail) {
        if self.errors.len() < 20 {
            self.errors.push_back(fail);
        }
    }

    /// Change the setting through the scope, which rounds it or refuses it whole.
    fn change(&mut self, edit: impl FnOnce(&mut Setup, &mut Memory)) -> Result<(), Fail> {
        let (mut want, mut memory) = (self.setup.clone(), self.trigger);
        edit(&mut want, &mut memory);
        want.trigger.on = memory.on();
        match self.scope.apply(&want) {
            Ok(got) => {
                self.trigger = memory;
                self.trigger.took(&got.trigger.on);
                self.setup = got;
                Ok(())
            }
            Err(Error::Unsupported(_)) => Err(CONFLICT),
            Err(_) => Err(ILLEGAL),
        }
    }

    fn command(&mut self, words: &[String], arg: &str, query: bool) -> Result<Option<Vec<u8>>, Fail> {
        let text = |t: String| Ok(Some(t.into_bytes()));
        let is = |pattern: &str| matches(pattern, words);
        let number = || arg.parse::<f64>().map_err(|_| if arg.is_empty() { MISSING } else { ILLEGAL });
        let switch = || match arg.to_ascii_uppercase().as_str() {
            "ON" | "1" => Ok(true),
            "OFF" | "0" => Ok(false),
            "" => Err(MISSING),
            _ => Err(ILLEGAL),
        };
        let word = |options: &[&str]| {
            let found = options.iter().position(|o| word_is(o, arg));
            found.ok_or(if arg.is_empty() { MISSING } else { ILLEGAL })
        };
        let channel = |n: usize| if (1..=2).contains(&n) { Ok(n - 1) } else { Err(UNDEFINED) };

        if words.len() == 1 && words[0].starts_with('*') {
            let common = words[0].to_ascii_uppercase();
            return match (common.as_str(), query) {
                ("*IDN", true) => text(format!("{MAKER},{MODEL},{SERIAL},1.0")),
                ("*RST", false) => {
                    self.reset();
                    Ok(None)
                }
                ("*CLS", false) => {
                    self.errors.clear();
                    Ok(None)
                }
                ("*OPC", true) => text("1".into()),
                ("*OPC" | "*WAI", false) => Ok(None),
                ("*ESR", true) => text("0".into()),
                ("*STB", true) => text(if self.errors.is_empty() { "0" } else { "4" }.into()),
                _ => Err(UNDEFINED),
            };
        }
        if (is("SYSTem:ERRor").is_some() || is("SYSTem:ERRor:NEXT").is_some()) && query {
            let (code, what) = self.errors.pop_front().unwrap_or((0, "No error"));
            return text(format!("{code},\"{what}\""));
        }
        if let Some(n) = is("CHANnel#:DISPlay") {
            let c = channel(n)?;
            if query {
                return text((self.setup.channels[c].on as u8).to_string());
            }
            let on = switch()?;
            return self.change(|s, _| s.channels[c].on = on).map(|_| None);
        }
        if let Some(n) = is("CHANnel#:COUPling") {
            let c = channel(n)?;
            let names = ["DC", "AC", "GND"];
            if query {
                let at = [Coupling::DC, Coupling::AC, Coupling::Ground]
                    .iter()
                    .position(|&x| x == self.setup.channels[c].coupling);
                return text(names[at.unwrap_or(0)].into());
            }
            let coupling = [Coupling::DC, Coupling::AC, Coupling::Ground][word(&names)?];
            return self.change(|s, _| s.channels[c].coupling = coupling).map(|_| None);
        }
        if let Some(n) = is("CHANnel#:SCALe") {
            let c = channel(n)?;
            if query {
                return text(self.setup.channels[c].volts_per_div.to_string());
            }
            let v = positive(number()?)?;
            return self.change(|s, _| s.channels[c].volts_per_div = v).map(|_| None);
        }
        if let Some(n) = is("CHANnel#:OFFSet") {
            let c = channel(n)?;
            if query {
                return text(self.setup.channels[c].offset.to_string());
            }
            let v = finite(number()?)?;
            return self.change(|s, _| s.channels[c].offset = v).map(|_| None);
        }
        if is("ACQuire:SRATe").is_some() {
            if query {
                return text(self.setup.sample_rate.to_string());
            }
            let v = positive(number()?)?;
            return self.change(|s, _| s.sample_rate = v).map(|_| None);
        }
        if is("ACQuire:PEAK").is_some() {
            if query {
                return text((self.setup.peak_detect as u8).to_string());
            }
            let on = switch()?;
            return self.change(|s, _| s.peak_detect = on).map(|_| None);
        }
        if is("ACQuire:POINts").is_some() && query {
            return text(mock::RECORD.to_string());
        }
        if is("ACQuire:COUNt").is_some() && query {
            return text(self.count.to_string());
        }
        if is("TRIGger:POSition").is_some() {
            if query {
                return text(self.setup.trigger_at.to_string());
            }
            let v = finite(number()?)?;
            return self.change(|s, _| s.trigger_at = v).map(|_| None);
        }
        if is("TRIGger:SWEep").is_some() {
            let names = ["AUTO", "NORMal", "SINGle"];
            let sweeps = [Sweep::Auto, Sweep::Normal, Sweep::Single];
            if query {
                let at = sweeps.iter().position(|&x| x == self.setup.trigger.sweep).unwrap_or(0);
                return text(short(names[at]));
            }
            let sweep = sweeps[word(&names)?];
            return self.change(|s, _| s.trigger.sweep = sweep).map(|_| None);
        }
        if is("TRIGger:SOURce").is_some() {
            if query {
                return text(self.trigger.source.map_or("EXT".into(), |c| format!("CHAN{}", c + 1)));
            }
            let source = match arg.to_ascii_uppercase().as_str() {
                "EXT" | "EXTERNAL" => None,
                a => {
                    let n = matches("CHANnel#", &[a.to_string()]).ok_or(ILLEGAL)?;
                    Some(channel(n).map_err(|_| ILLEGAL)?)
                }
            };
            return self.change(|_, m| m.source = source).map(|_| None);
        }
        if is("TRIGger:TYPE").is_some() {
            if query {
                return text(if self.trigger.pulse { "PULS" } else { "EDGE" }.into());
            }
            let pulse = word(&["EDGE", "PULSe"])? == 1;
            return self.change(|_, m| m.pulse = pulse).map(|_| None);
        }
        if is("TRIGger:SLOPe").is_some() {
            if query {
                return text(if self.trigger.slope == Slope::Rising { "POS" } else { "NEG" }.into());
            }
            let slope = [Slope::Rising, Slope::Falling][word(&["POSitive", "NEGative"])?];
            return self.change(|_, m| m.slope = slope).map(|_| None);
        }
        if is("TRIGger:LEVel").is_some() {
            if query {
                return text(self.trigger.level.to_string());
            }
            let v = finite(number()?)?;
            return self.change(|_, m| m.level = v).map(|_| None);
        }
        if is("TRIGger:HOLDoff").is_some() {
            if query {
                return text(self.trigger.holdoff.to_string());
            }
            let v = positive(number()?)?;
            return self.change(|_, m| m.holdoff = v).map(|_| None);
        }
        if is("TRIGger:PULSe:CONDition").is_some() {
            let names = ["GT", "EQ", "LT"];
            let all = [WidthIs::Longer, WidthIs::Equal, WidthIs::Shorter];
            if query {
                let at = all.iter().position(|&x| x == self.trigger.width_is).unwrap_or(0);
                return text(names[at].into());
            }
            let width_is = all[word(&names)?];
            return self.change(|_, m| m.width_is = width_is).map(|_| None);
        }
        if is("TRIGger:PULSe:WIDTh").is_some() {
            if query {
                return text(self.trigger.width.to_string());
            }
            let v = positive(number()?)?;
            return self.change(|_, m| m.width = v).map(|_| None);
        }
        if is("TRIGger:STATus").is_some() && query {
            let state = match self.mode {
                Mode::Stopped => "STOP",
                Mode::Single => "WAIT",
                Mode::Running => "RUN",
            };
            return text(state.into());
        }
        if is("TRIGger:FORCe").is_some() && !query {
            let _ = self.scope.force_trigger();
            return Ok(None);
        }
        for (pattern, mode) in [("RUN", Mode::Running), ("SINGle", Mode::Single), ("STOP", Mode::Stopped)] {
            if is(pattern).is_some() && !query {
                let _ = self.scope.stop();
                if mode != Mode::Stopped {
                    let _ = self.scope.start(Acquisition::Triggered);
                }
                self.mode = mode;
                return Ok(None);
            }
        }
        if is("WAVeform:SOURce").is_some() {
            if query {
                return text(format!("CHAN{}", self.source + 1));
            }
            let n = matches("CHANnel#", &[arg.to_string()]).ok_or(ILLEGAL)?;
            self.source = channel(n).map_err(|_| ILLEGAL)?;
            return Ok(None);
        }
        if is("WAVeform:FORMat").is_some() {
            if query {
                return text("BYTE".into());
            }
            return word(&["BYTE"]).map(|_| None);
        }
        if is("WAVeform:PREamble").is_some() && query {
            let c = self.last.as_ref().ok_or(NO_DATA)?;
            let samples = c.channels.get(self.source).and_then(Option::as_ref);
            let triggered = c.triggered.as_ref().and_then(|t| t.get(self.source).copied()).unwrap_or(false);
            let p = Preamble {
                points: samples.map_or(0, |s| s.len()),
                rate: c.sample_rate,
                trigger_at: c.trigger_at,
                volts_per_step: samples.map_or(0.0, |s| s.volts_per_step),
                volts_at_zero: samples.map_or(0.0, |s| s.volts_at_zero),
                triggered,
                count: self.count,
            };
            return text(p.text());
        }
        if is("WAVeform:DATA").is_some() && query {
            let c = self.last.as_ref().ok_or(NO_DATA)?;
            let samples = c.channels.get(self.source).and_then(Option::as_ref).ok_or(NO_DATA)?;
            let bytes: Vec<u8> = samples.raw.iter().map(|&r| r.clamp(-128, 127) as i8 as u8).collect();
            return Ok(Some(make_block(&bytes)));
        }
        Err(UNDEFINED)
    }
}

fn positive(v: f64) -> Result<f64, Fail> {
    if v.is_finite() && v > 0.0 { Ok(v) } else { Err(ILLEGAL) }
}

fn finite(v: f64) -> Result<f64, Fail> {
    if v.is_finite() { Ok(v) } else { Err(ILLEGAL) }
}

/// The short form of a mnemonic: its capitals.
fn short(mnemonic: &str) -> String {
    mnemonic.chars().filter(char::is_ascii_uppercase).collect()
}

/// Whether `word` is `mnemonic` (`NORMal`) in its short or long form, case ignored.
fn word_is(mnemonic: &str, word: &str) -> bool {
    let word = word.to_ascii_uppercase();
    word == short(mnemonic) || word == mnemonic.to_ascii_uppercase()
}

/// Whether `words` are the header `pattern` (`CHANnel#:SCALe`; `#` stands for a number,
/// 1 when left out), and the number if so (1 where the pattern has none).
fn matches(pattern: &str, words: &[String]) -> Option<usize> {
    let parts: Vec<&str> = pattern.split(':').collect();
    if parts.len() != words.len() {
        return None;
    }
    let mut number = 1;
    for (part, word) in parts.iter().zip(words) {
        match part.strip_suffix('#') {
            Some(mnemonic) => {
                let digits = word.len() - word.trim_end_matches(|c: char| c.is_ascii_digit()).len();
                let (name, n) = word.split_at(word.len() - digits);
                if !word_is(mnemonic, name) {
                    return None;
                }
                number = if n.is_empty() { 1 } else { n.parse().ok()? };
            }
            None if word_is(part, word) => {}
            None => return None,
        }
    }
    Some(number)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(i: &mut Instrument, message: &str) -> String {
        i.message(message).map(|a| String::from_utf8_lossy(&a).trim_end().to_string()).unwrap_or_default()
    }

    #[test]
    fn headers_are_read_long_short_and_in_any_case() {
        let w = |t: &str| t.split(':').map(str::to_string).collect::<Vec<_>>();
        assert_eq!(matches("CHANnel#:SCALe", &w("CHAN2:SCAL")), Some(2));
        assert_eq!(matches("CHANnel#:SCALe", &w("channel1:scale")), Some(1));
        assert_eq!(matches("CHANnel#:SCALe", &w("Chan:Scal")), Some(1));
        assert_eq!(matches("CHANnel#:SCALe", &w("CHANN1:SCAL")), None);
        assert_eq!(matches("CHANnel#:SCALe", &w("CHAN1")), None);
        assert!(word_is("NORMal", "norm") && word_is("NORMal", "NORMAL") && !word_is("NORMal", "NOR"));
    }

    #[test]
    fn it_answers_rounds_and_queues_errors() {
        let mut i = Instrument::new(vec![]);
        assert_eq!(ask(&mut i, "*IDN?"), "OWNO,Mock SCPI scope,MOCK0001,1.0");
        // Several commands in one message, one below the other, and their answers.
        assert_eq!(ask(&mut i, ":CHAN1:SCAL 0.03;OFFS 3;:CHAN1:SCAL?;OFFS?"), "0.02;1");
        assert_eq!(ask(&mut i, ":ACQ:SRAT 2.5e6;:ACQUIRE:SRATE?"), "2000000");
        assert_eq!(ask(&mut i, "SYST:ERR?"), "0,\"No error\"");
        // Refused whole, nothing taken.
        assert_eq!(ask(&mut i, ":CHAN2:COUP GND;:CHAN2:COUP?;:ACQ:PEAK ON;:BOGUS 1;:CHAN1:SCAL x"), "DC");
        assert_eq!(ask(&mut i, "*STB?"), "4");
        assert_eq!(ask(&mut i, "SYST:ERR?;:SYST:ERR?"), "-221,\"Settings conflict\";-221,\"Settings conflict\"");
        // Below the one before: `ERR?` after `:SYST:ERR?`.
        assert_eq!(ask(&mut i, ":SYST:ERR?;ERR?"), "-113,\"Undefined header\";-224,\"Illegal parameter value\"");
        assert_eq!(ask(&mut i, ":TRIG:SOUR EXT;:TRIG:SOUR?;:TRIG:SOUR CHAN2;:TRIG:LEV 9;:TRIG:LEV?"), "EXT;2.5");
        assert!(matches!(i.setup.trigger.on, TriggerOn::Channel { channel: 1, .. }));
        assert_eq!(ask(&mut i, ":WAV:DATA?;:SYST:ERR?"), "-230,\"Data corrupt or stale\"");
        ask(&mut i, "*RST");
        assert_eq!(i.setup, mock::default_setup());
    }

    #[test]
    fn a_single_capture_is_held_until_read() {
        let mut i = Instrument::new(mock::MockDriver::default().waves);
        assert_eq!(ask(&mut i, ":TRIG:SWE NORM;:SING;:TRIG:STAT?"), "WAIT");
        for _ in 0..1000 {
            i.step();
            if i.mode == Mode::Stopped {
                break;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(ask(&mut i, ":TRIG:STAT?;:ACQ:COUN?"), "STOP;1");
        let pre = Preamble::parse(&ask(&mut i, ":WAV:SOUR CHAN1;:WAV:PRE?")).unwrap();
        assert_eq!((pre.points, pre.rate, pre.trigger_at, pre.triggered, pre.count), (1000, 1e6, 500.0, true, 1));
        let block = i.message(":WAV:DATA?").unwrap();
        assert!(block.starts_with(b"#41000") && block.len() == 1000 + 6 + 1);
        // Held: steps take no new one.
        i.step();
        assert_eq!(ask(&mut i, ":ACQ:COUN?"), "1");
    }
}
