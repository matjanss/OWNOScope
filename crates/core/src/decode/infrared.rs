//! Infrared remote controls: NEC, Samsung, Sony (SIRC) and Philips RC-5, from the
//! output of a receiver or the signal that drives the sending diode, with names for the
//! buttons of common remotes.

use serde::{Deserialize, Serialize};

use crate::settings::Chan;

use super::Logic;
use super::events::{Event, changes};

#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct InfraredSettings {
    pub channel: Chan,
}

/// Pauses shorter than this are the gaps of a 30 to 60 kHz carrier, not the code's.
const CARRIER_GAP: f64 = 60e-6;
/// A frame ends where the sender is quiet for longer than this.
const FRAME_GAP: f64 = 6e-3;

/// A stretch with the sender on (a mark) or off, in seconds from the first sample.
#[derive(Clone, Copy, Debug)]
struct Stretch {
    on: bool,
    from: f64,
    to: f64,
}

impl Stretch {
    fn length(&self) -> f64 {
        self.to - self.from
    }

    /// Whether it lasts about `seconds`.
    fn is(&self, seconds: f64) -> bool {
        (self.length() - seconds).abs() < 0.28 * seconds
    }
}

/// The marks and spaces between them, from the first mark to the last, with the
/// carrier taken out. The line rests where the record begins and ends.
fn marks(levels: &[bool], dt: f64) -> Vec<Stretch> {
    let edges = changes(levels);
    let mut ends = vec![0];
    ends.extend(&edges);
    ends.push(levels.len());
    // The quiet level is that of the longer of the record's first and last stretch.
    let first = ends.get(1).copied().unwrap_or(0);
    let last = levels.len() - ends[ends.len() - 2];
    let quiet = levels.get(if first >= last { 0 } else { levels.len() - 1 }).copied().unwrap_or(true);
    let mut out: Vec<Stretch> = Vec::new();
    for w in ends.windows(2) {
        if levels[w[0]] == quiet {
            continue;
        }
        let (from, to) = (w[0] as f64 * dt, w[1] as f64 * dt);
        match out.last_mut() {
            Some(last) if from - last.to < CARRIER_GAP => last.to = to,
            _ => {
                if let Some(last) = out.last().copied() {
                    out.push(Stretch { on: false, from: last.to, to: from });
                }
                out.push(Stretch { on: true, from, to });
            }
        }
    }
    out
}

/// The name of a button, for the remotes whose codes are widely known.
fn button(protocol: &str, address: u32, command: u32) -> Option<&'static str> {
    let pick = |list: &'static [(u32, &'static str)]| list.iter().find(|b| b.0 == command).map(|b| b.1);
    match (protocol, address) {
        // The small 21 key remote sold with electronics kits.
        ("NEC", 0x00) => pick(&[
            (0x45, "CH−"),
            (0x46, "CH"),
            (0x47, "CH+"),
            (0x44, "previous"),
            (0x40, "next"),
            (0x43, "play / pause"),
            (0x07, "volume −"),
            (0x15, "volume +"),
            (0x09, "EQ"),
            (0x16, "0"),
            (0x19, "100+"),
            (0x0d, "200+"),
            (0x0c, "1"),
            (0x18, "2"),
            (0x5e, "3"),
            (0x08, "4"),
            (0x1c, "5"),
            (0x5a, "6"),
            (0x42, "7"),
            (0x52, "8"),
            (0x4a, "9"),
        ]),
        ("Samsung", 0x07) => pick(&[
            (0x02, "power"),
            (0x01, "source"),
            (0x07, "volume +"),
            (0x0b, "volume −"),
            (0x0f, "mute"),
            (0x12, "channel +"),
            (0x10, "channel −"),
        ]),
        // Sony television.
        ("Sony", 1) => pick(&[
            (0, "1"),
            (1, "2"),
            (2, "3"),
            (3, "4"),
            (4, "5"),
            (5, "6"),
            (6, "7"),
            (7, "8"),
            (8, "9"),
            (9, "0"),
            (16, "channel +"),
            (17, "channel −"),
            (18, "volume +"),
            (19, "volume −"),
            (20, "mute"),
            (21, "power"),
        ]),
        // RC-5 television.
        ("RC-5", 0) => pick(&[
            (0, "0"),
            (1, "1"),
            (2, "2"),
            (3, "3"),
            (4, "4"),
            (5, "5"),
            (6, "6"),
            (7, "7"),
            (8, "8"),
            (9, "9"),
            (12, "standby"),
            (13, "mute"),
            (16, "volume +"),
            (17, "volume −"),
            (32, "channel +"),
            (33, "channel −"),
        ]),
        _ => None,
    }
}

