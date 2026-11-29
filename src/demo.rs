//! Built-in demo signal so the app is usable (and testable) without the scope.
//!
//! CH1: 1 kHz, 0..3.3 V logic square wave with a fast edge.
//! CH2: the "response" — the same pulse train delayed by ~230 us (with a little
//! jitter) and smoothed by an RC filter, 0..2.5 V.

use crate::settings::{COUNTS_PER_DIV, Coupling, Settings};

pub struct Demo {
    rng: u64,
    t_offset: f64,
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

impl Demo {
    pub fn new() -> Self {
        Demo { rng: 0x9E3779B97F4A7C15, t_offset: 0.0 }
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

    /// Produce a raw capture of `n` samples per channel, in volts after the
    /// same 8-bit quantisation the real scope applies.
    pub fn capture(&mut self, s: &Settings, n: usize) -> [Vec<f32>; 2] {
        let dt = 1.0 / s.sample_rate();
        // Random start time so the software trigger has real work to do.
        self.t_offset = (self.t_offset + 0.37 * PERIOD + self.rand() * PERIOD) % (100.0 * PERIOD);
        let delay = DELAY + JITTER * self.gauss();
        let mut out = [Vec::with_capacity(n), Vec::with_capacity(n)];
        for i in 0..n {
            let t = self.t_offset + i as f64 * dt;
            let v1 = 3.3 * square(t, PERIOD) + 0.012 * self.gauss();
            let v2 = 2.5 * rc_response(t - delay, PERIOD, TAU) + 0.010 * self.gauss();
            out[0].push(v1);
            out[1].push(v2);
        }
        std::array::from_fn(|c| {
            let mean = out[c].iter().sum::<f64>() / n.max(1) as f64;
            out[c].iter().map(|&v| quantise(s, c, v, mean)).collect()
        })
    }

    /// `n` samples of the slow signal from sample number `first` on, for roll mode.
    /// A sample is the same however often it is asked for.
    pub fn roll(&self, s: &Settings, first: u64, n: usize) -> [Vec<f32>; 2] {
        let dt = 1.0 / s.sample_rate();
        std::array::from_fn(|c| {
            (first..first + n as u64)
                .map(|i| {
                    let t = i as f64 * dt;
                    let (v, mean) = if c == 0 {
                        (3.3 * square(t, SLOW_PERIOD), 1.65)
                    } else {
                        (2.5 * rc_response(t - SLOW_DELAY, SLOW_PERIOD, SLOW_TAU), 1.25)
                    };
                    quantise(s, c, v + 0.04 * noise(i * 2 + c as u64), mean)
                })
                .collect()
        })
    }
}

/// What the scope would read of a voltage `v` on channel `c`, with `mean` the part
/// AC coupling takes away: quantised like an 8-bit ADC with the position offset
/// applied in front of it.
fn quantise(s: &Settings, c: usize, v: f64, mean: f64) -> f32 {
    let cs = &s.ch[c];
    let v = match cs.coupling {
        Coupling::DC => v,
        Coupling::AC => v - mean,
        Coupling::GND => 0.0,
    };
    let v = v * cs.sign() * cs.units_per_volt();
    let vdiv = cs.vdiv();
    let counts = (v / vdiv * COUNTS_PER_DIV + cs.offset_div * COUNTS_PER_DIV).round().clamp(-127.0, 127.0);
    ((counts - cs.offset_div * COUNTS_PER_DIV) / COUNTS_PER_DIV * vdiv) as f32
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
