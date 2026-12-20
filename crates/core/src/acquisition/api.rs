//! The core's API: what a front end (the window, the SCPI server, MCP, the headless
//! commands, the bench) may do with the capture thread and what it has made.
//!
//! - Commands go in through `Core::send`: settings one at a time (`Change`), a whole
//!   setup (`Command::Load`), run and stop, and the requests to the stores.
//! - Events come out to each front end that subscribes, in a queue of its own, with a
//!   wake-up call so that it looks (the window asks egui to draw).
//! - The stores are read through `Store::read`; only the capture thread and the
//!   commands write them.

use crate::settings::Chan;
use crate::settings::MAX_CHANNELS;
use ownoscope_instruments::lock::Locked;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use super::{CalState, Corrections, Frame, RecordState, Shared, Status};
use crate::charge::Charge;
use crate::declog::DecodedLog;
use crate::demo::Scene;
use crate::limits::Limits;
use crate::logger::Logger;
use crate::mask::{Mask, MaskTest};
use crate::recent::Recent;
use ownoscope_instruments::scope::Setup;

use crate::settings::{
    Acquire, ChannelSettings, Condition, Coupling, Filter, MultiOut, Name, Settings, Slope, SourcePref, TrigKind,
    TrigMode, TriggerSettings, VideoStandard, VideoSync, WidthIs,
};
use crate::softtrig::{self, SoftTrigger};
use crate::timeline::Timeline;

