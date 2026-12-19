//! Digital patterns a generator puts out: serial words, an I2C transfer, SPI words,
//! pulses (and, on the test generator only, CAN, LIN and 1-Wire). The test generator
//! plays them from its own commands (`lines`); the sound output plays them as samples
//! (`wave`), good for trying a decoder, not for talking to a device.

use serde::{Deserialize, Serialize};

use super::Wave;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Protocol {
    #[default]
    Uart,
    I2c,
    Spi,
    Pulse,
    Can,
    Lin,
    OneWire,
}

impl Protocol {
    pub const ALL: [Protocol; 7] = [
        Protocol::Uart,
        Protocol::I2c,
        Protocol::Spi,
        Protocol::Pulse,
        Protocol::Can,
        Protocol::Lin,
        Protocol::OneWire,
    ];
    /// What the sound output can make of it.
    pub const SOUND: [Protocol; 4] = [Protocol::Uart, Protocol::I2c, Protocol::Spi, Protocol::Pulse];

    pub fn label(self) -> &'static str {
        match self {
            Protocol::Uart => "UART",
            Protocol::I2c => "I2C",
            Protocol::Spi => "SPI",
            Protocol::Pulse => "Pulses",
            Protocol::Can => "CAN",
            Protocol::Lin => "LIN",
            Protocol::OneWire => "1-Wire",
        }
    }

    /// The faults it can put in, after `Fault::None`.
    pub fn faults(self) -> &'static [Fault] {
        match self {
            Protocol::Uart => &[Fault::Parity, Fault::Stop],
            Protocol::I2c => &[Fault::Nack],
            Protocol::Can => &[Fault::Crc],
            Protocol::Lin => &[Fault::Checksum],
            _ => &[],
        }
    }

    /// Whether its data are bytes.
    pub fn has_data(self) -> bool {
        self != Protocol::Pulse
    }
}

/// A mistake put in on purpose, for a decoder to find.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Fault {
    #[default]
    None,
    Parity,
    Stop,
    /// No acknowledge for the address.
    Nack,
    Crc,
    Checksum,
}

impl Fault {
    pub fn label(self) -> &'static str {
        match self {
            Fault::None => "None",
            Fault::Parity => "Wrong parity",
            Fault::Stop => "Missing stop bit",
            Fault::Nack => "No acknowledge",
            Fault::Crc => "Wrong CRC",
            Fault::Checksum => "Wrong checksum",
        }
    }
}

/// What is put out, over and over.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Pattern {
    pub protocol: Protocol,
    /// Bytes sent (a CAN or LIN frame's data; an I2C transfer's).
    pub data: Vec<u8>,
    /// Bits a second: baud, or the bus's clock.
    pub rate: f64,
    /// A serial word, such as `8N1`.
    pub format: String,
    /// I2C's address (7 bits) and direction, CAN's and LIN's identifier.
    pub address: u32,
    pub read: bool,
    /// SPI's mode, 0 to 3.
    pub mode: u8,
    pub fault: Fault,
    /// Pulses: high time, rest between them, and how many.
    pub width: f64,
    pub gap: f64,
    pub count: u32,
    /// Seconds from one repetition to the next, at least.
    pub period: f64,
}

impl Default for Pattern {
    fn default() -> Self {
        Pattern {
            protocol: Protocol::Uart,
            data: b"Hi".to_vec(),
            rate: 9600.0,
            format: "8N1".into(),
            address: 0x48,
            read: false,
            mode: 0,
            fault: Fault::None,
            width: 100e-6,
            gap: 100e-6,
            count: 3,
            period: 20e-3,
        }
    }
}

/// Bytes from hex words such as `48 65 6c` (or `4865`, `0x48`).
pub fn parse_hex(text: &str) -> Result<Vec<u8>, String> {
    let digits: String = text
        .split_whitespace()
        .flat_map(|w| w.trim_start_matches("0x").trim_start_matches("0X").chars().collect::<Vec<_>>())
        .filter(|c| *c != ',')
        .collect();
    if !digits.len().is_multiple_of(2) {
        return Err("hex bytes come in pairs of digits".into());
    }
    (0..digits.len() / 2)
        .map(|i| {
            u8::from_str_radix(&digits[2 * i..2 * i + 2], 16)
                .map_err(|_| format!("\"{}\" is not hex", &digits[2 * i..2 * i + 2]))
        })
        .collect()
}

