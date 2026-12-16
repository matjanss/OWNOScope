//! The driver of the mock SCPI scope (`mock_scpi/server.rs`, `--mock-scpi-scope`): a
//! scope reached by SCPI over any message transport (raw socket, VXI-11, HiSLIP,
//! USBTMC, a serial line), written as the driver of a real one would be, so that it is
//! the model for those (ARCHITECTURE.md, phase 6). It claims only instruments whose
//! `*IDN?` says they are the mock, so it is never offered for anything else.
//!
//! How it goes about it, as it would with any SCPI scope:
//! - what the scope can do comes from a table for its model (`capabilities`), as the
//!   lists cannot be asked for in SCPI;
//! - a setup is checked against that table first, so that nothing of a refused one is
//!   sent; then all of it goes in one message, the error queue is read, and the
//!   settings are read back in one message, as the scope rounded them;
//! - each capture is one `:SINGle`: `:TRIGger:STATus?` is asked until it says `STOP`,
//!   then each channel's preamble and samples (an IEEE 488.2 block) are fetched, so
//!   that the channels are of one capture;
//! - changes made on the scope itself are found by reading the settings again, once a
//!   second, as SCPI scopes do not say when they change.

#[cfg(any(test, feature = "fake"))]
pub mod server;

use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::client::{self, Client};
use crate::clock::Clock;
use crate::driver::{Candidate, Driver, Env, Opening, Port, Scan};
use crate::link::Fault;
use crate::scope::capabilities::{KindOffered, Rates, Triggering, one_two_five};
use crate::scope::setup::{Channel, Condition, Coupling, Kind, Slope, Sweep, Trigger, TriggerKind, TriggerOn, WidthIs};
use crate::scope::{Acquisition, Capabilities, Capture, Error, Event, Identity, Result, Samples, Scope, Setup};
use crate::transport::{self, Address};

/// What the mock answers to `*IDN?`.
pub const MAKER: &str = "OWNO";
pub const MODEL: &str = "Mock SCPI scope";
/// Samples of a capture.
pub const RECORD: usize = 1000;
/// How often the settings are read again, to see changes made on the scope itself.
const REREAD: Duration = Duration::from_secs(1);
/// How often the trigger's state is asked while a capture is awaited.
const ASK_EVERY: Duration = Duration::from_millis(10);
/// How long an answer may take: a slow network is allowed for.
const TIMEOUT: Duration = Duration::from_secs(5);

/// A command that is not answered, on a new connection if the old one was lost.
fn send(client: &mut Client, command: &str) -> Result<()> {
    client.again_if_lost(|c| c.send(command)).map_err(fault)
}

/// The number an answer ends with, with or without a header or unit before and after it.
fn last_number(answer: &str) -> Option<f64> {
    let word = answer.split_whitespace().last()?;
    let end = word.rfind(|c: char| c.is_ascii_digit()).map_or(0, |i| i + 1);
    word[..end].parse().ok()
}

/// What the mock scope can do: two channels, 2 mV to 10 V a division, 1 kS/s to
/// 1 GS/s in 1-2-5 steps, edge and pulse triggers (the pulse taken like an edge, so
/// not trusted), an external trigger input. No roll mode and no streaming, which
/// scopes reached by SCPI seldom have; the in-program mock scope (`scope::mock`) adds
/// them.
pub fn capabilities() -> Capabilities {
    let volts_per_div = vec![0.002, 0.005, 0.01, 0.02, 0.05, 0.1, 0.2, 0.5, 1.0, 2.0, 5.0, 10.0];
    let offset_limit = volts_per_div.iter().map(|&v| if v < 0.1 { 1.0 } else { 10.0 }).collect();
    let mut rates = Vec::new();
    for decade in 3..9 {
        for m in [1.0, 2.0, 5.0] {
            rates.push(m * 10f64.powi(decade));
        }
    }
    rates.push(1e9);
    Capabilities {
        channels: 2,
        volts_per_div,
        offset_limit,
        couplings: vec![Coupling::DC, Coupling::AC],
        time_per_div: one_two_five(1e-9, 0.1),
        sample_rates: Rates::List(rates),
        record: RECORD,
        on_screen: RECORD,
        bits: 8,
        trigger: Triggering {
            kinds: vec![
                KindOffered { kind: TriggerKind::Edge, trusted: true },
                KindOffered { kind: TriggerKind::Pulse, trusted: false },
            ],
            video_channels: vec![],
            external: true,
            alternate: false,
            holdoff: 100e-9..=10.0,
            width: 10e-9..=10.0,
            level_divisions: 5.0,
        },
        peak_detect: false,
        roll: None,
        streaming: None,
        counter: false,
        calibration: false,
        firmware: false,
        multi_port: false,
        own_probe: false,
        bandwidth_limit: None,
        fetch_pause: false,
        records: vec![],
    }
}