/// One setting, as a front end asks for it. Every field of `Settings` but `running`
/// (`Command::Run`, `Command::Stop`) has one.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Change {
    Channel(usize, ChannelChange),
    /// Seconds per division.
    Timebase(f64),
    /// Where the trigger point sits on screen, 0 to 1.
    Position(f64),
    Trigger(TriggerChange),
    /// The second channel's condition of the alternate trigger.
    Second(ConditionChange),
    Source(SourcePref),
    Acquire(Acquire),
    Average(u16),
    /// Samples of High resolution's mean; 0 for as many as the screen allows.
    HighRes(u16),
    Multi(MultiOut),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ChannelChange {
    Name(Name),
    On(bool),
    /// Volts per division at the input.
    Range(f64),
    Coupling(Coupling),
    Probe(f64),
    Offset(f64),
    LowPass(f64),
    BandwidthLimit(bool),
    Filter(Filter),
    Upper(f64),
    Invert(bool),
    Current(bool),
    VoltsPerAmp(f64),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum TriggerChange {
    Kind(TrigKind),
    Source(usize),
    Slope(Slope),
    Mode(TrigMode),
    Level(f64),
    Level2(f64),
    WidthIs(WidthIs),
    Width(f64),
    Holdoff(f64),
    External(bool),
    Standard(VideoStandard),
    Sync(VideoSync),
    Line(u32),
    Alternate(bool),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ConditionChange {
    Kind(TrigKind),
    Slope(Slope),
    Level(f64),
    Level2(f64),
    WidthIs(WidthIs),
    Width(f64),
    Holdoff(f64),
}

impl Change {
    pub fn apply(self, s: &mut Settings) {
        match self {
            Change::Channel(c, change) => change.apply(&mut s.ch[c.min(MAX_CHANNELS - 1)]),
            Change::Timebase(v) => s.time_per_div = v,
            Change::Position(v) => s.hpos = v,
            Change::Trigger(change) => change.apply(&mut s.trigger),
            Change::Second(change) => change.apply(&mut s.trigger.second),
            Change::Source(v) => s.source = v,
            Change::Acquire(v) => s.acquire = v,
            Change::Average(v) => s.average = v,
            Change::HighRes(v) => s.hires = v,
            Change::Multi(v) => s.multi = v,
        }
    }
}

impl ChannelChange {
    fn apply(self, c: &mut ChannelSettings) {
        use ChannelChange as C;
        match self {
            C::Name(v) => c.name = v,
            C::On(v) => c.on = v,
            C::Range(v) => c.volts_per_div = v,
            C::Coupling(v) => c.coupling = v,
            C::Probe(v) => c.probe = v,
            C::Offset(v) => c.offset_div = v,
            C::LowPass(v) => c.low_pass = v,
            C::BandwidthLimit(v) => c.bandwidth_limit = v,
            C::Filter(v) => c.filter = v,
            C::Upper(v) => c.upper = v,
            C::Invert(v) => c.invert = v,
            C::Current(v) => c.current = v,
            C::VoltsPerAmp(v) => c.volts_per_amp = v,
        }
    }
}

impl TriggerChange {
    fn apply(self, t: &mut TriggerSettings) {
        use TriggerChange as T;
        match self {
            T::Kind(v) => t.kind = v,
            T::Source(v) => t.source = Chan::of(v),
            T::Slope(v) => t.slope = v,
            T::Mode(v) => t.mode = v,
            T::Level(v) => t.level = v,
            T::Level2(v) => t.level2 = v,
            T::WidthIs(v) => t.width_is = v,
            T::Width(v) => t.width = v,
            T::Holdoff(v) => t.holdoff = v,
            T::External(v) => t.external = v,
            T::Standard(v) => t.standard = v,
            T::Sync(v) => t.sync = v,
            T::Line(v) => t.line = v,
            T::Alternate(v) => t.alternate = v,
        }
    }
}

impl ConditionChange {
    fn apply(self, t: &mut Condition) {
        use ConditionChange as K;
        match self {
            K::Kind(v) => t.kind = v,
            K::Slope(v) => t.slope = v,
            K::Level(v) => t.level = v,
            K::Level2(v) => t.level2 = v,
            K::WidthIs(v) => t.width_is = v,
            K::Width(v) => t.width = v,
            K::Holdoff(v) => t.holdoff = v,
        }
    }
}

/// What turns `a` into `b`: a command for every setting that differs, and Run or Stop
/// last. Every field is named here, so that a new one cannot be forgotten.
pub fn diff(a: &Settings, b: &Settings) -> Vec<Command> {
    let out = std::cell::RefCell::new(Vec::new());
    let put = |differs: bool, c: Change| {
        if differs {
            out.borrow_mut().push(c);
        }
    };
    // The limits are the core's own.
    let Settings {
        ch,
        time_per_div,
        old_tdiv_idx: _,
        hpos,
        trigger,
        running: _,
        source,
        acquire,
        average,
        hires,
        multi,
        limits: _,
    } = b;
    for (c, (x, y)) in a.ch.iter().zip(ch).enumerate() {
        let ChannelSettings {
            name,
            on,
            volts_per_div,
            old_range: _,
            coupling,
            probe,
            offset_div,
            low_pass,
            filter,
            upper,
            bandwidth_limit,
            invert,
            current,
            volts_per_amp,
        } = *y;
        use ChannelChange as C;
        let put = |differs: bool, change: ChannelChange| put(differs, Change::Channel(c, change));
        put(x.name != name, C::Name(name));
        put(x.on != on, C::On(on));
        put(differ(x.volts_per_div, volts_per_div), C::Range(volts_per_div));
        put(x.coupling != coupling, C::Coupling(coupling));
        put(differ(x.probe, probe), C::Probe(probe));
        put(differ(x.offset_div, offset_div), C::Offset(offset_div));
        put(differ(x.low_pass, low_pass), C::LowPass(low_pass));
        put(x.filter != filter, C::Filter(filter));
        put(differ(x.upper, upper), C::Upper(upper));
        put(x.bandwidth_limit != bandwidth_limit, C::BandwidthLimit(bandwidth_limit));
        put(x.invert != invert, C::Invert(invert));
        put(x.current != current, C::Current(current));
        put(differ(x.volts_per_amp, volts_per_amp), C::VoltsPerAmp(volts_per_amp));
    }
    put(differ(a.time_per_div, *time_per_div), Change::Timebase(*time_per_div));
    put(differ(a.hpos, *hpos), Change::Position(*hpos));
    {
        let TriggerSettings {
            kind,
            source,
            slope,
            mode,
            level,
            level2,
            width_is,
            width,
            holdoff,
            external,
            standard,
            sync,
            line,
            alternate,
            second,
        } = *trigger;
        let x = &a.trigger;
        use TriggerChange as T;
        let trig = |differs: bool, change: TriggerChange| put(differs, Change::Trigger(change));
        trig(x.kind != kind, T::Kind(kind));
        trig(x.source != source, T::Source(source.index()));
        trig(x.slope != slope, T::Slope(slope));
        trig(x.mode != mode, T::Mode(mode));
        trig(differ(x.level, level), T::Level(level));
        trig(differ(x.level2, level2), T::Level2(level2));
        trig(x.width_is != width_is, T::WidthIs(width_is));
        trig(differ(x.width, width), T::Width(width));
        trig(differ(x.holdoff, holdoff), T::Holdoff(holdoff));
        trig(x.external != external, T::External(external));
        trig(x.standard != standard, T::Standard(standard));
        trig(x.sync != sync, T::Sync(sync));
        trig(x.line != line, T::Line(line));
        trig(x.alternate != alternate, T::Alternate(alternate));
        let Condition { kind, slope, level, level2, width_is, width, holdoff } = second;
        let x = &a.trigger.second;
        use ConditionChange as K;
        let cond = |differs: bool, change: ConditionChange| put(differs, Change::Second(change));
        cond(x.kind != kind, K::Kind(kind));
        cond(x.slope != slope, K::Slope(slope));
        cond(differ(x.level, level), K::Level(level));
        cond(differ(x.level2, level2), K::Level2(level2));
        cond(x.width_is != width_is, K::WidthIs(width_is));
        cond(differ(x.width, width), K::Width(width));
        cond(differ(x.holdoff, holdoff), K::Holdoff(holdoff));
    }
    put(a.source != *source, Change::Source(*source));
    put(a.acquire != *acquire, Change::Acquire(*acquire));
    put(a.average != *average, Change::Average(*average));
    put(a.hires != *hires, Change::HighRes(*hires));
    put(a.multi != *multi, Change::Multi(*multi));
    let out = out.into_inner();
    let mut commands = Vec::new();
    // Stopped first: while running, the settings are brought to what the scope has,
    // and a file's are to be shown as they are.
    if a.running && !b.running {
        commands.push(Command::Stop);
    }
    if !out.is_empty() {
        commands.push(Command::Change(out));
    }
    if b.running && !a.running {
        commands.push(Command::Run);
    }
    commands
}

/// As `Settings`' own comparison: a value that is not a number differs from itself,
/// and is sent again rather than lost.
fn differ(a: f64, b: f64) -> bool {
    a != b
}

/// What a front end asks of the core.
#[derive(Debug)]
// Settings, with a place for four channels, are the largest of them, and commands are
// few and short-lived.
#[allow(clippy::large_enum_variant)]
pub enum Command {
    /// Settings, taken as they are, together; while running, what the scope has not
    /// got becomes the nearest it has (`Settings::fit`), as for every command here.
    Change(Vec<Change>),
    /// Settings asked for from outside, pulled into the ranges the program supports
    /// (`Settings::sanitize`) together; whatever that moved is told to the sender too.
    Checked(Vec<Change>),
    /// A whole setup, taken as it is: a file, auto set's result, the defaults.
    Load(Settings),
    Run,
    Stop,
    /// Wait for one trigger, then stop.
    Single,
    /// Capture without waiting for the trigger (Normal and Single).
    Force,
    /// The probe or cable responses to take out of each channel.
    Corrections(Corrections),
    /// Feed the timeline, and read without gaps where that can be done.
    Scrollback(bool),
    /// Put captures on the timeline (as they are by default); off, nothing goes on it,
    /// whatever `Scrollback` says.
    KeepCaptures(bool),
    ClearTimeline,
    /// Saved captures on the timeline, in place of what it holds.
    LoadTimeline(Vec<Arc<Frame>>),
    /// The most memory the timeline takes, in bytes.
    TimelineLimit(usize),
    /// Forget the newest captures kept for what collects over all of them.
    ClearRecent,
    /// Keep at least so many of the newest captures.
    KeepRecent(usize),
    /// Forget the latest capture.
    ClearLatest,
    Logger(LoggerCommand),
    Charge(ChargeCommand),
    DecodedLog(DecodedLogCommand),
    Mask(MaskCommand),
    /// What the software trigger waits for; `None` keeps every capture.
    SoftTrigger(Option<softtrig::Condition>),
    /// The multi port's level, where it is set by hand or by the mask test.
    MultiHigh(bool),
    /// Auto set's preference of the same name, for remote control.
    IgnoreCrosstalk(bool),
    /// How long to leave the scope alone between one waveform and the next, where it
    /// needs that (`Capabilities::fetch_pause`).
    FetchPause(Duration),
    /// How long a record is to be, where the scope has a choice
    /// (`Capabilities::records`); 0 leaves it to the driver.
    RecordLength(usize),
    /// What the demo signal shows.
    DemoScene(Scene),
    /// Which sound input to listen to, and at what rate; one that is open is closed and
    /// opened again.
    SoundInput(crate::sound::Choice),
    /// The scope's firmware from this file instead of the standard one.
    Firmware(Option<PathBuf>),
    /// Close the scope and open it again.
    Reconnect,
    /// Look for instruments on the LAN, in a thread of its own: `Event::Devices` when
    /// done, then `Core::lan`.
    SearchLan,
    /// Self-calibration: `Start`, `Gain` or `Reset` asks for one; anything else stops
    /// one that runs, or forgets how the last one ended.
    Calibrate(CalState),
    /// Recording every sample: `Start` asks for one, `Stop` ends it.
    Record(RecordState),
    /// Empty the log.
    ClearLog,
    /// End the capture thread; it lets go of the scope.
    Quit,
}

pub enum LoggerCommand {
    /// A new log in place of the last one; it collects while it runs.
    Start(Box<Logger>),
    Running(bool),
    /// Read only this stretch of each capture (seconds from the trigger).
    Span(Option<(f64, f64)>),
    /// End it; its rows stay to be read.
    Close,
}

/// A family's commands go to `Core::send` as they are.
impl From<LoggerCommand> for Command {
    fn from(c: LoggerCommand) -> Self {
        Command::Logger(c)
    }
}

impl From<ChargeCommand> for Command {
    fn from(c: ChargeCommand) -> Self {
        Command::Charge(c)
    }
}

impl From<DecodedLogCommand> for Command {
    fn from(c: DecodedLogCommand) -> Self {
        Command::DecodedLog(c)
    }
}

impl From<MaskCommand> for Command {
    fn from(c: MaskCommand) -> Self {
        Command::Mask(c)
    }
}

impl std::fmt::Debug for LoggerCommand {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LoggerCommand::Start(_) => write!(f, "Start"),
            LoggerCommand::Running(on) => write!(f, "Running({on})"),
            LoggerCommand::Span(span) => write!(f, "Span({span:?})"),
            LoggerCommand::Close => write!(f, "Close"),
        }
    }
}

