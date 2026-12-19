//! A tracking sweep: the source is stepped across a span while the spectrum holds its
//! peaks, so that what the thing under test does at every drive frequency, harmonics and
//! spurs included, is left on the spectrum. Unlike `sweep.rs` it measures nothing itself
//! and leaves the scope's settings alone: the spectrum view does the measuring, this only
//! says when to ask the source for the next frequency. A state machine like the sweep, so
//! the window and the tests drive it the same way. Pure, tested.

use std::time::Duration;

/// Most steps in one tracking sweep.
pub const MOST_STEPS: u32 = 500;
/// Captures held at each step, at least and at most.
pub const CAPTURES: std::ops::RangeInclusive<u32> = 1..=50;
/// Time to wait for the first capture of a step, besides a record's length.
const PATIENCE: f64 = 10.0;
/// Time the captures made just after a change are said to say nothing.
const SETTLE: f64 = 0.12;

#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// Keep feeding captures.
    Wait,
    /// Ask the source for this frequency, then call `generated`.
    Generate(f64),
    /// Over; the text says how it went.
    Done(String),
}

/// Frequencies from `from` to `to`, `steps` of them, evenly spaced (the spectrum's axis is
/// usually linear). One step is the middle.
pub fn frequencies(from: f64, to: f64, steps: u32) -> Vec<f64> {
    let steps = steps.clamp(1, MOST_STEPS);
    let (from, to) = if from <= to { (from, to) } else { (to, from) };
    if steps == 1 {
        return vec![(from + to) / 2.0];
    }
    (0..steps).map(|i| from + (to - from) * i as f64 / (steps - 1) as f64).collect()
}

pub struct Track {
    frequencies: Vec<f64>,
    index: usize,
    captures: u32,
    /// Seconds the source takes to put out what it is set to.
    settle: f64,
    /// A capture's length, in seconds.
    record: f64,
    /// Captures counted at this step.
    seen: u32,
    /// The newest capture looked at.
    last: u64,
    /// The frequency is being asked for: nothing counts until the source answers.
    asking: bool,
    ready_after: Duration,
    since: Duration,
    /// The first capture after the ready time may have been on its way before it.
    fresh: bool,
}

impl Track {
    /// Start; `record` is the length of a capture and `settle` the source's own time.
    /// The first step is to ask for the first frequency.
    pub fn start(frequencies: Vec<f64>, captures: u32, record: f64, settle: f64, now: Duration) -> (Track, Step) {
        let track = Track {
            frequencies,
            index: 0,
            captures: captures.clamp(*CAPTURES.start(), *CAPTURES.end()),
            settle,
            record,
            seen: 0,
            last: 0,
            asking: true,
            ready_after: now,
            since: now,
            fresh: true,
        };
        let step = track.ask();
        (track, step)
    }

    fn ask(&self) -> Step {
        match self.frequencies.get(self.index) {
            Some(&hz) => Step::Generate(hz),
            None => Step::Done(format!("Tracking done: {} steps.", self.frequencies.len())),
        }
    }

    /// Steps done and steps in all.
    pub fn progress(&self) -> (usize, usize) {
        (self.index, self.frequencies.len())
    }

    /// The frequency being held, while there is one.
    pub fn at(&self) -> Option<f64> {
        self.frequencies.get(self.index).copied()
    }

    /// The source now sends the frequency asked for.
    pub fn generated(&mut self, now: Duration) {
        self.asking = false;
        self.seen = 0;
        self.fresh = true;
        self.since = now;
        self.ready_after = now + Duration::from_secs_f64(1.2 * self.record + SETTLE + self.settle);
    }

    /// No capture has come for too long.
    pub fn stalled(&self, now: Duration) -> bool {
        let limit = PATIENCE + 10.0 * self.record + self.settle;
        now.saturating_sub(self.since) > Duration::from_secs_f64(limit)
    }

    /// A new capture, numbered `seq`, arrived.
    pub fn frame(&mut self, seq: u64, now: Duration) -> Step {
        if self.asking || now < self.ready_after || seq == self.last {
            return Step::Wait;
        }
        self.last = seq;
        if std::mem::take(&mut self.fresh) {
            return Step::Wait;
        }
        self.seen += 1;
        if self.seen < self.captures {
            return Step::Wait;
        }
        self.index += 1;
        self.asking = true;
        self.ask()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secs(s: f64) -> Duration {
        Duration::from_secs_f64(s)
    }

    #[test]
    fn steps_are_even_and_include_both_ends() {
        let f = frequencies(1000.0, 2000.0, 5);
        assert_eq!(f, vec![1000.0, 1250.0, 1500.0, 1750.0, 2000.0]);
        assert_eq!(frequencies(2000.0, 1000.0, 2), vec![1000.0, 2000.0]);
        assert_eq!(frequencies(1000.0, 2000.0, 1), vec![1500.0]);
        assert_eq!(frequencies(0.0, 1.0, 10_000).len(), MOST_STEPS as usize);
    }

    #[test]
    fn goes_through_every_frequency_then_ends() {
        let (mut t, step) = Track::start(vec![100.0, 200.0], 2, 0.01, 0.0, secs(0.0));
        assert_eq!(step, Step::Generate(100.0));
        // Nothing counts before the source answers.
        assert_eq!(t.frame(1, secs(5.0)), Step::Wait);
        t.generated(secs(5.0));
        // Too soon, then the fresh one, then two that count.
        assert_eq!(t.frame(2, secs(5.01)), Step::Wait);
        assert_eq!(t.frame(3, secs(5.5)), Step::Wait);
        assert_eq!(t.frame(4, secs(5.6)), Step::Wait);
        assert_eq!(t.frame(4, secs(5.61)), Step::Wait, "the same capture twice");
        assert_eq!(t.frame(5, secs(5.7)), Step::Generate(200.0));
        assert_eq!(t.progress(), (1, 2));
        t.generated(secs(6.0));
        let mut last = Step::Wait;
        for seq in 6..10 {
            last = t.frame(seq, secs(6.0 + seq as f64));
            if last != Step::Wait {
                break;
            }
        }
        assert!(matches!(last, Step::Done(_)), "{last:?}");
    }

    #[test]
    fn a_source_that_never_answers_or_a_stopped_scope_stalls() {
        let (mut t, _) = Track::start(vec![100.0], 1, 0.01, 0.0, secs(0.0));
        assert!(!t.stalled(secs(5.0)));
        assert!(t.stalled(secs(60.0)));
        t.generated(secs(60.0));
        assert!(!t.stalled(secs(61.0)));
        assert!(t.stalled(secs(100.0)));
    }

    #[test]
    fn nothing_to_track_is_done_at_once() {
        let (_, step) = Track::start(Vec::new(), 1, 0.01, 0.0, secs(0.0));
        assert!(matches!(step, Step::Done(_)));
    }
}
