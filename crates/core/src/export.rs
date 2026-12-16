//! Waveforms as CSV files: saving the frame on screen, and loading one again.
//!
//! The first line, `# OWNOScope {…}`, holds the settings the capture was made with;
//! the rest is plain CSV. Files without it (older versions) load too, with scales
//! chosen to show the whole signal.

use crate::settings::MAX_CHANNELS;
use serde::{Deserialize, Serialize};

use crate::acquisition::{Frame, SourceKind};
use crate::analysis;
use crate::settings::{Acquire, HDIVS, PROBES, Settings, TDIV, VDIV};

/// Start of the line that holds the settings.
const MARK: &str = "# OWNOScope ";

/// The part of the screen that was saved. The timebase is in seconds: the list it
/// is chosen from may change.
#[derive(Serialize, Deserialize)]
struct View {
    tdiv: f64,
    hpos: f64,
}

#[derive(Serialize, Deserialize)]
struct Info {
    /// `Settings` of the capture; its timebase is stored in seconds.
    settings: Settings,
    view: View,
    triggered: bool,
    #[serde(deserialize_with = "crate::settings::padded")]
    hw_freq: [Option<f64>; MAX_CHANNELS],
    /// The signal ran off the converter's range. Filtered or averaged samples in the
    /// file may not show that any more.
    #[serde(deserialize_with = "crate::settings::padded")]
    overload: [bool; MAX_CHANNELS],
    /// When the capture was taken, in seconds since 1970.
    #[serde(default)]
    time: f64,
}

/// A capture read from a file.
pub struct Capture {
    pub frame: Frame,
    /// The settings that show it the way it was saved.
    pub view: Settings,
}

/// The part of a capture that `view` shows: `time_s,ch1_V,ch2_V`, with `_A` for a
/// channel that shows current.
pub fn to_csv(f: &Frame, view: &Settings) -> String {
    csv(f, view, false)
}

/// `whole`: every sample of the record, also those beside the screen.
fn csv(f: &Frame, view: &Settings, whole: bool) -> String {
    let (t_left, t_right) = (view.t_left(), view.t_right());
    let len = f.ch.iter().flatten().map(|d| d.len()).max().unwrap_or(0);
    let info = Info {
        settings: f.settings,
        view: View { tdiv: view.tdiv(), hpos: view.hpos },
        triggered: f.triggered,
        hw_freq: f.hw_freq,
        overload: [0, 1, 2, 3].map(|c| analysis::overloaded(f, c, t_left, t_right)),
        time: f.time,
    };
    let mut out = format!("{MARK}{}\ntime_s", serde_json::to_string(&info).unwrap_or_default());
    for c in 0..MAX_CHANNELS {
        if f.ch[c].is_some() {
            out.push_str(&format!(",ch{}_{}", c + 1, f.settings.ch[c].unit()));
        }
    }
    out.push('\n');
    for i in if whole { 0..len } else { f.range(t_left, t_right, len) } {
        out.push_str(&format!("{:.9e}", f.t0 + i as f64 * f.dt));
        for (d, ch) in f.ch.iter().zip(&f.settings.ch).filter_map(|(d, ch)| Some((d.as_ref()?, ch))) {
            let v = d.get(i).copied().unwrap_or(f32::NAN);
            // Currents can be far smaller than five decimals show.
            out.push_str(&if ch.current { format!(",{v:.6e}") } else { format!(",{v:.5}") });
        }
        out.push('\n');
    }
    out
}

/// The settings line of a file, if it has one that can be read.
fn read_info(line: &str) -> Option<(Info, Settings)> {
    // A spreadsheet that saved the file again may have added commas after it.
    let mut values = serde_json::Deserializer::from_str(line.strip_prefix(MARK)?).into_iter::<Info>();
    let info = values.next()?.ok()?;
    let mut s = info.settings;
    s.sanitize();
    Some((info, s))
}