pub enum DecodedLogCommand {
    /// A new log in place of the last one; the signal is read without gaps for it.
    Start(Box<DecodedLog>),
    /// End it: what is left is written and the file closed; the list stays to be read.
    Stop,
    /// Show a log that was made elsewhere (from the timeline), in place of the last one.
    Show(Box<DecodedLog>),
}

impl std::fmt::Debug for DecodedLogCommand {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DecodedLogCommand::Start(_) => write!(f, "Start"),
            DecodedLogCommand::Stop => write!(f, "Stop"),
            DecodedLogCommand::Show(_) => write!(f, "Show"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ChargeCommand {
    /// Whether the signal goes into the count at all.
    On(bool),
    Start,
    Stop,
    Pause,
    /// Take what flows now as zero.
    SetZero,
    ClearZero,
}

#[derive(Clone, Debug)]
pub enum MaskCommand {
    /// A new mask, counted afresh.
    Set(Mask),
    /// Start (counted afresh) or stop judging captures.
    Running(bool),
    StopOnFail(bool),
    Beep(bool),
    ResetCounts,
    /// The window has seen the capture that stopped the test.
    Seen,
}

/// What a front end hears from the core.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// A new capture is the latest (`Core::latest`).
    Frame,
    /// The software trigger looked at another capture and did not keep it.
    Looked,
    Status(Status),
    /// The settings were changed by another front end, or not as asked: take them
    /// over from `Core::settings`.
    Settings,
    /// A single shot has ended and the core has stopped.
    SingleDone,
    /// The mask test stopped on a capture that failed.
    MaskHalted,
    Calibration(CalState),
    Record(RecordState),
    /// The scopes found have changed (`Core::devices`).
    Devices,
    /// A line for the log (also kept in `Core::log`).
    Log(String),
}

impl Event {
    /// An event that only says something changed: one queued is enough.
    fn replaces(&self, other: &Event) -> bool {
        !matches!(self, Event::Log(_) | Event::SingleDone)
            && std::mem::discriminant(self) == std::mem::discriminant(other)
    }
}

/// Where the search of the LAN stands.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LanSearch {
    pub searching: bool,
    /// A search has finished, so `found` says what is there.
    pub done: bool,
    pub found: Vec<crate::devices::Instrument>,
}