fn event(name: &'static str, from: f64, to: f64, value: Option<(u32, u8)>, note: impl Into<String>) -> Event {
    Event { t_start: from, t_end: to, name, value, note: note.into(), error: false }
}

/// Bits sent as the length of a mark or of the space after it, lowest first.
fn bits(frame: &[Stretch], on: bool, one: f64, zero: f64, most: usize) -> Vec<(bool, f64, f64)> {
    let mut out = Vec::new();
    for (i, s) in frame.iter().enumerate().filter(|(_, s)| s.on == on) {
        let bit = if s.is(one) {
            true
        } else if s.is(zero) {
            false
        } else {
            break;
        };
        // From the start of its mark to the end of its space.
        let from = if on { s.from } else { frame[i - 1].from };
        let to = if on { frame.get(i + 1).map_or(s.to, |n| n.to) } else { s.to };
        out.push((bit, from, to));
        if out.len() == most {
            break;
        }
    }
    out
}

fn number(bits: &[(bool, f64, f64)]) -> u32 {
    bits.iter().rev().fold(0, |v, b| v << 1 | b.0 as u32)
}

/// The fields of a run of bits.
fn field(name: &'static str, bits: &[(bool, f64, f64)]) -> Option<Event> {
    let (first, last) = (bits.first()?, bits.last()?);
    Some(event(name, first.1, last.2, Some((number(bits), bits.len() as u8)), ""))
}

/// NEC and Samsung: a long leader, then 32 bits told by the spaces.
fn nec(frame: &[Stretch], out: &mut Vec<Event>) -> bool {
    let [leader, space, ..] = frame else { return false };
    let samsung = leader.is(4.5e-3) && space.is(4.5e-3);
    let repeat = leader.is(9e-3) && space.is(2.25e-3);
    if !(samsung || leader.is(9e-3) && (space.is(4.5e-3) || repeat)) {
        return false;
    }
    let name = if samsung { "Samsung" } else { "NEC" };
    if repeat {
        out.push(event("repeat", leader.from, frame.last().map_or(space.to, |s| s.to), None, name));
        return true;
    }
    out.push(event(name, leader.from, space.to, None, ""));
    let bits = bits(&frame[2..], false, 1.69e-3, 0.56e-3, 32);
    if bits.len() < 32 {
        let at = bits.last().map_or(space.to, |b| b.2);
        out.push(Event { error: true, ..event("cut short", at, at, None, "") });
        return true;
    }
    let bytes: Vec<u32> = bits.chunks(8).map(number).collect();
    // The second byte is the first inverted, or the high half of a longer address.
    let short = if samsung { bytes[0] == bytes[1] } else { bytes[0] ^ bytes[1] == 0xff };
    let address = if short { bytes[0] } else { bytes[0] | bytes[1] << 8 };
    let part = &bits[..16];
    out.push(event("address", part[0].1, part[15].2, Some((address, if short { 8 } else { 16 })), ""));
    let command = bytes[2];
    let mut e = event("command", bits[16].1, bits[23].2, Some((command, 8)), "");
    e.note = button(name, address, command).unwrap_or_default().into();
    out.push(e);
    if let Some(mut check) = field("check", &bits[24..]) {
        let good = bytes[2] ^ bytes[3] == 0xff;
        (check.note, check.error) = (if good { "ok".into() } else { "bad".into() }, !good);
        out.push(check);
    }
    true
}

