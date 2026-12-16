//! Automatic measurements, edge finding and the channel-to-channel delay.

use crate::settings::Chan;
use serde::{Deserialize, Serialize};

use crate::acquisition::Frame;
use crate::settings::{Slope, fmt_si, fmt_steady, fmt_unit};

#[derive(Clone, Copy, Debug, Default)]
pub struct ChanMeas {
    /// The two levels the signal switches between (`levels::find`): for thresholds and
    /// trigger levels, which a spike must not move.
    pub states: (f64, f64),
    pub vmax: f64,
    pub vmin: f64,
    pub vpp: f64,
    pub mean: f64,
    pub rms: f64,
    /// Flat high and low levels of a pulse; the extremes for other shapes.
    pub top: f64,
    pub base: f64,
    /// Only of a signal that repeats steadily (`steady`).
    pub freq: Option<f64>,
    pub period: Option<f64>,
    /// The average time from one rising edge to the next, steady or not. None with
    /// fewer than two of them.
    pub spacing: Option<f64>,
    pub duty: Option<f64>,
    pub pos_width: Option<f64>,
    pub neg_width: Option<f64>,
    pub rise: Option<f64>,
    pub fall: Option<f64>,
    /// Beyond top / base, as a fraction of the amplitude.
    pub overshoot: Option<f64>,
    pub preshoot: Option<f64>,
    /// How far this channel lags CH1, in degrees (-180 .. 180]. Only set for CH2.
    pub phase: Option<f64>,
    /// Highest excursion from zero divided by the RMS value.
    pub crest: Option<f64>,
    /// Real over apparent power (-1 ..= 1) of a voltage and a current channel. Only
    /// set for CH2.
    pub power_factor: Option<f64>,
}

/// One of the readings, as chosen for the table.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Metric {
    Frequency,
    Period,
    Vpp,
    Max,
    Min,
    Mean,
    Rms,
    Top,
    Base,
    Amplitude,
    Duty,
    NegDuty,
    PosWidth,
    NegWidth,
    Rise,
    Fall,
    Overshoot,
    Preshoot,
    Phase,
    Crest,
    PowerFactor,
}

impl Metric {
    pub const ALL: [Metric; 21] = [
        Metric::Frequency,
        Metric::Period,
        Metric::Vpp,
        Metric::Max,
        Metric::Min,
        Metric::Mean,
        Metric::Rms,
        Metric::Top,
        Metric::Base,
        Metric::Amplitude,
        Metric::Duty,
        Metric::NegDuty,
        Metric::PosWidth,
        Metric::NegWidth,
        Metric::Rise,
        Metric::Fall,
        Metric::Overshoot,
        Metric::Preshoot,
        Metric::Phase,
        Metric::Crest,
        Metric::PowerFactor,
    ];

    /// The readings shown until the user picks others.
    pub fn defaults() -> Vec<Metric> {
        use Metric::*;
        vec![Frequency, Period, Vpp, Max, Min, Mean, Rms, Duty, Rise]
    }