/// A store of the core: read by anyone, written by the core only.
#[derive(Default, Debug)]
pub struct Store<T>(Mutex<T>);

/// Reading a store. The capture thread waits while it is held: keep it short.
pub struct Read<'a, T>(MutexGuard<'a, T>);

impl<T> std::ops::Deref for Read<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T> Store<T> {
    pub fn new(value: T) -> Self {
        Store(Mutex::new(value))
    }

    /// Whoever holds the store alone may change it.
    #[cfg(any(test, feature = "testing"))]
    pub fn get_mut(&mut self) -> &mut T {
        self.0.get_mut().unwrap_or_else(|e| e.into_inner())
    }

    pub fn read(&self) -> Read<'_, T> {
        Read(self.0.locked())
    }

    /// Writing, for the core.
    #[cfg(not(any(test, feature = "testing")))]
    pub(in crate::acquisition) fn locked(&self) -> MutexGuard<'_, T> {
        self.0.locked()
    }

    /// Writing, for the core, and for tests that need a state no command makes (the
    /// app's tests reach it through the `testing` feature).
    #[cfg(any(test, feature = "testing"))]
    pub fn locked(&self) -> MutexGuard<'_, T> {
        self.0.locked()
    }
}

type Wake = Arc<dyn Fn(&Event) + Send + Sync>;

struct Subscriber {
    id: u64,
    queue: Arc<Mutex<VecDeque<Event>>>,
    wake: Wake,
}

/// The subscribers' queues.
#[derive(Default)]
pub(super) struct Hub {
    subscribers: Mutex<Vec<Subscriber>>,
    next: AtomicU64,
}

/// Most events a queue holds; the oldest go first. Only log lines pile up.
const QUEUE: usize = 1000;

impl Hub {
    /// Give `e` to every subscriber but `skip`.
    pub(super) fn emit(&self, e: Event, skip: u64) {
        let to: Vec<(Arc<Mutex<VecDeque<Event>>>, Wake)> = {
            let subscribers = self.subscribers.locked();
            subscribers.iter().filter(|s| s.id != skip).map(|s| (s.queue.clone(), s.wake.clone())).collect()
        };
        for (queue, wake) in to {
            {
                let mut q = queue.locked();
                q.retain(|old| !e.replaces(old));
                if q.len() >= QUEUE {
                    q.pop_front();
                }
                q.push_back(e.clone());
            }
            wake(&e);
        }
    }
}

impl std::fmt::Debug for Hub {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Hub({} subscribers)", self.subscribers.locked().len())
    }
}

/// No front end: told of everything.
const NOBODY: u64 = 0;

/// A front end's hold on the core.
#[derive(Clone)]
pub struct Core {
    pub(super) shared: Arc<Shared>,
    /// Who sends: its own settings changes are not told back to it.
    origin: u64,
}

