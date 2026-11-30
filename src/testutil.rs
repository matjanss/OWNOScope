//! Signals for the tests.

use crate::acquisition::{Frame, SourceKind};
use crate::settings::Settings;

/// Sample interval of the test frames.
pub const DT: f64 = 1e-6;

pub fn frame(settings: Settings, ch: [Option<Vec<f32>>; 2]) -> Frame {
    Frame {
        dt: DT,
        t0: 0.0,
        ch,
        hw_freq: [None, None],
        triggered: true,
        rolling: false,
        source: SourceKind::Demo,
        seq: 1,
        time: 0.0,
        settings,
        unprocessed: [None, None],
        overload: [false; 2],
    }
}

/// Square wave of `period` samples, high for the first half, shifted by `delay` samples.
pub fn square(n: usize, period: usize, delay: usize, low: f32, high: f32) -> Vec<f32> {
    (0..n).map(|i| if (i + period - delay % period) % period < period / 2 { high } else { low }).collect()
}
