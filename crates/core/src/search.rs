//! Looking for events in captures: edges, pulses of some width, runts, captures whose
//! reading leaves its limits, and the captures whose reading is the rarest. Pure
//! functions over captures.

use crate::settings::Chan;
use serde::{Deserialize, Serialize};

use crate::acquisition::Frame;
use crate::analysis;
use crate::decode::Protocol;
use crate::measure::{self, DelaySettings, Metric};
use crate::settings::{MathOp, Slope, WidthIs, fmt_si};
use crate::softtrig::{self, Decoding, Field, Token};

/// No more matches than this are listed.
pub const MAX_MATCHES: usize = 10_000;
/// How many of the rarest captures are listed.
const RAREST: usize = 10;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum What {
    #[default]
    Edge,
    Pulse,
    Runt,
    Reading,
    Rarest,
    /// Something the serial decoder reads.
    Frame,
}

impl What {
    pub const ALL: [What; 6] = [What::Edge, What::Pulse, What::Runt, What::Reading, What::Rarest, What::Frame];

    pub fn label(self) -> &'static str {
        match self {
            What::Edge => "Edge",
            What::Pulse => "Pulse width",
            What::Runt => "Runt",
            What::Reading => "Reading outside limits",
            What::Rarest => "Rarest reading",
            What::Frame => "Decoded frame",
        }
    }
}

/// Where to look.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Place {
    Screen,
    /// What the scrollback's strip shows.
    #[default]
    Strip,
    All,
}

/// What is looked for among the things a decoder reads.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Wanted {
    #[default]
    Data,
    Address,
    Identifier,
    /// Anything wrong or cut short.
    Error,
}

impl Wanted {
    /// What can be asked of a protocol. An encoder sends no values, only misses.
    pub fn of(protocol: Protocol) -> Vec<Wanted> {
        let values = match protocol {
            Protocol::Quadrature => &[][..],
            p => Field::of(p),
        };
        let named = values.iter().map(|f| match f {
            Field::Data => Wanted::Data,
            Field::Address => Wanted::Address,
            Field::Identifier => Wanted::Identifier,
        });
        named.chain([Wanted::Error]).collect()
    }

    pub fn label(self) -> &'static str {
        match self {
            Wanted::Data => "Data byte",
            Wanted::Address => "Address",
            Wanted::Identifier => "Identifier",
            Wanted::Error => "Errors",
        }
    }
}

/// What to look for.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Query {
    pub what: What,
    pub channel: Chan,
    /// Rising edges, or positive pulses and runts.
    pub rising: bool,
    /// Edges of both directions.
    pub either: bool,
    pub width_is: WidthIs,
    pub width: f64,
    /// Take the levels from the signals searched.
    pub auto_levels: bool,
    /// The level of edges and pulses, and the lower level of runts.
    pub low: f64,
    /// The level a runt fails to reach (positive), from `low` up.
    pub high: f64,
    pub metric: Metric,
    /// The limits a reading must stay within; either may be left open.
    pub min: Option<f64>,
    pub max: Option<f64>,
    /// The decoded value looked for, and which kind it is.
    pub wanted: Wanted,
    pub value: u32,
    /// For an I2C address: only reads, only writes, or either.
    pub read: Option<bool>,
}