/// The driver: claims the mock among the instruments that answered `*IDN?`.
pub struct MockScpiDriver;

impl Driver for MockScpiDriver {
    fn name(&self) -> &'static str {
        "mock-scpi"
    }

    fn scan(&self, found: &Scan) -> Vec<Candidate> {
        let ours = found.scpi.iter().filter(|f| f.identity.maker == MAKER && f.identity.model == MODEL);
        ours.map(|f| {
            let connection = f.address.connection();
            Candidate {
                driver: self.name(),
                label: format!("{MODEL} {}", f.identity.serial),
                port: Port::Address(connection.clone()),
                connection,
                unique: true,
            }
        })
        .collect()
    }

    fn open(&self, candidate: Candidate, mut env: Env) -> Result<Opening> {
        let Port::Address(address) = &candidate.port else {
            return Err(Error::Failed(format!("{} has no address", candidate.connection)));
        };
        let address = Address::parse(address, transport::SCPI_PORT).map_err(Error::Failed)?;
        let scope = ScpiScope::open(client::to(address, env.clock.clone()), env.clock.clone())?;
        (env.log)(format!("{} opened over {}", MODEL, scope.client.describe()));
        Ok(Opening::Ready(Box::new(scope)))
    }
}

pub struct ScpiScope {
    client: Client,
    identity: Identity,
    capabilities: Capabilities,
    clock: Arc<dyn Clock>,
    /// The setting as last read from the scope.
    setup: Setup,
    read_at: Instant,
    running: bool,
    /// A `:SINGle` was sent and its capture not fetched yet.
    armed: bool,
    /// A force asked for before the next `:SINGle`.
    force: bool,
}

impl ScpiScope {
    /// Take over an open connection to the mock: check what it is and read its setting.
    pub fn open(open: client::Open, clock: Arc<dyn Clock>) -> Result<ScpiScope> {
        let mut client = Client::new(open, clock.clone(), TIMEOUT).map_err(fault)?;
        let identity = client.again_if_lost(Client::identify).map_err(fault)?;
        if identity.maker != MAKER || identity.model != MODEL {
            return Err(Error::Failed(format!(
                "{} is a {} {}, not the mock SCPI scope",
                client.describe(),
                identity.maker,
                identity.model
            )));
        }
        // Errors left from before are not this program's.
        send(&mut client, "*CLS")?;
        let mut scope = ScpiScope {
            client,
            identity,
            capabilities: capabilities(),
            read_at: clock.now(),
            clock,
            setup: Setup {
                channels: vec![],
                time_per_div: 1e-3,
                sample_rate: 0.0,
                trigger_at: 0.5,
                peak_detect: false,
                trigger: Trigger { sweep: Sweep::Auto, on: TriggerOn::Alternate(vec![]) },
            },
            running: false,
            armed: false,
            force: false,
        };
        scope.setup = scope.read_setup()?;
        Ok(scope)
    }

    /// What of `want` the scope has not got, as the table says.
    fn check(&self, want: &Setup) -> Result<()> {
        let caps = &self.capabilities;
        let missing = |what: String| Err(Error::Unsupported(format!("the {MODEL} has no {what}")));
        if want.channels.len() != caps.channels {
            return missing(format!("{} channels", want.channels.len()));
        }
        if let Some(c) = want.channels.iter().find(|c| !caps.couplings.contains(&c.coupling)) {
            return missing(format!("{:?} coupling", c.coupling));
        }
        if want.peak_detect && !caps.peak_detect {
            return missing("peak detect".into());
        }
        match &want.trigger.on {
            TriggerOn::Channel { channel, condition } => {
                if *channel >= caps.channels {
                    return missing(format!("channel {}", channel + 1));
                }
                if !caps.trigger.offers(condition.kind.name()) {
                    return missing(format!("{:?} trigger", condition.kind.name()));
                }
            }
            TriggerOn::External { .. } if !caps.trigger.external => return missing("external trigger".into()),
            TriggerOn::Alternate(_) if !caps.trigger.alternate => return missing("alternate trigger".into()),
            _ => {}
        }
        Ok(())
    }