impl Shared {
    /// A device has been opened: the settings are now for it, and brought to what it
    /// has (stopped, once they run: they may be a file's). No `Event::Settings`, which says that someone changed them: a front end that
    /// keeps its own does the same (`Core::limits`) when it hears of the new status.
    /// Probe factors the scope has of its own are taken over, and that is told.
    pub(super) fn on_scope(&self, scope: &dyn ownoscope_instruments::scope::Scope) {
        let limits = Limits::of(scope.capabilities());
        let mut s = self.settings.locked();
        let probes = s.take_probes(scope);
        if !s.limits.same(&limits) {
            s.limits = limits;
            if s.running {
                s.fit();
            }
        }
        // The engine sets the scope up after this in any case.
        self.generation.fetch_add(1, Ordering::Release);
        drop(s);
        if probes {
            self.hub.emit(Event::Settings, NOBODY);
        }
    }

    /// Take into the settings what was changed on the scope itself (`Scope::refresh`),
    /// and tell every front end.
    pub(super) fn take_setup(&self, got: &Setup) {
        let changed = {
            let mut s = self.settings.locked();
            let before = *s;
            crate::setup::take(&mut s, got);
            s.sanitize();
            *s != before
        };
        if changed {
            self.generation.fetch_add(1, Ordering::Release);
            self.hub.emit(Event::Settings, NOBODY);
        }
    }
}

impl Core {
    /// The core's state with these settings; the capture thread is started apart
    /// (`spawn`).
    pub fn new(settings: Settings, firmware: Option<std::path::PathBuf>) -> Core {
        Core { shared: Shared::new(settings, firmware), origin: NOBODY }
    }

    /// A hold on the same core for another front end: what it changes is told to
    /// this one. (A clone sends as this one.)
    pub fn another(&self) -> Core {
        Core { shared: self.shared.clone(), origin: NOBODY }
    }

    /// Start the capture thread. It ends with `Command::Quit`.
    pub fn spawn(&self) -> std::thread::JoinHandle<()> {
        super::spawn(self.shared.clone())
    }

    /// Hear the core's events. `wake` is called (on the core's threads) after each is
    /// queued; it must not wait.
    pub fn subscribe(&self, wake: impl Fn(&Event) + Send + Sync + 'static) -> Subscription {
        let hub = &self.shared.hub;
        let id = hub.next.fetch_add(1, Ordering::Relaxed) + 1;
        let queue = Arc::new(Mutex::new(VecDeque::new()));
        hub.subscribers.locked().push(Subscriber { id, queue: queue.clone(), wake: Arc::new(wake) });
        Subscription { core: Core { shared: self.shared.clone(), origin: id }, queue }
    }

