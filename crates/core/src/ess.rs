//! The exponential sine sweep (Farina's method): a tone swept up in frequency so that
//! each octave takes the same time, played once and recorded. Convolved with its own
//! inverse filter, the recording gives the impulse response of whatever it went through,
//! and the harmonic distortion comes out in front of it, one order after the other, each
//! at a time that tells which order it is. Pure, tested.
//!
//! The sweep goes from `f1` to `f2` in `T` seconds: `x(t) = sin(2π f1 L (e^(t/L) − 1))`
//! with `L = T / ln(f2/f1)`. The k-th harmonic of the output at `t` comes out of the
//! deconvolution `L ln k` seconds ahead of the linear impulse response.

use std::f64::consts::{PI, TAU};

use serde::{Deserialize, Serialize};

use crate::spectrum::fft;

/// Longest sweep: the convolution is as long as the record and the sweep together.
pub const MOST_SECONDS: f64 = 10.0;
/// Shortest sweep.
pub const LEAST_SECONDS: f64 = 0.5;
/// Highest harmonic order that is looked for.
pub const MOST_ORDER: usize = 9;
/// Points per octave of the curves.
const PER_OCTAVE: f64 = 24.0;
/// Periods of the lowest frequency the linear window starts before the peak: what a
/// band-limited impulse rings ahead of itself.
const PRE: f64 = 3.0;
/// The part of a window that is tapered at each end.
const TAPER: f64 = 0.1;

/// The sweep itself.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Sweep {
    pub f1: f64,
    pub f2: f64,
    pub seconds: f64,
    /// Samples a second.
    pub rate: f64,
}

impl Sweep {
    /// A sweep, if the numbers make one: `f2` has to stay below what the rate holds.
    pub fn new(f1: f64, f2: f64, seconds: f64, rate: f64) -> Result<Sweep, String> {
        if ![f1, f2, seconds, rate].iter().all(|v| v.is_finite()) {
            return Err("the sweep needs numbers".into());
        }
        if f1 < 1.0 || f2 < 1.0 || f2 < f1 * 1.5 {
            return Err("sweep from at least 1 Hz up to at least one and a half times that".into());
        }
        if f2 > 0.45 * rate {
            return Err(format!("the top frequency is at most {:.0} Hz at {rate:.0} samples a second", 0.45 * rate));
        }
        if !(LEAST_SECONDS..=MOST_SECONDS).contains(&seconds) {
            return Err(format!("the sweep lasts {LEAST_SECONDS} to {MOST_SECONDS} seconds"));
        }
        Ok(Sweep { f1, f2, seconds, rate })
    }

    /// Seconds an octave takes, divided by ln 2: the `L` of the formula.
    pub fn l(&self) -> f64 {
        self.seconds / (self.f2 / self.f1).ln()
    }

    /// Samples in the sweep.
    pub fn len(&self) -> usize {
        (self.seconds * self.rate).round() as usize
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The phase of the tone at sample `i`, radians.
    pub fn phase(&self, i: usize) -> f64 {
        let t = i as f64 / self.rate;
        TAU * self.f1 * self.l() * ((t / self.l()).exp() - 1.0)
    }

    /// The tone at sample `i`, size 1.
    fn tone(&self, i: usize) -> f64 {
        self.phase(i).sin()
    }

    /// The sweep, between -1 and 1, its ends faded so that it starts and stops without
    /// a click.
    pub fn signal(&self) -> Vec<f32> {
        let n = self.len();
        let fade = self.fade();
        (0..n)
            .map(|i| {
                let edge = i.min(n - 1 - i);
                let gain = if edge < fade { 0.5 - 0.5 * (PI * edge as f64 / fade as f64).cos() } else { 1.0 };
                (gain * self.tone(i)) as f32
            })
            .collect()
    }

    /// Samples of the fade at the ends.
    fn fade(&self) -> usize {
        ((0.01 * self.rate) as usize).min(self.len() / 20).max(1)
    }

    /// The inverse filter: the sweep backwards, falling 6 dB an octave, so that the
    /// convolution of the two is flat and a system that does nothing gives 1.
    fn inverse(&self) -> Vec<f64> {
        let n = self.len();
        let scale = 4.0 * self.f2 * (self.f2 / self.f1).ln() / (self.rate * self.rate * self.seconds);
        // Its start is faded in: left sharp, it would answer the harmonics that are not
        // there (the sweep's own end against the filter's start, 40 dB down at half the
        // top frequency).
        let fade = self.fade();
        (0..n)
            .map(|i| {
                let gain = if i < fade { 0.5 - 0.5 * (PI * i as f64 / fade as f64).cos() } else { 1.0 };
                scale * gain * self.tone(n - 1 - i) * (-(i as f64) / (self.rate * self.l())).exp()
            })
            .collect()
    }

    /// Seconds ahead of the linear response at which the harmonic of `order` arrives.
    pub fn ahead(&self, order: usize) -> f64 {
        self.l() * (order as f64).ln()
    }
}

/// How the record is read.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Reading {
    /// Seconds of the linear impulse response that are kept: what is after that, the
    /// room's later reflections for one, does not count.
    pub gate: f64,
    /// The highest harmonic looked at (2 to `MOST_ORDER`).
    pub orders: usize,
}

