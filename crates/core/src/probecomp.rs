//! Probe compensation: judge the corners of a square wave. A probe whose trimmer is
//! set right shows them square; with too little compensation they come up rounded,
//! with too much they peak. Pure, tested.

use crate::measure;
use crate::settings::Slope;

/// How far off, as a part of the step, still counts as right.
pub const GOOD: f64 = 0.01;
/// The corner is read this long after an edge, as parts of the time to the next.
const CORNER: (f64, f64) = (0.02, 0.08);
/// The level the signal settles at, read just before the next edge.
const SETTLED: (f64, f64) = (0.80, 0.95);
/// Fewest samples between two edges to tell the corner from the edge.
const FEWEST: f64 = 100.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Verdict {
    Good,
    /// The corners are rounded.
    Under,
    /// The corners peak.
    Over,
}

pub fn verdict(error: f64) -> Verdict {
    if error.abs() <= GOOD {
        Verdict::Good
    } else if error < 0.0 {
        Verdict::Under
    } else {
        Verdict::Over
    }
}

/// How far the corners are from the settled level, as a part of the step between the
/// two levels: negative when rounded, positive when peaked. Or why it cannot be said.
pub fn corner_error(d: &[f32], min_swing: f64) -> Result<f64, &'static str> {
    const NO_SIGNAL: &str = "No signal: connect the probe to a square wave.";
    const TOO_FEW: &str = "Show a few periods: at least two edges each way.";
    const TOO_FINE: &str = "Too few samples between edges: choose a faster timebase.";
    const NOT_SQUARE: &str = "This is not a square wave.";
    let (lo, hi) = d.iter().fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
    let swing = (hi - lo) as f64;
    if swing < min_swing.max(1e-9) {
        return Err(NO_SIGNAL);
    }
    // Edge times in samples.
    let mid = (hi + lo) as f64 / 2.0;
    let mut edges: Vec<(f64, bool)> = [(Slope::Rising, true), (Slope::Falling, false)]
        .iter()
        .flat_map(|&(slope, up)| measure::edges(d, 0.0, 1.0, mid, swing * 0.1, slope).into_iter().map(move |t| (t, up)))
        .collect();
    edges.sort_by(|a, b| a.0.total_cmp(&b.0));
    // An edge cut off by the record's start or end (or junk before the first good
    // sample) looks like two edges close together: one that close to an end is left
    // out with the edge beside it, as the stretch between them says nothing.
    let cut = |a: f64, b: f64, at_end: f64| (b - a) < FEWEST && at_end < FEWEST;
    while edges.len() >= 2 && cut(edges[0].0, edges[1].0, edges[0].0) {
        edges.remove(0);
    }
    while edges.len() >= 2 && {
        let n = edges.len();
        cut(edges[n - 2].0, edges[n - 1].0, d.len() as f64 - edges[n - 1].0)
    } {
        edges.pop();
    }
    if edges.len() < 3 {
        return Err(TOO_FEW);
    }
    // Between two edges: the mean over a stretch of that time.
    let mean = |from: f64, to: f64, (a, b): (f64, f64)| -> f64 {
        let length = to - from;
        let r = (from + a * length) as usize..((from + b * length).ceil() as usize).min(d.len());
        let n = r.len().max(1) as f64;
        d[r].iter().map(|&v| v as f64).sum::<f64>() / n
    };
    // Per direction: sum of corner levels, of settled levels, and the count.
    let mut sums = [(0.0, 0.0, 0u32); 2];
    for pair in edges.windows(2) {
        let [(from, up), (to, next)] = [pair[0], pair[1]];
        if up == next {
            continue;
        }
        if to - from < FEWEST {
            return Err(TOO_FINE);
        }
        let s = &mut sums[up as usize];
        s.0 += mean(from, to, CORNER);
        s.1 += mean(from, to, SETTLED);
        s.2 += 1;
    }
    let [(low_corner, low, falls), (high_corner, high, rises)] = sums;
    if falls == 0 || rises == 0 {
        return Err(TOO_FEW);
    }
    let (falls, rises) = (falls as f64, rises as f64);
    let (low_corner, low, high_corner, high) = (low_corner / falls, low / falls, high_corner / rises, high / rises);
    let step = high - low;
    if step < swing * 0.4 {
        return Err(NOT_SQUARE);
    }
    // A square wave spends its time near the two levels, a sine or a triangle between.
    let near = d.iter().filter(|&&v| (v as f64 - low).abs() < 0.25 * step || (v as f64 - high).abs() < 0.25 * step);
    if (near.count() as f64) < 0.75 * d.len() as f64 {
        return Err(NOT_SQUARE);
    }
    Ok(((high_corner - high) + (low - low_corner)) / 2.0 / step)
}

