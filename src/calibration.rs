//! Self-calibration of the zero line, with nothing connected to the inputs: for every
//! range of both channels, the values that put 0 V where the program expects it,
//! both with the trace in the middle and moved up or down. The result is kept in the
//! user's folder, per scope; the scope's own flash is only read.
//!
//! The amplification is left alone: setting it needs a known voltage.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::settings::VDIV;

/// The two calibration tables that can be set without a reference, per channel and
/// range. A trace placed `pos` counts above the middle needs the offset converter at
/// `comp - pos * ampl / 100`.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Zeros {
    pub comp: [[u16; VDIV.len()]; 2],
    pub ampl: [[u16; VDIV.len()]; 2],
}

/// A short capture of one channel, in converter counts.
#[derive(Clone, Copy, Debug)]
pub struct Reading {
    pub mean: f64,
    /// Highest minus lowest.
    pub swing: f64,
}

/// The inputs to be calibrated: the scope, or a stand-in for tests.
pub trait Inputs {
    /// Switch both channels to a range (a place in `VDIV`).
    fn range(&mut self, vb: usize) -> Result<(), String>;
    /// Set both offset converters and capture.
    fn read(&mut self, dac: [u16; 2]) -> Result<[Reading; 2], String>;
}

/// What a calibration found.
#[derive(Clone, Debug)]
pub struct Outcome {
    pub zeros: Zeros,
    /// Largest distance of a zero line from its place, in counts, with the factory
    /// values and with the new ones.
    pub before: f64,
    pub after: f64,
}

/// Places, in counts from the middle, where the zero line is set.
const PLACES: [f64; 3] = [0.0, 100.0, -100.0];
/// Close enough to a place, in counts.
const CLOSE: f64 = 0.7;
/// Furthest from a place that is still accepted, while looking and when checking.
const WORST_FOUND: f64 = 2.0;
const WORST_CHECKED: f64 = 2.5;
const TRIES: usize = 12;
/// A larger swing is not the noise of an open input.
const NOISE_LIMIT: f64 = 100.0;
/// Furthest the new values may be from the factory's: more means something is wrong.
const COMP_SHIFT: f64 = 80.0;
const AMPL_RATIO: std::ops::RangeInclusive<f64> = 0.7..=1.3;
const DAC_MAX: f64 = 4095.0;

