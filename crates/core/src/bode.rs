//! Frequency response between two channels: one (CH1 unless chosen) is what goes into
//! the thing under test, the other (CH2) what comes out. Either from broadband captures (cross-spectrum over input
//! spectrum, with coherence) or one frequency at a time. Pure, tested.

use std::collections::VecDeque;
use std::f64::consts::TAU;

use crate::spectrum::{self, Window};

/// One frequency of a response.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Point {
    pub hz: f64,
    pub gain_db: f64,
    /// CH2 against CH1 in degrees, -180 to 180; negative where CH2 lags.
    pub phase_deg: f64,
    /// 0 to 1: how much of CH2 follows from CH1. Known only from several captures.
    pub coherence: Option<f64>,
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
struct C {
    re: f64,
    im: f64,
}

impl C {
    fn power(self) -> f64 {
        self.re * self.re + self.im * self.im
    }
    /// `self` times the conjugate of `o`.
    fn times_conj(self, o: C) -> C {
        C { re: self.re * o.re + self.im * o.im, im: self.im * o.re - self.re * o.im }
    }
    fn add(&mut self, o: C) {
        self.re += o.re;
        self.im += o.im;
    }
    fn angle_deg(self) -> f64 {
        self.im.atan2(self.re).to_degrees()
    }
}

fn db(gain: f64) -> f64 {
    20.0 * gain.max(1e-9).log10()
}

/// The windowed record without its mean.
fn prepared(d: &[f32]) -> Vec<f64> {
    let mean = d.iter().filter(|v| v.is_finite()).map(|&v| v as f64).sum::<f64>() / d.len().max(1) as f64;
    d.iter()
        .enumerate()
        .map(|(i, &v)| if v.is_finite() { (v as f64 - mean) * Window::Hann.weight(i, d.len()) } else { 0.0 })
        .collect()
}

fn transform(d: &[f32], size: usize) -> Vec<C> {
    let mut re = prepared(d);
    re.resize(size, 0.0);
    let mut im = vec![0.0; size];
    spectrum::fft(&mut re, &mut im);
    re.into_iter().zip(im).take(size / 2 + 1).map(|(re, im)| C { re, im }).collect()
}

/// Frequencies where CH1 holds less than this below its strongest are left out: there
/// is nothing to divide by.
const STIMULUS_RANGE_DB: f64 = 45.0;
/// The lowest bins belong to the mean and to the window.
const FIRST_BIN: usize = 3;
/// A bin counts only if it comes this near the strongest bin around it, `NEAR` record
/// bins to either side: the skirts of a spectral line belong to the line's frequency,
/// not to their own.
const SKIRT_DB: f64 = 12.0;
const NEAR: f64 = 6.0;

/// Spectra of many captures collected into a transfer function.
#[derive(Default)]
pub struct Transfer {
    pub count: u64,
    /// Samples and sample interval of what has been added.
    shape: (usize, f64),
    sxx: Vec<f64>,
    syy: Vec<f64>,
    sxy: Vec<C>,
}

impl Transfer {
    pub fn clear(&mut self) {
        *self = Transfer::default();
    }

    /// Add a capture of input `x` and output `y`. Another length or sample rate starts
    /// again.
    pub fn add(&mut self, x: &[f32], y: &[f32], dt: f64) {
        let n = x.len().min(y.len());
        if n < 64 || dt <= 0.0 {
            return;
        }
        if self.shape != (n, dt) {
            self.clear();
            self.shape = (n, dt);
        }
        let size = n.next_power_of_two();
        let (x, y) = (transform(&x[..n], size), transform(&y[..n], size));
        self.sxx.resize(x.len(), 0.0);
        self.syy.resize(x.len(), 0.0);
        self.sxy.resize(x.len(), C::default());
        for (k, (a, b)) in x.into_iter().zip(y).enumerate() {
            self.sxx[k] += a.power();
            self.syy[k] += b.power();
            self.sxy[k].add(b.times_conj(a));
        }
        self.count += 1;
    }

