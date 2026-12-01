//! Spectra over time, for a waterfall picture: one row per capture, or rows from
//! stretches of one capture.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::spectrum::{self, Spectrum, Window};

/// Rows kept of the spectra of captures.
pub const ROWS: usize = 400;
/// Lengths, in samples, of the stretches a single capture is cut into.
pub const SEGMENTS: [usize; 5] = [128, 256, 512, 1024, 2048];

/// One spectrum and its time: seconds since 1970 for a capture, seconds from the
/// trigger point for a stretch of one.
pub struct Row {
    pub time: f64,
    pub spectrum: Spectrum,
    /// The strongest level in it.
    pub peak: f32,
    /// Its own among all rows ever made.
    number: u64,
}

/// The number of the next row.
static ROWS_MADE: AtomicU64 = AtomicU64::new(0);

/// The newest rows, all with the same frequency steps.
#[derive(Default)]
pub struct Waterfall {
    pub rows: VecDeque<Row>,
    /// Counts every change, so that a picture is made again only then.
    pub changes: u64,
}

impl Waterfall {
    pub fn clear(&mut self) {
        self.rows.clear();
        self.changes += 1;
    }

    /// Add the newest row. Rows with other frequency steps go: the two would not
    /// belong in one picture.
    pub fn push(&mut self, time: f64, spectrum: Spectrum) {
        if self.rows.back().is_some_and(|r| !same_scale(&r.spectrum, &spectrum)) {
            self.rows.clear();
        }
        let peak = spectrum.db.iter().copied().fold(f32::MIN, f32::max);
        let number = ROWS_MADE.fetch_add(1, Ordering::Relaxed);
        self.rows.push_back(Row { time, spectrum, peak, number });
        while self.rows.len() > ROWS {
            self.rows.pop_front();
        }
        self.changes += 1;
    }
}

fn same_scale(a: &Spectrum, b: &Spectrum) -> bool {
    a.bin_hz == b.bin_hz && a.db.len() == b.db.len()
}

/// The spectra of stretches `size` samples long that overlap by three quarters, the
/// first sample being at `t0`. Each row's time is the middle of its stretch.
pub fn within(d: &[f32], t0: f64, dt: f64, window: Window, size: usize) -> Waterfall {
    let mut out = Waterfall::default();
    let size = size.min(d.len());
    // No more rows than are kept, however long the record.
    let step = (size / 4).max(d.len().saturating_sub(size).div_ceil(ROWS - 1)).max(1);
    let mut at = 0;
    while size >= 16 && at + size <= d.len() {
        if let Some(s) = spectrum::spectrum(&d[at..at + size], dt, window) {
            out.push(t0 + (at as f64 + size as f64 / 2.0) * dt, s);
        }
        at += step;
    }
    out
}

/// The strongest level under each of `width` pixels from one frequency to another.
fn pixels(s: &Spectrum, from: f64, until: f64, width: usize) -> Vec<f32> {
    let bin = |x: usize| {
        let hz = from + (until - from) * x as f64 / width as f64;
        (hz / s.bin_hz).round().max(0.0) as usize
    };
    (0..width)
        .map(|x| {
            let a = bin(x).min(s.db.len() - 1);
            let b = bin(x + 1).clamp(a + 1, s.db.len());
            s.db[a..b].iter().copied().fold(f32::MIN, f32::max)
        })
        .collect()
}

/// The rows of a waterfall as pixels, kept from picture to picture: with another
/// capture only its own row has to be worked out.
#[derive(Default)]
pub struct Painted {
    /// The edges and width the kept rows were made for.
    made_for: (u64, u64, usize),
    /// A line for each row of the waterfall, with the row's number.
    lines: VecDeque<(u64, Vec<f32>)>,
}

impl Painted {
    /// The picture of the rows between two frequencies, `width` pixels wide, one pixel
    /// row each, the oldest first: how far up from `top - range` to `top` (in the
    /// spectrum's dB) the strongest bin under each pixel reaches, 0 to 255.
    pub fn picture(&mut self, w: &Waterfall, from: f64, until: f64, width: usize, top: f64, range: f64) -> Vec<u8> {
        let made_for = (from.to_bits(), until.to_bits(), width);
        if self.made_for != made_for {
            self.made_for = made_for;
            self.lines.clear();
        }
        while self.lines.front().is_some_and(|l| w.rows.front().is_none_or(|r| l.0 < r.number)) {
            self.lines.pop_front();
        }
        // Not rows of this waterfall, such as after it was emptied.
        if !self.lines.iter().zip(&w.rows).all(|(l, r)| l.0 == r.number) || self.lines.len() > w.rows.len() {
            self.lines.clear();
        }
        for r in w.rows.iter().skip(self.lines.len()) {
            self.lines.push_back((r.number, pixels(&r.spectrum, from, until, width)));
        }
        let (bottom, scale) = ((top - range) as f32, (255.0 / range) as f32);
        let level = move |&db: &f32| ((db - bottom) * scale).clamp(0.0, 255.0) as u8;
        self.lines.iter().flat_map(|(_, line)| line.iter().map(level)).collect()
    }
}

