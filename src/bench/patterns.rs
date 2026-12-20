//! The lines of the decoder bench cases, as generator commands, for the manual's pictures:
//! `ownoscope --pattern ps2` prints them (`tools/docshots.py`). The generator rests low, so
//! PS/2 and Wiegand, which rest high, are sent upside down, as the bench does; the picture
//! turns the channels over (`invert`).

use super::cases::as_pulses;
use crate::decode::{infrared, magstripe, smartcard, usb};

pub const NAMES: [&str; 7] = ["quadrature", "ps2", "wiegand", "infrared", "magstripe", "smartcard", "usb"];

type Line = Vec<(bool, f64)>;

fn upside(lines: Vec<Line>) -> Vec<Line> {
    lines.into_iter().map(|l| l.into_iter().map(|(v, t)| (!v, t)).collect()).collect()
}

fn quadrature() -> Vec<Line> {
    const STATES: [(bool, bool); 4] = [(false, false), (true, false), (true, true), (false, true)];
    let states: Vec<_> = (0..=12).chain([11, 10]).map(|i| STATES[i % 4]).collect();
    let line = |of: fn(&(bool, bool)) -> bool| -> Line { states.iter().map(|s| (of(s), 100e-6)).collect() };
    vec![line(|s| s.0), line(|s| s.1)]
}

fn ps2() -> Vec<Line> {
    const HALF: f64 = 40e-6;
    let (mut clock, mut data) = (vec![(true, 100e-6)], vec![(true, 100e-6)]);
    for value in [0x1cu8, 0xf0, 0x1c] {
        let mut bits = vec![false];
        bits.extend((0..8).map(|k| value >> k & 1 == 1));
        bits.extend([value.count_ones().is_multiple_of(2), true]);
        for bit in bits {
            clock.extend([(true, HALF / 2.0), (false, HALF), (true, HALF / 2.0)]);
            data.extend([(bit, HALF / 2.0), (bit, HALF), (bit, HALF / 2.0)]);
        }
        clock.push((true, 300e-6));
        data.push((true, 300e-6));
    }
    upside(vec![clock, data])
}

fn wiegand() -> Vec<Line> {
    // Facility 18, card 34567, with its two parity bits.
    let body = format!("{:08b}{:016b}", 18, 34567);
    let ones = |part: &str| part.matches('1').count();
    let sent = format!("{}{body}{}", ones(&body[..12]) % 2, 1 - ones(&body[12..]) % 2);
    let mut lines = [vec![(true, 100e-6)], vec![(true, 100e-6)]];
    for bit in sent.chars() {
        let one = (bit == '1') as usize;
        lines[one].extend([(false, 100e-6), (true, 900e-6)]);
        lines[1 - one].push((true, 1e-3));
    }
    upside(lines.to_vec())
}

fn magstripe_line() -> Vec<Line> {
    let changes = magstripe::track_changes(";4012888888881881=2512?", false, 40);
    let mut at = 0;
    let mut line = Vec::new();
    for (k, &c) in changes.iter().enumerate() {
        line.push((k % 2 == 0, (c - at) as f64 * 1e-5));
        at = c;
    }
    line.push((changes.len().is_multiple_of(2), 4e-3));
    vec![line]
}

fn smartcard_line() -> Vec<Line> {
    let (slow, other) = (104.2e-6, 104.2e-6 * 512.0 / 372.0);
    let mut bytes: Vec<(u8, f64)> = [0x3b, 0x02, 0x80, 0x31].map(|b| (b, slow)).to_vec();
    bytes.extend([0xff, 0x10, 0x91, 0x7e, 0xff, 0x10, 0x91, 0x7e].map(|b| (b, slow)));
    bytes.extend([0x00, 0xa4, 0x04, 0x00, 0x02].map(|b| (b, other)));
    vec![smartcard::line(&bytes, false)]
}

fn usb_lines() -> Vec<Line> {
    let mut packets = usb::packet_line(0xd, &[5, 0], true);
    packets.extend(usb::packet_line(0x3, &[0x80, 0x06, 0x00, 0x01], true));
    packets.extend(usb::packet_line(0x2, &[], true));
    vec![packets.iter().map(|&(p, _, t)| (p, t)).collect(), packets.iter().map(|&(_, m, t)| (m, t)).collect()]
}

/// The commands that play the named line, or `None` for a name that is not one.
pub fn commands(name: &str) -> Option<Vec<String>> {
    let lines = match name {
        "quadrature" => quadrature(),
        "ps2" => ps2(),
        "wiegand" => wiegand(),
        "infrared" => {
            // As the sending diode is driven: high while it sends.
            vec![infrared::nec_line(0x00, 0x45, false).into_iter().map(|(l, t)| (!l, t)).collect()]
        }
        "magstripe" => magstripe_line(),
        "smartcard" => smartcard_line(),
        "usb" => usb_lines(),
        _ => return None,
    };
    let mut commands = vec!["clear".to_string()];
    commands.extend(as_pulses(&lines));
    Some(commands)
}
