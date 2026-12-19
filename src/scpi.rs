//! Remote control in the style of SCPI: a line of text in, answers out. It is a front
//! end on the core's API, so it drives the window and a scope without one alike. It
//! sets the scope and reads captures; it never touches files.

mod generator;

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};

use ownoscope_instruments::owno_scpi;
use ownoscope_instruments::scope::Samples;
use ownoscope_instruments::scope::capabilities::nearest;
use serde_json::json;

use crate::acquisition::api::{self, ChannelChange as Ch, TriggerChange as Tr};
use crate::acquisition::{Change, Command, Core, Frame, Status};
use crate::analysis;
use crate::autoset::{AutoSet, Step};
use crate::mask::Envelope;
use crate::measure::{DelaySettings, Metric};
use crate::selftest::{self, SelfTest};
use crate::settings::*;
use crate::setup;

/// How long a query waits for a capture unless told otherwise.
const TIMEOUT: f64 = 10.0;
/// Extra time the relays take after a change of ranges.
const RELAYS: f64 = 0.3;
/// Errors kept until they are asked for.
const MOST_ERRORS: usize = 20;
/// What a reading that cannot be given reads, as SCPI has it.
pub const NOT_A_NUMBER: &str = "9.9E37";

/// The words of the commands, with the short form in capitals.
const WORDS: [&str; 71] = [
    "RUN",
    "STOP",
    "SINGle",
    "FORCe",
    "AUToset",
    "ACQuire",
    "MODE",
    "AVERage",
    "HRESolution",
    "CHANnel",
    "DISPlay",
    "SCALe",
    "POSition",
    "COUPling",
    "PROBe",
    "INVert",
    "TIMebase",
    "TRIGger",
    "SOURce",
    "SLOPe",
    "LEVel",
    "TYPE",
    "WIDTh",
    "WHEN",
    "HOLDoff",
    "STATus",
    "MEASure",
    "ALL",
    "DELay",
    "WAVeform",
    "FORMat",
    "PREamble",
    "DATA",
    "CAPTure",
    "WAIT",
    "RELease",
    "SYSTem",
    "ERRor",
    "SETTings",
    "IDN",
    "OPC",
    "SELFtest",
    "RST",
    "ALTernate",
    "MULTi",
    "EXTernal",
    "VIDeo",
    "STANdard",
    "SYNC",
    "LNUMber",
    "MASK",
    "CREate",
    "STATe",
    "CLEar",
    "COUNt",
    "RESult",
    "SETup",
    "NEXT",
    "GENerator",
    "SHAPe",
    "OFFSet",
    "OUTPut",
    "FIRe",
    "SWEep",
    "IMPedance",
    "ESS",
    "TONes",
    "POINts",
    "LEVel",
    "FREQuency",
    "DUTY",
];

/// The names of the readings in `:MEASure:<name>?`.
const READINGS: [(&str, Metric); 21] = [
    ("FREQuency", Metric::Frequency),
    ("PERiod", Metric::Period),
    ("VPP", Metric::Vpp),
    ("VMAX", Metric::Max),
    ("VMIN", Metric::Min),
    ("MEAN", Metric::Mean),
    ("RMS", Metric::Rms),
    ("TOP", Metric::Top),
    ("BASE", Metric::Base),
    ("AMPLitude", Metric::Amplitude),
    ("DUTY", Metric::Duty),
    ("NDUTy", Metric::NegDuty),
    ("PWIDth", Metric::PosWidth),
    ("NWIDth", Metric::NegWidth),
    ("RISE", Metric::Rise),
    ("FALL", Metric::Fall),
    ("OVERshoot", Metric::Overshoot),
    ("PREShoot", Metric::Preshoot),
    ("PHASe", Metric::Phase),
    ("CREst", Metric::Crest),
    ("PFACtor", Metric::PowerFactor),
];

/// What a reading of `:MEASure:ALL?` is called on screen, by its short name.
pub fn reading_label(name: &str) -> Option<&'static str> {
    READINGS.iter().find(|r| short(r.0) == name).map(|r| r.1.label())
}

#[derive(Debug, PartialEq)]
pub enum Reply {
    Text(String),
    /// Binary data, sent as an IEEE 488.2 definite-length block.
    Block(Vec<u8>),
}

impl Reply {
    /// The bytes on the wire, with the end of line.
    pub fn bytes(&self) -> Vec<u8> {
        let mut out = match self {
            Reply::Text(t) => t.clone().into_bytes(),
            Reply::Block(data) => {
                let length = data.len().to_string();
                let mut out = format!("#{}{length}", length.len()).into_bytes();
                out.extend_from_slice(data);
                out
            }
        };
        out.push(b'\n');
        out
    }
}

/// Whether `text` is the word `pattern`, in its short or long form.
fn is_word(text: &str, pattern: &str) -> bool {
    let short: String = pattern.chars().filter(|c| !c.is_ascii_lowercase()).collect();
    text.eq_ignore_ascii_case(&short) || text.eq_ignore_ascii_case(pattern)
}

/// The short form of a word of a command, and the number after it.
fn node(text: &str) -> Result<(String, Option<usize>), String> {
    let letters = text.trim_end_matches(|c: char| c.is_ascii_digit());
    let number = text[letters.len()..].parse().ok();
    WORDS
        .iter()
        .chain(READINGS.iter().map(|r| &r.0))
        .find(|w| is_word(letters, w))
        .map(|w| (w.chars().filter(|c| !c.is_ascii_lowercase()).collect(), number))
        .ok_or_else(|| format!("unknown command word {text:?}"))
}

/// A number, with a unit and one of the prefixes p n u µ m k M, as `2ms` or `500mV`.
pub fn number(text: &str) -> Result<f64, String> {
    let t = text.trim();
    let lower = t.to_ascii_lowercase();
    let unit = ["hz", "v", "a", "s"].iter().find(|u| lower.ends_with(**u)).map_or(0, |u| u.len());
    let t = t[..t.len() - unit].trim_end();
    let (t, factor) = match t.chars().last() {
        Some('p') => (&t[..t.len() - 1], 1e-12),
        Some('n') => (&t[..t.len() - 1], 1e-9),
        Some('u') => (&t[..t.len() - 1], 1e-6),
        Some(c @ 'µ') => (&t[..t.len() - c.len_utf8()], 1e-6),
        Some('m') => (&t[..t.len() - 1], 1e-3),
        Some('k' | 'K') => (&t[..t.len() - 1], 1e3),
        Some('M') => (&t[..t.len() - 1], 1e6),
        _ => (t, 1.0),
    };
    let t = t.trim();
    // Through the text where possible: "10u" is then the same number as "10e-6".
    let exact = format!("{t}e{}", f64::log10(factor).round()).parse::<f64>();
    exact
        .or_else(|_| t.parse::<f64>().map(|v| v * factor))
        .ok()
        .filter(|v| v.is_finite())
        .ok_or_else(|| format!("{text:?} is no number"))
}

fn switch(text: &str) -> Result<bool, String> {
    match text.to_ascii_uppercase().as_str() {
        "ON" | "1" => Ok(true),
        "OFF" | "0" => Ok(false),
        _ => Err(format!("{text:?} is neither ON nor OFF")),
    }
}