    /// Read the whole setting in one message.
    fn read_setup(&mut self) -> Result<Setup> {
        let question = queries(self.capabilities.channels);
        // A query the scope does not take is answered with an empty line.
        let answer = self.client.again_if_lost(|c| c.ask_line(&question)).map_err(fault)?;
        let setup = parse_setup(&answer, self.capabilities.channels)
            .map_err(|e| Error::Failed(format!("{MODEL}: its setting reads \"{answer}\": {e}")))?;
        self.read_at = self.clock.now();
        Ok(setup)
    }

    /// Send what the scope has been asked, and fail with what it did not take.
    fn send(&mut self, command: &str) -> Result<()> {
        send(&mut self.client, command)?;
        let errors = self.client.again_if_lost(Client::errors).map_err(fault)?;
        match errors.iter().find(|e| e.code == -221) {
            _ if errors.is_empty() => Ok(()),
            Some(e) => Err(Error::Unsupported(format!("{MODEL}: {e}"))),
            None => Err(Error::Failed(format!(
                "{MODEL}: {}",
                errors.iter().map(ToString::to_string).collect::<Vec<_>>().join("; ")
            ))),
        }
    }

    /// The capture the scope holds, each channel's samples and preamble.
    fn fetch(&mut self) -> Result<Capture> {
        let mut channels = Vec::new();
        let mut triggered = Vec::new();
        let (mut rate, mut trigger_at, mut count) = (0.0, 0.0, None);
        for n in 1..=self.capabilities.channels {
            let question = format!(":WAV:SOUR CHAN{n};:WAV:PRE?");
            let answer = self.client.again_if_lost(|c| c.ask_line(&question)).map_err(fault)?;
            let pre = Preamble::parse(&answer)
                .ok_or_else(|| Error::Failed(format!("{MODEL}: CH{n}'s preamble reads \"{answer}\"")))?;
            if count.is_some_and(|c| c != pre.count) {
                return Err(Error::Failed(format!("{MODEL}: a new capture came while one was fetched")));
            }
            count = Some(pre.count);
            (rate, trigger_at) = (pre.rate, pre.trigger_at);
            triggered.push(pre.triggered);
            if pre.points == 0 {
                channels.push(None);
                continue;
            }
            let (_, data) = self.client.again_if_lost(|c| c.ask_block(":WAV:DATA?", TIMEOUT)).map_err(fault)?;
            if data.len() != pre.points {
                return Err(Error::Failed(format!("{MODEL}: CH{n} sent {} of {} samples", data.len(), pre.points)));
            }
            let raw = data.iter().map(|&b| b as i8 as i16).collect();
            channels.push(Some(Samples { raw, volts_per_step: pre.volts_per_step, volts_at_zero: pre.volts_at_zero }));
        }
        Ok(Capture {
            frequency: vec![None; channels.len()],
            channels,
            sample_rate: rate,
            trigger_at,
            triggered: Some(triggered),
        })
    }
}

/// A fault of the connection as the core takes it.
fn fault(f: Fault) -> Error {
    match f {
        Fault::Timeout => Error::Timeout(format!("the {MODEL} did not answer in time")),
        Fault::Lost(why) => Error::Gone(why),
        Fault::Failed(why) => Error::Failed(why),
    }
}

