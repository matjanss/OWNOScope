//! Scope settings shared between the UI and the acquisition thread.

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::limits::Limits;
pub use ownoscope_instruments::scope::MAX_CHANNELS;

/// A list of the first few channels' things, with the rest left empty.
pub fn pad<T: Default, const N: usize>(few: [T; N]) -> [T; MAX_CHANNELS] {
    let mut few = few.into_iter();
    std::array::from_fn(|_| few.next().unwrap_or_default())
}

/// The VDS1022's volts and seconds per division: for files that say neither, and OWON's
/// own files. What the scope in use has is in `Settings::limits`.
pub use ownoscope_instruments::owon_vds::{TIME_PER_DIV as TDIV, VOLTS_PER_DIV as VDIV};

pub const HDIVS: f64 = 10.0;
pub const VDIVS: f64 = 8.0;
/// ADC counts per vertical division (8-bit ADC, +-4 divisions on screen).
pub const COUNTS_PER_DIV: f64 = 25.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Coupling {
    DC,
    AC,
    GND,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Slope {
    Rising,
    Falling,
}

impl Slope {
    pub fn symbol(self) -> &'static str {
        match self {
            Slope::Rising => "↑",
            Slope::Falling => "↓",
        }
    }

    pub fn other(self) -> Slope {
        match self {
            Slope::Rising => Slope::Falling,
            Slope::Falling => Slope::Rising,
        }
    }
}

/// What the trigger waits for.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum TrigKind {
    /// The signal crossing a level.
    #[default]
    Edge,
    /// A pulse of a certain width, at its end.
    Pulse,
    /// An edge that takes a certain time from one level to another, at the second.
    Slope,
    /// The synchronisation of an analog video signal, on CH1.
    Video,
}

/// The television standard of a video signal.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum VideoStandard {
    #[default]
    Ntsc,
    Pal,
    Secam,
}

impl VideoStandard {
    pub const ALL: [VideoStandard; 3] = [VideoStandard::Ntsc, VideoStandard::Pal, VideoStandard::Secam];

    pub fn label(self) -> &'static str {
        match self {
            VideoStandard::Ntsc => "NTSC",
            VideoStandard::Pal => "PAL",
            VideoStandard::Secam => "SECAM",
        }
    }

    /// Lines in a picture.
    pub fn lines(self) -> u32 {
        match self {
            VideoStandard::Ntsc => 525,
            VideoStandard::Pal | VideoStandard::Secam => 625,
        }
    }
}

/// What of a video signal the trigger waits for.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum VideoSync {
    /// The start of any line.
    #[default]
    Line,
    /// The start of either field.
    Field,
    Odd,
    Even,
    /// The start of one line, by its number.
    LineNumber,
}

impl VideoSync {
    pub const ALL: [VideoSync; 5] =
        [VideoSync::Line, VideoSync::Field, VideoSync::Odd, VideoSync::Even, VideoSync::LineNumber];

    pub fn label(self) -> &'static str {
        match self {
            VideoSync::Line => "Every line",
            VideoSync::Field => "Every field",
            VideoSync::Odd => "Odd fields",
            VideoSync::Even => "Even fields",
            VideoSync::LineNumber => "One line",
        }
    }
}

/// How the time measured by a pulse or slope trigger compares with the one set.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum WidthIs {
    #[default]
    Longer,
    Equal,
    Shorter,
}

impl WidthIs {
    pub fn symbol(self) -> &'static str {
        match self {
            WidthIs::Longer => ">",
            WidthIs::Equal => "≈",
            WidthIs::Shorter => "<",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum TrigMode {
    Auto,
    Normal,
    Single,
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum MathOp {
    Off,
    Add(Pair),
    Sub(Pair),
    Mul(Pair),
    Div(Pair),
    /// The first of the pair upside down.
    Inv1(Pair),
    /// The second of the pair upside down.
    Inv2(Pair),
    /// An expression over the channels.
    Formula(crate::formula::Formula),
}

impl MathOp {
    /// Which channels the math trace is made from.
    pub fn sources(self) -> [bool; MAX_CHANNELS] {
        let used: &[Chan] = match self {
            MathOp::Off => &[],
            MathOp::Inv1(p) => &[p.a()],
            MathOp::Inv2(p) => &[p.b()],
            MathOp::Formula(f) => return f.sources(),
            MathOp::Add(p) | MathOp::Sub(p) | MathOp::Mul(p) | MathOp::Div(p) => &p.both(),
        };
        std::array::from_fn(|c| used.iter().any(|u| u.index() == c))
    }

    /// The channels of an operation that has a pair.
    pub fn pair(self) -> Option<Pair> {
        match self {
            MathOp::Off | MathOp::Formula(_) => None,
            MathOp::Add(p) | MathOp::Sub(p) | MathOp::Mul(p) | MathOp::Div(p) => Some(p),
            MathOp::Inv1(p) | MathOp::Inv2(p) => Some(p),
        }
    }

    /// The same operation on other channels.
    pub fn with_pair(self, p: Pair) -> MathOp {
        match self {
            MathOp::Off => MathOp::Off,
            MathOp::Formula(f) => MathOp::Formula(f),
            MathOp::Add(_) => MathOp::Add(p),
            MathOp::Sub(_) => MathOp::Sub(p),
            MathOp::Mul(_) => MathOp::Mul(p),
            MathOp::Div(_) => MathOp::Div(p),
            MathOp::Inv1(_) => MathOp::Inv1(p),
            MathOp::Inv2(_) => MathOp::Inv2(p),
        }
    }
}

/// Where the signal comes from. Saved as a connection string: `auto`, `scope`, `demo`,
/// `sound` or one device's (`owon-vds:usb:<serial>`); versions up to run 49 saved
/// `Auto`, `Scope`, `Demo` or `Sound`, which are read the same.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SourcePref {
    /// Use a scope when one is plugged in, otherwise show the demo signal.
    Auto,
    /// Any real scope, and nothing until one is found.
    Scope,
    /// This one device, and nothing until it is found.
    Device(Connection),
    /// Only the built-in demo signal.
    Demo,
    /// The computer's sound input.
    Sound,
}

impl SourcePref {
    /// Its connection string.
    pub fn text(&self) -> &str {
        match self {
            SourcePref::Auto => "auto",
            SourcePref::Scope => "scope",
            SourcePref::Device(c) => c.text(),
            SourcePref::Demo => "demo",
            SourcePref::Sound => "sound",
        }
    }

    /// From a connection string; `None` for an empty one or one too long to keep.
    pub fn parse(text: &str) -> Option<SourcePref> {
        let text = text.trim();
        Some(match text.to_ascii_lowercase().as_str() {
            "auto" => SourcePref::Auto,
            "scope" => SourcePref::Scope,
            "demo" => SourcePref::Demo,
            "sound" => SourcePref::Sound,
            "" => return None,
            _ => SourcePref::Device(Connection::new(text)?),
        })
    }

    /// The device a connection string asks for; `None` for any scope.
    pub fn device(&self) -> Option<&str> {
        match self {
            SourcePref::Device(c) => Some(c.text()),
            _ => None,
        }
    }

    /// Only a real scope, never the demo signal in its place.
    pub fn scope_only(&self) -> bool {
        matches!(self, SourcePref::Scope | SourcePref::Device(_))
    }
}

impl Serialize for SourcePref {
    fn serialize<S: Serializer>(&self, out: S) -> Result<S::Ok, S::Error> {
        out.serialize_str(self.text())
    }
}

impl<'de> Deserialize<'de> for SourcePref {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Saved {
            Text(String),
            Other(serde::de::IgnoredAny),
        }
        // One that cannot be read leaves the choice to the program.
        Ok(match Saved::deserialize(from)? {
            Saved::Text(t) => SourcePref::parse(&t).unwrap_or(SourcePref::Auto),
            Saved::Other(_) => SourcePref::Auto,
        })
    }
}

/// A device's connection string, kept in place so that the settings stay a plain
/// value that is cheap to copy.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Connection {
    bytes: [u8; Connection::BYTES],
    len: u8,
}

