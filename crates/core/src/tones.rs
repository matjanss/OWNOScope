//! Test signals for distortion and headroom, and how a recording of one is read: the
//! two-tone intermodulation tests (SMPTE, DIN, CCIF twin tone), the same with the pair
//! swept in steps, a multitone (tones on a grid, their phases chosen to keep the crest
//! factor low) and band-limited noise of a chosen crest factor. Pure, tested.
//!
//! (A multitone of few tones, spaced by the octave, cannot be made low in crest factor: its
//! tones drift through every phase to one another; ten decibels is what it comes to.)
//!
//! Each signal is played once and recorded. The recording is read in its steady part:
//! its first and last moments, the sound coming out late and the fades, are left out.

use std::f64::consts::{PI, TAU};

use serde::{Deserialize, Serialize};

use crate::ess::ifft;
use crate::settings::Chan;
use crate::spectrum::fft;
use crate::stimulus::{Kind as Source, SOUND_RATE, Shape, Signal};

/// Longest signal and shortest, seconds.
pub const MOST_SECONDS: f64 = 10.0;
pub const LEAST_SECONDS: f64 = 1.0;
/// Seconds each pair of the swept test is held.
pub const STEP_SECONDS: f64 = 0.5;
/// Most pairs in the swept test: 20 of them make the longest signal.
pub const MOST_STEPS: usize = 20;
/// Lowest crest factor the noise is made to, and the highest (what plain noise has).
pub const CREST: std::ops::RangeInclusive<f64> = 4.0..=12.0;
/// Seconds of fade at the ends of a signal, and of each step.
const FADE: f64 = 0.02;
const STEP_FADE: f64 = 0.01;
/// Highest frequency, in parts of the sample rate.
const TOP: f64 = 0.45;
/// Longest multitone.
const MOST_TONES: usize = 64;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Kind {
    /// 60 Hz and 7 kHz, 4 to 1.
    #[default]
    Smpte,
    /// 250 Hz and 8 kHz, 4 to 1.
    Din,
    /// 19 kHz and 20 kHz, 1 to 1: the difference tone and the products beside the pair.
    Ccif,
    /// A pair a fixed distance apart, moved up in steps.
    Swept,
    Multitone,
    Noise,
}

impl Kind {
    pub const ALL: [Kind; 6] = [Kind::Smpte, Kind::Din, Kind::Ccif, Kind::Swept, Kind::Multitone, Kind::Noise];

    pub fn label(self) -> &'static str {
        match self {
            Kind::Smpte => "SMPTE IMD",
            Kind::Din => "DIN IMD",
            Kind::Ccif => "CCIF twin tone",
            Kind::Swept => "Swept twin tone",
            Kind::Multitone => "Multitone",
            Kind::Noise => "Noise",
        }
    }

    /// The two frequencies and the low one's size against the high one's, where they
    /// are fixed by the standard.
    fn pair(self) -> Option<(f64, f64, f64)> {
        match self {
            Kind::Smpte => Some((60.0, 7000.0, 4.0)),
            Kind::Din => Some((250.0, 8000.0, 4.0)),
            Kind::Ccif => Some((19_000.0, 20_000.0, 1.0)),
            _ => None,
        }
    }
}

/// What is asked for.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Test {
    pub kind: Kind,
    /// What plays it: the sound output, or the test generator (the three fixed pairs).
    pub source: Source,
    /// The sound output's level, per cent of the loudest the program plays.
    pub level: f64,
    pub input: Chan,
    /// The sound output's samples a second.
    pub rate: u32,
    /// Seconds (not the swept test's: its steps decide).
    pub seconds: f64,
    /// The band of the multitone and the noise; the swept pair's middle moves from `f1` to `f2`.
    pub f1: f64,
    pub f2: f64,
    /// Tones an octave of the multitone, steps an octave of the swept test.
    pub per_octave: f64,
    /// Peak over RMS of the noise, dB.
    pub crest_db: f64,
    /// Distance between the swept pair's tones.
    pub spacing: f64,
}

impl Default for Test {
    fn default() -> Self {
        Test {
            kind: Kind::Smpte,
            source: Source::Sound,
            level: Source::Sound.default_level(),
            input: Chan::CH1,
            rate: SOUND_RATE,
            seconds: 4.0,
            f1: 20.0,
            f2: 20e3,
            per_octave: 3.0,
            crest_db: 10.0,
            spacing: 1000.0,
        }
    }
}

impl Test {
    /// Numbers that make a signal, whatever was given, for the kind it is.
    pub fn sanitize(&mut self) {
        let d = Test::default();
        let fit = |v: f64, d: f64, lo: f64, hi: f64| if v.is_finite() { v.clamp(lo, hi) } else { d };
        self.rate = self.rate.clamp(8_000, 384_000);
        let top = TOP * f64::from(self.rate);
        let (_, level) = self.source.level();
        let level_default = self.source.default_level();
        self.level = fit(self.level, level_default, *level.start(), *level.end());
        self.seconds = fit(self.seconds, d.seconds, LEAST_SECONDS, MOST_SECONDS);
        self.crest_db = fit(self.crest_db, d.crest_db, *CREST.start(), *CREST.end());
        self.spacing = fit(self.spacing, d.spacing, 200.0, top / 4.0);
        self.f1 = fit(self.f1, d.f1, 5.0, top / 2.0);
        self.f2 = fit(self.f2, d.f2, 10.0, top);
        self.per_octave = fit(self.per_octave, d.per_octave, 0.5, 12.0);
        match self.kind {
            Kind::Swept => {
                // The lowest product (2 fa - fb) has to stay above zero, the highest below the top.
                self.f1 = self.f1.max(2.0 * self.spacing);
                self.f2 = self.f2.min(top - 1.5 * self.spacing).max(self.f1 * 1.5);
                while self.steps() > MOST_STEPS && self.per_octave > 0.5 {
                    self.per_octave = (self.per_octave - 0.5).max(0.5);
                }
            }
            Kind::Multitone | Kind::Noise => {
                self.f2 = self.f2.max(self.f1 * 2.0).min(top);
                self.f1 = self.f1.min(self.f2 / 2.0);
                while self.kind == Kind::Multitone && self.tones().len() >= MOST_TONES && self.per_octave > 0.5 {
                    self.per_octave = (self.per_octave - 0.5).max(0.5);
                }
            }
            _ => {}
        }
    }

