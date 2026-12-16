//! LIN, the single-wire bus of cars: a break, a sync byte, an identifier and the data
//! with a check sum, in 8N1 serial form.

use serde::{Deserialize, Serialize};

use crate::settings::Chan;

use super::events::{Event, changes};
use super::{Logic, MIN_SAMPLES_PER_BIT};

/// Common bit rates.
pub const RATES: [u32; 6] = [2400, 4800, 9600, 10_400, 19_200, 20_000];
/// A break is at least this many bit times low; a data byte stays low for 9 at most.
const BREAK_BITS: f64 = 10.5;
/// A response ends where the bus rests longer than this many bit times.
const REST_BITS: f64 = 14.0;
/// Eight data bytes and the check sum.
const MOST_BYTES: usize = 9;

#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LinSettings {
    pub channel: Chan,
    /// Bits per second; 0 measures the sync byte.
    pub baud: u32,
}

#[derive(Debug)]
pub struct Decoded {
    /// Bits per second, as the last sync byte had them.
    pub baud: f64,
    pub events: Vec<Event>,
}

/// An identifier with its two parity bits.
pub fn protected(id: u8) -> u8 {
    let bit = |n: u8| id >> n & 1;
    let p0 = bit(0) ^ bit(1) ^ bit(2) ^ bit(4);
    let p1 = !(bit(1) ^ bit(3) ^ bit(4) ^ bit(5)) & 1;
    (id & 0x3f) | p0 << 6 | p1 << 7
}

/// The inverted sum with carry. The enhanced check sum starts with the identifier
/// byte, the classic one with zero.
pub fn checksum(start: u8, data: &[u8]) -> u8 {
    !data.iter().fold(start, |sum, &b| {
        let (sum, carry) = sum.overflowing_add(b);
        sum + carry as u8
    })
}

/// Which check sum the byte `sum` is for this identifier byte and data.
fn checksum_note(pid: u8, id: u8, data: &[u8], sum: u8) -> &'static str {
    // The diagnostic frames always use the classic one.
    if checksum(pid, data) == sum && id < 0x3c {
        "enhanced, ok"
    } else if checksum(0, data) == sum {
        "classic, ok"
    } else {
        "bad"
    }
}

/// The sync byte after a break that ends at `from`: where it ends, and its bit time
/// in samples. Its five falling edges are two bits apart.
fn sync(levels: &[bool], edges: &[usize], from: usize) -> Option<(usize, f64)> {
    let falling: Vec<usize> = edges.iter().copied().filter(|&i| i > from && !levels[i]).take(5).collect();
    let [a, b, c, d, e] = falling[..] else { return None };
    let t = (e - a) as f64 / 8.0;
    let even = [b - a, c - b, d - c, e - d].iter().all(|&g| (g as f64 - 2.0 * t).abs() <= 0.3 * t + 1.0);
    // The last data bit is low, the stop bit follows.
    even.then(|| (e + (2.0 * t).round() as usize, t))
}

/// One serial byte whose start bit begins at the first falling edge after `from`,
/// within `wait` samples: the byte, where it began and ended, and whether the stop
/// bit was there.
fn byte(levels: &[bool], t: f64, from: usize, wait: f64) -> Option<(u8, usize, usize, bool)> {
    let last = (from + wait as usize).min(levels.len());
    let start = (from.max(1)..last).find(|&i| !levels[i] && levels[i - 1])?;
    let read = |bit: f64| levels.get((start as f64 + (bit + 0.5) * t - 0.5).round() as usize).copied();
    let mut value = 0u8;
    for k in 0..8 {
        value |= (read(1.0 + k as f64)? as u8) << k;
    }
    let stop = read(9.0)?;
    Some((value, start, start + (9.6 * t) as usize, stop))
}

