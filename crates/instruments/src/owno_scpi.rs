//! The driver of another OWNO Scope's SCPI server (`--scpi`, or the window's remote
//! control) with a VDS1022 behind it, so that one computer works the scope plugged
//! into another. It claims what answers `*IDN?` with `OWNO,Scope VDS1022,…`.
//!
//! Two commands of the server carry it, and both sides of their text are here:
//! - `:SETup?` and `:SETup <setup>`: the whole [`Setup`] in one word, in volts at the
//!   input, so that each side keeps its own probe factors and inversion;
//! - `:CAPTure:NEXT? <number>`: the newest capture, if it is not that one, as one
//!   block holding both channels (an empty block otherwise). Nothing waits, so a quiet
//!   trigger holds up neither side.

use std::fmt::Write as _;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::client::{self, Client};
use crate::clock::Clock;
use crate::driver::{Candidate, Driver, Env, Opening, Port, Scan};
use crate::link::Fault;
use crate::owon_vds::SAMPLES;
use crate::scope::setup::{
    Channel, Condition, Coupling, Kind, Slope, Sweep, Trigger, TriggerOn, Video, VideoStandard, VideoSync, WidthIs,
};
use crate::scope::{Acquisition, Capabilities, Capture, Error, Event, Identity, Result, Samples, Scope, Setup};
use crate::transport::{self, Address};

/// What the driver sends, beyond `*IDN?` and `SYST:ERR?`. The server (`src/scpi.rs` of
/// the app) takes them in its one list of commands, and a test there holds it to these.
pub mod command {
    pub const SETUP_QUERY: &str = ":SET?";
    pub const SETUP: &str = ":SET";
    /// Followed by the number of the last capture taken.
    pub const NEXT_CAPTURE: &str = ":CAPT:NEXT?";
    pub const RUN: &str = ":RUN";
    pub const FORCE: &str = ":FORC";
    /// All of them, as they are sent.
    pub const ALL: [&str; 5] = [SETUP_QUERY, SETUP, NEXT_CAPTURE, RUN, FORCE];
}

/// What an OWNO Scope's server answers to `*IDN?`.
pub const MAKER: &str = "OWNO";
pub const MODEL: &str = "Scope VDS1022";
/// How often the settings are read again, to see changes made on the other computer.
const REREAD: Duration = Duration::from_secs(1);
/// How often a new capture is asked for while one is awaited.
const ASK_EVERY: Duration = Duration::from_millis(15);
const TIMEOUT: Duration = Duration::from_secs(5);

/// The VDS1022's, without what needs the scope at hand: roll mode, streaming, the
/// frequency counter, calibration and the multi port's output.
pub fn capabilities() -> Capabilities {
    Capabilities {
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
        ..crate::owon_vds::device::capabilities(3)
    }
}

fn coupling_word(c: Coupling) -> &'static str {
    match c {
        Coupling::DC => "DC",
        Coupling::AC => "AC",
        Coupling::Ground => "GND",
    }
}

fn slope_word(s: Slope) -> &'static str {
    match s {
        Slope::Rising => "R",
        Slope::Falling => "F",
    }
}

const SWEEPS: [(&str, Sweep); 3] = [("AUTO", Sweep::Auto), ("NORM", Sweep::Normal), ("SING", Sweep::Single)];
const WIDTHS: [(&str, WidthIs); 3] = [("GT", WidthIs::Longer), ("EQ", WidthIs::Equal), ("LT", WidthIs::Shorter)];
const STANDARDS: [(&str, VideoStandard); 3] =
    [("NTSC", VideoStandard::Ntsc), ("PAL", VideoStandard::Pal), ("SECAM", VideoStandard::Secam)];
const SYNCS: [(&str, VideoSync); 5] = [
    ("LINE", VideoSync::Line),
    ("FIELD", VideoSync::Field),
    ("ODD", VideoSync::Odd),
    ("EVEN", VideoSync::Even),
    ("LNUM", VideoSync::LineNumber),
];

