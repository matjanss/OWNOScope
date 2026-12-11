//! Oscilloscopes of other makes, reached by SCPI over the LAN. What every one of them
//! needs is here; the commands of each family are a `CommandSet` of their own
//! (`siglent_old`, `siglent_new`,
//! `rigol`, `hameg`). All of them are written from programming guides
//! and what owners' scopes answered (`tests/data/scopes/`), and tried only against the
//! fakes in their tests: no waveform of a real one has been seen.
//!
//! How a capture goes: the scope is armed for a single shot, so that the channels are
//! of one trigger; in the Auto sweep it is forced when none comes; once it stopped,
//! each channel's samples are fetched, a screen's worth of them.
//!
//! What this does not do yet, for any make: more than CH1 and CH2, triggers but the
//! edge, holdoff (the scope's own stays), peak detect, and changes made on the scope
//! itself (they are overwritten by the next change in the program).

#[cfg(test)]
mod fake;
mod hameg;
mod rigol;
mod siglent_new;
mod siglent_old;

use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::clock::Clock;
use crate::driver::{Candidate, Driver, Env, Opening, Port, Scan};
use crate::link::{Fault, MessageLink, log};
use crate::scope::capabilities::{KindOffered, Rates, Triggering};
use crate::scope::setup::{Channel, Condition, Coupling, Kind, Slope, Sweep, Trigger, TriggerKind, TriggerOn};
use crate::scope::{Acquisition, Capabilities, Capture, Error, Event, Identity, Result, Scope, Setup};
use crate::scpi::{self, Scpi};
use crate::transport::{self, Address};

/// Samples the program takes a screen to hold, and its divisions across: what a
/// `Setup`'s sample rate means as a timebase.
const RECORD: usize = 5000;
const DIVS: f64 = 10.0;
/// The fastest rate the program asks for.
const MAX_RATE: f64 = 100e6;
const TIMEOUT: Duration = Duration::from_secs(5);
/// How long a question is given that a firmware may not know.
const TRY: Duration = Duration::from_secs(1);
/// In the Auto sweep, how long past two screens a trigger is waited for.
const AUTO_WAIT: f64 = 0.3;

/// The connection to one scope.
struct Io {
    scpi: Scpi<Box<dyn MessageLink>>,
    /// Lines for the program's log.
    say: Box<dyn FnMut(String) + Send>,
    maker: &'static str,
}

impl Io {
    fn write(&mut self, command: &str) -> Result<()> {
        self.scpi.write(command).map_err(fault)
    }

    /// Ask. A Siglent ends a waveform with two line feeds, which a raw socket takes for
    /// an empty answer to the next question: that one is passed over.
    fn ask_bytes(&mut self, question: &str) -> Result<Vec<u8>> {
        let mut answer = self.scpi.query_bytes(question).map_err(fault)?;
        if answer.iter().all(u8::is_ascii_whitespace) {
            answer = self.scpi.link().receive(TIMEOUT).map_err(fault)?;
        }
        Ok(answer)
    }

    fn ask(&mut self, question: &str) -> Result<String> {
        Ok(String::from_utf8_lossy(&self.ask_bytes(question)?).trim().to_string())
    }

    /// Ask what this firmware may not know: `None` where no answer comes.
    fn try_ask(&mut self, question: &str) -> Option<String> {
        let usual = std::mem::replace(&mut self.scpi.timeout, TRY);
        let answer = self.ask(question);
        self.scpi.timeout = usual;
        answer.ok()
    }

    fn number(&mut self, question: &str) -> Result<f64> {
        let answer = self.ask(question)?;
        self.read_number(question, &answer)
    }

    fn read_number(&self, question: &str, answer: &str) -> Result<f64> {
        scpi::number(answer)
            .ok_or_else(|| Error::Failed(format!("{}: \"{question}\" answered \"{answer}\"", self.maker)))
    }

    /// The bytes of the block a question is answered with.
    fn block(&mut self, question: &str) -> Result<Vec<u8>> {
        let answer = self.ask_bytes(question)?;
        let data = scpi::block(&answer).map_err(fault)?;
        if data.is_empty() {
            return Err(Error::Failed(format!("{}: \"{question}\" gave no samples", self.maker)));
        }
        Ok(data.to_vec())
    }

    /// Wait for the settings to be taken, and say what the scope did not like. They are
    /// not fatal: the settings are read back afterwards.
    fn settle(&mut self) -> Result<()> {
        self.scpi.wait(TIMEOUT).map_err(fault)?;
        for e in self.scpi.errors().map_err(fault)? {
            (self.say)(format!("{} did not take a command: {e}", self.maker));
        }
        Ok(())
    }
}

