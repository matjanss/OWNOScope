//! The time the capture thread and the driver go by. The program uses the system's;
//! tests use a `Stepping` clock, which moves only when told to or slept on, so that
//! they run the capture thread as fast as it computes and the same way every time.

#[cfg(any(test, feature = "fake"))]
use crate::lock::Locked;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub trait Clock: Send + Sync {
    fn now(&self) -> Instant;
    /// Wait this long.
    fn sleep(&self, d: Duration);
    /// Seconds since 1970.
    fn unix(&self) -> f64;
    /// How long ago `then` was.
    fn since(&self, then: Instant) -> Duration {
        self.now().saturating_duration_since(then)
    }
}

/// The computer's own time.
pub struct System;

impl Clock for System {
    fn now(&self) -> Instant {
        Instant::now()
    }

    fn sleep(&self, d: Duration) {
        std::thread::sleep(d)
    }

    fn unix(&self) -> f64 {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs_f64()
    }
}

pub fn system() -> Arc<dyn Clock> {
    Arc::new(System)
}

/// A clock for tests: it starts at a given moment and only moves when slept on or
/// told to.
#[cfg(any(test, feature = "fake"))]
pub struct Stepping {
    start: Instant,
    /// Seconds since 1970 at the start.
    unix_start: f64,
    passed: std::sync::Mutex<Duration>,
}

#[cfg(any(test, feature = "fake"))]
impl Stepping {
    pub fn new(unix_start: f64) -> Arc<Stepping> {
        Arc::new(Stepping { start: Instant::now(), unix_start, passed: Default::default() })
    }

    /// Time since the start.
    pub fn passed(&self) -> Duration {
        *self.passed.locked()
    }

    /// Move on to this long after the start, unless it is there already.
    pub fn reach(&self, at: Duration) {
        let mut passed = self.passed.locked();
        *passed = (*passed).max(at);
    }
}

#[cfg(any(test, feature = "fake"))]
impl Clock for Stepping {
    fn now(&self) -> Instant {
        self.start + self.passed()
    }

    fn sleep(&self, d: Duration) {
        *self.passed.locked() += d;
    }

    fn unix(&self) -> f64 {
        self.unix_start + self.passed().as_secs_f64()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stepping_clock_moves_only_when_slept_on_or_told() {
        let c = Stepping::new(1000.0);
        let t = c.now();
        assert_eq!(c.since(t), Duration::ZERO);
        c.sleep(Duration::from_millis(15));
        assert_eq!(c.since(t), Duration::from_millis(15));
        c.reach(Duration::from_millis(10));
        assert_eq!(c.passed(), Duration::from_millis(15));
        c.reach(Duration::from_millis(40));
        assert!((c.unix() - 1000.04).abs() < 1e-9);
    }
}
