//! Triggers made in software: the scope captures as it always does, and only the
//! captures that hold what is looked for are kept. Pure functions over captures.

use serde::{Deserialize, Serialize};

use crate::acquisition::{Frame, SourceKind};
use crate::analysis;
use crate::search;
use crate::settings::{Settings, fmt_si};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Kind {
    /// A pulse that crosses one level but not a second.
    #[default]
    Runt,
    /// The signal leaving or entering the band between two levels.
    Window,
}

impl Kind {
    pub const ALL: [Kind; 2] = [Kind::Runt, Kind::Window];

    pub fn label(self) -> &'static str {
        match self {
            Kind::Runt => "Runt",
            Kind::Window => "Window",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Kind::Runt => "A pulse that crosses one level and comes back without reaching the other",
            Kind::Window => "The signal leaving or entering the band between two levels",
        }
    }
}

/// What a capture has to hold to be kept.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Condition {
    pub kind: Kind,
    pub channel: usize,
    /// Positive runts, otherwise negative ones.
    pub rising: bool,
    /// The two levels of the runt and window triggers, in the channel's unit.
    pub low: f64,
    pub high: f64,
    /// The window trigger fires on entering the band, otherwise on leaving it.
    pub enters: bool,
}

impl Default for Condition {
    fn default() -> Self {
        Condition { kind: Kind::Runt, channel: 0, rising: true, low: 0.8, high: 2.5, enters: false }
    }
}

impl Condition {
    pub fn sanitize(&mut self) {
        self.channel = self.channel.min(1);
        let finite = |v: &mut f64, usual: f64| {
            if !v.is_finite() {
                *v = usual;
            }
        };
        finite(&mut self.low, 0.8);
        finite(&mut self.high, 2.5);
    }

    /// The condition in words.
    pub fn text(&self, unit: &str) -> String {
        let ch = format!("CH{}", self.channel + 1);
        let (low, high) = (self.low.min(self.high), self.low.max(self.high));
        let (low, high) = (fmt_si(low, unit), fmt_si(high, unit));
        match self.kind {
            Kind::Runt if self.rising => format!("{ch} runt: above {low} but not {high}"),
            Kind::Runt => format!("{ch} runt: below {high} but not {low}"),
            Kind::Window => {
                let does = if self.enters { "enters" } else { "leaves" };
                format!("{ch} {does} {low} to {high}")
            }
        }
    }
}

/// A stretch of a capture, in seconds from its trigger: where what was looked for
/// begins and where it is complete.
pub type Span = (f64, f64);

/// Hysteresis around a level of a channel, so that noise crosses nothing twice.
fn hysteresis(f: &Frame, c: usize) -> f64 {
    (0.1 * f.settings.ch[c].vdiv()).max(analysis::min_swing(&f.settings, c) / 2.0)
}

/// Where a signal leaves, or enters, the band from `low` to `high`; as sample
/// numbers. Going from one side of the band to the other counts as both.
fn window_crossings(d: &[f32], low: f64, high: f64, hyst: f64, enters: bool) -> Vec<usize> {
    #[derive(Clone, Copy, PartialEq)]
    enum At {
        Below,
        Inside,
        Above,
    }
    // A band narrower than twice the hysteresis could not be entered.
    let hyst = hyst.min((high - low) / 4.0);
    let (low, high, hyst) = (low as f32, high as f32, hyst as f32);
    let mut at: Option<At> = None;
    let mut found = Vec::new();
    for (i, &v) in d.iter().enumerate() {
        let now = if v > high + hyst {
            At::Above
        } else if v < low - hyst {
            At::Below
        } else if v > low + hyst && v < high - hyst {
            At::Inside
        } else {
            // On an edge of the band: nothing has changed yet.
            continue;
        };
        if let Some(before) = at
            && before != now
        {
            let across = before != At::Inside && now != At::Inside;
            if across || (now == At::Inside) == enters {
                found.push(i);
            }
        }
        at = Some(now);
    }
    found
}

/// What the condition finds between the times `from` and `to` of a capture; `None`
/// when the capture is not one to keep.
pub fn find(f: &Frame, c: &Condition, from: f64, to: f64) -> Option<Vec<Span>> {
    let spans = match c.kind {
        Kind::Runt => {
            let d = f.ch[c.channel].as_ref()?;
            let r = f.range(from, to, d.len());
            let t = |i: usize| f.t0 + (r.start + i) as f64 * f.dt;
            let d = &d[r.clone()];
            let (low, high) = (c.low.min(c.high) as f32, c.low.max(c.high) as f32);
            let found = if c.rising {
                search::runts(d.iter().copied(), low, high)
            } else {
                search::runts(d.iter().map(|v| -v), -high, -low)
            };
            found.into_iter().map(|(a, b, _)| (t(a), t(b))).collect::<Vec<_>>()
        }
        Kind::Window => {
            let d = f.ch[c.channel].as_ref()?;
            let r = f.range(from, to, d.len());
            let t = |i: usize| f.t0 + (r.start + i) as f64 * f.dt;
            let (low, high) = (c.low.min(c.high), c.low.max(c.high));
            window_crossings(&d[r.clone()], low, high, hysteresis(f, c.channel), c.enters)
                .into_iter()
                .map(|i| (t(i), t(i)))
                .collect()
        }
    };
    (!spans.is_empty()).then_some(spans)
}

