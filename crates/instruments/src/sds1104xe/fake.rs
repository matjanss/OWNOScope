//! A Siglent SDS1104X-E that is not there (feature `fake`), made from what the survey of
//! a real one recorded (`tools/survey/FINDINGS.md`, firmware 8.1.6.1.35R2) and from
//! nothing else: the answers' wording, their rounding and timing, which depths there are
//! with which channels, how `INR?` and `SAST?` behave, where the trigger's edge stands.
//! What the survey did not ask is not answered, as the real one stays silent to what it
//! does not know, and is kept in `unknown` for the tests.
//!
//! The logs hold only the first bytes of the waveforms, so the samples are made: a 1 kHz
//! square from 0 V up with edges of 0.4 µs, 3.1 V at C1's tip with a probe of 10 as the
//! owner had it, a half, a quarter and a tenth of that on C2, C3 and C4 (those three are
//! made up: the survey looked at C1 only).
//!
//! It can be made to fail as the real one did: a fetch that hangs it until it is
//! switched off and on, an answer that never comes, a connection it closes.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::clock::Clock;
use crate::lock::Locked;

const MAKER: &str = "Siglent Technologies";
/// Divisions across the screen, which a record fills.
const ACROSS: f64 = 14.0;
/// The highest rate the survey saw.
const MOST_RATE: f64 = 500e6;
/// The square: its period and the length of its edges, in seconds, and its height at
/// C1's input, in volts.
const PERIOD: f64 = 1e-3;
const EDGE: f64 = 0.4e-6;
const HIGH: f64 = 0.31;
/// The part of it each input sees.
const PART: [f64; 4] = [1.0, 0.5, 0.25, 0.1];
/// The depths with both channels of a pair on, and with one of each at most.
const SHARED: [&str; 3] = ["7K", "70K", "700K"];
const ALONE: [&str; 3] = ["14K", "140K", "1.4M"];

