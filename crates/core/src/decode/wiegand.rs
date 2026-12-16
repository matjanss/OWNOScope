//! Wiegand, from card readers: two lines resting high, a short low pulse on D0 for each
//! zero and on D1 for each one, the highest bit first. The usual formats of 26 and 34
//! bits have a parity bit at each end: even over the first half, odd over the second.

use serde::{Deserialize, Serialize};

use crate::settings::{Chan, Pair};

use super::{Logic, events::Event};

#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WiegandSettings {
    /// D0, then D1.
    pub lines: Pair,
}

impl WiegandSettings {
    pub fn d0(&self) -> Chan {
        self.lines.a()
    }

    pub fn d1(&self) -> Chan {
        self.lines.b()
    }
}

/// A message has ended when the lines rest this many times the usual bit interval...
const REST: f64 = 3.5;
/// ...and at most this long: bits come every 0.2 to 20 ms.
const LONGEST: f64 = 25e-3;

fn number(bits: &[(bool, usize, usize)]) -> u32 {
    bits.iter().fold(0, |v, b| v << 1 | b.0 as u32)
}

/// The events of one message of (bit, first sample, last sample).
fn message(bits: &[(bool, usize, usize)], time: &dyn Fn(usize) -> f64, out: &mut Vec<Event>) {
    let n = bits.len();
    let ones = |part: &[(bool, usize, usize)]| part.iter().filter(|b| b.0).count();
    let span = |part: &[(bool, usize, usize)]| (time(part[0].1), time(part[part.len() - 1].2));
    let mut push = |part: &[(bool, usize, usize)], name, value, note: String, error| {
        let (t_start, t_end) = span(part);
        out.push(Event { t_start, t_end, name, value, note, error });
    };
    let facility = match n {
        26 => 8,
        34 => 16,
        _ => {
            let text: String = bits.iter().map(|b| if b.0 { '1' } else { '0' }).collect();
            let value = (n <= 32).then(|| (number(bits), n as u8));
            push(bits, "bits", value, format!("{n} bits: {text}"), false);
            return;
        }
    };
    let half = n / 2;
    let right = ones(&bits[..half]) % 2 == 0 && ones(&bits[half..]) % 2 == 1;
    let note = format!("{n} bit, {}", if right { "parity ok" } else { "parity wrong" });
    push(&bits[1..1 + facility], "facility", Some((number(&bits[1..1 + facility]), facility as u8)), note, !right);
    let card = &bits[1 + facility..n - 1];
    push(card, "card", Some((number(card), 16)), String::new(), !right);
}

pub fn decode(d0: &Logic, d1: &Logic, t0: f64, dt: f64) -> Result<Vec<Event>, &'static str> {
    // The pulses of both lines in the order they began.
    let mut bits: Vec<(bool, usize, usize)> = Vec::new();
    for (value, line) in [(false, d0), (true, d1)] {
        let mut fell = None;
        for (i, pair) in line.levels.windows(2).enumerate() {
            match (pair[0], pair[1], fell) {
                (true, false, _) => fell = Some(i + 1),
                (false, true, Some(from)) => {
                    bits.push((value, from, i + 1));
                    fell = None;
                }
                _ => {}
            }
        }
    }
    bits.sort_by_key(|b| b.1);
    if bits.is_empty() {
        return Err("no pulses");
    }
    let mut gaps: Vec<usize> = bits.windows(2).map(|w| w[1].1 - w[0].1).collect();
    gaps.sort_unstable();
    // Most gaps are between bits of one message.
    let usual = gaps.get(gaps.len() / 2).map_or(0.0, |&g| g as f64);
    let longest = (usual * REST).min(LONGEST / dt);
    let time = |i: usize| t0 + (i as f64 - 0.5) * dt;
    let mut out = Vec::new();
    for group in bits.chunk_by(|a, b| ((b.1 - a.1) as f64) <= longest) {
        // A single pulse is a glitch, or the rest of a message off the screen.
        if group.len() > 1 {
            message(group, &time, &mut out);
        }
    }
    if out.is_empty() {
        return Err("no message");
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::super::events::sampled;
    use super::*;

    const DT: f64 = 10e-6;

    fn lines(messages: &[&str]) -> (Logic, Logic) {
        let mut d = [vec![(true, 5e-3)], vec![(true, 5e-3)]];
        for text in messages {
            for bit in text.chars() {
                let one = (bit == '1') as usize;
                d[one].extend([(false, 50e-6), (true, 950e-6)]);
                d[1 - one].push((true, 1e-3));
            }
            d.iter_mut().for_each(|line| line.push((true, 40e-3)));
        }
        (sampled(&d[0], DT), sampled(&d[1], DT))
    }

    fn read(messages: &[&str]) -> Vec<String> {
        let (d0, d1) = lines(messages);
        let events = decode(&d0, &d1, 0.0, DT).unwrap();
        events
            .iter()
            .map(|e| format!("{} {:?} {}", e.name, e.value.map(|v| v.0), e.note).trim_end().to_string())
            .collect()
    }

    /// A 26-bit message of a facility and a card number with its parity bits.
    fn card(facility: u32, number: u32) -> String {
        let body = format!("{facility:08b}{number:016b}");
        let ones = |part: &str| part.matches('1').count();
        let first = ones(&body[..12]) % 2;
        let last = 1 - ones(&body[12..]) % 2;
        format!("{first}{body}{last}")
    }

    #[test]
    fn a_card_of_26_bits() {
        let sent = card(18, 34567);
        assert_eq!(read(&[&sent]), ["facility Some(18) 26 bit, parity ok", "card Some(34567)"]);
        let mut wrong = sent.into_bytes();
        wrong[20] ^= 1;
        let wrong = String::from_utf8(wrong).unwrap();
        assert!(read(&[&wrong])[0].ends_with("parity wrong"));
    }

    #[test]
    fn other_lengths_are_given_as_bits() {
        assert_eq!(read(&["1011", "0010"]), ["bits Some(11) 4 bits: 1011", "bits Some(2) 4 bits: 0010"]);
    }
}
