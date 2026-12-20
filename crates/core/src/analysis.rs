//! Everything derived from one capture: measurements, overload, delay and the math
//! trace. Pure functions, so they can be re-run while stopped and tested.

use crate::acquisition::Frame;
use crate::formula::{self, Formula};
use crate::mask::Envelope;
use crate::measure::{self, ChanMeas, DelayHit, DelaySettings};
use crate::settings::MAX_CHANNELS;
use crate::settings::{Acquire, Coupling, Filter, MathOp, Settings};

/// A signal must swing at least this many ADC counts before it has a frequency,
/// a duty cycle or edges. Less than that is noise.
pub const MIN_SWING_COUNTS: f64 = 8.0;
/// With peak detect, noise shows its extremes: up to 12 counts on an idle input of a
/// VDS1022.
const MIN_SWING_COUNTS_PEAK: f64 = 16.0;

#[derive(Clone, Copy, Debug, Default)]
pub struct Analysis {
    pub meas: [Option<ChanMeas>; MAX_CHANNELS],
    /// The signal ran into the edge of the converter range: readings are wrong.
    pub clipped: [bool; MAX_CHANNELS],
    pub delay: Option<DelayHit>,
    /// Readings of the math trace, when it is on.
    pub math: Option<ChanMeas>,
    /// A channel the math trace is made from is overloaded.
    pub math_clipped: bool,
}

impl Analysis {
    /// Whether the delay can be trusted enough to go into the statistics.
    pub fn delay_is_valid(&self, ds: &DelaySettings) -> bool {
        self.delay.is_some() && !self.clipped[ds.from_ch] && !self.clipped[ds.to_ch]
    }
}

/// Smallest swing, in the channel's unit, that counts as a signal on a channel.
pub fn min_swing(s: &Settings, ch: usize) -> f64 {
    let counts = if s.peak() { MIN_SWING_COUNTS_PEAK } else { MIN_SWING_COUNTS };
    counts * s.volts_per_step(ch)
}

/// Analyse the part of a capture between `t_left` and `t_right`. Ranges and noise
/// thresholds come from the settings the capture was made with.
pub fn analyze(f: &Frame, t_left: f64, t_right: f64, ds: &DelaySettings, math: MathOp) -> Analysis {
    let s = &f.settings;
    let mut a = Analysis::default();
    for c in 0..MAX_CHANNELS {
        let Some(d) = &f.ch[c] else { continue };
        let r = f.range(t_left, t_right, d.len());
        let t0 = f.t0 + r.start as f64 * f.dt;
        let d = &d[r];
        a.meas[c] = measure::measure_pairs(d, t0, f.dt, min_swing(s, c), s.peak());
        a.clipped[c] = overloaded(f, c, t_left, t_right);
    }
    if let [Some(x), Some(y), ..] = &f.ch
        && let [Some(mx), Some(my), ..] = a.meas
    {
        let len = x.len().min(y.len());
        let r = f.range(t_left, t_right, len);
        let t0 = f.t0 + r.start as f64 * f.dt;
        let (x, y) = (&x[r.clone()], &y[r]);
        // Power needs one channel in volts and the other in amps.
        let power_factor = match (s.ch[0].current && !s.alternating(), s.ch[1].current && !s.alternating()) {
            (false, true) => measure::power_factor(x, y, &mx, min_swing(s, 1)),
            (true, false) => measure::power_factor(y, x, &my, min_swing(s, 0)),
            _ => None,
        };
        // Alternating channels have no timing between them.
        let phase = if s.alternating() { None } else { measure::phase(x, y, t0, f.dt, &mx, &my) };
        a.meas[1] = Some(ChanMeas { phase, power_factor, ..my });
    }
    // The hardware frequency counter helps when the screen holds less than a period;
    // not where the edges that are there disagree.
    for c in 0..MAX_CHANNELS {
        if let (Some(m), Some(hz)) = (&mut a.meas[c], f.hw_freq[c])
            && m.spacing.is_none()
            && m.vpp >= min_swing(s, c)
        {
            m.freq = Some(hz);
            m.period = Some(1.0 / hz);
            m.spacing = m.period;
        }
    }
    if !(s.alternating() && ds.from_ch != ds.to_ch) {
        a.delay = measure::delay(f, ds, t_left, t_right, [min_swing(s, 0), min_swing(s, 1)], &a.meas);
    }
    if let Some(m) = math_trace(math, f) {
        let r = f.range(t_left, t_right, m.data.len());
        let t0 = f.t0 + r.start as f64 * f.dt;
        let d = &m.data[r];
        a.math = if d.iter().all(|v| v.is_finite()) {
            measure::measure(d, t0, f.dt, m.min_swing)
        } else {
            // Gaps in the trace: levels still mean something, timing does not.
            let finite: Vec<f32> = d.iter().copied().filter(|v| v.is_finite()).collect();
            measure::measure(&finite, t0, f.dt, f64::INFINITY)
        };
        a.math_clipped = math.sources().iter().zip(a.clipped).any(|(&used, clipped)| used && clipped);
    }
    a
}