/// A channel named as `CH1`, `CHAN2`, `1` or `2`, of the `have` the scope has.
fn channel(text: &str, have: usize) -> Result<usize, String> {
    let digits = text.trim_start_matches(|c: char| c.is_ascii_alphabetic());
    let name = &text[..text.len() - digits.len()];
    let named = name.is_empty() || name.eq_ignore_ascii_case("CH") || is_word(name, "CHANnel");
    match digits.parse::<usize>() {
        Ok(n) if named && (1..=have).contains(&n) => Ok(n - 1),
        _ if have < 2 => Err(format!("{text:?} is no channel: CH1")),
        _ => Err(format!("{text:?} is no channel: CH1 to CH{have}")),
    }
}

/// An error where the scope that is open has no such thing: it would be put back.
fn has(there: bool, what: &str) -> Result<(), String> {
    if there { Ok(()) } else { Err(format!("this scope has no {what}")) }
}

/// One of some words, as their place in the list.
fn choice(text: &str, words: &[&str]) -> Result<usize, String> {
    words.iter().position(|w| is_word(text, w)).ok_or_else(|| format!("{text:?} is not one of {}", words.join(", ")))
}

fn short(word: &str) -> String {
    word.chars().filter(|c| !c.is_ascii_lowercase()).collect()
}

fn flag(on: bool) -> Reply {
    Reply::Text(u8::from(on).to_string())
}

fn value(v: f64) -> Reply {
    Reply::Text(format!("{v:e}"))
}

/// One client's view of the scope.
pub struct Instrument {
    core: Core,
    errors: VecDeque<String>,
    /// Binary waveform data instead of text.
    binary: bool,
    source: usize,
    generator: generator::Held,
    /// The capture the queries read, when one is held.
    held: Option<Arc<Frame>>,
    /// Captures from before this moment may show the scope as it was.
    settled: Option<Instant>,
    pub timeout: f64,
}

impl Instrument {
    pub fn new(core: Core) -> Instrument {
        Instrument {
            core,
            errors: VecDeque::new(),
            binary: false,
            source: 0,
            generator: generator::Held::default(),
            held: None,
            settled: None,
            timeout: TIMEOUT,
        }
    }

    fn settings(&self) -> Settings {
        self.core.settings()
    }

    /// Ask the core, and wait for the change to show in what is read afterwards.
    fn send(&mut self, command: Command) {
        let before = self.settings();
        self.core.send(command);
        self.held = None;
        let after = self.settings();
        if before != after {
            let relays = if before.ch != after.ch { RELAYS } else { 0.0 };
            let wait = Duration::from_secs_f64((HDIVS * after.tdiv() + 0.05 + relays).min(30.0));
            self.settled = Some(Instant::now() + wait);
        }
    }

    /// Change settings, as the core checks them.
    fn change(&mut self, changes: impl IntoIterator<Item = Change>) {
        self.send(Command::Checked(changes.into_iter().collect()));
    }

    /// Change settings that hang together as `edit` does them.
    fn edit(&mut self, edit: impl FnOnce(&mut Settings)) {
        let before = self.settings();
        let mut after = before;
        edit(&mut after);
        for command in api::diff(&before, &after) {
            self.send(match command {
                Command::Change(changes) => Command::Checked(changes),
                other => other,
            });
        }
    }

    /// Why no capture can come, if something is wrong.
    fn trouble(&self) -> Result<(), String> {
        match &self.core.status() {
            Status::Error(e) => Err(e.clone()),
            Status::NeedFirmware(_) => Err("the scope needs its FPGA firmware".into()),
            _ => Ok(()),
        }
    }

    /// Wait until what was changed last has taken effect.
    fn settle(&mut self) {
        if let Some(until) = self.settled.take() {
            std::thread::sleep(until.saturating_duration_since(Instant::now()));
        }
    }

    fn latest(&self) -> Option<Arc<Frame>> {
        self.core.latest()
    }

    /// A new capture made with the settings as they are; the last one when stopped.
    fn fresh(&mut self, timeout: f64) -> Result<Arc<Frame>, String> {
        self.settle();
        let seen = self.latest().map_or(0, |f| f.seq);
        let began = Instant::now();
        loop {
            self.trouble()?;
            let s = self.settings();
            if let Some(f) = self.latest() {
                if !s.running {
                    return Ok(f);
                }
                if f.seq > seen && f.settings == s {
                    return Ok(f);
                }
            }
            if began.elapsed().as_secs_f64() > timeout {
                let why = if !s.running {
                    "stopped, and nothing was captured"
                } else if s.trigger.mode != TrigMode::Auto {
                    "no capture arrived: does the signal reach the trigger?"
                } else {
                    "no capture arrived"
                };
                return Err(why.into());
            }
            std::thread::sleep(Duration::from_millis(3));
        }
    }

    /// The capture a query reads.
    fn capture(&mut self) -> Result<Arc<Frame>, String> {
        match &self.held {
            Some(f) => Ok(f.clone()),
            None => self.fresh(self.timeout),
        }
    }

    /// `:MASK:CREate CH1[,time,level]`: limits around a fresh capture of the channel,
    /// with room to either side and above and below in divisions (0.2 and 0.4 unless
    /// given), in place of that channel's limits.
    fn make_mask(&mut self, args: &[&str]) -> Result<(), String> {
        let c = channel(args.first().ok_or(":MASK:CREate needs a channel")?, self.settings().channels())?;
        let room = |i: usize, usual: f64| -> Result<f64, String> {
            let v = args.get(i).map_or(Ok(usual), |a| number(a))?;
            if (0.0..=5.0).contains(&v) { Ok(v) } else { Err("the room goes from 0 to 5 divisions".into()) }
        };
        let (time, level) = (room(1, 0.2)?, room(2, 0.4)?);
        // Only triggered captures are judged: one that ran free in Auto mode lies
        // anywhere in time.
        let began = Instant::now();
        let f = loop {
            let f = self.capture()?;
            if f.triggered {
                break f;
            }
            if self.held.is_some() || !self.settings().running || began.elapsed().as_secs_f64() > self.timeout {
                return Err("the capture was not triggered: a mask is made from a triggered one".into());
            }
        };
        let s = &f.settings;
        let envelope = Envelope::around(&f, c, s.t_left(), s.t_right(), time * s.tdiv(), level * s.ch[c].vdiv())
            .ok_or_else(|| format!("CH{} has nothing on screen to make a mask from", c + 1))?;
        let mut mask = self.core.mask().read().mask.clone();
        mask.envelopes.retain(|e| e.channel.index() != c);
        mask.envelopes.push(envelope);
        self.core.send(api::MaskCommand::Set(mask));
        Ok(())
    }