    /// The highest frequency in the signal or among its products, hertz.
    pub fn top(&self) -> f64 {
        match self.kind.pair() {
            Some((_, hi, _)) => hi + 1000.0,
            None => self.f2 + if self.kind == Kind::Swept { 1.5 * self.spacing } else { 0.0 },
        }
    }

    /// What the test generator is set to for the whole time, if that is what plays it: the
    /// low tone and, as its second sine, the high one.
    pub fn steady(&self) -> Option<Signal> {
        let (lo, hi, ratio) = self.kind.pair().filter(|_| self.source == Source::TestGenerator)?;
        Some(Signal {
            shape: Shape::Sine,
            hz: lo,
            level: self.level * ratio / (ratio + 1.0),
            offset: self.source.default_offset(),
            hum: self.level / (ratio + 1.0),
            hum_hz: hi,
            ..Signal::default()
        })
    }

    /// Whether the signal fits the source and its sample rate.
    pub fn check(&self) -> Result<(), String> {
        match self.source {
            Source::Sound => {}
            Source::TestGenerator if self.kind.pair().is_some() => return Ok(()),
            Source::TestGenerator => return Err("the test generator plays the three fixed pairs only".into()),
            _ => return Err("the signals are played by the sound output or the test generator".into()),
        }
        let top = self.top();
        if top > TOP * f64::from(self.rate) {
            return Err(format!(
                "this needs a sample rate of at least {:.0} samples a second ({top:.0} Hz at the top)",
                top / TOP
            ));
        }
        if self.kind == Kind::Swept && self.f1 < 2.0 * self.spacing {
            return Err("the lowest pair must sit at least twice the spacing up".into());
        }
        if self.kind == Kind::Swept && self.steps() > MOST_STEPS {
            return Err(format!("at most {MOST_STEPS} steps"));
        }
        Ok(())
    }

    /// Steps of the swept test.
    pub fn steps(&self) -> usize {
        ((self.f2 / self.f1).log2() * self.per_octave).ceil().max(1.0) as usize + 1
    }

    /// The middles of the swept test's pairs.
    pub fn centres(&self) -> Vec<f64> {
        let n = self.steps();
        (0..n).map(|i| self.f1 * (self.f2 / self.f1).powf(i as f64 / (n - 1).max(1) as f64)).collect()
    }

    /// The multitone's frequencies, `per_octave` to the octave, each on a bin of the
    /// period the signal repeats at (`noise_period`): that is what lets its phases be
    /// chosen for a low crest factor.
    pub fn tones(&self) -> Vec<f64> {
        let df = f64::from(self.rate) / noise_period(self.rate) as f64;
        let mut bins: Vec<usize> = Vec::new();
        let mut f = self.f1;
        while f <= self.f2 * 1.0001 && bins.len() < MOST_TONES {
            let k = (f / df).round().max(1.0) as usize;
            if bins.last() != Some(&k) {
                bins.push(k);
            }
            f *= 2f64.powf(1.0 / self.per_octave);
        }
        bins.iter().map(|&k| k as f64 * df).collect()
    }

    /// Seconds the signal lasts.
    pub fn duration(&self) -> f64 {
        if self.kind == Kind::Swept { self.steps() as f64 * STEP_SECONDS } else { self.seconds }
    }

    /// The signal, at most 1 either way, at the sound output's rate.
    pub fn samples(&self) -> Result<Vec<f32>, String> {
        self.check()?;
        let rate = f64::from(self.rate);
        let n = (self.duration() * rate).round() as usize;
        let mut out: Vec<f64> = match self.kind {
            Kind::Smpte | Kind::Din | Kind::Ccif => {
                let (lo, hi, ratio) = self.kind.pair().unwrap_or_default();
                let (a, b) = (ratio / (ratio + 1.0), 1.0 / (ratio + 1.0));
                (0..n)
                    .map(|i| {
                        let t = i as f64 / rate;
                        a * (TAU * lo * t).sin() + b * (TAU * hi * t).sin()
                    })
                    .collect()
            }
            Kind::Swept => {
                let seg = (STEP_SECONDS * rate).round() as usize;
                let fade = (STEP_FADE * rate) as usize;
                let mut out = Vec::with_capacity(n);
                for fc in self.centres() {
                    let (fa, fb) = (fc - self.spacing / 2.0, fc + self.spacing / 2.0);
                    for i in 0..seg {
                        let t = i as f64 / rate;
                        let edge = i.min(seg - 1 - i);
                        let gain = if edge < fade { 0.5 - 0.5 * (PI * edge as f64 / fade as f64).cos() } else { 1.0 };
                        out.push(gain * 0.5 * ((TAU * fa * t).sin() + (TAU * fb * t).sin()));
                    }
                }
                out
            }
            Kind::Multitone => {
                let period = noise_period(self.rate);
                let df = rate / period as f64;
                let bins: Vec<usize> = self.tones().iter().map(|f| (f / df).round() as usize).collect();
                let one = tone_signal(period, &bins);
                (0..n).map(|i| one[i % period]).collect()
            }
            Kind::Noise => {
                let period = noise_period(self.rate);
                let one = crest_noise(period, rate, self.f1, self.f2, self.crest_db);
                (0..n).map(|i| one[i % period]).collect()
            }
        };
        if self.kind != Kind::Swept {
            let fade = ((FADE * rate) as usize).min(n / 4).max(1);
            for i in 0..fade {
                let gain = 0.5 - 0.5 * (PI * i as f64 / fade as f64).cos();
                out[i] *= gain;
                out[n - 1 - i] *= gain;
            }
        }
        Ok(out.iter().map(|&v| v as f32).collect())
    }
}

