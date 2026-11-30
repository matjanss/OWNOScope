//! The mask test: a capture passes when its trace stays between an upper and a lower
//! limit made from a good capture, and clear of the zones drawn on the screen.

use std::collections::VecDeque;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::acquisition::Frame;

/// Failing captures kept to be looked at.
pub const KEPT_FAILURES: usize = 200;

/// The room a good signal has around the capture the mask is made from.
#[derive(Clone, Debug, PartialEq)]
pub struct Envelope {
    pub channel: usize,
    /// Time of the first limit, from the trigger.
    pub t0: f64,
    pub dt: f64,
    pub lower: Vec<f32>,
    pub upper: Vec<f32>,
}

impl Envelope {
    /// Limits `time` seconds to either side and `level` above and below a trace.
    pub fn around(f: &Frame, channel: usize, from: f64, to: f64, time: f64, level: f64) -> Option<Envelope> {
        let d = f.ch[channel].as_ref()?;
        let reach = (time / f.dt).round() as usize;
        // Not where the record ends within reach: what the signal did beyond it is
        // not known.
        let r = f.range(from, to, d.len());
        let r = r.start.max(reach)..r.end.min(d.len().saturating_sub(reach));
        if r.len() < 2 {
            return None;
        }
        let limits = |i: usize| {
            let near = &d[i.saturating_sub(reach)..(i + reach + 1).min(d.len())];
            near.iter().fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)))
        };
        let (lower, upper) = r
            .clone()
            .map(|i| {
                let (lo, hi) = limits(i);
                (lo - level as f32, hi + level as f32)
            })
            .unzip();
        Some(Envelope { channel, t0: f.t0 + r.start as f64 * f.dt, dt: f.dt, lower, upper })
    }

    /// The limits at a time, between two of them by a straight line.
    pub fn at(&self, t: f64) -> Option<(f32, f32)> {
        let x = (t - self.t0) / self.dt;
        let last = self.lower.len() - 1;
        // A little beyond the ends: the trigger lands between samples.
        if !(-1.0..=last as f64 + 1.0).contains(&x) {
            return None;
        }
        let x = x.clamp(0.0, last as f64);
        let (i, part) = (x as usize, x.fract() as f32);
        let mix = |d: &[f32]| d[i] + (d[(i + 1).min(last)] - d[i]) * part;
        Some((mix(&self.lower), mix(&self.upper)))
    }
}

/// An area of the screen for one channel: the mask keeps the trace out of it, the
/// zone trigger asks for either.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Zone {
    pub channel: usize,
    /// From and to, in seconds from the trigger.
    pub time: [f64; 2],
    /// Lowest and highest, in the channel's unit.
    pub level: [f64; 2],
}

impl Zone {
    /// When the trace first enters the zone. `None`: the capture holds nothing of the
    /// zone's channel and time; `Some(None)`: the trace stays clear of it.
    pub fn entered(&self, f: &Frame) -> Option<Option<f64>> {
        let d = f.ch[self.channel].as_ref()?;
        let r = f.range(self.time[0], self.time[1], d.len());
        if r.is_empty() {
            return None;
        }
        let time = |i: usize| f.t0 + i as f64 * f.dt;
        // From each sample to the next, so that an edge crossing the zone counts.
        let inside = |&i: &usize| {
            let next = d[(i + 1).min(d.len() - 1)];
            let next = if time(i + 1) <= self.time[1] { next } else { d[i] };
            f64::from(d[i].max(next)) >= self.level[0] && f64::from(d[i].min(next)) <= self.level[1]
        };
        Some(r.into_iter().find(inside).map(time))
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mask {
    pub envelopes: Vec<Envelope>,
    pub zones: Vec<Zone>,
}

/// Where a capture first breaks the mask.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Violation {
    pub channel: usize,
    pub time: f64,
}

impl Mask {
    pub fn is_empty(&self) -> bool {
        self.envelopes.is_empty() && self.zones.is_empty()
    }

    /// `None`: the capture holds nothing the mask is about. `Some(None)`: it passes.
    pub fn test(&self, f: &Frame) -> Option<Option<Violation>> {
        let mut tested = false;
        let mut first: Option<Violation> = None;
        let mut found = |channel, time: f64| {
            if first.is_none_or(|v| time < v.time) {
                first = Some(Violation { channel, time });
            }
        };
        let time = |i: usize| f.t0 + i as f64 * f.dt;
        for e in &self.envelopes {
            let Some(d) = &f.ch[e.channel] else { continue };
            for (i, &v) in d.iter().enumerate() {
                let Some((lo, hi)) = e.at(time(i)) else { continue };
                tested = true;
                if v < lo || v > hi {
                    found(e.channel, time(i));
                    break;
                }
            }
        }
        for z in &self.zones {
            let Some(entered) = z.entered(f) else { continue };
            tested = true;
            if let Some(t) = entered {
                found(z.channel, t);
            }
        }
        tested.then_some(first)
    }
}

/// A test in progress.
#[derive(Default)]
pub struct MaskTest {
    pub mask: Mask,
    pub running: bool,
    pub stop_on_fail: bool,
    pub passed: u64,
    pub failed: u64,
    /// The newest failing captures, oldest first.
    pub failures: VecDeque<Arc<Frame>>,
    /// A failure has stopped the test: the window has to stop the scope.
    pub halted: Option<Arc<Frame>>,
    /// Make a sound for a failure.
    pub beep: bool,
}

impl MaskTest {
    pub fn reset_counts(&mut self) {
        (self.passed, self.failed) = (0, 0);
        self.failures.clear();
        self.halted = None;
    }

