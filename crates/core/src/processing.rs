//! Software processing of captures before they are shown: low-pass filter and
//! averaging.

use crate::settings::MAX_CHANNELS;
use std::collections::VecDeque;

/// Low-pass filter without phase shift: one first-order filter run forwards and
/// then backwards, so edges stay where they are.
pub fn low_pass(d: &mut [f32], dt: f64, cutoff_hz: f64) {
    if d.is_empty() || cutoff_hz <= 0.0 {
        return;
    }
    // Both passes together are 3 dB down at the cut-off frequency.
    let single = cutoff_hz / (std::f64::consts::SQRT_2 - 1.0).sqrt();
    let a = (1.0 - (-std::f64::consts::TAU * single * dt).exp()) as f32;
    let mut y = d[0];
    for x in d.iter_mut() {
        y += a * (*x - y);
        *x = y;
    }
    for x in d.iter_mut().rev() {
        y += a * (*x - y);
        *x = y;
    }
}

/// High-pass filter without phase shift, the counterpart of `low_pass`: 3 dB down at
/// the cut-off frequency.
pub fn high_pass(d: &mut [f32], dt: f64, cutoff_hz: f64) {
    if d.is_empty() || cutoff_hz <= 0.0 {
        return;
    }
    let single = cutoff_hz * (std::f64::consts::SQRT_2 - 1.0).sqrt();
    let a = 1.0 - (-std::f64::consts::TAU * single * dt).exp();
    // Each pass takes away what a low-pass would keep. It starts at the record's mean,
    // the best guess at what came before: a single sample could be anywhere in a swing.
    let mut low = mean(d);
    // The mean for the way back, summed on the way there.
    let mut sum = 0.0;
    for x in d.iter_mut() {
        low += a * (*x as f64 - low);
        *x = (*x as f64 - low) as f32;
        sum += *x as f64;
    }
    let mut low = sum / d.len() as f64;
    for x in d.iter_mut().rev() {
        low += a * (*x as f64 - low);
        *x = (*x as f64 - low) as f32;
    }
}

fn mean(d: &[f32]) -> f64 {
    d.iter().map(|&v| v as f64).sum::<f64>() / d.len().max(1) as f64
}

/// Which part of a band a filter keeps.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Band {
    Pass,
    Stop,
}

/// Band-pass or band-stop between two frequencies, 3 dB down at both and without
/// phase shift: a second-order filter run forwards and then backwards.
pub fn band(d: &mut [f32], dt: f64, from_hz: f64, to_hz: f64, keep: Band) {
    if d.is_empty() || !(from_hz > 0.0 && to_hz > from_hz) {
        return;
    }
    // The bilinear transform bends the frequency scale: bend the edges to match.
    let bent = |hz: f64| (std::f64::consts::PI * (hz * dt).min(0.499)).tan();
    let (low, high) = (bent(from_hz), bent(to_hz));
    let centre = low * high;
    // Each pass is 1.5 dB down at the edges.
    let half: f64 = std::f64::consts::SQRT_2 - 1.0;
    let width = (high - low)
        / match keep {
            Band::Pass => half.sqrt(),
            Band::Stop => (1.0 + std::f64::consts::SQRT_2).sqrt(),
        };
    let a0 = 1.0 + width + centre;
    let (a1, a2) = (2.0 * (centre - 1.0) / a0, (1.0 - width + centre) / a0);
    let b = match keep {
        Band::Pass => [width / a0, 0.0, -width / a0],
        Band::Stop => [(1.0 + centre) / a0, 2.0 * (centre - 1.0) / a0, (1.0 + centre) / a0],
    };
    // What a steady level comes to: each pass starts as if it had always seen the
    // record's mean.
    let level = (b[0] + b[1] + b[2]) / (1.0 + a1 + a2);
    let start = |before: f64| ((level - b[0]) * before, (b[2] - a2 * level) * before);
    let step = |x: &mut f32, (z1, z2): &mut (f64, f64)| {
        let v = *x as f64;
        let y = b[0] * v + *z1;
        (*z1, *z2) = (b[1] * v - a1 * y + *z2, b[2] * v - a2 * y);
        *x = y as f32;
    };
    let mut z = start(mean(d));
    // The mean for the way back, summed on the way there.
    let mut sum = 0.0;
    for x in d.iter_mut() {
        step(x, &mut z);
        sum += *x as f64;
    }
    let mut z = start(sum / d.len() as f64);
    for x in d.iter_mut().rev() {
        step(x, &mut z);
    }
}

