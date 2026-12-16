//! Magnetic stripe cards: the two-frequency (F/2F) code of the tracks, from a read
//! head's signal or the logic output of a head amplifier, in the characters of track 1
//! or of tracks 2 and 3.

use serde::{Deserialize, Serialize};

use crate::settings::Chan;

use super::events::Event;

#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MagSettings {
    pub channel: Chan,
    /// The signal is a read head's: a flux change is a peak, not an edge.
    pub head: bool,
}

#[derive(Debug)]
pub struct Decoded {
    /// "track 1" or "track 2 / 3", with the direction of the swipe.
    pub what: String,
    pub events: Vec<Event>,
}

/// Where the flux changes in a logic signal, in samples.
pub fn edges(levels: &[bool]) -> Vec<usize> {
    super::events::changes(levels)
}

/// Where the flux changes in a head's signal: its peaks, up and down in turn, each
/// followed by a fall or rise of at least `least`.
pub fn peaks(d: &[f32], least: f32) -> Vec<usize> {
    let mut out = Vec::new();
    // The best place so far, and which way is looked.
    let (mut best, mut up) = (0, true);
    let mut began = false;
    for (i, &v) in d.iter().enumerate() {
        if (up && v > d[best]) || (!up && v < d[best]) {
            best = i;
        } else if (up && d[best] - v > least) || (!up && v - d[best] > least) {
            // The very start of the record is no peak.
            if began || best > 0 {
                out.push(best);
            }
            began = true;
            up = !up;
            best = i;
        }
    }
    out
}

/// How far a head's signal must fall or rise after a peak: a quarter of its whole
/// swing. `None` for a flat signal.
pub fn least_swing(d: &[f32]) -> Option<f32> {
    let (lo, hi) = d.iter().fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
    (hi > lo).then_some(0.25 * (hi - lo))
}

/// A bit and where it lies, in samples.
#[derive(Clone, Copy)]
struct Bit {
    one: bool,
    from: usize,
    to: usize,
}

/// The bits between flux changes: a zero is one change a bit cell apart, a one has a
/// second change in the middle. The cell's length follows the swipe's speed.
fn bits(changes: &[usize]) -> Vec<Bit> {
    let gaps: Vec<f64> = changes.windows(2).map(|w| (w[1] - w[0]) as f64).collect();
    // A stripe begins with a row of zeros: their length is the first cell.
    let even = |w: &[f64]| w.iter().all(|&g| (g / w[0] - 1.0).abs() < 0.2);
    let Some(first) = gaps.windows(6).position(even) else { return Vec::new() };
    let mut cell = gaps[first..first + 6].iter().sum::<f64>() / 6.0;
    let mut out = Vec::new();
    let mut i = first;
    while i < gaps.len() {
        let g = gaps[i];
        if g > 0.75 * cell && g < 1.4 * cell {
            out.push(Bit { one: false, from: changes[i], to: changes[i + 1] });
            cell += 0.4 * (g - cell);
            i += 1;
        } else if g > 0.3 * cell && g <= 0.75 * cell && gaps.get(i + 1).is_some_and(|&n| n <= 0.75 * cell) {
            out.push(Bit { one: true, from: changes[i], to: changes[i + 2] });
            cell += 0.4 * (g + gaps[i + 1] - cell);
            i += 2;
        } else {
            break;
        }
    }
    out
}

/// One of the two character sets: bits to a character with its parity, the code of the
/// start and end characters, and what 0 stands for.
#[derive(Clone, Copy)]
struct Format {
    name: &'static str,
    width: usize,
    start: u8,
    end: u8,
    base: u8,
}

const FORMATS: [Format; 2] = [
    Format { name: "track 1", width: 7, start: b'%' - b' ', end: b'?' - b' ', base: b' ' },
    Format { name: "track 2 / 3", width: 5, start: b';' - b'0', end: b'?' - b'0', base: b'0' },
];

/// A character's code and whether its parity is odd, as it must be.
fn character(bits: &[Bit]) -> (u8, bool) {
    let (data, parity) = bits.split_at(bits.len() - 1);
    let code = data.iter().rev().fold(0u8, |v, b| v << 1 | b.one as u8);
    let ones = data.iter().chain(parity).filter(|b| b.one).count();
    (code, ones % 2 == 1)
}

/// The characters from the start sentinel to the check character, if the bits hold
/// them in this format.
fn read_as(bits: &[Bit], f: Format, t: &dyn Fn(usize) -> f64) -> Option<Vec<Event>> {
    let from = bits.iter().position(|b| b.one)?;
    let mut chunks = bits[from..].chunks_exact(f.width);
    let first = chunks.next()?;
    if character(first) != (f.start, true) {
        return None;
    }
    let event = |c: &[Bit], name: &'static str, code: u8, error: bool, note: String| Event {
        t_start: t(c[0].from),
        t_end: t(c[c.len() - 1].to),
        name,
        value: Some(((code + f.base).into(), 8)),
        note,
        error,
    };
    let letter = |code: u8| ((code + f.base) as char).to_string();
    let mut out = vec![event(first, "start", f.start, false, letter(f.start))];
    let mut check = f.start;
    let mut ended = false;
    for c in chunks {
        let (code, odd) = character(c);
        if ended {
            // The check character makes each data bit even over the whole track.
            let good = code == check && odd;
            let note = if good { "ok".to_string() } else { "bad".to_string() };
            out.push(Event { value: Some((code.into(), f.width as u8 - 1)), ..event(c, "LRC", code, !good, note) });
            return Some(out);
        }
        check ^= code;
        ended = code == f.end;
        let name = if ended { "end" } else { "data" };
        let note = if odd { letter(code) } else { "parity".to_string() };
        out.push(event(c, name, code, !odd, note));
    }
    // The screen ends, or the swipe, before the check character.
    let at = out.last().map_or(0.0, |e| e.t_end);
    out.push(Event { t_start: at, t_end: at, name: "cut short", value: None, note: String::new(), error: true });
    Some(out)
}

