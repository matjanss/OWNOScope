//! An unattended trigger hunt: it steps the trigger level across a range, at each of a
//! list of holdoffs, waiting at every step for the scope to trigger, until something
//! does. A rare glitch shows itself at a level the ordinary signal never reaches: the
//! range should lie beyond the signal's normal swing, or the first normal edge ends the
//! hunt. A state machine like auto set and the sweep, so the window and the bench tests
//! drive it the same way. Pure, tested.

use crate::settings::MAX_CHANNELS;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::acquisition::Frame;
use crate::settings::{HOLDOFF_RANGE, Settings, TrigMode, parse_time};

/// Most levels a pass may have.
pub const MOST_STEPS: usize = 200;
/// Longest wait at one step, in seconds.
pub const MOST_DWELL: f64 = 3600.0;

/// What to try.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Setup {
    /// The trigger level of the first and the last step, in volts at the input.
    pub from: f64,
    pub to: f64,
    /// Levels, evenly from `from` to `to`.
    pub steps: usize,
    /// Holdoffs to try at each level, typed as times (`100 ns, 2 ms, 1 s`); empty keeps
    /// the one that is set.
    pub holdoffs: String,
    /// Seconds to wait for a trigger at each step.
    pub dwell: f64,
    /// Times through the whole list; 0 goes on until something triggers.
    pub passes: u32,
}

impl Default for Setup {
    fn default() -> Self {
        Setup { from: 1.0, to: 3.0, steps: 5, holdoffs: String::new(), dwell: 5.0, passes: 1 }
    }
}

impl Setup {
    /// The holdoffs typed, in seconds, and the entries that are no time.
    pub fn holdoff_list(&self) -> (Vec<f64>, Vec<String>) {
        let (mut good, mut bad) = (Vec::new(), Vec::new());
        for part in self.holdoffs.split([',', ';']).map(str::trim).filter(|p| !p.is_empty()) {
            match parse_time(part, 1.0).filter(|t| HOLDOFF_RANGE.contains(t)) {
                Some(t) => good.push(t),
                None => bad.push(part.to_string()),
            }
        }
        (good, bad)
    }

    /// The trigger levels of one pass, as far as the source channel's screen reaches
    /// (five divisions either side of the middle): beyond that the scope cannot be
    /// asked, so a level there is left out unless it is the nearest the scope can do.
    pub fn levels_for(&self, s: &Settings) -> Vec<f64> {
        let ch = &s.ch[s.trigger.source.min(MAX_CHANNELS - 1)];
        let (per_div, offset) = (ch.vdiv(), ch.offset_div);
        let (a, b) = ((-5.0 - offset) * per_div, (5.0 - offset) * per_div);
        let (lo, hi) = (a.min(b), a.max(b));
        let mut out: Vec<f64> = Vec::new();
        for level in self.levels().into_iter().map(|l| l.clamp(lo, hi)) {
            if out.last() != Some(&level) {
                out.push(level);
            }
        }
        out
    }

    /// The trigger levels of one pass, as asked.
    pub fn levels(&self) -> Vec<f64> {
        let n = self.steps.clamp(1, MOST_STEPS);
        (0..n)
            .map(|i| if n == 1 { self.from } else { self.from + (self.to - self.from) * i as f64 / (n - 1) as f64 })
            .collect()
    }
}

#[derive(Clone, Debug)]
#[allow(clippy::large_enum_variant)] // Passed on at once, as auto set's steps are.
pub enum Step {
    /// Keep feeding captures and the time.
    Wait,
    /// Use these settings and keep going.
    Apply(Settings),
    /// A capture came at this level and holdoff.
    Caught { level: f64, holdoff: f64, tries: u32 },
    /// Over without a trigger; the text says how it went.
    Done(String),
}