    fn coherence(&self, k: usize) -> f64 {
        (self.sxy[k].power() / (self.sxx[k] * self.syy[k]).max(1e-300)).min(1.0)
    }

    /// The response in steps of `per_decade` to a factor of ten, at the frequencies
    /// where CH1 has something to show.
    pub fn points(&self, per_decade: u32) -> Vec<Point> {
        if self.count == 0 || self.sxx.len() <= FIRST_BIN {
            return Vec::new();
        }
        let size = self.shape.0.next_power_of_two();
        let bin_hz = 1.0 / (size as f64 * self.shape.1);
        let reach = (NEAR * size as f64 / self.shape.0 as f64).ceil() as usize;
        let counts = |k: usize| {
            let around = &self.sxx[k.saturating_sub(reach)..(k + reach + 1).min(self.sxx.len())];
            let top = around.iter().copied().fold(0.0, f64::max);
            self.sxx[k] >= top * 10f64.powf(-SKIRT_DB / 10.0)
        };
        let strongest = self.sxx[FIRST_BIN..].iter().copied().fold(0.0, f64::max);
        let least = strongest * 10f64.powf(-STIMULUS_RANGE_DB / 10.0);
        if strongest <= 0.0 {
            return Vec::new();
        }
        let step = |k: usize| ((k as f64 * bin_hz).log10() * per_decade.max(1) as f64).round() as i64;
        let mut out = Vec::new();
        let mut k = FIRST_BIN;
        while k < self.sxx.len() {
            let here = step(k);
            // Weighted by the stimulus: frequency, gain, direction and coherence.
            let (mut weight, mut hz, mut gain, mut coherence) = (0.0, 0.0, 0.0, 0.0);
            let mut direction = C::default();
            while k < self.sxx.len() && step(k) == here {
                let w = self.sxx[k];
                if w >= least && counts(k) {
                    let h = self.sxy[k].power().sqrt() / w;
                    weight += w;
                    hz += w * k as f64 * bin_hz;
                    gain += w * h;
                    coherence += w * self.coherence(k);
                    let length = self.sxy[k].power().sqrt().max(1e-300);
                    direction.add(C { re: w * self.sxy[k].re / length, im: w * self.sxy[k].im / length });
                }
                k += 1;
            }
            if weight > 0.0 {
                out.push(Point {
                    hz: hz / weight,
                    gain_db: db(gain / weight),
                    phase_deg: direction.angle_deg(),
                    coherence: (self.count > 1).then_some(coherence / weight),
                });
            }
        }
        out
    }
}

/// One frequency in both channels.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Tone {
    pub hz: f64,
    /// Peak amplitude of the frequency in each channel.
    pub input: f64,
    pub output: f64,
    /// Output over input.
    pub gain: f64,
    pub phase_deg: f64,
}

impl Tone {
    pub fn point(&self) -> Point {
        Point { hz: self.hz, gain_db: db(self.gain), phase_deg: self.phase_deg, coherence: None }
    }
}

/// The windowed Fourier sum of a prepared record at any frequency.
fn component(d: &[f64], cycles_per_sample: f64) -> C {
    let (s, c) = (-TAU * cycles_per_sample).sin_cos();
    let (mut re, mut im) = (1.0, 0.0);
    let mut sum = C::default();
    for &v in d {
        sum.re += v * re;
        sum.im += v * im;
        (re, im) = (re * c - im * s, re * s + im * c);
    }
    sum
}

/// Periods a record must hold for a frequency to be measured.
pub const MIN_PERIODS: f64 = 2.5;

