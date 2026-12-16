//! Naming what is on the inputs: "what is this signal". Pure: samples in, findings out.
//!
//! Each channel is sorted into flat (DC), two-level (logic) or analog. A logic signal
//! with a regular period is a clock, PWM or a pulse train; an irregular one is offered
//! as serial data only once a decoder reads it cleanly (CAN's CRC, LIN's identifier,
//! UART's stop bits): a bit rate that fits is no proof. An analog signal is told from
//! its harmonics (sine, mains, triangle, sawtooth) or called noise. The channels are
//! also looked at two by two for I2C and SPI, each confirmed by decoding; a channel a bus
//! has taken is not also named alone. Every finding carries the trigger and decoder
//! that go with it, to be offered, never applied here.
//!
//! The ideas are those of dekajoule's OOS (`dsp/src/identify.rs`); no code is taken.

use crate::acquisition::Frame;
use crate::decode::Wires;
use crate::decode::{
    self, Logic, Parity, Threshold, UartSettings,
    can::CanSettings,
    i2c::{self, I2cSettings},
    lin::LinSettings,
    onewire::{self, OneWireSettings},
    spi::{self, SpiSettings},
};
use crate::settings::Chan;
use crate::settings::MAX_CHANNELS;
use crate::settings::Pair;
use crate::settings::{Slope, WidthIs};

/// A channel is logic when this share of its samples lie near one of its two levels,
/// "near" being this share of the swing.
const NEAR_SHARE: f64 = 0.8;
const NEAR: f64 = 0.15;
/// Share of the periods that must agree for a signal to be regular.
const REGULAR_SHARE: f64 = 0.8;
/// Fewest characters a UART guess needs, and the share of them without errors.
const MIN_CHARACTERS: usize = 2;
const CLEAN_SHARE: f64 = 0.9;
/// Fewest samples per bit for serial decoding to be tried.
const MIN_PER_BIT: f64 = 4.0;

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Dc {
        level: f64,
    },
    /// One edge in the record (fewer than three).
    Step {
        rising: bool,
        low: f64,
        high: f64,
    },
    Clock {
        freq: f64,
        duty: f64,
        low: f64,
        high: f64,
    },
    Pwm {
        freq: f64,
        duty_min: f64,
        duty_max: f64,
    },
    /// `anomalies`: glitches or missing pulses among the regular ones.
    PulseTrain {
        freq: f64,
        width: f64,
        positive: bool,
        anomalies: usize,
    },
    Uart {
        baud: f64,
        idle_high: bool,
        data_bits: u8,
        parity: Parity,
        characters: usize,
    },
    /// `data_rate`: of the data of FD frames that switch to a faster rate.
    Can {
        rate: f64,
        fd: bool,
        data_rate: Option<f64>,
        frames: usize,
    },
    OneWire {
        resets: usize,
        bytes: usize,
    },
    Lin {
        baud: f64,
        frames: usize,
    },
    I2c {
        rate: f64,
        addresses: usize,
    },
    Spi {
        rate: f64,
        mode: u8,
        bits: u8,
        words: usize,
    },
    /// Switching between two levels without a pattern found: edges per second.
    Irregular {
        edge_rate: f64,
        low: f64,
        high: f64,
    },
    /// A trace that only picks up what is on the other input: `swing` peak to peak.
    NoSignal {
        swing: f64,
    },
    /// `amp` is the peak value.
    Sine {
        freq: f64,
        amp: f64,
    },
    Mains {
        freq: f64,
        vrms: f64,
    },
    Triangle {
        freq: f64,
        amp: f64,
    },
    Sawtooth {
        freq: f64,
        amp: f64,
        rising: bool,
    },
    /// Periodic, but none of the shapes above; `thd` as a share of the fundamental.
    Periodic {
        freq: f64,
        thd: f64,
    },
    Noise {
        rms: f64,
    },
}

/// A trigger that goes with a finding: an edge, or with `width` a pulse that is longer
/// or shorter than a time. For a pulse `slope` says which: rising is a positive pulse
/// (high), falling a negative one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Trigger {
    pub source: usize,
    pub level: f64,
    pub slope: Slope,
    pub width: Option<(WidthIs, f64)>,
}

/// A decoder, with the settings that read the finding.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Decoder {
    Uart(UartSettings),
    I2c(I2cSettings),
    Spi(SpiSettings),
    Can(CanSettings),
    Lin(LinSettings),
    OneWire(OneWireSettings),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    /// The channels it is on: one, or both for a bus.
    pub channels: Vec<usize>,
    pub kind: Kind,
    /// 0 to 1: how sure, by how much was confirmed.
    pub confidence: f32,
    pub trigger: Option<Trigger>,
    pub decoder: Option<Decoder>,
}

/// The findings for the capture's visible samples, the most sure first.
/// `ignore_crosstalk` is auto set's switch of the same name: a trace beside a much
/// larger signal that only picks it up is no signal of its own.
pub fn identify_frame(f: &Frame, ignore_crosstalk: bool) -> Vec<Finding> {
    let s = |c: usize| f.on_screen(c).map(|(_, d)| d).filter(|d| !d.is_empty());
    let scale: [f64; MAX_CHANNELS] = std::array::from_fn(|c| f.settings.ch[c].scale());
    let min_swing = std::array::from_fn(|c| crate::analysis::min_swing(&f.settings, c));
    let ch = std::array::from_fn(s);
    identify_with(ch, f.dt, min_swing, Crosstalk { scale, ignored: ignore_crosstalk })
}

/// What it takes to tell crosstalk from a signal: sizes are compared at the inputs,
/// after the probes, so each channel's display units per volt are needed.
#[derive(Clone, Copy, Debug)]
pub struct Crosstalk<const N: usize> {
    pub scale: [f64; N],
    pub ignored: bool,
}

/// A trace this much smaller than the largest other channel's, resting nearly all the time,
/// is taken to be crosstalk from it.
const CROSSTALK_SIZE: f64 = 0.2;

/// Identify the signals on the channels, taken `dt` seconds apart. `min_swing` is the
/// smallest difference of levels that is a signal, per channel.
pub fn identify<const N: usize>(ch: [Option<&[f32]>; N], dt: f64, min_swing: [f64; N]) -> Vec<Finding> {
    identify_with(ch, dt, min_swing, Crosstalk { scale: [1.0; N], ignored: true })
}