/// How far a channel of a capture is from the same channel of a reference.
pub struct Difference {
    /// Capture minus reference at each sample of the capture; NaN outside the stretch
    /// compared and where the reference has nothing.
    pub data: Vec<f32>,
    /// The largest difference, without its sign.
    pub max: f64,
    pub rms: f64,
    /// Part of the samples outside the limits the mask test would put around the
    /// reference, 0 to 1.
    pub outside: f64,
}

/// Compare channel `c` between two times, with `room` to either side in seconds and
/// above and below in the channel's unit.
pub fn compare(f: &Frame, reference: &Frame, c: usize, from: f64, to: f64, room: (f64, f64)) -> Option<Difference> {
    let (d, r) = (f.ch[c].as_ref()?, reference.ch[c].as_ref()?);
    if f.settings.ch[c].unit() != reference.settings.ch[c].unit() {
        return None;
    }
    let limits = Envelope::around(reference, c, f64::NEG_INFINITY, f64::INFINITY, room.0, room.1);
    let range = f.range(from, to, d.len());
    let (mut max, mut sum, mut n, mut tested, mut outside) = (0.0f64, 0.0, 0u32, 0u32, 0u32);
    let mut data = vec![f32::NAN; d.len()];
    for i in range {
        let t = f.t0 + i as f64 * f.dt;
        let v = d[i] as f64;
        if let Some(other) = reference.value_at(r, t) {
            let diff = v - other;
            data[i] = diff as f32;
            (max, sum, n) = (max.max(diff.abs()), sum + diff * diff, n + 1);
        }
        if let Some((lo, hi)) = limits.as_ref().and_then(|l| l.at(t)) {
            tested += 1;
            outside += (d[i] < lo || d[i] > hi) as u32;
        }
    }
    (n > 0).then(|| Difference {
        data,
        max,
        rms: (sum / n as f64).sqrt(),
        outside: outside as f64 / tested.max(1) as f64,
    })
}

/// Whether a channel ran into the edge of the converter range between two times.
pub fn overloaded(f: &Frame, c: usize, t_left: f64, t_right: f64) -> bool {
    // Filtering and averaging hide clipping: look at the samples as captured.
    let Some(d) = f.unprocessed[c].as_ref().or(f.ch[c].as_ref()) else { return false };
    let d = &d[f.range(t_left, t_right, d.len())];
    f.settings.ch[c].coupling != Coupling::GND && (f.overload[c] || is_clipped(d, &f.settings, c))
}

fn is_clipped(d: &[f32], s: &Settings, c: usize) -> bool {
    let (lo, hi) = s.ch[c].adc_range_at(s.counts_per_div());
    let step = s.volts_per_step(c);
    d.iter().any(|&v| v as f64 >= hi - 1.5 * step || v as f64 <= lo + 1.5 * step)
}

