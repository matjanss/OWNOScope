//! Contact smart cards (ISO 7816-3): the characters on the I/O line, the card's
//! answer to reset, the exchange that changes the bit rate (PPS) and what follows at
//! the new rate.

use serde::{Deserialize, Serialize};

use crate::settings::Chan;

use super::events::{Event, changes};
use super::{Logic, MIN_SAMPLES_PER_BIT};

#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SmartcardSettings {
    pub channel: Chan,
}

#[derive(Debug)]
pub struct Decoded {
    /// Bits per second of the last characters read.
    pub rate: f64,
    pub events: Vec<Event>,
}

/// One character as it came: the line's levels, not yet turned into a value.
#[derive(Clone, Copy)]
struct Raw {
    start: f64,
    end: f64,
    /// Eight data bits in the order sent, and the parity bit.
    levels: [bool; 9],
    /// The receiver pulled the line low after the parity bit: send it again.
    refused: bool,
}

impl Raw {
    /// The value, and whether the parity is right. In the inverse convention a low
    /// level is a one and the highest bit comes first.
    fn value(&self, inverse: bool) -> (u8, bool) {
        let one = |k: usize| self.levels[k] != inverse;
        let value = (0..8).fold(0u8, |v, k| v | (one(k) as u8) << if inverse { 7 - k } else { k });
        let ones = (0..9).filter(|&k| one(k)).count();
        (value, ones % 2 == 0)
    }
}

/// The character whose start bit begins at sample `at`, `etu` samples to a bit.
fn character(levels: &[bool], at: usize, etu: f64) -> Option<Raw> {
    let start = at as f64 - 0.5;
    let read = |bit: f64| levels.get((start + bit * etu).round() as usize).copied();
    if read(0.5)? {
        return None;
    }
    let mut bits = [false; 9];
    for (k, bit) in bits.iter_mut().enumerate() {
        *bit = read(k as f64 + 1.5)?;
    }
    // The error signal starts half a bit after the parity bit's end. The next
    // character's start bit comes no sooner than a whole bit after it.
    let refused = read(10.7) == Some(false) && read(10.9) == Some(false);
    Some(Raw { start, end: start + 10.0 * etu, levels: bits, refused })
}

/// The next start bit at or after sample `from`.
fn next_start(levels: &[bool], from: usize) -> Option<usize> {
    (from.max(1)..levels.len()).find(|&i| !levels[i] && levels[i - 1])
}

/// Clock cycles per bit divided by the divisor, from the byte that names them (TA1 or
/// PPS1): Fi over Di. `None` for the codes with no meaning.
pub fn clocks_per_bit(code: u8) -> Option<f64> {
    let f = [372, 372, 558, 744, 1116, 1488, 1860, 0, 0, 512, 768, 1024, 1536, 2048, 0, 0][(code >> 4) as usize];
    let d = [0, 1, 2, 4, 8, 16, 32, 64, 12, 20, 0, 0, 0, 0, 0, 0][(code & 15) as usize];
    (f > 0 && d > 0).then(|| f64::from(f) / f64::from(d))
}

/// The name of a command's instruction byte.
fn instruction(ins: u8) -> &'static str {
    match ins {
        0x04 => "deactivate file",
        0x20 => "verify PIN",
        0x24 => "change PIN",
        0x2c => "unblock PIN",
        0x44 => "activate file",
        0x70 => "manage channel",
        0x82 => "external authenticate",
        0x84 => "get challenge",
        0x88 => "internal authenticate",
        0xa4 => "select",
        0xb0 | 0xb1 => "read binary",
        0xb2 | 0xb3 => "read record",
        0xc0 => "get response",
        0xca | 0xcb => "get data",
        0xd0 | 0xd1 => "write binary",
        0xd2 => "write record",
        0xd6 | 0xd7 => "update binary",
        0xda | 0xdb => "put data",
        0xdc => "update record",
        0xe0 => "create file",
        0xe2 => "append record",
        0xe4 => "delete file",
        _ => "",
    }
}

/// Whether the edges of the character that begins at sample `at` lie whole bits of
/// `etu` samples apart.
fn in_step(levels: &[bool], at: usize, etu: f64) -> bool {
    let end = (at + (10.0 * etu) as usize).min(levels.len());
    let edges: Vec<usize> = (at..end).filter(|&i| i > 0 && levels[i] != levels[i - 1]).collect();
    edges.windows(2).all(|w| {
        let bits = (w[1] - w[0]) as f64 / etu;
        bits > 0.8 && (bits - bits.round()).abs() < 0.2
    })
}

