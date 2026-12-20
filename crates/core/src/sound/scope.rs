//! The sound input as a scope: left is CH1, right CH2, a sample at full scale 1 V at
//! the input. It has no trigger of its own (the program finds the edge) and no
//! streaming; its records are the demo signal's.

use std::time::{Duration, Instant};

use std::sync::Arc;

use ownoscope_instruments::clock::Clock;
use ownoscope_instruments::owon_vds::{self, device};
use ownoscope_instruments::scope::capabilities::{Rates, Streaming};
use ownoscope_instruments::scope::{
    Acquisition, Capabilities, Capture, Chunk, Error, Event, Identity, Result, Samples, Scope, Setup,
};

use super::{Choice, Recorder, resample};
use crate::demo::scope::{RECORD, trigger_place};
use crate::settings::HDIVS;

/// Between two captures at least.
const PAUSE: Duration = Duration::from_millis(30);
/// Volts of one step of the 16 bits.
const PER_STEP: f64 = 1.0 / 32768.0;

/// Where the sound comes from: the recorder, or a fake in tests.
pub trait Input: Send {
    fn alive(&mut self) -> bool;
    /// Samples a second.
    fn rate(&self) -> f64;
    /// The newest `n` samples or all there are, and how many have come in all.
    fn newest(&self, n: usize) -> (Vec<[f32; 2]>, u64);
    /// Every sample from number `from` on (fewer where the oldest were let go), and the
    /// number after the last.
    fn since(&self, from: u64) -> (Vec<[f32; 2]>, u64);
    /// Why it stopped, if it knows.
    fn failure(&self) -> Option<String> {
        None
    }
}

impl Input for Recorder {
    fn alive(&mut self) -> bool {
        Recorder::alive(self)
    }

    fn rate(&self) -> f64 {
        Recorder::rate(self)
    }

    fn newest(&self, n: usize) -> (Vec<[f32; 2]>, u64) {
        Recorder::newest(self, n)
    }

    fn since(&self, from: u64) -> (Vec<[f32; 2]>, u64) {
        Recorder::since(self, from)
    }

    fn failure(&self) -> Option<String> {
        Recorder::failure(self)
    }
}

pub struct SoundScope {
    input: Box<dyn Input>,
    clock: Arc<dyn Clock>,
    identity: Identity,
    capabilities: Capabilities,
    setup: Setup,
    how: Option<Acquisition>,
    /// Samples of sound there had been at the last capture or chunk.
    heard: u64,
    /// When the next capture may come.
    next: Instant,
}

impl SoundScope {
    /// Start recording from the sound input chosen.
    pub fn open(choice: &Choice, clock: Arc<dyn Clock>) -> std::result::Result<SoundScope, String> {
        Ok(SoundScope::on(Box::new(Recorder::start(choice)?), clock))
    }

    pub fn on(input: Box<dyn Input>, clock: Arc<dyn Clock>) -> SoundScope {
        let identity = Identity { maker: "OWNO Scope".into(), model: "sound input".into(), ..Identity::default() };
        let mut capabilities = device::capabilities(5);
        (capabilities.bits, capabilities.record) = (16, RECORD);
        // It samples at the rate of the input and no faster; one timebase fills the screen
        // with exactly that, so that nothing between the samples is made up. Recording
        // every sample is possible at that one rate.
        let rate = input.rate();
        capabilities.sample_rates = Rates::List(vec![rate]);
        capabilities.streaming = Some(Streaming { up_to: rate * 1.001 });
        let own = capabilities.on_screen as f64 / (HDIVS * rate);
        capabilities.time_per_div.retain(|t| (t / own - 1.0).abs() > 0.001);
        capabilities.time_per_div.push(own);
        capabilities.time_per_div.sort_by(f64::total_cmp);
        // The program finds the triggers in the samples, each channel's on its own too.
        capabilities.trigger.kinds.retain(|k| k.kind != ownoscope_instruments::scope::setup::TriggerKind::Video);
        capabilities.trigger.kinds.iter_mut().for_each(|k| k.trusted = false);
        (capabilities.trigger.external, capabilities.counter) = (false, false);
        (capabilities.calibration, capabilities.firmware, capabilities.multi_port) = (false, false, false);
        capabilities.trigger.video_channels.clear();
        capabilities.peak_detect = false;
        let next = clock.now();
        SoundScope {
            input,
            clock,
            identity,
            capabilities,
            setup: crate::setup::setup(&crate::settings::Settings::default()),
            how: None,
            heard: 0,
            next,
        }
    }

    fn rate(&self) -> f64 {
        self.setup.sample_rate
    }

    /// The newest sound for `wanted` samples at the rate set, and how much there has
    /// been; `None` if nothing came since the last time.
    fn newest(&mut self, wanted: usize) -> Option<(Vec<[f32; 2]>, u64, usize)> {
        let sound = (wanted as f64 / self.rate() * self.input.rate()).ceil() as usize + 2;
        let (samples, total) = self.input.newest(sound);
        (total != self.heard).then_some((samples, total, sound))
    }

