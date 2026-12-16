//! SPI without a chip select: a clock on one channel, one data line on the other.
//! Words are told apart by the pauses in the clock, and by counting bits.

use serde::{Deserialize, Serialize};

use crate::settings::{Chan, Pair};

use super::{Logic, MIN_SAMPLES_PER_BIT, hex, quoted};

/// A pause is this many times the usual clock period, when found automatically.
const PAUSE: f64 = 1.5;
pub const BITS: std::ops::RangeInclusive<u8> = 4..=32;

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct SpiSettings {
    /// The clock, then the data.
    pub lines: Pair,
    /// The data is read on falling clock edges, not rising ones.
    pub falling: bool,
    pub msb_first: bool,
    /// Bits in a word.
    pub bits: u8,
    /// A word ends where the clock rests longer than this, in seconds from one
    /// reading edge to the next; 0 finds it from the clock period.
    pub pause: f64,
}

impl Default for SpiSettings {
    fn default() -> Self {
        SpiSettings { lines: Pair::default(), falling: false, msb_first: true, bits: 8, pause: 0.0 }
    }
}

impl SpiSettings {
    pub fn clock(&self) -> Chan {
        self.lines.a()
    }

    pub fn data(&self) -> Chan {
        self.lines.b()
    }
}

/// One word; times are relative to the trigger point.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Word {
    pub t_start: f64,
    pub t_end: f64,
    pub value: u32,
    /// Clock pulses it was made of: fewer than a word's length means it is short.
    pub bits: u8,
    pub short: bool,
}

#[derive(Debug)]
pub struct Decoded {
    /// Clock frequency within the words, in hertz.
    pub rate: f64,
    pub words: Vec<Word>,
}

pub fn decode(clock: &Logic, data: &Logic, t0: f64, dt: f64, cfg: &SpiSettings) -> Result<Decoded, &'static str> {
    let n = clock.levels.len().min(data.levels.len());
    if n < 2 {
        return Err("no signal");
    }
    let (clock, data) = (&clock.levels[..n], &data.levels[..n]);
    let edges: Vec<usize> = (1..n).filter(|&i| clock[i] != clock[i - 1] && clock[i] != cfg.falling).collect();
    let mut periods: Vec<usize> = edges.windows(2).map(|w| w[1] - w[0]).collect();
    if periods.is_empty() {
        return Err("too few clock pulses");
    }
    periods.sort_unstable();
    // The middle one: pauses are the exception.
    let period = periods[periods.len() / 2] as f64;
    if period < MIN_SAMPLES_PER_BIT {
        return Err("too few samples per clock pulse: choose a faster timebase");
    }
    let pause = if cfg.pause > 0.0 { cfg.pause / dt } else { period * PAUSE };
    let bits = cfg.bits.clamp(*BITS.start(), *BITS.end()) as usize;
    let mut words = Vec::new();
    let groups = edges.chunk_by(|&a, &b| ((b - a) as f64) <= pause);
    for group in groups {
        // Whether the record may have cut off the beginning or the end of this run.
        let cut_before = (group[0] as f64) < pause;
        let cut_after = ((n - group[group.len() - 1]) as f64) < pause;
        let rest = group.len() % bits;
        // Where words begin is counted from the end that is known to be whole.
        let group = match (cut_before, cut_after) {
            (true, false) => &group[rest..],
            (_, true) => &group[..group.len() - rest],
            (false, false) => group,
        };
        for part in group.chunks(bits) {
            let place = |k: usize| if cfg.msb_first { part.len() - 1 - k } else { k };
            let value = part.iter().enumerate().fold(0u32, |v, (k, &i)| v | (data[i] as u32) << place(k));
            let half = period / 2.0;
            words.push(Word {
                t_start: t0 + (part[0] as f64 - half) * dt,
                t_end: t0 + (part[part.len() - 1] as f64 + half) * dt,
                value,
                bits: part.len() as u8,
                short: part.len() < bits,
            });
        }
    }
    Ok(Decoded { rate: 1.0 / (period * dt), words })
}

/// The words in hexadecimal, separated by spaces; short ones are marked with `?`.
pub fn as_text(words: &[Word], bits: u8) -> String {
    let text: Vec<String> = words.iter().map(|w| hex(w.value, bits) + if w.short { "?" } else { "" }).collect();
    text.join(" ")
}

