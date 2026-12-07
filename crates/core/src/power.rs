//! Readings for power work: ripple, the harmonics of the mains, and with voltage on
//! one channel and current on the other, real and apparent power.

use std::f64::consts::TAU;

/// Harmonics read, the fundamental being the first.
pub const HARMONICS: usize = 40;
/// Where a mains frequency is looked for.
pub const MAINS: std::ops::RangeInclusive<f64> = 45.0..=65.0;
/// Fewest periods on screen for harmonics.
const FEWEST_PERIODS: f64 = 1.0;
/// Least part of the signal's variation a sine has to explain to be its frequency.
const LEAST_PART: f64 = 0.25;

/// What lies on top of the DC level of a channel.
#[derive(Clone, Copy, Debug)]
pub struct Ripple {
    pub mean: f64,
    /// RMS of what is left without the mean.
    pub ac_rms: f64,
    pub peak_to_peak: f64,
}

pub fn ripple(d: &[f32]) -> Option<Ripple> {
    if d.is_empty() {
        return None;
    }
    let n = d.len() as f64;
    let mean = d.iter().map(|&v| v as f64).sum::<f64>() / n;
    let ac_rms = (d.iter().map(|&v| (v as f64 - mean).powi(2)).sum::<f64>() / n).sqrt();
    let (lo, hi) = d.iter().fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
    Some(Ripple { mean, ac_rms, peak_to_peak: (hi - lo) as f64 })
}

/// Cosine and sine parts of the component at `hz`, as amplitudes.
fn component(d: &[f32], dt: f64, hz: f64) -> (f64, f64) {
    // The mean goes first: over periods not quite whole it would spill into the rest.
    let mean = d.iter().map(|&v| v as f64).sum::<f64>() / d.len() as f64;
    let (mut re, mut im) = (0.0, 0.0);
    for (i, &v) in d.iter().enumerate() {
        let (s, c) = (TAU * hz * dt * i as f64).sin_cos();
        re += (v as f64 - mean) * c;
        im += (v as f64 - mean) * s;
    }
    (2.0 * re / d.len() as f64, 2.0 * im / d.len() as f64)
}

/// How much of the signal's variation is a sine at `hz` beside a level, as a part.
/// The samples count for less towards the ends (Hann): else the other harmonics of a
/// few periods pull the best frequency aside.
fn explained(d: &[f32], dt: f64, hz: f64) -> f64 {
    let (mut m, mut v, mut squares) = ([[0.0f64; 3]; 3], [0.0f64; 3], 0.0);
    for (i, &x) in d.iter().enumerate() {
        let w = 0.5 - 0.5 * (TAU * (i as f64 + 0.5) / d.len() as f64).cos();
        let (s, c) = (TAU * hz * dt * i as f64).sin_cos();
        let basis = [1.0, c, s];
        for r in 0..3 {
            for k in 0..3 {
                m[r][k] += w * basis[r] * basis[k];
            }
            v[r] += w * basis[r] * x as f64;
        }
        squares += w * (x as f64).powi(2);
    }
    let level = v[0] * v[0] / m[0][0];
    let fitted = solve(m, v).map_or(level, |c| (0..3).map(|r| c[r] * v[r]).sum::<f64>());
    (fitted - level) / (squares - level).max(1e-30)
}

/// Solve three equations in three unknowns.
fn solve(mut m: [[f64; 3]; 3], mut v: [f64; 3]) -> Option<[f64; 3]> {
    for col in 0..3 {
        let pivot = (col..3).max_by(|&a, &b| m[a][col].abs().total_cmp(&m[b][col].abs()))?;
        if m[pivot][col].abs() < 1e-12 {
            return None;
        }
        m.swap(col, pivot);
        v.swap(col, pivot);
        for row in col + 1..3 {
            let f = m[row][col] / m[col][col];
            for k in col..3 {
                m[row][k] -= f * m[col][k];
            }
            v[row] -= f * v[col];
        }
    }
    let mut x = [0.0; 3];
    for r in (0..3).rev() {
        x[r] = (v[r] - (r + 1..3).map(|k| m[r][k] * x[k]).sum::<f64>()) / m[r][r];
    }
    Some(x)
}