pub struct Hunt {
    /// The settings to restore at the end.
    pub original: Settings,
    /// The settings captures must be taken with right now.
    pub wanted: Settings,
    levels: Vec<f64>,
    holdoffs: Vec<f64>,
    dwell: Duration,
    passes: u32,
    /// Place in the pass: each level at each holdoff in turn.
    index: usize,
    pass: u32,
    began: Duration,
    /// When the step now tried began.
    since: Duration,
    tries: u32,
}

impl Hunt {
    /// Start from the settings now in use; the first step is returned.
    pub fn start(setup: &Setup, original: Settings, now: Duration) -> (Hunt, Step) {
        let (mut holdoffs, _) = setup.holdoff_list();
        if holdoffs.is_empty() {
            holdoffs.push(original.trigger.holdoff);
        }
        let mut hunt = Hunt {
            original,
            wanted: original,
            levels: setup.levels_for(&original),
            holdoffs,
            dwell: Duration::from_secs_f64(setup.dwell.clamp(0.1, MOST_DWELL)),
            passes: setup.passes,
            index: 0,
            pass: 0,
            began: now,
            since: now,
            tries: 0,
        };
        let step = hunt.apply(now);
        (hunt, step)
    }

    /// Steps in one pass.
    pub fn steps(&self) -> usize {
        self.levels.len() * self.holdoffs.len()
    }

    /// The step being tried, counted from 1, and the pass.
    pub fn place(&self) -> (usize, u32) {
        (self.index + 1, self.pass + 1)
    }

    pub fn tries(&self) -> u32 {
        self.tries
    }

    /// Seconds since the hunt began.
    pub fn elapsed(&self, now: Duration) -> f64 {
        now.saturating_sub(self.began).as_secs_f64()
    }

    /// The level and holdoff being tried.
    pub fn trying(&self) -> (f64, f64) {
        (self.wanted.trigger.level, self.wanted.trigger.holdoff)
    }

    /// Settings of the step at `index`: Normal mode, running.
    fn apply(&mut self, now: Duration) -> Step {
        // Holdoffs change slowest: every level at the first holdoff, then the next.
        let (holdoff, level) =
            (self.holdoffs[self.index / self.levels.len()], self.levels[self.index % self.levels.len()]);
        let mut s = self.original;
        s.running = true;
        s.trigger.mode = TrigMode::Normal;
        (s.trigger.level, s.trigger.holdoff) = (level, holdoff);
        s.sanitize();
        self.wanted = s;
        self.since = now;
        self.tries += 1;
        Step::Apply(s)
    }

    /// A capture came. It counts if it triggered with the settings of this step.
    pub fn frame(&mut self, f: &Frame) -> Step {
        let t = &f.settings.trigger;
        let w = &self.wanted.trigger;
        let ours = (t.level - w.level).abs() < 1e-9 && (t.holdoff - w.holdoff).abs() < 1e-12 && t.source == w.source;
        if f.triggered && !f.rolling && ours {
            return Step::Caught { level: w.level, holdoff: w.holdoff, tries: self.tries };
        }
        Step::Wait
    }

