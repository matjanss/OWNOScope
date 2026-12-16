//! USB at 12 Mbit/s (full speed) and 1.5 Mbit/s (low speed), from the two data lines:
//! the packets with their kind, address, data and check sums.

use serde::{Deserialize, Serialize};

use crate::settings::{Chan, Pair};

use super::Logic;
use super::events::Event;

pub const FULL_RATE: f64 = 12e6;
pub const LOW_RATE: f64 = 1.5e6;
/// Fewest samples a bit that decode: full speed needs 100 MS/s (8.3), or 50 MS/s.
const LEAST_SAMPLES: f64 = 4.0;

#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UsbSettings {
    /// D+, then D−.
    pub lines: Pair,
    pub low_speed: bool,
}

impl UsbSettings {
    pub fn dp(&self) -> Chan {
        self.lines.a()
    }

    pub fn dm(&self) -> Chan {
        self.lines.b()
    }
}

/// What both lines do at once. J is the idle state, K the other differential one.
#[derive(Clone, Copy, PartialEq, Debug)]
enum State {
    J,
    K,
    /// Both low: the end of a packet.
    Zero,
}

/// The state of the lines at each sample, `t` samples being a bit.
fn states(dp: &[bool], dm: &[bool], low_speed: bool, t: f64) -> Vec<State> {
    let lines = dp.iter().zip(dm);
    let mut last = State::J;
    let mut states: Vec<State> = lines
        .map(|(&p, &m)| {
            last = match (p, m) {
                (false, false) => State::Zero,
                // At low speed the lines have changed places.
                (true, false) => {
                    if low_speed {
                        State::K
                    } else {
                        State::J
                    }
                }
                (false, true) => {
                    if low_speed {
                        State::J
                    } else {
                        State::K
                    }
                }
                // Between two states while both edges pass.
                (true, true) => last,
            };
            last
        })
        .collect();
    // While the two lines change places both can be low for a moment: only longer than
    // half a bit is it the end of a packet.
    let mut i = 1;
    while i < states.len() {
        if states[i] != State::Zero {
            i += 1;
            continue;
        }
        let end = (i..states.len()).find(|&k| states[k] != State::Zero).unwrap_or(states.len());
        if ((end - i) as f64) < 0.6 * t && end < states.len() {
            let before = states[i - 1];
            states[i..end].fill(before);
        }
        i = end;
    }
    states
}

/// The check sum of a token's eleven bits.
fn crc5(value: u16, bits: u32) -> u8 {
    let mut crc = 0x1fu8;
    for k in 0..bits {
        let feedback = (crc ^ (value >> k) as u8) & 1;
        crc >>= 1;
        if feedback == 1 {
            crc ^= 0x14;
        }
    }
    !crc & 0x1f
}

/// The check sum of a data packet's bytes.
fn crc16(data: &[u8]) -> u16 {
    !data.iter().fold(0xffffu16, |crc, &byte| {
        (0..8).fold(crc ^ u16::from(byte), |c, _| if c & 1 == 1 { c >> 1 ^ 0xa001 } else { c >> 1 })
    })
}

/// A packet kind's name by its four bits.
fn kind(pid: u8) -> &'static str {
    match pid {
        0x1 => "OUT",
        0x9 => "IN",
        0x5 => "SOF",
        0xd => "SETUP",
        0x3 => "DATA0",
        0xb => "DATA1",
        0x7 => "DATA2",
        0xf => "MDATA",
        0x2 => "ACK",
        0xa => "NAK",
        0xe => "STALL",
        0x6 => "NYET",
        0xc => "PRE",
        0x4 => "PING",
        0x8 => "SPLIT",
        _ => "reserved",
    }
}

/// A packet's bits after the sync pattern, each with where it began, in samples, and
/// how the packet ended: an error's name, or nothing.
fn bits(states: &[State], from: usize, t: f64) -> (Vec<(bool, f64)>, f64, Option<&'static str>) {
    let mut out = Vec::new();
    let mut at = from as f64 - 0.5;
    // The line was idle before the first edge.
    let mut last = State::J;
    let mut ones = 0;
    loop {
        let Some(&state) = states.get((at + 0.5 * t).round() as usize) else {
            return (out, at, Some("cut short"));
        };
        if state == State::Zero {
            return (out, at, None);
        }
        // No change is a one, a change a zero; after six ones a zero is put in.
        let one = state == last;
        if ones == 6 {
            if one {
                return (out, at, Some("stuff error"));
            }
            ones = 0;
        } else {
            out.push((one, at));
            ones = if one { ones + 1 } else { 0 };
        }
        last = state;
        // The next bit begins at an edge near where it should.
        let next = at + t;
        let reach = (0.4 * t) as usize;
        let around =
            (next.round() as usize).saturating_sub(reach).max(1)..(next.round() as usize + reach + 1).min(states.len());
        let edge = around
            .filter(|&k| states[k] != states[k - 1] && states[k] != State::Zero)
            .map(|k| k as f64 - 0.5)
            .min_by(|a, b| (a - next).abs().total_cmp(&(b - next).abs()));
        at = edge.unwrap_or(next);
    }
}

