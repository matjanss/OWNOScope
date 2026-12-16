//! A capture in other programs' formats: tab-separated text, an Excel sheet, a NumPy
//! array, a WAV sound file, and for logic viewers VCD and sigrok sessions. Each holds
//! the part of the capture on screen. Pure, tested.

use crate::acquisition::Frame;
use crate::analysis;
use crate::decode::{self, Threshold};
use crate::settings::MAX_CHANNELS;
use crate::settings::Settings;
use crate::signal_files;

/// The formats, with the ending of their files and what they are called.
pub const FORMATS: [(Format, &str, &str); 7] = [
    (Format::Text, "txt", "Text (tab separated)"),
    (Format::Excel, "xlsx", "Excel sheet"),
    (Format::Numpy, "npy", "NumPy array"),
    (Format::Wav, "wav", "WAV sound"),
    (Format::Oszi, "oszi", "Oszi Waveform Analyzer"),
    (Format::Vcd, "vcd", "VCD for GTKWave"),
    (Format::Sigrok, "sr", "sigrok session for PulseView"),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Format {
    Text,
    Excel,
    Numpy,
    Wav,
    Oszi,
    Vcd,
    Sigrok,
}

/// The part of a capture on screen as columns of numbers.
struct Table {
    names: Vec<String>,
    /// Time first, then each channel that is there.
    columns: Vec<Vec<f64>>,
    /// Largest value the converter can give each channel, without its sign.
    full: Vec<f64>,
}

fn table(f: &Frame, view: &Settings) -> Table {
    let len = f.ch.iter().flatten().map(Vec::len).max().unwrap_or(0);
    let range = f.range(view.t_left(), view.t_right(), len);
    let mut t = Table {
        names: vec!["time_s".into()],
        columns: vec![range.clone().map(|i| f.t0 + i as f64 * f.dt).collect()],
        full: Vec::new(),
    };
    for (c, d) in f.ch.iter().enumerate() {
        let Some(d) = d else { continue };
        let cs = f.settings.ch[c];
        t.names.push(format!("ch{}_{}", c + 1, cs.unit()));
        t.columns.push(range.clone().map(|i| d.get(i).map_or(f64::NAN, |&v| v as f64)).collect());
        let (lo, hi) = cs.adc_range();
        t.full.push(lo.abs().max(hi.abs()));
    }
    t
}

/// A capture in one of the formats, as the bytes of a file. `logic` are the thresholds
/// that make the 0 and 1 of the logic viewers' formats, the decoder's.
pub fn convert(
    f: &Frame,
    view: &Settings,
    logic: &[Threshold; MAX_CHANNELS],
    format: Format,
) -> Result<Vec<u8>, String> {
    let t = table(f, view);
    if t.columns.len() < 2 || t.columns[0].is_empty() {
        return Err("there is nothing to export".into());
    }
    match format {
        Format::Text => Ok(text(&t).into_bytes()),
        Format::Excel => excel(&t),
        Format::Numpy => Ok(numpy(&t)),
        Format::Wav => wav(&t, f.dt),
        Format::Oszi => oszi(&t, f),
        Format::Vcd => Ok(vcd(&signals(&t, f, logic), f.dt).into_bytes()),
        Format::Sigrok => sigrok(&signals(&t, f, logic), f.dt),
    }
}

/// A channel for a logic viewer: its name, volts (or amperes) and, where there is a
/// signal to tell them from, its logic levels.
struct Signal<'a> {
    name: String,
    unit: &'static str,
    values: &'a [f64],
    levels: Option<Vec<bool>>,
}

fn signals<'a>(t: &'a Table, f: &Frame, logic: &[Threshold; MAX_CHANNELS]) -> Vec<Signal<'a>> {
    let mut columns = t.columns[1..].iter();
    (0..MAX_CHANNELS)
        .filter(|&c| f.ch[c].is_some())
        .filter_map(|c| {
            let values = columns.next()?;
            let samples: Vec<f32> = values.iter().map(|&v| v as f32).collect();
            let levels = decode::digitize(&samples, &logic[c], analysis::min_swing(&f.settings, c)).map(|l| l.levels);
            Some(Signal { name: format!("CH{}", c + 1), unit: f.settings.ch[c].unit(), values, levels })
        })
        .collect()
}

