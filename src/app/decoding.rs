//! Decoding: the logic levels, the decoder controls and what is drawn on the screen.

use super::display::Colours;
use super::panes::{self, Pane};
use super::screen::draw_trace;
use super::theme::Palette;
use super::tool_window::contents;
use super::ui_kit;
use super::*;
use crate::decode::split;
use crate::decode::stack::{self, ReadAs};
use crate::decode::wiegand;
use crate::decode::{can, events, i2c, infrared, kline, lin, magstripe, pn532, ps2, quadrature, smartcard, spi, usb};
use crate::lang::tr;

/// Height of a logic trace, in points.
const LOGIC_HEIGHT: f32 = 12.0;

/// Height of a character box.
const BOX_HEIGHT: f32 = 30.0;
/// Height of a line of status text at the bottom of the screen.
const STATUS_HEIGHT: f32 = 24.0;

/// A decoded channel: which one, and what was read or why nothing was.
type Channel = (usize, Result<decode::Decoded, &'static str>);

/// What the chosen decoder read on screen.
enum Reading {
    Uart(Vec<Channel>),
    I2c(Result<Vec<i2c::Item>, &'static str>),
    Spi(Result<spi::Decoded, &'static str>),
    /// CAN, LIN or 1-Wire: a row of fields.
    Fields(Fields),
}

struct Fields {
    channel: usize,
    /// The channels it was read from.
    traces: Vec<usize>,
    /// The field that begins a frame, for the text.
    starts: &'static str,
    /// What was read and the line about it, or why nothing was.
    result: Result<(Vec<events::Event>, String), String>,
}

impl Fields {
    fn events(&self) -> &[events::Event] {
        self.result.as_ref().map_or(&[], |r| &r.0)
    }
}

/// How the boxes on the trace show a decoded value.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub enum LabelAs {
    Hex,
    Text,
    #[default]
    Both,
}

impl LabelAs {
    pub const ALL: [LabelAs; 3] = [LabelAs::Hex, LabelAs::Text, LabelAs::Both];

    pub fn label(self) -> &'static str {
        match self {
            LabelAs::Hex => "Hex",
            LabelAs::Text => "Text",
            LabelAs::Both => "Both",
        }
    }

    /// A value on one line: its hex, its text (the hex where it has none), or both.
    fn one_line(self, hex: String, text: String) -> String {
        match self {
            _ if text.is_empty() => hex,
            LabelAs::Hex => hex,
            // Not a character: its escape would only repeat the hex.
            LabelAs::Both if text.starts_with("\\x") => hex,
            LabelAs::Text => text,
            LabelAs::Both => format!("{hex} {text}"),
        }
    }

    /// A value on two lines where the second is free: the text below the hex when
    /// both are asked for.
    fn two_lines(self, hex: String, text: String) -> (String, String) {
        match self {
            LabelAs::Both => (hex, text),
            other => (other.one_line(hex, text), String::new()),
        }
    }
}

/// A box drawn over a stretch of the signal.
struct Packet {
    t_start: f64,
    t_end: f64,
    top: String,
    /// A second line, shown when it is short enough.
    bottom: String,
    error: bool,
}

/// One band at the bottom of the screen: boxes, the logic traces they were read
/// from, and a line about them.
struct Lane {
    /// The channel whose colour it has.
    channel: usize,
    traces: Vec<usize>,
    boxes: Vec<Packet>,
    /// The messages read from the boxes, in a row above them.
    messages: Vec<Packet>,
    status: String,
}

/// How to wire a one-wire link so that its directions can be told apart.
pub(super) const SPLIT_HINT: &str = "A one-wire half-duplex link read from both ends: put a resistor (a few hundred \
    ohms), or two diodes against each other, in the line between the two sides, with CH1 on one side and CH2 on the \
    other. The side that sends goes lower. Not yet tried with such a link";

pub(super) const CARD_HINT: &str = "Show the card's reset and answer: the rate comes from its first character, and \
    follows a PPS exchange";
pub(super) const INFRARED_HINT: &str =
    "A receiver's output or the sending diode's signal; 10 ms/div shows a whole frame";
pub(super) const PN532_HINT: &str = "The NFC chip's commands and replies. Over SPI choose LSB first";

/// Column names of the list for a protocol.
fn list_heads(protocol: Protocol) -> [&'static str; 5] {
    match protocol {
        Protocol::Uart => decode::LIST_HEADS,
        Protocol::I2c => [tr("Time"), tr("Event"), tr("Hex"), tr("Text"), tr("Answer")],
        Protocol::Spi => [tr("Time"), tr("Channel"), tr("Hex"), tr("Text"), tr("Error")],
        Protocol::Can
        | Protocol::Lin
        | Protocol::OneWire
        | Protocol::KLine
        | Protocol::Smartcard
        | Protocol::Usb
        | Protocol::Infrared
        | Protocol::MagStripe
        | Protocol::Quadrature
        | Protocol::Ps2
        | Protocol::Wiegand => events::LIST_HEADS,
    }
}

/// A line of the list of results.
struct Row {
    channel: usize,
    cells: [String; 5],
    error: bool,
}

/// The width of the names in front of the decoder's controls: that of the longest.
fn name_column(ui: &Ui) -> f32 {
    let words = [
        tr("Channel"),
        tr("Baud rate"),
        tr("Data bits"),
        tr("Parity"),
        tr("Stop bits"),
        tr("Bit order"),
        tr("Idle level"),
        tr("Read as"),
        tr("Line A"),
        tr("Line B"),
        tr("Clock (SCL)"),
        tr("Data (SDA)"),
        tr("First line"),
        tr("Second line"),
        tr("First end"),
        tr("Second end"),
        tr("Pulses per turn"),
        tr("Labels"),
    ];
    ui_kit::column(ui, &words)
}

fn count(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

impl Reading {
    fn lanes(&self, s: &Saved) -> Vec<Lane> {
        match self {
            Reading::Uart(channels) => channels
                .iter()
                .map(|(c, result)| {
                    let mut messages = Vec::new();
                    let (boxes, status) = match result {
                        Ok(d) => {
                            let boxes = d.characters.iter().map(|ch| {
                                let text = decode::as_text(std::slice::from_ref(ch));
                                let hex = decode::hex(ch.value as u32, s.uart.data_bits);
                                let (top, bottom) = match s.decode_labels {
                                    // Characters that are not one letter only in their own form.
                                    LabelAs::Both if text.len() != 1 => (hex, String::new()),
                                    labels => labels.two_lines(hex, text),
                                };
                                Packet { t_start: ch.t_start, t_end: ch.t_end, top, bottom, error: ch.error.is_some() }
                            });
                            let errors = d.characters.iter().filter(|c| c.error.is_some()).count();
                            let errors = if errors > 0 { format!(", {errors} with errors") } else { String::new() };
                            let found = count(d.characters.len(), "character");
                            let mut status = format!("UART CH{}  {:.0} baud  {found}{errors}", c + 1, d.baud);
                            if s.uart.read_as != ReadAs::Bytes {
                                let read = messages_of(&s.uart, d);
                                let wrong = read.iter().filter(|m| m.error).count();
                                let wrong = if wrong > 0 { format!(", {wrong} with errors") } else { String::new() };
                                let found = count(read.len(), "message");
                                status.push_str(&format!("  {}: {found}{wrong}", s.uart.read_as.label()));
                                messages = read.into_iter().map(message_box).collect();
                            }
                            (boxes.collect(), status)
                        }
                        Err(why) => (Vec::new(), format!("UART CH{}: {why}", c + 1)),
                    };
                    Lane { channel: *c, traces: vec![*c], boxes, messages, status }
                })
                .collect(),
            Reading::I2c(result) => {
                let (boxes, status) = match result {
                    Ok(items) => {
                        let boxes = items.iter().map(|i| i2c_box(i, s.decode_labels)).collect();
                        let starts = items.iter().filter(|i| i.kind == i2c::Kind::Start).count();
                        let bytes = items.iter().filter(|i| i.ack().is_some()).count();
                        let transfers = count(starts, "start");
                        (
                            boxes,
                            format!("I2C  SCL CH{}  {transfers}  {}", s.i2c.scl().index() + 1, count(bytes, "byte")),
                        )
                    }
                    Err(why) => (Vec::new(), format!("I2C: {why}")),
                };
                let traces = vec![s.i2c.scl().index(), s.i2c.sda().index()];
                vec![Lane { channel: s.i2c.sda().index(), traces, boxes, messages: Vec::new(), status }]
            }
            Reading::Spi(result) => {
                let (boxes, status) = match result {
                    Ok(d) => {
                        let boxes = d.words.iter().map(|w| {
                            let text = decode::char_text(w.value);
                            let hex = decode::hex(w.value, s.spi.bits);
                            let (top, bottom) = match s.decode_labels {
                                _ if w.short => (hex, format!("{} bit", w.bits)),
                                LabelAs::Both if text.len() != 1 => (hex, String::new()),
                                labels => labels.two_lines(hex, text),
                            };
                            Packet { t_start: w.t_start, t_end: w.t_end, top, bottom, error: w.short }
                        });
                        let short = d.words.iter().filter(|w| w.short).count();
                        let short = if short > 0 { format!(", {short} short") } else { String::new() };
                        let found = count(d.words.len(), "word");
                        let rate = fmt_si(d.rate, "Hz");
                        (boxes.collect(), format!("SPI  clock CH{} {rate}  {found}{short}", s.spi.clock().index() + 1))
                    }
                    Err(why) => (Vec::new(), format!("SPI: {why}")),
                };
                let traces = vec![s.spi.clock().index(), s.spi.data().index()];
                vec![Lane { channel: s.spi.data().index(), traces, boxes, messages: Vec::new(), status }]
            }
            Reading::Fields(f) => {
                let boxes = f.events().iter().map(|e| {
                    let (mut top, bottom) = e.label();
                    if e.name == "data" {
                        top = s.decode_labels.one_line(top, e.text());
                    }
                    Packet { t_start: e.t_start, t_end: e.t_end, top, bottom, error: e.error }
                });
                let status = match &f.result {
                    Ok((_, status)) => status.clone(),
                    Err(why) => why.clone(),
                };
                let (channel, traces) = (f.channel, f.traces.clone());
                vec![Lane { channel, traces, boxes: boxes.collect(), messages: Vec::new(), status }]
            }
        }
    }

    /// The results in time order, for the list.
    fn rows(&self, s: &Saved) -> Vec<Row> {
        match self {
            Reading::Uart(_) => decode::in_order(self.characters())
                .iter()
                .map(|(c, ch)| Row {
                    channel: *c,
                    cells: [
                        fmt_si(ch.t_start, "s"),
                        format!("CH{}", c + 1),
                        decode::hex(ch.value as u32, s.uart.data_bits),
                        decode::as_text(std::slice::from_ref(ch)),
                        ch.error.map_or("", decode::FrameError::label).to_string(),
                    ],
                    error: ch.error.is_some(),
                })
                .collect(),
            Reading::I2c(result) => result
                .iter()
                .flatten()
                .map(|i| {
                    let value = |text: String| if i.has_value() { text } else { String::new() };
                    Row {
                        channel: s.i2c.sda().index(),
                        cells: [
                            fmt_si(i.t_start, "s"),
                            i.name().to_string(),
                            value(decode::hex(i.value as u32, 8)),
                            value(decode::char_text(i.value as u32)),
                            i.ack().map_or("", |a| if a { "ack" } else { "nak" }).to_string(),
                        ],
                        error: i.kind == i2c::Kind::Broken,
                    }
                })
                .collect(),
            Reading::Spi(result) => result
                .iter()
                .flat_map(|d| &d.words)
                .map(|w| Row {
                    channel: s.spi.data().index(),
                    cells: [
                        fmt_si(w.t_start, "s"),
                        format!("CH{}", s.spi.data().index() + 1),
                        decode::hex(w.value, s.spi.bits),
                        decode::char_text(w.value),
                        if w.short { format!("{} bits only", w.bits) } else { String::new() },
                    ],
                    error: w.short,
                })
                .collect(),
            Reading::Fields(f) => f
                .events()
                .iter()
                .map(|e| Row {
                    channel: f.channel,
                    cells: [fmt_si(e.t_start, "s"), e.name.to_string(), e.hex(), e.text(), e.note.clone()],
                    error: e.error,
                })
                .collect(),
        }
    }

    /// The messages read from the characters of a serial line, in time order.
    fn messages(&self, s: &Saved) -> Vec<(usize, stack::Message)> {
        let Reading::Uart(channels) = self else { return Vec::new() };
        let mut all: Vec<(usize, stack::Message)> = channels
            .iter()
            .filter_map(|(c, r)| Some((*c, r.as_ref().ok()?)))
            .flat_map(|(c, d)| messages_of(&s.uart, d).into_iter().map(move |m| (c, m)))
            .collect();
        all.sort_by(|a, b| a.1.t_start.total_cmp(&b.1.t_start).then(a.0.cmp(&b.0)));
        all
    }

    fn characters(&self) -> Vec<(usize, &[decode::Character])> {
        match self {
            Reading::Uart(channels) => {
                channels.iter().filter_map(|(c, r)| Some((*c, r.as_ref().ok()?.characters.as_slice()))).collect()
            }
            _ => Vec::new(),
        }
    }

    fn csv(&self, s: &Saved) -> String {
        match self {
            Reading::Uart(_) => decode::to_csv(&decode::in_order(self.characters()), s.uart.data_bits),
            Reading::I2c(result) => i2c::to_csv(result.as_deref().unwrap_or_default()),
            Reading::Spi(result) => spi::to_csv(result.as_ref().map_or(&[], |d| &d.words), &s.spi),
            Reading::Fields(f) => events::to_csv(f.events()),
        }
    }

    /// Each result as a line of text to copy: a button name, a colour's channel and
    /// the text.
    fn texts(&self, s: &Saved) -> Vec<(String, usize, String)> {
        match self {
            Reading::Uart(channels) => {
                let both = channels.len() > 1;
                channels
                    .iter()
                    .filter_map(|(c, r)| {
                        let text = decode::as_text(&r.as_ref().ok()?.characters);
                        let label = if both { format!("Copy CH{} text", c + 1) } else { tr("Copy text").into() };
                        Some((label, *c, text))
                    })
                    .collect()
            }
            Reading::I2c(Ok(items)) => vec![(tr("Copy text").into(), s.i2c.sda().index(), i2c::as_text(items))],
            Reading::Spi(Ok(d)) => {
                vec![(tr("Copy text").into(), s.spi.data().index(), spi::as_text(&d.words, s.spi.bits))]
            }
            Reading::Fields(f) if f.result.is_ok() => {
                vec![(tr("Copy text").into(), f.channel, events::as_text(f.events(), f.starts))]
            }
            _ => Vec::new(),
        }
    }
}

fn messages_of(cfg: &UartSettings, d: &decode::Decoded) -> Vec<stack::Message> {
    stack::read(cfg.read_as, &d.characters, d.baud, cfg.character_bits())
}

fn message_box(m: stack::Message) -> Packet {
    Packet { t_start: m.t_start, t_end: m.t_end, top: m.name, bottom: m.content, error: m.error }
}

fn message_row((c, m): &(usize, stack::Message)) -> Row {
    let cells = [fmt_si(m.t_start, "s"), format!("CH{}", c + 1), m.name.clone(), m.content.clone(), m.note.clone()];
    Row { channel: *c, cells, error: m.error }
}

fn i2c_box(i: &i2c::Item, labels: LabelAs) -> Packet {
    use i2c::Kind;
    let (top, bottom) = match i.kind {
        Kind::Start => ("S".into(), String::new()),
        Kind::Restart => ("Sr".into(), String::new()),
        Kind::Stop => ("P".into(), String::new()),
        Kind::Broken => ("?".into(), String::new()),
        Kind::Address { read, ack } => {
            (format!("{} {:02X}", if read { "R" } else { "W" }, i.value), if ack { "ack" } else { "nak" }.into())
        }
        Kind::Data { ack } => {
            let value = labels.one_line(format!("{:02X}", i.value), decode::char_text(i.value as u32));
            (value, if ack { "ack" } else { "nak" }.into())
        }
    };
    Packet { t_start: i.t_start, t_end: i.t_end, top, bottom, error: i.kind == Kind::Broken }
}

/// A threshold value, shown in the unit of its channel.
fn value<'a>(v: &'a mut f64, step: f64, unit: &'static str) -> egui::DragValue<'a> {
    egui::DragValue::new(v).speed(step).custom_formatter(move |v, _| fmt_si(v, unit))
}

impl OscApp {
    /// The visible part of a channel, and the time of its first sample.
    fn visible(&self, c: usize) -> Option<(&[f32], f64, &Frame)> {
        let f = self.frame.as_deref()?;
        let d = f.ch[c].as_ref()?;
        let (tl, t_right) = self.view_times();
        let r = f.range(tl, t_right, d.len());
        let t0 = f.t0 + r.start as f64 * f.dt;
        Some((&d[r], t0, f))
    }

    /// The visible part of a channel as logic levels.
    pub(super) fn logic(&self, c: usize) -> Option<decode::Logic> {
        let (d, _, f) = self.visible(c)?;
        decode::digitize(d, &self.s.logic[c], crate::analysis::min_swing(&f.settings, c))
    }

    /// The visible part of the chosen channels, decoded as serial data. Empty while
    /// nothing has been captured.
    pub(super) fn decoded_uart(&self) -> Vec<Channel> {
        if self.frame.is_none() {
            return Vec::new();
        }
        self.serial_channels(&self.s.uart)
    }

    /// The channels of a serial line decoded, each by itself or as the two ends of one
    /// wire.
    fn serial_channels(&self, cfg: &UartSettings) -> Vec<Channel> {
        let ends = (cfg.channel == Wires::Split).then(|| self.split_ends(cfg.pair));
        let channels = cfg.channels().into_iter().enumerate();
        channels
            .map(|(at, c)| {
                let logic = match &ends {
                    Some(Ok((split, t0, dt))) => {
                        let logic = &split.ends[at];
                        return (c, decode::decode_uart(logic, *t0, *dt, cfg));
                    }
                    Some(Err(why)) => Err(*why),
                    None => self.channel_logic(Chan::of(c)),
                };
                (c, logic.and_then(|(logic, t0, dt)| decode::decode_uart(&logic, t0, dt, cfg)))
            })
            .collect()
    }

    /// What each end of a one-wire link sends, with the time of the first sample and
    /// between two. The threshold is that of the first end's channel.
    fn split_ends(&self, pair: Pair) -> Result<(split::Split, f64, f64), &'static str> {
        let [x, y] = pair.both();
        if let Some(why) = self.no_such_channel(x).or_else(|| self.no_such_channel(y)) {
            return Err(why);
        }
        let (a, t0, f) = self.visible(x.index()).ok_or_else(|| is_off(x))?;
        let (b, ..) = self.visible(y.index()).ok_or_else(|| is_off(y))?;
        let least = crate::analysis::min_swing(&f.settings, x.index());
        Ok((split::split(a, b, &self.s.logic[x], least)?, t0, f.dt))
    }

    /// Whether the decoder in use reads a one-wire link from both ends.
    fn splits(&self) -> Option<Pair> {
        match self.s.protocol {
            Protocol::Uart => (self.s.uart.channel == Wires::Split).then_some(self.s.uart.pair),
            Protocol::KLine => (self.s.kline.channel == Wires::Split).then_some(self.s.kline.pair),
            _ => None,
        }
    }

    /// An encoder's turns, with the count and speed in the status line.
    fn read_quadrature(&self) -> Reading {
        let q = self.s.quadrature;
        let [a, b] = q.lines.indices();
        let result = self
            .bus_logic(q.lines.both())
            .and_then(|([la, lb], t0, dt)| quadrature::decode(&la, &lb, t0, dt, &q))
            .map(|d| {
                let way = if d.forward { "forward" } else { "reverse" };
                let mut status = format!("Quadrature  A CH{}  count {:+}  {way}", a + 1, d.count);
                if let Some(rate) = d.rate {
                    status.push_str(&format!("  {}", fmt_si(rate, "counts/s")));
                    if let Some(rpm) = quadrature::rpm(rate, q.per_turn) {
                        status.push_str(&format!("  {rpm:.1} rpm"));
                    }
                }
                (d.events, status)
            })
            .map_err(|why| format!("Quadrature: {why}"));
        Reading::Fields(Fields { channel: a, traces: vec![a, b], starts: "forward|reverse|missed", result })
    }

    /// The characters of a magnetic stripe.
    fn read_stripe(&self) -> Reading {
        let m = self.s.magstripe;
        let c = m.channel;
        let result = (|| {
            if let Some(why) = self.no_such_channel(c) {
                return Err(why);
            }
            let (d, t0, f) = self.visible(c.index()).ok_or("channel is off")?;
            let changes = if m.head {
                magstripe::peaks(d, magstripe::least_swing(d).ok_or("no signal")?)
            } else {
                magstripe::edges(&self.logic(c.index()).ok_or("no signal")?.levels)
            };
            magstripe::decode(&changes, t0, f.dt)
        })();
        let name = result.as_ref().map_or("Stripe".to_string(), |d| format!("Stripe {}", d.what));
        self.fields(c.index(), vec![c.index()], &name, "start", result.map(|d| (d.events, None)))
    }

    /// The K-line's messages, of one channel or of both ends in turn.
    fn read_kline(&self) -> Reading {
        let k = self.s.kline;
        let cfg = UartSettings { channel: k.channel, pair: k.pair, baud: k.baud, ..UartSettings::default() };
        let read = self.serial_channels(&cfg);
        let mut bytes = Vec::new();
        let mut rate = 0.0;
        let mut problem = None;
        for (c, result) in &read {
            match result {
                Ok(d) => {
                    rate = d.baud;
                    let from = (k.channel == Wires::Split).then_some(*c);
                    bytes.extend(d.characters.iter().map(|&ch| kline::Sent { from, ch }));
                }
                Err(why) => problem = Some(*why),
            }
        }
        bytes.sort_by(|a, b| a.ch.t_start.total_cmp(&b.ch.t_start));
        // An end that sent nothing on screen is no fault.
        let result = match problem.filter(|_| bytes.is_empty()) {
            Some(why) => Err(why),
            None => Ok((kline::read(&bytes), Some((rate, "baud".into())))),
        };
        let channel = cfg.channels()[0];
        let traces = cfg.channels().to_vec();
        self.fields(channel, traces, "K-line", "format", result)
    }

    /// Why a chosen channel cannot be read, when the scope has not got it. The choice
    /// is kept for a scope that has.
    fn no_such_channel(&self, c: Chan) -> Option<&'static str> {
        (c.index() >= self.st().channels()).then_some(match c.index() {
            2 => "this scope has no CH3",
            _ => "this scope has no CH4",
        })
    }

    /// A channel as logic levels, with the time of the first and between two.
    fn channel_logic(&self, c: Chan) -> Result<(decode::Logic, f64, f64), &'static str> {
        if let Some(why) = self.no_such_channel(c) {
            return Err(why);
        }
        let c = c.index();
        let (_, t0, f) = self.visible(c).ok_or_else(|| is_off(Chan::of(c)))?;
        Ok((self.logic(c).ok_or("no signal")?, t0, f.dt))
    }

    /// Both channels of a clocked bus: the clock first, then the data.
    fn bus_logic(&self, channels: [Chan; 2]) -> Result<([decode::Logic; 2], f64, f64), &'static str> {
        let (clock, t0, dt) = self.channel_logic(channels[0])?;
        let (data, _, _) = self.channel_logic(channels[1])?;
        Ok(([clock, data], t0, dt))
    }

    /// Whether the bytes of the bus are read as a PN532's frames.
    fn pn532(&self) -> bool {
        self.s.pn532 && matches!(self.s.protocol, Protocol::Uart | Protocol::I2c | Protocol::Spi)
    }

    fn reading(&self) -> Reading {
        let read = self.bus_reading();
        if !self.pn532() {
            return read;
        }
        let byte = |t_start, t_end, value| pn532::Byte { t_start, t_end, value };
        let (mut bytes, channel, traces, why): (Vec<pn532::Byte>, usize, Vec<usize>, _) = match &read {
            Reading::Uart(channels) => {
                let all = read.characters();
                let bytes = all.iter().flat_map(|(_, list)| list.iter());
                let bytes = bytes.map(|c| byte(c.t_start, c.t_end, c.value as u8)).collect();
                let traces: Vec<usize> = channels.iter().map(|c| c.0).collect();
                let why = channels
                    .iter()
                    .all(|c| c.1.is_err())
                    .then(|| channels.first().and_then(|c| c.1.as_ref().err().copied()));
                (bytes, traces.first().copied().unwrap_or(0), traces, why.flatten())
            }
            Reading::I2c(result) => {
                let items = result.iter().flatten().filter(|i| matches!(i.kind, i2c::Kind::Data { .. }));
                let bytes = items.map(|i| byte(i.t_start, i.t_end, i.value)).collect();
                (
                    bytes,
                    self.s.i2c.sda().index(),
                    vec![self.s.i2c.scl().index(), self.s.i2c.sda().index()],
                    result.as_ref().err().copied(),
                )
            }
            Reading::Spi(result) => {
                let words = result.iter().flat_map(|d| &d.words).filter(|w| !w.short);
                let bytes = words.map(|w| byte(w.t_start, w.t_end, w.value as u8)).collect();
                (
                    bytes,
                    self.s.spi.data().index(),
                    vec![self.s.spi.clock().index(), self.s.spi.data().index()],
                    result.as_ref().err().copied(),
                )
            }
            Reading::Fields(_) => return read,
        };
        bytes.sort_by(|a, b| a.t_start.total_cmp(&b.t_start));
        let result = match why {
            Some(why) => Err(why),
            None => Ok((pn532::read(&bytes), None)),
        };
        self.fields(channel, traces, "PN532", "frame|ACK frame|NACK frame", result)
    }

    /// What the chosen protocol's own decoder reads.
    fn bus_reading(&self) -> Reading {
        match self.s.protocol {
            Protocol::Uart => Reading::Uart(self.decoded_uart()),
            Protocol::I2c => Reading::I2c(
                self.bus_logic([self.s.i2c.scl(), self.s.i2c.sda()])
                    .and_then(|([scl, sda], t0, dt)| i2c::decode(&scl, &sda, t0, dt)),
            ),
            Protocol::Spi => Reading::Spi(
                self.bus_logic([self.s.spi.clock(), self.s.spi.data()])
                    .and_then(|([clock, data], t0, dt)| spi::decode(&clock, &data, t0, dt, &self.s.spi)),
            ),
            Protocol::Can => {
                let c = self.s.can.channel;
                let result = self.channel_logic(c).and_then(|(l, t0, dt)| can::decode(&l, t0, dt, &self.s.can));
                let unit = |d: &can::Decoded| match d.data_rate {
                    Some(fast) => format!("bit/s, data {fast:.0} bit/s"),
                    None => "bit/s".to_string(),
                };
                let result = result.map(|d| {
                    let rate = Some((d.rate, unit(&d)));
                    (d.events, rate)
                });
                self.fields(c.index(), vec![c.index()], "CAN", "identifier", result)
            }
            Protocol::Lin => {
                let c = self.s.lin.channel;
                let result = self.channel_logic(c).and_then(|(l, t0, dt)| lin::decode(&l, t0, dt, &self.s.lin));
                self.fields(
                    c.index(),
                    vec![c.index()],
                    "LIN",
                    "break",
                    result.map(|d| (d.events, Some((d.baud, "baud".into())))),
                )
            }
            Protocol::OneWire => {
                let c = self.s.onewire.channel;
                let result = self.channel_logic(c).and_then(|(l, t0, dt)| crate::decode::onewire::decode(&l, t0, dt));
                self.fields(c.index(), vec![c.index()], "1-Wire", "reset", result.map(|events| (events, None)))
            }
            Protocol::KLine => self.read_kline(),
            Protocol::Smartcard => {
                let c = self.s.smartcard.channel;
                let result = self.channel_logic(c).and_then(|(l, t0, dt)| smartcard::decode(&l, t0, dt));
                let result = result.map(|d| (d.events, Some((d.rate, "bit/s".into()))));
                self.fields(c.index(), vec![c.index()], "Smartcard", "ATR|PPS|CLA", result)
            }
            Protocol::Usb => {
                let u = self.s.usb;
                let result =
                    self.bus_logic([u.dp(), u.dm()]).and_then(|([dp, dm], t0, dt)| usb::decode(&dp, &dm, t0, dt, &u));
                self.fields(
                    u.dp().index(),
                    vec![u.dp().index(), u.dm().index()],
                    "USB",
                    "PID",
                    result.map(|events| (events, None)),
                )
            }
            Protocol::Infrared => {
                let c = self.s.infrared.channel;
                let result = self.channel_logic(c).and_then(|(l, t0, dt)| infrared::decode(&l, t0, dt));
                let starts = "NEC|Samsung|Sony|RC-5|repeat|unknown code";
                self.fields(c.index(), vec![c.index()], "Infrared", starts, result.map(|events| (events, None)))
            }
            Protocol::MagStripe => self.read_stripe(),
            Protocol::Quadrature => self.read_quadrature(),
            Protocol::Ps2 => {
                let p = self.s.ps2;
                let result = self
                    .bus_logic([p.clock(), p.data()])
                    .and_then(|([clock, data], t0, dt)| ps2::decode(&clock, &data, t0, dt));
                let traces = vec![p.clock().index(), p.data().index()];
                self.fields(p.data().index(), traces, "PS/2", "data|host", result.map(|events| (events, None)))
            }
            Protocol::Wiegand => {
                let w = self.s.wiegand;
                let result =
                    self.bus_logic([w.d0(), w.d1()]).and_then(|([d0, d1], t0, dt)| wiegand::decode(&d0, &d1, t0, dt));
                let traces = vec![w.d0().index(), w.d1().index()];
                self.fields(w.d0().index(), traces, "Wiegand", "facility|bits", result.map(|events| (events, None)))
            }
        }
    }

    /// The reading of a packet protocol, with its status line.
    #[allow(clippy::type_complexity)]
    fn fields(
        &self,
        channel: usize,
        traces: Vec<usize>,
        name: &str,
        starts: &'static str,
        result: Result<(Vec<events::Event>, Option<(f64, String)>), &'static str>,
    ) -> Reading {
        let on = format!("{name} CH{}", channel + 1);
        let result = match result {
            Ok((events, rate)) => {
                let rate = rate.map_or(String::new(), |(r, unit)| format!("  {r:.0} {unit}"));
                let frames = events.iter().filter(|e| events::begins(e.name, starts)).count();
                let errors = events.iter().filter(|e| e.error).count();
                let errors = if errors > 0 { format!(", {errors} errors") } else { String::new() };
                let what = if starts == "reset" { "reset" } else { "frame" };
                let status = format!("{on}{rate}  {}{errors}", count(frames, what));
                Ok((events, status))
            }
            Err(why) => Err(format!("{on}: {why}")),
        };
        Reading::Fields(Fields { channel, traces, starts, result })
    }

    /// The decoded results as the lines offered for copying.
    #[cfg(test)]
    pub(super) fn decoded_text(&self) -> Vec<String> {
        self.reading().texts(&self.s).into_iter().map(|t| t.2).collect()
    }

    /// The logic traces and thresholds, and a box for everything decoded along the
    /// bottom of the screen.
    pub(super) fn decode_annotations(&self, ui: &Ui, painter: &egui::Painter, panes: &[Pane]) {
        let st = *self.st();
        let (tl, t_right) = self.view_times();
        let colours = self.screen_colours();
        let pal = self.screen_pal();
        if self.frame.is_none() {
            return;
        }
        let mut lanes = self.reading().lanes(&self.s);
        // Of a split link the traces are what each end sends.
        let pair = self.splits();
        let ends = pair.and_then(|p| self.split_ends(p).ok());
        if let (Some((split, ..)), Some(lane)) = (&ends, lanes.last_mut())
            && split.unclear > 0
        {
            lane.status.push_str(&format!(", {} stretches from neither end clearly", split.unclear));
        }
        let read_from = |c: usize| match &ends {
            Some((split, ..)) => {
                let second = pair.is_some_and(|p| p.b().index() == c);
                let end = &split.ends[second as usize];
                Some(decode::Logic { levels: end.levels.clone(), level: end.level, hysteresis: end.hysteresis })
            }
            None => self.logic(c),
        };
        if self.s.logic_trace {
            for &c in lanes.iter().flat_map(|l| &l.traces) {
                if let (true, Some(logic)) = (st.ch[c].on, read_from(c)) {
                    let pane = &panes[panes::of_channel(panes, c)];
                    let plot = pane.plot;
                    let half = logic.hysteresis / 2.0;
                    for v in [logic.level - half, logic.level + half] {
                        let y = plot.center().y - ((v / st.ch[c].vdiv() + st.ch[c].offset_div) as f32) * pane.div_h();
                        let ends = [pos2(plot.left(), y), pos2(plot.right(), y)];
                        let stroke = Stroke::new(1.0, colours.ch(c).gamma_multiply(0.6));
                        painter.with_clip_rect(plot).add(egui::Shape::dashed_line(&ends, stroke, 3.0, 5.0));
                    }
                }
            }
        }
        // A lane goes in the pane of its channel.
        for (p, pane) in panes.iter().enumerate() {
            let plot = pane.plot;
            let painter = &painter.with_clip_rect(plot);
            let t_to_x = |t: f64| plot.left() + ((t - tl) / (t_right - tl)) as f32 * plot.width();
            let here: Vec<_> = lanes.iter().filter(|l| panes::of_channel(panes, l.channel) == p).collect();
            // From the bottom up: the status lines, then the lanes, with CH1 above CH2.
            let mut bottom = plot.bottom() - 12.0 - STATUS_HEIGHT * here.len() as f32;
            for lane in here.iter().rev() {
                boxes(painter, pal, &lane.boxes, bottom, colours.ch(lane.channel), &t_to_x, false);
                bottom -= BOX_HEIGHT + 4.0;
                if !lane.messages.is_empty() {
                    boxes(painter, pal, &lane.messages, bottom, colours.ch(lane.channel), &t_to_x, true);
                    bottom -= BOX_HEIGHT + 4.0;
                }
                if !self.s.logic_trace {
                    continue;
                }
                // The clock above the data.
                for &c in lane.traces.iter().rev() {
                    if let (Some(logic), Some((_, t0, f))) = (read_from(c), self.visible(c)) {
                        let x = |i: f64| t_to_x(t0 + i * f.dt);
                        logic_trace(painter, pal, plot, &logic.levels, bottom, colours.ch(c), &x);
                        bottom -= LOGIC_HEIGHT + 8.0;
                    }
                }
            }
            for (k, lane) in here.iter().rev().enumerate() {
                let at = pos2(plot.left() + 28.0, plot.bottom() - 8.0 - STATUS_HEIGHT * k as f32);
                let name = format!("screen/decode-{}-{k}", lane.channel);
                let place = Movable { places: &self.s.text_at, graph: plot, name: &name };
                pal.movable_box(ui, painter, place, (at, Align2::LEFT_BOTTOM), &lane.status, colours.ch(lane.channel));
            }
        }
    }

    pub(super) fn decoded_window(&mut self, ctx: &egui::Context) {
        if !self.s.decode_on {
            return;
        }
        tool_window("Decoded list").default_size([380.0, 360.0]).show(
            self,
            ctx,
            |app| &mut app.open.decoded,
            Self::decoded_body,
        );
    }

    fn decoded_body(&mut self, ui: &mut Ui) {
        let colours = self.ui_colours();
        contents(ui, |ui| {
            let reading = self.reading();
            let stacked = matches!(reading, Reading::Uart(_)) && self.s.uart.read_as != ReadAs::Bytes;
            let messages = stacked && !self.s.list_bytes;
            let heads = match () {
                _ if messages => stack::LIST_HEADS.map(tr),
                _ if self.pn532() => events::LIST_HEADS,
                _ => list_heads(self.s.protocol),
            };
            let read = if messages { reading.messages(&self.s) } else { Vec::new() };
            let rows = if messages { read.iter().map(message_row).collect::<Vec<_>>() } else { reading.rows(&self.s) };
            let mut save = false;
            ui_kit::group(ui, self.ui_pal(), |ui| {
                if stacked {
                    let shown = [(false, RichText::new(tr("Messages"))), (true, RichText::new(tr("Bytes")))];
                    ui_kit::segmented(ui, self.ui_pal(), &mut self.s.list_bytes, &shown);
                }
                ui.horizontal(|ui| {
                    let any = !rows.is_empty();
                    if ui
                        .add_enabled(any, egui::Button::new(tr("Copy")))
                        .on_hover_text(tr("As tab-separated text"))
                        .clicked()
                    {
                        let lines: Vec<String> =
                            std::iter::once(heads.join("\t")).chain(rows.iter().map(|r| r.cells.join("\t"))).collect();
                        ui.ctx().copy_text(lines.join("\n"));
                    }
                    save = ui.add_enabled(any, egui::Button::new(tr("Save CSV…"))).clicked();
                    ui.label(RichText::new(count(rows.len(), "line")).weak());
                })
            });
            if save {
                // Made before the dialog opens: what was on screen when asked.
                let csv = if messages { stack::to_csv(&read) } else { reading.csv(&self.s) };
                self.save_text(csv, "decoded.csv");
            }
            for lane in reading.lanes(&self.s) {
                if rows.iter().all(|r| r.channel != lane.channel) {
                    ui.label(RichText::new(lane.status).color(colours.ch(lane.channel)));
                }
            }
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                egui::Grid::new("decoded").num_columns(5).striped(true).spacing([14.0, 3.0]).show(ui, |ui| {
                    for head in heads {
                        ui.label(RichText::new(head).weak());
                    }
                    ui.end_row();
                    for row in &rows {
                        let colour = if row.error { self.ui_pal().overload } else { colours.ch(row.channel) };
                        for cell in &row.cells {
                            ui.label(RichText::new(cell).monospace().color(colour));
                        }
                        ui.end_row();
                    }
                });
            });
        });
    }

    /// Controls for the logic threshold of a channel.
    fn threshold_rows(&mut self, ui: &mut Ui, c: usize) {
        let colours = self.ui_colours();
        let unit = self.st().ch[c].unit();
        let step = self.st().ch[c].vdiv() / 50.0;
        let now = self.logic(c);
        let swing = self.frame.as_ref().map_or(0.0, |f| crate::analysis::min_swing(&f.settings, c));
        let pal = self.ui_pal();
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("CH{} threshold", c + 1)).size(12.5).color(colours.ch(c)));
            let th = &mut self.s.logic[c];
            let mut manual = th.manual;
            let kinds = [(false, RichText::new(tr("Auto"))), (true, RichText::new(tr("Manual")))];
            let hints = [tr("Half way between the signal's two levels"), ""];
            if ui_kit::choose(ui, pal, ("threshold", c), &mut manual, &kinds, &hints) {
                // Start from where the automatic threshold is now.
                if let Some(l) = now.as_ref().filter(|_| manual) {
                    (th.level, th.hysteresis) = (l.level, l.hysteresis);
                }
                th.manual = manual;
            }
        });
        let th = &mut self.s.logic[c];
        if th.manual {
            let column = ui_kit::column(ui, &[tr("Level"), tr("Hysteresis")]);
            ui_kit::line(ui, pal, column, tr("Level"), |ui| {
                ui_kit::value_box(ui, 80.0, value(&mut th.level, step, unit));
            });
            ui_kit::line(ui, pal, column, tr("Hysteresis"), |ui| {
                ui_kit::value_box(ui, 80.0, value(&mut th.hysteresis, step, unit).range(0.0..=f64::MAX));
            });
        } else {
            let text = match now {
                Some(l) => format!("{}, hysteresis {}", fmt_steady(l.level, unit), fmt_steady(l.hysteresis, unit)),
                None if swing > 0.0 => "no signal".into(),
                None => "--".into(),
            };
            ui.label(RichText::new(text).monospace().weak().small());
        }
    }

    /// The decoder the trigger or the search goes by: its name, and the way to where
    /// it is picked.
    pub(super) fn decoder_in_use(&mut self, ui: &mut Ui) {
        ui.label(tr(self.s.protocol.label()));
        if ui
            .small_button(tr("Decode settings"))
            .on_hover_text(tr("The decoder, its channels, bit rate and thresholds"))
            .clicked()
        {
            (self.open.decode, self.s.decode_on) = (true, true);
            // The button may be in a window of its own: the settings are in the main one.
            ui.ctx().send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Focus);
        }
    }

    pub(super) fn decode_rows(&mut self, ui: &mut Ui) {
        let colours = self.ui_colours();
        let pal = self.ui_pal();
        {
            ui_kit::toggle_row(ui, pal, &mut self.s.decode_on, tr("Decode"));
            let mut i = Protocol::ALL.iter().position(|&p| p == self.s.protocol).unwrap_or(0);
            ui_kit::select(ui, "protocol", ui.available_width(), &mut i, Protocol::ALL.len(), |i| {
                tr(Protocol::ALL[i].label()).to_string()
            });
            self.s.protocol = Protocol::ALL[i];
            // The decoder is also the trigger's and the search's: picked here whether
            // it is shown or not.
            if !self.s.decode_on {
                return;
            }
            let column = name_column(ui);
            let count = self.st().channels();
            let channels: Vec<usize> = match self.s.protocol {
                Protocol::Uart => {
                    self.uart_rows(ui);
                    if self.s.uart.channel == Wires::Split {
                        // One threshold for the wire.
                        vec![self.s.uart.pair.a().index()]
                    } else {
                        self.s.uart.channels()
                    }
                }
                Protocol::I2c => {
                    let lines = &mut self.s.i2c.lines;
                    pair_choice(ui, pal, colours, count, [tr("Clock (SCL)"), tr("Data (SDA)")], lines);
                    lines.indices().to_vec()
                }
                Protocol::Spi => {
                    self.spi_rows(ui);
                    self.s.spi.lines.indices().to_vec()
                }
                Protocol::Can => {
                    let c = &mut self.s.can;
                    channel_choice(ui, pal, colours, count, tr("Channel"), &mut c.channel);
                    rate_choice(ui, pal, "can_rate", tr("Bit rate"), &mut c.rate, &can::RATES);
                    rate_choice(ui, pal, "can_fd_rate", tr("FD data rate"), &mut c.fd_rate, &can::FD_RATES);
                    ui_kit::line(ui, pal, column, tr("Read at"), |ui| {
                        let percent = |v| egui::DragValue::new(v).speed(0.2).range(can::SAMPLE_POINTS).suffix(" %");
                        ui_kit::value_box(ui, 56.0, percent(&mut c.sample))
                            .on_hover_text(tr("Where in a bit it is read: the sample point"));
                        ui_kit::value_box(ui, 56.0, percent(&mut c.fd_sample))
                            .on_hover_text(tr("The sample point of an FD frame's fast data"));
                    });
                    ui_kit::line(ui, pal, column, tr("Dominant"), |ui| {
                        let levels = [(false, RichText::new(tr("Low"))), (true, RichText::new(tr("High")))];
                        let hints = [tr("A transceiver's receive line, or CAN_L"), tr("The CAN_H line")];
                        ui_kit::choose(ui, pal, "dominant", &mut c.dominant_high, &levels, &hints);
                    });
                    vec![c.channel.index()]
                }
                Protocol::Lin => {
                    let l = &mut self.s.lin;
                    channel_choice(ui, pal, colours, count, tr("Channel"), &mut l.channel);
                    rate_choice(ui, pal, "lin_rate", tr("Baud rate"), &mut l.baud, &lin::RATES);
                    vec![l.channel.index()]
                }
                Protocol::KLine => {
                    let k = &mut self.s.kline;
                    ui_kit::line(ui, pal, column, tr("Channel"), |ui| {
                        let chosen = match k.channel {
                            Wires::One(c) => c.index(),
                            _ => 0,
                        };
                        let mut channels = one_wire(colours, count, chosen);
                        channels.push((Wires::Split, RichText::new(tr("Both ends"))));
                        let mut hints = vec![""; channels.len()];
                        hints[channels.len() - 1] = tr(SPLIT_HINT);
                        ui_kit::choose(ui, pal, "kline channel", &mut k.channel, &channels, &hints);
                    });
                    if k.channel == Wires::Split {
                        pair_choice(ui, pal, colours, count, [tr("First end"), tr("Second end")], &mut k.pair);
                    }
                    rate_choice(ui, pal, "kline_rate", tr("Baud rate"), &mut k.baud, &kline::RATES);
                    if k.channel == Wires::Split { vec![k.pair.a().index()] } else { k.channel.channels(k.pair) }
                }
                Protocol::Smartcard => {
                    let c = &mut self.s.smartcard.channel;
                    channel_choice(ui, pal, colours, count, tr("I/O line"), c);
                    ui.label(RichText::new(tr(CARD_HINT)).weak().small());
                    vec![self.s.smartcard.channel.index()]
                }
                Protocol::Usb => {
                    let u = &mut self.s.usb;
                    pair_choice(ui, pal, colours, count, ["D+", "D−"], &mut u.lines);
                    let speeds = [(false, RichText::new(tr("Full speed"))), (true, RichText::new(tr("Low speed")))];
                    let hints = [tr("12 Mbit/s: 500 ns/div to 5 µs/div, ×10 probes"), "1.5 Mbit/s"];
                    ui_kit::choose(ui, pal, "usb speed", &mut u.low_speed, &speeds, &hints);
                    u.lines.indices().to_vec()
                }
                Protocol::Infrared => {
                    let c = &mut self.s.infrared.channel;
                    channel_choice(ui, pal, colours, count, tr("Channel"), c);
                    ui.label(RichText::new(tr(INFRARED_HINT)).weak().small());
                    vec![self.s.infrared.channel.index()]
                }
                Protocol::MagStripe => {
                    let m = &mut self.s.magstripe;
                    channel_choice(ui, pal, colours, count, tr("Channel"), &mut m.channel);
                    let kinds = [(false, RichText::new(tr("Logic signal"))), (true, RichText::new(tr("Read head")))];
                    let hints = [
                        tr("The output of a head amplifier: the level changes at each flux change"),
                        tr("The head itself: a peak at each flux change"),
                    ];
                    ui_kit::choose(ui, pal, "stripe head", &mut m.head, &kinds, &hints);
                    if m.head { Vec::new() } else { vec![m.channel.index()] }
                }
                Protocol::Quadrature => {
                    let q = &mut self.s.quadrature;
                    pair_choice(ui, pal, colours, count, [tr("Line A"), tr("Line B")], &mut q.lines);
                    ui_kit::line(ui, pal, column, tr("Pulses per turn"), |ui| {
                        let turns = egui::DragValue::new(&mut q.per_turn)
                            .range(0..=100_000)
                            .custom_formatter(|v, _| if v > 0.0 { format!("{v:.0}") } else { "--".into() });
                        ui_kit::value_box(ui, 80.0, turns)
                            .on_hover_text(tr("Of one line, to give the speed in rpm; -- when not known"));
                    });
                    q.lines.indices().to_vec()
                }
                Protocol::Ps2 => {
                    let lines = &mut self.s.ps2.lines;
                    pair_choice(ui, pal, colours, count, [tr("Clock"), tr("Data")], lines);
                    lines.indices().to_vec()
                }
                Protocol::Wiegand => {
                    let lines = &mut self.s.wiegand.lines;
                    pair_choice(ui, pal, colours, count, ["D0", "D1"], lines);
                    lines.indices().to_vec()
                }
                Protocol::OneWire => {
                    let w = &mut self.s.onewire;
                    channel_choice(ui, pal, colours, count, tr("Channel"), &mut w.channel);
                    vec![w.channel.index()]
                }
            };
            if matches!(self.s.protocol, Protocol::Uart | Protocol::I2c | Protocol::Spi) {
                ui_kit::toggle_row(ui, pal, &mut self.s.pn532, tr("Read as PN532 frames"))
                    .on_hover_text(tr(PN532_HINT));
            }
            for c in channels {
                self.threshold_rows(ui, c);
            }
            let column = name_column(ui);
            ui_kit::line(ui, pal, column, tr("Labels"), |ui| {
                let shown = LabelAs::ALL.map(|l| (l, RichText::new(tr(l.label()))));
                let hints = [tr("The value in hexadecimal"), tr("The character, where it is one"), tr("Both")];
                ui_kit::choose(ui, pal, "decode labels", &mut self.s.decode_labels, &shown, &hints);
            });
            ui_kit::toggle_row(ui, pal, &mut self.s.logic_trace, tr("Show logic trace"))
                .on_hover_text(tr("The levels the decoder reads, with its thresholds as dashed lines"));
            ui_kit::chip(ui, pal, &mut self.open.decoded, tr("List"))
                .on_hover_text(tr("Everything decoded, with its time; can be copied or saved to a file"));
            for (label, c, text) in self.reading().texts(&self.s) {
                if ui.add_enabled(!text.is_empty(), egui::Button::new(label)).clicked() {
                    ui.ctx().copy_text(text.clone());
                }
                ui.add(egui::Label::new(RichText::new(text).monospace().small().color(colours.ch(c))).wrap());
            }
            ui.label(RichText::new(tr("Decodes what is on screen. Stop to read it at leisure.")).weak().small());
        }
    }

    fn uart_rows(&mut self, ui: &mut Ui) {
        let colours = self.ui_colours();
        let pal = self.ui_pal();
        let count = self.st().channels();
        let u = &mut self.s.uart;
        let column = name_column(ui);
        ui_kit::line(ui, pal, column, tr("Channel"), |ui| {
            let chosen = match u.channel {
                Wires::One(c) => c.index(),
                _ => 0,
            };
            let mut channels = one_wire(colours, count, chosen);
            let both = channels.len();
            channels.push((Wires::Both, RichText::new(tr("Both"))));
            channels.push((Wires::Split, RichText::new(tr("One wire"))));
            let mut hints = vec![""; channels.len()];
            hints[both] = tr("Two lines in the same format, such as send and receive");
            hints[both + 1] = tr(SPLIT_HINT);
            ui_kit::choose(ui, pal, "uart channel", &mut u.channel, &channels, &hints);
        });
        match u.channel {
            Wires::Both => pair_choice(ui, pal, colours, count, [tr("First line"), tr("Second line")], &mut u.pair),
            Wires::Split => pair_choice(ui, pal, colours, count, [tr("First end"), tr("Second end")], &mut u.pair),
            Wires::One(_) => {}
        }
        ui_kit::line(ui, pal, column, tr("Baud rate"), |ui| {
            let name = |b: &u32| if *b == 0 { tr("Automatic").into() } else { b.to_string() };
            let all: Vec<u32> = std::iter::once(0).chain(decode::BAUD_RATES).collect();
            ui_kit::pick(ui, "baud", ui.available_width().min(120.0), &mut u.baud, &all, name);
        });
        ui_kit::line(ui, pal, column, tr("Data bits"), |ui| {
            let bits = [5, 6, 7, 8, 9].map(|b| (b, RichText::new(b.to_string())));
            ui_kit::choose(ui, pal, "data bits", &mut u.data_bits, &bits, &[]);
        });
        ui_kit::line(ui, pal, column, tr("Parity"), |ui| {
            let parities = [
                (Parity::None, RichText::new(tr("None"))),
                (Parity::Even, RichText::new(tr("Even"))),
                (Parity::Odd, RichText::new(tr("Odd"))),
            ];
            ui_kit::choose(ui, pal, "parity", &mut u.parity, &parities, &[]);
        });
        ui_kit::line(ui, pal, column, tr("Stop bits"), |ui| {
            let bits = [(1, RichText::new("1")), (2, RichText::new("2"))];
            ui_kit::choose(ui, pal, "stop bits", &mut u.stop_bits, &bits, &[]);
        });
        ui_kit::line(ui, pal, column, tr("Bit order"), |ui| {
            let orders = [(false, RichText::new(tr("LSB first"))), (true, RichText::new(tr("MSB first")))];
            ui_kit::choose(ui, pal, "bit order", &mut u.msb_first, &orders, &[tr("The usual order"), ""]);
        });
        ui_kit::line(ui, pal, column, tr("Idle level"), |ui| {
            let levels = [(false, RichText::new(tr("High"))), (true, RichText::new(tr("Low")))];
            let hints = [tr("Logic-level serial"), tr("RS-232 levels")];
            ui_kit::choose(ui, pal, "idle level", &mut u.inverted, &levels, &hints);
        });
        ui_kit::line(ui, pal, column, tr("Read as"), |ui| {
            let mut kind = u.read_as;
            let name = |k: &ReadAs| tr(k.label()).to_string();
            ui_kit::pick(ui, "read as", ui.available_width().min(140.0), &mut kind, &ReadAs::ALL, name);
            if kind != u.read_as {
                u.read_as(kind);
            }
        });
    }

    fn spi_rows(&mut self, ui: &mut Ui) {
        let colours = self.ui_colours();
        let pal = self.ui_pal();
        let step = self.st().tdiv() / 100.0;
        let count = self.st().channels();
        let s = &mut self.s.spi;
        let words = [tr("Clock"), tr("Data"), tr("Read on"), tr("Bit order"), tr("Word length"), tr("Pause")];
        let column = ui_kit::column(ui, &words);
        pair_lines(ui, pal, colours, (column, count), [tr("Clock"), tr("Data")], &mut s.lines);
        ui_kit::line(ui, pal, column, tr("Read on"), |ui| {
            let edges = [(false, RichText::new(tr("↑ Rising"))), (true, RichText::new(tr("↓ Falling")))];
            let hints = [tr("SPI modes 0 and 3"), tr("SPI modes 1 and 2")];
            ui_kit::choose(ui, pal, "spi edge", &mut s.falling, &edges, &hints);
        });
        ui_kit::line(ui, pal, column, tr("Bit order"), |ui| {
            let orders = [(true, RichText::new(tr("MSB first"))), (false, RichText::new(tr("LSB first")))];
            ui_kit::choose(ui, pal, "spi order", &mut s.msb_first, &orders, &[tr("The usual order"), ""]);
        });
        ui_kit::line(ui, pal, column, tr("Word length"), |ui| {
            let bits = egui::DragValue::new(&mut s.bits).speed(0.1).range(spi::BITS).suffix(" bits");
            ui_kit::value_box(ui, 70.0, bits);
        });
        ui_kit::line(ui, pal, column, tr("Pause"), |ui| {
            let mut auto = s.pause == 0.0;
            let chip = ui_kit::chip(ui, pal, &mut auto, tr("Auto"));
            if chip.on_hover_text(tr("From the clock period")).clicked() {
                s.pause = 0.0;
            }
            let pause = egui::DragValue::new(&mut s.pause)
                .speed(step)
                .range(0.0..=10.0)
                .custom_formatter(|v, _| if v > 0.0 { fmt_si(v, "s") } else { "--".into() });
            ui_kit::value_box(ui, 80.0, pause).on_hover_text(tr("A word ends where the clock rests longer than this"));
        });
    }
}

