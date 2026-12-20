//! Ranges and trigger level that follow the signal while it runs. Unlike auto set
//! this changes one thing at a time, leaves the timebase alone, and moves a range or a
//! level only when the signal has clearly left it. Pure: captures in, settings out.

use crate::settings::MAX_CHANNELS;
use std::collections::VecDeque;
use std::time::Duration;

use crate::acquisition::Frame;
use crate::limits::KNOB;
use crate::settings::{ChannelSettings, Coupling, HDIVS, Settings, TrigKind, TrigMode, VDIVS};

/// Which of the settings follow the signal.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Follow {
    /// Volts per division and position, per channel.
    pub ranges: [bool; MAX_CHANNELS],
    pub level: bool,
}

impl Follow {
    pub fn any(self) -> bool {
        self.ranges != [false; MAX_CHANNELS] || self.level
    }
}

/// Captures and time to let pass after a change of ranges before looking again.
const SKIP: u32 = 2;
const SETTLE: f64 = 0.15;
/// How long a closer look at a channel with little on it takes, once settled: long
/// enough for a period of the mains.
const LOOK_FOR: f64 = 0.3;
/// A signal that turns up in a closer look is watched this long before its range is
/// picked, to see its peaks.
const MEASURE_FOR: f64 = 0.6;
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
/// Swing in volts at the input under which there is no signal, and the one above which
/// a channel without one has a signal again.
const SMALLEST_SIGNAL: f64 = 0.03;
const SIGNAL_BACK: f64 = 0.04;
/// A swing of at most this many converter steps can be nothing but noise at a coarse
/// range: such a swing never moves the position.
const NOISE_COUNTS: f64 = 10.0;
/// How far the noise at the input reaches, in volts, about (0.9 mV RMS measured).
const NOISE_PEAK: f64 = 2e-3;
/// Captures in a row before the range is widened or the level moved: one spike changes
/// nothing.
const IN_A_ROW: u32 = 2;
/// Divisions of swing the trigger level needs to be moved after it.
const LEVEL_SIGNAL: f64 = 0.5;
/// Divisions from the middle that the screen ends at, and where a moved signal is put.
const EDGE: f64 = VDIVS / 2.0;
const REACH: f64 = EDGE - 0.18;

/// The extremes of each capture of a channel over the last `SMALL_FOR` seconds, since
/// its range last changed.
#[derive(Clone, Default)]
struct Seen {
    since: Duration,
    captures: u32,
    trail: VecDeque<(Duration, f64, f64)>,
}

impl Seen {
    fn add(&mut self, now: Duration, low: f64, high: f64) {
        if self.captures == 0 {
            self.since = now;
        }
        self.captures += 1;
        self.trail.push_back((now, low, high));
        let window = Duration::from_secs_f64(SMALL_FOR);
        while self.trail.front().is_some_and(|&(t, ..)| now.saturating_sub(t) > window) {
            self.trail.pop_front();
        }
    }

    /// Long enough to decide by: `seconds` and a few captures.
    fn full(&self, now: Duration, seconds: f64) -> bool {
        self.captures >= SMALL_CAPTURES && now.saturating_sub(self.since) >= Duration::from_secs_f64(seconds)
    }

    /// The lowest and highest value over the trail.
    fn span(&self) -> (f64, f64) {
        self.trail.iter().fold((f64::MAX, f64::MIN), |(a, b), &(_, l, h)| (a.min(l), b.max(h)))
    }

    /// The same, but an end that a single capture holds far from all the others (by
    /// more than a quarter of their swing) is left out: one capture can be disturbed.
    fn span_without_odd(&self) -> (f64, f64) {
        let ((low, high), (a, b)) = (self.span(), self.steady_span());
        let far = (b - a) / 4.0;
        (if a - low > far { a } else { low }, if high - b > far { b } else { high })
    }

    /// The same without the most extreme capture at each end: one spike is not a signal.
    fn steady_span(&self) -> (f64, f64) {
        let second = |mut v: Vec<f64>| {
            v.sort_by(f64::total_cmp);
            v.get(1).or(v.first()).copied().unwrap_or(0.0)
        };
        let low = second(self.trail.iter().map(|t| t.1).collect());
        let high = -second(self.trail.iter().map(|t| -t.2).collect());
        (low, high.max(low))
    }
}