/// A value change dump: each channel as a wire (where it has logic levels) and as a
/// real number, with times in nanoseconds from the first sample.
fn vcd(signals: &[Signal], dt: f64) -> String {
    let mut out = String::from("$timescale 1 ns $end\n$scope module ownoscope $end\n");
    // The short names the changes are written under.
    let (wire, real) = (['!', '"'], ['#', '$']);
    for (i, s) in signals.iter().enumerate() {
        if s.levels.is_some() {
            out.push_str(&format!("$var wire 1 {} {} $end\n", wire[i], s.name));
        }
        out.push_str(&format!("$var real 64 {} {}_{} $end\n", real[i], s.name, s.unit));
    }
    out.push_str("$upscope $end\n$enddefinitions $end\n");
    let time = |i: usize| (i as f64 * dt * 1e9).round() as u64;
    let rows = signals.first().map_or(0, |s| s.values.len());
    for i in 0..rows {
        let mut changes = String::new();
        for (k, s) in signals.iter().enumerate() {
            if let Some(levels) = &s.levels
                && (i == 0 || levels[i] != levels[i - 1])
            {
                changes.push_str(&format!("{}{}\n", levels[i] as u8, wire[k]));
            }
            let v = s.values[i];
            if v.is_finite() && (i == 0 || v != s.values[i - 1]) {
                // As many digits as a sample has: it came from a 32-bit number.
                changes.push_str(&format!("r{} {}\n", v as f32, real[k]));
            }
        }
        if !changes.is_empty() {
            out.push_str(&format!("#{}\n{changes}", time(i)));
        }
    }
    // The last sample lasts as long as the others.
    out.push_str(&format!("#{}\n", time(rows)));
    out
}

/// A session file of sigrok, version 2: a zip with the logic levels as bytes, a bit a
/// channel, and each channel's values as 32-bit numbers.
fn sigrok(signals: &[Signal], dt: f64) -> Result<Vec<u8>, String> {
    let rate = (1.0 / dt).round();
    if !(1.0..=1e12).contains(&rate) {
        return Err("a sigrok file cannot hold this sample rate".into());
    }
    let logic: Vec<(&str, &Vec<bool>)> =
        signals.iter().filter_map(|s| Some((s.name.as_str(), s.levels.as_ref()?))).collect();
    let mut meta = format!("[global]\nsigrok version=0.5.2\n\n[device 1]\nsamplerate={rate}\n");
    meta.push_str(&format!("total probes={}\ntotal analog={}\n", logic.len(), signals.len()));
    if !logic.is_empty() {
        meta.push_str("capturefile=logic-1\nunitsize=1\n");
    }
    for (i, (name, _)) in logic.iter().enumerate() {
        meta.push_str(&format!("probe{}={name}\n", i + 1));
    }
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    if let Some((_, first)) = logic.first() {
        let bytes = (0..first.len())
            .map(|i| logic.iter().enumerate().fold(0u8, |b, (k, (_, levels))| b | (levels[i] as u8) << k))
            .collect();
        files.push(("logic-1-1".into(), bytes));
    }
    // Analog channels are numbered on from the logic ones.
    for (i, s) in signals.iter().enumerate() {
        let number = logic.len() + i + 1;
        meta.push_str(&format!("analog{number}={}_{}\n", s.name, s.unit));
        let bytes = s.values.iter().flat_map(|&v| (v as f32).to_le_bytes()).collect();
        files.push((format!("analog-1-{number}-1"), bytes));
    }
    let mut all: Vec<(&str, &[u8])> = vec![("version", b"2"), ("metadata", meta.as_bytes())];
    all.extend(files.iter().map(|(n, d)| (n.as_str(), d.as_slice())));
    Ok(zip(&all))
}