impl Connection {
    /// Longest connection string, in bytes.
    pub const BYTES: usize = 96;

    /// `None` when it does not fit, or holds spaces or control characters.
    pub fn new(text: &str) -> Option<Connection> {
        if text.is_empty() || text.len() > Self::BYTES || text.chars().any(|c| c.is_control() || c.is_whitespace()) {
            return None;
        }
        let mut c = Connection { bytes: [0; Self::BYTES], len: text.len() as u8 };
        c.bytes[..text.len()].copy_from_slice(text.as_bytes());
        Some(c)
    }

    pub fn text(&self) -> &str {
        std::str::from_utf8(&self.bytes[..self.len as usize]).unwrap_or_default()
    }
}

impl std::fmt::Debug for Connection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}", self.text())
    }
}

/// How the samples of a capture are made.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Acquire {
    /// One converter reading for each sample.
    #[default]
    Sample,
    /// The scope keeps the highest and the lowest reading of each pair of samples, so
    /// that pulses between them show.
    Peak,
    /// Each sample is the mean of its neighbours: less noise and finer steps, less
    /// bandwidth.
    HighRes,
}

impl Acquire {
    pub const ALL: [Acquire; 3] = [Acquire::Sample, Acquire::Peak, Acquire::HighRes];

    pub fn label(self) -> &'static str {
        match self {
            Acquire::Sample => "Sample",
            Acquire::Peak => "Peak detect",
            Acquire::HighRes => "High resolution",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum CursorMode {
    Off,
    Time,
    Volts,
}

/// Longest name of a channel, in bytes.
pub const NAME_BYTES: usize = 24;

/// What the user calls a channel; empty when it has no name. Kept in place, so that
/// the settings stay a plain value that is cheap to copy.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub struct Name {
    bytes: [u8; NAME_BYTES],
    len: u8,
}

impl Name {
    /// As much of a text as fits, without line breaks.
    pub fn new(text: &str) -> Name {
        let mut name = Name::default();
        for c in text.chars().filter(|c| !c.is_control()) {
            let at = name.len as usize;
            if at + c.len_utf8() > NAME_BYTES {
                break;
            }
            c.encode_utf8(&mut name.bytes[at..]);
            name.len += c.len_utf8() as u8;
        }
        name
    }

    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.bytes[..self.len as usize]).unwrap_or_default()
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
}

impl std::fmt::Debug for Name {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.as_str().fmt(f)
    }
}

impl Serialize for Name {
    fn serialize<S: Serializer>(&self, out: S) -> Result<S::Ok, S::Error> {
        out.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for Name {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        Ok(Name::new(&String::deserialize(from)?))
    }
}

/// What the software filter of a channel keeps.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Filter {
    #[default]
    LowPass,
    HighPass,
    BandPass,
    BandStop,
}

impl Filter {
    pub const ALL: [Filter; 4] = [Filter::LowPass, Filter::HighPass, Filter::BandPass, Filter::BandStop];