/// What the scope says it is set to, in volts at its inputs (no probe factor).
struct Read {
    channels: Vec<Channel>,
    /// Seconds to a division.
    tdiv: f64,
    /// Seconds from the trigger to the centre of the screen.
    delay: f64,
    level: f64,
    slope: Slope,
}

/// The commands of one family of scopes.
trait CommandSet: Send {
    fn capabilities(&self) -> Capabilities;
    /// What to say first, once the instrument is known.
    fn greet(&mut self, io: &mut Io) -> Result<()>;
    /// Send the whole setting.
    fn set(&mut self, io: &mut Io, want: &Setup) -> Result<()>;
    /// Read it back; `trigger` is the channel the trigger is on.
    fn read(&mut self, io: &mut Io, trigger: usize) -> Result<Read>;
    fn arm(&mut self, io: &mut Io) -> Result<()>;
    /// Whether the armed capture has been taken; `since` the time it was armed, `tdiv`
    /// the timebase.
    fn done(&mut self, io: &mut Io, since: f64, tdiv: f64) -> Result<bool>;
    fn force(&mut self, io: &mut Io) -> Result<()>;
    fn stop(&mut self, io: &mut Io) -> Result<()>;
    /// The capture the stopped scope holds, set up as `setup`.
    fn fetch(&mut self, io: &mut Io, setup: &Setup) -> Result<Capture>;
}

/// The families the program has a driver for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Family {
    /// Siglent's SDS1000X-E and SDS2000X, by the old commands.
    SiglentOld,
    /// Siglent's SDS2000X Plus, HD and larger models, by the new ones.
    SiglentNew,
    /// Rigol's DS1000Z and MSO1000Z.
    Rigol,
    /// Hameg's (and Rohde & Schwarz's) HMO.
    Hameg,
}

impl Family {
    fn of(identity: &Identity) -> Option<Family> {
        let maker = identity.maker.to_ascii_uppercase();
        let model = identity.model.as_str();
        let siglent = maker.starts_with("SIGLENT") && model.starts_with("SDS");
        let newer = model.ends_with("HD")
            || model.ends_with(" Plus")
            || ["SDS5", "SDS6", "SDS7"].iter().any(|m| model.starts_with(m));
        if siglent && newer {
            Some(Family::SiglentNew)
        } else if siglent
            && ((model.starts_with("SDS1") && model.ends_with("X-E"))
                // The SDS2104X and its like: no report, on libsigrok's word.
                || (model.starts_with("SDS2") && model.ends_with('X')))
        {
            Some(Family::SiglentOld)
        } else if maker.starts_with("RIGOL")
            && (model.starts_with("DS1") || model.starts_with("MSO1"))
            && model.contains('Z')
        {
            Some(Family::Rigol)
        } else if (maker.starts_with("HAMEG") || maker.starts_with("ROHDE")) && model.starts_with("HMO") {
            Some(Family::Hameg)
        } else {
            None
        }
    }

    fn maker(self) -> &'static str {
        match self {
            Family::SiglentOld | Family::SiglentNew => "Siglent",
            Family::Rigol => "Rigol",
            Family::Hameg => "Hameg",
        }
    }

    fn commands(self) -> Box<dyn CommandSet> {
        match self {
            Family::SiglentOld => Box::new(siglent_old::SiglentOld::default()),
            Family::SiglentNew => Box::new(siglent_new::SiglentNew::default()),
            Family::Rigol => Box::new(rigol::Rigol::default()),
            Family::Hameg => Box::new(hameg::Hameg::default()),
        }
    }

    fn quirks(self, model: &str) -> scpi::Quirks {
        match self {
            // The old Siglents lose commands sent sooner (scopehal spaces them so), and
            // have neither `*OPC?` as we want it nor an error queue.
            Family::SiglentOld => scpi::Quirks { opc: false, error_queue: false, pause: Duration::from_millis(50) },
            // So are the newer ones but the HD models.
            Family::SiglentNew if !model.ends_with("HD") => {
                scpi::Quirks { pause: Duration::from_millis(50), ..scpi::Quirks::default() }
            }
            _ => scpi::Quirks { pause: Duration::from_millis(5), ..scpi::Quirks::default() },
        }
    }
}

