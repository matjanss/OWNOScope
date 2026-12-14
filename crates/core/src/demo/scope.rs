//! The demo signal as a scope: what a VDS1022 would hand out of the demo's signals,
//! so that the capture thread treats it as it treats the scope. Its roll mode and its
//! streaming are the VDS1022's; it triggers nowhere (the program finds the edge), and
//! its captures come as fast as one of the VDS1022's would. Its records are twice as
//! long, with the trigger's place in the middle: the signal begins anywhere, and the
//! edge the program finds may lie up to half a period away.

use ownoscope_instruments::lock::Locked;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ownoscope_instruments::clock::Clock;
use ownoscope_instruments::owon_vds::{self, device};
use ownoscope_instruments::scope::{
    Acquisition, Capabilities, Capture, Chunk, Error, Event, Identity, Result, Samples, Scope, Setup,
};

use super::{Demo, STEPS_PER_DIV, Scene, Volts};

/// Samples in a record: a screen either side of the trigger's place, and a little.
pub const RECORD: usize = 2 * owon_vds::SAMPLES + 64;

/// The sample a record is expected to trigger at, for the place `trigger_at` (0 to 1)
/// on the screen.
pub fn trigger_place(trigger_at: f64) -> f64 {
    owon_vds::SAMPLES as f64 * (0.5 + trigger_at)
}

/// A capture takes at least this long, as the scope's do.
const FASTEST: Duration = Duration::from_millis(25);
/// And not longer than this, however slow the timebase.
const SLOWEST: f64 = 2.0;

pub struct DemoScope {
    demo: Demo,
    /// What the window wants to see.
    scene: Arc<Mutex<Scene>>,
    clock: Arc<dyn Clock>,
    /// When the demo began: scenes change with time.
    born: Instant,
    identity: Identity,
    capabilities: Capabilities,
    setup: Setup,
    how: Option<Acquisition>,
    /// When `start` was called: samples are counted from there.
    started: Instant,
    /// Samples handed out since `start`, in a stream.
    made: u64,
    /// When the next triggered capture is ready.
    next: Instant,
}

impl DemoScope {
    pub fn new(scene: Arc<Mutex<Scene>>, clock: Arc<dyn Clock>) -> DemoScope {
        let now = clock.now();
        let identity = Identity { maker: "OWNO Scope".into(), model: "demo signal".into(), ..Identity::default() };
        let mut capabilities = device::capabilities(5);
        capabilities.record = RECORD;
        // No hardware: the program checks every trigger against the samples.
        capabilities.trigger.kinds.iter_mut().for_each(|k| k.trusted = false);
        // The rest stays the VDS1022's, whose place this takes while it is unplugged:
        // its settings are to come through that unchanged, and the window as it was.
        capabilities.counter = false;
        // For trying the window with more inputs than the VDS1022 has.
        if let Some(n) = std::env::var("OWNOSCOPE_DEMO_CHANNELS").ok().and_then(|n| n.parse::<usize>().ok()) {
            capabilities.channels = n.clamp(1, ownoscope_instruments::scope::MAX_CHANNELS);
        }
        DemoScope {
            demo: Demo::new(),
            scene,
            clock,
            born: now,
            identity,
            capabilities,
            setup: crate::setup::setup(&crate::settings::Settings::default()),
            how: None,
            started: now,
            made: 0,
            next: now,
        }
    }

    fn rate(&self) -> f64 {
        self.setup.sample_rate
    }

    fn elapsed(&self) -> f64 {
        self.clock.since(self.born).as_secs_f64()
    }

    /// Below this rate the slow signal is shown, as in roll mode.
    fn slow(&self) -> bool {
        self.capabilities.roll.is_some_and(|r| self.rate() < r.below)
    }

    /// The samples the converters read of these volts.
    fn samples(&self, volts: &Volts) -> Vec<Option<Samples>> {
        (self.setup.channels.iter().enumerate())
            .map(|(c, ch)| {
                let per_step = ch.volts_per_div / STEPS_PER_DIV;
                ch.on.then(|| Samples { raw: volts.steps(c, ch), volts_per_step: per_step, volts_at_zero: ch.offset })
            })
            .collect()
    }