/// `identify` with the sizes and the switch that tell crosstalk from a signal.
pub fn identify_with<const N: usize>(
    ch: [Option<&[f32]>; N],
    dt: f64,
    min_swing: [f64; N],
    crosstalk: Crosstalk<N>,
) -> Vec<Finding> {
    if !(dt > 0.0 && dt.is_finite()) {
        return Vec::new();
    }
    let chans: Vec<Seen> = (0..N).filter_map(|c| Some(Seen::new(c, ch[c]?, dt, min_swing[c]))).collect();
    let mut out = Vec::new();
    let mut claimed = [false; N];
    // A bus takes both of its channels; with four there may be two of them.
    while let Some(f) = find_bus(&chans, &claimed) {
        f.channels.iter().for_each(|&c| claimed[c] = true);
        out.push(f);
    }
    for c in &chans {
        if !claimed[c.idx]
            && let Some(f) = single(c)
        {
            out.push(f);
        }
    }
    if crosstalk.ignored {
        for c in &chans {
            let size = |x: &Seen| (x.max - x.min) / crosstalk.scale[x.idx];
            let others = chans.iter().filter(|o| o.idx != c.idx);
            let Some(other) = others.max_by(|a, b| size(a).total_cmp(&size(b))) else { continue };
            let small = size(c) < size(other) * CROSSTALK_SIZE;
            // What it picks up is spikes at the other's edges, which may even come in a
            // regular train; a trace that is a clean something of its own (a clock,
            // a sine, a decoded bus) stays what it was found to be.
            let weak = |f: &Finding| {
                matches!(
                    f.kind,
                    Kind::Noise { .. } | Kind::Irregular { .. } | Kind::Step { .. } | Kind::PulseTrain { .. }
                )
            };
            let spiky = crate::autoset::spiky(c.d, c.max - c.min);
            let other_is_signal =
                out.iter().any(|f| f.channels.contains(&other.idx) && !matches!(f.kind, Kind::Noise { .. }));
            if let Some(f) = out.iter_mut().find(|f| f.channels == [c.idx] && weak(f))
                && small
                && spiky
                && other_is_signal
            {
                *f = Finding {
                    channels: vec![c.idx],
                    kind: Kind::NoSignal { swing: c.max - c.min },
                    confidence: 0.6,
                    trigger: None,
                    decoder: None,
                };
            }
        }
    }
    out.sort_by(|a, b| b.confidence.total_cmp(&a.confidence));
    out
}

/// The surest I2C bus, or else SPI, on any two channels not claimed yet.
fn find_bus(chans: &[Seen], claimed: &[bool]) -> Option<Finding> {
    let free: Vec<&Seen> = chans.iter().filter(|c| !claimed[c.idx]).collect();
    let pairs: Vec<[&Seen; 2]> =
        free.iter().enumerate().flat_map(|(i, &a)| free[i + 1..].iter().map(move |&b| [a, b])).collect();
    let surest = |find: fn(&[&Seen; 2]) -> Option<Finding>| {
        // The lower channels first where two are as sure.
        pairs.iter().rev().filter_map(find).max_by(|a, b| a.confidence.total_cmp(&b.confidence))
    };
    surest(find_i2c).or_else(|| surest(find_spi))
}

/// One channel with what the rest needs from it.
struct Seen<'a> {
    idx: usize,
    d: &'a [f32],
    dt: f64,
    min: f64,
    max: f64,
    mean: f64,
    /// For a two-level signal.
    logic: Option<Logic>,
    /// Where it changes: the sample, and whether upwards.
    edges: Vec<(usize, bool)>,
}