pub fn decode(logic: &Logic, t0: f64, dt: f64, cfg: &LinSettings) -> Result<Decoded, &'static str> {
    let levels = &logic.levels;
    if levels.len() < 2 {
        return Err("no signal");
    }
    let nominal = (cfg.baud > 0).then(|| 1.0 / (cfg.baud as f64 * dt));
    if nominal.is_some_and(|t| t < MIN_SAMPLES_PER_BIT) {
        return Err("too few samples per bit: choose a faster timebase");
    }
    let edges = changes(levels);
    // Low stretches that begin and end on screen, each with its sync byte if it is
    // a break.
    let breaks: Vec<(usize, usize, usize, f64)> = edges
        .windows(2)
        .filter(|w| !levels[w[0]])
        .filter_map(|w| {
            let (end, measured) = sync(levels, &edges, w[1] - 1)?;
            // A set rate wins unless the sync byte agrees with it, within 15 %.
            let t = match nominal {
                Some(n) if (measured / n - 1.0).abs() > 0.15 => return None,
                _ => measured,
            };
            ((w[1] - w[0]) as f64 >= BREAK_BITS * t).then_some((w[0], w[1], end, t))
        })
        .collect();
    let Some(&(.., last_t)) = breaks.last() else { return Err("no break with a sync byte on screen") };
    if last_t < MIN_SAMPLES_PER_BIT {
        return Err("too few samples per bit: choose a faster timebase");
    }
    let at = |i: usize| t0 + (i as f64 - 0.5) * dt;
    let mut events = Vec::new();
    for (k, &(from, to, synced, t)) in breaks.iter().enumerate() {
        let mut push = |a: usize, b: usize, name, value: Option<u8>, note: &str, error| {
            let value = value.map(|v| (v as u32, 8));
            events.push(Event { t_start: at(a), t_end: at(b), name, value, note: note.into(), error });
        };
        push(from, to, "break", None, "", false);
        push(to + 1, synced, "sync", None, "", false);
        // Nothing beyond the next break.
        let end = breaks.get(k + 1).map_or(levels.len(), |b| b.0);
        let mut bytes = Vec::new();
        let mut next = synced;
        // Whether a byte began that the record ends inside.
        let mut half = false;
        while bytes.len() < MOST_BYTES + 1 {
            // The identifier may take its time; the data follows closely.
            let wait = if bytes.len() == 1 { 3.0 * REST_BITS } else { REST_BITS } * t;
            let Some(b) = byte(&levels[..end], t, next, wait) else {
                let until = (next + wait as usize).min(end);
                half = end == levels.len() && (next.max(1)..until).any(|i| !levels[i] && levels[i - 1]);
                break;
            };
            next = b.2;
            bytes.push(b);
        }
        // The record may end before the frame is seen to end: another byte could
        // still have followed the last one.
        let open =
            end == levels.len() && bytes.len() <= MOST_BYTES && ((end.saturating_sub(next)) as f64) < REST_BITS * t;
        let cut = || Event {
            t_start: at(end),
            t_end: at(end),
            name: "cut short",
            value: None,
            note: "the record ends inside the frame".into(),
            error: true,
        };
        let Some(&(pid, a, b, stop)) = bytes.first() else {
            if half || open {
                events.push(cut());
                continue;
            }
            push(synced, synced, "cut short", None, "no identifier", true);
            continue;
        };
        let id = pid & 0x3f;
        let good = protected(id) == pid;
        let note = match (good, stop) {
            (true, true) => String::new(),
            (false, _) => format!("bad parity, byte {pid:02X}"),
            (true, false) => "no stop bit".into(),
        };
        events.push(Event {
            t_start: at(a),
            t_end: at(b),
            name: "identifier",
            value: Some((id as u32, 6)),
            error: !note.is_empty(),
            note,
        });
        // The last byte is the check sum, unless the frame may go on and the sum
        // does not fit: then all of them are data.
        let rest = &bytes[1..];
        let fits = rest.split_last().is_some_and(|(last, data)| {
            let values: Vec<u8> = data.iter().map(|d| d.0).collect();
            checksum_note(pid, id, &values, last.0) != "bad"
        });
        let unfinished = half || (open && !fits);
        let sum_byte = rest.split_last().filter(|_| !unfinished);
        let data = sum_byte.map_or(rest, |(_, data)| data);
        for &(v, a, b, stop) in data {
            let note = if stop { "" } else { "no stop bit" };
            events.push(Event {
                t_start: at(a),
                t_end: at(b),
                name: "data",
                value: Some((v as u32, 8)),
                note: note.into(),
                error: !stop,
            });
        }
        if unfinished {
            events.push(cut());
            continue;
        }
        let Some((&(sum, sum_a, sum_b, sum_stop), _)) = sum_byte else {
            events.push(Event {
                t_start: at(b),
                t_end: at(b),
                name: "no answer",
                value: None,
                note: String::new(),
                error: false,
            });
            continue;
        };
        let values: Vec<u8> = data.iter().map(|d| d.0).collect();
        let note = checksum_note(pid, id, &values, sum);
        events.push(Event {
            t_start: at(sum_a),
            t_end: at(sum_b),
            name: "checksum",
            value: Some((sum as u32, 8)),
            note: note.into(),
            error: note == "bad" || !sum_stop,
        });
    }
    Ok(Decoded { baud: 1.0 / (last_t * dt), events })
}

#[cfg(test)]
mod tests {
    use super::super::events::{as_text, stretches};
    use super::*;

    /// 19200 baud on a 2 µs grid: 26.04 samples per bit.
    const DT: f64 = 2e-6;
    const T: f64 = 1.0 / (19_200.0 * DT);

