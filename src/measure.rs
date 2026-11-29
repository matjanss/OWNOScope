//! Automatic measurements, edge finding and the channel-to-channel delay.

use serde::{Deserialize, Serialize};

use crate::acquisition::Frame;
use crate::settings::Slope;

#[derive(Clone, Copy, Debug, Default)]
pub struct ChanMeas {
    pub vmax: f64,
    pub vmin: f64,
    pub vpp: f64,
    pub mean: f64,
    pub rms: f64,
    pub freq: Option<f64>,
    pub period: Option<f64>,
    pub duty: Option<f64>,
    pub rise: Option<f64>,
}

/// Times (relative to the trigger) of crossings of `level` with hysteresis.
pub fn edges(d: &[f32], t0: f64, dt: f64, level: f64, hyst: f64, slope: Slope) -> Vec<f64> {
    let (level, hyst) = (level as f32, hyst as f32);
    let mut out = Vec::new();
    let mut armed = false;
    for i in 1..d.len() {
        let (a, b) = (d[i - 1], d[i]);
        match slope {
            Slope::Rising => {
                if a < level - hyst {
                    armed = true;
                }
                if armed && a < level && b >= level {
                    let f = ((level - a) / (b - a)).clamp(0.0, 1.0) as f64;
                    out.push(t0 + ((i - 1) as f64 + f) * dt);
                    armed = false;
                }
            }
            Slope::Falling => {
                if a > level + hyst {
                    armed = true;
                }
                if armed && a > level && b <= level {
                    let f = ((a - level) / (a - b)).clamp(0.0, 1.0) as f64;
                    out.push(t0 + ((i - 1) as f64 + f) * dt);
                    armed = false;
                }
            }
        }
    }
    out
}

