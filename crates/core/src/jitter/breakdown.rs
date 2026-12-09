//! Jitter taken apart: duty-cycle distortion, data-dependent jitter, periodic tones and
//! what is left, which is called random. A part is only claimed when it stands clear of
//! the scatter it was measured in and of what sampling can fake.
//!
//! Each part is measured directly. A dual-Dirac fit to the tails of the histogram is not
//! used: on pure Gaussian noise it reports a deterministic jitter of about one standard
//! deviation, however many edges it is given.

use std::collections::VecDeque;
use std::f64::consts::TAU;

use crate::eye::{self, Running};
use crate::levels;
use crate::measure;
use crate::settings::Slope;

/// What the signal is.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Signal {
    /// A clock or pulse train; `duty` is the part of a period it should be high.
    Clock { duty: f64 },
    /// Serial data: the bit rate when it is known.
    Data { rate: Option<f64> },
}

/// Values of the time error kept for the histograms.
const KEPT: usize = 100_000;
/// Fewest edges in a capture, and fewest for its spectrum.
const FEWEST_EDGES: usize = 8;
const SPECTRUM_EDGES: usize = 16;
/// Captures before anything is claimed.
pub const FEWEST_CAPTURES: u32 = 8;
/// Run lengths told apart: 1, 2, 3 and 4 or more bits. Index 0 is "not known".
const RUNS: usize = 5;
/// Groups of edges: falling and rising, each by run length.
const GROUPS: usize = 2 * RUNS;
/// Edges of a run length before its mean counts.
const FEWEST_OF_RUN: u64 = 30;
/// Steps of the spectrum in one over the record's length.
const FINE: f64 = 4.0;
const MOST_BINS: usize = 2000;
/// Cycles of a tone a record has to hold: slower ones are partly taken for the clock.
const CYCLES: f64 = 3.0;
/// How many standard deviations a spectrum line or a mean has to stand out by.
const SPECTRUM_SIGMAS: f64 = 5.0;
/// However many captures are averaged, a line has to be this many times the floor
/// around it: a broad hump is no tone.
const LEAST_ABOVE: f64 = 2.0;
const MEAN_SIGMAS: f64 = 4.0;
const MOST_TONES: usize = 3;
/// Values before the histogram's shape is compared with the parts found.
pub const SHAPE_VALUES: usize = 1000;
/// With fewer samples than this on the way up or down (between 20 and 80 % of the
/// swing), on average, an edge is placed only to a part of the sample spacing.
const SHARP: f64 = 0.6;
/// The share of the values that may lie elsewhere than the parts found put them.
const SHAPE_MISMATCH: f64 = 0.15;

/// One edge of a capture.
#[derive(Clone, Copy, Debug)]
pub struct Edge {
    pub t: f64,
    pub rising: bool,
    /// Time error against the clock, duty-cycle distortion included.
    pub error: f64,
}

