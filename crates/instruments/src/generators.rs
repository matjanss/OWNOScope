//! Signal generators the program sets: the test generator of `tools/siggen` (serial),
//! a Siglent SDG (SCPI over the LAN or USBTMC) and a JDS6600 (serial). The frequency
//! sweep sets them through `Source`; the bench talks to the test generator directly.
//!
//! Only the test generator has been tried on hardware. The commands of the two bench
//! generators are from their makers' and users' descriptions of the protocols.

use serde::{Deserialize, Serialize};

pub mod jds6600;
pub mod pattern;
pub mod siggen;
pub mod siglent;

/// The shape of a signal. Not every source has every one.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Shape {
    Sine,
    #[default]
    Square,
    /// A square whose high time is given in seconds.
    Pulse,
    Triangle,
    RampUp,
    RampDown,
    /// A steady voltage: the offset.
    Dc,
    /// A recorded wave, played over and over (`Source::arbitrary`).
    Arbitrary,
    Noise,
    /// Noise with most of it low.
    PinkNoise,
    /// Neither driven nor pulled, as a probe pulled off.
    Floating,
}

impl Shape {
    pub fn label(self) -> &'static str {
        match self {
            Shape::Sine => "Sine",
            Shape::Square => "Square",
            Shape::Pulse => "Pulse",
            Shape::Triangle => "Triangle",
            Shape::RampUp => "Ramp up",
            Shape::RampDown => "Ramp down",
            Shape::Dc => "DC",
            Shape::Arbitrary => "Arbitrary",
            Shape::Noise => "White noise",
            Shape::PinkNoise => "Pink noise",
            Shape::Floating => "Floating",
        }
    }

    /// It repeats at a frequency.
    pub fn periodic(self) -> bool {
        matches!(
            self,
            Shape::Sine
                | Shape::Square
                | Shape::Pulse
                | Shape::Triangle
                | Shape::RampUp
                | Shape::RampDown
                | Shape::Arbitrary
        )
    }

    /// It has a size.
    pub fn sized(self) -> bool {
        !matches!(self, Shape::Dc | Shape::Floating)
    }
}

/// One period of a recorded signal, to be played over and over: from a sound file, a
/// capture or a drawing. Its samples are scaled to fill -1 to 1 about their middle.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Wave {
    pub samples: Vec<f32>,
    /// What the second output plays, as many samples; the first's again if none.
    pub second: Option<Vec<f32>>,
    /// Seconds from one sample to the next as it was recorded.
    pub dt: f64,
}

impl Wave {
    /// The fewest samples a wave has.
    pub const LEAST: usize = 2;

    /// A wave from `samples` taken `dt` seconds apart. Not-numbers are left out.
    pub fn new(samples: &[f32], dt: f64) -> Result<Wave, String> {
        let samples: Vec<f32> = samples.iter().copied().filter(|v| v.is_finite()).collect();
        if samples.len() < Wave::LEAST || !(dt > 0.0 && dt.is_finite()) {
            return Err("there is no signal to play".into());
        }
        let (lo, hi) = samples.iter().fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
        let (middle, half) = ((hi + lo) / 2.0, (hi - lo) / 2.0);
        if half <= 0.0 {
            return Err("the signal is flat: use DC for a steady voltage".into());
        }
        Ok(Wave { samples: samples.iter().map(|v| (v - middle) / half).collect(), second: None, dt })
    }

    /// Seconds it lasts: the period it repeats at by default.
    pub fn seconds(&self) -> f64 {
        self.samples.len() as f64 * self.dt
    }

    /// The value `at` parts of a period (any number: it wraps), between its samples
    /// in a straight line.
    pub fn at(&self, at: f64) -> f32 {
        Wave::between(&self.samples, at)
    }

    /// The same for the second output.
    pub fn at_second(&self, at: f64) -> f32 {
        Wave::between(self.second.as_deref().unwrap_or(&self.samples), at)
    }

    fn between(samples: &[f32], at: f64) -> f32 {
        let n = samples.len();
        if n == 0 {
            return 0.0;
        }
        let x = (at - at.floor()) * n as f64;
        let i = (x as usize).min(n - 1);
        let (a, b) = (samples[i], samples[(i + 1) % n]);
        a + (b - a) * (x - i as f64) as f32
    }

    /// The period in `n` samples, evenly spaced.
    pub fn points(&self, n: usize) -> Vec<f32> {
        (0..n).map(|i| self.at(i as f64 / n as f64)).collect()
    }
}

/// What a burst is.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum BurstKind {
    /// So many periods of the signal.
    #[default]
    Cycles,
    /// The signal for so long.
    Gate,
    /// No signal: one edge each time it is fired, up and down in turn.
    Edge,
}

