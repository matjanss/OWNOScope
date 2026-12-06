//! Takes a probe's or cable's frequency response out of a channel again, from a curve
//! measured with the Bode plot: CH1 on the signal itself, CH2 behind the probe or
//! cable. Pure, tested.

use serde::{Deserialize, Serialize};

use crate::bode::{self, Point};
use crate::spectrum;

/// The most a frequency is raised or lowered, in dB: beyond this only noise would be
/// raised.
pub const MOST_DB: f64 = 30.0;

/// A measured response: gain against that at its lowest frequency, and phase.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Correction {
    /// Frequency in hertz, gain in dB and phase in degrees, by rising frequency.
    points: Vec<[f64; 3]>,
}

impl Correction {
    /// From the points of a Bode plot. At least two are needed. The gain at the lowest
    /// frequency counts as right: the probe ratio is not part of the response.
    pub fn new(points: &[Point]) -> Option<Correction> {
        let mut good: Vec<Point> =
            points.iter().copied().filter(|p| p.hz > 0.0 && p.gain_db.is_finite() && p.phase_deg.is_finite()).collect();
        good.sort_by(|a, b| a.hz.total_cmp(&b.hz));
        good.dedup_by(|a, b| a.hz <= b.hz * 1.000_001);
        if good.len() < 2 {
            return None;
        }
        let reference = good[0].gain_db;
        let phases = bode::unwrapped(&good);
        let points = good.iter().zip(phases).map(|(p, deg)| [p.hz, p.gain_db - reference, deg]).collect();
        Some(Correction { points })
    }

    /// From a file saved by the Bode plot.
    pub fn from_csv(text: &str) -> Result<Correction, String> {
        let mut lines = text.lines();
        if !lines.next().is_some_and(|l| l.trim().starts_with("frequency_Hz,gain_dB,phase_deg")) {
            return Err("not a file saved by the Bode plot".into());
        }
        let mut points = Vec::new();
        for (i, line) in lines.enumerate().filter(|(_, l)| !l.trim().is_empty()) {
            let mut fields = line.split(',').map(|f| f.trim().parse::<f64>());
            let mut next = || fields.next().and_then(Result::ok).ok_or(format!("line {} is not a point", i + 2));
            points.push(Point { hz: next()?, gain_db: next()?, phase_deg: next()?, coherence: None });
        }
        Correction::new(&points).ok_or("fewer than two points".into())
    }

    /// Whether what was read from settings can be used.
    pub fn is_sound(&self) -> bool {
        self.points.len() >= 2
            && self.points.iter().all(|p| p.iter().all(|v| v.is_finite()) && p[0] > 0.0)
            && self.points.windows(2).all(|w| w[1][0] > w[0][0])
    }

    /// The lowest and highest frequency measured.
    pub fn range(&self) -> (f64, f64) {
        (self.points[0][0], self.points[self.points.len() - 1][0])
    }

    /// Gain in dB and phase in degrees at a frequency: straight between the points on
    /// a logarithmic scale, the phase falling to nothing towards 0 Hz below them, and
    /// the last point's values above them.
    pub fn at(&self, hz: f64) -> (f64, f64) {
        let (first, last) = (self.points[0], self.points[self.points.len() - 1]);
        if hz <= first[0] {
            return (first[1], first[2] * (hz / first[0]).max(0.0));
        }
        if hz >= last[0] {
            return (last[1], last[2]);
        }
        let i = self.points.partition_point(|p| p[0] < hz).max(1);
        let (a, b) = (self.points[i - 1], self.points[i]);
        let part = (hz / a[0]).ln() / (b[0] / a[0]).ln();
        (a[1] + (b[1] - a[1]) * part, a[2] + (b[2] - a[2]) * part)
    }

