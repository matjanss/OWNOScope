//! Siglent SDS1000X-E scopes by their old SCPI commands (`TDIV`, `C1:VDIV`,
//! `C1:WF?`). An experiment: written from the answers two owners' SDS1104X-E gave
//! (`tests/data/scopes/`) and facts read in libsigrok and scopehal (no code taken),
//! and tried only against the fake in this file's tests. No sample from a real scope
//! has been seen.
//!
//! - Voltages: the scope's values include its own probe factor (`C1:ATTN?`), which is
//!   taken out, so that a `Setup` is in volts at the BNC as everywhere.
//! - A sample is a signed byte, 25 to a division: `volts = code / 25 × VDIV - OFST`.
//! - Each capture is one `ARM` (single shot), so that the channels are of one trigger;
//!   in the Auto sweep `FRTR` follows when none comes.
//! - The screen is 14 divisions wide, the program's 10: the middle 10 are fetched,
//!   thinned to about 5,000 points. `TRDL` is the time of the screen's centre after
//!   the trigger.
//!
//! Not there: holdoff (the scope's own stays), pulse and external triggers, peak
//! detect, CH3 and CH4, and timebases under 5 µs/div (the program's `Setup` carries a
//! sample rate, which stops at 100 MS/s).

use std::sync::Arc;
use std::time::Duration;

use crate::clock::Clock;
use crate::driver::{Candidate, Driver, Env, Opening, Port, Scan};
use crate::link::{Fault, MessageLink};
use crate::scope::capabilities::{KindOffered, Rates, Triggering};
use crate::scope::setup::{Channel, Condition, Coupling, Kind, Slope, Sweep, Trigger, TriggerKind, TriggerOn};
use crate::scope::{Acquisition, Capabilities, Capture, Error, Event, Identity, Result, Samples, Scope, Setup};
use crate::scpi::{self, Scpi};
use crate::transport::{self, Address};

const MAKER: &str = "Siglent Technologies";
/// Samples the program takes a screen to hold, and its divisions across.
const RECORD: usize = 5000;
const DIVS: f64 = 10.0;
/// Converter codes to a division.
const CODES_PER_DIV: f64 = 25.0;
/// The fastest rate the program asks for.
const MAX_RATE: f64 = 100e6;
/// The pause after each command (scopehal spaces them so on this model).
const PAUSE: Duration = Duration::from_millis(50);
const TIMEOUT: Duration = Duration::from_secs(5);
/// How often `INR?` is asked while a capture is awaited, besides `PAUSE`.
const ASK_EVERY: Duration = Duration::from_millis(10);
/// In the Auto sweep, how long past two screens a trigger is waited for.
const AUTO_WAIT: f64 = 0.3;

fn capabilities() -> Capabilities {
    let volts_per_div = vec![0.005, 0.01, 0.02, 0.05, 0.1, 0.2, 0.5, 1.0, 2.0, 5.0];
    let offset_limit = volts_per_div.iter().map(|&v| if v < 0.2 { 2.0 } else { 20.0 }).collect();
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
        record: RECORD,
        bits: 8,
        trigger: Triggering {
            kinds: vec![KindOffered { kind: TriggerKind::Edge, trusted: true }],
            video_channels: vec![],
            external: false,
            alternate: false,
            holdoff: 100e-9..=1.5,
            width: 10e-9..=1.0,
            level_divisions: 4.0,
        },
        peak_detect: false,
        roll: None,
        streaming: None,
        counter: false,
    }
}

pub struct SiglentSdsDriver;

impl Driver for SiglentSdsDriver {
    fn name(&self) -> &'static str {
        "siglent-sds"
    }

    fn scan(&self, found: &Scan) -> Vec<Candidate> {
        let ours = found.scpi.iter().filter(|f| ours(&f.identity));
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

    fn open(&self, candidate: Candidate, mut env: Env) -> Result<Opening> {
        let Port::Address(address) = &candidate.port else {
            return Err(Error::Failed(format!("{} has no address", candidate.connection)));
        };
        let address = Address::parse(address, transport::SCPI_PORT).map_err(Error::Failed)?;
        let link = address.open(env.clock.clone()).map_err(Error::Gone)?;
        let scope = SiglentScope::open(link, env.clock.clone())?;
        (env.log)(format!(
            "Siglent {} opened over {} (experimental driver)",
            scope.identity.model,
            scope.scpi.describe()
        ));
        Ok(Opening::Ready(Box::new(scope)))
    }
}