    pub fn label(self) -> &'static str {
        match self {
            Metric::Frequency => "Frequency",
            Metric::Period => "Period",
            Metric::Vpp => "Vpp",
            Metric::Max => "Max",
            Metric::Min => "Min",
            Metric::Mean => "Mean",
            Metric::Rms => "RMS",
            Metric::Top => "Top",
            Metric::Base => "Base",
            Metric::Amplitude => "Amplitude",
            Metric::Duty => "+Duty",
            Metric::NegDuty => "−Duty",
            Metric::PosWidth => "+Width",
            Metric::NegWidth => "−Width",
            Metric::Rise => "Rise",
            Metric::Fall => "Fall",
            Metric::Overshoot => "Overshoot",
            Metric::Preshoot => "Preshoot",
            Metric::Phase => "Phase 1→2",
            Metric::Crest => "Crest factor",
            Metric::PowerFactor => "Power factor",
        }
    }

    /// Made from both channels, so only as good as the worse of the two.
    pub fn uses_both_channels(self) -> bool {
        matches!(self, Metric::Phase | Metric::PowerFactor)
    }

    pub fn value(self, m: &ChanMeas) -> Option<f64> {
        match self {
            Metric::Frequency => m.freq,
            Metric::Period => m.period,
            Metric::Vpp => Some(m.vpp),
            Metric::Max => Some(m.vmax),
            Metric::Min => Some(m.vmin),
            Metric::Mean => Some(m.mean),
            Metric::Rms => Some(m.rms),
            Metric::Top => Some(m.top),
            Metric::Base => Some(m.base),
            Metric::Amplitude => Some(m.top - m.base),
            Metric::Duty => m.duty,
            Metric::NegDuty => m.neg_width.zip(m.period).map(|(w, p)| (w / p).clamp(0.0, 1.0)),
            Metric::PosWidth => m.pos_width,
            Metric::NegWidth => m.neg_width,
            Metric::Rise => m.rise,
            Metric::Fall => m.fall,
            Metric::Overshoot => m.overshoot,
            Metric::Preshoot => m.preshoot,
            Metric::Phase => m.phase,
            Metric::Crest => m.crest,
            Metric::PowerFactor => m.power_factor,
        }
    }

    /// `unit` is that of the trace: volts, amps or that of a math trace.
    /// `format_in` with a fixed number of characters (see `fmt_steady`).
    pub fn steady_in(self, v: f64, unit: &str) -> String {
        match self {
            Metric::Frequency => fmt_steady(v, "Hz"),
            Metric::Period | Metric::PosWidth | Metric::NegWidth | Metric::Rise | Metric::Fall => fmt_steady(v, "s"),
            Metric::Duty | Metric::NegDuty | Metric::Overshoot | Metric::Preshoot => format!("{:>6.1} %", v * 100.0),
            Metric::Phase => format!("{v:>6.1}°"),
            Metric::Crest | Metric::PowerFactor => format!("{v:>6.3}"),
            _ => fmt_steady(v, unit),
        }
    }

    pub fn format_in(self, v: f64, unit: &str) -> String {
        match self {
            Metric::Frequency => fmt_si(v, "Hz"),
            Metric::Period | Metric::PosWidth | Metric::NegWidth | Metric::Rise | Metric::Fall => fmt_si(v, "s"),
            Metric::Duty | Metric::NegDuty | Metric::Overshoot | Metric::Preshoot => format!("{:.1} %", v * 100.0),
            Metric::Phase => format!("{v:.1}°"),
            Metric::Crest | Metric::PowerFactor => format!("{v:.3}"),
            _ => fmt_unit(v, unit),
        }
    }
}

/// Finds crossings in samples that come in parts.
#[derive(Default, Clone, Copy)]
pub struct Crossings {
    last: Option<f32>,
    armed: bool,
}

impl Crossings {
    /// Take the next sample. Where it crosses `level` going `slope`, how far from the
    /// sample before it to this one the crossing lies, 0 to 1.
    pub fn push(&mut self, b: f32, level: f32, hyst: f32, slope: Slope) -> Option<f64> {
        let a = self.last.replace(b)?;
        let (beyond, crosses) = match slope {
            Slope::Rising => (a < level - hyst, a < level && b >= level),
            Slope::Falling => (a > level + hyst, a > level && b <= level),
        };
        self.armed |= beyond;
        (self.armed && crosses).then(|| {
            self.armed = false;
            ((level - a) / (b - a)).clamp(0.0, 1.0) as f64
        })
    }
}

/// Times (relative to the trigger) of crossings of `level` with hysteresis.
pub fn edges(d: &[f32], t0: f64, dt: f64, level: f64, hyst: f64, slope: Slope) -> Vec<f64> {
    crossings(d, t0, dt, level, hyst, slope).collect()
}

/// `edges` one at a time, for those that need only the first few.
fn crossings(d: &[f32], t0: f64, dt: f64, level: f64, hyst: f64, slope: Slope) -> impl Iterator<Item = f64> {
    let (level, hyst) = (level as f32, hyst as f32);
    let mut found = Crossings::default();
    let places = d.iter().enumerate();
    places.filter_map(move |(i, &v)| found.push(v, level, hyst, slope).map(|f| t0 + (i as f64 - 1.0 + f) * dt))
}

/// Peak detect's samples come in pairs, a lowest and a highest reading in either order.
/// A pair at an edge can hold the new level and then a reading taken on the way
/// there, just over the middle again: that is not two more edges. A sample that goes
/// straight back over `level` after a crossing is taken as the pair's other reading
/// and held at the new side; a pulse shorter than a pair stays, one sample wider.
pub fn pairs_settled(d: &[f32], level: f64) -> Vec<f32> {
    let level = level as f32;
    let mut out = d.to_vec();
    for i in 1..out.len().saturating_sub(1) {
        let (a, b, c) = (out[i - 1], out[i], out[i + 1]);
        if (a >= level) != (b >= level) && (c >= level) == (a >= level) {
            out[i + 1] = b;
        }
    }
    out
}

/// Voltage readings always; timing readings only when the swing reaches `min_swing`.
pub fn measure(d: &[f32], t0: f64, dt: f64, min_swing: f64) -> Option<ChanMeas> {
    measure_pairs(d, t0, dt, min_swing, false)
}

