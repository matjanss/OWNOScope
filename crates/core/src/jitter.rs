//! Timing of one signal's edges over captures: periods, the change from one period to
//! the next, time interval error against a steady clock, and pulse widths.

pub mod breakdown;

use std::collections::VecDeque;

use crate::measure;
use crate::settings::Slope;

/// Values kept of each quantity.
pub const KEPT: usize = 100_000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Quantity {
    Period,
    CycleToCycle,
    Tie,
    HighWidth,
    LowWidth,
}

impl Quantity {
    pub const ALL: [Quantity; 5] =
        [Quantity::Period, Quantity::CycleToCycle, Quantity::Tie, Quantity::HighWidth, Quantity::LowWidth];

    pub fn label(self) -> &'static str {
        match self {
            Quantity::Period => "Period",
            Quantity::CycleToCycle => "Cycle to cycle",
            Quantity::Tie => "Time interval error",
            Quantity::HighWidth => "High width",
            Quantity::LowWidth => "Low width",
        }
    }
}

/// One quantity's values.
#[derive(Default, Clone, Copy, Debug)]
pub struct Summary {
    pub count: usize,
    pub mean: f64,
    /// Standard deviation: the RMS jitter.
    pub std: f64,
    pub min: f64,
    pub max: f64,
}

/// Values collected over captures.
#[derive(Default)]
pub struct Jitter {
    values: [VecDeque<f64>; Quantity::ALL.len()],
    pub captures: u32,
}

impl Jitter {
    /// Add a capture: edges of the kind `slope` mark the periods. The level lies in
    /// the middle of the swing, which has to reach `min_swing`.
    pub fn add(&mut self, d: &[f32], t0: f64, dt: f64, slope: Slope, min_swing: f64) -> Result<(), &'static str> {
        let (lo, hi) = d.iter().fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
        let (lo, hi) = (lo as f64, hi as f64);
        if d.len() < 2 || hi - lo < min_swing {
            return Err("no signal large enough");
        }
        let (level, hyst) = ((hi + lo) / 2.0, (hi - lo) * 0.2);
        let edges = |s| measure::edges(d, t0, dt, level, hyst, s);
        let (rising, falling) = (edges(Slope::Rising), edges(Slope::Falling));
        let marks = if slope == Slope::Rising { &rising } else { &falling };
        if marks.len() < 2 {
            return Err("under one period on the screen");
        }
        self.captures += 1;
        let periods: Vec<f64> = marks.windows(2).map(|w| w[1] - w[0]).collect();
        for &p in &periods {
            self.keep(Quantity::Period, p);
        }
        for w in periods.windows(2) {
            self.keep(Quantity::CycleToCycle, w[1] - w[0]);
        }
        if marks.len() >= 3 {
            for e in time_errors(marks) {
                self.keep(Quantity::Tie, e);
            }
        }
        for (quantity, begin, end) in
            [(Quantity::HighWidth, &rising, &falling), (Quantity::LowWidth, &falling, &rising)]
        {
            for &from in begin {
                if let Some(&to) = end.get(end.partition_point(|&t| t <= from)) {
                    self.keep(quantity, to - from);
                }
            }
        }
        Ok(())
    }

    fn keep(&mut self, q: Quantity, v: f64) {
        let values = &mut self.values[q as usize];
        values.push_back(v);
        if values.len() > KEPT {
            values.pop_front();
        }
    }

    pub fn values(&self, q: Quantity) -> impl Iterator<Item = f64> + Clone + '_ {
        self.values[q as usize].iter().copied()
    }

    pub fn summary(&self, q: Quantity) -> Option<Summary> {
        let count = self.values[q as usize].len();
        if count == 0 {
            return None;
        }
        let mean = self.values(q).sum::<f64>() / count as f64;
        let std = (self.values(q).map(|v| (v - mean).powi(2)).sum::<f64>() / count as f64).sqrt();
        let (min, max) = self.values(q).fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
        Some(Summary { count, mean, std, min, max })
    }

    /// Every value, a column for each quantity, in seconds.
    pub fn to_csv(&self) -> String {
        use std::fmt::Write;
        let names: Vec<String> =
            Quantity::ALL.iter().map(|q| format!("{}_s", q.label().to_lowercase().replace(' ', "_"))).collect();
        let mut out = names.join(",") + "\n";
        let longest = self.values.iter().map(VecDeque::len).max().unwrap_or(0);
        for i in 0..longest {
            for (k, v) in self.values.iter().enumerate() {
                if k > 0 {
                    out.push(',');
                }
                if let Some(v) = v.get(i) {
                    let _ = write!(out, "{v:.9e}");
                }
            }
            out.push('\n');
        }
        out
    }
}

