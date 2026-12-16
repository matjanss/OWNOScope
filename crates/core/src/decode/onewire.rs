//! 1-Wire: one line, high at rest. The host pulls it low for a reset, the devices
//! answer with a presence pulse, and each bit is a low pulse whose length tells it.

use serde::{Deserialize, Serialize};

use crate::settings::Chan;

use super::Logic;
use super::events::{Event, changes};

/// Standard speed, in seconds: a reset is longer than this.
const RESET: f64 = 400e-6;
/// A bit slot held low longer than this is a zero.
const ONE_AT_MOST: f64 = 15e-6;
/// And a zero is no longer than this.
const ZERO_AT_MOST: f64 = 150e-6;
/// A presence pulse starts this soon after the reset, and lasts this long.
const PRESENCE_WITHIN: f64 = 80e-6;
const PRESENCE: std::ops::RangeInclusive<f64> = 40e-6..=300e-6;
/// Fewer samples than this in a one's pulse cannot be told from a zero.
const COARSEST: f64 = 5e-6;

#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct OneWireSettings {
    pub channel: Chan,
}

/// The CRC-8 of 1-Wire; over data followed by its check byte it gives 0.
pub fn crc8(data: &[u8]) -> u8 {
    data.iter().fold(0, |crc, &b| (0..8).fold(crc ^ b, |c, _| if c & 1 == 1 { c >> 1 ^ 0x8C } else { c >> 1 }))
}

/// What a ROM command asks for.
fn rom_command(c: u8) -> &'static str {
    match c {
        0x33 => "read ROM",
        0x55 => "match ROM",
        0xCC => "skip ROM",
        0xF0 => "search ROM",
        0xEC => "alarm search",
        0xA5 => "resume",
        0x3C => "overdrive skip",
        0x69 => "overdrive match",
        _ => "unknown",
    }
}

/// Where in a transfer the next byte belongs.
#[derive(Clone, Copy)]
enum Next {
    Command,
    /// Byte `n` of the eight of a ROM code.
    Rom(usize),
    Data,
    /// A search goes bit by bit: no bytes to read.
    Search,
}

/// Decode what follows the first reset on screen: before it, bytes cannot be told
/// apart.
pub fn decode(logic: &Logic, t0: f64, dt: f64) -> Result<Vec<Event>, &'static str> {
    if logic.levels.len() < 2 {
        return Err("no signal");
    }
    if dt > COARSEST {
        return Err("too few samples per pulse: choose a faster timebase");
    }
    let at = |i: usize| t0 + (i as f64 - 0.5) * dt;
    let edges = changes(&logic.levels);
    // Low pulses that begin and end on screen.
    let pulses: Vec<(usize, usize)> = edges.windows(2).filter(|w| !logic.levels[w[0]]).map(|w| (w[0], w[1])).collect();
    let mut events: Vec<Event> = Vec::new();
    let mut next = None;
    let (mut value, mut bits, mut began) = (0u8, 0, 0);
    let mut rom = Vec::new();
    let mut slots = 0u32;
    let mut k = 0;
    let event = |a: usize, b: usize, name, value: Option<u8>, note: String, error| Event {
        t_start: at(a),
        t_end: at(b),
        name,
        value: value.map(|v| (v as u32, 8)),
        note,
        error,
    };
    while k < pulses.len() {
        let (a, b) = pulses[k];
        let low = (b - a) as f64 * dt;
        k += 1;
        if low >= RESET {
            if bits > 0 {
                events.push(event(began, a, "broken", None, format!("{bits} bits"), true));
            }
            slots = 0;
            events.push(event(a, b, "reset", None, String::new(), false));
            (next, value, bits) = (Some(Next::Command), 0, 0);
            rom.clear();
            let answer = pulses.get(k).filter(|&&(c, d)| {
                ((c - b) as f64 * dt) <= PRESENCE_WITHIN && PRESENCE.contains(&((d - c) as f64 * dt))
            });
            match answer {
                Some(&(c, d)) => {
                    events.push(event(c, d, "presence", None, String::new(), false));
                    k += 1;
                }
                None => events.push(event(b, b, "no presence", None, String::new(), true)),
            }
            continue;
        }
        let Some(place) = next else { continue };
        if low > ZERO_AT_MOST {
            events.push(event(a, b, "broken", None, "a pulse of no known length".into(), true));
            next = None;
            continue;
        }
        if let Next::Search = place {
            if slots == 0 {
                began = a;
            }
            slots += 1;
            // The search's slots are counted into one field, which grows.
            match events.last_mut().filter(|e| e.name == "search") {
                Some(e) => (e.t_end, e.note) = (at(b), format!("{slots} slots")),
                None => events.push(event(began, b, "search", None, format!("{slots} slots"), false)),
            }
            continue;
        }
        if bits == 0 {
            began = a;
        }
        value |= ((low <= ONE_AT_MOST) as u8) << bits;
        bits += 1;
        if bits < 8 {
            continue;
        }
        // The slot of the last bit lasts a while after a short pulse.
        let end = b.max(a + (60e-6 / dt) as usize);
        let (name, note, error, then) = match place {
            Next::Command => {
                let then = match value {
                    0x33 | 0x55 | 0x69 => Next::Rom(0),
                    0xF0 | 0xEC => Next::Search,
                    _ => Next::Data,
                };
                let note = rom_command(value);
                ("ROM command", note.to_string(), note == "unknown", then)
            }
            Next::Rom(n) => {
                rom.push(value);
                let (note, error) = match n {
                    0 => ("family".to_string(), false),
                    7 if crc8(&rom) == 0 => ("CRC ok".to_string(), false),
                    7 => ("CRC bad".to_string(), true),
                    _ => (String::new(), false),
                };
                ("ROM byte", note, error, if n == 7 { Next::Data } else { Next::Rom(n + 1) })
            }
            Next::Data | Next::Search => ("data", String::new(), false, Next::Data),
        };
        events.push(event(began, end, name, Some(value), note, error));
        (next, value, bits) = (Some(then), 0, 0);
    }
    if next.is_none() && events.is_empty() {
        return Err("no reset pulse on screen");
    }
    Ok(events)
}