    pub fn label(self) -> &'static str {
        match self {
            Filter::LowPass => "Low-pass",
            Filter::HighPass => "High-pass",
            Filter::BandPass => "Band-pass",
            Filter::BandStop => "Band-stop",
        }
    }

    /// Whether it lies between two frequencies.
    pub fn is_band(self) -> bool {
        matches!(self, Filter::BandPass | Filter::BandStop)
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ChannelSettings {
    pub name: Name,
    pub on: bool,
    /// Volts per division at the input (with a x1 probe), one of `Limits::volts`.
    pub volts_per_div: f64,
    /// How versions up to 0.6.5 saved it: a place in `VDIV`. `sanitize` converts it.
    #[serde(rename = "vdiv_idx", skip_serializing)]
    pub old_range: usize,
    pub coupling: Coupling,
    /// Probe attenuation, within `PROBE_RANGE`.
    pub probe: f64,
    /// Position of the 0 V line in divisions from the centre (+ is up).
    pub offset_div: f64,
    /// Cut-off of the software filter in hertz, the lower edge of a band; 0 is off.
    /// The name is from when there was only the low-pass.
    pub low_pass: f64,
    pub filter: Filter,
    /// The upper edge of a band-pass or band-stop filter.
    pub upper: f64,
    /// The scope's own low-pass (`Capabilities::bandwidth_limit`), where it has one.
    pub bandwidth_limit: bool,
    /// Show and measure the channel upside down.
    pub invert: bool,
    /// The input carries a current: show amps instead of volts.
    pub current: bool,
    /// Volts at the probe tip for one amp: the resistance of a shunt in ohms, or the
    /// sensitivity of a current probe.
    pub volts_per_amp: f64,
}

impl Default for ChannelSettings {
    fn default() -> Self {
        ChannelSettings {
            name: Name::default(),
            on: true,
            volts_per_div: 1.0,
            old_range: NOT_SAVED,
            coupling: Coupling::DC,
            probe: 1.0,
            offset_div: 0.0,
            low_pass: 0.0,
            filter: Filter::LowPass,
            upper: 10e3,
            bandwidth_limit: false,
            invert: false,
            current: false,
            volts_per_amp: 0.1,
        }
    }
}

impl Default for TriggerSettings {
    fn default() -> Self {
        TriggerSettings {
            kind: TrigKind::Edge,
            level2: 0.8,
            width_is: WidthIs::Longer,
            width: 1e-6,
            source: Chan::CH1,
            slope: Slope::Rising,
            mode: TrigMode::Auto,
            level: 1.6,
            holdoff: *HOLDOFF_RANGE.start(),
            external: false,
            standard: VideoStandard::default(),
            sync: VideoSync::default(),
            line: 1,
            alternate: false,
            // Spelled out: its default is taken from here.
            second: Condition {
                kind: TrigKind::Edge,
                slope: Slope::Rising,
                level: 1.6,
                level2: 0.8,
                width_is: WidthIs::Longer,
                width: 1e-6,
                holdoff: *HOLDOFF_RANGE.start(),
            },
        }
    }
}

impl ChannelSettings {
    /// Voltage range the 8-bit converter can show right now: (lowest, highest).
    pub fn adc_range(&self) -> (f64, f64) {
        self.adc_range_at(COUNTS_PER_DIV)
    }

    /// The same for a converter with `per_div` readings to a division (`Settings::counts_per_div`):
    /// 128 steps of the 8-bit one, and as many times that as it has finer steps.
    pub fn adc_range_at(&self, per_div: f64) -> (f64, f64) {
        let half = 128.0 * per_div / COUNTS_PER_DIV;
        let (a, b) = (self.volts_at(-half, per_div), self.volts_at(half - 1.0, per_div));
        (a.min(b), a.max(b))
    }

    /// -1 for an inverted channel, otherwise 1.
    pub fn sign(&self) -> f64 {
        if self.invert { -1.0 } else { 1.0 }
    }

    /// Position the converter's input stage must use. For an inverted channel it is
    /// mirrored, so that the part on screen is also the part the converter can see.
    pub fn hardware_offset_div(&self) -> f64 {
        self.sign() * self.offset_div
    }

    /// The value at the probe tip, in `unit`, with inversion applied, for a converter
    /// reading of the VDS1022's eight bits.
    pub fn volts(&self, counts: f64) -> f64 {
        self.volts_at(counts, COUNTS_PER_DIV)
    }

    /// The same for a converter that has `per_div` readings to a division.
    pub fn volts_at(&self, counts: f64, per_div: f64) -> f64 {
        (self.sign() * counts - self.offset_div * per_div) * self.vdiv() / per_div
    }

    /// The converter reading that `volts` turns into this value (eight bits).
    pub fn counts(&self, volts: f64) -> i8 {
        self.counts_at(volts, COUNTS_PER_DIV).clamp(i8::MIN as i16, i8::MAX as i16) as i8
    }

    /// The reading of a converter with `per_div` readings to a division, as far as 16 bits
    /// go.
    pub fn counts_at(&self, volts: f64, per_div: f64) -> i16 {
        let counts = self.sign() * (volts * per_div / self.vdiv() + self.offset_div * per_div);
        counts.round().clamp(i16::MIN as f64, i16::MAX as f64) as i16
    }

    /// What the channel's values are in: volts, or amps with the current display.
    pub fn unit(&self) -> &'static str {
        if self.current { "A" } else { "V" }
    }

    /// Displayed units for one volt at the probe tip.
    pub fn units_per_volt(&self) -> f64 {
        if self.current { 1.0 / self.volts_per_amp } else { 1.0 }
    }

    /// Displayed units for one volt at the scope's input.
    pub fn scale(&self) -> f64 {
        self.probe * self.units_per_volt()
    }

    /// Effective volts (or amps) per division.
    pub fn vdiv(&self) -> f64 {
        self.volts_per_div * self.scale()
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct TriggerSettings {
    pub kind: TrigKind,
    pub source: Chan,
    /// The edge: rising or falling. For a pulse trigger, a positive or negative pulse.
    pub slope: Slope,
    pub mode: TrigMode,
    /// Trigger level at the probe tip, in the unit of the source channel.
    pub level: f64,
    /// The other level of the slope trigger.
    pub level2: f64,
    /// The pulse width or edge time compared with, in seconds.
    pub width_is: WidthIs,
    pub width: f64,
    /// Time after a trigger during which the scope ignores the next, in seconds.
    pub holdoff: f64,
    /// Trigger on the multi port instead of a channel: an edge only.
    pub external: bool,
    /// What a video trigger waits for, also when it is the second condition's.
    pub standard: VideoStandard,
    pub sync: VideoSync,
    /// The line of `VideoSync::LineNumber`, from 1.
    pub line: u32,
    /// Alternate trigger: each channel waits for a trigger of its own. The fields
    /// above are for channel `source`, `second` for the other one.
    pub alternate: bool,
    pub second: Condition,
}

/// What one channel waits for: the trigger of the second channel when alternating.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Condition {
    pub kind: TrigKind,
    pub slope: Slope,
    pub level: f64,
    pub level2: f64,
    pub width_is: WidthIs,
    pub width: f64,
    pub holdoff: f64,
}

impl Default for Condition {
    fn default() -> Self {
        let t = TriggerSettings::default();
        Condition {
            kind: t.kind,
            slope: t.slope,
            level: t.level,
            level2: t.level2,
            width_is: t.width_is,
            width: t.width,
            holdoff: t.holdoff,
        }
    }
}

/// What the multi port puts out. With the external trigger it is an input instead.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Serialize, Deserialize)]
pub enum MultiOut {
    /// A pulse at every trigger.
    #[default]
    Trigger,
    /// The mask test's result: high after a capture that failed.
    PassFail,
    /// A level set by hand or by a remote command.
    Level,
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    #[serde(deserialize_with = "channels_from_file")]
    pub ch: [ChannelSettings; MAX_CHANNELS],
    /// Seconds per division, one of `Limits::times`.
    #[serde(rename = "tdiv")]
    pub time_per_div: f64,
    /// How versions up to run E saved the timebase: a place in a list that began at
    /// 20 ns. `sanitize` converts it.
    #[serde(rename = "tdiv_idx", skip_serializing)]
    pub old_tdiv_idx: usize,
    /// Where the trigger point sits on screen, 0 = left edge, 1 = right edge.
    pub hpos: f64,
    pub trigger: TriggerSettings,
    pub running: bool,
    pub source: SourcePref,
    pub acquire: Acquire,
    /// Number of triggered captures to average; 1 is off.
    pub average: u16,
    /// Samples that High resolution takes the mean of: 0 for as many as the screen
    /// allows (up to 16), or the number chosen, up to 200.
    pub hires: u16,
    pub multi: MultiOut,
    /// What the scope these are for can do. The core's, not the user's: not saved.
    #[serde(skip)]
    pub limits: Limits,
}

/// A channel's number as the settings and saved files hold it, from 0, always below
/// `MAX_CHANNELS`. It indexes only lists with a place for every channel, so a list of two
/// does not compile with it. The scope may have fewer: the choice is kept, and what reads
/// the channel finds nothing there.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default, Serialize)]
#[serde(transparent)]
pub struct Chan(u8);

impl Chan {
    pub const CH1: Chan = Chan(0);
    pub const CH2: Chan = Chan(1);

    /// The `n`th channel of `count`, the last of them for a number beyond.
    pub const fn new(n: usize, count: usize) -> Chan {
        let count = if count > MAX_CHANNELS { MAX_CHANNELS } else { count };
        let last = count.saturating_sub(1);
        Chan(if n < last { n as u8 } else { last as u8 })
    }

    /// The `n`th of the channels the program has room for.
    pub const fn of(n: usize) -> Chan {
        Chan::new(n, MAX_CHANNELS)
    }

    pub const fn index(self) -> usize {
        self.0 as usize
    }

    /// The other of a pair: CH1 and CH2, CH3 and CH4. A two-line bus has its second
    /// line there.
    pub const fn partner(self) -> Chan {
        Chan(self.0 ^ 1)
    }

    /// Every channel there is room for.
    pub fn all() -> impl Iterator<Item = Chan> {
        (0..MAX_CHANNELS).map(Chan::of)
    }
}

impl<'de> Deserialize<'de> for Chan {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(Chan::of(usize::deserialize(d)?))
    }
}

impl<T> std::ops::Index<Chan> for [T; MAX_CHANNELS] {
    type Output = T;
    fn index(&self, c: Chan) -> &T {
        &self[c.index()]
    }
}

impl<T> std::ops::IndexMut<Chan> for [T; MAX_CHANNELS] {
    fn index_mut(&mut self, c: Chan) -> &mut T {
        &mut self[c.index()]
    }
}

/// Two different channels: the lines of a two-wire bus, or the two traces a feature is
/// made of. CH1 and CH2 unless chosen.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(from = "[Chan; 2]", into = "[Chan; 2]")]
pub struct Pair([Chan; 2]);

