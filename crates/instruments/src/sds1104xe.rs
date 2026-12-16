//! Siglent's SDS1104X-E over a raw socket, and its sisters of the SDS1000X-E series
//! (SDS1204X-E, and the two-channel SDS1102X-E and SDS1202X-E; `models`), which the
//! programming guide gives the same commands: tried on none of them, nor on the
//! SDS1104X-E itself so far. Every rule here is from the survey of a real SDS1104X-E,
//! not from the programming guide: "F: …" names the section of
//! `tools/survey/FINDINGS.md`. Tried against the fake made from that survey (`fake`)
//! only, so far. The survey looked at C1; C2 to C4 are taken to behave as it does.
//!
//! - One connection for everything. A setting is followed by `*OPC?`, which holds its
//!   answer until the setting is done (F: connection and framing), so nothing is sent
//!   into a busy scope, and only what differs from what the scope has is sent at all.
//! - It runs in `AUTO` or `NORM`, and a waveform is fetched when `INR?` says by its bit 0
//!   that there is a new one; reading clears it, so it is asked in one place only.
//!   Single is one cycle: `INR?`, `TRMD SINGLE`, until `SAST?` says `Stop`, fetch
//!   (F: telling a new capture from an old one).
//! - What hung the scope was long series of fetches with little time between, so there
//!   is a pause between one fetch and the next (`PAUSE`; `Scope::set_fetch_pause`), and
//!   the records can be made shorter (`Scope::set_record`; F: the stalls).
//! - An answer that does not come: the connection is opened again, once, the scope is
//!   asked what it is, and its settings are read. What has to be sent then is found by
//!   comparing: no command goes out again without knowing that it was not taken. A
//!   scope that does not answer then has hung, and is said to need switching off and on.
//! - Never sent, as the scope hung or stayed silent (F: the stalls): `TDIV 2NS`,
//!   `SANU?` for anything but C1 and C3, and the others listed there.
//!
//! Where several channels are on and the scope runs, each is fetched from the record the
//! scope has at that moment, so they can be of different triggers (Single's are of one).

#[cfg(any(test, feature = "fake"))]
pub mod fake;
#[cfg(test)]
mod tests;

use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::client::{self, Client};
use crate::clock::Clock;
use crate::driver::{Candidate, Driver, Env, Opening, Port, Scan};
use crate::link::{Fault, log};
use crate::scope::capabilities::{KindOffered, Rates, Triggering, one_two_five};
use crate::scope::setup::{Channel, Condition, Coupling, Kind, Slope, Sweep, Trigger, TriggerKind, TriggerOn};
use crate::scope::{
    Acquisition, Capabilities, Capture, Error, Event, Identity, Result, STOPPED, Samples, Scope, Setup,
};
use crate::transport::{self, Address};

/// Converter codes to a division: volts = code × volts/div ÷ 25 - offset (F: a waveform
/// and what it means).
const CODES_PER_DIV: f64 = 25.0;
/// Divisions of the program's screen; a record has 14, with these in its middle.
const DIVS: f64 = 10.0;
/// Points fetched of a record at most: the longer is used unless the shorter is chosen
/// (`Scope::set_record`), for a scope that the longer makes hang (F: the stalls).
pub const RECORDS: [usize; 2] = [7000, RECORD];
pub const RECORD: usize = 70_000;

/// Those of a record on the program's screen: ten of its fourteen divisions.
const fn on_screen(record: usize) -> usize {
    record / 7 * 5
}

/// The depths that give a record: with both channels of a pair (C1 and C2, C3 and C4)
/// on, and with one of each at most, of which every other point is fetched, so that the
/// record is the same with any channels (F: depths). Longer ones wait in BACKLOG.md.
fn depths(record: usize) -> (&'static str, &'static str) {
    match record {
        RECORD => ("70K", "140K"),
        _ => ("7K", "14K"),
    }
}
/// The highest rate seen.
const MOST_RATE: f64 = 500e6;
/// How far the trigger level goes from the centre, in divisions (the guide, `TRLV`).
const LEVEL_REACH: f64 = 4.5;
/// The probe factors it takes (the guide, `ATTN`; the survey set the ends and some).
const PROBES: [f64; 16] =
    [0.1, 0.2, 0.5, 1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0, 200.0, 500.0, 1000.0, 2000.0, 5000.0, 10000.0];
/// Hold-offs (F: trigger); the shortest and anything below is none.
const HOLDOFF: std::ops::RangeInclusive<f64> = 80e-9..=1.5;
const NO_HOLDOFF: f64 = 100.5e-9;

