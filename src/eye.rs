//! Eye diagram of a serial data signal: the bit clock is recovered from the signal's
//! own edges and every bit is laid over the others.

use crate::measure;
use crate::settings::Slope;

/// Columns of the picture, which spans two bits, and its rows.
pub const COLS: usize = 200;
pub const ROWS: usize = 128;
/// Fewest samples in a bit for a picture that says something.
pub const FEWEST_SAMPLES: f64 = 6.0;
/// A gap between edges longer than this many bits ends a stretch: what follows has a
/// phase of its own, as characters of an asynchronous link do.
const GAP_BITS: f64 = 12.0;
/// Largest scatter of the edges about the clock, in bits, that still counts as one,
/// and the furthest any interval may be from whole bits.
const WORST_SCATTER: f64 = 0.15;
const WORST_INTERVAL: f64 = 0.35;

/// The bit clock of the edges of one capture.
#[derive(Debug)]
pub struct Clock {
    /// Length of a bit in seconds.
    pub unit: f64,
    pub stretches: Vec<Stretch>,
    /// How far each edge is from the clock, in seconds.
    pub errors: Vec<f64>,
}

/// Edges that share a phase: bit boundaries lie at `offset + k * unit`, for `k` from
/// 0 to `bits`.
#[derive(Debug)]
pub struct Stretch {
    pub offset: f64,
    pub bits: u32,
}

/// Every crossing of `level`, rising and falling, in order of time.
pub fn crossings(d: &[f32], t0: f64, dt: f64, level: f64, hyst: f64) -> Vec<f64> {
    let mut edges = measure::edges(d, t0, dt, level, hyst, Slope::Rising);
    edges.extend(measure::edges(d, t0, dt, level, hyst, Slope::Falling));
    edges.sort_by(f64::total_cmp);
    edges
}

/// Find the clock behind the edge times. `rate` is the bit rate when it is known;
/// without it the shortest interval between edges is taken to be one bit.
pub fn recover(edges: &[f64], rate: Option<f64>) -> Result<Clock, &'static str> {
    if edges.len() < 4 {
        return Err("too few edges: show more bits");
    }
    let intervals: Vec<f64> = edges.windows(2).map(|w| w[1] - w[0]).collect();
    let mut unit = match rate.filter(|r| *r > 0.0) {
        Some(r) => 1.0 / r,
        None => {
            let shortest = intervals.iter().copied().fold(f64::MAX, f64::min);
            let like: Vec<f64> = intervals.iter().copied().filter(|&d| d < 1.4 * shortest).collect();
            like.iter().sum::<f64>() / like.len() as f64
        }
    };
    // Whole numbers of bits between the edges say how long a bit is more exactly.
    for _ in 0..3 {
        let (mut time, mut bits) = (0.0, 0.0);
        for &d in &intervals {
            let n = (d / unit).round();
            if (1.0..=GAP_BITS).contains(&n) {
                (time, bits) = (time + d, bits + n);
            }
        }
        if bits == 0.0 {
            return Err("no edges a few bits apart: check the bit rate");
        }
        unit = time / bits;
    }
    // Number the edges within each stretch.
    let mut stretches: Vec<Vec<(f64, f64)>> = vec![vec![(0.0, edges[0])]];
    for (i, &d) in intervals.iter().enumerate() {
        let n = (d / unit).round();
        let stretch = stretches.last_mut().expect("never empty");
        if n > GAP_BITS {
            stretches.push(vec![(0.0, edges[i + 1])]);
        } else {
            let at = stretch.last().expect("never empty").0;
            stretch.push((at + n, edges[i + 1]));
        }
    }
    // One length of a bit for all, and a phase for each stretch: least squares.
    let mean = |s: &[(f64, f64)]| {
        let (n, t) = s.iter().fold((0.0, 0.0), |a, p| (a.0 + p.0, a.1 + p.1));
        (n / s.len() as f64, t / s.len() as f64)
    };
    let (mut across, mut square) = (0.0, 0.0);
    for s in &stretches {
        let (mn, mt) = mean(s);
        for &(n, t) in s {
            across += (n - mn) * (t - mt);
            square += (n - mn) * (n - mn);
        }
    }
    if square <= 0.0 {
        return Err("no stretch of several bits: show more of the signal");
    }
    let unit = across / square;
    let mut errors = Vec::new();
    let mut out = Vec::new();
    for s in stretches.iter().filter(|s| s.len() > 1) {
        let (mn, mt) = mean(s);
        let offset = mt - mn * unit;
        errors.extend(s.iter().map(|&(n, t)| t - (offset + n * unit)));
        out.push(Stretch { offset, bits: s.last().expect("never empty").0 as u32 });
    }
    let scatter = (errors.iter().map(|e| e * e).sum::<f64>() / errors.len().max(1) as f64).sqrt();
    let uneven = intervals.iter().any(|&d| {
        let n = (d / unit).round();
        n <= GAP_BITS && (d - n * unit).abs() > WORST_INTERVAL * unit
    });
    if unit.is_nan() || unit <= 0.0 || uneven || scatter > WORST_SCATTER * unit {
        return Err("the edges keep no steady bit clock: type the bit rate");
    }
    Ok(Clock { unit, stretches: out, errors })
}