impl Pair {
    /// The second channel is another than the first: its partner where they are the same.
    pub fn new(a: Chan, b: Chan) -> Pair {
        Pair([a, if a == b { a.partner() } else { b }])
    }

    pub const fn a(self) -> Chan {
        self.0[0]
    }

    pub const fn b(self) -> Chan {
        self.0[1]
    }

    pub const fn both(self) -> [Chan; 2] {
        self.0
    }

    /// Their numbers, the first first.
    pub const fn indices(self) -> [usize; 2] {
        [self.0[0].index(), self.0[1].index()]
    }

    /// Gives one of the two (0 or 1) a channel; if the other had it, they change places.
    pub fn set(&mut self, which: usize, c: Chan) {
        if self.0[1 - which] == c {
            self.0[1 - which] = self.0[which];
        }
        self.0[which] = c;
    }
}

impl Default for Pair {
    fn default() -> Self {
        Pair([Chan::CH1, Chan::CH2])
    }
}

impl From<[Chan; 2]> for Pair {
    fn from([a, b]: [Chan; 2]) -> Pair {
        Pair::new(a, b)
    }
}

impl From<Pair> for [Chan; 2] {
    fn from(p: Pair) -> [Chan; 2] {
        p.0
    }
}

/// Reads a list of a channel's things from a file with fewer of them than there are
/// channels now (files from when there were two): `first` is how many there are in the
/// file at most, the rest are left as `out` has them.
pub fn read_list<'de, D, T, const N: usize>(d: D, out: &mut [T; N]) -> Result<(), D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    struct List<'a, T, const N: usize>(&'a mut [T; N]);
    impl<'de, T: Deserialize<'de>, const N: usize> serde::de::Visitor<'de> for List<'_, T, N> {
        type Value = ();
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            write!(f, "a list of up to {N}")
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut seq: A) -> Result<(), A::Error> {
            let mut at = 0;
            while let Some(one) = seq.next_element::<T>()? {
                // More than there is room for: the rest is read and dropped.
                if let Some(slot) = self.0.get_mut(at) {
                    *slot = one;
                }
                at += 1;
            }
            Ok(())
        }
    }
    // A tuple for the formats that write a fixed-size list as one; where the file holds
    // fewer, the list ends early.
    d.deserialize_tuple(N, List(out))
}

/// For a list with a place for each channel in a saved file: files from when there were
/// two channels still read, the other channels taking their defaults.
pub fn padded<'de, D, T, const N: usize>(d: D) -> Result<[T; N], D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    let mut out: [T; N] = std::array::from_fn(|_| T::default());
    read_list(d, &mut out)?;
    Ok(out)
}

/// Files of two channels still read: the others take their defaults; a longer list
/// than the program holds is cut.
fn channels_from_file<'de, D: Deserializer<'de>>(d: D) -> Result<[ChannelSettings; MAX_CHANNELS], D::Error> {
    let mut out = Settings::default().ch;
    read_list(d, &mut out)?;
    Ok(out)
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            ch: [
                ChannelSettings { offset_div: 0.5, ..ChannelSettings::default() },
                ChannelSettings { offset_div: -3.5, ..ChannelSettings::default() },
                ChannelSettings { offset_div: 2.5, on: false, ..ChannelSettings::default() },
                ChannelSettings { offset_div: -1.5, on: false, ..ChannelSettings::default() },
            ],
            time_per_div: 200e-6,
            old_tdiv_idx: NOT_SAVED,
            hpos: 0.15,
            trigger: TriggerSettings::default(),
            running: true,
            source: SourcePref::Auto,
            acquire: Acquire::Sample,
            average: 1,
            hires: 0,
            multi: MultiOut::Trigger,
            limits: Limits::default(),
        }
    }
}

impl Settings {
    /// How many channels the scope these are for has.
    pub fn channels(&self) -> usize {
        self.limits.channels()
    }

    /// Readings of the converter to a division, which the timeline's samples are in: the
    /// VDS1022's 25, and 256 times as many for each eight bits more, so that nothing a
    /// wider converter sees is lost.
    pub fn counts_per_div(&self) -> f64 {
        COUNTS_PER_DIV * 2f64.powi(i32::from(self.limits.bits().saturating_sub(8)))
    }

    /// Volts at the input to one step of channel `c`'s converter, as the capture's values go by.
    pub fn volts_per_step(&self, c: usize) -> f64 {
        self.ch[c].vdiv() / self.counts_per_div()
    }

    /// "CH1", followed by the channel's name when it has one.
    pub fn channel_label(&self, c: usize) -> String {
        let name = self.ch[c].name;
        match name.is_empty() {
            true => format!("CH{}", c + 1),
            false => format!("CH{} {}", c + 1, name.as_str()),
        }
    }

    /// Pull values from a file or an old version into the ranges the program supports.
    /// What the scope has of them is another matter (`fit`).
    pub fn sanitize(&mut self) {
        for c in &mut self.ch {
            let old = std::mem::replace(&mut c.old_range, NOT_SAVED);
            if old != NOT_SAVED {
                c.volts_per_div = VDIV[old.min(VDIV.len() - 1)];
            }
            if !(c.volts_per_div.is_finite() && c.volts_per_div > 0.0) {
                c.volts_per_div = ChannelSettings::default().volts_per_div;
            }
            if !c.probe.is_finite() {
                c.probe = 1.0;
            }
            c.probe = c.probe.clamp(*PROBE_RANGE.start(), *PROBE_RANGE.end());
            c.offset_div = c.offset_div.clamp(-4.0, 4.0);
            if !c.volts_per_amp.is_finite() {
                c.volts_per_amp = ChannelSettings::default().volts_per_amp;
            }
            c.volts_per_amp = c.volts_per_amp.clamp(*SENSITIVITY_RANGE.start(), *SENSITIVITY_RANGE.end());
        }
        let old = std::mem::replace(&mut self.old_tdiv_idx, NOT_SAVED);
        if old != NOT_SAVED {
            self.time_per_div = TDIV[old.saturating_add(OLD_TDIV_FIRST).min(TDIV.len() - 1)];
        }
        if !(self.time_per_div.is_finite() && self.time_per_div > 0.0) {
            self.time_per_div = Settings::default().time_per_div;
        }
        self.hpos = self.hpos.clamp(0.0, 1.0);
        // A channel that is switched off cannot trigger: move to one that is on.
        if !self.ch[self.trigger.source].on
            && let Some(on) = self.ch.iter().position(|c| c.on)
        {
            self.trigger.source = Chan::of(on);
        }
        for c in &mut self.ch {
            if !(c.low_pass.is_finite() && c.low_pass >= 0.0) {
                c.low_pass = 0.0;
            }
            if !(c.upper.is_finite() && c.upper > 0.0) {
                c.upper = ChannelSettings::default().upper;
            }
            // A band needs room between its edges.
            if c.filter.is_band() && c.low_pass > 0.0 && c.upper <= c.low_pass {
                c.upper = c.low_pass * 10.0;
            }
        }
        self.average = self.average.clamp(1, 64);
        if self.hires > 0 {
            self.hires = self.hires.clamp(2, MOST_HIRES);
        }
        if !self.trigger.level.is_finite() {
            self.trigger.level = 0.0;
        }
        if !self.trigger.level2.is_finite() {
            self.trigger.level2 = 0.0;
        }
        self.trigger.holdoff = within(self.trigger.holdoff, HOLDOFF_RANGE);
        self.trigger.width = within(self.trigger.width, WIDTH_RANGE);
        let second = &mut self.trigger.second;
        for level in [&mut second.level, &mut second.level2] {
            if !level.is_finite() {
                *level = 0.0;
            }
        }
        second.holdoff = within(second.holdoff, HOLDOFF_RANGE);
        second.width = within(second.width, WIDTH_RANGE);
        // One or the other.
        self.trigger.alternate &= !self.trigger.external;
        self.trigger.line = self.trigger.line.clamp(1, self.trigger.standard.lines());
        // Only CH1 can wait for video.
        if self.trigger.kind == TrigKind::Video && self.trigger.source != Chan::CH1 {
            match self.ch[0].on && !self.trigger.alternate {
                true => self.trigger.source = Chan::CH1,
                false => self.trigger.kind = TrigKind::Edge,
            }
        }
        if self.trigger.second.kind == TrigKind::Video && self.trigger.source == Chan::CH1 {
            self.trigger.second.kind = TrigKind::Edge;
        }
    }