/// Read a file written by `to_csv`. `fallback` supplies what an old file without
/// settings does not say, such as the sensitivity of a current channel.
pub fn from_csv(text: &str, fallback: Settings) -> Result<Capture, String> {
    let info = text.lines().find_map(read_info);
    let mut lines =
        text.lines().enumerate().filter(|(_, l)| !l.trim().is_empty() && !l.starts_with('#') && !l.starts_with("\"#"));
    let header: Vec<&str> = lines.next().ok_or("the file is empty")?.1.split(',').map(str::trim).collect();
    if header.first() != Some(&"time_s") {
        return Err("not an OWNO Scope capture: the first column must be time_s".into());
    }
    let mut settings = info.as_ref().map_or(fallback, |(_, s)| *s);
    let channels = header[1..]
        .iter()
        .map(|&h| {
            let (c, current) = match h {
                "ch1_V" => (0, false),
                "ch2_V" => (1, false),
                "ch1_A" => (0, true),
                "ch2_A" => (1, true),
                other => return Err(format!("unknown column {other:?}")),
            };
            settings.ch[c].current = current;
            Ok(c)
        })
        .collect::<Result<Vec<usize>, String>>()?;
    let mut times = Vec::new();
    let mut data: [Vec<f32>; MAX_CHANNELS] = Default::default();
    for (n, line) in lines {
        let bad = || format!("line {} is not a row of numbers", n + 1);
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
    let (t0, span) = (times[0], times[times.len() - 1] - times[0]);
    let dt = span / (times.len() - 1) as f64;
    if dt <= 0.0 || !dt.is_finite() || !t0.is_finite() {
        return Err("the time column does not increase".into());
    }
    let mut ch: [Option<Vec<f32>>; MAX_CHANNELS] = Default::default();
    for &c in &channels {
        ch[c] = Some(std::mem::take(&mut data[c]));
    }
    for c in 0..MAX_CHANNELS {
        settings.ch[c].on = ch[c].is_some();
    }
    if info.is_none() {
        // Nothing says how the samples were made: not as the scope is set now.
        settings.acquire = Acquire::Sample;
        fit(&mut settings, &ch, t0, span);
    }
    settings.sanitize();
    let mut view = settings;
    if let Some((info, _)) = &info {
        view.time_per_div = info.view.tdiv;
        view.hpos = info.view.hpos;
        view.sanitize();
    }
    let frame = Frame {
        rolling: false,
        dt,
        t0,
        ch,
        hw_freq: info.as_ref().map_or(Default::default(), |(i, _)| i.hw_freq),
        triggered: info.as_ref().is_none_or(|(i, _)| i.triggered),
        source: SourceKind::File,
        seq: 0,
        time: info.as_ref().map_or(0.0, |(i, _)| i.time),
        settings,
        unprocessed: Default::default(),
        overload: info.as_ref().map_or([false; MAX_CHANNELS], |(i, _)| i.overload),
    };
    Ok(Capture { frame, view })
}

/// Several captures in one file: each as `to_csv` writes it, but with its whole
/// record, one after the other.
pub fn to_series<'a>(frames: impl Iterator<Item = &'a Frame>) -> String {
    frames.map(|f| csv(f, &f.settings, true)).collect()
}

/// Read a file with one capture or several.
pub fn from_series(text: &str, fallback: Settings) -> Result<Vec<Capture>, String> {
    // Where each capture's settings line begins.
    let mut starts: Vec<usize> = text.match_indices(MARK).map(|(i, _)| i).collect();
    starts.retain(|&i| i == 0 || matches!(text.as_bytes()[i - 1], b'\n' | b'"'));
    if starts.len() < 2 {
        return Ok(vec![from_csv(text, fallback)?]);
    }
    let ends = starts.iter().skip(1).copied().chain([text.len()]);
    starts
        .iter()
        .zip(ends)
        .enumerate()
        .map(|(n, (&from, to))| {
            let part = text[from..to].trim_end_matches('"');
            from_csv(part, fallback).map_err(|e| format!("capture {}: {e}", n + 1))
        })
        .collect()
}

