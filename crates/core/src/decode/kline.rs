//! K-line, vehicle diagnostics on one wire: the messages of ISO 14230 (KWP2000) and
//! of OBD over ISO 9141-2, read from the bytes of an 8N1 serial line.

use serde::{Deserialize, Serialize};

use super::Character;
use super::events::Event;

/// The rate nearly every vehicle uses.
pub const USUAL_RATE: u32 = 10_400;
/// Common bit rates.
pub const RATES: [u32; 3] = [4800, 9600, USUAL_RATE];
/// Bytes of one message follow each other within this many seconds; a reply waits
/// longer than that.
const LONGEST_GAP: f64 = 20e-3;

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct KLineSettings {
    /// One channel, or `Wires::Split`.
    pub channel: super::Wires,
    /// The channels of the two ends of the line.
    pub pair: crate::settings::Pair,
    /// Bits per second; 0 finds the rate from the shortest pulse.
    pub baud: u32,
}

impl Default for KLineSettings {
    fn default() -> Self {
        KLineSettings { channel: super::Wires::default(), pair: Default::default(), baud: USUAL_RATE }
    }
}

/// One byte on the line, and the channel at the end that sent it where that is known.
#[derive(Clone, Copy, Debug)]
pub struct Sent {
    pub from: Option<usize>,
    pub ch: Character,
}

/// The name of a service asked for.
fn service(id: u8) -> Option<&'static str> {
    Some(match id {
        0x01 => "OBD current data",
        0x02 => "OBD freeze frame",
        0x03 => "OBD stored faults",
        0x04 => "OBD clear faults",
        0x07 => "OBD pending faults",
        0x09 => "OBD vehicle information",
        0x10 => "start diagnostic session",
        0x11 => "ECU reset",
        0x14 => "clear fault codes",
        0x18 => "read fault codes by status",
        0x1a => "read ECU identification",
        0x20 => "stop diagnostic session",
        0x21 => "read data by local identifier",
        0x22 => "read data by common identifier",
        0x23 => "read memory",
        0x27 => "security access",
        0x30 => "input/output control",
        0x31 => "start routine",
        0x32 => "stop routine",
        0x34 => "request download",
        0x35 => "request upload",
        0x36 => "transfer data",
        0x37 => "transfer exit",
        0x3b => "write data by local identifier",
        0x3e => "tester present",
        0x81 => "start communication",
        0x82 => "stop communication",
        0x83 => "access timing",
        0x85 => "fault code setting",
        _ => return None,
    })
}

/// Why a request was refused.
fn refusal(code: u8) -> &'static str {
    match code {
        0x10 => "general reject",
        0x11 => "service not supported",
        0x12 => "subfunction not supported",
        0x21 => "busy, repeat",
        0x22 => "conditions not correct",
        0x31 => "out of range",
        0x33 => "security access denied",
        0x35 => "invalid key",
        0x36 => "too many attempts",
        0x37 => "wait before trying again",
        0x78 => "reply pending",
        _ => "unknown reason",
    }
}

/// What the first byte of a message's data says.
fn service_note(id: u8) -> String {
    if id == 0x7f {
        return "refused".into();
    }
    match (service(id), id.checked_sub(0x40).and_then(service)) {
        (Some(name), _) => name.into(),
        (None, Some(name)) => format!("reply: {name}"),
        (None, None) => String::new(),
    }
}

fn field(name: &'static str, s: &Sent, note: impl Into<String>) -> Event {
    Event {
        t_start: s.ch.t_start,
        t_end: s.ch.t_end,
        name,
        value: Some((s.ch.value.into(), 8)),
        note: note.into(),
        error: s.ch.error.is_some(),
    }
}

/// How many bytes in a row, from the first, belong together.
fn together(bytes: &[Sent]) -> usize {
    let apart = |w: &[Sent]| w[1].ch.t_start - w[0].ch.t_end > LONGEST_GAP;
    bytes.windows(2).position(apart).map_or(bytes.len(), |i| i + 1)
}

