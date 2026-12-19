//! Thiele-Small parameters of a loudspeaker driver from its impedance curve (free air:
//! Re, Fs, Qms, Qes, Qts), and Vas from a second curve with the driver loaded: a known
//! sealed box, or a known added mass. Pure, tested.

use std::f64::consts::PI;

use crate::impedance::Impedance;

/// What a free-air curve says about the driver.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct FreeAir {
    /// Voice-coil resistance, ohms.
    pub re: f64,
    /// Resonance, hertz.
    pub fs: f64,
    /// Impedance at resonance, ohms.
    pub zmax: f64,
    pub qms: f64,
    pub qes: f64,
    pub qts: f64,
}

/// Air's density (kg/m³) and speed of sound (m/s) at 20 °C, for Vas.
const RHO: f64 = 1.204;
const C: f64 = 343.0;

/// The frequency where the curve crosses `level`, found between `from` and `to` (indices,
/// walking outwards from the peak at `from`): linear in log frequency and in ohms.
fn crossing(z: &[Impedance], from: usize, step: isize, level: f64) -> Option<f64> {
    let mut i = from as isize;
    while (i + step) >= 0 && ((i + step) as usize) < z.len() {
        let (a, b) = (&z[i as usize], &z[(i + step) as usize]);
        if b.magnitude <= level {
            let t = (a.magnitude - level) / (a.magnitude - b.magnitude);
            return Some((a.hz.ln() + t * (b.hz.ln() - a.hz.ln())).exp());
        }
        i += step;
    }
    None
}

/// Fs, Re and the Q factors from a curve sorted by rising frequency. `None` where it has
/// no peak with a rise and fall of its own, or the half-power points are off the curve.
pub fn free_air(z: &[Impedance]) -> Option<FreeAir> {
    if z.len() < 8 || z.windows(2).any(|w| w[1].hz <= w[0].hz) {
        return None;
    }
    let peak = (0..z.len()).max_by(|&a, &b| z[a].magnitude.total_cmp(&z[b].magnitude))?;
    if peak == 0 || peak == z.len() - 1 {
        return None;
    }
    // The top of the peak, refined by a parabola through it and its neighbours (in log f).
    let (l, m, r) = (z[peak - 1].magnitude, z[peak].magnitude, z[peak + 1].magnitude);
    let (x0, x1, x2) = (z[peak - 1].hz.ln(), z[peak].hz.ln(), z[peak + 1].hz.ln());
    let denom = (x0 - x1) * (x0 - x2) * (x1 - x2);
    let (zmax, fs) = if denom.abs() > 0.0 {
        let a = (x2 * (m - l) + x1 * (l - r) + x0 * (r - m)) / denom;
        let b = (x2 * x2 * (l - m) + x1 * x1 * (r - l) + x0 * x0 * (m - r)) / denom;
        if a < 0.0 {
            let x = -b / (2.0 * a);
            if x > x0 && x < x2 {
                let y = a * x * x + b * x + (m - a * x1 * x1 - b * x1);
                (y.max(m), x.exp())
            } else {
                (m, z[peak].hz)
            }
        } else {
            (m, z[peak].hz)
        }
    } else {
        (m, z[peak].hz)
    };
    // Re is the smallest resistance (real part) the curve shows: the magnitude below
    // resonance still carries the motional branch's reactance.
    let re = z.iter().map(|p| p.real()).fold(f64::INFINITY, f64::min);
    let r0 = zmax / re;
    if re.is_nan() || re <= 0.0 || r0.is_nan() || r0 <= 1.2 {
        return None;
    }
    let level = re * r0.sqrt();
    let f1 = crossing(z, peak, -1, level)?;
    let f2 = crossing(z, peak, 1, level)?;
    let qms = fs * r0.sqrt() / (f2 - f1);
    let qes = qms / (r0 - 1.0);
    Some(FreeAir { re, fs, zmax, qms, qes, qts: qms * qes / (qms + qes) })
}

/// Vas in litres from the same driver in a sealed box of `box_litres`, whose curve is
/// `boxed`: Vas = Vb · (Fc · Qec / (Fs · Qes) − 1).
pub fn vas_from_box(free: &FreeAir, boxed: &[Impedance], box_litres: f64) -> Option<f64> {
    let b = self::free_air(boxed)?;
    if box_litres.is_nan() || box_litres <= 0.0 {
        return None;
    }
    // Qec of the boxed driver: its electrical Q with the box's stiffness in.
    let qec = b.qes;
    let vas = box_litres * (b.fs * qec / (free.fs * free.qes) - 1.0);
    (vas.is_finite() && vas > 0.0).then_some(vas)
}