/// As `measure`; with `pairs`, the samples are peak detect's pairs (`pairs_settled`):
/// levels from the samples as they are, times from the pairs settled.
pub fn measure_pairs(d: &[f32], t0: f64, dt: f64, min_swing: f64, pairs: bool) -> Option<ChanMeas> {
    if d.len() < 2 {
        return None;
    }
    let mut m = ChanMeas { vmax: f64::MIN, vmin: f64::MAX, ..Default::default() };
    let mut sum = 0.0;
    let mut sq = 0.0;
    for &x in d {
        let x = x as f64;
        m.vmax = m.vmax.max(x);
        m.vmin = m.vmin.min(x);
        sum += x;
        sq += x * x;
    }
    let n = d.len() as f64;
    m.vpp = m.vmax - m.vmin;
    m.mean = sum / n;
    m.rms = (sq / n).sqrt();
    let peak = m.vmax.abs().max(m.vmin.abs());
    // Of noise around zero it would say nothing.
    m.crest = (m.rms > 0.0 && peak >= min_swing).then(|| peak / m.rms);
    (m.base, m.top) = crate::levels::common(d, m.vmin, m.vmax);
    let done = ((m.vmin, m.vmax), (m.base, m.top));
    m.states = crate::levels::find_after(d, min_swing, Some(done)).unwrap_or((m.vmin, m.vmax));
    if m.vpp >= min_swing.max(1e-9) {
        let mid = (m.vmax + m.vmin) / 2.0;
        let hyst = m.vpp * 0.1;
        let settled;
        let d = if pairs {
            settled = pairs_settled(d, mid);
            &settled[..]
        } else {
            d
        };
        let up = edges(d, t0, dt, mid, hyst, Slope::Rising);
        let down = edges(d, t0, dt, mid, hyst, Slope::Falling);
        if up.len() >= 2 {
            let p = (up[up.len() - 1] - up[0]) / (up.len() - 1) as f64;
            if p > 0.0 {
                m.spacing = Some(p);
                m.period = steady(&up, dt).then_some(p);
                m.freq = m.period.map(|p| 1.0 / p);
            }
        }
        m.pos_width = mean_width(&up, &down);
        m.neg_width = mean_width(&down, &up);
        m.duty = m.pos_width.zip(m.period).map(|(w, p)| (w / p).clamp(0.0, 1.0));
        let amp = m.top - m.base;
        if amp >= min_swing.max(1e-9) {
            let lo = m.base + 0.1 * amp;
            let hi = m.base + 0.9 * amp;
            // 10 % .. 90 % of the first complete edge in each direction.
            let limit = m.spacing.map(|p| p / 2.0);
            m.rise = transition(d, t0, dt, [lo, hi], hyst * 0.5, Slope::Rising, limit);
            m.fall = transition(d, t0, dt, [hi, lo], hyst * 0.5, Slope::Falling, limit);
            m.overshoot = Some(((m.vmax - m.top) / amp).max(0.0));
            m.preshoot = Some(((m.base - m.vmin) / amp).max(0.0));
        }
    }
    Some(m)
}

/// How far the longest gap between edges may exceed the shortest, besides a sample.
const UNSTEADY: f64 = 1.3;

/// Whether the gaps between edges agree well enough for their average to be a period:
/// noise, mixed tones, bursts and serial data have none. One gap, from two edges, has
/// nothing to disagree with.
fn steady(edges: &[f64], dt: f64) -> bool {
    let gaps = edges.windows(2).map(|w| w[1] - w[0]);
    let (low, high) = gaps.fold((f64::INFINITY, 0.0f64), |(low, high), g| (low.min(g), high.max(g)));
    high <= low * UNSTEADY + dt
}

/// Time from crossing `levels[0]` to the following crossing of `levels[1]`.
fn transition(
    d: &[f32],
    t0: f64,
    dt: f64,
    levels: [f64; 2],
    hyst: f64,
    slope: Slope,
    limit: Option<f64>,
) -> Option<f64> {
    let a = crossings(d, t0, dt, levels[0], hyst, slope).next()?;
    let b = crossings(d, t0, dt, levels[1], hyst, slope).find(|&t| t >= a)?;
    limit.is_none_or(|l| b - a < l).then_some(b - a)
}

/// Average time from each edge in `from` to the next one in `to`. Both in the order
/// of time, so the two are walked together.
fn mean_width(from: &[f64], to: &[f64]) -> Option<f64> {
    let (mut sum, mut n, mut later) = (0.0, 0u32, 0);
    for &a in from {
        while to.get(later).is_some_and(|&b| b <= a) {
            later += 1;
        }
        let Some(&b) = to.get(later) else { break };
        sum += b - a;
        n += 1;
    }
    (n > 0).then(|| sum / n as f64)
}