/// Values added up as they come.
#[derive(Clone, Copy, Debug)]
pub struct Running {
    pub count: u64,
    sum: f64,
    squares: f64,
    pub min: f64,
    pub max: f64,
}

impl Default for Running {
    fn default() -> Self {
        Running { count: 0, sum: 0.0, squares: 0.0, min: f64::MAX, max: f64::MIN }
    }
}

impl Running {
    pub fn add(&mut self, v: f64) {
        self.count += 1;
        self.sum += v;
        self.squares += v * v;
        self.min = self.min.min(v);
        self.max = self.max.max(v);
    }

    pub fn mean(&self) -> f64 {
        self.sum / self.count.max(1) as f64
    }

    pub fn std(&self) -> f64 {
        (self.squares / self.count.max(1) as f64 - self.mean().powi(2)).max(0.0).sqrt()
    }
}

/// An eye diagram collected over captures.
pub struct Eye {
    /// How often the trace passed each place, row 0 being the lowest.
    pub counts: Vec<u32>,
    /// The values of the lowest and highest row, set by the first capture.
    pub range: (f64, f64),
    pub captures: u32,
    /// Length of a bit in each capture.
    pub unit: Running,
    /// Values in the middle of the bits, above and below the threshold.
    pub high: Running,
    pub low: Running,
    /// Distances of the edges from the clock, in seconds.
    pub jitter: Running,
}

impl Default for Eye {
    fn default() -> Self {
        Eye {
            counts: vec![0; COLS * ROWS],
            range: (0.0, 0.0),
            captures: 0,
            unit: Running::default(),
            high: Running::default(),
            low: Running::default(),
            jitter: Running::default(),
        }
    }
}