/// The mains frequency in the signal: the sine that fits it best.
pub fn mains_frequency(d: &[f32], dt: f64) -> Option<f64> {
    let (lo, hi) = (*MAINS.start(), *MAINS.end());
    if d.len() < 16 || d.len() as f64 * dt * lo < FEWEST_PERIODS {
        return None;
    }
    // A thousand values are enough to find a slow sine, and quicker. Each is the mean
    // of its samples: picking one of them would let an edge that moves by a sample
    // seem to move by all of them.
    let every = (d.len() / 1000).max(1);
    let thin: Vec<f32> = d.chunks_exact(every).map(|c| c.iter().sum::<f32>() / every as f32).collect();
    let step = dt * every as f64;
    let fit = |hz: f64| explained(&thin, step, hz);
    let coarse = (0..=100).map(|i| lo - 1.0 + (hi - lo + 2.0) * i as f64 / 100.0);
    let mut best = coarse.max_by(|&a, &b| fit(a).total_cmp(&fit(b)))?;
    let mut width = (hi - lo + 2.0) / 100.0;
    for _ in 0..6 {
        let around = (-5..=5).map(|i| best + width * i as f64 / 5.0);
        best = around.max_by(|&a, &b| fit(a).total_cmp(&fit(b)))?;
        width /= 5.0;
    }
    (MAINS.contains(&best) && fit(best) > LEAST_PART).then_some(best)
}

/// The samples that make up whole periods of `hz`, from the first.
fn whole_periods(len: usize, dt: f64, hz: f64) -> Option<usize> {
    // A thousandth of a period short still counts as whole.
    let periods = (len as f64 * dt * hz + 1e-3).floor();
    let samples = (periods / (hz * dt)).round() as usize;
    (periods >= 1.0).then_some(samples.min(len))
}

/// A harmonic and its RMS value.
#[derive(Clone, Copy, Debug)]
pub struct Harmonic {
    pub number: usize,
    pub rms: f64,
}

#[derive(Clone, Debug)]
pub struct Harmonics {
    pub fundamental_hz: f64,
    pub periods: u32,
    /// From the fundamental up to the 40th, or as far as the sampling reaches.
    pub list: Vec<Harmonic>,
    /// The harmonics above the first together, as a part of the first.
    pub thd: f64,
}

/// The harmonics of `hz` over its whole periods in the samples. `None` with less than
/// one period, or without a fundamental.
pub fn harmonics(d: &[f32], dt: f64, hz: f64) -> Option<Harmonics> {
    if !(hz > 0.0 && dt > 0.0) {
        return None;
    }
    let n = whole_periods(d.len(), dt, hz)?;
    let d = &d[..n];
    let list: Vec<Harmonic> = (1..=HARMONICS)
        .take_while(|&k| k as f64 * hz < 0.45 / dt)
        .map(|number| {
            let (re, im) = component(d, dt, number as f64 * hz);
            Harmonic { number, rms: re.hypot(im) / std::f64::consts::SQRT_2 }
        })
        .collect();
    let first = list.first()?.rms;
    if first <= 0.0 {
        return None;
    }
    let others = list[1..].iter().map(|h| h.rms * h.rms).sum::<f64>().sqrt();
    let periods = (n as f64 * dt * hz).round() as u32;
    Some(Harmonics { fundamental_hz: hz, periods, list, thd: others / first })
}

/// What a voltage and a current deliver.
#[derive(Clone, Copy, Debug)]
pub struct Power {
    pub volts_rms: f64,
    pub amps_rms: f64,
    /// Mean of voltage times current: watts.
    pub real: f64,
    /// Product of the RMS values: volt-amperes.
    pub apparent: f64,
    /// What is apparent and not real: var, without a sign.
    pub reactive: f64,
    /// Real over apparent power; negative where power flows back.
    pub factor: Option<f64>,
    /// Cosine of the angle between the fundamentals, with a fundamental.
    pub displacement: Option<f64>,
    /// Whether it was taken over whole periods.
    pub whole: bool,
}

