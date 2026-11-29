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
            let v1 = 3.3 * square(t) + 0.012 * self.gauss();
            let v2 = 2.5 * rc_response(t - delay) + 0.010 * self.gauss();
            out[0].push(v1);
            out[1].push(v2);
        }
        let mut res = [Vec::new(), Vec::new()];
        for c in 0..2 {
            let cs = &s.ch[c];
            let mean = out[c].iter().sum::<f64>() / n.max(1) as f64;
            let vdiv = cs.vdiv();
            res[c] = out[c]
                .iter()
                .map(|&v| {
                    let v = match cs.coupling {
                        Coupling::DC => v,
                        Coupling::AC => v - mean,
                        Coupling::GND => 0.0,
                    };
                    let v = v * cs.sign() * cs.units_per_volt();
                    // Quantise like an 8-bit ADC with the position offset applied in front of it.
                    let counts =
                        (v / vdiv * COUNTS_PER_DIV + cs.offset_div * COUNTS_PER_DIV).round().clamp(-127.0, 127.0);
                    ((counts - cs.offset_div * COUNTS_PER_DIV) / COUNTS_PER_DIV * vdiv) as f32
                })
                .collect();
        }
        res
    }
}

fn square(t: f64) -> f64 {
    let x = t.rem_euclid(PERIOD);
    let half = PERIOD / 2.0;
    if x < half { (x / RISE).min(1.0) } else { 1.0 - ((x - half) / RISE).min(1.0) }
}

fn rc_response(t: f64) -> f64 {
    let x = t.rem_euclid(PERIOD);
    let half = PERIOD / 2.0;
    if x < half { 1.0 - (-x / TAU).exp() } else { (-(x - half) / TAU).exp() }
}
