//! Background acquisition: talks to the scope (or the demo signal), applies the
//! software trigger, and hands finished frames to the UI.

use crate::settings::MAX_CHANNELS;
use ownoscope_instruments::lock::Locked;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use crate::charge::Charge;
use crate::correction::Correction;
use crate::declog::DecodedLog;
use crate::demo::Scene;
use crate::firmware;
use crate::logger::Logger;
use crate::mask::MaskTest;
use crate::measure;
use crate::processing::{self, Averager, Band};
use crate::recent::Recent;
use crate::settings::{
    ChannelSettings, Coupling, Filter, MultiOut, Settings, Slope, SourcePref, TrigKind, TrigMode, TriggerSettings,
    WidthIs,
};
use crate::softtrig::{self, SoftTrigger};
use crate::stream;
use crate::timeline::{Flags, Timeline};
use crate::vds1022::{self, ADC_SIZE, ROLL_SAMPLES};
use ownoscope_instruments::clock::{self, Clock};
use ownoscope_instruments::usb;

pub mod api;
mod engine;
mod live;
mod session;
#[cfg(test)]
mod sessions;
#[cfg(test)]
mod timing;

use api::Hub;
pub use api::{Change, Command, Core, Event, Store, Subscription};
use engine::Engine;
use session::Session;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SourceKind {
    Demo,
    Scope,
    /// The computer's sound input.
    Sound,
    /// Opened from a saved capture.
    File,
}

/// One acquisition: samples at the probe tip, in volts or amps (`ChannelSettings::unit`).
#[derive(Clone, Debug)]
pub struct Frame {
    /// Seconds per sample.
    pub dt: f64,
    /// Time of sample 0 relative to the trigger point.
    pub t0: f64,
    pub ch: [Option<Vec<f32>>; MAX_CHANNELS],
    /// Frequency from the scope's hardware counter, when it has one.
    pub hw_freq: [Option<f64>; MAX_CHANNELS],
    pub triggered: bool,
    /// Roll mode's moving trace: the newest samples, not one finished capture.
    pub rolling: bool,
    pub source: SourceKind,
    pub seq: u64,
    /// When the capture was taken, in seconds since 1970; 0 where a file does not say.
    pub time: f64,
    /// The settings this capture was made with.
    pub settings: Settings,
    /// The samples as captured, where filtering or averaging changed them.
    pub unprocessed: [Option<Vec<f32>>; MAX_CHANNELS],
    /// Channels known to be overloaded, whatever the samples show: a saved capture
    /// remembers it.
    pub overload: [bool; MAX_CHANNELS],
}

impl Frame {
    /// The same capture with other probe or current-display settings, so that a
    /// stopped trace follows them. `None` when they are what the capture already has.
    pub fn rescaled(&self, now: &Settings) -> Option<Frame> {
        let changed = |c: usize| {
            let (a, b) = (&self.settings.ch[c], &now.ch[c]);
            a.current != b.current || a.scale() != b.scale() || a.name != b.name
        };
        if !changed(0) && !changed(1) {
            return None;
        }
        let mut f = self.clone();
        for c in 0..MAX_CHANNELS {
            let (old, new) = (self.settings.ch[c], now.ch[c]);
            let factor = new.scale() / old.scale();
            let to = &mut f.settings.ch[c];
            (to.probe, to.current, to.volts_per_amp) = (new.probe, new.current, new.volts_per_amp);
            to.name = new.name;
            for d in [&mut f.ch[c], &mut f.unprocessed[c]].into_iter().flatten() {
                d.iter_mut().for_each(|v| *v = (*v as f64 * factor) as f32);
            }
            if f.settings.trigger.source.index() != c {
                f.settings.trigger.second.level *= factor;
                f.settings.trigger.second.level2 *= factor;
            }
            if f.settings.trigger.source.index() == c {
                f.settings.trigger.level *= factor;
                f.settings.trigger.level2 *= factor;
            }
        }
        Some(f)
    }

    /// How much of the screen the record covers, from 0 to 1. A scope whose record is
    /// shorter than the screen at this timebase leaves the rest empty (until record
    /// lengths come from the scope's capabilities, phase 7).
    pub fn screen_covered(&self) -> f64 {
        let Some(len) = self.ch.iter().flatten().map(Vec::len).max() else { return 0.0 };
        let (left, right) = (self.settings.t_left(), self.settings.t_right());
        let from = self.t0.max(left);
        let to = (self.t0 + len.saturating_sub(1) as f64 * self.dt).min(right);
        ((to - from) / (right - left)).clamp(0.0, 1.0)
    }

    /// The value of a trace `d` of this capture at a time, between two samples by a
    /// straight line. `None` outside the record and in gaps.
    /// Channel `c`'s samples across the screen the capture was made for, and the time
    /// of the first. The record's samples beside the screen are not all good.
    pub fn on_screen(&self, c: usize) -> Option<(f64, &[f32])> {
        let d = self.ch[c].as_ref()?;
        let r = self.range(self.settings.t_left(), self.settings.t_right(), d.len());
        Some((self.t0 + r.start as f64 * self.dt, &d[r]))
    }

    pub fn value_at(&self, d: &[f32], t: f64) -> Option<f64> {
        let x = (t - self.t0) / self.dt;
        if d.is_empty() || !(0.0..=(d.len() - 1) as f64).contains(&x) {
            return None;
        }
        let i = x.floor() as usize;
        let (a, b) = (d[i] as f64, d[(i + 1).min(d.len() - 1)] as f64);
        let v = if x == i as f64 { a } else { a + (b - a) * (x - i as f64) };
        v.is_finite().then_some(v)
    }