fn word<T: PartialEq + Copy>(list: &[(&'static str, T)], value: T) -> &'static str {
    list.iter().find(|e| e.1 == value).map_or("", |e| e.0)
}

fn condition_text(c: &Condition) -> String {
    let kind = match c.kind {
        Kind::Edge => "EDGE".to_string(),
        Kind::Pulse { width_is, width } => format!("PULS,{},{width}", word(&WIDTHS, width_is)),
        Kind::Slope { other_level, width_is, width } => {
            format!("SLOP,{other_level},{},{width}", word(&WIDTHS, width_is))
        }
        Kind::Video(v) => format!("VID,{},{},{}", word(&STANDARDS, v.standard), word(&SYNCS, v.sync), v.line),
    };
    format!("{kind},{},{},{}", slope_word(c.slope), c.level, c.holdoff)
}

/// A setup as one word, without spaces or semicolons.
pub fn setup_text(s: &Setup) -> String {
    let mut t = String::new();
    for c in &s.channels {
        let _ = write!(t, "ch,{},{},{},{}/", u8::from(c.on), coupling_word(c.coupling), c.volts_per_div, c.offset);
    }
    let _ = write!(
        t,
        "rate,{}/at,{}/peak,{}/sweep,{}",
        s.sample_rate,
        s.trigger_at,
        u8::from(s.peak_detect),
        word(&SWEEPS, s.trigger.sweep)
    );
    match &s.trigger.on {
        TriggerOn::Channel { channel, condition } => {
            let _ = write!(t, "/on,{channel},{}", condition_text(condition));
        }
        TriggerOn::External { slope, holdoff } => {
            let _ = write!(t, "/ext,{},{holdoff}", slope_word(*slope));
        }
        TriggerOn::Alternate(list) => {
            for c in list {
                let _ = write!(t, "/alt,{}", condition_text(c));
            }
        }
    }
    t
}

/// The fields of one part of a setup, read one after the other.
struct Fields<'a>(std::str::Split<'a, char>);

impl<'a> Fields<'a> {
    fn text(&mut self) -> std::result::Result<&'a str, String> {
        self.0.next().ok_or_else(|| "the setup is cut short".to_string())
    }

    fn number(&mut self) -> std::result::Result<f64, String> {
        let t = self.text()?;
        t.parse().ok().filter(|v: &f64| v.is_finite()).ok_or_else(|| format!("{t:?} is no number"))
    }

    fn one_of<T: Copy>(&mut self, list: &[(&str, T)]) -> std::result::Result<T, String> {
        let t = self.text()?;
        list.iter().find(|e| e.0 == t).map(|e| e.1).ok_or_else(|| format!("{t:?} is not known"))
    }

    fn slope(&mut self) -> std::result::Result<Slope, String> {
        self.one_of(&[("R", Slope::Rising), ("F", Slope::Falling)])
    }

    fn condition(&mut self) -> std::result::Result<Condition, String> {
        let kind = match self.text()? {
            "EDGE" => Kind::Edge,
            "PULS" => {
                let width_is = self.one_of(&WIDTHS)?;
                Kind::Pulse { width_is, width: self.number()? }
            }
            "SLOP" => {
                let other_level = self.number()?;
                let width_is = self.one_of(&WIDTHS)?;
                Kind::Slope { other_level, width_is, width: self.number()? }
            }
            "VID" => {
                let standard = self.one_of(&STANDARDS)?;
                let sync = self.one_of(&SYNCS)?;
                Kind::Video(Video { standard, sync, line: self.number()? as u32 })
            }
            k => return Err(format!("no trigger type {k:?}")),
        };
        let slope = self.slope()?;
        let level = self.number()?;
        Ok(Condition { kind, slope, level, holdoff: self.number()? })
    }
}

pub fn parse_setup(text: &str) -> std::result::Result<Setup, String> {
    let mut channels = Vec::new();
    let (mut rate, mut at, mut peak, mut sweep, mut on) = (None, None, None, None, None);
    let mut alternate = Vec::new();
    for part in text.split('/') {
        let mut f = Fields(part.split(','));
        match f.text()? {
            "ch" => {
                let lit = f.number()? != 0.0;
                let couplings = [("DC", Coupling::DC), ("AC", Coupling::AC), ("GND", Coupling::Ground)];
                let coupling = f.one_of(&couplings)?;
                let volts_per_div = f.number()?;
                if volts_per_div <= 0.0 {
                    return Err("a scale is above zero".into());
                }
                channels.push(Channel {
                    on: lit,
                    coupling,
                    volts_per_div,
                    offset: f.number()?,
                    probe: 1.0,
                    bandwidth_limit: false,
                });
            }
            "rate" => rate = Some(f.number()?).filter(|&r| r > 0.0),
            "at" => at = Some(f.number()?),
            "peak" => peak = Some(f.number()? != 0.0),
            "sweep" => sweep = Some(f.one_of(&SWEEPS)?),
            "on" => {
                let channel = f.number()? as usize;
                on = Some(TriggerOn::Channel { channel, condition: f.condition()? });
            }
            "ext" => {
                let slope = f.slope()?;
                on = Some(TriggerOn::External { slope, holdoff: f.number()? });
            }
            "alt" => alternate.push(f.condition()?),
            p => return Err(format!("no setup part {p:?}")),
        }
    }
    if !alternate.is_empty() {
        on = Some(TriggerOn::Alternate(alternate));
    }
    match (rate, at, peak, sweep, on) {
        (Some(sample_rate), Some(trigger_at), Some(peak_detect), Some(sweep), Some(on)) if !channels.is_empty() => {
            // The text has no timebase: at the fast ones this is only what the rate says.
            let time_per_div = SAMPLES as f64 / (10.0 * sample_rate);
            Ok(Setup { channels, time_per_div, sample_rate, trigger_at, peak_detect, trigger: Trigger { sweep, on } })
        }
        _ => Err("the setup lacks a part".into()),
    }
}

/// Whether two setups are the same but for the last digits of their numbers.
fn same(a: &Setup, b: &Setup) -> bool {
    let (a, b) = (setup_text(a), setup_text(b));
    let (mut a, mut b) = (a.split([',', '/']), b.split([',', '/']));
    loop {
        match (a.next(), b.next()) {
            (None, None) => return true,
            (Some(x), Some(y)) if x == y => {}
            (Some(x), Some(y)) => match (x.parse::<f64>(), y.parse::<f64>()) {
                (Ok(x), Ok(y)) if (x - y).abs() <= 1e-9 * x.abs().max(y.abs()) => {}
                _ => return false,
            },
            _ => return false,
        }
    }
}

/// One capture as `:CAPTure:NEXT?` hands it out.
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    /// The capture's number on the server.
    pub number: u64,
    pub sample_rate: f64,
    pub trigger_at: f64,
    /// For each channel the scope has (two, or more where it has them).
    pub triggered: Vec<bool>,
    pub channels: Vec<Option<Samples>>,
}