/// Voltage readings always; timing readings only when the swing reaches `min_swing`.
pub fn measure(d: &[f32], t0: f64, dt: f64, min_swing: f64) -> Option<ChanMeas> {
    if d.len() < 2 {
        return None;
    }
    let mut m = ChanMeas { vmax: f64::MIN, vmin: f64::MAX, ..Default::default() };
    let mut sum = 0.0;
    let mut sq = 0.0;
    for &x in d {
        let x = x as f64;
        m.vmax = m.vmax.max(x);
        m.vmin = m.vmin.min(x);
        sum += x;
        sq += x * x;
    }
    let n = d.len() as f64;
    m.vpp = m.vmax - m.vmin;
    m.mean = sum / n;
    m.rms = (sq / n).sqrt();
    if m.vpp >= min_swing.max(1e-9) {
        let mid = (m.vmax + m.vmin) / 2.0;
        let hyst = m.vpp * 0.1;
        let up = edges(d, t0, dt, mid, hyst, Slope::Rising);
        let down = edges(d, t0, dt, mid, hyst, Slope::Falling);
        if up.len() >= 2 {
            let p = (up[up.len() - 1] - up[0]) / (up.len() - 1) as f64;
            if p > 0.0 {
                m.period = Some(p);
                m.freq = Some(1.0 / p);
                // Duty: high time after the first rising edge.
                if let Some(f) = down.iter().find(|&&t| t > up[0]) {
                    m.duty = Some(((f - up[0]) / p).clamp(0.0, 1.0));
                }
            }
        }
        // 10 %..90 % rise time of the first rising edge.
        let lo = m.vmin + 0.1 * m.vpp;
        let hi = m.vmin + 0.9 * m.vpp;
        let r_lo = edges(d, t0, dt, lo, hyst * 0.5, Slope::Rising);
        let r_hi = edges(d, t0, dt, hi, hyst * 0.5, Slope::Rising);
        if let Some(&a) = r_lo.first()
            && let Some(&b) = r_hi.iter().find(|&&t| t >= a)
            && m.period.is_none_or(|p| b - a < p / 2.0)
        {
            m.rise = Some(b - a);
        }
    }
    Some(m)
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct DelaySettings {
    pub from_ch: usize,
    pub from_slope: Slope,
    pub to_ch: usize,
    pub to_slope: Slope,
}

impl Default for DelaySettings {
    fn default() -> Self {
        DelaySettings { from_ch: 0, from_slope: Slope::Rising, to_ch: 1, to_slope: Slope::Rising }
    }
}

/// Result of one delay measurement: the two edge times relative to the trigger.
#[derive(Clone, Copy, Debug)]
pub struct DelayHit {
    pub t_from: f64,
    pub t_to: f64,
}

impl DelayHit {
    pub fn delay(&self) -> f64 {
        self.t_to - self.t_from
    }
}

/// Time from an edge on one channel to the next edge on the other (50 % levels).
/// The reference edge is the one closest to the trigger point.
pub fn delay(frame: &Frame, ds: &DelaySettings, t_left: f64, t_right: f64, min_swing: [f64; 2]) -> Option<DelayHit> {
    let get = |c: usize| -> Option<(&[f32], f64)> {
        let d = frame.ch[c].as_ref()?;
        let r = frame.range(t_left, t_right, d.len());
        let t0 = frame.t0 + r.start as f64 * frame.dt;
        Some((&d[r], t0))
    };
    let (a, ta0) = get(ds.from_ch)?;
    let (b, tb0) = get(ds.to_ch)?;
    let ma = measure(a, ta0, frame.dt, min_swing[ds.from_ch])?;
    let mb = measure(b, tb0, frame.dt, min_swing[ds.to_ch])?;
    if ma.vpp < min_swing[ds.from_ch] || mb.vpp < min_swing[ds.to_ch] {
        return None;
    }
    let ea = edges(a, ta0, frame.dt, (ma.vmax + ma.vmin) / 2.0, ma.vpp * 0.1, ds.from_slope);
    let eb = edges(b, tb0, frame.dt, (mb.vmax + mb.vmin) / 2.0, mb.vpp * 0.1, ds.to_slope);
    let t_from = *ea.iter().min_by(|x, y| x.abs().partial_cmp(&y.abs()).unwrap())?;
    // Next edge strictly after the reference (skip the very same edge when both are one channel).
    let min_gap = frame.dt * 0.5;
    let t_to = *eb.iter().find(|&&t| t > t_from + min_gap)?;
    Some(DelayHit { t_from, t_to })
}

/// Running statistics over many captures.
#[derive(Clone, Debug, Default)]
pub struct Stats {
    pub n: u64,
    pub sum: f64,
    pub sq: f64,
    pub min: f64,
    pub max: f64,
    pub last: f64,
    pub history: std::collections::VecDeque<f64>,
}

impl Stats {
    pub fn add(&mut self, v: f64) {
        if self.n == 0 {
            self.min = v;
            self.max = v;
        }
        self.n += 1;
        self.sum += v;
        self.sq += v * v;
        self.min = self.min.min(v);
        self.max = self.max.max(v);
        self.last = v;
        self.history.push_back(v);
        while self.history.len() > 300 {
            self.history.pop_front();
        }
    }
    pub fn mean(&self) -> f64 {
        self.sum / self.n.max(1) as f64
    }
    pub fn std(&self) -> f64 {
        if self.n < 2 {
            return 0.0;
        }
        let m = self.mean();
        ((self.sq / self.n as f64 - m * m).max(0.0)).sqrt()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;
    use crate::testutil::{DT, frame, square};

    #[test]
    fn square_wave_readings() {
        let m = measure(&square(5000, 1000, 100, 0.0, 3.0), 0.0, DT, 0.1).unwrap();
        assert_eq!((m.vmin, m.vmax, m.vpp), (0.0, 3.0, 3.0));
        assert!((m.mean - 1.5).abs() < 1e-6);
        assert!((m.rms - (4.5f64).sqrt()).abs() < 1e-6);
        assert!((m.freq.unwrap() - 1000.0).abs() < 1e-6);
        assert!((m.duty.unwrap() - 0.5).abs() < 1e-6);
    }

    #[test]
    fn rise_time_of_a_ramp() {
        // 0 to 1 V in 100 samples: 10 % to 90 % takes 80 samples.
        let d: Vec<f32> = (0..400).map(|i| ((i as f32 - 100.0) / 100.0).clamp(0.0, 1.0)).collect();
        let m = measure(&d, 0.0, DT, 0.1).unwrap();
        assert!((m.rise.unwrap() - 80.0 * DT).abs() < DT * 0.01);
        assert!(m.freq.is_none());
    }

    #[test]
    fn too_short_or_flat() {
        assert!(measure(&[1.0], 0.0, DT, 0.1).is_none());
        let m = measure(&[1.0; 10], 0.0, DT, 0.1).unwrap();
        assert!(m.freq.is_none() && m.rise.is_none());
    }

    #[test]
    fn edges_ignore_wiggle_inside_the_hysteresis() {
        let d = [0.0, 0.6, 0.45, 0.55, 1.0, 0.0, 1.0];
        let up = edges(&d, 0.0, 1.0, 0.5, 0.2, Slope::Rising);
        assert_eq!(up.len(), 2);
        assert_eq!(edges(&d, 0.0, 1.0, 0.5, 0.2, Slope::Falling).len(), 1);
    }

    #[test]
    fn delay_between_channels_and_within_one() {
        let f = frame(
            Settings::default(),
            [Some(square(5000, 1000, 100, 0.0, 3.0)), Some(square(5000, 1000, 330, 0.0, 2.0))],
        );
        let ds = DelaySettings::default();
        let h = delay(&f, &ds, 0.0, 1.0, [0.1; 2]).unwrap();
        assert!((h.delay() - 230.0 * DT).abs() < 1e-12);
        // Rising to the next rising edge of the same channel is the period.
        let same = DelaySettings { to_ch: 0, ..ds };
        assert!((delay(&f, &same, 0.0, 1.0, [0.1; 2]).unwrap().delay() - 1000.0 * DT).abs() < 1e-12);
        // Rising to falling is the high time.
        let width = DelaySettings { to_ch: 0, to_slope: Slope::Falling, ..ds };
        assert!((delay(&f, &width, 0.0, 1.0, [0.1; 2]).unwrap().delay() - 500.0 * DT).abs() < 1e-12);
    }

    #[test]
    fn statistics() {
        let mut s = Stats::default();
        for v in [1.0, 2.0, 3.0] {
            s.add(v);
        }
        assert_eq!((s.n, s.min, s.max, s.mean()), (3, 1.0, 3.0, 2.0));
        assert!((s.std() - (2.0f64 / 3.0).sqrt()).abs() < 1e-12);
    }
}
