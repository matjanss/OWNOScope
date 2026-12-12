//! Oscilloscopes of other makes, reached by SCPI over the LAN. What every one of them
//! needs is here; the commands of each family are a `CommandSet` of their own
//! (`siglent_old`, `siglent_new`,
//! `rigol`, `hameg`). All of them are written from programming guides
//! and what owners' scopes answered (`tests/data/scopes/`), and tried only against the
//! fakes in their tests. Three owners' logs of the first version are there too (two
//! Siglents, a Rigol); what they showed is put right, and not tried since.
//!
//! How a capture goes: the scope is armed for a single shot, so that the channels are
//! of one trigger; in the Auto sweep it is forced when none comes; once it stopped,
//! each channel's samples are fetched, a screen's worth of them. Nothing is waited for
//! without end: a force that brings nothing is tried again, then the scope is armed
//! anew, and a capture that cannot be read is dropped a few times before it is an error.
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
use crate::scope::capabilities::{KindOffered, Rates, Triggering, one_two_five};
use crate::scope::setup::{Channel, Condition, Coupling, Kind, Slope, Sweep, Trigger, TriggerKind, TriggerOn};
use crate::scope::{Acquisition, Capabilities, Capture, Error, Event, Identity, Result, Scope, Setup};
use crate::scpi::{self, Scpi};
use crate::transport::{self, Address};

/// Samples fetched for a screen where the scope lets the program choose, and the
/// divisions across of the program's screen.
const RECORD: usize = 5000;
const DIVS: f64 = 10.0;
const TIMEOUT: Duration = Duration::from_secs(5);
/// How long a question is given that a firmware may not know.
const TRY: Duration = Duration::from_secs(1);
/// How long past three screens a forced capture is waited for (unless the make says
/// another), and how often it is forced before the scope is armed anew.
const FORCE_WAIT: f64 = 1.0;
const FORCES: u32 = 3;
/// Captures that may fail to arrive one after the other before it is an error.
const FAILURES: u32 = 3;
/// How many captures have to agree on which way the trigger delay counts.
const AGREE: i32 = 5;
/// In the Auto sweep, how long past two screens a trigger is waited for.
const AUTO_WAIT: f64 = 0.3;

/// The connection to one scope.
struct Io {
    scpi: Scpi<Box<dyn MessageLink>>,
    /// Lines for the program's log.
    say: Box<dyn FnMut(String) + Send>,
    maker: &'static str,
    clock: Arc<dyn Clock>,
}

