//! A scope made in the program, for testing the core and the interface (feature
//! `fake`). It behaves as a scope does where it matters to the core: it rounds what it
//! is asked to its own lists and says what it took, refuses what it has not got, can
//! be changed "on its front panel" (`Panel`), can need firmware before it opens, and
//! captures sines on its own clock with an edge trigger. A pulse trigger is taken
//! like an edge (and marked untrusted); the external input has nothing wired to it.

use crate::lock::Locked;
use std::f64::consts::TAU;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::capabilities::{Roll, Streaming, one_two_five};
use super::setup::{Condition, Coupling, Kind, Slope, Sweep, TriggerOn};
use super::{
    Acquisition, Capabilities, Capture, Chunk, Error, Event, Identity, MultiPort, PortOut, Result, Samples, Scope,
    Setup,
};
use crate::clock::Clock;
use crate::driver::{Candidate, Driver, Env, Opening, Port, Request, Scan};

/// The firmware the mock scope asks for when it is made to.
pub const FIRMWARE: &[u8] = b"mock firmware";
const FIRMWARE_SHA256: &str = "cc7fd59874c9e2b486cf43277883dc638ff4c72b2585cb61bb41dc63b10276ad";
/// Samples of a capture.
pub const RECORD: usize = crate::mock_scpi::RECORD;
/// Converter steps in a division.
const STEPS_PER_DIV: f64 = 25.0;
/// Most samples one chunk holds; more are counted as missed.
const MOST_IN_CHUNK: usize = 100 * RECORD;

/// A sine at an input, in volts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wave {
    pub frequency: f64,
    pub amplitude: f64,
    pub dc: f64,
}

impl Wave {
    fn at(&self, t: f64) -> f64 {
        self.dc + self.amplitude * (TAU * self.frequency * t).sin()
    }

    /// The first time from `after` on at which the wave crosses `level` on `slope`.
    fn crossing(&self, level: f64, slope: Slope, after: f64) -> Option<f64> {
        let x = (level - self.dc) / self.amplitude;
        if self.amplitude <= 0.0 || self.frequency <= 0.0 || !(-1.0..1.0).contains(&x) || x == -1.0 {
            return None;
        }
        let phase = match slope {
            Slope::Rising => x.asin(),
            Slope::Falling => std::f64::consts::PI - x.asin(),
        };
        let period = 1.0 / self.frequency;
        let first = phase.rem_euclid(TAU) / TAU * period;
        Some(first + ((after - first) / period).ceil().max(0.0) * period)
    }
}

/// The mock scope's front panel: what it is set to, and changes made there, which
/// `refresh` then reports. It also shows what the multi port puts out.
#[derive(Clone, Default)]
pub struct Panel(Arc<Mutex<PanelState>>);

#[derive(Default)]
struct PanelState {
    current: Option<Setup>,
    changed: bool,
    port: Option<PortOut>,
}

impl Panel {
    /// What the scope is set to; `None` before the first `apply`.
    pub fn current(&self) -> Option<Setup> {
        self.0.locked().current.clone()
    }

    /// Change the setting as a hand on the scope would. False before the first `apply`.
    pub fn change(&self, edit: impl FnOnce(&mut Setup)) -> bool {
        let mut state = self.0.locked();
        let Some(current) = state.current.as_mut() else { return false };
        edit(current);
        state.changed = true;
        true
    }

    pub fn port(&self) -> Option<PortOut> {
        self.0.locked().port
    }
}

/// The driver of the mock scope: one device, `mock:0`.
#[derive(Clone)]
pub struct MockDriver {
    /// Ask for `FIRMWARE` before opening.
    pub needs_firmware: bool,
    /// What each channel's input sees.
    pub waves: Vec<Wave>,
    pub panel: Panel,
}

impl MockDriver {
    /// A mock scope of four inputs: the two waves of the default and two more.
    pub fn four_channels() -> MockDriver {
        let mut driver = MockDriver::default();
        driver.waves.push(Wave { frequency: 2e3, amplitude: 0.5, dc: 0.0 });
        driver.waves.push(Wave { frequency: 5e3, amplitude: 0.1, dc: -0.3 });
        driver
    }
}

impl Default for MockDriver {
    fn default() -> Self {
        MockDriver {
            needs_firmware: false,
            waves: vec![
                Wave { frequency: 1e3, amplitude: 1.0, dc: 0.0 },
                Wave { frequency: 10e3, amplitude: 0.2, dc: 0.5 },
            ],
            panel: Panel::default(),
        }
    }
}