    /// Divide the response out of samples taken `dt` seconds apart.
    pub fn apply(&self, d: &mut [f32], dt: f64) {
        let n = d.len();
        if n < 2 || dt <= 0.0 {
            return;
        }
        // A transform takes the record to repeat. Behind it comes a bridge back to its
        // start, made of both ends mirrored, so that there is no step.
        let size = (2 * n).next_power_of_two();
        let sample = |i: usize| if d[i].is_finite() { d[i] as f64 } else { 0.0 };
        let mut re: Vec<f64> = (0..size)
            .map(|i| {
                if i < n {
                    return sample(i);
                }
                let part = (i - n + 1) as f64 / (size - n + 1) as f64;
                let w = 0.5 + 0.5 * (std::f64::consts::PI * part).cos();
                let after = sample((n - 1).saturating_sub(i - n + 1));
                let before = sample((size - i).min(n - 1));
                w * after + (1.0 - w) * before
            })
            .collect();
        let mut im = vec![0.0; size];
        spectrum::fft(&mut re, &mut im);
        for k in 0..=size / 2 {
            let (db, deg) = self.at(k as f64 / (size as f64 * dt));
            let gain = 10f64.powf(-db.clamp(-MOST_DB, MOST_DB) / 20.0);
            let (s, c) = (-deg).to_radians().sin_cos();
            let (a, b) = (re[k], im[k]);
            (re[k], im[k]) = (gain * (a * c - b * s), gain * (a * s + b * c));
            // The negative frequency mirrors it, which at both ends leaves no phase.
            if k == 0 || k == size / 2 {
                im[k] = 0.0;
            } else {
                (re[size - k], im[size - k]) = (re[k], -im[k]);
            }
        }
        // Backwards: the transform of the conjugate.
        im.iter_mut().for_each(|v| *v = -*v);
        spectrum::fft(&mut re, &mut im);
        for (x, v) in d.iter_mut().zip(re) {
            *x = (v / size as f64) as f32;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::f64::consts::TAU;

    use super::*;

    const DT: f64 = 1e-6;

    /// The response of a first-order low-pass at 20 kHz behind a ×10 divider.
    fn response(hz: f64) -> Point {
        let r = hz / 20e3;
        let gain_db = -20.0 - 10.0 * (1.0 + r * r).log10();
        Point { hz, gain_db, phase_deg: -r.atan().to_degrees(), coherence: None }
    }

    fn measured() -> Vec<Point> {
        bode::frequencies(100.0, 200e3, 30).into_iter().map(response).collect()
    }

    #[test]
    fn takes_a_low_pass_out_again() {
        let c = Correction::new(&measured()).unwrap();
        assert_eq!(c.range(), (100.0, 200e3));
        assert!(c.at(100.0).0.abs() < 1e-9 && c.at(10.0).0 == 0.0 && c.at(0.0).1 == 0.0);
        // Two tones with an offset, as they come out of the low-pass.
        let tones = [(2000.0, 1.0), (30_000.0, 0.5)];
        let wave = |i: usize, behind: bool| {
            let t = i as f64 * DT;
            0.7 + tones
                .iter()
                .map(|&(hz, a): &(f64, f64)| {
                    let p = response(hz);
                    let (g, deg) =
                        if behind { (10f64.powf((p.gain_db + 20.0) / 20.0), p.phase_deg) } else { (1.0, 0.0) };
                    a * g * (TAU * hz * t + deg.to_radians()).sin()
                })
                .sum::<f64>()
        };
        let mut d: Vec<f32> = (0..5000).map(|i| wave(i, true) as f32).collect();
        c.apply(&mut d, DT);
        // The ends feel the missing neighbours; the rest is as it was.
        let worst = (100..4900).map(|i| (d[i] as f64 - wave(i, false)).abs()).fold(0.0, f64::max);
        assert!(worst < 0.03, "{worst}");
    }

    #[test]
    fn a_flat_response_changes_nothing() {
        let flat = [100.0, 1e5].map(|hz| Point { hz, gain_db: -19.9, phase_deg: 0.0, coherence: None });
        let c = Correction::new(&flat).unwrap();
        let before: Vec<f32> = (0..1234).map(|i| if i % 100 < 50 { 1.0 } else { -2.0 }).collect();
        let mut d = before.clone();
        c.apply(&mut d, DT);
        assert!(d.iter().zip(&before).all(|(a, b)| (a - b).abs() < 1e-4));
    }

    #[test]
    fn reads_the_bode_plot_s_file() {
        let points = measured();
        let read = Correction::from_csv(&bode::csv(&points)).unwrap();
        let direct = Correction::new(&points).unwrap();
        for hz in [150.0, 5e3, 1e5] {
            assert!((read.at(hz).0 - direct.at(hz).0).abs() < 1e-3);
        }
        assert!(read.is_sound());
        assert!(Correction::from_csv("time,ch1\n1,2\n").is_err());
        assert!(Correction::from_csv("frequency_Hz,gain_dB,phase_deg,coherence\n100,0,0,\n").is_err());
        assert!(Correction::from_csv("frequency_Hz,gain_dB,phase_deg,coherence\nx,0,0,\n").is_err());
        assert!(Correction::new(&points[..1]).is_none());
    }
}
