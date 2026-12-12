//! How often the traces of recent captures went through each place on the screen:
//! the picture behind timed, infinite and colour-graded persistence.

use crate::settings::MAX_CHANNELS;
use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

/// Cells across the screen (100 per time division) and down it (50 per division).
pub const COLS: usize = 1000;
pub const ROWS: usize = 400;
/// Captures kept by `Persist::Recent`.
pub const RECENT: usize = 10;
/// Times on offer, in seconds.
pub const TIMES: [f64; 6] = [0.5, 1.0, 2.0, 5.0, 10.0, 30.0];
/// Captures kept at most for a time, so that a fast signal cannot fill the memory.
const MOST: usize = 3000;

/// How long a capture stays on the screen.
#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
pub enum Persist {
    /// Only the newest capture.
    #[default]
    Off,
    /// The last few captures.
    Recent,
    /// Captures of the last so many seconds.
    Seconds(f64),
    /// Everything since it was cleared.
    Infinite,
}

impl Persist {
    pub fn label(self) -> String {
        match self {
            Persist::Off => "Off".into(),
            Persist::Recent => format!("Last {RECENT} captures"),
            Persist::Seconds(s) => format!("{s} s"),
            Persist::Infinite => "Infinite".into(),
        }
    }

    pub fn all() -> impl Iterator<Item = Persist> {
        [Persist::Off, Persist::Recent].into_iter().chain(TIMES.map(Persist::Seconds)).chain([Persist::Infinite])
    }
}

/// Cells of one column a trace covers, `low..=high`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Span {
    pub col: u16,
    pub low: u16,
    pub high: u16,
}

/// The cells a trace of joined points covers. Points are in cells, from the top left;
/// one without a height breaks the line. Each cell appears once.
pub fn line_spans(points: impl IntoIterator<Item = (f32, f32)>) -> Vec<Span> {
    let mut covered: Vec<Option<(f32, f32)>> = vec![None; COLS];
    let mut add = |col: usize, a: f32, b: f32| {
        let (a, b) = (a.min(b), a.max(b));
        // A stretch wholly above or below the screen leaves no mark at its edge.
        if b < 0.0 || a >= ROWS as f32 {
            return;
        }
        let c = &mut covered[col];
        *c = Some(c.map_or((a, b), |(low, high)| (low.min(a), high.max(b))));
    };
    let mut last: Option<(f32, f32)> = None;
    for (x, y) in points {
        if !(x.is_finite() && y.is_finite()) {
            last = None;
            continue;
        }
        let (x0, y0) = last.unwrap_or((x, y));
        last = Some((x, y));
        let (left, right) = (x0.min(x), x0.max(x));
        if right < 0.0 || left >= COLS as f32 {
            continue;
        }
        // The height of the line at a place between its ends.
        let height = |at: f32| if x == x0 { y } else { y0 + (y - y0) * (at - x0) / (x - x0) };
        for col in left.max(0.0) as usize..=(right as usize).min(COLS - 1) {
            if x == x0 {
                add(col, y0, y);
            } else {
                add(col, height((col as f32).max(left)), height((col as f32 + 1.0).min(right)));
            }
        }
    }
    let row = |y: f32| (y.max(0.0) as usize).min(ROWS - 1) as u16;
    covered
        .iter()
        .enumerate()
        .filter_map(|(col, c)| c.map(|(a, b)| Span { col: col as u16, low: row(a), high: row(b) }))
        .collect()
}

/// The cells of separate points, each once.
pub fn dot_spans(points: impl IntoIterator<Item = (f32, f32)>) -> Vec<Span> {
    let inside = |x: f32, y: f32| (0.0..COLS as f32).contains(&x) && (0.0..ROWS as f32).contains(&y);
    let mut cells: Vec<(u16, u16)> =
        points.into_iter().filter(|&(x, y)| inside(x, y)).map(|(x, y)| (x as u16, y as u16)).collect();
    cells.sort_unstable();
    cells.dedup();
    cells.into_iter().map(|(col, row)| Span { col, low: row, high: row }).collect()
}

struct Capture {
    at: f64,
    channels: [Vec<Span>; MAX_CHANNELS],
}

/// Per channel and cell, the number of captures that went through it.
#[derive(Default)]
pub struct Raster {
    hits: [Vec<u32>; MAX_CHANNELS],
    captures: u32,
    /// What has to be taken out again; empty for infinite persistence.
    kept: VecDeque<Capture>,
}

impl Raster {
    pub fn clear(&mut self) {
        *self = Raster::default();
    }

    /// Captures in the picture.
    pub fn captures(&self) -> u32 {
        self.captures
    }

    #[cfg(any(test, feature = "testing"))]
    pub fn hits(&self, c: usize, col: usize, row: usize) -> u32 {
        self.hits[c].get(row * COLS + col).copied().unwrap_or(0)
    }

    /// All counts of a channel, row by row; empty before its first capture.
    pub fn channel(&self, c: usize) -> &[u32] {
        &self.hits[c]
    }