/// What these scopes have in common, as far as the program asks for it. `offset_limit`
/// is given for the ranges below `split` volts per division and from it up;
/// `level_divisions` is how far the trigger level reaches.
fn base_capabilities(split: f64, offset_limit: [f64; 2], level_divisions: f64, record: usize) -> Capabilities {
    let volts_per_div = vec![0.005, 0.01, 0.02, 0.05, 0.1, 0.2, 0.5, 1.0, 2.0, 5.0];
    let offset_limit = volts_per_div.iter().map(|&v| offset_limit[usize::from(v >= split)]).collect();
    // What 5,000 samples over 10 divisions come to, 100 s/div to 5 µs/div.
    let mut rates = Vec::new();
    for decade in 0..8 {
        for m in [5.0, 10.0, 25.0, 50.0] {
            let r: f64 = m * 10f64.powi(decade);
            if (5.0..=MAX_RATE).contains(&r) && rates.last() != Some(&r) {
                rates.push(r);
            }
        }
    }
    Capabilities {
        channels: 2,
        volts_per_div,
        offset_limit,
        couplings: vec![Coupling::DC, Coupling::AC, Coupling::Ground],
        sample_rates: Rates::List(rates),
        record,
        bits: 8,
        trigger: Triggering {
            kinds: vec![KindOffered { kind: TriggerKind::Edge, trusted: true }],
            video_channels: vec![],
            external: false,
            alternate: false,
            holdoff: 100e-9..=1.5,
            width: 10e-9..=1.0,
            level_divisions,
        },
        peak_detect: false,
        roll: None,
        streaming: None,
        counter: false,
    }
}

pub struct ScpiScopeDriver;