    fn auto_set(&mut self) -> Result<String, String> {
        let start = Instant::now();
        let mut auto = AutoSet::start(self.settings(), Duration::ZERO);
        auto.ignore_crosstalk = self.core.ignore_crosstalk();
        let mut seen = self.latest().map_or(0, |f| f.seq);
        let wanted = auto.wanted;
        self.send(Command::Load(wanted));
        let mut wanted = self.settings();
        loop {
            self.trouble()?;
            if start.elapsed() > auto.deadline() {
                let original = auto.original;
                self.send(Command::Load(original));
                return Err("auto set gave up: no captures arrived".into());
            }
            if self.settings() != wanted {
                return Err("auto set stopped: the settings were changed".into());
            }
            let Some(f) = self.latest().filter(|f| f.seq > seen) else {
                std::thread::sleep(Duration::from_millis(3));
                continue;
            };
            seen = f.seq;
            match auto.frame(&f, start.elapsed()) {
                Step::Wait => {}
                Step::Apply(s) => {
                    self.send(Command::Load(s));
                    wanted = self.settings();
                }
                Step::Done(s, text) => {
                    self.send(Command::Load(s));
                    return Ok(text);
                }
            }
        }
    }

    /// Run the self-test: the verdict, then each range, between semicolons.
    fn self_test(&mut self) -> Result<String, String> {
        if self.core.soft_trigger().read().condition.is_some() {
            return Err("switch the software trigger off first".into());
        }
        let start = Instant::now();
        let from = self.settings();
        let mut test = SelfTest::start(from, Duration::ZERO);
        let first = test.wanted;
        let mut seen = self.latest().map_or(0, |f| f.seq);
        self.send(Command::Load(first));
        let mut wanted = self.settings();
        let result = loop {
            if let Err(e) = self.trouble() {
                break Err(e);
            }
            if start.elapsed() > test.deadline() {
                break Err("the self-test gave up: no captures arrived".into());
            }
            if self.settings() != wanted {
                return Err("the self-test stopped: the settings were changed".into());
            }
            let Some(f) = self.latest().filter(|f| f.seq > seen) else {
                std::thread::sleep(Duration::from_millis(3));
                continue;
            };
            seen = f.seq;
            match test.frame(&f, start.elapsed()) {
                selftest::Step::Wait => {}
                selftest::Step::Apply(s) => {
                    self.send(Command::Load(s));
                    wanted = self.settings();
                }
                selftest::Step::Done(_, report) => break Ok(report),
            }
        };
        self.send(Command::Load(from));
        let report = result?;
        let rows: Vec<String> = report.rows.iter().map(|r| r.text()).collect();
        Ok(format!("{}; {}", report.verdict(), rows.join("; ")))
    }

    /// Everything about the scope's settings, as JSON.
    fn settings_json(&self) -> String {
        let s = self.settings();
        let status = match &self.core.status() {
            Status::Connected(info) => info.clone(),
            Status::Demo => "demo signal, no scope".into(),
            Status::Sound => "sound input, no scope".into(),
            Status::Error(e) => format!("error: {e}"),
            Status::NeedFirmware(_) => "the scope needs its FPGA firmware".into(),
            Status::Starting | Status::Searching | Status::Connecting => "looking for the scope".into(),
        };
        let channels: Vec<_> =
            s.ch.iter()
                .enumerate()
                .map(|(c, ch)| {
                    json!({
                        "channel": c + 1,
                        "name": ch.name,
                        "on": ch.on,
                        "per_div": ch.vdiv(),
                        "unit": ch.unit(),
                        "position_div": ch.offset_div,
                        "coupling": format!("{:?}", ch.coupling),
                        "probe": ch.probe,
                        "invert": ch.invert,
                    })
                })
                .collect();
        let t = s.trigger;
        json!({
            "status": status,
            "running": s.running,
            "channels": channels,
            "time_per_div_s": s.tdiv(),
            "sample_rate_hz": s.sample_rate(),
            "trigger_position": s.hpos,
            "trigger": {
                "source": if t.external { json!("external") } else { json!(t.source.index() + 1) },
                "alternate": t.alternate.then(|| {
                    let o = t.second;
                    json!({
                        "channel": s.alternate_source() + 1,
                        "type": format!("{:?}", o.kind),
                        "slope": format!("{:?}", o.slope),
                        "level": o.level,
                        "level2": o.level2,
                        "width_s": o.width,
                        "width_is": format!("{:?}", o.width_is),
                        "holdoff_s": o.holdoff,
                    })
                }),
                "type": format!("{:?}", t.kind),
                "mode": format!("{:?}", t.mode),
                "slope": format!("{:?}", t.slope),
                "level": t.level,
                "level2": t.level2,
                "width_s": t.width,
                "width_is": format!("{:?}", t.width_is),
                "holdoff_s": t.holdoff,
            },
            "acquire": s.acquire.label(),
            "average": s.average,
            "high_resolution_samples": s.hires,
            "software_trigger": self.core.soft_trigger().read().condition.is_some(),
        })
        .to_string()
    }

    fn identity(&self) -> String {
        let serial = match &self.core.status() {
            Status::Connected(info) => info.split(" · ").nth(1).unwrap_or("0").to_string(),
            Status::Demo => "DEMO".into(),
            _ => "0".into(),
        };
        format!("OWNO,Scope VDS1022,{serial},{}", env!("CARGO_PKG_VERSION"))
    }

    /// The part of a held or new capture of one channel that is on screen: the time of
    /// the first sample and the samples.
    fn trace(&mut self, c: usize) -> Result<(Arc<Frame>, f64, Vec<f32>), String> {
        let f = self.capture()?;
        let d = f.ch[c].as_ref().ok_or_else(|| format!("CH{} is off", c + 1))?;
        let r = f.range(f.settings.t_left(), f.settings.t_right(), d.len());
        let t0 = f.t0 + r.start as f64 * f.dt;
        let d = d[r].to_vec();
        Ok((f, t0, d))
    }

    /// The newest capture made with the settings as they are, as another OWNO Scope
    /// takes it, unless it is number `have`: in volts at the input, as captured.
    fn next_block(&self, have: u64) -> Option<owno_scpi::Block> {
        let f = self.latest()?;
        let want = setup::setup(&self.settings());
        let made_with = setup::setup(&f.settings);
        if f.seq == have || made_with != want {
            return None;
        }
        let t = &f.settings.trigger;
        let any = t.external || f.settings.alternating();
        let channels = (0..made_with.channels.len()).map(|c| {
            let data = f.unprocessed[c].as_ref().or(f.ch[c].as_ref())?;
            let ch = &f.settings.ch[c];
            let to_input = (ch.sign() * ch.scale()).recip();
            // Fine enough for what averaging gives, wide enough for the whole range.
            let volts_per_step = made_with.channels[c].volts_per_div / COUNTS_PER_DIV / 16.0;
            let volts_at_zero = made_with.channels[c].offset;
            let raw = data.iter().map(|&v| ((v as f64 * to_input - volts_at_zero) / volts_per_step).round() as i16);
            Some(Samples { raw: raw.collect(), volts_per_step, volts_at_zero })
        });
        let channels: Vec<_> = channels.collect();
        Some(owno_scpi::Block {
            number: f.seq,
            sample_rate: 1.0 / f.dt,
            trigger_at: -f.t0 / f.dt,
            triggered: (0..channels.len()).map(|c| f.triggered && (any || t.source.index() == c)).collect(),
            channels,
        })
    }

