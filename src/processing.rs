//! Software processing of captures before they are shown: low-pass filter and
//! averaging.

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

/// The mean of `width` neighbouring samples, centred on each, so edges stay where
/// they are. An even width counts the two outermost samples half. Beyond either end
/// the nearest sample is held.
pub fn smooth(d: &mut [f32], width: usize) {
    if d.is_empty() || width < 2 {
        return;
    }
    let half = (width / 2) as isize;
    let raw = d.to_vec();
    let last = raw.len() as isize - 1;
    let at = |i: isize| raw[i.clamp(0, last) as usize] as f64;
    // The sum of the samples from half before to half after.
    let mut sum: f64 = (-half..=half).map(at).sum();
    for (i, out) in (0..).zip(d.iter_mut()) {
        let ends = if width.is_multiple_of(2) { 0.5 * (at(i - half) + at(i + half)) } else { 0.0 };
        *out = ((sum - ends) / width as f64) as f32;
        sum += at(i + half + 1) - at(i - half);
    }
}

/// Move a record `by` samples earlier (later if negative). Beyond either end the
/// nearest sample is held.
pub fn shift(d: &[f32], by: isize) -> Vec<f32> {
    let last = d.len() as isize - 1;
    (0..d.len() as isize).map(|k| d[(k + by).clamp(0, last) as usize]).collect()
}

/// Mean of the last captures, which must already be aligned on the trigger.
#[derive(Default)]
pub struct Averager {
    window: VecDeque<[Option<Vec<f32>>; 2]>,
    sum: [Vec<f64>; 2],
}

impl Averager {
    /// Captures in the average.
    pub fn len(&self) -> usize {
        self.window.len()
    }

    pub fn reset(&mut self) {
        self.window.clear();
        self.sum = Default::default();
    }

    /// Add a capture and return the mean of up to `count` of them.
    pub fn add(&mut self, ch: [Option<Vec<f32>>; 2], count: usize) -> [Option<Vec<f32>>; 2] {
        let shape = |c: &[Option<Vec<f32>>; 2]| [c[0].as_ref().map(Vec::len), c[1].as_ref().map(Vec::len)];
        if self.window.back().is_some_and(|old| shape(old) != shape(&ch)) {
            self.reset();
        }
        for c in 0..2 {
            if let Some(d) = &ch[c] {
                self.sum[c].resize(d.len(), 0.0);
                self.sum[c].iter_mut().zip(d).for_each(|(s, &x)| *s += x as f64);
            }
        }
        self.window.push_back(ch);
        while self.window.len() > count.max(1) {
            let old = self.window.pop_front().unwrap_or_default();
            for c in 0..2 {
                if let Some(d) = &old[c] {
                    self.sum[c].iter_mut().zip(d).for_each(|(s, &x)| *s -= x as f64);
                }
            }
        }
        let n = self.window.len() as f64;
        let newest = self.window.back().map(shape).unwrap_or_default();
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
        let one = |v: f32| [Some(vec![v; 3]), None];
        assert_eq!(a.add(one(1.0), 2)[0], Some(vec![1.0; 3]));
        assert_eq!(a.add(one(3.0), 2)[0], Some(vec![2.0; 3]));
        assert_eq!(a.add(one(5.0), 2)[0], Some(vec![4.0; 3]));
        // A different record length starts over.
        assert_eq!(a.add([Some(vec![7.0; 2]), None], 2)[0], Some(vec![7.0; 2]));
    }
}