/// The edge of `edges` nearest to `t`, the earlier of two as near. `next` is where the
/// last call, for an earlier `t`, got to.
fn nearest(edges: &[f64], next: &mut usize, t: f64) -> Option<f64> {
    while edges.get(*next).is_some_and(|&e| e < t) {
        *next += 1;
    }
    let before = next.checked_sub(1).map(|i| edges[i]);
    match (before, edges.get(*next).copied()) {
        (Some(a), Some(b)) => Some(if (t - b).abs() < (t - a).abs() { b } else { a }),
        (a, b) => a.or(b),
    }
}

/// Phase of `b` relative to `a` in degrees, positive when `b` lags, using the rising
/// edges at the middle level. `period` is that of `a`.
pub fn phase(a: &[f32], b: &[f32], t0: f64, dt: f64, ma: &ChanMeas, mb: &ChanMeas) -> Option<f64> {
    let period = ma.period?;
    // Different frequencies have no fixed phase.
    if (mb.period? / period - 1.0).abs() > 0.02 {
        return None;
    }
    let rising = |d: &[f32], m: &ChanMeas| edges(d, t0, dt, (m.vmax + m.vmin) / 2.0, m.vpp * 0.1, Slope::Rising);
    let (ea, eb) = (rising(a, ma), rising(b, mb));
    // Average on the circle, so that values around ±180° don't cancel.
    let (mut x, mut y) = (0.0, 0.0);
    let mut next = 0;
    for &t in &eb {
        let nearest = nearest(&ea, &mut next, t)?;
        let angle = (t - nearest) / period * std::f64::consts::TAU;
        x += angle.cos();
        y += angle.sin();
    }
    (!eb.is_empty()).then(|| f64::atan2(y, x).to_degrees())
}

