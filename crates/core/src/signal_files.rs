//! Signals from files other than captures of the scope: sound files (WAV) and the
//! .oszi files of Oszi Waveform Analyzer, whose format its author declares free of any
//! license; .oszi files can be written too. Pure, tested.

use crate::settings::MAX_CHANNELS;
use std::io::{Read as _, Write as _};

use crate::acquisition::{Frame, SourceKind};
use crate::export::Capture;
use crate::settings::{Acquire, HDIVS, Name, Settings, TDIV, VDIV, VDIVS};

/// The most samples a channel takes from a file; the rest is left out.
pub const MOST_SAMPLES: usize = 4_000_000;

/// Signals sampled together, as many as there are channels for.
#[derive(Default)]
pub struct Signal {
    /// Seconds from one sample to the next.
    pub dt: f64,
    pub ch: [Option<Vec<f32>>; MAX_CHANNELS],
    pub names: [String; MAX_CHANNELS],
    /// Both zero lines belong in the middle, as for a sound made to be seen in XY.
    pub centred: bool,
}

/// A signal as a capture that shows all of it: the timebase holds its length, and each
/// channel's range its swing.
pub fn capture(signal: Signal, fallback: Settings) -> Result<Capture, String> {
    let len = signal.ch.iter().flatten().map(Vec::len).max().unwrap_or(0);
    if len < 2 || !(signal.dt > 0.0 && signal.dt.is_finite()) {
        return Err("the file holds no signal".into());
    }
    let duration = len as f64 * signal.dt;
    let mut s = fallback;
    // One value for each time, whatever the scope is set to now.
    s.acquire = Acquire::Sample;
    let fits = |&t: &f64| t * HDIVS >= duration * 0.999;
    s.time_per_div = TDIV.into_iter().find(fits).unwrap_or(TDIV[TDIV.len() - 1]);
    s.hpos = 0.5;
    // The traces below each other: their places in divisions, and the height of each.
    let present = signal.ch.iter().flatten().count();
    let (places, height): (&[f64], f64) = match present {
        0 | 1 => (&[0.0], 6.0),
        2 => (&[2.0, -2.0], 3.0),
        3 => (&[2.5, 0.0, -2.5], 2.0),
        _ => (&[3.0, 1.0, -1.0, -3.0], 1.5),
    };
    let mut places = places.iter().copied();
    for c in 0..MAX_CHANNELS {
        let cs = &mut s.ch[c];
        (cs.on, cs.probe, cs.current, cs.invert) = (signal.ch[c].is_some(), 1.0, false, false);
        cs.name = Name::new(&signal.names[c]);
        let Some(d) = &signal.ch[c] else { continue };
        let finite = d.iter().copied().filter(|v| v.is_finite());
        let (lo, hi) = finite.fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v), b.max(v)));
        if lo > hi {
            return Err("the file holds no numbers".into());
        }
        let place = places.next().filter(|_| !signal.centred).unwrap_or(0.0);
        let middle = f64::from(hi + lo) / 2.0;
        // A swing far from 0 needs a coarser range, for its zero line to stay near the
        // screen.
        let reach = VDIVS / 2.0 - place.abs();
        let wanted = (f64::from(hi - lo) / height).max(middle.abs() / reach);
        cs.volts_per_div = VDIV.into_iter().find(|&v| v >= wanted).unwrap_or(VDIV[VDIV.len() - 1]);
        cs.offset_div = place - middle / cs.volts_per_div;
    }
    s.sanitize();
    let frame = Frame {
        dt: signal.dt,
        t0: -duration / 2.0,
        ch: signal.ch,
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

/// Whether the bytes are a file read here.
pub fn recognises(data: &[u8]) -> bool {
    is_wav(data) || is_oszi(data)
}

pub fn read(data: &[u8]) -> Result<Signal, String> {
    if is_wav(data) { read_wav(data) } else { read_oszi(data) }
}

fn is_wav(data: &[u8]) -> bool {
    data.len() > 12 && &data[..4] == b"RIFF" && &data[8..12] == b"WAVE"
}

/// A sound file: whole numbers of 8 to 32 bits or floating point, as many of its
/// channels as there are inputs. A sample at full scale reads as 1 V.
fn read_wav(data: &[u8]) -> Result<Signal, String> {
    let word = |b: &[u8]| u16::from_le_bytes([b[0], b[1]]);
    let long = |b: &[u8]| u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    let mut at = 12;
    let mut format = None;
    let mut samples = None;
    while at + 8 <= data.len() {
        let size = long(&data[at + 4..]) as usize;
        // A recorder that was stopped may have left a length that is too long.
        let body = &data[at + 8..(at + 8).saturating_add(size).min(data.len())];
        match &data[at..at + 4] {
            b"fmt " if body.len() >= 16 => {
                let mut kind = word(body);
                // The extended form says the kind further on.
                if kind == 0xfffe && body.len() >= 26 {
                    kind = word(&body[24..]);
                }
                format = Some((kind, word(&body[2..]) as usize, long(&body[4..]), word(&body[14..]) as usize));
            }
            b"data" => samples = Some(body),
            _ => {}
        }
        // Chunks lie at even places.
        at = (at + 8).saturating_add(size).saturating_add(size & 1);
    }
    let (Some((kind, channels, rate, bits)), Some(samples)) = (format, samples) else {
        return Err("the sound file has no format or no samples".into());
    };
    if channels == 0 || rate == 0 {
        return Err("the sound file has no channels or no sample rate".into());
    }
    let value: fn(&[u8]) -> f32 = match (kind, bits) {
        (1, 8) => |b| (f32::from(b[0]) - 128.0) / 128.0,
        (1, 16) => |b| f32::from(i16::from_le_bytes([b[0], b[1]])) / 32768.0,
        (1, 24) => |b| (i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8) as f32 / 8_388_608.0,
        (1, 32) => |b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f32 / 2_147_483_648.0,
        (3, 32) => |b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
        _ => return Err(format!("sound of kind {kind} with {bits} bits is not read; save it as plain PCM")),
    };
    let size = bits / 8;
    let mut ch: [Option<Vec<f32>>; MAX_CHANNELS] = Default::default();
    for (c, out) in ch.iter_mut().enumerate().take(channels) {
        let frames = samples.chunks_exact(size * channels).take(MOST_SAMPLES);
        *out = Some(frames.map(|f| value(&f[c * size..])).collect());
    }
    let mut names: [String; MAX_CHANNELS] = Default::default();
    if channels == 2 {
        (names[0], names[1]) = ("left".into(), "right".into());
    }
    // A stereo sound may be made to be seen in XY; more channels are traces.
    Ok(Signal { dt: 1.0 / f64::from(rate), ch, names, centred: channels <= 2 })
}

const PLAIN: u32 = 0x6d80_1fa9;
const ZIPPED: u32 = 0xa53d_9fbc;
const ANALOG: u32 = 0xda0d_153f;
const MASKED: u32 = 0x92f4_75e0;
const RUNS: u32 = 0x79b5_0a22;
/// The level a digital channel's one reads as.
const HIGH: f32 = 3.3;

fn is_oszi(data: &[u8]) -> bool {
    data.len() > 8 && [PLAIN, ZIPPED].contains(&u32::from_le_bytes([data[0], data[1], data[2], data[3]]))
}

/// The format's own check sum: CRC-32 with another start and end.
fn crc(data: &[u8]) -> u32 {
    let sum = data.iter().fold(0xffaa_6622u32, |crc, &b| {
        (0..8).fold(crc ^ u32::from(b), |c, _| if c & 1 == 1 { c >> 1 ^ 0xedb8_8320 } else { c >> 1 })
    });
    sum ^ 0xf88d_d88f
}

struct Reader<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn bytes(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self.at.checked_add(n).filter(|&e| e <= self.data.len()).ok_or("the file ends too soon")?;
        let out = &self.data[self.at..end];
        self.at = end;
        Ok(out)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], String> {
        Ok(self.bytes(N)?.try_into().expect("as many as asked for"))
    }

    fn byte(&mut self) -> Result<u8, String> {
        Ok(self.array::<1>()?[0])
    }

    fn word(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.array()?))
    }

    fn int(&mut self) -> Result<usize, String> {
        usize::try_from(i32::from_le_bytes(self.array()?)).map_err(|_| "the file has a negative count".into())
    }
}

