//! The maths of the spectrum's two axes: where a frequency or a level lies on the plot and
//! back. Pure (no drawing), so it is tested here.

use eframe::egui::Rect;

use crate::spectrum;

/// Decibels from one line of the grid to the next.
pub(super) const DB_PER_DIV: f64 = 10.0;
/// Divisions down the level axis.
pub(super) const DB_DIVS: usize = 8;

/// The plot's rectangle and what its edges stand for.
#[derive(Clone, Copy, Debug)]
pub(super) struct Axes {
    pub plot: Rect,
    /// Frequencies at the left and right edges (a logarithmic axis starts at `low`).
    pub from: f64,
    pub until: f64,
    pub log: bool,
    /// Linear level axis (RMS from zero) instead of dB.
    pub linear: bool,
    /// The first bin above zero: where a logarithmic axis begins at the least.
    pub low: f64,
    /// Top of the dB scale, in the unit shown, and that unit's offset from dBV.
    pub top: f64,
    pub offset: f64,
    /// Per division on the linear scale.
    pub per_div: f64,
}

impl Axes {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        plot: Rect,
        (from, until): (f64, f64),
        bin_hz: f64,
        log: bool,
        linear: bool,
        top: f64,
        offset: f64,
        per_div: f64,
    ) -> Self {
        let low = if log { from.max(bin_hz) } else { from };
        Axes { plot, from, until, log, linear, low, top, offset, per_div }
    }

    pub fn span(&self) -> f64 {
        self.until - self.from
    }

    fn decades(&self) -> f64 {
        (self.until / self.low).max(1.0 + 1e-9).ln()
    }

    /// The place across the plot of a frequency.
    pub fn x_of(&self, hz: f64) -> f32 {
        let part = if self.log {
            (hz.max(self.low * 1e-3) / self.low).ln() / self.decades()
        } else {
            (hz - self.from) / self.span()
        };
        self.plot.left() + part as f32 * self.plot.width()
    }

    /// The frequency at a place across the plot.
    pub fn hz_of(&self, x: f32) -> f64 {
        let part = ((x - self.plot.left()) / self.plot.width()) as f64;
        if self.log { self.low * (part * self.decades()).exp() } else { self.from + part * self.span() }
    }

    /// The place down the plot of a level given in dB (as the spectrum holds it).
    pub fn y_of(&self, db: f64) -> f32 {
        let down = if self.linear {
            1.0 - spectrum::linear(db) / (self.per_div * DB_DIVS as f64)
        } else {
            (self.top - db - self.offset) / (DB_PER_DIV * DB_DIVS as f64)
        };
        self.plot.top() + down as f32 * self.plot.height()
    }
}

/// A stretch of the frequency axis: where it starts and ends, `from` being 0 when a
/// logarithmic axis starts at its first bin.
pub(super) type Stretch = (f64, f64);

/// The stretch of a linear axis `from..until` after zooming by `factor` (above 1 closer)
/// about the place `part` (0 to 1) across it, which keeps its frequency. Never narrower
/// than `least` and never beyond 0 and `max`.
pub(super) fn zoom_linear((from, until): Stretch, part: f64, factor: f64, least: f64, max: f64) -> Stretch {
    let width = ((until - from) / factor).clamp(least.min(max), max);
    let at = from + part * (until - from);
    let start = (at - part * width).clamp(0.0, max - width);
    (start, start + width)
}

/// The same on a logarithmic axis, which runs from `low` (the first bin or more) to
/// `until`: the zoom is in the logarithm, so a decade keeps its width on screen.
pub(super) fn zoom_log((low, until): Stretch, part: f64, factor: f64, bin: f64, max: f64) -> Stretch {
    let bin = bin.max(1e-9);
    let low = low.max(bin);
    // Not narrower than a bin above the lower end.
    let least = (1.0 + bin / low).ln().max(1e-6);
    let decades = ((until / low).ln() / factor).clamp(least, (max / bin).ln());
    let at = low * (part * (until / low).ln()).exp();
    shift_log(at.ln() - part * decades, decades, bin, max)
}

/// The logarithmic stretch of `decades` that starts at the logarithm `start`, moved to lie
/// between the first bin and `max`. A start at the first bin is a stretch from 0.
fn shift_log(start: f64, decades: f64, bin: f64, max: f64) -> Stretch {
    let (lowest, highest) = (bin.ln(), max.ln());
    let start = start.clamp(lowest, (highest - decades).max(lowest));
    let low = start.exp();
    // The ends are exact where the stretch reaches them.
    let until = (start + decades).exp();
    (if low <= bin * (1.0 + 1e-9) { 0.0 } else { low }, if until >= max * (1.0 - 1e-9) { max } else { until })
}

/// A logarithmic stretch moved by `part` of its width on screen (a positive
/// part drags the picture to the right, so the stretch moves to lower frequencies).
pub(super) fn pan_log((low, until): Stretch, moved: f64, bin: f64, max: f64) -> Stretch {
    let bin = bin.max(1e-9);
    let low = low.max(bin);
    let decades = (until / low).ln();
    shift_log(low.ln() - moved * decades, decades, bin, max)
}