impl<'a> Seen<'a> {
    fn new(idx: usize, d: &'a [f32], dt: f64, min_swing: f64) -> Seen<'a> {
        let finite = d.iter().filter(|v| v.is_finite()).map(|&v| v as f64);
        let (mut n, mut sum, mut min, mut max) = (0usize, 0.0, f64::MAX, f64::MIN);
        for v in finite {
            n += 1;
            sum += v;
            min = min.min(v);
            max = max.max(v);
        }
        let mean = if n > 0 { sum / n as f64 } else { 0.0 };
        let mut c = Seen { idx, d, dt, min, max, mean, logic: None, edges: Vec::new() };
        if n >= 16 && max - min >= min_swing {
            c.logic = c.two_level(min_swing);
            if let Some(l) = &c.logic {
                c.edges =
                    (1..l.levels.len()).filter(|&i| l.levels[i] != l.levels[i - 1]).map(|i| (i, l.levels[i])).collect();
            }
        }
        c
    }

    /// The samples as logic levels, when they sit at two levels.
    fn two_level(&self, min_swing: f64) -> Option<Logic> {
        let (lo, hi) = crate::levels::find(self.d, min_swing)?;
        let swing = hi - lo;
        if swing < min_swing || swing < 0.6 * (self.max - self.min) {
            return None;
        }
        let near = self
            .d
            .iter()
            .filter(|&&v| {
                v.is_finite() && ((v as f64 - lo).abs() < NEAR * swing || (v as f64 - hi).abs() < NEAR * swing)
            })
            .count();
        if (near as f64) < NEAR_SHARE * self.d.len() as f64 {
            return None;
        }
        decode::digitize(self.d, &Threshold::default(), min_swing)
    }

    fn level(&self) -> f64 {
        self.logic.as_ref().map_or((self.min + self.max) / 2.0, |l| l.level)
    }

    fn levels(&self) -> (f64, f64) {
        let l = self.logic.as_ref().map_or(self.level(), |l| l.level);
        crate::levels::find(self.d, 0.0).unwrap_or((l, l))
    }

    fn trigger(&self, slope: Slope) -> Option<Trigger> {
        Some(Trigger { source: self.idx, level: self.level(), slope, width: None })
    }

    /// A pulse of the level it rests at the other side of, longer or shorter than
    /// `seconds`. The scope takes widths from 30 ns on.
    fn pulse_trigger(&self, positive: bool, is: WidthIs, seconds: f64) -> Option<Trigger> {
        let slope = if positive { Slope::Rising } else { Slope::Falling };
        let seconds = seconds.clamp(*crate::settings::WIDTH_RANGE.start(), *crate::settings::WIDTH_RANGE.end());
        Some(Trigger { width: Some((is, seconds)), ..self.trigger(slope)? })
    }

    /// Whether the line rests high: the level of the longest stretch, the ones before
    /// the first and after the last change included.
    fn idle_high(&self) -> bool {
        let Some(l) = &self.logic else { return true };
        let n = l.levels.len();
        let (Some(&(first, first_up)), Some(&(last, last_up))) = (self.edges.first(), self.edges.last()) else {
            return l.levels[0];
        };
        let mut best = (first, !first_up);
        if n - last > best.0 {
            best = (n - last, last_up);
        }
        for w in self.edges.windows(2) {
            if w[1].0 - w[0].0 > best.0 {
                best = (w[1].0 - w[0].0, w[0].1);
            }
        }
        best.1
    }

    fn rising(&self) -> Vec<usize> {
        self.edges.iter().filter(|e| e.1).map(|e| e.0).collect()
    }

    fn spacings(&self) -> Vec<usize> {
        self.edges.windows(2).map(|w| w[1].0 - w[0].0).collect()
    }
}

fn median(v: &[f64]) -> f64 {
    let mut s = v.to_vec();
    s.sort_by(f64::total_cmp);
    s.get(s.len() / 2).copied().unwrap_or(f64::NAN)
}

fn single(c: &Seen) -> Option<Finding> {
    if c.d.len() < 16 || !c.min.is_finite() {
        return None;
    }
    let make =
        |kind, confidence, trigger, decoder| Finding { channels: vec![c.idx], kind, confidence, trigger, decoder };
    if c.logic.is_none() && c.max - c.min <= f64::EPSILON {
        return Some(make(Kind::Dc { level: c.mean }, 0.95, None, None));
    }
    let Some(logic) = &c.logic else {
        return Some(analog(c));
    };
    if c.edges.len() < 3 {
        let rising = c.edges.first().map_or(logic.levels[0], |e| e.1);
        let (low, high) = c.levels();
        let slope = if rising { Slope::Rising } else { Slope::Falling };
        return Some(make(Kind::Step { rising, low, high }, 0.5, c.trigger(slope), None));
    }
    // A clean periodic signal wins; one with odd pulses may be serial data with a
    // repeating pattern, so a protocol that decoding confirms beats it.
    let periodic = periodic_logic(c);
    if let Some(f) = periodic.as_ref().filter(|f| !matches!(f.kind, Kind::PulseTrain { anomalies: 1.., .. })) {
        return Some(f.clone());
    }
    if let Some(f) = serial(c) {
        return Some(f);
    }
    if let Some(f) = one_wire(c) {
        return Some(f);
    }
    if let Some(f) = periodic {
        return Some(f);
    }
    let (low, high) = c.levels();
    let edge_rate = c.edges.len() as f64 / (c.d.len() as f64 * c.dt);
    Some(make(Kind::Irregular { edge_rate, low, high }, 0.3, c.trigger(Slope::Rising), None))
}

/// Clock, PWM or a pulse train: the rising edges are regular.
fn periodic_logic(c: &Seen) -> Option<Finding> {
    let rise = c.rising();
    if rise.len() < 2 {
        return None;
    }
    // One or two periods on the screen are measured, but less sure than a row of them.
    let few = rise.len() < 4;
    let per: Vec<f64> = rise.windows(2).map(|w| (w[1] - w[0]) as f64).collect();
    let p = median(&per);
    // Edges are whole samples: a short period cannot agree to better than that.
    let tolerance = 0.03f64.max(1.5 / p);
    let agrees = |x: f64| (x / p - 1.0).abs() < tolerance;
    let regular = per.iter().filter(|&&x| agrees(x)).count();
    if (regular as f64) < REGULAR_SHARE * per.len() as f64 {
        return None;
    }
    let mut anomalies = per.len() - regular;
    // The high time, as a share of every regular period.
    let mut duty = Vec::new();
    for (k, w) in rise.windows(2).enumerate() {
        if !agrees(per[k]) {
            continue;
        }
        if let Some(&(fall, _)) = c.edges.iter().find(|e| !e.1 && e.0 > w[0])
            && fall < w[1]
        {
            duty.push((fall - w[0]) as f64 / per[k]);
        }
    }
    if duty.is_empty() {
        return None;
    }
    let typical = median(&duty);
    let (dmin, dmax) = duty.iter().fold((1.0f64, 0.0f64), |(a, b), &d| (a.min(d), b.max(d)));
    let freq = 1.0 / (p * c.dt);
    let positive = typical <= 0.5;
    let width = if positive { typical } else { 1.0 - typical } * p * c.dt;
    let narrow = |d: f64| if positive { d < 0.5 * typical } else { 1.0 - d < 0.5 * (1.0 - typical) };
    let glitches = duty.iter().filter(|&&d| narrow(d)).count();
    let like_typical = duty.iter().filter(|&&d| (d - typical).abs() < 0.02).count();
    let make = |kind, confidence: f32, slope| Finding {
        channels: vec![c.idx],
        kind,
        confidence: if few { confidence.min(0.6) } else { confidence },
        trigger: c.trigger(slope),
        decoder: None,
    };
    if like_typical as f64 >= 0.7 * duty.len() as f64 && (glitches > 0 || anomalies > 0) {
        anomalies += glitches;
        let slope = if positive { Slope::Rising } else { Slope::Falling };
        let mut found = make(Kind::PulseTrain { freq, width, positive, anomalies }, 0.8, slope);
        // The odd one out is what to catch: a pulse much narrower than the rest, or
        // else a rest much longer than between the others.
        found.trigger = if glitches > 0 {
            c.pulse_trigger(positive, WidthIs::Shorter, 0.5 * width)
        } else {
            c.pulse_trigger(!positive, WidthIs::Longer, 1.5 * (p * c.dt - width))
        };
        return Some(found);
    }
    if dmax - dmin > 0.05 {
        return Some(make(Kind::Pwm { freq, duty_min: dmin, duty_max: dmax }, 0.85, Slope::Rising));
    }
    if !(0.2..=0.8).contains(&typical) {
        let slope = if positive { Slope::Rising } else { Slope::Falling };
        return Some(make(Kind::PulseTrain { freq, width, positive, anomalies: 0 }, 0.85, slope));
    }
    let (low, high) = c.levels();
    Some(make(Kind::Clock { freq, duty: typical, low, high }, 0.9, Slope::Rising))
}

/// Serial data of a bit rate that fits the edge spacing and that a decoder reads.
fn serial(c: &Seen) -> Option<Finding> {
    let logic = c.logic.as_ref()?;
    let spacings = c.spacings();
    if spacings.len() < 8 {
        return None;
    }
    let baud = decode::detect_baud(&logic.levels, c.dt)?;
    let unit = 1.0 / (baud * c.dt);
    if unit < MIN_PER_BIT {
        return None;
    }
    // Most of the spacings are a whole number of bits.
    let short: Vec<f64> = spacings.iter().map(|&n| n as f64 / unit).filter(|&x| x < 12.5).collect();
    let fit = short.iter().filter(|x| (*x - x.round()).abs() < 0.2).count();
    if short.len() < 8 || (fit as f64) < 0.9 * short.len() as f64 {
        return None;
    }
    let idle_high = c.idle_high();
    let start = if idle_high { Slope::Falling } else { Slope::Rising };
    let make = |kind, confidence, decoder| Finding {
        channels: vec![c.idx],
        kind,
        confidence,
        trigger: c.trigger(start),
        decoder: Some(decoder),
    };
    // CAN: the CRCs must be right. Classic frames at the rate found first; failing
    // that, FD frames, whose data may go faster than the rate they begin at: the
    // decoder finds both.
    for rate in [baud.round() as u32, 0] {
        let can = CanSettings { channel: Chan::of(c.idx), rate, dominant_high: !idle_high, ..Default::default() };
        let Ok(d) = decode::can::decode(logic, 0.0, c.dt, &can) else { continue };
        let crcs = d.events.iter().filter(|e| e.name == "CRC").count();
        let good = d.events.iter().filter(|e| e.name == "CRC" && !e.error).count();
        if good >= 1 && 2 * good >= crcs {
            let fd = d.events.iter().any(|e| e.name == "identifier" && e.note.contains("FD"));
            let kind = Kind::Can { rate: d.rate, fd, data_rate: d.data_rate.filter(|_| fd), frames: good };
            return Some(make(kind, 0.95, Decoder::Can(can)));
        }
    }
    // LIN: a break, and an identifier whose parity is right.
    if idle_high {
        let lin = LinSettings { channel: Chan::of(c.idx), baud: baud.round() as u32 };
        if let Ok(d) = decode::lin::decode(logic, 0.0, c.dt, &lin) {
            let ids = d.events.iter().filter(|e| e.name == "identifier" && !e.error).count();
            if ids >= 1 && d.events.iter().any(|e| e.name == "break") {
                let mut found = make(Kind::Lin { baud, frames: ids }, 0.95, Decoder::Lin(lin));
                // A break is low for at least ten bit times: no data byte is.
                found.trigger = c.pulse_trigger(false, WidthIs::Longer, 10.0 / baud);
                return Some(found);
            }
        }
    }
    // UART: the stop bits must be where they belong.
    let formats = [(8, Parity::None), (8, Parity::Even), (8, Parity::Odd), (7, Parity::Even), (7, Parity::Odd)];
    for (data_bits, parity) in formats {
        let cfg = UartSettings {
            channel: Wires::One(Chan::of(c.idx)),
            baud: baud.round() as u32,
            data_bits,
            parity,
            inverted: !idle_high,
            ..Default::default()
        };
        let Ok(d) = decode::decode_uart(logic, 0.0, c.dt, &cfg) else { continue };
        let ok = d.characters.iter().filter(|ch| ch.error.is_none()).count();
        // The same character over and over is a pulse train, not a message.
        let mut count = std::collections::HashMap::new();
        d.characters.iter().for_each(|ch| *count.entry(ch.value).or_insert(0usize) += 1);
        let most = count.values().copied().max().unwrap_or(0);
        let varied = count.len() >= 2 && (d.characters.len() < 5 || most as f64 <= 0.8 * d.characters.len() as f64);
        if varied && d.characters.len() >= MIN_CHARACTERS && ok as f64 >= CLEAN_SHARE * d.characters.len() as f64 {
            let confidence = 0.6 + 0.3 * (d.characters.len().min(10) as f32 / 10.0);
            let kind = Kind::Uart { baud, idle_high, data_bits, parity, characters: d.characters.len() };
            return Some(make(kind, confidence, Decoder::Uart(cfg)));
        }
    }
    None
}

/// 1-Wire: a line that rests high, a reset pulse (low for 400 µs to 1 ms) and short low
/// pulses for the bits, which the decoder reads as ROM commands.
fn one_wire(c: &Seen) -> Option<Finding> {
    let logic = c.logic.as_ref()?;
    // The line rests high: the record begins or ends so (the reset is its longest low).
    if !(logic.levels[0] || logic.levels[logic.levels.len() - 1]) || c.dt > 5e-6 {
        return None;
    }
    let lows: Vec<f64> = c.edges.windows(2).filter(|w| !w[0].1).map(|w| (w[1].0 - w[0].0) as f64 * c.dt).collect();
    let resets = lows.iter().filter(|&&w| (400e-6..1e-3).contains(&w)).count();
    let slots = lows.iter().filter(|&&w| w < 150e-6).count();
    if resets == 0 || slots < 4 {
        return None;
    }
    let events = onewire::decode(logic, 0.0, c.dt).ok()?;
    let commands = events.iter().filter(|e| e.name == "ROM command" && !e.error).count();
    let bytes = events.iter().filter(|e| matches!(e.name, "ROM command" | "ROM byte" | "data") && !e.error).count();
    if commands == 0 {
        return None;
    }
    Some(Finding {
        channels: vec![c.idx],
        kind: Kind::OneWire { resets, bytes },
        confidence: 0.85,
        // The reset is the one pulse of that length.
        trigger: c.pulse_trigger(false, WidthIs::Longer, 400e-6),
        decoder: Some(Decoder::OneWire(OneWireSettings { channel: Chan::of(c.idx) })),
    })
}

/// The rate a clock runs at, from the middle rising-to-rising spacing, to a standard
/// rate where it is near one.
fn clock_rate(c: &Seen) -> f64 {
    let per: Vec<f64> = c.rising().windows(2).map(|w| (w[1] - w[0]) as f64).collect();
    let raw = 1.0 / (median(&per) * c.dt);
    snap(raw)
}

fn snap(rate: f64) -> f64 {
    let near = decode::BAUD_RATES.iter().map(|&b| b as f64).chain([100_000.0, 400_000.0, 1_000_000.0, 3_400_000.0]);
    near.filter(|b| (rate / b - 1.0).abs() < 0.03)
        .min_by(|a, b| (rate / a).ln().abs().total_cmp(&(rate / b).ln().abs()))
        .unwrap_or(rate)
}

/// I2C: both lines rest high, the data changes while the clock is high only for
/// starts and stops, and decoding finds addresses.
fn find_i2c(chans: &[&Seen; 2]) -> Option<Finding> {
    let [a, b] = *chans;
    let mut best: Option<(Finding, usize)> = None;
    for (sda, scl) in [(a, b), (b, a)] {
        let (Some(sl), Some(cl)) = (&sda.logic, &scl.logic) else { continue };
        if sda.edges.len() < 8 || scl.edges.len() <= sda.edges.len() {
            continue;
        }
        // The clock rests high between transfers: the record begins or ends so.
        if !(cl.levels[0] || cl.levels[cl.levels.len() - 1]) {
            continue;
        }
        let n = sl.levels.len().min(cl.levels.len());
        let while_high = sda.edges.iter().filter(|e| e.0 < n && cl.levels[e.0] && cl.levels[e.0 - 1]).count();
        if while_high == 0 || while_high as f64 > 0.3 * sda.edges.len() as f64 {
            continue;
        }
        let Ok(items) = i2c::decode(cl, sl, 0.0, a.dt) else { continue };
        let addresses: Vec<_> = items.iter().filter(|i| matches!(i.kind, i2c::Kind::Address { .. })).collect();
        let broken = items.iter().filter(|i| i.kind == i2c::Kind::Broken).count();
        if addresses.is_empty() || broken > 1 {
            continue;
        }
        let acked = addresses.iter().filter(|i| i.ack() == Some(true)).count();
        let confidence = 0.85 + 0.1 * acked as f32 / addresses.len() as f32;
        let found = Finding {
            channels: vec![sda.idx, scl.idx],
            kind: Kind::I2c { rate: clock_rate(scl), addresses: addresses.len() },
            confidence,
            trigger: sda.trigger(Slope::Falling),
            decoder: Some(Decoder::I2c(I2cSettings { lines: Pair::new(Chan::of(scl.idx), Chan::of(sda.idx)) })),
        };
        if best.as_ref().is_none_or(|b| b.1 < items.len()) {
            best = Some((found, items.len()));
        }
    }
    best.map(|(f, _)| f)
}

/// SPI without a chip select: a clock that runs in bursts, steady within them, and a
/// data line that changes next to its edges.
fn find_spi(chans: &[&Seen; 2]) -> Option<Finding> {
    let [a, b] = *chans;
    let regular = |c: &Seen| {
        let d: Vec<f64> = c.spacings().iter().map(|&n| n as f64).collect();
        if d.len() < 8 {
            return false;
        }
        let m = median(&d);
        d.iter().filter(|&&x| (x / m - 1.0).abs() < 0.2).count() as f64 >= 0.7 * d.len() as f64
    };
    for (clk, data) in [(a, b), (b, a)] {
        let (Some(cl), Some(dl)) = (&clk.logic, &data.logic) else { continue };
        if clk.edges.len() < 8 || data.edges.len() < 4 || !regular(clk) {
            continue;
        }
        let spacings: Vec<f64> = clk.spacings().iter().map(|&n| n as f64).collect();
        let half = median(&spacings);
        // A clock that never pauses has no words: not SPI.
        if !spacings.iter().any(|&x| x > 3.0 * half) || half < MIN_PER_BIT / 2.0 {
            continue;
        }
        // Where the data changes: next to which clock edges.
        let (mut on_rising, mut on_falling, mut apart) = (0, 0, 0);
        let slack = (0.3 * half).max(1.5);
        for &(at, _) in &data.edges {
            let nearest = clk.edges.iter().min_by_key(|e| e.0.abs_diff(at));
            match nearest {
                Some(&(t, up)) if (t as f64 - at as f64).abs() <= slack => {
                    if up {
                        on_rising += 1
                    } else {
                        on_falling += 1
                    }
                }
                _ => apart += 1,
            }
        }
        let near = on_rising + on_falling;
        if (near as f64) < 0.8 * data.edges.len() as f64 || apart * 5 > data.edges.len() {
            continue;
        }
        // Data that changes on the rising edges is read on the falling ones.
        let falling = on_rising >= on_falling;
        let idle_high = clk.idle_high();
        // The leading edge is the one that leaves the idle level; data that changes on
        // it is mode 1 or 3.
        let on_leading = if idle_high { on_falling } else { on_rising };
        let mode = (idle_high as u8) << 1 | (on_leading * 2 > near) as u8;
        // Bits in a word: the clock pulses of each burst share a factor.
        let mut counts = Vec::new();
        let mut n = 0u32;
        for (k, e) in clk.edges.iter().enumerate() {
            if k > 0 && (e.0 - clk.edges[k - 1].0) as f64 > 3.0 * half && n > 0 {
                counts.push(n);
                n = 0;
            }
            if e.1 != idle_high {
                n += 1;
            }
        }
        counts.push(n);
        let g = counts.iter().fold(0, |x, &y| gcd(x, y));
        let bits = match g {
            0..=3 => continue,
            g if g % 8 == 0 => 8,
            g if g <= 32 => g as u8,
            _ => continue,
        };
        let cfg = SpiSettings {
            lines: Pair::new(Chan::of(clk.idx), Chan::of(data.idx)),
            falling,
            msb_first: true,
            bits,
            pause: 0.0,
        };
        let Ok(d) = spi::decode(cl, dl, 0.0, clk.dt, &cfg) else { continue };
        let short = d.words.iter().filter(|w| w.short).count();
        if d.words.is_empty() || short * 5 > d.words.len() {
            continue;
        }
        let leading = if idle_high { Slope::Falling } else { Slope::Rising };
        let found = Finding {
            channels: vec![clk.idx, data.idx],
            kind: Kind::Spi { rate: snap(d.rate), mode, bits, words: d.words.len() },
            confidence: 0.75,
            trigger: clk.trigger(leading),
            decoder: Some(Decoder::Spi(cfg)),
        };
        return Some(found);
    }
    None
}

fn gcd(a: u32, b: u32) -> u32 {
    if b == 0 { a } else { gcd(b, a % b) }
}

/// A channel that is not two-level: the shape of its period, or noise.
fn analog(c: &Seen) -> Finding {
    let make = |kind, confidence, trigger| Finding { channels: vec![c.idx], kind, confidence, trigger, decoder: None };
    let rms = {
        let n = c.d.len() as f64;
        (c.d.iter().map(|&v| (v as f64 - c.mean).powi(2)).sum::<f64>() / n).sqrt()
    };
    let noise = || make(Kind::Noise { rms }, 0.6, None);
    let swing = c.max - c.min;
    // Where the signal passes its middle, up and down, to a fraction of a sample. The
    // middle of its range, not the mean: a record of a period and a half has a mean
    // beside the signal's centre.
    let middle = (c.min + c.max) / 2.0;
    let (high, low) = (middle + 0.1 * swing, middle - 0.1 * swing);
    let mut crossings = Vec::new();
    // Which side it is on, once it has been clearly on one.
    let mut above = None;
    for i in 0..c.d.len() {
        let v = c.d[i] as f64;
        let now = if v > high {
            true
        } else if v < low {
            false
        } else {
            continue;
        };
        if above.is_some_and(|was| was != now) {
            // Back to the sample where it left the middle, and the line across it.
            let mut j = i;
            while j > 1 && (c.d[j - 1] as f64 > middle) == now {
                j -= 1;
            }
            let (a, b) = (c.d[j - 1] as f64, c.d[j] as f64);
            let at = if a != b { ((middle - a) / (b - a)).clamp(0.0, 1.0) } else { 0.0 };
            crossings.push((j - 1) as f64 + at);
        }
        above = Some(now);
    }
    // A period is two crossings apart. Three crossings are one period.
    if crossings.len() < 3 {
        return noise();
    }
    let periods: Vec<f64> = crossings.windows(3).map(|w| w[2] - w[0]).collect();
    let p = median(&periods);
    let steady = periods.iter().filter(|&&x| (x / p - 1.0).abs() < 0.1).count();
    if (steady as f64) < 0.8 * periods.len() as f64 || p < 4.0 {
        return noise();
    }
    // Whole periods: from the first crossing to the last one of the same direction.
    let whole = (crossings.len() - 1) / 2 * 2;
    let (start, end) = (crossings[0], crossings[whole]);
    let freq = (whole / 2) as f64 / ((end - start) * c.dt);
    // Each harmonic's size over those periods.
    let (first, last) = (start.ceil() as usize, end.floor() as usize);
    let span = &c.d[first..=last.min(c.d.len() - 1)];
    let span_mean = span.iter().map(|&v| v as f64).sum::<f64>() / span.len() as f64;
    let omega = 2.0 * std::f64::consts::PI * freq * c.dt;
    let harmonic = |h: usize| -> f64 {
        if h as f64 * freq * c.dt >= 0.45 {
            return 0.0;
        }
        let (mut re, mut im) = (0.0, 0.0);
        for (k, &v) in span.iter().enumerate() {
            let x = v as f64 - span_mean;
            let phase = omega * h as f64 * (first + k) as f64;
            re += x * phase.cos();
            im += x * phase.sin();
        }
        2.0 * re.hypot(im) / span.len() as f64
    };
    let amps: Vec<f64> = (1..=9).map(harmonic).collect();
    let fundamental = amps[0];
    let variance = span.iter().map(|&v| (v as f64 - span_mean).powi(2)).sum::<f64>() / span.len() as f64;
    let share = fundamental * fundamental / 2.0 / variance.max(1e-30);
    let thd = amps[1..].iter().map(|a| a * a).sum::<f64>().sqrt() / fundamental.max(1e-30);
    // The fundamental and its harmonics carry most of the power of a periodic signal.
    if share < 0.2 || share * (1.0 + thd * thd) < 0.5 {
        return noise();
    }
    let dbc = |h: usize| if amps[h - 1] > 0.0 { 20.0 * (amps[h - 1] / fundamental).log10() } else { -200.0 };
    let trigger = c.trigger(Slope::Rising);
    let confidence = (0.5 + 0.45 * share as f32).clamp(0.5, 0.95);
    let amp = fundamental;
    if (45.0..65.0).contains(&freq) && thd < 0.2 {
        let vrms = (variance).sqrt();
        return make(Kind::Mains { freq, vrms }, confidence, trigger);
    }
    if thd < 0.05 {
        return make(Kind::Sine { freq, amp }, confidence, trigger);
    }
    let peak = swing / 2.0;
    // Triangle: odd harmonics at 1/n² (-19.1, -28 dBc). Sawtooth: all at 1/n (-6, -9.5).
    if dbc(2) < -30.0 && (dbc(3) + 19.08).abs() < 2.0 && (dbc(5) + 27.96).abs() < 3.0 {
        return make(Kind::Triangle { freq, amp: peak }, confidence, trigger);
    }
    if (dbc(2) + 6.02).abs() < 1.5 && (dbc(3) + 9.54).abs() < 1.5 {
        // The slow ramp has the sign of most of the steps.
        let rising = c.d.windows(2).filter(|w| w[1] > w[0]).count() * 2 > c.d.len();
        return make(Kind::Sawtooth { freq, amp: peak, rising }, confidence, trigger);
    }
    make(Kind::Periodic { freq, thd }, confidence * 0.6, trigger)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f64 = 1e-6;
    const SWING: [f64; 2] = [0.2, 0.2];

    fn one(d: &[f32]) -> Vec<Finding> {
        identify([Some(d), None], DT, SWING)
    }

    fn square(period: usize, high: usize, n: usize) -> Vec<f32> {
        (0..n).map(|i| if i % period < high { 3.3 } else { 0.0 }).collect()
    }

    fn wave(f: impl Fn(f64) -> f64, period: f64, n: usize) -> Vec<f32> {
        (0..n).map(|i| f(i as f64 / period) as f32).collect()
    }

    #[test]
    fn a_flat_line_is_dc() {
        let f = one(&vec![1.5; 500]);
        assert!(matches!(f[0].kind, Kind::Dc { level } if (level - 1.5).abs() < 1e-6), "{f:?}");
    }

    #[test]
    fn a_square_wave_is_a_clock_with_its_trigger() {
        let f = one(&square(100, 50, 5000));
        let Kind::Clock { freq, duty, .. } = f[0].kind else { panic!("{f:?}") };
        assert!((freq - 10_000.0).abs() < 100.0 && (duty - 0.5).abs() < 0.02);
        let t = f[0].trigger.unwrap();
        assert!(t.source == 0 && t.slope == Slope::Rising && (t.level - 1.65).abs() < 0.3, "{t:?}");
    }

    #[test]
    fn two_periods_on_the_screen_are_a_clock_with_less_certainty() {
        // The demo signal at 200 µs/div: 1 kHz in a record of 2 ms.
        let f = one(&square(1000, 500, 2300));
        assert!(matches!(f[0].kind, Kind::Clock { .. }) && f[0].confidence <= 0.6, "{f:?}");
    }

    #[test]
    fn pwm_and_pulse_trains_are_told_from_clocks() {
        let mut d = square(200, 20, 4000);
        assert!(matches!(one(&d)[0].kind, Kind::PulseTrain { anomalies: 0, positive: true, .. }), "{:?}", one(&d));
        // Duty that changes through the record.
        d = (0..8000).map(|i| if i % 200 < 40 + i / 100 { 3.3 } else { 0.0 }).collect();
        assert!(matches!(one(&d)[0].kind, Kind::Pwm { .. }), "{:?}", one(&d));
    }

    #[test]
    fn a_missing_pulse_is_an_anomaly() {
        let mut d = square(200, 20, 4000);
        d[1400..1420].fill(0.0);
        let f = one(&d);
        assert!(matches!(f[0].kind, Kind::PulseTrain { anomalies: 1.., .. }), "{f:?}");
    }

    #[test]
    fn a_serial_line_is_a_uart_only_once_decoding_reads_it() {
        // 9600 baud at 1 µs per sample: 104.17 samples per bit.
        let per = 1.0 / (9600.0 * DT);
        let mut bits = vec![true; 8];
        for &b in b"Hello, scope! 0123" {
            bits.push(false);
            bits.extend((0..8).map(|k| b >> k & 1 == 1));
            bits.extend([true, true]);
        }
        bits.extend([true; 8]);
        let d: Vec<f32> = (0..(bits.len() as f64 * per) as usize)
            .map(|i| if bits[(i as f64 / per) as usize] { 3.3 } else { 0.0 })
            .collect();
        let f = one(&d);
        let Kind::Uart { baud, idle_high, data_bits, parity, characters } = f[0].kind else { panic!("{f:?}") };
        assert_eq!((baud, idle_high, data_bits, parity), (9600.0, true, 8, Parity::None));
        assert!(characters >= 15);
        let Some(Decoder::Uart(u)) = f[0].decoder else { panic!() };
        assert!(u.channel == Wires::default() && u.baud == 9600 && !u.inverted);
        assert_eq!(f[0].trigger.unwrap().slope, Slope::Falling);
        // The same line upside down rests low: inverted.
        let up: Vec<f32> = d.iter().map(|&v| 3.3 - v).collect();
        let f = one(&up);
        assert!(matches!(f[0].kind, Kind::Uart { idle_high: false, .. }), "{f:?}");
        assert_eq!(f[0].trigger.unwrap().slope, Slope::Rising);
    }

    #[test]
    fn random_edges_are_not_named_a_protocol() {
        // Pulses of unrelated lengths: no unit interval, no decoder reads it.
        let mut seed = 12345u32;
        let mut d = Vec::new();
        let mut level = false;
        while d.len() < 6000 {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let n = 7 + (seed >> 16) as usize % 90;
            d.extend(std::iter::repeat_n(if level { 3.3 } else { 0.0 }, n));
            level = !level;
        }
        let f = one(&d);
        assert!(matches!(f[0].kind, Kind::Irregular { .. }), "{f:?}");
    }

    fn volts(l: &[bool]) -> Vec<f32> {
        l.iter().map(|&b| if b { 3.3 } else { 0.0 }).collect()
    }

    #[test]
    fn two_lines_are_i2c_and_are_not_also_named_alone() {
        // Also on CH4 and CH2 of four, beside a clock.
        {
            let mut bus = i2c::testing::Bus::new();
            bus.start().byte(0xA0, true).byte(0x10, true).byte(0x42, true).stop();
            bus.start().byte(0xA1, true).byte(0x07, false).stop();
            let (scl, sda) = (volts(&bus.scl), volts(&bus.sda));
            let clock: Vec<f32> = (0..scl.len()).map(|i| if i / 25 % 2 == 0 { 0.0 } else { 3.3 }).collect();
            let f = identify([Some(&clock), Some(&sda), None, Some(&scl)], DT, [SWING[0]; 4]);
            let bus = f.iter().find(|x| matches!(x.kind, Kind::I2c { .. })).expect("an I2C bus");
            assert_eq!(bus.channels, [1, 3]);
            assert_eq!(bus.decoder, Some(Decoder::I2c(I2cSettings { lines: Pair::new(Chan::of(3), Chan::of(1)) })));
            assert!(f.iter().any(|x| x.channels == [0] && matches!(x.kind, Kind::Clock { .. })), "{f:?}");
        }
        let mut bus = i2c::testing::Bus::new();
        bus.start().byte(0xA0, true).byte(0x10, true).byte(0x42, true).stop();
        bus.start().byte(0xA1, true).byte(0x07, false).stop();
        let (scl, sda) = (volts(&bus.scl), volts(&bus.sda));
        for (a, b, scl_channel) in [(&scl, &sda, 0), (&sda, &scl, 1)] {
            let f = identify([Some(a), Some(b)], DT, SWING);
            assert_eq!(f.len(), 1, "{f:?}");
            let Kind::I2c { addresses, .. } = f[0].kind else { panic!("{f:?}") };
            assert_eq!(addresses, 2);
            assert_eq!(
                f[0].decoder,
                Some(Decoder::I2c(I2cSettings { lines: Pair::new(Chan::of(scl_channel), Chan::of(1 - scl_channel)) }))
            );
            let t = f[0].trigger.unwrap();
            assert!(t.source == 1 - scl_channel && t.slope == Slope::Falling);
        }
    }

    /// A clock and the data it reads: `words` of `bits` bits, data changing on the
    /// falling edge, read on the rising one (mode 0), with pauses between the words.
    fn spi_lines(words: &[u32], bits: usize, per: usize) -> (Vec<f32>, Vec<f32>) {
        let (mut clk, mut data) = (Vec::new(), Vec::new());
        let mut hold = |c: bool, d: bool, n: usize| {
            clk.extend(std::iter::repeat_n(c, n));
            data.extend(std::iter::repeat_n(d, n));
        };
        hold(false, false, per * 4);
        for &w in words {
            for k in (0..bits).rev() {
                let bit = w >> k & 1 == 1;
                hold(false, bit, per / 2);
                hold(true, bit, per / 2);
            }
            hold(false, false, per * 6);
        }
        (volts(&clk), volts(&data))
    }

    #[test]
    fn a_bursting_clock_with_data_beside_its_edges_is_spi() {
        let (clk, data) = spi_lines(&[0xA5, 0x3C, 0xFF, 0x01, 0x80], 8, 20);
        for swap in [false, true] {
            let f = if swap {
                identify([Some(&data), Some(&clk)], DT, SWING)
            } else {
                identify([Some(&clk), Some(&data)], DT, SWING)
            };
            assert_eq!(f.len(), 1, "{f:?}");
            let Kind::Spi { bits, words, mode, .. } = f[0].kind else { panic!("{f:?}") };
            assert_eq!((bits, mode), (8, 0));
            assert!(words >= 4);
            let Some(Decoder::Spi(s)) = f[0].decoder else { panic!() };
            assert_eq!(s.clock(), Chan::of(swap as usize));
            assert!(!s.falling, "read on the rising edge");
        }
    }

    #[test]
    fn a_free_running_clock_with_a_second_clock_is_not_spi() {
        let a = square(40, 20, 4000);
        let b = square(130, 65, 4000);
        let f = identify([Some(&a), Some(&b)], DT, SWING);
        assert!(f.len() == 2 && f.iter().all(|x| matches!(x.kind, Kind::Clock { .. })), "{f:?}");
    }

    #[test]
    fn analog_shapes_are_told_apart() {
        use std::f64::consts::PI;
        let n = 4000;
        let p = 100.0;
        let sine = wave(|t| 1.0 + (2.0 * PI * t).sin(), p, n);
        assert!(
            matches!(one(&sine)[0].kind, Kind::Sine { freq, .. } if (freq - 10_000.0).abs() < 100.0),
            "{:?}",
            one(&sine)
        );
        let triangle = wave(|t| 1.0 + 4.0 * ((t % 1.0) - 0.5).abs() - 1.0, p, n);
        assert!(matches!(one(&triangle)[0].kind, Kind::Triangle { .. }), "{:?}", one(&triangle));
        let saw = wave(|t| t % 1.0 * 2.0, p, n);
        assert!(matches!(one(&saw)[0].kind, Kind::Sawtooth { rising: true, .. }), "{:?}", one(&saw));
        let falling = wave(|t| (1.0 - t % 1.0) * 2.0, p, n);
        assert!(matches!(one(&falling)[0].kind, Kind::Sawtooth { rising: false, .. }), "{:?}", one(&falling));
        // 50 Hz at 1 ms per sample is mains.
        let mains = identify([Some(&wave(|t| 5.0 * (2.0 * PI * t).sin(), 20.0, 400)), None], 1e-3, SWING);
        assert!(matches!(mains[0].kind, Kind::Mains { freq, .. } if (freq - 50.0).abs() < 1.0), "{mains:?}");
    }

    #[test]
    fn a_sine_of_a_period_and_a_half_is_still_a_sine() {
        // The live 1 kHz sine at 200 µs/div: 2.8 ms of a 1.1 ms period.
        let d = wave(|t| 1.6 + 1.5 * (2.0 * std::f64::consts::PI * (t + 0.2)).sin(), 1100.0, 2800);
        let f = one(&d);
        assert!(matches!(f[0].kind, Kind::Sine { freq, .. } if (freq - 909.0).abs() < 20.0), "{f:?}");
    }

    #[test]
    fn noise_is_noise() {
        let mut seed = 99u32;
        let d: Vec<f32> = (0..4000)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (seed >> 8) as f32 / (1u32 << 24) as f32
            })
            .collect();
        assert!(matches!(one(&d)[0].kind, Kind::Noise { .. }), "{:?}", one(&d));
    }

    #[test]
    fn can_frames_with_good_crcs_are_can() {
        use crate::decode::can::line_bits;
        let mut bits = vec![true; 12];
        for (id, data) in [(0x123, &[0xDE, 0xAD][..]), (0x2A5, &[0x01]), (0x7FF, &[1, 2, 3, 4])] {
            bits.extend(line_bits(id, false, false, data, true, false));
            bits.extend([true; 12]);
        }
        let d: Vec<f32> = bits.iter().flat_map(|&b| std::iter::repeat_n(if b { 3.3 } else { 0.0 }, 10)).collect();
        let f = one(&d);
        assert!(matches!(f[0].kind, Kind::Can { frames: 3, .. }), "{f:?}");
        assert!(matches!(f[0].decoder, Some(Decoder::Can(c)) if !c.dominant_high));
    }

    /// Stretches of (level, seconds) as volts, one sample every `dt`.
    fn stretched(list: &[(bool, f64)], dt: f64) -> Vec<f32> {
        let mut d = Vec::new();
        let mut t = 0.0;
        for &(level, seconds) in list {
            t += seconds;
            while (d.len() as f64) * dt < t {
                d.push(if level { 3.3 } else { 0.0 });
            }
        }
        d
    }

    #[test]
    fn can_fd_frames_that_switch_rates_are_can_fd() {
        use crate::decode::can::fd_line;
        let mut list = vec![(true, 30e-6)];
        for (id, data) in [(0x123, &[0xDE, 0xAD, 0, 0, 0, 0xFF][..]), (0x2A5, &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12])]
        {
            list.extend(fd_line(id, false, true, data, (500e3, 2e6)));
            list.push((true, 30e-6));
        }
        let f = identify([Some(&stretched(&list, 1e-7)), None], 1e-7, SWING);
        let Kind::Can { rate, fd, data_rate, frames } = f[0].kind else { panic!("{f:?}") };
        assert!(
            fd && frames == 2 && (rate - 500e3).abs() < 5e3 && data_rate.is_some_and(|r| (r - 2e6).abs() < 2e4),
            "{f:?}"
        );
        // Classic frames are not called FD.
        let mut bits = vec![true; 12];
        bits.extend(crate::decode::can::line_bits(0x55, false, false, &[1, 2], true, false));
        bits.extend([true; 12]);
        let d: Vec<f32> = bits.iter().flat_map(|&b| std::iter::repeat_n(if b { 3.3 } else { 0.0 }, 10)).collect();
        assert!(matches!(one(&d)[0].kind, Kind::Can { fd: false, data_rate: None, .. }));
    }

    #[test]
    fn a_1_wire_line_is_found_and_triggers_on_the_reset() {
        let mut list = vec![(true, 100e-6)];
        for byte in [0xCCu8, 0x44] {
            // The reset and the presence pulse, once, before the first byte.
            if byte == 0xCC {
                list.extend([(false, 500e-6), (true, 30e-6), (false, 120e-6), (true, 330e-6)]);
            }
            for k in 0..8 {
                let low = if byte >> k & 1 == 1 { 6e-6 } else { 60e-6 };
                list.extend([(false, low), (true, 70e-6 - low)]);
            }
        }
        list.push((true, 200e-6));
        let f = identify([Some(&stretched(&list, 1e-6)), None], 1e-6, SWING);
        assert!(matches!(f[0].kind, Kind::OneWire { resets: 1, bytes: 2 }), "{f:?}");
        assert!(matches!(f[0].decoder, Some(Decoder::OneWire(OneWireSettings { channel: Chan::CH1 }))));
        let t = f[0].trigger.unwrap();
        assert_eq!((t.slope, t.width), (Slope::Falling, Some((WidthIs::Longer, 400e-6))), "{t:?}");
    }

    #[test]
    fn a_missing_or_narrow_pulse_gets_a_pulse_width_trigger() {
        // A missing pulse: wait for a rest longer than between the others.
        let mut d = square(200, 20, 4000);
        d[1400..1420].fill(0.0);
        let t = one(&d)[0].trigger.unwrap();
        let (is, seconds) = t.width.unwrap();
        assert!(t.slope == Slope::Falling && is == WidthIs::Longer, "{t:?}");
        assert!((seconds - 1.5 * 180e-6).abs() < 20e-6, "{seconds}");
        // A glitch: a pulse shorter than half the usual.
        let mut d = square(200, 20, 4000);
        d[1000..1020].fill(0.0);
        d[1005..1008].fill(3.3);
        let f = one(&d);
        let Kind::PulseTrain { anomalies: 1.., .. } = f[0].kind else { panic!("{f:?}") };
        let (is, seconds) = f[0].trigger.unwrap().width.unwrap();
        assert!(is == WidthIs::Shorter && (seconds - 10e-6).abs() < 1e-6, "{is:?} {seconds}");
        // An edge trigger has no width.
        assert!(one(&square(100, 50, 5000))[0].trigger.unwrap().width.is_none());
    }

    #[test]
    fn an_idle_input_beside_a_signal_is_no_signal_and_not_noise() {
        // CH1 a 3.3 V clock; CH2 picks up spikes of 0.4 V at its edges.
        let clock = square(100, 50, 5000);
        let spikes: Vec<f32> = (0..5000).map(|i| if i % 50 < 2 { 0.4 } else { 0.0 }).collect();
        let f = identify([Some(&clock), Some(&spikes)], DT, SWING);
        assert!(matches!(f[0].kind, Kind::Clock { .. }));
        assert!(matches!(f[1].kind, Kind::NoSignal { swing } if (swing - 0.4).abs() < 0.01), "{f:?}");
        assert!(f[1].trigger.is_none() && f[1].decoder.is_none());
        // With the switch off, it stays what it looks like.
        let off =
            identify_with([Some(&clock), Some(&spikes)], DT, SWING, Crosstalk { scale: [1.0; 2], ignored: false });
        assert!(!off.iter().any(|f| matches!(f.kind, Kind::NoSignal { .. })), "{off:?}");
        // A small signal of its own, a clean sine a fifth the size, is not crosstalk.
        let small: Vec<f32> = (0..5000).map(|i| 0.3 * (i as f32 / 17.0).sin()).collect();
        let f = identify([Some(&clock), Some(&small)], DT, SWING);
        assert!(f.iter().any(|f| f.channels == [1] && matches!(f.kind, Kind::Sine { .. })), "{f:?}");
        // Sizes are compared at the inputs: through a ×10 probe CH1's 3.3 V is 0.33 V there,
        // so CH2's 0.4 V is the larger.
        let both =
            identify_with([Some(&clock), Some(&spikes)], DT, SWING, Crosstalk { scale: [10.0, 1.0], ignored: true });
        assert!(!both.iter().any(|f| matches!(f.kind, Kind::NoSignal { .. })), "{both:?}");
    }

    #[test]
    fn nothing_without_samples_or_time() {
        assert!(identify(Default::default(), DT, SWING).is_empty());
        assert!(identify([Some(&[1.0, 2.0]), None], 0.0, SWING).is_empty());
    }
}