    fn samples(&self, sides: [Vec<f32>; 2]) -> Vec<Option<Samples>> {
        (self.setup.channels.iter().zip(sides))
            .map(|(ch, side)| {
                let raw = side.iter().map(|&v| (v as f64 / PER_STEP).round().clamp(-32768.0, 32767.0) as i16).collect();
                ch.on.then_some(Samples { raw, volts_per_step: PER_STEP, volts_at_zero: 0.0 })
            })
            .collect()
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
        let record = RECORD;
        // Enough to fill the record.
        let Some((samples, total, _)) = self.newest(record).filter(|(s, _, sound)| s.len() >= *sound) else {
            self.clock.sleep(wait.min(Duration::from_millis(15)));
            return Event::Idle;
        };
        self.heard = total;
        self.next = self.clock.now() + PAUSE;
        let sides = resample(&samples, self.input.rate(), self.rate(), record);
        Event::Capture(Capture {
            channels: self.samples(sides),
            sample_rate: self.rate(),
            trigger_at: trigger_place(self.setup.trigger_at),
            triggered: None,
            frequency: vec![None; 2],
        })
    }

    /// Every sample there is, as it came: for recording without gaps, at the rate of the
    /// input.
    fn stream(&mut self, wait: Duration) -> Event {
        let (samples, end) = self.input.since(self.heard);
        if samples.is_empty() {
            self.clock.sleep(wait.min(Duration::from_millis(5)));
            return Event::Idle;
        }
        self.heard = end;
        let sides = [0, 1].map(|c| samples.iter().map(|s| s[c]).collect::<Vec<f32>>());
        Event::Chunk(Chunk {
            channels: self.samples(sides),
            sample_rate: self.input.rate(),
            end,
            frequency: vec![None; 2],
        })
    }

    fn roll(&mut self) -> Event {
        let Some((samples, total, _)) = self.newest(owon_vds::ROLL_SAMPLES) else {
            return Event::Idle;
        };
        self.heard = total;
        let rate = self.rate();
        let native = self.input.rate();
        let have = ((samples.len() as f64 / native * rate) as usize).min(owon_vds::ROLL_SAMPLES);
        let sides = resample(&samples, native, rate, have);
        let end = (total as f64 / native * rate) as u64;
        Event::Chunk(Chunk { channels: self.samples(sides), sample_rate: rate, end, frequency: vec![None; 2] })
    }
}

impl Scope for SoundScope {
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
        (self.how, self.heard, self.next) = (Some(how), 0, self.clock.now());
        if how == Acquisition::Stream {
            let native = self.input.rate();
            if (self.rate() / native - 1.0).abs() > 0.001 {
                self.how = None;
                return Err(Error::Unsupported(format!(
                    "the sound input records every sample at its own {native:.0} samples a second: \
                     choose the timebase that fits it"
                )));
            }
            // From now on: not what was heard before.
            self.heard = self.input.newest(0).1;
        }
        Ok(())
    }

    fn poll(&mut self, wait: Duration) -> Result<Event> {
        if !self.input.alive() {
            let why = self.input.failure().map_or(String::new(), |e| format!(" ({e})"));
            return Err(Error::Gone(format!(
                "the sound input stopped{why}: is there one, and may the program use it?"
            )));
        }
        match self.how {
            Some(Acquisition::Triggered) => Ok(self.capture(wait)),
            Some(Acquisition::Roll) => Ok(self.roll()),
            Some(Acquisition::Stream) => Ok(self.stream(wait)),
            _ => Err(Error::Failed("the sound input was not started".into())),
        }
    }

    /// Every capture comes as soon as there is sound: there is nothing to force.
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
pub(crate) mod tests {
    use super::super::RATE;
    use super::*;
    use ownoscope_instruments::clock::Stepping;
    use ownoscope_instruments::lock::Locked;
    use std::sync::Mutex;

    /// Sound that comes as the clock goes: a 1 kHz sine of half full scale on the left,
    /// a quarter of it, upside down, on the right.
    pub(crate) struct Tone {
        pub(crate) clock: Arc<dyn Clock>,
        pub(crate) born: Instant,
        pub(crate) dead: Arc<Mutex<bool>>,
    }

    impl Input for Tone {
        fn alive(&mut self) -> bool {
            !*self.dead.locked()
        }

        fn rate(&self) -> f64 {
            RATE
        }

        fn newest(&self, n: usize) -> (Vec<[f32; 2]>, u64) {
            let total = (self.clock.since(self.born).as_secs_f64() * RATE) as u64;
            self.since(total.saturating_sub(n as u64))
        }

