//! Classic CAN, from one logic channel: a transceiver's receive line, or one of the
//! bus lines.

use serde::{Deserialize, Serialize};

use super::events::Event;
use super::{Logic, MIN_SAMPLES_PER_BIT, detect_baud};

/// Common bit rates; automatic detection snaps to these.
pub const RATES: [u32; 10] = [10_000, 20_000, 33_333, 50_000, 83_333, 100_000, 125_000, 250_000, 500_000, 1_000_000];
/// Where in a bit it is read.
const SAMPLE_POINT: f64 = 0.65;
/// Recessive bits that must come before a frame: more than stuffing allows inside one.
const IDLE_BITS: f64 = 6.0;

#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CanSettings {
    pub channel: usize,
    /// Bits per second; 0 finds the rate from the shortest pulse.
    pub rate: u32,
    /// A dominant bit is a high level (the CAN_H line), not a low one.
    pub dominant_high: bool,
}

#[derive(Debug)]
pub struct Decoded {
    pub rate: f64,
    pub events: Vec<Event>,
}

/// The CRC-15 of CAN over a row of bits.
fn crc15(bits: &[bool]) -> u32 {
    bits.iter().fold(0u32, |crc, &bit| {
        let top = (crc >> 14 & 1 == 1) != bit;
        let crc = crc << 1 & 0x7fff;
        if top { crc ^ 0x4599 } else { crc }
    })
}

/// Why a frame could not be read to its end.
#[derive(PartialEq, Debug)]
enum Stop {
    /// The record ends inside it.
    Cut,
    /// Six equal bits where stuffing allows five.
    Stuff,
}

/// Reads bits, one after the other, keeping in step with the edges.
struct Reader<'a> {
    /// True where the line is recessive, which stands for a one.
    bits: &'a [bool],
    /// Samples per bit.
    t: f64,
    /// Where the next bit begins, in samples.
    at: f64,
    /// The last bit and how often it came in a row, for the stuff bits.
    last: bool,
    run: u32,
    /// The bits read so far without the stuff bits.
    taken: Vec<bool>,
}

impl Reader<'_> {
    /// The next bit on the line, stuffed or not.
    fn raw(&mut self) -> Result<bool, Stop> {
        let i = (self.at + SAMPLE_POINT * self.t).round() as usize;
        let &bit = self.bits.get(i).ok_or(Stop::Cut)?;
        // An edge near where the next bit should begin says where it does.
        let next = self.at + self.t;
        let reach = (0.34 * self.t) as usize;
        let around = (next.round() as usize).saturating_sub(reach).max(1)
            ..(next.round() as usize + reach + 1).min(self.bits.len());
        let edge = around
            .filter(|&k| self.bits[k] != self.bits[k - 1])
            .map(|k| k as f64 - 0.5)
            .min_by(|a, b| (a - next).abs().total_cmp(&(b - next).abs()));
        self.at = edge.unwrap_or(next);
        Ok(bit)
    }

    /// The next bit of the frame, with stuff bits taken out.
    fn bit(&mut self) -> Result<bool, Stop> {
        if self.run == 5 {
            let stuff = self.raw()?;
            if stuff == self.last {
                return Err(Stop::Stuff);
            }
            (self.last, self.run) = (stuff, 1);
        }
        let bit = self.raw()?;
        self.run = if bit == self.last { self.run + 1 } else { 1 };
        self.last = bit;
        self.taken.push(bit);
        Ok(bit)
    }

    fn number(&mut self, bits: u8) -> Result<u32, Stop> {
        (0..bits).try_fold(0, |v, _| Ok(v << 1 | self.bit()? as u32))
    }
}