/// The colour of a level from 0 to 1: dark blue through red to light yellow, ever
/// brighter, so that it reads in grey too.
pub fn colour(level: f32) -> [u8; 3] {
    const STOPS: [[f32; 3]; 5] =
        [[8.0, 8.0, 28.0], [62.0, 15.0, 110.0], [172.0, 42.0, 92.0], [240.0, 112.0, 34.0], [252.0, 250.0, 170.0]];
    let x = level.clamp(0.0, 1.0) * (STOPS.len() - 1) as f32;
    let i = (x as usize).min(STOPS.len() - 2);
    std::array::from_fn(|k| (STOPS[i][k] + (STOPS[i + 1][k] - STOPS[i][k]) * (x - i as f32)).round() as u8)
}

/// Every row as CSV: a line per row, the time and the level of each frequency in dB
/// over 1 V (or 1 A) RMS.
pub fn to_csv(w: &Waterfall) -> String {
    use std::fmt::Write;
    let mut out = String::from("time_s");
    if let Some(r) = w.rows.front() {
        for i in 0..r.spectrum.db.len() {
            let _ = write!(out, ",{}", i as f64 * r.spectrum.bin_hz);
        }
    }
    out.push('\n');
    for r in &w.rows {
        let _ = write!(out, "{:.6}", r.time);
        for v in &r.spectrum.db {
            let _ = write!(out, ",{v:.2}");
        }
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    const DT: f64 = 1e-5;

    /// 1 kHz for the first half, 4 kHz after it.
    fn step() -> Vec<f32> {
        let hz = |i: usize| if i < 4000 { 1000.0 } else { 4000.0 };
        (0..8000).map(|i| (TAU * hz(i) * i as f64 * DT).sin() as f32).collect()
    }

    #[test]
    fn a_change_of_frequency_shows_where_it_happened() {
        let w = within(&step(), -0.04, DT, Window::Hann, 512);
        assert!(w.rows.len() > 50 && w.rows.len() <= ROWS, "{}", w.rows.len());
        for r in &w.rows {
            let (hz, _) = r.spectrum.peak().unwrap();
            if r.time < -0.003 {
                assert!((hz - 1000.0).abs() < 100.0, "{} {hz}", r.time);
            } else if r.time > 0.003 {
                assert!((hz - 4000.0).abs() < 100.0, "{} {hz}", r.time);
            }
        }
        let mut painted = Painted::default();
        let p = painted.picture(&w, 0.0, 5000.0, 100, 0.0, 60.0);
        assert_eq!(p.len(), 100 * w.rows.len());
        // The brightest pixel of the first row is at 1 kHz, of the last at 4 kHz.
        let brightest = |row: &[u8]| (0..100).max_by_key(|&x| row[x]).unwrap();
        assert!(brightest(&p[..100]).abs_diff(20) <= 1);
        assert!(brightest(&p[p.len() - 100..]).abs_diff(80) <= 1);
    }

    #[test]
    fn rows_are_limited_and_start_again_with_other_steps() {
        let mut w = Waterfall::default();
        let s = |n: usize| spectrum::spectrum(&step()[..n], DT, Window::Hann).unwrap();
        for i in 0..ROWS + 5 {
            w.push(i as f64, s(64));
        }
        assert_eq!((w.rows.len(), w.rows[0].time), (ROWS, 5.0));
        w.push(0.0, s(256));
        assert_eq!(w.rows.len(), 1);
        let csv = to_csv(&w);
        assert_eq!(csv.lines().count(), 2);
        assert_eq!(csv.lines().next().unwrap().split(',').count(), 130);
        // A record far longer than the rows kept is still covered to its end.
        let long = within(&vec![0.0; 200_000], 0.0, DT, Window::Hann, 128);
        assert!(long.rows.back().unwrap().time > 1.99);
    }

    #[test]
    fn kept_rows_give_the_same_picture_as_new_ones() {
        let s = |hz: f64| {
            let d: Vec<f32> = (0..256).map(|i| (TAU * hz * i as f64 * DT).sin() as f32).collect();
            spectrum::spectrum(&d, DT, Window::Hann).unwrap()
        };
        let fresh = |w: &Waterfall| Painted::default().picture(w, 0.0, 20_000.0, 50, 0.0, 60.0);
        let (mut w, mut kept) = (Waterfall::default(), Painted::default());
        // Past the most rows kept, so that old ones leave.
        for i in 0..ROWS + 3 {
            w.push(i as f64, s(500.0 + 37.0 * i as f64));
            if i % 50 == 0 || i > ROWS - 2 {
                assert_eq!(kept.picture(&w, 0.0, 20_000.0, 50, 0.0, 60.0), fresh(&w), "{i}");
            }
        }
        // Emptied and filled again, and other edges.
        w.clear();
        w.push(0.0, s(9000.0));
        assert_eq!(kept.picture(&w, 0.0, 20_000.0, 50, 0.0, 60.0), fresh(&w));
        let narrow = kept.picture(&w, 5000.0, 10_000.0, 50, 0.0, 60.0);
        assert_eq!(narrow, Painted::default().picture(&w, 5000.0, 10_000.0, 50, 0.0, 60.0));
    }

    #[test]
    fn colours_grow_brighter_with_the_level() {
        let light = |c: [u8; 3]| 0.3 * c[0] as f32 + 0.6 * c[1] as f32 + 0.1 * c[2] as f32;
        let mut last = -1.0;
        for i in 0..=20 {
            let now = light(colour(i as f32 / 20.0));
            assert!(now > last);
            last = now;
        }
    }
}