    /// Whether each channel has its own trigger now: both have to be on, the trigger's
    /// channel one of them, and a rolling trace has no captures to trigger.
    pub fn alternating(&self) -> bool {
        let t = &self.trigger;
        t.alternate && !t.external && t.source.index() < 2 && self.ch[0].on && self.ch[1].on && !self.roll()
    }

    /// The other of the two channels that can alternate.
    pub fn alternate_source(&self) -> usize {
        usize::from(self.trigger.source == Chan::CH1)
    }

    /// Make `c` the trigger channel. Alternating, each channel keeps its own settings.
    pub fn set_trigger_source(&mut self, c: usize) {
        if self.trigger.alternate && c != self.trigger.source.index() {
            let mine = self.triggering_on(self.trigger.source.index()).trigger;
            let t = self.triggering_on(c).trigger;
            self.trigger = TriggerSettings {
                second: Condition {
                    kind: mine.kind,
                    slope: mine.slope,
                    level: mine.level,
                    level2: mine.level2,
                    width_is: mine.width_is,
                    width: mine.width,
                    holdoff: mine.holdoff,
                },
                ..t
            };
        }
        self.trigger.source = Chan::of(c);
    }

    /// Change what channel `c` waits for, as `triggering_on` shows it.
    pub fn edit_trigger_of<R>(&mut self, c: usize, edit: impl FnOnce(&mut TriggerSettings) -> R) -> R {
        if c == self.trigger.source.index() {
            return edit(&mut self.trigger);
        }
        let mut t = self.triggering_on(c).trigger;
        let result = edit(&mut t);
        // What a video trigger waits for is kept once for both.
        (self.trigger.standard, self.trigger.sync, self.trigger.line) = (t.standard, t.sync, t.line);
        self.trigger.second = Condition {
            kind: t.kind,
            slope: t.slope,
            level: t.level,
            level2: t.level2,
            width_is: t.width_is,
            width: t.width,
            holdoff: t.holdoff,
        };
        result
    }

    /// These settings as channel `c` triggers: itself the source, with its condition.
    pub fn triggering_on(&self, c: usize) -> Settings {
        let mut s = *self;
        if c != self.trigger.source.index() {
            let o = self.trigger.second;
            let t = &mut s.trigger;
            (t.source, t.kind, t.slope, t.level, t.level2) = (Chan::of(c), o.kind, o.slope, o.level, o.level2);
            (t.width_is, t.width, t.holdoff) = (o.width_is, o.width, o.holdoff);
        }
        s
    }

    pub fn tdiv(&self) -> f64 {
        self.time_per_div
    }

    /// The sample rate at which this timebase fills the screen, as far as the scope
    /// goes. What a capture was taken at is its own `dt`.
    pub fn sample_rate(&self) -> f64 {
        (self.limits.on_screen as f64 / (HDIVS * self.tdiv())).min(self.limits.sample_rates.max())
    }

    /// Whether the timebase is so slow that the trace scrolls in as it is sampled, on
    /// a scope that has that.
    pub fn roll(&self) -> bool {
        self.limits.roll.is_some_and(|r| self.sample_rate() < r.below)
    }

    /// Whether the scope detects peaks. At the full sample rate no reading is left
    /// out between two samples.
    pub fn peak(&self) -> bool {
        let most = self.limits.sample_rates.max();
        self.acquire == Acquire::Peak && self.limits.peak_detect && self.sample_rate() < most
    }

    /// Samples that high resolution takes the mean of, 1 for none: up to 16, as long
    /// as the screen keeps 300 stretches of that length; or the number chosen, as long
    /// as the screen keeps a few stretches of that length.
    pub fn smoothing(&self) -> usize {
        match self.acquire {
            Acquire::HighRes if self.hires > 0 => {
                (self.hires as usize).min(self.screen_samples() / MIN_CHOSEN_STRETCHES).max(1)
            }
            Acquire::HighRes => (self.screen_samples() / MIN_SMOOTH_STRETCHES).clamp(1, MAX_SMOOTHING),
            _ => 1,
        }
    }

    /// What the mean of High resolution makes of the converter's bits: each doubling
    /// of the samples taken gives half a bit, as long as noise of about a step moves the
    /// readings (a steady level without noise gains nothing).
    pub fn effective_bits(&self) -> f64 {
        f64::from(self.limits.bits()) + 0.5 * (self.smoothing() as f64).log2()
    }

    /// Number of captures that are averaged, 1 for none. Roll mode has no captures,
    /// and an average would take the peaks out again. Alternating channels have no
    /// common trigger to line captures up with.
    pub fn averaged(&self) -> u16 {
        if self.roll() || self.peak() || self.alternating() { 1 } else { self.average }
    }

    /// Number of samples that span the screen.
    pub fn screen_samples(&self) -> usize {
        ((self.sample_rate() * HDIVS * self.tdiv()).round() as usize).clamp(2, self.limits.on_screen.max(2))
    }

    /// Time of the left screen edge relative to the trigger point.
    pub fn t_left(&self) -> f64 {
        -self.hpos * HDIVS * self.tdiv()
    }

    pub fn t_right(&self) -> f64 {
        (1.0 - self.hpos) * HDIVS * self.tdiv()
    }

    /// Trigger hysteresis in volts (keeps noise from re-triggering).
    pub fn trigger_hysteresis(&self) -> f64 {
        let ch = &self.ch[self.trigger.source];
        // Near an end of the converter's range the signal cannot go far beyond the
        // level to arm the trigger: leave it one count to do so.
        let (bottom, top) = ch.adc_range_at(self.counts_per_div());
        let (level, slope) = self.trigger.point();
        let room = match slope {
            Slope::Rising => level - bottom,
            Slope::Falling => top - level,
        };
        (0.15 * ch.vdiv()).min((room - 1.5 * ch.vdiv() / self.counts_per_div()).max(0.0))
    }
}

/// Holdoff times the program sets, in seconds; the shortest is the usual one. On a
/// VDS1022 the longest gave a first trigger after just that time. The scope takes
/// numbers up to 102 s.
pub const HOLDOFF_RANGE: std::ops::RangeInclusive<f64> = 100e-9..=30.0;