    fn count(&mut self, channels: &[Vec<Span>; MAX_CHANNELS], add: bool) {
        for (hits, spans) in self.hits.iter_mut().zip(channels) {
            if spans.is_empty() {
                continue;
            }
            hits.resize(COLS * ROWS, 0);
            for s in spans {
                for row in s.low..=s.high {
                    let h = &mut hits[row as usize * COLS + s.col as usize];
                    *h = if add { h.saturating_add(1) } else { h.saturating_sub(1) };
                }
            }
        }
    }

    /// Add a capture made at `now`, a clock in seconds that stands while stopped.
    pub fn add(&mut self, channels: [Vec<Span>; MAX_CHANNELS], now: f64, keep: Persist) {
        self.count(&channels, true);
        self.captures += 1;
        if keep != Persist::Infinite {
            self.kept.push_back(Capture { at: now, channels });
        }
        self.expire(now, keep);
    }

    /// Take out the captures that are too old. The newest always stays. Returns
    /// whether the picture changed.
    pub fn expire(&mut self, now: f64, keep: Persist) -> bool {
        let before = self.captures;
        while self.kept.len() > 1 {
            let old = match keep {
                Persist::Off => true,
                Persist::Recent => self.kept.len() > RECENT,
                Persist::Seconds(s) => now - self.kept[0].at > s || self.kept.len() > MOST,
                Persist::Infinite => false,
            };
            if !old {
                break;
            }
            let gone = self.kept.pop_front().unwrap_or(Capture { at: 0.0, channels: Default::default() });
            self.count(&gone.channels, false);
            self.captures -= 1;
        }
        self.captures != before
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn span(col: u16, low: u16, high: u16) -> Span {
        Span { col, low, high }
    }

    #[test]
    fn a_line_covers_every_column_it_crosses() {
        let s = line_spans([(10.5, 100.0), (12.5, 120.0)]);
        assert_eq!(s, [span(10, 100, 105), span(11, 105, 115), span(12, 115, 120)]);
        // An edge: many rows in one column. A gap breaks the line.
        let s = line_spans([(5.2, 300.0), (5.2, 50.0), (f32::NAN, 0.0), (8.0, 20.0)]);
        assert_eq!(s, [span(5, 50, 300), span(8, 20, 20)]);
        assert_eq!(line_spans([(3.0, 10.0), (3.0, f32::NAN), (4.0, 30.0)]), [span(3, 10, 10), span(4, 30, 30)]);
    }

    #[test]
    fn what_is_off_the_screen_leaves_no_mark() {
        assert!(line_spans([(1.0, -50.0), (4.0, -10.0)]).is_empty());
        assert!(line_spans([(-9.0, 10.0), (-2.0, 20.0)]).is_empty());
        // Leaving the screen, it ends at the edge.
        assert_eq!(line_spans([(2.0, 390.0), (2.0, 600.0)]), [span(2, 390, ROWS as u16 - 1)]);
        let s = line_spans([(998.0, 5.0), (1005.0, 5.0)]);
        assert_eq!(s, [span(998, 5, 5), span(999, 5, 5)]);
    }

    #[test]
    fn dots_count_once_a_capture() {
        let s = dot_spans([(1.1, 2.0), (1.9, 2.5), (7.0, 3.0), (-1.0, 3.0), (7.0, 400.0)]);
        assert_eq!(s, [span(1, 2, 2), span(7, 3, 3)]);
    }

    #[test]
    fn captures_leave_after_their_time() {
        let at = |row: u16| [vec![span(0, row, row)], Vec::new(), Vec::new(), Vec::new()];
        let mut r = Raster::default();
        let keep = Persist::Seconds(1.0);
        r.add(at(1), 0.0, keep);
        r.add(at(2), 0.6, keep);
        r.add(at(1), 0.9, keep);
        assert_eq!((r.captures(), r.hits(0, 0, 1), r.hits(0, 0, 2)), (3, 2, 1));
        assert!(r.expire(1.7, keep));
        assert_eq!((r.captures(), r.hits(0, 0, 1), r.hits(0, 0, 2)), (1, 1, 0));
        // The newest stays, however old.
        assert!(!r.expire(100.0, keep));
        assert_eq!(r.captures(), 1);
        r.clear();
        assert_eq!((r.captures(), r.hits(0, 0, 1)), (0, 0));
    }

    #[test]
    fn recent_keeps_ten_and_infinite_everything() {
        for (keep, left) in [(Persist::Recent, RECENT as u32), (Persist::Infinite, 25)] {
            let mut r = Raster::default();
            for k in 0..25 {
                r.add([Vec::new(), vec![span(3, 7, 8)], Vec::new(), Vec::new()], k as f64 * 1000.0, keep);
            }
            assert_eq!((r.captures(), r.hits(1, 3, 8), r.hits(0, 3, 8)), (left, left, 0), "{keep:?}");
        }
    }
}