/// Where in a rolling trace the condition is complete, in samples and in order.
pub fn places(c: &Condition, s: &Settings, dt: f64, ch: &[Option<Vec<f32>>; 2]) -> Vec<f64> {
    let f = Frame {
        dt,
        t0: 0.0,
        ch: ch.clone(),
        hw_freq: [None, None],
        triggered: false,
        rolling: true,
        source: SourceKind::Demo,
        seq: 0,
        time: 0.0,
        settings: *s,
        unprocessed: [None, None],
        overload: [false; 2],
    };
    let mut places: Vec<f64> =
        find(&f, c, 0.0, f64::MAX).unwrap_or_default().iter().map(|s| (s.1 / dt).round()).collect();
    places.sort_by(f64::total_cmp);
    places
}

/// A trigger in use, shared with the capture thread, and how it has done.
#[derive(Default)]
pub struct SoftTrigger {
    /// `None`: every capture is kept.
    pub condition: Option<Condition>,
    /// Captures looked at and kept since the condition was set.
    pub looked: u64,
    pub kept: u64,
    /// When the first and the newest of them came, in seconds since 1970.
    pub since: f64,
    pub newest: f64,
}

impl SoftTrigger {
    /// Use another condition, or none. Counting starts over when it changes.
    pub fn set(&mut self, condition: Option<Condition>) -> bool {
        if self.condition == condition {
            return false;
        }
        *self = SoftTrigger { condition, ..Default::default() };
        true
    }

    fn count(&mut self, time: f64, kept: bool) {
        if self.looked == 0 {
            self.since = time;
        }
        self.newest = time;
        self.looked += 1;
        self.kept += u64::from(kept);
    }

    /// Whether a finished capture is to be kept, counted.
    pub fn judge(&mut self, f: &Frame) -> bool {
        let Some(c) = &self.condition else { return true };
        let kept = find(f, c, f.settings.t_left(), f.settings.t_right()).is_some();
        self.count(f.time, kept);
        kept
    }

    /// Captures looked at in a second, once there is a stretch to tell from.
    pub fn rate(&self) -> Option<f64> {
        let seconds = self.newest - self.since;
        (self.looked > 1 && seconds > 0.2).then(|| (self.looked - 1) as f64 / seconds)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{DT, frame};

    /// A capture of 1000 samples, `base` except where a stretch says otherwise.
    fn signal(base: f32, stretches: &[(usize, usize, f32)]) -> Vec<f32> {
        let mut d = vec![base; 1000];
        for &(from, to, v) in stretches {
            d[from..to].fill(v);
        }
        d
    }

    fn capture(ch1: Vec<f32>) -> Frame {
        frame(Settings::default(), [Some(ch1), None])
    }

    fn at(f: &Frame, c: &Condition) -> Vec<usize> {
        let spans = find(f, c, 0.0, 1.0).unwrap_or_default();
        spans.iter().map(|s| (s.0 / DT).round() as usize).collect()
    }

    #[test]
    fn runts_are_kept_and_whole_pulses_are_not() {
        let c = Condition { low: 1.0, high: 2.5, ..Condition::default() };
        // A whole pulse, a runt and another whole one.
        let f = capture(signal(0.0, &[(100, 150, 3.3), (300, 350, 1.8), (500, 550, 3.3)]));
        assert_eq!(at(&f, &c), [300]);
        assert!(find(&capture(signal(0.0, &[(100, 150, 3.3)])), &c, 0.0, 1.0).is_none());
        // A negative runt of a signal that idles high.
        let f = capture(signal(3.3, &[(100, 150, 0.0), (300, 350, 1.8)]));
        assert_eq!(at(&f, &Condition { rising: false, ..c.clone() }), [300]);
        assert!(find(&f, &c, 0.0, 1.0).is_none());
        // Only the stretch asked about, and only a channel that is there.
        let f = capture(signal(0.0, &[(300, 350, 1.8)]));
        assert!(find(&f, &c, 400.0 * DT, 1.0).is_none());
        assert!(find(&f, &Condition { channel: 1, ..c }, 0.0, 1.0).is_none());
    }

    #[test]
    fn the_window_trigger_sees_leaving_and_entering() {
        let c = Condition { kind: Kind::Window, low: 1.0, high: 2.5, ..Condition::default() };
        // Inside, above, inside, below, inside; then straight across and back.
        let d = signal(1.8, &[(100, 200, 3.3), (300, 400, 0.0), (600, 700, 0.0), (700, 800, 3.3)]);
        let f = capture(d);
        assert_eq!(at(&f, &c), [100, 300, 600, 700]);
        assert_eq!(at(&f, &Condition { enters: true, ..c.clone() }), [200, 400, 700, 800]);
        // Noise on an edge of the band crosses nothing.
        let noisy: Vec<f32> = (0..1000).map(|i| 2.5 + if i % 2 == 0 { 0.05 } else { -0.05 }).collect();
        assert!(find(&capture(noisy), &c, 0.0, 1.0).is_none());
        assert!(find(&capture(signal(1.8, &[])), &c, 0.0, 1.0).is_none());
    }

    #[test]
    fn a_trigger_counts_what_it_looks_at_and_keeps() {
        let mut t = SoftTrigger::default();
        let runt = capture(signal(0.0, &[(300, 350, 1.8)]));
        let quiet = capture(signal(0.0, &[]));
        // Without a condition everything passes and nothing is counted.
        assert!(t.judge(&quiet) && t.looked == 0);
        assert!(t.set(Some(Condition { low: 1.0, ..Condition::default() })));
        for (n, f) in [&quiet, &runt, &quiet, &quiet].into_iter().enumerate() {
            let mut f = f.clone();
            f.time = 100.0 + n as f64 * 0.25;
            assert_eq!(t.judge(&f), n == 1);
        }
        assert_eq!((t.looked, t.kept), (4, 1));
        assert!((t.rate().unwrap() - 4.0).abs() < 1e-9);
        let same = t.condition.clone();
        assert!(!t.set(same) && t.looked == 4);
        assert!(t.set(None) && t.looked == 0);
    }
}