/// What the bytes after the first character have said so far.
struct Card<'a> {
    levels: &'a [bool],
    t0: f64,
    dt: f64,
    /// Samples per bit now, and the other rate the card has named.
    etu: f64,
    other: Option<f64>,
    /// The rate has just changed: the next character shows whether it did.
    unsure: bool,
    inverse: bool,
    /// Where the next character is looked for.
    at: usize,
    events: Vec<Event>,
}

impl Card<'_> {
    /// Read the next character and add it as a field.
    fn byte(&mut self, name: &'static str, note: &str) -> Option<u8> {
        let start = next_start(self.levels, self.at)?;
        let raw = self.settle(start)?;
        // The next start bit comes at least one bit after the parity bit.
        self.at = (raw.start + 10.7 * self.etu) as usize;
        let (value, parity) = raw.value(self.inverse);
        let mut note = note.to_string();
        if !parity {
            note = "parity".into();
        }
        if raw.refused {
            note = "refused: sent again".into();
            // Step over the error signal.
            self.at = (raw.start + 12.5 * self.etu) as usize;
        }
        self.events.push(Event {
            t_start: self.t0 + raw.start * self.dt,
            t_end: self.t0 + raw.end * self.dt,
            name,
            value: Some((value.into(), 8)),
            note,
            error: !parity || raw.refused,
        });
        // A refused character comes again.
        if raw.refused { self.byte(name, "") } else { Some(value) }
    }

    /// The character that begins at sample `start`, at whichever of the two rates the
    /// card has named fits it; that rate is used from here on.
    fn settle(&mut self, start: usize) -> Option<Raw> {
        let clean = |r: &Raw, inverse: bool| !r.refused && r.value(inverse).1;
        // A line that still moves in whole bits of the slower rate has not changed.
        if std::mem::take(&mut self.unsure)
            && let Some(other) = self.other.filter(|&o| o > 1.5 * self.etu)
            && in_step(self.levels, start, other)
            && character(self.levels, start, other).is_some_and(|r| clean(&r, self.inverse))
        {
            self.other = Some(self.etu);
            self.etu = other;
        }
        let raw = character(self.levels, start, self.etu)?;
        // A change of rate can come later than expected, or not at all: a character
        // that is wrong at this rate and right at the other tells which it is.
        if !clean(&raw, self.inverse)
            && let Some(other) = self.other
            && let Some(better) = character(self.levels, start, other).filter(|r| clean(r, self.inverse))
        {
            self.other = Some(self.etu);
            self.etu = other;
            return Some(better);
        }
        Some(raw)
    }

    /// The value of the next character, without taking it.
    fn peek(&mut self) -> Option<u8> {
        let start = next_start(self.levels, self.at)?;
        Some(self.settle(start)?.value(self.inverse).0)
    }

    /// The answer to reset after TS. Returns TA1 and whether the card stays in that
    /// rate without being asked (TA2 present).
    fn answer_to_reset(&mut self) -> Option<(Option<u8>, bool)> {
        let t0 = self.byte("T0", "")?;
        let historical = t0 & 15;
        let (mut present, mut i) = (t0 >> 4, 1);
        let (mut ta1, mut specific, mut check) = (None, false, false);
        loop {
            const NAMES: [[&str; 4]; 4] = [
                ["TA1", "TB1", "TC1", "TD1"],
                ["TA2", "TB2", "TC2", "TD2"],
                ["TA3", "TB3", "TC3", "TD3"],
                ["TA", "TB", "TC", "TD"],
            ];
            let names = NAMES[(i - 1).min(3)];
            let mut next = 0;
            for (k, name) in names.iter().enumerate() {
                if present & (1 << k) == 0 {
                    continue;
                }
                let v = self.byte(name, "")?;
                match (i, k) {
                    (1, 0) => ta1 = Some(v),
                    (2, 0) => specific = true,
                    (_, 3) => {
                        next = v >> 4;
                        check |= v & 15 != 0;
                    }
                    _ => {}
                }
            }
            if next == 0 {
                break;
            }
            present = next;
            i += 1;
            // More than a card can send.
            if i > 8 {
                return None;
            }
        }
        for _ in 0..historical {
            self.byte("historical", "")?;
        }
        if check {
            self.byte("TCK", "check byte")?;
        }
        Some((ta1, specific))
    }

    /// A PPS request or reply: its bytes, from the one after the leading FF.
    fn pps(&mut self) -> Option<Option<u8>> {
        let pps0 = self.byte("PPS0", "")?;
        let mut pps1 = None;
        for (bit, name) in [(4, "PPS1"), (5, "PPS2"), (6, "PPS3")] {
            if pps0 & (1 << bit) != 0 {
                let v = self.byte(name, "")?;
                if bit == 4 {
                    pps1 = Some(v);
                }
            }
        }
        self.byte("PCK", "check byte")?;
        Some(pps1)
    }

    /// A new rate, from the clocks per bit the card started with (372).
    fn change_rate(&mut self, first: f64, code: u8) {
        if let Some(clocks) = clocks_per_bit(code) {
            self.other = Some(self.etu);
            self.etu = first * clocks / 372.0;
            self.unsure = true;
            if let Some(last) = self.events.last_mut() {
                let rate = 1.0 / (self.etu * self.dt);
                last.note = format!("now {rate:.0} bit/s");
            }
        }
    }

    /// Everything after the first character.
    fn session(&mut self, first: f64) -> Option<()> {
        let (ta1, specific) = self.answer_to_reset()?;
        if specific && let Some(code) = ta1 {
            self.change_rate(first, code);
        }
        // A PPS exchange begins with FF, which no command's class byte is.
        if self.peek() == Some(0xff) {
            self.byte("PPS", "request")?;
            let asked = self.pps()?;
            self.byte("PPS", "reply")?;
            let granted = self.pps()?;
            // The rate changes when the card repeats what was asked.
            if let Some(code) = granted.filter(|&g| Some(g) == asked) {
                self.change_rate(first, code);
            }
        }
        if self.etu < MIN_SAMPLES_PER_BIT {
            return None;
        }
        // Commands and data: the first five bytes of a command have names.
        loop {
            let class = self.peek()?;
            if class == 0x00 || class == 0x80 || class == 0xa0 {
                self.byte("CLA", "")?;
                let ins = self.byte("INS", "")?;
                if let Some(e) = self.events.last_mut() {
                    e.note = instruction(ins).into();
                }
                for name in ["P1", "P2", "P3"] {
                    self.byte(name, "")?;
                }
            } else {
                self.byte("data", "")?;
            }
        }
    }
}