impl Driver for MockDriver {
    fn name(&self) -> &'static str {
        "mock"
    }

    fn scan(&self, _: &Scan) -> Vec<Candidate> {
        vec![Candidate {
            driver: self.name(),
            connection: "mock:0".into(),
            unique: true,
            label: "Mock scope".into(),
            port: Port::Virtual,
        }]
    }

    fn open(&self, candidate: Candidate, mut env: Env) -> Result<Opening> {
        if candidate.driver != self.name() {
            return Err(Error::Failed(format!("{} is not a mock scope", candidate.connection)));
        }
        let scope = MockScope::new(self.waves.clone(), self.panel.clone(), env.clock.clone());
        if !self.needs_firmware {
            (env.log)("mock scope opened".into());
            return Ok(Opening::Ready(Box::new(scope)));
        }
        let request = Request {
            name: "mock.bin".into(),
            size: FIRMWARE.len(),
            sha256: FIRMWARE_SHA256.into(),
            url: "https://example.invalid/mock.bin".into(),
            why: "The mock scope starts without its firmware.".into(),
        };
        let resume = Box::new(move |image: Vec<u8>| match image == FIRMWARE {
            true => {
                (env.log)("mock scope: firmware loaded".into());
                Ok(Opening::Ready(Box::new(scope) as Box<dyn Scope>))
            }
            false => Err(Error::Failed("the mock scope refused the firmware".into())),
        });
        Ok(Opening::NeedsFirmware(request, resume))
    }
}

/// What the mock scope can do: the mock SCPI scope's lists (`mock_scpi`), with roll
/// mode and streaming.
pub fn capabilities() -> Capabilities {
    capabilities_of(2)
}

/// `capabilities` with `channels` inputs.
pub fn capabilities_of(channels: usize) -> Capabilities {
    Capabilities {
        channels,
        time_per_div: one_two_five(1e-9, 10.0),
        multi_port: true,
        own_probe: false,
        bandwidth_limit: None,
        fetch_pause: false,
        records: vec![],
        roll: Some(Roll { below: 10e3 }),
        streaming: Some(Streaming { up_to: 100e3 }),
        ..crate::mock_scpi::capabilities()
    }
}

/// A setup the mock scope takes as it is: both channels on at 0.5 V/div, 1 MS/s, an
/// edge trigger on CH1 at 0 V in the middle of the record.
pub fn default_setup() -> Setup {
    setup_of(2)
}

/// `default_setup` of a scope with `channels` inputs.
pub fn setup_of(channels: usize) -> Setup {
    let channel = super::setup::Channel {
        on: true,
        coupling: Coupling::DC,
        volts_per_div: 0.5,
        offset: 0.0,
        probe: 1.0,
        bandwidth_limit: false,
    };
    Setup {
        channels: vec![channel; channels],
        time_per_div: 100e-6,
        sample_rate: 1e6,
        trigger_at: 0.5,
        peak_detect: false,
        trigger: super::setup::Trigger {
            sweep: Sweep::Auto,
            on: TriggerOn::Channel {
                channel: 0,
                condition: Condition { kind: Kind::Edge, slope: Slope::Rising, level: 0.0, holdoff: 100e-9 },
            },
        },
    }
}

pub struct MockScope {
    identity: Identity,
    capabilities: Capabilities,
    setup: Setup,
    waves: Vec<Wave>,
    panel: Panel,
    clock: Arc<dyn Clock>,
    /// When the scope was opened: signal time counts from here.
    born: Instant,
    running: Option<Acquisition>,
    /// When the capture being taken is complete.
    next_capture: Instant,
    force: bool,
    /// Samples handed out in chunks since `start`, and when it was.
    streamed: u64,
    started: Instant,
    port: PortOut,
}

impl MockScope {
    pub(crate) fn new(waves: Vec<Wave>, panel: Panel, clock: Arc<dyn Clock>) -> MockScope {
        let now = clock.now();
        let inputs = waves.len().max(2);
        MockScope {
            identity: Identity {
                maker: "OWNO".into(),
                model: "Mock scope".into(),
                serial: "MOCK0001".into(),
                firmware: "1.0".into(),
                hardware: String::new(),
            },
            capabilities: capabilities_of(inputs),
            setup: setup_of(inputs),
            waves,
            panel,
            clock,
            born: now,
            running: None,
            next_capture: now,
            force: false,
            streamed: 0,
            started: now,
            port: PortOut::Trigger,
        }
    }

