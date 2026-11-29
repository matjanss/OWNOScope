//! Serial decoding of a captured channel: asynchronous serial (UART).

use serde::{Deserialize, Serialize};

/// Common bit rates; automatic detection snaps to these.
pub const BAUD_RATES: [u32; 14] =
    [300, 600, 1200, 2400, 4800, 9600, 19_200, 38_400, 57_600, 115_200, 230_400, 460_800, 921_600, 1_000_000];

/// Fewest samples per bit that decode reliably.
const MIN_SAMPLES_PER_BIT: f64 = 4.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Parity {
    None,
    Even,
    Odd,
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct UartSettings {
    pub on: bool,
    pub channel: usize,
    /// Bits per second; 0 finds the rate from the shortest pulse.
    pub baud: u32,
    pub data_bits: u8,
    pub parity: Parity,
    /// The line idles low (RS-232 levels), not high (logic levels).
    pub inverted: bool,
}

impl Default for UartSettings {
    fn default() -> Self {
        UartSettings { on: false, channel: 0, baud: 0, data_bits: 8, parity: Parity::None, inverted: false }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FrameError {
    /// The stop bit was not at the idle level.
    Framing,
    Parity,
}

/// One received character; times are relative to the trigger point.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Character {
    pub t_start: f64,
    pub t_end: f64,
    pub value: u8,
    pub error: Option<FrameError>,
}

#[derive(Debug)]
pub struct Decoded {
    pub baud: f64,
    pub characters: Vec<Character>,
}

/// How a channel is turned into logic levels.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Threshold {
    /// Use `level` and `hysteresis`; otherwise both follow the signal.
    pub manual: bool,
    /// In the unit of the channel.
    pub level: f64,
    /// Full width of the band around the level in which nothing changes.
    pub hysteresis: f64,
}

impl Default for Threshold {
    fn default() -> Self {
        Threshold { manual: false, level: 1.5, hysteresis: 0.5 }
    }
}

/// A channel as logic levels (true = high), and the threshold that made them.
#[derive(Debug)]
pub struct Logic {
    pub levels: Vec<bool>,
    pub level: f64,
    pub hysteresis: f64,
}

/// Logic levels with hysteresis. Automatic thresholds lie around the middle of the
/// swing and need at least `min_swing` of signal.
pub fn digitize(d: &[f32], th: &Threshold, min_swing: f64) -> Option<Logic> {
    let first = *d.first()? as f64;
    let (level, hysteresis) = if th.manual {
        (th.level, th.hysteresis)
    } else {
        let (lo, hi) = d.iter().fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
        let swing = (hi - lo) as f64;
        if swing < min_swing {
            return None;
        }
        ((hi as f64 + lo as f64) / 2.0, swing * 0.2)
    };
    let (lower, upper) = (level - hysteresis / 2.0, level + hysteresis / 2.0);
    let mut high = first > level;
    let levels = d
        .iter()
        .map(|&v| {
            if v as f64 > upper {
                high = true;
            } else if (v as f64) < lower {
                high = false;
            }
            high
        })
        .collect();
    Some(Logic { levels, level, hysteresis })
}

/// Bit rate from the shortest pulse between two changes.
fn detect_baud(levels: &[bool], dt: f64) -> Option<f64> {
    let changes: Vec<usize> = (1..levels.len()).filter(|&i| levels[i] != levels[i - 1]).collect();
    let shortest = changes.windows(2).map(|w| w[1] - w[0]).filter(|&n| n >= 2).min()?;
    // Average over every pulse that is a whole number of those bits.
    let (mut samples, mut bits) = (0.0, 0.0);
    for w in changes.windows(2) {
        let n = (w[1] - w[0]) as f64;
        let count = (n / shortest as f64).round();
        if (1.0..=10.0).contains(&count) && (n / shortest as f64 - count).abs() < 0.2 {
            samples += n;
            bits += count;
        }
    }
    let raw = bits / (samples * dt);
    let standard = BAUD_RATES.iter().map(|&b| b as f64).find(|b| (raw / b - 1.0).abs() < 0.04);
    Some(standard.unwrap_or(raw))
}

pub fn decode_uart(logic: &Logic, t0: f64, dt: f64, cfg: &UartSettings) -> Result<Decoded, &'static str> {
    let mut levels = logic.levels.clone();
    if levels.len() < 2 {
        return Err("no signal");
    }
    if cfg.inverted {
        levels.iter_mut().for_each(|l| *l = !*l);
    }
    let baud = match cfg.baud {
        0 => detect_baud(&levels, dt).ok_or("too few changes to find the bit rate")?,
        b => b as f64,
    };
    let bit = 1.0 / (baud * dt);
    if bit < MIN_SAMPLES_PER_BIT {
        return Err("too few samples per bit: choose a faster timebase");
    }
    let data_bits = cfg.data_bits.clamp(5, 8) as usize;
    let parity_bits = (cfg.parity != Parity::None) as usize;
    let mut characters = Vec::new();
    // A start bit counts only after the line has been idle for a while.
    let idle = (bit * 0.8) as usize;
    let mut high = 0;
    let mut i = 0;
    while i < levels.len() {
        if levels[i] {
            high += 1;
            i += 1;
            continue;
        }
        if high < idle.max(1) {
            high = 0;
            i += 1;
            continue;
        }
        let start = i as f64 - 0.5;
        let at = |n: usize| levels.get((start + (n as f64 + 0.5) * bit).round() as usize).copied();
        let stop = 1 + data_bits + parity_bits;
        let Some(stop_level) = at(stop) else { break };
        if at(0) != Some(false) {
            // A spike, not a start bit.
            high = 0;
            i += 1;
            continue;
        }
        let ones = (0..data_bits).filter(|&k| at(k + 1) == Some(true));
        let value = ones.clone().fold(0u8, |v, k| v | 1 << k);
        let mut error = None;
        if parity_bits == 1 {
            let total = ones.count() + (at(1 + data_bits) == Some(true)) as usize;
            if total.is_multiple_of(2) != (cfg.parity == Parity::Even) {
                error = Some(FrameError::Parity);
            }
        }
        if !stop_level {
            error = Some(FrameError::Framing);
        }
        characters.push(Character {
            t_start: t0 + start * dt,
            t_end: t0 + (start + (stop + 1) as f64 * bit) * dt,
            value,
            error,
        });
        // Carry on from the middle of the stop bit.
        let next = (start + (stop as f64 + 0.5) * bit) as usize;
        high = if stop_level { idle.max(1) } else { 0 };
        i = next.max(i + 1);
    }
    Ok(Decoded { baud, characters })
}