/// A bit rate from a list, or found by the decoder (0).
fn rate_choice(ui: &mut Ui, pal: &Palette, id: &str, label: &str, rate: &mut u32, rates: &[u32]) {
    let column = name_column(ui);
    ui_kit::line(ui, pal, column, label, |ui| {
        let name = |r: &u32| if *r == 0 { tr("Automatic").into() } else { r.to_string() };
        let all: Vec<u32> = std::iter::once(0).chain(rates.iter().copied()).collect();
        ui_kit::pick(ui, id, ui.available_width().min(120.0), rate, &all, name);
    });
}

/// Why a channel that is switched off cannot be read.
fn is_off(c: Chan) -> &'static str {
    ["CH1 is off", "CH2 is off", "CH3 is off", "CH4 is off"][c.index()]
}

/// The channels to choose from: those the scope has, and up to the one chosen, which
/// is kept though the scope has not got it.
pub(super) fn channel_options(colours: Colours, count: usize, chosen: usize) -> Vec<(Chan, RichText)> {
    Chan::all()
        .take(count.max(chosen + 1))
        .map(|c| (c, RichText::new(format!("CH{}", c.index() + 1)).color(colours.ch(c.index()))))
        .collect()
}

/// A line with the choice of a channel; `place` is the width of the names beside it
/// and how many channels the scope has.
pub(super) fn channel_line(
    ui: &mut Ui,
    pal: &Palette,
    colours: Colours,
    (column, count): (f32, usize),
    label: &str,
    channel: &mut Chan,
) -> bool {
    let mut changed = false;
    ui_kit::line(ui, pal, column, label, |ui| {
        let channels = channel_options(colours, count, channel.index());
        changed = ui_kit::choose(ui, pal, ("channel", label), channel, &channels, &[]);
    });
    changed
}