/// Samples in the noise's period: a power of two of about a second and a half.
fn noise_period(rate: u32) -> usize {
    (f64::from(rate) * 1.5).log2().round().exp2() as usize
}

/// Peak over RMS of `x`, in dB.
pub fn crest_db(x: &[f64]) -> f64 {
    let mean = x.iter().sum::<f64>() / x.len().max(1) as f64;
    let rms = (x.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / x.len().max(1) as f64).sqrt();
    let peak = x.iter().fold(0.0f64, |m, v| m.max((v - mean).abs()));
    20.0 * (peak / rms.max(1e-30)).log10()
}

/// One period of noise with a flat spectrum from `f1` to `f2` and nothing else, its
/// peaks cut to `crest` dB over its RMS and the spectrum put back, over and over: what
/// each step gives up in flatness it gains back in peaks that no longer stand out.
/// Between 1 and -1.
fn crest_noise(n: usize, rate: f64, f1: f64, f2: f64, crest: f64) -> Vec<f64> {
    let df = rate / n as f64;
    let (k1, k2) = ((f1 / df).ceil() as usize, ((f2 / df).floor() as usize).min(n / 2 - 1));
    crest_signal(n, &(k1..=k2).collect::<Vec<_>>(), crest)
}

/// One period of `n` samples made of the bins given, each as strong as the other, with
/// the phases found by cutting the peaks to `crest` dB over the RMS and putting the
/// spectrum back, over and over. Between 1 and -1.
fn crest_signal(n: usize, bins: &[usize], crest: f64) -> Vec<f64> {
    let mut seed = 0x2545_F491_4F6C_DD1Du64;
    let mut random = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    let mut phases: Vec<f64> = (0..n / 2).map(|_| TAU * random()).collect();
    let (mut re, mut im) = (vec![0.0; n], vec![0.0; n]);
    let build = |re: &mut [f64], im: &mut [f64], phases: &[f64]| {
        re.fill(0.0);
        im.fill(0.0);
        for &k in bins {
            let (s, c) = phases[k].sin_cos();
            (re[k], im[k]) = (c, s);
            (re[n - k], im[n - k]) = (c, -s);
        }
        ifft(re, im);
    };
    build(&mut re, &mut im, &phases);
    let limit = 10f64.powf(crest / 20.0);
    for _ in 0..60 {
        let rms = (re.iter().map(|v| v * v).sum::<f64>() / n as f64).sqrt();
        let cap = limit * rms;
        re.iter_mut().for_each(|v| *v = v.clamp(-cap, cap));
        im.fill(0.0);
        fft(&mut re, &mut im);
        for &k in bins {
            phases[k] = im[k].atan2(re[k]);
        }
        build(&mut re, &mut im, &phases);
    }
    let peak = re.iter().fold(1e-30f64, |m, v| m.max(v.abs()));
    re.iter().map(|v| v / peak).collect()
}

