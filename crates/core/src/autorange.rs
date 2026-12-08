//! Ranges and trigger level that follow the signal while it runs. Unlike auto set
//! this changes one thing at a time, leaves the timebase alone, and moves a range or a
//! level only when the signal has clearly left it. Pure: captures in, settings out.

use std::collections::VecDeque;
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
/// How long, and over how many captures, a channel has to stay under the smallest
/// signal before it is given its finest range, to show its noise.
const QUIET_FOR: f64 = 3.0;
const QUIET_CAPTURES: u32 = 8;
/// Divisions from the middle that a followed signal may reach, and how far the
/// position knob goes.
const REACH: f64 = VDIVS / 2.0 - 0.1;
const KNOB: f64 = 4.0;

/// What a channel has done since the settings last changed: the extremes of each
/// capture of the last `SMALL_FOR` seconds, so that the decision is about how big the
/// signal is now and an older, larger stretch does not hold it back.
#[derive(Clone, Default)]
struct Seen {
    since: Duration,
    captures: u32,
    trail: VecDeque<(Duration, f64, f64)>,
}

impl Seen {
    fn add(&mut self, now: Duration, low: f64, high: f64) {
        self.captures += 1;
        self.trail.push_back((now, low, high));
        let window = Duration::from_secs_f64(SMALL_FOR);
        while self.trail.front().is_some_and(|&(t, ..)| now.saturating_sub(t) > window) {
            self.trail.pop_front();
        }
    }

    /// The lowest and highest value over the trail.
    fn span(&self) -> (f64, f64) {
        self.trail.iter().fold((f64::MAX, f64::MIN), |(a, b), &(_, l, h)| (a.min(l), b.max(h)))
    }
}

/// A channel under the smallest signal.
#[derive(Clone, Copy)]
struct Quiet {
    since: Duration,
    captures: u32,
}

/// One thing auto range did, or one thing that made it start over, and what it saw
/// then: for finding out why a range is what it is.
#[derive(Clone, Debug)]
pub struct Note {
    pub at: Duration,
    /// The channel it is about; the trigger level's note has the source's.
    pub channel: usize,
    pub why: &'static str,
    /// The capture's lowest and highest value, and whether it clipped.
    pub low: f64,
    pub high: f64,
    pub clipped: bool,
    /// Range and position before and after, and the trigger level after.
    pub range: (usize, usize),
    pub position: (f64, f64),
    pub level: f64,
}

impl std::fmt::Display for Note {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{:8.3} s CH{} {:<28} saw {:+.4} to {:+.4} V{}; {} -> {} V/div, position {:+.2} -> {:+.2}, level {:+.3} V",
            self.at.as_secs_f64(),
            self.channel + 1,
            self.why,
            self.low,
            self.high,
            if self.clipped { " clipped" } else { "" },
            VDIV[self.range.0],
            VDIV[self.range.1],
            self.position.0,
            self.position.1,
            self.level,
        )
    }
}

/// Notes kept for a caller that does not take them.
const NOTES: usize = 1000;

#[derive(Default)]
pub struct AutoRange {
    notes: VecDeque<Note>,
    /// The settings the captures are expected with, and since when.
    settings: Option<(Settings, Duration)>,
    skip: u32,
    /// The ranges changed with those settings.
    changed: bool,
    seen: [Option<Seen>; 2],
    /// Since when each channel has had nothing to show, and whether that has been
    /// answered: the finest range is asked for once, then the channel is left as it
    /// is (also if the operator picks another range) until a signal has come.
    quiet: [Option<Quiet>; 2],
    quiet_answered: [bool; 2],
    /// Captures in a row that ran the converter out of range, for each channel.
    clipped: [u32; 2],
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
/// `low` to `high` can be on screen. The position stays where the operator put it and
/// moves only as far as the signal needs to be on screen.
fn fit(s: &mut Settings, c: usize, idx: usize, low: f64, high: f64) {
    let ch = &mut s.ch[c];
    let kept = ch.offset_div;
    for i in idx..VDIV.len() {
        ch.vdiv_idx = i;
        let (from, to) = ((-REACH - low / ch.vdiv()).max(-KNOB), (REACH - high / ch.vdiv()).min(KNOB));
        if from <= to {
            ch.offset_div = kept.clamp(from, to);
            return;
        }
    }
    ch.offset_div = (-(low + high) / 2.0 / ch.vdiv()).clamp(-KNOB, KNOB);
}

/// The finest range at which `swing` takes at most `FITTED` divisions.
fn range_for(s: &Settings, c: usize, swing: f64) -> usize {
    let scale = s.ch[c].scale();
    VDIV.iter().position(|&v| swing / (v * scale) <= FITTED).unwrap_or(VDIV.len() - 1)
}

impl AutoRange {
    /// What has been noted since the last time.
    pub fn take_notes(&mut self) -> Vec<Note> {
        self.notes.drain(..).collect()
    }

