//! Triggers made in software: the scope captures as it always does, and only the
//! captures that hold what is looked for are kept. Pure functions over captures.

use crate::settings::Chan;
use crate::settings::MAX_CHANNELS;
use serde::{Deserialize, Serialize};

use crate::acquisition::{Frame, SourceKind};
use crate::analysis;
use crate::decode::Wires;
use crate::decode::can::{self, CanSettings};
use crate::decode::i2c::{self, I2cSettings};
use crate::decode::infrared::{self, InfraredSettings};
use crate::decode::kline::{self, KLineSettings};
use crate::decode::lin::{self, LinSettings};
use crate::decode::magstripe::{self, MagSettings};
use crate::decode::onewire::{self, OneWireSettings};
use crate::decode::quadrature::{self, QuadratureSettings};
use crate::decode::smartcard::{self, SmartcardSettings};
use crate::decode::spi::{self, SpiSettings};
use crate::decode::usb::{self, UsbSettings};
use crate::decode::{self, Logic, Protocol, Threshold, UartSettings, events, ps2, ps2::Ps2Settings, split};
use crate::decode::{wiegand, wiegand::WiegandSettings};
use crate::mask::Zone;
use crate::search;
use crate::settings::{Settings, fmt_si};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Kind {
    /// A pulse that crosses one level but not a second.
    #[default]
    Runt,
    /// The signal leaving or entering the band between two levels.
    Window,
    /// No edge, or no change from one level, for longer than a time.
    Timeout,
    /// Both channels high or low as asked.
    Pattern,
    /// The trace passing through areas of the screen, or staying clear of them.
    Zone,
    /// A value the chosen decoder reads.
    Protocol,
}

impl Kind {
    pub const ALL: [Kind; 6] = [Kind::Runt, Kind::Window, Kind::Timeout, Kind::Pattern, Kind::Zone, Kind::Protocol];

    pub fn label(self) -> &'static str {
        match self {
            Kind::Runt => "Runt",
            Kind::Window => "Window",
            Kind::Timeout => "Timeout",
            Kind::Pattern => "Pattern",
            Kind::Zone => "Zone",
            Kind::Protocol => "Protocol",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Kind::Runt => "A pulse that crosses one level and comes back without reaching the other",
            Kind::Window => "The signal leaving or entering the band between two levels",
            Kind::Timeout => "A signal that stops: no edge, or high or low, for longer than a time",
            Kind::Pattern => "Both channels high or low as asked, at the moment that becomes true",
            Kind::Zone => "A trace that passes through drawn areas, or stays clear of them",
            Kind::Protocol => "A byte, address or identifier read by the decoder of the side panel",
        }
    }
}

/// What a timeout waits for to stay as it is.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Quiet {
    /// No edge in either direction.
    #[default]
    Either,
    High,
    Low,
}

/// What a pattern asks of one channel.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Want {
    #[default]
    Any,
    High,
    Low,
}

/// How long a pattern has to hold.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Lasts {
    #[default]
    Any,
    Longer,
    Shorter,
}

/// Which of the values a decoder reads is looked at.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Field {
    /// A byte or word of data.
    #[default]
    Data,
    /// The address of an I2C transfer.
    Address,
    /// The identifier of a CAN or LIN frame.
    Identifier,
}

impl Field {
    pub fn label(self) -> &'static str {
        match self {
            Field::Data => "Data byte",
            Field::Address => "Address",
            Field::Identifier => "Identifier",
        }
    }

    /// The fields a protocol has.
    pub fn of(protocol: Protocol) -> &'static [Field] {
        match protocol {
            Protocol::Uart
            | Protocol::Spi
            | Protocol::OneWire
            | Protocol::KLine
            | Protocol::Smartcard
            | Protocol::Usb
            | Protocol::Infrared
            | Protocol::MagStripe
            | Protocol::Quadrature
            | Protocol::Ps2
            | Protocol::Wiegand => &[Field::Data],
            Protocol::I2c => &[Field::Address, Field::Data],
            Protocol::Can | Protocol::Lin => &[Field::Identifier, Field::Data],
        }
    }
}

/// The decoder as the side panel sets it up.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Decoding {
    pub protocol: Protocol,
    pub uart: UartSettings,
    pub kline: KLineSettings,
    pub smartcard: SmartcardSettings,
    pub usb: UsbSettings,
    pub infrared: InfraredSettings,
    pub magstripe: MagSettings,
    pub i2c: I2cSettings,
    pub spi: SpiSettings,
    pub can: CanSettings,
    pub lin: LinSettings,
    pub onewire: OneWireSettings,
    pub ps2: Ps2Settings,
    pub wiegand: WiegandSettings,
    pub quadrature: QuadratureSettings,
    pub logic: [Threshold; MAX_CHANNELS],
}