/// A periodic part.
#[derive(Clone, Copy, Debug)]
pub struct Tone {
    pub hz: f64,
    pub peak_to_peak: f64,
    /// At a frequency where sampling fakes a tone of this size: not counted.
    pub from_sampling: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Verdict {
    Collecting,
    /// All of it together is at or near what can be measured.
    Little,
    Periodic(f64),
    Duty,
    Pattern,
    Random,
    Mixed,
    /// The parts found do not give the histogram its shape.
    Unexplained,
    /// No part found, but not all could be looked for: nothing is said about the rest.
    CannotTell,
}

/// What the captures so far say.
#[derive(Clone, Debug)]
pub struct Parts {
    pub verdict: Verdict,
    pub edges: usize,
    /// Peak to peak of the time errors kept.
    pub total: f64,
    /// RMS of what no part accounts for.
    pub rest: f64,
    /// Peak to peak of the parts found together, at most.
    pub deterministic: f64,
    /// Clock signals: how much of a period it is high.
    pub duty: Option<f64>,
    /// Time the high pulses are longer than they should be.
    pub distortion: f64,
    /// Whether `distortion` stands clear of its scatter and of the sample spacing.
    pub distortion_found: bool,
    /// Data: peak to peak of the mean errors by run length, if it stands out.
    pub pattern: Option<f64>,
    /// Data: whether run lengths could be compared at all.
    pub pattern_looked: bool,
    /// The edges are faster than the samples: the RMS error that alone gives, which is
    /// part of `rest`.
    pub placed_to: Option<f64>,
    pub tones: Vec<Tone>,
    /// The slowest and fastest tone that can be seen; `None`: too few edges to look.
    pub tone_range: Option<(f64, f64)>,
}

/// The averaged spectrum of the time errors.
#[derive(Default)]
struct Lines {
    step: f64,
    lowest: f64,
    /// Squared amplitudes, added up.
    power: Vec<f64>,
    captures: u32,
}

#[derive(Default)]
pub struct Breakdown {
    pub captures: u32,
    /// Bit time or clock period, over the captures.
    pub unit: Running,
    high: Running,
    distortion: Running,
    groups: [Running; GROUPS],
    squares: f64,
    freedom: f64,
    /// Samples seen on the way between the levels.
    on_the_way: u64,
    edges_seen: u64,
    lines: Lines,
    /// Time error and group of each edge.
    values: VecDeque<(f32, u8)>,
    last: Vec<Edge>,
    dt: f64,
    data: bool,
}

/// An edge placed on the clock.
struct Placed {
    t: f64,
    rising: bool,
    run: usize,
    /// Against the clock without duty-cycle distortion.
    error: f64,
}

struct Fitted {
    edges: Vec<Placed>,
    unit: f64,
    distortion: f64,
    high: Option<f64>,
    /// Values fitted, which the scatter is short of.
    fitted: usize,
    /// Longest stretch of edges that share one clock phase.
    stretch: f64,
}

impl Breakdown {
    /// Add a capture whose first sample is at `t0`.
    pub fn add(&mut self, d: &[f32], t0: f64, dt: f64, signal: Signal, min_swing: f64) -> Result<(), &'static str> {
        let (low, high) = levels::find(d, min_swing).ok_or(NO_SIGNAL)?;
        if d.len() < 2 || high - low < min_swing || high <= low {
            return Err(NO_SIGNAL);
        }
        let (level, hyst) = ((low + high) / 2.0, (high - low) * 0.2);
        let rising = measure::edges(d, t0, dt, level, hyst, Slope::Rising);
        let falling = measure::edges(d, t0, dt, level, hyst, Slope::Falling);
        if rising.len() + falling.len() < FEWEST_EDGES {
            return Err(FEW_EDGES);
        }
        let fit = match signal {
            Signal::Clock { duty } => clock(&rising, &falling, duty)?,
            Signal::Data { rate } => {
                // Once found, the bit rate holds: a capture of few edges could take
                // two bits for one.
                let rate = rate.or_else(|| (self.unit.count > 0).then(|| 1.0 / self.unit.mean()));
                data(&rising, &falling, rate, dt)?
            }
        };
        let (from, to) = ((low + 0.2 * (high - low)) as f32, (high - 0.2 * (high - low)) as f32);
        self.on_the_way += d.iter().filter(|&&v| v > from && v < to).count() as u64;
        self.edges_seen += (rising.len() + falling.len()) as u64;
        self.dt = dt;
        self.data = matches!(signal, Signal::Data { .. });
        self.captures += 1;
        self.unit.add(fit.unit);
        self.distortion.add(fit.distortion);
        if let Some(h) = fit.high {
            self.high.add(h);
        }
        let group = |e: &Placed| e.rising as usize * RUNS + e.run;
        self.last.clear();
        for e in &fit.edges {
            let g = group(e);
            self.groups[g].add(e.error);
            self.squares += e.error * e.error;
            let error = e.error + if e.rising { -0.5 } else { 0.5 } * fit.distortion;
            self.values.push_back((error as f32, g as u8));
            self.last.push(Edge { t: e.t, rising: e.rising, error });
        }
        while self.values.len() > KEPT {
            self.values.pop_front();
        }
        self.freedom += fit.edges.len().saturating_sub(fit.fitted) as f64;
        if fit.edges.len() >= SPECTRUM_EDGES {
            // What the pattern does is not to show as noise in the spectrum.
            let mut mean = [(0.0, 0u32); GROUPS];
            for e in &fit.edges {
                let m = &mut mean[group(e)];
                *m = (m.0 + e.error, m.1 + 1);
            }
            let errors: Vec<(f64, f64)> = fit
                .edges
                .iter()
                .map(|e| {
                    let (sum, n) = mean[group(e)];
                    (e.t, if self.data && n > 3 { e.error - sum / n as f64 } else { e.error })
                })
                .collect();
            self.lines.add(&errors, fit.stretch);
        }
        Ok(())
    }

