//! Auto set: find the voltage range, timebase and trigger level for whatever is on
//! the inputs, by looking at a series of captures.
//!
//! 1. Widest ranges, slow timebase: roughly where each signal sits.
//! 2. Fitted ranges: how large it really is.
//! 3. Timebases from fast to slow until two periods fit on the screen. Going in that
//!    direction means a fast signal is never mistaken for a slow (aliased) one.

use crate::settings::Chan;
use crate::settings::MAX_CHANNELS;
use std::time::Duration;

use crate::acquisition::Frame;
use crate::analysis::{min_swing, overloaded};
use crate::measure::{self, ChanMeas};
use crate::settings::{Acquire, HDIVS, HOLDOFF_RANGE, Settings, Slope, TrigKind, TrigMode, VDIVS};

/// Timebase used to find the voltage ranges: 100 ms of signal.
const RANGE_TDIV: f64 = 10e-3;
/// Second try for slow signals: 1 s.
const SLOW_RANGE_TDIV: f64 = 100e-3;
/// First timebase of the frequency search.
const FIRST_TDIV: f64 = 100e-9;
/// Slowest timebase auto set goes to: roll mode would take far too long.
const LAST_TDIV: f64 = 200e-3;
/// Extra seconds to wait after switching input ranges.
const RELAY_SETTLE: f64 = 0.3;
/// Frames to skip after a change: the scope may still hand out an older capture.
const SKIP: u32 = 2;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Phase {
    Coarse,
    Fine,
    Search,
    Confirm,
}

pub struct AutoSet {
    phase: Phase,
    /// The settings to restore on cancel.
    pub original: Settings,
    /// The settings captures must be taken with right now.
    pub wanted: Settings,
    /// Take small spiky traces beside a much larger signal for crosstalk (on unless
    /// the user switched it off).
    pub ignore_crosstalk: bool,
    since: Duration,
    skip: u32,
    /// The last change switched input ranges, which takes the relays a moment.
    ranges_changed: bool,
    /// Ranges of the settings applied last.
    applied: [f64; MAX_CHANNELS],
    /// Signal size found in `Fine`, per channel.
    swing: [Option<ChanMeas>; MAX_CHANNELS],
}

pub enum Step {
    /// Keep waiting for captures.
    Wait,
    /// Use these settings and keep going.
    Apply(Settings),
    /// Finished: the settings to keep and what was found.
    Done(Settings, String),
}

impl AutoSet {
    /// `now` is any steadily increasing clock.
    pub fn start(current: Settings, now: Duration) -> AutoSet {
        let mut s = current;
        s.running = true;
        s.trigger.mode = TrigMode::Auto;
        (s.trigger.external, s.trigger.alternate) = (false, false);
        s.trigger.slope = Slope::Rising;
        s.trigger.kind = TrigKind::Edge;
        s.trigger.holdoff = *HOLDOFF_RANGE.start();
        s.time_per_div = s.limits.time_at_least(RANGE_TDIV);
        s.hpos = 0.5;
        // Peaks would make the noise of an idle input look larger.
        s.acquire = Acquire::Sample;
        let channels = s.channels();
        for (c, ch) in s.ch.iter_mut().enumerate() {
            if ch.coupling == crate::settings::Coupling::GND {
                ch.coupling = crate::settings::Coupling::DC;
            }
            // Nothing to look at with every channel off.
            ch.on |= c < channels && !current.ch.iter().any(|c| c.on);
        }
        // The trigger must sit on a channel that is on.
        if !s.ch[s.trigger.source].on
            && let Some(on) = s.ch.iter().position(|c| c.on)
        {
            s.trigger.source = Chan::of(on);
        }
        let mut auto = AutoSet {
            phase: Phase::Coarse,
            original: current,
            wanted: s,
            ignore_crosstalk: true,
            since: now,
            skip: SKIP,
            swing: Default::default(),
            ranges_changed: true,
            applied: [0.0; MAX_CHANNELS],
        };
        auto.widest_ranges();
        auto.wanted.fit();
        auto.applied = auto.wanted.ch.map(|c| c.volts_per_div);
        auto
    }

