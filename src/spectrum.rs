//! Amplitude spectrum of a capture (FFT).

use std::f64::consts::{PI, TAU};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Window {
    Rectangular,
    Hann,
    Hamming,
    BlackmanHarris,
    FlatTop,
}

impl Window {
    pub const ALL: [Window; 5] =
        [Window::Rectangular, Window::Hann, Window::Hamming, Window::BlackmanHarris, Window::FlatTop];

    pub fn label(self) -> &'static str {
        match self {
            Window::Rectangular => "Rectangular",
            Window::Hann => "Hann",
            Window::Hamming => "Hamming",
            Window::BlackmanHarris => "Blackman-Harris",
            Window::FlatTop => "Flat top",
        }
    }

    /// Weight of sample `i` of `n`.
    fn weight(self, i: usize, n: usize) -> f64 {
        let x = TAU * i as f64 / n as f64;
        let cos = |a: &[f64]| a.iter().enumerate().map(|(k, &a)| a * (k as f64 * x).cos()).sum::<f64>();
        match self {
            Window::Rectangular => 1.0,
            Window::Hann => cos(&[0.5, -0.5]),
            Window::Hamming => cos(&[0.54, -0.46]),
            Window::BlackmanHarris => cos(&[0.35875, -0.48829, 0.14128, -0.01168]),
            Window::FlatTop => cos(&[0.21557895, -0.41663158, 0.277263158, -0.083578947, 0.006947368]),
        }
    }

    /// Half the width of a component's main peak, in bins of the unpadded record.
    fn lobe(self) -> f64 {
        match self {
            Window::Rectangular => 1.0,
            Window::Hann | Window::Hamming => 2.0,
            Window::BlackmanHarris => 4.0,
            Window::FlatTop => 5.0,
        }
    }

    /// The most a component shows `k` record bins away from itself (beyond its main
    /// peak), as a part of its own amplitude.
    fn leakage(self, k: f64) -> f64 {
        match self {
            Window::Rectangular => 1.0 / (PI * k),
            Window::Hann => (1.0 / (PI * k * (k * k - 1.0))).min(0.027),
            Window::Hamming => (0.06 / k).min(0.0075),
            Window::BlackmanHarris => 3e-5,
            Window::FlatTop => 5e-5,
        }
    }
}

pub struct Spectrum {
    /// Width of one bin in hertz.
    pub bin_hz: f64,
    /// Level of each bin from 0 Hz to half the sample rate, in dB over 1 V (or 1 A) RMS.
    pub db: Vec<f32>,
    window: Window,
    /// Bins here for one bin of the record before it was padded.
    padding: f64,
}

/// One frequency in the signal.
#[derive(Clone, Copy, Debug)]
pub struct Component {
    pub hz: f64,
    /// In dB, like the spectrum it comes from.
    pub db: f32,
}

/// A level in dB as an RMS value in volts or amps.
pub fn linear(db: f64) -> f64 {
    10f64.powf(db / 20.0)
}

/// Lowest level reported, so that silence stays a number.
const FLOOR: f64 = 1e-9;

impl Spectrum {
    pub fn max_hz(&self) -> f64 {
        self.bin_hz * (self.db.len() - 1) as f64
    }

    /// Level of the bin nearest a frequency.
    pub fn level_at(&self, hz: f64) -> f32 {
        self.db[((hz / self.bin_hz).round().max(0.0) as usize).min(self.db.len() - 1)]
    }

    /// Frequency and level of the strongest component, away from 0 Hz.
    pub fn peak(&self) -> Option<(f64, f32)> {
        // The first bins belong to the DC level once a window is applied.
        const SKIP: usize = 6;
        let (i, &level) = self.db.iter().enumerate().skip(SKIP).max_by(|a, b| a.1.total_cmp(b.1))?;
        Some((self.refined(i), level))
    }

    /// Frequency of a peak at bin `i`, estimated between bins from its neighbours.
    fn refined(&self, i: usize) -> f64 {
        let mut shift = 0.0;
        if i > 0 && i + 1 < self.db.len() {
            let (a, b, c) = (self.db[i - 1] as f64, self.db[i] as f64, self.db[i + 1] as f64);
            let curve = a - 2.0 * b + c;
            if curve < 0.0 {
                shift = (0.5 * (a - c) / curve).clamp(-0.5, 0.5);
            }
        }
        (i as f64 + shift) * self.bin_hz
    }