impl Block {
    /// A line of text, then each channel's samples as little-endian 16-bit numbers.
    pub fn bytes(&self) -> Vec<u8> {
        let mut head = format!("{},{},{}", self.number, self.sample_rate, self.trigger_at);
        for t in &self.triggered {
            let _ = write!(head, ",{}", u8::from(*t));
        }
        for c in &self.channels {
            match c {
                Some(s) => {
                    let _ = write!(head, ",{},{},{}", s.len(), s.volts_per_step, s.volts_at_zero);
                }
                None => head.push_str(",0,0,0"),
            }
        }
        head.push('\n');
        let mut out = head.into_bytes();
        for c in self.channels.iter().flatten() {
            out.extend(c.raw.iter().flat_map(|v| v.to_le_bytes()));
        }
        out
    }

    pub fn parse(bytes: &[u8]) -> Option<Block> {
        let end = bytes.iter().position(|&b| b == b'\n')?;
        let head: Vec<&str> = std::str::from_utf8(&bytes[..end]).ok()?.split(',').collect();
        // Three numbers, then a flag and three numbers for each channel: the same as
        // before there were more than two, which sent just that.
        let n = head.len().checked_sub(3)? / 4;
        if n == 0 || head.len() != 3 + 4 * n {
            return None;
        }
        let mut rest = &bytes[end + 1..];
        let mut channels = Vec::new();
        for c in 0..n {
            let [count, step, zero] = [0, 1, 2].map(|k| head[3 + n + 3 * c + k]);
            let count: usize = count.parse().ok()?;
            if count == 0 {
                channels.push(None);
                continue;
            }
            let data = rest.get(..count.checked_mul(2)?)?;
            rest = &rest[count * 2..];
            channels.push(Some(Samples {
                raw: data.as_chunks::<2>().0.iter().map(|&b| i16::from_le_bytes(b)).collect(),
                volts_per_step: step.parse().ok()?,
                volts_at_zero: zero.parse().ok()?,
            }));
        }
        Some(Block {
            number: head[0].parse().ok()?,
            sample_rate: head[1].parse().ok().filter(|r: &f64| *r > 0.0)?,
            trigger_at: head[2].parse().ok()?,
            triggered: (0..n).map(|c| head[3 + c] == "1").collect(),
            channels,
        })
    }
}

/// The driver: claims another OWNO Scope's server among the instruments that answered
/// `*IDN?`.
pub struct OwnoScpiDriver;