    fn widest_ranges(&mut self) {
        for ch in &mut self.wanted.ch {
            ch.volts_per_div = self.wanted.limits.widest();
            ch.offset_div = 0.0;
        }
    }

    /// When to give up: captures stopped coming.
    pub fn deadline(&self) -> Duration {
        self.since + Duration::from_secs(10) + Duration::from_secs_f64(HDIVS * self.wanted.tdiv() * 4.0)
    }

    /// Look at a new capture.
    pub fn frame(&mut self, f: &Frame, now: Duration) -> Step {
        // Only captures taken with the current settings count.
        if f.settings.ch != self.wanted.ch || f.settings.time_per_div != self.wanted.time_per_div {
            return Step::Wait;
        }
        let relays = if self.ranges_changed { RELAY_SETTLE } else { 0.0 };
        let settle = Duration::from_secs_f64(HDIVS * self.wanted.tdiv() * 1.2 + 0.05 + relays);
        if self.skip > 0 || now.saturating_sub(self.since) < settle {
            self.skip = self.skip.saturating_sub(1);
            return Step::Wait;
        }
        let s = self.wanted;
        let read: [Option<ChanMeas>; MAX_CHANNELS] = std::array::from_fn(|c| {
            let d = f.ch[c].as_ref()?;
            let r = f.range(s.t_left(), s.t_right(), d.len());
            measure::measure_pairs(&d[r], 0.0, f.dt, min_swing(&s, c), f.settings.peak())
        });
        // A fast signal looks smaller than it is while it is sampled slowly: a channel
        // that turns out to leave its range gets a wider one, and the step is repeated.
        if matches!(self.phase, Phase::Search | Phase::Confirm) && self.widen_clipped(f, &read) {
            return self.next(self.phase, now);
        }
        match self.phase {
            Phase::Coarse => {
                self.fit(&read, [false; MAX_CHANNELS], false);
                self.next(Phase::Fine, now)
            }
            Phase::Fine => {
                self.swing = std::array::from_fn(|c| {
                    read[c].filter(|m| m.vpp >= min_swing(&s, c) && is_signal(m, s.ch[c].scale()))
                });
                // What a channel picks up from the other one is not a signal of its own.
                let picked_up: [bool; MAX_CHANNELS] = std::array::from_fn(|c| {
                    let (Some(m), Some(d)) = (self.swing[c], f.ch[c].as_ref()) else {
                        return false;
                    };
                    let size = |m: ChanMeas, c: usize| m.vpp / s.ch[c].scale();
                    // The biggest of the other channels is the one that could leak in.
                    let Some(other) = (0..MAX_CHANNELS)
                        .filter(|&o| o != c)
                        .filter_map(|o| self.swing[o].map(|m| size(m, o)))
                        .max_by(f64::total_cmp)
                    else {
                        return false;
                    };
                    self.ignore_crosstalk
                        && size(m, c) < other * CROSSTALK_SIZE
                        && spiky(&d[f.range(s.t_left(), s.t_right(), d.len())], m.vpp)
                });
                self.swing = std::array::from_fn(|c| self.swing[c].filter(|_| !picked_up[c]));
                self.fit(&read, picked_up, true);
                if self.swing.iter().all(Option::is_none) {
                    // A slow signal may just not have changed yet: look longer, once.
                    let slow = s.limits.time_at_least(SLOW_RANGE_TDIV);
                    if s.time_per_div < slow {
                        self.widest_ranges();
                        self.wanted.time_per_div = slow;
                        return self.next(Phase::Coarse, now);
                    }
                    // Nothing to set up: leave the controls as they were.
                    return Step::Done(self.original, "No changing signal found.".into());
                }
                let src = self.wanted.trigger.source;
                if self.swing[src].is_none()
                    && let Some(with) = self.swing.iter().position(Option::is_some)
                {
                    self.wanted.trigger.source = Chan::of(with);
                }
                let m = self.swing[self.wanted.trigger.source].unwrap_or_default();
                self.wanted.trigger.level = (m.states.0 + m.states.1) / 2.0;
                self.wanted.time_per_div = s.limits.time_at_least(FIRST_TDIV);
                self.next(Phase::Search, now)
            }
            Phase::Search => {
                let src = s.trigger.source;
                let full = self.swing[src].unwrap_or_default();
                // Noise on a flat stretch must not count as periods.
                // The average spacing, steady or not (agreed 2026-12-08): only a rough time
                // scale is wanted, and serial data has no steady period at any timebase.
                let period = read[src].filter(|m| m.vpp >= full.vpp * 0.5).and_then(|m| m.spacing);
                if let Some(p) = period {
                    // About three periods across the screen.
                    self.wanted.time_per_div = s.limits.time_at_least((3.0 * p / HDIVS).min(LAST_TDIV));
                    return self.next(Phase::Confirm, now);
                }
                if s.time_per_div >= s.limits.time_at_least(LAST_TDIV) {
                    self.wanted.time_per_div = s.limits.time_at_least(RANGE_TDIV);
                    return self.finish("The signal does not repeat often enough to lock the timebase.".into());
                }
                self.wanted.time_per_div = s.limits.time_at_least((s.tdiv() * 4.0).min(LAST_TDIV));
                self.next(Phase::Search, now)
            }
            Phase::Confirm => {
                let src = s.trigger.source;
                let found = read[src].and_then(|m| m.freq);
                let text = match found {
                    Some(hz) => format!("Locked to CH{} at {}.", src.index() + 1, crate::settings::fmt_si(hz, "Hz")),
                    None => format!("Set up for the signal on CH{}.", src.index() + 1),
                };
                self.finish(text)
            }
        }
    }