    fn note(&mut self, why: &'static str, c: usize, now: Duration, f: &Frame, before: &Settings, after: &Settings) {
        let Some((low, high, clipped)) = extremes(f, c) else { return };
        if self.notes.len() == NOTES {
            self.notes.pop_front();
        }
        self.notes.push_back(Note {
            at: now,
            channel: c,
            why,
            low,
            high,
            clipped,
            range: (before.ch[c].vdiv_idx, after.ch[c].vdiv_idx),
            position: (before.ch[c].offset_div, after.ch[c].offset_div),
            level: after.trigger.level,
        });
    }

    /// A channel has nothing to show: after a while it gets its finest range, once, to
    /// show what its input holds. The position stays.
    fn rest(&mut self, wanted: &mut Settings, c: usize, now: Duration) -> bool {
        let quiet = self.quiet[c].get_or_insert(Quiet { since: now, captures: 0 });
        quiet.captures += 1;
        let long = now.saturating_sub(quiet.since) >= Duration::from_secs_f64(QUIET_FOR);
        if quiet.captures >= QUIET_CAPTURES && long && !self.quiet_answered[c] {
            self.quiet_answered[c] = true;
            wanted.ch[c].vdiv_idx = 0;
            return true;
        }
        false
    }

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
            // What was seen is thrown away, also when only the level moved.
            if !ranges {
                for c in 0..2 {
                    if self.seen[c].is_some() {
                        self.note("settings changed, forgot", c, now, f, current, current);
                    }
                }
            }
            self.settings = Some((*current, now));
            self.seen = [None, None];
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
                // How far past the end it goes cannot be told: two ranges wider, and
                // one more each time it is still too much.
                let steps = (2 + self.clipped[c] as usize).min(3);
                self.clipped[c] += 1;
                let wider = (ch.vdiv_idx + steps).min(VDIV.len() - 1).max(range_for(current, c, swing));
                fit(&mut wanted, c, wider, low, high);
                self.note("clipped: wider", c, now, f, current, &wanted);
                self.seen[c] = None;
                self.quiet[c] = None;
                self.quiet_answered[c] = false;
                continue;
            }
            self.clipped[c] = 0;
            if swing < SMALLEST_SIGNAL * ch.scale() {
                if self.rest(&mut wanted, c, now) {
                    self.note("quiet: finest", c, now, f, current, &wanted);
                }
                self.seen[c] = None;
                continue;
            }
            if self.quiet[c].is_some() {
                self.note("not quiet any more", c, now, f, current, current);
            }
            self.quiet[c] = None;
            self.quiet_answered[c] = false;
            let (bottom, top) = (low / ch.vdiv() + ch.offset_div, high / ch.vdiv() + ch.offset_div);
            if divisions > TOO_TALL {
                fit(&mut wanted, c, range_for(current, c, swing), low, high);
                self.note("too tall: wider", c, now, f, current, &wanted);
                self.seen[c] = None;
                continue;
            }
            if bottom < -VDIVS / 2.0 || top > VDIVS / 2.0 {
                fit(&mut wanted, c, ch.vdiv_idx, low, high);
                self.note("off screen: moved", c, now, f, current, &wanted);
                self.seen[c] = None;
                continue;
            }
            // Zooming in waits: one capture can show a small part of a slow signal.
            let seen = self.seen[c].get_or_insert_with(|| Seen { since: now, ..Default::default() });
            seen.add(now, low, high);
            if seen.captures < SMALL_CAPTURES || now.saturating_sub(seen.since) < Duration::from_secs_f64(SMALL_FOR) {
                continue;
            }
            // Of the last stretch only: a signal that is turned down is followed soon.
            let (seen_low, seen_high) = seen.span();
            let swing = seen_high - seen_low;
            let finer = range_for(current, c, swing);
            if swing / ch.vdiv() < TOO_SMALL && swing >= SMALLEST_SIGNAL * ch.scale() && finer < ch.vdiv_idx {
                fit(&mut wanted, c, finer, seen_low, seen_high);
                self.note("small: finer", c, now, f, current, &wanted);
                self.seen[c] = None;
            }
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
        if wanted.trigger != current.trigger {
            self.note("level moved", t.source, now, f, current, &wanted);
        }
        (wanted != *current).then_some(wanted)
    }
}