/// Two lines with the choice of two different channels: one given the other's takes its
/// own in exchange.
pub(super) fn pair_lines(
    ui: &mut Ui,
    pal: &Palette,
    colours: Colours,
    place: (f32, usize),
    labels: [&str; 2],
    pair: &mut Pair,
) {
    for (which, label) in labels.into_iter().enumerate() {
        let mut c = pair.both()[which];
        if channel_line(ui, pal, colours, place, label, &mut c) {
            pair.set(which, c);
        }
    }
}

/// Which channel carries a line of a bus.
fn channel_choice(ui: &mut Ui, pal: &Palette, colours: Colours, count: usize, label: &str, channel: &mut Chan) {
    let column = name_column(ui);
    channel_line(ui, pal, colours, (column, count), label, channel);
}

/// Which two channels carry the two lines of a bus.
fn pair_choice(ui: &mut Ui, pal: &Palette, colours: Colours, count: usize, labels: [&str; 2], pair: &mut Pair) {
    let column = name_column(ui);
    pair_lines(ui, pal, colours, (column, count), labels, pair);
}

/// The choice of one channel of a UART or K-line.
fn one_wire(colours: Colours, count: usize, chosen: usize) -> Vec<(Wires, RichText)> {
    let channels = channel_options(colours, count, chosen).into_iter();
    channels.map(|(c, text)| (Wires::One(c), text)).collect()
}