    /// The edges of the newest capture.
    pub fn last(&self) -> &[Edge] {
        &self.last
    }

    /// Time errors of the rising or falling edges, or of all.
    pub fn errors(&self, rising: Option<bool>) -> impl Iterator<Item = f64> + Clone + '_ {
        self.values
            .iter()
            .filter(move |(_, g)| rising.is_none_or(|r| (*g as usize >= RUNS) == r))
            .map(|&(v, _)| v as f64)
    }

    /// Data: mean time error and count of the edges after runs of 1, 2, 3 and 4 or more
    /// bits, falling then rising.
    pub fn by_run(&self) -> [[(f64, u64); RUNS - 1]; 2] {
        [0, 1].map(|p| {
            std::array::from_fn(|r| {
                let g = &self.groups[p * RUNS + r + 1];
                (g.mean(), g.count)
            })
        })
    }

    /// Frequency, peak-to-peak size of a tone there, and the size it would need.
    pub fn spectrum(&self) -> Vec<(f64, f64, f64)> {
        let l = &self.lines;
        let floor = l.floor();
        let limit = l.limit();
        l.power
            .iter()
            .zip(&floor)
            .enumerate()
            .map(|(k, (&p, &f))| {
                let mean = p / l.captures.max(1) as f64;
                ((k as f64 + 1.0) * l.step, 2.0 * mean.sqrt(), 2.0 * (f * limit).sqrt())
            })
            .collect()
    }

    fn tones(&self) -> Vec<Tone> {
        let l = &self.lines;
        if l.captures < FEWEST_CAPTURES {
            return Vec::new();
        }
        let floor = l.floor();
        let limit = l.limit();
        let power: Vec<f64> = l.power.iter().map(|p| p / l.captures as f64).collect();
        let mut high: Vec<usize> = (0..power.len())
            .filter(|&k| {
                (k as f64 + 1.0) * l.step >= l.lowest
                    && power[k] > floor[k] * limit
                    && (k == 0 || power[k] >= power[k - 1])
                    && (k + 1 == power.len() || power[k] >= power[k + 1])
            })
            .collect();
        high.sort_by(|&a, &b| power[b].total_cmp(&power[a]));
        let mut taken: Vec<usize> = Vec::new();
        let mut tones = Vec::new();
        for k in high {
            // Not the skirts and side lobes of one already taken.
            let near = taken.iter().any(|&j| j.abs_diff(k) < 2 * FINE as usize);
            let faint = taken.first().is_some_and(|&j| power[k] < 0.005 * power[j]);
            let size = 2.0 * (power[k] - floor[k]).max(0.0).sqrt();
            if near || faint || size < self.dt / 4.0 {
                continue;
            }
            taken.push(k);
            // Between the bins, by a parabola through the three highest.
            let shift = if k > 0 && k + 1 < power.len() {
                let (a, b, c) = (power[k - 1].sqrt(), power[k].sqrt(), power[k + 1].sqrt());
                if a - 2.0 * b + c < 0.0 { (0.5 * (a - c) / (a - 2.0 * b + c)).clamp(-0.5, 0.5) } else { 0.0 }
            } else {
                0.0
            };
            let hz = (k as f64 + 1.0 + shift) * l.step;
            tones.push(Tone { hz, peak_to_peak: size, from_sampling: self.sampling_could_fake(hz, size) });
            if tones.len() == MOST_TONES {
                break;
            }
        }
        tones
    }

    /// Where a crossing falls between two samples decides how well it is placed, and
    /// that place moves round with the signal's period: a tone that is not there. It
    /// cannot be larger than about a sample.
    fn sampling_could_fake(&self, hz: f64, size: f64) -> bool {
        let unit = self.unit.mean();
        if size > 1.5 * self.dt || unit <= 0.0 {
            return false;
        }
        let step = (unit / self.dt).fract();
        let width = 1.5 * FINE * self.lines.step;
        (1..=6).any(|m| {
            let turns = m as f64 * step;
            let beat = (turns - turns.round()).abs() / unit;
            (hz - beat).abs() < width || (hz - (1.0 / unit - beat)).abs() < width
        })
    }

    pub fn parts(&self) -> Option<Parts> {
        if self.captures == 0 {
            return None;
        }
        let enough = self.captures >= FEWEST_CAPTURES;
        let tones = self.tones();
        let counted: Vec<&Tone> = tones.iter().filter(|t| !t.from_sampling).collect();

        let n = self.distortion.count as f64;
        let distortion = self.distortion.mean();
        let distortion_found = enough
            && distortion.abs() > MEAN_SIGMAS * self.distortion.std() / n.sqrt()
            && distortion.abs() > self.dt / 2.0;

        // Run lengths with enough edges, compared within falling and within rising.
        let mut pattern = None;
        let mut pattern_looked = false;
        let mut pattern_variance = 0.0;
        if self.data && enough {
            for side in self.groups.chunks(RUNS) {
                let seen: Vec<&Running> = side[1..].iter().filter(|g| g.count >= FEWEST_OF_RUN).collect();
                if seen.len() < 2 {
                    continue;
                }
                pattern_looked = true;
                let by_mean = |a: &&&Running, b: &&&Running| a.mean().total_cmp(&b.mean());
                let (a, b) = (seen.iter().min_by(by_mean)?, seen.iter().max_by(by_mean)?);
                let spread = b.mean() - a.mean();
                let scatter = (a.std().powi(2) / a.count as f64 + b.std().powi(2) / b.count as f64).sqrt();
                if spread > MEAN_SIGMAS * scatter && spread > self.dt / 10.0 {
                    pattern = Some(pattern.unwrap_or(0.0f64).max(spread));
                }
            }
        }
        let mut squares = self.squares;
        if pattern.is_some() {
            let all: u64 = self.groups.iter().map(|g| g.count).sum();
            let between: f64 =
                self.groups.iter().filter(|g| g.count > 0).map(|g| g.count as f64 * g.mean().powi(2)).sum();
            squares -= between;
            pattern_variance = between / all.max(1) as f64;
        }
        let tone_variance: f64 = counted.iter().map(|t| t.peak_to_peak.powi(2) / 8.0).sum();
        let rest_variance = (squares.max(0.0) / self.freedom.max(1.0) - tone_variance).max(0.0);

        let duty_size = if distortion_found { distortion.abs() } else { 0.0 };
        let deterministic = duty_size + pattern.unwrap_or(0.0) + counted.iter().map(|t| t.peak_to_peak).sum::<f64>();
        let (low, high) = self.errors(None).fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
        let mut parts = Parts {
            verdict: Verdict::Collecting,
            edges: self.values.len(),
            total: (high - low).max(0.0),
            rest: rest_variance.sqrt(),
            deterministic,
            duty: (self.high.count > 0).then(|| self.high.mean() / self.unit.mean()),
            distortion,
            distortion_found,
            pattern,
            pattern_looked,
            // Anywhere between two samples: a sample spacing over the root of 12.
            placed_to: ((self.on_the_way as f64) < SHARP * self.edges_seen as f64).then_some(self.dt / 12f64.sqrt()),
            tones,
            tone_range: (self.lines.captures > 0)
                .then_some((self.lines.lowest, self.lines.power.len() as f64 * self.lines.step)),
        };
        if !enough {
            return Some(parts);
        }
        let periodic =
            parts.tones.iter().filter(|t| !t.from_sampling).map(|t| t.peak_to_peak.powi(2) / 8.0).sum::<f64>();
        let shares = [
            (periodic, Verdict::Periodic(parts.tones.iter().find(|t| !t.from_sampling).map_or(0.0, |t| t.hz))),
            ((duty_size / 2.0).powi(2), Verdict::Duty),
            (pattern_variance, Verdict::Pattern),
            (rest_variance, Verdict::Random),
        ];
        let sum: f64 = shares.iter().map(|s| s.0).sum();
        let largest = shares.into_iter().max_by(|a, b| a.0.total_cmp(&b.0))?;
        let little = if parts.placed_to.is_some() { 0.4 } else { 0.3 };
        parts.verdict = if sum.sqrt() < little * self.dt {
            Verdict::Little
        } else if self.values.len() < SHAPE_VALUES {
            Verdict::Collecting
        } else if !self.explains(&parts) {
            Verdict::Unexplained
        } else if largest.1 == Verdict::Random && (parts.tone_range.is_none() || self.data && !parts.pattern_looked) {
            Verdict::CannotTell
        } else if largest.0 > 0.5 * sum {
            largest.1
        } else {
            Verdict::Mixed
        };
        Some(parts)
    }

    /// Whether the values lie where the parts found would put them.
    fn explains(&self, parts: &Parts) -> bool {
        let values = self.values.len();
        const BINS: usize = 40;
        let Some((low, high, count)) = measure::histogram(self.errors(None), BINS) else { return true };
        let width = (high - low) / BINS as f64;
        if width <= 0.0 {
            return true;
        }
        let model = self.model(parts, low, high, BINS);
        let apart: f64 =
            count.iter().zip(&model).map(|(&n, &m)| (n as f64 / values as f64 - m).abs()).sum::<f64>() / 2.0;
        apart < SHAPE_MISMATCH
    }

    /// The share of the values the parts found would put in each of `bins` from `low`
    /// to `high`: the offsets of the edge groups, each tone at any phase, and a Gaussian
    /// of the rest.
    pub fn model(&self, parts: &Parts, low: f64, high: f64, bins: usize) -> Vec<f64> {
        let width = (high - low) / bins as f64;
        // A rest much narrower than a bin is spread over about one.
        let sigma = parts.rest.max(width / 3.0).max(1e-15);
        let all: u64 = self.groups.iter().map(|g| g.count).sum();
        let mut places: Vec<(f64, f64)> = self
            .groups
            .iter()
            .enumerate()
            .filter(|(_, g)| g.count > 0)
            .map(|(i, g)| {
                let side = if i >= RUNS { -0.5 } else { 0.5 };
                let run = if parts.pattern.is_some() { g.mean() } else { 0.0 };
                (side * parts.distortion + run, g.count as f64 / all as f64)
            })
            .collect();
        for tone in parts.tones.iter().filter(|t| !t.from_sampling) {
            const PHASES: usize = 12;
            places = places
                .iter()
                .flat_map(|&(at, share)| {
                    (0..PHASES).map(move |k| {
                        let swing = (TAU * (k as f64 + 0.5) / PHASES as f64).sin();
                        (at + tone.peak_to_peak / 2.0 * swing, share / PHASES as f64)
                    })
                })
                .collect();
        }
        // Gathered on a fine grid first, so that many places cost little.
        const GRID: usize = 400;
        let (from, to) = (low - 4.0 * sigma, high + 4.0 * sigma);
        let cell = (to - from) / GRID as f64;
        let mut weights = [0.0; GRID];
        for (at, share) in places {
            weights[(((at - from) / cell).max(0.0) as usize).min(GRID - 1)] += share;
        }
        let mut out = vec![0.0; bins];
        for (i, &w) in weights.iter().enumerate().filter(|(_, w)| **w > 0.0) {
            let at = from + (i as f64 + 0.5) * cell;
            let mut below = normal((low - at) / sigma);
            for (k, share) in out.iter_mut().enumerate() {
                let above = normal((low + (k + 1) as f64 * width - at) / sigma);
                *share += w * (above - below);
                below = above;
            }
        }
        out
    }

    /// The time errors of every kept edge, for a file.
    pub fn to_csv(&self) -> String {
        use std::fmt::Write;
        let mut out = String::from("edge,bits_before,time_error_s\n");
        for &(v, g) in &self.values {
            let (side, run) = (if g as usize >= RUNS { "rising" } else { "falling" }, g as usize % RUNS);
            let run = if run == 0 { String::new() } else { run.to_string() };
            let _ = writeln!(out, "{side},{run},{v:.6e}");
        }
        out
    }
}