/// Gain and phase at one frequency: the one given, or the strongest in `x`. The
/// frequency is refined on `x`. `None` where the record holds too few periods.
pub fn tone(x: &[f32], y: &[f32], dt: f64, near: Option<f64>) -> Option<Tone> {
    let n = x.len().min(y.len());
    if n < 64 || dt <= 0.0 {
        return None;
    }
    let record = n as f64 * dt;
    let start = match near {
        Some(hz) => hz,
        None => spectrum::spectrum(&x[..n], dt, Window::Hann)?.peak()?.0,
    };
    let (x, y) = (prepared(&x[..n]), prepared(&y[..n]));
    let power = |hz: f64| component(&x, hz * dt).power();
    // The strongest of a few places around the start, then the top of the window's main
    // peak there, narrowed down by thirds.
    let coarse =
        (-8..=8).map(|i| (start + 0.5 * i as f64 / record).max(0.0)).max_by(|&a, &b| power(a).total_cmp(&power(b)))?;
    let (mut lo, mut hi) = ((coarse - 0.5 / record).max(0.0), coarse + 0.5 / record);
    for _ in 0..40 {
        let (a, b) = (lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0);
        if power(a) < power(b) { lo = a } else { hi = b }
    }
    let hz = (lo + hi) / 2.0;
    if hz * record < MIN_PERIODS || hz >= 0.5 / dt {
        return None;
    }
    let (a, b) = (component(&x, hz * dt), component(&y, hz * dt));
    // A Hann window passes half of a component's amplitude, split over both signs.
    let scale = 4.0 / n as f64;
    let (input, output) = (a.power().sqrt() * scale, b.power().sqrt() * scale);
    (input > 0.0).then(|| Tone { hz, input, output, gain: output / input, phase_deg: b.times_conj(a).angle_deg() })
}

/// The mean of several readings of one frequency, as vectors.
pub fn mean_tone(tones: &[Tone]) -> Option<Tone> {
    let n = tones.len() as f64;
    let mean = |get: fn(&Tone) -> f64| tones.iter().map(get).sum::<f64>() / n;
    let (mut re, mut im) = (0.0, 0.0);
    for t in tones {
        let (s, c) = t.phase_deg.to_radians().sin_cos();
        re += t.gain * c;
        im += t.gain * s;
    }
    (!tones.is_empty()).then(|| Tone {
        hz: mean(|t| t.hz),
        input: mean(|t| t.input),
        output: mean(|t| t.output),
        gain: re.hypot(im) / n,
        phase_deg: im.atan2(re).to_degrees(),
    })
}

/// A difference of angles within -180 to 180 degrees.
pub fn wrap(deg: f64) -> f64 {
    (deg + 180.0).rem_euclid(360.0) - 180.0
}

/// Readings a hand-set generator must repeat before a point is logged.
const STEADY: usize = 5;

/// Waits for a reading to stay put, for a sweep made by hand.
#[derive(Default)]
pub struct Steady {
    last: VecDeque<Tone>,
    logged: Option<Tone>,
}

impl Steady {
    pub fn clear(&mut self) {
        *self = Steady::default();
    }

    /// Take a reading. Returns a point once the last few agree and differ from the
    /// point returned before.
    pub fn push(&mut self, t: Tone) -> Option<Point> {
        self.last.push_back(t);
        if self.last.len() > STEADY {
            self.last.pop_front();
        }
        if self.last.len() < STEADY {
            return None;
        }
        let tones: Vec<Tone> = self.last.iter().copied().collect();
        let mean = mean_tone(&tones)?;
        let steady = tones.iter().all(|t| {
            (t.hz - mean.hz).abs() <= 0.005 * mean.hz
                && (db(t.gain) - db(mean.gain)).abs() <= 0.3
                // A tiny output has no phase to speak of.
                && (wrap(t.phase_deg - mean.phase_deg).abs() <= 3.0 || mean.gain < 0.02)
        });
        let new = self.logged.is_none_or(|old| {
            (mean.hz - old.hz).abs() > 0.02 * old.hz
                || (db(mean.gain) - db(old.gain)).abs() > 1.0
                || wrap(mean.phase_deg - old.phase_deg).abs() > 10.0
        });
        (steady && new).then(|| {
            self.logged = Some(mean);
            mean.point()
        })
    }
}

/// Put a point in its place by frequency; it replaces one at nearly the same.
pub fn insert(points: &mut Vec<Point>, p: Point) {
    points.retain(|q| (q.hz - p.hz).abs() > 0.02 * p.hz);
    let at = points.partition_point(|q| q.hz < p.hz);
    points.insert(at, p);
}