impl Driver for OwnoScpiDriver {
    fn name(&self) -> &'static str {
        "owno-scpi"
    }

    fn scan(&self, found: &Scan) -> Vec<Candidate> {
        let ours = found.scpi.iter().filter(|f| f.identity.maker == MAKER && f.identity.model == MODEL);
        ours.map(|f| {
            let connection = f.address.connection();
            Candidate {
                driver: self.name(),
                label: format!("OWNO Scope server, VDS1022 {}", f.identity.serial),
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
        let scope = ServerScope::open(client::to(address, env.clock.clone()), env.clock.clone())?;
        (env.log)(format!("OWNO Scope server opened over {}", scope.client.describe()));
        Ok(Opening::Ready(Box::new(scope)))
    }
}

pub struct ServerScope {
    client: Client,
    identity: Identity,
    capabilities: Capabilities,
    clock: Arc<dyn Clock>,
    setup: Setup,
    read_at: Instant,
    running: bool,
    /// The number of the last capture taken.
    last: u64,
}

impl ServerScope {
    pub fn open(open: client::Open, clock: Arc<dyn Clock>) -> Result<ServerScope> {
        let mut client = Client::new(open, clock.clone(), TIMEOUT).map_err(fault)?;
        let identity = client.again_if_lost(Client::identify).map_err(fault)?;
        if identity.maker != MAKER || identity.model != MODEL {
            return Err(Error::Failed(format!("{} is no OWNO Scope server", client.describe())));
        }
        // Errors left from before are not this program's.
        client.again_if_lost(Client::errors).map_err(fault)?;
        let setup = read_setup(&mut client)?;
        // As many channels as the server's scope has: its setting says.
        let capabilities = Capabilities { channels: setup.channels.len(), ..capabilities() };
        Ok(ServerScope { client, identity, capabilities, read_at: clock.now(), clock, setup, running: false, last: 0 })
    }

    fn read(&mut self) -> Result<Setup> {
        let setup = read_setup(&mut self.client)?;
        self.read_at = self.clock.now();
        Ok(setup)
    }

    /// The newest capture, unless it is the last one taken.
    fn newest(&mut self) -> Result<Option<Block>> {
        let question = format!("{} {}", command::NEXT_CAPTURE, self.last);
        let (_, data) = self.client.again_if_lost(|c| c.ask_block(&question, TIMEOUT)).map_err(fault)?;
        if data.is_empty() {
            return Ok(None);
        }
        let block = Block::parse(&data).ok_or_else(|| Error::Failed("the server's capture is garbled".into()))?;
        self.last = block.number;
        Ok(Some(block))
    }
}

/// A command that is not answered, on a new connection if the old one was lost.
fn send(client: &mut Client, command: &str) -> Result<()> {
    client.again_if_lost(|c| c.send(command)).map_err(fault)
}

fn read_setup(client: &mut Client) -> Result<Setup> {
    // An older server answers what it does not know with an empty line.
    let answer = client.again_if_lost(|c| c.ask_line(command::SETUP_QUERY)).map_err(fault)?;
    if answer.is_empty() {
        return Err(Error::Failed("the OWNO Scope there is too old for this: it needs 0.6.2 or later".into()));
    }
    parse_setup(&answer).map_err(|e| Error::Failed(format!("the server's setting reads \"{answer}\": {e}")))
}

fn fault(f: Fault) -> Error {
    match f {
        Fault::Timeout => Error::Timeout("the OWNO Scope server did not answer in time".into()),
        Fault::Lost(why) => Error::Gone(why),
        Fault::Failed(why) => Error::Failed(why),
    }
}

impl Scope for ServerScope {
    fn identity(&self) -> &Identity {
        &self.identity
    }

    fn capabilities(&self) -> &Capabilities {
        &self.capabilities
    }

    fn apply(&mut self, want: &Setup) -> Result<Setup> {
        if want.channels.len() != self.capabilities.channels {
            return Err(Error::Unsupported(format!("the server has no {} channels", want.channels.len())));
        }
        send(&mut self.client, &format!("{} {}", command::SETUP, setup_text(want)))?;
        if let Some(e) = self.client.again_if_lost(Client::errors).map_err(fault)?.first() {
            return Err(Error::Failed(format!("the OWNO Scope server: {e}")));
        }
        let got = self.read()?;
        self.setup = if same(&got, want) { want.clone() } else { got };
        Ok(self.setup.clone())
    }

    fn refresh(&mut self) -> Result<Option<Setup>> {
        if self.clock.since(self.read_at) < REREAD {
            return Ok(None);
        }
        let now = self.read()?;
        if same(&now, &self.setup) {
            return Ok(None);
        }
        self.setup = now.clone();
        Ok(Some(now))
    }

    fn start(&mut self, how: Acquisition) -> Result<()> {
        if how != Acquisition::Triggered {
            return Err(Error::Unsupported(format!("no {how:?} mode over the network")));
        }
        // What was captured before is not a capture of this run.
        self.newest()?;
        send(&mut self.client, command::RUN)?;
        self.running = true;
        Ok(())
    }

    fn poll(&mut self, wait: Duration) -> Result<Event> {
        if !self.running {
            self.clock.sleep(wait);
            return Ok(Event::Idle);
        }
        let start = self.clock.now();
        loop {
            if let Some(b) = self.newest()? {
                if self.setup.trigger.sweep == Sweep::Single {
                    self.running = false;
                }
                return Ok(Event::Capture(Capture {
                    frequency: vec![None; b.channels.len()],
                    channels: b.channels,
                    sample_rate: b.sample_rate,
                    trigger_at: b.trigger_at,
                    triggered: Some(b.triggered),
                }));
            }
            if self.clock.since(start) + ASK_EVERY > wait {
                return Ok(Event::Idle);
            }
            self.clock.sleep(ASK_EVERY);
        }
    }

    fn force_trigger(&mut self) -> Result<()> {
        if self.running && self.setup.trigger.sweep != Sweep::Auto {
            send(&mut self.client, command::FORCE)?;
        }
        Ok(())
    }

    fn cancel_force(&mut self) {}

    /// The scope there is left running: someone may be watching it.
    fn stop(&mut self) -> Result<()> {
        self.running = false;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scope::mock::default_setup;

    #[test]
    fn setups_of_every_trigger_go_through_the_text() {
        let condition = |kind| Condition { kind, slope: Slope::Falling, level: -0.12, holdoff: 1e-3 };
        let video = Video { standard: VideoStandard::Secam, sync: VideoSync::LineNumber, line: 300 };
        let ons = [
            TriggerOn::Channel { channel: 1, condition: condition(Kind::Edge) },
            TriggerOn::Channel {
                channel: 0,
                condition: condition(Kind::Slope { other_level: 0.5, width_is: WidthIs::Equal, width: 2e-6 }),
            },
            TriggerOn::Channel { channel: 0, condition: condition(Kind::Video(video)) },
            TriggerOn::External { slope: Slope::Rising, holdoff: 1e-7 },
            TriggerOn::Alternate(vec![
                condition(Kind::Edge),
                condition(Kind::Pulse { width_is: WidthIs::Shorter, width: 3e-8 }),
            ]),
        ];
        for on in ons {
            let mut s = default_setup();
            s.channels[1] = Channel {
                on: false,
                coupling: Coupling::Ground,
                volts_per_div: 0.005,
                offset: -0.4,
                probe: 1.0,
                bandwidth_limit: false,
            };
            s.trigger = Trigger { sweep: Sweep::Single, on };
            let text = setup_text(&s);
            assert!(!text.contains([' ', ';']), "{text}");
            let time_per_div = 5000.0 / (10.0 * s.sample_rate);
            assert_eq!(parse_setup(&text), Ok(Setup { time_per_div, ..s.clone() }), "{text}");
            assert!(same(&s, &parse_setup(&text).unwrap()));
        }
        for bad in ["", "ch,1,DC,0.5", "ch,1,DC,0,0/rate,1/at,0/peak,0/sweep,AUTO/ext,R,0", "rate,inf"] {
            assert!(parse_setup(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_capture_block_goes_through_and_a_short_one_is_refused() {
        let b = Block {
            number: 7,
            sample_rate: 2.5e6,
            trigger_at: 12.5,
            triggered: vec![false, true],
            channels: vec![
                None,
                Some(Samples { raw: vec![-400, 10, 13], volts_per_step: 0.00125, volts_at_zero: -1.0 }),
            ],
        };
        let bytes = b.bytes();
        assert_eq!(Block::parse(&bytes), Some(b));
        assert_eq!(Block::parse(&bytes[..bytes.len() - 1]), None);
    }

    #[test]
    fn blocks_of_four_channels_and_of_two_as_older_versions_wrote_them() {
        let samples = |n: i16| Some(Samples { raw: vec![n, -n], volts_per_step: 0.01, volts_at_zero: 0.5 });
        let four = Block {
            number: 9,
            sample_rate: 1e6,
            trigger_at: 3.0,
            triggered: vec![true, false, false, true],
            channels: vec![samples(1), None, samples(3), samples(4)],
        };
        assert_eq!(Block::parse(&four.bytes()), Some(four));
        // What 0.6.4 sent: two flags, two groups of three numbers.
        let mut old = b"7,1000000,2,1,0,2,0.01,0.5,0,0,0\n".to_vec();
        old.extend([1, 0, 255, 255]);
        let two = Block::parse(&old).expect("two channels");
        assert_eq!((two.triggered.clone(), two.channels.len()), (vec![true, false], 2));
        assert_eq!(two.channels[0].as_ref().unwrap().raw, vec![1, -1]);
        assert!(two.channels[1].is_none());
    }
}