    /// A frame as levels: the break, then each byte of `after` the sync byte.
    fn bus(frames: &[(f64, &[u8])]) -> Logic {
        let mut bits: Vec<(bool, f64)> = vec![(true, 8.0)];
        for &(break_bits, after) in frames {
            bits.extend([(false, break_bits), (true, 1.0)]);
            for &b in [0x55].iter().chain(after) {
                bits.push((false, 1.0));
                bits.extend((0..8).map(|k| (b >> k & 1 == 1, 1.0)));
                bits.push((true, 2.0));
            }
            bits.push((true, 30.0));
        }
        let (mut at, mut done) = (0.0, 0usize);
        let list: Vec<(bool, usize)> = bits
            .iter()
            .map(|&(level, n)| {
                at += n * T;
                let samples = at.round() as usize - done;
                done += samples;
                (level, samples)
            })
            .collect();
        stretches(&list)
    }

    fn read(logic: &Logic, baud: u32) -> Result<(f64, String), &'static str> {
        decode(logic, 0.0, DT, &LinSettings { channel: Chan::CH1, baud }).map(|d| (d.baud, as_text(&d.events, "break")))
    }

    #[test]
    fn parity_and_check_sums_follow_the_specification() {
        // Identifiers and their protected bytes from the LIN specification's table.
        for (id, pid) in [(0x00, 0x80), (0x01, 0xC1), (0x10, 0x50), (0x23, 0xA3), (0x3C, 0x3C), (0x3D, 0x7D)] {
            assert_eq!(protected(id), pid, "{id:02X}");
        }
        // The specification's worked example.
        assert_eq!(checksum(0x4A, &[0x55, 0x93, 0xE5]), 0xE6);
    }

    #[test]
    fn frames_with_either_check_sum_are_read() {
        let data = [0x12, 0x00, 0xFF];
        let enhanced = [vec![protected(0x23)], data.to_vec(), vec![checksum(protected(0x23), &data)]].concat();
        let classic = [vec![protected(0x05)], data.to_vec(), vec![checksum(0, &data)]].concat();
        let logic = bus(&[(13.0, &enhanced), (18.0, &classic)]);
        for baud in [0, 19_200] {
            let (found, text) = read(&logic, baud).unwrap();
            assert!((found - 19_200.0).abs() < 200.0, "{found}");
            let lines: Vec<&str> = text.lines().collect();
            assert_eq!(lines.len(), 2, "{text}");
            assert!(lines[0].starts_with("break sync identifier 23 12 00 FF checksum "), "{}", lines[0]);
            assert!(lines[0].ends_with("(enhanced, ok)"), "{}", lines[0]);
            assert!(lines[1].contains("identifier 05 12 00 FF") && lines[1].ends_with("(classic, ok)"));
        }
        // The wrong rate set by hand finds nothing.
        assert!(read(&logic, 9600).is_err());
    }

    #[test]
    fn a_frame_cut_off_by_the_record_has_no_false_check_sum() {
        let data = [0x12, 0x00, 0xFF];
        let frame = [vec![protected(0x23)], data.to_vec(), vec![checksum(protected(0x23), &data)]].concat();
        // Rest, break and delimiter, then so many bytes of 11 bits each.
        let upto = |bytes: f64| ((8.0 + 14.0 + 11.0 * bytes) * T) as usize;
        let cut = |samples: usize| {
            let mut logic = bus(&[(13.0, &frame)]);
            logic.levels.truncate(samples);
            read(&logic, 0).unwrap().1
        };
        // Inside the second data byte, and right after it.
        for samples in [upto(3.5), upto(4.0)] {
            let text = cut(samples);
            assert!(text.contains("identifier 23 12") && !text.contains("checksum"), "{text}");
            assert!(text.ends_with("cut short (the record ends inside the frame)"), "{text}");
        }
        // Right after the identifier: nobody knows yet whether an answer follows.
        assert!(cut(upto(2.0)).ends_with("cut short (the record ends inside the frame)"));
        // Right after a check sum that fits.
        assert!(cut(upto(6.0)).ends_with("(enhanced, ok)"), "{}", cut(upto(6.0)));
    }

    #[test]
    fn faults_and_missing_answers_are_marked() {
        let wrong_sum = [protected(0x11), 1, 2, 0x99];
        let wrong_parity = [protected(0x11) ^ 0x80, 1, checksum(0, &[1])];
        let silent = [protected(0x2A)];
        let (_, text) = read(&bus(&[(13.0, &wrong_sum), (13.0, &wrong_parity), (13.0, &silent)]), 0).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert!(lines[0].ends_with("checksum 99 (bad)"), "{}", lines[0]);
        assert!(lines[1].contains("(bad parity, byte"), "{}", lines[1]);
        assert!(lines[2].ends_with("identifier 2A no answer"), "{}", lines[2]);
        // Serial data without a break is no LIN.
        let plain = bus(&[(9.0, &silent)]);
        assert!(read(&plain, 0).is_err());
    }
}
