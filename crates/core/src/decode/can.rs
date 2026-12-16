//! CAN, classic and FD, from one logic channel: a transceiver's receive line, or one
//! of the bus lines.

use serde::{Deserialize, Serialize};

use crate::settings::Chan;

use super::events::Event;
use super::{Logic, MIN_SAMPLES_PER_BIT, detect_baud};

/// Common bit rates; automatic detection snaps to these.
pub const RATES: [u32; 10] = [10_000, 20_000, 33_333, 50_000, 83_333, 100_000, 125_000, 250_000, 500_000, 1_000_000];
/// Common bit rates of the data of an FD frame that switches.
pub const FD_RATES: [u32; 6] = [500_000, 1_000_000, 2_000_000, 4_000_000, 5_000_000, 8_000_000];
/// Bytes of data that each length code of an FD frame stands for.
const FD_LENGTHS: [usize; 16] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 12, 16, 20, 24, 32, 48, 64];
/// Recessive bits that must come before a frame: more than stuffing allows inside one.
const IDLE_BITS: f64 = 6.0;

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct CanSettings {
    pub channel: Chan,
    /// Bits per second; 0 finds the rate from the shortest pulse.
    pub rate: u32,
    /// A dominant bit is a high level (the CAN_H line), not a low one.
    pub dominant_high: bool,
    /// Of the data of FD frames that switch to a faster rate; 0 finds it.
    pub fd_rate: u32,
    /// Where in a bit it is read, in percent: at the first rate, and at the data's.
    pub sample: u8,
    pub fd_sample: u8,
}

impl Default for CanSettings {
    fn default() -> Self {
        CanSettings { channel: Chan::CH1, rate: 0, dominant_high: false, fd_rate: 0, sample: 65, fd_sample: 70 }
    }
}

/// The sample points that can be chosen, in percent.
pub const SAMPLE_POINTS: std::ops::RangeInclusive<u8> = 50..=90;

#[derive(Debug)]
pub struct Decoded {
    pub rate: f64,
    /// The rate of the data of the last frame that switched.
    pub data_rate: Option<f64>,
    pub events: Vec<Event>,
}

/// A CRC over a row of bits, `width` bits long, from `start`.
fn crc(bits: &[bool], width: u32, polynomial: u32, start: u32) -> u32 {
    let mask = (1 << width) - 1;
    bits.iter().fold(start, |crc, &bit| {
        let top = (crc >> (width - 1) & 1 == 1) != bit;
        let crc = crc << 1 & mask;
        if top { crc ^ polynomial & mask } else { crc }
    })
}

/// The CRC-15 of classic CAN.
fn crc15(bits: &[bool]) -> u32 {
    crc(bits, 15, 0x4599, 0)
}

/// The CRC of an FD frame with this many bytes of data, over the bits on the line up
/// to the data's end and the stuff count: its width and value.
fn crc_fd(bits: &[bool], bytes: usize) -> (u8, u32) {
    let (width, polynomial) = if bytes <= 16 { (17, 0x1_685b) } else { (21, 0x10_2899) };
    (width as u8, crc(bits, width, polynomial, 1 << (width - 1)))
}

