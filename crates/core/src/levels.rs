//! The two levels a signal switches between, for thresholds and trigger levels.
//! The lowest and highest sample will not do: one tall spike moves their middle off the
//! signal. A level counts when the signal stays there for a few samples, and of those
//! levels the most common one in the lower and upper half is taken.

/// Samples in a row that make a level one the signal stays at.
const HELD: usize = 3;
/// More samples than this share outside the held levels are no spikes: short pulses
/// are the signal then.
const SPIKES: f64 = 0.01;

/// The low and high level of `d`. `min_swing` is the smallest difference that is a
/// signal: with less than that between the levels held, whatever sticks out is taken
/// to be the signal, however short. None without a finite sample.
pub fn find(d: &[f32], min_swing: f64) -> Option<(f64, f64)> {
    find_after(d, min_swing, None)
}

/// `find` for a caller that has `common` of the record already: `done` is its two ends
/// and what it gave, used again where `find` comes to the same ends.
pub fn find_after(d: &[f32], min_swing: f64, done: Option<((f64, f64), (f64, f64))>) -> Option<(f64, f64)> {
    let held = held(d).filter(|&(low, high)| high - low >= min_swing && high > low).filter(|&(low, high)| {
        let margin = 0.25 * (high - low);
        let outside = d.iter().filter(|&&v| (v as f64) < low - margin || v as f64 > high + margin).count();
        outside as f64 <= (d.len() as f64 * SPIKES).max(HELD as f64)
    });
    // The lowest and highest sample are only looked for where no held levels will do.
    let ends = match held {
        Some(ends) => ends,
        None => {
            let finite = d.iter().filter(|v| v.is_finite());
            let (min, max) = finite.fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
            if min > max {
                return None;
            }
            (min as f64, max as f64)
        }
    };
    match done {
        Some((had, levels)) if had == ends => Some(levels),
        _ => Some(common(d, ends.0, ends.1)),
    }
}

/// The lowest and highest value the signal holds for `HELD` samples. None for a
/// record too short to tell.
fn held(d: &[f32]) -> Option<(f64, f64)> {
    if d.len() < 20 * HELD {
        return None;
    }
    // Where samples are missing nothing is held.
    let whole = d.windows(HELD).filter(|w| w.iter().all(|v| v.is_finite()));
    let (low, high) = whole.fold((f32::MAX, f32::MIN), |(low, high), w| {
        let (a, b) = w.iter().fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
        (low.min(b), high.max(a))
    });
    (low < f32::MAX && high > f32::MIN).then_some((low as f64, high as f64))
}

/// The most common level in the lower and upper half of the way from `min` to `max`,
/// as far as the signal rests there; what lies outside counts as the end. A shape
/// without flat parts (sine, triangle) has no such level and gets the ends.
pub fn common(d: &[f32], min: f64, max: f64) -> (f64, f64) {
    const BINS: usize = 256;
    let span = max - min;
    if span <= 0.0 {
        return (min, max);
    }
    let mut count = [0u32; BINS];
    let mut sum = [0.0f64; BINS];
    for &x in d.iter().filter(|v| v.is_finite()) {
        let x = (x as f64).clamp(min, max);
        let b = (((x - min) / span * (BINS - 1) as f64).round() as usize).min(BINS - 1);
        count[b] += 1;
        sum[b] += x;
    }
    // A flat part holds at least this share of the samples in one level.
    let enough = (d.len() as f64 * 0.05).max(2.0) as u32;
    let mode = |range: std::ops::Range<usize>, fallback: f64| {
        range.max_by_key(|&i| count[i]).filter(|&i| count[i] >= enough).map_or(fallback, |i| sum[i] / count[i] as f64)
    };
    (mode(0..BINS / 2, min), mode(BINS / 2..BINS, max))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A square wave between 0 and 3.3 V with `half` samples to each level.
    fn square(half: usize, n: usize) -> Vec<f32> {
        (0..n).map(|i| if (i / half).is_multiple_of(2) { 0.0 } else { 3.3 }).collect()
    }

    fn near(found: Option<(f64, f64)>, low: f64, high: f64) {
        let (a, b) = found.unwrap();
        assert!((a - low).abs() < 0.05 && (b - high).abs() < 0.05, "{a} {b}, wanted {low} {high}");
    }

    #[test]
    fn a_tall_spike_is_not_a_level() {
        let mut d = square(50, 2000);
        d[70] = 12.0;
        d[71] = 12.0;
        d[900] = -9.0;
        near(find(&d, 0.3), 0.0, 3.3);
    }

    #[test]
    fn a_level_seldom_visited_counts_when_it_is_held() {
        // One character on an idle line: low for a hundredth of the record.
        let mut d = vec![3.3; 4000];
        d[1000..1040].fill(0.0);
        near(find(&d, 0.3), 0.0, 3.3);
    }

    #[test]
    fn short_pulses_are_the_signal_when_there_is_nothing_else() {
        // One pulse on a flat line, and a clock of two samples a level.
        let mut d = vec![0.0; 1000];
        d[500] = 3.3;
        near(find(&d, 0.3), 0.0, 3.3);
        near(find(&square(2, 1000), 0.3), 0.0, 3.3);
        // Many short pulses above a smaller signal are no spikes.
        let mut d: Vec<f32> = square(200, 2000).iter().map(|v| v / 8.0).collect();
        d.iter_mut().step_by(40).for_each(|v| *v = 3.3);
        let (_, high) = find(&d, 0.3).unwrap();
        assert!((high - 3.3).abs() < 0.05, "{high}");
    }

    #[test]
    fn missing_samples_are_no_level() {
        let mut d = square(50, 2000);
        d.extend([f32::NAN; 20]);
        near(find(&d, 0.3), 0.0, 3.3);
        assert_eq!(find(&[f32::NAN; 100], 0.3), None);
    }

    #[test]
    fn levels_worked_out_already_change_nothing() {
        let sine: Vec<f32> = (0..1000).map(|i| 1.0 + 2.0 * (i as f32 * 0.05).sin()).collect();
        let mut spiked = square(50, 2000);
        spiked[70] = 12.0;
        for d in [square(50, 2000), sine, spiked, vec![1.0, 5.0], vec![2.0; 500]] {
            let ends = d.iter().fold((f64::MAX, f64::MIN), |(a, b), &v| (a.min(v as f64), b.max(v as f64)));
            let done = Some((ends, common(&d, ends.0, ends.1)));
            assert_eq!(find_after(&d, 0.3, done), find(&d, 0.3));
        }
    }

    #[test]
    fn a_sine_keeps_the_middle_of_its_swing() {
        let d: Vec<f32> = (0..1000).map(|i| 1.0 + 2.0 * (i as f32 * 0.05).sin()).collect();
        let (low, high) = find(&d, 0.3).unwrap();
        assert!(((low + high) / 2.0 - 1.0).abs() < 0.05, "{low} {high}");
        assert_eq!(find(&[], 0.3), None);
        near(find(&[1.0, 5.0], 0.3), 1.0, 5.0);
    }
}