    /// Index range of samples that fall between t_a and t_b.
    pub fn range(&self, t_a: f64, t_b: f64, len: usize) -> std::ops::Range<usize> {
        let a = ((t_a - self.t0) / self.dt).ceil().max(0.0) as usize;
        let b = (((t_b - self.t0) / self.dt).floor() + 1.0).max(0.0) as usize;
        a.min(len)..b.min(len)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Starting,
    Demo,
    /// The computer's sound input is the signal.
    Sound,
    Searching,
    Connecting,
    Connected(String),
    /// The scope is waiting for this firmware file.
    NeedFirmware(crate::firmware::Request),
    Error(String),
}

/// Where recording every sample stands. The window asks with `Start` and ends one by
/// setting `Stop`; the capture thread answers.
#[derive(Clone, Debug, PartialEq, Default)]
pub enum RecordState {
    #[default]
    Idle,
    /// Record to a file, for so many seconds if said.
    Start(PathBuf, Option<f64>),
    Running(stream::Progress),
    Stop,
    /// It has ended, with what was written, or why it could not be.
    Done(String),
    Failed(String),
}

/// Where self-calibration stands. The window asks with `Start` or `Reset`, and stops a
/// running one by setting anything else.
#[derive(Clone, Debug, PartialEq, Default)]
pub enum CalState {
    #[default]
    Idle,
    Start,
    /// Set the amplification of a channel (0 or 1) from this voltage on its input.
    Gain(usize, f64),
    /// Go back to the factory values.
    Reset,
    /// How far it is, 0 to 1.
    Running(f32),
    Done(String),
    Failed(String),
}

struct Shared {
    pub settings: Mutex<Settings>,
    /// The probe or cable response taken out of each channel.
    pub corrections: Mutex<Corrections>,
    pub generation: AtomicU64,
    pub latest: Mutex<Option<Arc<Frame>>>,
    /// The newest captures as they came, for what collects over all of them.
    pub recent: Store<Recent>,
    /// Everything seen, on one line of time.
    pub timeline: Store<Timeline>,
    /// Feed the timeline, and read without gaps where that can be done.
    pub scrollback: AtomicBool,
    /// Put captures on the timeline; off, it is fed nothing at all.
    pub keep_captures: AtomicBool,
    /// The slow log, kept after it ends until the next one starts.
    pub logger: Store<Option<Logger>>,
    /// Captures go into the log.
    pub log_running: AtomicBool,
    pub charge: Store<Charge>,
    /// The decoded serial line being logged, kept after it ends until the next one.
    pub declog: Store<Option<DecodedLog>>,
    /// The decoded log runs: the signal is read without gaps for it.
    pub declog_on: AtomicBool,
    /// The signal goes into the charge count.
    pub charge_on: AtomicBool,
    pub mask: Store<MaskTest>,
    pub soft: Store<SoftTrigger>,
    pub status: Mutex<Status>,
    pub waiting: AtomicBool,
    pub single_done: AtomicBool,
    /// The preference of the same name in auto set, for remote control.
    pub ignore_crosstalk: AtomicBool,
    /// `Command::FetchPause`.
    pub fetch_pause: Mutex<Duration>,
    /// `Command::RecordLength`.
    pub record_length: std::sync::atomic::AtomicUsize,
    /// Request to capture without waiting for the trigger (Normal and Single).
    pub force: AtomicBool,
    /// The level asked of the multi port, when it puts out the mask test's result or
    /// a level set by hand.
    pub multi_high: AtomicBool,
    /// What the demo signal is to show.
    pub demo_scene: Arc<Mutex<Scene>>,
    /// Which sound input is listened to, and at what rate.
    pub sound_input: Arc<Mutex<crate::sound::Choice>>,
    pub log: Store<VecDeque<String>>,
    pub firmware: Mutex<Option<PathBuf>>,
    pub reconnect: AtomicBool,
    /// The scopes found at the last look (`devices::Found`), for the source picker.
    pub devices: Mutex<Vec<crate::devices::Found>>,
    /// The connection string of the scope that is open.
    pub device: Mutex<Option<String>>,
    /// The last search of the LAN for instruments (`Command::SearchLan`).
    pub lan: Mutex<api::LanSearch>,
    /// The USBTMC instruments plugged in, for the source picker (the session keeps it).
    pub usbtmc: Mutex<Vec<crate::devices::Instrument>>,
    pub calibration: Mutex<CalState>,
    pub record: Mutex<RecordState>,
    /// The connected scope uses the user's own calibration.
    pub own_calibration: AtomicBool,
    /// The open scope's driver is untried on a real one.
    pub untried: AtomicBool,
    pub quit: AtomicBool,
    pub frames: AtomicU64,
    hub: Hub,
}

impl Shared {
    /// The scrollback keeps the signal between captures as well.
    pub fn gapless(&self) -> bool {
        self.scrollback.load(Ordering::Relaxed) && self.keep_captures.load(Ordering::Relaxed)
            || self.declog_on.load(Ordering::Relaxed)
    }

    pub fn new(settings: Settings, firmware: Option<PathBuf>) -> Arc<Self> {
        Arc::new(Shared {
            settings: Mutex::new(settings),
            corrections: Default::default(),
            generation: AtomicU64::new(1),
            latest: Mutex::new(None),
            recent: Default::default(),
            timeline: Default::default(),
            scrollback: AtomicBool::new(false),
            keep_captures: AtomicBool::new(true),
            logger: Store::new(None),
            log_running: AtomicBool::new(false),
            charge: Default::default(),
            charge_on: AtomicBool::new(false),
            declog: Store::new(None),
            declog_on: AtomicBool::new(false),
            mask: Default::default(),
            soft: Default::default(),
            status: Mutex::new(Status::Starting),
            waiting: AtomicBool::new(false),
            single_done: AtomicBool::new(false),
            ignore_crosstalk: AtomicBool::new(true),
            fetch_pause: Mutex::new(ownoscope_instruments::sds1104xe::PAUSE),
            record_length: Default::default(),
            force: AtomicBool::new(false),
            multi_high: AtomicBool::new(false),
            demo_scene: Arc::default(),
            sound_input: Arc::default(),
            log: Store::new(VecDeque::new()),
            firmware: Mutex::new(firmware),
            reconnect: AtomicBool::new(false),
            devices: Mutex::new(Vec::new()),
            device: Mutex::new(None),
            lan: Mutex::new(api::LanSearch::default()),
            usbtmc: Mutex::new(Vec::new()),
            record: Default::default(),
            calibration: Mutex::new(CalState::Idle),
            own_calibration: AtomicBool::new(false),
            untried: AtomicBool::new(false),
            quit: AtomicBool::new(false),
            frames: AtomicU64::new(0),
            hub: Hub::default(),
        })
    }

    pub fn log(&self, line: impl Into<String>) {
        let line = format!("[{}] {}", chrono_like_now(), line.into());
        {
            let mut l = self.log.locked();
            l.push_back(line.clone());
            while l.len() > 2000 {
                l.pop_front();
            }
        }
        self.emit(Event::Log(line));
    }

    /// Tell every front end.
    fn emit(&self, e: Event) {
        self.hub.emit(e, 0);
    }

