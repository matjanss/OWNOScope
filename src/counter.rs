//! A frequency counter made in software: a straight line through the times of the
//! edges of a capture, finer than the reading from the first and last edge, and the
//! mean of that over the captures of a gate time. Pure, tested.

use std::collections::VecDeque;

use crate::measure::edges;
use crate::settings::Slope;

/// A frequency and how far it may be off by the scatter of what it was made from.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Reading {
    pub hz: f64,
    /// One standard deviation, in hertz.
    pub sigma: f64,
    /// Whole periods it was measured over.
    pub periods: u64,
}

/// An edge is not placed better than this part of a sample, whatever the fit says:
/// the interpolation between two samples is not that exact.
const FINEST: f64 = 0.02;

/// The frequency of one stretch of samples, `dt` apart, with a swing of at least
/// `min_swing`.
pub fn count(d: &[f32], dt: f64, min_swing: f64) -> Result<Reading, &'static str> {
    const NONE: &str = "No signal.";
    let (lo, hi) = d.iter().fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
    let swing = (hi - lo) as f64;
    if d.len() < 2 || swing.is_nan() || swing < min_swing.max(1e-9) {
        return Err(NONE);
    }
    let middle = (hi + lo) as f64 / 2.0;
    // The rising and the falling edges each lie on a line of their own, with the same
    // slope: the period.
    let groups = [Slope::Rising, Slope::Falling].map(|s| edges(d, 0.0, dt, middle, swing * 0.1, s));
    let longest = groups.iter().max_by_key(|g| g.len()).filter(|g| g.len() >= 3);
    let longest = longest.ok_or("Too few periods: choose a slower timebase.")?;
    let mut gaps: Vec<f64> = longest.windows(2).map(|w| w[1] - w[0]).collect();
    let half = gaps.len() / 2;
    let rough = *gaps.select_nth_unstable_by(half, f64::total_cmp).1;
    // Sums of squares and products around each group's own means.
    let (mut xx, mut xy, mut yy) = (0.0, 0.0, 0.0);
    let (mut points, mut lines, mut periods) = (0, 0, 0);
    for g in groups.iter().filter(|g| g.len() >= 2) {
        if g.windows(2).any(|w| ((w[1] - w[0]) / rough - 1.0).abs() > 0.25) {
            return Err("The edges are not evenly spaced.");
        }
        let n = g.len() as f64;
        let (mean_k, mean_t) = ((n - 1.0) / 2.0, g.iter().sum::<f64>() / n);
        for (k, &t) in g.iter().enumerate() {
            let (x, y) = (k as f64 - mean_k, t - mean_t);
            xx += x * x;
            xy += x * y;
            yy += y * y;
        }
        points += g.len();
        lines += 1;
        periods = periods.max(g.len() as u64 - 1);
    }
    let period = xy / xx;
    if period.is_nan() || period <= 0.0 {
        return Err(NONE);
    }
    let residue = (yy - period * xy).max(0.0);
    let free = points.saturating_sub(lines + 1).max(1);
    let scatter = (residue / free as f64).max((FINEST * dt).powi(2));
    let sigma = (scatter / xx).sqrt();
    Ok(Reading { hz: 1.0 / period, sigma: sigma / (period * period), periods })
}

/// The readings of the last gate time, taken together.
#[derive(Default)]
pub struct Counter {
    readings: VecDeque<(f64, Reading)>,
}

/// What the counter shows.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Total {
    pub hz: f64,
    pub sigma: f64,
    pub captures: usize,
    pub periods: u64,
}

impl Counter {
    pub fn clear(&mut self) {
        self.readings.clear();
    }

    /// Add the reading of a capture taken at `time` seconds, keeping those of the
    /// last `gate` seconds. A frequency that has plainly changed starts again.
    pub fn add(&mut self, time: f64, r: Reading, gate: f64) {
        if let Some(t) = self.total()
            && (r.hz - t.hz).abs() > (10.0 * (r.sigma + t.sigma)).max(1e-3 * t.hz)
        {
            self.clear();
        }
        self.readings.push_back((time, r));
        while self.readings.front().is_some_and(|&(t, _)| time - t > gate || time < t) {
            self.readings.pop_front();
        }
    }