/// One period of `n` samples of the bins given, each as strong as the other, with the
/// phases moved one tone at a time to wherever they lower the highest peaks (the sum of
/// the eighth powers of the samples is what is lowered), from the phases of a sweep
/// through the tones. Between 1 and -1.
fn tone_signal(n: usize, bins: &[usize]) -> Vec<f64> {
    // The peaks are looked for on every `skip`th sample, as long as the top tone has four of them to a period.
    let top = bins.iter().copied().max().unwrap_or(1);
    let skip = (n / (4 * top)).clamp(1, 8);
    let m = n / skip;
    let table: Vec<(f64, f64)> = (0..n).map(|i| (TAU * i as f64 / n as f64).sin_cos()).collect();
    let line = |k: usize| -> Vec<(f64, f64)> { (0..m).map(|i| table[(k * i * skip) % n]).collect() };
    let lines: Vec<Vec<(f64, f64)>> = bins.iter().map(|&k| line(k)).collect();
    // A sweep through the tones, each held back by the share of the tones below it.
    let count = bins.len() as f64;
    let mut phases = Vec::with_capacity(bins.len());
    let (mut phase, mut last) = (0.0, 0.0);
    for (i, &k) in bins.iter().enumerate() {
        phase -= TAU * (k as f64 - last) * (i as f64 + 0.5) / count;
        last = k as f64;
        phases.push(phase);
    }
    // cos(a + phase), with a's sine and cosine from the table.
    let value = |phase: f64, l: &[(f64, f64)], i: usize| {
        let (s, c) = phase.sin_cos();
        l[i].1 * c - l[i].0 * s
    };
    let mut x: Vec<f64> = (0..m).map(|i| lines.iter().zip(&phases).map(|(l, &p)| value(p, l, i)).sum()).collect();
    let cost = |x: &[f64]| x.iter().map(|v| v.powi(8)).sum::<f64>();
    let mut best = cost(&x);
    for sweep in 0..6 {
        let mut improved = false;
        for t in 0..bins.len() {
            let old = phases[t];
            let (so, co) = old.sin_cos();
            let mut choice = (best, old);
            let tries: Vec<f64> = if sweep < 3 {
                (1..16).map(|j| old + TAU / 16.0 * j as f64).collect()
            } else {
                (-3..=3).filter(|&j| j != 0).map(|j| old + TAU / 96.0 * j as f64).collect()
            };
            for p in tries {
                let (sp, cp) = p.sin_cos();
                let l = &lines[t];
                let c: f64 = x.iter().zip(l).map(|(x, l)| (x + l.1 * (cp - co) - l.0 * (sp - so)).powi(8)).sum();
                if c < choice.0 * 0.9999 {
                    choice = (c, p);
                }
            }
            if choice.1 != old {
                let (sp, cp) = choice.1.sin_cos();
                for (x, l) in x.iter_mut().zip(&lines[t]) {
                    *x += l.1 * (cp - co) - l.0 * (sp - so);
                }
                (best, phases[t]) = choice;
                improved = true;
            }
        }
        if !improved {
            break;
        }
    }
    let mut out: Vec<f64> = (0..n)
        .map(|i| bins.iter().zip(&phases).map(|(&k, &p)| (TAU * (k * i % n) as f64 / n as f64 + p).cos()).sum())
        .collect();
    let peak = out.iter().fold(1e-30f64, |m, v| m.max(v.abs()));
    out.iter_mut().for_each(|v| *v /= peak);
    out
}

/// A product of the two tones, or the strongest thing between the multitone's.
#[derive(Clone, PartialEq, Debug)]
pub struct Product {
    pub name: String,
    pub hz: f64,
    /// Against the reference tone (the high one; the sum of the pair for CCIF; the
    /// mean of the multitone's), dB.
    pub db: f64,
}

/// A number the test comes to.
#[derive(Clone, PartialEq, Debug)]
pub struct Figure {
    pub name: &'static str,
    pub value: f64,
    pub unit: &'static str,
}

impl Figure {
    fn decimals(&self) -> usize {
        if self.unit.contains('%') { 3 } else { 1 }
    }
}

/// What a recording says.
#[derive(Clone, PartialEq, Debug)]
pub struct Analysis {
    pub kind: Kind,
    pub rate: f64,
    /// Seconds from the start of the record to the signal's start.
    pub delay: f64,
    /// Frequency and level in dB: lines of a tone test against the reference tone,
    /// noise against its mean level in the band.
    pub spectrum: Vec<(f64, f64)>,
    /// What the spectrum is of, for a test of several.
    pub note: String,
    /// The multitone's tones, dB against their mean level.
    pub tones: Vec<(f64, f64)>,
    pub products: Vec<Product>,
    /// Curves against frequency: the swept test's difference and third-order products.
    pub curves: Vec<(&'static str, Vec<(f64, f64)>)>,
    pub figures: Vec<Figure>,
}

impl Analysis {
    /// A line for whoever reads it.
    pub fn summary(&self) -> String {
        let text: Vec<String> =
            self.figures.iter().map(|f| format!("{} {:.*}{}", f.name, f.decimals(), f.value, f.unit)).collect();
        if text.is_empty() { "no figures".into() } else { text.join("; ") }
    }

    /// CSV: series, frequency, value.
    pub fn csv(&self) -> String {
        let mut s = String::from("series,frequency_hz,value\n");
        let mut rows = |name: &str, points: &[(f64, f64)]| {
            for (hz, v) in points {
                s += &format!("{name},{hz:.3},{v:.3}\n");
            }
        };
        rows("spectrum_db", &self.spectrum);
        rows("tone_db", &self.tones);
        for (name, c) in &self.curves {
            rows(name, c);
        }
        for p in &self.products {
            s += &format!("product {},{:.3},{:.3}\n", p.name, p.hz, p.db);
        }
        for f in &self.figures {
            s += &format!("figure {} ({}),,{:.4}\n", f.name, f.unit.trim(), f.value);
        }
        s
    }
}

/// A window's spectrum: power of each bin so that the sum over a line's lobe is the
/// line's amplitude squared.
struct Spec {
    step: f64,
    /// Bins 0 to N/2.
    p: Vec<f64>,
}

fn blackman_harris(n: usize) -> Vec<f64> {
    (0..n)
        .map(|i| {
            let x = TAU * i as f64 / n as f64;
            0.35875 - 0.48829 * x.cos() + 0.14128 * (2.0 * x).cos() - 0.01168 * (3.0 * x).cos()
        })
        .collect()
}

fn spec(x: &[f32], rate: f64) -> Spec {
    let n = x.len();
    let mean = x.iter().map(|&v| f64::from(v)).sum::<f64>() / n as f64;
    let w = blackman_harris(n);
    let energy: f64 = w.iter().map(|v| v * v).sum();
    let mut re: Vec<f64> = x.iter().zip(&w).map(|(&v, w)| (f64::from(v) - mean) * w).collect();
    let mut im = vec![0.0; n];
    fft(&mut re, &mut im);
    let p = (0..=n / 2).map(|k| 4.0 * (re[k] * re[k] + im[k] * im[k]) / (n as f64 * energy)).collect();
    Spec { step: rate / n as f64, p }
}

/// Bins either side of a line that are its.
const LOBE: usize = 4;

impl Spec {
    fn last(&self) -> usize {
        self.p.len() - 1
    }

