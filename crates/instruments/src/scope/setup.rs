//! What a scope is asked to do, in what its inputs see: volts at the input (no probe
//! factor, no current display, never inverted), seconds and samples per second. The
//! core turns the user's settings into a `Setup`; the driver turns it into commands and
//! hands back what the scope took.

/// The whole setting of a scope.
#[derive(Clone, Debug, PartialEq)]
pub struct Setup {
    /// One for each channel the scope has (`Capabilities::channels`).
    pub channels: Vec<Channel>,
    /// Seconds per division, from `Capabilities::time_per_div`: ten of them are the
    /// screen a capture is to fill. A scope set by its sample rate goes by that alone,
    /// and what it says of this is not taken back (`setup::take` in the core).
    pub time_per_div: f64,
    /// Samples per second.
    pub sample_rate: f64,
    /// Where the trigger sits in the record: 0 at its start, 1 at its end.
    pub trigger_at: f64,
    /// Keep the highest and lowest reading between samples (`Capabilities::peak_detect`).
    pub peak_detect: bool,
    pub trigger: Trigger,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Channel {
    pub on: bool,
    pub coupling: Coupling,
    /// Volts at the input for one division, from `Capabilities::volts_per_div`.
    pub volts_per_div: f64,
    /// The voltage at the input that the centre line of the screen shows.
    pub offset: f64,
    /// The probe factor, for a scope that keeps one itself (`Capabilities::own_probe`):
    /// what it shows on its own screen goes by it. The volts here do not. 1 elsewhere.
    pub probe: f64,
    /// The scope's own low-pass (`Capabilities::bandwidth_limit`).
    pub bandwidth_limit: bool,
}

impl Channel {
    /// Divisions from the centre line (up is positive) at which a voltage at the input
    /// shows.
    pub fn divisions(&self, volts: f64) -> f64 {
        (volts - self.offset) / self.volts_per_div
    }

    /// The converter step (`steps_per_div` to a division, 0 at the centre line) a
    /// voltage at the input falls on. A value halfway between two steps, give or take
    /// the noise of floating point, goes away from zero, so that the same setting
    /// always gives the same step.
    pub fn steps(&self, volts: f64, steps_per_div: f64) -> f64 {
        let exact = self.divisions(volts) * steps_per_div;
        ((exact * 1e6).round() / 1e6).round()
    }

    /// The voltage at the input that shows `divisions` from the centre line.
    pub fn volts(&self, divisions: f64) -> f64 {
        self.offset + divisions * self.volts_per_div
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Coupling {
    DC,
    AC,
    /// The input is disconnected and the channel shows its zero.
    Ground,
}

/// What the scope's trigger does.
#[derive(Clone, Debug, PartialEq)]
pub struct Trigger {
    pub sweep: Sweep,
    pub on: TriggerOn,
}

/// When the scope hands out captures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sweep {
    /// Also without a trigger, after a while.
    Auto,
    /// Only after a trigger.
    Normal,
    /// One triggered capture, then it stops.
    Single,
}

/// What the trigger waits for, and where.
#[derive(Clone, Debug, PartialEq)]
pub enum TriggerOn {
    /// One channel's signal.
    Channel { channel: usize, condition: Condition },
    /// An edge on the external input (`Triggering::external`).
    External { slope: Slope, holdoff: f64 },
    /// Each channel waits for its own condition, one for each channel
    /// (`Triggering::alternate`).
    Alternate(Vec<Condition>),
}

/// What one channel's trigger waits for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Condition {
    pub kind: Kind,
    /// The edge; for a pulse, rising is a positive pulse.
    pub slope: Slope,
    /// Volts at the input.
    pub level: f64,
    /// Seconds after a trigger in which the next one is ignored.
    pub holdoff: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// The signal crossing `level`.
    Edge,
    /// A pulse whose width compares with `width` seconds, at its end.
    Pulse { width_is: WidthIs, width: f64 },
    /// An edge going from one level to the other in a time that compares with `width`.
    Slope { other_level: f64, width_is: WidthIs, width: f64 },
    /// The synchronisation of an analog video signal.
    Video(Video),
}

impl Kind {
    pub fn name(&self) -> TriggerKind {
        match self {
            Kind::Edge => TriggerKind::Edge,
            Kind::Pulse { .. } => TriggerKind::Pulse,
            Kind::Slope { .. } => TriggerKind::Slope,
            Kind::Video(_) => TriggerKind::Video,
        }
    }
}

/// The kinds of trigger without their values, for `Capabilities`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TriggerKind {
    Edge,
    Pulse,
    Slope,
    Video,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slope {
    Rising,
    Falling,
}

impl Slope {
    pub fn other(self) -> Slope {
        match self {
            Slope::Rising => Slope::Falling,
            Slope::Falling => Slope::Rising,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WidthIs {
    Longer,
    Equal,
    Shorter,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Video {
    pub standard: VideoStandard,
    pub sync: VideoSync,
    /// The line of `VideoSync::LineNumber`, from 1.
    pub line: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VideoStandard {
    Ntsc,
    Pal,
    Secam,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VideoSync {
    Line,
    Field,
    Odd,
    Even,
    LineNumber,
}