/// Power factor of a voltage and a current sampled together: mean power over the
/// product of the RMS values, across the whole periods of the voltage. `m` are the
/// readings of the voltage; a current whose RMS is below `min_current` is noise.
pub fn power_factor(v: &[f32], i: &[f32], m: &ChanMeas, min_current: f64) -> Option<f64> {
    m.period?;
    let len = v.len().min(i.len());
    // In samples. A partial period would shift the result.
    let up = edges(&v[..len], 0.0, 1.0, (m.vmax + m.vmin) / 2.0, m.vpp * 0.1, Slope::Rising);
    if up.len() < 2 {
        return None;
    }
    let r = up[0].round() as usize..(up[up.len() - 1].round() as usize).min(len);
    let (mut p, mut vv, mut ii) = (0.0, 0.0, 0.0);
    for (&v, &i) in v[r.clone()].iter().zip(&i[r.clone()]) {
        let (v, i) = (v as f64, i as f64);
        p += v * i;
        vv += v * v;
        ii += i * i;
    }
    let irms = (ii / r.len().max(1) as f64).sqrt();
    (vv > 0.0 && irms > 0.0 && irms >= min_current).then(|| (p / (vv * ii).sqrt()).clamp(-1.0, 1.0))
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct DelaySettings {
    pub from_ch: Chan,
    pub from_slope: Slope,
    pub to_ch: Chan,
    pub to_slope: Slope,
}

impl Default for DelaySettings {
    fn default() -> Self {
        DelaySettings { from_ch: Chan::CH1, from_slope: Slope::Rising, to_ch: Chan::CH2, to_slope: Slope::Rising }
    }
}

/// Result of one delay measurement: the two edge times relative to the trigger.
#[derive(Clone, Copy, Debug)]
pub struct DelayHit {
    pub t_from: f64,
    pub t_to: f64,
}

impl DelayHit {
    pub fn delay(&self) -> f64 {
        self.t_to - self.t_from
    }
}

/// Time from an edge on one channel to the next edge on the other (50 % levels).
/// The reference edge is the one closest to the trigger point. `meas` are the readings
/// of the two channels between the same two times (`measure` or `measure_pairs`: only
/// the levels are used, which both take from the samples as they are).
pub fn delay(
    frame: &Frame,
    ds: &DelaySettings,
    t_left: f64,
    t_right: f64,
    min_swing: [f64; 2],
    meas: &[Option<ChanMeas>],
) -> Option<DelayHit> {
    let get = |c: usize| -> Option<(&[f32], f64)> {
        let d = frame.ch[c].as_ref()?;
        let r = frame.range(t_left, t_right, d.len());
        let t0 = frame.t0 + r.start as f64 * frame.dt;
        Some((&d[r], t0))
    };
    let (a, ta0) = get(ds.from_ch.index())?;
    let (b, tb0) = get(ds.to_ch.index())?;
    let (ma, mb) = (meas[ds.from_ch.index()]?, meas[ds.to_ch.index()]?);
    if ma.vpp < min_swing[ds.from_ch.index()] || mb.vpp < min_swing[ds.to_ch.index()] {
        return None;
    }
    let ea = edges(a, ta0, frame.dt, (ma.vmax + ma.vmin) / 2.0, ma.vpp * 0.1, ds.from_slope);
    let eb = edges(b, tb0, frame.dt, (mb.vmax + mb.vmin) / 2.0, mb.vpp * 0.1, ds.to_slope);
    let t_from = *ea.iter().min_by(|x, y| x.abs().total_cmp(&y.abs()))?;
    // Next edge strictly after the reference (skip the very same edge when both are one channel).
    let min_gap = frame.dt * 0.5;
    let t_to = *eb.iter().find(|&&t| t > t_from + min_gap)?;
    Some(DelayHit { t_from, t_to })
}

/// Number of recent values kept for the trend line and the histogram.
pub const HISTORY: usize = 10_000;

/// Count values into `bins` equal steps between the lowest and highest. Returns the
/// two ends and the counts.
pub fn histogram(values: impl Iterator<Item = f64> + Clone, bins: usize) -> Option<(f64, f64, Vec<u32>)> {
    let (lo, hi) = values.clone().fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
    if lo > hi || bins == 0 {
        return None;
    }
    let mut count = vec![0; bins];
    let span = hi - lo;
    for v in values {
        let i = if span > 0.0 { ((v - lo) / span * bins as f64) as usize } else { bins / 2 };
        count[i.min(bins - 1)] += 1;
    }
    Some((lo, hi, count))
}

/// Running statistics over many captures.
#[derive(Clone, Debug, Default)]
pub struct Stats {
    pub n: u64,
    pub sum: f64,
    pub sq: f64,
    pub min: f64,
    pub max: f64,
    pub last: f64,
    pub history: std::collections::VecDeque<f64>,
    /// When each value in `history` was captured, in seconds since 1970.
    pub times: std::collections::VecDeque<f64>,
}

impl Stats {
    pub fn add(&mut self, v: f64, time: f64) {
        if self.n == 0 {
            self.min = v;
            self.max = v;
        }
        self.n += 1;
        self.sum += v;
        self.sq += v * v;
        self.min = self.min.min(v);
        self.max = self.max.max(v);
        self.last = v;
        self.history.push_back(v);
        self.times.push_back(time);
        while self.history.len() > HISTORY {
            self.history.pop_front();
            self.times.pop_front();
        }
    }
    pub fn mean(&self) -> f64 {
        self.sum / self.n.max(1) as f64
    }
    pub fn std(&self) -> f64 {
        if self.n < 2 {
            return 0.0;
        }
        let m = self.mean();
        ((self.sq / self.n as f64 - m * m).max(0.0)).sqrt()
    }
}

/// What the XY view says about two channels: how far CH2 is behind CH1.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum XyPhase {
    /// The frequency, and the degrees by which CH2 lags; negative where it leads.
    Lag(f64, f64),
    /// The strongest frequencies of the channels differ.
    Frequencies(f64, f64),
}

/// The phase between the strongest frequencies of two channels. `None` where a
/// channel holds no signal or too few periods of one.
pub fn xy_phase(a: &[f32], b: &[f32], dt: f64, min_swing: [f64; 2]) -> Option<XyPhase> {
    let swings = [a, b].map(|d| {
        let (lo, hi) = d.iter().fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
        (hi - lo) as f64
    });
    if swings[0] < min_swing[0] || swings[1] < min_swing[1] {
        return None;
    }
    let first = crate::bode::tone(a, b, dt, None)?;
    let second = crate::bode::tone(b, a, dt, None)?;
    if (first.hz - second.hz).abs() > 0.02 * first.hz {
        return Some(XyPhase::Frequencies(first.hz, second.hz));
    }
    Some(XyPhase::Lag(first.hz, -first.phase_deg))
}

#[cfg(test)]
mod tests {
    /// A 30 % square of 500 samples a period as peak detect gives it (as seen on the
    /// scope): the pair at each edge holds the new level, then a reading taken on the
    /// way, just over the middle again.
    fn peak_square() -> Vec<f32> {
        let level = |i: usize| if (i + 60) % 500 < 150 { 3.3 } else { 0.0 };
        let mut d: Vec<f32> = (0..5000).map(level).collect();
        for i in (2..4998).step_by(2) {
            if level(i) != level(i - 1) {
                d[i + 1] = if level(i) > 1.0 { 1.6 } else { 1.7 };
            }
        }
        d
    }