    /// Move channels that leave their range to a wider one. Says whether any moved.
    fn widen_clipped(&mut self, f: &Frame, read: &[Option<ChanMeas>; MAX_CHANNELS]) -> bool {
        let s = self.wanted;
        let mut moved = false;
        for c in 0..MAX_CHANNELS {
            let Some(mut m) = read[c] else { continue };
            // The converter reaches a division further than the screen does.
            let (vdiv, offset) = (s.ch[c].vdiv(), s.ch[c].offset_div);
            let off_screen = m.vmax / vdiv + offset > VDIVS / 2.0 || m.vmin / vdiv + offset < -VDIVS / 2.0;
            let widest = s.ch[c].volts_per_div >= s.limits.widest();
            if widest || !(off_screen || overloaded(f, c, s.t_left(), s.t_right())) {
                continue;
            }
            // What was seen of this channel before counts too.
            if let Some(seen) = self.swing[c] {
                (m.vmax, m.vmin) = (m.vmax.max(seen.vmax), m.vmin.min(seen.vmin));
                m.states = (m.states.0.min(seen.states.0), m.states.1.max(seen.states.1));
                m.vpp = m.vmax - m.vmin;
                self.swing[c] = Some(ChanMeas { vmax: m.vmax, vmin: m.vmin, vpp: m.vpp, states: m.states, ..seen });
            }
            self.place(c, &m, s.range(c) + 1);
            if self.swing[c].is_some() && s.trigger.source.index() == c {
                self.wanted.trigger.level = (m.states.0 + m.states.1) / 2.0;
            }
            moved = true;
        }
        moved
    }

    /// The channels that are on, and so share the screen.
    fn lanes(&self) -> Vec<usize> {
        (0..MAX_CHANNELS).filter(|&c| self.wanted.ch[c].on).collect()
    }

