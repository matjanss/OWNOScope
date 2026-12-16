//! I2C: SCL on one channel, SDA on the other.

use serde::{Deserialize, Serialize};

use crate::settings::{Chan, Pair};

use super::{Logic, MIN_SAMPLES_PER_BIT, quoted};

#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct I2cSettings {
    /// SCL, then SDA.
    pub lines: Pair,
}

impl I2cSettings {
    pub fn scl(&self) -> Chan {
        self.lines.a()
    }

    pub fn sda(&self) -> Chan {
        self.lines.b()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Start,
    /// A start without a stop before it.
    Restart,
    /// The first byte after a start: seven address bits and read or write.
    Address {
        read: bool,
        ack: bool,
    },
    Data {
        ack: bool,
    },
    /// A byte cut short by a start or stop.
    Broken,
    Stop,
}

/// One event on the bus; times are relative to the trigger point.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Item {
    pub t_start: f64,
    pub t_end: f64,
    pub kind: Kind,
    /// The address (7 bits) or data byte; for `Broken`, the bits that arrived.
    pub value: u8,
}

impl Item {
    pub fn name(&self) -> &'static str {
        match self.kind {
            Kind::Start => "start",
            Kind::Restart => "restart",
            Kind::Address { read: false, .. } => "write to",
            Kind::Address { read: true, .. } => "read from",
            Kind::Data { .. } => "data",
            Kind::Broken => "broken",
            Kind::Stop => "stop",
        }
    }

    /// Whether the byte was acknowledged; `None` for what is not a whole byte.
    pub fn ack(&self) -> Option<bool> {
        match self.kind {
            Kind::Address { ack, .. } | Kind::Data { ack } => Some(ack),
            _ => None,
        }
    }

    pub fn has_value(&self) -> bool {
        !matches!(self.kind, Kind::Start | Kind::Restart | Kind::Stop)
    }
}

/// Decode two channels of the same capture. Events before the first start are left
/// out: their bytes cannot be told apart.
pub fn decode(scl: &Logic, sda: &Logic, t0: f64, dt: f64) -> Result<Vec<Item>, &'static str> {
    let n = scl.levels.len().min(sda.levels.len());
    if n < 2 {
        return Err("no signal");
    }
    let (scl, sda) = (&scl.levels[..n], &sda.levels[..n]);
    let rising = (1..n).filter(|&i| scl[i] && !scl[i - 1]);
    let rising: Vec<usize> = rising.collect();
    if rising.windows(2).any(|w| ((w[1] - w[0]) as f64) < MIN_SAMPLES_PER_BIT) {
        return Err("too few samples per clock pulse: choose a faster timebase");
    }
    let at = |i: usize| t0 + (i as f64 - 0.5) * dt;
    let mut items = Vec::new();
    // Inside a transfer, between start and stop.
    let mut open = false;
    let mut address_next = false;
    // Bits of the byte being read, where it began, and the bit of the clock pulse
    // that is high now: it counts only if no start or stop comes before it ends.
    let (mut bits, mut count, mut began) = (0u16, 0u8, 0usize);
    let mut pending: Option<(usize, bool)> = None;
    for i in 1..n {
        if scl[i] && scl[i - 1] && sda[i] != sda[i - 1] {
            // Data changing while the clock is high: a start or a stop.
            pending = None;
            if open && count > 0 {
                items.push(Item { t_start: at(began), t_end: at(i), kind: Kind::Broken, value: bits as u8 });
            }
            (bits, count) = (0, 0);
            let kind = match (sda[i], open) {
                (false, false) => Kind::Start,
                (false, true) => Kind::Restart,
                (true, true) => Kind::Stop,
                // A stop of a transfer that began before the record.
                (true, false) => continue,
            };
            open = !sda[i];
            address_next = open;
            items.push(Item { t_start: at(i), t_end: at(i), kind, value: 0 });
        } else if scl[i] && !scl[i - 1] {
            pending = open.then_some((i, sda[i]));
        } else if !scl[i]
            && scl[i - 1]
            && let Some((rise, bit)) = pending.take()
        {
            if count == 0 {
                began = rise;
            }
            if count < 8 {
                bits = bits << 1 | bit as u16;
                count += 1;
                continue;
            }
            // The ninth pulse: low acknowledges.
            let ack = !bit;
            let (kind, value) = if address_next {
                (Kind::Address { read: bits & 1 == 1, ack }, (bits >> 1) as u8)
            } else {
                (Kind::Data { ack }, bits as u8)
            };
            items.push(Item { t_start: at(began), t_end: at(i), kind, value });
            address_next = false;
            (bits, count) = (0, 0);
        }
    }
    Ok(items)
}