/// The mean of `width` neighbouring samples, centred on each, so edges stay where
/// they are. An even width counts the two outermost samples half. Beyond either end
/// the nearest sample is held.
pub fn smooth(d: &mut [f32], width: usize) {
    if width > 1 {
        let raw = d.to_vec();
        smooth_from(&raw, d, width);
    }
}

/// `smooth` of `raw` into `d`, which is as long: for a caller that keeps the samples
/// as they were anyway.
pub fn smooth_from(raw: &[f32], d: &mut [f32], width: usize) {
    if d.is_empty() || width < 2 {
        return;
    }
    let half = width / 2;
    let (n, even) = (d.len(), width.is_multiple_of(2));
    let last = n as isize - 1;
    let at = |i: isize| raw[i.clamp(0, last) as usize] as f64;
    // The sum of the samples from half before to half after.
    let mut sum: f64 = (-(half as isize)..=half as isize).map(at).sum();
    // The mean at a sample whose window starts with `first` and ends with `end`, and
    // the sum moved on to the next, which takes in `next`.
    let mut one = |first: f64, end: f64, next: f64| {
        let ends = if even { 0.5 * (first + end) } else { 0.0 };
        let mean = ((sum - ends) / width as f64) as f32;
        sum += next - first;
        mean
    };
    // From `from` to `to` the window and the sample after it lie inside the record.
    let from = half.min(n);
    let to = n.saturating_sub(half + 1).max(from);
    let (head, rest) = d.split_at_mut(from);
    let (body, tail) = rest.split_at_mut(to - from);
    let mut clamped = |i: usize| {
        let (i, half) = (i as isize, half as isize);
        one(at(i - half), at(i + half), at(i + half + 1))
    };
    for (i, out) in head.iter_mut().enumerate() {
        *out = clamped(i);
    }
    if !body.is_empty() {
        let windows = raw[from - half..].iter().zip(&raw[from + half..]).zip(&raw[from + half + 1..]);
        for (out, ((&first, &end), &next)) in body.iter_mut().zip(windows) {
            *out = one(first as f64, end as f64, next as f64);
        }
    }
    let mut clamped = |i: usize| {
        let (i, half) = (i as isize, half as isize);
        one(at(i - half), at(i + half), at(i + half + 1))
    };
    for (i, out) in tail.iter_mut().enumerate() {
        *out = clamped(to + i);
    }
}

/// Move a record `by` samples earlier (later if negative). Beyond either end the
/// nearest sample is held.
pub fn shift(d: &[f32], by: isize) -> Vec<f32> {
    let last = d.len() as isize - 1;
    (0..d.len() as isize).map(|k| d[(k + by).clamp(0, last) as usize]).collect()
}

/// `shift` by a fraction of a sample too, between the samples on either side.
pub fn slide(d: &[f32], by: f64) -> Vec<f32> {
    let last = d.len().saturating_sub(1) as f64;
    (0..d.len())
        .map(|k| {
            let x = (k as f64 + by).clamp(0.0, last);
            let i = (x as usize).min(d.len().saturating_sub(2));
            let next = d[(i + 1).min(d.len() - 1)];
            d[i] + (next - d[i]) * (x - i as f64) as f32
        })
        .collect()
}

/// Mean of the last captures, which must already be aligned on the trigger.
#[derive(Default)]
pub struct Averager {
    window: VecDeque<[Option<Vec<f32>>; MAX_CHANNELS]>,
    sum: [Vec<f64>; MAX_CHANNELS],
}

impl Averager {
    /// Captures in the average.
    pub fn len(&self) -> usize {
        self.window.len()
    }

    pub fn is_empty(&self) -> bool {
        self.window.is_empty()
    }

    pub fn reset(&mut self) {
        self.window.clear();
        self.sum = Default::default();
    }