/// Bytes as hex words.
pub fn hex(data: &[u8]) -> String {
    data.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" ")
}

/// A serial word's parts: data bits, parity (N, E, O) and stop bits.
fn word(format: &str) -> Result<(u32, char, u32), String> {
    let f: Vec<char> = format.trim().to_uppercase().chars().collect();
    let bad = || format!("\"{format}\" is not a serial format such as 8N1");
    let [d, p, s] = f[..] else { return Err(bad()) };
    let bits = d.to_digit(10).filter(|b| (5..=9).contains(b)).ok_or_else(bad)?;
    let stops = s.to_digit(10).filter(|s| (1..=2).contains(s)).ok_or_else(bad)?;
    if !"NEO".contains(p) {
        return Err(bad());
    }
    Ok((bits, p, stops))
}

impl Pattern {
    /// The rate it is played at, as the generator's answers give it.
    pub fn hz(&self) -> f64 {
        if self.protocol == Protocol::Pulse { 1.0 / (self.width + self.gap).max(1e-9) } else { self.rate }
    }

    /// Whether the sound output can play it.
    pub fn for_sound(&self) -> bool {
        Protocol::SOUND.contains(&self.protocol)
    }

    /// Say what is wrong with it, if anything.
    pub fn check(&self) -> Result<(), String> {
        if self.protocol == Protocol::Uart {
            word(&self.format)?;
        }
        if self.protocol.has_data()
            && self.data.is_empty()
            && !matches!(self.protocol, Protocol::OneWire | Protocol::Lin)
        {
            return Err("give some bytes to send".into());
        }
        if !(self.rate > 0.0 && self.rate.is_finite()) || self.period.is_nan() || self.period <= 0.0 {
            return Err("the rate and the period must be above zero".into());
        }
        Ok(())
    }

    /// The commands of the test generator that play it: CH1 is the first line (the
    /// clock of I2C and SPI), CH2 the second.
    pub fn lines(&self) -> Result<Vec<String>, String> {
        self.check()?;
        let n = |v: f64| format!("{}", (v * 1e6).round() / 1e6);
        let bytes = hex(&self.data);
        let rate = format!("{}", self.rate.round());
        let mut lines = vec!["clear".to_string()];
        let fault = |f: Fault, name: &str| if self.fault == f { format!(" fault={name}") } else { String::new() };
        lines.push(match self.protocol {
            Protocol::Uart => {
                format!(
                    "uart 1 {rate} {} {bytes}{}{}",
                    self.format.trim().to_uppercase(),
                    fault(Fault::Parity, "parity"),
                    fault(Fault::Stop, "stop")
                )
            }
            Protocol::I2c => format!(
                "i2c {:x} {} {bytes} rate={rate}{}",
                self.address & 0x7f,
                if self.read { "r" } else { "w" },
                if self.fault == Fault::Nack { " nack=0" } else { "" }
            ),
            Protocol::Spi => format!("spi {bytes} rate={rate} mode={}", self.mode.min(3)),
            Protocol::Pulse => {
                format!("pulse 1 {}us {}us count={}", n(self.width * 1e6), n(self.gap * 1e6), self.count.max(1))
            }
            Protocol::Can => format!("can 1 {:x} {bytes} rate={rate}{}", self.address, fault(Fault::Crc, "crc")),
            Protocol::Lin => {
                format!("lin 1 {:x} {bytes} baud={rate}{}", self.address & 0x3f, fault(Fault::Checksum, "checksum"))
            }
            Protocol::OneWire => format!("onewire 1 {bytes}"),
        });
        lines.push(format!("run period={}us", n(self.period * 1e6)));
        Ok(lines)
    }

