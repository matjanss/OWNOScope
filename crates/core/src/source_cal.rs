//! What a signal source really puts out, measured with the scope that is open: the
//! frequency it gives for the one asked for (a table, as the ESP32's coarse sine is
//! off by an amount that depends on the frequency), and the size of its signal, kept per
//! source in the data folder. Pure apart from the files; the procedure that makes the
//! measurements is the front end's (`--calibrate-source`).

use std::path::PathBuf;

mod procedure;
pub use procedure::{Calibrator, POINTS, Step, frequencies};

use serde::{Deserialize, Serialize};

/// A calibration older than this many seconds is called stale.
pub const STALE_AFTER: u64 = 30 * 24 * 3600;

/// One source's measured behaviour.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SourceCal {
    /// Which source: its kind and where it is (`key`).
    pub source: String,
    /// Seconds since 1970 when it was measured.
    pub when: u64,
    /// (frequency asked for, frequency measured), rising.
    pub freq: Vec<(f64, f64)>,
    /// What the scope reads as a part of the size asked for, if measured.
    pub amplitude: Option<f64>,
    /// Seconds from the command to the signal reaching the scope, if measured.
    pub latency: Option<f64>,
    /// The connection to the source failed since: what was measured may no longer hold.
    #[serde(default)]
    pub lost: bool,
}

/// The name a source is kept under: its kind and place, as the connection is.
pub fn key(kind: &str, port: &str) -> String {
    format!("{kind}:{}", port.trim())
}

/// The file of a source's calibration.
pub fn file(key: &str) -> String {
    let safe: String = key.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
    format!("source-calibration-{safe}.json")
}

/// A line through the points on a log-log plot, carried on past the ends at the slope
/// of the nearest pair; `points` are rising in x.
fn follow(points: &[(f64, f64)], x: f64) -> f64 {
    match points {
        [] => x,
        [(a, b)] => x * b / a,
        _ => {
            let at = points.partition_point(|p| p.0 < x).clamp(1, points.len() - 1);
            let ((x0, y0), (x1, y1)) = (points[at - 1], points[at]);
            let t = (x / x0).ln() / (x1 / x0).ln();
            (y0.ln() + t * (y1 / y0).ln()).exp()
        }
    }
}

impl SourceCal {
    /// From pairs of (asked, measured). `Err` if they are not usable: a source whose
    /// frequency does not rise with the one asked for has not been measured.
    pub fn new(source: &str, when: u64, pairs: &[(f64, f64)]) -> Result<SourceCal, String> {
        let mut freq: Vec<(f64, f64)> = pairs.iter().copied().filter(|p| p.0 > 0.0 && p.1 > 0.0).collect();
        freq.sort_by(|a, b| a.0.total_cmp(&b.0));
        freq.dedup_by(|b, a| a.0 == b.0);
        if freq.is_empty() {
            return Err("no frequency was measured".into());
        }
        if freq.windows(2).any(|w| w[1].1 <= w[0].1) {
            return Err("the frequencies measured do not rise with the ones asked for".into());
        }
        Ok(SourceCal { source: source.to_string(), when, freq, amplitude: None, latency: None, lost: false })
    }

    /// The frequency the source gives when asked for `hz`.
    pub fn actual(&self, hz: f64) -> f64 {
        follow(&self.freq, hz)
    }

    /// The frequency to ask for to get `hz`.
    pub fn asked_for(&self, hz: f64) -> f64 {
        let back: Vec<(f64, f64)> = self.freq.iter().map(|&(a, m)| (m, a)).collect();
        follow(&back, hz)
    }

    /// The largest error of the frequency over the points, as a part of it.
    pub fn worst_error(&self) -> f64 {
        self.freq.iter().map(|&(a, m)| (m / a - 1.0).abs()).fold(0.0, f64::max)
    }