    /// The mean, each reading counted by how sure it is.
    pub fn total(&self) -> Option<Total> {
        let weight = |r: &Reading| 1.0 / r.sigma.max(1e-12).powi(2);
        let sum: f64 = self.readings.iter().map(|(_, r)| weight(r)).sum();
        if self.readings.is_empty() {
            return None;
        }
        let hz = self.readings.iter().map(|(_, r)| weight(r) * r.hz).sum::<f64>() / sum;
        let n = self.readings.len();
        // The captures may scatter more than each one's edges say.
        let between = self.readings.iter().map(|(_, r)| weight(r) * (r.hz - hz).powi(2)).sum::<f64>() / sum;
        let between = if n > 1 { (between / (n - 1) as f64).sqrt() } else { 0.0 };
        Some(Total {
            hz,
            sigma: (1.0 / sum).sqrt().max(between),
            captures: n,
            periods: self.readings.iter().map(|(_, r)| r.periods).sum(),
        })
    }
}

/// A frequency written out to the digit its uncertainty reaches, in groups of three.
pub fn text(hz: f64, sigma: f64) -> String {
    let (unit, scale) = match hz {
        f if f >= 1e6 => ("MHz", 1e6),
        f if f >= 1e3 => ("kHz", 1e3),
        _ => ("Hz", 1.0),
    };
    let decimals = (-(sigma.max(1e-9) / scale).log10().floor()).clamp(0.0, 9.0) as usize;
    let number = format!("{:.decimals$}", hz / scale);
    let (whole, part) = number.split_once('.').unwrap_or((&number, ""));
    let mut out = whole.to_string();
    for (i, digit) in part.chars().enumerate() {
        if i % 3 == 0 {
            out.push(if i == 0 { '.' } else { ' ' });
        }
        out.push(digit);
    }
    format!("{out} {unit}")
}

#[cfg(test)]
mod tests {
    use std::f64::consts::TAU;

    use super::*;

    const DT: f64 = 1e-6;

    fn square(hz: f64, phase: f64, noise: f64) -> Vec<f32> {
        let mut seed = 12345u64 + (phase * 1e6) as u64;
        (0..5000)
            .map(|i| {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                let n = ((seed % 2001) as f64 / 1000.0 - 1.0) * noise;
                // Rounded edges, so that there are samples on the way.
                ((3.0 * (TAU * (hz * i as f64 * DT + phase)).sin()).clamp(-1.0, 1.0) + n) as f32
            })
            .collect()
    }

    #[test]
    fn counts_finer_than_a_sample() {
        for hz in [1234.567, 7000.3, 31_415.9] {
            let r = count(&square(hz, 0.13, 0.002), DT, 0.1).unwrap();
            assert!((r.hz - hz).abs() < 5.0 * r.sigma, "{hz}: {r:?}");
            assert!(r.sigma < 2e-5 * hz, "{hz}: {r:?}");
            assert!((5000.0 * DT * hz) as u64 - r.periods <= 1, "{hz}: {r:?}");
        }
        assert!(count(&[0.0; 100], DT, 0.1).is_err());
        assert!(count(&square(300.0, 0.0, 0.0), DT, 0.1).is_err());
        // A burst has a gap.
        let mut d = square(5000.0, 0.0, 0.0);
        d[1000..2000].fill(0.0);
        assert!(count(&d, DT, 0.1).is_err());
    }

    #[test]
    fn the_gate_sharpens_the_reading_and_follows_a_change() {
        let hz = 4321.09;
        let mut c = Counter::default();
        let one = count(&square(hz, 0.0, 0.05), DT, 0.1).unwrap();
        for i in 0..40 {
            c.add(i as f64 * 0.05, count(&square(hz, i as f64 * 0.173, 0.05), DT, 0.1).unwrap(), 1.0);
        }
        let t = c.total().unwrap();
        assert_eq!(t.captures, 21);
        assert!((t.hz - hz).abs() < one.sigma && t.sigma < one.sigma / 2.0, "{t:?} {one:?}");
        c.add(2.0, count(&square(5000.0, 0.0, 0.0), DT, 0.1).unwrap(), 1.0);
        assert!(c.total().is_some_and(|t| t.captures == 1 && (t.hz - 5000.0).abs() < 1.0));
        assert!(Counter::default().total().is_none());
    }

    #[test]
    fn written_to_the_digit_that_is_known() {
        assert_eq!(text(1_000.012_34, 0.002), "1.000 012 kHz");
        assert_eq!(text(12_345_678.9, 300.0), "12.345 7 MHz");
        assert_eq!(text(50.0123, 0.5), "50.0 Hz");
        assert_eq!(text(50.0, 20.0), "50 Hz");
    }
}