    /// Judge one capture. Only finished, triggered captures say anything. True if
    /// it failed.
    pub fn add(&mut self, f: &Arc<Frame>) -> bool {
        if !self.running || self.halted.is_some() || f.rolling || !f.triggered {
            return false;
        }
        match self.mask.test(f) {
            None => false,
            Some(None) => {
                self.passed += 1;
                false
            }
            Some(Some(_)) => {
                self.failed += 1;
                self.failures.push_back(f.clone());
                if self.failures.len() > KEPT_FAILURES {
                    self.failures.pop_front();
                }
                if self.stop_on_fail {
                    self.halted = Some(f.clone());
                }
                true
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;
    use crate::testutil::{DT, frame, square};

    fn capture(d: Vec<f32>) -> Frame {
        frame(Settings::default(), [Some(d), None])
    }

    fn good() -> Frame {
        capture(square(1000, 200, 0, 0.0, 3.0))
    }

    fn envelope(time: f64, level: f64) -> Mask {
        let e = Envelope::around(&good(), 0, 0.0, 1.0, time, level).unwrap();
        Mask { envelopes: vec![e], zones: Vec::new() }
    }

    #[test]
    fn a_capture_within_the_tolerances_passes() {
        let mask = envelope(5.0 * DT, 0.5);
        assert_eq!(mask.test(&good()), Some(None));
        // Shifted by less than the time tolerance, and a little higher.
        assert_eq!(mask.test(&capture(square(1000, 200, 4, 0.3, 3.4))), Some(None));
        let late = mask.test(&capture(square(1000, 200, 12, 0.0, 3.0))).unwrap().unwrap();
        assert!(late.channel == 0 && late.time < 20.0 * DT, "{late:?}");
        assert!(mask.test(&capture(square(1000, 200, 0, 0.0, 3.6))).unwrap().is_some());
        // A single spike.
        let mut spike = good();
        spike.ch[0].as_mut().unwrap()[450] = 5.0;
        let v = mask.test(&spike).unwrap().unwrap();
        assert!((v.time - 450.0 * DT).abs() < 1e-12);
        // Nothing to judge: the other channel only.
        assert_eq!(mask.test(&frame(Settings::default(), [None, Some(vec![0.0; 10])])), None);
    }

    #[test]
    fn the_trace_must_stay_clear_of_zones() {
        let zone = |time: [f64; 2], level: [f64; 2]| {
            let z = Zone { channel: 0, time: time.map(|t| t * DT), level };
            Mask { envelopes: Vec::new(), zones: vec![z] }.test(&good()).unwrap()
        };
        // Above the high level, and between the levels where the signal stays high.
        assert_eq!(zone([0.0, 999.0], [3.2, 4.0]), None);
        assert_eq!(zone([10.0, 90.0], [1.0, 2.0]), None);
        assert!(zone([10.0, 90.0], [2.5, 4.0]).is_some());
        // The edge at 100 crosses a zone no sample lies in.
        let v = zone([90.0, 110.0], [1.0, 2.0]).unwrap();
        assert!((v.time - 99.0 * DT).abs() < 1e-12, "{v:?}");
    }

    #[test]
    fn a_test_counts_keeps_failures_and_can_stop() {
        let mut t = MaskTest { mask: envelope(5.0 * DT, 0.5), running: true, ..MaskTest::default() };
        let (pass, fail) = (Arc::new(good()), Arc::new(capture(vec![5.0; 1000])));
        t.add(&pass);
        t.add(&fail);
        let mut untriggered = (*fail).clone();
        untriggered.triggered = false;
        t.add(&Arc::new(untriggered));
        assert_eq!((t.passed, t.failed, t.failures.len(), t.halted.is_some()), (1, 1, 1, false));
        t.stop_on_fail = true;
        t.add(&fail);
        t.add(&pass);
        assert_eq!((t.passed, t.failed, t.halted.is_some()), (1, 2, true));
        t.reset_counts();
        assert_eq!((t.passed, t.failed, t.failures.len(), t.halted.is_some()), (0, 0, 0, false));
        for _ in 0..KEPT_FAILURES + 5 {
            t.stop_on_fail = false;
            t.add(&fail);
        }
        assert_eq!((t.failures.len(), t.failed), (KEPT_FAILURES, KEPT_FAILURES as u64 + 5));
    }
}
