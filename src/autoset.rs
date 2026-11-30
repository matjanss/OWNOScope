//! Auto set: find the voltage range, timebase and trigger level for whatever is on
//! the inputs, by looking at a series of captures.
//!
//! 1. Widest ranges, slow timebase: roughly where each signal sits.
//! 2. Fitted ranges: how large it really is.
//! 3. Timebases from fast to slow until two periods fit on the screen. Going in that
//!    direction means a fast signal is never mistaken for a slow (aliased) one.

use std::time::Duration;

use crate::acquisition::Frame;
use crate::analysis::min_swing;
use crate::measure::{self, ChanMeas};
use crate::settings::{Acquire, HDIVS, HOLDOFF_RANGE, Settings, Slope, TDIV, TrigKind, TrigMode, VDIV, VDIVS};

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
    since: Duration,
    skip: u32,
    /// The last change switched input ranges, which takes the relays a moment.
    ranges_changed: bool,
    /// Ranges of the settings applied last.
    applied: [usize; 2],
    /// Signal size found in `Fine`, per channel.
    swing: [Option<ChanMeas>; 2],
}

pub enum Step {
    /// Keep waiting for captures.
    Wait,
    /// Use these settings and keep going.
    Apply(Settings),
    /// Finished: the settings to keep and what was found.
    Done(Settings, String),
}

