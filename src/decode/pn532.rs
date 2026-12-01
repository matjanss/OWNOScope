//! What the bytes to and from a PN532 NFC chip mean: its frames, wherever they come
//! in the bytes of a UART, I2C or SPI decoder.

use super::events::Event;

/// One byte of the bus with its time; the channel's decoder gives them in order.
#[derive(Clone, Copy, Debug)]
pub struct Byte {
    pub t_start: f64,
    pub t_end: f64,
    pub value: u8,
}

/// The name of a command; replies carry the number one higher.
fn command(code: u8) -> &'static str {
    match code {
        0x00 => "Diagnose",
        0x02 => "GetFirmwareVersion",
        0x04 => "GetGeneralStatus",
        0x06 => "ReadRegister",
        0x08 => "WriteRegister",
        0x0c => "ReadGPIO",
        0x0e => "WriteGPIO",
        0x10 => "SetSerialBaudRate",
        0x12 => "SetParameters",
        0x14 => "SAMConfiguration",
        0x16 => "PowerDown",
        0x32 => "RFConfiguration",
        0x40 => "InDataExchange",
        0x42 => "InCommunicateThru",
        0x44 => "InDeselect",
        0x4a => "InListPassiveTarget",
        0x4e => "InPSL",
        0x50 => "InATR",
        0x52 => "InRelease",
        0x54 => "InSelect",
        0x56 => "InJumpForDEP",
        0x58 => "RFRegulationTest",
        0x60 => "InAutoPoll",
        0x86 => "TgGetData",
        0x88 => "TgGetInitiatorCommand",
        0x8a => "TgGetTargetStatus",
        0x8c => "TgInitAsTarget",
        0x8e => "TgSetData",
        0x90 => "TgResponseToInitiator",
        0x92 => "TgSetGeneralBytes",
        0x94 => "TgSetMetaData",
        _ => "unknown command",
    }
}

fn field(name: &'static str, b: &[Byte], value: Option<(u32, u8)>, note: impl Into<String>) -> Event {
    let (t_start, t_end) = (b.first().map_or(0.0, |b| b.t_start), b.last().map_or(0.0, |b| b.t_end));
    Event { t_start, t_end, name, value, note: note.into(), error: false }
}

/// Read one frame whose start code ends before `b[0]`; returns the bytes taken.
fn frame(b: &[Byte], out: &mut Vec<Event>) -> usize {
    let at = |i: usize| b.get(i).map(|b| b.value);
    let (Some(len), Some(check)) = (at(0), at(1)) else { return b.len() };
    if (len, check) == (0, 0xff) || (len, check) == (0xff, 0) {
        out.push(field(if len == 0 { "ACK frame" } else { "NACK frame" }, &b[..2], None, ""));
        return 2;
    }
    let (length, head, good) = if (len, check) == (0xff, 0xff) {
        let (Some(high), Some(low), Some(sum)) = (at(2), at(3), at(4)) else { return b.len() };
        let good = high.wrapping_add(low).wrapping_add(sum) == 0;
        (usize::from(high) << 8 | usize::from(low), 5, good)
    } else {
        (usize::from(len), 2, len.wrapping_add(check) == 0)
    };
    let mut e = field("frame", &b[..head], Some((length as u32, 16)), if good { "" } else { "bad length check" });
    e.error = !good;
    out.push(e);
    // A length that does not check says nothing about what follows.
    if !good || length == 0 {
        return head;
    }
    let Some(body) = b.get(head..head + length) else {
        let mut e = field("cut short", &b[b.len() - 1..], None, "");
        e.error = true;
        out.push(e);
        return b.len();
    };
    let tfi = body[0].value;
    let direction = match tfi {
        0xd4 => "to the PN532",
        0xd5 => "from the PN532",
        0x7f => "error from the PN532",
        _ => "unknown direction",
    };
    out.push(field("direction", &body[..1], Some((tfi.into(), 8)), direction));
    if let Some(code) = body.get(1) {
        let name = match tfi {
            0xd4 => command(code.value).to_string(),
            0xd5 => format!("reply: {}", command(code.value.wrapping_sub(1))),
            _ => String::new(),
        };
        out.push(field("command", &body[1..2], Some((code.value.into(), 8)), name));
    }
    for byte in body.iter().skip(2) {
        out.push(field("data", std::slice::from_ref(byte), Some((byte.value.into(), 8)), ""));
    }
    let Some(sum) = b.get(head + length) else { return b.len() };
    let total = body.iter().fold(sum.value, |s, b| s.wrapping_add(b.value));
    let mut e = field("checksum", std::slice::from_ref(sum), Some((sum.value.into(), 8)), "ok");
    if total != 0 {
        let expected = sum.value.wrapping_sub(total);
        (e.note, e.error) = (format!("bad, should be {expected:02X}"), true);
    }
    out.push(e);
    head + length + 1
}

/// Every frame in the bytes: each starts after the code 00 FF.
pub fn read(bytes: &[Byte]) -> Vec<Event> {
    let mut out = Vec::new();
    let mut i = 0;
    while i + 1 < bytes.len() {
        if bytes[i].value == 0 && bytes[i + 1].value == 0xff {
            i += 2 + frame(&bytes[i + 2..], &mut out);
        } else {
            i += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decode::events::as_text;

    fn bytes(values: &[u8]) -> Vec<Byte> {
        let byte = |(i, &value)| Byte { t_start: i as f64, t_end: i as f64 + 0.9, value };
        values.iter().enumerate().map(byte).collect()
    }

    #[test]
    fn a_command_its_acknowledgement_and_reply() {
        // GetFirmwareVersion, as in the chip's user manual, with an I2C status byte.
        let sent = [0, 0, 0xff, 2, 0xfe, 0xd4, 0x02, 0x2a, 0, 1, 0, 0, 0xff, 0, 0xff, 0];
        let reply = [1, 0, 0, 0xff, 6, 0xfa, 0xd5, 0x03, 0x32, 0x01, 0x06, 0x07, 0xe8, 0];
        let all: Vec<u8> = sent.iter().chain(&reply).copied().collect();
        let events = read(&bytes(&all));
        assert_eq!(
            as_text(&events, "frame|ACK frame|NACK frame"),
            "frame 0002 direction D4 (to the PN532) command 02 (GetFirmwareVersion) checksum 2A (ok)\n\
             ACK frame\n\
             frame 0006 direction D5 (from the PN532) command 03 (reply: GetFirmwareVersion) 32 01 06 07 \
             checksum E8 (ok)"
        );
        assert!(events.iter().all(|e| !e.error));
    }

    #[test]
    fn bad_checks_and_cut_frames() {
        let events = read(&bytes(&[0, 0xff, 2, 0xfe, 0xd4, 0x02, 0x00]));
        assert_eq!(events.last().unwrap().note, "bad, should be 2A");
        assert!(read(&bytes(&[0, 0xff, 2, 0x00, 0xd4]))[0].error);
        assert_eq!(read(&bytes(&[0, 0xff, 9, 0xf7, 0xd4])).last().unwrap().name, "cut short");
        assert!(read(&bytes(&[0, 0xff])).is_empty());
    }
}
