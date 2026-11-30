//! Triggers made in software: the scope captures as it always does, and only the
//! captures that hold what is looked for are kept. Pure functions over captures.

use serde::{Deserialize, Serialize};

use crate::acquisition::{Frame, SourceKind};
use crate::analysis;
use crate::mask::Zone;
use crate::search;
use crate::settings::{Settings, fmt_si};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Kind {
    /// A pulse that crosses one level but not a second.
    #[default]
    Runt,
    /// The signal leaving or entering the band between two levels.
    Window,
    /// No edge, or no change from one level, for longer than a time.
    Timeout,
    /// Both channels high or low as asked.
    Pattern,
    /// The trace passing through areas of the screen, or staying clear of them.
    Zone,
}

impl Kind {
    pub const ALL: [Kind; 5] = [Kind::Runt, Kind::Window, Kind::Timeout, Kind::Pattern, Kind::Zone];

    pub fn label(self) -> &'static str {
        match self {
            Kind::Runt => "Runt",
            Kind::Window => "Window",
            Kind::Timeout => "Timeout",
            Kind::Pattern => "Pattern",
            Kind::Zone => "Zone",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Kind::Runt => "A pulse that crosses one level and comes back without reaching the other",
            Kind::Window => "The signal leaving or entering the band between two levels",
            Kind::Timeout => "A signal that stops: no edge, or high or low, for longer than a time",
            Kind::Pattern => "Both channels high or low as asked, at the moment that becomes true",
            Kind::Zone => "A trace that passes through drawn areas, or stays clear of them",
        }
    }
}

/// What a timeout waits for to stay as it is.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Quiet {
    /// No edge in either direction.
    #[default]
    Either,
    High,
    Low,
}

/// What a pattern asks of one channel.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Want {
    #[default]
    Any,
    High,
    Low,
}

/// How long a pattern has to hold.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Lasts {
    #[default]
    Any,
    Longer,
    Shorter,
}

/// An area of the screen, and what the trace has to do with it.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct TrigZone {
    pub area: Zone,
    /// The trace must pass through it, otherwise stay clear of it.
    pub pass: bool,
}

/// Most areas a zone trigger takes.
pub const MAX_ZONES: usize = 8;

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
    /// The time of the timeout and of a pattern that must last, in seconds.
    pub time: f64,
    pub quiet: Quiet,
    pub pattern: [Want; 2],
    pub lasts: Lasts,
    /// The level between high and low for timeout and pattern, per channel.
    pub levels: [f64; 2],
    pub zones: Vec<TrigZone>,
}

impl Default for Condition {
    fn default() -> Self {
        Condition {
            kind: Kind::Runt,
            channel: 0,
            rising: true,
            low: 0.8,
            high: 2.5,
            enters: false,
            time: 1e-3,
            quiet: Quiet::Either,
            pattern: [Want::High, Want::High],
            lasts: Lasts::Any,
            levels: [1.5; 2],
            zones: Vec::new(),
        }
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
        self.levels.iter_mut().for_each(|v| finite(v, 1.5));
        self.time = if self.time.is_finite() { self.time.clamp(*TIMES.start(), *TIMES.end()) } else { 1e-3 };
        self.zones.truncate(MAX_ZONES);
        self.zones.retain(|z| z.area.channel < 2 && z.area.time.iter().chain(&z.area.level).all(|v| v.is_finite()));
    }

    /// The condition in words.
    pub fn text(&self, units: [&str; 2]) -> String {
        let unit = units[self.channel];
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
            Kind::Timeout => {
                let level = fmt_si(self.levels[self.channel], unit);
                let what = match self.quiet {
                    Quiet::Either => format!("without an edge at {level}"),
                    Quiet::High => format!("above {level}"),
                    Quiet::Low => format!("below {level}"),
                };
                format!("{ch} {what} for {}", fmt_si(self.time, "s"))
            }
            Kind::Zone => {
                let passing = self.zones.iter().filter(|z| z.pass).count();
                match (passing, self.zones.len() - passing) {
                    (0, 0) => "Draw a zone on the screen".into(),
                    (n, 0) => format!("Passing through {}", zones(n)),
                    (0, n) => format!("Staying clear of {}", zones(n)),
                    (a, b) => format!("Passing through {}, clear of {}", zones(a), zones(b)),
                }
            }
            Kind::Pattern => {
                let parts: Vec<String> = (0..2)
                    .filter_map(|c| {
                        let side = match self.pattern[c] {
                            Want::Any => return None,
                            Want::High => "above",
                            Want::Low => "below",
                        };
                        Some(format!("CH{} {side} {}", c + 1, fmt_si(self.levels[c], units[c])))
                    })
                    .collect();
                let lasting = match self.lasts {
                    Lasts::Any => String::new(),
                    Lasts::Longer => format!(" for longer than {}", fmt_si(self.time, "s")),
                    Lasts::Shorter => format!(" for less than {}", fmt_si(self.time, "s")),
                };
                if parts.is_empty() {
                    "Choose high or low for a channel".into()
                } else {
                    format!("{}{lasting}", parts.join(" and "))
                }
            }
        }
    }
}