/// The characters as text, with unprintable ones as `\xNN`.
pub fn as_text(characters: &[Character]) -> String {
    characters
        .iter()
        .map(|c| match c.value {
            b'\r' => "\\r".to_string(),
            b'\n' => "\\n".to_string(),
            0x20..=0x7e => (c.value as char).to_string(),
            v => format!("\\x{v:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f64 = 1e-6;

    /// A 3.3 V serial line sending `text`, with some idle time around and between.
    fn signal(text: &[u8], baud: f64, data_bits: u8, parity: Parity, gap_bits: usize) -> Vec<f32> {
        let mut bits = vec![true; 5];
        for &byte in text {
            bits.push(false);
            let data: Vec<bool> = (0..data_bits).map(|k| byte >> k & 1 == 1).collect();
            bits.extend(&data);
            if parity != Parity::None {
                let odd_ones = data.iter().filter(|&&b| b).count() % 2 == 1;
                bits.push(odd_ones == (parity == Parity::Even));
            }
            bits.push(true);
            bits.extend(std::iter::repeat_n(true, gap_bits));
        }
        bits.extend([true; 5]);
        let per = 1.0 / (baud * DT);
        (0..(bits.len() as f64 * per) as usize)
            .map(|i| if bits[((i as f64 / per) as usize).min(bits.len() - 1)] { 3.3 } else { 0.0 })
            .collect()
    }

    fn try_decode(d: &[f32], cfg: UartSettings) -> Result<Decoded, &'static str> {
        let logic = digitize(d, &Threshold::default(), 0.3).ok_or("no signal")?;
        decode_uart(&logic, 0.0, DT, &cfg)
    }

    fn decode(d: &[f32], cfg: UartSettings) -> Decoded {
        try_decode(d, cfg).unwrap()
    }

    #[test]
    fn reads_text_at_a_given_rate() {
        for gap in [0, 3] {
            let d = signal(b"Hello, OWON!\r\n", 9600.0, 8, Parity::None, gap);
            let r = decode(&d, UartSettings { baud: 9600, ..Default::default() });
            assert_eq!(as_text(&r.characters), "Hello, OWON!\\r\\n", "gap {gap}");
            assert!(r.characters.iter().all(|c| c.error.is_none()));
        }
    }

    #[test]
    fn finds_the_bit_rate() {
        for baud in [1200.0, 19_200.0, 115_200.0] {
            let d = signal(b"UUdata", baud, 8, Parity::None, 1);
            let r = decode(&d, UartSettings::default());
            assert_eq!(r.baud, baud);
            assert_eq!(as_text(&r.characters), "UUdata");
        }
    }

    #[test]
    fn parity_and_seven_bits() {
        let cfg = UartSettings { baud: 9600, data_bits: 7, parity: Parity::Even, ..Default::default() };
        let d = signal(b"abc", 9600.0, 7, Parity::Even, 2);
        assert!(decode(&d, cfg).characters.iter().all(|c| c.error.is_none()));
        let wrong = decode(&d, UartSettings { parity: Parity::Odd, ..cfg });
        assert!(wrong.characters.iter().all(|c| c.error == Some(FrameError::Parity)));
    }

    #[test]
    fn inverted_line() {
        let d: Vec<f32> = signal(b"x", 9600.0, 8, Parity::None, 0).iter().map(|v| 3.3 - v).collect();
        let cfg = UartSettings { baud: 9600, inverted: true, ..Default::default() };
        assert_eq!(as_text(&decode(&d, cfg).characters), "x");
    }

    #[test]
    fn framing_error() {
        // The line stays low through the stop bit.
        let mut d = vec![3.3f32; 500];
        d.extend(vec![0.0; 1200]);
        d.extend(vec![3.3; 500]);
        let r = decode(&d, UartSettings { baud: 9600, ..Default::default() });
        assert_eq!(r.characters[0].error, Some(FrameError::Framing));
    }

    #[test]
    fn says_why_it_cannot_decode() {
        let cfg = UartSettings { baud: 1_000_000, ..Default::default() };
        let d = signal(b"a", 9600.0, 8, Parity::None, 0);
        assert!(try_decode(&d, cfg).unwrap_err().contains("faster timebase"));
        assert_eq!(try_decode(&[0.0; 100], cfg).unwrap_err(), "no signal");
    }

    #[test]
    fn automatic_thresholds_sit_in_the_middle_of_the_swing() {
        let logic = digitize(&[1.0, 5.0, 3.1, 2.9, 1.0], &Threshold::default(), 0.3).unwrap();
        assert_eq!(logic.level, 3.0);
        assert!((logic.hysteresis - 0.8).abs() < 1e-9);
        // 3.1 and 2.9 are inside the band: the level stays high.
        assert_eq!(logic.levels, [false, true, true, true, false]);
        assert!(digitize(&[1.0, 1.1], &Threshold::default(), 0.3).is_none());
    }

    #[test]
    fn thresholds_set_by_hand() {
        let d = [0.0, 1.0, 1.3, 1.0, 0.8, 0.6, 1.1];
        let th = Threshold { manual: true, level: 1.0, hysteresis: 0.5 };
        let logic = digitize(&d, &th, 0.3).unwrap();
        assert_eq!((logic.level, logic.hysteresis), (1.0, 0.5));
        // Rises only above 1.25, falls only below 0.75.
        assert_eq!(logic.levels, [false, false, true, true, true, false, false]);
        let none = Threshold { hysteresis: 0.0, ..th };
        assert_eq!(digitize(&d, &none, 0.3).unwrap().levels, [false, false, true, true, false, false, true]);
        // A small swing, which automatic thresholds ignore, counts when set by hand.
        assert!(digitize(&[0.95, 1.05], &Threshold { hysteresis: 0.02, ..th }, 0.3).is_some());
    }

    #[test]
    fn a_hand_set_threshold_reads_a_line_with_a_high_spike() {
        // One tall spike moves the automatic threshold above the whole signal.
        let mut d = signal(b"ok", 9600.0, 8, Parity::None, 1);
        d[3] = 12.0;
        let cfg = UartSettings { baud: 9600, ..Default::default() };
        assert_ne!(try_decode(&d, cfg).map(|r| as_text(&r.characters)), Ok("ok".into()));
        let th = Threshold { manual: true, level: 1.6, hysteresis: 0.6 };
        let logic = digitize(&d, &th, 0.3).unwrap();
        assert_eq!(as_text(&decode_uart(&logic, 0.0, DT, &cfg).unwrap().characters), "ok");
    }
}