/// The math trace and how to draw it.
pub struct MathTrace {
    /// NaN where there is no value (division by zero).
    pub data: Vec<f32>,
    pub per_div: f64,
    pub unit: &'static str,
    /// Smaller swings than this are the noise of the channels it is made from.
    pub min_swing: f64,
}

pub fn math_trace(op: MathOp, f: &Frame) -> Option<MathTrace> {
    let s = &f.settings;
    let pair = op.pair().unwrap_or_default();
    let [x, y] = pair.indices();
    let (a, b) = (&f.ch[x], &f.ch[y]);
    let both = |g: &dyn Fn(f32, f32) -> f32| -> Option<Vec<f32>> {
        Some(a.as_ref()?.iter().zip(b.as_ref()?).map(|(&x, &y)| g(x, y)).collect())
    };
    let [na, nb] = [min_swing(s, x), min_swing(s, y)];
    let largest =
        |d: &Option<Vec<f32>>| d.iter().flatten().filter(|v| v.is_finite()).fold(0.0f32, |m, v| m.max(v.abs())) as f64;
    let [ua, ub] = [s.ch[x].unit(), s.ch[y].unit()];
    // A sum of volts and amps is only a number.
    let sum = if ua == ub { ua } else { "" };
    let (data, per_div, unit) = match op {
        MathOp::Off => return None,
        MathOp::Add(_) => (both(&|x, y| x + y)?, s.ch[x].vdiv(), sum),
        MathOp::Sub(_) => (both(&|x, y| x - y)?, s.ch[x].vdiv(), sum),
        MathOp::Mul(_) => {
            let unit = match (ua, ub) {
                ("V", "V") => "V²",
                ("A", "A") => "A²",
                _ => "W",
            };
            (both(&|x, y| x * y)?, s.ch[x].vdiv() * s.ch[y].vdiv(), unit)
        }
        MathOp::Div(_) => {
            // Within a few ADC counts of zero the quotient is only noise.
            let zero = (3.0 * s.volts_per_step(y)) as f32;
            // Volts by amps is a resistance, with a scale to match the channels.
            let (per_div, unit) = match (ua, ub) {
                ("V", "A") => (s.ch[x].vdiv() / s.ch[y].vdiv(), "Ω"),
                ("A", "V") => (s.ch[x].vdiv() / s.ch[y].vdiv(), "S"),
                _ => (1.0, ""),
            };
            (both(&|x, y| if y.abs() <= zero { f32::NAN } else { x / y })?, per_div, unit)
        }
        MathOp::Inv1(_) => (a.as_ref()?.iter().map(|x| -x).collect(), s.ch[x].vdiv(), ua),
        MathOp::Inv2(_) => (b.as_ref()?.iter().map(|x| -x).collect(), s.ch[y].vdiv(), ub),
        MathOp::Formula(formula) => return formula_trace(&formula, f),
    };
    // How much the noise of the sources can move the result.
    let min_swing = match op {
        MathOp::Add(_) | MathOp::Sub(_) => na.max(nb),
        MathOp::Mul(_) => na * largest(b) + nb * largest(a),
        MathOp::Div(_) => {
            let quotient = data.iter().filter(|v| v.is_finite()).fold(0.0f32, |m, v| m.max(v.abs())) as f64;
            (na + nb * quotient.min(largest(a) / nb)) / largest(b).max(nb)
        }
        MathOp::Inv2(_) => nb,
        MathOp::Inv1(_) | MathOp::Off | MathOp::Formula(_) => na,
    };
    Some(MathTrace { data, per_div, unit, min_swing })
}

/// Divisions from the middle that a fitted formula trace stays within.
const FITTED_DIVS: f64 = 3.6;