    pub fn send(&self, command: impl Into<Command>) {
        let command = command.into();
        let shared = &self.shared;
        match command {
            Command::Change(changes) => self.settings_edit(false, |s| changes.into_iter().for_each(|c| c.apply(s))),
            Command::Checked(changes) => self.settings_edit(true, |s| changes.into_iter().for_each(|c| c.apply(s))),
            Command::Load(wanted) => self.settings_edit(false, |s| *s = wanted),
            Command::Run => self.settings_edit(false, |s| s.running = true),
            Command::Stop => self.settings_edit(false, |s| s.running = false),
            Command::Single => self.settings_edit(false, |s| (s.running, s.trigger.mode) = (true, TrigMode::Single)),
            Command::Force => shared.force.store(true, Ordering::Release),
            Command::Corrections(c) => {
                let changed = {
                    let mut now = shared.corrections.locked();
                    let changed = *now != c;
                    *now = c;
                    changed
                };
                if changed {
                    // Captures with and without it are not averaged together.
                    shared.generation.fetch_add(1, Ordering::Release);
                }
            }
            Command::Scrollback(on) => {
                if shared.scrollback.swap(on, Ordering::Relaxed) != on {
                    shared.generation.fetch_add(1, Ordering::Release);
                }
            }
            Command::KeepCaptures(on) => {
                // Under the timeline's lock, which the capture thread holds while it adds.
                let _timeline = shared.timeline.locked();
                shared.keep_captures.store(on, Ordering::Relaxed);
            }
            Command::ClearTimeline => shared.timeline.locked().clear(),
            Command::LoadTimeline(frames) => shared.timeline.locked().load(&frames),
            Command::TimelineLimit(bytes) => shared.timeline.locked().set_limit(bytes),
            Command::ClearRecent => shared.recent.locked().clear(),
            Command::KeepRecent(count) => shared.recent.locked().ask_for(count),
            Command::ClearLatest => *shared.latest.locked() = None,
            Command::Logger(c) => {
                let mut logger = shared.logger.locked();
                match c {
                    LoggerCommand::Start(log) => *logger = Some(*log),
                    LoggerCommand::Running(on) => shared.log_running.store(on, Ordering::Relaxed),
                    LoggerCommand::Span(span) => logger.iter_mut().for_each(|l| l.span = span),
                    LoggerCommand::Close => {
                        shared.log_running.store(false, Ordering::Relaxed);
                        logger.iter_mut().for_each(Logger::close);
                    }
                }
            }
            Command::DecodedLog(c) => {
                let mut log = shared.declog.locked();
                match c {
                    DecodedLogCommand::Start(new) => {
                        log.iter_mut().for_each(DecodedLog::stop);
                        *log = Some(*new);
                        shared.declog_on.store(true, Ordering::Relaxed);
                    }
                    DecodedLogCommand::Show(new) => {
                        shared.declog_on.store(false, Ordering::Relaxed);
                        log.iter_mut().for_each(DecodedLog::stop);
                        *log = Some(*new);
                    }
                    DecodedLogCommand::Stop => {
                        shared.declog_on.store(false, Ordering::Relaxed);
                        log.iter_mut().for_each(DecodedLog::stop);
                    }
                }
            }
            Command::Charge(c) => {
                let mut charge = shared.charge.locked();
                match c {
                    ChargeCommand::On(on) => shared.charge_on.store(on, Ordering::Relaxed),
                    ChargeCommand::Start => charge.start(),
                    ChargeCommand::Stop => charge.stop(),
                    ChargeCommand::Pause => charge.pause(),
                    ChargeCommand::SetZero => drop(charge.set_zero()),
                    ChargeCommand::ClearZero => charge.clear_zero(),
                }
            }
            Command::Mask(c) => {
                let mut test = shared.mask.locked();
                match c {
                    MaskCommand::Set(mask) => {
                        test.mask = mask;
                        test.reset_counts();
                    }
                    MaskCommand::Running(on) => {
                        if on && !test.running {
                            test.reset_counts();
                        }
                        test.running = on;
                    }
                    MaskCommand::StopOnFail(on) => test.stop_on_fail = on,
                    MaskCommand::Beep(on) => test.beep = on,
                    MaskCommand::ResetCounts => test.reset_counts(),
                    MaskCommand::Seen => test.halted = None,
                }
            }
            Command::SoftTrigger(condition) => {
                if shared.soft.locked().set(condition) {
                    // The scope is set up for it again, and what is being averaged
                    // starts over.
                    shared.generation.fetch_add(1, Ordering::Release);
                }
            }
            Command::MultiHigh(high) => shared.multi_high.store(high, Ordering::Relaxed),
            Command::IgnoreCrosstalk(on) => shared.ignore_crosstalk.store(on, Ordering::Relaxed),
            Command::FetchPause(pause) => *shared.fetch_pause.locked() = pause,
            Command::RecordLength(n) => shared.record_length.store(n, Ordering::Relaxed),
            Command::DemoScene(scene) => *shared.demo_scene.locked() = scene,
            Command::SoundInput(mut choice) => {
                choice.sanitize();
                *shared.sound_input.locked() = choice;
            }
            Command::Firmware(path) => *shared.firmware.locked() = path,
            Command::Reconnect => shared.reconnect.store(true, Ordering::Relaxed),
            Command::SearchLan => {
                let mut lan = shared.lan.locked();
                if !lan.searching {
                    lan.searching = true;
                    let shared = shared.clone();
                    std::thread::spawn(move || {
                        let found = crate::devices::search_lan();
                        shared.log(format!("found {} instruments on the LAN", found.len()));
                        *shared.lan.locked() = LanSearch { searching: false, done: true, found };
                        shared.emit(Event::Devices);
                    });
                }
            }
            Command::Calibrate(state) => *shared.calibration.locked() = state,
            Command::Record(state) => *shared.record.locked() = state,
            Command::ClearLog => shared.log.locked().clear(),
            Command::Quit => shared.quit.store(true, Ordering::Relaxed),
        }
    }

    /// Change the settings; with `check`, as `Settings::sanitize` wants them. Everyone
    /// else is told, and the sender too if checking moved anything.
    fn settings_edit(&self, check: bool, edit: impl FnOnce(&mut Settings)) {
        let shared = &self.shared;
        let (before, asked, after) = {
            let mut s = shared.settings.locked();
            let before = *s;
            edit(&mut s);
            s.limits = before.limits;
            let asked = *s;
            if check {
                s.sanitize();
            }
            // What is shown while stopped may be a file's.
            if s.running {
                s.fit();
            }
            (before, asked, *s)
        };
        if after.running && !before.running || after != before {
            shared.single_done.store(false, Ordering::Relaxed);
        }
        if after == before && asked == after {
            return;
        }
        shared.generation.fetch_add(1, Ordering::Release);
        shared.hub.emit(Event::Settings, if asked == after { self.origin } else { NOBODY });
    }

    pub fn settings(&self) -> Settings {
        *self.shared.settings.locked()
    }

    /// What the scope opened last can do.
    pub fn limits(&self) -> Limits {
        self.shared.settings.locked().limits
    }

    pub fn latest(&self) -> Option<Arc<Frame>> {
        self.shared.latest.locked().clone()
    }

    pub fn status(&self) -> Status {
        self.shared.status.locked().clone()
    }

    pub fn calibration(&self) -> CalState {
        self.shared.calibration.locked().clone()
    }

    pub fn record(&self) -> RecordState {
        self.shared.record.locked().clone()
    }

    pub fn corrections(&self) -> Corrections {
        self.shared.corrections.locked().clone()
    }

    pub fn timeline(&self) -> &Store<Timeline> {
        &self.shared.timeline
    }

    /// The newest captures as they came, for what collects over all of them.
    pub fn recent(&self) -> &Store<Recent> {
        &self.shared.recent
    }

    /// The slow log, kept after it ends until the next one starts.
    pub fn logger(&self) -> &Store<Option<Logger>> {
        &self.shared.logger
    }

