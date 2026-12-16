//! Decoding captured channels: asynchronous serial (UART) here, and the other
//! protocols in their own files.

use crate::settings::{Chan, Pair};
use serde::{Deserialize, Serialize};

pub mod can;
pub mod events;
pub mod i2c;
pub mod infrared;
pub mod kline;
pub mod lin;
pub mod magstripe;
pub mod onewire;
pub mod pn532;
pub mod ps2;
pub mod quadrature;
pub mod smartcard;
pub mod spi;
pub mod split;
pub mod stack;
pub mod usb;
pub mod wiegand;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Protocol {
    #[default]
    Uart,
    I2c,
    Spi,
    Can,
    Lin,
    OneWire,
    KLine,
    Smartcard,
    Usb,
    Infrared,
    MagStripe,
    Quadrature,
    Ps2,
    Wiegand,
}

impl Protocol {
    pub const ALL: [Protocol; 14] = [
        Protocol::Uart,
        Protocol::I2c,
        Protocol::Spi,
        Protocol::Can,
        Protocol::Lin,
        Protocol::OneWire,
        Protocol::KLine,
        Protocol::Smartcard,
        Protocol::Usb,
        Protocol::Infrared,
        Protocol::MagStripe,
        Protocol::Quadrature,
        Protocol::Ps2,
        Protocol::Wiegand,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Protocol::Uart => "UART",
            Protocol::I2c => "I2C",
            Protocol::Spi => "SPI",
            Protocol::Can => "CAN",
            Protocol::Lin => "LIN",
            Protocol::OneWire => "1-Wire",
            Protocol::KLine => "K-line",
            Protocol::Smartcard => "Smartcard",
            Protocol::Usb => "USB",
            Protocol::Infrared => "Infrared",
            Protocol::MagStripe => "Magnetic stripe",
            Protocol::Quadrature => "Quadrature encoder",
            Protocol::Ps2 => "PS/2",
            Protocol::Wiegand => "Wiegand",
        }
    }
}

/// Common bit rates; automatic detection snaps to these.
pub const BAUD_RATES: [u32; 15] =
    [300, 600, 1200, 2400, 4800, 9600, 19_200, 31_250, 38_400, 57_600, 115_200, 230_400, 460_800, 921_600, 1_000_000];

/// Fewest samples per bit that decode reliably.
const MIN_SAMPLES_PER_BIT: f64 = 4.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Parity {
    None,
    Even,
    Odd,
}

/// The channels a UART or K-line decoder reads.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Wires {
    One(Chan),
    /// Two lines of the same format, on the decoder's pair of channels.
    Both,
    /// One line seen from both ends on the decoder's pair of channels: each gets what
    /// its end sends (`split`).
    Split,
}

impl Default for Wires {
    fn default() -> Self {
        Wires::One(Chan::CH1)
    }
}