    /// `want` as this scope takes it.
    fn rounded(&self, want: &Setup) -> Result<Setup> {
        let caps = &self.capabilities;
        let unsupported = |what: &str| Err(Error::Unsupported(format!("the mock scope has no {what}")));
        if want.channels.len() != caps.channels {
            return unsupported(&format!("{} channels", want.channels.len()));
        }
        if want.peak_detect {
            return unsupported("peak detect");
        }
        let mut got = want.clone();
        for c in &mut got.channels {
            if !caps.couplings.contains(&c.coupling) {
                return unsupported(&format!("{:?} coupling", c.coupling));
            }
            c.volts_per_div = caps.volts_per_div[caps.nearest_range(c.volts_per_div)];
            let limit = caps.offset_limit_at(c.volts_per_div);
            c.offset = step(c.offset.clamp(-limit, limit), c.volts_per_div);
        }
        got.sample_rate = caps.sample_rates.nearest(want.sample_rate);
        // Set by its sample rate: the screen is the record.
        got.time_per_div = RECORD as f64 / (10.0 * got.sample_rate);
        got.trigger_at = (want.trigger_at.clamp(0.0, 1.0) * RECORD as f64).round() / RECORD as f64;
        let t = &caps.trigger;
        match &mut got.trigger.on {
            TriggerOn::Channel { channel, condition } => {
                let Some(ch) = got.channels.get(*channel) else { return unsupported(&format!("channel {channel}")) };
                if !t.offers(condition.kind.name()) {
                    return unsupported(&format!("{:?} trigger", condition.kind.name()));
                }
                let reach = t.level_divisions;
                let divisions = ch.divisions(condition.level).clamp(-reach, reach);
                condition.level = step(ch.volts(divisions), ch.volts_per_div);
                condition.holdoff = condition.holdoff.clamp(*t.holdoff.start(), *t.holdoff.end());
                if let Kind::Pulse { width, .. } = &mut condition.kind {
                    *width = width.clamp(*t.width.start(), *t.width.end());
                }
            }
            TriggerOn::External { holdoff, .. } => *holdoff = holdoff.clamp(*t.holdoff.start(), *t.holdoff.end()),
            TriggerOn::Alternate(_) => return unsupported("alternate trigger"),
        }
        Ok(got)
    }

    fn take(&mut self, setup: Setup) {
        self.panel.0.locked().current = Some(setup.clone());
        self.setup = setup;
    }

    /// Seconds of signal at `at`.
    fn signal_time(&self, at: Instant) -> f64 {
        at.saturating_duration_since(self.born).as_secs_f64()
    }

    fn capture_time(&self) -> Duration {
        Duration::from_secs_f64(RECORD as f64 / self.setup.sample_rate)
    }

    /// Every channel's samples at `count` times, the first at `t0`.
    fn samples(&self, t0: f64, count: usize) -> Vec<Option<Samples>> {
        let rate = self.setup.sample_rate;
        let still = Wave { frequency: 0.0, amplitude: 0.0, dc: 0.0 };
        (self.setup.channels.iter().enumerate())
            .map(|(c, ch)| {
                let wave = self.waves.get(c).copied().unwrap_or(still);
                let raw = (0..count)
                    .map(|n| {
                        let volts = match ch.coupling {
                            Coupling::DC => wave.at(t0 + n as f64 / rate),
                            Coupling::AC => wave.at(t0 + n as f64 / rate) - wave.dc,
                            Coupling::Ground => 0.0,
                        };
                        (ch.divisions(volts) * STEPS_PER_DIV).round().clamp(-128.0, 127.0) as i16
                    })
                    .collect();
                let volts_per_step = ch.volts_per_div / STEPS_PER_DIV;
                ch.on.then_some(Samples { raw, volts_per_step, volts_at_zero: ch.offset })
            })
            .collect()
    }