impl Default for Reading {
    fn default() -> Self {
        Reading { gate: 0.1, orders: 5 }
    }
}

/// What a recording of a sweep says.
#[derive(Clone, PartialEq, Debug)]
pub struct Analysis {
    /// Samples a second of the record.
    pub rate: f64,
    /// Seconds from the start of the record to the linear response, less the sweep's own
    /// start: the time the signal took.
    pub delay: f64,
    /// The linear impulse response, from `ir_start` seconds (before the peak, so it is
    /// below 0) on, and its gate.
    pub ir: Vec<f32>,
    pub ir_start: f64,
    /// Frequency and level in dB of the response, 0 dB being a system that does nothing.
    pub response: Vec<(f64, f64)>,
    /// For each order from 2: the harmonic's level in dB below (negative) or above the
    /// fundamental it comes from, at the fundamental's frequency.
    pub harmonics: Vec<Vec<(f64, f64)>>,
    /// All orders together, per cent of the fundamental.
    pub thd: Vec<(f64, f64)>,
}

impl Analysis {
    /// The orders there are curves for, 2 and up.
    pub fn orders(&self) -> impl Iterator<Item = usize> + '_ {
        (2..).take(self.harmonics.len())
    }

    /// CSV: frequency, response, each harmonic and THD.
    pub fn csv(&self) -> String {
        let mut s = String::from("frequency_hz,response_db");
        for k in self.orders() {
            s += &format!(",h{k}_db");
        }
        s += ",thd_percent\n";
        for (hz, db) in &self.response {
            s += &format!("{hz:.3},{db:.3}");
            for h in &self.harmonics {
                match level_at(h, *hz) {
                    Some(v) => s += &format!(",{v:.3}"),
                    None => s += ",",
                }
            }
            match level_at(&self.thd, *hz) {
                Some(v) => s += &format!(",{v:.4}\n"),
                None => s += ",\n",
            }
        }
        s
    }

    /// A line for whoever reads it: the signal's delay and the distortion at 1 kHz.
    pub fn summary(&self) -> String {
        fn at(curve: &[(f64, f64)]) -> Option<&(f64, f64)> {
            curve.iter().min_by(|a, b| (a.0.ln() - 1e3f64.ln()).abs().total_cmp(&(b.0.ln() - 1e3f64.ln()).abs()))
        }
        let mut text = format!("delay {:.1} ms", 1e3 * self.delay);
        if let Some((hz, db)) = at(&self.response) {
            text += &format!("; {db:.1} dB at {hz:.0} Hz");
        }
        if let Some((hz, p)) = at(&self.thd) {
            text += &format!("; THD {p:.3} % at {hz:.0} Hz");
        }
        text
    }
}

/// The value of a curve at a frequency of the grid, if it has one there.
fn level_at(curve: &[(f64, f64)], hz: f64) -> Option<f64> {
    curve.iter().find(|p| (p.0 - hz).abs() <= 1e-9 * hz).map(|p| p.1)
}

/// The inverse transform, through the forward one.
pub(crate) fn ifft(re: &mut [f64], im: &mut [f64]) {
    im.iter_mut().for_each(|v| *v = -*v);
    fft(re, im);
    let n = re.len() as f64;
    re.iter_mut().for_each(|v| *v /= n);
    im.iter_mut().for_each(|v| *v /= -n);
}

