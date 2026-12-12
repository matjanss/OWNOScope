//! The newest captures as they came, in a short queue: for what collects over every
//! capture (spectrogram, held spectra, Bode sweep, `--capture`), so that none is
//! missed between two pictures of the window. Looking back is the timeline's work.

use std::collections::VecDeque;
use std::sync::Arc;

use crate::acquisition::Frame;
use crate::analysis;

/// Captures held, unless more are asked for.
const USUAL: usize = 500;

pub struct Recent {
    frames: VecDeque<Arc<Frame>>,
    limit: usize,
}

impl Default for Recent {
    fn default() -> Self {
        Recent { frames: VecDeque::new(), limit: USUAL }
    }
}

impl Recent {
    /// Hold at least this many.
    pub fn ask_for(&mut self, count: usize) {
        self.limit = count.max(USUAL);
    }

    /// Add a finished capture. Captures made with other ranges or another timebase
    /// leave, so that all that is held can be compared. A moving trace is no capture.
    pub fn push(&mut self, f: Arc<Frame>) {
        if f.rolling {
            return;
        }
        if self.frames.back().is_some_and(|old| analysis::comparable(old) != analysis::comparable(&f)) {
            self.frames.clear();
        }
        self.frames.push_back(f);
        while self.frames.len() > self.limit {
            self.frames.pop_front();
        }
    }

    pub fn clear(&mut self) {
        self.frames.clear();
    }

    /// The captures newer than the one numbered `seq`.
    pub fn newer_than(&self, seq: u64) -> Vec<Arc<Frame>> {
        let from = self.frames.iter().rposition(|f| f.seq <= seq).map_or(0, |i| i + 1);
        self.frames.range(from..).cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;
    use crate::testutil::frame;

    fn capture(seq: u64, time_per_div: f64) -> Arc<Frame> {
        let s = Settings { time_per_div, ..Settings::default() };
        let mut f = frame(s, [Some(vec![0.0; 1000]), None]);
        f.seq = seq;
        Arc::new(f)
    }

    #[test]
    fn only_the_newest_comparable_captures_are_held() {
        let mut r = Recent::default();
        for n in 1..=USUAL as u64 + 3 {
            r.push(capture(n, 10e-6));
        }
        assert_eq!(r.newer_than(0).len(), USUAL);
        assert_eq!(r.newer_than(USUAL as u64 + 1).len(), 2);
        let mut rolling = (*capture(900, 10e-6)).clone();
        rolling.rolling = true;
        r.push(Arc::new(rolling));
        assert_eq!(r.newer_than(USUAL as u64 + 3).len(), 0);
        // Another timebase: what came before leaves.
        r.push(capture(1000, 20e-6));
        assert_eq!(r.newer_than(0).len(), 1);
        r.ask_for(2000);
        for n in 1001..3200 {
            r.push(capture(n, 20e-6));
        }
        assert_eq!(r.newer_than(0).len(), 2000);
    }
}