impl Decoding {
    /// The channels the decoder reads from, as a flag for each.
    pub fn channels(&self) -> [bool; MAX_CHANNELS] {
        let used: Vec<usize> = match self.protocol {
            Protocol::Uart => self.uart.channels(),
            Protocol::KLine => self.kline.channel.channels(self.kline.pair),
            Protocol::I2c => self.i2c.lines.indices().to_vec(),
            Protocol::Spi => self.spi.lines.indices().to_vec(),
            Protocol::Can => vec![self.can.channel.index()],
            Protocol::Lin => vec![self.lin.channel.index()],
            Protocol::OneWire => vec![self.onewire.channel.index()],
            Protocol::Smartcard => vec![self.smartcard.channel.index()],
            Protocol::Infrared => vec![self.infrared.channel.index()],
            Protocol::MagStripe => vec![self.magstripe.channel.index()],
            Protocol::Usb => self.usb.lines.indices().to_vec(),
            Protocol::Quadrature => self.quadrature.lines.indices().to_vec(),
            Protocol::Ps2 => self.ps2.lines.indices().to_vec(),
            Protocol::Wiegand => self.wiegand.lines.indices().to_vec(),
        };
        std::array::from_fn(|c| used.contains(&c))
    }
}

/// An area of the screen, and what the trace has to do with it.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct TrigZone {
    pub area: Zone,
    /// The trace must pass through it, otherwise stay clear of it.
    pub pass: bool,
}

/// Most areas a zone trigger takes.
pub const MAX_ZONES: usize = 8;

/// What a capture has to hold to be kept.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Condition {
    pub kind: Kind,
    pub channel: Chan,
    /// Positive runts, otherwise negative ones.
    pub rising: bool,
    /// The two levels of the runt and window triggers, in the channel's unit.
    pub low: f64,
    pub high: f64,
    /// The window trigger fires on entering the band, otherwise on leaving it.
    pub enters: bool,
    /// The time of the timeout and of a pattern that must last, in seconds.
    pub time: f64,
    pub quiet: Quiet,
    pub pattern: [Want; MAX_CHANNELS],
    pub lasts: Lasts,
    /// The level between high and low for timeout and pattern, per channel.
    pub levels: [f64; MAX_CHANNELS],
    pub zones: Vec<TrigZone>,
    pub field: Field,
    pub value: u32,
    /// For an I2C address: only reads, only writes, or either.
    pub read: Option<bool>,
    /// Filled in from the side panel while the trigger is in use.
    #[serde(skip)]
    pub decoding: Decoding,
}

impl Default for Condition {
    fn default() -> Self {
        Condition {
            kind: Kind::Runt,
            channel: Chan::CH1,
            rising: true,
            low: 0.8,
            high: 2.5,
            enters: false,
            time: 1e-3,
            quiet: Quiet::Either,
            pattern: [Want::High, Want::High, Want::Any, Want::Any],
            lasts: Lasts::Any,
            levels: [1.5; MAX_CHANNELS],
            zones: Vec::new(),
            field: Field::Data,
            value: 0x55,
            read: None,
            decoding: Decoding::default(),
        }
    }
}

impl Condition {
    pub fn sanitize(&mut self) {
        let finite = |v: &mut f64, usual: f64| {
            if !v.is_finite() {
                *v = usual;
            }
        };
        finite(&mut self.low, 0.8);
        finite(&mut self.high, 2.5);
        self.levels.iter_mut().for_each(|v| finite(v, 1.5));
        self.time = if self.time.is_finite() { self.time.clamp(*TIMES.start(), *TIMES.end()) } else { 1e-3 };
        self.zones.truncate(MAX_ZONES);
        self.zones.retain(|z| z.area.time.iter().chain(&z.area.level).all(|v| v.is_finite()));
    }

    /// The field looked at: the one chosen, if the protocol has it.
    pub fn field_in_use(&self) -> Field {
        let fields = Field::of(self.decoding.protocol);
        if fields.contains(&self.field) { self.field } else { fields[0] }
    }

    /// The condition in words.
    pub fn text(&self, units: [&str; MAX_CHANNELS]) -> String {
        let unit = units[self.channel.index()];
        let ch = format!("CH{}", self.channel.index() + 1);
        let (low, high) = (self.low.min(self.high), self.low.max(self.high));
        let (low, high) = (fmt_si(low, unit), fmt_si(high, unit));
        match self.kind {
            Kind::Runt if self.rising => format!("{ch} runt: above {low} but not {high}"),
            Kind::Runt => format!("{ch} runt: below {high} but not {low}"),
            Kind::Window => {
                let does = if self.enters { "enters" } else { "leaves" };
                format!("{ch} {does} {low} to {high}")
            }
            Kind::Timeout => {
                let level = fmt_si(self.levels[self.channel], unit);
                let what = match self.quiet {
                    Quiet::Either => format!("without an edge at {level}"),
                    Quiet::High => format!("above {level}"),
                    Quiet::Low => format!("below {level}"),
                };
                format!("{ch} {what} for {}", fmt_si(self.time, "s"))
            }
            Kind::Zone => {
                let passing = self.zones.iter().filter(|z| z.pass).count();
                match (passing, self.zones.len() - passing) {
                    (0, 0) => "Draw a zone on the screen".into(),
                    (n, 0) => format!("Passing through {}", zones(n)),
                    (0, n) => format!("Staying clear of {}", zones(n)),
                    (a, b) => format!("Passing through {}, clear of {}", zones(a), zones(b)),
                }
            }
            Kind::Protocol => {
                let protocol = self.decoding.protocol;
                let field = self.field_in_use();
                let way = match self.read.filter(|_| field == Field::Address) {
                    Some(true) => " read",
                    Some(false) => " write",
                    None => "",
                };
                let what = field.label().to_lowercase();
                format!("{} {what} {:02X}{way}", protocol.label(), self.value)
            }
            Kind::Pattern => {
                let parts: Vec<String> = (0..MAX_CHANNELS)
                    .filter_map(|c| {
                        let side = match self.pattern[c] {
                            Want::Any => return None,
                            Want::High => "above",
                            Want::Low => "below",
                        };
                        Some(format!("CH{} {side} {}", c + 1, fmt_si(self.levels[c], units[c])))
                    })
                    .collect();
                let lasting = match self.lasts {
                    Lasts::Any => String::new(),
                    Lasts::Longer => format!(" for longer than {}", fmt_si(self.time, "s")),
                    Lasts::Shorter => format!(" for less than {}", fmt_si(self.time, "s")),
                };
                if parts.is_empty() {
                    "Choose high or low for a channel".into()
                } else {
                    format!("{}{lasting}", parts.join(" and "))
                }
            }
        }
    }
}

