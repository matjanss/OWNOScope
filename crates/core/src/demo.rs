//! Built-in demo signal so the app is usable (and testable) without the scope.
//!
//! CH1: 1 kHz, 0..3.3 V logic square wave with a fast edge.
//! CH2: the "response" — the same pulse train delayed by ~230 us (with a little
//! jitter) and smoothed by an RC filter, 0..2.5 V.
//!
//! A window that this says little to gets a signal of its own (`Scene`).
//!
//! The signals are at the scope's input; `scope::DemoScope` is the scope that reads
//! them, a VDS1022 that is not there.

pub mod scope;

use std::f64::consts::TAU as TURN;

use ownoscope_instruments::scope::setup::{self, Coupling};

use crate::settings::COUNTS_PER_DIV as STEPS_PER_DIV;
#[cfg(test)]
use crate::settings::Settings;

/// What the demo signal shows: the standard pair, or something for one of the windows.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Scene {
    #[default]
    Standard,
    /// A tone that steps from frequency to frequency.
    Spectrogram,
    /// Serial data of random bits at 100 kbit/s.
    Eye,
    /// 20 kHz with edges that come early and late.
    Jitter,
    /// 50 Hz mains on CH1, on CH2 a current that lags and is distorted.
    Power,
    /// A square wave, and the same through a 3 kHz low-pass.
    Bode,
    /// 12.5 kHz.
    Counter,
    /// A probe that goes from under- to over-compensated and back.
    Probe,
    /// The square wave with a glitch now and then, for the mask test.
    Mask,
    /// Short pulses and runts among the square wave's periods.
    Search,
    /// Frequency and amplitude that wander, for trend and logger.
    Drift,
    /// "Hello!" at 9600 baud on CH1, "OWNO" on CH2.
    Uart,
    /// SCL on CH1, SDA on CH2.
    I2c,
    /// Clock on CH1, data on CH2.
    Spi,
}

/// The signals, in volts at the scope's input.
pub struct Demo {
    rng: u64,
    t_offset: f64,
    captures: u64,
}

const PERIOD: f64 = 1e-3;
const RISE: f64 = 40e-9;
const DELAY: f64 = 230e-6;
const JITTER: f64 = 6e-6;
const TAU: f64 = 15e-6;
/// The slow signal of roll mode: the same shapes, one period in two seconds.
const SLOW_PERIOD: f64 = 2.0;
const SLOW_DELAY: f64 = 0.23;
const SLOW_TAU: f64 = 0.1;

impl Default for Demo {
    fn default() -> Self {
        Self::new()
    }
}

impl Demo {
    pub fn new() -> Self {
        Demo { rng: 0x9E3779B97F4A7C15, t_offset: 0.0, captures: 0 }
    }

    fn rand(&mut self) -> f64 {
        // xorshift64*
        self.rng ^= self.rng >> 12;
        self.rng ^= self.rng << 25;
        self.rng ^= self.rng >> 27;
        let v = self.rng.wrapping_mul(0x2545F4914F6CDD1D);
        (v >> 11) as f64 / (1u64 << 53) as f64
    }

    fn gauss(&mut self) -> f64 {
        // Sum of uniforms: cheap, good enough for noise.
        (0..4).map(|_| self.rand()).sum::<f64>() - 2.0
    }

    /// A capture of `n` samples per channel at `rate`, `elapsed` seconds after the
    /// demo began. `trigger` is the sample where the capture is expected to trigger:
    /// messages of a bus begin there.
    pub fn capture(&mut self, rate: f64, n: usize, scene: Scene, trigger: f64, elapsed: f64) -> Volts {
        let dt = 1.0 / rate;
        // Random start time so the software trigger has real work to do.
        self.t_offset = (self.t_offset + 0.37 * PERIOD + self.rand() * PERIOD) % (100.0 * PERIOD);
        let delay = DELAY + JITTER * self.gauss();
        self.captures += 1;
        let mut out = [Vec::with_capacity(n), Vec::with_capacity(n)];
        for i in 0..n {
            let t = self.t_offset + i as f64 * dt;
            let since = (i as f64 - trigger) * dt;
            let [v1, v2] = signal(scene, Moment { t, since, delay, elapsed, captures: self.captures });
            out[0].push(v1 + 0.012 * self.gauss());
            out[1].push(v2 + 0.010 * self.gauss());
        }
        Volts::with_means(out)
    }