/// A linear stretch moved the same way.
pub(super) fn pan_linear((from, until): Stretch, moved: f64, max: f64) -> Stretch {
    let width = until - from;
    let start = (from - moved * width).clamp(0.0, (max - width).max(0.0));
    (start, start + width)
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Rect, pos2};

    fn axes(log: bool, linear: bool) -> Axes {
        let plot = Rect::from_min_max(pos2(100.0, 20.0), pos2(1100.0, 420.0));
        Axes::new(plot, (0.0, 1000.0), 10.0, log, linear, 0.0, 0.0, 0.5)
    }

    #[test]
    fn linear_frequency_runs_from_edge_to_edge() {
        let a = axes(false, false);
        assert_eq!(a.x_of(0.0), 100.0);
        assert_eq!(a.x_of(1000.0), 1100.0);
        assert_eq!(a.x_of(500.0), 600.0);
    }

    #[test]
    fn frequency_and_place_are_inverses() {
        for log in [false, true] {
            let a = axes(log, false);
            for x in [101.0, 350.0, 600.0, 1099.0] {
                let back = a.x_of(a.hz_of(x));
                assert!((back - x).abs() < 1e-2, "log {log}: {x} came back as {back}");
            }
        }
    }

    #[test]
    fn a_logarithmic_axis_starts_at_the_first_bin() {
        let a = axes(true, false);
        assert_eq!(a.low, 10.0);
        assert!((a.x_of(10.0) - 100.0).abs() < 1e-3);
        assert!((a.x_of(1000.0) - 1100.0).abs() < 1e-2);
        // 10 to 1000 is two decades: 100 Hz is half way.
        assert!((a.x_of(100.0) - 600.0).abs() < 1e-2);
        // Zero does not reach minus infinity.
        assert!(a.x_of(0.0).is_finite());
    }

    #[test]
    fn db_levels_go_down_by_ten_per_division() {
        let a = axes(false, false);
        assert_eq!(a.y_of(0.0), 20.0);
        let step = 400.0 / DB_DIVS as f32;
        assert!((a.y_of(-10.0) - (20.0 + step)).abs() < 1e-3);
        assert!((a.y_of(-80.0) - 420.0).abs() < 1e-3);
    }

    #[test]
    fn the_offset_moves_the_scale_with_the_unit() {
        let mut a = axes(false, false);
        a.offset = 13.0;
        assert!((a.y_of(-13.0) - 20.0).abs() < 1e-3);
    }

    #[test]
    fn the_linear_level_axis_starts_at_zero_volts() {
        let a = axes(false, true);
        // The full height is 0.5 per division * 8 = 4; 4 is the top, nothing the bottom.
        let four = 20.0 * 4f64.log10();
        assert!((a.y_of(four) - 20.0).abs() < 1e-2);
        assert!((a.y_of(-400.0) - 420.0).abs() < 1e-2);
        let two = 20.0 * 2f64.log10();
        assert!((a.y_of(two) - 220.0).abs() < 1e-2);
    }

    #[test]
    fn a_zoom_keeps_the_frequency_under_the_pointer() {
        let (from, until) = zoom_linear((0.0, 1000.0), 0.25, 2.0, 10.0, 1000.0);
        assert_eq!((from, until), (125.0, 625.0));
        // 250 Hz was a quarter across before and is now.
        assert!((from + 0.25 * (until - from) - 250.0).abs() < 1e-9);
        // Out again, past the full range: kept inside it.
        assert_eq!(zoom_linear((125.0, 625.0), 0.25, 0.1, 10.0, 1000.0), (0.0, 1000.0));
        // In as far as a bin allows, and no further.
        let (a, b) = zoom_linear((0.0, 1000.0), 0.5, 1e9, 10.0, 1000.0);
        assert!((b - a - 10.0).abs() < 1e-9 && a < 500.0 && b > 500.0);
    }

    #[test]
    fn a_logarithmic_zoom_keeps_the_frequency_and_the_decades_in_proportion() {
        // 10 Hz to 100 kHz: four decades.
        let part = 0.5;
        let at = 10.0 * (part * (1e5f64 / 10.0).ln()).exp();
        let (from, until) = zoom_log((10.0, 1e5), part, 2.0, 10.0, 1e5);
        let low = if from == 0.0 { 10.0 } else { from };
        assert!(((until / low).ln() - (1e4f64).ln() / 2.0).abs() < 1e-9);
        let back = low * (part * (until / low).ln()).exp();
        assert!((back - at).abs() / at < 1e-9);
        // All the way out is the whole axis, which starts at 0.
        assert_eq!(zoom_log((from.max(10.0), until), part, 0.01, 10.0, 1e5), (0.0, 1e5));
    }

    #[test]
    fn panning_moves_the_stretch_and_stops_at_the_ends() {
        assert_eq!(pan_linear((100.0, 200.0), 0.5, 1000.0), (50.0, 150.0));
        assert_eq!(pan_linear((100.0, 200.0), 5.0, 1000.0), (0.0, 100.0));
        assert_eq!(pan_linear((900.0, 1000.0), -5.0, 1000.0), (900.0, 1000.0));
        let (low, until) = pan_log((100.0, 10_000.0), -0.5, 10.0, 1e5);
        assert!((low - 1000.0).abs() < 1e-6 && (until - 1e5).abs() < 1e-3, "{low} {until}");
        // Left as far as the first bin: the stretch then starts at 0.
        assert_eq!(pan_log((100.0, 10_000.0), 5.0, 10.0, 1e5).0, 0.0);
    }
}