impl Default for Query {
    fn default() -> Self {
        Query {
            what: What::Edge,
            channel: Chan::CH1,
            rising: true,
            either: false,
            width_is: WidthIs::Shorter,
            width: 1e-4,
            auto_levels: true,
            low: 0.8,
            high: 2.0,
            metric: Metric::Frequency,
            min: None,
            max: None,
            wanted: Wanted::Data,
            value: 0x55,
            read: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Match {
    /// Number of the capture it is in.
    pub seq: u64,
    /// Where in the capture, in seconds from its trigger; `None` for a whole capture.
    pub span: Option<(f64, f64)>,
    pub text: String,
}

/// The levels a query works with: those set, or made from the two levels of the
/// channel (`levels::find`), the lowest and highest over all captures searched.
pub fn levels(frames: &[&Frame], q: &Query, from: f64, to: f64) -> Option<(f64, f64)> {
    if !q.auto_levels {
        return Some((q.low.min(q.high), q.low.max(q.high)));
    }
    let (mut lo, mut hi) = (f64::MAX, f64::MIN);
    for f in frames {
        let Some(d) = &f.ch[q.channel] else { continue };
        let min_swing = crate::analysis::min_swing(&f.settings, q.channel.index());
        if let Some((low, high)) = crate::levels::find(&d[f.range(from, to, d.len())], min_swing) {
            (lo, hi) = (lo.min(low), hi.max(high));
        }
    }
    (lo < hi).then(|| levels_between(q.what, lo, hi))
}

/// The levels of a signal that goes from `lo` to `hi`.
pub(crate) fn levels_between(what: What, lo: f64, hi: f64) -> (f64, f64) {
    match what {
        // A runt stops short of three quarters of the way.
        What::Runt => (lo + 0.25 * (hi - lo), lo + 0.75 * (hi - lo)),
        _ => ((lo + hi) / 2.0, (lo + hi) / 2.0),
    }
}

/// Finds runts in samples that come in parts.
#[derive(Default, Clone, Copy)]
pub(crate) struct Runts {
    seen_below: bool,
    /// Where the excursion began and how far it went.
    out: Option<(u64, f32)>,
}

impl Runts {
    /// An excursion ends a little below the level, so that noise on it ends nothing:
    /// but not lower than the signal goes, to `floor`.
    pub fn margin(low: f32, high: f32, floor: f32) -> f32 {
        (0.1 * (high - low)).min(0.5 * (low - floor)).max(0.0)
    }

    /// Take sample number `i`. Where it ends a runt: its first and this sample, and
    /// how far it went.
    pub fn push(&mut self, i: u64, v: f32, low: f32, high: f32, margin: f32) -> Option<(u64, u64, f32)> {
        match &mut self.out {
            None => {
                if v < low {
                    self.seen_below = true;
                } else if self.seen_below {
                    self.out = Some((i, v));
                }
                None
            }
            Some((start, peak)) => {
                *peak = peak.max(v);
                let ended = (v < low - margin).then_some((*start, i, *peak));
                if ended.is_some() {
                    self.out = None;
                    self.seen_below = true;
                }
                ended.filter(|r| r.2 < high)
            }
        }
    }
}

/// Excursions from below `low` that come back without reaching `high`. Of a signal
/// given upside down these are the negative runts.
pub(crate) fn runts(d: impl Iterator<Item = f32> + Clone, low: f32, high: f32) -> Vec<(usize, usize, f32)> {
    let margin = Runts::margin(low, high, d.clone().fold(f32::MAX, f32::min));
    let mut found = Runts::default();
    d.enumerate()
        .filter_map(|(i, v)| found.push(i as u64, v, low, high, margin))
        .map(|(a, b, peak)| (a as usize, b as usize, peak))
        .collect()
}

pub(crate) fn pulse_fits(width: f64, dt: f64, is: WidthIs, wanted: f64) -> bool {
    match is {
        WidthIs::Longer => width > wanted,
        WidthIs::Shorter => width < wanted,
        WidthIs::Equal => (width - wanted).abs() <= (0.05 * wanted).max(2.0 * dt),
    }
}

/// The events of one capture between two times.
fn events(f: &Frame, q: &Query, levels: (f64, f64), from: f64, to: f64) -> Vec<Match> {
    let Some(d) = &f.ch[q.channel] else { return Vec::new() };
    let r = f.range(from, to, d.len());
    let t0 = f.t0 + r.start as f64 * f.dt;
    let d = &d[r];
    let found = |span: (f64, f64), text: String| Match { seq: f.seq, span: Some(span), text };
    let noise = analysis::min_swing(&f.settings, q.channel.index());
    let unit = f.settings.ch[q.channel].unit();
    match q.what {
        What::Edge | What::Pulse => {
            let level = levels.0;
            let (min, max) = d.iter().fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
            let hyst = (0.1 * (max - min) as f64).max(noise / 2.0);
            let edges = |slope| measure::edges(d, t0, f.dt, level, hyst, slope);
            if q.what == What::Edge {
                let mut all = Vec::new();
                for (slope, name, wanted) in
                    [(Slope::Rising, "rising edge", q.rising), (Slope::Falling, "falling edge", !q.rising)]
                {
                    if wanted || q.either {
                        all.extend(edges(slope).into_iter().map(|t| found((t, t), name.into())));
                    }
                }
                all.sort_by(|a, b| a.span.unwrap().0.total_cmp(&b.span.unwrap().0));
                all
            } else {
                let first = if q.rising { Slope::Rising } else { Slope::Falling };
                let (begins, ends) = (edges(first), edges(first.other()));
                begins
                    .iter()
                    .filter_map(|&a| {
                        let b = *ends.get(ends.partition_point(|&e| e <= a))?;
                        pulse_fits(b - a, f.dt, q.width_is, q.width)
                            .then(|| found((a, b), format!("pulse {}", fmt_si(b - a, "s"))))
                    })
                    .collect()
            }
        }
        What::Runt => {
            let (low, high) = (levels.0 as f32, levels.1 as f32);
            let list =
                if q.rising { runts(d.iter().copied(), low, high) } else { runts(d.iter().map(|v| -v), -high, -low) };
            list.into_iter()
                .map(|(a, b, peak)| {
                    let peak = if q.rising { peak } else { -peak } as f64;
                    let span = (t0 + a as f64 * f.dt, t0 + b as f64 * f.dt);
                    found(span, format!("runt to {peak:.3} {unit}, {}", fmt_si(span.1 - span.0, "s")))
                })
                .collect()
        }
        What::Reading | What::Rarest | What::Frame => Vec::new(),
    }
}

impl Query {
    /// What is looked for: the one chosen, if the protocol has it.
    pub fn wanted_of(&self, protocol: Protocol) -> Wanted {
        let all = Wanted::of(protocol);
        if all.contains(&self.wanted) { self.wanted } else { all[0] }
    }

    /// Whether something the decoder read is what is looked for.
    pub fn takes(&self, t: &Token, protocol: Protocol) -> bool {
        let field = match self.wanted_of(protocol) {
            Wanted::Error => return t.error,
            Wanted::Data => Field::Data,
            Wanted::Address => Field::Address,
            Wanted::Identifier => Field::Identifier,
        };
        let direction = field != Field::Address || self.read.is_none_or(|r| t.read == Some(r));
        !t.error && t.field == Some(field) && t.value == self.value && direction
    }
}

/// What the decoder reads of one capture that is looked for.
pub fn frames(f: &Frame, d: &Decoding, q: &Query, from: f64, to: f64) -> Vec<Match> {
    let found = softtrig::tokens(f, d, from, to).into_iter().filter(|t| q.takes(t, d.protocol));
    let found = found.map(|t| Match { seq: f.seq, span: Some(t.span), text: t.text });
    found.take(MAX_MATCHES).collect()
}

/// The chosen reading of each capture that has it.
fn readings(frames: &[&Frame], q: &Query, from: f64, to: f64) -> Vec<(u64, f64, &'static str)> {
    let delay = DelaySettings::default();
    frames
        .iter()
        .filter_map(|f| {
            let a = analysis::analyze(f, from, to, &delay, MathOp::Off);
            let c = q.channel;
            // An overloaded capture reads wrong.
            let m = a.meas[c].filter(|_| !a.clipped[c])?;
            Some((f.seq, q.metric.value(&m)?, f.settings.ch[c].unit()))
        })
        .collect()
}

/// Which of these readings are the rarest, the rarest first, each with the median
/// they are away from.
pub(crate) fn rarest(values: &[f64]) -> Vec<(usize, f64)> {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let Some(&median) = sorted.get(sorted.len() / 2) else { return Vec::new() };
    let mut order: Vec<usize> = (0..values.len()).collect();
    order.sort_by(|&a, &b| (values[b] - median).abs().total_cmp(&(values[a] - median).abs()));
    order.into_iter().take(RAREST).filter(|&i| values[i] != median).map(|i| (i, median)).collect()
}

/// Everything that matches, in the order of the captures; the rarest readings in the
/// order of how rare they are. Only the part of each capture between `from` and `to`
/// is looked at.
pub fn search(frames: &[&Frame], q: &Query, from: f64, to: f64) -> Vec<Match> {
    let text = |v: f64, unit: &str| format!("{} {}", q.metric.label(), q.metric.format_in(v, unit));
    let whole = |seq, text| Match { seq, span: None, text };
    let mut out = match q.what {
        What::Edge | What::Pulse | What::Runt => {
            let Some(levels) = levels(frames, q, from, to) else { return Vec::new() };
            let mut out = Vec::new();
            for f in frames {
                out.extend(events(f, q, levels, from, to));
                if out.len() >= MAX_MATCHES {
                    break;
                }
            }
            out
        }
        // Needs the decoder's settings: `frames`.
        What::Frame => Vec::new(),
        What::Reading => readings(frames, q, from, to)
            .into_iter()
            .filter(|&(_, v, _)| q.min.is_some_and(|m| v < m) || q.max.is_some_and(|m| v > m))
            .map(|(seq, v, unit)| whole(seq, text(v, unit)))
            .collect(),
        What::Rarest => {
            let all = readings(frames, q, from, to);
            rarest(&all.iter().map(|r| r.1).collect::<Vec<_>>())
                .into_iter()
                .map(|(i, median)| {
                    let (seq, v, unit) = all[i];
                    let from_median = q.metric.format_in(v - median, unit);
                    whole(seq, format!("{} ({from_median} from the median)", text(v, unit)))
                })
                .collect()
        }
    };
    out.truncate(MAX_MATCHES);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;
    use crate::testutil::{DT, frame, square};

    fn capture(seq: u64, d: Vec<f32>) -> Frame {
        let mut f = frame(Settings::default(), [Some(d), None]);
        f.seq = seq;
        f
    }

    /// 0 V with pulses given as (start, length, height) in samples and volts.
    fn pulses(list: &[(usize, usize, f32)]) -> Vec<f32> {
        let mut d = vec![0.0; 1000];
        for &(start, len, height) in list {
            d[start..start + len].fill(height);
        }
        d
    }

    fn run(frames: &[Frame], q: Query) -> Vec<Match> {
        search(&frames.iter().collect::<Vec<_>>(), &q, 0.0, 1.0)
    }

    #[test]
    fn edges_of_either_direction_come_in_order() {
        let f = capture(1, pulses(&[(100, 50, 3.0), (300, 200, 3.0)]));
        let rising = run(std::slice::from_ref(&f), Query::default());
        assert_eq!(rising.len(), 2);
        assert!((rising[0].span.unwrap().0 - 99.5 * DT).abs() < DT);
        let both = run(&[f], Query { either: true, ..Query::default() });
        assert_eq!(both.iter().map(|m| m.text.chars().next().unwrap()).collect::<String>(), "rfrf");
    }

    #[test]
    fn pulses_are_found_by_width_and_direction() {
        let f = [capture(1, pulses(&[(100, 50, 3.0), (300, 200, 3.0), (700, 50, 3.0)]))];
        let q = Query { what: What::Pulse, ..Query::default() };
        let short = run(&f, Query { width: 100e-6, ..q });
        assert_eq!(short.len(), 2);
        let long = run(&f, Query { width_is: WidthIs::Longer, width: 100e-6, ..q });
        assert_eq!(long.len(), 1);
        assert!((long[0].span.unwrap().1 - long[0].span.unwrap().0 - 200e-6).abs() < DT);
        assert_eq!(run(&f, Query { width_is: WidthIs::Equal, width: 50e-6, ..q }).len(), 2);
        // The gaps between them are the negative pulses.
        let gaps = run(&f, Query { rising: false, width_is: WidthIs::Longer, width: 180e-6, ..q });
        assert_eq!(gaps.len(), 1);
    }

    #[test]
    fn runts_stop_short_of_the_high_level() {
        let f = [capture(1, pulses(&[(100, 50, 3.0), (300, 40, 1.5), (500, 50, 3.0), (700, 30, 0.3)]))];
        let q = Query { what: What::Runt, ..Query::default() };
        let found = run(&f, q);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!((found[0].span.unwrap().0 - 300.0 * DT).abs() < 1e-12);
        assert!(found[0].text.starts_with("runt to 1.500 V"));
        // Levels set by hand reach the small one too.
        let by_hand = Query { auto_levels: false, low: 0.2, high: 2.5, ..q };
        assert_eq!(run(&f, by_hand).len(), 2);
        // A dip that stops short of the low level is a negative runt.
        let mut d = vec![3.0; 1000];
        d[100..200].fill(0.0);
        d[400..450].fill(1.5);
        d[600..700].fill(0.0);
        let found = run(&[capture(1, d)], Query { rising: false, ..q });
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].text.starts_with("runt to 1.500 V"), "{}", found[0].text);
    }

    #[test]
    fn captures_whose_reading_leaves_the_limits_or_is_rare_are_found() {
        let frames: Vec<Frame> = (0..30)
            .map(|n| {
                let period = if n == 17 { 50 } else { 100 + (n as usize % 2) };
                capture(n, square(1000, period, 0, 0.0, 3.0))
            })
            .collect();
        let q = Query { what: What::Reading, max: Some(15e3), ..Query::default() };
        let found = run(&frames, q);
        assert_eq!(found.iter().map(|m| m.seq).collect::<Vec<_>>(), [17]);
        assert!(found[0].span.is_none());
        assert_eq!(run(&frames, Query { max: None, min: Some(9.95e3), ..q }).len(), 14);
        assert!(run(&frames, Query { max: None, ..q }).is_empty());
        let rare = run(&frames, Query { what: What::Rarest, ..q });
        assert_eq!((rare[0].seq, rare.len()), (17, RAREST));
        // Where all are alike, none is rare.
        let alike: Vec<Frame> = (0..5).map(|n| capture(n, square(1000, 100, 0, 0.0, 3.0))).collect();
        assert!(run(&alike, Query { what: What::Rarest, ..q }).is_empty());
    }
}