    /// Time has passed: go on to the next step when the wait at this one is over.
    pub fn tick(&mut self, now: Duration) -> Step {
        if now.saturating_sub(self.since) < self.dwell {
            return Step::Wait;
        }
        self.index += 1;
        if self.index >= self.steps() {
            self.index = 0;
            self.pass += 1;
            if self.passes > 0 && self.pass >= self.passes {
                self.pass -= 1;
                return Step::Done(format!(
                    "Nothing triggered in {} tries over {:.0} s.",
                    self.tries,
                    self.elapsed(now)
                ));
            }
        }
        self.apply(now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secs(s: f64) -> Duration {
        Duration::from_secs_f64(s)
    }

    fn frame(of: &Settings, triggered: bool) -> Frame {
        let mut f = crate::testutil::frame(*of, [Some(vec![0.0; 10]), None]);
        f.triggered = triggered;
        f
    }

    fn applied(step: Step) -> Settings {
        match step {
            Step::Apply(s) => s,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn levels_are_even_and_holdoffs_come_from_a_typed_list() {
        let setup = Setup {
            from: 1.0,
            to: 3.0,
            steps: 5,
            holdoffs: "100 ns, 2ms; 1 s, nonsense, 99".into(),
            ..Setup::default()
        };
        assert_eq!(setup.levels(), [1.0, 1.5, 2.0, 2.5, 3.0]);
        let (good, bad) = setup.holdoff_list();
        assert!(good.len() == 3 && (good[0] - 100e-9).abs() < 1e-15 && good[1] == 2e-3 && good[2] == 1.0, "{good:?}");
        assert_eq!(bad, ["nonsense", "99"]);
        assert_eq!(Setup { steps: 1, ..setup.clone() }.levels(), [1.0]);
        assert_eq!(Setup { steps: 0, ..setup }.levels().len(), 1);
    }

    #[test]
    fn levels_stay_within_the_screen_of_the_source_channel() {
        // 1 V/div: five divisions either side of the middle.
        let setup = Setup { from: 4.0, to: 9.0, steps: 6, ..Setup::default() };
        let mut s = Settings::default();
        s.ch[0].offset_div = 0.0;
        assert_eq!(setup.levels_for(&s), [4.0, 5.0]);
        // The zero line half a division up leaves half a division less above it.
        s.ch[0].offset_div = 0.5;
        assert_eq!(setup.levels_for(&s), [4.0, 4.5]);
    }

    #[test]
    fn each_level_at_each_holdoff_in_normal_mode_then_the_end() {
        let setup = Setup { from: 1.0, to: 2.0, steps: 2, holdoffs: "1ms, 2ms".into(), dwell: 1.0, passes: 1 };
        let original = Settings::default();
        let (mut hunt, first) = Hunt::start(&setup, original, secs(0.0));
        let mut seen = vec![applied(first)];
        assert_eq!(hunt.steps(), 4);
        // Waiting does nothing until the time is up.
        assert!(matches!(hunt.tick(secs(0.9)), Step::Wait));
        for t in [1.0, 2.0, 3.0] {
            seen.push(applied(hunt.tick(secs(t))));
        }
        let tried: Vec<(f64, f64)> = seen.iter().map(|s| (s.trigger.level, s.trigger.holdoff)).collect();
        assert_eq!(tried, [(1.0, 1e-3), (2.0, 1e-3), (1.0, 2e-3), (2.0, 2e-3)]);
        assert!(seen.iter().all(|s| s.trigger.mode == TrigMode::Normal && s.running));
        match hunt.tick(secs(4.0)) {
            Step::Done(text) => assert!(text.contains("4 tries"), "{text}"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_pass_without_end_goes_round_again() {
        let setup = Setup { steps: 2, dwell: 1.0, passes: 0, ..Setup::default() };
        let (mut hunt, _) = Hunt::start(&setup, Settings::default(), secs(0.0));
        let levels: Vec<f64> = (1..=5).map(|t| applied(hunt.tick(secs(t as f64))).trigger.level).collect();
        assert_eq!(levels, [3.0, 1.0, 3.0, 1.0, 3.0]);
        assert_eq!(hunt.place().1, 3);
    }

    #[test]
    fn only_a_triggered_capture_of_this_step_ends_it() {
        let setup = Setup { steps: 2, dwell: 1.0, ..Setup::default() };
        let (mut hunt, first) = Hunt::start(&setup, Settings::default(), secs(0.0));
        let one = applied(first);
        // An untriggered one, and a triggered one that was taken at the step before.
        assert!(matches!(hunt.frame(&frame(&one, false)), Step::Wait));
        let two = applied(hunt.tick(secs(1.0)));
        assert!(matches!(hunt.frame(&frame(&one, true)), Step::Wait));
        match hunt.frame(&frame(&two, true)) {
            Step::Caught { level, tries, .. } => assert_eq!((level, tries), (3.0, 2)),
            other => panic!("{other:?}"),
        }
    }
}