/// The fields of one packet, whose bits begin with the sync pattern.
fn packet(
    bits: &[(bool, f64)],
    end: f64,
    problem: Option<&'static str>,
    time: &dyn Fn(f64) -> f64,
    out: &mut Vec<Event>,
) {
    let number = |from: usize, n: usize| (0..n).fold(0u32, |v, k| v | (bits[from + k].0 as u32) << k);
    let begin = |i: usize| time(bits.get(i).map_or(end, |b| b.1));
    let mut push = |from: usize, to: usize, name, value, note: String, error| {
        out.push(Event { t_start: begin(from), t_end: begin(to), name, value, note, error });
    };
    let fail = |name: &'static str| Event {
        t_start: time(end),
        t_end: time(end),
        name,
        value: None,
        note: String::new(),
        error: true,
    };
    // Seven zeros and a one.
    if bits.len() < 16 || number(0, 8) != 0x80 {
        out.push(fail(problem.unwrap_or("no packet")));
        return;
    }
    let (pid, check) = (number(8, 4) as u8, number(12, 4) as u8);
    let good = pid ^ check == 0xf;
    let note = if good { kind(pid).to_string() } else { "bad".to_string() };
    push(8, 16, "PID", Some((u32::from(pid | check << 4), 8)), note, !good);
    if !good {
        return;
    }
    let rest = bits.len() - 16;
    match pid {
        0x1 | 0x9 | 0x5 | 0xd | 0x4 if rest >= 16 => {
            let value = number(16, 11) as u16;
            if pid == 0x5 {
                push(16, 27, "frame number", Some((value.into(), 11)), value.to_string(), false);
            } else {
                let (address, endpoint) = (value & 0x7f, value >> 7);
                push(16, 23, "address", Some((address.into(), 7)), String::new(), false);
                push(23, 27, "endpoint", Some((endpoint.into(), 4)), String::new(), false);
            }
            let (sum, expected) = (number(27, 5), u32::from(crc5(value, 11)));
            let good = sum == expected;
            let note = if good { "ok".to_string() } else { format!("bad, should be {expected:02X}") };
            push(27, 32, "CRC", Some((sum, 5)), note, !good);
        }
        0x3 | 0xb | 0x7 | 0xf if rest >= 16 => {
            let count = rest / 8;
            let mut data = Vec::new();
            for k in 0..count - 2 {
                let byte = number(16 + 8 * k, 8);
                data.push(byte as u8);
                push(16 + 8 * k, 24 + 8 * k, "data", Some((byte, 8)), String::new(), false);
            }
            // A packet that ran out of screen has no check sum to judge.
            if problem.is_none() {
                let at = 16 + 8 * (count - 2);
                let (sum, expected) = (number(at, 16), u32::from(crc16(&data)));
                let good = sum == expected && rest.is_multiple_of(8);
                let note = if good { "ok".to_string() } else { format!("bad, should be {expected:04X}") };
                push(at, at + 16, "CRC", Some((sum, 16)), note, !good);
            }
        }
        _ => {}
    }
    if let Some(problem) = problem {
        out.push(fail(problem));
    }
}

/// Every packet that begins on screen.
pub fn decode(dp: &Logic, dm: &Logic, t0: f64, dt: f64, cfg: &UsbSettings) -> Result<Vec<Event>, &'static str> {
    let rate = if cfg.low_speed { LOW_RATE } else { FULL_RATE };
    let t = 1.0 / (rate * dt);
    if t < LEAST_SAMPLES {
        return Err("too few samples per bit: choose a faster timebase");
    }
    let states = states(&dp.levels, &dm.levels, cfg.low_speed, t);
    let time = |i: f64| t0 + i * dt;
    let mut out = Vec::new();
    let mut i = 1;
    while i < states.len() {
        // A packet begins where the idle line first leaves J, after a rest of some bits.
        let rested = || states[i.saturating_sub((3.0 * t) as usize)..i].iter().all(|&s| s == State::J);
        if !(states[i] == State::K && states[i - 1] == State::J && rested()) {
            i += 1;
            continue;
        }
        let (read, end, problem) = bits(&states, i, t);
        packet(&read, end, problem, &time, &mut out);
        // On after its end: past the zeros.
        i = (end.max(i as f64) as usize) + 1;
        while i < states.len() && states[i] == State::Zero {
            i += 1;
        }
    }
    if out.is_empty() {
        return Err("no packet on screen (with the lines the other way round, or the other speed?)");
    }
    Ok(out)
}