/// A number as it is sent: no more digits than the scopes keep.
fn text(value: f64) -> String {
    let rounded: f64 = format!("{value:.4E}").parse().expect("a number");
    format!("{rounded:E}")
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
        scpi::quantity(answer)
            .or_else(|| scpi::number(answer))
            .ok_or_else(|| Error::Failed(format!("{}: \"{question}\" answered \"{answer}\"", self.maker)))
    }

    /// The probe factor channel `n` is set to on the scope; `before` is what it was.
    fn probe_factor(&mut self, n: usize, question: &str, before: f64) -> Result<f64> {
        let attn = self.number(question)?;
        if attn <= 0.0 {
            return Err(Error::Failed(format!("{}: \"{question}\" answered {attn}", self.maker)));
        }
        if attn != before && attn != 1.0 {
            // The program keeps its own, and takes the scope's out.
            (self.say)(format!("CH{n} has a probe factor of {attn} on the scope: set CH{n}'s Probe here to the same"));
        }
        Ok(attn)
    }

    /// Set the trigger level, `level` volts at the input of a channel with the scope's
    /// probe factor `attn`, and see that it was taken to within `within` volts. The
    /// makers do not say whether the factor is to be in the value sent: `scaled` is
    /// what is tried first, and what worked afterwards. The answer always has it.
    /// `command` is what comes before the value, `unit` after it.
    fn set_level(
        &mut self,
        (command, unit, question): (&str, &str, &str),
        (level, attn, within): (f64, f64, f64),
        scaled: &mut bool,
    ) -> Result<()> {
        let value = |scaled: bool| text(level * if scaled { attn } else { 1.0 });
        self.write(&format!("{command} {}{unit}", value(*scaled)))?;
        if attn == 1.0 || (self.number(question)? / attn - level).abs() <= within {
            return Ok(());
        }
        self.write(&format!("{command} {}{unit}", value(!*scaled)))?;
        if (self.number(question)? / attn - level).abs() <= within {
            *scaled = !*scaled;
            log::note(&format!(
                "the trigger level is sent {} the probe factor",
                if *scaled { "with" } else { "without" }
            ));
            return Ok(());
        }
        // Neither was: the first is as good.
        self.write(&format!("{command} {}{unit}", value(*scaled)))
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

/// Told apart here: a new capture whose running state was too short to be seen, and the
/// one before, given again because the scope was not armed.
#[derive(Default)]
struct Repeats {
    last: Vec<Vec<i16>>,
    refused: bool,
}

impl Repeats {
    /// An error if these are the samples of the capture before, where the scope was not
    /// seen `busy` with a new one. Once only: a flat line can well come twice.
    fn check(&mut self, busy: bool, channels: &[Option<crate::scope::Samples>]) -> Result<()> {
        let codes: Vec<Vec<i16>> = channels.iter().flatten().map(|s| s.raw.clone()).collect();
        if !busy && !self.refused && !codes.is_empty() && codes == self.last {
            self.refused = true;
            return Err(Error::Failed("the samples are those of the capture before: it was not armed".into()));
        }
        (self.refused, self.last) = (false, codes);
        Ok(())
    }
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
    /// Seconds past three screens after which it is forced again.
    fn force_wait(&self) -> f64 {
        FORCE_WAIT
    }
    fn stop(&mut self, io: &mut Io) -> Result<()>;
    /// The capture the stopped scope holds, set up as `setup`.
    fn fetch(&mut self, io: &mut Io, setup: &Setup) -> Result<Capture>;
    /// The captures show the trigger on the other side of the screen's centre: take the
    /// trigger delay to count the other way. False where that cannot be.
    fn turn_delay(&mut self) -> bool {
        false
    }
}

/// The families the program has a driver for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Family {
    /// Siglent's SDS1000X, X+, X-E, X-C, X-U and SDS2000X, X-E, by the old commands.
    SiglentOld,
    /// Siglent's SDS2000X Plus, HD and larger models, by the new ones.
    SiglentNew,
    /// Rigol's DS1000Z and MSO1000Z.
    Rigol,
    /// Hameg's (and Rohde & Schwarz's) HMO.
    Hameg,
}

impl Family {
    /// Siglent's by the programming guides: "SDS1000 Series, SDS2000X, SDS2000X-E"
    /// (EN02E) for the old commands and "SDS Series" (EN11G) for the new ones. Left out
    /// of the old ones are the SDS1000CML+, CNL+, DL+, A, CFL, E+ and F+, whose
    /// screen and waveforms differ, and the first SDS2000, of which only the guide speaks.
    fn of(identity: &Identity) -> Option<Family> {
        let maker = identity.maker.to_ascii_uppercase();
        let model = identity.model.to_ascii_uppercase().replace(' ', "");
        let siglent = maker.starts_with("SIGLENT");
        // What follows the series' letters and the number: "SDS1104" and "X-E".
        let kind = model.strip_prefix("SDS").map(|m| m.trim_start_matches(|c: char| c.is_ascii_digit()));
        let first = model.as_bytes().get(3).copied();
        if siglent && let (Some(kind), Some(first)) = (kind, first) {
            return match (first, kind) {
                (b'5'..=b'7', _) => Some(Family::SiglentNew),
                (_, kind) if kind.ends_with("HD") => Some(Family::SiglentNew),
                (b'2', "XPLUS" | "X+") => Some(Family::SiglentNew),
                (b'1', "X" | "X+" | "X-E" | "X-C" | "X-U") | (b'2', "X" | "X-E") => Some(Family::SiglentOld),
                _ => None,
            };
        }
        if maker.starts_with("RIGOL") && (model.starts_with("DS1") || model.starts_with("MSO1")) && model.contains('Z')
        {
            Some(Family::Rigol)
        } else if (maker.starts_with("HAMEG") || maker.starts_with("ROHDE")) && model.starts_with("HMO") {
            Some(Family::Hameg)
        } else {
            None
        }
    }

    /// Why this scope cannot be used although its family can.
    fn refuses(self, identity: &Identity) -> Option<String> {
        let plus = identity.model.starts_with("SDS2") && !identity.model.ends_with("HD");
        // Before that the SDS2000X Plus has not got the new commands (guide EN11G).
        let old = plus && version(&identity.firmware).is_some_and(|v| v < [1, 3, 5, 3]);
        (self == Family::SiglentNew && old).then(|| {
            format!(
                "the {} needs firmware 1.3.5R3 or later for this program; it has {}",
                identity.model, identity.firmware
            )
        })
    }