fn zones(n: usize) -> String {
    format!("{n} zone{}", if n == 1 { "" } else { "s" })
}

/// Times a timeout or a pattern takes, in seconds.
pub const TIMES: std::ops::RangeInclusive<f64> = 50e-9..=500.0;

/// A stretch of a capture, in seconds from its trigger: where what was looked for
/// begins and where it is complete.
pub type Span = (f64, f64);

/// Hysteresis around a level of a channel, so that noise crosses nothing twice.
fn hysteresis(f: &Frame, c: usize) -> f64 {
    (0.1 * f.settings.ch[c].vdiv()).max(analysis::min_swing(&f.settings, c) / 2.0)
}

/// Where a signal leaves, or enters, the band from `low` to `high`; as sample
/// numbers. Going from one side of the band to the other counts as both.
fn window_crossings(d: &[f32], low: f64, high: f64, hyst: f64, enters: bool) -> Vec<usize> {
    #[derive(Clone, Copy, PartialEq)]
    enum At {
        Below,
        Inside,
        Above,
    }
    // A band narrower than twice the hysteresis could not be entered.
    let hyst = hyst.min((high - low) / 4.0);
    let (low, high, hyst) = (low as f32, high as f32, hyst as f32);
    let mut at: Option<At> = None;
    let mut found = Vec::new();
    for (i, &v) in d.iter().enumerate() {
        let now = if v > high + hyst {
            At::Above
        } else if v < low - hyst {
            At::Below
        } else if v > low + hyst && v < high - hyst {
            At::Inside
        } else {
            // On an edge of the band: nothing has changed yet.
            continue;
        };
        if let Some(before) = at
            && before != now
        {
            let across = before != At::Inside && now != At::Inside;
            if across || (now == At::Inside) == enters {
                found.push(i);
            }
        }
        at = Some(now);
    }
    found
}

/// A signal as high (true) or low around a level, with hysteresis.
fn high_low(d: &[f32], level: f64, hyst: f64) -> Vec<bool> {
    let (level, hyst) = (level as f32, hyst as f32);
    // Before it has been clearly on one side, the level itself decides.
    let start = d.iter().find(|&&v| (v - level).abs() > hyst).or(d.first());
    let mut high = start.is_some_and(|&v| v > level);
    d.iter()
        .map(|&v| {
            if v > level + hyst {
                high = true;
            } else if v < level - hyst {
                high = false;
            }
            high
        })
        .collect()
}

/// Stretches of equal values: where each begins and ends, and the value.
fn runs(d: &[bool]) -> impl Iterator<Item = (usize, usize, bool)> + '_ {
    let mut from = 0;
    std::iter::from_fn(move || {
        let &value = d.get(from)?;
        let to = d[from..].iter().position(|&v| v != value).map_or(d.len(), |n| from + n);
        let run = (from, to, value);
        from = to;
        Some(run)
    })
}

/// Where a signal stayed as it was for `samples` samples: where that began and where
/// the time was up. With `after_edge` only stretches that an edge began count.
fn timeouts(high: &[bool], quiet: Quiet, samples: usize, after_edge: bool) -> Vec<(usize, usize)> {
    let wanted = |value: bool| match quiet {
        Quiet::Either => true,
        Quiet::High => value,
        Quiet::Low => !value,
    };
    runs(high)
        .filter(|&(from, to, value)| wanted(value) && to - from > samples && (!after_edge || from > 0))
        .map(|(from, _, _)| (from, from + samples))
        .collect()
}

/// Where a pattern became true and, as it must last, held long enough or briefly
/// enough: where it began and where that was known.
fn patterns(holds: &[bool], lasts: Lasts, samples: usize) -> Vec<(usize, usize)> {
    runs(holds)
        // What already held when the capture began did not become true in it.
        .filter(|&(from, _, value)| value && from > 0)
        .filter_map(|(from, to, _)| match lasts {
            Lasts::Any => Some((from, from)),
            Lasts::Longer => (to - from > samples).then_some((from, from + samples)),
            Lasts::Shorter => (to < holds.len() && to - from < samples).then_some((from, to)),
        })
        .collect()
}