/// The channels as an .oszi file, with the names they have.
fn oszi(t: &Table, f: &Frame) -> Result<Vec<u8>, String> {
    let mut signal =
        signal_files::Signal { dt: f.dt, ch: Default::default(), names: Default::default(), centred: false };
    let mut columns = t.columns[1..].iter();
    // The file holds two signals: the first two channels with data.
    let mut kept = 0;
    for c in (0..MAX_CHANNELS).filter(|&c| f.ch[c].is_some()) {
        let data = columns.next().map(|d| d.iter().map(|&v| v as f32).collect());
        if kept < 2 {
            signal.ch[kept] = data;
            signal.names[kept] = f.settings.channel_label(c).to_string();
            kept += 1;
        }
    }
    signal_files::write_oszi(&signal)
}

/// A number as it stands in a file; nothing where there is none.
fn cell(v: f64) -> String {
    if v.is_finite() { format!("{v:.9e}") } else { String::new() }
}

fn text(t: &Table) -> String {
    let mut out = t.names.join("\t") + "\r\n";
    for i in 0..t.columns[0].len() {
        let row: Vec<String> = t.columns.iter().map(|c| cell(c[i])).collect();
        out.push_str(&(row.join("\t") + "\r\n"));
    }
    out
}

/// A two-dimensional array of 64-bit numbers, a row for each sample.
fn numpy(t: &Table) -> Vec<u8> {
    let (rows, columns) = (t.columns[0].len(), t.columns.len());
    let mut header = format!("{{'descr': '<f8', 'fortran_order': False, 'shape': ({rows}, {columns}), }}");
    // The data begins at a multiple of 64 bytes, after the magic and the length.
    while !(10 + header.len() + 1).is_multiple_of(64) {
        header.push(' ');
    }
    header.push('\n');
    let mut out = b"\x93NUMPY\x01\x00".to_vec();
    out.extend((header.len() as u16).to_le_bytes());
    out.extend(header.bytes());
    for i in 0..rows {
        for c in &t.columns {
            out.extend(c[i].to_le_bytes());
        }
    }
    out
}