    /// The line near `hz`: its amplitude and where it is. The clock of the sound output
    /// and the scope's differ a little, so it is looked for beside where it ought to be.
    fn line(&self, hz: f64) -> (f64, f64) {
        let c = ((hz / self.step).round().max(0.0) as usize).min(self.last());
        let from = c.saturating_sub(3);
        let to = (c + 3).min(self.last());
        let peak = (from..=to).max_by(|&a, &b| self.p[a].total_cmp(&self.p[b])).unwrap_or(c);
        let sum: f64 = self.p[peak.saturating_sub(LOBE)..=(peak + LOBE).min(self.last())].iter().sum();
        (sum.sqrt(), peak as f64 * self.step)
    }

    fn bins(&self, from: f64, to: f64) -> std::ops::RangeInclusive<usize> {
        let b = ((to / self.step).ceil() as usize).min(self.last());
        let a = ((from / self.step) as usize).min(b);
        a..=b
    }

    /// Strongest bin between `from` and `to` hertz, power.
    fn strongest(&self, from: f64, to: f64) -> f64 {
        self.p[self.bins(from, to)].iter().fold(0.0f64, |m, &v| m.max(v))
    }

    /// Mean power of the bins between `from` and `to` hertz.
    fn mean(&self, from: f64, to: f64) -> f64 {
        let r = self.bins(from, to);
        let count = r.end() - r.start() + 1;
        self.p[r].iter().sum::<f64>() / count as f64
    }

    /// Points log-spaced along the band, each the strongest bin of its cell (a line
    /// reads within a decibel) or, for noise, the mean of it, against `reference` power.
    fn curve(&self, lo: f64, hi: f64, per_octave: f64, lines: bool, reference: f64) -> Vec<(f64, f64)> {
        if hi <= lo * 1.2 {
            return Vec::new();
        }
        let count = ((hi / lo).log2() * per_octave).ceil().max(1.0) as usize + 1;
        let half = 2f64.powf(0.5 / per_octave);
        (0..count)
            .map(|i| {
                let hz = lo * (hi / lo).powf(i as f64 / (count - 1) as f64);
                let (a, b) = ((hz / half).min(hz - self.step), (hz * half).max(hz + self.step));
                let v = if lines { 2.0 * self.strongest(a, b) } else { self.mean(a, b) };
                (hz, (10.0 * (v / reference).max(1e-18).log10()).max(-120.0))
            })
            .collect()
    }
}

fn db(ratio: f64) -> f64 {
    20.0 * ratio.max(1e-12).log10()
}

/// The largest power of two that is at most `n`.
fn power_below(n: usize) -> usize {
    if n < 2 { 1 } else { 1 << (usize::BITS - 1 - n.leading_zeros()) }
}

/// The first sample that is clearly the signal.
fn onset(record: &[f32]) -> Option<usize> {
    let mean = record.iter().map(|&v| f64::from(v)).sum::<f64>() / record.len().max(1) as f64;
    let peak = record.iter().fold(0.0f64, |m, &v| m.max((f64::from(v) - mean).abs()));
    if peak < 1e-9 {
        return None;
    }
    record.iter().position(|&v| (f64::from(v) - mean).abs() > 0.25 * peak)
}

/// The part of a record that is read, a power of two long.
fn usable(x: &[f32]) -> Result<&[f32], String> {
    let n = power_below(x.len());
    if n < 4096 { Err("the record is too short to read".into()) } else { Ok(&x[..n]) }
}

impl Test {
    /// What `record` (taken at `rate` samples a second, with the whole signal in it)
    /// says about what the signal went through.
    pub fn analyze(&self, record: &[f32], rate: f64) -> Result<Analysis, String> {
        self.check()?;
        let start = onset(record).ok_or("the record holds no signal")?;
        let length = (self.duration() * rate) as usize;
        if record.len() < start + length {
            return Err(format!("the record is too short: it must hold the whole signal of {:.1} s", self.duration()));
        }
        let mut a = Analysis {
            kind: self.kind,
            rate,
            delay: start as f64 / rate,
            spectrum: Vec::new(),
            note: String::new(),
            tones: Vec::new(),
            products: Vec::new(),
            curves: Vec::new(),
            figures: Vec::new(),
        };
        // The steady part: leave out the fades and a tenth at each end.
        let trim = ((FADE + 0.1 * self.duration().min(STEP_SECONDS * 4.0)) * rate) as usize;
        let steady = &record[start + trim..start + length - trim.min(length / 3)];
        match self.kind {
            Kind::Smpte | Kind::Din | Kind::Ccif => self.read_pair(&mut a, &spec(usable(steady)?, rate), rate),
            Kind::Swept => self.read_swept(&mut a, record, start, rate)?,
            Kind::Multitone => self.read_multitone(&mut a, &spec(usable(steady)?, rate), rate),
            Kind::Noise => self.read_noise(&mut a, steady, rate)?,
        }
        Ok(a)
    }