    /// Up to `most` separate frequencies, strongest first, without 0 Hz. Left out are
    /// peaks that the window could have made from a stronger one, peaks close to the
    /// noise and anything more than `RANGE_DB` below the strongest.
    pub fn components(&self, most: usize) -> Vec<Component> {
        const RANGE_DB: f32 = 60.0;
        const ABOVE_NOISE_DB: f32 = 15.0;
        let lobe = self.window.lobe();
        let first = (lobe * self.padding).ceil() as usize;
        if first + 1 >= self.db.len() {
            return Vec::new();
        }
        // Most bins hold only noise, so the median is the noise level.
        let mut sorted = self.db[first..].to_vec();
        let middle = sorted.len() / 2;
        let noise = *sorted.select_nth_unstable_by(middle, f32::total_cmp).1;
        let strongest = self.db[first..].iter().copied().fold(f32::MIN, f32::max);
        let least = (strongest - RANGE_DB).max(noise + ABOVE_NOISE_DB);
        let mut peaks: Vec<usize> = (first..self.db.len())
            .filter(|&i| {
                let v = self.db[i];
                v >= least && v > self.db[i - 1] && self.db.get(i + 1).is_none_or(|&next| v >= next)
            })
            .collect();
        peaks.sort_by(|&a, &b| self.db[b].total_cmp(&self.db[a]));
        // The DC level leaks into its surroundings like any other component.
        let mut found = vec![0];
        for i in peaks {
            if found.len() > most {
                break;
            }
            let mut leaked = 0.0;
            let separate = found.iter().all(|&j: &usize| {
                let k = i.abs_diff(j) as f64 / self.padding;
                if k >= lobe {
                    leaked += linear(self.db[j] as f64) * self.window.leakage(k);
                }
                k >= lobe
            });
            if separate && linear(self.db[i] as f64) > 1.5 * leaked {
                found.push(i);
            }
        }
        found[1..].iter().map(|&i| Component { hz: self.refined(i), db: self.db[i] }).collect()
    }
}

/// Spectrum of samples taken `dt` seconds apart. The record is padded with zeros to
/// a power of two, which also draws the shape of the peaks more finely.
pub fn spectrum(d: &[f32], dt: f64, window: Window) -> Option<Spectrum> {
    if d.len() < 16 || dt <= 0.0 {
        return None;
    }
    let size = d.len().next_power_of_two();
    let mut re = vec![0.0; size];
    let mut im = vec![0.0; size];
    let mut gain = 0.0;
    for (i, &x) in d.iter().enumerate() {
        let w = window.weight(i, d.len());
        gain += w;
        re[i] = if x.is_finite() { x as f64 * w } else { 0.0 };
    }
    fft(&mut re, &mut im);
    let db = (0..=size / 2)
        .map(|k| {
            // Half of a component sits at the negative frequency, except at both ends.
            let both_sides = if k == 0 || k == size / 2 { 1.0 } else { 2.0 / std::f64::consts::SQRT_2 };
            let rms = re[k].hypot(im[k]) / gain * both_sides;
            (20.0 * rms.max(FLOOR).log10()) as f32
        })
        .collect();
    let padding = size as f64 / d.len() as f64;
    Some(Spectrum { bin_hz: 1.0 / (size as f64 * dt), db, window, padding })
}