/// 16-bit samples, one sound channel for each of the scope's; full scale is the most
/// the converter's range can show.
fn wav(t: &Table, dt: f64) -> Result<Vec<u8>, String> {
    let rate = (1.0 / dt).round();
    if !(1.0..=u32::MAX as f64 / 4.0).contains(&rate) {
        return Err("a sound file cannot hold this sample rate".into());
    }
    let channels = t.columns.len() - 1;
    let rows = t.columns[0].len();
    let (rate, frame) = (rate as u32, 2 * channels as u32);
    let size = rows as u32 * frame;
    let mut out = b"RIFF".to_vec();
    out.extend((36 + size).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend((channels as u16).to_le_bytes());
    out.extend(rate.to_le_bytes());
    out.extend((rate * frame).to_le_bytes());
    out.extend((frame as u16).to_le_bytes());
    out.extend(16u16.to_le_bytes());
    out.extend(b"data");
    out.extend(size.to_le_bytes());
    for i in 0..rows {
        for (c, full) in t.columns[1..].iter().zip(&t.full) {
            let part = if c[i].is_finite() { (c[i] / full.max(f64::MIN_POSITIVE)).clamp(-1.0, 1.0) } else { 0.0 };
            out.extend(((part * 32767.0).round() as i16).to_le_bytes());
        }
    }
    Ok(out)
}

/// Most rows a sheet can hold.
const SHEET_ROWS: usize = 1_048_576;

/// A workbook with one sheet: the least that spreadsheet programs open.
fn excel(t: &Table) -> Result<Vec<u8>, String> {
    let rows = t.columns[0].len();
    if rows >= SHEET_ROWS {
        return Err("too many samples for a sheet: zoom to a shorter timebase or use another format".into());
    }
    let letter = |c: usize| (b'A' + c as u8) as char;
    let mut sheet = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData><row r=\"1\">",
    );
    for (c, name) in t.names.iter().enumerate() {
        sheet.push_str(&format!("<c r=\"{}1\" t=\"inlineStr\"><is><t>{name}</t></is></c>", letter(c)));
    }
    sheet.push_str("</row>");
    for i in 0..rows {
        let r = i + 2;
        sheet.push_str(&format!("<row r=\"{r}\">"));
        for (c, column) in t.columns.iter().enumerate() {
            if column[i].is_finite() {
                sheet.push_str(&format!("<c r=\"{}{r}\"><v>{}</v></c>", letter(c), cell(column[i])));
            }
        }
        sheet.push_str("</row>");
    }
    sheet.push_str("</sheetData></worksheet>");
    const HEAD: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>";
    const RELS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
    const OFFICE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    const KIND: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml";
    let types = format!(
        "{HEAD}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
         <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
         <Default Extension=\"xml\" ContentType=\"application/xml\"/>\
         <Override PartName=\"/xl/workbook.xml\" ContentType=\"{KIND}.sheet.main+xml\"/>\
         <Override PartName=\"/xl/worksheets/sheet1.xml\" ContentType=\"{KIND}.worksheet+xml\"/></Types>"
    );
    let root = format!(
        "{HEAD}<Relationships xmlns=\"{RELS}\"><Relationship Id=\"rId1\" Type=\"{OFFICE}/officeDocument\" \
         Target=\"xl/workbook.xml\"/></Relationships>"
    );
    let book = format!(
        "{HEAD}<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"{OFFICE}\">\
         <sheets><sheet name=\"capture\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>"
    );
    let book_rels = format!(
        "{HEAD}<Relationships xmlns=\"{RELS}\"><Relationship Id=\"rId1\" Type=\"{OFFICE}/worksheet\" \
         Target=\"worksheets/sheet1.xml\"/></Relationships>"
    );
    Ok(zip(&[
        ("[Content_Types].xml", types.as_bytes()),
        ("_rels/.rels", root.as_bytes()),
        ("xl/workbook.xml", book.as_bytes()),
        ("xl/_rels/workbook.xml.rels", book_rels.as_bytes()),
        ("xl/worksheets/sheet1.xml", sheet.as_bytes()),
    ]))
}

/// The check sum zip files use.
fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xEDB8_8320 & (crc & 1).wrapping_neg());
        }
    }
    !crc
}