/// The traffic in one line: `S 50W+ 00+ A5- P`, with + acknowledged and - not.
pub fn as_text(items: &[Item]) -> String {
    let words: Vec<String> = items
        .iter()
        .map(|i| {
            let mark = if i.ack() == Some(true) { "+" } else { "-" };
            match i.kind {
                Kind::Start => "S".into(),
                Kind::Restart => "Sr".into(),
                Kind::Stop => "P".into(),
                Kind::Broken => "?".into(),
                Kind::Address { read, .. } => format!("{:02X}{}{mark}", i.value, if read { "R" } else { "W" }),
                Kind::Data { .. } => format!("{:02X}{mark}", i.value),
            }
        })
        .collect();
    words.join(" ")
}

/// The events as a CSV file. Times are in seconds from the trigger point.
pub fn to_csv(items: &[Item]) -> String {
    let mut out = String::from("start_s,end_s,event,hex,decimal,text,ack\n");
    for i in items {
        let (hex, decimal, text) = if i.has_value() {
            (format!("{:02X}", i.value), i.value.to_string(), quoted(i.value as u32))
        } else {
            Default::default()
        };
        let ack = i.ack().map_or("", |a| if a { "ack" } else { "nak" });
        let event = i.name();
        out.push_str(&format!("{:.9},{:.9},{event},{hex},{decimal},{text},{ack}\n", i.t_start, i.t_end));
    }
    out
}

/// A controller driving the bus, for tests (the app's reach it through the `testing`
/// feature).
#[cfg(any(test, feature = "testing"))]
pub mod testing {
    use super::*;

    pub const DT: f64 = 1e-6;
    /// Samples in a quarter of a clock period.
    pub const Q: usize = 3;

    /// SCL and SDA as a controller drives them.
    #[derive(Default)]
    pub struct Bus {
        pub scl: Vec<bool>,
        pub sda: Vec<bool>,
    }

    impl Bus {
        pub fn new() -> Bus {
            let mut b = Bus::default();
            b.hold(true, true, 4);
            b
        }

        fn hold(&mut self, scl: bool, sda: bool, quarters: usize) {
            self.scl.extend(std::iter::repeat_n(scl, quarters * Q));
            self.sda.extend(std::iter::repeat_n(sda, quarters * Q));
        }

        fn last(&self) -> bool {
            *self.sda.last().unwrap()
        }

        pub fn start(&mut self) -> &mut Bus {
            if !*self.scl.last().unwrap() {
                let d = self.last();
                self.hold(false, d, 1);
                self.hold(false, true, 1);
                self.hold(true, true, 2);
            }
            self.hold(true, false, 2);
            self.hold(false, false, 1);
            self
        }

        pub fn bit(&mut self, bit: bool) -> &mut Bus {
            self.hold(false, bit, 1);
            self.hold(true, bit, 2);
            self.hold(false, bit, 1);
            self
        }

        pub fn byte(&mut self, byte: u8, ack: bool) -> &mut Bus {
            for k in (0..8).rev() {
                self.bit(byte >> k & 1 == 1);
            }
            self.bit(!ack)
        }