    /// A capture as the program shows it with these settings, for tests that do
    /// without a capture thread.
    #[cfg(test)]
    pub fn shown(&mut self, s: &Settings, n: usize, scene: Scene, trigger: f64) -> [Vec<f32>; 2] {
        let volts = self.capture(s.sample_rate(), n, scene, trigger, 0.0);
        [volts.shown(s, 0), volts.shown(s, 1)]
    }

    /// `n` samples of a scene's signal from sample number `first` on, for reading
    /// without gaps. A sample is the same however often it is asked for.
    pub fn stream(&self, rate: f64, scene: Scene, first: u64, n: usize, elapsed: f64) -> Volts {
        let dt = 1.0 / rate;
        let mut out = [Vec::with_capacity(n), Vec::with_capacity(n)];
        for i in first..first + n as u64 {
            let t = i as f64 * dt;
            let moment = Moment { t, since: t, delay: DELAY, elapsed, captures: (t / PERIOD) as u64 };
            for (c, v) in signal(scene, moment).into_iter().enumerate() {
                out[c].push(v + 0.01 * noise(i * 2 + c as u64));
            }
        }
        Volts::with_means(out)
    }

    /// `n` samples of the slow signal from sample number `first` on, for roll mode.
    /// A sample is the same however often it is asked for.
    pub fn roll(&self, rate: f64, first: u64, n: usize) -> Volts {
        let dt = 1.0 / rate;
        let volts = std::array::from_fn(|c| {
            (first..first + n as u64)
                .map(|i| {
                    let t = i as f64 * dt;
                    let v = match c {
                        0 => 3.3 * square(t, SLOW_PERIOD),
                        _ => 2.5 * rc_response(t - SLOW_DELAY, SLOW_PERIOD, SLOW_TAU),
                    };
                    v + 0.04 * noise(i * 2 + c as u64)
                })
                .collect()
        });
        // AC coupling takes away the mean of the whole signal, not of what is shown.
        Volts { volts, mean: [1.65, 1.25] }
    }
}

/// Both inputs' volts, and for each the part AC coupling takes away.
pub struct Volts {
    pub volts: [Vec<f64>; 2],
    pub mean: [f64; 2],
}

impl Volts {
    fn with_means(volts: [Vec<f64>; 2]) -> Volts {
        let mean = std::array::from_fn(|c| volts[c].iter().sum::<f64>() / volts[c].len().max(1) as f64);
        Volts { volts, mean }
    }

    /// What the converter of channel `c` reads of them, set up as `ch`: eight bits,
    /// 25 steps a division, as the VDS1022 does.
    pub fn steps(&self, c: usize, ch: &setup::Channel) -> Vec<i16> {
        // The demo has two signals. A third and a fourth input, for trying the window
        // with more channels (`OWNOSCOPE_DEMO_CHANNELS`), see them again, later and smaller.
        let (from, shift, gain) = match c {
            0 | 1 => (c, 0, 1.0),
            2 => (0, self.volts[0].len() / 7, 0.6),
            _ => (1, self.volts[1].len() / 9, 0.5),
        };
        let own = &self.volts[from];
        (0..own.len())
            .map(|i| gain * own[(i + shift) % own.len()])
            .map(|v| {
                let v = match ch.coupling {
                    Coupling::DC => v,
                    Coupling::AC => v - self.mean[from] * gain,
                    Coupling::Ground => 0.0,
                };
                (ch.divisions(v) * STEPS_PER_DIV).round().clamp(-127.0, 127.0) as i16
            })
            .collect()
    }