/// Sony: a leader, then 12, 15 or 20 bits told by the marks.
fn sony(frame: &[Stretch], out: &mut Vec<Event>) -> bool {
    let [leader, space, ..] = frame else { return false };
    if !(leader.is(2.4e-3) && space.is(0.6e-3)) {
        return false;
    }
    let bits = bits(&frame[2..], true, 1.2e-3, 0.6e-3, 20);
    out.push(event("Sony", leader.from, space.to, None, ""));
    if ![12, 15, 20].contains(&bits.len()) {
        let at = bits.last().map_or(space.to, |b| b.2);
        out.push(Event { error: true, ..event("cut short", at, at, None, "") });
        return true;
    }
    let command = number(&bits[..7]);
    let device = &bits[7..if bits.len() == 20 { 12 } else { bits.len() }];
    let address = number(device);
    let mut e = event("command", bits[0].1, bits[6].2, Some((command, 7)), "");
    e.note = button("Sony", address, command).unwrap_or_default().into();
    out.push(e);
    out.extend(field("address", device));
    if bits.len() == 20 {
        out.extend(field("extended", &bits[12..]));
    }
    true
}

/// RC-5: fourteen bits of 1.778 ms, each a change in its middle; a one goes from quiet
/// to sending. The first half of the first bit is quiet and cannot be seen.
fn rc5(frame: &[Stretch], out: &mut Vec<Event>) -> bool {
    const HALF: f64 = 889e-6;
    let mut halves = vec![false];
    for s in frame {
        let n = (s.length() / HALF).round();
        if !(1.0..=2.0).contains(&n) || (s.length() - n * HALF).abs() > 0.3 * HALF {
            return false;
        }
        halves.extend(std::iter::repeat_n(s.on, n as usize));
    }
    // The last bit ends quiet when it was a zero.
    if halves.len() == 27 {
        halves.push(false);
    }
    if halves.len() != 28 || halves.chunks(2).any(|c| c[0] == c[1]) {
        return false;
    }
    let start = frame[0].from - HALF;
    let at = |bit: usize| start + bit as f64 * 2.0 * HALF;
    let bit = |k: usize| halves[2 * k + 1];
    let value = |from: usize, to: usize| (from..to).fold(0u32, |v, k| v << 1 | bit(k) as u32);
    // The second start bit is the seventh command bit, inverted.
    let command = value(8, 14) | if bit(1) { 0 } else { 64 };
    let address = value(3, 8);
    out.push(event("RC-5", at(0), at(2), None, ""));
    out.push(event("toggle", at(2), at(3), Some((value(2, 3), 1)), ""));
    out.push(event("address", at(3), at(8), Some((address, 5)), ""));
    let mut e = event("command", at(8), at(14), Some((command, 7)), "");
    e.note = button("RC-5", address, command).unwrap_or_default().into();
    out.push(e);
    true
}

/// Every frame on screen. A frame the screen's start cuts into is skipped.
pub fn decode(logic: &Logic, t0: f64, dt: f64) -> Result<Vec<Event>, &'static str> {
    let marks = marks(&logic.levels, dt);
    let mut out = Vec::new();
    for frame in marks.split(|s| !s.on && s.length() > FRAME_GAP) {
        if frame.is_empty() || frame[0].from <= dt {
            continue;
        }
        if !(nec(frame, &mut out) || sony(frame, &mut out) || rc5(frame, &mut out)) && frame.len() > 4 {
            let (from, to) = (frame[0].from, frame[frame.len() - 1].to);
            out.push(Event { error: true, ..event("unknown code", from, to, None, "") });
        }
    }
    for e in &mut out {
        e.t_start += t0;
        e.t_end += t0;
    }
    if out.is_empty() {
        return Err("no remote control frame on screen (10 ms/div shows a whole one)");
    }
    Ok(out)
}