    fn measure(&mut self, name: &str, args: &[&str]) -> Result<Reply, String> {
        let f = self.capture()?;
        let s = &f.settings;
        let a = analysis::analyze(&f, s.t_left(), s.t_right(), &DelaySettings::default(), MathOp::Off);
        if name == "DEL" {
            return Ok(match a.delay {
                Some(d) => value(d.delay()),
                None => Reply::Text(NOT_A_NUMBER.into()),
            });
        }
        let c = match args.first() {
            Some(a) => channel(a, s.channels())?,
            None => self.source,
        };
        let m = a.meas[c].ok_or_else(|| format!("CH{} is off", c + 1))?;
        if a.clipped[c] {
            self.error(format!("CH{} is overloaded: its readings are wrong", c + 1));
        }
        let read = |metric: Metric| match metric.value(&m) {
            Some(v) if !a.clipped[c] => format!("{v:e}"),
            _ => NOT_A_NUMBER.into(),
        };
        if name == "ALL" {
            let all: Vec<String> = READINGS.iter().map(|(n, m)| format!("{}={}", short(n), read(*m))).collect();
            return Ok(Reply::Text(all.join(",")));
        }
        let (_, metric) = READINGS.iter().find(|(n, _)| short(n) == name).ok_or("unknown reading")?;
        Ok(Reply::Text(read(*metric)))
    }

    fn error(&mut self, text: String) {
        if self.errors.len() < MOST_ERRORS {
            self.errors.push_back(text);
        }
    }