/// A zip archive that holds the files as they are, without compression.
fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
    let (mut out, mut list) = (Vec::new(), Vec::new());
    for (name, data) in files {
        let at = out.len() as u32;
        // Version needed, flags, method 0 (stored), time and date (1980-01-01).
        let mut common = Vec::new();
        for v in [20u16, 0, 0, 0, 0x21] {
            common.extend(v.to_le_bytes());
        }
        common.extend(crc32(data).to_le_bytes());
        common.extend((data.len() as u32).to_le_bytes());
        common.extend((data.len() as u32).to_le_bytes());
        common.extend((name.len() as u16).to_le_bytes());
        // No extra field.
        common.extend(0u16.to_le_bytes());
        out.extend(0x0403_4B50u32.to_le_bytes());
        out.extend(&common);
        out.extend(name.bytes());
        out.extend(*data);
        list.extend(0x0201_4B50u32.to_le_bytes());
        list.extend(20u16.to_le_bytes());
        list.extend(&common);
        // No comment, first disk, no attributes.
        list.extend([0u8; 10]);
        list.extend(at.to_le_bytes());
        list.extend(name.bytes());
    }
    let (at, size, count) = (out.len() as u32, list.len() as u32, files.len() as u16);
    out.extend(list);
    out.extend(0x0605_4B50u32.to_le_bytes());
    out.extend([0u8; 4]);
    out.extend(count.to_le_bytes());
    out.extend(count.to_le_bytes());
    out.extend(size.to_le_bytes());
    out.extend(at.to_le_bytes());
    out.extend(0u16.to_le_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{DT, frame, square};

    fn sample() -> (Frame, Settings) {
        let s = Settings { time_per_div: 10e-6, hpos: 0.0, ..Settings::default() };
        let mut b = vec![1.0f32; 200];
        b[1] = f32::NAN;
        (frame(s, [Some(square(200, 20, 0, 0.0, 3.0)), Some(b)]), s)
    }

    fn made(format: Format) -> Vec<u8> {
        let (f, s) = sample();
        convert(&f, &s, &Default::default(), format).unwrap()
    }

    #[test]
    fn text_holds_the_screen_with_gaps_left_empty() {
        let text = String::from_utf8(made(Format::Text)).unwrap();
        let lines: Vec<&str> = text.split("\r\n").collect();
        assert_eq!(lines[0], "time_s\tch1_V\tch2_V");
        // 100 µs of 1 µs samples, the header and the end.
        let rows = sample().0.range(0.0, 100e-6, 200).len();
        assert_eq!(lines.len(), rows + 2);
        assert_eq!(lines[2], format!("{:.9e}\t3.000000000e0\t", DT));
    }

    #[test]
    fn numpy_and_wav_have_the_sizes_their_headers_state() {
        let npy = made(Format::Numpy);
        let header = u16::from_le_bytes([npy[8], npy[9]]) as usize;
        assert!((10 + header).is_multiple_of(64) && npy.starts_with(b"\x93NUMPY"));
        let text = String::from_utf8_lossy(&npy[10..10 + header]).into_owned();
        let rows = (npy.len() - 10 - header) / 24;
        assert!(text.contains(&format!("'shape': ({rows}, 3)")), "{text}");
        assert_eq!(f64::from_le_bytes(npy[10 + header + 8..10 + header + 16].try_into().unwrap()), 3.0);
        let wav = made(Format::Wav);
        let word = |at: usize| u32::from_le_bytes(wav[at..at + 4].try_into().unwrap());
        assert_eq!((word(4) as usize, word(40) as usize), (wav.len() - 8, wav.len() - 44));
        // Two channels at 1 MHz.
        assert_eq!((wav[22], word(24)), (2, 1_000_000));
        // 3 V against the end of the converter's range that lies further from 0 V.
        let (lo, hi) = sample().1.ch[0].adc_range();
        let first = i16::from_le_bytes([wav[44], wav[45]]);
        assert!((first as f64 / 32767.0 - 3.0 / lo.abs().max(hi.abs())).abs() < 1e-3, "{first}");
    }

    #[test]
    fn the_sheet_is_a_zip_with_the_parts_of_a_workbook() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        let x = made(Format::Excel);
        assert!(x.starts_with(b"PK\x03\x04"));
        let end = &x[x.len() - 22..];
        assert_eq!((&end[..4], end[10]), (&b"PK\x05\x06"[..], 5));
        let all = String::from_utf8_lossy(&x);
        assert!(all.contains("xl/worksheets/sheet1.xml") && all.contains("<t>ch2_V</t>"));
        assert!(all.contains("<c r=\"B2\"><v>3.000000000e0</v></c>"));
    }

    #[test]
    fn a_vcd_holds_wires_and_values_as_they_change() {
        let text = String::from_utf8(made(Format::Vcd)).unwrap();
        // CH1 is a square wave; CH2 is flat and has no logic levels.
        assert!(text.contains("$var wire 1 ! CH1 $end"), "{text}");
        assert!(text.contains("$var real 64 # CH1_V $end") && text.contains("$var real 64 $ CH2_V $end"));
        assert!(!text.contains("CH2 $end"));
        let body = text.split("$enddefinitions $end\n").nth(1).unwrap();
        assert!(body.starts_with("#0\n"), "{body}");
        // Half a period of ten samples: the next change of the wire after 10 µs.
        assert!(body.contains("#10000\n") || body.contains("#9000\n"), "{body}");
        let rows = sample().0.range(0.0, 100e-6, 200).len();
        assert!(text.ends_with(&format!("#{}\n", rows * 1000)), "{text}");
    }

    #[test]
    fn a_sigrok_session_lists_its_channels() {
        let x = made(Format::Sigrok);
        assert!(x.starts_with(b"PK\x03\x04"));
        let all = String::from_utf8_lossy(&x);
        for part in ["samplerate=1000000", "total probes=1", "total analog=2", "probe1=CH1", "analog3=CH2_V"] {
            assert!(all.contains(part), "{part}");
        }
        assert!(all.contains("logic-1-1") && all.contains("analog-1-2-1") && all.contains("analog-1-3-1"));
    }

    /// The decoders of sigrok read from an exported session what ours read from the
    /// capture. Needs `sigrok-cli`.
    #[test]
    #[ignore = "needs sigrok-cli"]
    fn sigrok_reads_the_same() {
        use crate::demo::{Demo, Scene};
        let run = |bytes: &[u8], args: &[&str]| {
            let path = std::env::temp_dir().join(format!("ownoscope-{}.sr", std::process::id()));
            std::fs::write(&path, bytes).unwrap();
            let out = std::process::Command::new("sigrok-cli").arg("-i").arg(&path).args(args).output().unwrap();
            std::fs::remove_file(&path).unwrap();
            assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
            String::from_utf8_lossy(&out.stdout).into_owned()
        };
        for (scene, args, wanted) in [
            (Scene::Uart, &["-P", "uart:rx=CH1:baudrate=9600:format=ascii", "-A", "uart=rx-data"][..], "Hello!"),
            (Scene::I2c, &["-P", "i2c:scl=CH1:sda=CH2", "-A", "i2c=data-write"][..], "A5"),
            (Scene::Spi, &["-P", "spi:clk=CH1:mosi=CH2", "-A", "spi=mosi-data"][..], "A53C0F"),
        ] {
            let tdiv = if scene == Scene::Uart { 1e-3 } else { 5e-5 };
            let mut s = Settings { time_per_div: tdiv, hpos: 0.1, ..Settings::default() };
            s.ch[1].offset_div = -3.0;
            let [a, b] = Demo::new().shown(&s, 5000, scene, 500.0);
            let mut f = frame(s, [Some(a), Some(b)]);
            f.dt = 1.0 / s.sample_rate();
            f.t0 = s.t_left();
            let bytes = convert(&f, &s, &Default::default(), Format::Sigrok).unwrap();
            let said = run(&bytes, args);
            let read: String = said.lines().filter_map(|l| l.split(": ").last()).collect();
            assert!(read.replace(' ', "").contains(wanted), "{scene:?}: {said}");
            println!("{scene:?}: {read}");
        }
    }

    /// The same for the lines of `decode::wiegand`, `ps2` and the message layers.
    #[test]
    #[ignore = "needs sigrok-cli"]
    fn sigrok_reads_the_same_messages() {
        /// Two lines given as (level, seconds), sampled every `dt` seconds.
        fn exported(lines: [Vec<(bool, f64)>; 2], dt: f64) -> Vec<u8> {
            let s = Settings { time_per_div: 20e-3, hpos: 0.0, ..Settings::default() };
            let sampled = |line: &[(bool, f64)]| -> Vec<f32> {
                let long = |t: f64| (t / dt).round() as usize;
                line.iter().flat_map(|&(l, t)| std::iter::repeat_n(if l { 3.3 } else { 0.0 }, long(t))).collect()
            };
            let mut f = frame(s, [Some(sampled(&lines[0])), Some(sampled(&lines[1]))]);
            f.dt = dt;
            convert(&f, &s, &Default::default(), Format::Sigrok).unwrap()
        }
        fn run(bytes: &[u8], decoder: &str, what: &str) -> String {
            let path = std::env::temp_dir().join(format!("ownoscope-m{}.sr", std::process::id()));
            std::fs::write(&path, bytes).unwrap();
            let mut command = std::process::Command::new("sigrok-cli");
            let out = command.arg("-i").arg(&path).args(["-P", decoder, "-A", what]).output().unwrap();
            std::fs::remove_file(&path).unwrap();
            assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
            let said = String::from_utf8_lossy(&out.stdout).into_owned();
            println!("{decoder}:\n{said}");
            said
        }
        // 8N1 characters, the lowest bit first, after a rest.
        let serial = |bytes: &[u8], baud: f64| {
            let bit = 1.0 / baud;
            let mut line = vec![(true, 20.0 * bit)];
            for &b in bytes {
                line.push((false, bit));
                line.extend((0..8).map(|k| (b >> k & 1 == 1, bit)));
                line.push((true, bit));
            }
            line.push((true, 40.0 * bit));
            line
        };

        // Wiegand: 26 bits, facility 18, card 34567.
        let body = format!("{:08b}{:016b}", 18, 34567);
        let ones = |part: &str| part.matches('1').count();
        let sent = format!("{}{body}{}", ones(&body[..12]) % 2, 1 - ones(&body[12..]) % 2);
        let mut lines = [vec![(true, 5e-3)], vec![(true, 5e-3)]];
        for bit in sent.chars() {
            let one = (bit == '1') as usize;
            lines[one].extend([(false, 100e-6), (true, 900e-6)]);
            lines[1 - one].push((true, 1e-3));
        }
        lines.iter_mut().for_each(|l| l.push((true, 10e-3)));
        let said = run(&exported(lines, 10e-6), "wiegand:d0=CH1:d1=CH2:bitwidth_ms=1", "wiegand");
        assert!(said.contains(&format!("26 bits {sent}")), "{said}");

        // PS/2: sigrok's decoder reports a frame at the clock edge after it, and reads
        // that next one a bit late: each value is followed by one more frame.
        for value in [0x1cu8, 0xf0] {
            let half = 40e-6;
            let (mut clock, mut data) = (vec![(true, 200e-6)], vec![(true, 200e-6)]);
            let mut bits = vec![false];
            bits.extend((0..8).map(|k| value >> k & 1 == 1));
            bits.extend([value.count_ones().is_multiple_of(2), true]);
            for bit in bits.iter().chain(&bits).copied() {
                clock.extend([(true, half / 2.0), (false, half), (true, half / 2.0)]);
                data.extend([(bit, half / 2.0), (bit, half), (bit, half / 2.0)]);
            }
            clock.push((true, 300e-6));
            data.push((true, 300e-6));
            let said = run(&exported([clock, data], 2e-6), "ps2:clk=CH1:data=CH2", "ps2");
            assert!(said.contains(&format!("Data: {value:x}")) && said.contains("Parity OK"), "{said}");
        }

        // Modbus RTU and MIDI on top of sigrok's UART.
        // Twice: sigrok ends a frame when the next one begins.
        let line = serial(&[0x11, 0x03, 0x00, 0x6b, 0x00, 0x03, 0x76, 0x87], 9600.0);
        let line = [line.clone(), line].concat();
        let rest = vec![(true, line.iter().map(|l| l.1).sum())];
        let said =
            run(&exported([line, rest], 2e-6), "uart:rx=CH1:baudrate=9600,modbus:scchannel=TX:cschannel=RX", "modbus");
        assert!(said.contains("107") || said.contains("0x6B"), "{said}");
        let line = serial(&[0x90, 60, 100, 0xb0, 7, 90], 31_250.0);
        let rest = vec![(true, line.iter().map(|l| l.1).sum())];
        let said = run(&exported([line, rest], 1e-6), "uart:rx=CH1:baudrate=31250,midi", "midi");
        assert!(said.contains("note on") && said.contains("100"), "{said}");
    }

    #[test]
    fn nothing_is_not_exported() {
        let s = Settings::default();
        assert!(convert(&frame(s, []), &s, &Default::default(), Format::Text).is_err());
    }
}