#[cfg(test)]
mod sim;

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
        // Noise is not followed up or down, but a channel that has had nothing else
        // goes to its finest range once, to show it, and stays there.
        let (quiet, changes) = settle(s, RANGES, 0.0, 0.02);
        assert_eq!((quiet.ch[0].vdiv_idx, changes), (0, 1));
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

    /// The offset the operator set is not recentred by a change of range.
    #[test]
    fn the_position_stays_where_it_was_put() {
        let mut s = Settings::default();
        (s.ch[0].vdiv_idx, s.ch[0].offset_div) = (9, -1.5); // 5 V/div
        // A signal about 0 V: a finer range, and the position as it was.
        let (found, _) = settle(s, RANGES, -0.4, 0.4);
        assert!(found.ch[0].vdiv_idx < 9);
        assert_eq!(found.ch[0].offset_div, -1.5);
        // One that would leave the screen there moves only as far as it must.
        s.ch[0].offset_div = 3.0;
        let (found, _) = settle(s, RANGES, -0.4, 0.4);
        let (bottom, top) = on_screen(&found, -0.4, 0.4);
        assert!(found.ch[0].vdiv_idx < 9 && bottom >= -4.0 && top <= 4.0 && top > 3.8, "{bottom} {top}");
    }

    /// The finer range is decided by the signal's size now, not by the largest it had.
    #[test]
    fn a_signal_turned_down_is_followed_soon() {
        let mut s = Settings::default();
        (s.ch[0].vdiv_idx, s.ch[0].offset_div) = (7, 0.0); // 1 V/div
        let mut auto = AutoRange::default();
        let mut at = 0;
        let mut feed = |s: &mut Settings, swing: f64, seconds: u64| {
            for _ in 0..seconds * 10 {
                at += 100;
                let now = Duration::from_millis(at);
                if let Some(next) = auto.frame(&capture(s, 0.0, swing), s, RANGES, now) {
                    *s = next;
                }
            }
        };
        feed(&mut s, 3.0, 3); // fits, stays
        assert_eq!(s.ch[0].vdiv_idx, 7);
        feed(&mut s, 0.4, 2); // turned down: finer within a window and a bit
        assert!(s.ch[0].vdiv_idx < 7, "{}", s.ch[0].vdiv_idx);
    }

    /// A channel with nothing on it goes to its finest range once, then is left alone.
    #[test]
    fn a_quiet_channel_shows_its_noise_once() {
        let mut s = Settings::default();
        (s.ch[0].vdiv_idx, s.ch[0].offset_div) = (7, 0.5);
        let mut auto = AutoRange::default();
        let mut got = vec![];
        for n in 0..100u64 {
            let now = Duration::from_millis(100 + n * 100);
            if let Some(next) = auto.frame(&capture(&s, 0.0, 0.01), &s, RANGES, now) {
                s = next;
                got.push((n, s.ch[0].vdiv_idx, s.ch[0].offset_div));
            }
            if n == 60 {
                s.ch[0].vdiv_idx = 6; // the operator picks a range by hand
            }
        }
        // Once, after the wait, and the position as it was.
        assert_eq!(got.len(), 1, "{got:?}");
        assert!(got[0].0 >= 29 && got[0].1 == 0 && got[0].2 == 0.5, "{got:?}");
        assert_eq!(s.ch[0].vdiv_idx, 6);
        // A signal and then none again: asked again.
        for n in 100..200u64 {
            let now = Duration::from_millis(100 + n * 100);
            let (low, high) = if n < 110 { (0.0, 1.0) } else { (0.0, 0.01) };
            if let Some(next) = auto.frame(&capture(&s, low, high), &s, RANGES, now) {
                s = next;
            }
        }
        assert_eq!(s.ch[0].vdiv_idx, 0);
    }

    /// Overloaded again and again, the range widens faster each time.
    #[test]
    fn a_signal_that_overloads_again_widens_the_range_faster() {
        let mut s = Settings::default();
        (s.ch[0].vdiv_idx, s.ch[0].offset_div) = (0, 0.0); // 5 mV/div
        let mut auto = AutoRange::default();
        let mut idx = vec![];
        for n in 0..40u64 {
            let now = Duration::from_millis(100 + n * 400);
            if let Some(next) = auto.frame(&capture(&s, 0.0, 3.3), &s, RANGES, now) {
                s = next;
                idx.push(s.ch[0].vdiv_idx);
            }
        }
        // From 5 mV/div in steps of 2, 3 and 3 ranges, then back to 1 V/div (index 7,
        // where 3.3 V fits); steps of 2 would take one more.
        assert_eq!(idx, [2, 5, 8, 7], "{idx:?}");
    }
}