    /// SMPTE and DIN: the sidebands of the high tone by the low one; CCIF: the
    /// difference tone and the products beside the pair.
    fn read_pair(&self, a: &mut Analysis, s: &Spec, rate: f64) {
        let (lo, hi, _) = self.kind.pair().unwrap_or_default();
        let nyquist = 0.5 * rate;
        let ((a1, f1), (a2, f2)) = (s.line(lo), s.line(hi));
        let mut found = Vec::new();
        let reference;
        if self.kind == Kind::Ccif {
            reference = a1 + a2;
            let list =
                [("d2 (f2 - f1)", f2 - f1), ("d3 (2 f1 - f2)", 2.0 * f1 - f2), ("d3 (2 f2 - f1)", 2.0 * f2 - f1)];
            for (name, hz) in list {
                if hz > 0.0 && hz < nyquist {
                    found.push((name.to_string(), s.line(hz)));
                }
            }
            let amp = |i: usize| found.get(i).map_or(0.0, |p| p.1.0);
            let d2 = 100.0 * amp(0) / reference;
            let d3 = 100.0 * (amp(1) + amp(2)) / reference;
            a.figures.push(Figure { name: "d2", value: d2, unit: " %" });
            a.figures.push(Figure { name: "d3", value: d3, unit: " %" });
            a.figures.push(Figure { name: "IMD", value: d2.hypot(d3), unit: " %" });
        } else {
            reference = a2;
            for n in 1..=4 {
                for (sign, tag) in [(-1.0, "-"), (1.0, "+")] {
                    let hz = f2 + sign * n as f64 * f1;
                    if hz > 0.0 && hz < nyquist {
                        found.push((format!("f2 {tag} {n} f1"), s.line(hz)));
                    }
                }
            }
            let sum: f64 = found.iter().map(|p| p.1.0 * p.1.0).sum();
            a.figures.push(Figure { name: "IMD", value: 100.0 * sum.sqrt() / reference, unit: " %" });
        }
        for (name, (amp, hz)) in found {
            a.products.push(Product { name, hz, db: db(amp / reference) });
        }
        let lowest = (3.0 * s.step).max(lo / 2.0);
        a.spectrum = s.curve(lowest, (1.5 * hi).min(0.9 * nyquist), 48.0, true, reference * reference);
    }

    /// Each pair of the swept test in its own part of the record.
    fn read_swept(&self, a: &mut Analysis, record: &[f32], start: usize, rate: f64) -> Result<(), String> {
        let seg = (STEP_SECONDS * rate) as usize;
        let (mut d2s, mut d3s) = (Vec::new(), Vec::new());
        let mut worst: Option<(f64, f64, Spec, f64)> = None;
        for (i, fc) in self.centres().into_iter().enumerate() {
            let begin = start + i * seg + (0.2 * seg as f64) as usize;
            let end = (begin + (0.6 * seg as f64) as usize).min(record.len());
            let s = spec(usable(&record[begin.min(end)..end])?, rate);
            let (fa, fb) = (fc - self.spacing / 2.0, fc + self.spacing / 2.0);
            let ((aa, ga), (ab, gb)) = (s.line(fa), s.line(fb));
            let reference = aa + ab;
            let d2 = s.line(gb - ga).0;
            let d3 = s.line(2.0 * ga - gb).0 + s.line(2.0 * gb - ga).0;
            d2s.push((fc, db(d2 / reference)));
            d3s.push((fc, db(d3 / reference)));
            let total = 100.0 * d2.hypot(d3) / reference;
            if worst.as_ref().is_none_or(|w| total > w.0) {
                worst = Some((total, fc, s, ab));
            }
        }
        let (total, centre, s, top) = worst.ok_or("nothing to read")?;
        a.figures.push(Figure { name: "worst IMD", value: total, unit: " %" });
        a.figures.push(Figure { name: "at", value: centre, unit: " Hz" });
        let worst_d3 = d3s.iter().map(|p| p.1).fold(f64::MIN, f64::max);
        a.figures.push(Figure { name: "worst d3", value: worst_d3, unit: " dB" });
        a.note = format!("{centre:.0} Hz");
        // The spectrum of the worst pair, against its tones.
        a.spectrum = s.curve((3.0 * s.step).max(centre / 4.0), (centre * 1.8).min(0.45 * rate), 48.0, true, top * top);
        a.curves = vec![("d2_db", d2s), ("d3_db", d3s)];
        Ok(())
    }