/// The sweep's convolution with the record, the response's impulse response in it.
fn deconvolve(record: &[f32], sweep: &Sweep) -> Vec<f64> {
    let inverse = sweep.inverse();
    let length = record.len() + inverse.len() - 1;
    let size = length.next_power_of_two();
    let (mut ar, mut ai) = (vec![0.0; size], vec![0.0; size]);
    let (mut br, mut bi) = (vec![0.0; size], vec![0.0; size]);
    for (a, &v) in ar.iter_mut().zip(record) {
        *a = f64::from(v);
    }
    br[..inverse.len()].copy_from_slice(&inverse);
    fft(&mut ar, &mut ai);
    fft(&mut br, &mut bi);
    for i in 0..size {
        (ar[i], ai[i]) = (ar[i] * br[i] - ai[i] * bi[i], ar[i] * bi[i] + ai[i] * br[i]);
    }
    ifft(&mut ar, &mut ai);
    ar.truncate(length);
    ar
}

/// A piece of the deconvolution with its end (and its start, where the piece has a
/// middle that matters most) tapered: the spectrum of it as (frequency
/// step, magnitudes up to half the rate).
fn spectrum_of(piece: &[f64], rate: f64, both_ends: bool) -> (f64, Vec<f64>) {
    let n = piece.len();
    let edge = ((TAPER * n as f64) as usize).max(1);
    let size = (4 * n).next_power_of_two().max(1 << 14);
    let (mut re, mut im) = (vec![0.0; size], vec![0.0; size]);
    for (i, (r, &v)) in re.iter_mut().zip(piece).enumerate() {
        let from_edge = if both_ends { i.min(n - 1 - i) } else { n - 1 - i };
        let gain = if from_edge < edge { 0.5 - 0.5 * (PI * from_edge as f64 / edge as f64).cos() } else { 1.0 };
        *r = gain * v;
    }
    fft(&mut re, &mut im);
    let magnitudes = (0..=size / 2).map(|k| re[k].hypot(im[k])).collect();
    (rate / size as f64, magnitudes)
}

/// The magnitude at `hz`, between the bins.
fn at(step: f64, magnitudes: &[f64], hz: f64) -> Option<f64> {
    let x = hz / step;
    let i = x as usize;
    let (a, b) = (*magnitudes.get(i)?, *magnitudes.get(i + 1)?);
    Some(a + (b - a) * (x - i as f64))
}

fn db(v: f64) -> f64 {
    20.0 * v.max(1e-12).log10()
}