/// The models on the old command set that the reports and libsigrok speak for.
fn ours(identity: &Identity) -> bool {
    identity.maker == MAKER && identity.model.starts_with("SDS1") && identity.model.ends_with("X-E")
}

pub struct SiglentScope {
    scpi: Scpi<Box<dyn MessageLink>>,
    identity: Identity,
    capabilities: Capabilities,
    clock: Arc<dyn Clock>,
    /// The last setup applied, as the scope took it.
    setup: Option<Setup>,
    /// Each channel's probe factor as set on the scope.
    attn: [f64; 2],
    running: bool,
    /// When the pending `ARM` was sent.
    armed: Option<std::time::Instant>,
    force: bool,
}

impl SiglentScope {
    pub fn open(link: Box<dyn MessageLink>, clock: Arc<dyn Clock>) -> Result<SiglentScope> {
        let mut scpi = Scpi::new(link, clock.clone());
        scpi.timeout = TIMEOUT;
        scpi.quirks.pause = PAUSE;
        scpi.quirks.opc = false;
        let identity = scpi.identify().map_err(fault)?;
        if !ours(&identity) {
            return Err(Error::Failed(format!(
                "{} is a {} {}, not a Siglent SDS1000X-E",
                scpi.describe(),
                identity.maker,
                identity.model
            )));
        }
        let mut scope = SiglentScope {
            scpi,
            identity,
            capabilities: capabilities(),
            clock,
            setup: None,
            attn: [1.0; 2],
            running: false,
            armed: None,
            force: false,
        };
        scope.write("CHDR OFF")?;
        scope.write("ACQW SAMPLING")?;
        Ok(scope)
    }

    fn write(&mut self, command: &str) -> Result<()> {
        self.scpi.write(command).map_err(fault)
    }

    /// Ask. The scope ends a waveform with two line feeds, which a raw socket takes for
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

    fn number(&mut self, question: &str) -> Result<f64> {
        let answer = self.ask(question)?;
        scpi::number(&answer).ok_or_else(|| Error::Failed(format!("Siglent: \"{question}\" answered \"{answer}\"")))
    }

    fn check(&self, want: &Setup) -> Result<()> {
        let missing = |what: &str| Err(Error::Unsupported(format!("this driver has no {what}")));
        if want.channels.len() != 2 {
            return missing("such a number of channels");
        }
        if want.peak_detect {
            return missing("peak detect");
        }
        match &want.trigger.on {
            TriggerOn::Channel { channel, condition } if *channel < 2 && condition.kind == Kind::Edge => Ok(()),
            _ => missing("trigger but the edge of CH1 or CH2"),
        }
    }

    /// Read back what the scope made of `want`. A value as good as the one wanted is
    /// given as wanted, so that rounding in the text does not move the settings.
    fn read_back(&mut self, want: &Setup) -> Result<Setup> {
        let mut channels = Vec::new();
        for (c, w) in want.channels.iter().enumerate() {
            let n = c + 1;
            self.attn[c] = self.number(&format!("C{n}:ATTN?"))?;
            let attn = self.attn[c];
            let on = self.ask(&format!("C{n}:TRA?"))?.ends_with("ON");
            let coupling = match self.ask(&format!("C{n}:CPL?"))? {
                a if a.ends_with("GND") => Coupling::Ground,
                a if a.contains("A1M") || a.contains("A50") => Coupling::AC,
                _ => Coupling::DC,
            };
            let volts_per_div = as_wanted(w.volts_per_div, self.number(&format!("C{n}:VDIV?"))? / attn);
            // Within half a code.
            let offset = -self.number(&format!("C{n}:OFST?"))? / attn;
            let near = (offset - w.offset).abs() <= volts_per_div / CODES_PER_DIV / 2.0;
            let offset = if near { w.offset } else { offset };
            channels.push(Channel { on, coupling, volts_per_div, offset });
        }
        let tdiv = self.number("TDIV?")?;
        let wanted_tdiv = tdiv_of(want.sample_rate);
        let sample_rate = if (tdiv / wanted_tdiv - 1.0).abs() < 0.01 {
            want.sample_rate
        } else {
            self.capabilities.sample_rates.nearest(RECORD as f64 / (DIVS * tdiv))
        };
        let delay = self.number("TRDL?")?;
        let trigger_at = 0.5 - delay / (DIVS * tdiv);
        let trigger_at = if (trigger_at - want.trigger_at).abs() < 0.002 { want.trigger_at } else { trigger_at };
        let TriggerOn::Channel { channel, condition } = want.trigger.on else { unreachable!("checked") };
        let n = channel + 1;
        let level = self.number(&format!("C{n}:TRLV?"))? / self.attn[channel];
        let step = channels[channel].volts_per_div / CODES_PER_DIV;
        let level = if (level - condition.level).abs() <= step { condition.level } else { level };
        let slope = match self.ask(&format!("C{n}:TRSL?"))? {
            a if a.ends_with("NEG") => Slope::Falling,
            _ => Slope::Rising,
        };
        let condition = Condition { level, slope, ..condition };
        Ok(Setup {
            channels,
            sample_rate,
            trigger_at,
            peak_detect: false,
            trigger: Trigger { sweep: want.trigger.sweep, on: TriggerOn::Channel { channel, condition } },
        })
    }