pub const NO_SIGNAL: &str = "no signal large enough";
pub const FEW_EDGES: &str = "too few edges: show more periods";
pub const UNSTEADY: &str = "the edges keep no steady clock";
pub const COARSE: &str = "under 6 samples a bit: choose a faster timebase";
/// Why a capture was left out, for the translations.
pub const PROBLEMS: [&str; 4] = [NO_SIGNAL, FEW_EDGES, UNSTEADY, COARSE];

/// The standard normal distribution's share below `x` (Abramowitz and Stegun 26.2.17).
fn normal(x: f64) -> f64 {
    let t = 1.0 / (1.0 + 0.231_641_9 * x.abs());
    let poly =
        t * (0.319_381_530 + t * (-0.356_563_782 + t * (1.781_477_937 + t * (-1.821_255_978 + t * 1.330_274_429))));
    let tail = (-x * x / 2.0).exp() / TAU.sqrt() * poly;
    if x < 0.0 { tail } else { 1.0 - tail }
}

/// A clock: one period for all edges, and a phase for the rising and one for the
/// falling edges, so that duty-cycle distortion is not taken for jitter.
fn clock(rising: &[f64], falling: &[f64], duty: f64) -> Result<Fitted, &'static str> {
    if rising.len() < 3 || falling.len() < 3 {
        return Err(FEW_EDGES);
    }
    let mut intervals: Vec<f64> = rising.windows(2).chain(falling.windows(2)).map(|w| w[1] - w[0]).collect();
    intervals.sort_by(f64::total_cmp);
    let usual = intervals[intervals.len() / 2];
    if intervals[0] < 0.6 * usual || intervals[intervals.len() - 1] > 1.4 * usual {
        return Err(UNSTEADY);
    }
    let means = |e: &[f64]| ((e.len() - 1) as f64 / 2.0, e.iter().sum::<f64>() / e.len() as f64);
    let (mut across, mut square) = (0.0, 0.0);
    for side in [rising, falling] {
        let (mk, mt) = means(side);
        for (k, &t) in side.iter().enumerate() {
            across += (k as f64 - mk) * (t - mt);
            square += (k as f64 - mk).powi(2);
        }
    }
    let period = across / square;
    let offset = |e: &[f64]| {
        let (mk, mt) = means(e);
        mt - mk * period
    };
    let (up, down) = (offset(rising), offset(falling));
    let high = (down - up).rem_euclid(period);
    let mut edges = Vec::with_capacity(rising.len() + falling.len());
    for (side, at, is_rising) in [(rising, up, true), (falling, down, false)] {
        edges.extend(side.iter().enumerate().map(|(k, &t)| Placed {
            t,
            rising: is_rising,
            run: 0,
            error: t - (at + k as f64 * period),
        }));
    }
    edges.sort_by(|a, b| a.t.total_cmp(&b.t));
    let stretch = edges[edges.len() - 1].t - edges[0].t;
    Ok(Fitted { edges, unit: period, distortion: high - duty * period, high: Some(high), fitted: 3, stretch })
}

