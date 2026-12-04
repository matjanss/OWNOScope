//! Messages read from the bytes of a serial line: Modbus RTU and ASCII, NMEA 0183,
//! AT commands and MIDI. What is read is kept apart from the bytes, which stay as they
//! are.

use serde::{Deserialize, Serialize};

use super::Character;

/// What the characters of a serial line are read as.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Serialize, Deserialize)]
pub enum ReadAs {
    #[default]
    Bytes,
    ModbusRtu,
    ModbusAscii,
    Nmea,
    At,
    Midi,
}

impl ReadAs {
    pub const ALL: [ReadAs; 6] =
        [ReadAs::Bytes, ReadAs::ModbusRtu, ReadAs::ModbusAscii, ReadAs::Nmea, ReadAs::At, ReadAs::Midi];

    pub fn label(self) -> &'static str {
        match self {
            ReadAs::Bytes => "Bytes",
            ReadAs::ModbusRtu => "Modbus RTU",
            ReadAs::ModbusAscii => "Modbus ASCII",
            ReadAs::Nmea => "NMEA 0183",
            ReadAs::At => "AT commands",
            ReadAs::Midi => "MIDI",
        }
    }
}

/// Column names of the list of messages.
pub const LIST_HEADS: [&str; 5] = ["Time", "Channel", "Message", "Content", "Note"];

/// One message; times are relative to the trigger point.
#[derive(Clone, PartialEq, Debug)]
pub struct Message {
    pub t_start: f64,
    pub t_end: f64,
    /// What it is, in few words.
    pub name: String,
    /// What it says.
    pub content: String,
    /// What there is to say about it, such as "CRC ok".
    pub note: String,
    pub error: bool,
}

/// Read the characters of one line, which came in at `baud` with `bits` of a character
/// (start, data, parity and stop). `bytes` are in the order they came.
pub fn read(kind: ReadAs, bytes: &[Character], baud: f64, bits: u8) -> Vec<Message> {
    match kind {
        ReadAs::Bytes => Vec::new(),
        ReadAs::ModbusRtu => modbus_rtu(bytes, bits as f64 / baud),
        ReadAs::ModbusAscii => modbus_ascii(bytes),
        ReadAs::Nmea => lines(bytes).iter().filter_map(|l| nmea(l)).collect(),
        ReadAs::At => lines(bytes).iter().map(|l| at(l)).collect(),
        ReadAs::Midi => midi(bytes),
    }
}

/// A message over the characters `of`, wrong if one of them was.
fn message(of: &[Character], name: impl Into<String>, content: impl Into<String>) -> Message {
    let bad = of.iter().find_map(|c| c.error);
    Message {
        t_start: of.first().map_or(0.0, |c| c.t_start),
        t_end: of.last().map_or(0.0, |c| c.t_end),
        name: name.into(),
        content: content.into(),
        note: bad.map_or(String::new(), |e| format!("{} error", e.label())),
        error: bad.is_some(),
    }
}

/// Add to the note; `error` marks the message.
fn remark(m: &mut Message, text: &str, error: bool) {
    if !m.note.is_empty() {
        m.note.push_str(", ");
    }
    m.note.push_str(text);
    m.error |= error;
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")
}

// ----- Modbus -----

/// The checksum of an RTU frame, which follows it low byte first.
fn crc16(bytes: &[u8]) -> u16 {
    bytes
        .iter()
        .fold(0xffff, |crc, &b| (0..8).fold(crc ^ b as u16, |c, _| if c & 1 == 1 { c >> 1 ^ 0xa001 } else { c >> 1 }))
}

fn function_name(function: u8) -> &'static str {
    match function {
        1 => "read coils",
        2 => "read discrete inputs",
        3 => "read holding registers",
        4 => "read input registers",
        5 => "write coil",
        6 => "write register",
        7 => "read exception status",
        8 => "diagnostics",
        15 => "write coils",
        16 => "write registers",
        17 => "report server ID",
        22 => "mask write register",
        23 => "read and write registers",
        43 => "device identification",
        _ => "function",
    }
}

fn exception_name(code: u8) -> &'static str {
    match code {
        1 => "illegal function",
        2 => "illegal data address",
        3 => "illegal data value",
        4 => "server device failure",
        5 => "acknowledge",
        6 => "server device busy",
        8 => "memory parity error",
        10 => "gateway path unavailable",
        11 => "gateway target did not respond",
        _ => "exception",
    }
}