/// Pulse widths and edge times the trigger takes, in seconds.
pub const WIDTH_RANGE: std::ops::RangeInclusive<f64> = 30e-9..=10.0;

impl TriggerSettings {
    /// The lower and upper level of the slope trigger.
    pub fn slope_levels(&self) -> (f64, f64) {
        (self.level.min(self.level2), self.level.max(self.level2))
    }

    /// The level the signal crosses at the trigger point, and in which direction.
    pub fn point(&self) -> (f64, Slope) {
        match self.kind {
            // The samples do not say where a video trigger was: the level is shown.
            TrigKind::Edge | TrigKind::Video => (self.level, self.slope),
            // The end of the pulse.
            TrigKind::Pulse => (self.level, self.slope.other()),
            TrigKind::Slope => {
                let (low, high) = self.slope_levels();
                (if self.slope == Slope::Rising { high } else { low }, self.slope)
            }
        }
    }
}

/// Most samples high resolution takes the mean of: two more bits.
const MAX_SMOOTHING: usize = 16;
/// The most samples a chosen High resolution takes the mean of.
pub const MOST_HIRES: u16 = 200;
/// A chosen mean needs this many stretches of its length on the screen.
const MIN_CHOSEN_STRETCHES: usize = 4;
/// Stretches of that many samples a screen has at least.
const MIN_SMOOTH_STRETCHES: usize = 300;

/// `v` kept inside a range; the start of the range if it is no number.
fn within(v: f64, range: std::ops::RangeInclusive<f64>) -> f64 {
    if v.is_nan() { *range.start() } else { v.clamp(*range.start(), *range.end()) }
}

/// A time typed by hand: a number with `ns`, `us`, `µs`, `ms` or `s`; without a unit
/// the one given.
pub fn parse_time(text: &str, unit: f64) -> Option<f64> {
    let text = text.trim();
    let split = text.find(|c: char| c.is_alphabetic() && c != 'e').unwrap_or(text.len());
    let number: f64 = text[..split].trim().parse().ok()?;
    let unit = match text[split..].trim() {
        "" => unit,
        "ns" | "n" => 1e-9,
        "us" | "µs" | "u" | "µ" => 1e-6,
        "ms" | "m" => 1e-3,
        "s" => 1.0,
        _ => return None,
    };
    Some(number * unit)
}

/// `Settings::old_tdiv_idx` of settings that did not come from an old version.
const NOT_SAVED: usize = usize::MAX;
/// Where the old list of timebases begins in `TDIV`.
const OLD_TDIV_FIRST: usize = 2;

/// The timebase of `TDIV` closest to `seconds` per division.
pub fn nearest_tdiv(seconds: f64) -> f64 {
    let seconds = if seconds > 0.0 { seconds } else { Settings::default().tdiv() };
    TDIV[ownoscope_instruments::scope::capabilities::nearest(&TDIV, seconds)]
}

/// Sensitivities on offer for the current display, in volts per amp.
pub const SENSITIVITIES: [f64; 7] = [0.001, 0.01, 0.05, 0.1, 0.5, 1.0, 10.0];
/// Limits of a freely entered sensitivity.
pub const SENSITIVITY_RANGE: std::ops::RangeInclusive<f64> = 1e-6..=1e4;

/// Probe attenuations on offer.
pub const PROBES: [f64; 7] = [1.0, 10.0, 20.0, 50.0, 100.0, 500.0, 1000.0];
/// Probe ratios that can be typed in: from an amplifier to a high-voltage probe.
pub const PROBE_RANGE: std::ops::RangeInclusive<f64> = 0.001..=100_000.0;

/// Choices for averaging and the low-pass filter.
pub const AVERAGES: [u16; 7] = [1, 2, 4, 8, 16, 32, 64];
pub const LOW_PASS: [f64; 7] = [0.0, 1e6, 100e3, 10e3, 1e3, 100.0, 20.0];

/// Format a value with an SI prefix, e.g. 0.0012 s -> "1.20 ms".
pub fn fmt_si(v: f64, unit: &str) -> String {
    if !v.is_finite() {
        return format!("-- {unit}");
    }
    // Nudge so 999.97e-6 reads as "1.000 m" rather than "1000.0 µ".
    let a = v.abs() * 1.00005;
    let (scale, prefix) = if a == 0.0 {
        (1.0, "")
    } else if a < 1e-9 {
        (1e12, "p")
    } else if a < 1e-6 {
        (1e9, "n")
    } else if a < 1e-3 {
        (1e6, "µ")
    } else if a < 1.0 {
        (1e3, "m")
    } else if a < 1e3 {
        (1.0, "")
    } else if a < 1e6 {
        (1e-3, "k")
    } else {
        (1e-6, "M")
    };
    let x = v * scale;
    let digits = if x.abs() >= 100.0 {
        1
    } else if x.abs() >= 10.0 {
        2
    } else {
        3
    };
    format!("{:.*} {prefix}{unit}", digits, x)
}

/// `fmt_unit` for a readout that changes while it is looked at: always the same number
/// of characters, with room for a sign and for a prefix, so that in a fixed-width font
/// nothing moves with the value.
pub fn fmt_steady(v: f64, unit: &str) -> String {
    if !has_prefix(unit) {
        let text = fmt_unit(v, "");
        return format!("{text:>9} {unit}").trim_end().to_string();
    }
    let text = if v.is_finite() { fmt_si(v, unit) } else { format!("-- {unit}") };
    let (number, rest) = text.split_once(' ').unwrap_or((&text, ""));
    // The unit with room for its prefix.
    let width = unit.chars().count() + 1;
    format!("{number:>6} {rest:<width$}")
}

/// Format a value of a trace. Squared units and ratios get no SI prefix: a
/// "mV²" would be read as a thousandth of a V², which it is not.
pub fn fmt_unit(v: f64, unit: &str) -> String {
    if has_prefix(unit) {
        return fmt_si(v, unit);
    }
    if !v.is_finite() {
        return format!("-- {unit}").trim_end().to_string();
    }
    // Four significant digits.
    let digits = if v == 0.0 { 0 } else { (3 - v.abs().log10().floor() as i32).clamp(0, 9) as usize };
    let mut text = format!("{v:.digits$}");
    if text.contains('.') {
        text = text.trim_end_matches('0').trim_end_matches('.').to_string();
    }
    format!("{text} {unit}").trim_end().to_string()
}

/// Whether values in this unit are written with an SI prefix.
pub fn has_prefix(unit: &str) -> bool {
    !unit.is_empty() && !unit.ends_with('²')
}

