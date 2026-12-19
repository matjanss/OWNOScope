//! Impedance from a sweep through a reference resistor. The source drives `rref` in series
//! with the device under test; the input channel sees the source side of the pair, the
//! output channel the device. Their ratio H (output over input, as the Bode plot reads it)
//! gives Z = rref · H / (1 − H). Pure, tested.

use crate::bode::Point;

/// The impedance at one frequency.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Impedance {
    pub hz: f64,
    /// Ohms.
    pub magnitude: f64,
    /// Degrees, -180 to 180; positive where the device is inductive.
    pub phase_deg: f64,
}

impl Impedance {
    pub fn real(&self) -> f64 {
        self.magnitude * self.phase_deg.to_radians().cos()
    }
    pub fn imaginary(&self) -> f64 {
        self.magnitude * self.phase_deg.to_radians().sin()
    }
}

/// The impedance behind one point of the response. `None` where the reading cannot say:
/// the device and the source side read alike (an open circuit, H = 1) or `rref` is no
/// resistor.
pub fn from_point(p: &Point, rref: f64) -> Option<Impedance> {
    if !(rref.is_finite() && rref > 0.0) {
        return None;
    }
    let gain = 10f64.powf(p.gain_db / 20.0);
    let (s, c) = p.phase_deg.to_radians().sin_cos();
    let (hr, hi) = (gain * c, gain * s);
    // Z = rref · H / (1 − H)
    let (dr, di) = (1.0 - hr, -hi);
    let d = dr * dr + di * di;
    if d.is_nan() || d <= 1e-12 || !gain.is_finite() {
        return None;
    }
    let (zr, zi) = (rref * (hr * dr + hi * di) / d, rref * (hi * dr - hr * di) / d);
    Some(Impedance { hz: p.hz, magnitude: zr.hypot(zi), phase_deg: zi.atan2(zr).to_degrees() })
}

/// The whole curve, points that cannot be read left out.
pub fn curve(points: &[Point], rref: f64) -> Vec<Impedance> {
    points.iter().filter_map(|p| from_point(p, rref)).collect()
}

/// CSV of a curve: frequency, magnitude, phase, resistance and reactance.
pub fn csv(curve: &[Impedance]) -> String {
    let mut s = String::from("frequency_hz,magnitude_ohm,phase_deg,resistance_ohm,reactance_ohm\n");
    for z in curve {
        s += &format!("{},{},{},{},{}\n", z.hz, z.magnitude, z.phase_deg, z.real(), z.imaginary());
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    /// What the Bode reading would be for a device of impedance (re, im) behind `rref`.
    fn reading(hz: f64, rref: f64, re: f64, im: f64) -> Point {
        let (nr, ni) = (re, im);
        let (dr, di) = (re + rref, im);
        let d = dr * dr + di * di;
        let (hr, hi) = ((nr * dr + ni * di) / d, (ni * dr - nr * di) / d);
        Point { hz, gain_db: 20.0 * hr.hypot(hi).log10(), phase_deg: hi.atan2(hr).to_degrees(), coherence: None }
    }

    #[test]
    fn a_resistor_reads_as_itself() {
        let z = from_point(&reading(1e3, 10.0, 6.0, 0.0), 10.0).unwrap();
        assert!((z.magnitude - 6.0).abs() < 1e-9 && z.phase_deg.abs() < 1e-9);
    }

    #[test]
    fn an_inductor_has_a_positive_phase_and_the_right_size() {
        let hz = 1e3;
        let x = TAU * hz * 1e-3; // 1 mH
        let z = from_point(&reading(hz, 8.0, 0.0, x), 8.0).unwrap();
        assert!((z.magnitude - x).abs() < 1e-9 && (z.phase_deg - 90.0).abs() < 1e-6);
        let c = from_point(&reading(hz, 8.0, 0.0, -x), 8.0).unwrap();
        assert!((c.phase_deg + 90.0).abs() < 1e-6);
    }

    #[test]
    fn a_driver_with_voice_coil_and_resistance() {
        let z = from_point(&reading(500.0, 10.0, 6.5, 2.0), 10.0).unwrap();
        assert!((z.real() - 6.5).abs() < 1e-9 && (z.imaginary() - 2.0).abs() < 1e-9);
    }

    #[test]
    fn what_cannot_be_read_is_left_out() {
        let open = Point { hz: 1e3, gain_db: 0.0, phase_deg: 0.0, coherence: None };
        assert!(from_point(&open, 10.0).is_none());
        let p = reading(1e3, 10.0, 6.0, 0.0);
        assert!(from_point(&p, 0.0).is_none() && from_point(&p, f64::NAN).is_none());
        assert_eq!(curve(&[open, p], 10.0).len(), 1);
    }

    #[test]
    fn csv_has_a_header_and_a_row_each() {
        let z = curve(&[reading(100.0, 10.0, 6.0, 0.0)], 10.0);
        assert_eq!(csv(&z).lines().count(), 2);
    }
}