/// In-place radix-2 FFT; the length must be a power of two.
fn fft(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    debug_assert!(n.is_power_of_two() && im.len() == n);
    // Bit-reversed order.
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let step = -2.0 * PI / len as f64;
        for k in 0..len / 2 {
            let (s, c) = (step * k as f64).sin_cos();
            for a in (k..n).step_by(len) {
                let b = a + len / 2;
                let (tr, ti) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
                (re[b], im[b]) = (re[a] - tr, im[a] - ti);
                re[a] += tr;
                im[a] += ti;
            }
        }
        len <<= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f64 = 1e-6;

    fn tone(n: usize, freq: f64, amplitude: f64, offset: f64) -> Vec<f32> {
        (0..n).map(|i| (offset + amplitude * (TAU * freq * i as f64 * DT).sin()) as f32).collect()
    }

    #[test]
    fn fft_matches_the_direct_sum() {
        let x: Vec<f64> = (0..32).map(|i| ((i * 37 % 11) as f64) - 5.0).collect();
        let (mut re, mut im) = (x.clone(), vec![0.0; 32]);
        fft(&mut re, &mut im);
        for k in 0..32 {
            let angle = |i: usize| -TAU * (k * i) as f64 / 32.0;
            let sr: f64 = x.iter().enumerate().map(|(i, v)| v * angle(i).cos()).sum();
            let si: f64 = x.iter().enumerate().map(|(i, v)| v * angle(i).sin()).sum();
            assert!((re[k] - sr).abs() < 1e-9 && (im[k] - si).abs() < 1e-9, "bin {k}");
        }
    }

    #[test]
    fn a_one_volt_sine_reads_minus_3_dbv() {
        // 5000 samples like a scope record, frequency between bins.
        let d = tone(5000, 12_345.0, 1.0, 0.0);
        for (window, tolerance) in [
            (Window::FlatTop, 0.05),
            (Window::Hann, 1.5),
            (Window::Hamming, 1.8),
            (Window::BlackmanHarris, 1.0),
            (Window::Rectangular, 4.0),
        ] {
            let (hz, level) = spectrum(&d, DT, window).unwrap().peak().unwrap();
            assert!((level + 3.01).abs() < tolerance, "{window:?}: {level}");
            assert!((hz - 12_345.0).abs() < 60.0, "{window:?}: {hz}");
        }
    }

    #[test]
    fn dc_reads_its_voltage_and_is_not_the_peak() {
        let s = spectrum(&tone(4096, 10_000.0, 0.1, 2.0), DT, Window::Hann).unwrap();
        assert!((s.db[0] - 6.02).abs() < 0.05, "{}", s.db[0]);
        assert!((s.peak().unwrap().0 - 10_000.0).abs() < 100.0);
    }

    #[test]
    fn components_are_the_tones_and_not_their_side_lobes() {
        // Two tones, the second 40 dB weaker, on a DC level. Frequencies between bins.
        let strong = tone(5000, 12_345.0, 1.0, 0.7);
        let weak = tone(5000, 61_234.0, 0.01, 0.0);
        let d: Vec<f32> = strong.iter().zip(&weak).map(|(a, b)| a + b).collect();
        for window in Window::ALL {
            let found = spectrum(&d, DT, window).unwrap().components(10);
            assert_eq!(found.len(), 2, "{window:?}: {found:?}");
            for (c, hz) in found.iter().zip([12_345.0, 61_234.0]) {
                assert!((c.hz - hz).abs() < 100.0, "{window:?}: {found:?}");
            }
        }
    }

    #[test]
    fn a_square_wave_has_its_odd_harmonics() {
        let d: Vec<f32> = (0..5000).map(|i| if i % 500 < 250 { 1.0 } else { -1.0 }).collect();
        for window in Window::ALL {
            let found = spectrum(&d, DT, window).unwrap().components(5);
            let orders: Vec<i64> = found.iter().map(|c| (c.hz / 2000.0).round() as i64).collect();
            assert_eq!(orders, [1, 3, 5, 7, 9], "{window:?}: {found:?}");
        }
    }

    #[test]
    fn silence_has_no_components() {
        assert!(spectrum(&[0.0; 1000], DT, Window::Hann).unwrap().components(10).is_empty());
        assert!(spectrum(&[1.5; 1000], DT, Window::Hann).unwrap().components(10).is_empty());
    }

    #[test]
    fn linear_levels() {
        assert!((linear(-3.0103) - std::f64::consts::FRAC_1_SQRT_2).abs() < 1e-5);
        let s = spectrum(&tone(4096, 10_000.0, 0.1, 2.0), DT, Window::Hann).unwrap();
        assert!((linear(s.level_at(0.0) as f64) - 2.0).abs() < 0.01);
    }

    #[test]
    fn frequency_axis() {
        let s = spectrum(&tone(1024, 1_000.0, 1.0, 0.0), DT, Window::Hann).unwrap();
        assert_eq!(s.db.len(), 513);
        assert!((s.max_hz() - 500_000.0).abs() < 1e-6);
        assert!(spectrum(&[0.0; 4], DT, Window::Hann).is_none());
    }
}