    fn poll_capture(&mut self, wait: Duration) -> Event {
        let now = self.clock.now();
        if self.next_capture > now && !self.force {
            let left = self.next_capture - now;
            if left > wait {
                self.clock.sleep(wait);
                return Event::Idle;
            }
            self.clock.sleep(left);
        }
        let now = self.clock.now();
        self.next_capture = now + self.capture_time();
        let rate = self.setup.sample_rate;
        let before = (self.setup.trigger_at * RECORD as f64).round();
        // The trigger falls in the capture that just ended, after its pre-trigger part.
        let earliest = self.signal_time(now) - (RECORD as f64 - before) / rate;
        let crossing = match &self.setup.trigger.on {
            TriggerOn::Channel { channel, condition } => {
                let wave = self.waves.get(*channel);
                wave.and_then(|w| w.crossing(condition.level, condition.slope, earliest)).map(|t| (*channel, t))
            }
            _ => None,
        };
        let forced = std::mem::take(&mut self.force);
        let sweep = self.setup.trigger.sweep;
        let (at, triggered) = match crossing {
            Some((c, t)) if !forced => (t, c),
            _ if forced || sweep == Sweep::Auto => (earliest, usize::MAX),
            _ => return Event::Idle,
        };
        if sweep == Sweep::Single {
            self.running = None;
        }
        let channels = self.samples(at - before / rate, RECORD);
        Event::Capture(Capture {
            triggered: Some((0..channels.len()).map(|c| c == triggered).collect()),
            frequency: vec![None; channels.len()],
            channels,
            sample_rate: rate,
            trigger_at: before,
        })
    }

    fn poll_chunk(&mut self, wait: Duration) -> Event {
        let rate = self.setup.sample_rate;
        let due = |s: &MockScope| (s.clock.since(s.started).as_secs_f64() * rate).floor() as u64;
        if due(self) <= self.streamed {
            self.clock.sleep(wait);
        }
        let now = due(self);
        if now <= self.streamed {
            return Event::Idle;
        }
        let missed = (now - self.streamed).saturating_sub(MOST_IN_CHUNK as u64);
        let first = self.streamed + missed;
        let t0 = self.signal_time(self.started) + first as f64 / rate;
        self.streamed = now;
        let channels = self.samples(t0, (now - first) as usize);
        Event::Chunk(Chunk { frequency: vec![None; channels.len()], channels, sample_rate: rate, end: now })
    }
}

/// `value` rounded to a converter step of a channel at `volts_per_div`.
fn step(value: f64, volts_per_div: f64) -> f64 {
    let step = volts_per_div / STEPS_PER_DIV;
    (value / step).round() * step
}

impl Scope for MockScope {
    fn identity(&self) -> &Identity {
        &self.identity
    }

    fn capabilities(&self) -> &Capabilities {
        &self.capabilities
    }

    fn apply(&mut self, want: &Setup) -> Result<Setup> {
        let got = self.rounded(want)?;
        self.take(got.clone());
        self.panel.0.locked().changed = false;
        Ok(got)
    }

    fn refresh(&mut self) -> Result<Option<Setup>> {
        let changed = {
            let mut state = self.panel.0.locked();
            match std::mem::take(&mut state.changed) {
                true => state.current.clone(),
                false => None,
            }
        };
        let Some(want) = changed else { return Ok(None) };
        let got = self.rounded(&want)?;
        self.take(got.clone());
        Ok(Some(got))
    }

    fn start(&mut self, how: Acquisition) -> Result<()> {
        let rate = self.setup.sample_rate;
        match how {
            Acquisition::Roll if self.capabilities.roll.is_none_or(|r| rate >= r.below) => {
                return Err(Error::Unsupported(format!("no roll mode at {rate} S/s")));
            }
            Acquisition::Stream if self.capabilities.streaming.is_none_or(|s| rate > s.up_to) => {
                return Err(Error::Unsupported(format!("no streaming at {rate} S/s")));
            }
            _ => {}
        }
        let now = self.clock.now();
        (self.running, self.started, self.streamed, self.force) = (Some(how), now, 0, false);
        self.next_capture = now + self.capture_time();
        Ok(())
    }

    fn poll(&mut self, wait: Duration) -> Result<Event> {
        Ok(match self.running {
            None => {
                self.clock.sleep(wait);
                Event::Idle
            }
            Some(Acquisition::Triggered) => self.poll_capture(wait),
            Some(Acquisition::Roll | Acquisition::Stream) => self.poll_chunk(wait),
        })
    }

    fn force_trigger(&mut self) -> Result<()> {
        self.force = self.running == Some(Acquisition::Triggered);
        Ok(())
    }

    fn cancel_force(&mut self) {
        self.force = false;
    }

    fn stop(&mut self) -> Result<()> {
        self.running = None;
        Ok(())
    }

    fn multi_port(&mut self) -> Option<&mut dyn MultiPort> {
        Some(self)
    }
}