/// What can be made to go wrong, once.
#[derive(Clone, Debug, PartialEq)]
pub enum Trouble {
    /// The fetch after so many more hangs the scope: nothing is answered any more.
    Hang(usize),
    /// The next answer to this question is lost; the scope goes on.
    Lose(String),
    /// The scope closes the connection at this question.
    Close(String),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Input {
    pub on: bool,
    pub probe: f64,
    /// At the probe's tip, as the scope says it.
    pub vdiv: f64,
    pub offset: f64,
    pub coupling: &'static str,
    pub limited: bool,
    pub inverted: bool,
    pub amps: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Auto,
    Norm,
    Single,
    Stop,
}

/// A record taken, with the settings it was taken with.
#[derive(Clone, Copy)]
struct Record {
    inputs: [Input; 4],
    rate: f64,
    points: usize,
    /// Where the trigger is, in samples.
    trigger: f64,
    /// The signal's time at the trigger.
    phase: f64,
    number: u64,
}

pub struct State {
    /// As `*IDN?` names it, and the channels that go with it.
    pub model: String,
    pub channels: usize,
    pub inputs: [Input; 4],
    pub tdiv: f64,
    pub delay: f64,
    pub depth: &'static str,
    mode: Mode,
    source: usize,
    rising: bool,
    trigger_coupling: String,
    /// At the tip of the source's probe.
    pub level: f64,
    holdoff: Option<f64>,
    sparse: (usize, usize, usize),
    way: String,
    xy: bool,
    inr: u32,
    /// When the acquisition under way began.
    begun: Instant,
    last: Option<Record>,
    taken: u64,
    /// Busy with a setting until then: answers wait.
    busy: Instant,
    troubles: Vec<Trouble>,
    hung: bool,
    /// Counts the times it was switched off and on: connections from before are gone.
    life: u32,
    connections: usize,
    pub most_connections: usize,
    /// Every message, with the time it came.
    pub heard: Vec<(Instant, String)>,
    /// Those the survey knows nothing of.
    pub unknown: Vec<String>,
}

/// What comes back for a message.
enum Reply {
    Nothing,
    Answer(Instant, Vec<u8>),
    Close,
}

#[derive(Clone)]
pub struct FakeScope {
    state: Arc<Mutex<State>>,
    clock: Arc<dyn Clock>,
}

/// A square's value, from 0 to 1, `t` seconds after the middle of its rising edge.
fn square(t: f64) -> f64 {
    let p = (t / PERIOD).rem_euclid(1.0) * PERIOD;
    let ramp = |from_edge: f64| (from_edge / EDGE + 0.5).clamp(0.0, 1.0);
    if p > 0.75 * PERIOD {
        ramp(p - PERIOD)
    } else if p > 0.25 * PERIOD {
        1.0 - ramp(p - PERIOD / 2.0)
    } else {
        ramp(p)
    }
}

impl Input {
    /// The voltage at the tip, `t` seconds after the middle of a rising edge.
    fn volts(&self, part: f64, t: f64) -> f64 {
        let at = square(t);
        let at = match self.coupling {
            "GND" => 0.0,
            "A1M" => at - 0.5,
            _ => at,
        };
        at * HIGH * part * self.probe * if self.inverted { -1.0 } else { 1.0 }
    }
}

/// 1, 2 or 5 times a power of ten, the nearest below `v`.
fn decade_below(v: f64) -> f64 {
    let p = 10f64.powf((v * 1.000001).log10().floor());
    [5.0, 2.0, 1.0].map(|m| m * p).into_iter().find(|&s| v >= s * 0.999999).unwrap_or(p)
}

/// As the scope writes numbers: `5.00E-04`.
fn e(v: f64) -> String {
    let text = format!("{v:.2E}");
    let (digits, power) = text.split_once('E').expect("an exponent");
    let power: i32 = power.parse().expect("a number");
    format!("{digits}E{}{:02}", if power < 0 { '-' } else { '+' }, power.abs())
}

/// A number with a unit as the program sends it: `500US`, `1.5V`, `2.0E-1V`.
fn value(text: &str) -> Option<f64> {
    let end = (1..=text.len()).rev().find(|&i| text.get(..i).is_some_and(|t| t.parse::<f64>().is_ok()))?;
    let factor = match text[end..].to_ascii_uppercase().as_str() {
        "" | "S" | "V" => 1.0,
        "MS" | "MV" => 1e-3,
        "US" | "UV" => 1e-6,
        "NS" => 1e-9,
        _ => return None,
    };
    Some(text[..end].parse::<f64>().ok()? * factor)
}

impl State {
    fn new(now: Instant) -> State {
        let input = Input {
            on: false,
            probe: 10.0,
            vdiv: 10.0,
            offset: 0.0,
            coupling: "D1M",
            limited: false,
            inverted: false,
            amps: false,
        };
        State {
            model: "SDS1104X-E".into(),
            channels: 4,
            // As the survey found it: C1 alone, averaging, 1.4M.
            inputs: [
                Input { on: true, vdiv: 0.5, offset: -1.5, ..input },
                input,
                input,
                Input { probe: 1.0, vdiv: 1.0, ..input },
            ],
            tdiv: 500e-6,
            delay: 0.0,
            depth: "1.4M",
            mode: Mode::Auto,
            source: 0,
            rising: true,
            trigger_coupling: "DC".into(),
            level: 1.52,
            holdoff: None,
            sparse: (1, 0, 0),
            way: "AVERAGE,16".into(),
            xy: false,
            inr: 0,
            begun: now,
            last: None,
            taken: 0,
            busy: now,
            troubles: Vec::new(),
            hung: false,
            life: 0,
            connections: 0,
            most_connections: 0,
            heard: Vec::new(),
            unknown: Vec::new(),
        }
    }

    fn depths(&self) -> [&'static str; 3] {
        let on = |c: usize| self.inputs[c].on;
        if (on(0) && on(1)) || (on(2) && on(3)) { SHARED } else { ALONE }
    }