    #[test]
    fn peak_pairs_at_an_edge_are_not_two_more_edges() {
        let d = peak_square();
        let wrong = super::measure(&d, 0.0, 1.0, 0.1).unwrap();
        assert!((wrong.spacing.unwrap() - 500.0).abs() > 50.0, "the test signal shows the fault");
        let m = super::measure_pairs(&d, 0.0, 1.0, 0.1, true).unwrap();
        assert!((m.period.unwrap() - 500.0).abs() < 0.5, "{:?}", m.period);
        assert!((m.duty.unwrap() - 0.3).abs() < 0.005, "{:?}", m.duty);
        // Levels are the samples' own.
        assert_eq!((m.vmax, m.vmin), (wrong.vmax, wrong.vmin));
        // A pulse of one sample stays, one sample wider.
        let mut pulse = vec![0.0f32; 100];
        pulse[50] = 3.3;
        let settled = super::pairs_settled(&pulse, 1.65);
        assert_eq!(settled.iter().filter(|&&v| v > 1.65).count(), 2);
    }

    #[test]
    fn the_phase_of_the_xy_figure() {
        use super::{XyPhase, xy_phase};
        let wave = |hz: f64, lag: f64| -> Vec<f32> {
            (0..5000).map(|i| (std::f64::consts::TAU * hz * i as f64 * 1e-6 - lag.to_radians()).sin() as f32).collect()
        };
        for lag in [0.0, 36.0, 90.0, -135.0] {
            let Some(XyPhase::Lag(hz, got)) = xy_phase(&wave(2000.0, 0.0), &wave(2000.0, lag), 1e-6, [0.1; 2]) else {
                panic!("no phase at {lag}");
            };
            assert!((hz - 2000.0).abs() < 1.0 && (got - lag).abs() < 0.5, "{hz} {got}");
        }
        let two = xy_phase(&wave(2000.0, 0.0), &wave(3000.0, 0.0), 1e-6, [0.1; 2]);
        assert!(matches!(two, Some(XyPhase::Frequencies(..))), "{two:?}");
        assert!(xy_phase(&wave(2000.0, 0.0), &vec![0.0; 5000], 1e-6, [0.1; 2]).is_none());
    }

    use super::*;
    use crate::settings::Settings;
    use crate::testutil::{DT, frame, square};

    #[test]
    fn square_wave_readings() {
        let m = measure(&square(5000, 1000, 100, 0.0, 3.0), 0.0, DT, 0.1).unwrap();
        assert_eq!((m.vmin, m.vmax, m.vpp), (0.0, 3.0, 3.0));
        assert!((m.mean - 1.5).abs() < 1e-6);
        assert!((m.rms - (4.5f64).sqrt()).abs() < 1e-6);
        assert!((m.freq.unwrap() - 1000.0).abs() < 1e-6);
        assert!((m.duty.unwrap() - 0.5).abs() < 1e-6);
    }

    #[test]
    fn negative_duty_cycle() {
        // High for 300 of every 1000 samples.
        let d: Vec<f32> = (0..5000).map(|i| if i % 1000 < 300 { 1.0 } else { 0.0 }).collect();
        let m = measure(&d, 0.0, DT, 0.1).unwrap();
        assert!((Metric::Duty.value(&m).unwrap() - 0.3).abs() < 1e-6);
        assert!((Metric::NegDuty.value(&m).unwrap() - 0.7).abs() < 1e-6);
        // The statistics are indexed by position in the list.
        assert!(Metric::ALL.iter().enumerate().all(|(i, &m)| m as usize == i));
    }

    #[test]
    fn rise_time_of_a_ramp() {
        // 0 to 1 V in 100 samples: 10 % to 90 % takes 80 samples.
        let d: Vec<f32> = (0..400).map(|i| ((i as f32 - 100.0) / 100.0).clamp(0.0, 1.0)).collect();
        let m = measure(&d, 0.0, DT, 0.1).unwrap();
        assert!((m.rise.unwrap() - 80.0 * DT).abs() < DT * 0.01);
        assert!(m.freq.is_none());
    }