/// Read a session from its reset: the line must be seen from before the first
/// character of the card's answer.
pub fn decode(logic: &Logic, t0: f64, dt: f64) -> Result<Decoded, &'static str> {
    let levels = &logic.levels;
    let edges = changes(levels);
    let falling: Vec<usize> = edges.iter().copied().filter(|&i| !levels[i]).collect();
    // The first character, TS: its first two falling edges are three bits apart in
    // both conventions.
    let found = falling.windows(2).find_map(|w| {
        let etu = (w[1] - w[0]) as f64 / 3.0;
        let idle = levels[..w[0]].iter().rev().take_while(|&&l| l).count();
        if etu < MIN_SAMPLES_PER_BIT || w[0] == 0 || (idle as f64) < etu.min(w[0] as f64) {
            return None;
        }
        let raw = character(levels, w[0], etu)?;
        [(false, 0x3b), (true, 0x3f)]
            .into_iter()
            .find(|&(inverse, ts)| raw.value(inverse) == (ts, true))
            .map(|(inverse, _)| (w[0], etu, inverse))
    });
    let Some((at, etu, inverse)) = found else {
        return Err("no answer to reset (TS) on screen");
    };
    let mut card = Card { levels, t0, dt, etu, other: None, unsure: false, inverse, at, events: Vec::new() };
    card.byte("ATR", if inverse { "inverse convention" } else { "direct convention" });
    // Ends where the screen does.
    card.session(etu);
    Ok(Decoded { rate: 1.0 / (card.etu * dt), events: card.events })
}