    /// Carry out one command; the answer, if it is a query.
    fn command(&mut self, command: &str) -> Result<Option<Reply>, String> {
        let (head, rest) = command.split_once(char::is_whitespace).unwrap_or((command, ""));
        let args: Vec<&str> = rest.split(',').map(str::trim).filter(|a| !a.is_empty()).collect();
        let query = head.ends_with('?');
        let head = head.trim_end_matches('?').trim_start_matches([':', '*']);
        let nodes: Vec<(String, Option<usize>)> = head.split(':').map(node).collect::<Result<_, _>>()?;
        let path: Vec<&str> = nodes.iter().map(|n| n.0.as_str()).collect();
        let arg = || args.first().copied().ok_or_else(|| format!("{command:?} needs a value"));
        let s = self.settings();
        let text = |t: &str| Some(Reply::Text(t.to_string()));
        // The channel in the header, as in CHANnel2.
        let numbered = || match nodes.first().and_then(|n| n.1) {
            Some(n) if (1..=s.channels()).contains(&n) => Ok(n - 1),
            None => Ok(0),
            Some(n) => Err(format!("there is no channel {n}")),
        };
        let reply = match (path.as_slice(), query) {
            (["IDN"], true) => text(&self.identity()),
            (["OPC"], true) => {
                self.settle();
                text("1")
            }
            (["RST"], false) => {
                self.send(Command::Load(Settings { source: s.source, ..Settings::default() }));
                None
            }
            (["SYST", "ERR"], true) => Some(Reply::Text(match self.errors.pop_front() {
                Some(e) => format!("-100,\"{}\"", e.replace('"', "'")),
                None => "0,\"No error\"".into(),
            })),
            (["SYST", "SETT"], true) => Some(Reply::Text(self.settings_json())),
            (["SELF"], true) => Some(Reply::Text(self.self_test()?)),
            (["RUN"], false) => {
                self.send(Command::Run);
                None
            }
            (["STOP"], false) => {
                self.send(Command::Stop);
                None
            }
            (["SING"], false) => {
                self.send(Command::Single);
                None
            }
            (["FORC"], false) => {
                if !s.running || s.trigger.mode == TrigMode::Auto {
                    return Err("force is for Normal and Single mode while running".into());
                }
                self.core.send(Command::Force);
                None
            }
            (["AUT"], false) => {
                self.auto_set()?;
                None
            }
            // With a question mark it also says what it found.
            (["AUT"], true) => Some(Reply::Text(self.auto_set()?)),
            (["ACQ", "MODE"], false) => {
                let mode = Acquire::ALL[choice(arg()?, &["SAMPle", "PEAK", "HRESolution"])?];
                has(mode != Acquire::Peak || s.limits.peak_detect, "peak detect")?;
                self.change([Change::Acquire(mode)]);
                None
            }
            (["ACQ", "MODE"], true) => text(["SAMP", "PEAK", "HRES"][s.acquire as usize]),
            (["ACQ", "AVER"], false) => {
                let n = number(arg()?)?;
                if !(1.0..=64.0).contains(&n) {
                    return Err("averaging takes 1 to 64 captures".into());
                }
                self.change([Change::Average(n as u16)]);
                None
            }
            (["ACQ", "AVER"], true) => text(&s.average.to_string()),
            // The mean of High resolution: 0 lets the screen decide (up to 16).
            (["ACQ", "HRES"], false) => {
                let n = number(arg()?)?;
                if n != 0.0 && !(2.0..=crate::settings::MOST_HIRES as f64).contains(&n) {
                    return Err(format!(
                        "the mean takes 0 (automatic) or 2 to {} samples",
                        crate::settings::MOST_HIRES
                    ));
                }
                self.change([Change::HighRes(n as u16)]);
                None
            }
            (["ACQ", "HRES"], true) => text(&s.hires.to_string()),
            (["CHAN", what], _) => {
                let c = numbered()?;
                let ch = s.ch[c];
                match (*what, query) {
                    ("DISP", true) => Some(flag(ch.on)),
                    ("DISP", false) => {
                        let on = switch(arg()?)?;
                        self.change([Change::Channel(c, Ch::On(on))]);
                        None
                    }
                    ("SCAL", true) => Some(value(ch.vdiv())),
                    ("SCAL", false) => {
                        let v = number(arg()?)?;
                        if v <= 0.0 {
                            return Err("a scale is above zero".into());
                        }
                        // The nearest the scope has, as ratios go.
                        let range = s.limits.nearest_range(v / ch.scale());
                        self.change([Change::Channel(c, Ch::Range(s.limits.volts()[range]))]);
                        None
                    }
                    ("POS", true) => Some(value(ch.offset_div)),
                    ("POS", false) => {
                        let v = number(arg()?)?;
                        self.change([Change::Channel(c, Ch::Offset(v))]);
                        None
                    }
                    ("COUP", true) => text(&format!("{:?}", ch.coupling)),
                    ("COUP", false) => {
                        let way = [Coupling::DC, Coupling::AC, Coupling::GND][choice(arg()?, &["DC", "AC", "GND"])?];
                        has(s.limits.couples(way), "such coupling")?;
                        self.change([Change::Channel(c, Ch::Coupling(way))]);
                        None
                    }
                    ("PROB", true) => Some(value(ch.probe)),
                    ("PROB", false) => {
                        let v = number(arg()?)?;
                        if !PROBE_RANGE.contains(&v) {
                            return Err("the probe ratio is out of range".into());
                        }
                        self.change([Change::Channel(c, Ch::Probe(v))]);
                        None
                    }
                    ("INV", true) => Some(flag(ch.invert)),
                    ("INV", false) => {
                        let on = switch(arg()?)?;
                        self.change([Change::Channel(c, Ch::Invert(on))]);
                        None
                    }
                    _ => return Err(format!("unknown command {command:?}")),
                }
            }
            (["TIM", "SCAL"], true) => Some(value(s.tdiv())),
            (["TIM", "SCAL"], false) => {
                let v = number(arg()?)?;
                if v <= 0.0 {
                    return Err("a time per division is above zero".into());
                }
                let times = s.limits.times();
                self.change([Change::Timebase(times[nearest(times, v)])]);
                None
            }
            (["TIM", "POS"], true) => Some(value(s.hpos)),
            (["TIM", "POS"], false) => {
                let v = number(arg()?)?;
                if !(0.0..=1.0).contains(&v) {
                    return Err("the trigger position goes from 0 (left) to 1 (right)".into());
                }
                self.change([Change::Position(v)]);
                None
            }
            (["TRIG", "SOUR"], true) => match s.trigger.external {
                true => text("EXT"),
                false => text(&format!("CH{}", s.trigger.source.index() + 1)),
            },
            (["TRIG", "SOUR"], false) => {
                let name = arg()?;
                if is_word(name, "EXTernal") {
                    has(s.limits.trigger.external, "external trigger")?;
                    self.change([Change::Trigger(Tr::External(true)), Change::Trigger(Tr::Alternate(false))]);
                } else {
                    // Alternating, this chooses whose trigger the other commands set.
                    let c = channel(name, s.channels())?;
                    if !s.ch[c].on {
                        return Err(format!("CH{} is off", c + 1));
                    }
                    self.edit(|s| {
                        s.set_trigger_source(c);
                        s.trigger.external = false;
                    });
                }
                None
            }
            (["TRIG", "ALT"], true) => text(if s.trigger.alternate { "1" } else { "0" }),
            (["TRIG", "ALT"], false) => {
                let on = switch(arg()?)?;
                has(!on || s.limits.trigger.alternate, "alternate trigger")?;
                // Alternating, the multi port is no trigger input.
                let external = on.then_some(Change::Trigger(Tr::External(false)));
                self.change([Change::Trigger(Tr::Alternate(on))].into_iter().chain(external));
                None
            }
            (["MULT", "MODE"], true) => text(["TRIG", "PFA", "LEV"][s.multi as usize]),
            (["MULT", "MODE"], false) => {
                let uses = [MultiOut::Trigger, MultiOut::PassFail, MultiOut::Level];
                let multi = uses[choice(arg()?, &["TRIGger", "PFAil", "LEVel"])?];
                has(s.limits.multi_port, "multi port")?;
                self.core.send(Command::MultiHigh(false));
                self.change([Change::Multi(multi)]);
                None
            }
            (["MULT", "LEV"], true) => text(if self.core.multi_high() { "1" } else { "0" }),
            (["MULT", "LEV"], false) => {
                let high = switch(arg()?)?;
                has(s.limits.multi_port, "multi port")?;
                if s.multi != MultiOut::Level || s.trigger.external {
                    return Err("the multi port puts out a level only with :MULTi:MODE LEVel".into());
                }
                self.core.send(Command::MultiHigh(high));
                None
            }
            (["TRIG", "MODE"], true) => text(
                ["AUTO", "NORM", "SING"][match s.trigger.mode {
                    TrigMode::Auto => 0,
                    TrigMode::Normal => 1,
                    TrigMode::Single => 2,
                }],
            ),
            (["TRIG", "MODE"], false) => {
                let modes = [TrigMode::Auto, TrigMode::Normal, TrigMode::Single];
                let mode = modes[choice(arg()?, &["AUTO", "NORMal", "SINGle"])?];
                self.change([Change::Trigger(Tr::Mode(mode))]);
                None
            }
            (["TRIG", "TYPE"], true) => text(["EDGE", "PULS", "SLOP", "VID"][s.trigger.kind as usize]),
            (["TRIG", "TYPE"], false) => {
                let kinds = [TrigKind::Edge, TrigKind::Pulse, TrigKind::Slope, TrigKind::Video];
                let kind = kinds[choice(arg()?, &["EDGE", "PULSe", "SLOPe", "VIDeo"])?];
                has(s.limits.offers(kind), "such trigger")?;
                self.change([Change::Trigger(Tr::Kind(kind))]);
                None
            }
            (["TRIG", "VID", "STAN"], true) => text(["NTSC", "PAL", "SEC"][s.trigger.standard as usize]),
            (["TRIG", "VID", "STAN"], false) => {
                let standard = VideoStandard::ALL[choice(arg()?, &["NTSC", "PAL", "SECam"])?];
                self.change([Change::Trigger(Tr::Standard(standard))]);
                None
            }
            (["TRIG", "VID", "SYNC"], true) => text(["LINE", "FIEL", "ODD", "EVEN", "LNUM"][s.trigger.sync as usize]),
            (["TRIG", "VID", "SYNC"], false) => {
                let sync = VideoSync::ALL[choice(arg()?, &["LINE", "FIELd", "ODD", "EVEN", "LNUMber"])?];
                self.change([Change::Trigger(Tr::Sync(sync))]);
                None
            }
            (["TRIG", "VID", "LNUM"], true) => Some(value(s.trigger.line as f64)),
            (["TRIG", "VID", "LNUM"], false) => {
                let v = number(arg()?)?;
                if v.fract() != 0.0 || v < 1.0 || v > s.trigger.standard.lines() as f64 {
                    return Err("there is no such line in the standard".into());
                }
                self.change([Change::Trigger(Tr::Line(v as u32))]);
                None
            }
            (["TRIG", "SLOP"], true) => text(if s.trigger.slope == Slope::Rising { "POS" } else { "NEG" }),
            (["TRIG", "SLOP"], false) => {
                let way = [Slope::Rising, Slope::Falling][choice(arg()?, &["POSitive", "NEGative"])?];
                self.change([Change::Trigger(Tr::Slope(way))]);
                None
            }
            (["TRIG", "LEV"], true) => Some(value(s.trigger.level)),
            (["TRIG", "LEV"], false) => {
                let v = number(arg()?)?;
                // A second value is the other level of the slope trigger.
                let other = args.get(1).map(|a| number(a)).transpose()?;
                self.change(
                    [Change::Trigger(Tr::Level(v))].into_iter().chain(other.map(|o| Change::Trigger(Tr::Level2(o)))),
                );
                None
            }
            (["TRIG", "WIDT"], true) => Some(value(s.trigger.width)),
            (["TRIG", "WIDT"], false) => {
                let v = number(arg()?)?;
                if !s.limits.width().contains(&v) {
                    return Err("the width is out of range".into());
                }
                self.change([Change::Trigger(Tr::Width(v))]);
                None
            }
            (["TRIG", "WHEN"], true) => text(["LONG", "EQU", "SHOR"][s.trigger.width_is as usize]),
            (["TRIG", "WHEN"], false) => {
                let ways = [WidthIs::Longer, WidthIs::Equal, WidthIs::Shorter];
                let is = ways[choice(arg()?, &["LONGer", "EQUal", "SHORter"])?];
                self.change([Change::Trigger(Tr::WidthIs(is))]);
                None
            }
            (["TRIG", "HOLD"], true) => Some(value(s.trigger.holdoff)),
            (["TRIG", "HOLD"], false) => {
                let v = number(arg()?)?;
                if !s.limits.holdoff().contains(&v) {
                    return Err("the holdoff is out of range".into());
                }
                self.change([Change::Trigger(Tr::Holdoff(v))]);
                None
            }
            (["TRIG", "STAT"], true) => text(if !s.running {
                "STOP"
            } else if self.core.waiting() {
                "WAIT"
            } else {
                "RUN"
            }),
            (["CAPT"], true) => {
                let timeout = args.first().map(|a| number(a)).transpose()?.unwrap_or(self.timeout);
                self.held = None;
                let got = self.fresh(timeout.clamp(0.0, 3600.0));
                self.held = got.as_ref().ok().cloned();
                got?;
                text("1")
            }
            (["CAPT", "REL"], false) => {
                self.held = None;
                None
            }
            (["CAPT", "NEXT"], true) => {
                let have: u64 = arg()?.parse().map_err(|_| "a capture's number is needed".to_string())?;
                Some(Reply::Block(self.next_block(have).map_or_else(Vec::new, |b| b.bytes())))
            }
            (["SET"], true) => Some(Reply::Text(owno_scpi::setup_text(&setup::setup(&s)))),
            (["SET"], false) => {
                let mut want = owno_scpi::parse_setup(rest.trim())?;
                // The text has no word of these: they stay.
                for (ch, mine) in want.channels.iter_mut().zip(setup::setup(&s).channels) {
                    (ch.probe, ch.bandwidth_limit) = (mine.probe, mine.bandwidth_limit);
                }
                let mut wanted = s;
                setup::take(&mut wanted, &want);
                wanted.sanitize();
                self.send(Command::Load(wanted));
                None
            }
            (["MASK", "CRE"], false) => {
                self.make_mask(&args)?;
                None
            }
            (["MASK", "STAT"], true) => Some(flag(self.core.mask().read().running)),
            (["MASK", "STAT"], false) => {
                let on = switch(arg()?)?;
                if on && self.core.mask().read().mask.is_empty() {
                    return Err("there is no mask: make one with :MASK:CREate or in the window".into());
                }
                self.core.send(api::MaskCommand::Running(on));
                None
            }
            (["MASK", "CLE"], false) => {
                self.core.send(api::MaskCommand::ResetCounts);
                None
            }
            (["MASK", "COUN"], true) => {
                let test = self.core.mask().read();
                text(&format!("{},{}", test.passed, test.failed))
            }
            (["MASK", "RES"], true) => {
                let test = self.core.mask().read();
                text(match test.last {
                    Some(true) => "FAIL",
                    Some(false) => "PASS",
                    None => "NONE",
                })
            }
            (["MEAS", name], true) => Some(self.measure(name, &args)?),
            (["WAV", "SOUR"], true) => text(&format!("CH{}", self.source + 1)),
            (["WAV", "SOUR"], false) => {
                self.source = channel(arg()?, s.channels())?;
                None
            }
            (["WAV", "FORM"], true) => text(if self.binary { "REAL" } else { "ASC" }),
            (["WAV", "FORM"], false) => {
                self.binary = choice(arg()?, &["ASCii", "REAL"])? == 1;
                None
            }
            (["WAV", "PRE"], true) => {
                let c = args.first().map(|a| channel(a, s.channels())).transpose()?.unwrap_or(self.source);
                let (f, t0, d) = self.trace(c)?;
                let unit = f.settings.ch[c].unit();
                Some(Reply::Text(format!("{},{:e},{t0:e},{unit},{}", d.len(), f.dt, u8::from(f.triggered))))
            }
            (["WAV", "DATA"], true) => {
                let c = args.first().map(|a| channel(a, s.channels())).transpose()?.unwrap_or(self.source);
                let (_, _, d) = self.trace(c)?;
                Some(if self.binary {
                    Reply::Block(d.iter().flat_map(|v| v.to_le_bytes()).collect())
                } else {
                    Reply::Text(d.iter().map(|v| format!("{v:e}")).collect::<Vec<_>>().join(","))
                })
            }
            (["GEN", rest @ ..], _) => return self.generator(rest, query, &args),
            _ => return Err(format!("unknown command {command:?}")),
        };
        Ok(reply)
    }

