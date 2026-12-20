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

// ---- The square wave by its odd harmonics, for probes with several trimmers ----

/// How far off the harmonics of a band may be, as a part of what a square gives.
pub const GOOD_BAND: f64 = 0.04;

/// The parts of the frequency response the trimmers of a fast probe act on, in hertz.
/// The low-frequency one at the plug shapes the flat top; the next one the knee; those
/// at the head or box the first edge and its ringing.
pub const BANDS: [(f64, f64); 3] = [(2e3, 3e4), (3e4, 1e6), (1e6, 1e9)];

/// Fewest samples in a cycle of the highest harmonic read (a sampled step droops near Nyquist).
const CYCLE: f64 = 10.0;
/// A scope with a sample rate below this cannot see what the head's trimmers change
/// (probes of 100 MHz and up): the rate stands for the bandwidth, which a driver does not give.
pub const FAST_RATE: f64 = 5e8;

/// One odd harmonic of the wave, against what a square wave of the same duty has.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Harmonic {
    pub n: u32,
    pub freq: f64,
    /// Its size against the fundamental's, as a part of the ideal: 1 is right.
    pub gain: f64,
    /// Its phase against the fundamental's carried to this frequency, radians: positive leads.
    pub phase: f64,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Spectrum {
    /// The period of the square wave, in seconds.
    pub period: f64,
    pub harmonics: Vec<Harmonic>,
}

/// The levels, and the times in samples of the rising and the falling edges.
type Edges = (f32, f32, Vec<f64>, Vec<f64>);

fn edge_lists(d: &[f32], min_swing: f64) -> Result<Edges, &'static str> {
    let (lo, hi) = d.iter().fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
    let swing = (hi - lo) as f64;
    if swing < min_swing.max(1e-9) {
        return Err("No signal: connect the probe to a square wave.");
    }
    let mid = (hi + lo) as f64 / 2.0;
    let find = |slope| measure::edges(d, 0.0, 1.0, mid, swing * 0.1, slope);
    Ok((lo, hi, find(Slope::Rising), find(Slope::Falling)))
}

/// The odd harmonics of the square wave in `d` (samples `dt` apart), up to what the
/// samples can show. Or why it cannot be said.
pub fn spectrum(d: &[f32], dt: f64, min_swing: f64) -> Result<Spectrum, &'static str> {
    let (lo, hi, rising, falling) = edge_lists(d, min_swing)?;
    if rising.len() < 3 || falling.is_empty() {
        return Err("Show a few periods: at least two edges each way.");
    }
    let (first, last) = (rising[0], rising[rising.len() - 1]);
    let p = (last - first) / (rising.len() - 1) as f64;
    if p < FEWEST {
        return Err("Too few samples between edges: choose a faster timebase.");
    }
    // The duty: the time from a rising edge to the next falling one, over the period.
    let duties: Vec<f64> = rising
        .iter()
        .filter_map(|&r| falling.iter().find(|&&f| f > r).map(|&f| (f - r) / p))
        .filter(|x| *x < 1.0)
        .collect();
    if duties.is_empty() {
        return Err("This is not a square wave.");
    }
    let duty = duties.iter().sum::<f64>() / duties.len() as f64;
    if !(0.2..=0.8).contains(&duty) {
        return Err("This is not a square wave.");
    }
    let (i0, i1) = (first.ceil() as usize, (last.floor() as usize).min(d.len() - 1));
    let len = (i1 + 1 - i0) as f64;
    // Odd harmonics: every one up to 31, then about a quarter further each time.
    let top = (p / CYCLE).floor() as u32;
    let mut ns = vec![];
    let mut n = 1u32;
    while n <= top {
        ns.push(n);
        n = if n < 31 { n + 2 } else { (((n as f64 * 1.25) as u32) | 1).max(n + 2) };
    }
    let mut reads = vec![];
    for &n in &ns {
        let w = std::f64::consts::TAU * n as f64 / p;
        let (mut re, mut im) = (0.0, 0.0);
        for (k, &v) in d[i0..=i1].iter().enumerate() {
            let a = w * ((i0 + k) as f64 - first);
            re += v as f64 * a.cos();
            im -= v as f64 * a.sin();
        }
        reads.push((n, re * 2.0 / len, im * 2.0 / len));
    }
    // What a square of this duty gives: size |sin(pi n D)| / n, the phase below.
    let ideal = |n: u32| {
        let s = (std::f64::consts::PI * n as f64 * duty).sin();
        (s.abs(), -std::f64::consts::PI * n as f64 * duty + if s < 0.0 { std::f64::consts::PI } else { 0.0 })
    };
    let (_, re1, im1) = reads[0];
    let (size1, ph1) = ((re1.hypot(im1)), im1.atan2(re1) - ideal(1).1);
    let (i1s, _) = ideal(1);
    if size1 < 0.1 * (hi - lo) as f64 || i1s < 0.2 {
        return Err("This is not a square wave.");
    }
    let wrap = |a: f64| a - std::f64::consts::TAU * (a / std::f64::consts::TAU).round();
    let harmonics = reads
        .iter()
        .skip(1)
        .filter_map(|&(n, re, im)| {
            let (is, iph) = ideal(n);
            if is < 0.2 {
                return None;
            }
            let gain = (re.hypot(im) * n as f64 / is) / (size1 / i1s);
            let phase = wrap(im.atan2(re) - iph - n as f64 * ph1);
            Some(Harmonic { n, freq: n as f64 / (p * dt), gain, phase })
        })
        .collect();
    Ok(Spectrum { period: p * dt, harmonics })
}