    /// The rate and the points of a record.
    fn sampling(&self) -> (f64, usize) {
        let depth = match self.depth {
            "7K" => 7e3,
            "14K" => 14e3,
            "70K" => 70e3,
            "140K" => 140e3,
            "700K" => 700e3,
            // The 1.75 M points recorded are its own sum: 250 MS/s at 500 µs/div.
            _ => 1.75e6,
        };
        let rate = (depth / (ACROSS * self.tdiv)).min(MOST_RATE);
        (rate, (rate * ACROSS * self.tdiv).round() as usize)
    }

    /// The signal's time where it crosses the level, if it does.
    fn crossing(&self) -> Option<f64> {
        let input = &self.inputs[self.source];
        let (low, high) = (input.volts(PART[self.source], -PERIOD / 4.0), input.volts(PART[self.source], PERIOD / 4.0));
        let up = (self.level - low) / (high - low);
        // Turned upside down, the signal's rising edge falls.
        let rises = self.rising == (high > low);
        (up > 0.0 && up < 1.0).then(|| match rises {
            true => (up - 0.5) * EDGE,
            false => PERIOD / 2.0 + (0.5 - up) * EDGE,
        })
    }

    /// Take the captures due until `now`.
    fn advance(&mut self, now: Instant) {
        if self.mode == Mode::Stop || now < self.begun {
            return;
        }
        let crossing = self.crossing();
        let record = ACROSS * self.tdiv;
        // A free-running one came every 0.1 s or so; a single one took 0.12 s and more.
        let each = match (crossing, self.mode) {
            (Some(_), Mode::Single) => record + 0.12,
            (Some(_), _) => record + 0.01 + self.holdoff.unwrap_or(0.0),
            (None, Mode::Auto) => record + 0.1,
            (None, _) => return,
        };
        let passed = now.duration_since(self.begun).as_secs_f64();
        let due = (passed / each) as u64;
        if due == 0 {
            return;
        }
        let due = if self.mode == Mode::Single { 1 } else { due };
        self.taken += due;
        self.begun += Duration::from_secs_f64(each * due as f64);
        self.inr |= 8193;
        let (rate, points) = self.sampling();
        self.last = Some(Record {
            inputs: self.inputs,
            rate,
            points,
            trigger: points as f64 / 2.0 + self.delay * rate,
            phase: crossing.unwrap_or(self.taken as f64 * 0.37e-3),
            number: self.taken,
        });
        if self.mode == Mode::Single {
            self.mode = Mode::Stop;
        }
    }

    /// Begin an acquisition anew, as after every setting.
    fn restart(&mut self, at: Instant) {
        self.begun = at;
        if self.mode != Mode::Stop {
            self.inr |= 8192;
        }
    }

    fn status(&self, now: Instant) -> &'static str {
        let filling = now.saturating_duration_since(self.begun).as_secs_f64() < ACROSS * self.tdiv;
        match (self.mode, self.crossing()) {
            (Mode::Stop, _) => "Stop",
            (_, Some(_)) if filling => "Arm",
            (_, Some(_)) => "Trig'd",
            (Mode::Auto, None) if filling => "Ready",
            (Mode::Auto, None) => "Auto",
            (_, None) if filling => "Arm",
            (_, None) => "Ready",
        }
    }

    fn samples(&self, channel: usize) -> Vec<u8> {
        let Some(r) = self.last else { return Vec::new() };
        let input = r.inputs[channel];
        let (step, number, first) = self.sparse;
        let code = |i: usize| {
            let t = (i as f64 - r.trigger) / r.rate + r.phase;
            let volts = input.volts(PART[channel], t);
            let noise = f64::from(u8::from((i as u64 * 7 + r.number * 13).is_multiple_of(11)));
            // Above the screen it says 124.
            (((volts + input.offset) / input.vdiv * 25.0).round() + noise).clamp(-125.0, 124.0) as i8 as u8
        };
        match number {
            // Then the other two are not looked at either.
            0 => (0..r.points).map(code).collect(),
            _ => (first..r.points).step_by(step.max(1)).take(number).map(code).collect(),
        }
    }