/// The logic levels as a square trace standing on `low`. `x` places a sample.
fn logic_trace(
    painter: &egui::Painter,
    pal: &theme::Palette,
    plot: Rect,
    levels: &[bool],
    low: f32,
    colour: Color32,
    x: &dyn Fn(f64) -> f32,
) {
    let strip = Rect::from_x_y_ranges(plot.x_range(), low - LOGIC_HEIGHT - 2.0..=low + 2.0);
    painter.rect_filled(strip, 0.0, pal.backdrop(170));
    let y = |high: bool| if high { low - LOGIC_HEIGHT } else { low };
    let Some(&first) = levels.first() else { return };
    // Only the changes are points, however long the capture is.
    let mut level = first;
    let mut pts = vec![pos2(x(0.0), y(level))];
    for (i, &next) in levels.iter().enumerate() {
        if next != level {
            let at = x(i as f64 - 0.5);
            pts.extend([pos2(at, y(level)), pos2(at, y(next))]);
            level = next;
        }
    }
    pts.push(pos2(x((levels.len() - 1) as f64), y(level)));
    draw_trace(painter, pts, Stroke::new(1.2, colour));
}

/// The boxes of a lane, standing on `bottom`.
fn boxes(
    painter: &egui::Painter,
    pal: &theme::Palette,
    packets: &[Packet],
    bottom: f32,
    colour: Color32,
    t_to_x: &dyn Fn(f64) -> f32,
    // Shorten what is too long for its box, in place of leaving it out.
    shorten: bool,
) {
    let font = FontId::monospace(11.0);
    for p in packets {
        let (mut left, mut right) = (t_to_x(p.t_start) + 1.0, t_to_x(p.t_end) - 1.0);
        // A start or stop takes no time: give it room for its letter.
        if p.t_end <= p.t_start {
            (left, right) = (left - 10.0, right + 10.0);
        }
        let r = Rect::from_x_y_ranges(left..=right, bottom - BOX_HEIGHT..=bottom);
        let edge = if p.error { pal.overload } else { colour };
        painter.rect_filled(r, 3.0, pal.backdrop(200));
        painter.rect_stroke(r, 3.0, Stroke::new(1.0, edge), StrokeKind::Inside);
        // Only write what fits.
        let fits = |text: &str| r.width() >= 6.5 * text.len() as f32 + 3.0;
        let written = |text: &str| -> Option<String> {
            if fits(text) {
                return Some(text.to_string());
            }
            // Two letters and the dots at least.
            let room = ((r.width() - 3.0) / 6.5) as usize;
            (shorten && room >= 3).then(|| text.chars().take(room - 1).chain(['…']).collect())
        };
        if let Some(top) = written(&p.top) {
            painter.text(r.center_top() + vec2(0.0, 2.0), Align2::CENTER_TOP, top, font.clone(), edge);
            if let Some(bottom) = written(&p.bottom).filter(|_| !p.bottom.is_empty()) {
                let at = r.center_bottom() - vec2(0.0, 2.0);
                painter.text(at, Align2::CENTER_BOTTOM, bottom, font.clone(), edge);
            }
        }
    }
}

#[cfg(test)]
mod label_tests {
    use super::LabelAs;

    #[test]
    fn labels_show_hex_text_or_both() {
        let hex = || "41".to_string();
        let text = || "A".to_string();
        let one = |l: LabelAs| l.one_line(hex(), text());
        assert_eq!([one(LabelAs::Hex), one(LabelAs::Text), one(LabelAs::Both)], ["41", "A", "41 A"]);
        // A value without text shows its hex in every case.
        assert!(LabelAs::ALL.iter().all(|l| l.one_line(hex(), String::new()) == "41"));
        assert_eq!(LabelAs::Both.two_lines(hex(), text()), ("41".into(), "A".into()));
        assert_eq!(LabelAs::Both.one_line("A5".into(), "\\xA5".into()), "A5");
        assert_eq!(LabelAs::Text.one_line("A5".into(), "\\xA5".into()), "\\xA5");
        assert_eq!(LabelAs::Text.two_lines(hex(), text()), ("A".into(), String::new()));
        assert_eq!(LabelAs::Hex.two_lines(hex(), text()), ("41".into(), String::new()));
    }
}