    #[test]
    fn no_period_where_the_gaps_between_edges_disagree() {
        // Pulses of 10 samples starting at these places.
        let pulses = |starts: &[usize]| {
            let mut d = vec![0.0f32; 1000];
            for &at in starts {
                d[at..at + 10].fill(1.0);
            }
            measure(&d, 0.0, 1.0, 0.1).unwrap()
        };
        let steady = pulses(&[100, 200, 301, 400]);
        assert!((steady.period.unwrap() - 100.0).abs() < 1.0 && steady.duty.is_some(), "{steady:?}");
        // A glitch, a missing pulse and a burst: the average is still known.
        for starts in [&[100, 200, 230, 300, 400][..], &[100, 200, 400, 500], &[100, 130, 160, 700, 730]] {
            let m = pulses(starts);
            assert!(m.period.is_none() && m.freq.is_none() && m.duty.is_none(), "{starts:?}: {m:?}");
            assert!(m.spacing.is_some() && m.pos_width.is_some(), "{starts:?}: {m:?}");
        }
        // Two edges are one gap.
        assert!((pulses(&[100, 600]).period.unwrap() - 500.0).abs() < 1e-6);
        assert!(pulses(&[100]).spacing.is_none());
        // Few samples a period: a sample more or less is not unsteadiness.
        let fast: Vec<f32> = (0..1000).map(|i| (i as f32 / 3.3 * std::f32::consts::TAU).sin()).collect();
        assert!(measure(&fast, 0.0, 1.0, 0.1).unwrap().period.is_some());
    }

    #[test]
    fn too_short_or_flat() {
        assert!(measure(&[1.0], 0.0, DT, 0.1).is_none());
        let m = measure(&[1.0; 10], 0.0, DT, 0.1).unwrap();
        assert!(m.freq.is_none() && m.rise.is_none());
    }

    #[test]
    fn edges_ignore_wiggle_inside_the_hysteresis() {
        let d = [0.0, 0.6, 0.45, 0.55, 1.0, 0.0, 1.0];
        let up = edges(&d, 0.0, 1.0, 0.5, 0.2, Slope::Rising);
        assert_eq!(up.len(), 2);
        assert_eq!(edges(&d, 0.0, 1.0, 0.5, 0.2, Slope::Falling).len(), 1);
    }

    #[test]
    fn delay_between_channels_and_within_one() {
        let f = frame(
            Settings::default(),
            [Some(square(5000, 1000, 100, 0.0, 3.0)), Some(square(5000, 1000, 330, 0.0, 2.0))],
        );
        let ds = DelaySettings::default();
        let meas = [0, 1].map(|c| measure(f.ch[c].as_ref().unwrap(), 0.0, DT, 0.1));
        let delay = |ds| super::delay(&f, ds, 0.0, 1.0, [0.1; 2], &meas);
        let h = delay(&ds).unwrap();
        assert!((h.delay() - 230.0 * DT).abs() < 1e-12);
        // Rising to the next rising edge of the same channel is the period.
        let same = DelaySettings { to_ch: Chan::CH1, ..ds };
        assert!((delay(&same).unwrap().delay() - 1000.0 * DT).abs() < 1e-12);
        // Rising to falling is the high time.
        let width = DelaySettings { to_ch: Chan::CH1, to_slope: Slope::Falling, ..ds };
        assert!((delay(&width).unwrap().delay() - 500.0 * DT).abs() < 1e-12);
    }

    #[test]
    fn pulse_levels_widths_and_overshoot() {
        let mut d = square(5000, 1000, 100, 0.0, 2.0);
        // A spike after one rising edge and a dip before another.
        d[1100] = 2.4;
        d[2099] = -0.2;
        let m = measure(&d, 0.0, DT, 0.1).unwrap();
        assert!((m.top - 2.0).abs() < 1e-3 && m.base.abs() < 1e-3);
        assert!((m.overshoot.unwrap() - 0.2).abs() < 0.01);
        assert!((m.preshoot.unwrap() - 0.1).abs() < 0.01);
        assert!((m.pos_width.unwrap() - 500.0 * DT).abs() < DT);
        assert!((m.neg_width.unwrap() - 500.0 * DT).abs() < DT);
        assert!(m.fall.unwrap() < DT);
    }

    #[test]
    fn a_sine_has_no_overshoot() {
        let d: Vec<f32> = (0..5000).map(|i| (i as f32 * std::f32::consts::TAU / 1000.0).sin()).collect();
        let m = measure(&d, 0.0, DT, 0.1).unwrap();
        assert!(m.overshoot.unwrap() < 0.05, "{m:?}");
        assert!((m.rise.unwrap() / m.period.unwrap() - 0.295).abs() < 0.03, "{m:?}");
    }