    /// Channel `c` as the program shows it with these settings, for tests and
    /// pictures that do without a capture thread.
    #[cfg(test)]
    pub fn shown(&self, s: &Settings, c: usize) -> Vec<f32> {
        let setup = crate::setup::setup(s);
        let ch = &setup.channels[c];
        let (per_step, scale) = (ch.volts_per_div / STEPS_PER_DIV, s.ch[c].sign() * s.ch[c].scale());
        self.steps(c, ch).iter().map(|&x| ((x as f64 * per_step + ch.offset) * scale) as f32).collect()
    }
}

/// What a sample of a scene is made of.
#[derive(Clone, Copy)]
struct Moment {
    /// Time of the sample; a capture starts anywhere in it.
    t: f64,
    /// Time from where the capture is expected to trigger.
    since: f64,
    /// How far CH2 lags behind CH1 in the standard pair.
    delay: f64,
    /// Seconds since the program started, and the number of this capture.
    elapsed: f64,
    captures: u64,
}

/// The voltages on the two inputs at a moment of a scene, without noise.
fn signal(scene: Scene, m: Moment) -> [f64; 2] {
    let Moment { t, since, delay, elapsed, captures } = m;
    let response = || 2.5 * rc_response(t - delay, PERIOD, TAU);
    match scene {
        Scene::Standard => [3.3 * square(t, PERIOD), response()],
        Scene::Spectrogram => {
            const TONES: [f64; 6] = [500.0, 1000.0, 2000.0, 4000.0, 8000.0, 3000.0];
            let hz = TONES[(elapsed / 0.4) as usize % TONES.len()];
            [1.65 + 1.5 * (TURN * hz * t).sin(), response()]
        }
        Scene::Eye => {
            const BIT: f64 = 10e-6;
            // Each edge a little early or late, and not a step.
            let level = |t: f64| {
                let k = (t / BIT).round();
                let at = t - k * BIT - 0.3e-6 * noise(k as i64 as u64);
                let bit = |k: f64| (noise((k as i64 as u64).wrapping_add(7777)) > 0.0) as u8 as f64;
                let part = (at / 1.2e-6 + 0.5).clamp(0.0, 1.0);
                3.3 * (bit(k - 1.0) + (bit(k) - bit(k - 1.0)) * part)
            };
            [level(t), 0.75 * level(t - 1e-6)]
        }
        Scene::Jitter => {
            let edge = |t: f64| (t / 25e-6).round() as i64 as u64;
            let v = 3.3 * square(t + 300e-9 * noise(edge(t)), 50e-6);
            [v, 3.3 * square(t - 5e-6, 50e-6)]
        }
        Scene::Power => {
            let a = TURN * 50.0 * t;
            let volts = 1.8 * a.sin() + 0.06 * (3.0 * a).sin();
            let amps = 0.9 * (a - 0.5).sin() + 0.25 * (3.0 * a - 1.0).sin() + 0.1 * (5.0 * a).sin();
            [volts, amps]
        }
        Scene::Bode => [3.3 * square(t, PERIOD), 3.3 * rc_response(t, PERIOD, 53e-6)],
        Scene::Counter => [3.3 * square(t, 80e-6), 3.3 * square(t - 10e-6, 80e-6)],
        Scene::Probe => {
            // Turned from one side to the other and back in 20 s.
            let error = 0.15 * (TURN * elapsed / 20.0).sin();
            let x = t.rem_euclid(PERIOD / 2.0);
            let sign = if t.rem_euclid(PERIOD) < PERIOD / 2.0 { 1.0 } else { -1.0 };
            let v = 3.3 * (square(t, PERIOD) + sign * error * (-x / 60e-6).exp());
            [v, v]
        }
        Scene::Mask => {
            // Every fortieth capture has a spike a quarter of a period after the edge.
            let spike = captures.is_multiple_of(40) && (since - PERIOD / 4.0).abs() < 15e-6;
            [3.3 * square(t, PERIOD) - if spike { 1.5 } else { 0.0 }, response()]
        }
        Scene::Search => {
            let period = (t / PERIOD).floor() as i64 as u64;
            let x = t.rem_euclid(PERIOD) - 0.75 * PERIOD;
            let mut v = 3.3 * square(t, PERIOD);
            // In the low half of some periods: a short pulse, or one that stays low.
            if x.abs() < 15e-6 {
                match noise(period) {
                    r if r > 0.35 => v = 3.3,
                    r if r < -0.35 => v = 1.4,
                    _ => {}
                }
            }
            [v, response()]
        }
        Scene::Drift => {
            let faster = 1.0 + 0.03 * (TURN * elapsed / 15.0).sin();
            let taller = 1.0 + 0.05 * (TURN * elapsed / 23.0).sin();
            let period = PERIOD / faster;
            [3.3 * taller * square(t, period), 2.5 * rc_response(t - delay, period, TAU)]
        }
        Scene::Uart => {
            let t = since.rem_euclid(20e-3);
            [3.3 * serial(t, b"Hello!"), 3.3 * serial(t, b"OWNO")]
        }
        Scene::I2c => i2c(since.rem_euclid(2e-3), &[0xA0, 0x00, 0xA5, 0xFF]).map(|v| 3.3 * v),
        Scene::Spi => spi(since.rem_euclid(2e-3), &[0xA5, 0x3C, 0x0F]).map(|v| 3.3 * v),
    }
}