/// Short label for a knob setting, e.g. 0.5 -> "500 mV", 1e-4 -> "100 µs".
pub fn fmt_knob(v: f64, unit: &str) -> String {
    let s = fmt_si(v, unit);
    // Strip trailing zeros of knob values ("100.0 µs" -> "100 µs").
    if let Some((num, rest)) = s.split_once(' ') {
        let num = if num.contains('.') { num.trim_end_matches('0').trim_end_matches('.') } else { num };
        format!("{num} {rest}")
    } else {
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pair_is_always_two_channels() {
        let [one, two, three] = [Chan::CH1, Chan::CH2, Chan::of(2)];
        let mut p = Pair::default();
        assert_eq!(p.both(), [one, two]);
        p.set(0, three);
        assert_eq!(p.both(), [three, two]);
        // Given the other's channel, they change places.
        p.set(1, three);
        assert_eq!(p.both(), [two, three]);
        assert_eq!(Pair::new(three, three).indices(), [2, 3]);
        let read: Pair = serde_json::from_str("[3,3]").unwrap();
        assert_eq!(read.indices(), [3, 2]);
    }

    #[test]
    fn the_source_is_kept_as_a_connection_string() {
        // As versions up to run 49 saved it.
        for (old, now) in [
            ("Auto", SourcePref::Auto),
            ("Scope", SourcePref::Scope),
            ("Demo", SourcePref::Demo),
            ("Sound", SourcePref::Sound),
        ] {
            let read: SourcePref = serde_json::from_str(&format!("\"{old}\"")).unwrap();
            assert_eq!(read, now);
            let again: SourcePref = serde_json::from_str(&serde_json::to_string(&now).unwrap()).unwrap();
            assert_eq!(again, now);
        }
        let device = SourcePref::parse("owon-vds:usb:ABC").unwrap();
        assert_eq!(device.device(), Some("owon-vds:usb:ABC"));
        assert!(device.scope_only() && SourcePref::Scope.scope_only() && !SourcePref::Auto.scope_only());
        assert_eq!(serde_json::to_string(&device).unwrap(), "\"owon-vds:usb:ABC\"");
        assert_eq!(serde_json::from_str::<SourcePref>("\"owon-vds:usb:ABC\"").unwrap(), device);
        // What cannot be read leaves the choice to the program.
        for bad in ["\"\"", "5", "{}", "\"has space\""] {
            assert_eq!(serde_json::from_str::<SourcePref>(bad).unwrap(), SourcePref::Auto, "{bad}");
        }
        assert!(Connection::new(&"x".repeat(Connection::BYTES + 1)).is_none());
        let old = r#"{"source":"Scope"}"#;
        assert_eq!(serde_json::from_str::<Settings>(old).unwrap().source, SourcePref::Scope);
        let odd = r#"{"source":{"a":1},"running":false}"#;
        let read = serde_json::from_str::<Settings>(odd).unwrap();
        assert!(read.source == SourcePref::Auto && !read.running);
    }

    #[test]
    fn a_steady_value_keeps_its_length() {
        for unit in ["V", "s", "Hz", "V²", ""] {
            let length = fmt_steady(1.0, unit).chars().count();
            for v in [0.0, -1.0, 999.9, -999.9e-6, 12.34e6, -5e-12, f64::NAN] {
                let text = fmt_steady(v, unit);
                if has_prefix(unit) || v.abs() < 1e4 && v.abs() > 1e-3 {
                    assert_eq!(text.chars().count(), length, "{v} {unit}: {text:?}");
                }
            }
        }
        assert_eq!(fmt_steady(-0.02, "V").trim(), "-20.00 mV");
    }

    #[test]
    fn video_triggers_on_ch1_only() {
        let mut s = Settings::default();
        (s.trigger.kind, s.trigger.source, s.trigger.line) = (TrigKind::Video, Chan::CH2, 700);
        s.sanitize();
        assert_eq!((s.trigger.source, s.trigger.kind, s.trigger.line), (Chan::CH1, TrigKind::Video, 525));
        (s.trigger.standard, s.trigger.line) = (VideoStandard::Pal, 0);
        s.sanitize();
        assert_eq!(s.trigger.line, 1);
        s.ch[0].on = false;
        s.sanitize();
        assert_eq!((s.trigger.source, s.trigger.kind), (Chan::CH2, TrigKind::Edge));
        // Alternating, CH1 may wait for video whichever of the two it is.
        let mut s = Settings::default();
        (s.trigger.alternate, s.trigger.source, s.trigger.second.kind) = (true, Chan::CH2, TrigKind::Video);
        s.sanitize();
        assert_eq!(s.trigger.second.kind, TrigKind::Video);
        s.trigger.source = Chan::CH1;
        s.sanitize();
        assert_eq!(s.trigger.second.kind, TrigKind::Edge);
    }

    #[test]
    fn inverted_channel_range_follows_the_screen() {
        let mut c = ChannelSettings { offset_div: 2.0, ..ChannelSettings::default() };
        let (lo, hi) = c.adc_range();
        c.invert = true;
        let (ilo, ihi) = c.adc_range();
        // Same place on screen, apart from the converter's one extra negative count.
        assert!((ilo - lo).abs() < 0.05 && (ihi - hi).abs() < 0.05, "{ilo} {ihi} / {lo} {hi}");
        assert_eq!(c.hardware_offset_div(), -2.0);
        // A reading at the hardware zero is 0 V; above it is now negative.
        let zero = c.hardware_offset_div() * COUNTS_PER_DIV;
        assert_eq!(c.volts(zero), 0.0);
        assert!(c.volts(zero + 25.0) < -0.99);
    }

    #[test]
    fn current_display_converts_volts_to_amps() {
        // A 0.1 ohm shunt behind a x10 probe: 1 V/div at the input is 100 A/div.
        let mut c = ChannelSettings { probe: 10.0, volts_per_div: 1.0, ..ChannelSettings::default() };
        assert_eq!((c.vdiv(), c.unit()), (10.0, "V"));
        c.current = true;
        assert_eq!(c.unit(), "A");
        assert!((c.vdiv() - 100.0).abs() < 1e-9);
        assert!((c.volts(25.0) - 100.0).abs() < 1e-9);
        assert_eq!(fmt_unit(0.002, "A²"), "0.002 A²");
        assert_eq!(fmt_unit(0.002, "W"), "2.000 mW");
    }

    #[test]
    fn units_without_prefixes() {
        assert_eq!(fmt_unit(0.002, "V"), "2.000 mV");
        assert_eq!(fmt_unit(0.002, "V²"), "0.002 V²");
        assert_eq!(fmt_unit(12.5, "V²"), "12.5 V²");
        assert_eq!(fmt_unit(0.5, ""), "0.5");
        assert_eq!(fmt_unit(f64::NAN, ""), "--");
    }

    #[test]
    fn the_hysteresis_shrinks_at_the_ends_of_the_range() {
        let mut s = Settings::default();
        s.ch[0].offset_div = 0.0;
        assert!((s.trigger_hysteresis() - 0.15).abs() < 1e-9);
        // Five divisions down, rising: the signal can go only 3 counts lower.
        s.trigger.level = -5.0;
        assert!(s.trigger_hysteresis() > 0.0 && s.trigger_hysteresis() < 0.12 - 0.039);
        s.trigger.slope = Slope::Falling;
        assert!((s.trigger_hysteresis() - 0.15).abs() < 1e-9);
        s.trigger.level = 5.0;
        assert!(s.trigger_hysteresis() < 0.04);
    }

    #[test]
    fn typed_times() {
        let near = |text: &str, want: f64| (parse_time(text, 1e-6).unwrap() - want).abs() < want * 1e-9;
        assert!(near("150ns", 150e-9) && near(" 20 µs ", 20e-6) && near("20us", 20e-6));
        assert!(near("2.5 ms", 2.5e-3) && near("1 s", 1.0) && near("7", 7e-6) && near("1e3 ns", 1e-6));
        assert_eq!((parse_time("fast", 1.0), parse_time("3 Hz", 1.0)), (None, None));
        let mut s = Settings::default();
        s.trigger.holdoff = f64::NAN;
        s.sanitize();
        assert_eq!(s.trigger.holdoff, 100e-9);
    }

    #[test]
    fn old_settings_keep_their_timebase() {
        // Index 3 of the list that began at 20 ns was 200 ns.
        let mut s: Settings = serde_json::from_str(r#"{"tdiv_idx": 3}"#).unwrap();
        s.sanitize();
        assert_eq!(s.tdiv(), 200e-9);
        // Saved again, it is in seconds and stays put.
        let text = serde_json::to_string(&s).unwrap();
        assert!(text.contains("\"tdiv\":") && !text.contains("tdiv_idx"), "{text}");
        let mut back: Settings = serde_json::from_str(&text).unwrap();
        back.sanitize();
        assert_eq!(back, s);
        for t in TDIV {
            assert_eq!(nearest_tdiv(t), t);
        }
        assert_eq!(nearest_tdiv(f64::NAN), Settings::default().tdiv());
    }

    #[test]
    fn the_fastest_timebases_show_few_samples() {
        let screen = |tdiv: f64| Settings { time_per_div: tdiv, ..Settings::default() }.screen_samples();
        assert_eq!((screen(5e-9), screen(10e-9), screen(20e-9)), (5, 10, 20));
        assert_eq!(screen(200e-6), 5000);
    }

    #[test]
    fn peak_detect_needs_samples_to_spare_and_does_not_average() {
        let mut s = Settings { acquire: Acquire::Peak, average: 16, ..Settings::default() };
        assert!(s.peak());
        assert_eq!(s.averaged(), 1);
        // At 5 µs/div the converter's every reading is a sample.
        s.time_per_div = 5e-6;
        assert!(!s.peak());
        assert_eq!(s.averaged(), 16);
        s.time_per_div = 10e-6;
        assert!(s.peak());
        s.acquire = Acquire::Sample;
        s.time_per_div = 1.0;
        assert_eq!(s.averaged(), 1);
        // Settings saved before there was a choice.
        let old: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(old.acquire, Acquire::Sample);
    }

    #[test]
    fn a_chosen_mean_goes_beyond_16_as_far_as_the_screen_allows() {
        let hires = |tdiv: f64, n: u16| Settings {
            acquire: Acquire::HighRes,
            hires: n,
            time_per_div: tdiv,
            ..Settings::default()
        };
        // At 5 ms/div (100 kS/s) the screen holds 5000 samples, 4 stretches of 1250.
        assert_eq!(hires(5e-3, 200).smoothing(), 200);
        assert_eq!(hires(5e-3, 0).smoothing(), 16);
        // The screen of a faster timebase holds fewer: the mean is kept to a part of it.
        assert!(hires(100e-9, 200).smoothing() < 200);
        let mut s = hires(5e-3, 1000);
        s.sanitize();
        assert_eq!(s.hires, MOST_HIRES);
        s.hires = 1;
        s.sanitize();
        assert_eq!(s.hires, 2);
        // Half a bit for each doubling; none when it is off.
        assert!((hires(5e-3, 64).effective_bits() - 11.0).abs() < 1e-9);
        assert_eq!(Settings::default().effective_bits(), 8.0);
        // A wider converter starts from its own bits.
        let mut capabilities = ownoscope_instruments::owon_vds::device::capabilities(5);
        capabilities.bits = 16;
        let wide = Settings::default().on(&capabilities);
        assert_eq!(wide.effective_bits(), 16.0);
    }

    #[test]
    fn high_resolution_smooths_less_when_the_screen_holds_few_samples() {
        let width =
            |tdiv: f64| Settings { acquire: Acquire::HighRes, time_per_div: tdiv, ..Settings::default() }.smoothing();
        assert_eq!(
            (width(1e-3), width(5e-6), width(2e-6), width(1e-6), width(500e-9), width(5e-9)),
            (16, 16, 6, 3, 1, 1)
        );
        assert_eq!(width(10.0), 16);
        assert_eq!(Settings::default().smoothing(), 1);
    }

    #[test]
    fn si_format() {
        assert_eq!(fmt_si(999.97e-6, "s"), "1.000 ms");
        assert_eq!(fmt_si(242.9e-6, "s"), "242.9 µs");
        assert_eq!(fmt_knob(0.5, "V"), "500 mV");
        assert_eq!(fmt_knob(1e-4, "s"), "100 µs");
    }

    #[test]
    fn channel_names_are_cut_to_fit_and_stored_as_text() {
        assert!(Name::default().is_empty());
        assert_eq!(Name::new("Clock\n").as_str(), "Clock");
        // Never cut inside a character.
        let long = Name::new(&"µ".repeat(40));
        assert_eq!(long.as_str(), "µ".repeat(NAME_BYTES / 2));
        let odd = Name::new(&format!("a{}", "µ".repeat(40)));
        assert_eq!(odd.as_str().len(), NAME_BYTES - 1);
        let mut s = Settings::default();
        s.ch[1].name = Name::new("Data \"in\", 3V3");
        let text = serde_json::to_string(&s).unwrap();
        let back: Settings = serde_json::from_str(&text).unwrap();
        assert!(back.ch[1].name == s.ch[1].name && back.ch[0].name.is_empty());
        assert_eq!(back.channel_label(0), "CH1");
        assert_eq!(back.channel_label(1), "CH2 Data \"in\", 3V3");
    }

    #[test]
    fn each_channel_keeps_its_trigger_when_the_source_changes() {
        let mut s = Settings::default();
        s.trigger.alternate = true;
        (s.trigger.level, s.trigger.second.level) = (1.0, 2.0);
        s.edit_trigger_of(1, |t| t.kind = TrigKind::Pulse);
        assert_eq!((s.trigger.kind, s.trigger.second.kind), (TrigKind::Edge, TrigKind::Pulse));
        s.set_trigger_source(1);
        assert_eq!((s.trigger.source, s.trigger.level, s.trigger.second.level), (Chan::CH2, 2.0, 1.0));
        assert_eq!(s.triggering_on(0).trigger.level, 1.0);
        assert!(s.alternating());
        s.ch[0].on = false;
        assert!(!s.alternating());
        // External and alternate exclude each other.
        s.trigger.external = true;
        s.sanitize();
        assert!(!s.trigger.alternate);
    }

    #[test]
    fn files_of_two_channels_still_read_and_longer_ones_are_cut() {
        let json = serde_json::to_value(Settings::default()).unwrap();
        let mut two = json.clone();
        let ch = two["ch"].as_array_mut().unwrap();
        ch.truncate(2);
        ch[1]["volts_per_div"] = 0.5.into();
        let s: Settings = serde_json::from_value(two).unwrap();
        assert_eq!(s.ch[1].volts_per_div, 0.5);
        assert!(!s.ch[2].on && !s.ch[3].on, "the others are as by default");
        assert_eq!(s.ch[2], Settings::default().ch[2]);
        let mut many = json;
        let ch = many["ch"].as_array_mut().unwrap();
        ch.extend(ch.clone());
        assert!(serde_json::from_value::<Settings>(many).is_ok());
        // Lists of other things in a file.
        let flags: [bool; MAX_CHANNELS] = padded(serde_json::json!([true, true])).unwrap();
        assert_eq!(flags, [true, true, false, false]);
    }
}