impl Eye {
    /// Add a capture whose first sample is at `t0`. The threshold lies in the middle
    /// of its swing, which has to reach `min_swing`.
    pub fn add(&mut self, d: &[f32], t0: f64, dt: f64, rate: Option<f64>, min_swing: f64) -> Result<(), &'static str> {
        let (lo, hi) = d.iter().fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
        let (lo, hi) = (lo as f64, hi as f64);
        if d.len() < 2 || hi - lo < min_swing {
            return Err("no signal large enough");
        }
        let level = (hi + lo) / 2.0;
        let edges = crossings(d, t0, dt, level, (hi - lo) * 0.2);
        let clock = recover(&edges, rate)?;
        if clock.unit < FEWEST_SAMPLES * dt {
            return Err("under 6 samples a bit: choose a faster timebase");
        }
        if self.captures == 0 {
            let margin = (hi - lo) * 0.08;
            self.range = (lo - margin, hi + margin);
        }
        self.captures += 1;
        self.unit.add(clock.unit);
        for &e in &clock.errors {
            self.jitter.add(e);
        }
        let value = |t: f64| {
            let x = (t - t0) / dt;
            let i = x.floor();
            (i >= 0.0 && (i as usize) + 1 < d.len()).then(|| {
                let i = i as usize;
                d[i] as f64 + (d[i + 1] - d[i]) as f64 * (x - i as f64)
            })
        };
        let (bottom, top) = self.range;
        let row = |v: f64| (((v - bottom) / (top - bottom) * ROWS as f64).max(0.0) as usize).min(ROWS - 1);
        for s in &clock.stretches {
            for k in 0..s.bits {
                let begin = s.offset + k as f64 * clock.unit;
                let mut last: Option<usize> = None;
                // From half a bit before this one to half a bit after it.
                for x in 0..COLS {
                    let t = begin + (x as f64 / COLS as f64 * 2.0 - 0.5) * clock.unit;
                    let now = value(t).map(row);
                    if let Some(r) = now {
                        // Joined to the column before, so that steep edges stay lines.
                        let from = match last {
                            Some(l) if l < r => l + 1,
                            Some(l) if l > r => l - 1,
                            _ => r,
                        };
                        for r in from.min(r)..=from.max(r) {
                            self.counts[r * COLS + x] = self.counts[r * COLS + x].saturating_add(1);
                        }
                    }
                    last = now;
                }
                if let Some(v) = value(begin + 0.5 * clock.unit) {
                    if v > level { self.high.add(v) } else { self.low.add(v) }
                }
            }
        }
        Ok(())
    }

    /// The room left between the lowest high and the highest low in the middle of the
    /// bits.
    pub fn height(&self) -> Option<f64> {
        (self.high.count > 0 && self.low.count > 0).then_some(self.high.min - self.low.max)
    }

    /// The part of a bit that no edge has come into.
    pub fn width(&self) -> Option<f64> {
        (self.jitter.count > 0).then(|| (self.unit.mean() - (self.jitter.max - self.jitter.min)).max(0.0))
    }

    /// Distance between the two levels in their combined scatter.
    pub fn q(&self) -> Option<f64> {
        let spread = self.high.std() + self.low.std();
        (self.high.count > 1 && self.low.count > 1 && spread > 0.0)
            .then(|| (self.high.mean() - self.low.mean()) / spread)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A pseudo-random stream of bits at `rate`, sampled every `dt`, with edges that
    /// take a fifth of a bit. `gap` bits of rest follow every tenth bit.
    pub(crate) fn data(rate: f64, dt: f64, n: usize, gap: f64) -> Vec<f32> {
        let mut state = 0x2au32;
        let mut bits = Vec::new();
        for _ in 0..2000 {
            let bit = (state ^ (state >> 1)) & 1;
            state = (state >> 1) | (bit << 6);
            bits.push(state & 1);
        }
        let unit = 1.0 / rate;
        let at = |t: f64| {
            if t < 0.0 {
                return 0.0;
            }
            let group = (10.0 + gap) * unit;
            let (g, inside) = ((t / group).floor(), t % group);
            let k = (inside / unit) as usize;
            if k >= 10 { 0.0 } else { bits[(g as usize * 10 + k) % bits.len()] as f64 * 3.0 }
        };
        let rise = 0.2 * unit;
        (0..n)
            .map(|i| {
                let t = i as f64 * dt;
                ((0..8).map(|k| at(t - rise * k as f64 / 8.0)).sum::<f64>() / 8.0) as f32
            })
            .collect()
    }

    #[test]
    fn the_clock_is_found_with_and_without_the_rate() {
        // 9600 bit/s, 52 samples a bit; rests of 20.5 bits break the phase.
        for gap in [0.0, 20.5] {
            let d = data(9600.0, 2e-6, 5000, gap);
            let edges = crossings(&d, 0.0, 2e-6, 1.5, 0.6);
            for rate in [None, Some(9500.0)] {
                let c = recover(&edges, rate).unwrap();
                assert!((1.0 / c.unit - 9600.0).abs() < 10.0, "{gap} {rate:?} {}", 1.0 / c.unit);
                assert!(c.errors.iter().all(|e| e.abs() < 0.05 * c.unit));
                assert_eq!(c.stretches.len() > 1, gap > 0.0);
            }
        }
        assert!(recover(&[0.0, 1.0], None).is_err());
        // Edges at any distance apart keep no clock.
        let (mut state, mut t) = (1u32, 0.0);
        let random: Vec<f64> = (0..60)
            .map(|_| {
                state = state.wrapping_mul(48271) % 0x7fff_ffff;
                t += 1.0 + 2.0 * state as f64 / 0x7fff_ffff as f64;
                t
            })
            .collect();
        assert!(recover(&random, None).is_err());
    }

    #[test]
    fn a_clean_signal_has_an_open_eye() {
        let mut eye = Eye::default();
        let d = data(9600.0, 2e-6, 5000, 0.0);
        for _ in 0..3 {
            eye.add(&d, -0.001, 2e-6, None, 0.1).unwrap();
        }
        assert_eq!(eye.captures, 3);
        assert!(eye.height().unwrap() > 2.8, "{:?}", eye.height());
        assert!(eye.width().unwrap() > 0.9 / 9600.0);
        // In the middle of the eye the trace is at one of two levels, nowhere between.
        let column: Vec<u32> = (0..ROWS).map(|r| eye.counts[r * COLS + COLS / 2]).collect();
        assert!(column[ROWS / 3..2 * ROWS / 3].iter().all(|&n| n == 0), "{column:?}");
        assert!(column.iter().sum::<u32>() > 100);
        assert_eq!(eye.add(&d, 0.0, 2e-6, None, 10.0), Err("no signal large enough"));
        let coarse = data(9600.0, 2.5e-5, 5000, 0.0);
        assert!(eye.add(&coarse, 0.0, 2.5e-5, None, 0.1).unwrap_err().contains("samples a bit"));
    }
}