fn registers(data: &[u8]) -> String {
    let words: Vec<String> = data.as_chunks::<2>().0.iter().map(|&w| u16::from_be_bytes(w).to_string()).collect();
    words.join(" ")
}

/// What a frame without its checksum says: (name, content). A request and its answer
/// share the function code; they are told apart by their lengths.
fn modbus_pdu(frame: &[u8]) -> (String, String) {
    let [address, function, data @ ..] = frame else { return ("frame".into(), hex(frame)) };
    let name = |what: &str| format!("#{address} {what}");
    let word = |at: usize| u16::from_be_bytes([data[at], data[at + 1]]);
    if function & 0x80 != 0
        && let [code] = data
    {
        let what = function_name(function & 0x7f);
        return (name("exception"), format!("{what}: {}", exception_name(*code)));
    }
    let what = function_name(*function);
    let content = match (*function, data.len()) {
        (1..=4, 4) => format!("request: {} from {}", word(2), word(0)),
        (1 | 2, n) if n > 1 && n == 1 + data[0] as usize => format!("answer: {}", hex(&data[1..])),
        (3 | 4, n) if n > 1 && n == 1 + data[0] as usize && n % 2 == 1 => format!("answer: {}", registers(&data[1..])),
        (5, 4) => format!("{} {}", word(0), if word(2) == 0 { "off" } else { "on" }),
        (6, 4) => format!("{} = {}", word(0), word(2)),
        (15, 4) => format!("answer: {} from {}", word(2), word(0)),
        (16, 4) => format!("answer: {} from {}", word(2), word(0)),
        (15, n) if n > 5 && n == 5 + data[4] as usize => {
            format!("request: {} from {}: {}", word(2), word(0), hex(&data[5..]))
        }
        (16, n) if n > 5 && n == 5 + data[4] as usize => {
            format!("request: from {}: {}", word(0), registers(&data[5..]))
        }
        _ => hex(data),
    };
    let what = if what == "function" { format!("function {function}") } else { what.to_string() };
    (name(&what), content)
}

/// Frames end where the line rests: the standard allows less than 1.5 characters
/// inside a frame and wants 3.5 between two.
fn modbus_rtu(bytes: &[Character], character: f64) -> Vec<Message> {
    let mut out = Vec::new();
    for frame in bytes.chunk_by(|a, b| b.t_start - a.t_end < 2.5 * character) {
        let values: Vec<u8> = frame.iter().map(|c| c.value as u8).collect();
        if values.len() < 4 {
            let mut m = message(frame, "frame", hex(&values));
            remark(&mut m, "too short", true);
            out.push(m);
            continue;
        }
        let (body, sum) = values.split_at(values.len() - 2);
        let (name, content) = modbus_pdu(body);
        let mut m = message(frame, name, content);
        let right = crc16(body).to_le_bytes() == sum;
        remark(&mut m, if right { "CRC ok" } else { "CRC wrong" }, !right);
        out.push(m);
    }
    out
}

/// `:`, pairs of hexadecimal digits with a checksum last, and CR LF.
fn modbus_ascii(bytes: &[Character]) -> Vec<Message> {
    let mut out = Vec::new();
    for line in lines(bytes) {
        let Some(colon) = line.iter().rposition(|c| c.value == b':' as u16) else { continue };
        let line = &line[colon..];
        let digits: Vec<Option<u8>> =
            line[1..].iter().map(|c| (c.value as u8 as char).to_digit(16).map(|d| d as u8)).collect();
        let values: Option<Vec<u8>> = digits
            .len()
            .is_multiple_of(2)
            .then(|| digits.chunks(2).map(|p| Some(p[0]? << 4 | p[1]?)).collect())
            .flatten();
        let Some(values) = values.filter(|v| v.len() >= 3) else {
            let mut m = message(line, "frame", text(line));
            remark(&mut m, "not a whole frame", true);
            out.push(m);
            continue;
        };
        let (body, sum) = values.split_at(values.len() - 1);
        let (name, content) = modbus_pdu(body);
        let mut m = message(line, name, content);
        // The two's complement of the sum of the bytes.
        let right = body.iter().fold(0u8, |a, &b| a.wrapping_add(b)).wrapping_neg() == sum[0];
        remark(&mut m, if right { "LRC ok" } else { "LRC wrong" }, !right);
        out.push(m);
    }
    out
}

// ----- Lines of text -----

/// The characters between line ends, without them; empty lines are left out.
fn lines(bytes: &[Character]) -> Vec<&[Character]> {
    bytes.split(|c| c.value == b'\r' as u16 || c.value == b'\n' as u16).filter(|l| !l.is_empty()).collect()
}