/// The number of stuff bits as an FD frame sends it: modulo eight in Gray code, and a
/// bit that makes the four even.
fn stuff_count(stuffed: u32) -> u32 {
    let n = stuffed % 8;
    let gray = n ^ (n >> 1);
    gray << 1 | (gray.count_ones() & 1)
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
    /// Samples per bit now, and where in the bit it is read, 0 to 1.
    t: f64,
    point: f64,
    /// Where the bit read last began.
    began: f64,
    /// Every bit read, stuff bits too, and how many of those there were.
    line: Vec<bool>,
    stuffed: u32,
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
        let i = (self.at + self.point * self.t).round() as usize;
        let &bit = self.bits.get(i).ok_or(Stop::Cut)?;
        self.began = self.at;
        self.at = self.edge_near(self.at + self.t);
        self.line.push(bit);
        Ok(bit)
    }

    /// An edge near where a bit should begin says where it does.
    fn edge_near(&self, next: f64) -> f64 {
        let reach = (0.34 * self.t) as usize;
        let around = (next.round() as usize).saturating_sub(reach).max(1)
            ..(next.round() as usize + reach + 1).min(self.bits.len());
        let edge = around
            .filter(|&k| self.bits[k] != self.bits[k - 1])
            .map(|k| k as f64 - 0.5)
            .min_by(|a, b| (a - next).abs().total_cmp(&(b - next).abs()));
        edge.unwrap_or(next)
    }

    /// Change the rate at the sample point of the bit just read, which is recessive:
    /// the rest of it already runs at the new one. Where the next bit is dominant its
    /// edge says where it begins, wherever in the bit the sender changed; else the
    /// sample points set here have to say.
    fn switch(&mut self, t: f64, point: f64) {
        let next = self.began + self.point * self.t + (1.0 - point) * t;
        // The sender's sample point lies between half of the old bit and its end.
        let from = (self.began + 0.5 * self.t).round().max(1.0) as usize;
        let to = ((self.began + self.t + 0.6 * t).round() as usize + 1).min(self.bits.len());
        let edge = (from..to).find(|&k| self.bits[k - 1] && !self.bits[k]);
        (self.t, self.point) = (t, point);
        self.at = edge.map_or(next, |k| k as f64 - 0.5);
    }

    /// The next bit of the frame, with stuff bits taken out.
    fn bit(&mut self) -> Result<bool, Stop> {
        if self.run == 5 {
            let stuff = self.raw()?;
            if stuff == self.last {
                return Err(Stop::Stuff);
            }
            (self.last, self.run) = (stuff, 1);
            self.stuffed += 1;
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
fn frame(r: &mut Reader, fast: (f64, f64), t0: f64, dt: f64, out: &mut Vec<Event>) -> Result<bool, Stop> {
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
    }
    // Recessive in this place: an FD frame.
    if r.bit()? {
        let id = (id, extended);
        return fd_frame(r, id, start, fast, t0, dt, out);
    }
    if extended {
        r.bit()?; // r0
    }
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
        return Ok(false);
    }
    let from = at(r);
    let acked = !r.raw()?;
    // Nobody acknowledged: either no other node, or one that saw an error.
    push(from, at(r), "acknowledge", None, if acked { "yes" } else { "no" }, !acked);
    Ok(false)
}