/// Read one message from the start of `bytes`; returns how many it took.
fn message(bytes: &[Sent], events: &mut Vec<Event>) -> usize {
    let first = bytes[0];
    let fmt = first.ch.value as u8;
    let run = together(bytes);
    let from = first.from.map_or(String::new(), |c| format!(", from the CH{} end", c + 1));
    // The answer to an initialisation at 5 baud: a sync byte and two key bytes.
    if fmt == 0x55 && run >= 3 {
        events.push(field("sync", &first, format!("5 baud initialisation{from}")));
        events.extend(bytes[1..3].iter().map(|b| field("key byte", b, "")));
        return 3;
    }
    let mode = fmt >> 6;
    // OBD over ISO 9141-2 has a fixed header and no length: the pause ends it.
    let obd = mode == 1;
    let kind = match mode {
        0 => "no addresses",
        1 => "OBD header",
        2 => "physical address",
        _ => "functional address",
    };
    events.push(field("format", &first, format!("{kind}{from}")));
    let addressed = mode != 0;
    let mut at = 1;
    if addressed {
        for name in ["target", "source"] {
            let Some(b) = bytes[..run].get(at) else { break };
            events.push(field(name, b, ""));
            at += 1;
        }
    }
    let length = if obd {
        run.saturating_sub(at + 1)
    } else if fmt & 0x3f != 0 {
        (fmt & 0x3f) as usize
    } else if let Some(b) = bytes[..run].get(at) {
        let mut e = field("length", b, "");
        e.error |= b.ch.value == 0;
        events.push(e);
        at += 1;
        b.ch.value as usize
    } else {
        0
    };
    let total = at + length + 1;
    let data = &bytes[at.min(run)..(at + length).min(run)];
    for (i, b) in data.iter().enumerate() {
        let id = b.ch.value as u8;
        events.push(match i {
            0 => field("service", b, service_note(id)),
            // After a refusal: the service refused, and why.
            1 if data[0].ch.value == 0x7f => field("data", b, service(id).unwrap_or("")),
            2 if data[0].ch.value == 0x7f => field("data", b, refusal(id)),
            _ => field("data", b, ""),
        });
    }
    if length == 0 || run < total {
        // The line paused, or the screen ends, before the message did.
        let last = bytes[run - 1].ch;
        events.push(Event {
            t_start: last.t_end,
            t_end: last.t_end,
            name: "cut short",
            value: None,
            note: String::new(),
            error: true,
        });
        return run;
    }
    let check = &bytes[total - 1];
    let sum = bytes[..total - 1].iter().fold(0u8, |sum, b| sum.wrapping_add(b.ch.value as u8));
    let good = sum == check.ch.value as u8;
    let mut e = field("checksum", check, if good { "ok".into() } else { format!("bad, should be {sum:02X}") });
    e.error |= !good;
    events.push(e);
    total
}

/// The messages in a row of bytes, which must be in the order of their times.
pub fn read(bytes: &[Sent]) -> Vec<Event> {
    let mut events = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        at += message(&bytes[at..], &mut events).max(1);
    }
    events
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decode::events::as_text;

    /// Bytes 1 ms apart, with `pause` seconds before those named.
    fn line(bytes: &[u8], pauses: &[(usize, f64)]) -> Vec<Sent> {
        let mut t = 0.0;
        bytes
            .iter()
            .enumerate()
            .map(|(i, &b)| {
                t += pauses.iter().find(|p| p.0 == i).map_or(0.0, |p| p.1);
                let ch = Character { t_start: t, t_end: t + 0.96e-3, value: b.into(), error: None };
                t += 1e-3;
                Sent { from: None, ch }
            })
            .collect()
    }

    #[test]
    fn a_request_and_its_reply() {
        // Start communication to the engine and the key bytes back.
        let bytes = [0xc1, 0x33, 0xf1, 0x81, 0x66, 0x83, 0xf1, 0x11, 0xc1, 0xe9, 0x8f, 0xbe];
        let events = read(&line(&bytes, &[(5, 0.03)]));
        assert_eq!(
            as_text(&events, "format"),
            "format C1 (functional address) target 33 source F1 service 81 (start communication) checksum 66 (ok)\n\
             format 83 (physical address) target F1 source 11 service C1 (reply: start communication) E9 8F \
             checksum BE (ok)"
        );
        assert!(events.iter().all(|e| !e.error));
    }

    #[test]
    fn refusals_lengths_checks_and_cut_messages() {
        // A length byte of its own, a refusal, no addresses.
        let events = read(&line(&[0x00, 0x03, 0x7f, 0x21, 0x31, 0xd4], &[]));
        assert_eq!(
            as_text(&events, "format"),
            "format 00 (no addresses) length 3 service 7F (refused) 21 (read data by local identifier) \
             31 (out of range) checksum D4 (ok)"
        );
        let bad = read(&line(&[0x81, 0x11, 0xf1, 0x3e, 0x00], &[]));
        assert_eq!(bad.last().unwrap().note, "bad, should be C1");
        assert!(bad.last().unwrap().error);
        // The line pauses in the middle; what follows is read afresh.
        let bytes = [0x82, 0x11, 0xf1, 0x21, 0x81, 0x11, 0xf1, 0x3e, 0xc1];
        let events = read(&line(&bytes, &[(4, 0.05)]));
        let text = as_text(&events, "format");
        let mut lines = text.lines();
        assert!(lines.next().unwrap().ends_with("21 (read data by local identifier) cut short"), "{text}");
        assert!(lines.next().unwrap().ends_with("checksum C1 (ok)"), "{text}");
        // A single byte, and nothing.
        assert!(read(&line(&[0xc1], &[]))[1].error);
        assert!(read(&[]).is_empty());
    }

    #[test]
    fn obd_messages_end_at_the_pause_and_the_sync_is_named() {
        let bytes = [0x55, 0x08, 0x08, 0x68, 0x6a, 0xf1, 0x01, 0x00, 0xc4, 0x48, 0x6b, 0x11, 0x41, 0x00, 0x05];
        let mut sent = line(&bytes, &[(3, 0.06), (9, 0.04)]);
        sent[3].from = Some(0);
        let text = as_text(&read(&sent), "format");
        let lines: Vec<&str> = text.lines().collect();
        assert!(lines[0].starts_with("sync 55 (5 baud initialisation) key byte 08 key byte 08"), "{text}");
        assert!(text.contains("format 68 (OBD header, from the CH1 end) target 6A source F1"), "{text}");
        assert!(text.contains("service 01 (OBD current data) 00 checksum C4 (ok)"), "{text}");
        assert!(text.contains("service 41 (reply: OBD current data) 00 checksum 05 (ok)"), "{text}");
    }
}