    /// The answer to a question, without its end, and how long it takes.
    fn answer(&mut self, question: &str, now: Instant) -> Option<(Vec<u8>, f64)> {
        let switch = |on: bool| if on { "ON" } else { "OFF" };
        let quick = |text: String| Some((text.into_bytes(), 0.010));
        if let Some((channel, what)) = channel(question, self.channels) {
            let i = self.inputs[channel];
            let n = channel + 1;
            let (text, seconds) = match what {
                "TRA?" => (switch(i.on).to_string(), 0.010),
                "ATTN?" => (format!("{}", i.probe), 0.035),
                "VDIV?" => (format!("{}V", e(i.vdiv)), 0.010),
                "OFST?" => (format!("{}V", e(i.offset)), 0.010),
                "CPL?" => (i.coupling.to_string(), 0.010),
                "INVS?" => (switch(i.inverted).to_string(), 0.010),
                "UNIT?" => ((if i.amps { "A" } else { "V" }).to_string(), 0.010),
                // Asked of any channel, they answered alike.
                "TRLV?" => (format!("{}V", e(self.level)), 0.010),
                "TRSL?" => ((if self.rising { "POS" } else { "NEG" }).to_string(), 0.010),
                "TRCP?" => (self.trigger_coupling.clone(), 0.010),
                "WF? DAT2" => {
                    let data = self.samples(channel);
                    let seconds = 0.017 + data.len() as f64 * 3e-7;
                    let mut out = format!("C{n}:WF DAT2,#9{:09}", data.len()).into_bytes();
                    out.extend(data);
                    out.push(b'\n');
                    return Some((out, seconds));
                }
                _ => return None,
            };
            return Some((format!("C{n}:{} {text}", what.trim_end_matches('?')).into_bytes(), seconds));
        }
        match question {
            "*IDN?" => quick(format!("{MAKER},{},SDSMMFAKE00001,8.1.6.1.35R2", self.model)),
            "*OPC?" => quick("1".into()),
            "INR?" => {
                let inr = std::mem::take(&mut self.inr);
                quick(format!("INR {inr}"))
            }
            "SAST?" => quick(format!("SAST {}", self.status(now))),
            "TDIV?" => quick(format!("TDIV {}S", e(self.tdiv))),
            // A zero comes with either sign.
            "TRDL?" => quick(format!("TRDL {}S", if self.delay == 0.0 { "-0.00E+00".into() } else { e(self.delay) })),
            "MSIZ?" => quick(format!("MSIZ {}", self.depth)),
            "SARA?" => Some((format!("SARA {}Sa/s", e(self.sampling().0)).into_bytes(), 0.030)),
            "SANU? C1" | "SANU? C3" => quick(format!("SANU {}pts", e(self.sampling().1 as f64))),
            "ACQW?" => quick(format!("ACQW {}", self.way)),
            "XYDS?" => quick(format!("XYDS {}", switch(self.xy))),
            "CHDR?" => quick("CHDR SHORT".into()),
            "WFSU?" => quick(format!("WFSU SP,{},NP,{},FP,{}", self.sparse.0, self.sparse.1, self.sparse.2)),
            "TRMD?" => quick(format!(
                "TRMD {}",
                match self.mode {
                    Mode::Auto => "AUTO",
                    Mode::Norm => "NORM",
                    Mode::Single => "SINGLE",
                    Mode::Stop => "STOP",
                }
            )),
            "TRSE?" => quick(match self.holdoff {
                None => format!("TRSE EDGE,SR,C{},HT,OFF", self.source + 1),
                Some(t) => format!("TRSE EDGE,SR,C{},HT,TI,HV,{}s", self.source + 1, e(t)),
            }),
            "BWL?" => {
                let all: Vec<String> =
                    (0..self.channels).map(|c| format!("C{},{}", c + 1, switch(self.inputs[c].limited))).collect();
                quick(format!("BWL {}", all.join(",")))
            }
            _ => None,
        }
    }