/// The phases without jumps of a whole turn from one point to the next.
pub fn unwrapped(points: &[Point]) -> Vec<f64> {
    let mut out: Vec<f64> = Vec::with_capacity(points.len());
    for p in points {
        let next = out.last().map_or(p.phase_deg, |&last| last + wrap(p.phase_deg - last));
        out.push(next);
    }
    out
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Margins {
    /// Where the gain falls through 0 dB, and the phase left to -180° there.
    pub phase: Option<(f64, f64)>,
    /// Where the phase passes -180°, and the gain left to 0 dB there.
    pub gain: Option<(f64, f64)>,
}

/// Crossings of -180° further down than this are the phase of noise.
const MARGIN_FLOOR_DB: f64 = -60.0;

/// The stability margins of an open-loop response, from the lowest crossing of each
/// kind, found between points on a logarithmic frequency scale.
pub fn margins(points: &[Point]) -> Margins {
    let phase = unwrapped(points);
    let mut m = Margins::default();
    let between = |a: f64, b: f64, part: f64| a + (b - a) * part;
    for i in 1..points.len() {
        let (a, b) = (points[i - 1], points[i]);
        let hz = |part: f64| 10f64.powf(between(a.hz.log10(), b.hz.log10(), part));
        if m.phase.is_none() && a.gain_db >= 0.0 && b.gain_db < 0.0 {
            let part = a.gain_db / (a.gain_db - b.gain_db);
            m.phase = Some((hz(part), wrap(between(phase[i - 1], phase[i], part) + 180.0)));
        }
        // Half a turn, whichever way round the phase was counted.
        let turns = |deg: f64| ((deg - 180.0) / 360.0).floor();
        let audible = a.gain_db > MARGIN_FLOOR_DB && b.gain_db > MARGIN_FLOOR_DB;
        if m.gain.is_none() && audible && turns(phase[i - 1]) != turns(phase[i]) {
            let at = 180.0 + 360.0 * turns(phase[i - 1]).max(turns(phase[i]));
            let part = (at - phase[i - 1]) / (phase[i] - phase[i - 1]);
            m.gain = Some((hz(part), -between(a.gain_db, b.gain_db, part)));
        }
    }
    m
}

/// Frequencies from `from` to `to` hertz in equal ratios, in whole hertz as the
/// generator takes them.
pub fn frequencies(from: f64, to: f64, per_decade: u32) -> Vec<f64> {
    let (from, to) = (from.max(1.0), to.max(from.max(1.0)));
    let steps = ((to / from).log10() * per_decade.max(1) as f64 - 1e-9).ceil().max(0.0) as u32;
    let mut out: Vec<f64> =
        (0..=steps).map(|i| (from * (to / from).powf(i as f64 / steps.max(1) as f64)).round()).collect();
    out.dedup();
    out
}

pub fn csv(points: &[Point]) -> String {
    let mut out = String::from("frequency_Hz,gain_dB,phase_deg,coherence\n");
    for p in points {
        let coherence = p.coherence.map_or(String::new(), |c| format!("{c:.4}"));
        out.push_str(&format!("{:.6e},{:.4},{:.3},{coherence}\n", p.hz, p.gain_db, p.phase_deg));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f64 = 1e-6;

    /// A first-order low-pass at `corner` hertz, run over a signal that has settled.
    fn low_pass(x: &[f32], corner: f64) -> Vec<f32> {
        // The bilinear form, whose response is the analog one far below half the rate.
        let k = (std::f64::consts::PI * corner * DT).tan();
        let (b, a) = (k / (1.0 + k), (k - 1.0) / (k + 1.0));
        let (mut last_x, mut y) = (x[0] as f64, x[0] as f64);
        x.iter()
            .map(|&v| {
                y = b * (v as f64 + last_x) - a * y;
                last_x = v as f64;
                y as f32
            })
            .collect()
    }

    fn noise(seed: u64, n: usize) -> Vec<f32> {
        let mut s = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        (0..n)
            .map(|_| {
                s ^= s << 13;
                s ^= s >> 7;
                s ^= s << 17;
                (s % 2001) as f32 / 1000.0 - 1.0
            })
            .collect()
    }

    fn expected(hz: f64, corner: f64) -> (f64, f64) {
        let r = hz / corner;
        (-10.0 * (1.0 + r * r).log10(), -r.atan().to_degrees())
    }

    #[test]
    fn noise_through_a_filter_gives_its_response() {
        let mut t = Transfer::default();
        for seed in 0..40 {
            // Cut from a longer stretch, so that the filter has settled.
            let x = noise(seed + 1, 6000);
            let y = low_pass(&x, 20e3);
            t.add(&x[1000..], &y[1000..], DT);
        }
        let points = t.points(10);
        assert!(points.len() > 20);
        for p in points.iter().filter(|p| (1e3..100e3).contains(&p.hz)) {
            let (gain, phase) = expected(p.hz, 20e3);
            assert!((p.gain_db - gain).abs() < 1.0, "{p:?} {gain}");
            assert!(wrap(p.phase_deg - phase).abs() < 8.0, "{p:?} {phase}");
            assert!(p.coherence.unwrap() > 0.9, "{p:?}");
        }
    }

    #[test]
    fn unrelated_channels_have_little_coherence() {
        let mut t = Transfer::default();
        for seed in 0..40 {
            t.add(&noise(seed * 2 + 1, 4096), &noise(seed * 2 + 1000, 4096), DT);
        }
        let points = t.points(10);
        let mean = points.iter().filter_map(|p| p.coherence).sum::<f64>() / points.len() as f64;
        assert!(mean < 0.2, "{mean}");
        // One capture alone cannot tell.
        let mut one = Transfer::default();
        one.add(&noise(1, 4096), &noise(2, 4096), DT);
        assert!(one.points(10).iter().all(|p| p.coherence.is_none()));
    }

    #[test]
    fn a_square_wave_gives_the_response_at_its_harmonics_only() {
        let square: Vec<f32> = (0..6000).map(|i| if (i % 500) < 250 { 3.0 } else { 0.0 }).collect();
        let out = low_pass(&square, 5e3);
        let mut t = Transfer::default();
        t.add(&square[1000..], &out[1000..], DT);
        t.add(&square[1000..], &out[1000..], DT);
        let points = t.points(50);
        // Odd harmonics of 2 kHz; the window spreads each over its neighbours.
        // Higher up one step holds several harmonics, whose mean frequency it has.
        for p in points.iter().filter(|p| p.hz < 40e3) {
            let harmonic = (p.hz / 2000.0).round();
            assert!((p.hz - harmonic * 2000.0).abs() < 500.0 && harmonic as i64 % 2 == 1, "{p:?}");
        }
        for hz in [2e3, 6e3, 10e3] {
            let p = points.iter().min_by(|a, b| (a.hz - hz).abs().total_cmp(&(b.hz - hz).abs())).unwrap();
            let (gain, phase) = expected(hz, 5e3);
            assert!((p.gain_db - gain).abs() < 0.6 && (p.phase_deg - phase).abs() < 5.0, "{p:?} {gain} {phase}");
        }
        // Another timebase starts again.
        t.add(&square, &out, DT * 2.0);
        assert_eq!(t.count, 1);
    }

    #[test]
    fn one_frequency_is_found_and_measured() {
        let n = 5000;
        for hz in [733.0, 4_321.0, 200e3] {
            let x: Vec<f32> = (0..n).map(|i| (0.3 + 2.0 * (TAU * hz * i as f64 * DT).sin()) as f32).collect();
            let y: Vec<f32> = (0..n).map(|i| (-1.0 + 0.5 * (TAU * hz * i as f64 * DT - 1.0).sin()) as f32).collect();
            for near in [None, Some(hz * 1.001)] {
                let t = tone(&x, &y, DT, near).unwrap();
                assert!((t.hz - hz).abs() < 1e-3 * hz, "{t:?}");
                assert!((t.input - 2.0).abs() < 0.01 && (t.gain - 0.25).abs() < 0.002, "{t:?}");
                assert!((t.phase_deg + 1f64.to_degrees()).abs() < 0.3, "{t:?}");
            }
        }
        // Two periods are too few.
        let slow: Vec<f32> = (0..n).map(|i| (TAU * 400.0 * i as f64 * DT).sin() as f32).collect();
        assert!(tone(&slow, &slow, DT, None).is_none_or(|t| t.hz > 450.0));
    }

    #[test]
    fn phases_are_averaged_as_directions() {
        let t = |phase_deg| Tone { hz: 1e3, input: 1.0, output: 1.0, gain: 1.0, phase_deg };
        let m = mean_tone(&[t(179.0), t(-179.0)]).unwrap();
        assert!((m.phase_deg.abs() - 180.0).abs() < 1e-6);
        assert!(mean_tone(&[]).is_none());
    }

    #[test]
    fn a_point_is_logged_once_the_reading_holds_still() {
        let t = |hz: f64, gain| Tone { hz, input: 1.0, output: gain, gain, phase_deg: -10.0 };
        let mut s = Steady::default();
        // Being turned: nothing.
        for i in 0..10 {
            assert!(s.push(t(1000.0 + 50.0 * i as f64, 0.5)).is_none());
        }
        let logged: Vec<Point> = (0..20).filter_map(|_| s.push(t(2000.0, 0.5))).collect();
        assert_eq!(logged.len(), 1);
        assert!((logged[0].hz - 2000.0).abs() < 1.0);
        let logged: Vec<Point> = (0..20).filter_map(|_| s.push(t(4000.0, 0.4))).collect();
        assert_eq!(logged.len(), 1);
        // The same frequency again replaces the point.
        let mut points = Vec::new();
        insert(&mut points, logged[0]);
        insert(&mut points, t(1000.0, 1.0).point());
        insert(&mut points, t(4010.0, 0.3).point());
        assert_eq!(points.iter().map(|p| p.hz).collect::<Vec<_>>(), [1000.0, 4010.0]);
    }

    #[test]
    fn margins_come_from_the_two_crossings() {
        // An integrator with two further poles: 100 / (s (1 + s)²) in angular terms.
        let points: Vec<Point> = (0..250)
            .map(|i| {
                let w = 10f64.powf(-2.0 + i as f64 * 0.02);
                let pole = 100.0;
                let gain = 10.0 / (w * (1.0 + (w / pole).powi(2)));
                let phase = -90.0 - 2.0 * (w / pole).atan().to_degrees();
                Point { hz: w, gain_db: db(gain), phase_deg: wrap(phase), coherence: None }
            })
            .collect();
        let m = margins(&points);
        let (hz, pm) = m.phase.unwrap();
        assert!((hz - 9.9).abs() < 0.1, "{hz}");
        assert!((pm - (90.0 - 2.0 * (0.099f64).atan().to_degrees())).abs() < 0.2, "{pm}");
        // -180° where w equals the pole: gain there is 10 / (100 * 2).
        let (hz, gm) = m.gain.unwrap();
        assert!((hz - 100.0).abs() < 0.5, "{hz}");
        assert!((gm + db(0.05)).abs() < 0.1, "{gm}");
        assert_eq!(margins(&points[..10]), Margins::default());
        let u = unwrapped(&points);
        assert!(u.windows(2).all(|w| w[1] <= w[0] + 1e-9) && *u.last().unwrap() < -250.0);
    }

    #[test]
    fn sweep_frequencies_step_by_equal_ratios() {
        let f = frequencies(100.0, 10e3, 5);
        assert_eq!(f.len(), 11);
        assert_eq!((f[0], f[5], f[10]), (100.0, 1000.0, 10000.0));
        // Whole hertz, each once.
        let low = frequencies(1.0, 5.0, 20);
        assert_eq!(low, [1.0, 2.0, 3.0, 4.0, 5.0]);
        assert_eq!(frequencies(500.0, 500.0, 10), [500.0]);
        let text = csv(&[Point { hz: 1000.0, gain_db: -3.0103, phase_deg: -45.0, coherence: Some(0.99) }]);
        assert_eq!(text.lines().nth(1).unwrap(), "1.000000e3,-3.0103,-45.000,0.9900");
    }
}