    /// Carry out a line of commands separated by semicolons. A query that fails
    /// answers with an empty line, so that the one asking is not left waiting; why is
    /// kept for `SYSTem:ERRor?`.
    pub fn line(&mut self, line: &str) -> Vec<Reply> {
        let mut replies = Vec::new();
        for command in line.split(';').map(str::trim).filter(|c| !c.is_empty()) {
            match self.command(command) {
                Ok(reply) => replies.extend(reply),
                Err(e) => {
                    let head = command.split_whitespace().next().unwrap_or_default();
                    if head.ends_with('?') {
                        replies.push(Reply::Text(String::new()));
                    }
                    self.error(e);
                }
            }
        }
        replies
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::headless::Session;
    use crate::server::Server;

    fn demo() -> (Session, Instrument) {
        let session = Session::start(Settings { source: SourcePref::Demo, ..Settings::default() });
        let instrument = Instrument::new(session.core.clone());
        (session, instrument)
    }

    fn ask(i: &mut Instrument, line: &str) -> String {
        match i.line(line).as_slice() {
            [Reply::Text(t)] => t.clone(),
            other => panic!("{line}: {other:?}"),
        }
    }

    fn no_error(i: &mut Instrument) {
        assert_eq!(ask(i, "SYST:ERR?"), "0,\"No error\"");
    }

    /// What the driver of another OWNO Scope sends is in this server's list.
    #[test]
    fn the_commands_of_the_owno_link_are_known() {
        let (_session, mut i) = demo();
        let setup = ask(&mut i, owno_scpi::command::SETUP_QUERY);
        for command in owno_scpi::command::ALL {
            let line = match command {
                owno_scpi::command::SETUP => format!("{command} {setup}"),
                owno_scpi::command::NEXT_CAPTURE => format!("{command} 0"),
                _ => command.to_string(),
            };
            i.line(&line);
            let error = ask(&mut i, ":SYSTem:ERRor?");
            assert!(!error.contains("unknown"), "{command}: {error}");
        }
    }

    #[test]
    fn the_generator_is_chosen_set_and_asked_over_remote_control() {
        let (_session, mut i) = demo();
        assert_eq!(ask(&mut i, ":GENerator:SOURce?"), "Test generator (ESP32),,closed");
        i.line(":GENerator:SOURce JDS6600");
        i.line(":GENerator:SHAPe TRIangle;:GENerator:FREQuency 2.5k;:GENerator:LEVel 3");
        assert_eq!(ask(&mut i, ":GEN:SHAP?"), "TRI");
        assert_eq!(ask(&mut i, ":GEN:FREQ?"), "2.5e3");
        assert_eq!(ask(&mut i, ":GEN:OUTP?"), "0");
        assert_eq!(ask(&mut i, ":GEN:SOUR?"), "JDS6600,,closed");
        no_error(&mut i);
        // What the source has not got, and a source that is not there, are refused.
        i.line(":GENerator:SHAPe PINK");
        assert!(ask(&mut i, ":SYSTem:ERRor?").contains("has no"));
        i.line(":GENerator:SOURce SIGlent,\"127.0.0.1:1\"");
        i.line(":GENerator:OUTPut ON");
        assert!(ask(&mut i, ":SYSTem:ERRor?").contains("refused the connection"));
        assert_eq!(ask(&mut i, ":GEN:OUTP?"), "0", "a failed start leaves the output off");
        assert_eq!(ask(&mut i, ":GEN:SWE:POIN?"), "0");
        i.line(":GEN:SWE:RUN 100,1000");
        assert!(ask(&mut i, ":SYSTem:ERRor?").contains("points per decade"));
    }

    #[test]
    fn the_impedance_sweep_checks_what_it_is_given_and_answers_before_one_ran() {
        let (_session, mut i) = demo();
        assert_eq!(ask(&mut i, ":GEN:IMP:DATA?"), "");
        assert_eq!(ask(&mut i, ":GEN:IMP:RES?"), "none");
        no_error(&mut i);
        i.line(":GEN:IMP:RUN 10,100");
        assert!(ask(&mut i, ":SYSTem:ERRor?").contains("points per decade"));
        i.line(":GEN:IMP:RUN 0,100,1000,10");
        assert!(ask(&mut i, ":SYSTem:ERRor?").contains("reference resistor"));
        i.line(":GEN:IMP:RUN 10,100,1000,10,CH1");
        assert!(ask(&mut i, ":SYSTem:ERRor?").contains("both channels"));
    }

    #[test]
    fn the_exponential_sine_sweep_checks_what_it_is_given_and_answers_before_one_ran() {
        let (_session, mut i) = demo();
        assert_eq!(ask(&mut i, ":GEN:ESS:DATA?"), "");
        assert_eq!(ask(&mut i, ":GEN:ESS:STAT?"), "none");
        no_error(&mut i);
        i.line(":GEN:ESS:RUN 20,20000");
        assert!(ask(&mut i, ":SYSTem:ERRor?").contains("from,to,seconds"));
        i.line(":GEN:ESS:RUN 20,90000,5");
        assert!(ask(&mut i, ":SYSTem:ERRor?").contains("0.45 of the sample rate"));
        i.line(":GEN:ESS:RUN 20,20000,500");
        assert!(ask(&mut i, ":SYSTem:ERRor?").contains("0.5 to 10 seconds"));
        // Only the sound output plays it.
        i.line(":GEN:ESS:RUN 20,20000,5");
        assert!(ask(&mut i, ":SYSTem:ERRor?").contains("sound output"));
        assert_eq!(ask(&mut i, ":GEN:ESS:STAT?"), "none");
    }

    #[test]
    fn the_tone_tests_check_what_they_are_given_and_answer_before_one_ran() {
        let (_session, mut i) = demo();
        assert_eq!(ask(&mut i, ":GEN:TON:DATA?"), "");
        let stat = ask(&mut i, ":GEN:TON:STAT?");
        let err = ask(&mut i, ":SYSTem:ERRor?");
        assert_eq!(stat, "none", "{err}");
        no_error(&mut i);
        i.line(":GEN:TON:RUN");
        assert!(ask(&mut i, ":SYSTem:ERRor?").contains("kind"));
        i.line(":GEN:TON:RUN FUZZ");
        assert!(ask(&mut i, ":SYSTem:ERRor?").contains("SMPTE"));
        i.line(":GEN:TON:RUN SMPTE,500");
        assert!(ask(&mut i, ":SYSTem:ERRor?").contains("1 to 10 seconds"));
        // Only the sound output plays it.
        i.line(":GEN:TON:RUN SMPTE,4");
        assert!(ask(&mut i, ":SYSTem:ERRor?").contains("sound output"));
        assert_eq!(ask(&mut i, ":GEN:TON:STAT?"), "none");
    }

    #[test]
    fn numbers_take_units_and_prefixes() {
        for (text, v) in [("2", 2.0), ("2ms", 2e-3), ("500 mV", 0.5), ("1e-6", 1e-6), ("2.5kHz", 2500.0), ("3u", 3e-6)]
        {
            assert!((number(text).unwrap() - v).abs() < 1e-12 * v, "{text}: {:?}", number(text));
        }
        assert!(number("V").is_err() && number("two").is_err() && number("inf").is_err());
        assert!(channel("CH2", 2) == Ok(1) && channel("chan1", 2) == Ok(0) && channel("2", 2) == Ok(1));
        assert!(channel("CH3", 2).is_err() && channel("X1", 4).is_err() && channel("CH4", 4) == Ok(3));
    }

    #[test]
    fn settings_are_set_and_asked_in_short_and_long_form() {
        let (session, mut i) = demo();
        let window = session.core.subscribe(|_| {});
        for (set, query, answer) in [
            (":CHANnel1:SCALe 0.5", "CHAN1:SCAL?", "5e-1"),
            ("chan2:disp off", "CHANnel2:DISPlay?", "0"),
            (":CHAN2:DISP ON;:CHAN2:COUP AC", ":CHAN2:COUP?", "AC"),
            (":TIM:SCAL 1ms", ":TIMebase:SCALe?", "1e-3"),
            (":TRIGger:LEVel 800mV", ":TRIG:LEV?", "8e-1"),
            (":TRIG:SLOP NEG", ":TRIG:SLOP?", "NEG"),
            (":TRIG:MODE NORMAL", ":TRIG:MODE?", "NORM"),
            (":TRIG:TYPE PULS;:TRIG:WIDT 10us;:TRIG:WHEN SHOR", ":TRIG:WHEN?", "SHOR"),
            (":ACQ:MODE HRES", ":ACQ:MODE?", "HRES"),
            (":TRIG:TYPE VIDeo;:TRIG:VID:STAN PAL;:TRIG:VID:SYNC ODD", ":TRIG:TYPE?", "VID"),
            (":TRIGger:VIDeo:LNUMber 600", ":TRIG:VID:LNUM?", "6e2"),
            (":TRIG:VID:STANdard SECam", ":TRIG:VID:STAN?", "SEC"),
            (":TRIG:VID:SYNC LNUM", ":TRIG:VID:SYNC?", "LNUM"),
            (":TRIG:TYPE PULS", ":TRIG:TYPE?", "PULS"),
            (":ACQ:AVER 4", ":ACQ:AVER?", "4"),
            (":STOP", ":TRIG:STAT?", "STOP"),
        ] {
            assert!(i.line(set).is_empty(), "{set}");
            assert_eq!(ask(&mut i, query), answer, "{set}");
        }
        no_error(&mut i);
        let s = session.core.settings();
        assert_eq!((s.ch[0].vdiv(), s.trigger.width, s.running), (0.5, 1e-5, false));
        // A window would take them over.
        assert!(window.events().contains(&crate::acquisition::Event::Settings));
        i.line("*RST");
        assert_eq!(session.core.settings(), Settings { source: SourcePref::Demo, ..Default::default() });
        assert!(ask(&mut i, "*IDN?").starts_with("OWNO,Scope VDS1022,"));
        assert!(ask(&mut i, ":SYSTem:SETTings?").contains("\"time_per_div_s\":0.0002"));
    }

    /// A second program drives the first one's scope over the network.
    #[test]
    fn another_ownoscope_drives_it_over_the_network() {
        let (there, _) = demo();
        let server = Server::start(there.core.clone(), 0, false).unwrap();
        let source = SourcePref::parse(&format!("scpi:tcp:127.0.0.1:{}", server.address.port())).unwrap();
        let here = Session::start(Settings { source, ..Settings::default() });
        let wait = |what: &str, holds: &dyn Fn() -> bool| {
            let began = Instant::now();
            while !holds() {
                let status = here.core.status();
                assert!(began.elapsed().as_secs_f64() < 20.0, "no {what}: {status:?}");
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        wait("capture", &|| here.core.latest().is_some_and(|f| f.ch[0].is_some() && f.ch[1].is_some()));
        // A range, the trigger and an inverted channel chosen here arrive there.
        here.core.send(Command::Change(vec![
            Change::Channel(0, Ch::Range(5.0)),
            Change::Channel(1, Ch::Invert(true)),
            Change::Trigger(Tr::Level(1.0)),
        ]));
        wait("change there", &|| {
            let s = there.core.settings();
            s.ch[0].volts_per_div == 5.0 && s.trigger.level == 1.0
        });
        // Each side keeps its own inversion.
        assert!(!there.core.settings().ch[1].invert);
        wait("inverted capture", &|| {
            here.core.latest().is_some_and(|f| {
                f.settings.ch[1].invert && f.ch[1].as_ref().is_some_and(|d| d.iter().sum::<f32>() < 0.0)
            })
        });
        // A change made there comes back.
        there.core.send(Command::Change(vec![Change::Trigger(Tr::Slope(Slope::Falling))]));
        wait("change from there", &|| here.core.settings().trigger.slope == Slope::Falling);
        // A timebase that rolls there, which the network has no mode for.
        here.core.send(Command::Change(vec![Change::Timebase(1.0)]));
        assert!(!here.core.settings().roll());
        wait("slow timebase there", &|| there.core.settings().roll());
        let seen = here.core.latest().map_or(0, |f| f.seq);
        wait("slow capture", &|| here.core.latest().is_some_and(|f| f.seq > seen));
        assert!(!matches!(here.core.status(), Status::Error(_)));
    }

    #[test]
    fn mistakes_are_kept_and_answered_with_an_empty_line() {
        let (_session, mut i) = demo();
        assert!(i.line(":CHAN3:SCAL 1;:NONSense;:TIM:SCAL fast;:TIM:POS 2").is_empty());
        assert_eq!(ask(&mut i, ":MEAS:BOGus? CH1"), "");
        for part in ["no channel", "unknown command word", "no number", "trigger position", "unknown command word"] {
            let error = ask(&mut i, "SYST:ERR?");
            assert!(error.starts_with("-100,") && error.contains(part), "{error} / {part}");
        }
        no_error(&mut i);
    }

    #[test]
    fn the_mask_test_says_pass_or_fail() {
        let (_session, mut i) = demo();
        assert_eq!(ask(&mut i, ":CAPT? 10"), "1");
        assert_eq!(ask(&mut i, ":MASK:RESult?"), "NONE");
        assert_eq!(ask(&mut i, ":MASK:STAT?"), "0");
        // Nothing to test against yet.
        i.line(":MASK:STATe ON");
        assert!(ask(&mut i, ":SYST:ERR?").contains("no mask"));
        i.line(":MASK:CREate CH1,0.2,0.5");
        i.line(":MASK:STAT ON");
        no_error(&mut i);
        assert_eq!(ask(&mut i, ":MASK:STAT?"), "1");
        for _ in 0..3 {
            assert_eq!(ask(&mut i, ":CAPT? 10"), "1");
        }
        assert_eq!(ask(&mut i, ":MASK:RES?"), "PASS");
        let counts = ask(&mut i, ":MASK:COUNt?");
        let (passed, failed) = counts.split_once(',').unwrap();
        assert!(passed.parse::<u64>().unwrap() >= 2 && failed == "0", "{counts}");
        // Triggered on the other edge, the square is half a period off the mask.
        i.line(":TRIG:SLOP NEG");
        no_error(&mut i);
        for _ in 0..3 {
            assert_eq!(ask(&mut i, ":CAPT? 10"), "1");
        }
        assert_eq!(ask(&mut i, ":MASK:RES?"), "FAIL");
        assert_ne!(ask(&mut i, ":MASK:COUN?").split_once(',').unwrap().1, "0");
        i.line(":MASK:STAT OFF");
        i.line(":MASK:CLEar");
        // The core takes the commands in its own time.
        let began = Instant::now();
        while (ask(&mut i, ":MASK:COUN?"), ask(&mut i, ":MASK:RES?")) != ("0,0".into(), "NONE".into()) {
            assert!(began.elapsed().as_secs() < 5);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(ask(&mut i, ":MASK:STAT?"), "0");
        no_error(&mut i);
        assert!(i.line(":MASK:CRE CH3").is_empty() && ask(&mut i, ":SYST:ERR?").contains("no channel"));
    }

    #[test]
    fn captures_are_measured_and_read() {
        let (_session, mut i) = demo();
        assert_eq!(ask(&mut i, ":CAPT? 10"), "1");
        let hz: f64 = ask(&mut i, ":MEASure:FREQuency? CH1").parse().unwrap();
        assert!((hz - 1000.0).abs() < 5.0, "{hz}");
        let all = ask(&mut i, ":MEAS:ALL? CH1");
        assert!(all.starts_with("FREQ=") && all.contains(",VPP="), "{all}");
        let preamble = ask(&mut i, ":WAV:PRE? CH1");
        let points: usize = preamble.split(',').next().unwrap().parse().unwrap();
        let data = ask(&mut i, ":WAV:DATA? CH1");
        assert_eq!(data.split(',').count(), points);
        // The held capture again, in binary.
        i.line(":WAV:FORM REAL");
        let [Reply::Block(block)] = &i.line(":WAV:DATA? CH1")[..] else { panic!("no block") };
        assert_eq!(block.len(), 4 * points);
        let first: f32 = data.split(',').next().unwrap().parse().unwrap();
        assert_eq!(f32::from_le_bytes(block[..4].try_into().unwrap()), first);
        assert!(Reply::Block(vec![7; 12]).bytes().starts_with(b"#212\x07"));
        // A change lets go of the held capture: the next is made with it.
        i.line(":TIM:SCAL 500us");
        assert!(ask(&mut i, ":WAV:PRE?").contains(",1e-6,"));
        no_error(&mut i);
        // Single stops by itself where a window or the server minds it.
        i.line(":CHAN2:DISP OFF");
        assert_eq!(ask(&mut i, ":MEAS:VPP? CH2"), "");
        assert!(ask(&mut i, "SYST:ERR?").contains("CH2 is off"));
    }

    #[test]
    fn the_self_test_runs_from_a_command_and_puts_the_settings_back() {
        let (session, mut i) = demo();
        let before = session.core.settings();
        let answer = ask(&mut i, ":SELFtest?");
        // The demo signal is no input held at 0 V.
        assert!(answer.starts_with("FAIL") && answer.split("; ").count() == 21, "{answer}");
        assert_eq!(session.core.settings(), before);
    }

    #[test]
    fn auto_set_runs_from_a_command() {
        let (session, mut i) = demo();
        i.line(":TIM:SCAL 100ms");
        let found = ask(&mut i, ":AUToset?");
        assert!(found.contains("1.000 kHz"), "{found}");
        assert!(session.core.settings().tdiv() < 1e-3);
    }
}