/// The message that sets the scope to `s`: each channel's range before its offset,
/// the channels before the trigger, whose level is rounded on the channel's range.
fn commands(s: &Setup) -> String {
    let mut c = Vec::new();
    for (n, ch) in s.channels.iter().enumerate() {
        let n = n + 1;
        c.push(format!("CHAN{n}:DISP {}", if ch.on { "ON" } else { "OFF" }));
        c.push(format!("CHAN{n}:COUP {}", coupling_word(ch.coupling)));
        c.push(format!("CHAN{n}:SCAL {}", ch.volts_per_div));
        c.push(format!("CHAN{n}:OFFS {}", ch.offset));
    }
    c.push(format!("ACQ:SRAT {}", s.sample_rate));
    c.push(format!("ACQ:PEAK {}", if s.peak_detect { "ON" } else { "OFF" }));
    c.push(format!("TRIG:POS {}", s.trigger_at));
    c.push(format!("TRIG:SWE {}", sweep_word(s.trigger.sweep)));
    let slope = |s: Slope| if s == Slope::Rising { "POS" } else { "NEG" };
    match &s.trigger.on {
        TriggerOn::Channel { channel, condition } => {
            c.push(format!("TRIG:SOUR CHAN{}", channel + 1));
            if let Kind::Pulse { width_is, width } = condition.kind {
                c.push(format!("TRIG:PULS:COND {}", width_word(width_is)));
                c.push(format!("TRIG:PULS:WIDT {width}"));
            }
            c.push(format!("TRIG:TYPE {}", if condition.kind == Kind::Edge { "EDGE" } else { "PULS" }));
            c.push(format!("TRIG:SLOP {}", slope(condition.slope)));
            c.push(format!("TRIG:LEV {}", condition.level));
            c.push(format!("TRIG:HOLD {}", condition.holdoff));
        }
        TriggerOn::External { slope: s, holdoff } => {
            c.push("TRIG:SOUR EXT".into());
            c.push(format!("TRIG:SLOP {}", slope(*s)));
            c.push(format!("TRIG:HOLD {holdoff}"));
        }
        // Refused by `check` before.
        TriggerOn::Alternate(_) => {}
    }
    c.iter().map(|c| format!(":{c}")).collect::<Vec<_>>().join(";")
}

/// The questions whose answers make up the setting, in the order `parse_setup` reads
/// them.
fn queries(channels: usize) -> String {
    let mut q = Vec::new();
    for n in 1..=channels {
        for what in ["DISP", "COUP", "SCAL", "OFFS"] {
            q.push(format!(":CHAN{n}:{what}?"));
        }
    }
    for what in [
        "ACQ:SRAT",
        "ACQ:PEAK",
        "TRIG:POS",
        "TRIG:SWE",
        "TRIG:SOUR",
        "TRIG:TYPE",
        "TRIG:SLOP",
        "TRIG:LEV",
        "TRIG:HOLD",
        "TRIG:PULS:COND",
        "TRIG:PULS:WIDT",
    ] {
        q.push(format!(":{what}?"));
    }
    q.join(";")
}

fn parse_setup(answer: &str, channels: usize) -> std::result::Result<Setup, String> {
    let mut words = answer.split(';').map(str::trim);
    let mut next = |what: &str| words.next().ok_or_else(|| format!("no {what}"));
    let number = |w: &str| last_number(w).ok_or_else(|| format!("\"{w}\" is not a number"));
    let switch = |w: &str| match w.to_ascii_uppercase().as_str() {
        "1" | "ON" => Ok(true),
        "0" | "OFF" => Ok(false),
        _ => Err(format!("\"{w}\" is neither on nor off")),
    };
    let mut list = Vec::new();
    for _ in 0..channels {
        let on = switch(next("display")?)?;
        let coupling = match next("coupling")? {
            "DC" => Coupling::DC,
            "AC" => Coupling::AC,
            "GND" => Coupling::Ground,
            w => return Err(format!("no coupling \"{w}\"")),
        };
        let volts_per_div = number(next("scale")?)?;
        let offset = number(next("offset")?)?;
        list.push(Channel { on, coupling, volts_per_div, offset, probe: 1.0, bandwidth_limit: false });
    }
    let sample_rate = number(next("sample rate")?)?;
    let peak_detect = switch(next("peak detect")?)?;
    let trigger_at = number(next("trigger position")?)?;
    let sweep = match next("sweep")? {
        "AUTO" => Sweep::Auto,
        "NORM" => Sweep::Normal,
        "SING" => Sweep::Single,
        w => return Err(format!("no sweep \"{w}\"")),
    };
    let source = next("source")?.to_string();
    let kind = next("type")?.to_string();
    let slope = match next("slope")? {
        "POS" => Slope::Rising,
        "NEG" => Slope::Falling,
        w => return Err(format!("no slope \"{w}\"")),
    };
    let level = number(next("level")?)?;
    let holdoff = number(next("holdoff")?)?;
    let width_is = match next("pulse condition")? {
        "GT" => WidthIs::Longer,
        "EQ" => WidthIs::Equal,
        "LT" => WidthIs::Shorter,
        w => return Err(format!("no pulse condition \"{w}\"")),
    };
    let width = number(next("pulse width")?)?;
    let kind = match kind.as_str() {
        "EDGE" => Kind::Edge,
        "PULS" => Kind::Pulse { width_is, width },
        w => return Err(format!("no trigger type \"{w}\"")),
    };
    let on = match source.as_str() {
        "EXT" => TriggerOn::External { slope, holdoff },
        s => match s.strip_prefix("CHAN").and_then(|n| n.parse::<usize>().ok()) {
            Some(n) if (1..=channels).contains(&n) => {
                TriggerOn::Channel { channel: n - 1, condition: Condition { kind, slope, level, holdoff } }
            }
            _ => return Err(format!("no trigger source \"{s}\"")),
        },
    };
    // Set by its sample rate: the screen is the record.
    let time_per_div = RECORD as f64 / (10.0 * sample_rate);
    Ok(Setup { channels: list, time_per_div, sample_rate, trigger_at, peak_detect, trigger: Trigger { sweep, on } })
}