fn zones(n: usize) -> String {
    format!("{n} zone{}", if n == 1 { "" } else { "s" })
}

/// Times a timeout or a pattern takes, in seconds.
pub const TIMES: std::ops::RangeInclusive<f64> = 50e-9..=500.0;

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

/// A signal as high (true) or low around a level, with hysteresis.
fn high_low(d: &[f32], level: f64, hyst: f64) -> Vec<bool> {
    let (level, hyst) = (level as f32, hyst as f32);
    // Before it has been clearly on one side, the level itself decides.
    let start = d.iter().find(|&&v| (v - level).abs() > hyst).or(d.first());
    let mut high = start.is_some_and(|&v| v > level);
    d.iter()
        .map(|&v| {
            if v > level + hyst {
                high = true;
            } else if v < level - hyst {
                high = false;
            }
            high
        })
        .collect()
}

/// Stretches of equal values: where each begins and ends, and the value.
fn runs(d: &[bool]) -> impl Iterator<Item = (usize, usize, bool)> + '_ {
    let mut from = 0;
    std::iter::from_fn(move || {
        let &value = d.get(from)?;
        let to = d[from..].iter().position(|&v| v != value).map_or(d.len(), |n| from + n);
        let run = (from, to, value);
        from = to;
        Some(run)
    })
}

/// Where a signal stayed as it was for `samples` samples: where that began and where
/// the time was up. With `after_edge` only stretches that an edge began count.
fn timeouts(high: &[bool], quiet: Quiet, samples: usize, after_edge: bool) -> Vec<(usize, usize)> {
    let wanted = |value: bool| match quiet {
        Quiet::Either => true,
        Quiet::High => value,
        Quiet::Low => !value,
    };
    runs(high)
        .filter(|&(from, to, value)| wanted(value) && to - from > samples && (!after_edge || from > 0))
        .map(|(from, _, _)| (from, from + samples))
        .collect()
}

/// Where a pattern became true and, as it must last, held long enough or briefly
/// enough: where it began and where that was known.
fn patterns(holds: &[bool], lasts: Lasts, samples: usize) -> Vec<(usize, usize)> {
    runs(holds)
        // What already held when the capture began did not become true in it.
        .filter(|&(from, _, value)| value && from > 0)
        .filter_map(|(from, to, _)| match lasts {
            Lasts::Any => Some((from, from)),
            Lasts::Longer => (to - from > samples).then_some((from, from + samples)),
            Lasts::Shorter => (to < holds.len() && to - from < samples).then_some((from, to)),
        })
        .collect()
}

/// Where a capture enters the areas it must pass through; `None` unless it does all
/// that every area asks.
fn through_zones(f: &Frame, zones: &[TrigZone]) -> Option<Vec<Span>> {
    let mut entered = Vec::new();
    for z in zones {
        let at = z.area.entered(f)?;
        match (z.pass, at) {
            (true, Some(t)) => entered.push((t, t)),
            (false, None) => {}
            _ => return None,
        }
    }
    (!zones.is_empty()).then_some(entered)
}