/// Follows the readings while the screw is turned and says which way helps.
#[derive(Default)]
pub struct Coach {
    /// The error, smoothed over a few captures.
    pub now: Option<f64>,
    /// The error when the last word on the direction was given.
    mark: f64,
    pub trend: Option<Trend>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Trend {
    Better,
    Worse,
}

/// A change smaller than this says nothing about the direction.
const NOTICED: f64 = 0.005;

impl Coach {
    pub fn push(&mut self, error: f64) {
        let now = match self.now {
            // A large jump is a turn of the screw, not noise.
            Some(old) if (error - old).abs() < 3.0 * NOTICED => old + 0.3 * (error - old),
            _ => error,
        };
        if self.now.is_none() {
            self.mark = now;
        }
        self.now = Some(now);
        if (now - self.mark).abs() >= NOTICED {
            self.trend = Some(if now.abs() < self.mark.abs() { Trend::Better } else { Trend::Worse });
            self.mark = now;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A square wave of `period` samples through a probe whose corner is off by
    /// `error`, which dies away over `tau` samples.
    fn probe(error: f64, tau: f64, period: usize) -> Vec<f32> {
        let mut extra = 0.0;
        let mut last = 0.0;
        (0..5000)
            .map(|i| {
                let level = if (i + 30) % period < period / 2 { 3.0 } else { 0.0 };
                if i > 0 {
                    extra = extra * (-1.0f64 / tau).exp() + (level - last) * error;
                }
                last = level;
                (level + extra) as f32
            })
            .collect()
    }

    #[test]
    fn corners_tell_which_way_the_probe_is_off() {
        for (error, want) in [(0.0, Verdict::Good), (-0.3, Verdict::Under), (0.3, Verdict::Over)] {
            let got = corner_error(&probe(error, 60.0, 1000), 0.1).unwrap();
            assert_eq!(verdict(got), want, "{error}: {got}");
            // The corner is read some way into the decay.
            assert!((got - error * 0.6).abs() < 0.15 || error == 0.0 && got.abs() < 1e-3, "{error}: {got}");
        }
        // The sign holds for slow decays, and more error reads as more.
        let read = |e| corner_error(&probe(e, 200.0, 1000), 0.1).unwrap();
        assert!(read(-0.4) < read(-0.1) && read(-0.1) < 0.0 && read(0.1) > 0.0 && read(0.4) > read(0.1));
    }

    #[test]
    fn what_cannot_be_judged_is_said() {
        let sine: Vec<f32> = (0..5000).map(|i| (i as f32 * std::f32::consts::TAU / 1000.0).sin()).collect();
        assert!(corner_error(&sine, 0.1).unwrap_err().contains("not a square"));
        assert!(corner_error(&vec![1.0; 5000], 0.1).unwrap_err().contains("No signal"));
        assert!(corner_error(&probe(0.0, 10.0, 8000), 0.1).unwrap_err().contains("periods"));
        assert!(corner_error(&probe(0.0, 10.0, 100), 0.1).unwrap_err().contains("faster"));
    }

    #[test]
    fn an_edge_cut_off_at_an_end_is_left_out() {
        // A few samples of the other level at either end, as junk or a cut edge.
        // Edges 30 samples from either end.
        let mut d = probe(0.0, 60.0, 1000)[440..].to_vec();
        let n = d.len();
        let other = |v: f32| if v > 1.5 { 0.0 } else { 3.0 };
        let (first, last) = (other(d[0]), other(d[n - 1]));
        d[..5].fill(first);
        d[n - 5..].fill(last);
        assert!(corner_error(&d, 0.1).unwrap().abs() < 0.002);
    }

    #[test]
    fn the_coach_notices_which_way_helps() {
        let mut c = Coach::default();
        for _ in 0..5 {
            c.push(-0.10);
        }
        assert_eq!(c.trend, None);
        c.push(-0.07);
        c.push(-0.05);
        assert_eq!(c.trend, Some(Trend::Better));
        c.push(-0.09);
        assert_eq!(c.trend, Some(Trend::Worse));
        // Noise does not count.
        for e in [-0.091, -0.089, -0.0905] {
            c.push(e);
        }
        assert_eq!(c.trend, Some(Trend::Worse));
        // From rounded over to peaked: nearer to square is better.
        c.push(0.02);
        assert_eq!(c.trend, Some(Trend::Better));
    }
}