    /// Samples counted since `start`, by the clock.
    fn taken(&self) -> u64 {
        (self.clock.since(self.started).as_secs_f64() * self.rate()) as u64
    }

    fn capture(&mut self, wait: Duration) -> Event {
        let now = self.clock.now();
        if self.next > now {
            let left = self.next - now;
            self.clock.sleep(left.min(wait));
            if left > wait {
                return Event::Idle;
            }
        }
        let rate = self.rate();
        let trigger_at = trigger_place(self.setup.trigger_at);
        let (scene, elapsed) = (*self.scene.locked(), self.elapsed());
        let volts = self.demo.capture(rate, RECORD, scene, trigger_at, elapsed);
        let length = Duration::from_secs_f64((owon_vds::SAMPLES as f64 / rate).min(SLOWEST));
        self.next = self.clock.now() + length.max(FASTEST);
        Event::Capture(Capture {
            channels: self.samples(&volts),
            sample_rate: rate,
            trigger_at,
            triggered: None,
            frequency: vec![None; self.capabilities.channels],
        })
    }

    /// The newest samples the scope holds, as in roll mode.
    fn roll(&self) -> Event {
        let taken = self.taken();
        let len = taken.min(owon_vds::ROLL_SAMPLES as u64);
        let volts = self.demo.roll(self.rate(), taken - len, len as usize);
        self.chunk(&volts, taken)
    }

    /// The samples new since the last chunk: as many as the scope holds, the older
    /// ones missed.
    fn stream(&mut self) -> Event {
        let taken = self.taken();
        let new = (taken - self.made).min(owon_vds::ROLL_SAMPLES as u64);
        if new == 0 {
            return Event::Idle;
        }
        self.made = taken;
        let (rate, first) = (self.rate(), taken - new);
        let volts = match self.slow() {
            true => self.demo.roll(rate, first, new as usize),
            false => self.demo.stream(rate, *self.scene.locked(), first, new as usize, self.elapsed()),
        };
        self.chunk(&volts, taken)
    }

    fn chunk(&self, volts: &Volts, end: u64) -> Event {
        Event::Chunk(Chunk {
            channels: self.samples(volts),
            sample_rate: self.rate(),
            end,
            frequency: vec![None; self.capabilities.channels],
        })
    }
}

impl Scope for DemoScope {
    fn identity(&self) -> &Identity {
        &self.identity
    }

    fn capabilities(&self) -> &Capabilities {
        &self.capabilities
    }

    fn apply(&mut self, want: &Setup) -> Result<Setup> {
        self.setup = want.clone();
        Ok(want.clone())
    }

    fn start(&mut self, how: Acquisition) -> Result<()> {
        let now = self.clock.now();
        (self.how, self.started, self.made, self.next) = (Some(how), now, 0, now);
        Ok(())
    }

    fn poll(&mut self, wait: Duration) -> Result<Event> {
        match self.how {
            Some(Acquisition::Triggered) => Ok(self.capture(wait)),
            Some(Acquisition::Roll) => Ok(self.roll()),
            Some(Acquisition::Stream) => Ok(self.stream()),
            None => Err(Error::Failed("the demo signal was not started".into())),
        }
    }

    /// Every capture comes at once: there is nothing to force.
    fn force_trigger(&mut self) -> Result<()> {
        Ok(())
    }

    fn cancel_force(&mut self) {}

