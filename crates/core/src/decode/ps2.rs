//! PS/2, between a keyboard or mouse and its computer: a clock the device makes, and a
//! data line both drive. A frame is a start bit, eight bits (the lowest first), odd
//! parity and a stop bit. The device's bits are read on falling clock edges; the
//! computer asks to send by holding the clock low, and its bits are read on rising ones.

use serde::{Deserialize, Serialize};

use crate::settings::{Chan, Pair};

use super::{Logic, events::Event};

#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Ps2Settings {
    /// The clock, then the data.
    pub lines: Pair,
}

impl Ps2Settings {
    pub fn clock(&self) -> Chan {
        self.lines.a()
    }

    pub fn data(&self) -> Chan {
        self.lines.b()
    }
}

/// The computer holds the clock low at least this long before it sends: the device's
/// own low halves are at most 50 µs.
const REQUEST: f64 = 80e-6;
/// Clock pulses further apart than this belong to different frames; the clock runs at
/// 10 to 16.7 kHz.
const REST: f64 = 150e-6;

/// What a key sends in scan code set 2.
fn key(code: u8, extended: bool) -> Option<&'static str> {
    if extended {
        return Some(match code {
            0x11 => "right Alt",
            0x14 => "right Ctrl",
            0x1f => "left Windows",
            0x27 => "right Windows",
            0x4a => "keypad /",
            0x5a => "keypad Enter",
            0x69 => "End",
            0x6b => "Left",
            0x6c => "Home",
            0x70 => "Insert",
            0x71 => "Delete",
            0x72 => "Down",
            0x74 => "Right",
            0x75 => "Up",
            0x7a => "Page Down",
            0x7d => "Page Up",
            _ => return None,
        });
    }
    const KEYS: &[(u8, &str)] = &[
        (0x01, "F9"),
        (0x03, "F5"),
        (0x04, "F3"),
        (0x05, "F1"),
        (0x06, "F2"),
        (0x07, "F12"),
        (0x09, "F10"),
        (0x0a, "F8"),
        (0x0b, "F6"),
        (0x0c, "F4"),
        (0x0d, "Tab"),
        (0x0e, "`"),
        (0x11, "left Alt"),
        (0x12, "left Shift"),
        (0x14, "left Ctrl"),
        (0x15, "Q"),
        (0x16, "1"),
        (0x1a, "Z"),
        (0x1b, "S"),
        (0x1c, "A"),
        (0x1d, "W"),
        (0x1e, "2"),
        (0x21, "C"),
        (0x22, "X"),
        (0x23, "D"),
        (0x24, "E"),
        (0x25, "4"),
        (0x26, "3"),
        (0x29, "Space"),
        (0x2a, "V"),
        (0x2b, "F"),
        (0x2c, "T"),
        (0x2d, "R"),
        (0x2e, "5"),
        (0x31, "N"),
        (0x32, "B"),
        (0x33, "H"),
        (0x34, "G"),
        (0x35, "Y"),
        (0x36, "6"),
        (0x3a, "M"),
        (0x3b, "J"),
        (0x3c, "U"),
        (0x3d, "7"),
        (0x3e, "8"),
        (0x41, ","),
        (0x42, "K"),
        (0x43, "I"),
        (0x44, "O"),
        (0x45, "0"),
        (0x46, "9"),
        (0x49, "."),
        (0x4a, "/"),
        (0x4b, "L"),
        (0x4c, ";"),
        (0x4d, "P"),
        (0x4e, "-"),
        (0x52, "'"),
        (0x54, "["),
        (0x55, "="),
        (0x58, "Caps Lock"),
        (0x59, "right Shift"),
        (0x5a, "Enter"),
        (0x5b, "]"),
        (0x5d, "\\"),
        (0x66, "Backspace"),
        (0x69, "keypad 1"),
        (0x6b, "keypad 4"),
        (0x6c, "keypad 7"),
        (0x70, "keypad 0"),
        (0x71, "keypad ."),
        (0x72, "keypad 2"),
        (0x73, "keypad 5"),
        (0x74, "keypad 6"),
        (0x75, "keypad 8"),
        (0x76, "Esc"),
        (0x77, "Num Lock"),
        (0x78, "F11"),
        (0x79, "keypad +"),
        (0x7a, "keypad 3"),
        (0x7b, "keypad -"),
        (0x7c, "keypad *"),
        (0x7d, "keypad 9"),
        (0x83, "F7"),
    ];
    KEYS.iter().find(|k| k.0 == code).map(|k| k.1)
}