    fn set_status(&self, s: Status) {
        let mut now = self.status.locked();
        if *now != s {
            *now = s.clone();
            drop(now);
            self.emit(Event::Status(s));
        }
    }
}

fn chrono_like_now() -> String {
    clock_text(unix_time())
}

/// Seconds since 1970.
pub fn unix_time() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs_f64()
}

/// The date (UTC) of a moment given in seconds since 1970, as 2026-11-30.
pub fn date_text(unix: f64) -> String {
    // Count in cycles of 400 years that begin on 1 March, so that a leap day ends one.
    let days = (unix.max(0.0) / 86_400.0) as u64 + 719_468;
    let (era, of_era) = (days / 146_097, days % 146_097);
    let year = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    // Months from March: five of them have 153 days.
    let month = (5 * of_year + 2) / 153;
    let day = of_year - (153 * month + 2) / 5 + 1;
    let (month, next) = if month < 10 { (month + 3, 0) } else { (month - 9, 1) };
    format!("{:04}-{month:02}-{day:02}", era * 400 + year + next)
}

/// The time of day (UTC) of a moment given in seconds since 1970.
pub fn clock_text(unix: f64) -> String {
    let ms = (unix.max(0.0) * 1000.0) as u64;
    let s = ms / 1000;
    format!("{:02}:{:02}:{:02}.{:03}", (s / 3600) % 24, (s / 60) % 60, s % 60, ms % 1000)
}

/// How far, in samples, the software trigger may be from where the hardware should
/// have put it. Measured on a VDS1022, the hardware is up to about 12 samples off,
/// which is more than half a screen at the fastest timebases.
fn trigger_window(s: &Settings) -> f64 {
    (s.screen_samples() as f64 * 0.5).max(50.0)
}

/// Find the trigger crossing nearest `expected` (fractional sample index).
pub fn soft_trigger(data: &[f32], level: f64, hyst: f64, slope: Slope, expected: f64) -> Option<f64> {
    let level = level as f32;
    let hyst = hyst as f32;
    let mut armed = false;
    let mut best: Option<f64> = None;
    for i in 1..data.len() {
        let (a, b) = (data[i - 1], data[i]);
        match slope {
            Slope::Rising => {
                if a < level - hyst {
                    armed = true;
                }
                if armed && a < level && b >= level {
                    let x = (i - 1) as f64 + ((level - a) / (b - a)).clamp(0.0, 1.0) as f64;
                    if best.is_none_or(|bx| (x - expected).abs() < (bx - expected).abs()) {
                        best = Some(x);
                    }
                    armed = false;
                }
            }
            Slope::Falling => {
                if a > level + hyst {
                    armed = true;
                }
                if armed && a > level && b <= level {
                    let x = (i - 1) as f64 + ((a - level) / (a - b)).clamp(0.0, 1.0) as f64;
                    if best.is_none_or(|bx| (x - expected).abs() < (bx - expected).abs()) {
                        best = Some(x);
                    }
                    armed = false;
                }
            }
        }
        if let Some(bx) = best
            && (i as f64) > expected
            && (i as f64 - expected) > (bx - expected).abs()
        {
            break;
        }
    }
    best
}

/// Where in the record the trigger belongs: the place nearest `expected` where the
/// signal does what the trigger waits for. In samples.
fn find_trigger(data: &[f32], s: &Settings, dt: f64, expected: f64) -> Option<f64> {
    if s.trigger.kind == TrigKind::Edge && !s.trigger.external {
        return soft_trigger(data, s.trigger.level, s.trigger_hysteresis(), s.trigger.slope, expected);
    }
    let nearer = |a: &f64, b: &f64| (a - expected).abs().total_cmp(&(b - expected).abs());
    trigger_places(data, s, dt).into_iter().min_by(nearer)
}

/// Every place in the record where the signal does what the trigger waits for, in
/// samples and in order.
fn trigger_places(data: &[f32], s: &Settings, dt: f64) -> Vec<f64> {
    let t = &s.trigger;
    // No channel shows what happens on the multi port, and a video trigger is the
    // scope's to find.
    if t.external || t.kind == TrigKind::Video {
        return Vec::new();
    }
    let hyst = s.trigger_hysteresis();
    let crossings = |(level, slope): (f64, Slope)| measure::edges(data, 0.0, 1.0, level, hyst, slope);
    // Where a stretch of time begins and where it ends.
    let (begin, end) = match t.kind {
        TrigKind::Video => return Vec::new(),
        TrigKind::Edge => return crossings((t.level, t.slope)),
        TrigKind::Pulse => ((t.level, t.slope), (t.level, t.slope.other())),
        TrigKind::Slope => {
            let (low, high) = t.slope_levels();
            let (first, second) = if t.slope == Slope::Rising { (low, high) } else { (high, low) };
            ((first, t.slope), (second, t.slope))
        }
    };
    let (begins, mut ends) = (crossings(begin), crossings(end));
    let mut previous = f64::NEG_INFINITY;
    ends.retain(|&x| {
        // The last beginning since the end before.
        let before = begins.partition_point(|&b| b <= x);
        let fits = begins[..before]
            .last()
            .is_some_and(|&b| b >= previous && width_fits((x - b) * dt, dt, t.width_is, t.width));
        previous = x;
        fits
    });
    ends
}

/// Whether a time measured on samples `dt` apart can be what the scope triggered on.
/// The margins are generous: the scope has decided, this only finds the same place.
fn width_fits(measured: f64, dt: f64, is: WidthIs, wanted: f64) -> bool {
    let slack = 2.0 * dt + 0.05 * wanted;
    match is {
        WidthIs::Longer => measured > wanted - slack,
        WidthIs::Shorter => measured < wanted + slack,
        WidthIs::Equal => (measured - wanted).abs() <= slack + 0.05 * wanted,
    }
}

/// A channel's converter readings as values at the probe tip.
fn to_values(s: &Settings, c: usize, counts: &[i16]) -> Vec<f32> {
    counts.iter().map(|&x| s.ch[c].volts_at(x as f64, s.counts_per_div()) as f32).collect()
}

/// The probe or cable response to take out of each channel.
pub type Corrections = [Option<Arc<Correction>>; MAX_CHANNELS];

