//! Ranges and trigger level that follow the signal while it runs. Unlike auto set
//! this changes one thing at a time, leaves the timebase alone, and moves a range or a
//! level only when the signal has clearly left it. Pure: captures in, settings out.

use std::time::Duration;

use crate::acquisition::Frame;
use crate::settings::{COUNTS_PER_DIV, Coupling, Settings, TrigKind, VDIV, VDIVS};

/// Which of the settings follow the signal.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Follow {
    /// Volts per division and position, per channel.
    pub ranges: [bool; 2],
    pub level: bool,
}

impl Follow {
    pub fn any(self) -> bool {
        self.ranges != [false; 2] || self.level
    }
}

/// Captures and time to let pass after a change of ranges before looking again.
const SKIP: u32 = 2;
const SETTLE: f64 = 0.3;
/// A signal taller than this many divisions gets a wider range.
const TOO_TALL: f64 = 7.2;
/// A signal lower than this many divisions gets a finer one, if it fits there, once
/// it has stayed so.
const TOO_SMALL: f64 = 2.5;
/// Divisions a signal takes up after a change, at most.
const FITTED: f64 = 5.0;
/// How long, and over how many captures, a signal has to stay small.
const SMALL_FOR: f64 = 1.2;
const SMALL_CAPTURES: u32 = 5;
/// Smallest swing in volts at the input that is followed: less is noise.
const SMALLEST_SIGNAL: f64 = 0.03;

/// What a channel has done since the settings last changed.
#[derive(Clone, Copy)]
struct Seen {
    low: f64,
    high: f64,
    since: Duration,
    captures: u32,
}

#[derive(Default)]
pub struct AutoRange {
    /// The settings the captures are expected with, and since when.
    settings: Option<(Settings, Duration)>,
    skip: u32,
    /// The ranges changed with those settings.
    changed: bool,
    seen: [Option<Seen>; 2],
}

/// The lowest and highest value of a channel as captured, and whether the converter
/// ran out of range.
fn extremes(f: &Frame, c: usize) -> Option<(f64, f64, bool)> {
    let d = f.unprocessed[c].as_ref().or(f.ch[c].as_ref())?;
    let (low, high) = d.iter().filter(|v| v.is_finite()).fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
    if low > high {
        return None;
    }
    let (low, high) = (low as f64, high as f64);
    let ch = &f.settings.ch[c];
    let (bottom, top) = ch.adc_range();
    let count = ch.vdiv() / COUNTS_PER_DIV;
    Some((low, high, f.overload[c] || low <= bottom + 0.5 * count || high >= top - 0.5 * count))
}

/// Give a channel the range `idx` or the next wider one at which the signal from
/// `low` to `high` can be on screen, as near to where it was as possible.
fn fit(s: &mut Settings, c: usize, idx: usize, low: f64, high: f64) {
    let ch = &mut s.ch[c];
    let middle = (low + high) / 2.0;
    let was = middle / ch.vdiv() + ch.offset_div;
    for i in idx..VDIV.len() {
        ch.vdiv_idx = i;
        let half = (high - low) / ch.vdiv() / 2.0;
        let room = (VDIVS / 2.0 - 0.1 - half).max(0.0);
        let level = middle / ch.vdiv();
        // On screen, and within reach of the position knob.
        let (from, to) = ((level - 4.0).max(-room), (level + 4.0).min(room));
        if from <= to {
            ch.offset_div = (was.clamp(from, to) - level).clamp(-4.0, 4.0);
            return;
        }
    }
    ch.offset_div = (-middle / ch.vdiv()).clamp(-4.0, 4.0);
}

/// The finest range at which `swing` takes at most `FITTED` divisions.
fn range_for(s: &Settings, c: usize, swing: f64) -> usize {
    let scale = s.ch[c].scale();
    VDIV.iter().position(|&v| swing / (v * scale) <= FITTED).unwrap_or(VDIV.len() - 1)
}