#[cfg(test)]
mod tests {
    use super::super::events::{as_text, stretches};
    use super::*;

    const DT: f64 = 1e-6;

    /// A reset with or without an answer, then bytes.
    fn bus(transfers: &[(bool, &[u8])]) -> Logic {
        let mut list = vec![(true, 100)];
        for &(presence, bytes) in transfers {
            list.extend([(false, 500), (true, 30)]);
            if presence {
                list.extend([(false, 120), (true, 330)]);
            } else {
                list.push((true, 450));
            }
            for &b in bytes {
                for k in 0..8 {
                    let low = if b >> k & 1 == 1 { 6 } else { 60 };
                    list.extend([(false, low), (true, 70 - low)]);
                }
            }
        }
        list.push((true, 100));
        stretches(&list)
    }

    fn text(logic: &Logic) -> String {
        as_text(&decode(logic, 0.0, DT).unwrap(), "reset")
    }

    #[test]
    fn the_check_sum_of_a_rom_code() {
        // Maxim's worked example (application note 27).
        let code = [0x02, 0x1C, 0xB8, 0x01, 0x00, 0x00, 0x00, 0xA2];
        assert_eq!(crc8(&code[..7]), 0xA2);
        assert_eq!(crc8(&code), 0);
    }

    #[test]
    fn commands_rom_codes_and_data_are_read() {
        let code = [0x28, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66];
        let match_rom = [vec![0x55], code.to_vec(), vec![crc8(&code), 0xBE]].concat();
        let logic = bus(&[(true, &[0xCC, 0x44]), (true, &match_rom)]);
        let t = text(&logic);
        let lines: Vec<&str> = t.lines().collect();
        assert_eq!(lines[0], "reset presence ROM command CC (skip ROM) 44");
        assert!(lines[1].starts_with("reset presence ROM command 55 (match ROM) 28 (family) 11 22"), "{}", lines[1]);
        assert!(lines[1].ends_with("(CRC ok) BE"), "{}", lines[1]);
        let mut wrong = match_rom.clone();
        wrong[8] ^= 1;
        assert!(text(&bus(&[(true, &wrong)])).contains("(CRC bad)"));
    }

    #[test]
    fn a_search_a_missing_answer_and_a_cut_byte() {
        let t = text(&bus(&[(false, &[0xF0, 0xAA, 0x55])]));
        assert_eq!(t, "reset no presence ROM command F0 (search ROM) search (16 slots)");
        let mut logic = bus(&[(true, &[0xCC])]);
        // Three slots and then another reset.
        for _ in 0..3 {
            logic.levels.extend(stretches(&[(false, 6), (true, 64)]).levels);
        }
        logic.levels.extend(bus(&[(true, &[])]).levels);
        assert!(text(&logic).contains("broken (3 bits)\nreset presence"), "{}", text(&logic));
        assert!(decode(&stretches(&[(true, 10), (false, 6), (true, 10)]), 0.0, DT).is_err());
        assert!(decode(&logic, 0.0, 20e-6).is_err());
    }
}