    /// Carry out a setting; how long the scope is busy with it, or `None` for one the
    /// survey does not know.
    fn set(&mut self, command: &str) -> Option<f64> {
        let (key, argument) = command.split_once(' ').unwrap_or((command, ""));
        let switch = |text: &str| match text {
            "ON" => Some(true),
            "OFF" => Some(false),
            _ => None,
        };
        if let Some((c, what)) = channel(key, self.channels) {
            match what {
                "TRA" => {
                    let before = self.depths();
                    self.inputs[c].on = switch(argument)?;
                    let place = before.iter().position(|d| *d == self.depth).unwrap_or(0);
                    self.depth = self.depths()[place];
                    return Some(0.25);
                }
                "ATTN" => {
                    let probe = value(argument).filter(|p| (0.1..=10000.0).contains(p))?;
                    let i = &mut self.inputs[c];
                    let by = probe / i.probe;
                    (i.probe, i.vdiv, i.offset) = (probe, i.vdiv * by, i.offset * by);
                }
                "VDIV" => {
                    let i = &mut self.inputs[c];
                    let wanted = value(argument)?.clamp(500e-6 * i.probe, 10.0 * i.probe);
                    // 3.3 became 3.32, 0.123 became 0.122.
                    let step = decade_below(wanted) / 50.0;
                    i.vdiv = (wanted / step).round() * step;
                }
                "OFST" => {
                    let i = &mut self.inputs[c];
                    let step = i.vdiv / 50.0;
                    i.offset = (value(argument)? / step).round() * step;
                }
                "CPL" => self.inputs[c].coupling = ["D1M", "A1M", "GND"].into_iter().find(|k| *k == argument)?,
                "INVS" => self.inputs[c].inverted = switch(argument)?,
                "UNIT" => self.inputs[c].amps = argument == "A",
                "TRLV" => {
                    let i = &self.inputs[c];
                    // Taken at the input, answered at the tip.
                    let wanted = value(argument)? * i.probe;
                    self.level = wanted.clamp(-4.5 * i.vdiv - i.offset, 4.5 * i.vdiv - i.offset);
                    self.source = c;
                }
                "TRSL" => {
                    self.rising = ["NEG", "POS"].iter().position(|k| *k == argument)? == 1;
                    self.source = c;
                }
                "TRCP" => (self.trigger_coupling, self.source) = (argument.into(), c),
                _ => return None,
            }
            return Some(0.04);
        }
        match key {
            "TDIV" => {
                let wanted = value(argument)?;
                let known = (wanted / decade_below(wanted) - 1.0).abs() < 1e-3;
                // 1 ns is not taken.
                if known && (1.99e-9..=100.1).contains(&wanted) {
                    self.tdiv = wanted;
                }
                Some(0.25)
            }
            "TRDL" => {
                self.delay = value(argument)?;
                Some(0.03)
            }
            // One that is not there is passed over without a word.
            "MSIZ" => {
                if let Some(depth) = self.depths().into_iter().find(|d| *d == argument) {
                    self.depth = depth;
                }
                Some(0.03)
            }
            "ACQW" => {
                self.way = argument.into();
                Some(0.1)
            }
            "XYDS" => {
                self.xy = switch(argument)?;
                Some(0.6)
            }
            "CHDR" => Some(0.0),
            "BWL" => {
                let words: Vec<&str> = argument.split(',').collect();
                for pair in words.chunks(2) {
                    let c =
                        pair[0].strip_prefix('C')?.parse::<usize>().ok().filter(|n| (1..=self.channels).contains(n))?
                            - 1;
                    self.inputs[c].limited = switch(pair.get(1)?)?;
                }
                Some(0.13)
            }
            "WFSU" => {
                let words: Vec<&str> = argument.split(',').collect();
                let ["SP", sp, "NP", np, "FP", fp] = words[..] else { return None };
                let [sp, np, fp] = [sp, np, fp].map(|w| w.parse::<usize>().ok());
                self.sparse = (sp?.max(1), np?, fp?);
                // It only says what is fetched.
                Some(-1.0)
            }
            "TRSE" => {
                let words: Vec<&str> = argument.split(',').collect();
                let (source, holdoff) = match words[..] {
                    ["EDGE", "SR", source, "HT", "OFF"] => (source, None),
                    ["EDGE", "SR", source, "HT", "TI", "HV", t] => (source, Some(value(t)?.clamp(80e-9, 1.5))),
                    _ => return None,
                };
                self.source = channel(&format!("{source}:"), self.channels)?.0;
                self.holdoff = holdoff;
                Some(0.03)
            }
            "TRMD" => {
                self.mode = match argument {
                    "AUTO" => Mode::Auto,
                    "NORM" => Mode::Norm,
                    "SINGLE" => Mode::Single,
                    _ => return None,
                };
                Some(0.02)
            }
            "STOP" => {
                self.mode = Mode::Stop;
                Some(0.09)
            }
            _ => None,
        }
    }