/// The rest of an FD frame, from the bit after the one that names it. Returns whether
/// it switched to the faster rate.
fn fd_frame(
    r: &mut Reader,
    (id, extended): (u32, bool),
    start: f64,
    fast: (f64, f64),
    t0: f64,
    dt: f64,
    out: &mut Vec<Event>,
) -> Result<bool, Stop> {
    let at = |r: &Reader| t0 + r.at * dt;
    let mut push = |from: f64, to: f64, name, value, note: &str, error| {
        out.push(Event { t_start: from, t_end: to, name, value, note: note.into(), error });
    };
    r.bit()?; // reserved
    let nominal = (r.t, r.point);
    let switches = r.bit()?;
    if switches {
        r.switch(fast.0, fast.1);
    }
    let passive = r.bit()?;
    let mut note = String::from(if extended { "extended, FD" } else { "FD" });
    if switches {
        note.push_str(", fast data");
    }
    if passive {
        note.push_str(", sender error passive");
    }
    let id_end = at(r);
    push(start, id_end, "identifier", Some((id, if extended { 29 } else { 11 })), &note, false);
    let length = FD_LENGTHS[r.number(4)? as usize];
    push(id_end, at(r), "length", Some((length as u32, 7)), "", false);
    for _ in 0..length {
        let from = at(r);
        let byte = r.number(8)?;
        push(from, at(r), "data", Some((byte, 8)), "", false);
    }
    // The check field has stuff bits in fixed places, each unlike the bit before.
    let mut covered = r.line.clone();
    let stuffed = r.stuffed;
    let fixed = |r: &mut Reader| {
        let before = r.line.last() == Some(&true);
        if r.raw()? == before { Err(Stop::Stuff) } else { Ok(()) }
    };
    let from = at(r);
    fixed(r)?;
    let mut count = 0;
    for _ in 0..4 {
        count = count << 1 | r.raw()? as u32;
    }
    covered.extend((0..4).rev().map(|k| count >> k & 1 == 1));
    let good = count == stuff_count(stuffed);
    let note = if good { "ok" } else { "bad" };
    push(from, at(r), "stuff count", Some((count, 4)), note, !good);
    let (width, expected) = crc_fd(&covered, length);
    let from = at(r);
    let mut sum = 0;
    for k in 0..width {
        if k % 4 == 0 {
            fixed(r)?;
        }
        sum = sum << 1 | r.raw()? as u32;
    }
    let note = if sum == expected { "ok".to_string() } else { format!("bad, should be {expected:05X}") };
    push(from, at(r), "CRC", Some((sum, width)), &note, sum != expected);
    let delimiter = r.raw()?;
    if switches {
        r.switch(nominal.0, nominal.1);
    }
    if !delimiter {
        push(at(r) - r.t * dt, at(r), "form error", None, "CRC delimiter", true);
        return Ok(switches);
    }
    let from = at(r);
    let acked = !r.raw()?;
    push(from, at(r), "acknowledge", None, if acked { "yes" } else { "no" }, !acked);
    Ok(switches)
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

/// Every frame, read at these rates (bits per second).
fn frames(bits: &[bool], t0: f64, dt: f64, cfg: &CanSettings, rate: f64, fast: f64) -> Decoded {
    let point = |percent: u8| f64::from(percent.clamp(*SAMPLE_POINTS.start(), *SAMPLE_POINTS.end())) / 100.0;
    let t = 1.0 / (rate * dt);
    let quick = (1.0 / (fast * dt), point(cfg.fd_sample));
    let mut events = Vec::new();
    let mut data_rate = None;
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
        let mut r = Reader {
            bits,
            t,
            point: point(cfg.sample),
            began: 0.0,
            line: Vec::new(),
            stuffed: 0,
            at: i as f64 - 0.5,
            last: true,
            run: 0,
            taken: Vec::new(),
        };
        let result = frame(&mut r, quick, t0, dt, &mut events);
        let end = (r.at.max(i as f64) as usize).min(bits.len());
        if result == Ok(true) {
            data_rate = Some(fast);
        }
        if let Err(stop) = result {
            let (name, note) = match stop {
                Stop::Cut => ("cut short", "the record ends inside the frame"),
                Stop::Stuff => ("stuff error", "six equal bits"),
            };
            let from = t0 + (end as f64 - r.t).max(i as f64) * dt;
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
    Decoded { rate, data_rate, events }
}

/// How well a reading fits: frames with a good check sum, then few errors.
fn fit(d: &Decoded) -> (usize, std::cmp::Reverse<usize>) {
    let good = d.events.iter().filter(|e| e.name == "CRC" && !e.error).count();
    (good, std::cmp::Reverse(d.events.iter().filter(|e| e.error).count()))
}

pub fn decode(logic: &Logic, t0: f64, dt: f64, cfg: &CanSettings) -> Result<Decoded, &'static str> {
    // True where recessive.
    let bits: Vec<bool> = logic.levels.iter().map(|&l| l != cfg.dominant_high).collect();
    if bits.len() < 2 {
        return Err("no signal");
    }
    let found = match cfg.rate {
        0 => {
            let found = detect_baud(&bits, dt).ok_or("too few changes to find the bit rate")?;
            RATES.iter().map(|&r| r as f64).find(|r| (found / r - 1.0).abs() < 0.04).unwrap_or(found)
        }
        r => r as f64,
    };
    let fine = |rate: f64| 1.0 / (rate * dt) >= MIN_SAMPLES_PER_BIT;
    if !fine(found) && cfg.rate != 0 {
        return Err("too few samples per bit: choose a faster timebase");
    }
    let fast = if cfg.fd_rate == 0 { found } else { f64::from(cfg.fd_rate) };
    let mut best = fine(found).then(|| frames(&bits, t0, dt, cfg, found, fast));
    // The shortest pulse of a frame with fast data is a bit of the data, and no frame
    // reads well at that: try the usual pairs of rates.
    let poor = best.as_ref().is_none_or(|d| fit(d).0 == 0 || fit(d).1.0 > 0);
    if poor && (cfg.rate == 0 || cfg.fd_rate == 0) {
        let list = |set: u32, usual: &[u32]| -> Vec<f64> {
            match set {
                0 => usual.iter().map(|&r| f64::from(r)).collect(),
                r => vec![f64::from(r)],
            }
        };
        for rate in list(cfg.rate, &RATES) {
            for fast in list(cfg.fd_rate, &FD_RATES) {
                if fast < rate || !fine(rate) || !fine(fast) {
                    continue;
                }
                let d = frames(&bits, t0, dt, cfg, rate, fast);
                // Only a good check sum shows that rates are right.
                if fit(&d).0 > 0 && best.as_ref().is_none_or(|b| fit(&d) > fit(b)) {
                    best = Some(d);
                }
            }
        }
    }
    best.ok_or("too few samples per bit: choose a faster timebase")
}

/// An FD frame on the line as (level, seconds) stretches, a one being recessive, with
/// the pause after it: for tests and the bench. `rates` are the first and the data's.
pub fn fd_line(id: u32, extended: bool, switches: bool, data: &[u8], rates: (f64, f64)) -> Vec<(bool, f64)> {
    let push = |bits: &mut Vec<bool>, v: u32, n: u32| bits.extend((0..n).rev().map(|k| v >> k & 1 == 1));
    let code = FD_LENGTHS.iter().position(|&n| n >= data.len()).unwrap_or(15);
    let mut bits = vec![false];
    if extended {
        push(&mut bits, id >> 18, 11);
        bits.extend([true, true]);
        push(&mut bits, id & 0x3ffff, 18);
        bits.push(false);
    } else {
        push(&mut bits, id, 11);
        bits.extend([false, false]);
    }
    // FD, reserved, the switch of rates, and the sender's state.
    bits.extend([true, false]);
    let switch_at = bits.len();
    bits.extend([switches, false]);
    push(&mut bits, code as u32, 4);
    for k in 0..FD_LENGTHS[code] {
        push(&mut bits, data.get(k).copied().unwrap_or(0).into(), 8);
    }
    let mut line = Vec::new();
    let (mut last, mut run, mut stuffed, mut switch_on_line) = (true, 0, 0, 0);
    for (i, &b) in bits.iter().enumerate() {
        // Before a bit, not after the last one: the check field starts with its own.
        if run == 5 {
            line.push(!last);
            (last, run, stuffed) = (!last, 1, stuffed + 1);
        }
        if i == switch_at {
            switch_on_line = line.len();
        }
        line.push(b);
        run = if b == last { run + 1 } else { 1 };
        last = b;
    }
    let count = stuff_count(stuffed);
    let mut covered = line.clone();
    covered.extend((0..4).rev().map(|k| count >> k & 1 == 1));
    let (width, sum) = crc_fd(&covered, FD_LENGTHS[code]);
    let fixed = |line: &mut Vec<bool>| line.push(line.last() != Some(&true));
    fixed(&mut line);
    push(&mut line, count, 4);
    for k in 0..width {
        if k % 4 == 0 {
            fixed(&mut line);
        }
        line.push(sum >> (width - 1 - k) & 1 == 1);
    }
    let delimiter = line.len();
    // CRC delimiter, acknowledge, its delimiter, end of frame and a pause.
    line.extend([true, false, true]);
    line.extend([true; 10]);
    let (slow, quick) = (1.0 / rates.0, if switches { 1.0 / rates.1 } else { 1.0 / rates.0 });
    // Both rates are read three quarters into a bit.
    const POINT: f64 = 0.75;
    let time = |i: usize| {
        if i == switch_on_line {
            POINT * slow + (1.0 - POINT) * quick
        } else if i == delimiter {
            POINT * quick + (1.0 - POINT) * slow
        } else if i > switch_on_line && i < delimiter {
            quick
        } else {
            slow
        }
    };
    let mut out = vec![(true, 15.0 * slow)];
    out.extend(line.iter().enumerate().map(|(i, &b)| (b, time(i))));
    out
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
    fn a_pulse_read_a_sample_short_does_not_spoil_the_rate() {
        // An extended frame at 250 kbit/s, 10 samples a bit, as the scope captured it:
        // the lengths of the stretches, recessive first. Some single bits are 9.
        let runs = [
            2491, 9, 20, 30, 20, 10, 20, 11, 29, 10, 40, 30, 11, 29, 10, 51, 9, 20, 10, 51, 9, 41, 9, 40, 10, 51, 9,
            50, 31, 49, 10, 50, 11, 49, 10, 51, 9, 50, 11, 49, 10, 50, 11, 49, 10, 11, 9, 10, 11, 49, 30, 20, 30, 11,
            1179,
        ];
        let levels: Vec<bool> = runs.iter().enumerate().flat_map(|(i, &n)| vec![i % 2 == 0; n]).collect();
        let logic = Logic { levels, level: 1.65, hysteresis: 0.1 };
        let d = decode(&logic, 0.0, 400e-9, &CanSettings::default()).unwrap();
        assert_eq!(d.rate, 250_000.0);
    }

    #[test]
    fn frames_with_fast_data_are_read_and_the_rates_found() {
        use super::super::events::sampled;
        let read = |line: &[(bool, f64)], dt: f64, cfg: &CanSettings| decode(&sampled(line, dt), 0.0, dt, cfg).unwrap();
        let line = fd_line(0x123, false, true, &[0xde, 0xad, 0, 0, 0, 0xff], (500e3, 2e6));
        for cfg in [CanSettings { rate: 500_000, fd_rate: 2_000_000, ..Default::default() }, Default::default()] {
            let d = read(&line, 4e-8, &cfg);
            assert_eq!((d.rate, d.data_rate), (500e3, Some(2e6)));
            let text = as_text(&d.events, "identifier");
            assert!(
                text.starts_with("identifier 123 (FD, fast data) length 6 DE AD 00 00 00 FF stuff count"),
                "{text}"
            );
            assert!(text.ends_with("(ok) acknowledge (yes)"), "{text}");
            assert!(d.events.iter().all(|e| !e.error), "{text}");
        }
        // 64 bytes, a 29 bit identifier and the longer check sum; then without a switch.
        let data: Vec<u8> = (0..64).collect();
        for switches in [true, false] {
            let line = fd_line(0x18da_f110, true, switches, &data, (500e3, 2e6));
            let cfg = CanSettings { rate: 500_000, fd_rate: 2_000_000, ..Default::default() };
            let d = read(&line, 5e-8, &cfg);
            assert!(d.events.iter().all(|e| !e.error), "{:?}", d.events.iter().find(|e| e.error));
            assert_eq!(d.events.iter().filter(|e| e.name == "data").count(), 64);
            let sum = d.events.iter().find(|e| e.name == "CRC").unwrap();
            assert_eq!(sum.value.unwrap().1, 21);
        }
        // A changed bit of the data is caught.
        let mut bad = fd_line(0x123, false, false, &[0x55; 8], (500e3, 500e3));
        let i = bad.len() / 2;
        bad[i].0 = !bad[i].0;
        let d = read(&bad, 1e-7, &CanSettings { rate: 500_000, fd_rate: 500_000, ..Default::default() });
        assert!(d.events.iter().any(|e| e.error), "{:?}", d.events);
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
