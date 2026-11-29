//! Everything derived from one capture: measurements, overload, delay and the math
//! trace. Pure functions, so they can be re-run while stopped and tested.

use crate::acquisition::Frame;
use crate::measure::{self, ChanMeas, DelayHit, DelaySettings};
use crate::settings::{COUNTS_PER_DIV, Coupling, MathOp, Settings};

/// A signal must swing at least this many ADC counts before it has a frequency,
/// a duty cycle or edges. Less than that is noise.
pub const MIN_SWING_COUNTS: f64 = 8.0;

#[derive(Clone, Copy, Debug, Default)]
pub struct Analysis {
    pub meas: [Option<ChanMeas>; 2],
    /// The signal ran into the edge of the converter range: readings are wrong.
    pub clipped: [bool; 2],
    pub delay: Option<DelayHit>,
}

impl Analysis {
    /// Whether the delay can be trusted enough to go into the statistics.
    pub fn delay_is_valid(&self, ds: &DelaySettings) -> bool {
        self.delay.is_some() && !self.clipped[ds.from_ch] && !self.clipped[ds.to_ch]
    }
}

/// Smallest swing, in volts, that counts as a signal on a channel.
pub fn min_swing(s: &Settings, ch: usize) -> f64 {
    MIN_SWING_COUNTS * s.ch[ch].vdiv() / COUNTS_PER_DIV
}

/// Analyse the part of a capture between `t_left` and `t_right`. Ranges and noise
/// thresholds come from the settings the capture was made with.
pub fn analyze(f: &Frame, t_left: f64, t_right: f64, ds: &DelaySettings) -> Analysis {
    let s = &f.settings;
    let mut a = Analysis::default();
    for c in 0..2 {
        let Some(d) = &f.ch[c] else { continue };
        let r = f.range(t_left, t_right, d.len());
        let t0 = f.t0 + r.start as f64 * f.dt;
        let d = &d[r];
        a.meas[c] = measure::measure(d, t0, f.dt, min_swing(s, c));
        // Filtering and averaging hide clipping: look at the samples as captured.
        let raw = f.unprocessed[c].as_ref().map_or(d, |u| &u[f.range(t_left, t_right, u.len())]);
        a.clipped[c] = s.ch[c].coupling != Coupling::GND && is_clipped(raw, s, c);
    }
    if let [Some(x), Some(y)] = &f.ch
        && let [Some(mx), Some(my)] = a.meas
    {
        let len = x.len().min(y.len());
        let r = f.range(t_left, t_right, len);
        let t0 = f.t0 + r.start as f64 * f.dt;
        a.meas[1] = Some(ChanMeas { phase: measure::phase(&x[r.clone()], &y[r], t0, f.dt, &mx, &my), ..my });
    }
    // The hardware frequency counter helps when the screen holds less than a period.
    for c in 0..2 {
        if let (Some(m), Some(hz)) = (&mut a.meas[c], f.hw_freq[c])
            && m.freq.is_none()
            && m.vpp >= min_swing(s, c)
        {
            m.freq = Some(hz);
            m.period = Some(1.0 / hz);
        }
    }
    a.delay = measure::delay(f, ds, t_left, t_right, [min_swing(s, 0), min_swing(s, 1)]);
    a
}

fn is_clipped(d: &[f32], s: &Settings, c: usize) -> bool {
    let (lo, hi) = s.ch[c].adc_range();
    let step = s.ch[c].vdiv() / COUNTS_PER_DIV;
    d.iter().any(|&v| v as f64 >= hi - 1.5 * step || v as f64 <= lo + 1.5 * step)
}

/// The math trace and how to draw it.
pub struct MathTrace {
    /// NaN where there is no value (division by zero).
    pub data: Vec<f32>,
    pub per_div: f64,
    pub unit: &'static str,
}