/// Vas in litres, and the moving mass in grams, from the driver with `added_grams` fixed
/// to its cone, whose curve is `loaded`; `diameter_cm` is the cone's effective diameter.
pub fn vas_from_mass(free: &FreeAir, loaded: &[Impedance], added_grams: f64, diameter_cm: f64) -> Option<(f64, f64)> {
    let l = self::free_air(loaded)?;
    if added_grams.is_nan() || added_grams <= 0.0 || diameter_cm.is_nan() || diameter_cm <= 0.0 || l.fs >= free.fs {
        return None;
    }
    let mms = added_grams / 1000.0 / ((free.fs / l.fs).powi(2) - 1.0);
    let cms = 1.0 / ((2.0 * PI * free.fs).powi(2) * mms);
    let sd = PI * (diameter_cm / 200.0).powi(2);
    let vas = RHO * C * C * sd * sd * cms;
    Some((vas * 1000.0, mms * 1000.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bode;

    /// The impedance of a driver: Re plus a little inductance plus the motional branch.
    fn driver(re: f64, le: f64, fs: f64, qms: f64, qes: f64, hz: f64) -> Impedance {
        let w = 2.0 * PI * hz;
        let res = re * qms / qes;
        let x = qms * (hz / fs - fs / hz);
        // Res / (1 + jx)
        let d = 1.0 + x * x;
        let (mr, mi) = (res / d, -res * x / d);
        let (zr, zi) = (re + mr, w * le + mi);
        Impedance { hz, magnitude: zr.hypot(zi), phase_deg: zi.atan2(zr).to_degrees() }
    }

    fn curve(f: impl Fn(f64) -> Impedance) -> Vec<Impedance> {
        bode::frequencies(10.0, 2000.0, 60).into_iter().map(f).collect()
    }

    #[test]
    fn free_air_finds_the_parameters_it_was_made_from() {
        let z = curve(|hz| driver(6.4, 0.0, 45.0, 4.0, 0.5, hz));
        let t = free_air(&z).unwrap();
        assert!((t.re - 6.4).abs() / 6.4 < 0.03, "re {}", t.re);
        assert!((t.fs - 45.0).abs() / 45.0 < 0.02, "fs {}", t.fs);
        assert!((t.qms - 4.0).abs() / 4.0 < 0.06, "qms {}", t.qms);
        assert!((t.qes - 0.5).abs() / 0.5 < 0.06, "qes {}", t.qes);
        assert!((t.qts - 4.0 * 0.5 / 4.5).abs() < 0.04, "qts {}", t.qts);
    }

    #[test]
    fn a_small_voice_coil_inductance_changes_little() {
        let z = curve(|hz| driver(6.4, 0.5e-3, 45.0, 4.0, 0.5, hz));
        let t = free_air(&z).unwrap();
        assert!((t.fs - 45.0).abs() / 45.0 < 0.03 && (t.qts - 0.444).abs() < 0.06);
    }

    #[test]
    fn no_peak_no_answer() {
        let flat = curve(|hz| Impedance { hz, magnitude: 8.0, phase_deg: 0.0 });
        assert!(free_air(&flat).is_none());
        let rising = curve(|hz| Impedance { hz, magnitude: 1.0 + hz / 100.0, phase_deg: 0.0 });
        assert!(free_air(&rising).is_none());
        assert!(free_air(&[]).is_none());
    }

    #[test]
    fn vas_from_a_sealed_box() {
        // A box stiffens the driver: Fc = Fs·√(1 + Vas/Vb), and Qec scales the same way.
        let (fs, qms, qes, vas) = (45.0, 4.0, 0.5, 60.0);
        let vb: f64 = 30.0;
        let k = (1.0 + vas / vb).sqrt();
        let free = free_air(&curve(|hz| driver(6.4, 0.0, fs, qms, qes, hz))).unwrap();
        let boxed = curve(|hz| driver(6.4, 0.0, fs * k, qms * k, qes * k, hz));
        let v = vas_from_box(&free, &boxed, vb).unwrap();
        assert!((v - vas).abs() / vas < 0.15, "vas {v}");
    }

    #[test]
    fn mass_and_vas_from_an_added_mass() {
        // Mms 20 g, Fs 45 Hz; 10 g added lowers Fs by √(20/30).
        let free = free_air(&curve(|hz| driver(6.4, 0.0, 45.0, 4.0, 0.5, hz))).unwrap();
        let loaded = curve(|hz| driver(6.4, 0.0, 45.0 * (20.0f64 / 30.0).sqrt(), 4.0, 0.5, hz));
        let (vas, mms) = vas_from_mass(&free, &loaded, 10.0, 16.0).unwrap();
        assert!((mms - 20.0).abs() < 2.0, "mms {mms}");
        let cms = 1.0 / ((2.0 * PI * 45.0f64).powi(2) * 0.020);
        let want = RHO * C * C * (PI * 0.08 * 0.08f64).powi(2) * cms * 1000.0;
        assert!((vas - want).abs() / want < 0.1, "vas {vas} want {want}");
        assert!(vas_from_mass(&free, &loaded, 0.0, 16.0).is_none());
    }
}