/// Where a capture enters the areas it must pass through; `None` unless it does all
/// that every area asks.
fn through_zones(f: &Frame, zones: &[TrigZone]) -> Option<Vec<Span>> {
    let mut entered = Vec::new();
    for z in zones {
        let at = z.area.entered(f)?;
        match (z.pass, at) {
            (true, Some(t)) => entered.push((t, t)),
            (false, None) => {}
            _ => return None,
        }
    }
    (!zones.is_empty()).then_some(entered)
}

/// One thing the decoder read.
#[derive(Clone, PartialEq, Debug)]
pub struct Token {
    pub span: Span,
    /// Which kind of value it is; `None` for what is neither.
    pub field: Option<Field>,
    pub value: u32,
    /// For an I2C address: a read, or a write.
    pub read: Option<bool>,
    /// It is wrong or cut short.
    pub error: bool,
    /// In words, such as "write to 50".
    pub text: String,
}

/// All the decoder reads between the times `from` and `to` of a capture, in order.
pub fn tokens(f: &Frame, d: &Decoding, from: f64, to: f64) -> Vec<Token> {
    // A channel as logic levels, with the time of its first sample.
    let logic = |n: usize| -> Option<(Logic, f64)> {
        let data = f.ch[n].as_ref()?;
        let r = f.range(from, to, data.len());
        let t0 = f.t0 + r.start as f64 * f.dt;
        Some((decode::digitize(&data[r], &d.logic[n], analysis::min_swing(&f.settings, n))?, t0))
    };
    let said = |parts: &[&str]| parts.iter().filter(|p| !p.is_empty()).copied().collect::<Vec<_>>().join(" ");
    // The packet protocols' fields.
    let fields = |events: Vec<events::Event>| -> Vec<Token> {
        events
            .into_iter()
            .map(|e| {
                let field = match e.name {
                    "identifier" => Some(Field::Identifier),
                    "data" | "ROM byte" | "ROM command" | "service" | "command" | "host" | "card" => Some(Field::Data),
                    _ => None,
                };
                let text = said(&[e.name, &e.hex(), &e.note]);
                let field = field.filter(|_| e.value.is_some());
                let value = e.value.map_or(0, |v| v.0);
                Token { span: (e.t_start, e.t_end), field, value, read: None, error: e.error, text }
            })
            .collect()
    };
    let data = |span: Span, value: u32, error: bool, text: String| Token {
        span,
        field: Some(Field::Data),
        value,
        read: None,
        error,
        text,
    };
    // The characters of a serial line, of each of its channels or ends.
    let serial = |cfg: &UartSettings| -> Vec<kline::Sent> {
        let ends = (cfg.channel == Wires::Split)
            .then(|| {
                let [x, y] = cfg.pair.both();
                let (a, b) = (f.ch[x].as_ref()?, f.ch[y].as_ref()?);
                let r = f.range(from, to, a.len().min(b.len()));
                let t0 = f.t0 + r.start as f64 * f.dt;
                let least = analysis::min_swing(&f.settings, x.index());
                Some((split::split(&a[r.clone()], &b[r], &d.logic[x], least).ok()?.ends, t0))
            })
            .flatten();
        cfg.channels()
            .into_iter()
            .enumerate()
            .filter_map(|(at, n)| {
                let read = |l: &Logic, t0| decode::decode_uart(l, t0, f.dt, cfg).ok();
                let characters = match (&ends, cfg.channel == Wires::Split) {
                    (Some((ends, t0)), _) => read(&ends[at], *t0),
                    (None, true) => None,
                    (None, false) => logic(n).and_then(|(l, t0)| read(&l, t0)),
                }?
                .characters;
                let end = (cfg.channel == Wires::Split).then_some(n);
                Some(characters.into_iter().map(move |ch| kline::Sent { from: end, ch }))
            })
            .flatten()
            .collect()
    };
    let mut found = match d.protocol {
        Protocol::Uart => serial(&d.uart)
            .into_iter()
            .map(|s| {
                let ch = s.ch;
                let value = u32::from(ch.value);
                let hex = decode::hex(value, d.uart.data_bits);
                let text = said(&["data", &hex, ch.error.map_or("", decode::FrameError::label)]);
                data((ch.t_start, ch.t_end), value, ch.error.is_some(), text)
            })
            .collect(),
        Protocol::KLine => {
            let cfg = UartSettings {
                channel: d.kline.channel,
                pair: d.kline.pair,
                baud: d.kline.baud,
                ..UartSettings::default()
            };
            let mut bytes = serial(&cfg);
            bytes.sort_by(|a, b| a.ch.t_start.total_cmp(&b.ch.t_start));
            fields(kline::read(&bytes))
        }
        Protocol::I2c => {
            let read = (|| {
                let (scl, t0) = logic(d.i2c.scl().index())?;
                let (sda, _) = logic(d.i2c.sda().index())?;
                i2c::decode(&scl, &sda, t0, f.dt).ok()
            })();
            read.into_iter()
                .flatten()
                .map(|i| {
                    let (field, read) = match i.kind {
                        i2c::Kind::Address { read, .. } => (Some(Field::Address), Some(read)),
                        i2c::Kind::Data { .. } => (Some(Field::Data), None),
                        _ => (None, None),
                    };
                    let value = u32::from(i.value);
                    let hex = if i.has_value() { decode::hex(value, 8) } else { String::new() };
                    let text = said(&[i.name(), &hex, if i.ack() == Some(false) { "nak" } else { "" }]);
                    let error = i.kind == i2c::Kind::Broken;
                    Token { span: (i.t_start, i.t_end), field, value, read, error, text }
                })
                .collect()
        }
        Protocol::Spi => {
            let read = (|| {
                let (clock, t0) = logic(d.spi.clock().index())?;
                let (data, _) = logic(d.spi.data().index())?;
                spi::decode(&clock, &data, t0, f.dt, &d.spi).ok()
            })();
            read.into_iter()
                .flat_map(|r| r.words)
                .map(|w| {
                    let cut = if w.short { "cut short" } else { "" };
                    let text = said(&["data", &decode::hex(w.value, d.spi.bits), cut]);
                    data((w.t_start, w.t_end), w.value, w.short, text)
                })
                .collect()
        }
        Protocol::Can => logic(d.can.channel.index())
            .and_then(|(l, t0)| can::decode(&l, t0, f.dt, &d.can).ok())
            .map_or_else(Vec::new, |r| fields(r.events)),
        Protocol::Lin => logic(d.lin.channel.index())
            .and_then(|(l, t0)| lin::decode(&l, t0, f.dt, &d.lin).ok())
            .map_or_else(Vec::new, |r| fields(r.events)),
        Protocol::OneWire => logic(d.onewire.channel.index())
            .and_then(|(l, t0)| onewire::decode(&l, t0, f.dt).ok())
            .map_or_else(Vec::new, fields),
        Protocol::Smartcard => logic(d.smartcard.channel.index())
            .and_then(|(l, t0)| smartcard::decode(&l, t0, f.dt).ok())
            .map_or_else(Vec::new, |r| fields(r.events)),
        Protocol::Infrared => logic(d.infrared.channel.index())
            .and_then(|(l, t0)| infrared::decode(&l, t0, f.dt).ok())
            .map_or_else(Vec::new, fields),
        Protocol::Usb => {
            let read = (|| {
                let (dp, t0) = logic(d.usb.dp().index())?;
                let (dm, _) = logic(d.usb.dm().index())?;
                usb::decode(&dp, &dm, t0, f.dt, &d.usb).ok()
            })();
            read.map_or_else(Vec::new, fields)
        }
        // An encoder sends no values to look for, only counts it missed.
        Protocol::Quadrature => {
            let read = (|| {
                let (a, t0) = logic(d.quadrature.a().index())?;
                let (b, _) = logic(d.quadrature.b().index())?;
                quadrature::decode(&a, &b, t0, f.dt, &d.quadrature).ok()
            })();
            read.map_or_else(Vec::new, |r| fields(r.events))
        }
        Protocol::Ps2 => {
            let read = (|| {
                let (clock, t0) = logic(d.ps2.clock().index())?;
                let (data, _) = logic(d.ps2.data().index())?;
                ps2::decode(&clock, &data, t0, f.dt).ok()
            })();
            read.map_or_else(Vec::new, fields)
        }
        Protocol::Wiegand => {
            let read = (|| {
                let (d0, t0) = logic(d.wiegand.d0().index())?;
                let (d1, _) = logic(d.wiegand.d1().index())?;
                wiegand::decode(&d0, &d1, t0, f.dt).ok()
            })();
            read.map_or_else(Vec::new, fields)
        }
        Protocol::MagStripe => {
            let c = d.magstripe.channel;
            let read = (|| {
                let data = f.ch[c].as_ref()?;
                let r = f.range(from, to, data.len());
                let t0 = f.t0 + r.start as f64 * f.dt;
                let changes = if d.magstripe.head {
                    magstripe::peaks(&data[r], magstripe::least_swing(&data[f.range(from, to, data.len())])?)
                } else {
                    magstripe::edges(&logic(c.index())?.0.levels)
                };
                magstripe::decode(&changes, t0, f.dt).ok()
            })();
            read.map_or_else(Vec::new, |r| fields(r.events))
        }
    };
    found.sort_by(|a, b| a.span.0.total_cmp(&b.span.0));
    found
}