/// An answer took 7 to 75 ms, after a setting up to 0.6 s.
const TIMEOUT: Duration = Duration::from_secs(5);
/// A waveform of 70K took 0.04 s over the internet.
const FETCH_TIMEOUT: Duration = Duration::from_secs(10);
/// Between two looks for a new capture, as the survey did.
const ASK_EVERY: Duration = Duration::from_millis(50);
/// Between two looks at whether a knob was turned on the scope. It takes three questions
/// a channel and two more, which after every capture would be most of its time.
const CHECK_EVERY: Duration = Duration::from_secs(1);
/// Between the end of one fetch and the next. The real limit is to be measured (TODO.md,
/// run 83).
pub const PAUSE: Duration = Duration::from_millis(500);
/// A second answer lost this soon after the first is taken for a scope that has hung.
const AGAIN: Duration = Duration::from_secs(60);

/// Whether an instrument is the model this driver is for. Any firmware: the survey's was
/// 8.1.6.1.35R2.
pub fn is_it(identity: &Identity) -> bool {
    channels_of(identity).is_some()
}

/// The models this driver takes, and their channels: the last digit of the name. One of
/// two channels is never asked about C3 and C4.
const MODELS: [(&str, usize); 4] = [("SDS1104X-E", 4), ("SDS1204X-E", 4), ("SDS1102X-E", 2), ("SDS1202X-E", 2)];

pub fn channels_of(identity: &Identity) -> Option<usize> {
    if !identity.maker.to_ascii_uppercase().starts_with("SIGLENT") {
        return None;
    }
    MODELS.iter().find(|(m, _)| identity.model.eq_ignore_ascii_case(m)).map(|&(_, n)| n)
}

const SURVEYED: &str = "8.1.6.1.35R2";

pub fn capabilities(channels: usize) -> Capabilities {
    capabilities_of(channels, RECORD)
}

fn capabilities_of(channels: usize, record: usize) -> Capabilities {
    // At the input, without a probe. Any value is taken (1.5 V, 0.97 V); the program
    // offers the usual steps.
    let volts_per_div = one_two_five(500e-6, 10.0);
    // The survey tried no limit: what the scope does not take is read back and shown.
    let offset_limit = volts_per_div.iter().map(|&v| if v < 0.2 { 2.0 } else { 20.0 }).collect();
    // 1 ns is not taken, 2 ns hangs a fetch, and so do 50 s and slower (F: the stalls).
    let time_per_div = one_two_five(5e-9, 20.0);
    let mut rates: Vec<f64> =
        time_per_div.iter().rev().map(|t| (on_screen(record) as f64 / (DIVS * t)).min(MOST_RATE)).collect();
    rates.dedup();
    Capabilities {
        channels,
        volts_per_div,
        offset_limit,
        couplings: vec![Coupling::DC, Coupling::AC, Coupling::Ground],
        time_per_div,
        sample_rates: Rates::List(rates),
        record,
        records: RECORDS.to_vec(),
        on_screen: on_screen(record),
        bits: 8,
        trigger: Triggering {
            // The others it has wait for a later version.
            kinds: vec![KindOffered { kind: TriggerKind::Edge, trusted: true }],
            video_channels: vec![],
            external: false,
            alternate: false,
            holdoff: 100e-9..=*HOLDOFF.end(),
            width: 10e-9..=1.0,
            level_divisions: LEVEL_REACH,
        },
        peak_detect: false,
        roll: None,
        streaming: None,
        counter: false,
        calibration: false,
        firmware: false,
        multi_port: false,
        own_probe: true,
        bandwidth_limit: Some(20e6),
        fetch_pause: true,
    }
}

pub struct Sds1104xeDriver;

impl Driver for Sds1104xeDriver {
    fn name(&self) -> &'static str {
        "siglent-sds1000x-e"
    }

    fn scan(&self, found: &Scan) -> Vec<Candidate> {
        let ours = found.scpi.iter().filter(|f| is_it(&f.identity));
        ours.map(|f| {
            let connection = f.address.connection();
            Candidate {
                driver: self.name(),
                label: format!("Siglent {} {}", f.identity.model, f.identity.serial),
                port: Port::Address(connection.clone()),
                connection,
                unique: true,
            }
        })
        .collect()
    }

    fn open(&self, candidate: Candidate, env: Env) -> Result<Opening> {
        let Port::Address(address) = &candidate.port else {
            return Err(Error::Failed(format!("{} has no address", candidate.connection)));
        };
        let address = Address::parse(address, transport::SCPI_PORT).map_err(Error::Failed)?;
        // The only way the survey was done; the others wait until someone can try them.
        if !matches!(address, Address::Tcp { .. }) {
            let host = address.host().unwrap_or("its address");
            return Err(Error::Failed(format!(
                "{}: this scope is reached over its raw socket only so far; type {host}:{}",
                candidate.connection,
                transport::SCPI_PORT
            )));
        }
        let clock = env.clock.clone();
        let open = Box::new(move || address.open(clock.clone()));
        Ok(Opening::Ready(Box::new(Sds1104xe::open(open, env.clock, env.log)?)))
    }
}