/// The line of a receiver for one frame, quiet being high: for tests and the bench.
/// Returns (level, seconds) stretches.
pub fn nec_line(address: u8, command: u8, samsung: bool) -> Vec<(bool, f64)> {
    let mut out = vec![(true, 8e-3), (false, if samsung { 4.5e-3 } else { 9e-3 }), (true, 4.5e-3)];
    let second = if samsung { address } else { !address };
    for byte in [address, second, command, !command] {
        for k in 0..8 {
            out.push((false, 0.56e-3));
            out.push((true, if byte >> k & 1 == 1 { 1.69e-3 } else { 0.56e-3 }));
        }
    }
    out.extend([(false, 0.56e-3), (true, 8e-3)]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decode::events::{as_text, sampled};

    const DT: f64 = 20e-6;
    const STARTS: &str = "NEC|Samsung|Sony|RC-5|repeat|unknown code";

    fn read(line: &[(bool, f64)]) -> String {
        as_text(&decode(&sampled(line, DT), 0.0, DT).unwrap(), STARTS)
    }

    #[test]
    fn nec_samsung_and_the_repeat() {
        let want = "NEC address 00 command 45 (CH−) check BA (ok)";
        assert_eq!(read(&nec_line(0x00, 0x45, false)), want);
        // Quiet low, as at the diode's driver.
        let inverted: Vec<_> = nec_line(0x00, 0x45, false).into_iter().map(|(l, t)| (!l, t)).collect();
        assert_eq!(read(&inverted), want);
        assert_eq!(read(&nec_line(0x07, 0x02, true)), "Samsung address 07 command 02 (power) check FD (ok)");
        let repeat = [(true, 8e-3), (false, 9e-3), (true, 2.25e-3), (false, 0.56e-3), (true, 8e-3)];
        assert_eq!(read(&repeat), "repeat (NEC)");
        let mut short = nec_line(1, 2, false);
        short.truncate(20);
        short.push((true, 8e-3));
        assert!(read(&short).ends_with("cut short"));
    }

    #[test]
    fn a_carrier_is_taken_out() {
        let mut line = Vec::new();
        for (level, time) in nec_line(0x00, 0x16, false) {
            if level {
                line.push((true, time));
            } else {
                // 38 kHz, a third of the time on.
                for _ in 0..(time / 26e-6) as usize {
                    line.extend([(false, 9e-6), (true, 17e-6)]);
                }
            }
        }
        let logic = sampled(&line, 1e-6);
        assert_eq!(as_text(&decode(&logic, 0.0, 1e-6).unwrap(), STARTS), "NEC address 00 command 16 (0) check E9 (ok)");
    }

    #[test]
    fn sony_and_rc5() {
        let mut line = vec![(true, 8e-3), (false, 2.4e-3)];
        // Command 21, device 1, twelve bits.
        let value = 21u32 | 1 << 7;
        for k in 0..12 {
            line.push((true, 0.6e-3));
            line.push((false, if value >> k & 1 == 1 { 1.2e-3 } else { 0.6e-3 }));
        }
        line.push((true, 10e-3));
        assert_eq!(read(&line), "Sony command 15 (power) address 01");

        // Start 1 1, toggle 0, address 0, command 12.
        let bits = [1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 0, 0];
        let mut line = vec![(true, 8e-3)];
        for b in bits {
            line.push((b == 1, 889e-6));
            line.push((b == 0, 889e-6));
        }
        line.push((true, 8e-3));
        assert_eq!(read(&line), "RC-5 toggle 00 address 00 command 0C (standby)");
        assert!(decode(&sampled(&[(true, 0.05)], DT), 0.0, DT).is_err());
    }
}
