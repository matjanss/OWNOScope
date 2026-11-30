//! The captures kept for looking back: the newest ones, each with the time it was
//! taken. The capture thread adds every finished capture, so none is missed between
//! two pictures of the window.

use std::collections::VecDeque;
use std::sync::Arc;

use crate::acquisition::Frame;
use crate::analysis;

/// Numbers of captures that can be kept.
pub const LENGTHS: [usize; 6] = [0, 100, 500, 1000, 5000, 10000];
pub const DEFAULT_LENGTH: usize = 500;

#[derive(Default)]
pub struct History {
    frames: VecDeque<Arc<Frame>>,
    /// Most captures kept; 0 keeps none.
    limit: usize,
}

impl History {
    pub fn set_limit(&mut self, limit: usize) {
        self.limit = limit;
        self.trim();
    }

    fn trim(&mut self) {
        while self.frames.len() > self.limit {
            self.frames.pop_front();
        }
    }

    /// Add a finished capture. Captures made with other ranges or another timebase
    /// leave, so that all that is kept can be compared. A moving trace is no capture.
    pub fn push(&mut self, f: Arc<Frame>) {
        if f.rolling || self.limit == 0 {
            return;
        }
        if self.frames.back().is_some_and(|old| analysis::comparable(old) != analysis::comparable(&f)) {
            self.frames.clear();
        }
        self.frames.push_back(f);
        self.trim();
    }

    /// Replace everything with the captures of a file, however many there are.
    pub fn load(&mut self, frames: Vec<Arc<Frame>>) {
        self.limit = self.limit.max(frames.len());
        self.frames = frames.into();
    }

    pub fn clear(&mut self) {
        self.frames.clear();
    }

    pub fn len(&self) -> usize {
        self.frames.len()
    }

    /// Oldest first.
    pub fn get(&self, i: usize) -> Option<&Arc<Frame>> {
        self.frames.get(i)
    }

    pub fn frames(&self) -> impl Iterator<Item = &Arc<Frame>> {
        self.frames.iter()
    }

    /// The captures newer than the one numbered `seq`.
    #[allow(dead_code)]
    pub fn newer_than(&self, seq: u64) -> Vec<Arc<Frame>> {
        let from = self.frames.iter().rposition(|f| f.seq <= seq).map_or(0, |i| i + 1);
        self.frames.range(from..).cloned().collect()
    }

    /// Where the capture numbered `seq` is, or the oldest one after it.
    pub fn position(&self, seq: u64) -> usize {
        self.frames.iter().position(|f| f.seq >= seq).unwrap_or(self.frames.len().saturating_sub(1))
    }

    /// Memory the samples take.
    pub fn bytes(&self) -> usize {
        self.frames.iter().map(|f| bytes(f)).sum()
    }

    /// The time between capture `i` and the one before it, and the part of it that no
    /// capture saw. `None` for the first, and where times are not known.
    pub fn gap(&self, i: usize) -> Option<(f64, f64)> {
        let (a, b) = (self.frames.get(i.checked_sub(1)?)?, self.frames.get(i)?);
        let step = b.time - a.time;
        (a.time > 0.0 && step > 0.0).then(|| (step, (step - duration(b)).max(0.0)))
    }
}

fn bytes(f: &Frame) -> usize {
    f.ch.iter().chain(&f.unprocessed).flatten().map(|d| d.len() * size_of::<f32>()).sum()
}

/// How long a stretch of signal a capture holds.
pub fn duration(f: &Frame) -> f64 {
    f.ch.iter().flatten().map(Vec::len).max().unwrap_or(0) as f64 * f.dt
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;
    use crate::testutil::frame;

    fn capture(seq: u64, time: f64, tdiv_idx: usize) -> Arc<Frame> {
        let s = Settings { tdiv_idx, ..Settings::default() };
        let mut f = frame(s, [Some(vec![0.0; 1000]), None]);
        (f.seq, f.time) = (seq, time);
        Arc::new(f)
    }

    #[test]
    fn only_the_newest_captures_are_kept() {
        let mut h = History::default();
        h.push(capture(1, 1.0, 10));
        assert_eq!(h.len(), 0);
        h.set_limit(3);
        for n in 1..=5 {
            h.push(capture(n, n as f64, 10));
        }
        assert_eq!(h.frames().map(|f| f.seq).collect::<Vec<_>>(), [3, 4, 5]);
        assert_eq!(h.bytes(), 3 * 4000);
        assert_eq!(h.position(4), 1);
        assert_eq!(h.position(1), 0);
        assert_eq!(h.position(9), 2);
        assert_eq!(h.newer_than(3).len(), 2);
        assert_eq!((h.newer_than(0).len(), h.newer_than(5).len()), (3, 0));
        h.set_limit(1);
        assert_eq!(h.len(), 1);
    }

    #[test]
    fn captures_that_cannot_be_compared_leave_and_moving_traces_stay_out() {
        let mut h = History::default();
        h.set_limit(10);
        h.push(capture(1, 1.0, 10));
        let mut rolling = (*capture(2, 2.0, 10)).clone();
        rolling.rolling = true;
        h.push(Arc::new(rolling));
        assert_eq!(h.len(), 1);
        h.push(capture(3, 3.0, 11));
        assert_eq!((h.len(), h.get(0).unwrap().seq), (1, 3));
        // A file with more captures than the limit is kept whole.
        h.load((0..20).map(|n| capture(n, 0.0, 10)).collect());
        assert_eq!(h.len(), 20);
    }

    #[test]
    fn the_dead_time_is_what_no_capture_saw() {
        let mut h = History::default();
        h.set_limit(10);
        h.push(capture(1, 100.0, 10));
        h.push(capture(2, 100.025, 10));
        assert_eq!(h.gap(0), None);
        // 1000 samples of 1 µs.
        let (step, dead) = h.gap(1).unwrap();
        assert!((step - 0.025).abs() < 1e-9 && (dead - 0.024).abs() < 1e-9);
    }
}
