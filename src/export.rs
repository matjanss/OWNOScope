//! Waveforms as CSV files: saving the frame on screen, loading one as reference.

use crate::acquisition::{Frame, SourceKind};
use crate::settings::Settings;

/// The part of a capture between two times: `time_s,ch1_V,ch2_V`.
pub fn to_csv(f: &Frame, t_left: f64, t_right: f64) -> String {
    let len = f.ch.iter().flatten().map(|d| d.len()).max().unwrap_or(0);
    let mut out = String::from("time_s");
    for c in 0..2 {
        if f.ch[c].is_some() {
            out.push_str(&format!(",ch{}_V", c + 1));
        }
    }
    out.push('\n');
    for i in f.range(t_left, t_right, len) {
        out.push_str(&format!("{:.9e}", f.t0 + i as f64 * f.dt));
        for d in f.ch.iter().flatten() {
            out.push_str(&format!(",{:.5}", d.get(i).copied().unwrap_or(f32::NAN)));
        }
        out.push('\n');
    }
    out
}

/// Read back a file written by `to_csv`.
pub fn from_csv(text: &str, settings: Settings) -> Result<Frame, String> {
    let mut lines = text.lines().filter(|l| !l.trim().is_empty());
    let header: Vec<&str> = lines.next().ok_or("the file is empty")?.split(',').map(str::trim).collect();
    if header.first() != Some(&"time_s") {
        return Err("not an OWNOScope capture: the first column must be time_s".into());
    }
    let channels = header[1..]
        .iter()
        .map(|&h| match h {
            "ch1_V" => Ok(0),
            "ch2_V" => Ok(1),
            other => Err(format!("unknown column {other:?}")),
        })
        .collect::<Result<Vec<usize>, String>>()?;
    let mut times = Vec::new();
    let mut data: [Vec<f32>; 2] = Default::default();
    for (n, line) in lines.enumerate() {
        let bad = || format!("line {} is not a row of numbers", n + 2);
        let mut cells = line.split(',').map(str::trim);
        times.push(cells.next().and_then(|c| c.parse::<f64>().ok()).ok_or_else(bad)?);
        for &c in &channels {
            data[c].push(cells.next().and_then(|c| c.parse().ok()).ok_or_else(bad)?);
        }
    }
    if times.len() < 2 {
        return Err("the file holds fewer than two samples".into());
    }
    // Average over the whole record: single steps are rounded in the file.
    let dt = (times[times.len() - 1] - times[0]) / (times.len() - 1) as f64;
    if dt <= 0.0 || !dt.is_finite() {
        return Err("the time column does not increase".into());
    }
    let mut ch = [None, None];
    for &c in &channels {
        ch[c] = Some(std::mem::take(&mut data[c]));
    }
    Ok(Frame {
        dt,
        t0: times[0],
        ch,
        hw_freq: [None, None],
        triggered: true,
        source: SourceKind::Demo,
        seq: 0,
        settings,
        unprocessed: [None, None],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{frame, square};

    #[test]
    fn csv_round_trip() {
        let mut f =
            frame(Settings::default(), [Some(square(100, 20, 0, 0.0, 3.3)), Some(square(100, 20, 5, -1.0, 1.0))]);
        f.t0 = -50e-6;
        let g = from_csv(&to_csv(&f, -1.0, 1.0), f.settings).unwrap();
        assert_eq!(g.ch, f.ch);
        assert!((g.dt - f.dt).abs() < 1e-12 && (g.t0 - f.t0).abs() < 1e-12);
    }

    #[test]
    fn csv_with_only_channel_2() {
        let f = frame(Settings::default(), [None, Some(vec![1.0, 2.0, 3.0])]);
        let g = from_csv(&to_csv(&f, 0.0, 1.0), f.settings).unwrap();
        assert!(g.ch[0].is_none());
        assert_eq!(g.ch[1].as_deref(), Some(&[1.0, 2.0, 3.0][..]));
    }

    #[test]
    fn bad_files_are_refused() {
        let s = Settings::default();
        for text in ["", "a,b\n1,2", "time_s,ch1_V\n0,1", "time_s,ch1_V\n0,1\nx,2", "time_s,ch1_V\n1,1\n0,2"] {
            assert!(from_csv(text, s).is_err(), "{text:?}");
        }
    }
}
