//! A capture in other programs' formats: tab-separated text, an Excel sheet, a NumPy
//! array and a WAV sound file. Each holds the part of the capture on screen. Pure,
//! tested.

use crate::acquisition::Frame;
use crate::settings::Settings;
use crate::signal_files;

/// The formats, with the ending of their files and what they are called.
pub const FORMATS: [(Format, &str, &str); 5] = [
    (Format::Text, "txt", "Text (tab separated)"),
    (Format::Excel, "xlsx", "Excel sheet"),
    (Format::Numpy, "npy", "NumPy array"),
    (Format::Wav, "wav", "WAV sound"),
    (Format::Oszi, "oszi", "Oszi Waveform Analyzer"),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Format {
    Text,
    Excel,
    Numpy,
    Wav,
    Oszi,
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

/// A capture in one of the formats, as the bytes of a file.
pub fn convert(f: &Frame, view: &Settings, format: Format) -> Result<Vec<u8>, String> {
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
    }
}

/// The channels as an .oszi file, with the names they have.
fn oszi(t: &Table, f: &Frame) -> Result<Vec<u8>, String> {
    let mut signal = signal_files::Signal { dt: f.dt, ch: [None, None], names: Default::default(), centred: false };
    let mut columns = t.columns[1..].iter();
    for c in (0..2).filter(|&c| f.ch[c].is_some()) {
        signal.ch[c] = columns.next().map(|d| d.iter().map(|&v| v as f32).collect());
        signal.names[c] = f.settings.channel_label(c).to_string();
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
        let s = Settings { tdiv_idx: crate::settings::nearest_tdiv(10e-6), hpos: 0.0, ..Settings::default() };
        let mut b = vec![1.0f32; 200];
        b[1] = f32::NAN;
        (frame(s, [Some(square(200, 20, 0, 0.0, 3.0)), Some(b)]), s)
    }

    fn made(format: Format) -> Vec<u8> {
        let (f, s) = sample();
        convert(&f, &s, format).unwrap()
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
    fn nothing_is_not_exported() {
        let s = Settings::default();
        assert!(convert(&frame(s, [None, None]), &s, Format::Text).is_err());
    }
}