/// Serial data: one bit time, a phase for each stretch of edges and one length by which
/// the high pulses differ from whole bits.
fn data(rising: &[f64], falling: &[f64], rate: Option<f64>, dt: f64) -> Result<Fitted, &'static str> {
    let mut all: Vec<(f64, bool)> =
        rising.iter().map(|&t| (t, true)).chain(falling.iter().map(|&t| (t, false))).collect();
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    let times: Vec<f64> = all.iter().map(|e| e.0).collect();
    let rough = eye::recover(&times, rate)?.unit;
    if rough < eye::FEWEST_SAMPLES * dt {
        return Err(COARSE);
    }
    // (time, rising, bit number, run before) for each stretch of two edges and more.
    let mut stretches: Vec<Vec<(f64, bool, f64, usize)>> = vec![vec![(all[0].0, all[0].1, 0.0, 0)]];
    for w in all.windows(2) {
        let bits = ((w[1].0 - w[0].0) / rough).round();
        let stretch = stretches.last_mut().expect("never empty");
        if bits > 12.0 {
            stretches.push(vec![(w[1].0, w[1].1, 0.0, 0)]);
        } else {
            let at = stretch.last().expect("never empty").2;
            stretch.push((w[1].0, w[1].1, at + bits, (bits.max(1.0) as usize).min(RUNS - 1)));
        }
    }
    stretches.retain(|s| s.len() > 1);
    let side = |rising: bool| if rising { -0.5 } else { 0.5 };
    let means: Vec<[f64; 3]> = stretches
        .iter()
        .map(|s| {
            let sum = s.iter().fold([0.0; 3], |m, e| [m[0] + e.0, m[1] + e.2, m[2] + side(e.1)]);
            sum.map(|v| v / s.len() as f64)
        })
        .collect();
    // Least squares of time = phase + bits * unit + side * distortion.
    let (mut nn, mut nq, mut qq, mut nt, mut qt) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for (s, m) in stretches.iter().zip(&means) {
        for e in s {
            let (t, n, q) = (e.0 - m[0], e.2 - m[1], side(e.1) - m[2]);
            nn += n * n;
            nq += n * q;
            qq += q * q;
            nt += n * t;
            qt += q * t;
        }
    }
    let det = nn * qq - nq * nq;
    let count: usize = stretches.iter().map(Vec::len).sum();
    if det <= 1e-9 || count < FEWEST_EDGES {
        return Err(FEW_EDGES);
    }
    let (unit, distortion) = ((nt * qq - qt * nq) / det, (qt * nn - nt * nq) / det);
    let mut edges = Vec::with_capacity(count);
    let mut longest = 0.0f64;
    for (s, m) in stretches.iter().zip(&means) {
        longest = longest.max(s[s.len() - 1].0 - s[0].0);
        for e in s {
            let fitted = m[0] + (e.2 - m[1]) * unit + (side(e.1) - m[2]) * distortion;
            edges.push(Placed { t: e.0, rising: e.1, run: e.3, error: e.0 - fitted });
        }
    }
    Ok(Fitted { edges, unit, distortion, high: None, fitted: stretches.len() + 2, stretch: longest })
}