/// What `record` (taken at `rate` samples a second, holding the whole sweep and the
/// time after it) says about the system the sweep went through.
pub fn analyze(record: &[f32], rate: f64, sweep: &Sweep, reading: Reading) -> Result<Analysis, String> {
    if rate <= 0.0 || (rate - sweep.rate).abs() > 1e-6 {
        return Err("the sweep and the record must have the same sample rate".into());
    }
    let n = sweep.len();
    if record.len() < n + (0.05 * rate) as usize {
        return Err(format!(
            "the record is too short: it must hold the whole sweep of {:.1} s and more",
            sweep.seconds
        ));
    }
    let orders = reading.orders.clamp(2, MOST_ORDER);
    // What is steady is not the sweep's: it would smear over the whole response.
    let mean = record.iter().map(|&v| f64::from(v)).sum::<f64>() / record.len() as f64;
    let record: Vec<f32> = record.iter().map(|&v| (f64::from(v) - mean) as f32).collect();
    let conv = deconvolve(&record, sweep);
    // The linear response is the strongest: the signal cannot arrive before it left.
    let (peak, strength) = conv
        .iter()
        .enumerate()
        .skip(n - 1)
        .map(|(i, v)| (i, v.abs()))
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .ok_or("nothing was recorded")?;
    if strength < 1e-9 {
        return Err("the record holds no signal".into());
    }
    let ahead = |order: usize| (sweep.ahead(order) * rate).round() as usize;
    // The linear response, from just before the peak to the end of the gate.
    let pre = ((PRE / sweep.f1 * rate) as usize).min(ahead(2) / 2).min(peak);
    let start = peak - pre;
    let end = (peak + (reading.gate * rate).round() as usize).min(conv.len());
    if end <= start + 8 {
        return Err("the gate leaves no impulse response".into());
    }
    let linear = &conv[start..end];
    let (step, magnitudes) = spectrum_of(linear, rate, false);
    // The curves, evenly spaced on a log scale.
    let count = ((sweep.f2 / sweep.f1).log2() * PER_OCTAVE).ceil() as usize + 1;
    let grid: Vec<f64> =
        (0..count).map(|i| sweep.f1 * (sweep.f2 / sweep.f1).powf(i as f64 / (count - 1) as f64)).collect();
    let response: Vec<(f64, f64)> = grid.iter().filter_map(|&hz| Some((hz, db(at(step, &magnitudes, hz)?)))).collect();
    // The harmonics: each order's window reaches halfway to its neighbours.
    let d = |order: usize| ahead(order) as i64;
    let mut harmonics = Vec::new();
    for order in 2..=orders {
        let lo = peak as i64 - (d(order) + d(order + 1)) / 2;
        let hi = peak as i64 - (d(order) + d(order - 1)) / 2;
        let curve = if lo >= 0 && hi > lo + 8 {
            let (step, magnitudes) = spectrum_of(&conv[lo as usize..hi as usize], rate, true);
            response
                .iter()
                // Where the harmonic is in the band that was swept, and clear of its bottom.
                .filter(|&&(hz, _)| (5.0 * sweep.f1..sweep.f2).contains(&(hz * order as f64)))
                .filter_map(|&(hz, fundamental)| {
                    Some((hz, db(at(step, &magnitudes, hz * order as f64)?) - fundamental))
                })
                .collect()
        } else {
            Vec::new()
        };
        harmonics.push(curve);
    }
    // Together: the root of the sum of the squares, per cent of the fundamental.
    let thd = harmonics
        .first()
        .map(|second| {
            second
                .iter()
                .map(|&(hz, _)| {
                    let sum: f64 = harmonics.iter().filter_map(|h| level_at(h, hz)).map(|l| 10f64.powf(l / 10.0)).sum();
                    (hz, 100.0 * sum.sqrt())
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(Analysis {
        rate,
        delay: (peak + 1 - n) as f64 / rate,
        ir: linear.iter().map(|&v| v as f32).collect(),
        ir_start: -(pre as f64) / rate,
        response,
        harmonics,
        thd,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    fn sweep() -> Sweep {
        Sweep::new(20.0, 20_000.0, 2.0, RATE).unwrap()
    }

    /// What a system makes of the sweep, `delay` seconds late and with `tail` after it.
    fn record(sweep: &Sweep, delay: f64, tail: f64, system: impl Fn(&[f64]) -> Vec<f64>) -> Vec<f32> {
        let x: Vec<f64> = sweep.signal().iter().map(|&v| f64::from(v)).collect();
        let y = system(&x);
        let lead = (delay * RATE) as usize;
        let mut out = vec![0.0f32; lead];
        out.extend(y.iter().map(|&v| v as f32));
        out.extend(std::iter::repeat_n(0.0, (tail * RATE) as usize));
        out
    }

    fn near(curve: &[(f64, f64)], hz: f64) -> f64 {
        curve.iter().min_by(|a, b| (a.0.ln() - hz.ln()).abs().total_cmp(&(b.0.ln() - hz.ln()).abs())).unwrap().1
    }

    #[test]
    fn a_system_that_halves_the_signal_reads_minus_six_decibels_and_its_delay() {
        let s = sweep();
        let r = record(&s, 0.0123, 0.3, |x| x.iter().map(|v| 0.5 * v).collect());
        let a = analyze(&r, RATE, &s, Reading::default()).unwrap();
        assert!((a.delay - 0.0123).abs() < 2e-4, "{}", a.delay);
        for hz in [100.0, 200.0, 1e3, 5e3, 12e3] {
            let level = near(&a.response, hz);
            assert!((level + 6.02).abs() < 0.3, "{hz} Hz: {level} dB");
        }
        // Nothing to find above the floor.
        for h in &a.harmonics {
            for &(hz, level) in h {
                assert!(hz < 100.0 || level < -50.0, "{hz} Hz: {level} dB");
            }
        }
    }

    #[test]
    fn a_low_pass_filter_is_three_decibels_down_at_its_corner() {
        let s = sweep();
        let corner = 2e3;
        let a = (-TAU * corner / RATE).exp();
        let r = record(&s, 0.005, 0.3, |x| {
            let mut state = 0.0;
            x.iter()
                .map(|v| {
                    state = (1.0 - a) * v + a * state;
                    state
                })
                .collect()
        });
        let r = analyze(&r, RATE, &s, Reading::default()).unwrap();
        assert!((near(&r.response, 2e3) + 3.0).abs() < 0.6, "{}", near(&r.response, 2e3));
        assert!(near(&r.response, 100.0).abs() < 0.4);
        assert!((near(&r.response, 10e3) + 14.2).abs() < 1.0, "{}", near(&r.response, 10e3));
    }

    /// The sweep with `harmonics` (order, size) added as a nonlinear system would make
    /// them, faded as the sweep is.
    fn distorted(sweep: &Sweep, harmonics: &[(usize, f64)]) -> Vec<f64> {
        let x = sweep.signal();
        (0..sweep.len())
            .map(|i| {
                let fade = if f64::from(x[i]).abs() > 0.0 { 1.0 } else { 0.0 };
                f64::from(x[i])
                    + fade * harmonics.iter().map(|&(k, a)| a * (k as f64 * sweep.phase(i)).sin()).sum::<f64>()
            })
            .collect()
    }

    #[test]
    fn harmonics_come_out_ahead_of_the_response_each_at_its_size() {
        // The second harmonic at 0.005 (minus 46 dB), the third at 0.001 (minus 60 dB).
        let s = Sweep::new(20.0, 6e3, 2.0, RATE).unwrap();
        let y = distorted(&s, &[(2, 0.005), (3, 0.001)]);
        let r = record(&s, 0.01, 0.3, |_| y.clone());
        let a = analyze(&r, RATE, &s, Reading::default()).unwrap();
        for hz in [100.0, 500.0, 1e3, 2e3] {
            let (h2, h3) = (near(&a.harmonics[0], hz), near(&a.harmonics[1], hz));
            assert!((h2 + 46.0).abs() < 1.0, "H2 at {hz} Hz: {h2} dB");
            assert!((h3 + 60.0).abs() < 1.5, "H3 at {hz} Hz: {h3} dB");
            assert!(near(&a.harmonics[2], hz) < -80.0, "H4 at {hz} Hz");
        }
        // 0.005 and 0.001 together: 0.51 %.
        assert!((near(&a.thd, 500.0) - 0.51).abs() < 0.05, "{}", near(&a.thd, 500.0));
        assert_eq!(a.orders().collect::<Vec<_>>(), vec![2, 3, 4, 5]);
    }

    #[test]
    fn a_real_nonlinearity_shows_its_harmonic_too() {
        // x + 0.02 x³ makes the third harmonic 0.005 (minus 46 dB) and no second one.
        let s = Sweep::new(20.0, 6e3, 2.0, RATE).unwrap();
        let r = record(&s, 0.01, 0.3, |x| x.iter().map(|v| v + 0.02 * v * v * v).collect());
        let a = analyze(&r, RATE, &s, Reading::default()).unwrap();
        for hz in [100.0, 500.0, 1e3] {
            let h3 = near(&a.harmonics[1], hz);
            assert!((h3 + 46.0).abs() < 1.5, "H3 at {hz} Hz: {h3} dB");
            assert!(near(&a.harmonics[0], hz) < -60.0, "H2 at {hz} Hz");
        }
    }

    #[test]
    fn a_short_record_or_a_silent_one_is_refused() {
        let s = sweep();
        assert!(analyze(&[0.0; 1000], RATE, &s, Reading::default()).is_err());
        let silent = vec![0.0f32; s.len() + 20_000];
        assert!(analyze(&silent, RATE, &s, Reading::default()).is_err());
        assert!(analyze(&silent, RATE * 2.0, &s, Reading::default()).is_err());
    }

    #[test]
    fn a_sweep_must_fit_the_rate_and_the_time() {
        assert!(Sweep::new(20.0, 30_000.0, 2.0, RATE).is_err());
        assert!(Sweep::new(20.0, 20_000.0, 60.0, RATE).is_err());
        assert!(Sweep::new(20.0, 20.0, 2.0, RATE).is_err());
        assert!(Sweep::new(f64::NAN, 20_000.0, 2.0, RATE).is_err());
    }

    #[test]
    fn the_signal_is_a_clean_sweep() {
        let s = sweep();
        let x = s.signal();
        assert_eq!(x.len(), s.len());
        assert!(x.iter().all(|v| v.abs() <= 1.0) && x[0].abs() < 1e-3);
        // Octave by octave takes the same time: 20 Hz to 20 kHz is ten octaves in 2 s.
        let crossings = |from: usize, to: usize| x[from..to].windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
        let tenth = x.len() / 10;
        let (early, late) = (crossings(0, tenth), crossings(9 * tenth, 10 * tenth));
        assert!(late > 20 * early, "{early} {late}");
    }

    #[test]
    fn csv_has_a_row_for_each_frequency() {
        let s = sweep();
        let r = record(&s, 0.0, 0.3, |x| x.to_vec());
        let a = analyze(&r, RATE, &s, Reading { orders: 3, ..Reading::default() }).unwrap();
        let text = a.csv();
        assert_eq!(text.lines().count(), a.response.len() + 1);
        assert!(text.starts_with("frequency_hz,response_db,h2_db,h3_db,thd_percent"));
        assert!(a.summary().contains("delay"));
    }
}