    fn read_multitone(&self, a: &mut Analysis, s: &Spec, rate: f64) {
        let tones = self.tones();
        let lines: Vec<(f64, f64)> = tones.iter().map(|&f| s.line(f)).collect();
        let mean_power = lines.iter().map(|l| l.0 * l.0).sum::<f64>() / lines.len().max(1) as f64;
        let reference = mean_power.sqrt().max(1e-12);
        a.tones = tones.iter().zip(&lines).map(|(&f, l)| (f, db(l.0 / reference))).collect();
        let (lo, hi) = (tones[0] * 0.9, tones[tones.len() - 1] * 1.1);
        // What is between the tones: noise and what they made of each other.
        let guard = (LOBE + 2) as f64 * s.step;
        let (first, last) = (*s.bins(lo, hi).start(), *s.bins(lo, hi).end());
        let mut floor = 0.0;
        let mut strongest = (0.0f64, 0.0f64);
        for k in first..=last {
            let hz = k as f64 * s.step;
            if lines.iter().any(|l| (l.1 - hz).abs() <= guard) {
                continue;
            }
            floor += s.p[k];
            if s.p[k] > strongest.0 {
                strongest = (s.p[k], hz);
            }
        }
        let total: f64 = lines.iter().map(|l| l.0 * l.0).sum();
        let ratio = (floor / total).max(1e-18);
        a.figures.push(Figure { name: "noise and distortion", value: 100.0 * ratio.sqrt(), unit: " %" });
        a.figures.push(Figure { name: "noise and distortion", value: 10.0 * ratio.log10(), unit: " dB" });
        let (top, bottom) = a.tones.iter().fold((f64::MIN, f64::MAX), |(t, b), p| (t.max(p.1), b.min(p.1)));
        a.figures.push(Figure { name: "tones within", value: top - bottom, unit: " dB" });
        a.products.push(Product {
            name: "strongest between the tones".into(),
            hz: strongest.1,
            db: 10.0 * (strongest.0 / (reference * reference)).max(1e-18).log10(),
        });
        a.spectrum =
            s.curve((3.0 * s.step).max(lo / 2.0), (hi * 1.5).min(0.45 * rate), 48.0, true, reference * reference);
        if let Ok(played) = self.samples() {
            let x: Vec<f64> = played.iter().map(|&v| f64::from(v)).collect();
            a.figures.push(Figure { name: "crest in", value: crest_db(&x), unit: " dB" });
        }
    }