/// Where the decoder reads the value looked for.
fn decoded(f: &Frame, c: &Condition, from: f64, to: f64) -> Vec<Span> {
    let field = c.field_in_use();
    let direction = |t: &Token| field != Field::Address || c.read.is_none_or(|r| t.read == Some(r));
    tokens(f, &c.decoding, from, to)
        .into_iter()
        .filter(|t| !t.error && t.field == Some(field) && t.value == c.value && direction(t))
        .map(|t| t.span)
        .collect()
}

/// What the condition finds between the times `from` and `to` of a capture; `None`
/// when the capture is not one to keep.
pub fn find(f: &Frame, c: &Condition, from: f64, to: f64) -> Option<Vec<Span>> {
    let samples = (c.time / f.dt).round().max(1.0) as usize;
    let spans = match c.kind {
        // A match even with nothing to mark, when all that is asked is to stay clear.
        // A rolling trace has no trigger point to measure the areas from.
        Kind::Protocol => decoded(f, c, from, to),
        Kind::Zone => return (!f.rolling).then(|| through_zones(f, &c.zones)).flatten(),
        Kind::Runt => {
            let d = f.ch[c.channel].as_ref()?;
            let r = f.range(from, to, d.len());
            let t = |i: usize| f.t0 + (r.start + i) as f64 * f.dt;
            let d = &d[r.clone()];
            let (low, high) = (c.low.min(c.high) as f32, c.low.max(c.high) as f32);
            let found = if c.rising {
                search::runts(d.iter().copied(), low, high)
            } else {
                search::runts(d.iter().map(|v| -v), -high, -low)
            };
            found.into_iter().map(|(a, b, _)| (t(a), t(b))).collect::<Vec<_>>()
        }
        Kind::Window => {
            let d = f.ch[c.channel].as_ref()?;
            let r = f.range(from, to, d.len());
            let t = |i: usize| f.t0 + (r.start + i) as f64 * f.dt;
            let (low, high) = (c.low.min(c.high), c.low.max(c.high));
            window_crossings(&d[r.clone()], low, high, hysteresis(f, c.channel.index()), c.enters)
                .into_iter()
                .map(|i| (t(i), t(i)))
                .collect()
        }
        Kind::Timeout => {
            let d = f.ch[c.channel].as_ref()?;
            let r = f.range(from, to, d.len());
            let t = |i: usize| f.t0 + (r.start + i) as f64 * f.dt;
            let high = high_low(&d[r.clone()], c.levels[c.channel], hysteresis(f, c.channel.index()));
            // A rolling trace shifts its beginning along: only an edge dates a stretch.
            timeouts(&high, c.quiet, samples, f.rolling).into_iter().map(|(a, b)| (t(a), t(b))).collect()
        }
        Kind::Pattern => {
            let asked: Vec<usize> = (0..MAX_CHANNELS).filter(|&n| c.pattern[n] != Want::Any).collect();
            let first = f.ch[*asked.first()?].as_ref()?;
            let r = f.range(from, to, first.len());
            let t = |i: usize| f.t0 + (r.start + i) as f64 * f.dt;
            let mut holds = vec![true; r.len()];
            for n in asked {
                let d = f.ch[n].as_ref()?.get(r.clone())?;
                let high = high_low(d, c.levels[n], hysteresis(f, n));
                let want = c.pattern[n] == Want::High;
                holds.iter_mut().zip(high).for_each(|(h, v)| *h &= v == want);
            }
            patterns(&holds, c.lasts, samples).into_iter().map(|(a, b)| (t(a), t(b))).collect()
        }
    };
    (!spans.is_empty()).then_some(spans)
}