    #[test]
    fn crest_factor_of_known_shapes() {
        let crest = |d: &[f32]| measure(d, 0.0, DT, 0.1).unwrap().crest.unwrap();
        let sine: Vec<f32> = (0..5000).map(|i| (std::f64::consts::TAU * i as f64 / 500.0).sin() as f32).collect();
        assert!((crest(&sine) - std::f64::consts::SQRT_2).abs() < 1e-3);
        assert!((crest(&square(5000, 500, 0, -2.0, 2.0)) - 1.0).abs() < 1e-6);
        // The negative peak counts too.
        assert!((crest(&square(5000, 500, 0, -3.0, 0.0)) - std::f64::consts::SQRT_2).abs() < 1e-3);
        assert!(measure(&[0.001; 100], 0.0, DT, 0.1).unwrap().crest.is_none());
    }

    #[test]
    fn power_factor_is_the_cosine_of_the_phase_for_sines() {
        // 5.3 periods: the partial one must not count.
        let wave = |shift: f64, a: f64| -> Vec<f32> {
            (0..5300).map(|i| (a * (std::f64::consts::TAU * i as f64 / 1000.0 - shift).sin()) as f32).collect()
        };
        let v = wave(0.0, 3.0);
        let m = measure(&v, 0.0, DT, 0.1).unwrap();
        for degrees in [0.0f64, 30.0, 60.0, 90.0, 180.0] {
            let pf = power_factor(&v, &wave(degrees.to_radians(), 0.2), &m, 0.01).unwrap();
            assert!((pf - degrees.to_radians().cos()).abs() < 2e-3, "{degrees}: {pf}");
        }
        assert!(power_factor(&v, &wave(0.0, 0.001), &m, 0.01).is_none());
        let flat = measure(&[1.0; 5300], 0.0, DT, 0.1).unwrap();
        assert!(power_factor(&[1.0; 5300], &v, &flat, 0.01).is_none());
    }

    #[test]
    fn phase_between_channels() {
        let a = square(5000, 1000, 0, 0.0, 1.0);
        for (delay, want) in [(250, 90.0), (750, -90.0), (0, 0.0)] {
            let b = square(5000, 1000, delay, 0.0, 1.0);
            let (ma, mb) = (measure(&a, 0.0, DT, 0.1).unwrap(), measure(&b, 0.0, DT, 0.1).unwrap());
            let p = phase(&a, &b, 0.0, DT, &ma, &mb).unwrap();
            assert!((p - want).abs() < 0.01, "{delay}: {p}");
        }
        let other = square(5000, 700, 0, 0.0, 1.0);
        let (ma, mb) = (measure(&a, 0.0, DT, 0.1).unwrap(), measure(&other, 0.0, DT, 0.1).unwrap());
        assert!(phase(&a, &other, 0.0, DT, &ma, &mb).is_none());
    }

    /// Walking two lists of edges together gives what searching a list from its
    /// start for every edge gave.
    #[test]
    fn edges_are_matched_as_by_a_search_from_the_start() {
        let mut seed = 7u32;
        // Rising times on a coarse grid: equal times and equal distances happen.
        let mut times = |n: usize| {
            let mut t = 0.0;
            (0..n)
                .map(|_| {
                    seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    t += (1 + (seed >> 29)) as f64 * 0.5;
                    t
                })
                .collect::<Vec<f64>>()
        };
        for (a, b) in [(0, 5), (5, 0), (1, 40), (40, 1), (300, 300), (500, 70), (70, 500)] {
            let (from, to) = (times(a), times(b));
            let widths: Vec<f64> = from.iter().filter_map(|&a| to.iter().find(|&&b| b > a).map(|&b| b - a)).collect();
            let mean = (!widths.is_empty()).then(|| widths.iter().sum::<f64>() / widths.len() as f64);
            assert_eq!(mean_width(&from, &to), mean, "{a} {b}");
            let mut next = 0;
            for &t in &to {
                let searched = from.iter().min_by(|p, q| (t - **p).abs().total_cmp(&(t - **q).abs()));
                assert_eq!(nearest(&from, &mut next, t), searched.copied(), "{a} {b} at {t}");
            }
        }
    }

    #[test]
    fn histogram_counts_every_value() {
        let v = [1.0, 1.1, 1.9, 2.0, 3.0];
        assert_eq!(histogram(v.into_iter(), 4), Some((1.0, 3.0, vec![2, 1, 1, 1])));
        assert_eq!(histogram([5.0, 5.0].into_iter(), 3), Some((5.0, 5.0, vec![0, 2, 0])));
        assert_eq!(histogram([].into_iter(), 3), None);
    }

    #[test]
    fn statistics() {
        let mut s = Stats::default();
        for v in [1.0, 2.0, 3.0] {
            s.add(v, 0.0);
        }
        assert_eq!((s.n, s.min, s.max, s.mean()), (3, 1.0, 3.0, 2.0));
        assert!((s.std() - (2.0f64 / 3.0).sqrt()).abs() < 1e-12);
    }
}