impl Wires {
    /// The channels to decode, `pair` being those of the two lines or of the two ends
    /// of one.
    pub fn channels(self, pair: Pair) -> Vec<usize> {
        match self {
            Wires::One(c) => vec![c.index()],
            Wires::Both | Wires::Split => pair.indices().to_vec(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct UartSettings {
    pub channel: Wires,
    /// The channels of two lines, or of the two ends of one.
    pub pair: Pair,
    /// Bits per second; 0 finds the rate from the shortest pulse.
    pub baud: u32,
    pub data_bits: u8,
    pub parity: Parity,
    pub stop_bits: u8,
    pub msb_first: bool,
    /// The line idles low (RS-232 levels), not high (logic levels).
    pub inverted: bool,
    /// The messages the characters are read as.
    pub read_as: stack::ReadAs,
}

impl Default for UartSettings {
    fn default() -> Self {
        UartSettings {
            channel: Wires::default(),
            pair: Pair::default(),
            baud: 0,
            data_bits: 8,
            parity: Parity::None,
            stop_bits: 1,
            msb_first: false,
            inverted: false,
            read_as: stack::ReadAs::Bytes,
        }
    }
}

impl UartSettings {
    /// The bits of one character on the line: start, data, parity and stop.
    pub fn character_bits(&self) -> u8 {
        1 + self.data_bits + (self.parity != Parity::None) as u8 + self.stop_bits.clamp(1, 2)
    }

    /// Choose what the characters are read as. MIDI has a format of its own.
    pub fn read_as(&mut self, kind: stack::ReadAs) {
        self.read_as = kind;
        if kind == stack::ReadAs::Midi {
            (self.baud, self.data_bits, self.stop_bits) = (31_250, 8, 1);
            (self.parity, self.msb_first, self.inverted) = (Parity::None, false, false);
        }
    }

    /// The channels to decode.
    pub fn channels(&self) -> Vec<usize> {
        self.channel.channels(self.pair)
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
    /// The data bits, 5 to 9 of them.
    pub value: u16,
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

/// Logic levels with hysteresis. Automatic thresholds lie half way between the two
/// levels of the signal (`levels::find`), which need at least `min_swing` between them.
pub fn digitize(d: &[f32], th: &Threshold, min_swing: f64) -> Option<Logic> {
    let first = *d.first()? as f64;
    let (level, hysteresis) = if th.manual {
        (th.level, th.hysteresis)
    } else {
        let (lo, hi) = crate::levels::find(d, min_swing)?;
        if hi - lo < min_swing {
            return None;
        }
        ((hi + lo) / 2.0, (hi - lo) * 0.2)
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
pub(crate) fn detect_baud(levels: &[bool], dt: f64) -> Option<f64> {
    let changes: Vec<usize> = (1..levels.len()).filter(|&i| levels[i] != levels[i - 1]).collect();
    let pulses = || changes.windows(2).map(|w| w[1] - w[0]);
    let shortest = pulses().filter(|&n| n >= 2).min()?;
    // The shortest alone may be a sample short of a bit, and the error grows with the
    // bits of a pulse: start from the mean of all the pulses of one bit.
    let single = || pulses().filter(|&n| n >= shortest && n * 10 <= shortest * 14);
    let one = single().sum::<usize>() as f64 / single().count() as f64;
    // Average over every pulse that is a whole number of those bits.
    let (mut samples, mut bits) = (0.0, 0.0);
    for n in pulses() {
        let n = n as f64;
        let count = (n / one).round();
        // Start, nine data bits and parity can all be at one level.
        if (1.0..=12.0).contains(&count) && (n / one - count).abs() < 0.2 {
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
    let data_bits = cfg.data_bits.clamp(5, 9) as usize;
    let parity_bits = (cfg.parity != Parity::None) as usize;
    let stop_bits = cfg.stop_bits.clamp(1, 2) as usize;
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
        // Places of the stop bits, counted from the start bit.
        let first_stop = 1 + data_bits + parity_bits;
        let last_stop = first_stop + stop_bits - 1;
        let Some(stop_level) = at(last_stop) else { break };
        if at(0) != Some(false) {
            // A spike, not a start bit.
            high = 0;
            i += 1;
            continue;
        }
        let ones = (0..data_bits).filter(|&k| at(k + 1) == Some(true));
        let place = |k: usize| if cfg.msb_first { data_bits - 1 - k } else { k };
        let value = ones.clone().fold(0u16, |v, k| v | 1 << place(k));
        let mut error = None;
        if parity_bits == 1 {
            let total = ones.count() + (at(1 + data_bits) == Some(true)) as usize;
            if total.is_multiple_of(2) != (cfg.parity == Parity::Even) {
                error = Some(FrameError::Parity);
            }
        }
        if (first_stop..=last_stop).any(|n| at(n) != Some(true)) {
            error = Some(FrameError::Framing);
        }
        characters.push(Character {
            t_start: t0 + start * dt,
            t_end: t0 + (start + (last_stop + 1) as f64 * bit) * dt,
            value,
            error,
        });
        // Carry on from the middle of the last stop bit.
        let next = (start + (last_stop as f64 + 0.5) * bit) as usize;
        high = if stop_level { idle.max(1) } else { 0 };
        i = next.max(i + 1);
    }
    Ok(Decoded { baud, characters })
}

/// The characters as text, with unprintable ones as `\xNN`.
pub fn as_text(characters: &[Character]) -> String {
    characters.iter().map(|c| char_text(c.value as u32)).collect()
}

/// One value as text.
pub fn char_text(value: u32) -> String {
    match value {
        0x0d => "\\r".to_string(),
        0x0a => "\\n".to_string(),
        v @ 0x20..=0x7e => (v as u8 as char).to_string(),
        v => format!("\\x{v:02X}"),
    }
}

/// A value as a CSV cell: quoted, as the text can be a comma, a quote or a space.
fn quoted(value: u32) -> String {
    format!("\"{}\"", char_text(value).replace('"', "\"\""))
}

/// Column names of the list of results.
pub const LIST_HEADS: [&str; 5] = ["Time", "Channel", "Hex", "Text", "Error"];

/// The characters of one or more channels in the order they started.
pub fn in_order<'a>(channels: impl IntoIterator<Item = (usize, &'a [Character])>) -> Vec<(usize, Character)> {
    let mut all: Vec<(usize, Character)> =
        channels.into_iter().flat_map(|(c, list)| list.iter().map(move |&ch| (c, ch))).collect();
    all.sort_by(|a, b| a.1.t_start.total_cmp(&b.1.t_start).then(a.0.cmp(&b.0)));
    all
}

/// A value in hexadecimal, as wide as the data bits need.
pub fn hex(value: u32, bits: u8) -> String {
    let digits = (bits as usize).div_ceil(4).max(2);
    format!("{value:0digits$X}")
}

impl FrameError {
    pub fn label(self) -> &'static str {
        match self {
            FrameError::Framing => "framing",
            FrameError::Parity => "parity",
        }
    }
}

/// The results as a CSV file. Times are in seconds from the trigger point.
pub fn to_csv(rows: &[(usize, Character)], data_bits: u8) -> String {
    let mut out = String::from("start_s,end_s,channel,hex,decimal,text,error\n");
    for (c, ch) in rows {
        out.push_str(&format!(
            "{:.9},{:.9},CH{},{},{},{},{}\n",
            ch.t_start,
            ch.t_end,
            c + 1,
            hex(ch.value as u32, data_bits),
            ch.value,
            quoted(ch.value as u32),
            ch.error.map_or("", FrameError::label),
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f64 = 1e-6;

    /// A 3.3 V serial line sending `words` in a format, with some idle time around
    /// and between.
    fn line(words: &[u16], baud: f64, cfg: &UartSettings, gap_bits: usize) -> Vec<f32> {
        let mut bits = vec![true; 5];
        for &word in words {
            bits.push(false);
            let mut data: Vec<bool> = (0..cfg.data_bits).map(|k| word >> k & 1 == 1).collect();
            if cfg.msb_first {
                data.reverse();
            }
            bits.extend(&data);
            if cfg.parity != Parity::None {
                let odd_ones = data.iter().filter(|&&b| b).count() % 2 == 1;
                bits.push(odd_ones == (cfg.parity == Parity::Even));
            }
            bits.extend(std::iter::repeat_n(true, cfg.stop_bits as usize + gap_bits));
        }
        bits.extend([true; 5]);
        let per = 1.0 / (baud * DT);
        (0..(bits.len() as f64 * per) as usize)
            .map(|i| if bits[((i as f64 / per) as usize).min(bits.len() - 1)] { 3.3 } else { 0.0 })
            .collect()
    }

    fn signal(text: &[u8], baud: f64, data_bits: u8, parity: Parity, gap_bits: usize) -> Vec<f32> {
        let words: Vec<u16> = text.iter().map(|&b| b as u16).collect();
        line(&words, baud, &UartSettings { data_bits, parity, ..Default::default() }, gap_bits)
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
    fn every_word_length_stop_bits_and_bit_order() {
        for data_bits in 5..=9 {
            let top = (1u16 << data_bits) - 1;
            let words = [0, 1, top, 0b10110 & top, top - 1, 1 << (data_bits - 1)];
            for stop_bits in [1, 2] {
                for msb_first in [false, true] {
                    for parity in [Parity::None, Parity::Odd] {
                        let cfg =
                            UartSettings { baud: 9600, data_bits, stop_bits, msb_first, parity, ..Default::default() };
                        let r = decode(&line(&words, 9600.0, &cfg, 0), cfg);
                        let read: Vec<u16> = r.characters.iter().map(|c| c.value).collect();
                        assert_eq!(read, words, "{cfg:?}");
                        assert!(r.characters.iter().all(|c| c.error.is_none()), "{cfg:?}");
                        // Start, data, parity and stop bits.
                        let bits = 1 + data_bits + (parity != Parity::None) as u8 + stop_bits;
                        let long = r.characters[0].t_end - r.characters[0].t_start;
                        assert!((long - bits as f64 / 9600.0).abs() < 2.0 * DT, "{cfg:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_wrong_bit_order_mirrors_the_bits() {
        let cfg = UartSettings { baud: 9600, msb_first: true, ..Default::default() };
        let d = line(&[0x01, 0x35], 9600.0, &cfg, 1);
        let r = decode(&d, UartSettings { msb_first: false, ..cfg });
        assert_eq!(r.characters.iter().map(|c| c.value).collect::<Vec<_>>(), [0x80, 0xAC]);
    }

    #[test]
    fn a_missing_second_stop_bit_is_a_framing_error() {
        // Sent with one stop bit and no pause: the next start bit follows at once.
        let cfg = UartSettings { baud: 9600, ..Default::default() };
        let d = line(&[0x41, 0x42], 9600.0, &cfg, 0);
        let r = decode(&d, UartSettings { stop_bits: 2, ..cfg });
        assert_eq!(r.characters[0].error, Some(FrameError::Framing));
    }

    #[test]
    fn finds_the_bit_rate_with_nine_data_bits() {
        let cfg = UartSettings { data_bits: 9, parity: Parity::Even, ..Default::default() };
        let r = decode(&line(&[0x155, 0, 0x1FF, 0x0AA], 19_200.0, &cfg, 2), cfg);
        assert_eq!(r.baud, 19_200.0);
        assert_eq!(as_text(&r.characters), "\\x155\\x00\\x1FF\\xAA");
    }

    #[test]
    fn each_choice_names_its_channels() {
        let s = UartSettings { channel: Wires::One(Chan::CH2), ..Default::default() };
        assert_eq!(s.channels(), [1]);
        assert_eq!(Wires::One(Chan::of(3)).channels(s.pair), [3]);
        let pair = Pair::new(Chan::of(2), Chan::of(0));
        assert_eq!(UartSettings { channel: Wires::Split, pair, ..s }.channels(), [2, 0]);
        assert_eq!(UartSettings { channel: Wires::Both, ..s }.channels(), [0, 1]);
    }

    #[test]
    fn the_list_is_in_time_order_over_both_channels() {
        let ch = |t: f64, value: u16| Character { t_start: t, t_end: t + 1e-3, value, error: None };
        let a = [ch(-2e-3, b',' as u16), ch(2e-3, b'"' as u16)];
        let b = [Character { error: Some(FrameError::Parity), ..ch(0.0, 0x1F5) }];
        let rows = in_order([(0, &a[..]), (1, &b[..])]);
        assert_eq!(rows.iter().map(|r| (r.0, r.1.value)).collect::<Vec<_>>(), [(0, 44), (1, 0x1F5), (0, 34)]);
        assert_eq!(
            to_csv(&rows, 9),
            "start_s,end_s,channel,hex,decimal,text,error\n\
             -0.002000000,-0.001000000,CH1,02C,44,\",\",\n\
             0.000000000,0.001000000,CH2,1F5,501,\"\\x1F5\",parity\n\
             0.002000000,0.003000000,CH1,022,34,\"\"\"\",\n"
        );
        assert_eq!((hex(5, 5), hex(5, 9)), ("05".into(), "005".into()));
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
    fn a_spike_does_not_move_the_automatic_threshold() {
        let mut d = signal(b"ok", 9600.0, 8, Parity::None, 1);
        d[3] = 12.0;
        let cfg = UartSettings { baud: 9600, ..Default::default() };
        assert_eq!(as_text(&decode(&d, cfg).characters), "ok");
        let logic = digitize(&d, &Threshold::default(), 0.3).unwrap();
        assert!((logic.level - 1.65).abs() < 0.05, "{}", logic.level);
    }
}
