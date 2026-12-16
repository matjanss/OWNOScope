//! What a scope can do: a base every scope has (channels, ranges, sample rates, an
//! edge trigger) and optional groups, `None` or empty where it has not got them. The
//! window offers what is here; a driver refuses or rounds what is not.

use std::ops::RangeInclusive;

use super::setup::{Coupling, TriggerKind};

#[derive(Clone, Debug, PartialEq)]
pub struct Capabilities {
    pub channels: usize,
    /// Volts per division at the input, from the smallest.
    pub volts_per_div: Vec<f64>,
    /// For each of `volts_per_div`, how far the offset reaches either way, in volts.
    pub offset_limit: Vec<f64>,
    pub couplings: Vec<Coupling>,
    /// Seconds per division offered, from the fastest. The fastest may be shorter than
    /// the scope samples: the trace is then drawn between the samples.
    pub time_per_div: Vec<f64>,
    pub sample_rates: Rates,
    /// Samples of each channel in one capture.
    pub record: usize,
    /// Samples of them over ten divisions of the screen, where the timebase is too slow
    /// for the highest rate.
    pub on_screen: usize,
    /// Bits of the converter.
    pub bits: u8,
    pub trigger: Triggering,
    pub peak_detect: bool,
    pub roll: Option<Roll>,
    pub streaming: Option<Streaming>,
    /// Each capture carries the frequency the scope counted on its channels.
    pub counter: bool,
    /// It sets its own zero and gain (`Scope::calibration`).
    pub calibration: bool,
    /// It needs firmware from a file before it captures (`driver::Request`).
    pub firmware: bool,
    /// A connector that puts out the trigger or a level (`Scope::multi_port`).
    pub multi_port: bool,
    /// It keeps a probe factor for each channel itself (`Scope::probes`).
    pub own_probe: bool,
    /// The cut-off, in hertz, of a low-pass each input can switch on.
    pub bandwidth_limit: Option<f64>,
    /// It has to be left alone between one waveform and the next
    /// (`Scope::set_fetch_pause`).
    pub fetch_pause: bool,
    /// The lengths its records can be chosen from (`Scope::set_record`), empty if
    /// there is no choice; `record` and `on_screen` are those of the one chosen.
    pub records: Vec<usize>,
}

impl Capabilities {
    /// The place in `volts_per_div` nearest to `volts` (on a log scale).
    pub fn nearest_range(&self, volts: f64) -> usize {
        nearest(&self.volts_per_div, volts)
    }

    /// The offset limit of the range nearest to `volts_per_div`.
    pub fn offset_limit_at(&self, volts_per_div: f64) -> f64 {
        self.offset_limit.get(self.nearest_range(volts_per_div)).copied().unwrap_or(0.0)
    }
}

/// The steps 1, 2, 5, 10, … from `from` to `to`, both among them.
pub fn one_two_five(from: f64, to: f64) -> Vec<f64> {
    let first = from.log10().floor() as i32;
    let last = to.log10().ceil() as i32;
    // Written out and read, so that 2e-9 is the same number as in the source.
    let step = |m: u32, decade: i32| format!("{m}e{decade}").parse::<f64>().expect("a number");
    let steps = (first..=last).flat_map(|decade| [1, 2, 5].map(|m| step(m, decade)));
    steps.filter(|v| (from * 0.999..=to * 1.001).contains(v)).collect()
}

/// The place in `list` nearest to `value` on a log scale; 0 for an empty list.
pub fn nearest(list: &[f64], value: f64) -> usize {
    let distance = |x: f64| (x.ln() - value.ln()).abs();
    (0..list.len()).min_by(|&a, &b| distance(list[a]).total_cmp(&distance(list[b]))).unwrap_or(0)
}

/// The sample rates a scope takes.
#[derive(Clone, Debug, PartialEq)]
pub enum Rates {
    /// A clock divided by any whole number from 1 to `max_divider`.
    Divided { clock: f64, max_divider: u32 },
    /// These, from the slowest.
    List(Vec<f64>),
}

impl Rates {
    pub fn max(&self) -> f64 {
        match self {
            Rates::Divided { clock, .. } => *clock,
            Rates::List(list) => list.last().copied().unwrap_or(0.0),
        }
    }

    /// The rate the scope takes for `rate`: the nearest it has.
    pub fn nearest(&self, rate: f64) -> f64 {
        match self {
            Rates::Divided { clock, max_divider } => clock / (clock / rate).round().clamp(1.0, *max_divider as f64),
            Rates::List(list) => list.get(nearest(list, rate)).copied().unwrap_or(rate),
        }
    }
}

/// What the scope's own trigger does.
#[derive(Clone, Debug, PartialEq)]
pub struct Triggering {
    /// The kinds offered, the edge always among them; each says whether captures may
    /// be trusted to hold what triggered them.
    pub kinds: Vec<KindOffered>,
    /// The channels a video trigger can wait on.
    pub video_channels: Vec<usize>,
    /// An external trigger input.
    pub external: bool,
    /// Each channel can wait for its own trigger.
    pub alternate: bool,
    /// Seconds.
    pub holdoff: RangeInclusive<f64>,
    /// The widths a pulse or slope trigger compares with, in seconds.
    pub width: RangeInclusive<f64>,
    /// How far from the centre line a level may be, in divisions.
    pub level_divisions: f64,
}

impl Triggering {
    pub fn offers(&self, kind: TriggerKind) -> bool {
        self.kinds.iter().any(|k| k.kind == kind)
    }

    /// Whether a capture is sure to hold what made the scope trigger: where it is not,
    /// the core checks the samples itself.
    pub fn trusted(&self, kind: TriggerKind) -> bool {
        self.kinds.iter().any(|k| k.kind == kind && k.trusted)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KindOffered {
    pub kind: TriggerKind,
    pub trusted: bool,
}

/// The scope hands out the newest samples all the time at slow rates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Roll {
    /// Below this sample rate.
    pub below: f64,
}

/// The scope hands out every sample without gaps (`Acquisition::Stream`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Streaming {
    /// Up to this sample rate.
    pub up_to: f64,
}