    fn stop(&mut self) -> Result<()> {
        self.how = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ownoscope_instruments::clock::Stepping;

    fn started(how: Acquisition, rate: f64) -> (Arc<Stepping>, DemoScope) {
        let clock = Stepping::new(0.0);
        let mut demo = DemoScope::new(Arc::default(), clock.clone());
        let mut setup = demo.setup.clone();
        setup.sample_rate = rate;
        setup.channels.iter_mut().for_each(|c| c.volts_per_div = 1.0);
        demo.apply(&setup).unwrap();
        demo.start(how).unwrap();
        (clock, demo)
    }

    #[test]
    fn captures_are_the_vds1022_s_records_at_its_pace() {
        let (clock, mut demo) = started(Acquisition::Triggered, 2.5e6);
        let Event::Capture(first) = demo.poll(Duration::from_millis(10)).unwrap() else { panic!("a capture at once") };
        assert_eq!(first.channels[0].as_ref().unwrap().len(), RECORD);
        assert_eq!(first.trigger_at, trigger_place(demo.setup.trigger_at));
        // CH1 swings from 0 to 3.3 V: 82 steps at 1 V/div.
        let ch1 = first.channels[0].as_ref().unwrap();
        let (low, high) = (ch1.raw.iter().min().unwrap(), ch1.raw.iter().max().unwrap());
        assert!((80..=85).contains(&(high - low)), "{low} to {high}");
        assert!(ch1.volts(ch1.raw.iter().position(|x| x == low).unwrap()).abs() < 0.1);
        // The next one comes 25 ms later, not before.
        let before = clock.passed();
        assert_eq!(demo.poll(Duration::from_millis(10)).unwrap(), Event::Idle);
        assert!(matches!(demo.poll(Duration::from_millis(20)).unwrap(), Event::Capture(_)));
        assert_eq!(clock.passed() - before, FASTEST);
    }

    #[test]
    fn a_stream_hands_out_every_sample_once() {
        let (clock, mut demo) = started(Acquisition::Stream, 50e3);
        let mut end = 0;
        for _ in 0..10 {
            clock.sleep(Duration::from_millis(20));
            let Event::Chunk(c) = demo.poll(Duration::ZERO).unwrap() else { panic!("a chunk") };
            assert_eq!((c.start(), c.len()), (end, 1000));
            end = c.end;
        }
        // Too long a pause: the scope's memory holds only so much.
        clock.sleep(Duration::from_secs(1));
        let Event::Chunk(c) = demo.poll(Duration::ZERO).unwrap() else { panic!("a chunk") };
        assert_eq!(c.len(), owon_vds::ROLL_SAMPLES);
        assert!(c.start() > end);
        assert_eq!(demo.poll(Duration::ZERO).unwrap(), Event::Idle);
    }

    #[test]
    fn roll_mode_shows_the_newest_samples() {
        let (clock, mut demo) = started(Acquisition::Roll, 250.0);
        clock.sleep(Duration::from_secs(4));
        let Event::Chunk(a) = demo.poll(Duration::ZERO).unwrap() else { panic!("a chunk") };
        assert_eq!((a.start(), a.end), (0, 1000));
        let Event::Chunk(b) = demo.poll(Duration::ZERO).unwrap() else { panic!("a chunk") };
        assert_eq!(a, b, "the same samples asked for again");
    }

    #[test]
    fn ac_coupling_and_ground_and_the_offset() {
        let (_, mut demo) = started(Acquisition::Triggered, 2.5e6);
        let mut setup = demo.setup.clone();
        setup.channels[0].coupling = ownoscope_instruments::scope::setup::Coupling::Ground;
        setup.channels[1].offset = 1.0;
        demo.apply(&setup).unwrap();
        let Event::Capture(c) = demo.poll(Duration::ZERO).unwrap() else { panic!("a capture") };
        let ch1 = c.channels[0].as_ref().unwrap();
        assert!(ch1.raw.iter().all(|&x| x == ch1.raw[0]) && ch1.volts(0).abs() < 0.03);
        // CH2 from 0 to 2.5 V, seen one division lower; read back where it was.
        let ch2 = c.channels[1].as_ref().unwrap();
        assert!(ch2.raw.iter().any(|&x| x <= -24));
        let lowest = (0..ch2.len()).map(|i| ch2.volts(i)).fold(f64::MAX, f64::min);
        assert!(lowest.abs() < 0.1, "{lowest}");
    }
}