    fn maker(self) -> &'static str {
        match self {
            Family::SiglentOld | Family::SiglentNew => "Siglent",
            Family::Rigol => "Rigol",
            Family::Hameg => "Hameg",
        }
    }

    fn commands(self, model: &str) -> Box<dyn CommandSet> {
        match self {
            Family::SiglentOld => Box::new(siglent_old::SiglentOld::default()),
            Family::SiglentNew => {
                // Converters of more than 8 bits: the HDs, "SDS6104 H12 Pro" and the like.
                Box::new(siglent_new::SiglentNew::new(model.ends_with("HD") || model.contains(" H1")))
            }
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
            // Its error queue is not read: after a value out of range the DS1104Z never
            // answered `SYST:ERR?` (4 times of 4, and 0 of 9 without one), and a question
            // without an answer can leave its LAN port dead. The settings are read back.
            Family::Rigol => {
                scpi::Quirks { error_queue: false, pause: Duration::from_millis(5), ..scpi::Quirks::default() }
            }
            Family::SiglentNew | Family::Hameg => {
                scpi::Quirks { pause: Duration::from_millis(5), ..scpi::Quirks::default() }
            }
        }
    }
}

/// The version at the end of a Siglent's firmware: 1.6.2R5 of "5.4.0.1.6.2R5".
fn version(firmware: &str) -> Option<[u32; 4]> {
    let numbers: Vec<u32> = firmware.split(['.', 'R']).map(|n| n.parse().ok()).collect::<Option<_>>()?;
    let last = numbers.len().checked_sub(4)?;
    firmware.contains('R').then(|| numbers[last..].try_into().expect("four"))
}

/// What differs between these scopes, for `Capabilities`.
struct Lists {
    /// Volts per division, from and to.
    volts: (f64, f64),
    /// How far the offset reaches, in volts: for ranges below so many volts per
    /// division, and for the rest.
    offset: &'static [(f64, f64)],
    /// Seconds per division, from and to.
    times: (f64, f64),
    /// The highest sample rate.
    rate: f64,
    /// Samples fetched, and those of them on the program's ten divisions.
    record: usize,
    on_screen: usize,
    /// How far the trigger level reaches, in divisions.
    level: f64,
}

/// How many inputs a model has: the last digit of the number in its name says (SDS1104X-E,
/// DS1054Z and HMO3054 have four, SDS1202X-E, DS1102Z and HMO1002 two). Two where it does
/// not say.
fn channels_of(model: &str) -> usize {
    let number: String = model.chars().skip_while(|c| !c.is_ascii_digit()).take_while(char::is_ascii_digit).collect();
    match number.chars().last() {
        Some('4') if number.len() >= 3 => 4,
        _ => 2,
    }
}