fn tdiv_at_least(seconds: f64) -> usize {
    TDIV.iter().position(|&t| t >= seconds * 0.999).unwrap_or(TDIV.len() - 1)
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
        s.tdiv_idx = tdiv_at_least(RANGE_TDIV);
        s.hpos = 0.5;
        // Peaks would make the noise of an idle input look larger.
        s.acquire = Acquire::Sample;
        for ch in &mut s.ch {
            if ch.coupling == crate::settings::Coupling::GND {
                ch.coupling = crate::settings::Coupling::DC;
            }
            // Nothing to look at with both channels off.
            ch.on |= !current.ch[0].on && !current.ch[1].on;
        }
        // The trigger must sit on a channel that is on.
        if !s.ch[s.trigger.source].on {
            s.trigger.source = 1 - s.trigger.source;
        }
        let mut auto = AutoSet {
            phase: Phase::Coarse,
            original: current,
            wanted: s,
            since: now,
            skip: SKIP,
            swing: [None, None],
            ranges_changed: true,
            applied: [0; 2],
        };
        auto.widest_ranges();
        auto.applied = auto.wanted.ch.map(|c| c.vdiv_idx);
        auto
    }

    fn widest_ranges(&mut self) {
        for ch in &mut self.wanted.ch {
            ch.vdiv_idx = VDIV.len() - 1;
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
        if f.settings.ch != self.wanted.ch || f.settings.tdiv_idx != self.wanted.tdiv_idx {
            return Step::Wait;
        }
        let relays = if self.ranges_changed { RELAY_SETTLE } else { 0.0 };
        let settle = Duration::from_secs_f64(HDIVS * self.wanted.tdiv() * 1.2 + 0.05 + relays);
        if self.skip > 0 || now.saturating_sub(self.since) < settle {
            self.skip = self.skip.saturating_sub(1);
            return Step::Wait;
        }
        let s = self.wanted;
        let read: [Option<ChanMeas>; 2] = std::array::from_fn(|c| {
            let d = f.ch[c].as_ref()?;
            let r = f.range(s.t_left(), s.t_right(), d.len());
            measure::measure(&d[r], 0.0, f.dt, min_swing(&s, c))
        });
        match self.phase {
            Phase::Coarse => {
                self.fit(&read, false);
                self.next(Phase::Fine, now)
            }
            Phase::Fine => {
                self.swing = std::array::from_fn(|c| {
                    read[c].filter(|m| m.vpp >= min_swing(&s, c) && is_signal(m, s.ch[c].scale()))
                });
                self.fit(&read, true);
                if self.swing.iter().all(Option::is_none) {
                    // A slow signal may just not have changed yet: look longer, once.
                    let slow = tdiv_at_least(SLOW_RANGE_TDIV);
                    if s.tdiv_idx < slow {
                        self.widest_ranges();
                        self.wanted.tdiv_idx = slow;
                        return self.next(Phase::Coarse, now);
                    }
                    // Nothing to set up: leave the controls as they were.
                    return Step::Done(self.original, "No changing signal found.".into());
                }
                let src = self.wanted.trigger.source;
                if self.swing[src].is_none() {
                    self.wanted.trigger.source = 1 - src;
                }
                let m = self.swing[self.wanted.trigger.source].unwrap_or_default();
                self.wanted.trigger.level = (m.vmax + m.vmin) / 2.0;
                self.wanted.tdiv_idx = tdiv_at_least(FIRST_TDIV);
                self.next(Phase::Search, now)
            }
            Phase::Search => {
                let src = s.trigger.source;
                let full = self.swing[src].unwrap_or_default();
                // Noise on a flat stretch must not count as periods.
                let period = read[src].filter(|m| m.vpp >= full.vpp * 0.5).and_then(|m| m.period);
                if let Some(p) = period {
                    // About three periods across the screen.
                    self.wanted.tdiv_idx = tdiv_at_least((3.0 * p / HDIVS).min(LAST_TDIV));
                    return self.next(Phase::Confirm, now);
                }
                if s.tdiv_idx >= tdiv_at_least(LAST_TDIV) {
                    self.wanted.tdiv_idx = tdiv_at_least(RANGE_TDIV);
                    return self.finish("The signal does not repeat often enough to lock the timebase.".into());
                }
                self.wanted.tdiv_idx = tdiv_at_least((s.tdiv() * 4.0).min(LAST_TDIV));
                self.next(Phase::Search, now)
            }
            Phase::Confirm => {
                let src = s.trigger.source;
                let found = read[src].and_then(|m| m.freq);
                let text = match found {
                    Some(hz) => format!("Locked to CH{} at {}.", src + 1, crate::settings::fmt_si(hz, "Hz")),
                    None => format!("Set up for the signal on CH{}.", src + 1),
                };
                self.finish(text)
            }
        }
    }

    /// Give each channel its own band of the screen and pick the range that fits.
    fn fit(&mut self, read: &[Option<ChanMeas>; 2], final_fit: bool) {
        let lanes: Vec<usize> = (0..2).filter(|&c| self.wanted.ch[c].on).collect();
        let n = lanes.len().max(1) as f64;
        for (k, &c) in lanes.iter().enumerate() {
            let mut centre = VDIVS / 2.0 - (k as f64 + 0.5) * VDIVS / n;
            let ch = &mut self.wanted.ch[c];
            let scale = ch.scale();
            let Some(m) = read[c] else { continue };
            let middle = (m.vmax + m.vmin) / 2.0;
            let band = VDIVS / n * 0.75;
            let fitting = VDIV.iter().position(|&v| m.vpp / (v * scale) <= band).unwrap_or(VDIV.len() - 1);
            let at_least = |v_min: f64| VDIV.iter().position(|&v| v >= v_min).unwrap_or(VDIV.len() - 1);
            let idx = if !final_fit {
                // The widest range is too coarse to see small signals: don't zoom in
                // further than needed to find them, or noise looks like a signal.
                fitting.max(at_least(SMALLEST_SEARCH_RANGE))
            } else if is_signal(&m, scale) {
                fitting
            } else {
                // A flat input is shown at a normal range.
                at_least(1.0)
            };
            // Where the signal's middle may go: anywhere that keeps it on screen (a tall
            // signal may use more than its band) and that the position knob reaches.
            let places = |v: f64| {
                let room = (VDIVS / 2.0 - 0.1 - m.vpp / (v * scale) / 2.0).max(0.0);
                let level = middle / (v * scale);
                let (lo, hi) = ((level - 4.0).max(-room), (level + 4.0).min(room));
                (lo <= hi).then_some((lo, hi))
            };
            let idx = (idx..VDIV.len()).find(|&i| places(VDIV[i]).is_some()).unwrap_or(VDIV.len() - 1);
            if let Some((lo, hi)) = places(VDIV[idx]) {
                centre = centre.clamp(lo, hi);
            }
            ch.vdiv_idx = idx;
            ch.offset_div = (centre - middle / ch.vdiv()).clamp(-4.0, 4.0);
        }
    }

    fn next(&mut self, phase: Phase, now: Duration) -> Step {
        self.phase = phase;
        self.since = now;
        self.skip = SKIP;
        let ranges = self.wanted.ch.map(|c| c.vdiv_idx);
        self.ranges_changed = ranges != self.applied;
        self.applied = ranges;
        Step::Apply(self.wanted)
    }

    fn finish(&mut self, text: String) -> Step {
        let mut s = self.wanted;
        s.hpos = self.original.hpos;
        s.source = self.original.source;
        s.acquire = self.original.acquire;
        for c in 0..2 {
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
    fn capture(s: &Settings, waves: [Option<Wave>; 2], shot: u32) -> Frame {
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
            hw_freq: [None, None],
            triggered: true,
            rolling: false,
            source: SourceKind::Demo,
            seq: shot as u64,
            time: 0.0,
            settings: *s,
            unprocessed: [None, None],
            overload: [false; 2],
        }
    }

    fn run(waves: [Option<Wave>; 2], start: Settings) -> (Settings, String, Duration) {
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
            let (s, text, took) = run([Some(w), None], Settings::default());
            check(&s, 0, w);
            assert!(text.starts_with("Locked to CH1"), "{freq}: {text}");
            assert!(took < Duration::from_secs(20), "{freq} Hz took {took:?}");
        }
    }

    #[test]
    fn small_large_and_offset_signals() {
        for (low, high) in [(0.0, 0.1), (-12.0, 12.0), (3.0, 3.6), (-5.0, -4.0)] {
            let w = Wave { freq: 1_000.0, low, high };
            let (s, _, _) = run([Some(w), None], Settings::default());
            check(&s, 0, w);
        }
    }

    #[test]
    fn moves_the_trigger_to_the_channel_with_a_signal() {
        let w = Wave { freq: 2_000.0, low: 0.0, high: 2.0 };
        let (s, text, _) = run([None, Some(w)], Settings::default());
        assert_eq!(s.trigger.source, 1, "{text}");
        check(&s, 1, w);
    }

    #[test]
    fn looks_with_plain_samples_and_gives_the_choice_back() {
        let start = Settings { acquire: Acquire::Peak, ..Settings::default() };
        assert_eq!(AutoSet::start(start, Duration::ZERO).wanted.acquire, Acquire::Sample);
        let w = Wave { freq: 1_000.0, low: 0.0, high: 3.3 };
        let (s, _, _) = run([Some(w), None], start);
        assert_eq!(s.acquire, Acquire::Peak);
    }

    #[test]
    fn two_channels_get_their_own_half() {
        let a = Wave { freq: 1_000.0, low: 0.0, high: 3.3 };
        let b = Wave { freq: 1_000.0, low: 0.0, high: 1.0 };
        let (s, _, _) = run([Some(a), Some(b)], Settings::default());
        check(&s, 0, a);
        assert!(s.ch[0].offset_div + 1.6 / s.ch[0].vdiv() > s.ch[1].offset_div + 0.5 / s.ch[1].vdiv());
    }

    #[test]
    fn reports_when_there_is_nothing() {
        let (s, text, _) = run([None, None], Settings::default());
        assert!(text.contains("No changing signal"));
        assert_eq!(s, Settings::default());
    }

    #[test]
    fn never_triggers_on_a_channel_that_is_off() {
        let mut start = Settings::default();
        start.ch[0].on = false;
        assert_eq!(AutoSet::start(start, Duration::ZERO).wanted.trigger.source, 1);
    }

    #[test]
    fn ignores_captures_made_with_other_settings() {
        let mut auto = AutoSet::start(Settings::default(), Duration::ZERO);
        let old = capture(&Settings::default(), [None, None], 0);
        for _ in 0..10 {
            assert!(matches!(auto.frame(&old, Duration::from_secs(60)), Step::Wait));
        }
    }
}