/// Read the frame whose start bit begins at the reader's place. Fields go into `out`
/// as they are read, so that what came before an error stays.
fn frame(r: &mut Reader, t0: f64, dt: f64, out: &mut Vec<Event>) -> Result<(), Stop> {
    let at = |r: &Reader| t0 + r.at * dt;
    let mut push = |from: f64, to: f64, name, value, note: &str, error| {
        out.push(Event { t_start: from, t_end: to, name, value, note: note.into(), error });
    };
    let start = at(r);
    r.bit()?; // start of frame
    let mut id = r.number(11)?;
    let mut remote = r.bit()?;
    let extended = r.bit()?;
    if extended {
        id = id << 18 | r.number(18)?;
        remote = r.bit()?;
        r.bit()?; // r1
    }
    r.bit()?; // r0
    let note = match (extended, remote) {
        (false, false) => "",
        (false, true) => "remote",
        (true, false) => "extended",
        (true, true) => "extended, remote",
    };
    let id_end = at(r);
    push(start, id_end, "identifier", Some((id, if extended { 29 } else { 11 })), note, false);
    let length = r.number(4)?;
    push(id_end, at(r), "length", Some((length, 4)), "", false);
    // Lengths above 8 mean 8 bytes.
    for _ in 0..if remote { 0 } else { length.min(8) } {
        let from = at(r);
        let byte = r.number(8)?;
        push(from, at(r), "data", Some((byte, 8)), "", false);
    }
    let expected = crc15(&r.taken);
    let from = at(r);
    let crc = r.number(15)?;
    // A stuff bit may follow the last bit of the check sum.
    if r.run == 5 {
        let stuff = r.raw()?;
        if stuff == r.last {
            return Err(Stop::Stuff);
        }
    }
    let note = if crc == expected { "ok".to_string() } else { format!("bad, should be {expected:04X}") };
    push(from, at(r), "CRC", Some((crc, 15)), &note, crc != expected);
    if !r.raw()? {
        push(at(r) - r.t * dt, at(r), "form error", None, "CRC delimiter", true);
        return Ok(());
    }
    let from = at(r);
    let acked = !r.raw()?;
    // Nobody acknowledged: either no other node, or one that saw an error.
    push(from, at(r), "acknowledge", None, if acked { "yes" } else { "no" }, !acked);
    Ok(())
}

/// The bits of a frame as they appear on the line, a one being recessive, from the
/// start bit to the pause after it: what tests send.
#[cfg(test)]
pub fn line_bits(id: u32, extended: bool, remote: bool, data: &[u8], ack: bool, spoil_crc: bool) -> Vec<bool> {
    let mut bits = vec![false];
    let push = |bits: &mut Vec<bool>, v: u32, n: u32| bits.extend((0..n).rev().map(|k| v >> k & 1 == 1));
    if extended {
        push(&mut bits, id >> 18, 11);
        bits.extend([true, true]);
        push(&mut bits, id & 0x3ffff, 18);
        bits.extend([remote, false, false]);
    } else {
        push(&mut bits, id, 11);
        bits.extend([remote, false, false]);
    }
    push(&mut bits, data.len() as u32, 4);
    if !remote {
        for &b in data {
            push(&mut bits, b as u32, 8);
        }
    }
    let crc = crc15(&bits) ^ spoil_crc as u32;
    push(&mut bits, crc, 15);
    let mut line = Vec::new();
    let (mut last, mut run) = (true, 0);
    for b in bits {
        line.push(b);
        run = if b == last { run + 1 } else { 1 };
        last = b;
        if run == 5 {
            line.push(!b);
            (last, run) = (!b, 1);
        }
    }
    // CRC delimiter, acknowledge, its delimiter, end of frame and a pause.
    line.extend([true, !ack, true]);
    line.extend([true; 10]);
    line
}