/// The line of a session for tests and the bench: each byte after `gaps` bits of
/// rest, at `etu` seconds a bit. Returns (level, seconds) stretches.
pub fn line(bytes: &[(u8, f64)], inverse: bool) -> Vec<(bool, f64)> {
    let mut out = vec![(true, 20.0 * bytes.first().map_or(1e-4, |b| b.1))];
    for &(byte, etu) in bytes {
        out.push((false, etu));
        let ones = byte.count_ones();
        for k in 0..9 {
            let one = if k == 8 { ones % 2 == 1 } else { byte >> if inverse { 7 - k } else { k } & 1 == 1 };
            out.push((one != inverse, etu));
        }
        out.push((true, 3.0 * etu));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decode::events::{as_text, sampled};

    const ETU: f64 = 104e-6;

    fn read(bytes: &[(u8, f64)], inverse: bool) -> Decoded {
        decode(&sampled(&line(bytes, inverse), 2e-6), 0.0, 2e-6).unwrap()
    }

    #[test]
    fn answer_to_reset_pps_and_a_command_at_the_new_rate() {
        // TS T0 TA1 TD1 two historical bytes, TD1 naming T=1 so that a TCK follows.
        let atr = [0x3b, 0x92, 0x95, 0x01, 0x80, 0x31, 0x12];
        // PPS asks for TA1 = 95 (F 512, D 16): 32 clocks a bit instead of 372.
        let fast = ETU * 32.0 / 372.0;
        let mut bytes: Vec<(u8, f64)> = atr.iter().map(|&b| (b, ETU)).collect();
        bytes.extend([0xff, 0x11, 0x95, 0x7b, 0xff, 0x11, 0x95, 0x7b].map(|b| (b, ETU)));
        bytes.extend([0x00, 0xa4, 0x04, 0x00, 0x02, 0xa4].map(|b| (b, fast)));
        let d = read(&bytes, false);
        let text = as_text(&d.events, "ATR|PPS|CLA");
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(
            lines[0], "ATR 3B (direct convention) T0 92 TA1 95 TD1 01 historical 80 historical 31 TCK 12 (check byte)",
            "{text}"
        );
        assert_eq!(lines[1], "PPS FF (request) PPS0 11 PPS1 95 PCK 7B (check byte)", "{text}");
        assert!(lines[2].starts_with("PPS FF (reply)") && lines[2].contains("now 111"), "{text}");
        assert_eq!(lines[3], "CLA 00 INS A4 (select) P1 04 P2 00 P3 02 A4", "{text}");
        assert!(d.events.iter().all(|e| !e.error), "{text}");
        assert!((d.rate * fast - 1.0).abs() < 0.02, "{}", d.rate);
    }

    #[test]
    fn a_rate_change_that_does_not_come_and_a_short_guard_time() {
        // TA2 names a specific mode, yet the traffic goes on at the first rate.
        let mut bytes: Vec<(u8, f64)> = [0x3b, 0x90, 0x13, 0x10, 0x00].iter().map(|&b| (b, ETU)).collect();
        bytes.extend([0x12, 0x34, 0x56].map(|b| (b, ETU)));
        let d = read(&bytes, false);
        assert!(as_text(&d.events, "ATR").ends_with("12 34 56"), "{:?}", d.events);
        assert!(d.events.iter().all(|e| !e.error));
        // Characters a bit apart, as T=1 sends them, are not refusals.
        let mut line = line(&[(0x3b, ETU), (0x00, ETU), (0x80, ETU), (0x00, ETU)], false);
        for stretch in line.iter_mut().filter(|s| s.1 > 2.5 * ETU && s.1 < 3.5 * ETU) {
            stretch.1 = ETU;
        }
        line.push((true, 20.0 * ETU));
        let d = decode(&sampled(&line, 2e-6), 0.0, 2e-6).unwrap();
        assert!(d.events.iter().all(|e| !e.error), "{:?}", d.events);
    }

    #[test]
    fn the_inverse_convention_and_a_specific_mode() {
        // TA2 present: the card goes to TA1's rate (F 372, D 4) without a PPS.
        let fast = ETU / 4.0;
        let mut bytes: Vec<(u8, f64)> = [0x3f, 0x90, 0x13, 0x10, 0x00].iter().map(|&b| (b, ETU)).collect();
        bytes.extend([0x12, 0x34].map(|b| (b, fast)));
        let d = read(&bytes, true);
        let text = as_text(&d.events, "ATR");
        assert!(text.starts_with("ATR 3F (inverse convention) T0 90 TA1 13 TD1 10 TA2 00"), "{text}");
        assert!(text.ends_with("12 34"), "{text}");
        assert!(decode(&sampled(&[(true, 1e-3), (false, 1e-4), (true, 1e-3)], 2e-6), 0.0, 2e-6).is_err());
        assert_eq!(clocks_per_bit(0x11), Some(372.0));
        assert_eq!(clocks_per_bit(0x70), None);
    }
}