    /// The capture the stopped scope holds.
    fn fetch(&mut self) -> Result<Capture> {
        let setup = self.setup.clone().ok_or_else(|| Error::Failed("not set up".into()))?;
        let rate = self.number("SARA?")?;
        let tdiv = self.number("TDIV?")?;
        let delay = self.number("TRDL?")?;
        let on = setup.channels.iter().position(|c| c.on);
        let (mut total, mut sparse, mut first, mut points) = (0.0, 1, 0, 0);
        if let Some(c) = on {
            total = self.number(&format!("SANU? C{}", c + 1))?;
            // The middle ten divisions.
            let window = (DIVS * tdiv * rate).min(total).round();
            first = ((total - window) / 2.0).round() as usize;
            sparse = ((window / RECORD as f64).round() as usize).max(1);
            points = (window as usize) / sparse;
            self.write(&format!("WFSU SP,{sparse},NP,{points},FP,{first}"))?;
        }
        let mut channels = Vec::new();
        for (c, ch) in setup.channels.iter().enumerate() {
            if !ch.on {
                channels.push(None);
                continue;
            }
            let answer = self.ask_bytes(&format!("C{}:WF? DAT2", c + 1))?;
            let data = scpi::block(&answer).map_err(fault)?;
            if data.is_empty() {
                return Err(Error::Failed(format!("Siglent: CH{} sent no samples", c + 1)));
            }
            // The offset as the scope has it, not the one it was close to.
            let ofst = self.number(&format!("C{}:OFST?", c + 1))?;
            let vdiv = self.number(&format!("C{}:VDIV?", c + 1))?;
            channels.push(Some(Samples {
                raw: data.iter().take(points).map(|&b| b as i8 as i16).collect(),
                volts_per_step: vdiv / CODES_PER_DIV / self.attn[c],
                volts_at_zero: -ofst / self.attn[c],
            }));
        }
        // Seconds from the trigger to the first sample fetched.
        let start = delay - total / rate / 2.0 + first as f64 / rate;
        let sample_rate = rate / sparse as f64;
        Ok(Capture {
            frequency: vec![None; channels.len()],
            channels,
            sample_rate,
            trigger_at: -start * sample_rate,
            triggered: None,
        })
    }
}

fn tdiv_of(sample_rate: f64) -> f64 {
    RECORD as f64 / (DIVS * sample_rate)
}

fn as_wanted(want: f64, got: f64) -> f64 {
    if (got - want).abs() <= want.abs() * 0.005 { want } else { got }
}

fn fault(f: Fault) -> Error {
    match f {
        Fault::Timeout => Error::Timeout("the Siglent scope did not answer in time".into()),
        Fault::Lost(why) => Error::Gone(why),
        Fault::Failed(why) => Error::Failed(why),
    }
}

impl Scope for SiglentScope {
    fn identity(&self) -> &Identity {
        &self.identity
    }

    fn capabilities(&self) -> &Capabilities {
        &self.capabilities
    }