    /// Too old to trust, or from the future (a clock that was set back).
    pub fn stale(&self, now: u64) -> bool {
        self.lost || now < self.when || now - self.when > STALE_AFTER
    }

    /// Days since it was measured (none for a clock set back).
    pub fn days_old(&self, now: u64) -> Option<u64> {
        now.checked_sub(self.when).map(|s| s / 86400)
    }

    /// One line for the window.
    pub fn text(&self) -> String {
        let mut parts = vec![format!("frequency within {:.2} %", 100.0 * self.worst_error())];
        parts.extend(self.amplitude.map(|a| format!("size {:+.1} %", 100.0 * (a - 1.0))));
        parts.extend(self.latency.map(|l| format!("delay {:.0} ms", 1e3 * l)));
        parts.join(", ")
    }

    fn path(key: &str) -> Option<PathBuf> {
        crate::data_folder::get().map(|d| d.join(file(key)))
    }

    /// The calibration kept for this source, if there is a readable one.
    pub fn load(key: &str) -> Option<SourceCal> {
        let text = std::fs::read_to_string(Self::path(key)?).ok()?;
        serde_json::from_str(&text).ok()
    }

    pub fn save(&self) -> Result<(), String> {
        let path = Self::path(&self.source).ok_or("there is no data folder")?;
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(&path, text).map_err(|e| format!("could not write {}: {e}", path.display()))
    }
}

pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Note that the connection to a source failed: its calibration is called stale until
/// it is measured again.
pub fn mark_lost(key: &str) {
    if let Some(mut cal) = SourceCal::load(key) {
        if !cal.lost {
            cal.lost = true;
            let _ = cal.save();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The ESP32's coarse sine: 127 Hz for 200, and nearly right higher up.
    fn coarse() -> SourceCal {
        SourceCal::new("TestGenerator:", 1000, &[(200.0, 127.0), (1e3, 990.0), (1e5, 101e3)]).unwrap()
    }

    #[test]
    fn what_is_asked_for_and_what_comes_out_go_both_ways() {
        let c = coarse();
        assert!((c.actual(200.0) - 127.0).abs() < 1e-9);
        assert!((c.asked_for(127.0) - 200.0).abs() < 1e-9);
        for hz in [150.0, 400.0, 5e3, 8e4, 1e6, 50.0] {
            let back = c.actual(c.asked_for(hz));
            assert!((back / hz - 1.0).abs() < 1e-9, "{hz}: {back}");
        }
        assert!((c.worst_error() - (1.0 - 127.0 / 200.0)).abs() < 1e-12);
    }

    #[test]
    fn one_point_is_a_ratio_and_a_bad_table_is_refused() {
        let one = SourceCal::new("x", 0, &[(1e3, 1010.0)]).unwrap();
        assert!((one.actual(2e3) - 2020.0).abs() < 1e-9);
        assert!(SourceCal::new("x", 0, &[]).is_err());
        assert!(SourceCal::new("x", 0, &[(1.0, 2.0), (2.0, 1.0)]).is_err());
        assert!(SourceCal::new("x", 0, &[(0.0, 1.0), (-1.0, 1.0)]).is_err());
    }

    #[test]
    fn it_goes_stale_and_reads_its_own_file() {
        let mut c = coarse();
        assert!(!c.stale(1000 + STALE_AFTER) && c.stale(1001 + STALE_AFTER) && c.stale(999));
        c.amplitude = Some(0.97);
        c.latency = Some(0.083);
        assert_eq!(c.text(), "frequency within 36.50 %, size -3.0 %, delay 83 ms");
        assert_eq!(
            file("TestGenerator:/dev/cu.usbserial-0001"),
            "source-calibration-TestGenerator__dev_cu_usbserial_0001.json"
        );
        let json = serde_json::to_string(&c).unwrap();
        assert_eq!(serde_json::from_str::<SourceCal>(&json).unwrap(), c);
        c.lost = true;
        assert!(c.stale(1000));
    }
}