pub fn decode(logic: &Logic, t0: f64, dt: f64, cfg: &CanSettings) -> Result<Decoded, &'static str> {
    // True where recessive.
    let bits: Vec<bool> = logic.levels.iter().map(|&l| l != cfg.dominant_high).collect();
    if bits.len() < 2 {
        return Err("no signal");
    }
    let rate = match cfg.rate {
        0 => {
            let found = detect_baud(&bits, dt).ok_or("too few changes to find the bit rate")?;
            RATES.iter().map(|&r| r as f64).find(|r| (found / r - 1.0).abs() < 0.04).unwrap_or(found)
        }
        r => r as f64,
    };
    let t = 1.0 / (rate * dt);
    if t < MIN_SAMPLES_PER_BIT {
        return Err("too few samples per bit: choose a faster timebase");
    }
    let mut events = Vec::new();
    let mut i = 1;
    // Since when the line has been recessive.
    let mut idle_from = 0;
    while i < bits.len() {
        if bits[i] {
            if !bits[i - 1] {
                idle_from = i;
            }
            i += 1;
            continue;
        }
        if !bits[i - 1] || ((i - idle_from) as f64) < IDLE_BITS * t {
            i += 1;
            continue;
        }
        let mut r = Reader { bits: &bits, t, at: i as f64 - 0.5, last: true, run: 0, taken: Vec::new() };
        let result = frame(&mut r, t0, dt, &mut events);
        let end = (r.at.max(i as f64) as usize).min(bits.len());
        if let Err(stop) = result {
            let (name, note) = match stop {
                Stop::Cut => ("cut short", "the record ends inside the frame"),
                Stop::Stuff => ("stuff error", "six equal bits"),
            };
            let from = t0 + (end as f64 - t).max(i as f64) * dt;
            let to = t0 + end as f64 * dt;
            events.push(Event { t_start: from, t_end: to, name, value: None, note: note.into(), error: true });
        }
        // On from here, waiting for the line to rest again.
        idle_from = end;
        while idle_from < bits.len() && !bits[idle_from] {
            idle_from += 1;
        }
        i = idle_from.max(i) + 1;
    }
    Ok(Decoded { rate, events })
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::events::{as_text, stretches};
    use super::*;

    const DT: f64 = 1e-7;
    /// 500 kbit/s on a 100 ns grid.
    const T: usize = 20;

    fn levels(frames: &[Vec<bool>], samples: usize) -> Logic {
        let mut list = vec![(true, 10 * samples)];
        for f in frames {
            list.extend(f.iter().map(|&b| (b, samples)));
        }
        stretches(&list)
    }

    fn text(logic: &Logic, cfg: CanSettings) -> String {
        as_text(&decode(logic, 0.0, DT, &cfg).unwrap().events, "identifier")
    }

    #[test]
    fn standard_and_extended_frames_are_read() {
        let frames = [
            line_bits(0x123, false, false, &[0xDE, 0xAD, 0x00, 0x00], true, false),
            line_bits(0x1ABCDEF0, true, false, &[0x55], true, false),
            line_bits(0x7FF, false, true, &[0, 0], false, false),
        ];
        let logic = levels(&frames, T);
        let got = decode(&logic, 0.0, DT, &CanSettings::default()).unwrap();
        assert_eq!(got.rate, 500e3);
        let lines = text(&logic, CanSettings::default());
        let lines: Vec<&str> = lines.lines().collect();
        assert!(lines[0].starts_with("identifier 123 length 4 DE AD 00 00 CRC "), "{}", lines[0]);
        assert!(lines[0].ends_with("(ok) acknowledge (yes)"), "{}", lines[0]);
        assert!(lines[1].starts_with("identifier 1ABCDEF0 (extended) length 1 55 CRC "), "{}", lines[1]);
        assert!(lines[2].starts_with("identifier 7FF (remote) length 2 CRC "), "{}", lines[2]);
        assert!(lines[2].ends_with("acknowledge (no)"));
        // The times: the identifier begins with the start bit, after ten idle bits.
        assert!((got.events[0].t_start - (10 * T) as f64 * DT).abs() < DT);
    }

    #[test]
    fn rates_that_are_a_little_off_and_the_other_polarity_are_followed() {
        let data = [0u8; 8];
        let frame = line_bits(0x000, false, false, &data, true, false);
        // Long stretches of equal bits with stuffing, 2 % slow and 2 % fast.
        for samples in [49, 51] {
            let logic = levels(std::slice::from_ref(&frame), samples);
            let cfg = CanSettings { rate: 500_000, ..CanSettings::default() };
            let t = text_at(&logic, 4e-8, cfg);
            assert!(t.contains("length 8 00 00 00 00 00 00 00 00 CRC") && t.contains("(ok)"), "{samples}: {t}");
        }
        let mut logic = levels(&[line_bits(0x2A5, false, false, &[7], true, false)], T);
        logic.levels.iter_mut().for_each(|l| *l = !*l);
        let cfg = CanSettings { dominant_high: true, ..CanSettings::default() };
        assert!(text(&logic, cfg).starts_with("identifier 2A5 length 1 07 CRC"));
    }

    fn text_at(logic: &Logic, dt: f64, cfg: CanSettings) -> String {
        as_text(&decode(logic, 0.0, dt, &cfg).unwrap().events, "identifier")
    }

    #[test]
    fn errors_are_marked() {
        let bad = line_bits(0x100, false, false, &[1, 2], true, true);
        let t = text(&levels(&[bad], T), CanSettings::default());
        assert!(t.contains("(bad, should be "), "{t}");
        // Six dominant bits: an error frame. The next frame is read again.
        let mut broken = line_bits(0x100, false, false, &[1, 2], true, false);
        broken.truncate(20);
        broken.extend([false; 6]);
        broken.extend([true; 11]);
        let next = line_bits(0x101, false, false, &[3], true, false);
        let t = text(&levels(&[broken, next], T), CanSettings::default());
        assert!(t.contains("stuff error"), "{t}");
        assert!(t.lines().last().unwrap().starts_with("identifier 101 length 1 03 CRC"), "{t}");
        // Cut off by the end of the record.
        let mut short = levels(&[line_bits(0x100, false, false, &[1, 2], true, false)], T);
        short.levels.truncate(40 * T);
        assert!(text(&short, CanSettings::default()).ends_with("cut short (the record ends inside the frame)"));
        // Too slow a timebase.
        let slow = decode(
            &levels(&[line_bits(1, false, false, &[], true, false)], T),
            0.0,
            1e-5,
            &CanSettings { rate: 500_000, ..CanSettings::default() },
        );
        assert!(slow.is_err());
    }

    #[test]
    fn the_check_sum_matches_a_worked_example() {
        // The CRC of a single one bit is the polynomial.
        assert_eq!(crc15(&[true]), 0x4599);
        assert_eq!(crc15(&[false; 20]), 0);
    }
}