/// The words as a CSV file. Times are in seconds from the trigger point.
pub fn to_csv(words: &[Word], cfg: &SpiSettings) -> String {
    let mut out = String::from("start_s,end_s,channel,bits,hex,decimal,text,error\n");
    for w in words {
        out.push_str(&format!(
            "{:.9},{:.9},CH{},{},{},{},{},{}\n",
            w.t_start,
            w.t_end,
            cfg.data().index() + 1,
            w.bits,
            hex(w.value, cfg.bits),
            w.value,
            quoted(w.value),
            if w.short { "short" } else { "" },
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f64 = 1e-6;
    /// Samples in half a clock period.
    const H: usize = 4;

    #[derive(Default)]
    struct Lines {
        clock: Vec<bool>,
        data: Vec<bool>,
    }

    impl Lines {
        fn hold(&mut self, clock: bool, data: bool, halves: usize) {
            self.clock.extend(std::iter::repeat_n(clock, halves * H));
            self.data.extend(std::iter::repeat_n(data, halves * H));
        }

        /// Send words in an SPI mode, with `rest` half periods before each.
        fn send(mode: u8, words: &[u32], bits: u8, msb_first: bool, rest: usize) -> Lines {
            let (idle, late) = (mode & 2 != 0, mode & 1 != 0);
            let mut l = Lines::default();
            let mut last = false;
            for &w in words {
                l.hold(idle, last, rest);
                for k in 0..bits {
                    let bit = w >> if msb_first { bits - 1 - k } else { k } & 1 == 1;
                    if late {
                        l.hold(!idle, bit, 1);
                        l.hold(idle, bit, 1);
                    } else {
                        l.hold(idle, bit, 1);
                        l.hold(!idle, bit, 1);
                    }
                    last = bit;
                }
                if !late {
                    l.hold(idle, last, 1);
                }
            }
            l.hold(idle, last, 8);
            l
        }

        fn decode(&self, cfg: &SpiSettings) -> Result<Decoded, &'static str> {
            let logic = |l: &[bool]| Logic { levels: l.to_vec(), level: 0.0, hysteresis: 0.0 };
            decode(&logic(&self.clock), &logic(&self.data), 0.0, DT, cfg)
        }
    }

    fn values(d: &Decoded) -> Vec<u32> {
        assert!(d.words.iter().all(|w| !w.short), "{:?}", d.words);
        d.words.iter().map(|w| w.value).collect()
    }

    /// The reading edge of a mode.
    fn falling(mode: u8) -> bool {
        matches!(mode, 1 | 2)
    }

    #[test]
    fn every_mode_word_length_and_bit_order() {
        for mode in 0..4 {
            for bits in [4, 7, 8, 12, 16, 32] {
                let top = u32::MAX >> (32 - bits);
                let words = [1, top, 0x5A5A_5A5A & top, 0, top - 1];
                for msb_first in [true, false] {
                    // With pauses between the words, and close together.
                    for rest in [6, 0] {
                        let cfg = SpiSettings { falling: falling(mode), msb_first, bits, ..Default::default() };
                        let lines = Lines::send(mode, &words, bits, msb_first, rest);
                        let d = lines.decode(&cfg).unwrap();
                        assert_eq!(values(&d), words, "mode {mode} bits {bits} msb {msb_first} rest {rest}");
                        assert!((d.rate - 1.0 / (2.0 * H as f64 * DT)).abs() < 1.0, "{}", d.rate);
                    }
                }
            }
        }
    }

    #[test]
    fn a_run_cut_by_the_start_of_the_record_keeps_the_later_words_in_step() {
        let cfg = SpiSettings::default();
        // Three words back to back, then a pause and one more.
        let mut lines = Lines::send(0, &[0x11, 0x22, 0x33], 8, true, 0);
        let tail = Lines::send(0, &[0x44], 8, true, 6);
        lines.clock.extend(&tail.clock);
        lines.data.extend(&tail.data);
        // Begin in the middle of the first word.
        let cut = Lines { clock: lines.clock[7 * H..].to_vec(), data: lines.data[7 * H..].to_vec() };
        assert_eq!(values(&cut.decode(&cfg).unwrap()), [0x22, 0x33, 0x44]);
        // And end in the middle of the last.
        let n = lines.clock.len() - 14 * H;
        let cut = Lines { clock: lines.clock[..n].to_vec(), data: lines.data[..n].to_vec() };
        assert_eq!(values(&cut.decode(&cfg).unwrap()), [0x11, 0x22, 0x33]);
    }

    #[test]
    fn a_word_with_too_few_pulses_is_marked() {
        // 8 bits sent, read as 12: every word is short.
        let lines = Lines::send(0, &[0xA5, 0x3C], 8, true, 6);
        let d = lines.decode(&SpiSettings { bits: 12, ..Default::default() }).unwrap();
        assert_eq!(as_text(&d.words, 12), "0A5? 03C?");
        assert!(d.words.iter().all(|w| w.bits == 8));
        let csv = to_csv(&d.words, &SpiSettings { bits: 12, ..Default::default() });
        assert!(csv.lines().nth(1).unwrap().ends_with(",CH2,8,0A5,165,\"\\xA5\",short"), "{csv}");
    }

    #[test]
    fn a_pause_set_by_hand() {
        // Two bytes with half a period more rest between them than within.
        let mut lines = Lines::default();
        lines.hold(false, false, 8);
        let words = Lines::send(0, &[0xAB, 0xCD], 8, true, 0);
        lines.clock.extend(&words.clock);
        lines.data.extend(&words.data);
        let cfg = SpiSettings { bits: 16, ..Default::default() };
        // Too little to be a pause by itself.
        assert_eq!(values(&lines.decode(&cfg).unwrap()), [0xABCD]);
        let split = lines.decode(&SpiSettings { pause: 2.4 * H as f64 * DT, ..cfg }).unwrap();
        assert_eq!(as_text(&split.words, 16), "00AB? 00CD?");
    }

    #[test]
    fn says_why_it_cannot_decode() {
        let cfg = SpiSettings::default();
        let flat = Lines { clock: vec![false; 100], data: vec![false; 100] };
        assert_eq!(flat.decode(&cfg).unwrap_err(), "too few clock pulses");
        let fast = Lines { clock: (0..100).map(|i| i % 2 == 0).collect(), data: vec![false; 100] };
        assert!(fast.decode(&cfg).unwrap_err().contains("faster timebase"));
    }
}