fn coupling_word(c: Coupling) -> &'static str {
    match c {
        Coupling::DC => "DC",
        Coupling::AC => "AC",
        Coupling::Ground => "GND",
    }
}

fn sweep_word(s: Sweep) -> &'static str {
    match s {
        Sweep::Auto => "AUTO",
        Sweep::Normal => "NORM",
        Sweep::Single => "SING",
    }
}

fn width_word(w: WidthIs) -> &'static str {
    match w {
        WidthIs::Longer => "GT",
        WidthIs::Equal => "EQ",
        WidthIs::Shorter => "LT",
    }
}

/// What `:WAVeform:PREamble?` tells of the source's samples: how many (0 for a channel
/// that was off), the sample rate, the trigger's place in samples, volts per converter
/// step and at step 0, whether this channel triggered, and the capture's number.
#[derive(Clone, Debug, PartialEq)]
pub struct Preamble {
    pub points: usize,
    pub rate: f64,
    pub trigger_at: f64,
    pub volts_per_step: f64,
    pub volts_at_zero: f64,
    pub triggered: bool,
    pub count: u64,
}

impl Preamble {
    pub fn parse(answer: &str) -> Option<Preamble> {
        let f: Vec<&str> = answer.trim().split(',').map(str::trim).collect();
        let [points, rate, trigger_at, per_step, at_zero, triggered, count] = f[..] else { return None };
        Some(Preamble {
            points: points.parse().ok()?,
            rate: rate.parse().ok()?,
            trigger_at: trigger_at.parse().ok()?,
            volts_per_step: per_step.parse().ok()?,
            volts_at_zero: at_zero.parse().ok()?,
            triggered: triggered == "1",
            count: count.parse().ok()?,
        })
    }

    pub fn text(&self) -> String {
        let p = self;
        format!(
            "{},{},{},{},{},{},{}",
            p.points, p.rate, p.trigger_at, p.volts_per_step, p.volts_at_zero, p.triggered as u8, p.count
        )
    }
}

impl Scope for ScpiScope {
    fn identity(&self) -> &Identity {
        &self.identity
    }

    fn capabilities(&self) -> &Capabilities {
        &self.capabilities
    }

    fn apply(&mut self, want: &Setup) -> Result<Setup> {
        self.check(want)?;
        let sent = self.send(&commands(want));
        // What the scope took, also when it refused a part.
        self.setup = self.read_setup()?;
        sent.map(|_| self.setup.clone())
    }

    fn refresh(&mut self) -> Result<Option<Setup>> {
        if self.clock.since(self.read_at) < REREAD {
            return Ok(None);
        }
        let now = self.read_setup()?;
        if now == self.setup {
            return Ok(None);
        }
        self.setup = now.clone();
        Ok(Some(now))
    }

    fn start(&mut self, how: Acquisition) -> Result<()> {
        if how != Acquisition::Triggered {
            return Err(Error::Unsupported(format!("the {MODEL} has no {how:?} mode")));
        }
        (self.running, self.armed, self.force) = (true, false, false);
        Ok(())
    }