/// What the scope says it is set to, in its own terms: volts at the probe's tip.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Input {
    on: bool,
    probe: f64,
    vdiv: f64,
    offset: f64,
    coupling: Coupling,
    limited: bool,
    inverted: bool,
    amps: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Auto,
    Norm,
    Single,
    Stop,
}

impl Mode {
    fn command(self) -> &'static str {
        match self {
            Mode::Auto => "TRMD AUTO",
            Mode::Norm => "TRMD NORM",
            Mode::Single => "TRMD SINGLE",
            Mode::Stop => "STOP",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct State {
    /// One for each channel the model has.
    inputs: Vec<Input>,
    tdiv: f64,
    delay: f64,
    depth: String,
    /// Samples a second, and points of a whole record.
    rate: f64,
    points: f64,
    /// Every how manyeth point is fetched, and how many (0 for all).
    sparse: (usize, usize),
    mode: Mode,
    /// The trigger's type and the rest of `TRSE?`, its source and its hold-off.
    edge: bool,
    source: usize,
    holdoff: Option<f64>,
    rising: bool,
    trigger_dc: bool,
    level: f64,
    sampling: bool,
    xy: bool,
}

struct Sds1104xe {
    /// Of the model: 2 or 4.
    channels: usize,
    client: Client,
    clock: Arc<dyn Clock>,
    say: Box<dyn FnMut(String) + Send>,
    identity: Identity,
    capabilities: Capabilities,
    /// What the scope is set to, as last read.
    state: State,
    /// The setup asked for last, with what the scope made of it.
    setup: Option<Setup>,
    /// The scope is not set as was asked, or somebody turned a knob: for `refresh`.
    differs: bool,
    running: bool,
    /// `TRMD SINGLE` has been sent for the capture awaited.
    armed: bool,
    /// What is new since the last setting can be told: `INR?` was read after it.
    fresh: bool,
    force: Force,
    pause: Duration,
    /// When the last fetch ended, and when a new capture was last asked after.
    fetched: Option<Instant>,
    asked: Option<Instant>,
    /// When the scope's knobs were last looked at.
    checked: Option<Instant>,
    /// When an answer was last lost.
    stumbled: Option<Instant>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Force {
    No,
    Wanted,
    /// Running in `AUTO` for it.
    Sent,
}

fn error(f: Fault) -> Error {
    match f {
        Fault::Timeout => Error::Timeout("the scope did not answer in time".into()),
        Fault::Lost(why) => Error::Gone(why),
        Fault::Failed(why) => Error::Failed(why),
    }
}

fn odd(question: &str, answer: &str) -> Error {
    Error::Failed(format!("the scope answered \"{question}\" with \"{answer}\""))
}

/// A number as it is sent: four digits, as many as the survey sent.
fn text(value: f64) -> String {
    format!("{value:.3E}")
}

/// The same for a value in seconds or volts, as far as the scope keeps it.
fn near(a: f64, b: f64, within: f64) -> bool {
    (a - b).abs() <= within
}

impl Sds1104xe {
    fn open(open: client::Open, clock: Arc<dyn Clock>, mut say: Box<dyn FnMut(String) + Send>) -> Result<Sds1104xe> {
        let mut client = Client::new(open, clock.clone(), TIMEOUT).map_err(error)?;
        let identity = client.identify().map_err(error)?;
        let Some(channels) = channels_of(&identity) else {
            return Err(Error::Failed(format!(
                "it is a {} {}, none of the SDS1000X-E",
                identity.maker, identity.model
            )));
        };
        if identity.firmware != SURVEYED {
            say(format!("firmware {}; what the driver knows is from {SURVEYED}", identity.firmware));
        }
        // Every answer read here begins with what was asked. It is how the scope was found.
        client.send("CHDR SHORT").map_err(error)?;
        let state = read_state(&mut client, channels)?;
        Ok(Sds1104xe {
            channels,
            client,
            clock,
            say,
            identity,
            capabilities: capabilities(channels),
            state,
            setup: None,
            differs: false,
            running: false,
            armed: false,
            fresh: false,
            force: Force::No,
            pause: PAUSE,
            fetched: None,
            asked: None,
            checked: None,
            stumbled: None,
        })
    }

    /// Send a setting and wait until it is done.
    fn set(&mut self, command: &str) -> Result<()> {
        self.client.send(command).map_err(error)?;
        match self.client.ask("*OPC?").map_err(error)?.as_str() {
            "1" => Ok(()),
            other => Err(odd("*OPC?", other)),
        }
    }

    fn set_mode(&mut self, mode: Mode) -> Result<()> {
        self.set(mode.command())?;
        self.state.mode = mode;
        Ok(())
    }

    /// Whether there is a new capture since this was last asked. Nothing else may read
    /// `INR?`: that clears it.
    fn new_capture(&mut self) -> Result<bool> {
        let inr = number(&mut self.client, "INR?")? as u32;
        Ok(inr & 1 != 0)
    }

    /// After an answer that did not come: one new connection, and what the scope is set
    /// to now. One that stays silent, or falls silent again soon, has hung.
    fn recover(&mut self, why: &Error) -> Result<()> {
        let now = self.clock.now();
        let again = self.stumbled.replace(now).is_some_and(|t| now.saturating_duration_since(t) < AGAIN);
        let hung = || Error::Gone(STOPPED.into());
        if again {
            log::note("a second answer was lost within a minute: giving up");
            return Err(hung());
        }
        log::note(&format!("{why}: one new connection"));
        let back = self.client.reconnect().and_then(|()| self.client.identify());
        match back {
            Ok(id) if id.serial == self.identity.serial => {}
            Ok(id) => return Err(Error::Gone(format!("another {} answers at its address now", id.model))),
            Err(Fault::Timeout | Fault::Lost(_)) => return Err(hung()),
            Err(Fault::Failed(e)) => return Err(Error::Failed(e)),
        }
        self.state = read_state(&mut self.client, self.channels).map_err(|_| hung())?;
        self.armed = self.state.mode == Mode::Single;
        (self.say)("the scope missed an answer; connected again".into());
        Ok(())
    }

    /// Send what differs between the scope and `want`, and read back what it made of it.
    fn send_setup(&mut self, want: &Setup) -> Result<()> {
        let TriggerOn::Channel { channel: source, condition } = want.trigger.on else { unreachable!("checked") };
        // The survey changed settings on a running scope.
        if matches!(self.state.mode, Mode::Single | Mode::Stop) {
            self.set_mode(Mode::Auto)?;
        }
        for (on, command) in [(self.state.sampling, "ACQW SAMPLING"), (!self.state.xy, "XYDS OFF")] {
            if !on {
                self.set(command)?;
            }
        }
        // The channels first, as the depths there are go by them; those to be on before
        // the others, as it was never seen without any.
        let mut on: Vec<bool> = want.channels.iter().map(|c| c.on).collect();
        if !on.contains(&true) {
            on[source] = true;
        }
        for which in [true, false] {
            let has: Vec<bool> = self.state.inputs.iter().map(|i| i.on).collect();
            for c in (0..self.channels).filter(|&c| on[c] == which && has[c] != which) {
                self.set(&format!("C{}:TRA {}", c + 1, if which { "ON" } else { "OFF" }))?;
            }
        }
        // Of two channels the pair is C1 and C2: taken to be as with four, not seen.
        let (shared, alone) = depths(self.capabilities.record);
        let depth = if on.chunks(2).any(|pair| pair.iter().all(|&o| o)) { shared } else { alone };
        // A change of the channels can change it too.
        if ask(&mut self.client, "MSIZ?")? != depth {
            self.set(&format!("MSIZ {depth}"))?;
        }
        // One that is off is left alone but for the trigger's: it is not known whether a
        // setting switches it on.
        let mut level_moved = false;
        for c in (0..self.channels).filter(|&c| on[c] || c == source) {
            level_moved |= self.send_channel(c, &want.channels[c])? && c == source;
        }
        if !near(self.state.tdiv, want.time_per_div, want.time_per_div * 0.01) {
            self.set(&format!("TDIV {}S", text(want.time_per_div)))?;
        }
        // Positive moves the trigger right of the centre (F: trigger).
        let delay = (want.trigger_at - 0.5) * DIVS * want.time_per_div;
        if !near(self.state.delay, delay, want.time_per_div * 0.005) {
            self.set(&format!("TRDL {}S", text(delay)))?;
        }
        let n = source + 1;
        let holdoff = (condition.holdoff > NO_HOLDOFF).then(|| condition.holdoff.min(*HOLDOFF.end()));
        let same_holdoff = match (self.state.holdoff, holdoff) {
            (Some(a), Some(b)) => near(a, b, b * 0.01),
            (a, b) => a.is_none() && b.is_none(),
        };
        let moved = !self.state.edge || self.state.source != source;
        if moved || !same_holdoff {
            self.set(&match holdoff {
                None => format!("TRSE EDGE,SR,C{n},HT,OFF"),
                Some(t) => format!("TRSE EDGE,SR,C{n},HT,TI,HV,{}S", text(t)),
            })?;
        }
        if moved || !self.state.trigger_dc {
            self.set(&format!("C{n}:TRCP DC"))?;
        }
        let rising = condition.slope == Slope::Rising;
        if moved || self.state.rising != rising {
            self.set(&format!("C{n}:TRSL {}", if rising { "POS" } else { "NEG" }))?;
        }
        // Sent at the input, answered at the tip (F: settings).
        let ch = &want.channels[source];
        let reach = LEVEL_REACH * ch.volts_per_div;
        let level = condition.level.clamp(ch.offset - reach, ch.offset + reach);
        let probe = self.state.inputs[source].probe;
        if moved || level_moved || !near(self.state.level / probe, level, ch.volts_per_div / 100.0) {
            self.set(&format!("C{n}:TRLV {}V", text(level)))?;
        }
        self.state = read_state(&mut self.client, self.channels)?;
        self.send_sparse()
    }

    /// One channel's own settings; true if its volts were changed, on which its trigger
    /// level depends.
    fn send_channel(&mut self, c: usize, want: &Channel) -> Result<bool> {
        let n = c + 1;
        let has = self.state.inputs[c];
        let probe = PROBES[crate::scope::capabilities::nearest(&PROBES, want.probe)];
        let (vdiv, offset) = (want.volts_per_div * probe, -want.offset * probe);
        if has.amps {
            self.set(&format!("C{n}:UNIT V"))?;
        }
        // The program turns the signal round itself.
        if has.inverted {
            self.set(&format!("C{n}:INVS OFF"))?;
        }
        if has.coupling != want.coupling {
            let coupling = match want.coupling {
                Coupling::DC => "D1M",
                Coupling::AC => "A1M",
                Coupling::Ground => "GND",
            };
            self.set(&format!("C{n}:CPL {coupling}"))?;
        }
        if has.limited != want.bandwidth_limit {
            self.set(&format!("BWL C{n},{}", if want.bandwidth_limit { "ON" } else { "OFF" }))?;
        }
        // The factor is in the volts that follow it.
        let new_probe = !near(has.probe, probe, probe * 0.01);
        if new_probe {
            self.set(&format!("C{n}:ATTN {probe}"))?;
        }
        let new_vdiv = new_probe || !near(has.vdiv, vdiv, vdiv * 0.01);
        if new_vdiv {
            self.set(&format!("C{n}:VDIV {}V", text(vdiv)))?;
        }
        let new_offset = new_vdiv || !near(has.offset, offset, vdiv / 90.0);
        if new_offset {
            self.set(&format!("C{n}:OFST {}V", text(offset)))?;
        }
        self.state.inputs[c].probe = probe;
        Ok(new_offset)
    }

    /// Have as many points fetched as a record is to have, every so manyeth. The number
    /// is always named: with 0 the scope sends all (F: a waveform and what it means).
    fn send_sparse(&mut self) -> Result<()> {
        let step = ((self.state.points / self.capabilities.record as f64).round() as usize).max(1);
        let sparse = match step {
            1 => (1, 0),
            _ => (step, (self.state.points / step as f64).ceil() as usize),
        };
        if self.state.sparse != sparse {
            self.set(&format!("WFSU SP,{},NP,{},FP,0", sparse.0, sparse.1))?;
            self.state.sparse = sparse;
        }
        Ok(())
    }

    /// What the scope is set to, in the program's terms; what is as good as `want` is
    /// given as wanted, so that rounding does not move the settings.
    fn taken(&self, want: &Setup) -> Setup {
        let s = &self.state;
        let snap = |got: f64, want: f64, within: f64| if near(got, want, within) { want } else { got };
        let channels: Vec<Channel> = (s.inputs.iter().zip(&want.channels).enumerate())
            .map(|(c, (i, w))| {
                // Nothing was sent to one that is off.
                if !i.on && !w.on && c != s.source {
                    return *w;
                }
                let volts_per_div = snap(i.vdiv / i.probe, w.volts_per_div, w.volts_per_div * 0.01);
                Channel {
                    on: i.on,
                    coupling: i.coupling,
                    volts_per_div,
                    // In steps of a fiftieth of a division.
                    offset: snap(-i.offset / i.probe, w.offset, volts_per_div / 45.0),
                    probe: snap(i.probe, w.probe, w.probe * 0.01),
                    bandwidth_limit: i.limited,
                }
            })
            .collect();
        let time_per_div = snap(s.tdiv, want.time_per_div, want.time_per_div * 0.01);
        let TriggerOn::Channel { condition, .. } = want.trigger.on else { unreachable!("checked") };
        let vdiv = channels[s.source].volts_per_div;
        let holdoff = s.holdoff.unwrap_or(condition.holdoff.min(NO_HOLDOFF));
        let condition = Condition {
            kind: Kind::Edge,
            slope: if s.rising { Slope::Rising } else { Slope::Falling },
            level: snap(s.level / s.inputs[s.source].probe, condition.level, vdiv / 25.0),
            holdoff: snap(holdoff, condition.holdoff, condition.holdoff * 0.01),
        };
        Setup {
            channels,
            time_per_div,
            sample_rate: match time_per_div == want.time_per_div {
                true => want.sample_rate,
                false => (self.capabilities.on_screen as f64 / (DIVS * time_per_div)).min(MOST_RATE),
            },
            trigger_at: snap(0.5 + s.delay / (DIVS * s.tdiv), want.trigger_at, 0.002),
            peak_detect: false,
            trigger: Trigger { sweep: want.trigger.sweep, on: TriggerOn::Channel { channel: s.source, condition } },
        }
    }

    fn check(&self, want: &Setup) -> Result<()> {
        let missing =
            |what: &str| Err(Error::Unsupported(format!("the driver of the {} has no {what}", self.identity.model)));
        if want.channels.len() != self.channels {
            return missing("such a number of channels");
        }
        if want.peak_detect {
            return missing("peak detect (set the acquisition to Sample)");
        }
        match &want.trigger.on {
            TriggerOn::Channel { channel, condition } if *channel < self.channels && condition.kind == Kind::Edge => {
                Ok(())
            }
            _ => missing("trigger but the edge of a channel"),
        }
    }

    /// The mode the sweep asks for while nothing is forced. Single's is sent apart.
    fn running_mode(&self) -> Mode {
        match self.setup.as_ref().map(|s| s.trigger.sweep) {
            Some(Sweep::Normal) => Mode::Norm,
            Some(Sweep::Single) => Mode::Single,
            _ => Mode::Auto,
        }
    }

    /// Send the mode that is wanted now. `INR?` is read before it, so that its next 1 is
    /// for a capture in that mode.
    fn run(&mut self) -> Result<()> {
        let wanted = if self.force == Force::No { self.running_mode() } else { Mode::Auto };
        let sent = match wanted {
            // Told twice while it waits, others' scopes stopped: once for each capture.
            Mode::Single => self.armed,
            _ => self.fresh && self.state.mode == wanted && self.force != Force::Wanted,
        };
        if sent {
            return Ok(());
        }
        self.new_capture()?;
        if self.state.mode != wanted || wanted == Mode::Single {
            self.set_mode(wanted)?;
        }
        (self.armed, self.fresh) = (wanted == Mode::Single, true);
        if self.force == Force::Wanted {
            self.force = Force::Sent;
        }
        Ok(())
    }

    fn capture(&mut self, wait: Duration) -> Result<Option<Capture>> {
        let start = self.clock.now();
        self.run()?;
        loop {
            // Not asked for too often, nor fetched before the pause is over.
            let rest = |since: Option<Instant>, d: Duration| {
                since.map_or(Duration::ZERO, |t| d.saturating_sub(self.clock.since(t)))
            };
            let rest = rest(self.fetched, self.pause).max(rest(self.asked, ASK_EVERY));
            let left = wait.saturating_sub(self.clock.since(start));
            if rest > left {
                self.clock.sleep(left);
                return Ok(None);
            }
            self.clock.sleep(rest);
            let ready = match self.armed {
                true => ask(&mut self.client, "SAST?")? == "Stop",
                false => self.new_capture()?,
            };
            self.asked = Some(self.clock.now());
            if ready {
                if self.armed {
                    self.state.mode = Mode::Stop;
                }
                return self.fetch();
            }
        }
    }

    /// Every channel's waveform. `None` where a knob was turned meanwhile.
    fn fetch(&mut self) -> Result<Option<Capture>> {
        let mut raw: Vec<Option<Vec<i16>>> = vec![None; self.channels];
        for c in 0..self.channels {
            if !self.state.inputs[c].on {
                continue;
            }
            if let Some(t) = self.fetched {
                self.clock.sleep(self.pause.saturating_sub(self.clock.since(t)));
            }
            let question = format!("C{}:WF? DAT2", c + 1);
            let (head, data) = self.client.ask_block(&question, FETCH_TIMEOUT).map_err(error)?;
            self.fetched = Some(self.clock.now());
            if head != format!("C{}:WF DAT2,", c + 1) {
                return Err(odd(&question, &head));
            }
            if data.is_empty() {
                log::note("a waveform without samples");
                return Ok(None);
            }
            raw[c] = Some(data.iter().map(|&b| i16::from(b as i8)).collect());
        }
        // A single shot is looked at once, so it is checked whenever it comes.
        let due = self.armed || self.checked.is_none_or(|t| self.clock.since(t) >= CHECK_EVERY);
        if due && self.knob_turned()? {
            return Ok(None);
        }
        let s = &self.state;
        let step = s.sparse.0 as f64;
        // All points there are, which is what the middle is of: `SANU?` rounds.
        let fetched = raw.iter().flatten().map(Vec::len).max().unwrap_or(0) as f64;
        let points = if s.sparse.0 == 1 { fetched } else { s.points };
        let channels = raw
            .into_iter()
            .zip(&s.inputs)
            .map(|(raw, i)| {
                Some(Samples {
                    raw: raw?,
                    volts_per_step: i.vdiv / CODES_PER_DIV / i.probe,
                    volts_at_zero: -i.offset / i.probe,
                })
            })
            .collect();
        Ok(Some(Capture {
            channels,
            sample_rate: s.rate / step,
            // The edge stands at the centre + delay × rate (F: trigger).
            trigger_at: (points / 2.0 + s.delay * s.rate) / step,
            triggered: None,
            frequency: vec![None; self.channels],
        }))
    }

    /// Whether somebody changed, on the scope itself, what the samples are reckoned with.
    /// Then everything is read again, for `refresh`.
    fn knob_turned(&mut self) -> Result<bool> {
        self.checked = Some(self.clock.now());
        let mut same = true;
        for c in 0..self.channels {
            let i = self.state.inputs[c];
            if i.on {
                let n = c + 1;
                same &= number(&mut self.client, &format!("C{n}:VDIV?"))? == i.vdiv
                    && number(&mut self.client, &format!("C{n}:OFST?"))? == i.offset
                    && number(&mut self.client, &format!("C{n}:ATTN?"))? == i.probe;
            }
        }
        same &= number(&mut self.client, "TDIV?")? == self.state.tdiv
            && number(&mut self.client, "TRDL?")? == self.state.delay;
        if !same {
            log::note("a setting was changed on the scope");
            self.state = read_state(&mut self.client, self.channels)?;
            self.differs = true;
        }
        Ok(!same)
    }
}

/// Ask, and give the value: an answer begins with what was asked (`CHDR SHORT`), and
/// one that does not is to another question.
fn ask(client: &mut Client, question: &str) -> Result<String> {
    let mut answer = client.ask(question).map_err(error)?;
    // A scope that had no waveform to give (`#9000000000`) was seen to send that answer
    // once more after the next question was asked: it is nobody's answer.
    while answer.starts_with('C') && answer.contains(":WF ") && answer.ends_with("#9000000000") {
        log::note("a late empty waveform answer skipped");
        answer = client.read_more().map_err(error)?;
    }
    let head = question.split('?').next().unwrap_or(question);
    match answer.strip_prefix(head).and_then(|rest| rest.strip_prefix(' ')) {
        Some(value) => Ok(value.trim().to_string()),
        None => Err(odd(question, &answer)),
    }
}

fn number(client: &mut Client, question: &str) -> Result<f64> {
    let value = ask(client, question)?;
    client::number(&value).map(|(v, _)| v).ok_or_else(|| odd(question, &value))
}

fn switched(client: &mut Client, question: &str) -> Result<bool> {
    match ask(client, question)?.as_str() {
        "ON" => Ok(true),
        "OFF" => Ok(false),
        other => Err(odd(question, other)),
    }
}

/// Everything the driver sets or reckons with: questions only, all of which the survey
/// asked often.
fn read_state(client: &mut Client, channels: usize) -> Result<State> {
    let limits = ask(client, "BWL?")?;
    let words: Vec<&str> = limits.split(',').collect();
    let limited = |n: usize| words.windows(2).any(|w| w[0] == format!("C{n}") && w[1] == "ON");
    let mut inputs = Vec::new();
    for n in 1..=channels {
        inputs.push(Input {
            on: switched(client, &format!("C{n}:TRA?"))?,
            probe: match number(client, &format!("C{n}:ATTN?"))? {
                p if p > 0.0 => p,
                p => return Err(odd(&format!("C{n}:ATTN?"), &p.to_string())),
            },
            vdiv: number(client, &format!("C{n}:VDIV?"))?,
            offset: number(client, &format!("C{n}:OFST?"))?,
            coupling: match ask(client, &format!("C{n}:CPL?"))?.as_str() {
                "GND" => Coupling::Ground,
                "A1M" => Coupling::AC,
                _ => Coupling::DC,
            },
            limited: limited(n),
            inverted: switched(client, &format!("C{n}:INVS?"))?,
            amps: ask(client, &format!("C{n}:UNIT?"))? == "A",
        });
    }
    let select = ask(client, "TRSE?")?;
    let words: Vec<&str> = select.split(',').collect();
    let after = |name: &str| words.iter().position(|w| *w == name).and_then(|i| words.get(i + 1).copied());
    let channel = after("SR").and_then(|s| s.strip_prefix('C')).and_then(|n| n.parse::<usize>().ok());
    let channel = channel.filter(|n| (1..=channels).contains(n));
    // On another source (EX, LINE) a channel's is sent anew.
    let source = channel.map_or(0, |n| n - 1);
    let n = source + 1;
    let wfsu = ask(client, "WFSU?")?;
    let parts: Vec<&str> = wfsu.split(',').collect();
    let sparse = match parts[..] {
        ["SP", sp, "NP", np, "FP", "0"] => sp.parse().ok().zip(np.parse().ok()),
        _ => None,
    };
    Ok(State {
        inputs,
        tdiv: number(client, "TDIV?")?,
        delay: number(client, "TRDL?")?,
        depth: ask(client, "MSIZ?")?,
        rate: number(client, "SARA?")?,
        // Of a channel: C2 and C4 were never answered (F: the stalls), and C3 was while off.
        points: {
            let answer = client.ask("SANU? C1").map_err(error)?;
            let value = answer.strip_prefix("SANU ").and_then(client::number);
            value.map(|(v, _)| v).filter(|v| *v >= 1.0).ok_or_else(|| odd("SANU? C1", &answer))?
        },
        // Anything else is replaced.
        sparse: sparse.unwrap_or((0, 0)),
        mode: match ask(client, "TRMD?")?.as_str() {
            "AUTO" => Mode::Auto,
            "NORM" => Mode::Norm,
            "SINGLE" => Mode::Single,
            "STOP" => Mode::Stop,
            other => return Err(odd("TRMD?", other)),
        },
        edge: words.first() == Some(&"EDGE") && channel.is_some(),
        source,
        holdoff: after("HV").filter(|_| after("HT") == Some("TI")).and_then(client::number).map(|(v, _)| v),
        rising: ask(client, &format!("C{n}:TRSL?"))? != "NEG",
        trigger_dc: ask(client, &format!("C{n}:TRCP?"))? == "DC",
        level: number(client, &format!("C{n}:TRLV?"))?,
        sampling: ask(client, "ACQW?")? == "SAMPLING",
        xy: switched(client, "XYDS?")?,
    })
}

impl Scope for Sds1104xe {
    /// Until run 83 has tried it on the real one.
    fn untried(&self) -> bool {
        true
    }

    fn identity(&self) -> &Identity {
        &self.identity
    }

    fn capabilities(&self) -> &Capabilities {
        &self.capabilities
    }

    fn probes(&self) -> Option<Vec<f64>> {
        Some(self.state.inputs.iter().map(|i| i.probe).collect())
    }

    fn set_fetch_pause(&mut self, pause: Duration) {
        self.pause = pause;
    }

    /// Sent with the next setup.
    fn set_record(&mut self, record: usize) {
        if RECORDS.contains(&record) {
            self.capabilities = capabilities_of(self.channels, record);
        }
    }

    fn apply(&mut self, want: &Setup) -> Result<Setup> {
        self.check(want)?;
        log::settings_changed();
        self.armed = false;
        match self.send_setup(want) {
            Err(e @ (Error::Timeout(_) | Error::Gone(_))) => {
                // What was taken of it is read there, and only the rest is sent.
                self.recover(&e)?;
                self.send_setup(want)?;
            }
            other => other?,
        }
        let took = self.taken(want);
        self.differs = took != *want;
        self.setup = Some(took.clone());
        Ok(took)
    }

    fn refresh(&mut self) -> Result<Option<Setup>> {
        if !std::mem::take(&mut self.differs) {
            return Ok(None);
        }
        let now = self.setup.clone().map(|s| self.taken(&s));
        self.setup = now.clone();
        Ok(now)
    }

    fn start(&mut self, how: Acquisition) -> Result<()> {
        if how != Acquisition::Triggered {
            return Err(Error::Unsupported(format!("this driver has no {how:?} mode")));
        }
        if self.setup.is_none() {
            return Err(Error::Failed("not set up".into()));
        }
        (self.running, self.armed, self.fresh) = (true, false, false);
        // A force not handed out yet is asked for again, after the settings.
        if self.force == Force::Sent {
            self.force = Force::Wanted;
        }
        Ok(())
    }

    fn poll(&mut self, wait: Duration) -> Result<Event> {
        if !self.running {
            self.clock.sleep(wait);
            return Ok(Event::Idle);
        }
        match self.capture(wait) {
            Ok(None) => Ok(Event::Idle),
            Ok(Some(capture)) => {
                let single = self.running_mode() == Mode::Single;
                if self.force != Force::No && single {
                    self.leave()?;
                }
                self.force = Force::No;
                if single {
                    (self.running, self.armed) = (false, false);
                }
                Ok(Event::Capture(capture))
            }
            Err(e @ (Error::Timeout(_) | Error::Gone(_))) => {
                self.recover(&e)?;
                Ok(Event::Idle)
            }
            Err(e) => Err(e),
        }
    }

    /// There is no command for it: the scope runs in `AUTO` until there is a capture
    /// (F: the acquisition states).
    fn force_trigger(&mut self) -> Result<()> {
        (self.force, self.armed) = (Force::Wanted, false);
        Ok(())
    }

    fn cancel_force(&mut self) {
        // The mode wanted is sent with the next poll.
        (self.force, self.armed) = (Force::No, false);
    }

    fn stop(&mut self) -> Result<()> {
        (self.running, self.armed, self.force) = (false, false, Force::No);
        self.leave()
    }
}

impl Sds1104xe {
    /// Stop the scope, unless it is.
    fn leave(&mut self) -> Result<()> {
        if self.state.mode == Mode::Stop {
            return Ok(());
        }
        match self.set_mode(Mode::Stop) {
            Err(e @ (Error::Timeout(_) | Error::Gone(_))) => self.recover(&e),
            other => other,
        }
    }
}