/// Choose timebase, trigger point and vertical scales that show a whole record.
pub(crate) fn fit(s: &mut Settings, ch: &[Option<Vec<f32>>; MAX_CHANNELS], t0: f64, span: f64) {
    s.time_per_div = TDIV.into_iter().find(|&t| HDIVS * t >= span * 0.999).unwrap_or(TDIV[TDIV.len() - 1]);
    s.hpos = (-t0 / (HDIVS * s.tdiv())).clamp(0.0, 1.0);
    for c in 0..MAX_CHANNELS {
        let Some(d) = &ch[c] else { continue };
        let (lo, hi) = d
            .iter()
            .filter(|v| v.is_finite())
            .fold((f64::MAX, f64::MIN), |(a, b), &v| (a.min(v as f64), b.max(v as f64)));
        if lo > hi {
            continue;
        }
        let (mid, swing) = ((lo + hi) / 2.0, hi - lo);
        let cs = &mut s.ch[c];
        // The most sensitive range that holds the signal with a division to spare and
        // can put its 0 V line far enough off centre; a probe ratio only if needed.
        let found = PROBES.into_iter().flat_map(|p| VDIV.into_iter().map(move |v| (p, v))).find(|&(p, v)| {
            (cs.probe, cs.volts_per_div) = (p, v);
            swing <= 7.0 * cs.vdiv() && mid.abs() <= 4.0 * cs.vdiv()
        });
        (cs.probe, cs.volts_per_div) = found.unwrap_or((PROBES[PROBES.len() - 1], VDIV[VDIV.len() - 1]));
        let per_div = cs.vdiv();
        cs.offset_div = (-mid / per_div).clamp(-4.0, 4.0);
        if s.trigger.source.index() == c {
            s.trigger.level = mid;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{frame, square};

    /// A screen wide enough for any of the test records.
    fn wide() -> Settings {
        Settings { time_per_div: 100.0, hpos: 0.5, ..Settings::default() }
    }

    /// The file as versions without the settings line wrote it.
    fn old(text: &str) -> &str {
        text.split_once('\n').unwrap().1
    }

    #[test]
    fn the_settings_travel_with_the_file() {
        let mut s = Settings { time_per_div: 20e-6, hpos: 0.4, average: 16, ..Settings::default() };
        s.ch[0] = crate::settings::ChannelSettings { volts_per_div: 0.2, probe: 10.0, invert: true, ..s.ch[0] };
        s.ch[1].current = true;
        s.ch[1].volts_per_amp = 0.5;
        s.ch[1].low_pass = 1e3;
        s.trigger.level = 0.7;
        let mut f = frame(s, [Some(square(100, 20, 0, 0.0, 3.0)), Some(square(100, 20, 5, -1.0, 1.0))]);
        f.t0 = -50e-6;
        f.hw_freq = [Some(50e3), None, None, None];
        f.triggered = false;
        // Saved while zoomed in on the stopped trace.
        let view = Settings { time_per_div: 1e-6, hpos: 0.5, ..s };
        let text = to_csv(&f, &view);
        let g = from_csv(&text, Settings::default()).unwrap();
        assert_eq!(g.frame.settings, s);
        assert_eq!((g.view.tdiv(), g.view.hpos, g.view.ch), (1e-6, 0.5, s.ch));
        assert_eq!((g.frame.hw_freq, g.frame.triggered), (f.hw_freq, false));
        assert_eq!(g.frame.source, SourceKind::File);
        // Only the screen is in the file: 5 us either side of the trigger.
        assert!((10..=11).contains(&g.frame.ch[0].as_ref().unwrap().len()));
        // The timebase is stored in seconds, not as a place in the list.
        let line = text.lines().next().unwrap();
        assert!(line.contains("\"tdiv\":") && !line.contains("tdiv_idx"), "{line}");
        // Commas added by a spreadsheet do no harm.
        let padded = text.replacen('\n', ",,\n", 1);
        assert_eq!(from_csv(&padded, Settings::default()).unwrap().frame.settings, s);
    }

    #[test]
    fn overload_stays_with_a_saved_capture() {
        let mut f = frame(Settings::default(), [Some(vec![1.0; 10]), Some(vec![1.0; 10])]);
        // Averaging hid it: only the raw samples reach the end of the range.
        f.unprocessed[1] = Some(vec![50.0; 10]);
        let g = from_csv(&to_csv(&f, &wide()), Settings::default()).unwrap().frame;
        assert_eq!(g.overload, [false, true, false, false]);
        assert!(analysis::overloaded(&g, 1, 0.0, 1.0) && !analysis::overloaded(&g, 0, 0.0, 1.0));
    }

    #[test]
    fn old_files_are_shown_whole() {
        for (low, high) in [(0.0f32, 3.3), (-0.002, 0.002), (-300.0, 300.0), (11.9, 12.1)] {
            let mut f = frame(Settings::default(), [None, Some(square(5000, 500, 0, low, high))]);
            f.t0 = -1e-3;
            let text = to_csv(&f, &wide());
            let g = from_csv(old(&text), Settings::default()).unwrap();
            assert_eq!(g.view, g.frame.settings);
            let s = g.view;
            assert!(!s.ch[0].on && s.ch[1].on);
            // 4999 us of data, with the trigger 1 ms in.
            assert!(s.t_left() <= -1e-3 + 1e-9 && s.t_right() >= 3.999e-3 - 1e-9, "{} {}", s.t_left(), s.t_right());
            let (bottom, top) = s.ch[1].adc_range();
            assert!(bottom < low as f64 && top > high as f64, "{low} {high}: {bottom} {top}");
            assert!(!analysis::overloaded(&g.frame, 1, s.t_left(), s.t_right()));
        }
    }

    #[test]
    fn csv_round_trip() {
        let mut f =
            frame(Settings::default(), [Some(square(100, 20, 0, 0.0, 3.3)), Some(square(100, 20, 5, -1.0, 1.0))]);
        f.t0 = -50e-6;
        let g = from_csv(&to_csv(&f, &wide()), f.settings).unwrap().frame;
        assert_eq!(g.ch, f.ch);
        assert!((g.dt - f.dt).abs() < 1e-12 && (g.t0 - f.t0).abs() < 1e-12);
    }

    #[test]
    fn csv_with_only_channel_2() {
        let f = frame(Settings::default(), [None, Some(vec![1.0, 2.0, 3.0])]);
        let g = from_csv(&to_csv(&f, &wide()), f.settings).unwrap().frame;
        assert!(g.ch[0].is_none());
        assert_eq!(g.ch[1].as_deref(), Some(&[1.0, 2.0, 3.0][..]));
    }

    #[test]
    fn csv_keeps_the_unit() {
        let mut s = Settings::default();
        s.ch[1].current = true;
        let f = frame(s, [Some(vec![1.0, 2.0]), Some(vec![2.5e-6, -1.0e-6])]);
        let text = to_csv(&f, &wide());
        assert!(text.contains("\ntime_s,ch1_V,ch2_A\n"), "{text}");
        // Read while both channels show volts.
        let g = from_csv(&text, Settings::default()).unwrap().frame;
        assert_eq!(g.settings.ch.map(|c| c.current), [false, true, false, false]);
        assert_eq!(g.ch, f.ch);
    }

    #[test]
    fn bad_files_are_refused() {
        let s = Settings::default();
        for text in ["", "a,b\n1,2", "time_s,ch1_V\n0,1", "time_s,ch1_V\n0,1\nx,2", "time_s,ch1_V\n1,1\n0,2"] {
            assert!(from_csv(text, s).is_err(), "{text:?}");
        }
    }
}