/// How far each edge is from the steady clock that fits them all best.
pub fn time_errors(edges: &[f64]) -> Vec<f64> {
    let n = edges.len() as f64;
    let (mk, mt) = ((n - 1.0) / 2.0, edges.iter().sum::<f64>() / n);
    let (mut across, mut square) = (0.0, 0.0);
    for (k, &t) in edges.iter().enumerate() {
        across += (k as f64 - mk) * (t - mt);
        square += (k as f64 - mk).powi(2);
    }
    let period = across / square;
    edges.iter().enumerate().map(|(k, &t)| t - (mt + (k as f64 - mk) * period)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f64 = 1e-6;

    /// Pulses 50 µs wide, their periods in turn 100 and 104 µs.
    fn uneven() -> Vec<f32> {
        (0..2040)
            .map(|i| if i % 204 >= 10 && i % 204 < 60 || i % 204 >= 110 && i % 204 < 160 { 3.0 } else { 0.0 })
            .collect()
    }

    #[test]
    fn periods_that_take_turns_show_in_every_quantity() {
        let mut j = Jitter::default();
        for _ in 0..3 {
            j.add(&uneven(), 0.0, DT, Slope::Rising, 0.1).unwrap();
        }
        let s = |q| j.summary(q).unwrap();
        let period = s(Quantity::Period);
        assert!((period.mean - 102e-6).abs() < 0.2e-6 && (period.std - 2e-6).abs() < 0.05e-6, "{period:?}");
        assert!((period.max - 104e-6).abs() < 1e-9 && (period.min - 100e-6).abs() < 1e-9);
        let turn = s(Quantity::CycleToCycle);
        assert!(turn.mean.abs() < 0.3e-6 && (turn.max - 4e-6).abs() < 1e-9 && (turn.min + 4e-6).abs() < 1e-9);
        // Every second edge is early by half the difference, the others late.
        let tie = s(Quantity::Tie);
        assert!(tie.mean.abs() < 1e-9 && (tie.std - 1e-6).abs() < 0.1e-6, "{tie:?}");
        assert!((s(Quantity::HighWidth).mean - 50e-6).abs() < 1e-9);
        assert!(s(Quantity::LowWidth).std > 1.9e-6);
        assert_eq!(j.captures, 3);
        let csv = j.to_csv();
        let longest = Quantity::ALL.map(|q| s(q).count).into_iter().max().unwrap();
        assert_eq!(csv.lines().count(), 1 + longest);
        assert!(csv.starts_with("period_s,cycle_to_cycle_s,time_interval_error_s,high_width_s,low_width_s\n"));
    }

    #[test]
    fn needs_a_signal_and_a_period() {
        let mut j = Jitter::default();
        assert!(j.add(&[0.0; 100], 0.0, DT, Slope::Rising, 0.1).is_err());
        assert!(j.add(&uneven()[..100], 0.0, DT, Slope::Rising, 0.1).is_err());
        assert!(j.summary(Quantity::Period).is_none());
    }

    #[test]
    fn a_steady_clock_has_no_error() {
        assert!(time_errors(&[1.0, 3.0, 5.0, 7.0]).iter().all(|e| e.abs() < 1e-12));
    }
}