/// What the device says that is no key.
fn answer(code: u8) -> Option<&'static str> {
    Some(match code {
        0xaa => "self-test passed",
        0xee => "echo",
        0xfa => "acknowledge",
        0xfc | 0xfd => "self-test failed",
        0xfe => "send again",
        0x00 | 0xff => "error or buffer full",
        _ => return None,
    })
}

fn command(code: u8) -> &'static str {
    match code {
        0xed => "set lights",
        0xee => "echo",
        0xf0 => "scan code set",
        0xf2 => "read ID",
        0xf3 => "set repeat or sample rate",
        0xf4 => "enable",
        0xf5 => "disable",
        0xf6 => "set defaults",
        0xfe => "send again",
        0xff => "reset",
        _ => "",
    }
}

pub fn decode(clock: &Logic, data: &Logic, t0: f64, dt: f64) -> Result<Vec<Event>, &'static str> {
    let n = clock.levels.len().min(data.levels.len());
    let (clock, data) = (&clock.levels[..n], &data.levels[..n]);
    let falls: Vec<usize> = (1..n).filter(|&i| clock[i - 1] && !clock[i]).collect();
    let rises: Vec<usize> = (1..n).filter(|&i| !clock[i - 1] && clock[i]).collect();
    let Some(&first) = falls.first() else { return Err("no clock pulses") };
    let periods = falls.windows(2).map(|w| w[1] - w[0]).filter(|&p| (p as f64) * dt < REST);
    if periods.min().is_some_and(|p| p < 8) {
        return Err("too few samples per clock pulse: choose a faster timebase");
    }
    let time = |i: usize| t0 + (i as f64 - 0.5) * dt;
    let low_for = |fall: usize| rises.iter().find(|&&r| r > fall).map_or(n - fall, |&r| r - fall) as f64 * dt;
    let mut events = Vec::new();
    // The prefixes of a key's code.
    let (mut release, mut extended) = (false, false);
    let mut at = first;
    loop {
        let from_computer = low_for(at) > REQUEST;
        // The edges the bits are read at: the device's ten and start, or the rising ones
        // after the clock is let go.
        let edges: Vec<usize> = if from_computer {
            let Some(go) = rises.iter().position(|&r| r > at) else { break };
            rises[go + 1..].iter().copied().take(10).collect()
        } else {
            falls.iter().copied().skip_while(|&f| f < at).take(11).collect()
        };
        // A frame cut short by a rest ends there.
        let whole = edges.windows(2).take_while(|w| (w[1] - w[0]) as f64 * dt < REST).count() + 1;
        let need = if from_computer { 10 } else { 11 };
        let end = edges.get(whole.min(edges.len()).saturating_sub(1)).copied().unwrap_or(at);
        if whole >= need && edges.len() >= need {
            // The device's start bit is read; the computer's is what it holds while
            // asking.
            let bits: Vec<bool> = edges.iter().map(|&i| data[i]).collect();
            let (start, bits) = if from_computer { (false, &bits[..]) } else { (bits[0], &bits[1..]) };
            let value = (0..8).fold(0u8, |v, k| v | (bits[k] as u8) << k);
            let odd = (bits[..9].iter().filter(|&&b| b).count()) % 2 == 1;
            let framing = start || !bits[9];
            let (name, mut note) = if from_computer {
                ("host", command(value).to_string())
            } else {
                let note = match value {
                    0xe0 => {
                        extended = true;
                        "extended".to_string()
                    }
                    0xf0 => {
                        release = true;
                        "release".to_string()
                    }
                    code => {
                        let named = match answer(code) {
                            Some(a) => a.to_string(),
                            None => key(code, extended)
                                .map_or(String::new(), |k| format!("{k} {}", if release { "up" } else { "down" })),
                        };
                        (release, extended) = (false, false);
                        named
                    }
                };
                ("data", note)
            };
            if !odd {
                note = "parity error".to_string();
            } else if framing {
                note = "framing error".to_string();
            }
            events.push(Event {
                t_start: time(at),
                t_end: time(end),
                name,
                value: Some((value as u32, 8)),
                note,
                error: !odd || framing,
            });
        }
        // The next frame starts at the first falling edge after this one; after the
        // computer's, past the device's acknowledge.
        let past = if from_computer { falls.iter().copied().find(|&f| f > end) } else { Some(end) };
        let Some(next) = past.and_then(|p| falls.iter().copied().find(|&f| f > p)) else { break };
        at = next;
    }
    if events.is_empty() {
        return Err("no whole frame");
    }
    Ok(events)
}