fn text(line: &[Character]) -> String {
    line.iter().map(|c| super::char_text(c.value as u32)).collect()
}

// ----- NMEA 0183 -----

/// The names of the fields of the sentences met most, after the address field.
fn nmea_fields(kind: &str) -> (&'static str, &'static [&'static str]) {
    match kind {
        "GGA" => ("fix", &["time", "lat", "", "lon", "", "quality", "satellites", "HDOP", "altitude", "", "geoid", ""]),
        "RMC" => ("position", &["time", "status", "lat", "", "lon", "", "knots", "course", "date"]),
        "GLL" => ("position", &["lat", "", "lon", "", "time", "status"]),
        "VTG" => ("speed", &["course", "", "magnetic", "", "knots", "", "km/h", ""]),
        "GSA" => ("satellites used", &["selection", "fix"]),
        "GSV" => ("satellites seen", &["sentences", "number", "in view"]),
        "ZDA" => ("time and date", &["time", "day", "month", "year"]),
        "HDT" => ("heading", &["true", ""]),
        "DBT" => ("depth", &["feet", "", "metres", ""]),
        _ => ("", &[]),
    }
}

/// `$` or `!`, comma-separated fields and `*` with a checksum: the exclusive or of what
/// lies between. A line without a start was cut off by the record's edge.
fn nmea(line: &[Character]) -> Option<Message> {
    let start = line.iter().rposition(|c| c.value == b'$' as u16 || c.value == b'!' as u16)?;
    let line = &line[start..];
    let all: String = line[1..].iter().map(|c| c.value as u8 as char).collect();
    let (body, sum) = match all.split_once('*') {
        Some((body, sum)) => (body, Some(sum)),
        None => (all.as_str(), None),
    };
    let mut parts = body.split(',');
    let address = parts.next().unwrap_or_default();
    let kind = address.get(address.len().saturating_sub(3)..).unwrap_or_default();
    let (what, names) = nmea_fields(kind);
    let mut told = Vec::new();
    for (i, value) in parts.enumerate() {
        let name = names.get(i).copied();
        match name {
            // A hemisphere or a unit goes with the value before it.
            Some("") if !value.is_empty() => {
                if let Some(last) = told.last_mut() {
                    *last = format!("{last} {value}");
                }
            }
            _ if value.is_empty() => {}
            Some(name) => told.push(format!("{name} {value}")),
            None => told.push(value.to_string()),
        }
    }
    let name = if what.is_empty() { address.to_string() } else { format!("{address} {what}") };
    let mut m = message(line, name, told.join(", "));
    match sum {
        Some(sum) => {
            let right = u8::from_str_radix(sum, 16) == Ok(body.bytes().fold(0, |a, b| a ^ b));
            remark(&mut m, if right { "checksum ok" } else { "checksum wrong" }, !right);
        }
        None => remark(&mut m, "no checksum", false),
    }
    Some(m)
}

// ----- AT commands -----

fn at(line: &[Character]) -> Message {
    let all = text(line);
    let upper = all.to_ascii_uppercase();
    let failed = upper == "ERROR" || upper.starts_with("+CME ERROR") || upper.starts_with("+CMS ERROR");
    let name = if upper.starts_with("AT") || upper == "+++" || upper == "A/" {
        "command"
    } else if failed || ["OK", "CONNECT", "NO CARRIER", "BUSY", "NO ANSWER", "NO DIALTONE", "FAIL"].contains(&&*upper) {
        "result"
    } else if upper.starts_with('+') {
        "report"
    } else {
        "text"
    };
    let mut m = message(line, name, all);
    m.error |= failed;
    m
}

// ----- MIDI -----

/// Note 60 is middle C, C4.
fn note_name(note: u8) -> String {
    const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    format!("{}{}", NAMES[note as usize % 12], note as i32 / 12 - 1)
}

fn controller_name(number: u8) -> String {
    let name = match number {
        0 => "bank select",
        1 => "modulation",
        7 => "volume",
        10 => "pan",
        11 => "expression",
        64 => "sustain pedal",
        120 => "all sound off",
        121 => "reset controllers",
        123 => "all notes off",
        _ => return format!("controller {number}"),
    };
    name.to_string()
}

/// How many data bytes follow a status byte (not system exclusive).
fn data_bytes(status: u8) -> usize {
    match status {
        0xc0..=0xdf | 0xf1 | 0xf3 => 1,
        0xf4..=0xff => 0,
        _ => 2,
    }
}

fn midi_message(status: u8, data: &[u8]) -> (String, String) {
    let channel = |what: &str| format!("{what} ch{}", (status & 0x0f) + 1);
    let d = |i: usize| data.get(i).copied().unwrap_or(0);
    match status & 0xf0 {
        0x80 => (channel("note off"), format!("{} velocity {}", note_name(d(0)), d(1))),
        // A note on with no velocity is how many send a note off.
        0x90 if d(1) == 0 => (channel("note off"), note_name(d(0))),
        0x90 => (channel("note on"), format!("{} velocity {}", note_name(d(0)), d(1))),
        0xa0 => (channel("key pressure"), format!("{} {}", note_name(d(0)), d(1))),
        0xb0 => (channel("control"), format!("{} {}", controller_name(d(0)), d(1))),
        0xc0 => (channel("program"), d(0).to_string()),
        0xd0 => (channel("pressure"), d(0).to_string()),
        0xe0 => (channel("pitch bend"), format!("{:+}", (d(0) as i32 | (d(1) as i32) << 7) - 8192)),
        _ => {
            let name = match status {
                0xf1 => "time code",
                0xf2 => "song position",
                0xf3 => "song select",
                0xf6 => "tune request",
                0xf8 => "clock",
                0xfa => "start",
                0xfb => "continue",
                0xfc => "stop",
                0xfe => "active sensing",
                0xff => "reset",
                _ => "undefined",
            };
            (name.to_string(), hex(data))
        }
    }
}

/// Status bytes have their top bit set; a channel message may leave out its status when
/// it is that of the one before. Real-time messages come anywhere, also in the middle
/// of another one.
fn midi(bytes: &[Character]) -> Vec<Message> {
    let mut out: Vec<Message> = Vec::new();
    // The status in force, its data so far and the characters of the message.
    let mut status = None;
    let mut data = Vec::new();
    let mut of: Vec<Character> = Vec::new();
    for &c in bytes {
        let b = c.value as u8;
        if b >= 0xf8 {
            let (name, content) = midi_message(b, &[]);
            out.push(message(&[c], name, content));
            continue;
        }
        if status == Some(0xf0) {
            if b < 0x80 {
                data.push(b);
                of.push(c);
                continue;
            }
            let ended = b == 0xf7;
            if ended {
                of.push(c);
            }
            let mut m = message(&of, "system exclusive", hex(&data));
            if !ended {
                remark(&mut m, "not ended", true);
            }
            out.push(m);
            (status, data, of) = (None, Vec::new(), Vec::new());
            if ended {
                continue;
            }
        }
        if b >= 0x80 {
            if !of.is_empty() && !data.is_empty() {
                let mut m = message(&of, "message", hex(&data));
                remark(&mut m, "cut short", true);
                out.push(m);
            }
            (status, data, of) = (Some(b), Vec::new(), vec![c]);
        } else if status.is_some() {
            data.push(b);
            of.push(c);
        } else {
            // Data without a status: the record began inside a message.
            continue;
        }
        let Some(s) = status else { continue };
        if s != 0xf0 && data.len() == data_bytes(s) {
            let (name, content) = midi_message(s, &data);
            out.push(message(&of, name, content));
            // Only channel messages leave their status in force.
            status = (s < 0xf0).then_some(s);
            (data, of) = (Vec::new(), Vec::new());
        }
    }
    if status == Some(0xf0) {
        let mut m = message(&of, "system exclusive", hex(&data));
        remark(&mut m, "goes on", false);
        out.push(m);
    }
    out.sort_by(|a, b| a.t_start.total_cmp(&b.t_start));
    out
}

fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('"', "\"\""))
}