    fn apply(&mut self, want: &Setup) -> Result<Setup> {
        self.check(want)?;
        for (c, ch) in want.channels.iter().enumerate() {
            let n = c + 1;
            let attn = self.number(&format!("C{n}:ATTN?"))?;
            self.write(&format!("C{n}:TRA {}", if ch.on { "ON" } else { "OFF" }))?;
            let coupling = match ch.coupling {
                Coupling::DC => "D1M",
                Coupling::AC => "A1M",
                Coupling::Ground => "GND",
            };
            self.write(&format!("C{n}:CPL {coupling}"))?;
            self.write(&format!("C{n}:VDIV {:E}V", ch.volts_per_div * attn))?;
            self.write(&format!("C{n}:OFST {:E}V", -ch.offset * attn))?;
        }
        let tdiv = tdiv_of(want.sample_rate);
        self.write(&format!("TDIV {tdiv:E}S"))?;
        self.write(&format!("TRDL {:E}S", (0.5 - want.trigger_at) * DIVS * tdiv))?;
        if let TriggerOn::Channel { channel, condition } = want.trigger.on {
            let n = channel + 1;
            let attn = self.number(&format!("C{n}:ATTN?"))?;
            self.write(&format!("TRSE EDGE,SR,C{n},HT,OFF"))?;
            self.write(&format!("C{n}:TRLV {:E}V", condition.level * attn))?;
            let slope = if condition.slope == Slope::Rising { "POS" } else { "NEG" };
            self.write(&format!("C{n}:TRSL {slope}"))?;
        }
        let took = self.read_back(want)?;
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
        let auto_after = AUTO_WAIT + 2.0 * 14.0 * tdiv_of(setup.sample_rate);
        let start = self.clock.now();
        let armed = match self.armed {
            Some(at) => at,
            None => {
                // Reading clears the register, so that its next 1 is this capture's.
                self.ask("INR?")?;
                self.write("ARM")?;
                let at = self.clock.now();
                self.armed = Some(at);
                at
            }
        };
        loop {
            if std::mem::take(&mut self.force)
                || (sweep == Sweep::Auto && self.clock.since(armed).as_secs_f64() > auto_after)
            {
                self.write("FRTR")?;
            }
            if self.number("INR?")? as u32 & 1 != 0 {
                self.armed = None;
                let capture = self.fetch()?;
                if sweep == Sweep::Single {
                    self.running = false;
                }
                return Ok(Event::Capture(capture));
            }
            if self.clock.since(start) >= wait {
                return Ok(Event::Idle);
            }
            self.clock.sleep(ASK_EVERY);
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
        self.write("STOP")
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{HashMap, VecDeque};
    use std::sync::Mutex;

    use super::*;
    use crate::clock::Stepping;

    /// A scope made from what the real one answered, which keeps what it is told and
    /// has a 1 V square of 1 kHz at CH1's BNC, rising at the trigger.
    struct Fake {
        values: HashMap<String, String>,
        answers: VecDeque<Vec<u8>>,
        sent: Arc<Mutex<Vec<String>>>,
    }

    impl Fake {
        fn new() -> Fake {
            let report = include_str!("../../../tests/data/scopes/siglent-sds1104x-e.txt");
            let mut values = HashMap::new();
            for line in report.lines() {
                if let Some((q, a)) = line.split_once("? -> ") {
                    // With CHDR OFF the header is gone.
                    let a = a.split_once(' ').map_or(a, |(_, v)| v);
                    values.insert(q.to_string(), a.to_string());
                }
            }
            // Not asked in the report.
            values.insert("C2:ATTN".into(), "10".into());
            Fake { values, answers: VecDeque::new(), sent: Arc::default() }
        }

        fn value(&self, key: &str) -> f64 {
            scpi::number(&self.values[key]).unwrap()
        }

        fn waveform(&self, channel: &str) -> Vec<u8> {
            let f: Vec<f64> = self.values["WFSU"].split(',').filter_map(|w| w.parse().ok()).collect();
            let (sparse, points, first) = (f[0] as usize, f[1] as usize, f[2] as usize);
            let (rate, tdiv, delay) = (self.rate(), self.value("TDIV"), self.value("TRDL"));
            let attn = self.value(&format!("{channel}:ATTN"));
            let (vdiv, ofst) = (self.value(&format!("{channel}:VDIV")), self.value(&format!("{channel}:OFST")));
            let total = (14.0 * tdiv * rate).round();
            let data: Vec<u8> = (0..points)
                .map(|i| {
                    let t = delay - total / rate / 2.0 + (first + i * sparse) as f64 / rate;
                    let bnc = if (t * 1000.0).rem_euclid(1.0) < 0.5 { 0.5 } else { -0.5 };
                    (((bnc * attn + ofst) / vdiv * 25.0).round() as i8) as u8
                })
                .collect();
            let mut out = b"DAT2,".to_vec();
            out.extend(scpi::make_block(&data));
            out
        }

        fn rate(&self) -> f64 {
            (14e6 / (14.0 * self.value("TDIV"))).min(1e9)
        }
    }

    impl MessageLink for Fake {
        fn send(&mut self, message: &[u8], _: Duration) -> std::result::Result<(), Fault> {
            let text = String::from_utf8_lossy(message).to_string();
            self.sent.lock().unwrap().push(text.clone());
            if text == "*IDN?" {
                self.answers.push_back(b"Siglent Technologies,SDS1104X-E,X,8.1.6.1.35R2".to_vec());
            } else if let Some(channel) = text.strip_suffix(":WF? DAT2") {
                self.answers.push_back(self.waveform(channel));
                // The second line feed.
                self.answers.push_back(vec![]);
            } else if text == "INR?" {
                self.answers.push_back(b"1".to_vec());
            } else if text == "SARA?" {
                self.answers.push_back(format!("{:E}", self.rate()).into_bytes());
            } else if text.starts_with("SANU? ") {
                let n = (14.0 * self.value("TDIV") * self.rate()).round();
                self.answers.push_back(format!("{n:E}pts").into_bytes());
            } else if let Some(q) = text.strip_suffix('?') {
                let a = self.values.get(q).unwrap_or_else(|| panic!("asked {q}"));
                self.answers.push_back(a.clone().into_bytes());
            } else if let Some((key, value)) = text.split_once(' ') {
                self.values.insert(key.to_string(), value.to_string());
            }
            Ok(())
        }

        fn receive(&mut self, _: Duration) -> std::result::Result<Vec<u8>, Fault> {
            self.answers.pop_front().ok_or(Fault::Timeout)
        }

        fn describe(&self) -> String {
            "fake".into()
        }
    }

    fn want() -> Setup {
        let ch = Channel { on: true, coupling: Coupling::DC, volts_per_div: 0.5, offset: 0.25 };
        let condition = Condition { kind: Kind::Edge, slope: Slope::Rising, level: 0.1, holdoff: 100e-9 };
        Setup {
            channels: vec![ch, Channel { on: false, offset: 0.0, ..ch }],
            sample_rate: 1e6, // 500 µs/div
            trigger_at: 0.2,
            peak_detect: false,
            trigger: Trigger { sweep: Sweep::Auto, on: TriggerOn::Channel { channel: 0, condition } },
        }
    }

    #[test]
    fn sets_and_captures_with_the_probe_factor_taken_out() {
        let fake = Fake::new();
        let sent = fake.sent.clone();
        let mut scope = SiglentScope::open(Box::new(fake), Stepping::new(0.0)).unwrap();
        // The recorded scope has ×10 set, which comes back as asked.
        assert_eq!(scope.apply(&want()).unwrap(), want());
        let said = sent.lock().unwrap().clone();
        assert!(said.contains(&"C1:VDIV 5E0V".to_string()), "{said:?}");
        assert!(said.contains(&"C1:OFST -2.5E0V".to_string()), "{said:?}");
        assert!(said.contains(&"TDIV 5E-4S".to_string()), "{said:?}");
        scope.start(Acquisition::Triggered).unwrap();
        let Event::Capture(c) = scope.poll(Duration::from_secs(1)).unwrap() else { panic!("no capture") };
        assert!(c.channels[1].is_none());
        let s = c.channels[0].as_ref().unwrap();
        assert_eq!(s.len(), 5000);
        assert!((c.sample_rate - 1e6).abs() < 1.0, "{}", c.sample_rate);
        assert!((c.trigger_at - 1000.0).abs() < 1.0, "{}", c.trigger_at);
        // The edge is where the trigger is said to be.
        let at = c.trigger_at.round() as usize;
        assert!((s.volts(at - 2) + 0.5).abs() < 0.03, "{}", s.volts(at - 2));
        assert!((s.volts(at + 2) - 0.5).abs() < 0.03, "{}", s.volts(at + 2));
    }

    #[test]
    fn claims_only_the_x_e() {
        let id = |model: &str| Identity { maker: MAKER.into(), model: model.into(), ..Identity::default() };
        assert!(ours(&id("SDS1104X-E")) && ours(&id("SDS1202X-E")));
        assert!(!ours(&id("SDS2504X Plus")) && !ours(&id("SDS814X HD")));
    }
}