pub fn math_trace(op: MathOp, f: &Frame) -> Option<MathTrace> {
    let s = &f.settings;
    let [a, b] = &f.ch;
    let both = |g: &dyn Fn(f32, f32) -> f32| -> Option<Vec<f32>> {
        Some(a.as_ref()?.iter().zip(b.as_ref()?).map(|(&x, &y)| g(x, y)).collect())
    };
    let (data, per_div, unit) = match op {
        MathOp::Off => return None,
        MathOp::Add => (both(&|x, y| x + y)?, s.ch[0].vdiv(), "V"),
        MathOp::Sub => (both(&|x, y| x - y)?, s.ch[0].vdiv(), "V"),
        MathOp::Mul => (both(&|x, y| x * y)?, s.ch[0].vdiv() * s.ch[1].vdiv(), "V²"),
        MathOp::Div => {
            // Within a few ADC counts of zero the quotient is only noise.
            let zero = (3.0 * s.ch[1].vdiv() / COUNTS_PER_DIV) as f32;
            (both(&|x, y| if y.abs() <= zero { f32::NAN } else { x / y })?, 1.0, "")
        }
        MathOp::Inv1 => (a.as_ref()?.iter().map(|x| -x).collect(), s.ch[0].vdiv(), "V"),
        MathOp::Inv2 => (b.as_ref()?.iter().map(|x| -x).collect(), s.ch[1].vdiv(), "V"),
    };
    Some(MathTrace { data, per_div, unit })
}

/// Statistics and afterglow only make sense while this stays the same.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Comparable {
    source: crate::acquisition::SourceKind,
    tdiv_idx: usize,
    channels: [(bool, usize, u16, Coupling, u64); 2],
    average: u16,
}

pub fn comparable(f: &Frame) -> Comparable {
    let s = &f.settings;
    Comparable {
        source: f.source,
        tdiv_idx: s.tdiv_idx,
        channels: s.ch.map(|c| (c.on, c.vdiv_idx, c.probe, c.coupling, c.low_pass.to_bits())),
        average: s.average,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{frame, square};

    #[test]
    fn noise_is_not_a_signal() {
        let s = Settings::default();
        // 3 counts of jitter at 1 V/div, as an idle input shows.
        let noise: Vec<f32> = (0..5000).map(|i| ((i * 7919) % 4) as f32 * 0.04).collect();
        let f = frame(s, [Some(square(5000, 500, 0, 0.0, 3.0)), Some(noise)]);
        let a = analyze(&f, 0.0, 1.0, &DelaySettings::default());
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
        let a = analyze(&ok, 0.0, 1.0, &ds);
        assert_eq!(a.clipped, [false, false]);
        assert!(a.delay_is_valid(&ds));
        // 1 V/div around the centre only reaches +5.08 V.
        let over = frame(s, [Some(square(5000, 500, 0, 0.0, 5.08)), Some(square(5000, 500, 100, 0.0, 3.0))]);
        let a = analyze(&over, 0.0, 1.0, &ds);
        assert_eq!(a.clipped, [true, false]);
        assert!(a.delay.is_some() && !a.delay_is_valid(&ds));
    }

    #[test]
    fn division_leaves_a_gap_at_zero() {
        let f = frame(Settings::default(), [Some(vec![1.0, 1.0]), Some(vec![0.0, 2.0])]);
        let m = math_trace(MathOp::Div, &f).unwrap();
        assert!(m.data[0].is_nan());
        assert_eq!(m.data[1], 0.5);
    }

    #[test]
    fn math_needs_both_channels() {
        let f = frame(Settings::default(), [Some(vec![1.0]), None]);
        assert!(math_trace(MathOp::Add, &f).is_none());
        assert_eq!(math_trace(MathOp::Inv1, &f).unwrap().data, vec![-1.0]);
    }

    #[test]
    fn changing_the_range_starts_new_statistics() {
        let s = Settings::default();
        let a = frame(s, [None, None]);
        let mut s2 = s;
        s2.trigger.level += 0.1;
        assert_eq!(comparable(&a), comparable(&frame(s2, [None, None])));
        s2.tdiv_idx += 1;
        assert_ne!(comparable(&a), comparable(&frame(s2, [None, None])));
    }
}
