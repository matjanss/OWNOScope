//! What the core reaches a scope through, whatever its make: the `Scope` trait, what
//! it is set to (`Setup`), what it can do (`Capabilities`) and what it hands out
//! (`Event`). Drivers implement it; `driver` says how one is found and started.
//! The design is described in docs/development.md, "The instrument interface".

pub mod capabilities;
#[cfg(any(test, feature = "fake"))]
pub mod mock;
pub mod setup;

use std::fmt;
use std::time::Duration;

pub use capabilities::Capabilities;

/// The most channels the program holds room for (`Capabilities::channels` is at most this).
pub const MAX_CHANNELS: usize = 4;
pub use setup::Setup;

/// What went wrong with a device.
#[derive(Clone, Debug, PartialEq)]
pub enum Error {
    /// The device went away: unplugged, or the connection dropped.
    Gone(String),
    /// Another program is using it.
    Busy(String),
    /// It did not answer in time.
    Timeout(String),
    /// It cannot do what was asked (`Capabilities` says what it can).
    Unsupported(String),
    /// Anything else the device or the connection reported.
    Failed(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Error::Gone(m) | Error::Busy(m) | Error::Timeout(m) | Error::Unsupported(m) | Error::Failed(m) => {
                f.write_str(m)
            }
        }
    }
}

impl std::error::Error for Error {}

/// What is said of a scope that stopped answering: the core keeps it on the status until
/// the scope answers again.
pub const STOPPED: &str = "The scope stopped answering. It may have to be switched off and on.";

/// The links and the driver of the VDS1022 report errors as text so far.
impl From<String> for Error {
    fn from(m: String) -> Error {
        Error::Failed(m)
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// Which device this is.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Identity {
    pub maker: String,
    pub model: String,
    pub serial: String,
    /// The firmware or FPGA version, as the device gives it.
    pub firmware: String,
    /// The board or hardware version, where the device gives one.
    pub hardware: String,
}

/// How the scope is to capture after `start`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Acquisition {
    /// Whole records, as the trigger's sweep says: `Event::Capture`.
    Triggered,
    /// The newest samples all the time at a slow rate (`Capabilities::roll`), as
    /// `Event::Chunk`s that may overlap or leave gaps.
    Roll,
    /// Every sample without gaps (`Capabilities::streaming`): `Event::Chunk`s.
    Stream,
}

/// What `poll` brings.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Capture(Capture),
    Chunk(Chunk),
    /// Nothing new within the wait.
    Idle,
}

/// One record of all channels, taken at one trigger (or forced).
#[derive(Clone, Debug, PartialEq)]
pub struct Capture {
    /// One for each channel; `None` for a channel that is off.
    pub channels: Vec<Option<Samples>>,
    pub sample_rate: f64,
    /// Where the trigger is, in samples from the start of the record. Not whole where
    /// the scope tells it more finely than a sample.
    pub trigger_at: f64,
    /// For each channel, whether it triggered; all false for a forced capture or one
    /// that the Auto sweep handed out without a trigger. The external trigger is no
    /// channel's: all are true when it fired. `None` where the scope was not
    /// asked (the VDS1022 is asked only where the samples cannot say).
    pub triggered: Option<Vec<bool>>,
    /// For each channel, the frequency the scope counted, in hertz
    /// (`Capabilities::counter`).
    pub frequency: Vec<Option<f64>>,
}

/// Samples of roll mode or of a stream: the newest ones, and where they lie among all
/// the samples taken since `start`.
#[derive(Clone, Debug, PartialEq)]
pub struct Chunk {
    pub channels: Vec<Option<Samples>>,
    pub sample_rate: f64,
    /// Samples counted since `start` up to the last one of this chunk, which holds
    /// samples `end - len .. end`. A chunk of roll mode may hold again samples of the
    /// one before; a streamed one follows on. A chunk that begins after the last one's
    /// `end` leaves a gap of samples that were missed.
    pub end: u64,
    /// For each channel, the frequency the scope counted, in hertz
    /// (`Capabilities::counter`).
    pub frequency: Vec<Option<f64>>,
}