/// An .oszi file. The first channels are read, as many as there are inputs, analog ones
/// before digital ones; a digital one reads as 0 and 3.3 V.
fn read_oszi(data: &[u8]) -> Result<Signal, String> {
    let mut unzipped = Vec::new();
    let data = if data.starts_with(&ZIPPED.to_le_bytes()) {
        // No more than the largest file read here would unpack to.
        let most = 1 << 29;
        flate2::read::GzDecoder::new(&data[4..])
            .take(most)
            .read_to_end(&mut unzipped)
            .map_err(|e| format!("the file could not be unpacked: {e}"))?;
        &unzipped[..]
    } else {
        data
    };
    let mut r = Reader { data, at: 0 };
    if r.word()? != PLAIN {
        return Err("not an .oszi file".into());
    }
    let version = r.word()?;
    if !(1..=2).contains(&version) {
        return Err(format!("this .oszi file is of version {version}; only 1 and 2 are read"));
    }
    let samples = r.int()?;
    let picoseconds = i64::from_le_bytes(r.array()?);
    let resolution = r.int()?;
    let (analog, digital) = (r.int()?, r.int()?);
    let total = analog.saturating_add(digital);
    if samples == 0 || picoseconds <= 0 || !(7..=16).contains(&resolution) || total == 0 || total > 255 {
        return Err("the file's description makes no sense".into());
    }
    if samples > 64 * MOST_SAMPLES {
        return Err("the file is too large".into());
    }
    // Its text: a count, then that many 16 bit characters.
    let count = u16::from_le_bytes(r.array()?) as usize;
    let units: Vec<u16> = r.bytes(2 * count)?.as_chunks::<2>().0.iter().map(|&b| u16::from_le_bytes(b)).collect();
    let text = String::from_utf16_lossy(&units);
    let names: Vec<&str> = text.split('\n').collect();
    r.bytes(total)?;
    if version >= 2 {
        let separators = r.int()?;
        r.bytes(separators.checked_mul(4).ok_or("the file ends too soon")?)?;
    }
    let kept = samples.min(MOST_SAMPLES);
    // Channels in the order of the file, as far as there is room.
    let mut found: Vec<(String, Vec<f32>)> = Vec::new();
    let mut read = 0;
    let name = |i: usize| names.get(i).map_or(String::new(), |n| n.to_string());
    while read < total {
        match r.word()? {
            ANALOG => {
                let low = f32::from_le_bytes(r.array()?);
                let factor = f32::from_le_bytes(r.array()?);
                let size = samples.checked_mul(resolution).ok_or("the file ends too soon")?.div_ceil(8);
                let packed = r.bytes(size)?;
                if found.len() < MAX_CHANNELS {
                    // Values lie behind each other, the lowest bits first.
                    let value = |i: usize| {
                        let bit = i * resolution;
                        let at = |k: usize| u32::from(packed.get(bit / 8 + k).copied().unwrap_or(0)) << (8 * k);
                        ((at(0) | at(1) | at(2)) >> (bit % 8)) & ((1 << resolution) - 1)
                    };
                    let volts =
                        |i| if factor.is_finite() && factor != 0.0 { low + value(i) as f32 / factor } else { low };
                    found.push((name(read), (0..kept).map(volts).collect()));
                }
                read += 1;
            }
            MASKED => {
                let here = total - read;
                let size = samples.checked_mul(here).ok_or("the file ends too soon")?.div_ceil(8);
                let packed = r.bytes(size)?;
                for c in 0..here {
                    if found.len() < MAX_CHANNELS {
                        let on = |i: usize| {
                            let bit = i * here + c;
                            if packed[bit / 8] >> (bit % 8) & 1 == 1 { HIGH } else { 0.0 }
                        };
                        found.push((name(read), (0..kept).map(on).collect()));
                    }
                    read += 1;
                }
            }
            RUNS => {
                let mut high = match r.byte()? {
                    0 => false,
                    0xff => true,
                    _ => return Err("the file's digital data is damaged".into()),
                };
                let wanted = found.len() < MAX_CHANNELS;
                let mut out = Vec::new();
                let mut done = 0;
                while done < samples {
                    let mut length = 0usize;
                    for _ in 0..4 {
                        let b = r.byte()?;
                        length = length << 7 | usize::from(b & 0x7f);
                        if b & 0x80 == 0 {
                            break;
                        }
                    }
                    done += length;
                    if length == 0 || done > samples {
                        return Err("the file's digital data is damaged".into());
                    }
                    if wanted {
                        out.resize(done.min(kept), if high { HIGH } else { 0.0 });
                    }
                    high = !high;
                }
                if wanted {
                    found.push((name(read), out));
                }
                read += 1;
            }
            _ => return Err("the file holds a kind of channel that is not known".into()),
        }
    }
    if r.word()? != PLAIN {
        return Err("the file does not end as it should".into());
    }
    let covered = r.at;
    if r.word()? != crc(&data[..covered]) {
        return Err("the file is damaged: its check sum is wrong".into());
    }
    let mut signal = Signal { dt: picoseconds as f64 * 1e-12, ..Signal::default() };
    for (c, (name, d)) in found.into_iter().take(MAX_CHANNELS).enumerate() {
        (signal.names[c], signal.ch[c]) = (name, Some(d));
    }
    Ok(signal)
}