/// What these scopes have in common, as far as the program asks for it.
fn base_capabilities(has: Lists) -> Capabilities {
    let volts_per_div = one_two_five(has.volts.0, has.volts.1);
    let offset = |v: f64| has.offset.iter().find(|&&(below, _)| v < below * 0.999).map_or(0.0, |&(_, limit)| limit);
    let time_per_div = one_two_five(has.times.0, has.times.1);
    let mut rates: Vec<f64> =
        time_per_div.iter().rev().map(|t| (has.on_screen as f64 / (DIVS * t)).min(has.rate)).collect();
    rates.dedup();
    Capabilities {
        channels: 2,
        offset_limit: volts_per_div.iter().map(|&v| offset(v)).collect(),
        volts_per_div,
        couplings: vec![Coupling::DC, Coupling::AC, Coupling::Ground],
        time_per_div,
        sample_rates: Rates::List(rates),
        record: has.record,
        on_screen: has.on_screen,
        bits: 8,
        trigger: Triggering {
            kinds: vec![KindOffered { kind: TriggerKind::Edge, trusted: true }],
            video_channels: vec![],
            external: false,
            alternate: false,
            holdoff: 100e-9..=1.5,
            width: 10e-9..=1.0,
            level_divisions: has.level,
        },
        peak_detect: false,
        roll: None,
        streaming: None,
        counter: false,
        calibration: false,
        firmware: false,
        multi_port: false,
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
    /// The user asked for a capture whether triggered or not.
    force: bool,
    /// When that capture was last forced, and how often.
    forced: Option<Instant>,
    forces: u32,
    /// Captures that failed since the last good one.
    failures: u32,
    /// Captures that showed the trigger where it was taken to be, or, below 0, only as
    /// far on the other side of the centre; `None` once `AGREE` have agreed.
    delay_seen: Option<i32>,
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
        if let Some(why) = family.refuses(&identity) {
            return Err(Error::Failed(why));
        }
        scpi.quirks = family.quirks(&identity.model);
        log::note(&format!(
            "{} {} firmware {}: the {} commands",
            identity.maker,
            identity.model,
            identity.firmware,
            family.maker()
        ));
        let mut io = Io { scpi, say, maker: family.maker(), clock: clock.clone() };
        let mut set = family.commands(&identity.model);
        set.greet(&mut io)?;
        let mut capabilities = set.capabilities();
        capabilities.channels = channels_of(&identity.model);
        Ok(ScpiScope {
            io,
            set,
            identity,
            capabilities,
            clock,
            setup: None,
            running: false,
            armed: None,
            force: false,
            forced: None,
            forces: 0,
            failures: 0,
            delay_seen: Some(0),
        })
    }

    fn set_and_read(&mut self, want: &Setup, trigger: usize) -> Result<Read> {
        self.set.set(&mut self.io, want)?;
        self.set.read(&mut self.io, trigger)
    }

    /// Arm anew at the next poll.
    fn disarm(&mut self) {
        (self.armed, self.forced, self.forces) = (None, None, 0);
    }

    /// Wait for the armed capture until `wait` has passed, forcing it where the sweep or
    /// the user wants that, and fetch it.
    fn capture(&mut self, wait: Duration) -> Result<Option<Capture>> {
        let setup = self.setup.clone().ok_or_else(|| Error::Failed("not set up".into()))?;
        let tdiv = setup.time_per_div;
        // The widest screen of these scopes is 14 divisions.
        let screens = 2.0 * 14.0 * tdiv;
        let start = self.clock.now();
        let armed = match self.armed {
            Some(at) => at,
            None => {
                self.set.arm(&mut self.io)?;
                *self.armed.insert(self.clock.now())
            }
        };
        loop {
            let since = self.clock.since(armed).as_secs_f64();
            let force = match self.forced {
                // As it was asked for and brought nothing: again, but not at every poll.
                // One scope was sent 4,000 in eight minutes, and never triggered.
                Some(at) => self.clock.since(at).as_secs_f64() > self.set.force_wait() + 1.5 * screens,
                None => setup.trigger.sweep == Sweep::Auto && since > AUTO_WAIT + screens,
            };
            if std::mem::take(&mut self.force) || force {
                if self.forces == FORCES {
                    log::note("forcing a capture brought none: arming again");
                    self.disarm();
                    return Ok(None);
                }
                self.forces += 1;
                self.set.force(&mut self.io)?;
                self.forced = Some(self.clock.now());
            }
            if self.set.done(&mut self.io, since, tdiv)? {
                let capture = self.set.fetch(&mut self.io, &setup)?;
                if self.forced.is_none() {
                    self.see_delay(&capture, &setup)?;
                }
                self.disarm();
                return Ok(Some(capture));
            }
            if self.clock.since(start) >= wait {
                return Ok(None);
            }
            // Not so often that the scope does nothing but answer.
            self.clock.sleep(Duration::from_millis(30));
        }
    }

    /// Siglent's guides and other programs disagree on which way the trigger delay
    /// counts. A triggered capture shows it: its edge is where the trigger was taken to
    /// be, or only as far on the other side of the screen's centre.
    fn see_delay(&mut self, capture: &Capture, setup: &Setup) -> Result<()> {
        let Some(seen) = self.delay_seen else { return Ok(()) };
        let TriggerOn::Channel { channel, condition } = setup.trigger.on else { return Ok(()) };
        let Some(samples) = &capture.channels[channel] else { return Ok(()) };
        let mirrored = samples.len() as f64 - capture.trigger_at;
        if (mirrored - capture.trigger_at).abs() < 20.0 {
            return Ok(());
        }
        let seen = match (edge_at(samples, capture.trigger_at, &condition), edge_at(samples, mirrored, &condition)) {
            (true, false) => seen.max(0) + 1,
            (false, true) => seen.min(0) - 1,
            _ => seen,
        };
        self.delay_seen = (seen.abs() < AGREE).then_some(seen);
        if self.delay_seen.is_none() {
            log::note(&format!(
                "{AGREE} captures show the trigger delay {}",
                if seen > 0 { "as taken" } else { "turned" }
            ));
            if seen < 0 && self.set.turn_delay() {
                self.set.set(&mut self.io, setup)?;
            }
        }
        Ok(())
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

/// The setup with its offsets and its trigger level brought to what the scope has: what
/// one does with a value out of range differs, and a Rigol can stop answering. The level
/// stays a converter's step inside, as at the very end it can be rounded to outside.
fn within_reach(want: &Setup, has: &Capabilities) -> Setup {
    let mut want = want.clone();
    for ch in &mut want.channels {
        let range = has.volts_per_div.iter().position(|&v| v >= ch.volts_per_div * 0.99);
        if let Some(&limit) = range.and_then(|i| has.offset_limit.get(i)) {
            ch.offset = ch.offset.clamp(-limit, limit);
        }
    }
    if let TriggerOn::Channel { channel, condition } = &mut want.trigger.on {
        let ch = &want.channels[*channel];
        let reach = (has.trigger.level_divisions - 0.03) * ch.volts_per_div;
        condition.level = condition.level.clamp(ch.offset - reach, ch.offset + reach);
    }
    want
}

/// Whether the samples cross the level at `at` the way the trigger waits for, with a few
/// samples on either side clearly below and above it.
fn edge_at(samples: &crate::scope::Samples, at: f64, condition: &Condition) -> bool {
    let at = at.round();
    if at < 6.0 || at + 6.0 >= samples.len() as f64 {
        return false;
    }
    let sign = if condition.slope == Slope::Rising { 1.0 } else { -1.0 };
    let above = |i: usize| sign * (samples.volts(i) - condition.level) > 0.0;
    let at = at as usize;
    (at - 6..at - 2).all(|i| !above(i)) && (at + 3..at + 7).all(above)
}

/// What the scope took, with a value as good as the one wanted given as wanted, so that
/// rounding in its text does not move the settings.
fn snap(read: Read, want: &Setup) -> Setup {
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
    let time_per_div = near(read.tdiv, want.time_per_div, want.time_per_div * 0.01);
    // The rate follows from the timebase; each capture says its own.
    let sample_rate = want.sample_rate * want.time_per_div / time_per_div;
    let trigger_at = near(0.5 - read.delay / (DIVS * read.tdiv), want.trigger_at, 0.002);
    let level = near(read.level, condition.level, channels[channel].volts_per_div / 25.0);
    let condition = Condition { level, slope: read.slope, ..condition };
    Setup {
        channels,
        time_per_div,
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
        let send = within_reach(want, &self.capabilities);
        let read = match self.set_and_read(&send, channel) {
            // The whole setting again: what the silent question left undone is not known.
            Err(Error::Timeout(why)) => {
                log::note(&format!("setting it up: {why}; once more"));
                self.set_and_read(&send, channel)?
            }
            other => other?,
        };
        let took = snap(read, want);
        self.setup = Some(took.clone());
        // What was armed is of the old setting.
        self.disarm();
        if !self.running {
            // The settings are taken by a running scope.
            self.set.stop(&mut self.io)?;
        }
        Ok(took)
    }

    fn start(&mut self, how: Acquisition) -> Result<()> {
        if how != Acquisition::Triggered {
            return Err(Error::Unsupported(format!("this driver has no {how:?} mode")));
        }
        self.disarm();
        (self.running, self.force, self.failures) = (true, false, 0);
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
                self.failures = 0;
                if self.setup.as_ref().is_some_and(|s| s.trigger.sweep == Sweep::Single) {
                    self.running = false;
                }
                Ok(Event::Capture(capture))
            }
            // An empty waveform, an answer cut off or late: try with a new capture.
            Err(Error::Timeout(why) | Error::Failed(why)) if self.failures < FAILURES => {
                self.failures += 1;
                log::note(&format!("no capture: {why}; arming again"));
                self.disarm();
                self.clock.sleep(Duration::from_millis(100));
                Ok(Event::Idle)
            }
            Err(e) => Err(e),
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
        self.disarm();
        (self.running, self.force) = (false, false);
        self.set.stop(&mut self.io)
    }
}

#[cfg(test)]
mod channel_tests {
    use super::channels_of;

    #[test]
    fn the_model_number_says_how_many_inputs() {
        for (model, n) in [
            ("SDS1104X-E", 4),
            ("SDS1202X-E", 2),
            ("SDS2504X Plus", 4),
            ("SDS804X HD", 4),
            ("SDS802X HD", 2),
            ("DS1104Z", 4),
            ("DS1054Z", 4),
            ("DS1102Z-E", 2),
            ("HMO3054", 4),
            ("HMO1002", 2),
            ("Mock scope", 2),
            ("", 2),
        ] {
            assert_eq!(channels_of(model), n, "{model}");
        }
    }
}
