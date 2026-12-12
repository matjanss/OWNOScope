//! Waveform files of OWON's own software for the VDS1022: BIN (one screen), CAP (a
//! recording of many) and its CSV. Read only. OWON does not describe them; the layout
//! here was learnt from Oszi Waveform Analyzer's reader and checked on its sample
//! files, and the scales, times and trigger position against files and screens of
//! OWON's program 1.1.5-cf19 (2026-11-30, 500 µs/div). All numbers are big endian.
//!
//! A CAP frame holds a highest and a lowest value for each stretch of time, in that
//! order (seen in 80 000 pairs of each of three files). Each pair is read as its
//! middle: taken as samples they show spikes at every falling edge, and wrong
//! frequencies.

use crate::settings::MAX_CHANNELS;
use crate::acquisition::{Frame, SourceKind};
use crate::export::{self, Capture};
use crate::settings::{Acquire, COUNTS_PER_DIV, Settings, TDIV, VDIV, VDIVS, nearest_tdiv};

/// How binary files begin.
const MAGIC: &[u8] = b"SPBVDS";
/// The vendor's screen is this many divisions wide: a record spans all of it.
const VENDOR_HDIVS: f64 = 20.0;
/// The trigger position is counted from the middle of the screen in these parts of a
/// division, 1000 to the screen; positive where the trigger is left of the middle.
const TRIGGER_PARTS: f64 = 50.0;
const PROBES_1022: [f64; 7] = [1.0, 10.0, 20.0, 50.0, 100.0, 500.0, 1000.0];
const VDS1022: i32 = 100;
const BIN: i32 = 0x0100_0000;
const CAP: i32 = 0x0300_0000;
/// More captures than this in one file are surely a damaged count.
const MOST_FRAMES: usize = 100_000;

/// Whether a file's contents are one of these formats.
pub fn recognises(data: &[u8]) -> bool {
    data.starts_with(MAGIC) || data.starts_with(b"#,Time(")
}

/// Read a file that `recognises`: one capture, or the frames of a recording in order.
pub fn read(data: &[u8], fallback: Settings) -> Result<Vec<Capture>, String> {
    if data.starts_with(MAGIC) {
        binary(data, fallback)
    } else {
        csv(&String::from_utf8_lossy(data), fallback).map(|c| vec![c])
    }
}

struct Reader<'a> {
    data: &'a [u8],
    at: usize,
}

impl Stored<'_> {
    /// Samples in time order, in converter counts.
    fn counts(&self) -> Vec<f64> {
        let count = |&b: &u8| (b as i8) as f64;
        if self.pairs {
            self.samples.as_chunks::<2>().0.iter().map(|[a, b]| (count(a) + count(b)) / 2.0).collect()
        } else {
            self.samples.iter().map(count).collect()
        }
    }
}

/// The converter's readings end here in the vendor's files (seen on a signal far too
/// large for its range).
const FULL_SCALE: u8 = 125;

impl<'a> Reader<'a> {
    fn bytes(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self.at.checked_add(n).filter(|&e| e <= self.data.len()).ok_or("the file ends too soon")?;
        let part = &self.data[self.at..end];
        self.at = end;
        Ok(part)
    }

    fn byte(&mut self) -> Result<u8, String> {
        Ok(self.bytes(1)?[0])
    }