/// One channel that is being followed.
#[derive(Clone, Default)]
struct Channel {
    seen: Seen,
    /// The best range is to be picked once enough has been seen: set when following
    /// starts, after the range had to be widened and when a signal returns.
    settled: bool,
    /// There is no signal, and that has been answered.
    quiet: bool,
    /// Going to a finer range to see what little there is: the channel has been
    /// watched already, so the next look is short.
    looking: bool,
    /// The coarsest range found too fine for what a channel with little on it holds:
    /// no look goes there again.
    too_fine: Option<usize>,
    /// The swing at which there was last found to be a signal.
    had: f64,
    /// Captures in a row that did not fit the screen, and widenings in a row after a
    /// clipped one.
    bad: u32,
    clipped: u32,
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
    /// Range (volts per division) and position before and after, and the trigger level
    /// after.
    pub range: (f64, f64),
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
            self.range.0,
            self.range.1,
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
    /// A channel is here while it is followed.
    channels: [Option<Channel>; MAX_CHANNELS],
    /// Captures in a row that wanted the trigger level elsewhere.
    level: u32,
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
    let (bottom, top) = ch.adc_range_at(f.settings.counts_per_div());
    let count = f.settings.volts_per_step(c);
    Some((low, high, f.overload[c] || low <= bottom + 0.5 * count || high >= top - 0.5 * count))
}

/// Give a channel the range `idx` or the next wider one at which the signal from
/// `low` to `high` can be on screen. The position stays where the operator put it and
/// moves only as far as the signal needs to be on screen. The extremes may be `doubt`
/// volts less far out than seen, which does not move it.
fn fit(s: &mut Settings, c: usize, idx: usize, low: f64, high: f64, doubt: f64) {
    let doubt = doubt.min((high - low) / 2.0);
    let limits = s.limits;
    let ch = &mut s.ch[c];
    let kept = ch.offset_div;
    let mut knob = KNOB;
    for &v in limits.volts().iter().skip(idx) {
        ch.volts_per_div = v;
        knob = limits.position(v);
        let (bottom, top) = ((low + doubt) / ch.vdiv() + kept, (high - doubt) / ch.vdiv() + kept);
        if bottom >= -EDGE && top <= EDGE && kept.abs() <= knob {
            ch.offset_div = kept;
            return;
        }
        let (from, to) = ((-REACH - low / ch.vdiv()).max(-knob), (REACH - high / ch.vdiv()).min(knob));
        if from <= to {
            ch.offset_div = kept.clamp(from, to);
            return;
        }
    }
    ch.offset_div = (-(low + high) / 2.0 / ch.vdiv()).clamp(-knob, knob);
}

/// The finest range at which `swing` takes at most `FITTED` divisions.
fn range_for(s: &Settings, c: usize, swing: f64) -> usize {
    let scale = s.ch[c].scale();
    let volts = s.limits.volts();
    volts.iter().position(|&v| swing / (v * scale) <= FITTED).unwrap_or(volts.len() - 1)
}

/// The finest range at which everything from `low` to `high` is on screen with the
/// position left where it is.
fn range_showing(s: &Settings, c: usize, low: f64, high: f64) -> Option<usize> {
    let ch = s.ch[c];
    s.limits.volts().iter().position(|&v| {
        let v = v * ch.scale();
        low / v + ch.offset_div >= -REACH && high / v + ch.offset_div <= REACH
    })
}

/// Captures a second under which auto range cannot keep up with a signal: each change
/// takes several captures to judge.
const LEAST_PACE: f64 = 5.0;
/// Captures in a row that came too slowly before that is said.
const SLOW_IN_A_ROW: u32 = 5;

/// How fast the scope hands over its captures, where nothing but the scope holds them up.
#[derive(Default)]
pub struct Pace {
    last: Option<(u64, Duration)>,
    /// Intervals in a row that were too long, their captures and seconds.
    slow: (u32, u64, f64),
}