impl Chunk {
    /// Samples in each channel.
    pub fn len(&self) -> usize {
        self.channels.iter().flatten().map(Samples::len).max().unwrap_or(0)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The number, counted since `start`, of the first sample.
    pub fn start(&self) -> u64 {
        self.end - self.len() as u64
    }
}

/// One channel's samples as the converter gave them, with what turns them into volts
/// at the input: `volts = raw × volts_per_step + volts_at_zero`.
#[derive(Clone, Debug, PartialEq)]
pub struct Samples {
    pub raw: Vec<i16>,
    pub volts_per_step: f64,
    pub volts_at_zero: f64,
}

impl Samples {
    pub fn volts(&self, i: usize) -> f64 {
        self.raw[i] as f64 * self.volts_per_step + self.volts_at_zero
    }

    pub fn len(&self) -> usize {
        self.raw.len()
    }

    pub fn is_empty(&self) -> bool {
        self.raw.is_empty()
    }
}

/// A scope that has been started (`driver::Opening::Ready`).
///
/// The core calls it from one thread. `apply` may be called while capturing: the
/// driver does whatever the scope needs to take the new setting (OWON's scopes are
/// sent everything again and run).
pub trait Scope: Send {
    fn identity(&self) -> &Identity;
    fn capabilities(&self) -> &Capabilities;
    /// Set the scope up as near to `want` as it can, and say what it took: values
    /// rounded to what it has, `Error::Unsupported` for what it has not.
    fn apply(&mut self, want: &Setup) -> Result<Setup>;
    /// The setup if it was changed on the scope itself since the last `apply` or
    /// `refresh`.
    fn refresh(&mut self) -> Result<Option<Setup>> {
        Ok(None)
    }
    /// Begin capturing.
    fn start(&mut self, how: Acquisition) -> Result<()>;
    /// Arm, wait and fetch, for at most `wait`: the next capture or chunk, or `Idle`.
    fn poll(&mut self, wait: Duration) -> Result<Event>;
    /// Hand out a capture now, without waiting for the trigger.
    fn force_trigger(&mut self) -> Result<()>;
    /// Forget a `force_trigger` whose capture has not been handed out yet: the user
    /// stopped, or chose Auto, before it came.
    fn cancel_force(&mut self);
    fn stop(&mut self) -> Result<()>;
    /// The program's driver for it has not been tried on a real one.
    fn untried(&self) -> bool {
        false
    }
    /// For each channel, the probe factor set on the scope itself, as it was when it was
    /// opened (`Capabilities::own_probe`): the settings take it over.
    fn probes(&self) -> Option<Vec<f64>> {
        None
    }
    /// How long to leave the scope alone between one waveform and the next
    /// (`Capabilities::fetch_pause`).
    fn set_fetch_pause(&mut self, _: Duration) {}
    /// Take records of one of `Capabilities::records` from the next `apply` on; the
    /// capabilities say so at once.
    fn set_record(&mut self, _: usize) {}
    /// What the scope can do besides capturing, where it has it.
    fn calibration(&mut self) -> Option<&mut dyn Calibration> {
        None
    }
    fn multi_port(&mut self) -> Option<&mut dyn MultiPort> {
        None
    }
}

/// Progress from 0 to 1; returning false stops the work.
pub type Progress<'a> = &'a mut dyn FnMut(f32) -> bool;

/// A scope that calibrates itself. Results go to the device store
/// (`driver::DeviceStore`); the factory's values stay where they are.
pub trait Calibration {
    /// Set the zero of every channel and range. The inputs must be disconnected.
    fn zero(&mut self, progress: Progress) -> Result<Calibrated>;
    /// Whether `volts` at an input fits a range well enough to set its gain from.
    fn gain_fits(&self, volts: f64) -> bool;
    /// Set the gain of the ranges of `channel` that a known `volts` at its input fits.
    fn gain(&mut self, channel: usize, volts: f64, progress: Progress) -> Result<Calibrated>;
    /// Go back to the factory's values, forgetting the scope's own.
    fn forget(&mut self) -> Result<()>;
    /// Whether values the scope found itself are in use, rather than the factory's.
    fn own_values(&self) -> bool;
}

/// What a calibration did: how far off the scope was before and after, and a line for
/// each part of it set.
#[derive(Clone, Debug, PartialEq)]
pub struct Calibrated {
    pub before: f64,
    pub after: f64,
    /// What `before` and `after` are in, such as "counts" or "%".
    pub unit: &'static str,
    pub details: Vec<String>,
}

/// A connector that puts out the trigger or a level, or takes the external trigger
/// (`TriggerOn::External` makes it an input).
pub trait MultiPort {
    fn output(&mut self, out: PortOut) -> Result<()>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PortOut {
    /// A pulse at every trigger.
    Trigger,
    /// A level set by the program, such as a mask test's pass or fail.
    Level(bool),
}