    fn poll(&mut self, wait: Duration) -> Result<Event> {
        if !self.running {
            self.clock.sleep(wait);
            return Ok(Event::Idle);
        }
        let start = self.clock.now();
        if !self.armed {
            let arm = if std::mem::take(&mut self.force) { ":SING;:TRIG:FORC" } else { ":SING" };
            send(&mut self.client, arm)?;
            self.armed = true;
        }
        loop {
            let state = self.client.again_if_lost(|c| c.ask(":TRIG:STAT?")).map_err(fault)?;
            if state == "STOP" {
                self.armed = false;
                let capture = self.fetch()?;
                if self.setup.trigger.sweep == Sweep::Single {
                    self.running = false;
                }
                return Ok(Event::Capture(capture));
            }
            if self.clock.since(start) + ASK_EVERY > wait {
                return Ok(Event::Idle);
            }
            self.clock.sleep(ASK_EVERY);
        }
    }

    fn force_trigger(&mut self) -> Result<()> {
        match (self.running, self.armed) {
            (true, true) => send(&mut self.client, ":TRIG:FORC"),
            (true, false) => {
                self.force = true;
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn cancel_force(&mut self) {
        self.force = false;
        // A forced capture may be held already: stopped, the next `:SINGle` takes a
        // new one.
        if self.armed && send(&mut self.client, ":STOP").is_ok() {
            self.armed = false;
        }
    }

    fn stop(&mut self) -> Result<()> {
        (self.running, self.armed, self.force) = (false, false, false);
        send(&mut self.client, ":STOP")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scope::mock::default_setup;

    #[test]
    fn a_setup_is_written_and_read_back_the_same() {
        let mut s = default_setup();
        s.channels[1] = Channel {
            on: false,
            coupling: Coupling::AC,
            volts_per_div: 0.02,
            offset: -0.4,
            probe: 1.0,
            bandwidth_limit: false,
        };
        s.trigger.sweep = Sweep::Normal;
        s.trigger.on = TriggerOn::Channel {
            channel: 1,
            condition: Condition {
                kind: Kind::Pulse { width_is: WidthIs::Shorter, width: 2e-6 },
                slope: Slope::Falling,
                level: 0.12,
                holdoff: 1e-3,
            },
        };
        let c = commands(&s);
        assert!(c.starts_with(":CHAN1:DISP ON;:CHAN1:COUP DC;:CHAN1:SCAL 0.5;:CHAN1:OFFS 0;"), "{c}");
        assert!(c.contains(":TRIG:SOUR CHAN2;:TRIG:PULS:COND LT;:TRIG:PULS:WIDT 0.000002;:TRIG:TYPE PULS"), "{c}");
        // As the scope answers those questions.
        let answer = "1;DC;0.5;0;0;AC;0.02;-0.4;1000000;0;0.5;NORM;CHAN2;PULS;NEG;0.12;0.001;LT;0.000002";
        assert_eq!(parse_setup(answer, 2).unwrap(), s);
        assert_eq!(
            queries(1),
            ":CHAN1:DISP?;:CHAN1:COUP?;:CHAN1:SCAL?;:CHAN1:OFFS?;:ACQ:SRAT?;:ACQ:PEAK?;:TRIG:POS?;:TRIG:SWE?;:TRIG:SOUR?;:TRIG:TYPE?;:TRIG:SLOP?;:TRIG:LEV?;:TRIG:HOLD?;:TRIG:PULS:COND?;:TRIG:PULS:WIDT?"
        );
        assert!(parse_setup("1;DC", 2).is_err());
        let p = Preamble {
            points: 1000,
            rate: 1e6,
            trigger_at: 500.0,
            volts_per_step: 0.02,
            volts_at_zero: 0.0,
            triggered: true,
            count: 7,
        };
        assert_eq!(Preamble::parse(&p.text()), Some(p));
        assert_eq!(Preamble::parse("1,2,3"), None);
    }

    use super::server::{MockScpiScope, Options};
    use crate::driver::MemoryStore;
    use crate::registry::{self, Fit, Registry};
    use crate::scope::mock::{MockDriver, Wave};

    fn env() -> Env {
        Env { log: Box::new(|_| {}), store: Box::new(MemoryStore::default()), clock: crate::clock::system() }
    }

    /// The mock's two connection strings: its raw socket and VXI-11.
    fn addresses(mock: &MockScpiScope) -> [String; 2] {
        [format!("scpi:tcp:127.0.0.1:{}", mock.tcp), format!("scpi:vxi11:127.0.0.1:{}:inst0", mock.vxi11.portmap)]
    }

    /// Find and open the instrument at `connection` as the core does: identified, claimed
    /// by its driver, opened through the registry.
    fn open(connection: &str) -> Box<dyn Scope> {
        let registry = Registry::standard();
        let address = registry::address(connection).expect("an address");
        let found = registry::identify(&address, crate::clock::system()).unwrap();
        assert_eq!(registry.unclaimed(&found), None);
        let mut all = registry.candidates(&Scan { scpi: vec![found], ..Scan::default() });
        assert_eq!(all.len(), 1);
        let candidate = all.remove(0);
        assert_eq!((candidate.driver, registry::fit(connection, &candidate)), ("mock-scpi", Fit::Yes));
        match registry.open(candidate, env()).unwrap() {
            Opening::Ready(scope) => scope,
            other => panic!("{other:?}"),
        }
    }

    /// Poll for at most `seconds` of real time.
    fn capture(scope: &mut Box<dyn Scope>, seconds: f64) -> Option<Capture> {
        let start = std::time::Instant::now();
        while start.elapsed().as_secs_f64() < seconds {
            if let Event::Capture(c) = scope.poll(Duration::from_millis(50)).unwrap() {
                return Some(c);
            }
        }
        None
    }

    fn with_trigger(sweep: Sweep, level: f64) -> Setup {
        let mut want = default_setup();
        want.trigger.sweep = sweep;
        if let TriggerOn::Channel { condition, .. } = &mut want.trigger.on {
            condition.level = level;
        }
        want
    }

    #[test]
    fn over_both_transports_it_rounds_as_the_mock_scope_does() {
        let mock = MockScpiScope::start(Options::default()).unwrap();
        let mut want = default_setup();
        want.channels[0].volts_per_div = 0.03;
        want.channels[0].offset = 3.0;
        want.channels[1].volts_per_div = 0.3;
        want.channels[1].offset = 0.123;
        want.sample_rate = 2.5e6;
        want.trigger_at = 0.12345;
        want.trigger.on = TriggerOn::Channel {
            channel: 1,
            condition: Condition {
                kind: Kind::Pulse { width_is: WidthIs::Equal, width: 1e-12 },
                slope: Slope::Falling,
                level: 7.0,
                holdoff: 20.0,
            },
        };
        let Ok(Opening::Ready(mut direct)) =
            MockDriver::default().open(MockDriver::default().scan(&Scan::default()).remove(0), env())
        else {
            panic!()
        };
        let expected = direct.apply(&want).unwrap();
        for connection in addresses(&mock) {
            let mut scope = open(&connection);
            assert_eq!(scope.identity().serial, "MOCK0001");
            assert_eq!(scope.apply(&want).unwrap(), expected, "{connection}");
            assert_eq!(mock.setup(), expected);
            assert_eq!(scope.apply(&default_setup()).unwrap(), default_setup());
            // Refused before anything is sent.
            let sent = mock.messages();
            let mut ground = default_setup();
            ground.channels[1].coupling = Coupling::Ground;
            assert!(matches!(scope.apply(&ground), Err(Error::Unsupported(_))));
            assert!(matches!(scope.start(Acquisition::Roll), Err(Error::Unsupported(_))));
            assert_eq!(mock.messages(), sent);
        }
    }

    #[test]
    fn captures_have_their_edge_at_the_trigger_and_force_and_single_work() {
        let mock = MockScpiScope::start(Options::default()).unwrap();
        for connection in addresses(&mock) {
            let mut scope = open(&connection);
            scope.apply(&with_trigger(Sweep::Normal, 0.4)).unwrap();
            scope.start(Acquisition::Triggered).unwrap();
            let c = capture(&mut scope, 5.0).expect("a capture");
            assert_eq!((c.trigger_at, c.sample_rate), (500.0, 1e6));
            assert_eq!(c.triggered, Some(vec![true, false]));
            let ch1 = c.channels[0].as_ref().unwrap();
            assert_eq!((ch1.len(), ch1.volts_per_step), (RECORD, 0.02));
            let at = c.trigger_at as usize;
            assert!(ch1.volts(at - 10) < 0.4 && ch1.volts(at + 10) > 0.4, "{connection}");
            assert!(c.channels[1].is_some());

            // Nothing reaches 2 V: Normal waits until forced.
            scope.apply(&with_trigger(Sweep::Normal, 2.0)).unwrap();
            assert_eq!(capture(&mut scope, 0.3), None);
            scope.force_trigger().unwrap();
            assert_eq!(capture(&mut scope, 5.0).expect("forced").triggered, Some(vec![false, false]));

            // CH2 off, and one capture only.
            let mut single = with_trigger(Sweep::Single, 0.0);
            single.channels[1].on = false;
            scope.apply(&single).unwrap();
            scope.start(Acquisition::Triggered).unwrap();
            let c = capture(&mut scope, 5.0).expect("single");
            assert!(c.channels[1].is_none());
            assert_eq!(capture(&mut scope, 0.2), None);
            scope.stop().unwrap();
        }
    }

    /// Samples that are a carriage return or a line feed come through, also as the
    /// block's last byte.
    #[test]
    fn samples_that_look_like_line_ends_come_through() {
        // Steps of 20 mV at 0.5 V/div: CH1 at step 13 (CR), CH2 at step 10 (LF).
        let steady = |volts| Wave { frequency: 0.0, amplitude: 0.0, dc: volts };
        let waves = vec![steady(0.26), steady(0.2)];
        let mock = MockScpiScope::start(Options { waves, ..Options::default() }).unwrap();
        for connection in addresses(&mock) {
            let mut scope = open(&connection);
            scope.apply(&with_trigger(Sweep::Auto, 0.0)).unwrap();
            scope.start(Acquisition::Triggered).unwrap();
            let c = capture(&mut scope, 5.0).expect("a capture");
            for (n, step) in [13, 10].into_iter().enumerate() {
                let raw = &c.channels[n].as_ref().unwrap().raw;
                assert_eq!((raw.len(), raw[RECORD - 1]), (RECORD, step), "{connection} CH{}", n + 1);
            }
        }
    }

    #[test]
    fn a_change_on_the_scope_is_read_back_within_a_second() {
        let mock = MockScpiScope::start(Options::default()).unwrap();
        let mut scope = open(&addresses(&mock)[0]);
        scope.apply(&default_setup()).unwrap();
        assert_eq!(scope.refresh().unwrap(), None);
        assert_eq!(mock.panel(":CHAN2:SCAL 0.9;:CHAN2:SCAL?").as_deref(), Some("1"));
        std::thread::sleep(REREAD);
        let got = scope.refresh().unwrap().expect("a change");
        assert_eq!(got.channels[1].volts_per_div, 1.0);
        assert_eq!(scope.refresh().unwrap(), None);
    }

    #[test]
    fn a_slow_network_and_a_dropped_connection_are_lived_with() {
        let slow = Options { delay: Duration::from_millis(20), rate: Some(20e3), most: 256, ..Options::default() };
        let mock = MockScpiScope::start(slow).unwrap();
        for connection in addresses(&mock) {
            let mut scope = open(&connection);
            scope.apply(&with_trigger(Sweep::Auto, 0.0)).unwrap();
            scope.start(Acquisition::Triggered).unwrap();
            let c = capture(&mut scope, 10.0).expect("a capture");
            assert_eq!(c.channels[1].as_ref().unwrap().len(), RECORD, "{connection}");
        }
        // VXI-11 opens its link again.
        let mut scope = open(&addresses(&mock)[1]);
        scope.start(Acquisition::Triggered).unwrap();
        mock.vxi11.cut();
        assert!(capture(&mut scope, 10.0).is_some());
    }

    #[test]
    fn another_instrument_is_not_claimed() {
        let other = crate::vxi11::server::Server::start(|_| Some(b"ACME,DSO-1,42,2.0\n".to_vec()), 1024);
        let address = registry::address(&format!("scpi:vxi11:127.0.0.1:{}:inst0", other.portmap)).unwrap();
        let found = registry::identify(&address, crate::clock::system()).unwrap();
        assert_eq!(found.identity.model, "DSO-1");
        assert!(MockScpiDriver.scan(&Scan { scpi: vec![found.clone()], ..Scan::default() }).is_empty());
        let why = Registry::standard().unclaimed(&found).unwrap();
        assert!(why.contains("ACME DSO-1"), "{why}");
        let nobody = registry::address("scpi:tcp:127.0.0.1:1").unwrap();
        assert!(registry::identify(&nobody, crate::clock::system()).is_err());
    }

    #[test]
    fn its_lists_are_the_mock_scopes() {
        let (a, b) = (capabilities(), crate::scope::mock::capabilities());
        let own = Capabilities { multi_port: true, time_per_div: b.time_per_div.clone(), ..a };
        assert_eq!(Capabilities { roll: b.roll, streaming: b.streaming, ..own }, b);
    }
}