    /// Give each channel its own band of the screen and pick the range that fits.
    fn fit(&mut self, read: &[Option<ChanMeas>; MAX_CHANNELS], flat: [bool; MAX_CHANNELS], final_fit: bool) {
        let n = self.lanes().len().max(1) as f64;
        let volts = self.wanted.limits.volts();
        let widest = volts.len() - 1;
        for c in self.lanes() {
            let scale = self.wanted.ch[c].scale();
            let Some(m) = read[c] else { continue };
            let band = VDIVS / n * 0.75;
            let fitting = volts.iter().position(|&v| m.vpp / (v * scale) <= band).unwrap_or(widest);
            let at_least = |v_min: f64| volts.iter().position(|&v| v >= v_min).unwrap_or(widest);
            let idx = if !final_fit {
                // The widest range is too coarse to see small signals: don't zoom in
                // further than needed to find them, or noise looks like a signal.
                fitting.max(at_least(SMALLEST_SEARCH_RANGE))
            } else if is_signal(&m, scale) && !flat[c] {
                fitting
            } else {
                // A flat input is shown at a normal range.
                at_least(1.0).max(fitting)
            };
            self.place(c, &m, idx);
        }
    }

    /// Put a channel's trace in its band, at range `idx` or the first wider one that
    /// can show it.
    fn place(&mut self, c: usize, m: &ChanMeas, idx: usize) {
        let lanes = self.lanes();
        let n = lanes.len().max(1) as f64;
        let k = lanes.iter().position(|&l| l == c).unwrap_or(0);
        let mut centre = VDIVS / 2.0 - (k as f64 + 0.5) * VDIVS / n;
        let limits = self.wanted.limits;
        let volts = limits.volts();
        let ch = &mut self.wanted.ch[c];
        let scale = ch.scale();
        let middle = (m.vmax + m.vmin) / 2.0;
        // Where the signal's middle may go: anywhere that keeps it on screen (a tall
        // signal may use more than its band) and that the position knob reaches.
        let places = |v: f64| {
            let room = (VDIVS / 2.0 - 0.1 - m.vpp / (v * scale) / 2.0).max(0.0);
            let level = middle / (v * scale);
            let reach = limits.position(v);
            let (lo, hi) = ((level - reach).max(-room), (level + reach).min(room));
            (lo <= hi).then_some((lo, hi))
        };
        let widest = volts.len() - 1;
        let range = volts[(idx..=widest).find(|&i| places(volts[i]).is_some()).unwrap_or(widest)];
        if let Some((lo, hi)) = places(range) {
            centre = centre.clamp(lo, hi);
        }
        ch.volts_per_div = range;
        let reach = limits.position(range);
        ch.offset_div = (centre - middle / ch.vdiv()).clamp(-reach, reach);
    }

    fn next(&mut self, phase: Phase, now: Duration) -> Step {
        self.phase = phase;
        self.since = now;
        self.skip = SKIP;
        let ranges = self.wanted.ch.map(|c| c.volts_per_div);
        self.ranges_changed = ranges != self.applied;
        self.applied = ranges;
        Step::Apply(self.wanted)
    }

    fn finish(&mut self, text: String) -> Step {
        let mut s = self.wanted;
        s.hpos = self.original.hpos;
        s.source = self.original.source;
        s.acquire = self.original.acquire;
        for c in 0..MAX_CHANNELS {
            s.ch[c].on = self.original.ch[c].on || (!self.original.ch[0].on && !self.original.ch[1].on);
        }
        Step::Done(s, text)
    }
}

/// Volts per division at the input of the closest look taken before it is known
/// whether there is a signal at all.
const SMALLEST_SEARCH_RANGE: f64 = 0.05;
/// Smallest swing in volts at the input that auto set treats as a signal.
const SMALLEST_SIGNAL: f64 = 0.03;
/// A spiky trace this much smaller than the other channel's is taken to be crosstalk
/// from it (3.3 V squares on one probe leave up to 0.4 V on an idle one).
const CROSSTALK_SIZE: f64 = 0.2;