/// A serial line (8N1, 9600 baud) that sends `bytes` from time zero on: 1 when idle.
fn serial(t: f64, bytes: &[u8]) -> f64 {
    let bit = (t * 9600.0) as usize;
    let Some(&byte) = bytes.get(bit / 10) else { return 1.0 };
    match bit % 10 {
        0 => 0.0,
        9 => 1.0,
        i => (byte >> (i - 1) & 1) as f64,
    }
}

/// SCL and SDA of an I2C bus at 100 kHz that writes `bytes` (the address first), each
/// acknowledged, from time zero on.
fn i2c(t: f64, bytes: &[u8]) -> [f64; 2] {
    // In quarters of a bit: the start, nine bits a byte, the stop.
    let q = (t / 2.5e-6) as usize;
    let bits = bytes.len() * 9;
    if q < 4 {
        return [1.0, if q < 2 { 1.0 } else { 0.0 }];
    }
    let (n, part) = ((q - 4) / 4, (q - 4) % 4);
    let clock = if part == 1 || part == 2 { 1.0 } else { 0.0 };
    if n < bits {
        let data = match n % 9 {
            8 => 0,
            i => bytes[n / 9] >> (7 - i) & 1,
        };
        [clock, data as f64]
    } else if n == bits {
        // SDA rises while SCL is high.
        [if part >= 1 { 1.0 } else { 0.0 }, if part >= 3 { 1.0 } else { 0.0 }]
    } else {
        [1.0, 1.0]
    }
}

/// Clock and data of an SPI bus at 100 kHz, mode 0, most significant bit first.
fn spi(t: f64, bytes: &[u8]) -> [f64; 2] {
    // In halves of a bit, with a pause of four bits between the bytes.
    let half = (t / 5e-6) as usize;
    let (byte, at) = (half / 24, half % 24);
    match bytes.get(byte) {
        Some(&v) if at < 16 => [(at % 2) as f64, (v >> (7 - at / 2) & 1) as f64],
        _ => [0.0, 0.0],
    }
}

/// A number from -0.5 to 0.5 that looks random and belongs to `i`.
fn noise(i: u64) -> f64 {
    let x = i.wrapping_add(1).wrapping_mul(0x9E3779B97F4A7C15);
    let x = (x ^ (x >> 29)).wrapping_mul(0xBF58476D1CE4E5B9);
    ((x ^ (x >> 32)) >> 11) as f64 / (1u64 << 53) as f64 - 0.5
}

fn square(t: f64, period: f64) -> f64 {
    let x = t.rem_euclid(period);
    let half = period / 2.0;
    if x < half { (x / RISE).min(1.0) } else { 1.0 - ((x - half) / RISE).min(1.0) }
}

fn rc_response(t: f64, period: f64, tau: f64) -> f64 {
    let x = t.rem_euclid(period);
    let half = period / 2.0;
    if x < half { 1.0 - (-x / tau).exp() } else { (-(x - half) / tau).exp() }
}