/// Where in a rolling trace the condition is complete, in samples and in order.
pub fn places(c: &Condition, s: &Settings, dt: f64, ch: &[Option<Vec<f32>>; MAX_CHANNELS]) -> Vec<f64> {
    let f = Frame {
        dt,
        t0: 0.0,
        ch: ch.clone(),
        hw_freq: Default::default(),
        triggered: false,
        rolling: true,
        source: SourceKind::Demo,
        seq: 0,
        time: 0.0,
        settings: *s,
        unprocessed: Default::default(),
        overload: [false; MAX_CHANNELS],
    };
    let mut places: Vec<f64> =
        find(&f, c, 0.0, f64::MAX).unwrap_or_default().iter().map(|s| (s.1 / dt).round()).collect();
    places.sort_by(f64::total_cmp);
    places
}

/// A trigger in use, shared with the capture thread, and how it has done.
#[derive(Default)]
pub struct SoftTrigger {
    /// `None`: every capture is kept.
    pub condition: Option<Condition>,
    /// Captures looked at and kept since the condition was set.
    pub looked: u64,
    pub kept: u64,
    /// When the first and the newest of them came, in seconds since 1970.
    pub since: f64,
    pub newest: f64,
}

impl SoftTrigger {
    /// Use another condition, or none. Counting starts over when it changes.
    pub fn set(&mut self, condition: Option<Condition>) -> bool {
        if self.condition == condition {
            return false;
        }
        *self = SoftTrigger { condition, ..Default::default() };
        true
    }

    fn count(&mut self, time: f64, kept: bool) {
        if self.looked == 0 {
            self.since = time;
        }
        self.newest = time;
        self.looked += 1;
        self.kept += u64::from(kept);
    }

    /// Whether a finished capture is to be kept, counted.
    pub fn judge(&mut self, f: &Frame) -> bool {
        let Some(c) = &self.condition else { return true };
        let kept = find(f, c, f.settings.t_left(), f.settings.t_right()).is_some();
        self.count(f.time, kept);
        kept
    }