    /// What the pattern does on its two lines, a step at a time: `(first, second)`, true
    /// for high, and the seconds a step lasts. The rest of the period is idle.
    fn steps(&self) -> Result<(Vec<(bool, bool)>, f64), String> {
        self.check()?;
        let mut t: Vec<(bool, bool)> = Vec::new();
        match self.protocol {
            Protocol::Uart => {
                let (bits, parity, stops) = word(&self.format)?;
                let put = |level: bool, t: &mut Vec<(bool, bool)>| t.push((level, true));
                for &byte in &self.data {
                    let value = u32::from(byte) & ((1 << bits.min(8)) - 1);
                    put(false, &mut t);
                    let mut ones = 0;
                    for i in 0..bits {
                        let bit = i < 8 && (value >> i) & 1 == 1;
                        ones += u32::from(bit);
                        put(bit, &mut t);
                    }
                    if parity != 'N' {
                        let even = ones % 2 == 0;
                        let mut bit = if parity == 'E' { !even } else { even };
                        if self.fault == Fault::Parity {
                            bit = !bit;
                        }
                        put(bit, &mut t);
                    }
                    for _ in 0..stops {
                        put(self.fault != Fault::Stop, &mut t);
                    }
                    put(true, &mut t);
                }
                Ok((t, 1.0 / self.rate))
            }
            Protocol::I2c => {
                // Four steps a bit: (clock, data).
                let bit = |d: bool, t: &mut Vec<(bool, bool)>| t.extend([(false, d), (true, d), (true, d), (false, d)]);
                t.extend([(true, true), (true, false), (false, false)]);
                let mut all = vec![((self.address & 0x7f) as u8) << 1 | u8::from(self.read)];
                all.extend(&self.data);
                for (n, byte) in all.iter().enumerate() {
                    for i in (0..8).rev() {
                        bit((byte >> i) & 1 == 1, &mut t);
                    }
                    bit(n == 0 && self.fault == Fault::Nack, &mut t);
                }
                t.extend([(false, false), (true, false), (true, true)]);
                Ok((t, 0.25 / self.rate))
            }
            Protocol::Spi => {
                let (idle, late) = (self.mode & 2 != 0, self.mode & 1 != 0);
                t.push((idle, false));
                for byte in &self.data {
                    for i in (0..8).rev() {
                        let d = (byte >> i) & 1 == 1;
                        let (on, off) = (!idle, idle);
                        // Early: data first, the clock's leading edge samples it. Late:
                        // data changes at the leading edge, the trailing one samples.
                        if late {
                            t.extend([(on, d), (on, d), (off, d), (off, d)]);
                        } else {
                            t.extend([(off, d), (off, d), (on, d), (on, d)]);
                        }
                    }
                }
                t.push((idle, false));
                Ok((t, 0.25 / self.rate))
            }
            Protocol::Pulse => {
                let tick = self.width.min(self.gap).max(1e-7);
                let (high, low) = ((self.width / tick).round() as usize, (self.gap / tick).round() as usize);
                for _ in 0..self.count.max(1) {
                    t.extend(std::iter::repeat_n((true, true), high));
                    t.extend(std::iter::repeat_n((false, true), low));
                }
                Ok((t, tick))
            }
            _ => Err(format!("the sound output cannot play {}", self.protocol.label())),
        }
    }