impl Driver for ScpiScopeDriver {
    fn name(&self) -> &'static str {
        "scpi-scope"
    }

    fn scan(&self, found: &Scan) -> Vec<Candidate> {
        let ours = found.scpi.iter().filter_map(|f| Some((f, Family::of(&f.identity)?)));
        ours.map(|(f, family)| {
            let connection = f.address.connection();
            Candidate {
                driver: self.name(),
                label: format!("{} {} {}", family.maker(), f.identity.model, f.identity.serial),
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
        let link = address.open(env.clock.clone()).map_err(Error::Gone)?;
        (env.log)(format!("experimental driver: untried on a real scope, over {}", link.describe()));
        let scope = ScpiScope::open(link, env.clock.clone(), env.log)?;
        Ok(Opening::Ready(Box::new(scope)))
    }
}

struct ScpiScope {
    io: Io,
    set: Box<dyn CommandSet>,
    identity: Identity,
    capabilities: Capabilities,
    clock: Arc<dyn Clock>,
    /// The last setup applied, as the scope took it.
    setup: Option<Setup>,
    running: bool,
    /// When the scope was armed for the capture awaited.
    armed: Option<Instant>,
    force: bool,
}

impl ScpiScope {
    fn open(
        link: Box<dyn MessageLink>,
        clock: Arc<dyn Clock>,
        say: Box<dyn FnMut(String) + Send>,
    ) -> Result<ScpiScope> {
        let mut scpi = Scpi::new(link, clock.clone());
        scpi.timeout = TIMEOUT;
        let identity = scpi.identify().map_err(fault)?;
        let Some(family) = Family::of(&identity) else {
            return Err(Error::Failed(format!(
                "{} is a {} {}, which this program has no driver for",
                scpi.describe(),
                identity.maker,
                identity.model
            )));
        };
        scpi.quirks = family.quirks(&identity.model);
        log::note(&format!(
            "{} {} firmware {}: the {} commands",
            identity.maker,
            identity.model,
            identity.firmware,
            family.maker()
        ));
        let mut io = Io { scpi, say, maker: family.maker() };
        let mut set = family.commands();
        set.greet(&mut io)?;
        let capabilities = set.capabilities();
        Ok(ScpiScope { io, set, identity, capabilities, clock, setup: None, running: false, armed: None, force: false })
    }

    fn check(&self, want: &Setup) -> Result<()> {
        let missing =
            |what: &str| Err(Error::Unsupported(format!("the program's driver for this scope has no {what}")));
        if want.channels.len() != 2 {
            return missing("such a number of channels");
        }
        if want.peak_detect {
            return missing("peak detect (set the acquisition to Sample)");
        }
        match &want.trigger.on {
            TriggerOn::Channel { channel, condition } if *channel < 2 && condition.kind == Kind::Edge => Ok(()),
            _ => missing("trigger but the edge of CH1 or CH2"),
        }
    }
}

fn tdiv_of(sample_rate: f64) -> f64 {
    RECORD as f64 / (DIVS * sample_rate)
}

/// What the scope took, with a value as good as the one wanted given as wanted, so that
/// rounding in its text does not move the settings.
fn snap(read: Read, want: &Setup, rates: &Rates) -> Setup {
    let near = |got: f64, want: f64, within: f64| if (got - want).abs() <= within { want } else { got };
    let TriggerOn::Channel { channel, condition } = want.trigger.on else { unreachable!("checked") };
    let channels: Vec<Channel> = read
        .channels
        .iter()
        .zip(&want.channels)
        .map(|(r, w)| {
            let volts_per_div = near(r.volts_per_div, w.volts_per_div, w.volts_per_div * 0.005);
            // Within half a converter step of 25 to a division.
            let offset = near(r.offset, w.offset, volts_per_div / 50.0);
            Channel { volts_per_div, offset, ..*r }
        })
        .collect();
    let wanted_tdiv = tdiv_of(want.sample_rate);
    let sample_rate = match (read.tdiv / wanted_tdiv - 1.0).abs() < 0.01 {
        true => want.sample_rate,
        false => rates.nearest(RECORD as f64 / (DIVS * read.tdiv)),
    };
    let trigger_at = near(0.5 - read.delay / (DIVS * read.tdiv), want.trigger_at, 0.002);
    let level = near(read.level, condition.level, channels[channel].volts_per_div / 25.0);
    let condition = Condition { level, slope: read.slope, ..condition };
    Setup {
        channels,
        sample_rate,
        trigger_at,
        peak_detect: false,
        trigger: Trigger { sweep: want.trigger.sweep, on: TriggerOn::Channel { channel, condition } },
    }
}

fn fault(f: Fault) -> Error {
    match f {
        Fault::Timeout => Error::Timeout("the scope did not answer in time".into()),
        Fault::Lost(why) => Error::Gone(why),
        Fault::Failed(why) => Error::Failed(why),
    }
}

impl Scope for ScpiScope {
    fn untried(&self) -> bool {
        true
    }

    fn identity(&self) -> &Identity {
        &self.identity
    }

    fn capabilities(&self) -> &Capabilities {
        &self.capabilities
    }

    fn apply(&mut self, want: &Setup) -> Result<Setup> {
        self.check(want)?;
        let TriggerOn::Channel { channel, .. } = want.trigger.on else { unreachable!("checked") };
        log::settings_changed();
        self.set.set(&mut self.io, want)?;
        let read = self.set.read(&mut self.io, channel)?;
        let took = snap(read, want, &self.capabilities.sample_rates);
        self.setup = Some(took.clone());
        // What was armed is of the old setting.
        self.armed = None;
        Ok(took)
    }

    fn start(&mut self, how: Acquisition) -> Result<()> {
        if how != Acquisition::Triggered {
            return Err(Error::Unsupported(format!("this driver has no {how:?} mode")));
        }
        (self.running, self.armed, self.force) = (true, None, false);
        Ok(())
    }

    fn poll(&mut self, wait: Duration) -> Result<Event> {
        if !self.running {
            self.clock.sleep(wait);
            return Ok(Event::Idle);
        }
        let setup = self.setup.as_ref().ok_or_else(|| Error::Failed("not set up".into()))?;
        let sweep = setup.trigger.sweep;
        let tdiv = tdiv_of(setup.sample_rate);
        // The widest screen of these scopes is 14 divisions.
        let auto_after = AUTO_WAIT + 2.0 * 14.0 * tdiv;
        let start = self.clock.now();
        let armed = match self.armed {
            Some(at) => at,
            None => {
                self.set.arm(&mut self.io)?;
                let at = self.clock.now();
                self.armed = Some(at);
                at
            }
        };
        loop {
            if std::mem::take(&mut self.force)
                || (sweep == Sweep::Auto && self.clock.since(armed).as_secs_f64() > auto_after)
            {
                self.set.force(&mut self.io)?;
            }
            if self.set.done(&mut self.io, self.clock.since(armed).as_secs_f64(), tdiv)? {
                self.armed = None;
                let setup = self.setup.as_ref().expect("set up above");
                let capture = self.set.fetch(&mut self.io, setup)?;
                if sweep == Sweep::Single {
                    self.running = false;
                }
                return Ok(Event::Capture(capture));
            }
            if self.clock.since(start) >= wait {
                return Ok(Event::Idle);
            }
            // Not so often that the scope does nothing but answer.
            self.clock.sleep(Duration::from_millis(30));
        }
    }

    fn force_trigger(&mut self) -> Result<()> {
        self.force = true;
        Ok(())
    }

    fn cancel_force(&mut self) {
        self.force = false;
    }

    fn stop(&mut self) -> Result<()> {
        (self.running, self.armed, self.force) = (false, None, false);
        self.set.stop(&mut self.io)
    }
}