fn formula_trace(formula: &Formula, f: &Frame) -> Option<MathTrace> {
    let s = &f.settings;
    let e = formula::parse(formula.text()).ok()?;
    let input = formula::Inputs {
        ch: std::array::from_fn(|c| f.ch[c].as_deref()),
        units: std::array::from_fn(|c| s.ch[c].unit()),
        min_swing: std::array::from_fn(|c| min_swing(s, c)),
        t0: f.t0,
        dt: f.dt,
    };
    let wave = formula::evaluate(&e, &input).ok()?;
    let finite = || wave.data.iter().copied().filter(|v| v.is_finite());
    let largest = finite().fold(0.0f32, |m, v| m.max(v.abs())) as f64;
    let per_div = if formula.per_div > 0.0 { formula.per_div } else { round_up(largest / FITTED_DIVS) };
    // A result only counts as a signal while a channel it comes from carries one.
    let used = formula.sources();
    let signal = (0..MAX_CHANNELS).any(|c| {
        used[c]
            && f.ch[c].as_ref().is_some_and(|d| {
                let (lo, hi) = d.iter().fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
                (hi - lo) as f64 >= min_swing(s, c)
            })
    });
    let (low, high) = finite().fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v), b.max(v)));
    let min_swing = match (wave.logic, signal || used == [false; MAX_CHANNELS]) {
        (_, false) => f64::INFINITY,
        (true, true) => 0.5,
        (false, true) => ((high - low) as f64 * 0.05).max(per_div * 1e-3),
    };
    Some(MathTrace { data: wave.data, per_div, unit: wave.unit, min_swing })
}

/// The next 1, 2 or 5 times a power of ten at or above `v`; 1 for nothing.
pub fn round_up(v: f64) -> f64 {
    if !(v.is_finite() && v > 0.0) {
        return 1.0;
    }
    let ten = 10f64.powf(v.log10().floor());
    [1.0, 2.0, 5.0, 10.0].into_iter().map(|m| m * ten).find(|&s| s >= v * 0.999).unwrap_or(ten * 10.0)
}

/// Statistics and afterglow only make sense while this stays the same.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Comparable {
    source: crate::acquisition::SourceKind,
    tdiv: f64,
    channels: [(bool, f64, Coupling, u64); MAX_CHANNELS],
    filters: [(Filter, u64); MAX_CHANNELS],
    /// Current display and size of one unit.
    scales: [(bool, u64); MAX_CHANNELS],
    average: u16,
    acquire: Acquire,
    inverted: [bool; MAX_CHANNELS],
}