        pub fn stop(&mut self) -> &mut Bus {
            self.hold(false, false, 1);
            self.hold(true, false, 1);
            self.hold(true, true, 4);
            self
        }

        pub fn decode(&self) -> Vec<Item> {
            let logic = |l: &[bool]| Logic { levels: l.to_vec(), level: 0.0, hysteresis: 0.0 };
            decode(&logic(&self.scl), &logic(&self.sda), 0.0, DT).unwrap()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::testing::{Bus, DT, Q};
    use super::*;

    #[test]
    fn a_write_and_a_read_after_a_repeated_start() {
        let mut bus = Bus::new();
        bus.start().byte(0xA0, true).byte(0x00, true).byte(0xA5, true);
        bus.start().byte(0xA1, true).byte(0xFF, true).byte(0x01, false).stop();
        let items = bus.decode();
        assert_eq!(as_text(&items), "S 50W+ 00+ A5+ Sr 50R+ FF+ 01- P");
        assert_eq!(items[1].name(), "write to");
        // Times run forwards and a byte spans nine clock pulses.
        assert!(items.windows(2).all(|w| w[0].t_end <= w[1].t_start + DT));
        let byte = items[2].t_end - items[2].t_start;
        assert!((byte - (8.0 * 4.0 + 2.0) * Q as f64 * DT).abs() < 2.0 * DT, "{byte}");
    }

    #[test]
    fn an_address_nobody_answers() {
        let mut bus = Bus::new();
        bus.start().byte(0x7E, false).stop();
        assert_eq!(as_text(&bus.decode()), "S 3FW- P");
    }

    #[test]
    fn a_record_that_begins_in_a_transfer_is_read_from_the_next_start() {
        let mut bus = Bus::new();
        bus.start().byte(0xA0, true).byte(0x55, true).stop();
        let whole = bus.scl.len();
        bus.start().byte(0x42, true).stop();
        // Cut inside the first byte.
        let cut = Bus { scl: bus.scl[40..].to_vec(), sda: bus.sda[40..].to_vec() };
        assert!(40 < whole);
        assert_eq!(as_text(&cut.decode()), "S 21W+ P");
    }

    #[test]
    fn a_byte_cut_short_is_marked_and_an_unfinished_one_left_out() {
        let mut bus = Bus::new();
        bus.start().byte(0xA0, true).bit(true).bit(false).bit(true).stop();
        let items = bus.decode();
        assert_eq!(as_text(&items), "S 50W+ ? P");
        assert_eq!((items[2].kind, items[2].value), (Kind::Broken, 0b101));
        let mut bus = Bus::new();
        bus.start().byte(0xA0, true).bit(true).bit(false);
        assert_eq!(as_text(&bus.decode()), "S 50W+");
    }

    #[test]
    fn too_coarse_a_timebase_is_refused() {
        let logic = |l: Vec<bool>| Logic { levels: l, level: 0.0, hysteresis: 0.0 };
        let clock = logic((0..40).map(|i| i % 3 == 0).collect());
        let data = logic(vec![true; 40]);
        assert!(decode(&clock, &data, 0.0, DT).unwrap_err().contains("faster timebase"));
        assert_eq!(decode(&data, &logic(vec![]), 0.0, DT).unwrap_err(), "no signal");
    }

    #[test]
    fn the_list_as_csv() {
        let mut bus = Bus::new();
        bus.start().byte(0xA0, true).byte(b',', false).stop();
        let csv = to_csv(&bus.decode());
        let rows: Vec<Vec<&str>> = csv.lines().map(|l| l.splitn(3, ',').collect()).collect();
        assert_eq!(rows[0], ["start_s", "end_s", "event,hex,decimal,text,ack"]);
        assert_eq!(rows[1][2], "start,,,,");
        assert_eq!(rows[2][2], "write to,50,80,\"P\",ack");
        assert_eq!(rows[3][2], "data,2C,44,\",\",nak");
        assert_eq!(rows[4][2], "stop,,,,");
    }
}