/// Probe correction, high resolution, and the filter of the channels that ask for
/// it. The samples as captured are kept where any of them changes them.
pub fn filter(
    s: &Settings,
    corrections: &Corrections,
    dt: f64,
    ch: &mut [Option<Vec<f32>>; MAX_CHANNELS],
    unprocessed: &mut [Option<Vec<f32>>; MAX_CHANNELS],
) {
    let width = s.smoothing();
    let one = |c: usize, d: &mut Vec<f32>, kept: &mut Option<Vec<f32>>| {
        let ChannelSettings { low_pass: cutoff, filter, upper, .. } = s.ch[c];
        let raw = kept.insert(d.clone());
        match &corrections[c] {
            Some(correction) => {
                correction.apply(d, dt);
                processing::smooth(d, width);
            }
            None => processing::smooth_from(raw, d, width),
        }
        match filter {
            Filter::LowPass => processing::low_pass(d, dt, cutoff),
            Filter::HighPass => processing::high_pass(d, dt, cutoff),
            Filter::BandPass => processing::band(d, dt, cutoff, upper, Band::Pass),
            Filter::BandStop => processing::band(d, dt, cutoff, upper, Band::Stop),
        }
    };
    let wanted = |c: usize| width > 1 || s.ch[c].low_pass > 0.0 || corrections[c].is_some();
    /// A channel to filter, and where its unprocessed samples are kept.
    type Work<'a> = (usize, &'a mut Vec<f32>, &'a mut Option<Vec<f32>>);
    let mut work: Vec<Work> = ch
        .iter_mut()
        .zip(unprocessed.iter_mut())
        .enumerate()
        .filter_map(|(c, (d, kept))| d.as_mut().filter(|_| wanted(c)).map(|d| (c, d, kept)))
        .collect();
    // Long records: a thread for each channel.
    if work.len() >= 2 && work.iter().all(|(_, d, _)| d.len() >= A_THREAD_EACH) {
        thread::scope(|scope| {
            for (c, d, kept) in work.iter_mut() {
                let one = &one;
                let c = *c;
                scope.spawn(move || one(c, d, kept));
            }
        });
    } else {
        for (c, d, kept) in work {
            one(c, d, kept);
        }
    }
}

/// From this many samples a channel, `filter` is worth a second thread.
const A_THREAD_EACH: usize = 100_000;

fn spawn(shared: Arc<Shared>) -> thread::JoinHandle<()> {
    thread::Builder::new().name("acquisition".into()).spawn(move || run(shared)).expect("spawn acquisition thread")
}

/// The capture thread: the session has the scope, the engine captures from it. Each
/// step the session acts first (it does nothing while there is a scope and no
/// request), then the engine.
struct Runner {
    session: Session,
    engine: Engine,
}

fn run(shared: Arc<Shared>) {
    let mut r = Runner::new(shared.clone());
    shared.log("acquisition started");
    while !shared.quit.load(Ordering::Relaxed) {
        r.step();
    }
    r.engine.finish_recording("the program was closed");
}

impl Runner {
    fn new(shared: Arc<Shared>) -> Self {
        Self::with_clock(shared, clock::system())
    }

    fn with_clock(shared: Arc<Shared>, clock: Arc<dyn Clock>) -> Self {
        Runner { session: Session::new(shared.clone(), clock.clone()), engine: Engine::new(shared, clock) }
    }