    /// The decoded serial line being logged; kept after it ends until the next one.
    pub fn declog(&self) -> &Store<Option<DecodedLog>> {
        &self.shared.declog
    }

    pub fn charge(&self) -> &Store<Charge> {
        &self.shared.charge
    }

    pub fn mask(&self) -> &Store<MaskTest> {
        &self.shared.mask
    }

    pub fn soft_trigger(&self) -> &Store<SoftTrigger> {
        &self.shared.soft
    }

    /// The log's lines, oldest first.
    pub fn log_lines(&self) -> &Store<VecDeque<String>> {
        &self.shared.log
    }

    /// The signal goes into the charge count.
    pub fn charge_on(&self) -> bool {
        self.shared.charge_on.load(Ordering::Relaxed)
    }

    pub fn scrollback(&self) -> bool {
        self.shared.scrollback.load(Ordering::Relaxed)
    }

    /// Whether captures go on the timeline (`Command::KeepCaptures`).
    pub fn keep_captures(&self) -> bool {
        self.shared.keep_captures.load(Ordering::Relaxed)
    }

    pub fn multi_high(&self) -> bool {
        self.shared.multi_high.load(Ordering::Relaxed)
    }

    pub fn fetch_pause(&self) -> Duration {
        *self.shared.fetch_pause.locked()
    }

    pub fn record_length(&self) -> usize {
        self.shared.record_length.load(Ordering::Relaxed)
    }

    pub fn ignore_crosstalk(&self) -> bool {
        self.shared.ignore_crosstalk.load(Ordering::Relaxed)
    }

    /// The connected scope uses the user's own calibration.
    pub fn untried_driver(&self) -> bool {
        self.shared.untried.load(Ordering::Relaxed)
    }

    pub fn own_calibration(&self) -> bool {
        self.shared.own_calibration.load(Ordering::Relaxed)
    }

    /// The scopes found at the last look, for the source picker.
    pub fn devices(&self) -> Vec<crate::devices::Found> {
        self.shared.devices.locked().clone()
    }

    /// The instruments the last search of the LAN found (`Command::SearchLan`).
    pub fn lan(&self) -> LanSearch {
        self.shared.lan.locked().clone()
    }

    /// The USBTMC instruments plugged in (asked `*IDN?` once where their interface
    /// was free), kept up to date as they are plugged in and out.
    pub fn usbtmc(&self) -> Vec<crate::devices::Instrument> {
        self.shared.usbtmc.locked().clone()
    }

    /// The connection string of the scope that is open.
    pub fn device(&self) -> Option<String> {
        self.shared.device.locked().clone()
    }

    /// Waiting for a trigger.
    pub fn waiting(&self) -> bool {
        self.shared.waiting.load(Ordering::Relaxed)
    }

    /// Captures made so far.
    pub fn frames(&self) -> u64 {
        self.shared.frames.load(Ordering::Relaxed)
    }

    pub fn log(&self, line: impl Into<String>) {
        self.shared.log(line);
    }
}

/// A front end's queue of events; it stops hearing them when dropped.
pub struct Subscription {
    core: Core,
    queue: Arc<Mutex<VecDeque<Event>>>,
}

impl Subscription {
    /// The core, sending as this subscriber.
    pub fn core(&self) -> &Core {
        &self.core
    }

    /// The events since the last call, oldest first.
    pub fn events(&self) -> Vec<Event> {
        self.queue.locked().drain(..).collect()
    }
}