/// Whether the trace rests nearly all the time: but for one sample in twenty at each
/// end it stays within a part of its swing.
pub(crate) fn spiky(d: &[f32], vpp: f64) -> bool {
    let mut sorted = d.to_vec();
    sorted.sort_by(f32::total_cmp);
    let edge = sorted.len() / 20;
    match (sorted.get(edge), sorted.get(sorted.len().saturating_sub(edge + 1))) {
        (Some(&low), Some(&high)) => ((high - low) as f64) < vpp * 0.4,
        _ => false,
    }
}

fn is_signal(m: &ChanMeas, scale: f64) -> bool {
    m.vpp >= SMALLEST_SIGNAL * scale
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::acquisition::SourceKind;
    use crate::settings::COUNTS_PER_DIV;

    #[derive(Clone, Copy)]
    struct Wave {
        freq: f64,
        low: f64,
        high: f64,
    }

    /// What the scope would capture: a square wave with a little noise, sampled,
    /// offset and clipped by the 8-bit converter.
    fn capture(s: &Settings, waves: [Option<Wave>; MAX_CHANNELS], shot: u32) -> Frame {
        let dt = 1.0 / s.sample_rate();
        let n = s.screen_samples();
        let ch = std::array::from_fn(|c| {
            s.ch[c].on.then(|| {
                let cs = &s.ch[c];
                let step = cs.vdiv() / COUNTS_PER_DIV;
                (0..n)
                    .map(|i| {
                        let t = i as f64 * dt + shot as f64 * 0.000_137;
                        let noise = ((i * 7919 + shot as usize) % 3) as f64 * 0.002 * cs.scale();
                        let v = waves[c]
                            .map_or(0.0, |w| if (t * w.freq).rem_euclid(1.0) < 0.5 { w.high } else { w.low })
                            + noise;
                        let pos = cs.offset_div * COUNTS_PER_DIV;
                        let counts = (v / step + pos).round().clamp(-128.0, 127.0);
                        ((counts - pos) * step) as f32
                    })
                    .collect()
            })
        });
        Frame {
            dt,
            t0: s.t_left(),
            ch,
            hw_freq: Default::default(),
            triggered: true,
            rolling: false,
            source: SourceKind::Demo,
            seq: shot as u64,
            time: 0.0,
            settings: *s,
            unprocessed: Default::default(),
            overload: [false; MAX_CHANNELS],
        }
    }

    fn run(waves: [Option<Wave>; MAX_CHANNELS], start: Settings) -> (Settings, String, Duration) {
        let mut now = Duration::ZERO;
        let mut auto = AutoSet::start(start, now);
        let mut s = auto.wanted;
        for shot in 0..2000 {
            now += Duration::from_secs_f64((HDIVS * s.tdiv()).max(0.025));
            match auto.frame(&capture(&s, waves, shot), now) {
                Step::Wait => {}
                Step::Apply(next) => s = next,
                Step::Done(done, text) => return (done, text, now),
            }
        }
        panic!("auto set never finished");
    }

    /// The signal fits its band and about two to eight periods are on screen.
    fn check(s: &Settings, c: usize, w: Wave) {
        let cs = &s.ch[c];
        let (lo, hi) = (w.low / cs.vdiv() + cs.offset_div, w.high / cs.vdiv() + cs.offset_div);
        assert!(lo > -4.0 && hi < 4.0, "CH{} off screen: {lo:.2}..{hi:.2} div at {}", c + 1, cs.vdiv());
        assert!(hi - lo > 0.9, "CH{} too small: {:.2} div", c + 1, hi - lo);
        assert!((s.trigger.level - (w.low + w.high) / 2.0).abs() < (w.high - w.low) * 0.2);
        let periods = w.freq * HDIVS * s.tdiv();
        assert!((1.9..=8.0).contains(&periods), "{periods} periods of {} Hz on screen", w.freq);
    }

    #[test]
    fn locks_from_slow_to_fast_signals() {
        for freq in [2.0, 50.0, 1_000.0, 33_000.0, 1e6, 8e6] {
            let w = Wave { freq, low: 0.0, high: 3.3 };
            let (s, text, took) = run([Some(w), None, None, None], Settings::default());
            check(&s, 0, w);
            assert!(text.starts_with("Locked to CH1"), "{freq}: {text}");
            assert!(took < Duration::from_secs(20), "{freq} Hz took {took:?}");
        }
    }

    #[test]
    fn small_large_and_offset_signals() {
        for (low, high) in [(0.0, 0.1), (-12.0, 12.0), (3.0, 3.6), (-5.0, -4.0)] {
            let w = Wave { freq: 1_000.0, low, high };
            let (s, _, _) = run([Some(w), None, None, None], Settings::default());
            check(&s, 0, w);
        }
    }

    #[test]
    fn moves_the_trigger_to_the_channel_with_a_signal() {
        let w = Wave { freq: 2_000.0, low: 0.0, high: 2.0 };
        let (s, text, _) = run([None, Some(w), None, None], Settings::default());
        assert_eq!(s.trigger.source, Chan::CH2, "{text}");
        check(&s, 1, w);
    }

    #[test]
    fn looks_with_plain_samples_and_gives_the_choice_back() {
        let start = Settings { acquire: Acquire::Peak, ..Settings::default() };
        assert_eq!(AutoSet::start(start, Duration::ZERO).wanted.acquire, Acquire::Sample);
        let w = Wave { freq: 1_000.0, low: 0.0, high: 3.3 };
        let (s, _, _) = run([Some(w), None, None, None], start);
        assert_eq!(s.acquire, Acquire::Peak);
    }

    #[test]
    fn two_channels_get_their_own_half() {
        let a = Wave { freq: 1_000.0, low: 0.0, high: 3.3 };
        let b = Wave { freq: 1_000.0, low: 0.0, high: 1.0 };
        let (s, _, _) = run([Some(a), Some(b), None, None], Settings::default());
        check(&s, 0, a);
        assert!(s.ch[0].offset_div + 1.6 / s.ch[0].vdiv() > s.ch[1].offset_div + 0.5 / s.ch[1].vdiv());
    }

    /// A capture with something else put on one channel.
    fn run_with(
        start: Settings,
        ignore_crosstalk: bool,
        waves: [Option<Wave>; MAX_CHANNELS],
        change: impl Fn(&Settings, &mut Frame),
    ) -> (Settings, String) {
        let mut now = Duration::ZERO;
        let mut auto = AutoSet::start(start, now);
        auto.ignore_crosstalk = ignore_crosstalk;
        let mut s = auto.wanted;
        for shot in 0..2000 {
            now += Duration::from_secs_f64((HDIVS * s.tdiv()).max(0.025));
            let mut f = capture(&s, waves, shot);
            change(&s, &mut f);
            match auto.frame(&f, now) {
                Step::Wait => {}
                Step::Apply(next) => s = next,
                Step::Done(done, text) => return (done, text),
            }
        }
        panic!("auto set never finished");
    }

    /// What the converter makes of `volts` on a channel.
    fn converted(s: &Settings, c: usize, volts: f64) -> f32 {
        let step = s.ch[c].vdiv() / COUNTS_PER_DIV;
        let pos = s.ch[c].offset_div * COUNTS_PER_DIV;
        (((volts / step + pos).round().clamp(-128.0, 127.0) - pos) * step) as f32
    }

    /// 3.3 V squares on CH2 and short spikes at their edges on CH1.
    fn spikes_beside_a_square(ignore_crosstalk: bool) -> (Settings, String) {
        let w = Wave { freq: 1_000.0, low: 0.0, high: 3.3 };
        run_with(Settings::default(), ignore_crosstalk, [None, Some(w), None, None], |s, f| {
            let (dt, t0) = (f.dt, f.t0);
            if let Some(d) = &mut f.ch[0] {
                for (i, v) in d.iter_mut().enumerate() {
                    let into = ((t0 + i as f64 * dt) * w.freq * 2.0).rem_euclid(1.0);
                    let spike = if into < 0.01 {
                        0.25
                    } else if into < 0.02 {
                        -0.15
                    } else {
                        0.0
                    };
                    *v = converted(s, 0, spike);
                }
            }
        })
    }

    #[test]
    fn crosstalk_on_an_idle_channel_is_not_a_signal() {
        let (s, text) = spikes_beside_a_square(true);
        assert_eq!(s.trigger.source, Chan::CH2, "{text}");
        assert!(s.ch[0].vdiv() >= 1.0, "{} V/div", s.ch[0].vdiv());
    }

    #[test]
    fn small_spikes_are_fitted_when_crosstalk_is_not_ignored() {
        let (s, text) = spikes_beside_a_square(false);
        assert!(s.ch[0].vdiv() < 1.0, "{} V/div, {text}", s.ch[0].vdiv());
    }

    /// The example in the manual: 3 V pulses on CH2, smaller ones at the same times on
    /// CH1. Says whether CH1 got a range of its own.
    #[test]
    fn the_manual_s_crosstalk_example() {
        let fitted = |volts: f64, duty: f64| {
            let big = Wave { freq: 1_000.0, low: 0.0, high: 3.0 };
            let (s, _) = run_with(Settings::default(), true, [None, Some(big), None, None], |s, f| {
                let (dt, t0) = (f.dt, f.t0);
                if let Some(d) = &mut f.ch[0] {
                    for (i, v) in d.iter_mut().enumerate() {
                        let into = ((t0 + i as f64 * dt) * big.freq).rem_euclid(1.0);
                        *v = converted(s, 0, if into < duty { volts } else { 0.0 });
                    }
                }
            });
            s.ch[0].vdiv() < 1.0
        };
        assert!(fitted(0.8, 0.02) && fitted(0.8, 0.5));
        assert!(fitted(0.5, 0.5));
        assert!(!fitted(0.5, 0.02));
    }

    #[test]
    fn a_small_signal_beside_a_large_one_is_still_fitted() {
        let a = Wave { freq: 1_000.0, low: 0.0, high: 0.2 };
        let b = Wave { freq: 1_000.0, low: 0.0, high: 3.3 };
        let (s, _, _) = run([Some(a), Some(b), None, None], Settings::default());
        assert_eq!(s.trigger.source, Chan::CH1);
        check(&s, 0, a);
        assert!(s.ch[1].vdiv() >= 1.0);
    }

    #[test]
    fn widens_a_channel_that_turns_out_to_clip() {
        let w = Wave { freq: 100_000.0, low: 0.0, high: 3.3 };
        // Sampled slowly, only the lower part of the swing happens to be caught.
        let (s, _) = run_with(Settings::default(), true, [Some(w), None, None, None], |s, f| {
            if s.tdiv() >= RANGE_TDIV * 0.99
                && let Some(d) = &mut f.ch[0]
            {
                for v in d.iter_mut() {
                    *v = v.min(0.4);
                }
            }
        });
        check(&s, 0, w);
    }

    #[test]
    fn reports_when_there_is_nothing() {
        let (s, text, _) = run(Default::default(), Settings::default());
        assert!(text.contains("No changing signal"));
        assert_eq!(s, Settings::default());
    }

    #[test]
    fn never_triggers_on_a_channel_that_is_off() {
        let mut start = Settings::default();
        start.ch[0].on = false;
        assert_eq!(AutoSet::start(start, Duration::ZERO).wanted.trigger.source, Chan::CH2);
    }

    #[test]
    fn ignores_captures_made_with_other_settings() {
        let mut auto = AutoSet::start(Settings::default(), Duration::ZERO);
        let old = capture(&Settings::default(), Default::default(), 0);
        for _ in 0..10 {
            assert!(matches!(auto.frame(&old, Duration::from_secs(60)), Step::Wait));
        }
    }
}