/// Calibrate both channels, starting from the factory values. `progress` is told how
/// far it is, from 0 to 1, and stops the work by returning false.
pub fn calibrate(
    factory: &Zeros,
    inputs: &mut impl Inputs,
    mut progress: impl FnMut(f32) -> bool,
) -> Result<Outcome, String> {
    let mut out = Outcome { zeros: *factory, before: 0.0, after: 0.0 };
    // One step to find and one to check each place of each range.
    let steps = (VDIV.len() * PLACES.len() * 2) as f32;
    let mut step = 0;
    let mut tick = || {
        step += 1;
        match progress((step - 1) as f32 / steps) {
            true => Ok(()),
            false => Err("cancelled".to_string()),
        }
    };
    for vb in 0..VDIV.len() {
        inputs.range(vb)?;
        // The converter value for each place, between whole steps.
        let mut found = [[0.0; PLACES.len()]; 2];
        for (k, &place) in PLACES.iter().enumerate() {
            tick()?;
            let per_count: [f64; 2] = std::array::from_fn(|c| factory.ampl[c][vb] as f64 / 100.0);
            let mut dac: [f64; 2] = std::array::from_fn(|c| {
                (factory.comp[c][vb] as f64 - place * per_count[c]).round().clamp(0.0, DAC_MAX)
            });
            // The closest reading so far: how far off, and the converter value it asks for.
            let mut best = [(f64::INFINITY, 0.0); 2];
            for try_ in 0..TRIES {
                let read = inputs.read(dac.map(|d| d as u16))?;
                for c in 0..2 {
                    check_open(c, vb, read[c])?;
                    let short = place - read[c].mean;
                    if try_ == 0 {
                        out.before = out.before.max(short.abs());
                    }
                    // A larger converter value moves the trace down.
                    let wanted = dac[c] - short * per_count[c];
                    if short.abs() < best[c].0 {
                        best[c] = (short.abs(), wanted);
                    }
                    dac[c] = wanted.round().clamp(0.0, DAC_MAX);
                }
                if best.iter().all(|b| b.0 <= CLOSE) {
                    break;
                }
            }
            for c in 0..2 {
                if best[c].0 > WORST_FOUND {
                    return Err(format!(
                        "CH{} at range {} would not settle: {:.1} counts off",
                        c + 1,
                        vb + 1,
                        best[c].0
                    ));
                }
                found[c][k] = best[c].1;
            }
        }
        for c in 0..2 {
            let [middle, up, down] = found[c];
            let (comp, ampl) = (middle, (down - up) / 2.0);
            let (old_comp, old_ampl) = (factory.comp[c][vb] as f64, factory.ampl[c][vb] as f64);
            if (comp - old_comp).abs() > COMP_SHIFT || !AMPL_RATIO.contains(&(ampl / old_ampl)) {
                return Err(format!(
                    "CH{} at range {} came out far from the factory values ({comp:.0}/{ampl:.0} for \
                     {old_comp:.0}/{old_ampl:.0}). Is anything connected to the input?",
                    c + 1,
                    vb + 1
                ));
            }
            out.zeros.comp[c][vb] = comp.round().clamp(0.0, DAC_MAX) as u16;
            out.zeros.ampl[c][vb] = ampl.round().clamp(0.0, DAC_MAX) as u16;
        }
        // Check the whole numbers as the program will use them.
        for place in PLACES {
            tick()?;
            let dac = std::array::from_fn(|c| {
                let (comp, ampl) = (out.zeros.comp[c][vb] as f64, out.zeros.ampl[c][vb] as f64);
                (comp - place * ampl / 100.0).round().clamp(0.0, DAC_MAX) as u16
            });
            let read = inputs.read(dac)?;
            for c in 0..2 {
                let off = (place - read[c].mean).abs();
                if off > WORST_CHECKED {
                    return Err(format!("the new values leave CH{} at range {} {off:.1} counts off", c + 1, vb + 1));
                }
                out.after = out.after.max(off);
            }
        }
    }
    Ok(out)
}

fn check_open(c: usize, vb: usize, r: Reading) -> Result<(), String> {
    if r.swing <= NOISE_LIMIT {
        return Ok(());
    }
    Err(format!(
        "CH{} shows a signal at range {} ({:.0} counts from lowest to highest): disconnect the probe",
        c + 1,
        vb + 1,
        r.swing
    ))
}

/// The file that holds the calibration of the scope with this serial number.
pub fn path(serial: &str) -> Option<PathBuf> {
    eframe::storage_dir("OWNOScope").map(|d| d.join(file_name(serial)))
}

fn file_name(serial: &str) -> String {
    let safe: String = serial.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    format!("calibration-{safe}.json")
}

/// `Ok(None)` when there is no file: the factory values are in use.
pub fn load(file: &Path) -> Result<Option<Zeros>, String> {
    let text = match std::fs::read_to_string(file) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("could not read {}: {e}", file.display())),
    };
    serde_json::from_str(&text).map(Some).map_err(|e| format!("could not read {}: {e}", file.display()))
}

pub fn save(file: &Path, zeros: &Zeros) -> Result<(), String> {
    let text = serde_json::to_string_pretty(zeros).map_err(|e| e.to_string())?;
    let part = file.with_extension("part");
    file.parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|_| std::fs::write(&part, text))
        .and_then(|_| std::fs::rename(&part, file))
        .map_err(|e| format!("could not save {}: {e}", file.display()))
}