impl Lines {
    /// Add the spectrum of one capture's time errors at the times of its edges. The
    /// first capture sets the frequencies.
    fn add(&mut self, errors: &[(f64, f64)], stretch: f64) {
        let (first, last) = (errors[0].0, errors[errors.len() - 1].0);
        let span = last - first;
        if span <= 0.0 || stretch <= 0.0 {
            return;
        }
        if self.power.is_empty() {
            let top = errors.len() as f64 / span / 2.0;
            self.step = (1.0 / (FINE * span)).max(top / MOST_BINS as f64);
            self.lowest = CYCLES / stretch;
            self.power = vec![0.0; (top / self.step) as usize];
        }
        let weights: Vec<f64> = errors.iter().map(|e| 0.5 - 0.5 * (TAU * (e.0 - first) / span).cos()).collect();
        let total: f64 = weights.iter().sum();
        // Each edge's phasor, turned on by one step for each bin.
        let mut turning: Vec<(f64, f64, f64, f64)> = errors
            .iter()
            .zip(&weights)
            .map(|(&(t, v), &w)| {
                let (s, c) = (TAU * self.step * (t - first)).sin_cos();
                (w * v * c, w * v * s, c, s)
            })
            .collect();
        for power in &mut self.power {
            let (mut re, mut im) = (0.0, 0.0);
            for p in &mut turning {
                re += p.0;
                im += p.1;
                (p.0, p.1) = (p.0 * p.2 - p.1 * p.3, p.0 * p.3 + p.1 * p.2);
            }
            *power += 4.0 * (re * re + im * im) / (total * total);
        }
        self.captures += 1;
    }

    /// The mean power around each bin without the lines in it: from the median of its
    /// neighbours, so that noise which is not white does not pass for tones.
    fn floor(&self) -> Vec<f64> {
        const AROUND: usize = 40;
        let m = self.captures.max(1) as f64;
        let median_to_mean = (1.0 - 1.0 / (9.0 * m)).powi(3);
        let mut window = Vec::with_capacity(2 * AROUND + 1);
        (0..self.power.len())
            .map(|k| {
                window.clear();
                window.extend_from_slice(&self.power[k.saturating_sub(AROUND)..(k + AROUND + 1).min(self.power.len())]);
                window.sort_by(f64::total_cmp);
                window[window.len() / 2] / m / median_to_mean
            })
            .collect()
    }

    /// How many times the floor a line has to be (Wilson and Hilferty's quantile of an
    /// average of `captures` powers).
    fn limit(&self) -> f64 {
        let spread = 1.0 / (9.0 * self.captures.max(1) as f64);
        (1.0 - spread + SPECTRUM_SIGMAS * spread.sqrt()).powi(3).max(LEAST_ABOVE)
    }
}

#[cfg(test)]
mod tests;