    fn message(&mut self, text: &str, now: Instant) -> Reply {
        self.heard.push((now, text.to_string()));
        if self.hung {
            return Reply::Nothing;
        }
        self.advance(now);
        if !text.contains('?') {
            match self.set(text) {
                Some(seconds) if seconds >= 0.0 => {
                    self.busy = self.busy.max(now) + Duration::from_secs_f64(seconds);
                    self.restart(self.busy);
                }
                Some(_) => {}
                None => self.unknown.push(text.into()),
            }
            return Reply::Nothing;
        }
        if text.contains("WF?") {
            let mut hangs = self.tdiv < 4.9e-9 || (self.tdiv > 49.0 && self.status(now) == "Arm");
            for t in &mut self.troubles {
                if let Trouble::Hang(after) = t {
                    hangs |= *after == 0;
                    *after = after.saturating_sub(1);
                }
            }
            if hangs {
                self.troubles.retain(|t| !matches!(t, Trouble::Hang(_)));
                self.hung = true;
                return Reply::Nothing;
            }
        }
        let trouble = |t: &Trouble| matches!(t, Trouble::Lose(q) | Trouble::Close(q) if q == text);
        let trouble = self.troubles.iter().position(trouble).map(|i| self.troubles.remove(i));
        let at = self.busy.max(now);
        self.advance(at);
        let answer = self.answer(text, at);
        match (trouble, answer) {
            (Some(Trouble::Close(_)), _) => Reply::Close,
            (Some(_), _) => Reply::Nothing,
            (None, None) => {
                self.unknown.push(text.into());
                Reply::Nothing
            }
            (None, Some((mut bytes, seconds))) => {
                bytes.push(b'\n');
                Reply::Answer(at + Duration::from_secs_f64(seconds), bytes)
            }
        }
    }
}

/// `C2:VDIV?` as channel 1 and `VDIV?`.
/// A model of two channels knows nothing of C3 and C4: what it says then is not known.
fn channel(text: &str, channels: usize) -> Option<(usize, &str)> {
    let (head, what) = text.split_once(':')?;
    let n = head.strip_prefix('C')?.parse::<usize>().ok().filter(|n| (1..=channels).contains(n))?;
    Some((n - 1, what))
}

impl FakeScope {
    pub fn new(clock: Arc<dyn Clock>) -> FakeScope {
        FakeScope { state: Arc::new(Mutex::new(State::new(clock.now()))), clock }
    }

    /// Another model of the series, by its name: one of two channels has no C3 and C4
    /// (what it says of them is not known: here nothing). The rest is as the SDS1104X-E's.
    pub fn model(clock: Arc<dyn Clock>, model: &str) -> FakeScope {
        let fake = FakeScope::new(clock);
        fake.with(|s| {
            s.model = model.into();
            s.channels = if model.starts_with("SDS1") && model.get(6..7) == Some("2") { 2 } else { 4 };
        });
        fake
    }

    /// Look at what it is set to, or turn its knobs.
    pub fn with<T>(&self, f: impl FnOnce(&mut State) -> T) -> T {
        f(&mut self.state.locked())
    }