/// What the condition finds between the times `from` and `to` of a capture; `None`
/// when the capture is not one to keep.
pub fn find(f: &Frame, c: &Condition, from: f64, to: f64) -> Option<Vec<Span>> {
    let samples = (c.time / f.dt).round().max(1.0) as usize;
    let spans = match c.kind {
        // A match even with nothing to mark, when all that is asked is to stay clear.
        // A rolling trace has no trigger point to measure the areas from.
        Kind::Zone => return (!f.rolling).then(|| through_zones(f, &c.zones)).flatten(),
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
        Kind::Timeout => {
            let d = f.ch[c.channel].as_ref()?;
            let r = f.range(from, to, d.len());
            let t = |i: usize| f.t0 + (r.start + i) as f64 * f.dt;
            let high = high_low(&d[r.clone()], c.levels[c.channel], hysteresis(f, c.channel));
            // A rolling trace shifts its beginning along: only an edge dates a stretch.
            timeouts(&high, c.quiet, samples, f.rolling).into_iter().map(|(a, b)| (t(a), t(b))).collect()
        }
        Kind::Pattern => {
            let asked: Vec<usize> = (0..2).filter(|&n| c.pattern[n] != Want::Any).collect();
            let first = f.ch[*asked.first()?].as_ref()?;
            let r = f.range(from, to, first.len());
            let t = |i: usize| f.t0 + (r.start + i) as f64 * f.dt;
            let mut holds = vec![true; r.len()];
            for n in asked {
                let d = f.ch[n].as_ref()?.get(r.clone())?;
                let high = high_low(d, c.levels[n], hysteresis(f, n));
                let want = c.pattern[n] == Want::High;
                holds.iter_mut().zip(high).for_each(|(h, v)| *h &= v == want);
            }
            patterns(&holds, c.lasts, samples).into_iter().map(|(a, b)| (t(a), t(b))).collect()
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
    fn a_timeout_waits_for_a_signal_that_stops() {
        let c = Condition { kind: Kind::Timeout, time: 150.0 * DT, ..Condition::default() };
        // Edges every 50 samples, and a pause from 400 to 700, low.
        let pulses = [(100, 150, 3.3), (200, 250, 3.3), (300, 350, 3.3), (350, 400, 3.3), (700, 750, 3.3)];
        let f = capture(signal(0.0, &pulses));
        // The pause, and the end of the record after 750.
        let spans = find(&f, &c, 0.0, 1.0).unwrap();
        let samples: Vec<(usize, usize)> =
            spans.iter().map(|s| ((s.0 / DT).round() as usize, (s.1 / DT).round() as usize)).collect();
        assert_eq!(samples, [(400, 550), (750, 900)]);
        assert!(find(&f, &Condition { quiet: Quiet::High, ..c.clone() }, 0.0, 1.0).is_none());
        assert!(find(&f, &Condition { quiet: Quiet::Low, ..c.clone() }, 0.0, 1.0).is_some());
        assert!(find(&f, &Condition { time: 400.0 * DT, ..c.clone() }, 0.0, 1.0).is_none());
        // A dead signal is a timeout in a capture, but has no edge to date it from in a
        // rolling trace.
        let mut dead = capture(signal(0.0, &[]));
        assert!(find(&dead, &c, 0.0, 1.0).is_some());
        dead.rolling = true;
        assert!(find(&dead, &c, 0.0, 1.0).is_none());
        let roll = places(&c, &Settings::default(), DT, &f.ch);
        assert_eq!(roll, [550.0, 900.0]);
    }

    #[test]
    fn a_pattern_fires_when_both_channels_come_to_it() {
        let c = Condition { kind: Kind::Pattern, ..Condition::default() };
        // Both high from 200 to 300, and from 500 to 900.
        let a = signal(0.0, &[(100, 300, 3.3), (500, 900, 3.3)]);
        let b = signal(0.0, &[(200, 400, 3.3), (450, 950, 3.3)]);
        let f = frame(Settings::default(), [Some(a), Some(b)]);
        assert_eq!(at(&f, &c), [200, 500]);
        assert_eq!(at(&f, &Condition { lasts: Lasts::Longer, time: 200.0 * DT, ..c.clone() }), [500]);
        assert_eq!(at(&f, &Condition { lasts: Lasts::Shorter, time: 200.0 * DT, ..c.clone() }), [200]);
        assert_eq!(at(&f, &Condition { pattern: [Want::High, Want::Low], ..c.clone() }), [100]);
        // One channel alone, and no channel at all.
        assert_eq!(at(&f, &Condition { pattern: [Want::Any, Want::High], ..c.clone() }), [200, 450]);
        assert!(find(&f, &Condition { pattern: [Want::Any; 2], ..c.clone() }, 0.0, 1.0).is_none());
        // A channel that is off cannot match.
        assert!(find(&capture(signal(3.3, &[])), &c, 0.0, 1.0).is_none());
    }

    #[test]
    fn zones_ask_to_be_entered_or_avoided() {
        let zone = |time: [f64; 2], level: [f64; 2], pass| TrigZone {
            area: Zone { channel: 0, time: time.map(|t| t * DT), level },
            pass,
        };
        let f = capture(signal(0.0, &[(300, 350, 3.3)]));
        let found =
            |zones: Vec<TrigZone>| find(&f, &Condition { kind: Kind::Zone, zones, ..Default::default() }, 0.0, 1.0);
        let over_pulse = [320.0, 330.0];
        let beside = [600.0, 700.0];
        assert!(found(vec![]).is_none());
        let entered = found(vec![zone(over_pulse, [3.0, 4.0], true)]).unwrap();
        assert!((entered[0].0 - 320.0 * DT).abs() < 1e-12);
        assert!(found(vec![zone(beside, [3.0, 4.0], true)]).is_none());
        assert!(found(vec![zone(beside, [3.0, 4.0], false)]).unwrap().is_empty());
        assert!(found(vec![zone(over_pulse, [3.0, 4.0], false)]).is_none());
        assert!(found(vec![zone(over_pulse, [3.0, 4.0], true), zone(beside, [-1.0, 1.0], true)]).is_some());
        assert!(found(vec![zone(over_pulse, [3.0, 4.0], true), zone(beside, [-1.0, 1.0], false)]).is_none());
        // An area the capture does not reach says nothing, and a rolling trace has no
        // places to measure from.
        assert!(found(vec![zone([2000.0, 3000.0], [3.0, 4.0], false)]).is_none());
        let mut rolling = f.clone();
        rolling.rolling = true;
        let c = Condition { kind: Kind::Zone, zones: vec![zone(beside, [3.0, 4.0], false)], ..Default::default() };
        assert!(find(&rolling, &c, 0.0, 1.0).is_none());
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