impl MultiPort for MockScope {
    fn output(&mut self, out: PortOut) -> Result<()> {
        self.port = out;
        self.panel.0.locked().port = Some(out);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::Stepping;
    use crate::driver::MemoryStore;
    use crate::scope::setup::{Video, VideoStandard, VideoSync, WidthIs};

    fn env(clock: &Arc<Stepping>) -> Env {
        Env { log: Box::new(|_| {}), store: Box::new(MemoryStore::default()), clock: clock.clone() }
    }

    fn open(driver: &MockDriver) -> (Box<dyn Scope>, Arc<Stepping>) {
        let clock = Stepping::new(0.0);
        let candidate = driver.scan(&Scan::default()).remove(0);
        match driver.open(candidate, env(&clock)).unwrap() {
            Opening::Ready(scope) => (scope, clock),
            other => panic!("{other:?}"),
        }
    }

    /// The scope set to the default setup with the trigger changed.
    fn triggered(sweep: Sweep, level: f64) -> (Box<dyn Scope>, Arc<Stepping>) {
        let (mut scope, clock) = open(&MockDriver::default());
        let mut want = default_setup();
        want.trigger.sweep = sweep;
        if let TriggerOn::Channel { condition, .. } = &mut want.trigger.on {
            condition.level = level;
        }
        scope.apply(&want).unwrap();
        scope.start(Acquisition::Triggered).unwrap();
        (scope, clock)
    }

    fn capture(scope: &mut Box<dyn Scope>) -> Option<Capture> {
        for _ in 0..10 {
            if let Event::Capture(c) = scope.poll(Duration::from_millis(5)).unwrap() {
                return Some(c);
            }
        }
        None
    }

    #[test]
    fn it_is_found_and_opened() {
        let (scope, _) = open(&MockDriver::default());
        assert_eq!(scope.identity().model, "Mock scope");
        assert_eq!(scope.capabilities().channels, 2);
        let candidate = MockDriver::default().scan(&Scan::default()).remove(0);
        assert_eq!(candidate.connection, "mock:0");
    }

    #[test]
    fn it_opens_after_its_firmware_and_refuses_other_files() {
        let driver = MockDriver { needs_firmware: true, ..MockDriver::default() };
        let clock = Stepping::new(0.0);
        let first = |driver: &MockDriver| match driver.open(driver.scan(&Scan::default()).remove(0), env(&clock)) {
            Ok(Opening::NeedsFirmware(request, resume)) => (request, resume),
            other => panic!("{other:?}"),
        };
        let (request, resume) = first(&driver);
        assert_eq!((request.name.as_str(), request.size), ("mock.bin", FIRMWARE.len()));
        assert_eq!(request.sha256.len(), 64);
        assert!(resume(b"something else".to_vec()).is_err());
        let (_, resume) = first(&driver);
        assert!(matches!(resume(FIRMWARE.to_vec()), Ok(Opening::Ready(_))));
    }

    #[test]
    fn it_rounds_what_it_is_asked_and_says_so() {
        let (mut scope, _) = open(&MockDriver::default());
        let mut want = default_setup();
        want.channels[0].volts_per_div = 0.03;
        want.channels[0].offset = 3.0;
        want.channels[1].volts_per_div = 0.3;
        want.channels[1].offset = 0.123;
        want.sample_rate = 2.5e6;
        want.trigger_at = 0.12345;
        let got = scope.apply(&want).unwrap();
        assert_eq!(got.channels[0].volts_per_div, 0.02);
        assert_eq!(got.channels[0].offset, 1.0, "within ±1 V below 0.1 V/div");
        assert_eq!(got.channels[1].volts_per_div, 0.2);
        assert!((got.channels[1].offset - 0.12).abs() < 1e-12, "in steps of 8 mV");
        assert_eq!(got.sample_rate, 2e6);
        assert_eq!(got.trigger_at, 0.123);
        // What it took, it takes as it is.
        assert_eq!(scope.apply(&got).unwrap(), got);
    }

    #[test]
    fn it_refuses_what_it_has_not_got() {
        let (mut scope, _) = open(&MockDriver::default());
        let condition = Condition { kind: Kind::Edge, slope: Slope::Rising, level: 0.0, holdoff: 1e-6 };
        let video = Kind::Video(Video { standard: VideoStandard::Pal, sync: VideoSync::Line, line: 1 });
        let slope = Kind::Slope { other_level: 1.0, width_is: WidthIs::Longer, width: 1e-6 };
        let mut wants = vec![];
        for kind in [video, slope] {
            let mut w = default_setup();
            w.trigger.on = TriggerOn::Channel { channel: 0, condition: Condition { kind, ..condition } };
            wants.push(w);
        }
        let mut w = default_setup();
        w.trigger.on = TriggerOn::Alternate(vec![condition; 2]);
        wants.push(w);
        let mut w = default_setup();
        w.channels[1].coupling = Coupling::Ground;
        wants.push(w);
        wants.push(Setup { peak_detect: true, ..default_setup() });
        wants.push(Setup { channels: vec![default_setup().channels[0]], ..default_setup() });
        for want in wants {
            assert!(matches!(scope.apply(&want), Err(Error::Unsupported(_))), "{want:?}");
        }
        // Nothing of a refused setup was taken.
        assert_eq!(scope.apply(&default_setup()).unwrap(), default_setup());
    }

    #[test]
    fn a_triggered_capture_has_its_edge_at_the_trigger() {
        let (mut scope, _) = triggered(Sweep::Normal, 0.4);
        let c = capture(&mut scope).expect("a capture");
        assert_eq!(c.trigger_at, 500.0);
        assert_eq!(c.triggered, Some(vec![true, false]));
        let ch1 = c.channels[0].as_ref().unwrap();
        assert_eq!(ch1.len(), RECORD);
        let at = c.trigger_at as usize;
        // About 6 mV a sample there, in steps of 20 mV.
        assert!(ch1.volts(at - 10) < 0.4 && ch1.volts(at + 10) > 0.4);
        assert!((ch1.volts(at) - 0.4).abs() <= 0.01);
        // 0.5 V/div: 20 mV a step.
        assert_eq!(ch1.volts_per_step, 0.02);
        assert!(c.channels[1].is_some());
    }

    #[test]
    fn without_a_crossing_normal_waits_auto_does_not_and_force_takes_one() {
        let (mut normal, _) = triggered(Sweep::Normal, 2.0);
        assert_eq!(capture(&mut normal), None);
        normal.force_trigger().unwrap();
        assert_eq!(capture(&mut normal).expect("forced").triggered, Some(vec![false, false]));
        assert_eq!(capture(&mut normal), None);
        let (mut auto, _) = triggered(Sweep::Auto, 2.0);
        assert_eq!(capture(&mut auto).expect("auto").triggered, Some(vec![false, false]));
    }

    #[test]
    fn single_takes_one_capture() {
        let (mut scope, _) = triggered(Sweep::Single, 0.0);
        assert!(capture(&mut scope).is_some());
        assert_eq!(capture(&mut scope), None);
    }

    #[test]
    fn a_stream_hands_out_every_sample_once() {
        let (mut scope, clock) = open(&MockDriver::default());
        let mut want = default_setup();
        want.sample_rate = 10e3;
        scope.apply(&want).unwrap();
        assert!(scope.start(Acquisition::Stream).is_ok());
        let (mut count, mut end) = (0, 0);
        for _ in 0..20 {
            if let Event::Chunk(c) = scope.poll(Duration::from_millis(30)).unwrap() {
                assert_eq!(c.start(), end, "nothing missed");
                end = c.end;
                count += c.channels[0].as_ref().unwrap().len();
            }
        }
        assert_eq!(count as u64, (clock.passed().as_secs_f64() * 10e3).floor() as u64);
        want.sample_rate = 1e6;
        scope.apply(&want).unwrap();
        assert!(matches!(scope.start(Acquisition::Stream), Err(Error::Unsupported(_))));
        assert!(matches!(scope.start(Acquisition::Roll), Err(Error::Unsupported(_))));
    }

    #[test]
    fn a_change_on_the_panel_comes_back_rounded() {
        let driver = MockDriver::default();
        let (mut scope, _) = open(&driver);
        assert!(!driver.panel.change(|s| s.sample_rate = 3e3), "nothing applied yet");
        scope.apply(&default_setup()).unwrap();
        assert_eq!(scope.refresh().unwrap(), None);
        assert!(driver.panel.change(|s| s.channels[1].volts_per_div = 0.9));
        let got = scope.refresh().unwrap().expect("a change");
        assert_eq!(got.channels[1].volts_per_div, 1.0);
        assert_eq!(scope.refresh().unwrap(), None);
        assert_eq!(driver.panel.current(), Some(got));
    }

    #[test]
    fn the_multi_port_is_an_extra() {
        let driver = MockDriver::default();
        let (mut scope, _) = open(&driver);
        assert!(scope.calibration().is_none());
        scope.multi_port().unwrap().output(PortOut::Level(true)).unwrap();
        assert_eq!(driver.panel.port(), Some(PortOut::Level(true)));
    }
}