    fn read_noise(&self, a: &mut Analysis, steady: &[f32], rate: f64) -> Result<(), String> {
        let n = power_below(steady.len() / 4).min(1 << 15);
        if n < 2048 {
            return Err("the record is too short to read".into());
        }
        // Averaged windows, half overlapping.
        let mut sum: Option<Spec> = None;
        let mut count = 0.0;
        let mut at = 0;
        while at + n <= steady.len() {
            let s = spec(&steady[at..at + n], rate);
            match &mut sum {
                Some(t) => t.p.iter_mut().zip(&s.p).for_each(|(a, b)| *a += b),
                None => sum = Some(s),
            }
            count += 1.0;
            at += n / 2;
        }
        let mut s = sum.ok_or("the record is too short to read")?;
        s.p.iter_mut().for_each(|v| *v /= count);
        let reference = s.mean(self.f1 * 1.2, self.f2 / 1.2);
        a.spectrum = s.curve(self.f1 / 2.0, (self.f2 * 1.5).min(0.45 * rate), 12.0, false, reference);
        let band = a.spectrum.iter().filter(|p| (self.f1 * 1.2..=self.f2 / 1.2).contains(&p.0)).map(|p| p.1);
        let (hi, lo) = band.fold((f64::MIN, f64::MAX), |(h, l), v| (h.max(v), l.min(v)));
        if hi >= lo {
            a.figures.push(Figure { name: "flat within", value: hi - lo, unit: " dB" });
        }
        let out: Vec<f64> = steady.iter().map(|&v| f64::from(v)).collect();
        let played: Vec<f64> = self.samples()?.iter().map(|&v| f64::from(v)).collect();
        a.figures.insert(0, Figure { name: "crest out", value: crest_db(&out), unit: " dB" });
        a.figures.insert(0, Figure { name: "crest in", value: crest_db(&played), unit: " dB" });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    fn through(test: &Test, delay: f64, system: impl Fn(f64) -> f64) -> Vec<f32> {
        let mut out = vec![0.0f32; (delay * RATE) as usize];
        out.extend(test.samples().unwrap().iter().map(|&v| system(f64::from(v)) as f32));
        out.extend(std::iter::repeat_n(0.0, RATE as usize / 2));
        out
    }

    fn figure(a: &Analysis, name: &str) -> f64 {
        a.figures.iter().find(|f| f.name == name).unwrap_or_else(|| panic!("no {name} in {:?}", a.figures)).value
    }

    #[test]
    fn the_pairs_are_the_standards_and_stay_within_full_scale() {
        for (kind, lo, hi, ratio) in
            [(Kind::Smpte, 60.0, 7000.0, 4.0), (Kind::Din, 250.0, 8000.0, 4.0), (Kind::Ccif, 19e3, 20e3, 1.0)]
        {
            let t = Test { kind, ..Test::default() };
            let x = t.samples().unwrap();
            assert!(x.iter().all(|v| v.abs() <= 1.0));
            assert!(x.iter().any(|v| v.abs() > 0.85), "{kind:?} nearly reaches full scale");
            let s = spec(&x[10_000..10_000 + 32_768], RATE);
            let (a, b) = (s.line(lo).0, s.line(hi).0);
            assert!((a / b - ratio).abs() < 0.02 * ratio, "{kind:?}: {a} to {b}");
        }
    }

    #[test]
    fn a_system_without_distortion_reads_about_nothing() {
        let t = Test::default();
        let a = t.analyze(&through(&t, 0.3, |v| 0.5 * v), RATE).unwrap();
        assert!(figure(&a, "IMD") < 0.01, "{}", a.summary());
        assert!((a.delay - 0.3).abs() < 0.01);
    }

    #[test]
    fn smpte_reads_the_sidebands_a_second_and_third_order_curve_makes() {
        let t = Test::default();
        // Worked out: f2 ± f1 each c2 a b, f2 ± 2 f1 each 3/4 c3 a² b.
        let a = t.analyze(&through(&t, 0.3, |x| x + 0.01 * x * x + 0.02 * x * x * x), RATE).unwrap();
        let imd = figure(&a, "IMD");
        assert!((imd - 1.73).abs() < 0.15, "{imd}");
        let first = a.products.iter().find(|p| p.name == "f2 + 1 f1").unwrap();
        assert!((first.db - db(1.6e-3 / 0.204)).abs() < 1.0, "{}", first.db);
        assert!(!a.spectrum.is_empty());
    }

    #[test]
    fn ccif_reads_the_difference_tone_and_the_third_order_products() {
        let t = Test { kind: Kind::Ccif, ..Test::default() };
        // x = 0.5 (s1 + s2): c2 x² gives f2 - f1 at c2 / 4 of an amplitude of 1.
        let a = t.analyze(&through(&t, 0.3, |x| x + 0.02 * x * x), RATE).unwrap();
        assert!((figure(&a, "d2") - 0.5).abs() < 0.08, "{}", a.summary());
        assert!(figure(&a, "d3") < 0.05);
    }

    #[test]
    fn a_cubic_system_shows_in_the_swept_pairs() {
        let t = Test { kind: Kind::Swept, f1: 2000.0, f2: 8000.0, per_octave: 1.0, spacing: 1000.0, ..Test::default() };
        assert_eq!(t.steps(), 3);
        let a = t.analyze(&through(&t, 0.3, |x| x + 0.03 * x * x * x), RATE).unwrap();
        let d3 = &a.curves[1].1;
        assert_eq!(d3.len(), 3);
        // Each tone 0.5: 3/4 c3 · 0.5³ = 2.8e-3 at each product, against a sum of 1.
        assert!(d3.iter().all(|p| p.1 > -55.0 && p.1 < -45.0), "{d3:?}");
        let clean = t.analyze(&through(&t, 0.3, |x| x), RATE).unwrap();
        assert!(clean.curves[1].1.iter().all(|p| p.1 < -80.0), "{:?}", clean.curves[1]);
        assert!(figure(&a, "worst IMD") > figure(&clean, "worst IMD"));
    }

    #[test]
    fn the_multitone_is_on_a_grid_low_in_crest_and_read_tone_by_tone() {
        let t = Test { kind: Kind::Multitone, f1: 100.0, f2: 8000.0, per_octave: 2.0, seconds: 3.0, ..Test::default() };
        let tones = t.tones();
        let df = RATE / noise_period(t.rate) as f64;
        assert!(tones.len() > 10 && tones.iter().all(|f| (f / df - (f / df).round()).abs() < 1e-9));
        let x: Vec<f64> = t.samples().unwrap().iter().map(|&v| f64::from(v)).collect();
        assert!(crest_db(&x[4800..x.len() - 4800]) < 11.5, "{}", crest_db(&x));
        let a = t.analyze(&through(&t, 0.3, |v| v + 0.01 * v * v * v), RATE).unwrap();
        assert!(figure(&a, "tones within") < 1.0, "{}", a.summary());
        let clean = t.analyze(&through(&t, 0.3, |v| v), RATE).unwrap();
        let low = |a: &Analysis| {
            a.figures
                .iter()
                .filter(|f| f.name == "noise and distortion" && f.unit == " dB")
                .map(|f| f.value)
                .sum::<f64>()
        };
        assert!(low(&a) > low(&clean) + 15.0, "{} against {}", low(&a), low(&clean));
    }

    #[test]
    fn noise_is_made_to_the_crest_factor_asked_for_and_stays_in_its_band() {
        for crest in [6.0, 9.0, 12.0] {
            let x = crest_noise(noise_period(48_000), RATE, 20.0, 20e3, crest);
            let got = crest_db(&x);
            assert!((got - crest).abs() < 1.0, "asked {crest}, got {got}");
        }
        let x = crest_noise(1 << 16, RATE, 1000.0, 5000.0, 9.0);
        let f: Vec<f32> = x.iter().map(|&v| v as f32).collect();
        let s = spec(&f, RATE);
        let inside = s.mean(1500.0, 4500.0);
        assert!(s.mean(8000.0, 12_000.0) < inside * 1e-2 && s.mean(100.0, 600.0) < inside * 1e-2);
    }

    #[test]
    fn noise_through_a_clipper_loses_crest_and_a_flat_system_reads_flat() {
        let t = Test { kind: Kind::Noise, crest_db: 12.0, f1: 100.0, f2: 10e3, seconds: 5.0, ..Test::default() };
        let a = t.analyze(&through(&t, 0.3, |v| v.clamp(-0.4, 0.4)), RATE).unwrap();
        assert!(figure(&a, "crest out") < figure(&a, "crest in") - 3.0, "{}", a.summary());
        let flat = t.analyze(&through(&t, 0.3, |v| v), RATE).unwrap();
        assert!(figure(&flat, "flat within") < 4.0, "{}", flat.summary());
    }

    #[test]
    fn numbers_that_do_not_fit_are_refused_or_corrected() {
        let mut t = Test { kind: Kind::Ccif, rate: 32_000, ..Test::default() };
        t.sanitize();
        assert!(t.check().is_err());
        let mut t =
            Test { kind: Kind::Swept, f1: f64::NAN, per_octave: 12.0, f2: 1e9, spacing: 1.0, ..Test::default() };
        t.sanitize();
        assert!(t.steps() <= MOST_STEPS && t.check().is_ok() && t.duration() <= MOST_SECONDS, "{t:?}");
        assert!(t.samples().is_ok());
        let silent = vec![0.0f32; 200_000];
        assert!(Test::default().analyze(&silent, RATE).is_err());
        assert!(Test::default().analyze(&silent[..10], RATE).is_err());
    }
}