impl BurstKind {
    pub const ALL: [BurstKind; 3] = [BurstKind::Cycles, BurstKind::Gate, BurstKind::Edge];

    pub fn label(self) -> &'static str {
        match self {
            BurstKind::Cycles => "Cycles",
            BurstKind::Gate => "Gate",
            BurstKind::Edge => "Single edge",
        }
    }
}

/// The signal in pieces, with its middle held between them.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Burst {
    pub kind: BurstKind,
    pub cycles: u32,
    /// Seconds a gate is open.
    pub width: f64,
    /// Seconds from one burst to the next.
    pub period: f64,
    /// One burst each time it is fired, not every period.
    pub once: bool,
}

impl Default for Burst {
    fn default() -> Self {
        Burst { kind: BurstKind::Cycles, cycles: 5, width: 2e-3, period: 10e-3, once: false }
    }
}

impl Burst {
    /// It waits to be fired.
    pub fn waits(&self) -> bool {
        self.once || self.kind == BurstKind::Edge
    }
}

/// How a signal is changed by a second, slower one.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum ModKind {
    /// The size follows a sine.
    #[default]
    Am,
    /// The frequency follows a sine.
    Fm,
    /// Keyed between two frequencies.
    Fsk,
    /// Keyed between two phases.
    Psk,
    /// Keyed on and off.
    Ask,
}

impl ModKind {
    pub const ALL: [ModKind; 5] = [ModKind::Am, ModKind::Fm, ModKind::Fsk, ModKind::Psk, ModKind::Ask];

    pub fn label(self) -> &'static str {
        match self {
            ModKind::Am => "AM",
            ModKind::Fm => "FM",
            ModKind::Fsk => "FSK",
            ModKind::Psk => "PSK",
            ModKind::Ask => "ASK",
        }
    }
}

/// Modulation of a periodic signal. Each kind uses its own value.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Modulation {
    pub kind: ModKind,
    /// Times a second the sine goes round, or the key goes down and up again.
    pub rate: f64,
    /// AM's depth in percent; the level is the peak.
    pub depth: f64,
    /// FM's deviation either way, in hertz.
    pub deviation: f64,
    /// FSK's other frequency.
    pub other: f64,
    /// PSK's shift in degrees.
    pub shift: f64,
}

impl Default for Modulation {
    fn default() -> Self {
        Modulation { kind: ModKind::Am, rate: 100.0, depth: 50.0, deviation: 200.0, other: 2000.0, shift: 180.0 }
    }
}

/// One step of a sequence; shape and offset are the signal's.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Step {
    pub hz: f64,
    pub level: f64,
    /// Seconds it lasts.
    pub dwell: f64,
}

impl Default for Step {
    fn default() -> Self {
        Step { hz: 1000.0, level: 1.0, dwell: 1.0 }
    }
}

/// Most steps a generator takes.
pub const MOST_STEPS: usize = 64;

/// What a source is to put out. Voltages are in the unit of the source (volts peak to
/// peak; for the sound output, parts of full scale in percent); what a shape or a
/// source has not got is left alone.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Signal {
    pub shape: Shape,
    pub hz: f64,
    pub level: f64,
    /// The middle of the signal, and the voltage of `Dc`.
    pub offset: f64,
    /// A square's high part, in percent.
    pub duty: f64,
    /// A pulse's high time, in seconds.
    pub width: f64,
    /// A pulse's rise and fall times, in seconds.
    pub rise: f64,
    pub fall: f64,
    /// Degrees the second output is ahead of the first.
    pub phase: f64,
    /// Noise added, and a sine added with its frequency.
    pub noise: f64,
    pub hum: f64,
    pub hum_hz: f64,
    /// A short spike added, this high, every so many seconds.
    pub spike: f64,
    pub every: f64,
    /// Seconds over which a change of level is made; 0 at once.
    pub glide: f64,
    pub burst: Option<Burst>,
    pub modulation: Option<Modulation>,
}

impl Default for Signal {
    fn default() -> Self {
        Signal {
            shape: Shape::default(),
            hz: 1000.0,
            level: 1.0,
            offset: 0.0,
            duty: 50.0,
            width: 100e-6,
            rise: 16.8e-9,
            fall: 16.8e-9,
            phase: 0.0,
            noise: 0.0,
            hum: 0.0,
            hum_hz: 50.0,
            spike: 0.0,
            every: 1.0,
            glide: 0.0,
            burst: None,
            modulation: None,
        }
    }
}