/// A packet on the two lines as (D+, D−, seconds) stretches, from its kind and what
/// follows it, for tests and the bench: tokens take (address, endpoint), SOF a frame
/// number, data its bytes.
pub fn packet_line(pid: u8, body: &[u8], low_speed: bool) -> Vec<(bool, bool, f64)> {
    let bit = 1.0 / if low_speed { LOW_RATE } else { FULL_RATE };
    let mut bytes = vec![0x80, pid | (!pid << 4)];
    match pid {
        0x1 | 0x9 | 0x5 | 0xd => {
            let value = if pid == 0x5 {
                u16::from_le_bytes([body[0], body[1]]) & 0x7ff
            } else {
                u16::from(body[0] & 0x7f) | u16::from(body[1] & 15) << 7
            };
            let whole = value | u16::from(crc5(value, 11)) << 11;
            bytes.extend(whole.to_le_bytes());
        }
        0x3 | 0xb => {
            bytes.extend(body);
            bytes.extend(crc16(body).to_le_bytes());
        }
        _ => {}
    }
    let (j, k) = if low_speed { ((false, true), (true, false)) } else { ((true, false), (false, true)) };
    let mut out: Vec<(bool, bool, f64)> = vec![(j.0, j.1, 10.0 * bit)];
    let (mut state, mut ones) = (false, 0);
    let mut send = |one: bool, out: &mut Vec<(bool, bool, f64)>| {
        state ^= !one;
        let s = if state { k } else { j };
        out.push((s.0, s.1, bit));
    };
    for byte in bytes {
        for n in 0..8 {
            let one = byte >> n & 1 == 1;
            send(one, &mut out);
            ones = if one { ones + 1 } else { 0 };
            if ones == 6 {
                send(false, &mut out);
                ones = 0;
            }
        }
    }
    out.extend([(false, false, 2.0 * bit), (j.0, j.1, 10.0 * bit)]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decode::events::{as_text, sampled};

    fn read(line: &[(bool, bool, f64)], dt: f64, low_speed: bool) -> Result<Vec<Event>, &'static str> {
        let one = |plus: bool| {
            let levels: Vec<(bool, f64)> = line.iter().map(|&(p, m, t)| (if plus { p } else { m }, t)).collect();
            sampled(&levels, dt)
        };
        decode(&one(true), &one(false), 0.0, dt, &UsbSettings { lines: Default::default(), low_speed })
    }

    #[test]
    fn check_sums_of_the_specification() {
        // From the USB paper on CRCs: address 15h, endpoint Eh is followed by the bits
        // 10111, the lowest first; and the empty data packet's CRC16 is zero.
        assert_eq!(crc5(0x15 | 0xe << 7, 11), 0b11101);
        assert_eq!(crc16(&[]), 0);
        assert_eq!(crc16(&[0, 1, 2, 3]), 0x7aef);
    }

    #[test]
    fn a_transfer_at_both_speeds() {
        // At 100 MS/s a full speed bit is 8.33 samples; a 64 sample record holds this.
        for (low_speed, dt) in [(false, 1e-8), (false, 2e-8), (true, 4e-8)] {
            let mut line = packet_line(0xd, &[5, 0], low_speed);
            line.extend(packet_line(0x3, &[0x80, 0x06, 0xff, 0xff, 0x7f, 0, 0x12, 0], low_speed));
            line.extend(packet_line(0x2, &[], low_speed));
            line.extend(packet_line(0x5, &[0x34, 0x02], low_speed));
            let events = read(&line, dt, low_speed).unwrap();
            let text = as_text(&events, "PID");
            let lines: Vec<&str> = text.lines().collect();
            assert!(lines[0].starts_with("PID 2D (SETUP) address 05 endpoint 00 CRC "), "{text}");
            assert!(lines[1].starts_with("PID C3 (DATA0) 80 06 FF FF 7F 00 12 00 CRC "), "{text}");
            assert_eq!(lines[2], "PID D2 (ACK)", "{text}");
            assert!(lines[3].starts_with("PID A5 (SOF) frame number 234 (564) CRC"), "{text}");
            assert!(events.iter().all(|e| !e.error), "{low_speed} {dt}: {text}");
        }
    }

    #[test]
    fn both_lines_low_for_a_moment_is_no_end() {
        // Each change of state with a short stretch of both lines low in it.
        let mut line = Vec::new();
        for (p, m, t) in packet_line(0x3, &[0x12, 0x34, 0x56], false) {
            if line.last().is_some_and(|&(a, b, _): &(bool, bool, f64)| (a, b) != (p, m)) && (p || m) {
                line.push((false, false, 20e-9));
                line.push((p, m, t - 20e-9));
            } else {
                line.push((p, m, t));
            }
        }
        let events = read(&line, 4e-9, false).unwrap();
        assert!(as_text(&events, "PID").starts_with("PID C3 (DATA0) 12 34 56 CRC"), "{events:?}");
        assert!(events.iter().all(|e| !e.error), "{events:?}");
    }

    #[test]
    fn faults_are_marked() {
        let mut line = packet_line(0xb, &[1, 2, 3], false);
        // A bit of the data held at the other state.
        let i = 40;
        (line[i].0, line[i].1) = (!line[i].0, !line[i].1);
        let events = read(&line, 1e-8, false).unwrap();
        assert!(events.iter().any(|e| e.error), "{events:?}");
        // Cut off before its end.
        let line = packet_line(0x3, &[0x55; 8], false);
        let events = read(&line[..60], 1e-8, false).unwrap();
        assert_eq!(events.last().unwrap().name, "cut short");
        assert!(read(&line, 1e-6, false).is_err());
        assert!(read(&[(true, false, 1e-5)], 1e-8, false).is_err());
    }
}