    pub fn trouble(&self, trouble: Trouble) {
        self.state.locked().troubles.push(trouble);
    }

    /// Switch it off and on: it answers again, and every connection is gone.
    pub fn power_cycle(&self) {
        let mut s = self.state.locked();
        (s.hung, s.connections) = (false, 0);
        s.life += 1;
    }

    /// Every message it heard.
    pub fn heard(&self) -> Vec<String> {
        self.state.locked().heard.iter().map(|(_, m)| m.clone()).collect()
    }

    /// A connection to it, as a byte stream. A hung one takes it and says nothing.
    pub fn connect(&self) -> FakeStream {
        let mut s = self.state.locked();
        s.connections += 1;
        s.most_connections = s.most_connections.max(s.connections);
        FakeStream { scope: self.clone(), life: s.life, line: Vec::new(), coming: VecDeque::new(), closed: false }
    }

    /// Serve it on a raw socket of this computer (port 0 for any free one) as long as
    /// the program runs; the port.
    pub fn serve(&self, host: &str, port: u16) -> std::io::Result<u16> {
        let listener = TcpListener::bind((host, port))?;
        let port = listener.local_addr()?.port();
        let scope = self.clone();
        std::thread::spawn(move || {
            for socket in listener.incoming().flatten() {
                let scope = scope.clone();
                std::thread::spawn(move || scope.serve_one(socket));
            }
        });
        Ok(port)
    }

    fn serve_one(&self, socket: TcpStream) {
        let _ = socket.set_nodelay(true);
        let Ok(mut out) = socket.try_clone() else { return };
        // Counted as a connection as long as it is open.
        let connection = self.connect();
        for line in BufReader::new(socket).split(b'\n') {
            let Ok(line) = line else { break };
            let text = String::from_utf8_lossy(&line).trim().to_string();
            if self.state.locked().life != connection.life {
                break;
            }
            let now = self.clock.now();
            let reply = self.state.locked().message(&text, now);
            match reply {
                Reply::Nothing => {}
                Reply::Answer(at, bytes) => {
                    self.clock.sleep(at.saturating_duration_since(self.clock.now()));
                    if out.write_all(&bytes).is_err() {
                        break;
                    }
                }
                Reply::Close => break,
            }
        }
        let _ = out.shutdown(std::net::Shutdown::Both);
    }
}

/// A connection to the fake scope: what is written to it is a message at each line
/// feed, and the answers can be read once they are due.
pub struct FakeStream {
    scope: FakeScope,
    life: u32,
    line: Vec<u8>,
    coming: VecDeque<(Instant, Vec<u8>)>,
    closed: bool,
}

impl Drop for FakeStream {
    fn drop(&mut self) {
        let mut s = self.scope.state.locked();
        if s.life == self.life {
            s.connections -= 1;
        }
    }
}

impl Write for FakeStream {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        let mut s = self.scope.state.locked();
        if self.closed || s.life != self.life {
            return Err(ErrorKind::ConnectionReset.into());
        }
        for &b in data {
            if b != b'\n' {
                self.line.push(b);
                continue;
            }
            let text = String::from_utf8_lossy(&std::mem::take(&mut self.line)).trim().to_string();
            match s.message(&text, self.scope.clock.now()) {
                Reply::Nothing => {}
                Reply::Answer(at, bytes) => self.coming.push_back((at, bytes)),
                Reply::Close => self.closed = true,
            }
        }
        Ok(data.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Read for FakeStream {
    fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
        let life = self.scope.state.locked().life;
        if self.closed || life != self.life {
            return Ok(0);
        }
        match self.coming.front_mut() {
            Some((at, bytes)) if *at <= self.scope.clock.now() => {
                let n = bytes.len().min(into.len());
                into[..n].copy_from_slice(&bytes[..n]);
                bytes.drain(..n);
                if bytes.is_empty() {
                    self.coming.pop_front();
                }
                Ok(n)
            }
            _ => Err(ErrorKind::WouldBlock.into()),
        }
    }
}
