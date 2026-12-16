//! A quadrature encoder: two square waves a quarter of a period apart, whose order
//! gives the direction. Every edge of either is a count.

use serde::{Deserialize, Serialize};

use super::{Logic, events::Event};
use crate::settings::{Chan, Pair, fmt_si};

#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct QuadratureSettings {
    /// Line A, then line B.
    pub lines: Pair,
    /// Pulses of one line for a turn of the shaft, to give the speed in turns; 0 when
    /// not known.
    pub per_turn: u32,
}

impl QuadratureSettings {
    pub fn a(&self) -> Chan {
        self.lines.a()
    }

    pub fn b(&self) -> Chan {
        self.lines.b()
    }
}

#[derive(Debug)]
pub struct Decoded {
    /// A stretch in one direction each, and the counts that were missed.
    pub events: Vec<Event>,
    /// Counts forwards less counts backwards.
    pub count: i64,
    /// Counts a second, without a sign, in the last stretch.
    pub rate: Option<f64>,
    /// The direction of the last count.
    pub forward: bool,
}

/// Turns a minute at `rate` counts a second.
pub fn rpm(rate: f64, per_turn: u32) -> Option<f64> {
    (per_turn > 0).then(|| rate / (4.0 * per_turn as f64) * 60.0)
}

fn speed(rate: f64, per_turn: u32) -> String {
    let turns = rpm(rate, per_turn).map_or(String::new(), |r| format!(", {r:.1} rpm"));
    format!("{}{turns}", fmt_si(rate, "counts/s"))
}

/// Forwards is A changing before B.
pub fn decode(a: &Logic, b: &Logic, t0: f64, dt: f64, cfg: &QuadratureSettings) -> Result<Decoded, &'static str> {
    let n = a.levels.len().min(b.levels.len());
    let time = |i: usize| t0 + (i as f64 - 0.5) * dt;
    // Where each count happened, and which way; None for both lines at once.
    let mut steps: Vec<(usize, Option<bool>)> = Vec::new();
    for i in 1..n {
        let (was_a, was_b) = (a.levels[i - 1], b.levels[i - 1]);
        let (now_a, now_b) = (a.levels[i], b.levels[i]);
        match (was_a != now_a, was_b != now_b) {
            // After an edge of A the lines differ going forwards, after one of B
            // they agree.
            (true, false) => steps.push((i, Some(now_a != now_b))),
            (false, true) => steps.push((i, Some(now_a == now_b))),
            (true, true) => steps.push((i, None)),
            (false, false) => {}
        }
    }
    if steps.is_empty() {
        return Err("no edges");
    }
    let mut events = Vec::new();
    let (mut count, mut rate, mut forward) = (0i64, None, true);
    for stretch in steps.chunk_by(|x, y| x.1 == y.1) {
        let (first, last) = (stretch[0].0, stretch[stretch.len() - 1].0);
        let (name, note, error) = match stretch[0].1 {
            Some(way) => {
                forward = way;
                count += if way { 1 } else { -1 } * stretch.len() as i64;
                // Four counts are a whole period: over fewer, unequal quarters show.
                let span = (stretch.len() - 1) / 4 * 4;
                let span = if span > 0 { span } else { stretch.len() - 1 };
                let own = (span > 0).then(|| span as f64 / ((last - stretch[stretch.len() - 1 - span].0) as f64 * dt));
                rate = own.or(rate);
                let each = if stretch.len() == 1 { "count" } else { "counts" };
                let at = own.map_or(String::new(), |r| format!(", {}", speed(r, cfg.per_turn)));
                (if way { "forward" } else { "reverse" }, format!("{} {each}{at}", stretch.len()), false)
            }
            None => ("missed", "both lines changed at once: sample faster".to_string(), true),
        };
        events.push(Event { t_start: time(first), t_end: time(last), name, value: None, note, error });
    }
    Ok(Decoded { events, count, rate, forward })
}

#[cfg(test)]
mod tests {
    use super::super::events::stretches;
    use super::*;

    /// The two lines going through `states` of (A, B), `each` samples a state.
    fn lines(states: &[(bool, bool)], each: usize) -> (Logic, Logic) {
        let a: Vec<(bool, usize)> = states.iter().map(|s| (s.0, each)).collect();
        let b: Vec<(bool, usize)> = states.iter().map(|s| (s.1, each)).collect();
        (stretches(&a), stretches(&b))
    }

    const FORWARD: [(bool, bool); 4] = [(false, false), (true, false), (true, true), (false, true)];

    #[test]
    fn direction_count_and_speed() {
        let mut states: Vec<(bool, bool)> = (0..13).map(|i| FORWARD[i % 4]).collect();
        // Back five counts.
        states.extend((1..=5).map(|i| FORWARD[(12 - i) % 4]));
        let (a, b) = lines(&states, 10);
        let cfg = QuadratureSettings { per_turn: 100, ..Default::default() };
        let got = decode(&a, &b, 0.0, 1e-4, &cfg).unwrap();
        assert_eq!((got.count, got.forward), (12 - 5, false));
        // A count every millisecond.
        assert!((got.rate.unwrap() - 1000.0).abs() < 1.0);
        assert!((rpm(got.rate.unwrap(), 100).unwrap() - 150.0).abs() < 0.2);
        let names: Vec<_> = got.events.iter().map(|e| e.name).collect();
        assert_eq!(names, ["forward", "reverse"]);
        assert!(got.events[0].note.starts_with("12 counts, "), "{}", got.events[0].note);
        // With A and B the other way round it goes the other way.
        assert_eq!(decode(&b, &a, 0.0, 1e-4, &cfg).unwrap().count, -7);
    }

    #[test]
    fn both_lines_at_once_is_a_missed_count() {
        let (a, b) = lines(&[(false, false), (true, true), (false, true)], 5);
        let got = decode(&a, &b, 0.0, 1e-4, &Default::default()).unwrap();
        assert_eq!(got.events[0].name, "missed");
        assert!(got.events[0].error);
        let (a, b) = lines(&[(false, false)], 20);
        assert_eq!(decode(&a, &b, 0.0, 1e-4, &Default::default()).unwrap_err(), "no edges");
    }
}