    fn int(&mut self) -> Result<i32, String> {
        let b = self.bytes(4)?;
        Ok(i32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn ints<const N: usize>(&mut self) -> Result<[i32; N], String> {
        let mut out = [0; N];
        for v in &mut out {
            *v = self.int()?;
        }
        Ok(out)
    }

    fn length(&mut self) -> Result<usize, String> {
        usize::try_from(self.int()?).map_err(|_| "the file holds a negative length".into())
    }

    /// Go to a place not before the present one.
    fn skip_to(&mut self, at: usize) -> Result<(), String> {
        if at < self.at || at > self.data.len() {
            return Err("the file's lengths do not add up".into());
        }
        self.at = at;
        Ok(())
    }
}

/// One channel of one screen as stored.
struct Stored<'a> {
    channel: usize,
    samples: &'a [u8],
    /// The bytes are pairs of a highest and a lowest value.
    pairs: bool,
    /// Converter counts of the 0 V line.
    zero: i32,
    range: i32,
    probe: i32,
}

/// A capture made of stored channels, `timebase` the vendor's place in the list and
/// `trigger` its trigger position.
fn capture(channels: &[Stored], timebase: i32, trigger: i32, fallback: Settings) -> Result<Capture, String> {
    // The vendor's list of timebases is this program's.
    let tdiv = usize::try_from(timebase).ok().and_then(|i| TDIV.get(i)).ok_or("unknown timebase")?;
    let waves: Vec<Vec<f64>> = channels.iter().map(Stored::counts).collect();
    let samples = waves.iter().map(Vec::len).max().unwrap_or(0);
    if samples < 2 {
        return Err("a frame holds fewer than two samples".into());
    }
    let span = tdiv * VENDOR_HDIVS;
    let dt = span / samples as f64;
    let mut s = fallback;
    let mut ch: [Option<Vec<f32>>; MAX_CHANNELS] = Default::default();
    let mut overload = [false; MAX_CHANNELS];
    for c in &mut s.ch {
        c.on = false;
    }
    for (stored, wave) in channels.iter().zip(waves) {
        let c = stored.channel;
        if c > 1 || wave.len() != samples {
            return Err("the channels do not fit together".into());
        }
        let cs = &mut s.ch[c];
        cs.on = true;
        cs.current = false;
        cs.invert = false;
        cs.volts_per_div = *usize::try_from(stored.range).ok().and_then(|i| VDIV.get(i)).ok_or("unknown volts/div")?;
        cs.probe = *usize::try_from(stored.probe).ok().and_then(|i| PROBES_1022.get(i)).ok_or("unknown probe")?;
        let per_count = cs.vdiv() / COUNTS_PER_DIV;
        let zero = stored.zero as f64;
        overload[c] = stored.samples.iter().any(|&b| (b as i8).unsigned_abs() >= FULL_SCALE);
        cs.offset_div = (zero / COUNTS_PER_DIV).clamp(-VDIVS / 2.0, VDIVS / 2.0);
        ch[c] = Some(wave.iter().map(|&v| ((v - zero) * per_count) as f32).collect());
    }
    let t0 = -span / 2.0 + trigger as f64 * tdiv / TRIGGER_PARTS;
    s.time_per_div = nearest_tdiv(span / crate::settings::HDIVS);
    s.hpos = (-t0 / (crate::settings::HDIVS * s.tdiv())).clamp(0.0, 1.0);
    // One value for each time, whatever the scope is set to now.
    s.acquire = Acquire::Sample;
    s.sanitize();
    let frame = Frame {
        dt,
        t0,
        ch,
        hw_freq: Default::default(),
        triggered: true,
        rolling: false,
        source: SourceKind::File,
        seq: 0,
        time: 0.0,
        settings: s,
        unprocessed: Default::default(),
        overload,
    };
    Ok(Capture { frame, view: s })
}

fn binary(data: &[u8], fallback: Settings) -> Result<Vec<Capture>, String> {
    let mut r = Reader { data, at: 0 };
    r.bytes(10)?;
    let [machine, version, kind, size] = r.ints()?;
    if machine != VDS1022 {
        return Err("this file is from another model of scope; only VDS1022 files are read".into());
    }
    if size as usize != data.len() {
        return Err("the file is not whole: its size differs from the one it states".into());
    }
    match kind {
        BIN => screen(r, fallback).map(|c| vec![c]),
        CAP => recording(r, version, fallback),
        _ => Err("neither a BIN nor a CAP file".into()),
    }
}

/// BIN: the samples of all channels first, what they are afterwards.
fn screen(mut r: Reader, fallback: Settings) -> Result<Capture, String> {
    r.byte()?;
    let waves = r.length()?;
    r.bytes(waves)?;
    r.byte()?;
    let size = r.length()?;
    let end = r.at + size;
    r.byte()?;
    let [_thousand, _height, timebase, trigger] = r.ints()?;
    r.skip_to(end)?;
    r.int()?;
    let mut channels = Vec::new();
    // Channels fill the file; their count is not stored.
    while r.data.len() - r.at > 44 && channels.len() < 2 {
        let start = r.at;
        let name = r.bytes(3)?;
        let size = r.length()?;
        let [_inverse, _init, _screen, _plug, _sine] = r.ints()?;
        r.int()?;
        let [_offset, length, _slow, zero, range, probe] = r.ints()?;
        r.bytes(8)?;
        let place = r.length()?;
        r.skip_to(start + size)?;
        let channel = if name == b"CH2" { 1 } else { 0 };
        let length = usize::try_from(length).map_err(|_| "the file holds a negative length")?;
        let mut samples = Reader { data: r.data, at: 0 };
        samples.skip_to(place)?;
        channels.push(Stored { channel, samples: samples.bytes(length)?, pairs: false, zero, range, probe });
    }
    capture(&channels, timebase, trigger, fallback)
}

/// CAP: frames one after the other.
fn recording(mut r: Reader, version: i32, fallback: Settings) -> Result<Vec<Capture>, String> {
    let [_gap, count] = r.ints()?;
    let count = usize::try_from(count).ok().filter(|&n| (1..=MOST_FRAMES).contains(&n)).ok_or("no frames")?;
    let mut out = Vec::new();
    for n in 0..count {
        let frame = |r: &mut Reader| -> Result<Capture, String> {
            let size = r.length()?;
            let end = r.at + size;
            let [timebase, trigger] = r.ints()?;
            if version >= 3 {
                r.byte()?;
            }
            if version >= 4 {
                r.int()?;
            }
            let mut channels = Vec::new();
            while r.at < end && channels.len() < 2 {
                let channel = r.byte()? as usize;
                let size = r.length()?;
                let next = r.at + size;
                if version >= 1 {
                    r.int()?;
                }
                let [_init, _screen, length, _slow, zero, range, probe] = r.ints()?;
                r.bytes(8)?;
                let length = usize::try_from(length).map_err(|_| "the file holds a negative length")?;
                channels.push(Stored { channel, samples: r.bytes(length)?, pairs: true, zero, range, probe });
                r.skip_to(next)?;
            }
            r.skip_to(end)?;
            capture(&channels, timebase, trigger, fallback)
        };
        out.push(frame(&mut r).map_err(|e| format!("frame {}: {e}", n + 1))?);
    }
    Ok(out)
}

/// The vendor's CSV: a number, a time and a value for each channel, such as
/// `#,Time(ms),CH1(mV),CH2(V)`.
fn csv(text: &str, fallback: Settings) -> Result<Capture, String> {
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    let header: Vec<&str> = lines.next().ok_or("the file is empty")?.split(',').map(str::trim).collect();
    // A name with its unit in brackets, and the factor to seconds or volts.
    let split = |h: &str| -> Result<(String, f64), String> {
        let (name, unit) = h.split_once('(').ok_or_else(|| format!("unknown column {h:?}"))?;
        let unit = unit.trim_end_matches(')');
        let prefix = unit.trim_end_matches(['s', 'V', 'S']);
        let factor = match prefix {
            "" => 1.0,
            "m" => 1e-3,
            "u" | "µ" | "μ" => 1e-6,
            "n" => 1e-9,
            "k" => 1e3,
            _ => return Err(format!("unknown unit {unit:?}")),
        };
        Ok((name.to_uppercase(), factor))
    };
    if header.len() < 3 || header[0] != "#" {
        return Err("not a waveform file of OWON's software".into());
    }
    let (_, per_time) = split(header[1])?;
    let channels = header[2..]
        .iter()
        .filter(|h| !h.is_empty())
        .map(|h| match split(h)? {
            (name, factor) if name == "CH1" => Ok((0, factor)),
            (name, factor) if name == "CH2" => Ok((1, factor)),
            (name, _) => Err(format!("unknown column {name:?}")),
        })
        .collect::<Result<Vec<(usize, f64)>, String>>()?;
    let mut times = Vec::new();
    let mut data: [Vec<f32>; MAX_CHANNELS] = Default::default();
    for (n, line) in lines.enumerate() {
        let bad = || format!("row {} is not a row of numbers", n + 1);
        let mut cells = line.split(',').map(str::trim).skip(1);
        let mut number = || cells.next().and_then(|c| c.parse::<f64>().ok()).filter(|v| v.is_finite()).ok_or_else(bad);
        // The vendor counts time backwards from the trigger.
        times.push(-number()? * per_time);
        for &(c, factor) in &channels {
            data[c].push((number()? * factor) as f32);
        }
    }
    if times.len() < 2 {
        return Err("the file holds fewer than two samples".into());
    }
    let (t0, span) = (times[0], times[times.len() - 1] - times[0]);
    let dt = span / (times.len() - 1) as f64;
    if !(dt > 0.0 && dt.is_finite()) {
        return Err("the time column does not run one way".into());
    }
    let mut ch: [Option<Vec<f32>>; MAX_CHANNELS] = Default::default();
    let mut s = fallback;
    for &(c, _) in &channels {
        s.ch[c].current = false;
        ch[c] = Some(std::mem::take(&mut data[c]));
    }
    for c in 0..MAX_CHANNELS {
        s.ch[c].on = ch[c].is_some();
    }
    export::fit(&mut s, &ch, t0, span);
    s.sanitize();
    let frame = Frame {
        dt,
        t0,
        ch,
        hw_freq: Default::default(),
        triggered: true,
        rolling: false,
        source: SourceKind::File,
        seq: 0,
        time: 0.0,
        settings: s,
        unprocessed: Default::default(),
        overload: [false; MAX_CHANNELS],
    };
    Ok(Capture { frame, view: s })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn int(out: &mut Vec<u8>, values: &[i32]) {
        values.iter().for_each(|v| out.extend(v.to_be_bytes()));
    }

    /// A file with its header; the size is filled in.
    fn file(kind: i32, body: Vec<u8>) -> Vec<u8> {
        let mut f = b"SPBVDS1022".to_vec();
        int(&mut f, &[VDS1022, 4, kind, 26 + body.len() as i32]);
        f.extend(body);
        f
    }

    /// One screen of two channels: 1 V/div with 0 V two divisions down, and 0.5 V/div
    /// through a x10 probe.
    fn bin_file() -> Vec<u8> {
        let mut body = vec![0];
        int(&mut body, &[8]);
        body.extend([-50i8 as u8, -25i8 as u8, 0, 25, 0, 25, 50, 75]);
        body.push(1);
        int(&mut body, &[18]);
        body.push(77);
        int(&mut body, &[1000, 501, 16, 400]);
        body.push(0);
        int(&mut body, &[134]);
        for (name, zero, range, probe, place) in [("CH1", -50, 7, 0, 31), ("CH2", 0, 6, 1, 35)] {
            body.extend(name.bytes());
            int(&mut body, &[67, 0, 0, 4, 0, 1, 0, 0, 4, 0, zero, range, probe, 0, 0, place]);
        }
        file(BIN, body)
    }

    fn cap_file(frames: i32) -> Vec<u8> {
        let mut body = Vec::new();
        int(&mut body, &[100, frames]);
        for n in 0..frames {
            // Two pairs of a highest and a lowest value.
            let samples = [n as u8 + 10, n as u8, 75, 25];
            let channel = 1 + 4 + 40 + samples.len();
            int(&mut body, &[(13 + channel) as i32, 19, 0]);
            body.push(0);
            int(&mut body, &[5000]);
            body.push(0);
            int(&mut body, &[44, 0, 0, 4, 4, 0, 0, 7, 0, 0, 0]);
            body.extend(samples);
        }
        file(CAP, body)
    }

    #[test]
    fn a_screen_file_gives_volts_and_scales() {
        let data = bin_file();
        assert!(recognises(&data));
        let c = read(&data, Settings::default()).unwrap().remove(0);
        // 25 counts are a division; the zero line is at -50 counts.
        assert_eq!(c.frame.ch[0].as_deref().unwrap(), [0.0, 1.0, 2.0, 3.0]);
        assert_eq!(c.frame.ch[1].as_deref().unwrap(), [0.0, 5.0, 10.0, 15.0]);
        assert_eq!(c.frame.overload, [false, false, false, false]);
        // A sample at the end of the converter's range.
        let mut loud = data.clone();
        loud[31] = (-125i8) as u8;
        assert_eq!(read(&loud, Settings::default()).unwrap()[0].frame.overload, [true, false, false, false]);
        assert_eq!(c.view.ch[0].offset_div, -2.0);
        assert_eq!((c.view.ch[1].probe, c.view.ch[1].volts_per_div), (10.0, 0.5));
        // 20 divisions of 1 ms, shown on 10 of 2 ms. The trigger lies 400 fiftieths
        // of a division left of the middle: 2 ms after the start.
        assert!((c.frame.dt - 5e-3).abs() < 1e-12 && (c.frame.t0 + 2e-3).abs() < 1e-12);
        assert_eq!(c.view.tdiv(), 2e-3);
        assert!((c.view.hpos - 0.1).abs() < 1e-9);
    }

    #[test]
    fn a_recording_gives_its_frames_in_order() {
        let frames = read(&cap_file(3), Settings::default()).unwrap();
        assert_eq!(frames.len(), 3);
        for (n, c) in frames.iter().enumerate() {
            // The middle of each pair, 25 counts to a volt.
            let d = c.frame.ch[0].as_ref().unwrap();
            assert!(d.len() == 2 && (d[0] - (n as f32 + 5.0) / 25.0).abs() < 1e-6 && d[1] == 2.0, "{d:?}");
            assert!(c.frame.ch[1].is_none() && !c.view.ch[1].on);
        }
    }

    #[test]
    fn the_vendors_csv_is_read_with_its_units() {
        let text = "#,Time(ms),CH1(mV),CH2(V)\r\n0,3.000,10320.00,1\r\n1,2.996,10240.00,-1\r\n2,2.992,0,0\r\n";
        assert!(recognises(text.as_bytes()));
        let c = read(text.as_bytes(), Settings::default()).unwrap().remove(0);
        assert_eq!(c.frame.ch[0].as_deref().unwrap(), [10.32, 10.24, 0.0]);
        assert_eq!(c.frame.ch[1].as_deref().unwrap(), [1.0, -1.0, 0.0]);
        assert!((c.frame.dt - 4e-6).abs() < 1e-12 && (c.frame.t0 + 3e-3).abs() < 1e-12);
    }

    #[test]
    fn damaged_files_are_refused_not_guessed() {
        let s = Settings::default();
        for good in [bin_file(), cap_file(2)] {
            // Cut anywhere, with the stated size or a corrected one.
            for cut in 0..good.len() {
                let mut part = good[..cut].to_vec();
                assert!(binary(&part, s).is_err(), "{cut}");
                if cut >= 26 {
                    part[22..26].copy_from_slice(&(cut as i32).to_be_bytes());
                    // Must not panic, whatever it makes of it.
                    let _ = binary(&part, s);
                }
            }
            // Any byte set to the largest value.
            for at in 10..good.len() {
                let mut bad = good.clone();
                bad[at] = 0x7F;
                let _ = binary(&bad, s);
                bad[at] = 0xFF;
                let _ = binary(&bad, s);
            }
        }
        assert!(!recognises(b"time_s,ch1_V\n"));
        assert!(csv("#,Time(ms),CH9(V)\n0,0,0\n", s).is_err());
        assert!(csv("#,Time(ms),CH1(V)\n0,0,0\n0,0,0\n", s).is_err());
    }
}