/// Power over whole periods of `hz` when it is given and fits, else over everything.
pub fn power(volts: &[f32], amps: &[f32], dt: f64, hz: Option<f64>) -> Option<Power> {
    let len = volts.len().min(amps.len());
    if len == 0 {
        return None;
    }
    let periods = hz.and_then(|f| whole_periods(len, dt, f));
    let n = periods.unwrap_or(len);
    let (v, i) = (&volts[..n], &amps[..n]);
    let mean = |f: &dyn Fn(usize) -> f64| (0..n).map(f).sum::<f64>() / n as f64;
    let real = mean(&|k| v[k] as f64 * i[k] as f64);
    let volts_rms = mean(&|k| (v[k] as f64).powi(2)).sqrt();
    let amps_rms = mean(&|k| (i[k] as f64).powi(2)).sqrt();
    let apparent = volts_rms * amps_rms;
    let displacement = hz.filter(|_| periods.is_some()).and_then(|f| {
        let (a, b) = (component(v, dt, f), component(i, dt, f));
        let size = a.0.hypot(a.1) * b.0.hypot(b.1);
        (size > 0.0).then(|| (a.0 * b.0 + a.1 * b.1) / size)
    });
    Some(Power {
        volts_rms,
        amps_rms,
        real,
        apparent,
        reactive: (apparent * apparent - real * real).max(0.0).sqrt(),
        factor: (apparent > 0.0).then(|| real / apparent),
        displacement,
        whole: periods.is_some(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f64 = 2e-5;

    /// 100 ms of a sine of `hz` with a third harmonic of a tenth of it, on 1 V.
    fn mains(hz: f64, phase: f64) -> Vec<f32> {
        (0..5000)
            .map(|i| {
                let x = TAU * hz * i as f64 * DT + phase;
                (1.0 + 10.0 * x.sin() + (3.0 * x).sin()) as f32
            })
            .collect()
    }

    #[test]
    fn a_sample_of_slip_barely_moves_the_mains_frequency() {
        // Ten periods of 50 Hz whose edges fall where samples are thinned out; from
        // the middle on they come one sample late, as two clocks drift.
        let d: Vec<f32> =
            (0..5000).map(|i| if (i - usize::from(i > 2000)) / 250 % 2 == 1 { 3.3 } else { 0.0 }).collect();
        let hz = mains_frequency(&d, 40e-6).unwrap();
        assert!((hz - 50.0).abs() < 0.04, "{hz}");
    }

    #[test]
    fn the_mains_frequency_and_its_harmonics() {
        for hz in [49.93, 50.0, 60.07] {
            let d = mains(hz, 0.7);
            let found = mains_frequency(&d, DT).unwrap();
            assert!((found - hz).abs() < 0.05, "{found} {hz}");
            let h = harmonics(&d, DT, found).unwrap();
            assert!((h.list[0].rms - 10.0 / 2f64.sqrt()).abs() < 0.03, "{}", h.list[0].rms);
            assert!((h.list[2].rms - 1.0 / 2f64.sqrt()).abs() < 0.03, "{}", h.list[2].rms);
            assert!(h.list[1].rms < 0.05 && (h.thd - 0.1).abs() < 0.005, "{}", h.thd);
            assert_eq!((h.list.len(), h.periods >= 4), (HARMONICS, true));
        }
        // Too short, and no mains in it.
        assert!(mains_frequency(&mains(50.0, 0.0)[..500], DT).is_none());
        let fast: Vec<f32> = (0..5000).map(|i| (TAU * 200.0 * i as f64 * DT).sin() as f32).collect();
        assert!(mains_frequency(&fast, DT).is_none());
    }

    #[test]
    fn the_harmonics_of_a_square_wave_do_not_pull_the_frequency_aside() {
        // Ten periods or so, begun at any phase.
        for (hz, from) in [(50.0, 0.003), (50.0, 0.0071), (49.8, 0.012), (60.0, 0.0)] {
            let d: Vec<f32> =
                (0..5000).map(|i| if (hz * (from + i as f64 * 4e-5)).fract() < 0.5 { 3.3 } else { 0.0 }).collect();
            let found = mains_frequency(&d, 4e-5).unwrap();
            assert!((found - hz).abs() < 0.03, "{found} {hz} {from}");
        }
    }

    #[test]
    fn ripple_is_what_lies_on_the_level() {
        let r = ripple(&mains(50.0, 0.0)).unwrap();
        assert!((r.mean - 1.0).abs() < 0.01 && (r.ac_rms - (50.5f64).sqrt()).abs() < 0.01, "{r:?}");
        assert!(r.peak_to_peak > 17.0);
        assert!(ripple(&[]).is_none());
    }

    #[test]
    fn real_and_apparent_power() {
        let wave = |amplitude: f64, phase: f64| -> Vec<f32> {
            (0..5000).map(|i| (amplitude * (TAU * 50.0 * i as f64 * DT + phase).sin()) as f32).collect()
        };
        // 325 V and 2 A peak, the current 60 degrees late: 162.5 W of 325 VA.
        let p = power(&wave(325.0, 0.0), &wave(2.0, -TAU / 6.0), DT, Some(50.0)).unwrap();
        assert!((p.apparent - 325.0).abs() < 0.1 && (p.real - 162.5).abs() < 0.1, "{p:?}");
        assert!((p.reactive - 281.46).abs() < 0.2 && (p.factor.unwrap() - 0.5).abs() < 1e-3);
        assert!((p.displacement.unwrap() - 0.5).abs() < 1e-3 && p.whole);
        // Backwards, and without a fundamental.
        let back = power(&wave(1.0, 0.0), &wave(-1.0, 0.0), DT, None).unwrap();
        assert!((back.factor.unwrap() + 1.0).abs() < 1e-6 && !back.whole && back.displacement.is_none());
        assert!(power(&wave(1.0, 0.0), &[0.0; 100], DT, None).unwrap().factor.is_none());
    }
}