impl Drop for Subscription {
    fn drop(&mut self) {
        self.core.shared.hub.subscribers.locked().retain(|s| s.id != self.core.origin);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Settings in which every field differs from the defaults.
    fn everything_else() -> Settings {
        let mut s = Settings::default();
        // Only the channels of the scope the settings are for (the VDS1022's two).
        for (i, c) in s.ch.iter_mut().enumerate().take(2) {
            let k = i as f64 + 1.0;
            *c = ChannelSettings {
                name: Name::new("x"),
                on: !c.on,
                volts_per_div: c.volts_per_div * 2.0,
                old_range: c.old_range,
                coupling: if c.coupling == Coupling::DC { Coupling::AC } else { Coupling::DC },
                probe: c.probe + k,
                offset_div: c.offset_div + k,
                low_pass: c.low_pass + k,
                filter: if c.filter == Filter::LowPass { Filter::HighPass } else { Filter::LowPass },
                upper: c.upper + k,
                bandwidth_limit: !c.bandwidth_limit,
                invert: !c.invert,
                current: !c.current,
                volts_per_amp: c.volts_per_amp + k,
            };
        }
        s.step_time(1);
        s.hpos += 0.1;
        let t = &mut s.trigger;
        *t = TriggerSettings {
            kind: if t.kind == TrigKind::Edge { TrigKind::Pulse } else { TrigKind::Edge },
            source: t.source.partner(),
            slope: t.slope.other(),
            mode: if t.mode == TrigMode::Normal { TrigMode::Single } else { TrigMode::Normal },
            level: t.level + 1.0,
            level2: t.level2 + 1.0,
            width_is: if t.width_is == WidthIs::Longer { WidthIs::Shorter } else { WidthIs::Longer },
            width: t.width * 2.0,
            holdoff: t.holdoff + 1.0,
            external: !t.external,
            standard: if t.standard == VideoStandard::Pal { VideoStandard::Ntsc } else { VideoStandard::Pal },
            sync: if t.sync == VideoSync::Line { VideoSync::LineNumber } else { VideoSync::Line },
            line: t.line + 1,
            alternate: !t.alternate,
            second: Condition {
                kind: if t.second.kind == TrigKind::Edge { TrigKind::Slope } else { TrigKind::Edge },
                slope: t.second.slope.other(),
                level: t.second.level + 1.0,
                level2: t.second.level2 + 1.0,
                width_is: if t.second.width_is == WidthIs::Longer { WidthIs::Equal } else { WidthIs::Longer },
                width: t.second.width * 3.0,
                holdoff: t.second.holdoff + 2.0,
            },
        };
        s.running = !s.running;
        s.source = if s.source == SourcePref::Demo { SourcePref::Scope } else { SourcePref::Demo };
        s.acquire = if s.acquire == Acquire::Sample { Acquire::Peak } else { Acquire::Sample };
        s.average += 3;
        s.hires += 40;
        s.multi = if s.multi == MultiOut::Level { MultiOut::Trigger } else { MultiOut::Level };
        s
    }

    fn played(from: Settings, commands: Vec<Command>) -> Settings {
        let core = Core::new(from, None);
        commands.into_iter().for_each(|c| core.send(c));
        core.settings()
    }

    #[test]
    fn the_difference_of_two_settings_turns_one_into_the_other() {
        let (a, b) = (Settings::default(), everything_else());
        assert_eq!(played(a, diff(&a, &b)), b);
        assert_eq!(played(b, diff(&b, &a)), a);
        assert!(diff(&a, &a).is_empty());
    }

    #[test]
    fn every_field_is_a_change_of_its_own() {
        let (a, b) = (Settings::default(), everything_else());
        let all = diff(&a, &b);
        // Stopped before the changes, started after them.
        let [Command::Stop, Command::Change(changes)] = &all[..] else { panic!("{all:?}") };
        assert!(matches!(diff(&b, &a)[..], [Command::Change(_), Command::Run]));
        // Each change alone moves exactly one field: no two of them overlap.
        for c in changes {
            let mut s = a;
            c.apply(&mut s);
            assert_eq!(diff(&a, &s).len(), 1, "{c:?}");
            let Command::Change(one) = &diff(&a, &s)[0] else { panic!() };
            assert_eq!(one, &[*c]);
        }
        // 13 for each channel, 14 + 7 for the trigger, 7 more.
        assert_eq!(changes.len(), 2 * 13 + 14 + 7 + 7);
    }

    #[test]
    fn a_change_is_told_to_everyone_but_its_sender() {
        let core = Core::new(Settings::default(), None);
        let woken = Arc::new(AtomicU64::new(0));
        let w = woken.clone();
        let window = core.subscribe(move |_| {
            w.fetch_add(1, Ordering::Relaxed);
        });
        let remote = core.subscribe(|_| {});
        window.core().send(Command::Change(vec![Change::Timebase(200e-9)]));
        assert!(window.events().is_empty());
        assert_eq!(remote.events(), [Event::Settings]);
        remote.core().send(Command::Stop);
        remote.core().send(Command::Change(vec![Change::Average(4)]));
        // One is enough to say the settings changed.
        assert_eq!(window.events(), [Event::Settings]);
        assert_eq!(woken.load(Ordering::Relaxed), 2);
        // Nothing changed: nothing to tell.
        remote.core().send(Command::Change(vec![Change::Average(4)]));
        assert!(window.events().is_empty());
        // Handed on to another front end (the window's SCPI server): told.
        window.core().another().send(Command::Change(vec![Change::Average(2)]));
        assert_eq!(window.events(), [Event::Settings]);
        let woken_before = woken.load(Ordering::Relaxed);
        drop(window);
        remote.core().send(Command::Run);
        assert_eq!(woken.load(Ordering::Relaxed), woken_before);
        assert_eq!(core.settings().tdiv(), 200e-9);
    }

    #[test]
    fn a_checked_change_the_core_moved_is_told_to_its_sender_too() {
        let core = Core::new(Settings::default(), None);
        let remote = core.subscribe(|_| {});
        remote.core().send(Command::Checked(vec![Change::Position(1.5)]));
        assert_eq!(remote.events(), [Event::Settings]);
        assert_eq!(core.settings().hpos, 1.0);
        // As asked: not told back.
        remote.core().send(Command::Checked(vec![Change::Position(0.5)]));
        assert!(remote.events().is_empty());
    }

    #[test]
    fn log_lines_queue_up_and_the_oldest_go_first() {
        let core = Core::new(Settings::default(), None);
        let sub = core.subscribe(|_| {});
        for i in 0..QUEUE + 5 {
            core.log(format!("{i}"));
        }
        let events = sub.events();
        assert_eq!(events.len(), QUEUE);
        assert!(matches!(&events[0], Event::Log(l) if l.ends_with(" 5")));
    }
}