impl Spectrum {
    /// How far the harmonics between `from` and `to` hertz are off the ideal, as a part:
    /// negative where they fall short (rounded), positive where they are too strong
    /// (peaked). `None` if the wave has none there.
    pub fn band_error(&self, (from, to): (f64, f64)) -> Option<f64> {
        let inside: Vec<f64> =
            self.harmonics.iter().filter(|h| (from..to).contains(&h.freq)).map(|h| h.gain - 1.0).collect();
        (!inside.is_empty()).then(|| inside.iter().sum::<f64>() / inside.len() as f64)
    }
}

pub fn verdict_band(error: f64) -> Verdict {
    if error.abs() <= GOOD_BAND {
        Verdict::Good
    } else if error < 0.0 {
        Verdict::Under
    } else {
        Verdict::Over
    }
}

/// The rising edges of `d` laid over each other: `bins` levels, as a part of the step
/// between the two levels, from `before` seconds before the edge to `after` seconds
/// after. `None` if the samples are too far apart for that, or there is no square wave.
pub fn edge_view(d: &[f32], dt: f64, min_swing: f64, (before, after): (f64, f64), bins: usize) -> Option<Vec<f32>> {
    let (lo, hi, rising, _) = edge_lists(d, min_swing).ok()?;
    let mid = (hi + lo) / 2.0;
    let low = d.iter().filter(|&&v| v < mid).map(|&v| v as f64).sum::<f64>()
        / d.iter().filter(|&&v| v < mid).count().max(1) as f64;
    let high = d.iter().filter(|&&v| v >= mid).map(|&v| v as f64).sum::<f64>()
        / d.iter().filter(|&&v| v >= mid).count().max(1) as f64;
    if dt * 3.0 > (before + after) / bins as f64 * 4.0 || high - low < 1e-12 {
        return None;
    }
    let (mut sum, mut count) = (vec![0.0f64; bins], vec![0u32; bins]);
    for &e in &rising {
        for (k, &v) in d.iter().enumerate() {
            let t = (k as f64 - e) * dt;
            if t < -before {
                continue;
            }
            if t >= after {
                break;
            }
            let b = (((t + before) / (before + after)) * bins as f64) as usize;
            sum[b] += (v as f64 - low) / (high - low);
            count[b] += 1;
        }
    }
    // A bin no sample fell in takes its neighbour's.
    let mut out: Vec<Option<f32>> =
        (0..bins).map(|b| (count[b] > 0).then(|| (sum[b] / count[b] as f64) as f32)).collect();
    let mut last = out.iter().flatten().next().copied()?;
    for o in out.iter_mut() {
        match o {
            Some(v) => last = *v,
            None => *o = Some(last),
        }
    }
    Some(out.into_iter().flatten().collect())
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

    /// A square wave through a one-pole probe: `error` of the step comes back as the
    /// edge's own quick decay, `tau` samples.
    #[test]
    fn the_harmonics_say_which_part_is_off() {
        let dt = 1e-6;
        // Period 1000 samples (1 kHz); the wave with an error at about 10 kHz.
        let read = |e: f64| spectrum(&probe(e, 16.0, 1000), dt, 0.1).unwrap();
        let (under, good, over) = (read(-0.3), read(0.0), read(0.3));
        let mid = BANDS[1];
        assert!(good.band_error(mid).unwrap().abs() < 0.02, "{:?}", good.band_error(mid));
        assert!(under.band_error(mid).unwrap() < -0.2 && over.band_error(mid).unwrap() > 0.2);
        assert_eq!(verdict_band(under.band_error(mid).unwrap()), Verdict::Under);
        assert_eq!(verdict_band(good.band_error(mid).unwrap()), Verdict::Good);
        // Nothing at 1 MHz and up in samples 1 us apart.
        assert_eq!(good.band_error(BANDS[2]), None);
        // The phase of an ideal wave stays put, whatever the duty and the edge's place.
        let uneven: Vec<f32> = (0..5000).map(|i| if (i + 77) % 1000 < 400 { 3.0 } else { 0.0 }).collect();
        let s = spectrum(&uneven, dt, 0.1).unwrap();
        assert!(s.harmonics.iter().all(|h| (h.gain - 1.0).abs() < 0.1 && h.phase.abs() < 0.2), "{:?}", s.harmonics);
        assert!((s.period - 1e-3).abs() < 1e-6);
    }

    #[test]
    fn the_edge_view_shows_the_edge_against_the_ideal() {
        let v = edge_view(&probe(0.0, 10.0, 1000), 1e-6, 0.1, (50e-6, 250e-6), 100).unwrap();
        assert_eq!(v.len(), 100);
        assert!(v[..10].iter().all(|x| x.abs() < 0.05) && v[40..].iter().all(|x| (x - 1.0).abs() < 0.05));
        // Too coarse for a view this fine.
        assert!(edge_view(&probe(0.0, 10.0, 1000), 1e-6, 0.1, (5e-8, 2e-7), 100).is_none());
        assert!(spectrum(&vec![1.0; 5000], 1e-6, 0.1).is_err());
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