/// The messages of one or more channels as a CSV file.
pub fn to_csv(rows: &[(usize, Message)]) -> String {
    let mut out = "start_s,end_s,channel,message,content,note,error\n".to_string();
    for (c, m) in rows {
        out.push_str(&format!(
            "{:.9},{:.9},CH{},{},{},{},{}\n",
            m.t_start,
            m.t_end,
            c + 1,
            quoted(&m.name),
            quoted(&m.content),
            quoted(&m.note),
            if m.error { "error" } else { "" }
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Characters of 10 bits at 9600 baud, with a rest of `gap` characters before the
    /// places listed.
    fn characters(values: &[u8], rests: &[usize], gap: f64) -> Vec<Character> {
        let long = 10.0 / 9600.0;
        let mut t = 0.0;
        values
            .iter()
            .enumerate()
            .map(|(i, &v)| {
                if rests.contains(&i) {
                    t += gap * long;
                }
                let c = Character { t_start: t, t_end: t + long, value: v as u16, error: None };
                t += long;
                c
            })
            .collect()
    }

    fn told(kind: ReadAs, bytes: &[Character]) -> Vec<String> {
        read(kind, bytes, 9600.0, 10)
            .iter()
            .map(|m| format!("{} | {} | {}{}", m.name, m.content, m.note, if m.error { " !" } else { "" }))
            .collect()
    }

    #[test]
    fn modbus_rtu_requests_answers_and_exceptions() {
        // The example of the standard, an answer, and an exception.
        let mut bytes = vec![0x11, 0x03, 0x00, 0x6b, 0x00, 0x03, 0x76, 0x87];
        let answer = [0x11, 0x03, 0x06, 0x02, 0x2b, 0x00, 0x00, 0x00, 0x64];
        let exception = [0x0a, 0x81, 0x02];
        for body in [&answer[..], &exception[..]] {
            bytes.extend(body);
            bytes.extend(crc16(body).to_le_bytes());
        }
        let list = characters(&bytes, &[8, 19], 4.0);
        assert_eq!(
            told(ReadAs::ModbusRtu, &list),
            [
                "#17 read holding registers | request: 3 from 107 | CRC ok",
                "#17 read holding registers | answer: 555 0 100 | CRC ok",
                "#10 exception | read coils: illegal data address | CRC ok",
            ]
        );
        // A byte changed on the way, and a rest too short to end a frame.
        bytes[3] = 0x6c;
        let list = characters(&bytes, &[4, 8, 19], 4.0);
        assert_eq!(told(ReadAs::ModbusRtu, &list).len(), 4, "a long rest ends a frame");
        let list = characters(&bytes, &[4], 1.0);
        let whole = told(ReadAs::ModbusRtu, &list[..8]);
        assert_eq!(whole, ["#17 read holding registers | request: 3 from 108 | CRC wrong !"]);
    }

    #[test]
    fn modbus_ascii_checks_the_lrc() {
        let list = characters(b"xx\r\n:1103006B00037E\r\n:010600010003F6\r\n", &[], 0.0);
        assert_eq!(
            told(ReadAs::ModbusAscii, &list),
            ["#17 read holding registers | request: 3 from 107 | LRC ok", "#1 write register | 1 = 3 | LRC wrong !",]
        );
    }

    #[test]
    fn nmea_sentences_name_their_fields() {
        let line = b"12,E*00\r\n$GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,*47\r\n$PX,1\r\n";
        let got = told(ReadAs::Nmea, &characters(line, &[], 0.0));
        assert_eq!(
            got,
            [
                "GPGGA fix | time 123519, lat 4807.038 N, lon 01131.000 E, quality 1, satellites 08, HDOP 0.9, \
                 altitude 545.4 M, geoid 46.9 M | checksum ok",
                "PX | 1 | no checksum",
            ]
        );
    }

    #[test]
    fn at_commands_and_their_results() {
        let got = told(ReadAs::At, &characters(b"AT+CSQ\r\r\n+CSQ: 20,0\r\n\r\nOK\r\nERROR\r\n", &[], 0.0));
        assert_eq!(got, ["command | AT+CSQ | ", "report | +CSQ: 20,0 | ", "result | OK | ", "result | ERROR |  !"]);
    }

    #[test]
    fn midi_with_running_status_and_real_time_between() {
        let bytes = [
            0x40, 0x90, 60, 100, 64, 0xf8, 100, 60, 0, 0xb1, 7, 90, 0xc0, 5, 0xe0, 0, 0x40, 0xf0, 0x7e, 1, 0xf7, 0x80,
            60, 0x90,
        ];
        let got = told(ReadAs::Midi, &characters(&bytes, &[], 0.0));
        assert_eq!(
            got,
            [
                "note on ch1 | C4 velocity 100 | ",
                "note on ch1 | E4 velocity 100 | ",
                "clock |  | ",
                "note off ch1 | C4 | ",
                "control ch2 | volume 90 | ",
                "program ch1 | 5 | ",
                "pitch bend ch1 | +0 | ",
                "system exclusive | 7E 01 | ",
                "message | 3C | cut short !",
            ]
        );
    }

    #[test]
    fn a_character_with_an_error_marks_its_message() {
        let mut list = characters(b"OK\r\n", &[], 0.0);
        list[1].error = Some(super::super::FrameError::Framing);
        assert_eq!(told(ReadAs::At, &list), ["result | OK | framing error !"]);
    }
}