/// Read a swipe from the places of its flux changes, in either direction.
pub fn decode(changes: &[usize], t0: f64, dt: f64) -> Result<Decoded, &'static str> {
    let forward = bits(changes);
    if forward.is_empty() {
        return Err("no row of equal bit cells to start from");
    }
    let t = |i: usize| t0 + i as f64 * dt;
    // Backwards: the changes from the other end.
    let last = changes[changes.len() - 1];
    let mirrored: Vec<usize> = changes.iter().rev().map(|&c| last - c).collect();
    let backward = bits(&mirrored);
    let mut best: Option<(usize, Decoded)> = None;
    for (bits, reversed) in [(&forward, false), (&backward, true)] {
        let time = |i: usize| if reversed { t(last - i) } else { t(i) };
        for f in FORMATS {
            let Some(events) = read_as(bits, f, &time) else { continue };
            let errors = events.iter().filter(|e| e.error).count();
            if best.as_ref().is_none_or(|b| errors < b.0) {
                let way = if reversed { ", swiped backwards" } else { "" };
                let mut events = events;
                if reversed {
                    events.iter_mut().for_each(|e| (e.t_start, e.t_end) = (e.t_end, e.t_start));
                }
                best = Some((errors, Decoded { what: format!("{}{way}", f.name), events }));
            }
        }
    }
    best.map(|b| b.1).ok_or("no start character found")
}

/// The flux changes of a track holding `text` (from the start to the end character),
/// with bit cells of `cell` samples, for tests and the bench: places in samples.
pub fn track_changes(text: &str, track1: bool, cell: usize) -> Vec<usize> {
    let f = FORMATS[if track1 { 0 } else { 1 }];
    let mut bits = vec![false; 12];
    let push = |code: u8, bits: &mut Vec<bool>| {
        let data: Vec<bool> = (0..f.width - 1).map(|k| code >> k & 1 == 1).collect();
        let odd = data.iter().filter(|&&b| b).count() % 2 == 0;
        bits.extend(data);
        bits.push(odd);
    };
    let mut check = 0;
    for byte in text.bytes() {
        let code = byte - f.base;
        check ^= code;
        push(code, &mut bits);
    }
    push(check, &mut bits);
    bits.extend([false; 12]);
    let mut at = cell;
    let mut changes = vec![at];
    for b in bits {
        if b {
            changes.push(at + cell / 2);
        }
        at += cell;
        changes.push(at);
    }
    changes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(d: &Decoded) -> String {
        d.events.iter().filter(|e| e.name != "LRC").filter_map(|e| e.value).map(|v| v.0 as u8 as char).collect()
    }

    #[test]
    fn both_formats_forwards_and_backwards() {
        for (card, track1) in [(";4012888888881881=2512?", false), ("%B4012^DOE/JOHN^2512?", true)] {
            let changes = track_changes(card, track1, 40);
            let d = decode(&changes, 0.0, 1e-5).unwrap();
            assert_eq!(text(&d), card, "{}", d.what);
            assert!(d.events.iter().all(|e| !e.error), "{:?}", d.events);
            assert_eq!(d.events.last().unwrap().note, "ok");
            let end = *changes.last().unwrap();
            let back: Vec<usize> = changes.iter().rev().map(|&c| end - c).collect();
            let d = decode(&back, 0.0, 1e-5).unwrap();
            assert_eq!(text(&d), card);
            assert!(d.what.ends_with("backwards"), "{}", d.what);
            assert!(d.events[0].t_start > d.events[1].t_start);
        }
    }

    #[test]
    fn a_swipe_that_slows_down_and_a_head_signal() {
        // Each cell 0.4 % longer than the one before: half as long again at the end.
        let even = track_changes(";123456789=0000?", false, 100);
        let slowing: Vec<usize> = even.iter().map(|&c| (c as f64 * (1.0 + c as f64 * 4e-5)).round() as usize).collect();
        assert_eq!(text(&decode(&slowing, 0.0, 1e-5).unwrap()), ";123456789=0000?");
        // A head gives a peak at every change, up and down in turn.
        let changes = track_changes(";42?", false, 40);
        let mut d = vec![0.0f32; changes.last().unwrap() + 100];
        for (k, &c) in changes.iter().enumerate() {
            let sign = if k % 2 == 0 { 1.0 } else { -1.0 };
            for off in -9isize..=9 {
                d[(c as isize + off) as usize] += sign * (1.0 - off.abs() as f32 / 10.0);
            }
        }
        let found = peaks(&d, 0.5);
        assert_eq!(found.len(), changes.len());
        assert_eq!(text(&decode(&found, 0.0, 1e-5).unwrap()), ";42?");
        assert!(decode(&[1, 2, 3], 0.0, 1e-5).is_err());
        // Cut off before its end.
        let cut = decode(&even[..60], 0.0, 1e-5).unwrap();
        assert!(cut.events.last().unwrap().error);
    }
}