    /// The pattern as samples at `rate` a second, one period long: the first line
    /// goes left, the second right, each -1 for low and 1 for high. The level
    /// at rest follows the line's own idle state.
    pub fn wave(&self, rate: f64) -> Result<Wave, String> {
        let (steps, tick) = self.steps()?;
        let rest = steps.last().copied().unwrap_or((true, true));
        let length = ((self.period * rate).round() as usize).max(2);
        let used = (steps.len() as f64 * tick * rate).ceil() as usize;
        if used > length {
            return Err(format!("the pattern takes {:.1} ms: make the period longer", used as f64 / rate * 1e3));
        }
        let level = |v: bool| if v { 1.0 } else { -1.0 };
        let (mut a, mut b) = (Vec::with_capacity(length), Vec::with_capacity(length));
        for i in 0..length {
            let at = (i as f64 / rate / tick) as usize;
            let (x, y) = steps.get(at).copied().unwrap_or(rest);
            a.push(level(x));
            b.push(level(y));
        }
        Ok(Wave { samples: a, second: Some(b), dt: 1.0 / rate })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_is_read_and_written() {
        assert_eq!(parse_hex("48 65 0x6c, 6c").unwrap(), [0x48, 0x65, 0x6c, 0x6c]);
        assert_eq!(parse_hex("4865").unwrap(), [0x48, 0x65]);
        assert!(parse_hex("4").is_err());
        assert!(parse_hex("zz").is_err());
        assert_eq!(hex(&[1, 0xab]), "01 ab");
    }

    #[test]
    fn the_test_generator_gets_its_commands() {
        let p = Pattern { fault: Fault::Parity, format: "8e1".into(), data: vec![0x41], ..Pattern::default() };
        assert_eq!(p.lines().unwrap(), ["clear", "uart 1 9600 8E1 41 fault=parity", "run period=20000us"]);
        let i2c = Pattern {
            protocol: Protocol::I2c,
            rate: 100e3,
            data: vec![1, 2],
            fault: Fault::Nack,
            ..Pattern::default()
        };
        assert_eq!(i2c.lines().unwrap()[1], "i2c 48 w 01 02 rate=100000 nack=0");
        let pulse = Pattern { protocol: Protocol::Pulse, ..Pattern::default() };
        assert_eq!(pulse.lines().unwrap()[1], "pulse 1 100us 100us count=3");
        assert!(Pattern { format: "9X1".into(), ..Pattern::default() }.lines().is_err());
        assert!(Pattern { data: vec![], ..Pattern::default() }.lines().is_err());
    }

    /// The first line's levels at the middle of each of its steps.
    fn levels(w: &Wave, per_step: usize, steps: usize) -> Vec<bool> {
        (0..steps).map(|i| w.samples[i * per_step + per_step / 2] > 0.0).collect()
    }

    #[test]
    fn a_serial_word_has_start_data_parity_and_stop() {
        let p = Pattern {
            format: "8E1".into(),
            data: vec![0b0000_0101],
            rate: 4800.0,
            period: 10e-3,
            ..Pattern::default()
        };
        let w = p.wave(48_000.0).unwrap();
        assert_eq!(w.samples.len(), 480);
        // Start, bits low to high, parity (two ones: even, so 0), stop, then rest.
        let got = levels(&w, 10, 12);
        assert_eq!(got, [false, true, false, true, false, false, false, false, false, false, true, true]);
        let odd = Pattern { fault: Fault::Parity, ..p.clone() }.wave(48_000.0).unwrap();
        assert!(levels(&odd, 10, 12)[9]);
        let short = Pattern { fault: Fault::Stop, ..p }.wave(48_000.0).unwrap();
        assert!(!levels(&short, 10, 12)[10]);
        assert_eq!(w.second.as_ref().unwrap().iter().filter(|v| **v < 0.0).count(), 0);
    }

    #[test]
    fn i2c_clocks_each_bit_and_acknowledges() {
        let p = Pattern {
            protocol: Protocol::I2c,
            rate: 1000.0,
            address: 0x50,
            data: vec![0xA5],
            period: 0.1,
            ..Pattern::default()
        };
        let (steps, tick) = p.steps().unwrap();
        assert_eq!(tick, 0.25e-3);
        // Start and stop, 2 bytes and 2 acknowledges of 4 steps a bit.
        assert_eq!(steps.len(), 3 + 18 * 4 + 3);
        // The clock rises once a bit; data first bit of the address (0xA0) is high.
        let rises = steps.windows(2).filter(|w| !w[0].0 && w[1].0).count();
        assert_eq!(rises, 18 + 1);
        assert_eq!(steps[3 + 1], (true, true));
        // The first acknowledge is low, and a fault makes it high.
        assert!(!steps[3 + 8 * 4 + 1].1);
        let nack = Pattern { fault: Fault::Nack, ..p }.steps().unwrap().0;
        assert!(nack[3 + 8 * 4 + 1].1);
    }

    #[test]
    fn spi_clock_rests_where_the_mode_says() {
        let p = Pattern { protocol: Protocol::Spi, rate: 1000.0, data: vec![0x80], period: 0.1, ..Pattern::default() };
        for mode in 0..4u8 {
            let (steps, _) = Pattern { mode, ..p.clone() }.steps().unwrap();
            assert_eq!(steps[0].0, mode & 2 != 0);
            assert_eq!(steps.last().unwrap().0, mode & 2 != 0);
            let edges = steps.windows(2).filter(|w| w[0].0 != w[1].0).count();
            assert_eq!(edges, 16);
        }
    }

    #[test]
    fn a_pattern_that_does_not_fit_its_period_is_refused() {
        let p = Pattern { period: 1e-3, ..Pattern::default() };
        assert!(p.wave(48_000.0).unwrap_err().contains("longer"));
        assert!(Pattern { protocol: Protocol::Can, ..Pattern::default() }.wave(48_000.0).is_err());
    }
}