impl Pace {
    /// A new capture. Captures a second, where they come too slowly for auto range: not
    /// counted are the time the screen takes to fill, the holdoff, and waiting for a
    /// trigger (Normal mode), which are the signal's and the user's doing.
    pub fn frame(&mut self, f: &Frame, now: Duration) -> Option<f64> {
        let s = &f.settings;
        if f.rolling || s.trigger.mode != TrigMode::Auto {
            *self = Pace::default();
            return None;
        }
        let (seq, at) = self.last.replace((f.seq, now))?;
        let (captures, seconds) = (f.seq.checked_sub(seq).filter(|&n| n > 0)?, now.saturating_sub(at).as_secs_f64());
        let busy = 3.0 * HDIVS * s.tdiv() + s.trigger.holdoff;
        if seconds <= captures as f64 * (1.0 / LEAST_PACE + busy) {
            self.slow = Default::default();
            return None;
        }
        let (times, n, sum) = &mut self.slow;
        (*times, *n, *sum) = (*times + 1, *n + captures, *sum + seconds);
        (*times >= SLOW_IN_A_ROW).then(|| *n as f64 / *sum)
    }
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
            range: (before.ch[c].volts_per_div, after.ch[c].volts_per_div),
            position: (before.ch[c].offset_div, after.ch[c].offset_div),
            level: after.trigger.level,
        });
    }

    /// One capture of a followed channel; what to change goes into `wanted`.
    fn channel(
        &mut self,
        ch_state: &mut Channel,
        wanted: &mut Settings,
        c: usize,
        now: Duration,
        f: &Frame,
    ) -> Option<&'static str> {
        let current = &f.settings;
        let ch = current.ch[c];
        // The place of its range among the scope's.
        let (volts, range) = (current.limits.volts(), current.range(c));
        let (low, high, clipped) = extremes(f, c)?;
        let swing = high - low;
        let least = SMALLEST_SIGNAL * ch.scale();
        let count = current.volts_per_step(c);
        // Whether there is a signal to move the screen for: by what has been seen, as
        // one capture of a slow signal is flat.
        let (seen_low, seen_high) = ch_state.seen.span();
        let (all_low, all_high) = (seen_low.min(low), seen_high.max(high));
        let around = all_high - all_low;
        let signal = !ch_state.quiet && around - count >= least && around > NOISE_COUNTS * count;
        let tall = signal && around / ch.vdiv() > TOO_TALL;
        let (bottom, top) = (low / ch.vdiv() + ch.offset_div, high / ch.vdiv() + ch.offset_div);
        // A step or the input's noise past the edge is not off the screen.
        let slack = count.max(NOISE_PEAK * ch.scale()) / ch.vdiv();
        let off = signal && (bottom < -EDGE - slack || top > EDGE + slack);
        if clipped || tall || off {
            ch_state.bad += 1;
            // Still clipped after having been widened for it: no spike, no waiting.
            if ch_state.bad < IN_A_ROW && !(clipped && ch_state.clipped > 0) {
                return None;
            }
            let best = range_for(current, c, if clipped { swing } else { around });
            let why = if clipped {
                // How far past the end it goes cannot be told: two ranges wider, and
                // one more each time it is still too much. The position stays until the
                // signal can be seen, unless there is no wider range.
                let steps = (2 + ch_state.clipped as usize).min(3);
                ch_state.clipped += 1;
                let wider = (range + steps).min(volts.len() - 1).max(best);
                ch_state.too_fine = ch_state.too_fine.max(Some(range));
                if wider > range {
                    wanted.ch[c].volts_per_div = volts[wider];
                } else {
                    fit(wanted, c, wider, low, high, 0.0);
                }
                "clipped: wider"
            } else {
                fit(wanted, c, best.max(range), all_low, all_high, 0.0);
                if tall { "too tall: wider" } else { "off screen" }
            };
            if tall {
                ch_state.had = around;
            }
            // A signal that only had to be moved keeps its range.
            if clipped || tall {
                ch_state.settled = false;
                ch_state.quiet = false;
                // A closer look that went too far is still one: the channel has been
                // watched, so what is found after widening is measured briefly.
                ch_state.looking &= clipped;
            }
            return Some(why);
        }
        ch_state.bad = 0;
        ch_state.clipped = 0;
        ch_state.seen.add(now, low, high);
        if ch_state.quiet {
            let (low, high) = ch_state.seen.steady_span();
            if high - low > SIGNAL_BACK * ch.scale() {
                *ch_state = Channel::default();
                return Some("signal back");
            }
            return None;
        }
        if !ch_state.seen.full(now, if ch_state.looking { LOOK_FOR } else { SMALL_FOR }) {
            return None;
        }
        let (low, high) = ch_state.seen.span_without_odd();
        let swing = high - low;
        // Rounding to the converter's steps and noise add about two. A signal that
        // has been there has also to have become clearly less, or one at the very
        // limit would come and go.
        let none = swing - 2.0 * count < least && (ch_state.had == 0.0 || swing < 0.8 * ch_state.had);
        let unknown = ch_state.had == 0.0 && swing <= least + 4.0 * count;
        if none || unknown || swing <= NOISE_COUNTS * count {
            // Nothing that can be told from noise: the finest range that shows what the
            // input holds where the position puts it. The position stays. At a coarse
            // range that takes a closer look, or two.
            // Only the rounding of a coarse range is taken off: noise has to fit too.
            let trim = (1.5 * count - 1.5 * NOISE_PEAK * ch.scale()).max(0.0).min(swing / 2.0);
            let closer = range_showing(current, c, low + trim, high - trim)
                .map(|i| i.max(ch_state.too_fine.map_or(0, |t| t + 1)))
                .filter(|&i| i < range);
            if let Some(closer) = closer {
                ch_state.looking = true;
                wanted.ch[c].volts_per_div = volts[closer];
                return Some("closer look");
            }
            if none {
                ch_state.quiet = true;
                ch_state.settled = true;
                let (bottom, top) = (low / ch.vdiv() + ch.offset_div, high / ch.vdiv() + ch.offset_div);
                if bottom < -EDGE || top > EDGE {
                    wanted.ch[c].volts_per_div = volts[range_showing(current, c, low, high).unwrap_or(range)];
                }
                return Some("no signal");
            }
            return None;
        }
        if ch_state.looking && !ch_state.seen.full(now, MEASURE_FOR) {
            return None;
        }
        ch_state.too_fine = None;
        ch_state.had = swing;
        // The extremes of a coarse range are rounded outwards by about a step, which
        // must not choose a wider range or move the position.
        let best = range_for(current, c, swing - count);
        // The first decision also puts everything that was seen on screen: later only
        // two captures in a row would, which for a slower signal is a matter of luck.
        let beyond = low / ch.vdiv() + ch.offset_div < -EDGE || high / ch.vdiv() + ch.offset_div > EDGE;
        if !ch_state.settled && best <= range && beyond && swing / ch.vdiv() <= FITTED {
            ch_state.settled = true;
            fit(wanted, c, range, low, high, 0.0);
            return Some("off screen");
        }
        let pick = !ch_state.settled && best != range;
        let small = swing / ch.vdiv() < TOO_SMALL && best < range;
        ch_state.settled = true;
        if pick || small {
            fit(wanted, c, best, low, high, 2.0 * count);
            if wanted.ch[c] == ch {
                // The position knob cannot bring it on screen at a finer range.
                return None;
            }
            // After a closer look the next one stays short: the range was chosen by
            // what the coarser one showed.
            return Some(if small { "small: finer" } else { "best range" });
        }
        ch_state.looking = false;
        None
    }

    /// Following is paused (stopped, a single shot, something else using the scope):
    /// what was seen is out of date afterwards, what was decided is not. A channel no
    /// longer in `follow` is forgotten.
    pub fn rest(&mut self, follow: Follow) {
        for (c, channel) in self.channels.iter_mut().enumerate() {
            match channel {
                Some(state) if follow.ranges[c] => (state.seen, state.bad) = (Seen::default(), 0),
                _ => *channel = None,
            }
        }
        self.level = 0;
    }

    /// Look at a capture made with `current`; the settings to change to, if any.
    pub fn frame(&mut self, f: &Frame, current: &Settings, follow: Follow, now: Duration) -> Option<Settings> {
        // A channel that is not followed is forgotten: switched on again, it starts anew.
        for c in 0..MAX_CHANNELS {
            let ch = current.ch[c];
            if !follow.ranges[c] || !ch.on || ch.coupling == Coupling::GND {
                self.channels[c] = None;
            }
        }
        if f.rolling || f.settings != *current || !follow.any() {
            return None;
        }
        if self.settings.is_none_or(|(s, _)| s != *current) {
            // A change of ranges takes the relays a moment.
            let ranges = self.settings.is_some_and(|(s, _)| s.ch != current.ch);
            self.skip = if ranges { SKIP } else { 0 };
            self.changed = ranges;
            // What a channel has been seen to do, in volts, holds for its own range and
            // the timebase; the position, the level and the other channel leave it be.
            if let Some((before, _)) = self.settings {
                for c in 0..MAX_CHANNELS {
                    let moved = ChannelSettings { offset_div: before.ch[c].offset_div, ..current.ch[c] };
                    if (before.ch[c] != moved || before.time_per_div != current.time_per_div)
                        && let Some(state) = &mut self.channels[c]
                    {
                        state.seen = Seen::default();
                        state.bad = 0;
                    }
                }
            }
            self.settings = Some((*current, now));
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
        for c in 0..MAX_CHANNELS {
            let ch = current.ch[c];
            if !follow.ranges[c] || !ch.on || ch.coupling == Coupling::GND {
                continue;
            }
            let mut state = self.channels[c].take().unwrap_or_default();
            if let Some(why) = self.channel(&mut state, &mut wanted, c, now, f) {
                self.note(why, c, now, f, current, &wanted);
            }
            self.channels[c] = Some(state);
        }
        // Not while a range is about to change: the level is measured afterwards.
        let t = current.trigger;
        let mut moved = t;
        if follow.level && !t.external && wanted.ch == current.ch {
            let ch = current.ch[t.source];
            let d = f.unprocessed[t.source].as_ref().or(f.ch[t.source].as_ref());
            let least = (SMALLEST_SIGNAL * ch.scale()).max(LEVEL_SIGNAL * ch.vdiv());
            // Only by a capture that shows both levels itself.
            if let Some((_, _, false)) = extremes(f, t.source.index())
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
                        moved.level = low + 0.8 * swing;
                        moved.level2 = low + 0.2 * swing;
                    }
                } else if (t.level - (low + high) / 2.0).abs() > 0.2 * swing {
                    moved.level = (low + high) / 2.0;
                }
            }
        }
        self.level = if moved == t { 0 } else { self.level + 1 };
        if self.level >= IN_A_ROW {
            self.level = 0;
            wanted.trigger = moved;
            self.note("level moved", t.source.index(), now, f, current, &wanted);
        }
        wanted.fit();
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

    const RANGES: Follow = Follow { ranges: [true, true, false, false], level: false };

    fn on_screen(s: &Settings, low: f64, high: f64) -> (f64, f64) {
        let ch = &s.ch[0];
        (low / ch.vdiv() + ch.offset_div, high / ch.vdiv() + ch.offset_div)
    }

    /// The captures a second that `Pace` gives for captures that come every `seconds`.
    fn pace(mut s: Settings, seconds: f64, each: u64) -> Option<f64> {
        let mut pace = Pace::default();
        s.sanitize();
        (0..20).find_map(|i| {
            let f = Frame { seq: 100 + i * each, ..capture(&s, 0.0, 1.0) };
            pace.frame(&f, Duration::from_secs_f64(i as f64 * seconds))
        })
    }

    #[test]
    fn only_a_scope_that_is_slow_itself_is_called_slow() {
        let s = Settings::default();
        // The VDS1022, and a Rigol DS1000Z with two channels.
        assert_eq!(pace(s, 1.0 / 34.0, 1), None);
        let slow = pace(s, 0.5, 1).unwrap();
        assert!((slow - 2.0).abs() < 1e-6, "{slow}");
        // Captures the window did not get to draw were made all the same.
        assert_eq!(pace(s, 0.5, 10), None);
        // A screen that takes a second to fill, a holdoff, and waiting for a trigger.
        assert_eq!(pace(Settings { time_per_div: 0.1, ..s }, 1.5, 1), None);
        let mut waiting = s;
        waiting.trigger.holdoff = 1.0;
        assert_eq!(pace(waiting, 1.1, 1), None);
        waiting = s;
        waiting.trigger.mode = TrigMode::Normal;
        assert_eq!(pace(waiting, 5.0, 1), None);
    }

    #[test]
    fn a_signal_that_outgrows_the_screen_gets_a_wider_range() {
        let mut s = Settings::default();
        (s.ch[0].volts_per_div, s.ch[0].offset_div) = (0.1, 0.0); // 100 mV/div
        let (found, changes) = settle(s, RANGES, -2.0, 5.0);
        let (bottom, top) = on_screen(&found, -2.0, 5.0);
        assert!(bottom >= -4.0 && top <= 4.0 && top - bottom >= 2.0, "{bottom} {top}");
        assert!(changes <= 4, "{changes}");
    }

    #[test]
    fn a_small_signal_gets_a_finer_range_but_noise_does_not() {
        let mut s = Settings::default();
        (s.ch[0].volts_per_div, s.ch[0].offset_div) = (5.0, 0.0); // 5 V/div
        let (found, changes) = settle(s, RANGES, 0.0, 0.5);
        // 0.5 V is under three converter steps here, which could be noise: a closer
        // look first, with the position left alone.
        assert_eq!(found.ch[0].volts_per_div, 0.1);
        assert!(changes <= 3, "{changes}");
        let (bottom, top) = on_screen(&found, 0.0, 0.5);
        assert!(bottom >= -4.0 && top <= 4.0, "{bottom} {top}");
        // Noise is not followed up or down, but a channel that has had nothing else
        // goes to its finest range once, to show it, and stays there.
        let (quiet, changes) = settle(s, RANGES, 0.0, 0.01);
        assert_eq!((quiet.range(0), changes), (0, 1));
        // Overshoot that takes a square wave past two divisions does not keep it there.
        s.ch[0].volts_per_div = 2.0;
        assert_eq!(settle(s, RANGES, -0.4, 3.9).0.range(0), 7);
        // A signal that fits stays as it is, and so does one nothing is asked about.
        s.ch[0].volts_per_div = 1.0;
        assert_eq!(settle(s, RANGES, 0.0, 3.3).1, 0);
        assert_eq!(settle(s, Follow::default(), -20.0, 20.0).1, 0);
    }

    /// What was measured in volts still holds after only the position moved.
    #[test]
    fn a_moved_position_does_not_start_the_wait_again() {
        let mut s = Settings::default();
        (s.ch[0].volts_per_div, s.ch[0].offset_div) = (0.02, -2.0); // 20 mV/div
        let mut auto = AutoRange::default();
        for n in 0..60u64 {
            if n == 30 {
                s.ch[0].offset_div = -1.8;
            }
            let now = Duration::from_millis(100 + n * 30);
            if let Some(next) = auto.frame(&capture(&s, -0.022, 0.018), &s, RANGES, now) {
                s = next;
            }
        }
        // 40 mV is two divisions: finer 1.2 s after the start, not after the move.
        assert_eq!(s.ch[0].volts_per_div, 0.01);
    }

    /// As seen on the bench: at 5 V/div 80 mV of hum reads as three converter steps
    /// around 0 V, the closer look goes to 10 mV/div and clips. Still done in time.
    #[test]
    fn a_closer_look_that_clips_is_recovered_from_in_time() {
        let mut s = Settings::default();
        (s.ch[0].volts_per_div, s.ch[0].offset_div) = (5.0, -3.5);
        let mut auto = AutoRange::default();
        let (mut last, mut had) = (0, vec![]);
        for n in 0..200u64 {
            let at = n * 60; // 2 ms/div
            let swing = if s.ch[0].volts_per_div == 5.0 { 0.3 } else { 0.04 };
            if let Some(next) = auto.frame(&capture(&s, -swing, swing), &s, RANGES, Duration::from_millis(100 + at)) {
                s = next;
                last = at;
                had.push((at, s.range(0), s.ch[0].offset_div));
            }
        }
        // 80 mV is four divisions at 20 mV/div.
        assert!(s.ch[0].volts_per_div == 0.02 && last <= 3000, "{had:?}");
    }

    /// One capture disturbed on the way (a relay of the other channel), though still on
    /// screen, does not choose the range.
    #[test]
    fn one_odd_capture_does_not_choose_the_range() {
        let mut s = Settings::default();
        (s.ch[0].volts_per_div, s.ch[0].offset_div) = (1.0, -3.5); // 1 V/div
        let mut auto = AutoRange::default();
        for n in 0..100u64 {
            let (low, high) = if n == 20 { (-0.45, 4.9) } else { (0.0, 3.3) };
            let now = Duration::from_millis(100 + n * 30);
            let next = auto.frame(&capture(&s, low, high), &s, RANGES, now);
            assert_eq!(next, None, "at {n}");
        }
    }

    #[test]
    fn a_signal_off_the_screen_is_moved_back() {
        let mut s = Settings::default();
        (s.ch[0].volts_per_div, s.ch[0].offset_div) = (1.0, 3.0); // 1 V/div, 0 V high up
        let (found, _) = settle(s, RANGES, 0.0, 3.3);
        let (bottom, top) = on_screen(&found, 0.0, 3.3);
        assert!(bottom >= -4.0 && top <= 4.0, "{bottom} {top}");
        assert_eq!(found.ch[0].volts_per_div, 1.0);
    }

    #[test]
    fn the_trigger_level_follows_the_signal() {
        let follow = Follow { ranges: [false; MAX_CHANNELS], level: true };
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
        (s.ch[0].volts_per_div, s.ch[0].offset_div) = (5.0, -1.5); // 5 V/div
        // A signal about 0 V: a finer range, and the position as it was.
        let (found, _) = settle(s, RANGES, -0.4, 0.4);
        assert!(found.ch[0].volts_per_div < 5.0);
        assert_eq!(found.ch[0].offset_div, -1.5);
        // One that would leave the screen there moves only as far as it must.
        s.ch[0].offset_div = 3.0;
        let (found, _) = settle(s, RANGES, -0.4, 0.4);
        let (bottom, top) = on_screen(&found, -0.4, 0.4);
        assert!(found.ch[0].volts_per_div < 5.0 && bottom >= -4.0 && top <= 4.0 && top > 3.8, "{bottom} {top}");
    }

    /// The finer range is decided by the signal's size now, not by the largest it had.
    #[test]
    fn a_signal_turned_down_is_followed_soon() {
        let mut s = Settings::default();
        (s.ch[0].volts_per_div, s.ch[0].offset_div) = (1.0, 0.0); // 1 V/div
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
        assert_eq!(s.ch[0].volts_per_div, 1.0);
        feed(&mut s, 0.4, 2); // turned down: finer within a window and a bit
        assert!(s.ch[0].volts_per_div < 1.0, "{}", s.range(0));
    }

    /// A channel with nothing on it goes to its finest range once, then is left alone.
    #[test]
    fn a_quiet_channel_shows_its_noise_once() {
        let mut s = Settings::default();
        (s.ch[0].volts_per_div, s.ch[0].offset_div) = (1.0, 0.5);
        let mut auto = AutoRange::default();
        let mut got = vec![];
        for n in 0..100u64 {
            let now = Duration::from_millis(100 + n * 100);
            if let Some(next) = auto.frame(&capture(&s, 0.0, 0.01), &s, RANGES, now) {
                s = next;
                got.push((n, s.range(0), s.ch[0].offset_div));
            }
            if n == 60 {
                s.ch[0].volts_per_div = 0.5; // the operator picks a range by hand
            }
        }
        // Once, after the wait, and the position as it was.
        assert_eq!(got.len(), 1, "{got:?}");
        assert!(got[0].0 >= 11 && got[0].1 == 0 && got[0].2 == 0.5, "{got:?}");
        assert_eq!(s.ch[0].volts_per_div, 0.5);
        // A signal and then none again: asked again.
        for n in 100..200u64 {
            let now = Duration::from_millis(100 + n * 100);
            let (low, high) = if n < 110 { (0.0, 1.0) } else { (0.0, 0.01) };
            if let Some(next) = auto.frame(&capture(&s, low, high), &s, RANGES, now) {
                s = next;
            }
        }
        assert_eq!(s.ch[0].volts_per_div, 0.005);
    }

    /// Overloaded again and again, the range widens faster each time.
    #[test]
    fn a_signal_that_overloads_again_widens_the_range_faster() {
        let mut s = Settings::default();
        (s.ch[0].volts_per_div, s.ch[0].offset_div) = (0.005, 0.0); // 5 mV/div
        let mut auto = AutoRange::default();
        let mut idx = vec![];
        for n in 0..40u64 {
            let now = Duration::from_millis(100 + n * 400);
            if let Some(next) = auto.frame(&capture(&s, 0.0, 3.3), &s, RANGES, now) {
                s = next;
                idx.push(s.range(0));
            }
        }
        // From 5 mV/div in steps of 2, 3 and 3 ranges, then back to 1 V/div (index 7,
        // where 3.3 V fits); steps of 2 would take one more.
        assert_eq!(idx, [2, 5, 8, 7], "{idx:?}");
    }
}