#[cfg(test)]
mod tests {
    use super::super::events::sampled;
    use super::*;

    const DT: f64 = 2e-6;
    const HALF: f64 = 40e-6;

    /// The clock and data lines as lists of (level, seconds).
    #[derive(Default)]
    struct Lines(Vec<(bool, f64)>, Vec<(bool, f64)>);

    impl Lines {
        fn hold(&mut self, clock: bool, data: bool, time: f64) {
            self.0.push((clock, time));
            self.1.push((data, time));
        }

        fn bits(value: u8, parity_wrong: bool) -> Vec<bool> {
            let mut bits: Vec<bool> = (0..8).map(|k| value >> k & 1 == 1).collect();
            bits.push(value.count_ones().is_multiple_of(2) != parity_wrong);
            bits.push(true);
            bits
        }

        fn device(&mut self, value: u8, parity_wrong: bool) {
            self.hold(true, true, 300e-6);
            for bit in std::iter::once(false).chain(Self::bits(value, parity_wrong)) {
                // The data changes while the clock is high.
                self.hold(true, bit, HALF / 2.0);
                self.hold(false, bit, HALF);
                self.hold(true, bit, HALF / 2.0);
            }
        }

        fn computer(&mut self, value: u8) {
            self.hold(true, true, 300e-6);
            self.hold(false, true, 100e-6);
            self.hold(false, false, 20e-6);
            self.hold(true, false, HALF);
            for bit in Self::bits(value, false) {
                self.hold(false, bit, HALF);
                self.hold(true, bit, HALF);
            }
            // The device's acknowledge.
            self.hold(true, false, HALF / 2.0);
            self.hold(false, false, HALF);
            self.hold(true, true, HALF);
        }

        fn read(mut self) -> Vec<String> {
            self.hold(true, true, 300e-6);
            let events = decode(&sampled(&self.0, DT), &sampled(&self.1, DT), 0.0, DT).unwrap();
            events.iter().map(|e| format!("{} {} {}", e.name, e.hex(), e.note).trim_end().to_string()).collect()
        }
    }

    #[test]
    fn keys_and_commands() {
        let mut lines = Lines::default();
        for code in [0x1c, 0xf0, 0x1c, 0xe0, 0x75] {
            lines.device(code, false);
        }
        lines.computer(0xed);
        lines.device(0xfa, false);
        assert_eq!(
            lines.read(),
            [
                "data 1C A down",
                "data F0 release",
                "data 1C A up",
                "data E0 extended",
                "data 75 Up down",
                "host ED set lights",
                "data FA acknowledge",
            ]
        );
    }

    #[test]
    fn a_wrong_parity_bit_is_marked() {
        let mut lines = Lines::default();
        lines.device(0x1c, true);
        assert_eq!(lines.read(), ["data 1C parity error"]);
    }

    #[test]
    fn nothing_to_read() {
        let quiet = sampled(&[(true, 1e-3)], DT);
        assert_eq!(decode(&quiet, &quiet, 0.0, DT).unwrap_err(), "no clock pulses");
    }
}