    fn step(&mut self) {
        let Runner { session, engine } = self;
        let (mut s, mut generation) = engine.prepare();
        if session.step(&s) {
            engine.opened(session.kind);
            if let Some(scope) = &session.scope {
                engine.shared.on_scope(scope.as_ref());
            }
            // The settings as they are for it.
            (s, generation) = engine.prepare();
        }
        if session.calibrate() {
            engine.interrupted();
            return;
        }
        if engine.record_step(&s, session.scope.as_deref_mut()) {
            if std::mem::take(&mut engine.scope_failed) {
                session.lost();
            }
            return;
        }
        if let Some(scope) = session.scope.as_deref_mut() {
            engine.port_level(scope, &s);
        }
        if !s.running && !session.has_scope() && session.need_firmware.is_none() && !s.source.scope_only() {
            engine.shared.set_status(Status::Demo);
        }
        if engine.idle(&s) {
            return;
        }
        let Some(scope) = session.scope.as_deref_mut() else {
            // Looking for the scope, or the sound input failed.
            engine.clock.sleep(Duration::from_millis(if s.source.scope_only() { 100 } else { 50 }));
            return;
        };
        let live = engine.live_wanted(&s, scope);
        if let Err(e) = engine.capture(scope, &s, generation, live) {
            session.failed(e);
        }
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn a_chosen_mean_of_64_takes_the_noise_down_to_an_eighth() {
        let noise = |i: u64| (i.wrapping_mul(0x9E3779B97F4A7C15) >> 40) as f32 / (1 << 24) as f32 - 0.5;
        let rms = |d: &[f32]| (d.iter().map(|x| x * x).sum::<f32>() / d.len() as f32).sqrt();
        let raw: Vec<f32> = (0..5000).map(noise).collect();
        let s = Settings {
            acquire: crate::settings::Acquire::HighRes,
            hires: 64,
            time_per_div: 5e-3,
            ..Settings::default()
        };
        let mut ch = [Some(raw.clone()), None, None, None];
        filter(&s, &Default::default(), 1e-5, &mut ch, &mut Default::default());
        let ratio = rms(ch[0].as_ref().unwrap()) / rms(&raw);
        assert!(ratio < 0.2, "{ratio}");
    }
    use super::*;

    use crate::demo::Demo;
    use crate::settings::MathOp;

    fn pulses() -> Vec<f32> {
        // Rising crossings of 0.5 at 9.5, 29.5, 49.5.
        (0..60).map(|i| if i % 20 >= 10 { 1.0 } else { 0.0 }).collect()
    }

    /// Long records are filtered on a thread a channel: the samples are those of one
    /// channel at a time.
    #[test]
    fn a_thread_a_channel_filters_the_same() {
        let mut s = Settings::default();
        s.ch[0].low_pass = 1000.0;
        s.ch[1].low_pass = 2000.0;
        s.ch[1].filter = Filter::HighPass;
        let wave = |c: usize| (0..A_THREAD_EACH).map(|i| ((i * (c + 3)) % 997) as f32).collect::<Vec<_>>();
        let run = |channels: [bool; MAX_CHANNELS]| {
            let mut ch = std::array::from_fn(|c| channels[c].then(|| wave(c)));
            let mut kept = Default::default();
            filter(&s, &Default::default(), 1e-6, &mut ch, &mut kept);
            (ch, kept)
        };
        let (both, kept) = run([true, true, false, false]);
        for c in 0..2 {
            let (alone, alone_kept) = run([c == 0, c == 1, false, false]);
            assert!(both[c] == alone[c] && kept[c] == alone_kept[c], "channel {c}");
            assert!(kept[c] == Some(wave(c)) && both[c] != kept[c], "channel {c}");
        }
    }

    #[test]
    fn only_a_catch_ends_a_single_shot_of_a_software_trigger_in_roll_mode() {
        let shared = Shared::new(Settings::default(), None);
        let mut runner = Runner::new(shared.clone());
        let mut s = Settings { time_per_div: 500e-3, source: SourcePref::Demo, ..Settings::default() };
        s.trigger.mode = TrigMode::Single;
        *shared.settings.locked() = s;
        // Nothing reaches this window, so nothing is caught.
        let kind = softtrig::Kind::Window;
        let condition = softtrig::Condition { kind, low: 50.0, high: 60.0, ..Default::default() };
        shared.soft.locked().set(Some(condition));
        runner.engine.roll = Some(engine::Roll::new(&s, Instant::now()));
        let flat = || [Some(vec![0.0; 2000]), None];
        let f = runner.engine.roll_frame(&s, s.sample_rate(), flat(), 2.0, SourceKind::Demo).unwrap();
        assert!(f.rolling);
        runner.engine.publish(f);
        assert!(!shared.single_done.load(Ordering::Relaxed));
        // A signal that enters it is.
        let mut d = vec![0.0; 3000];
        d[500..].fill(55.0);
        shared.soft.locked().set(Some(softtrig::Condition {
            kind,
            low: 50.0,
            high: 60.0,
            enters: true,
            ..Default::default()
        }));
        runner.engine.roll_frame(&s, s.sample_rate(), flat(), 2.0, SourceKind::Demo);
        let mut caught = None;
        // The catch waits for the screen right of it to fill.
        d.resize(5000, 55.0);
        if let Some(f) = runner.engine.roll_frame(&s, s.sample_rate(), [Some(d), None], 20.0, SourceKind::Demo) {
            caught = Some(f.rolling);
            runner.engine.publish(f);
        }
        assert_eq!(caught, Some(false));
        assert!(shared.single_done.load(Ordering::Relaxed));
    }

    #[test]
    fn a_timeout_longer_than_the_screen_before_the_trigger_is_still_caught() {
        let shared = Shared::new(Settings::default(), None);
        let mut runner = Runner::new(shared.clone());
        // 5 s on screen, 0.75 s of it before the trigger point; a timeout of 1 s.
        let mut s = Settings { time_per_div: 500e-3, source: SourcePref::Demo, ..Settings::default() };
        s.trigger.mode = TrigMode::Single;
        let kind = softtrig::Kind::Timeout;
        shared.soft.locked().set(Some(softtrig::Condition { kind, time: 1.0, ..Default::default() }));
        runner.engine.roll = Some(engine::Roll::new(&s, Instant::now()));
        // Edges every 100 samples until 10 s after the start, then nothing.
        let samples = |now: f64| {
            let first = (now * 1000.0) as usize - 5000;
            let d: Vec<f32> =
                (first..first + 5000).map(|n| if n < 10_000 && n / 100 % 2 == 1 { 3.3 } else { 0.0 }).collect();
            [Some(d), None]
        };
        let mut caught = None;
        for step in 0..100 {
            let now = 8.0 + step as f64 * 0.1;
            if let Some(f) = runner.engine.roll_frame(&s, s.sample_rate(), samples(now), now, SourceKind::Demo)
                && !f.rolling
            {
                caught = Some((now, f.t0));
                break;
            }
        }
        // The last edge is at 10 s: the time is up at 11 s, and the screen right of
        // that is full 4.25 s later.
        let (now, t0) = caught.expect("no capture");
        assert!((now - 15.25).abs() < 0.15, "{now}");
        // The trigger point is where the time was up.
        assert!((now - 4.999 - t0 - 11.0).abs() < 0.01, "{t0}");
    }

    #[test]
    fn dates_come_from_seconds_since_1970() {
        use super::date_text;
        for (days, text) in [
            (0, "1970-01-01"),
            (59, "1970-03-01"),
            (11_016, "2000-02-29"),
            (11_017, "2000-03-01"),
            (20_787, "2026-11-30"),
        ] {
            assert_eq!(date_text(days as f64 * 86_400.0 + 43_200.0), text);
        }
    }

    #[test]
    fn a_trace_is_read_between_its_samples() {
        let mut f = crate::testutil::frame(Settings::default(), []);
        (f.t0, f.dt) = (-1.0, 0.5);
        let d = [0.0, 2.0, f32::NAN, 6.0];
        assert_eq!(f.value_at(&d, -1.0), Some(0.0));
        assert_eq!(f.value_at(&d, -0.75), Some(1.0));
        assert_eq!(f.value_at(&d, 0.5), Some(6.0));
        assert_eq!(f.value_at(&d, -0.25), None);
        assert_eq!((f.value_at(&d, -1.1), f.value_at(&d, 0.6), f.value_at(&[], 0.0)), (None, None, None));
    }

    #[test]
    fn soft_trigger_picks_the_crossing_nearest_the_expected_place() {
        let d = pulses();
        assert_eq!(soft_trigger(&d, 0.5, 0.1, Slope::Rising, 31.0), Some(29.5));
        assert_eq!(soft_trigger(&d, 0.5, 0.1, Slope::Rising, 0.0), Some(9.5));
        assert_eq!(soft_trigger(&d, 0.5, 0.1, Slope::Falling, 31.0), Some(39.5));
    }

    #[test]
    fn fast_timebases_allow_for_the_hardware_offset() {
        let s = Settings { time_per_div: 5e-9, ..Settings::default() };
        assert_eq!(s.screen_samples(), 5);
        assert!(trigger_window(&s) >= 20.0);
        assert_eq!(trigger_window(&Settings::default()), 2500.0);
    }

    /// Positive pulses of 10, 30 and 60 samples, ending at 30, 90 and 180.
    fn uneven() -> Vec<f32> {
        (0..220).map(|i| if [20..30, 60..90, 120..180].iter().any(|r| r.contains(&i)) { 1.0 } else { 0.0 }).collect()
    }

    #[test]
    fn pulse_triggers_end_on_the_pulse_of_the_width_asked_for() {
        let d = uneven();
        let mut s = Settings::default();
        (s.trigger.kind, s.trigger.level) = (TrigKind::Pulse, 0.5);
        let find = |s: &Settings, is, samples: f64| {
            let mut s = *s;
            (s.trigger.width_is, s.trigger.width) = (is, samples * 1e-6);
            find_trigger(&d, &s, 1e-6, 100.0)
        };
        assert_eq!(find(&s, WidthIs::Longer, 45.0), Some(179.5));
        assert_eq!(find(&s, WidthIs::Longer, 20.0), Some(89.5));
        assert_eq!(find(&s, WidthIs::Shorter, 20.0), Some(29.5));
        assert_eq!(find(&s, WidthIs::Equal, 30.0), Some(89.5));
        assert_eq!(find(&s, WidthIs::Equal, 45.0), None);
        // Negative pulses: the low stretches of 30 samples, ending on a rising edge.
        s.trigger.slope = Slope::Falling;
        assert_eq!(find(&s, WidthIs::Equal, 30.0), Some(119.5));
        assert_eq!(find(&s, WidthIs::Longer, 100.0), None);
    }

    #[test]
    fn slope_triggers_time_the_edge_between_two_levels() {
        // Up in 40 samples, down at once, up in 10 samples.
        let mut d = vec![0.0f32; 20];
        d.extend((0..=40).map(|i| i as f32 / 40.0 * 3.0));
        d.extend([0.0; 40]);
        d.extend((0..=10).map(|i| i as f32 / 10.0 * 3.0));
        d.extend([3.0; 20]);
        let mut s = Settings::default();
        (s.trigger.kind, s.trigger.level, s.trigger.level2) = (TrigKind::Slope, 2.25, 0.75);
        let mut find = |is, samples: f64, slope| {
            (s.trigger.width_is, s.trigger.width, s.trigger.slope) = (is, samples * 1e-6, slope);
            find_trigger(&d, &s, 1e-6, 60.0)
        };
        // Between the levels: 20 samples and 5.
        let near = |x: Option<f64>, want: f64| (x.unwrap() - want).abs() < 0.01;
        assert!(near(find(WidthIs::Longer, 12.0, Slope::Rising), 50.0));
        assert!(near(find(WidthIs::Shorter, 12.0, Slope::Rising), 108.5));
        assert!(near(find(WidthIs::Equal, 20.0, Slope::Rising), 50.0));
        // The falls take less than a sample.
        assert!(near(find(WidthIs::Shorter, 3.0, Slope::Falling), 60.75));
        assert_eq!(find(WidthIs::Longer, 10.0, Slope::Falling), None);
    }

    #[test]
    fn soft_trigger_needs_the_level_to_be_crossed() {
        let d = pulses();
        assert_eq!(soft_trigger(&d, 2.0, 0.1, Slope::Rising, 30.0), None);
        // Starting below the level but never below the hysteresis does not arm it.
        assert_eq!(soft_trigger(&[0.45, 0.6, 0.45, 0.6], 0.5, 0.1, Slope::Rising, 1.0), None);
    }

    #[test]
    fn forcing_delivers_a_capture_without_a_trigger_and_ends_a_single_shot() {
        let mut s = Settings { average: 4, source: SourcePref::Demo, ..Settings::default() };
        s.trigger.mode = TrigMode::Single;
        s.trigger.level = 100.0;
        let shared = Shared::new(s, None);
        let mut r = Runner::new(shared.clone());
        r.step();
        assert!(shared.latest.locked().is_none() && shared.waiting.load(Ordering::Relaxed));
        shared.force.store(true, Ordering::Relaxed);
        r.step();
        let f = shared.latest.locked().clone().unwrap();
        assert!(!f.triggered);
        assert!(shared.single_done.swap(false, Ordering::Relaxed));
        // One request gives one capture.
        r.step();
        assert_eq!(shared.latest.locked().as_ref().unwrap().seq, f.seq);
    }

    #[test]
    fn single_waits_for_a_capture_made_after_it_was_chosen() {
        for before in [TrigMode::Auto, TrigMode::Normal] {
            let mut s = Settings { source: SourcePref::Demo, ..Settings::default() };
            s.trigger.level = 1.65;
            s.trigger.mode = before;
            let shared = Shared::new(s, None);
            let mut r = Runner::new(shared.clone());
            let n = s.screen_samples();
            let [a, b] = Demo::new().shown(&s, n * 2 + 64, Scene::Standard, 0.0);
            let old = r
                .engine
                .make_frame(&s, s.sample_rate(), [Some(a), Some(b)], n as f64 * 0.5, SourceKind::Demo, None)
                .unwrap();
            // Single is pressed while that capture is on its way.
            shared.settings.locked().trigger.mode = TrigMode::Single;
            r.engine.publish(old);
            assert!(!shared.single_done.load(Ordering::Relaxed), "{before:?}");
            r.step();
            assert!(shared.single_done.swap(false, Ordering::Relaxed), "{before:?}");
            assert_eq!(shared.latest.locked().as_ref().unwrap().settings.trigger.mode, TrigMode::Single);
        }
    }

    fn slow(mode: TrigMode) -> Settings {
        let mut s = Settings { time_per_div: 0.5, source: SourcePref::Demo, ..Settings::default() };
        s.trigger.mode = mode;
        s
    }

    #[test]
    fn roll_mode_starts_below_the_slowest_ordinary_timebase() {
        assert!(!Settings { time_per_div: 0.2, ..Settings::default() }.roll());
        assert!(slow(TrigMode::Auto).roll());
    }

    #[test]
    fn a_rolling_trace_ends_at_the_right_edge_of_the_screen() {
        let s = slow(TrigMode::Auto);
        let mut r = Runner::new(Shared::new(s, None));
        r.engine.roll = Some(engine::Roll::new(&s, Instant::now()));
        assert!(r.engine.roll_frame(&s, s.sample_rate(), [Some(vec![0.0]), None], 0.0, SourceKind::Demo).is_none());
        let f = r
            .engine
            .roll_frame(&s, s.sample_rate(), [Some(vec![0.0; 100]), Some(vec![0.0; 100])], 0.1, SourceKind::Demo)
            .unwrap();
        assert!(f.rolling && !f.triggered);
        assert!((f.t0 + 99.0 * f.dt - s.t_right()).abs() < 1e-9);
    }

    #[test]
    fn only_changes_to_the_samples_start_a_rolling_trace_again() {
        let s = slow(TrigMode::Auto);
        let mut other = s;
        (other.hpos, other.trigger.level, other.trigger.mode) = (0.7, 2.0, TrigMode::Normal);
        (other.ch[0].probe, other.ch[0].low_pass) = (10.0, 100.0);
        assert_eq!(engine::RollKey::of(&s), engine::RollKey::of(&other));
        for change in [
            |s: &mut Settings| s.step_time(1),
            |s: &mut Settings| s.step_volts(0, 1),
            |s: &mut Settings| s.ch[1].offset_div += 0.5,
            |s: &mut Settings| s.ch[1].coupling = Coupling::AC,
            |s: &mut Settings| s.ch[1].on = false,
        ] {
            let mut other = s;
            change(&mut other);
            assert_ne!(engine::RollKey::of(&s), engine::RollKey::of(&other));
        }
    }

    /// A rolling trace at 1000 samples per second with the signal low except for
    /// 100 ms from each of the times in `edges`, seen `now` seconds after its start.
    fn look(r: &mut Runner, s: &Settings, edges: &[f64], now: f64) -> Option<Frame> {
        let taken = (now * 1000.0).round() as usize;
        let len = taken.min(ROLL_SAMPLES);
        let d = (taken - len..taken)
            .map(|i| if edges.iter().any(|&e| (0.0..0.1).contains(&(i as f64 / 1000.0 - e))) { 3.0 } else { 0.0 })
            .collect();
        r.engine.roll_frame(s, s.sample_rate(), [Some(d), None], now, SourceKind::Demo)
    }

    /// 5 s across the screen, the trigger point 1 s from its left edge.
    fn rolling(mode: TrigMode) -> (Runner, Settings) {
        let mut s = slow(mode);
        (s.hpos, s.trigger.level) = (0.2, 1.5);
        let mut r = Runner::new(Shared::new(s, None));
        r.engine.roll = Some(engine::Roll::new(&s, Instant::now()));
        (r, s)
    }

    /// Where the trigger edge of a capture was, in seconds after the trace began.
    fn edge_of(f: &Frame, now: f64) -> f64 {
        let len = f.ch[0].as_ref().unwrap().len();
        now - (f.t0 + (len - 1) as f64 * f.dt) - 0.001
    }

    #[test]
    fn normal_mode_in_roll_mode_captures_once_the_screen_has_filled() {
        let (mut r, s) = rolling(TrigMode::Normal);
        // The first edge comes before the left of the screen could be full.
        let edges = [0.5, 2.0, 3.0, 9.0];
        let f = look(&mut r, &s, &edges, 1.5).unwrap();
        assert!(f.rolling && !f.triggered);
        // The edge at 2 s is complete 4 s later.
        assert!(look(&mut r, &s, &edges, 5.9).unwrap().rolling);
        let f = look(&mut r, &s, &edges, 6.02).unwrap();
        assert!(f.triggered && !f.rolling);
        assert!((edge_of(&f, 6.02) - 2.0).abs() < 0.002, "{}", edge_of(&f, 6.02));
        // It stays, and neither it nor the edge inside it triggers again.
        for now in [6.05, 7.5, 12.9] {
            assert!(look(&mut r, &s, &edges, now).is_none(), "{now}");
        }
        assert!(r.engine.shared.waiting.load(Ordering::Relaxed));
        let f = look(&mut r, &s, &edges, 13.05).unwrap();
        assert!(f.triggered && (edge_of(&f, 13.05) - 9.0).abs() < 0.002);
    }

    #[test]
    fn a_new_trigger_setting_in_roll_mode_looks_only_at_what_comes_after() {
        let (mut r, mut s) = rolling(TrigMode::Auto);
        assert!(look(&mut r, &s, &[2.0], 7.0).unwrap().rolling);
        // Single, chosen after the edge: it must not stop on it.
        s.trigger.mode = TrigMode::Single;
        for now in [7.05, 7.2] {
            assert!(look(&mut r, &s, &[2.0], now).unwrap().rolling, "{now}");
        }
        let f = look(&mut r, &s, &[2.0, 8.0], 12.05).unwrap();
        assert!(f.triggered && (edge_of(&f, 12.05) - 8.0).abs() < 0.002);
    }

    #[test]
    fn pulse_triggers_work_on_a_rolling_trace() {
        let (mut r, mut s) = rolling(TrigMode::Normal);
        (s.trigger.kind, s.trigger.width_is, s.trigger.width) = (TrigKind::Pulse, WidthIs::Longer, 0.2);
        look(&mut r, &s, &[2.0], 1.5);
        // 100 ms is too short; two joined pulses of 100 ms make 200 and more.
        assert!(look(&mut r, &s, &[2.0], 7.0).unwrap().rolling);
        let f = look(&mut r, &s, &[2.0, 8.0, 8.099, 8.198], 13.0).unwrap();
        assert!(f.triggered && (edge_of(&f, 13.0) - 8.298).abs() < 0.003, "{}", edge_of(&f, 13.0));
    }

    #[test]
    fn single_stops_on_a_roll_mode_capture_even_with_averaging_chosen() {
        let (mut r, mut s) = rolling(TrigMode::Single);
        s.average = 16;
        *r.engine.shared.settings.locked() = s;
        look(&mut r, &s, &[2.0], 1.5);
        let f = look(&mut r, &s, &[2.0], 6.02).unwrap();
        assert!(f.triggered);
        r.engine.publish(f);
        assert!(r.engine.shared.single_done.load(Ordering::Relaxed));
    }

    #[test]
    fn forcing_in_roll_mode_keeps_the_screen_and_ends_a_single_shot() {
        let (mut r, s) = rolling(TrigMode::Single);
        *r.engine.shared.settings.locked() = s;
        assert!(look(&mut r, &s, &[], 1.0).unwrap().rolling);
        r.engine.forcing = true;
        let f = look(&mut r, &s, &[], 1.1).unwrap();
        assert!(!f.triggered && !f.rolling);
        r.engine.publish(f);
        assert!(r.engine.shared.single_done.load(Ordering::Relaxed) && !r.engine.forcing);
    }

    #[test]
    fn the_demo_signal_rolls_in() {
        let s = slow(TrigMode::Auto);
        let shared = Shared::new(s, None);
        let mut r = Runner::new(shared.clone());
        r.step();
        r.step();
        r.step();
        let f = shared.latest.locked().clone().unwrap();
        let first = f.ch[0].as_ref().unwrap().len();
        r.step();
        let g = shared.latest.locked().clone().unwrap();
        assert!(g.rolling && g.ch[0].as_ref().unwrap().len() > first && g.seq > f.seq);
        // Stopping ends the trace.
        shared.settings.locked().running = false;
        r.step();
        assert!(r.engine.roll.is_none());
    }

    #[test]
    fn force_is_not_remembered_while_stopped() {
        let mut s = Settings { running: false, source: SourcePref::Demo, ..Settings::default() };
        s.trigger.mode = TrigMode::Normal;
        let shared = Shared::new(s, None);
        let mut r = Runner::new(shared.clone());
        shared.force.store(true, Ordering::Relaxed);
        r.step();
        assert!(!r.engine.forcing);
    }

    /// Average demo captures and return the CH1 rise time of the last frame.
    fn demo_rise(average: u16) -> (f64, f64) {
        let mut s = Settings { average, ..Settings::default() };
        s.trigger.level = 1.65;
        let mut r = Runner::new(Shared::new(s, None));
        let n = s.screen_samples();
        let (mut last, mut demo) = (None, Demo::new());
        for _ in 0..64 {
            let [a, b] = demo.shown(&s, n * 2 + 64, Scene::Standard, 0.0);
            last = r
                .engine
                .make_frame(&s, s.sample_rate(), [Some(a), Some(b)], n as f64 * 0.5, SourceKind::Demo, None)
                .or(last);
        }
        let f = last.unwrap();
        let end = f.t0 + n as f64 * 2.0 * f.dt;
        let rise = crate::analysis::analyze(&f, f.t0, end, &Default::default(), MathOp::Off).meas[0]
            .and_then(|m| m.rise)
            .unwrap();
        (rise, f.dt)
    }

    #[test]
    fn averaging_does_not_widen_a_fast_edge() {
        let (plain, dt) = demo_rise(1);
        let (averaged, _) = demo_rise(16);
        println!("dt {dt:e}, rise {plain:e}, averaged {averaged:e}");
        assert!(averaged < plain + 0.15 * dt, "{averaged} against {plain}");
    }

    /// A resolved edge sampled at random phases stays put, with its trigger at t = 0.
    #[test]
    fn averaging_keeps_the_trigger_on_a_slow_edge() {
        let mut s = Settings { average: 16, ..Settings::default() };
        s.trigger.level = 0.5;
        let mut r = Runner::new(Shared::new(s, None));
        for k in 0..40 {
            // A 20 sample ramp that crosses 0.5 at sample 500 + a fraction.
            let at = 500.0 + (k as f64 * 0.37).fract();
            let d = (0..1000).map(|i| ((i as f64 - at) / 20.0 + 0.5).clamp(0.0, 1.0) as f32).collect();
            let f = r.engine.make_frame(&s, s.sample_rate(), [Some(d), None], 500.0, SourceKind::Demo, None).unwrap();
            let d = f.ch[0].as_ref().unwrap();
            let x = -f.t0 / f.dt;
            let (i, frac) = (x as usize, x.fract() as f32);
            let at_trigger = d[i] + (d[i + 1] - d[i]) * frac;
            assert!((at_trigger - 0.5).abs() < 1e-3, "{at_trigger}");
            // The slope survives: still 1/20 per sample.
            assert!((d[505] - d[495] - 0.5).abs() < 0.01, "{}", d[505] - d[495]);
        }
    }

    /// A square wave that rises at sample `first` and every 200 samples from there.
    fn square_from(first: usize) -> Vec<f32> {
        (0..1000).map(|i| if (i + 200 - first % 200) % 200 < 100 { 3.0 } else { 0.0 }).collect()
    }

    #[test]
    fn alternating_channels_each_get_their_own_trigger_point() {
        let shared = Shared::new(Settings::default(), None);
        let mut r = Runner::new(shared);
        let mut s = Settings::default();
        s.trigger.alternate = true;
        (s.trigger.level, s.trigger.second.level) = (1.5, 1.5);
        s.trigger.second.slope = Slope::Falling;
        let ch = [Some(square_from(510)), Some(square_from(30))];
        let f = r.engine.make_frame(&s, s.sample_rate(), ch, 500.0, SourceKind::Scope, Some(3)).unwrap();
        // CH1 rises at 509.5, CH2 falls 100 samples after each of its rises.
        assert!(f.triggered && (f.t0 / f.dt + 509.5).abs() < 1e-6, "{}", f.t0 / f.dt);
        let at = |c: usize, i: usize| f.ch[c].as_ref().unwrap()[i];
        assert_eq!((at(0, 509), at(0, 510)), (0.0, 3.0));
        assert_eq!((at(1, 509), at(1, 510)), (3.0, 0.0));
        // The samples as captured are kept.
        assert!(f.unprocessed[1].is_some() && f.unprocessed[0].is_none());

        // A single shot waits until both channels show their trigger.
        s.trigger.mode = TrigMode::Single;
        let one = [Some(square_from(510)), Some(vec![0.0; 1000])];
        assert!(r.engine.make_frame(&s, s.sample_rate(), one.clone(), 500.0, SourceKind::Scope, Some(1)).is_none());
        s.trigger.mode = TrigMode::Normal;
        assert!(r.engine.make_frame(&s, s.sample_rate(), one, 500.0, SourceKind::Scope, Some(1)).unwrap().triggered);
    }

    #[test]
    fn the_external_trigger_is_taken_on_the_scopes_word() {
        let shared = Shared::new(Settings::default(), None);
        let mut r = Runner::new(shared);
        let mut s = Settings::default();
        (s.trigger.external, s.trigger.level) = (true, 1.5);
        let ch = || [Some(square_from(510)), None];
        let f = r.engine.make_frame(&s, s.sample_rate(), ch(), 503.0, SourceKind::Scope, Some(1)).unwrap();
        // No channel moves the trigger point.
        assert!(f.triggered && (f.t0 / f.dt + 503.0).abs() < 1e-6);
        assert!(!r.engine.make_frame(&s, s.sample_rate(), ch(), 503.0, SourceKind::Scope, Some(0)).unwrap().triggered);
        s.trigger.mode = TrigMode::Normal;
        assert!(r.engine.make_frame(&s, s.sample_rate(), ch(), 503.0, SourceKind::Demo, None).is_none());
        assert!(trigger_places(&square_from(10), &s, 1e-6).is_empty());
    }
}