/// An .oszi file of version 2, packed, with 16 bits to a sample.
pub fn write_oszi(signal: &Signal) -> Result<Vec<u8>, String> {
    let present: Vec<(&String, &Vec<f32>)> =
        signal.names.iter().zip(&signal.ch).filter_map(|(n, d)| Some((n, d.as_ref()?))).collect();
    let samples = present.iter().map(|p| p.1.len()).min().unwrap_or(0);
    let picoseconds = (signal.dt * 1e12).round() as i64;
    if samples == 0 || picoseconds <= 0 {
        return Err("there is nothing to write".into());
    }
    let count = i32::try_from(samples).map_err(|_| "too many samples")?;
    let mut out = Vec::new();
    out.extend(PLAIN.to_le_bytes());
    out.extend(2u32.to_le_bytes());
    out.extend(count.to_le_bytes());
    out.extend(picoseconds.to_le_bytes());
    for number in [16, present.len() as i32, 0] {
        out.extend(number.to_le_bytes());
    }
    let names: Vec<String> = present
        .iter()
        .enumerate()
        .map(|(i, p)| if p.0.is_empty() { format!("CH{}", i + 1) } else { p.0.replace('\n', " ") })
        .collect();
    let units: Vec<u16> = names.join("\n").encode_utf16().collect();
    out.extend((units.len() as u16).to_le_bytes());
    units.iter().for_each(|u| out.extend(u.to_le_bytes()));
    out.extend((0..present.len() as u8).collect::<Vec<_>>());
    // No separators.
    out.extend(0i32.to_le_bytes());
    for (_, d) in &present {
        let d = &d[..samples];
        let finite = d.iter().copied().filter(|v| v.is_finite());
        let (lo, hi) = finite.fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v), b.max(v)));
        let (lo, hi) = if lo > hi { (0.0, 0.0) } else { (lo, hi) };
        let factor = if hi > lo { 65535.0 / (hi - lo) } else { 1.0 };
        out.extend(ANALOG.to_le_bytes());
        out.extend(lo.to_le_bytes());
        out.extend(factor.to_le_bytes());
        for &v in d {
            let code = if v.is_finite() { ((v - lo) * factor).round().clamp(0.0, 65535.0) as u16 } else { 0 };
            out.extend(code.to_le_bytes());
        }
    }
    out.extend(PLAIN.to_le_bytes());
    let sum = crc(&out);
    out.extend(sum.to_le_bytes());
    let mut zipped = ZIPPED.to_le_bytes().to_vec();
    let mut packer = flate2::write::GzEncoder::new(&mut zipped, flate2::Compression::default());
    packer.write_all(&out).and_then(|_| packer.finish().map(|_| ())).map_err(|e| e.to_string())?;
    Ok(zipped)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav(kind: u16, bits: u16, channels: u16, data: &[u8]) -> Vec<u8> {
        let mut out = b"RIFF\0\0\0\0WAVEfmt ".to_vec();
        out.extend(16u32.to_le_bytes());
        for v in [kind, channels] {
            out.extend(v.to_le_bytes());
        }
        out.extend(48_000u32.to_le_bytes());
        out.extend(0u32.to_le_bytes());
        out.extend(0u16.to_le_bytes());
        out.extend(bits.to_le_bytes());
        out.extend(b"data");
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(data);
        out
    }

    #[test]
    fn sound_files_of_the_usual_kinds() {
        let stereo: Vec<u8> = [16384i16, -32768, 0, 8192].iter().flat_map(|v| v.to_le_bytes()).collect();
        let s = read(&wav(1, 16, 2, &stereo)).unwrap();
        assert_eq!(s.ch[0].as_deref(), Some(&[0.5, 0.0][..]));
        assert_eq!(s.ch[1].as_deref(), Some(&[-1.0, 0.25][..]));
        assert_eq!((s.dt, s.names[1].as_str()), (1.0 / 48_000.0, "right"));
        let mono = |kind, bits, data: &[u8]| read(&wav(kind, bits, 1, data)).unwrap().ch[0].clone().unwrap();
        assert_eq!(mono(1, 8, &[192, 64]), [0.5, -0.5]);
        assert_eq!(mono(1, 24, &[0, 0, 0x40, 0, 0, 0xc0]), [0.5, -0.5]);
        assert_eq!(mono(1, 32, &(-1i32 << 30).to_le_bytes()), [-0.5]);
        assert_eq!(mono(3, 32, &0.25f32.to_le_bytes()), [0.25]);
        assert!(read(&wav(2, 4, 1, &[0])).is_err());
        assert!(read(b"RIFF\0\0\0\0WAVE\0\0\0\0\0\0\0\0").is_err());
    }

    #[test]
    fn what_is_written_as_oszi_is_read_back() {
        let wave = |k: f32| (0..1000).map(|i| (i as f32 * k).sin() * 3.0).collect::<Vec<_>>();
        let signal = Signal {
            dt: 4e-8,
            ch: [Some(wave(0.1)), Some(wave(0.03)), Some(wave(0.2)), Some(wave(0.05))],
            names: ["D+".into(), "".into(), "three".into(), "".into()],
            centred: false,
        };
        let file = write_oszi(&signal).unwrap();
        assert!(recognises(&file));
        let back = read(&file).unwrap();
        assert!((back.dt - 4e-8).abs() < 1e-18);
        assert_eq!(back.names, ["D+", "CH2", "three", "CH4"]);
        for c in 0..MAX_CHANNELS {
            let (a, b) = (signal.ch[c].as_ref().unwrap(), back.ch[c].as_ref().unwrap());
            assert_eq!(a.len(), b.len());
            assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() < 2e-4));
        }
        let mut damaged = file.clone();
        let middle = damaged.len() / 2;
        damaged[middle] ^= 1;
        assert!(read(&damaged).is_err());
        assert!(read(&file[..file.len() / 2]).is_err());
    }

    #[test]
    fn digital_channels_packed_either_way() {
        // Two samples of runs and of single bits, written by hand.
        let file = |digital: i32, body: &[u8]| {
            let mut out = Vec::new();
            for v in [PLAIN, 1, 10] {
                out.extend(v.to_le_bytes());
            }
            out.extend(1_000_000i64.to_le_bytes());
            for v in [8i32, 0, digital] {
                out.extend(v.to_le_bytes());
            }
            out.extend(1u16.to_le_bytes());
            out.extend(u16::from(b'A').to_le_bytes());
            out.extend((0..digital as u8).collect::<Vec<_>>());
            out.extend(body);
            out.extend(PLAIN.to_le_bytes());
            let sum = crc(&out);
            out.extend(sum.to_le_bytes());
            out
        };
        let mut runs = RUNS.to_le_bytes().to_vec();
        runs.extend([0xff, 3, 7]);
        let s = read(&file(1, &runs)).unwrap();
        assert_eq!(s.ch[0].as_ref().unwrap()[..5], [HIGH, HIGH, HIGH, 0.0, 0.0]);
        assert_eq!((s.dt, s.names[0].as_str()), (1e-6, "A"));
        let mut mask = MASKED.to_le_bytes().to_vec();
        // Ten samples of two channels: the first high at sample 0, the second at 1.
        mask.extend([0b1001, 0, 0]);
        let s = read(&file(2, &mask)).unwrap();
        assert_eq!(s.ch[0].as_ref().unwrap()[..2], [HIGH, 0.0]);
        assert_eq!(s.ch[1].as_ref().unwrap()[..2], [0.0, HIGH]);
    }

    #[test]
    fn a_signal_is_shown_whole() {
        let wave = || Some(vec![0.0, 3.3, 0.0]);
        let signal = Signal { dt: 1e-3, ch: [wave(), None, None, None], ..Signal::default() };
        let c = capture(signal, Settings::default()).unwrap();
        assert!(c.view.t_left() <= c.frame.t0 && c.view.t_right() >= c.frame.t0 + 3e-3);
        assert!(c.view.ch[0].on && !c.view.ch[1].on);
        assert!(c.view.ch[0].vdiv() * 6.0 >= 3.3);
        // Four are placed one below the other.
        let four = Signal { dt: 1e-3, ch: std::array::from_fn(|_| wave()), ..Signal::default() };
        let offsets: Vec<f64> = capture(four, Settings::default())
            .unwrap()
            .view
            .ch
            .iter()
            .map(|ch| (ch.offset_div + 3.3 / 2.0 / ch.volts_per_div).round())
            .collect();
        assert_eq!(offsets, [3.0, 1.0, -1.0, -3.0]);
        let empty = Signal { dt: 1.0, ..Signal::default() };
        assert!(capture(empty, Settings::default()).is_err());
    }
}