/// Forget the calibration. Nothing to forget is fine.
pub fn remove(file: &Path) -> Result<(), String> {
    match std::fs::remove_file(file) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("could not delete {}: {e}", file.display())),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A front end whose true zero values differ from the factory's.
    struct Model {
        truth: Zeros,
        vb: usize,
        /// Counts of noise from lowest to highest, as read.
        swing: f64,
        reads: usize,
    }

    impl Inputs for Model {
        fn range(&mut self, vb: usize) -> Result<(), String> {
            self.vb = vb;
            Ok(())
        }

        fn read(&mut self, dac: [u16; 2]) -> Result<[Reading; 2], String> {
            self.reads += 1;
            // A little jitter in the means.
            let jitter = (self.reads % 3) as f64 * 0.1 - 0.1;
            Ok(std::array::from_fn(|c| {
                let (comp, ampl) = (self.truth.comp[c][self.vb] as f64, self.truth.ampl[c][self.vb] as f64);
                let mean = ((comp - dac[c] as f64) * 100.0 / ampl + jitter).clamp(-128.0, 127.0);
                Reading { mean, swing: self.swing }
            }))
        }
    }

    fn factory() -> Zeros {
        Zeros { comp: [[550; 10], [540; 10]], ampl: [[150; 10], [140; 10]] }
    }

    fn drifted() -> Zeros {
        let mut z = factory();
        for c in 0..2 {
            for vb in 0..10 {
                z.comp[c][vb] = z.comp[c][vb] + 7 * vb as u16 - 30;
                z.ampl[c][vb] = z.ampl[c][vb] - 10 + 2 * vb as u16 + c as u16;
            }
        }
        z
    }

    #[test]
    fn finds_the_values_the_front_end_has() {
        let truth = drifted();
        let mut model = Model { truth, vb: 0, swing: 6.0, reads: 0 };
        let mut last = 0.0;
        let out = calibrate(&factory(), &mut model, |p| {
            assert!((last..1.0).contains(&p));
            last = p;
            true
        })
        .unwrap();
        for c in 0..2 {
            for vb in 0..10 {
                let near = |a: u16, b: u16| a.abs_diff(b) <= 1;
                assert!(near(out.zeros.comp[c][vb], truth.comp[c][vb]), "{c} {vb} {:?}", out.zeros.comp);
                assert!(near(out.zeros.ampl[c][vb], truth.ampl[c][vb]), "{c} {vb} {:?}", out.zeros.ampl);
            }
        }
        assert!(out.before > 15.0 && out.after < 1.2, "{} {}", out.before, out.after);
        assert!(model.reads < 200, "{}", model.reads);
    }

    #[test]
    fn stops_on_a_signal_far_values_or_the_user() {
        let mut model = Model { truth: factory(), vb: 0, swing: 120.0, reads: 0 };
        let err = calibrate(&factory(), &mut model, |_| true).unwrap_err();
        assert!(err.contains("disconnect"), "{err}");
        let mut far = factory();
        far.comp[1][0] += 100;
        let mut model = Model { truth: far, vb: 0, swing: 6.0, reads: 0 };
        let err = calibrate(&factory(), &mut model, |_| true).unwrap_err();
        assert!(err.contains("CH2"), "{err}");
        let mut model = Model { truth: factory(), vb: 0, swing: 6.0, reads: 0 };
        assert_eq!(calibrate(&factory(), &mut model, |p| p < 0.5).unwrap_err(), "cancelled");
    }

    #[test]
    fn kept_per_scope_in_a_file() {
        assert_eq!(file_name("VDS1022I 18/09:215"), "calibration-VDS1022I1809215.json");
        let dir = std::env::temp_dir().join(format!("ownoscope-cal-{}", std::process::id()));
        let file = dir.join(file_name("test"));
        assert_eq!(load(&file), Ok(None));
        save(&file, &drifted()).unwrap();
        assert_eq!(load(&file), Ok(Some(drifted())));
        std::fs::write(&file, "{}").unwrap();
        assert!(load(&file).is_err());
        remove(&file).unwrap();
        remove(&file).unwrap();
        std::fs::remove_dir_all(dir).unwrap();
    }
}