        fn since(&self, from: u64) -> (Vec<[f32; 2]>, u64) {
            let total = (self.clock.since(self.born).as_secs_f64() * RATE) as u64;
            let at = |i: u64| (std::f64::consts::TAU * 1000.0 * i as f64 / RATE).sin() as f32 * 0.5;
            ((from.min(total)..total).map(|i| [at(i), -at(i) / 4.0]).collect(), total)
        }
    }

    pub(crate) fn tone(clock: &Arc<Stepping>) -> (Box<dyn Input>, Arc<Mutex<bool>>) {
        let dead = Arc::new(Mutex::new(false));
        let clock: Arc<dyn Clock> = clock.clone();
        (Box::new(Tone { born: clock.now(), clock, dead: dead.clone() }), dead)
    }

    fn started(how: Acquisition, rate: f64) -> (Arc<Stepping>, SoundScope, Arc<Mutex<bool>>) {
        let clock = Stepping::new(0.0);
        let (input, dead) = tone(&clock);
        let mut sound = SoundScope::on(input, clock.clone());
        let mut setup = sound.setup.clone();
        setup.sample_rate = rate;
        sound.apply(&setup).unwrap();
        sound.start(how).unwrap();
        (clock, sound, dead)
    }

    #[test]
    fn a_capture_waits_for_sound_enough_to_fill_it() {
        // 10064 samples at 50 kS/s: 201 ms of sound.
        let (clock, mut sound, _) = started(Acquisition::Triggered, 50e3);
        clock.sleep(Duration::from_millis(150));
        assert_eq!(sound.poll(Duration::from_millis(10)).unwrap(), Event::Idle);
        clock.sleep(Duration::from_millis(60));
        let Event::Capture(c) = sound.poll(Duration::from_millis(10)).unwrap() else { panic!("a capture") };
        let (left, right) = (c.channels[0].as_ref().unwrap(), c.channels[1].as_ref().unwrap());
        assert_eq!(left.len(), RECORD);
        let top = (0..left.len()).map(|i| left.volts(i)).fold(0.0, f64::max);
        assert!((top - 0.5).abs() < 0.01, "{top}");
        let bottom = (0..right.len()).map(|i| right.volts(i)).fold(0.0, f64::min);
        assert!((bottom + 0.125).abs() < 0.01, "{bottom}");
        // Nothing new: nothing more.
        assert_eq!(sound.poll(Duration::from_millis(10)).unwrap(), Event::Idle);
    }

    #[test]
    fn every_sample_streams_at_the_rate_of_the_input_and_no_other() {
        let own = 48_000.0;
        let (clock, mut sound, _) = started(Acquisition::Roll, own);
        // The timebase of its own rate is among the choices, and the rate stays there.
        let caps = sound.capabilities();
        let tdiv = caps.on_screen as f64 / (HDIVS * own);
        assert!(caps.time_per_div.iter().any(|t| (t / tdiv - 1.0).abs() < 1e-6));
        assert_eq!(caps.sample_rates.max(), own);
        assert_eq!(caps.streaming.map(|s| s.up_to > own), Some(true));
        sound.start(Acquisition::Stream).unwrap();
        // Nothing before the start is handed out; then every sample, once.
        clock.sleep(Duration::from_millis(100));
        let Event::Chunk(a) = sound.poll(Duration::ZERO).unwrap() else { panic!("a chunk") };
        assert_eq!((a.len(), a.end, a.sample_rate), (4800, 4800, own));
        clock.sleep(Duration::from_millis(50));
        let Event::Chunk(b) = sound.poll(Duration::ZERO).unwrap() else { panic!("a chunk") };
        assert_eq!((b.start(), b.len()), (a.end, 2400));
        // Samples are as heard, not made from others: 0.5 at the top of the sine.
        let left = b.channels[0].as_ref().unwrap();
        let top = (0..left.len()).map(|i| left.volts(i)).fold(0.0, f64::max);
        assert!((top - 0.5).abs() < 0.001, "{top}");
        // Another rate is refused, saying what to do.
        let mut setup = sound.setup.clone();
        setup.sample_rate = 10_000.0;
        sound.apply(&setup).unwrap();
        let Err(Error::Unsupported(why)) = sound.start(Acquisition::Stream) else { panic!("refused") };
        assert!(why.contains("timebase"), "{why}");
    }

    #[test]
    fn roll_mode_rolls_and_a_stopped_recorder_is_gone() {
        let (clock, mut sound, dead) = started(Acquisition::Roll, 1000.0);
        clock.sleep(Duration::from_secs(2));
        let Event::Chunk(c) = sound.poll(Duration::ZERO).unwrap() else { panic!("a chunk") };
        assert_eq!(c.end, 2000);
        assert!(c.len() > 1000);
        assert_eq!(sound.poll(Duration::ZERO).unwrap(), Event::Idle);
        assert!(sound.start(Acquisition::Stream).is_err());
        *dead.locked() = true;
        assert!(matches!(sound.poll(Duration::ZERO), Err(Error::Gone(_))));
    }
}