    /// Add a capture and return the mean of up to `count` of them.
    pub fn add(&mut self, ch: [Option<Vec<f32>>; MAX_CHANNELS], count: usize) -> [Option<Vec<f32>>; MAX_CHANNELS] {
        let shape = |c: &[Option<Vec<f32>>; MAX_CHANNELS]| {
            std::array::from_fn::<_, MAX_CHANNELS, _>(|i| c[i].as_ref().map(Vec::len))
        };
        if self.window.back().is_some_and(|old| shape(old) != shape(&ch)) {
            self.reset();
        }
        for c in 0..MAX_CHANNELS {
            if let Some(d) = &ch[c] {
                self.sum[c].resize(d.len(), 0.0);
                self.sum[c].iter_mut().zip(d).for_each(|(s, &x)| *s += x as f64);
            }
        }
        self.window.push_back(ch);
        while self.window.len() > count.max(1) {
            let old = self.window.pop_front().unwrap_or_default();
            for c in 0..MAX_CHANNELS {
                if let Some(d) = &old[c] {
                    self.sum[c].iter_mut().zip(d).for_each(|(s, &x)| *s -= x as f64);
                }
            }
        }
        let n = self.window.len() as f64;
        let newest: [Option<usize>; MAX_CHANNELS] = self.window.back().map(shape).unwrap_or_default();
        std::array::from_fn(|c| newest[c].map(|_| self.sum[c].iter().map(|&s| (s / n) as f32).collect()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(freq: f64, dt: f64, n: usize) -> Vec<f32> {
        (0..n).map(|i| (std::f64::consts::TAU * freq * i as f64 * dt).sin() as f32).collect()
    }

    fn amplitude(d: &[f32]) -> f32 {
        d[d.len() / 4..d.len() * 3 / 4].iter().fold(0.0, |a, &x| a.max(x.abs()))
    }

    #[test]
    fn filters_keep_their_bands_and_do_not_shift_them() {
        const DT: f64 = 1e-6;
        let through = |hz: f64, f: &dyn Fn(&mut [f32])| {
            let x = sine(hz, DT, 100_000);
            let mut y = x.clone();
            f(&mut y);
            // Size, and how far from the input scaled to that size: no phase shift.
            let a = amplitude(&y);
            let apart = (40_000..60_000).map(|i| (y[i] - a * x[i]).abs()).fold(0.0, f32::max);
            (a, apart)
        };
        let high = |d: &mut [f32]| high_pass(d, DT, 1000.0);
        assert!((through(1000.0, &high).0 - 0.707).abs() < 0.01);
        assert!(through(10_000.0, &high).0 > 0.97 && through(100.0, &high).0 < 0.05);
        let pass = |d: &mut [f32]| band(d, DT, 2000.0, 8000.0, Band::Pass);
        for edge in [2000.0, 8000.0] {
            assert!((through(edge, &pass).0 - 0.707).abs() < 0.01, "{edge}");
        }
        let (mid, apart) = through(4000.0, &pass);
        assert!(mid > 0.98 && apart < 0.03, "{mid} {apart}");
        assert!(through(200.0, &pass).0 < 0.05 && through(80_000.0, &pass).0 < 0.05);
        let stop = |d: &mut [f32]| band(d, DT, 2000.0, 8000.0, Band::Stop);
        for edge in [2000.0, 8000.0] {
            assert!((through(edge, &stop).0 - 0.707).abs() < 0.01, "{edge}");
        }
        assert!(through(4000.0, &stop).0 < 0.01);
        assert!(through(200.0, &stop).0 > 0.99 && through(80_000.0, &stop).0 > 0.99);
        // A steady level passes a band-stop unchanged and nothing of it a band-pass,
        // from the first sample on.
        for (keep, want) in [(Band::Stop, 2.0), (Band::Pass, 0.0)] {
            let mut d = vec![2.0f32; 100];
            band(&mut d, DT, 2000.0, 8000.0, keep);
            assert!(d.iter().all(|v| (v - want).abs() < 1e-5), "{keep:?}");
        }
        let mut d = vec![2.0f32; 100];
        high_pass(&mut d, DT, 1000.0);
        assert!(d.iter().all(|v| v.abs() < 1e-5));
        // Edges above half the sample rate do no harm.
        let mut d = sine(1000.0, DT, 1000);
        band(&mut d, DT, 100.0, 1e9, Band::Pass);
        assert!(d.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn low_pass_is_3_db_down_at_the_cut_off() {
        let dt = 1e-6;
        for (freq, want, tol) in [(1_000.0, 0.707, 0.02), (50.0, 1.0, 0.02), (20_000.0, 0.02, 0.03)] {
            let mut d = sine(freq, dt, 100_000);
            low_pass(&mut d, dt, 1_000.0);
            assert!((amplitude(&d) - want).abs() < tol, "{freq} Hz: {}", amplitude(&d));
        }
    }

    #[test]
    fn low_pass_keeps_an_edge_in_place() {
        let mut d: Vec<f32> = (0..1000).map(|i| if i < 500 { 0.0 } else { 1.0 }).collect();
        low_pass(&mut d, 1e-6, 10_000.0);
        assert!((d[499] + d[500] - 1.0).abs() < 0.01, "{} {}", d[499], d[500]);
    }

    /// Noise that looks random, about 0.5.
    fn rough(n: usize) -> Vec<f32> {
        let noise = |i: u64| (i.wrapping_mul(0x9E3779B97F4A7C15) >> 40) as f32 / (1 << 24) as f32;
        (0..n as u64).map(noise).collect()
    }

    fn bits(d: &[f32]) -> Vec<u32> {
        d.iter().map(|v| v.to_bits()).collect()
    }

    /// The faster loops give the same samples, to the last bit, as the plain ones they
    /// replaced.
    #[test]
    fn faster_loops_change_no_sample() {
        for n in [1, 2, 3, 7, 16, 17, 18, 500] {
            for width in [2, 3, 4, 15, 16, 33, 1000] {
                let raw = rough(n);
                let half = (width / 2) as isize;
                let at = |i: isize| raw[i.clamp(0, n as isize - 1) as usize] as f64;
                let mut sum: f64 = (-half..=half).map(at).sum();
                let plain: Vec<f32> = (0..n as isize)
                    .map(|i| {
                        let ends = if width % 2 == 0 { 0.5 * (at(i - half) + at(i + half)) } else { 0.0 };
                        let out = ((sum - ends) / width as f64) as f32;
                        sum += at(i + half + 1) - at(i - half);
                        out
                    })
                    .collect();
                let mut d = raw.clone();
                smooth(&mut d, width);
                assert_eq!(bits(&d), bits(&plain), "{n} samples, width {width}");
            }
        }
        // The mean for the way back is that of the samples after the way there.
        let dt = 1e-6;
        let single = 3000.0 * (std::f64::consts::SQRT_2 - 1.0).sqrt();
        let a = 1.0 - (-std::f64::consts::TAU * single * dt).exp();
        let mut plain = rough(10_000);
        for way in 0..2 {
            let mut low = mean(&plain);
            let mut step = |x: &mut f32| {
                low += a * (*x as f64 - low);
                *x = (*x as f64 - low) as f32;
            };
            match way {
                0 => plain.iter_mut().for_each(&mut step),
                _ => plain.iter_mut().rev().for_each(&mut step),
            }
        }
        let mut d = rough(10_000);
        high_pass(&mut d, dt, 3000.0);
        assert_eq!(bits(&d), bits(&plain));
    }

    #[test]
    fn smoothing_is_a_centred_mean() {
        let mut d = [0.0, 0.0, 6.0, 0.0, 0.0];
        smooth(&mut d, 3);
        assert_eq!(d, [0.0, 2.0, 2.0, 2.0, 0.0]);
        let mut d = [0.0, 0.0, 8.0, 0.0, 0.0];
        smooth(&mut d, 4);
        assert_eq!(d, [1.0, 2.0, 2.0, 2.0, 1.0]);
        // An edge keeps its place, and the ends their level.
        let mut d: Vec<f32> = (0..100).map(|i| if i < 50 { 0.0 } else { 1.0 }).collect();
        smooth(&mut d, 16);
        assert_eq!((d[0], d[99]), (0.0, 1.0));
        assert!((d[49] + d[50] - 1.0).abs() < 1e-6, "{} {}", d[49], d[50]);
        smooth(&mut [], 16);
    }

    #[test]
    fn smoothing_lowers_noise_by_the_root_of_the_width() {
        // Noise that looks random: the bits of a multiplied counter.
        let noise = |i: u64| (i.wrapping_mul(0x9E3779B97F4A7C15) >> 40) as f32 / (1 << 24) as f32 - 0.5;
        let rms = |d: &[f32]| (d.iter().map(|x| x * x).sum::<f32>() / d.len() as f32).sqrt();
        let raw: Vec<f32> = (0..10_000).map(noise).collect();
        let mut d = raw.clone();
        smooth(&mut d, 16);
        assert!(rms(&d) < 0.3 * rms(&raw), "{} {}", rms(&d), rms(&raw));
    }

    #[test]
    fn shift_moves_whole_samples_and_holds_the_ends() {
        let d = [0.0, 1.0, 2.0, 3.0];
        assert_eq!(shift(&d, 1), vec![1.0, 2.0, 3.0, 3.0]);
        assert_eq!(shift(&d, -2), vec![0.0, 0.0, 0.0, 1.0]);
        assert!(shift(&[], 1).is_empty());
    }

    #[test]
    fn average_uses_a_sliding_window() {
        let mut a = Averager::default();
        let one = |v: f32| [Some(vec![v; 3]), None, None, None];
        assert_eq!(a.add(one(1.0), 2)[0], Some(vec![1.0; 3]));
        assert_eq!(a.add(one(3.0), 2)[0], Some(vec![2.0; 3]));
        assert_eq!(a.add(one(5.0), 2)[0], Some(vec![4.0; 3]));
        // A different record length starts over.
        assert_eq!(a.add([Some(vec![7.0; 2]), None, None, None], 2)[0], Some(vec![7.0; 2]));
    }
}