    /// Captures looked at in a second, once there is a stretch to tell from.
    pub fn rate(&self) -> Option<f64> {
        let seconds = self.newest - self.since;
        (self.looked > 1 && seconds > 0.2).then(|| (self.looked - 1) as f64 / seconds)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{DT, frame};

    /// A capture of 1000 samples, `base` except where a stretch says otherwise.
    fn signal(base: f32, stretches: &[(usize, usize, f32)]) -> Vec<f32> {
        let mut d = vec![base; 1000];
        for &(from, to, v) in stretches {
            d[from..to].fill(v);
        }
        d
    }

    fn capture(ch1: Vec<f32>) -> Frame {
        frame(Settings::default(), [Some(ch1), None])
    }

    fn at(f: &Frame, c: &Condition) -> Vec<usize> {
        let spans = find(f, c, 0.0, 1.0).unwrap_or_default();
        spans.iter().map(|s| (s.0 / DT).round() as usize).collect()
    }

    #[test]
    fn runts_are_kept_and_whole_pulses_are_not() {
        let c = Condition { low: 1.0, high: 2.5, ..Condition::default() };
        // A whole pulse, a runt and another whole one.
        let f = capture(signal(0.0, &[(100, 150, 3.3), (300, 350, 1.8), (500, 550, 3.3)]));
        assert_eq!(at(&f, &c), [300]);
        assert!(find(&capture(signal(0.0, &[(100, 150, 3.3)])), &c, 0.0, 1.0).is_none());
        // A negative runt of a signal that idles high.
        let f = capture(signal(3.3, &[(100, 150, 0.0), (300, 350, 1.8)]));
        assert_eq!(at(&f, &Condition { rising: false, ..c.clone() }), [300]);
        assert!(find(&f, &c, 0.0, 1.0).is_none());
        // Only the stretch asked about, and only a channel that is there.
        let f = capture(signal(0.0, &[(300, 350, 1.8)]));
        assert!(find(&f, &c, 400.0 * DT, 1.0).is_none());
        assert!(find(&f, &Condition { channel: Chan::CH2, ..c }, 0.0, 1.0).is_none());
    }

    #[test]
    fn the_window_trigger_sees_leaving_and_entering() {
        let c = Condition { kind: Kind::Window, low: 1.0, high: 2.5, ..Condition::default() };
        // Inside, above, inside, below, inside; then straight across and back.
        let d = signal(1.8, &[(100, 200, 3.3), (300, 400, 0.0), (600, 700, 0.0), (700, 800, 3.3)]);
        let f = capture(d);
        assert_eq!(at(&f, &c), [100, 300, 600, 700]);
        assert_eq!(at(&f, &Condition { enters: true, ..c.clone() }), [200, 400, 700, 800]);
        // Noise on an edge of the band crosses nothing.
        let noisy: Vec<f32> = (0..1000).map(|i| 2.5 + if i % 2 == 0 { 0.05 } else { -0.05 }).collect();
        assert!(find(&capture(noisy), &c, 0.0, 1.0).is_none());
        assert!(find(&capture(signal(1.8, &[])), &c, 0.0, 1.0).is_none());
    }

    #[test]
    fn a_timeout_waits_for_a_signal_that_stops() {
        let c = Condition { kind: Kind::Timeout, time: 150.0 * DT, ..Condition::default() };
        // Edges every 50 samples, and a pause from 400 to 700, low.
        let pulses = [(100, 150, 3.3), (200, 250, 3.3), (300, 350, 3.3), (350, 400, 3.3), (700, 750, 3.3)];
        let f = capture(signal(0.0, &pulses));
        // The pause, and the end of the record after 750.
        let spans = find(&f, &c, 0.0, 1.0).unwrap();
        let samples: Vec<(usize, usize)> =
            spans.iter().map(|s| ((s.0 / DT).round() as usize, (s.1 / DT).round() as usize)).collect();
        assert_eq!(samples, [(400, 550), (750, 900)]);
        assert!(find(&f, &Condition { quiet: Quiet::High, ..c.clone() }, 0.0, 1.0).is_none());
        assert!(find(&f, &Condition { quiet: Quiet::Low, ..c.clone() }, 0.0, 1.0).is_some());
        assert!(find(&f, &Condition { time: 400.0 * DT, ..c.clone() }, 0.0, 1.0).is_none());
        // A dead signal is a timeout in a capture, but has no edge to date it from in a
        // rolling trace.
        let mut dead = capture(signal(0.0, &[]));
        assert!(find(&dead, &c, 0.0, 1.0).is_some());
        dead.rolling = true;
        assert!(find(&dead, &c, 0.0, 1.0).is_none());
        let roll = places(&c, &Settings::default(), DT, &f.ch);
        assert_eq!(roll, [550.0, 900.0]);
    }

    #[test]
    fn a_pattern_fires_when_both_channels_come_to_it() {
        // Any channel can be chosen, and is named, without a list running out.
        let pattern = [Want::Any, Want::Any, Want::High, Want::Low];
        let third = Condition { kind: Kind::Pattern, channel: Chan::of(2), pattern, ..Condition::default() };
        assert_eq!(third.text(["V"; MAX_CHANNELS]), "CH3 above 1.500 V and CH4 below 1.500 V");
        let c = Condition { kind: Kind::Pattern, ..Condition::default() };
        // Both high from 200 to 300, and from 500 to 900.
        let a = signal(0.0, &[(100, 300, 3.3), (500, 900, 3.3)]);
        let b = signal(0.0, &[(200, 400, 3.3), (450, 950, 3.3)]);
        let f = frame(Settings::default(), [Some(a), Some(b)]);
        assert_eq!(at(&f, &c), [200, 500]);
        assert_eq!(at(&f, &Condition { lasts: Lasts::Longer, time: 200.0 * DT, ..c.clone() }), [500]);
        assert_eq!(at(&f, &Condition { lasts: Lasts::Shorter, time: 200.0 * DT, ..c.clone() }), [200]);
        assert_eq!(at(&f, &Condition { pattern: [Want::High, Want::Low, Want::Any, Want::Any], ..c.clone() }), [100]);
        // One channel alone, and no channel at all.
        assert_eq!(
            at(&f, &Condition { pattern: [Want::Any, Want::High, Want::Any, Want::Any], ..c.clone() }),
            [200, 450]
        );
        assert!(find(&f, &Condition { pattern: [Want::Any; MAX_CHANNELS], ..c.clone() }, 0.0, 1.0).is_none());
        // A channel that is off cannot match.
        assert!(find(&capture(signal(3.3, &[])), &c, 0.0, 1.0).is_none());
    }

    #[test]
    fn zones_ask_to_be_entered_or_avoided() {
        let zone = |time: [f64; 2], level: [f64; 2], pass| TrigZone {
            area: Zone { channel: Chan::CH1, time: time.map(|t| t * DT), level },
            pass,
        };
        let f = capture(signal(0.0, &[(300, 350, 3.3)]));
        let found =
            |zones: Vec<TrigZone>| find(&f, &Condition { kind: Kind::Zone, zones, ..Default::default() }, 0.0, 1.0);
        let over_pulse = [320.0, 330.0];
        let beside = [600.0, 700.0];
        assert!(found(vec![]).is_none());
        let entered = found(vec![zone(over_pulse, [3.0, 4.0], true)]).unwrap();
        assert!((entered[0].0 - 320.0 * DT).abs() < 1e-12);
        assert!(found(vec![zone(beside, [3.0, 4.0], true)]).is_none());
        assert!(found(vec![zone(beside, [3.0, 4.0], false)]).unwrap().is_empty());
        assert!(found(vec![zone(over_pulse, [3.0, 4.0], false)]).is_none());
        assert!(found(vec![zone(over_pulse, [3.0, 4.0], true), zone(beside, [-1.0, 1.0], true)]).is_some());
        assert!(found(vec![zone(over_pulse, [3.0, 4.0], true), zone(beside, [-1.0, 1.0], false)]).is_none());
        // An area the capture does not reach says nothing, and a rolling trace has no
        // places to measure from.
        assert!(found(vec![zone([2000.0, 3000.0], [3.0, 4.0], false)]).is_none());
        let mut rolling = f.clone();
        rolling.rolling = true;
        let c = Condition { kind: Kind::Zone, zones: vec![zone(beside, [3.0, 4.0], false)], ..Default::default() };
        assert!(find(&rolling, &c, 0.0, 1.0).is_none());
    }

    #[test]
    fn a_decoded_value_is_looked_for() {
        // 8N1 at 10 samples a bit, idle high: 'A' at sample 200, 'B' at 500.
        let mut d = signal(3.3, &[]);
        for (start, byte) in [(200, 0x41u8), (500, 0x42)] {
            let bits = std::iter::once(false).chain((0..8).map(|n| byte >> n & 1 == 1));
            for (n, bit) in bits.enumerate() {
                d[start + n * 10..start + (n + 1) * 10].fill(if bit { 3.3 } else { 0.0 });
            }
        }
        let f = capture(d);
        let mut c = Condition { kind: Kind::Protocol, value: 0x42, ..Condition::default() };
        c.decoding.uart.baud = 100_000;
        let near = |c: &Condition, want: usize| matches!(at(&f, c)[..], [got] if got.abs_diff(want) <= 1);
        assert!(near(&c, 500), "{:?}", at(&f, &c));
        c.value = 0x41;
        assert!(near(&c, 200), "{:?}", at(&f, &c));
        c.value = 0x43;
        assert!(find(&f, &c, 0.0, 1.0).is_none());
        // A field the protocol has not falls back to the one it has.
        c.field = Field::Identifier;
        assert_eq!(c.field_in_use(), Field::Data);
        assert_eq!(c.text(["V"; MAX_CHANNELS]), "UART data byte 43");
        c.decoding.protocol = Protocol::I2c;
        assert_eq!(c.field_in_use(), Field::Address);
        // Nothing to decode.
        assert!(find(&capture(signal(0.0, &[])), &c, 0.0, 1.0).is_none());
    }

    #[test]
    fn a_trigger_counts_what_it_looks_at_and_keeps() {
        let mut t = SoftTrigger::default();
        let runt = capture(signal(0.0, &[(300, 350, 1.8)]));
        let quiet = capture(signal(0.0, &[]));
        // Without a condition everything passes and nothing is counted.
        assert!(t.judge(&quiet) && t.looked == 0);
        assert!(t.set(Some(Condition { low: 1.0, ..Condition::default() })));
        for (n, f) in [&quiet, &runt, &quiet, &quiet].into_iter().enumerate() {
            let mut f = f.clone();
            f.time = 100.0 + n as f64 * 0.25;
            assert_eq!(t.judge(&f), n == 1);
        }
        assert_eq!((t.looked, t.kept), (4, 1));
        assert!((t.rate().unwrap() - 4.0).abs() < 1e-9);
        let same = t.condition.clone();
        assert!(!t.set(same) && t.looked == 4);
        assert!(t.set(None) && t.looked == 0);
    }
}
