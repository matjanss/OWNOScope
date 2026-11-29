//! Amplitude spectrum of a capture (FFT).

use std::f64::consts::{PI, TAU};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Window {
    Rectangular,
    Hann,
    BlackmanHarris,
    FlatTop,
}

impl Window {
    pub const ALL: [Window; 4] = [Window::Rectangular, Window::Hann, Window::BlackmanHarris, Window::FlatTop];

    pub fn label(self) -> &'static str {
        match self {
            Window::Rectangular => "Rectangular",
            Window::Hann => "Hann",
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
            Window::BlackmanHarris => cos(&[0.35875, -0.48829, 0.14128, -0.01168]),
            Window::FlatTop => cos(&[0.21557895, -0.41663158, 0.277263158, -0.083578947, 0.006947368]),
        }
    }
}

pub struct Spectrum {
    /// Width of one bin in hertz.
    pub bin_hz: f64,
    /// Level of each bin from 0 Hz to half the sample rate, in dB over 1 V (or 1 A) RMS.
    pub db: Vec<f32>,
}

/// Lowest level reported, so that silence stays a number.
const FLOOR: f64 = 1e-9;

impl Spectrum {
    pub fn max_hz(&self) -> f64 {
        self.bin_hz * (self.db.len() - 1) as f64
    }

    /// Frequency and level of the strongest component, away from 0 Hz. The position
    /// between bins is estimated from the neighbours.
    pub fn peak(&self) -> Option<(f64, f32)> {
        // The first bins belong to the DC level once a window is applied.
        const SKIP: usize = 6;
        let (i, &level) = self.db.iter().enumerate().skip(SKIP).max_by(|a, b| a.1.total_cmp(b.1))?;
        let mut shift = 0.0;
        if i + 1 < self.db.len() {
            let (a, b, c) = (self.db[i - 1] as f64, level as f64, self.db[i + 1] as f64);
            let curve = a - 2.0 * b + c;
            if curve < 0.0 {
                shift = (0.5 * (a - c) / curve).clamp(-0.5, 0.5);
            }
        }
        Some(((i as f64 + shift) * self.bin_hz, level))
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
    Some(Spectrum { bin_hz: 1.0 / (size as f64 * dt), db })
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
        for (window, tolerance) in
            [(Window::FlatTop, 0.05), (Window::Hann, 1.5), (Window::BlackmanHarris, 1.0), (Window::Rectangular, 4.0)]
        {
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
    fn frequency_axis() {
        let s = spectrum(&tone(1024, 1_000.0, 1.0, 0.0), DT, Window::Hann).unwrap();
        assert_eq!(s.db.len(), 513);
        assert!((s.max_hz() - 500_000.0).abs() < 1e-6);
        assert!(spectrum(&[0.0; 4], DT, Window::Hann).is_none());
    }
}