pub fn comparable(f: &Frame) -> Comparable {
    let s = &f.settings;
    Comparable {
        source: f.source,
        tdiv: s.tdiv(),
        channels: s.ch.map(|c| (c.on, c.volts_per_div, c.coupling, c.low_pass.to_bits())),
        // The upper edge means something only with a band.
        filters: s.ch.map(|c| (c.filter, if c.filter.is_band() { c.upper.to_bits() } else { 0 })),
        scales: s.ch.map(|c| (c.current, c.scale().to_bits())),
        average: s.average,
        acquire: s.acquire,
        inverted: s.ch.map(|c| c.invert),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 16-bit converter's steps are 256 times finer: its clipping, smallest swing and
    /// range follow its own step, not the VDS1022's (run 107).
    #[test]
    fn a_wide_converter_is_judged_by_its_own_step() {
        use crate::testutil::frame;
        use ownoscope_instruments::owon_vds::device;
        let mut capabilities = device::capabilities(5);
        capabilities.bits = 16;
        let wide = Settings { limits: crate::limits::Limits::of(&capabilities), ..Settings::default() };
        let narrow = Settings::default();
        assert_eq!(min_swing(&wide, 0) * 256.0, min_swing(&narrow, 0));
        let (nlo, nhi) = narrow.ch[0].adc_range();
        let (wlo, whi) = wide.ch[0].adc_range_at(wide.counts_per_div());
        assert!((wlo - nlo).abs() < 1e-9 && (whi - nhi).abs() < narrow.volts_per_step(0), "{wlo} {whi}");
        // A trace to within a wide step of the top is clipped; one a few narrow steps short is not.
        let top = (whi - 10.0 * wide.volts_per_step(0)) as f32;
        let near = (nhi - 4.0 * narrow.volts_per_step(0)) as f32;
        assert!(!is_clipped(&[near], &wide, 0));
        assert!(!is_clipped(&[top], &wide, 0));
        assert!(is_clipped(&[(whi - wide.volts_per_step(0)) as f32], &wide, 0));
        assert!(!overloaded(&frame(wide, [Some(vec![top]), None]), 0, 0.0, 1.0));
    }

    #[test]
    fn the_difference_from_a_reference_and_how_much_leaves_its_limits() {
        use crate::testutil::{DT, frame, square};
        let capture = |d| frame(Settings::default(), [Some(d), None]);
        let reference = capture(square(1000, 200, 0, 0.0, 3.0));
        let room = (5.0 * DT, 0.2);
        let same = compare(&reference, &reference, 0, 0.0, 1.0, room).unwrap();
        assert_eq!((same.max, same.rms, same.outside), (0.0, 0.0, 0.0));
        // Half a volt higher all along: outside except beside the edges, where the
        // room sideways takes in both levels.
        let higher = capture(square(1000, 200, 0, 0.5, 3.5));
        let d = compare(&higher, &reference, 0, 0.0, 1.0, room).unwrap();
        assert!((d.max - 0.5).abs() < 1e-6 && (d.rms - 0.5).abs() < 1e-6);
        assert!(d.outside > 0.9, "{}", d.outside);
        assert!((d.data[10] - 0.5).abs() < 1e-6);
        // 20 samples late: large differences at the edges, and outside around them only.
        let late = capture(square(1000, 200, 20, 0.0, 3.0));
        let d = compare(&late, &reference, 0, 0.0, 1.0, room).unwrap();
        assert!(d.max == 3.0 && (0.1..0.2).contains(&d.outside), "{}", d.outside);
        // Only the stretch asked for, and nothing of a channel one of them lacks.
        let part = compare(&late, &reference, 0, 30.0 * DT, 90.0 * DT, room).unwrap();
        assert!(part.max == 0.0 && part.data[0].is_nan());
        assert!(compare(&late, &reference, 1, 0.0, 1.0, room).is_none());
    }
    use crate::testutil::{frame, square};

    #[test]
    fn noise_is_not_a_signal() {
        let s = Settings::default();
        // 3 counts of jitter at 1 V/div, as an idle input shows.
        let noise: Vec<f32> = (0..5000).map(|i| ((i * 7919) % 4) as f32 * 0.04).collect();
        let f = frame(s, [Some(square(5000, 500, 0, 0.0, 3.0)), Some(noise)]);
        let a = analyze(&f, 0.0, 1.0, &DelaySettings::default(), MathOp::Off);
        assert!(a.meas[0].unwrap().freq.is_some());
        let idle = a.meas[1].unwrap();
        assert!(idle.freq.is_none() && idle.duty.is_none() && idle.rise.is_none());
        assert!(a.delay.is_none());
    }

    #[test]
    fn overload_is_detected_and_keeps_delay_out_of_statistics() {
        let mut s = Settings::default();
        s.ch[0].offset_div = 0.0;
        s.ch[1].offset_div = 0.0;
        let ds = DelaySettings::default();
        let ok = frame(s, [Some(square(5000, 500, 0, 0.0, 3.0)), Some(square(5000, 500, 100, 0.0, 3.0))]);
        let a = analyze(&ok, 0.0, 1.0, &ds, MathOp::Off);
        assert_eq!(a.clipped, [false, false, false, false]);
        assert!(a.delay_is_valid(&ds));
        // 1 V/div around the centre only reaches +5.08 V.
        let over = frame(s, [Some(square(5000, 500, 0, 0.0, 5.08)), Some(square(5000, 500, 100, 0.0, 3.0))]);
        let a = analyze(&over, 0.0, 1.0, &ds, MathOp::Add(Default::default()));
        assert_eq!(a.clipped, [true, false, false, false]);
        assert!(a.delay.is_some() && !a.delay_is_valid(&ds));
        assert!(a.math_clipped);
    }

    #[test]
    fn division_leaves_a_gap_at_zero() {
        let f = frame(Settings::default(), [Some(vec![1.0, 1.0]), Some(vec![0.0, 2.0])]);
        let m = math_trace(MathOp::Div(Default::default()), &f).unwrap();
        assert!(m.data[0].is_nan());
        assert_eq!(m.data[1], 0.5);
    }

    #[test]
    fn the_math_trace_is_measured() {
        let s = Settings::default();
        let f = frame(s, [Some(square(5000, 500, 0, 0.0, 3.0)), Some(square(5000, 500, 0, 0.0, 1.0))]);
        let read = |op| analyze(&f, 0.0, 1.0, &DelaySettings::default(), op).math;
        assert!(read(MathOp::Off).is_none());
        let m = read(MathOp::Sub(Default::default())).unwrap();
        assert_eq!((m.vmax, m.vmin), (2.0, 0.0));
        assert!((m.freq.unwrap() - 2000.0).abs() < 1.0);
        assert_eq!(read(MathOp::Mul(Default::default())).unwrap().vmax, 3.0);
        // Division has gaps where CH2 is zero: levels only.
        let q = read(MathOp::Div(Default::default())).unwrap();
        assert_eq!((q.vmax, q.mean), (3.0, 3.0));
        assert!(q.freq.is_none());
    }

    #[test]
    fn noise_in_the_math_trace_is_not_a_signal() {
        let s = Settings::default();
        let noise = |k: usize| (0..5000).map(|i| 2.0 + ((i * k) % 4) as f32 * 0.04).collect::<Vec<f32>>();
        let f = frame(s, [Some(noise(7919)), Some(noise(104729))]);
        for op in [
            MathOp::Add(Default::default()),
            MathOp::Sub(Default::default()),
            MathOp::Mul(Default::default()),
            MathOp::Div(Default::default()),
            MathOp::Inv1(Default::default()),
        ] {
            let m = analyze(&f, 0.0, 1.0, &DelaySettings::default(), op).math.unwrap();
            assert!(m.freq.is_none() && m.rise.is_none(), "{op:?}: {m:?}");
        }
    }

    #[test]
    fn a_formula_makes_a_trace_with_a_fitted_scale() {
        let s = Settings::default();
        let waves = [Some(square(5000, 500, 0, 0.0, 3.0)), Some(square(5000, 500, 100, 0.0, 3.0))];
        let f = frame(s, waves);
        let op = |text| MathOp::Formula(Formula::new(text));
        let m = math_trace(op("ch1 * 10 + 1"), &f).unwrap();
        assert_eq!((m.per_div, m.unit, m.data[0]), (10.0, "V", 31.0));
        let read = |o| analyze(&f, 0.0, 1.0, &DelaySettings::default(), o);
        assert!((read(op("ch1 xor ch2")).math.unwrap().freq.unwrap() - 4000.0).abs() < 5.0);
        let mut fixed = Formula::new("ch1");
        fixed.per_div = 0.25;
        assert_eq!(math_trace(MathOp::Formula(fixed), &f).unwrap().per_div, 0.25);
        assert!(math_trace(op("ch1 +"), &f).is_none());
        // Noise through a formula is still noise.
        let idle: Vec<f32> = (0..5000).map(|i| ((i * 7919) % 4) as f32 * 0.04).collect();
        let f = frame(s, [Some(idle), None]);
        let m = analyze(&f, 0.0, 1.0, &DelaySettings::default(), op("diff(ch1)")).math.unwrap();
        assert!(m.freq.is_none() && m.rise.is_none());
    }

    #[test]
    fn math_needs_both_channels() {
        let f = frame(Settings::default(), [Some(vec![1.0]), None]);
        assert!(math_trace(MathOp::Add(Default::default()), &f).is_none());
        assert_eq!(math_trace(MathOp::Inv1(Default::default()), &f).unwrap().data, vec![-1.0]);
    }

    #[test]
    fn power_factor_needs_volts_and_amps() {
        let mut s = Settings::default();
        let waves = [Some(square(5000, 500, 0, -2.0, 2.0)), Some(square(5000, 500, 0, -1.0, 1.0))];
        let read = |s| analyze(&frame(s, waves.clone()), 0.0, 1.0, &DelaySettings::default(), MathOp::Off).meas;
        assert!(read(s)[1].unwrap().power_factor.is_none());
        for current in [[false, true], [true, false]] {
            (s.ch[0].current, s.ch[1].current) = (current[0], current[1]);
            s.ch[0].volts_per_amp = 1.0;
            s.ch[1].volts_per_amp = 1.0;
            let m = read(s);
            assert!((m[1].unwrap().power_factor.unwrap() - 1.0).abs() < 1e-6);
            assert!(m[0].unwrap().power_factor.is_none());
        }
    }

    #[test]
    fn math_units_follow_the_channels() {
        let unit = |current: [bool; MAX_CHANNELS], op| {
            let mut s = Settings::default();
            (s.ch[0].current, s.ch[1].current) = (current[0], current[1]);
            math_trace(op, &frame(s, [Some(vec![1.0]), Some(vec![2.0])])).unwrap().unit
        };
        assert_eq!(unit([false, true, false, false], MathOp::Mul(Default::default())), "W");
        assert_eq!(unit([true, true, false, false], MathOp::Mul(Default::default())), "A²");
        assert_eq!(unit([false, true, false, false], MathOp::Div(Default::default())), "Ω");
        assert_eq!(unit([true, false, false, false], MathOp::Div(Default::default())), "S");
        assert_eq!(unit([true, true, false, false], MathOp::Div(Default::default())), "");
        assert_eq!(unit([true, true, false, false], MathOp::Sub(Default::default())), "A");
        assert_eq!(unit([false, true, false, false], MathOp::Add(Default::default())), "");
        assert_eq!(unit([false, true, false, false], MathOp::Inv2(Default::default())), "A");
    }

    #[test]
    fn a_capture_follows_a_changed_sensitivity() {
        let s = Settings::default();
        let f = frame(s, [Some(vec![0.5, -0.5]), Some(vec![1.0])]);
        assert!(f.rescaled(&s).is_none());
        let mut now = s;
        now.ch[0].current = true;
        now.ch[0].volts_per_amp = 0.05;
        let g = f.rescaled(&now).unwrap();
        assert_eq!(g.ch, [Some(vec![10.0, -10.0]), Some(vec![1.0]), None, None]);
        assert!((g.settings.trigger.level - s.trigger.level * 20.0).abs() < 1e-9);
        assert_ne!(comparable(&f), comparable(&g));
        // And back again.
        assert_eq!(g.rescaled(&s).unwrap().ch, f.ch);
    }

    #[test]
    fn changing_the_range_starts_new_statistics() {
        let s = Settings::default();
        let a = frame(s, []);
        let mut s2 = s;
        s2.trigger.level += 0.1;
        assert_eq!(comparable(&a), comparable(&frame(s2, [])));
        s2.step_time(1);
        assert_ne!(comparable(&a), comparable(&frame(s2, [])));
    }

    #[test]
    fn the_counter_fills_in_for_too_few_edges_not_for_unsteady_ones() {
        let read = |starts: &[usize]| {
            let mut d = vec![0.0f32; 1000];
            for &at in starts {
                d[at..at + 10].fill(2.0);
            }
            let mut f = crate::testutil::frame(Settings::default(), [Some(d), None]);
            f.hw_freq[0] = Some(50.0);
            analyze(&f, 0.0, 1.0, &DelaySettings::default(), MathOp::Off).meas[0].unwrap()
        };
        assert_eq!(read(&[100]).freq, Some(50.0));
        assert_eq!(read(&[100, 150, 700]).freq, None);
    }
}