impl AutoRange {
    /// Look at a capture made with `current`; the settings to change to, if any.
    pub fn frame(&mut self, f: &Frame, current: &Settings, follow: Follow, now: Duration) -> Option<Settings> {
        if f.rolling || f.settings != *current || !follow.any() {
            return None;
        }
        if self.settings.is_none_or(|(s, _)| s != *current) {
            // A change of ranges takes the relays a moment.
            let ranges = self.settings.is_some_and(|(s, _)| s.ch != current.ch);
            self.skip = if ranges { SKIP } else { 0 };
            self.changed = ranges;
            self.settings = Some((*current, now));
            self.seen = [None; 2];
        }
        if self.skip > 0 {
            self.skip -= 1;
            return None;
        }
        let since = self.settings.map_or(now, |s| s.1);
        if self.changed && now.saturating_sub(since) < Duration::from_secs_f64(SETTLE) {
            return None;
        }
        let mut wanted = *current;
        for c in 0..2 {
            let ch = current.ch[c];
            if !follow.ranges[c] || !ch.on || ch.coupling == Coupling::GND {
                continue;
            }
            let Some((low, high, clipped)) = extremes(f, c) else { continue };
            let swing = high - low;
            let divisions = swing / ch.vdiv();
            if clipped {
                // How far past the end it goes cannot be told: two ranges wider.
                let wider = (ch.vdiv_idx + 2).min(VDIV.len() - 1).max(range_for(current, c, swing));
                fit(&mut wanted, c, wider, low, high);
                self.seen[c] = None;
                continue;
            }
            let (bottom, top) = (low / ch.vdiv() + ch.offset_div, high / ch.vdiv() + ch.offset_div);
            if divisions > TOO_TALL {
                fit(&mut wanted, c, range_for(current, c, swing), low, high);
                self.seen[c] = None;
                continue;
            }
            if bottom < -VDIVS / 2.0 || top > VDIVS / 2.0 {
                fit(&mut wanted, c, ch.vdiv_idx, low, high);
                self.seen[c] = None;
                continue;
            }
            // Zooming in waits: one capture can show a small part of a slow signal.
            let seen = self.seen[c].get_or_insert(Seen { low, high, since: now, captures: 0 });
            (seen.low, seen.high, seen.captures) = (seen.low.min(low), seen.high.max(high), seen.captures + 1);
            let seen = *seen;
            if seen.captures < SMALL_CAPTURES || now.saturating_sub(seen.since) < Duration::from_secs_f64(SMALL_FOR) {
                continue;
            }
            let swing = seen.high - seen.low;
            let finer = range_for(current, c, swing);
            if swing / ch.vdiv() < TOO_SMALL && swing >= SMALLEST_SIGNAL * ch.scale() && finer < ch.vdiv_idx {
                fit(&mut wanted, c, finer, seen.low, seen.high);
            }
            // Whatever was decided, the next look is a fresh one.
            self.seen[c] = None;
        }
        // Not while a range is about to change: the level is measured afterwards.
        let t = current.trigger;
        if follow.level && !t.external && wanted.ch == current.ch {
            let ch = current.ch[t.source];
            let d = f.unprocessed[t.source].as_ref().or(f.ch[t.source].as_ref());
            let least = SMALLEST_SIGNAL * ch.scale();
            if let Some((_, _, false)) = extremes(f, t.source)
                && let Some((low, high)) = d.and_then(|d| crate::levels::find(d, least))
                && high - low >= least
            {
                // Where a level may stay without being moved.
                let swing = high - low;
                let (from, to) = (low + 0.15 * swing, high - 0.15 * swing);
                let within = |v: f64| v >= from && v <= to;
                if t.kind == TrigKind::Slope {
                    let (a, b) = t.slope_levels();
                    if !within(a) || !within(b) {
                        wanted.trigger.level = low + 0.8 * swing;
                        wanted.trigger.level2 = low + 0.2 * swing;
                    }
                } else if (t.level - (low + high) / 2.0).abs() > 0.2 * swing {
                    wanted.trigger.level = (low + high) / 2.0;
                }
            }
        }
        (wanted != *current).then_some(wanted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::frame;

    /// A square wave from `low` to `high` as the converter would give it.
    fn capture(s: &Settings, low: f64, high: f64) -> Frame {
        let ch = &s.ch[0];
        let (bottom, top) = ch.adc_range();
        let d = (0..1000).map(|i| (if i % 100 < 50 { high } else { low }).clamp(bottom, top) as f32).collect();
        frame(*s, [Some(d), None])
    }

    /// Feed a signal for a while and make every change asked for.
    fn settle(mut s: Settings, follow: Follow, low: f64, high: f64) -> (Settings, usize) {
        let mut auto = AutoRange::default();
        let mut changes = 0;
        for n in 0..200 {
            let now = Duration::from_millis(100 + n * 100);
            if let Some(next) = auto.frame(&capture(&s, low, high), &s, follow, now) {
                (s, changes) = (next, changes + 1);
            }
        }
        (s, changes)
    }

    const RANGES: Follow = Follow { ranges: [true, true], level: false };

    fn on_screen(s: &Settings, low: f64, high: f64) -> (f64, f64) {
        let ch = &s.ch[0];
        (low / ch.vdiv() + ch.offset_div, high / ch.vdiv() + ch.offset_div)
    }

    #[test]
    fn a_signal_that_outgrows_the_screen_gets_a_wider_range() {
        let mut s = Settings::default();
        (s.ch[0].vdiv_idx, s.ch[0].offset_div) = (4, 0.0); // 100 mV/div
        let (found, changes) = settle(s, RANGES, -2.0, 5.0);
        let (bottom, top) = on_screen(&found, -2.0, 5.0);
        assert!(bottom >= -4.0 && top <= 4.0 && top - bottom >= 2.0, "{bottom} {top}");
        assert!(changes <= 4, "{changes}");
    }

    #[test]
    fn a_small_signal_gets_a_finer_range_but_noise_does_not() {
        let mut s = Settings::default();
        (s.ch[0].vdiv_idx, s.ch[0].offset_div) = (9, 0.0); // 5 V/div
        let (found, changes) = settle(s, RANGES, 0.0, 0.5);
        assert_eq!((found.ch[0].vdiv_idx, changes), (4, 1));
        let (bottom, top) = on_screen(&found, 0.0, 0.5);
        assert!(bottom >= -4.0 && top <= 4.0, "{bottom} {top}");
        assert_eq!(settle(s, RANGES, 0.0, 0.02).1, 0);
        // Overshoot that takes a square wave past two divisions does not keep it there.
        s.ch[0].vdiv_idx = 8;
        assert_eq!(settle(s, RANGES, -0.4, 3.9).0.ch[0].vdiv_idx, 7);
        // A signal that fits stays as it is, and so does one nothing is asked about.
        s.ch[0].vdiv_idx = 7;
        assert_eq!(settle(s, RANGES, 0.0, 3.3).1, 0);
        assert_eq!(settle(s, Follow::default(), -20.0, 20.0).1, 0);
    }

    #[test]
    fn a_signal_off_the_screen_is_moved_back() {
        let mut s = Settings::default();
        (s.ch[0].vdiv_idx, s.ch[0].offset_div) = (7, 3.0); // 1 V/div, 0 V high up
        let (found, _) = settle(s, RANGES, 0.0, 3.3);
        let (bottom, top) = on_screen(&found, 0.0, 3.3);
        assert!(bottom >= -4.0 && top <= 4.0, "{bottom} {top}");
        assert_eq!(found.ch[0].vdiv_idx, 7);
    }

    #[test]
    fn the_trigger_level_follows_the_signal() {
        let follow = Follow { ranges: [false; 2], level: true };
        let s = Settings::default();
        // The usual 1.6 V is far from a signal around -2 V.
        let (found, changes) = settle(s, follow, -3.0, -1.0);
        assert_eq!((found.trigger.level, changes), (-2.0, 1));
        // Near the middle it stays.
        assert_eq!(settle(s, follow, 0.0, 3.3).1, 0);
        let mut slope = s;
        slope.trigger.kind = TrigKind::Slope;
        let (found, _) = settle(slope, follow, 3.0, 4.0);
        assert!((found.trigger.slope_levels().0 - 3.2).abs() < 1e-6);
    }
}