impl Signal {
    /// A square's or a pulse's high part, in percent.
    pub fn high_percent(&self) -> f64 {
        match self.shape {
            Shape::Pulse => (self.width * self.hz * 100.0).clamp(0.1, 99.9),
            _ => self.duty.clamp(0.1, 99.9),
        }
    }

    /// Something is added to the shape.
    pub fn disturbed(&self) -> bool {
        self.noise > 0.0 || self.hum > 0.0 || self.spike != 0.0
    }
}

/// A generator, as a sweep or the window sets it.
pub trait Source {
    /// Put out `signal`. Returns the frequency set, or the one asked for where the
    /// shape has none.
    fn set(&mut self, signal: &Signal) -> Result<f64, String>;
    fn off(&mut self) -> Result<(), String>;
    /// Go through the steps by its own clock, over and over with `repeat`, else holding
    /// the last. `signal` gives the shape and the rest.
    fn sequence(&mut self, _signal: &Signal, _steps: &[Step], _repeat: bool) -> Result<(), String> {
        Err("this generator cannot time steps itself".into())
    }
    /// Play `wave` over and over, `signal.hz` times a second, with the signal's level
    /// and offset. Returns the frequency set.
    fn arbitrary(&mut self, _signal: &Signal, _wave: &Wave) -> Result<f64, String> {
        Err("this generator cannot play a wave of your own".into())
    }
    /// Put out a digital pattern over and over. Returns its bit rate.
    fn pattern(&mut self, _signal: &Signal, _pattern: &pattern::Pattern) -> Result<f64, String> {
        Err("this generator cannot play patterns".into())
    }
    /// Start the burst that waits, or make the edge.
    fn fire(&mut self) -> Result<(), String> {
        Err("this generator cannot be fired".into())
    }
}

#[cfg(test)]
mod fake {
    use crate::lock::Locked;
    use std::collections::VecDeque;
    use std::io::{ErrorKind, Read, Write};
    use std::sync::{Arc, Mutex};

    use crate::clock::Clock;
    use crate::link::stream::StreamLink;

    /// A generator on the other end of a byte stream: keeps the lines written and
    /// answers each (with `asks`, only those ending in `?`, as SCPI has it) with the
    /// next reply, in small pieces as a serial port delivers them.
    pub struct Fake {
        sent: Arc<Mutex<Vec<String>>>,
        replies: VecDeque<&'static str>,
        pending: Vec<u8>,
        asks: bool,
    }

    pub type Sent = Arc<Mutex<Vec<String>>>;

    pub fn link(replies: &[&'static str], asks: bool, clock: Arc<dyn Clock>) -> (StreamLink<Fake>, Sent) {
        let sent: Sent = Default::default();
        let fake = Fake { sent: sent.clone(), replies: replies.iter().copied().collect(), pending: Vec::new(), asks };
        (StreamLink::new(fake, clock, "fake"), sent)
    }

    impl Read for Fake {
        fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
            if self.pending.is_empty() {
                return Err(ErrorKind::TimedOut.into());
            }
            let n = self.pending.len().min(3).min(buffer.len());
            buffer[..n].copy_from_slice(&self.pending[..n]);
            self.pending.drain(..n);
            Ok(n)
        }
    }

    impl Write for Fake {
        fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
            let line = String::from_utf8_lossy(data).into_owned();
            if !self.asks || line.trim_end().ends_with('?') {
                self.pending.extend(self.replies.pop_front().unwrap_or_default().bytes());
            }
            self.sent.locked().push(line);
            Ok(data.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
}

#[cfg(test)]
mod wave_tests {
    use super::*;

    #[test]
    fn a_wave_fills_minus_one_to_one_and_wraps() {
        let w = Wave::new(&[2.0, 4.0, 6.0, 4.0], 1e-3).unwrap();
        assert_eq!(w.samples, [-1.0, 0.0, 1.0, 0.0]);
        assert!((w.seconds() - 4e-3).abs() < 1e-12);
        assert_eq!(w.at(0.5), 1.0);
        assert_eq!(w.at(1.5), 1.0);
        assert_eq!(w.at(0.125), -0.5);
        // Between the last sample and the first.
        assert_eq!(w.at(0.875), -0.5);
        assert_eq!(w.points(8), [-1.0, -0.5, 0.0, 0.5, 1.0, 0.5, 0.0, -0.5]);
        assert!(Wave::new(&[1.0, 1.0, 1.0], 1.0).is_err());
        assert!(Wave::new(&[1.0], 1.0).is_err());
        assert!(Wave::new(&[1.0, 2.0], 0.0).is_err());
        assert_eq!(Wave::new(&[0.0, f32::NAN, 1.0], 1.0).unwrap().samples.len(), 2);
    }
}
