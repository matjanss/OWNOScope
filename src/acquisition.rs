//! Background acquisition: talks to the scope (or the demo signal), applies the
//! software trigger, and hands finished frames to the UI.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use crate::calibration;
use crate::calibration::Applied as _;
use crate::charge::Charge;
use crate::correction::Correction;
use crate::demo::{Demo, Scene};
use crate::firmware;
use crate::logger::Logger;
use crate::mask::MaskTest;
use crate::measure;
use crate::processing::{self, Averager, Band};
use crate::recent::Recent;
use crate::settings::{
    ChannelSettings, Coupling, Filter, HDIVS, MultiOut, Settings, Slope, SourcePref, TrigKind, TrigMode,
    TriggerSettings, VDIV, WidthIs, fmt_knob,
};
use crate::softtrig::{self, SoftTrigger};
use crate::stream;
use crate::timeline::{Flags, Timeline};
use crate::vds1022::{self, ADC_LEAD, ADC_SIZE, ROLL_LAG, ROLL_SAMPLES, SAMPLES, Vds1022};
use ownoscope_instruments::clock::{self, Clock};
use ownoscope_instruments::usb;

mod live;
#[cfg(test)]
mod sessions;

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
    pub ch: [Option<Vec<f32>>; 2],
    /// Frequency from the scope's hardware counter, when it has one.
    pub hw_freq: [Option<f64>; 2],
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
    pub unprocessed: [Option<Vec<f32>>; 2],
    /// Channels known to be overloaded, whatever the samples show: a saved capture
    /// remembers it.
    pub overload: [bool; 2],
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
        for c in 0..2 {
            let (old, new) = (self.settings.ch[c], now.ch[c]);
            let factor = new.scale() / old.scale();
            let to = &mut f.settings.ch[c];
            (to.probe, to.current, to.volts_per_amp) = (new.probe, new.current, new.volts_per_amp);
            to.name = new.name;
            for d in [&mut f.ch[c], &mut f.unprocessed[c]].into_iter().flatten() {
                d.iter_mut().for_each(|v| *v = (*v as f64 * factor) as f32);
            }
            if f.settings.trigger.source != c {
                f.settings.trigger.second.level *= factor;
                f.settings.trigger.second.level2 *= factor;
            }
            if f.settings.trigger.source == c {
                f.settings.trigger.level *= factor;
                f.settings.trigger.level2 *= factor;
            }
        }
        Some(f)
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
    /// The scope is waiting for the FPGA image of this board generation.
    NeedFirmware(u32),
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

pub struct Shared {
    pub settings: Mutex<Settings>,
    /// The probe or cable response taken out of each channel.
    pub corrections: Mutex<Corrections>,
    pub generation: AtomicU64,
    pub latest: Mutex<Option<Arc<Frame>>>,
    /// The newest captures as they came, for what collects over all of them.
    pub recent: Mutex<Recent>,
    /// Everything seen, on one line of time.
    pub timeline: Mutex<Timeline>,
    /// Feed the timeline, and read without gaps where that can be done.
    pub scrollback: AtomicBool,
    /// The slow log, kept after it ends until the next one starts.
    pub logger: Mutex<Option<Logger>>,
    /// Captures go into the log.
    pub log_running: AtomicBool,
    pub charge: Mutex<Charge>,
    /// The signal goes into the charge count.
    pub charge_on: AtomicBool,
    pub mask: Mutex<MaskTest>,
    pub soft: Mutex<SoftTrigger>,
    pub status: Mutex<Status>,
    pub waiting: AtomicBool,
    pub single_done: AtomicBool,
    /// Remote control has changed the settings: the window has to take them over.
    pub remote_changed: AtomicBool,
    /// The preference of the same name in auto set, for remote control.
    pub ignore_crosstalk: AtomicBool,
    /// Request to capture without waiting for the trigger (Normal and Single).
    pub force: AtomicBool,
    /// The level asked of the multi port, when it puts out the mask test's result or
    /// a level set by hand.
    pub multi_high: AtomicBool,
    /// What the demo signal is to show.
    pub demo_scene: Mutex<Scene>,
    pub log: Mutex<VecDeque<String>>,
    pub firmware: Mutex<Option<PathBuf>>,
    pub reconnect: AtomicBool,
    pub calibration: Mutex<CalState>,
    pub record: Mutex<RecordState>,
    /// The connected scope uses the user's own calibration.
    pub own_calibration: AtomicBool,
    pub quit: AtomicBool,
    pub frames: AtomicU64,
}

impl Shared {
    pub fn new(settings: Settings, firmware: Option<PathBuf>) -> Arc<Self> {
        Arc::new(Shared {
            settings: Mutex::new(settings),
            corrections: Default::default(),
            generation: AtomicU64::new(1),
            latest: Mutex::new(None),
            recent: Default::default(),
            timeline: Default::default(),
            scrollback: AtomicBool::new(false),
            logger: Mutex::new(None),
            log_running: AtomicBool::new(false),
            charge: Default::default(),
            charge_on: AtomicBool::new(false),
            mask: Default::default(),
            soft: Default::default(),
            status: Mutex::new(Status::Starting),
            waiting: AtomicBool::new(false),
            single_done: AtomicBool::new(false),
            remote_changed: AtomicBool::new(false),
            ignore_crosstalk: AtomicBool::new(true),
            force: AtomicBool::new(false),
            multi_high: AtomicBool::new(false),
            demo_scene: Mutex::default(),
            log: Mutex::new(VecDeque::new()),
            firmware: Mutex::new(firmware),
            reconnect: AtomicBool::new(false),
            record: Default::default(),
            calibration: Mutex::new(CalState::Idle),
            own_calibration: AtomicBool::new(false),
            quit: AtomicBool::new(false),
            frames: AtomicU64::new(0),
        })
    }

    pub fn log(&self, line: impl Into<String>) {
        let mut l = self.log.lock().unwrap();
        let t = chrono_like_now();
        l.push_back(format!("[{t}] {}", line.into()));
        while l.len() > 2000 {
            l.pop_front();
        }
    }

    fn set_status(&self, s: Status) {
        *self.status.lock().unwrap() = s;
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
fn to_values(s: &Settings, c: usize, counts: &[i8]) -> Vec<f32> {
    counts.iter().map(|&x| s.ch[c].volts(x as f64) as f32).collect()
}

/// The probe or cable response to take out of each channel.
pub type Corrections = [Option<Arc<Correction>>; 2];

/// Probe correction, high resolution, and the filter of the channels that ask for
/// it. The samples as captured are kept where any of them changes them.
pub fn filter(
    s: &Settings,
    corrections: &Corrections,
    dt: f64,
    ch: &mut [Option<Vec<f32>>; 2],
    unprocessed: &mut [Option<Vec<f32>>; 2],
) {
    let width = s.smoothing();
    for c in 0..2 {
        let ChannelSettings { low_pass: cutoff, filter, upper, .. } = s.ch[c];
        if let Some(d) = &mut ch[c]
            && (width > 1 || cutoff > 0.0 || corrections[c].is_some())
        {
            unprocessed[c] = Some(d.clone());
            if let Some(correction) = &corrections[c] {
                correction.apply(d, dt);
            }
            processing::smooth(d, width);
            match filter {
                Filter::LowPass => processing::low_pass(d, dt, cutoff),
                Filter::HighPass => processing::high_pass(d, dt, cutoff),
                Filter::BandPass => processing::band(d, dt, cutoff, upper, Band::Pass),
                Filter::BandStop => processing::band(d, dt, cutoff, upper, Band::Stop),
            }
        }
    }
}

/// Have the main window drawn once. `request_repaint` would draw it twice, and could
/// be taken for a request of the view being drawn just then.
pub fn redraw(ctx: &egui::Context) {
    ctx.request_repaint_after_for(Duration::from_millis(1), egui::ViewportId::ROOT);
}

pub fn spawn(shared: Arc<Shared>, ctx: egui::Context) -> thread::JoinHandle<()> {
    thread::Builder::new().name("acquisition".into()).spawn(move || run(shared, ctx)).expect("spawn acquisition thread")
}

fn run_calibration(shared: &Shared, ctx: &egui::Context, d: &mut Vds1022) -> Result<String, String> {
    let file = calibration::path(&d.dev.serial).ok_or("no folder to keep the calibration in")?;
    shared.log("calibrating");
    let factory = d.factory_zeros();
    let found = calibration::calibrate(&factory, d, |done| keep_calibrating(shared, ctx, done))?;
    let table = |name: &str, new: &[[u16; 10]; 2], old: &[[u16; 10]; 2]| {
        for c in 0..2 {
            shared.log(format!("{name} CH{}: {:?}, factory {:?}", c + 1, new[c], old[c]));
        }
    };
    table("zero", &found.zeros.comp, &factory.comp);
    table("offset", &found.zeros.ampl, &factory.ampl);
    calibration::save(&file, &found.zeros)?;
    d.set_zeros(&found.zeros);
    shared.own_calibration.store(true, Ordering::Relaxed);
    Ok(format!(
        "Calibrated. The zero line was up to {:.1} counts off with the factory values, and is now within {:.1} \
         (25 counts are one division).",
        found.before, found.after
    ))
}

/// Show how far a calibration is. False once it is to stop.
fn keep_calibrating(shared: &Shared, ctx: &egui::Context, done: f32) -> bool {
    let mut state = shared.calibration.lock().unwrap();
    let going = matches!(*state, CalState::Running(_)) && !shared.quit.load(Ordering::Relaxed);
    if going {
        *state = CalState::Running(done);
        redraw(ctx);
    }
    going
}

fn run_gain_calibration(
    shared: &Shared,
    ctx: &egui::Context,
    d: &mut Vds1022,
    c: usize,
    volts: f64,
) -> Result<String, String> {
    let file = calibration::gain_path(&d.dev.serial).ok_or("no folder to keep the calibration in")?;
    // Ranges set from other voltages before stay.
    let mut gains = calibration::load_gains(&file)?.unwrap_or_default();
    shared.log(format!("setting the amplification of CH{} from {volts} V", c + 1));
    let found = calibration::calibrate_gain(c, volts, d, |done| keep_calibrating(shared, ctx, done))?;
    let mut ranges = Vec::new();
    for f in &found {
        gains[c][f.vb] = Some(f.gain);
        let range = fmt_knob(VDIV[f.vb], "V");
        shared.log(format!("gain CH{} {range}/div: {}, factory {}", c + 1, f.gain, d.factory_gain(c, f.vb)));
        ranges.push(format!("{range}/div was {:.1} % off, now {:.1} %", f.before * 100.0, f.after * 100.0));
    }
    calibration::save_gains(&file, &gains)?;
    d.set_gains(&gains);
    shared.own_calibration.store(true, Ordering::Relaxed);
    Ok(format!(
        "CH{} set from {volts} V: {}. Run the self-calibration again for the zero line of these ranges.",
        c + 1,
        ranges.join("; ")
    ))
}

fn forget_calibration(shared: &Shared, d: &mut Vds1022) -> Result<String, String> {
    let file = calibration::path(&d.dev.serial).ok_or("no folder with a calibration")?;
    calibration::remove(&file)?;
    if let Some(gains) = calibration::gain_path(&d.dev.serial) {
        calibration::remove(&gains)?;
    }
    d.set_zeros(&d.factory_zeros());
    d.set_gains(&Default::default());
    shared.own_calibration.store(false, Ordering::Relaxed);
    Ok("The factory values are in use again.".into())
}

enum Opened {
    Ready(Box<Vds1022>),
    NeedFirmware(u32),
}

/// What decides the samples roll mode collects: the timebase, and for each channel
/// whether it is on, its range, coupling and position. A change begins a new trace;
/// anything else leaves the collected samples as they are.
#[derive(Clone, Copy, PartialEq, Debug)]
struct RollKey {
    tdiv_idx: usize,
    peak: bool,
    ch: [(bool, usize, Coupling, f64); 2],
}

impl RollKey {
    fn of(s: &Settings) -> Self {
        let ch = s.ch.map(|c| (c.on, c.vdiv_idx, c.coupling, c.hardware_offset_div()));
        RollKey { tdiv_idx: s.tdiv_idx, peak: s.peak(), ch }
    }
}

/// A trace being collected in roll mode.
struct Roll {
    key: RollKey,
    started: Instant,
    /// What the triggering below was set up for.
    watching: Option<(TriggerSettings, f64, Option<softtrig::Condition>)>,
    /// Earliest time, in seconds since the start, a trigger may happen at.
    armed: f64,
    /// When a software trigger's condition was complete, while the screen right of
    /// that moment fills.
    pending: Option<f64>,
    /// A capture is being shown in Normal mode: the moving trace stays away.
    holding: bool,
}

impl Roll {
    fn new(s: &Settings, now: Instant) -> Self {
        Roll { key: RollKey::of(s), started: now, watching: None, armed: 0.0, pending: None, holding: false }
    }

    /// Samples taken since the trace began, and for how long that has been, at `now`.
    fn progress(&self, s: &Settings, now: Instant) -> (u64, f64) {
        let seconds = now.saturating_duration_since(self.started).as_secs_f64();
        ((seconds * s.sample_rate()) as u64, seconds)
    }
}

/// Times of samples are the computer's, and jitter by less than this.
const SAME_MOMENT: f64 = 0.1;

/// How long to wait between two looks at a rolling trace.
fn roll_pause(s: &Settings) -> Duration {
    Duration::from_secs_f64((1.0 / s.sample_rate()).clamp(0.04, 0.2))
}

struct Runner {
    shared: Arc<Shared>,
    ctx: egui::Context,
    /// What time and pauses go by: the system's, or a test's.
    clock: Arc<dyn Clock>,
    demo: Demo,
    scope: Option<Vds1022>,
    scope_gen: u64,
    need_firmware: Option<u32>,
    last_search: Option<Instant>,
    opening: Opening,
    seq: u64,
    averager: Averager,
    /// Settings generation the average was collected with.
    averaged: u64,
    /// A forced capture has been asked for and not delivered yet.
    forcing: bool,
    /// Where the next capture lies among samples read without gaps: its first one was
    /// so many before the newest.
    back: usize,
    /// Whole samples `make_frame` moved the capture by, to line it up for the average.
    shifted: isize,
    /// The scope still has to be told about it.
    send_force: bool,
    /// The rolling trace, at timebases that have one.
    roll: Option<Roll>,
    /// When the mask test last made a sound.
    beeped: Option<Instant>,
    /// The recording being written.
    taping: Option<Box<Taping>>,
    /// The sound input, while it is the signal.
    sound: Option<crate::sound::Recorder>,
    /// Samples the sound input had given at the last capture made of them.
    heard: u64,
    /// Reading without gaps, for the scrollback.
    live: Option<Box<live::Live>>,
}

/// A recording of every sample, as the capture thread keeps it.
struct Taping {
    recording: stream::Recording,
    /// A change of this ends the recording.
    key: RollKey,
    /// The settings it began with.
    settings: Settings,
    /// The scope is the source; otherwise the demo signal.
    scope: bool,
    stitcher: stream::Stitcher,
    started: Instant,
    /// Samples of the demo signal made so far.
    made: u64,
    /// Most samples per channel, when a length was asked for.
    limit: Option<u64>,
    /// When the screen was last given a trace.
    shown: Option<Instant>,
}

/// How often in a row opening the scope is tried again before its error is shown.
/// Straight after another program used the scope, the first try can fail while the
/// system takes it back.
const OPEN_AGAIN: u8 = 2;
/// A failure this soon after opening still belongs to opening.
const JUST_OPENED: Duration = Duration::from_secs(3);

#[derive(Default)]
struct Opening {
    tried_again: u8,
    /// When the scope now in use was opened.
    opened: Option<Instant>,
}

impl Opening {
    /// After a failure at `now`: whether to open once more without reporting it.
    fn again(&mut self, now: Instant) -> bool {
        // A scope that has worked for a while starts afresh.
        if self.opened.take().is_some_and(|t| now.saturating_duration_since(t) >= JUST_OPENED) {
            self.tried_again = 0;
            return false;
        }
        let again = self.tried_again < OPEN_AGAIN;
        // Giving up, the next search starts counting anew.
        self.tried_again = if again { self.tried_again + 1 } else { 0 };
        again
    }
}

fn run(shared: Arc<Shared>, ctx: egui::Context) {
    let mut r = Runner::new(shared.clone(), ctx);
    shared.log("acquisition started");
    while !shared.quit.load(Ordering::Relaxed) {
        r.step();
    }
    r.finish_recording("the program was closed");
}

impl Runner {
    fn new(shared: Arc<Shared>, ctx: egui::Context) -> Self {
        Self::with_clock(shared, ctx, clock::system())
    }

    fn with_clock(shared: Arc<Shared>, ctx: egui::Context, clock: Arc<dyn Clock>) -> Self {
        Runner {
            shared,
            ctx,
            clock,
            demo: Demo::new(),
            scope: None,
            scope_gen: 0,
            need_firmware: None,
            last_search: None,
            opening: Opening::default(),
            seq: 0,
            averager: Averager::default(),
            averaged: 0,
            forcing: false,
            back: 0,
            shifted: 0,
            send_force: false,
            roll: None,
            beeped: None,
            taping: None,
            sound: None,
            heard: 0,
            live: None,
        }
    }

    fn step(&mut self) {
        // A row of the log ends in time also when no capture arrives.
        if self.shared.log_running.load(Ordering::Relaxed)
            && let Some(log) = self.shared.logger.lock().unwrap().as_mut()
        {
            log.tick(self.clock.unix());
        }
        // A force request first: whoever sends it has stored the settings before.
        if self.shared.force.swap(false, Ordering::Acquire) {
            self.forcing = true;
            self.send_force = true;
        }
        // Counter first: if the settings change in between, they are applied again next round.
        let generation = self.shared.generation.load(Ordering::Acquire);
        let s = *self.shared.settings.lock().unwrap();
        if self.averaged != generation {
            self.averager.reset();
            self.averaged = generation;
        }

        // Auto mode captures by itself, and a stopped scope captures nothing.
        if !s.running || s.trigger.mode == TrigMode::Auto {
            self.forcing = false;
        }

        if self.shared.reconnect.swap(false, Ordering::Relaxed) {
            self.scope = None;
            self.need_firmware = None;
            self.last_search = None;
        }
        // Nothing is recorded unless it is shown.
        if s.source != SourcePref::Sound || !s.running {
            self.sound = None;
        }
        if matches!(s.source, SourcePref::Demo | SourcePref::Sound) {
            self.scope = None;
            self.need_firmware = None;
        } else if self.scope.is_none() {
            self.try_connect();
        }

        if self.calibrate() {
            return;
        }

        if self.record_step(&s) {
            return;
        }

        if s.multi != MultiOut::Trigger
            && !s.trigger.external
            && let Some(d) = &mut self.scope
        {
            let high = self.shared.multi_high.load(Ordering::Relaxed);
            if let Err(e) = d.set_multi_level(high) {
                // The next capture fails too, and says why.
                self.shared.log(format!("multi port: {e}"));
            }
        }

        // A trace that was stopped or left cannot be taken up again.
        if !s.running || !s.roll() {
            self.roll = None;
        }
        if !s.running {
            self.charge(Charge::pause);
            if self.live.take().is_some() {
                self.scope_gen = 0;
            }
            self.shared.timeline.lock().unwrap().cut();
        }

        // The mask test stopped on a capture: nothing more until the window has seen it.
        if s.running && self.shared.mask.lock().unwrap().halted.is_some() {
            redraw(&self.ctx);
            self.clock.sleep(Duration::from_millis(10));
            return;
        }

        if !s.running {
            self.shared.waiting.store(false, Ordering::Relaxed);
            if self.scope.is_none() && self.need_firmware.is_none() && s.source != SourcePref::Scope {
                self.shared.set_status(Status::Demo);
            }
            self.clock.sleep(Duration::from_millis(30));
            return;
        }

        let live = self.shared.scrollback.load(Ordering::Relaxed) && live::can(&s);
        if !live && self.live.take().is_some() {
            (self.scope_gen, self.roll) = (0, None);
        }

        if self.scope.is_some() {
            let done = match live {
                true => self.live_step(&s, generation),
                false => self.scope_step(&s, generation),
            };
            if let Err(e) = done {
                self.shared.log(format!("error: {e}"));
                self.charge(Charge::pause);
                if self.opening.again(self.clock.now()) {
                    self.shared.log("opening the scope again");
                    self.shared.set_status(Status::Connecting);
                } else {
                    self.shared.set_status(Status::Error(e));
                }
                self.scope = None;
                self.last_search = Some(self.clock.now());
            }
            return;
        }

        if s.source == SourcePref::Scope {
            self.clock.sleep(Duration::from_millis(100));
            return;
        }
        if s.source == SourcePref::Sound {
            return self.sound_step(&s);
        }
        if !matches!(*self.shared.status.lock().unwrap(), Status::Error(_) | Status::NeedFirmware(_)) {
            self.shared.set_status(Status::Demo);
        }
        if live {
            // Only the scope can fail.
            if let Err(e) = self.live_step(&s, generation) {
                self.shared.log(format!("error: {e}"));
            }
        } else {
            self.demo_step(&s);
        }
    }

    /// Carry out a request for self-calibration. True if there was one.
    fn calibrate(&mut self) -> bool {
        let wanted = self.shared.calibration.lock().unwrap().clone();
        if !matches!(wanted, CalState::Start | CalState::Gain(..) | CalState::Reset) {
            return false;
        }
        let result = match &mut self.scope {
            None => Err("no scope is connected".to_string()),
            Some(d) if wanted == CalState::Reset => forget_calibration(&self.shared, d),
            Some(d) => {
                *self.shared.calibration.lock().unwrap() = CalState::Running(0.0);
                match wanted {
                    CalState::Gain(c, volts) => run_gain_calibration(&self.shared, &self.ctx, d, c, volts),
                    _ => run_calibration(&self.shared, &self.ctx, d),
                }
            }
        };
        // The scope has to be set up again, and nothing collected before still holds.
        self.scope_gen = 0;
        self.roll = None;
        self.live = None;
        self.averager.reset();
        let mut state = self.shared.calibration.lock().unwrap();
        // Unless it was cancelled.
        if matches!(*state, CalState::Start | CalState::Gain(..) | CalState::Reset | CalState::Running(_)) {
            *state = match result {
                Ok(text) => CalState::Done(text),
                Err(e) => CalState::Failed(e),
            };
            self.shared.log(format!("calibration: {:?}", *state));
        } else {
            self.shared.log("calibration cancelled");
        }
        drop(state);
        redraw(&self.ctx);
        true
    }

    fn try_connect(&mut self) {
        if self.last_search.is_some_and(|t| self.clock.since(t) < Duration::from_millis(1500)) {
            return;
        }
        self.last_search = Some(self.clock.now());
        let Some(found) = vds1022::find() else {
            self.need_firmware = None;
            self.opening = Opening::default();
            let st = self.shared.status.lock().unwrap().clone();
            // Includes errors: once the scope is gone, its last error no longer applies.
            if !matches!(st, Status::Demo | Status::Searching) {
                self.shared.set_status(Status::Searching);
            }
            return;
        };
        // Don't keep reopening the scope while its firmware is still missing.
        let override_file = self.shared.firmware.lock().unwrap().clone();
        if let Some(g) = self.need_firmware
            && matches!(firmware::load(g, override_file.as_deref()), Ok(None))
        {
            return;
        }
        self.shared.set_status(Status::Connecting);
        self.shared.log("found a VDS1022 on USB");
        match self.open_scope(found, override_file.as_deref()) {
            Ok(Opened::Ready(d)) => {
                let info = format!("VDS1022 · {} · board {}", d.dev.serial, d.dev.version);
                self.shared.log(format!("ready: {info}"));
                self.shared.set_status(Status::Connected(info));
                self.opening.opened = Some(self.clock.now());
                self.scope = Some(*d);
                self.scope_gen = 0;
                self.roll = None;
                self.need_firmware = None;
            }
            Ok(Opened::NeedFirmware(g)) => {
                self.shared.log(format!("the FPGA firmware for board generation {g} has not been downloaded yet"));
                self.shared.set_status(Status::NeedFirmware(g));
                self.need_firmware = Some(g);
            }
            Err(e) => {
                self.shared.log(format!("connect failed: {e}"));
                self.opening.opened = None;
                if !self.opening.again(self.clock.now()) {
                    self.shared.set_status(Status::Error(e));
                }
                self.need_firmware = None;
            }
        }
        redraw(&self.ctx);
    }

    fn open_scope(&self, found: usb::Found, override_file: Option<&Path>) -> Result<Opened, String> {
        let sh = self.shared.clone();
        let mut d = Vds1022::open(found, Box::new(move |l| sh.log(l)))?;
        d.set_clock(self.clock.clone());
        d.read_flash()?;
        let own = calibration::path(&d.dev.serial).map(|file| calibration::load(&file));
        match &own {
            Some(Ok(Some(zeros))) => {
                d.set_zeros(zeros);
                self.shared.log("using the self-calibration kept on this computer");
            }
            Some(Err(e)) => self.shared.log(format!("{e}; using the factory calibration")),
            _ => {}
        }
        let gains = calibration::gain_path(&d.dev.serial).map(|file| calibration::load_gains(&file));
        match &gains {
            Some(Ok(Some(gains))) => {
                d.set_gains(gains);
                self.shared.log("using the amplification set from a known voltage");
            }
            Some(Err(e)) => self.shared.log(format!("{e}; using the factory amplification")),
            _ => {}
        }
        let any = matches!(own, Some(Ok(Some(_)))) || matches!(gains, Some(Ok(Some(_))));
        self.shared.own_calibration.store(any, Ordering::Relaxed);
        if d.fpga_loaded()? {
            self.shared.log("FPGA firmware already loaded");
        } else {
            let Some(bitstream) = firmware::load(d.dev.fpga_gen, override_file)? else {
                return Ok(Opened::NeedFirmware(d.dev.fpga_gen));
            };
            d.upload_fpga(&bitstream)?;
        }
        Ok(Opened::Ready(Box::new(d)))
    }

    /// Run `count` on the charge count, while it is wanted.
    fn charge(&self, count: impl FnOnce(&mut Charge)) {
        if self.shared.charge_on.load(Ordering::Relaxed) {
            count(&mut self.shared.charge.lock().unwrap());
        }
    }

    fn publish(&mut self, frame: Frame) {
        // What is read without gaps is counted sample by sample already.
        if self.live.is_none() && self.taping.is_none() {
            self.charge(|c| c.add_capture(&frame));
        }
        // A capture the software trigger does not want ends here. Roll mode has looked
        // already, and a forced capture is wanted as it is.
        let software = {
            let mut soft = self.shared.soft.lock().unwrap();
            if !self.forcing && !frame.settings.roll() && !frame.rolling && !soft.judge(&frame) {
                drop(soft);
                self.keep(&frame, None);
                self.shared.waiting.store(true, Ordering::Relaxed);
                // The window shows how many have been looked at.
                self.ctx.request_repaint_after_for(Duration::from_millis(200), egui::ViewportId::ROOT);
                return;
            }
            // Roll mode's moving trace is no catch.
            soft.condition.is_some() && !frame.rolling
        };
        // A single shot with averaging stops once the average is complete. Roll mode
        // does not average.
        let triggered = frame.triggered;
        let mode = frame.settings.trigger.mode;
        let average = frame.settings.averaged() as usize;
        let complete = average <= 1 || self.averager.len() >= average;
        let frame = Arc::new(frame);
        self.shared.recent.lock().unwrap().push(frame.clone());
        let failed = self.judge(&frame);
        self.keep(&frame, Some(Flags { matched: software && !self.forcing, failed }));
        // Here, not in the window, which draws nothing while it is minimised.
        if self.shared.log_running.load(Ordering::Relaxed)
            && let Some(log) = self.shared.logger.lock().unwrap().as_mut()
        {
            log.add(&frame);
        }
        *self.shared.latest.lock().unwrap() = Some(frame);
        self.shared.frames.fetch_add(1, Ordering::Relaxed);
        let s = self.shared.settings.lock().unwrap();
        // A forced capture ends a single shot too, however far the average got.
        // The software trigger's captures count as triggered, and are not averaged.
        let done = (triggered && complete) || software || self.forcing;
        self.forcing = false;
        // Single may have been chosen while this capture was on its way: only one made
        // in that mode ends it.
        let single = [s.trigger.mode, mode] == [TrigMode::Single; 2];
        if done && single {
            self.shared.single_done.store(true, Ordering::Relaxed);
        }
        drop(s);
        redraw(&self.ctx);
    }

    /// Put a capture on the timeline: marked, or with no `flags` only its samples,
    /// which scrollback keeps of those the software trigger did not want too.
    fn keep(&mut self, frame: &Frame, flags: Option<Flags>) {
        // A moving trace is no capture, and a recording's samples are kept already.
        if frame.rolling || self.taping.is_some() {
            return;
        }
        let corrections = self.shared.corrections.lock().unwrap().clone();
        let scrollback = self.shared.scrollback.load(Ordering::Relaxed);
        let mut timeline = self.shared.timeline.lock().unwrap();
        if self.live.is_some() {
            // Its samples are on the timeline: it only has to be marked.
            if let Some(flags) = flags {
                let back = self.back.saturating_add_signed(-self.shifted);
                timeline.mark_stream(frame, back, &corrections, flags);
            }
        } else if flags.is_some() || scrollback {
            timeline.add_capture(frame, &corrections, flags);
        }
    }

    /// Run the mask test on a capture, with its sound. True if it failed.
    fn judge(&mut self, frame: &Arc<Frame>) -> bool {
        let mut test = self.shared.mask.lock().unwrap();
        let passed = test.passed;
        let failed = test.add(frame);
        // The multi port is high from a capture that failed to the next that passes.
        if frame.settings.multi == MultiOut::PassFail && (failed || test.passed > passed || !test.running) {
            self.shared.multi_high.store(failed, Ordering::Relaxed);
        }
        // Not more than one sound a second.
        if failed && test.beep && self.beeped.is_none_or(|t| self.clock.since(t) >= Duration::from_secs(1)) {
            self.beeped = Some(self.clock.now());
            crate::beep::beep();
        }
        failed
    }

    /// Build a frame from raw volts: filter, align on the software trigger, average.
    fn make_frame(
        &mut self,
        s: &Settings,
        mut ch: [Option<Vec<f32>>; 2],
        expected: f64,
        source: SourceKind,
        seen: Option<u32>,
    ) -> Option<Frame> {
        let dt = 1.0 / s.sample_rate();
        let mut unprocessed: [Option<Vec<f32>>; 2] = [None, None];
        let corrections = self.shared.corrections.lock().unwrap().clone();
        filter(s, &corrections, dt, &mut ch, &mut unprocessed);
        self.shifted = 0;
        let t = &s.trigger;
        // Only accept a crossing close to where the trigger should be. A forced
        // capture did not wait for one, so it is shown as it came.
        let find = |own: &Settings, data: &Option<Vec<f32>>| {
            let cross = data.as_ref().and_then(|d| find_trigger(d, own, dt, expected));
            cross.filter(|x| !self.forcing && (x - expected).abs() <= trigger_window(s))
        };
        // Alternating, each channel has its own trigger, and with it its own place.
        let places: [Option<f64>; 2] = match s.alternating() {
            true => std::array::from_fn(|c| find(&s.triggering_on(c), &ch[c])),
            false => std::array::from_fn(|c| if c == t.source { find(s, &ch[c]) } else { None }),
        };
        let cross = places[t.source].or(places[1 - t.source]);
        // Neither the multi port nor a video signal's sync is found in the samples:
        // the scope's word and place are all there is.
        let by_scope = t.external || (t.kind == TrigKind::Video && !s.alternating());
        // In Normal and Single mode the scope hands out only what it triggered on. A
        // pulse can be too short for the samples to show: then take its word. So too
        // for the external trigger, which no channel shows.
        let trusted = cross.is_none()
            && !self.forcing
            && source == SourceKind::Scope
            && match by_scope {
                true => seen.is_some_and(|bits| bits != 0),
                false => t.kind != TrigKind::Edge && t.mode != TrigMode::Auto && !s.alternating(),
            };
        let triggered = cross.is_some() || trusted;
        // A single shot of alternating channels waits for both.
        let half = s.alternating() && t.mode == TrigMode::Single && places.contains(&None);
        if (!triggered || half) && !self.forcing && t.mode != TrigMode::Auto {
            return None;
        }
        // Put every channel's trigger where the first channel's is.
        if let Some(c) = cross {
            for i in 0..2 {
                if let Some(x) = places[i].filter(|&x| x != c)
                    && let Some(d) = &mut ch[i]
                {
                    unprocessed[i].get_or_insert_with(|| d.clone());
                    *d = processing::slide(d, x - c);
                    if let Some(u) = &mut unprocessed[i] {
                        *u = processing::slide(u, x - c);
                    }
                }
            }
        }
        let mut c = cross.unwrap_or(expected);
        // Averaging would mix what the software trigger looks for into the rest.
        let software = self.shared.soft.lock().unwrap().condition.is_some();
        if s.averaged() > 1 && trusted && by_scope && !software {
            // The scope has lined these up itself.
            ch = self.averager.add(ch, s.averaged() as usize);
        } else if s.averaged() > 1 && cross.is_some() && !software {
            // Put every capture's trigger between the same two samples before adding
            // it up. Whole samples only: resampling would widen fast edges.
            let by = c.ceil() as isize - expected.ceil() as isize;
            for i in 0..2 {
                if let Some(d) = &mut ch[i] {
                    unprocessed[i].get_or_insert_with(|| d.clone());
                    *d = processing::shift(d, by);
                    if let Some(u) = &mut unprocessed[i] {
                        *u = processing::shift(u, by);
                    }
                }
            }
            c -= by as f64;
            self.shifted = by;
            ch = self.averager.add(ch, s.averaged() as usize);
            // The averaged trace says best where the trigger is within that sample.
            let (level, slope) = t.point();
            c = ch[t.source]
                .as_ref()
                .and_then(|d| soft_trigger(d, level, s.trigger_hysteresis(), slope, c))
                .filter(|x| (x - c).abs() <= 1.0)
                .unwrap_or(c);
        } else {
            // An untriggered capture has no place in the average.
            self.averager.reset();
        }
        self.seq += 1;
        Some(Frame {
            dt,
            t0: -c * dt,
            ch,
            hw_freq: [None, None],
            triggered,
            rolling: false,
            source,
            seq: self.seq,
            time: self.clock.unix(),
            settings: *s,
            unprocessed,
            overload: [false; 2],
        })
    }

    /// What there is to show of a rolling trace, `now` seconds after it began: the
    /// newest samples, the last of them at the right edge of the screen. In Normal and
    /// Single mode the program looks for the trigger itself, and a capture is made
    /// once the screen to the right of it has filled. `None`: nothing new to show.
    fn roll_frame(
        &mut self,
        s: &Settings,
        mut ch: [Option<Vec<f32>>; 2],
        now: f64,
        source: SourceKind,
    ) -> Option<Frame> {
        let dt = 1.0 / s.sample_rate();
        let len = ch.iter().flatten().map(Vec::len).max()?;
        if len < 2 {
            return None;
        }
        let mut unprocessed: [Option<Vec<f32>>; 2] = [None, None];
        let corrections = self.shared.corrections.lock().unwrap().clone();
        filter(s, &corrections, dt, &mut ch, &mut unprocessed);
        // Samples before and after the trigger point on screen.
        let before = s.hpos * s.screen_samples() as f64;
        let after = s.screen_samples() as f64 - before;
        let roll = self.roll.as_mut()?;
        let soft = self.shared.soft.lock().unwrap().condition.clone();
        let watched = Some((s.trigger, s.hpos, soft.clone()));
        if roll.watching != watched {
            // Only what happens from now on counts, and the screen left of the
            // trigger point has to be full.
            let from = if roll.watching.is_some() { now } else { 0.0 };
            roll.armed = from.max(before * dt);
            roll.watching = watched;
            roll.pending = None;
            roll.holding = false;
        }
        let waiting = s.trigger.mode != TrigMode::Auto || soft.is_some();
        let mut found = None;
        if waiting && !self.forcing {
            let places = match &soft {
                Some(c) => softtrig::places(c, s, dt, &ch),
                None => ch[s.trigger.source].as_ref().map(|d| trigger_places(d, s, dt)).unwrap_or_default(),
            };
            // When each sample was taken.
            let at = |x: f64| now - (len as f64 - 1.0 - x) * dt;
            if soft.is_none() {
                found = places.into_iter().find(|&x| x + after <= (len - 1) as f64 && at(x) >= roll.armed);
            } else {
                // What a software trigger saw may have scrolled out of sight, or no
                // longer show, by the time the screen has filled: keep its moment.
                if roll.pending.is_none() {
                    roll.pending = places.iter().find(|&&x| at(x) >= roll.armed).map(|&x| at(x));
                }
                if let Some(moment) = roll.pending
                    && moment + after * dt <= now
                {
                    let estimate = (len - 1) as f64 - (now - moment) / dt;
                    // The same place in these samples, if it is still to be seen.
                    let near = |x: &f64| (x - estimate).abs() * dt <= SAME_MOMENT;
                    let nearest = |a: &f64, b: &f64| (a - estimate).abs().total_cmp(&(b - estimate).abs());
                    let x = places.into_iter().filter(near).min_by(nearest).unwrap_or(estimate);
                    found = (x >= 0.0).then_some(x);
                    roll.pending = None;
                }
            }
            if let Some(x) = found {
                // The next one after this capture is complete. The margin covers the
                // jitter of the times, which are the computer's.
                let pause = (after * dt).max(s.trigger.holdoff).max(3.0 * dt + 0.05);
                roll.armed = at(x) + pause;
            }
        }
        self.shared.waiting.store(waiting && found.is_none() && !self.forcing, Ordering::Relaxed);
        let capture = found.is_some() || self.forcing;
        if capture {
            // A software trigger's catch stays on screen in Auto mode too.
            roll.holding = s.trigger.mode == TrigMode::Normal || (soft.is_some() && s.trigger.mode == TrigMode::Auto);
        } else if roll.holding && waiting {
            return None;
        }
        self.seq += 1;
        Some(Frame {
            dt,
            t0: match found {
                Some(x) => -x * dt,
                None => s.t_right() - (len - 1) as f64 * dt,
            },
            ch,
            hw_freq: [None, None],
            triggered: found.is_some(),
            rolling: !capture,
            source,
            seq: self.seq,
            time: self.clock.unix(),
            settings: *s,
            unprocessed,
            overload: [false; 2],
        })
    }

    /// Carry out what is asked of the recording. True while there is one: it takes
    /// the place of the ordinary captures.
    fn record_step(&mut self, s: &Settings) -> bool {
        let state = self.shared.record.lock().unwrap().clone();
        match state {
            RecordState::Start(path, seconds) => match self.start_recording(s, &path, seconds) {
                Ok(taping) => {
                    self.taping = Some(Box::new(taping));
                    self.roll = None;
                    self.live = None;
                    self.shared.timeline.lock().unwrap().cut();
                    self.set_record(RecordState::Running(Default::default()));
                }
                Err(e) => {
                    self.shared.log(format!("recording: {e}"));
                    self.set_record(RecordState::Failed(e));
                }
            },
            RecordState::Stop => self.finish_recording("stopped"),
            RecordState::Running(_) => {}
            _ => return false,
        }
        let Some(taping) = &self.taping else { return false };
        let from_scope = self.scope.is_some() && s.source != SourcePref::Demo;
        let why = if !s.running {
            Some("the scope was stopped")
        } else if RollKey::of(s) != taping.key {
            Some("the timebase or a channel was changed")
        } else if taping.scope != from_scope {
            Some("the signal's source changed")
        } else {
            None
        };
        if let Some(why) = why {
            self.finish_recording(why);
            return false;
        }
        match self.record_samples() {
            Ok(false) => {}
            Ok(true) => self.finish_recording("the time asked for is full"),
            Err(e) => {
                self.finish_recording(&e);
                // The connection may be what failed: open it again.
                if self.scope.is_some() && e.contains("USB") {
                    self.scope = None;
                    self.last_search = Some(self.clock.now());
                }
            }
        }
        true
    }

    fn set_record(&self, state: RecordState) {
        let mut record = self.shared.record.lock().unwrap();
        // A stop asked for meanwhile is not to be lost.
        if !(*record == RecordState::Stop && matches!(state, RecordState::Running(_))) {
            *record = state;
        }
        drop(record);
        redraw(&self.ctx);
    }

    fn start_recording(&mut self, s: &Settings, path: &Path, seconds: Option<f64>) -> Result<Taping, String> {
        self.finish_recording("another was started");
        let rate = s.sample_rate();
        if !s.running {
            return Err("the scope is stopped".into());
        }
        if s.source == SourcePref::Sound {
            return Err("the sound input is not recorded this way: use a sound recorder".into());
        }
        if rate > stream::MOST_RATE {
            return Err("too fast to keep up with: choose 5 ms/div or slower".into());
        }
        let scope = self.scope.is_some() && s.source != SourcePref::Demo;
        if !scope && s.source == SourcePref::Scope {
            return Err("no scope is connected".into());
        }
        let columns: Vec<String> =
            (0..2).filter(|&c| s.ch[c].on).map(|c| format!("ch{}_{}", c + 1, s.ch[c].unit())).collect();
        let recording = stream::Recording::create(path, rate, &columns)?;
        if let Some(d) = self.scope.as_mut().filter(|_| scope) {
            d.verbose = false;
            crate::setup::configure_stream(d, s, false)?;
        }
        self.shared.log(format!("recording every sample to {}", path.display()));
        Ok(Taping {
            recording,
            key: RollKey::of(s),
            settings: *s,
            scope,
            stitcher: stream::Stitcher::new(rate),
            started: self.clock.now(),
            made: 0,
            limit: seconds.map(|t| (t * rate).round().max(1.0) as u64),
            shown: None,
        })
    }

    /// Fetch the samples that are new and write them. True once the length asked for
    /// is reached.
    fn record_samples(&mut self) -> Result<bool, String> {
        let Some(t) = &mut self.taping else { return Ok(false) };
        let s = t.settings;
        let rate = s.sample_rate();
        let seen: [Option<Vec<f32>>; 2];
        let (new, lost, gap);
        if t.scope {
            let d = self.scope.as_mut().ok_or("the scope is gone")?;
            let at = self.clock.since(t.started).as_secs_f64();
            let Some(blocks) = d.get_data([s.ch[0].on, s.ch[1].on])? else {
                self.clock.sleep(Duration::from_millis(5));
                return Ok(false);
            };
            let cursor = blocks.iter().flatten().next().map_or(0, |b| b.cursor);
            let samples = blocks.each_ref().map(|b| b.as_ref().map(|b| &b.samples[..]));
            let piece = t.stitcher.push(cursor, samples, at);
            (new, lost, gap) = piece.map_or((0, 0, false), |p| (p.new, p.lost, p.gap));
            seen = std::array::from_fn(|c| samples[c].map(|x| to_values(&s, c, x)));
        } else {
            let taken = (self.clock.since(t.started).as_secs_f64() * rate) as u64;
            let due = taken - t.made;
            // As the scope would: only so much is held.
            new = due.min(ROLL_SAMPLES as u64) as usize;
            (lost, gap) = (due - new as u64, due > new as u64);
            let shown = taken.min(ROLL_SAMPLES as u64);
            let [a, b] = self.demo.roll(&s, taken - shown, shown as usize);
            seen = [s.ch[0].on.then_some(a), s.ch[1].on.then_some(b)];
            t.made = taken;
        }
        // Not beyond the length asked for.
        let left = t.limit.map(|l| l.saturating_sub(t.recording.progress.samples + t.recording.progress.lost));
        let take = left.map_or(new as u64, |l| l.saturating_sub(lost).min(new as u64)) as usize;
        if self.shared.scrollback.load(Ordering::Relaxed) {
            let counts: [Option<Vec<i8>>; 2] = std::array::from_fn(|c| {
                let d = seen[c].as_ref()?;
                Some(d[d.len().saturating_sub(new)..].iter().map(|&v| s.ch[c].counts(v as f64)).collect())
            });
            let source = if t.scope { SourceKind::Scope } else { SourceKind::Demo };
            let counts = [counts[0].as_deref(), counts[1].as_deref()];
            let corrections = self.shared.corrections.lock().unwrap().clone();
            self.shared.timeline.lock().unwrap().add_stream(&s, source, &corrections, counts, lost, self.clock.unix());
        }
        let fresh = seen.each_ref().map(|d| d.as_ref().map(|d| &d[d.len().saturating_sub(new)..]));
        let source = if t.scope { SourceKind::Scope } else { SourceKind::Demo };
        if self.shared.charge_on.load(Ordering::Relaxed) {
            self.shared.charge.lock().unwrap().add_stream(&s, source, fresh, lost, self.clock.unix());
        }
        if take > 0 || lost > 0 {
            let channels: Vec<&[f32]> = seen
                .iter()
                .flatten()
                .map(|d| {
                    let from = d.len().saturating_sub(new);
                    &d[from..from + take.min(d.len() - from)]
                })
                .collect();
            t.recording.write(&channels, lost, gap)?;
        }
        let progress = t.recording.progress;
        let full = t.limit.is_some_and(|l| progress.samples + progress.lost >= l);
        // The screen shows the newest samples, some twenty times a second.
        let show = t.shown.is_none_or(|at| self.clock.since(at) >= Duration::from_millis(50));
        if show {
            t.shown = Some(self.clock.now());
        }
        let frame = show.then(|| self.recorded_frame(&s, seen)).flatten();
        self.set_record(RecordState::Running(progress));
        if let Some(f) = frame {
            self.publish(f);
        }
        // A small part of the time a block holds: the fetching takes its own.
        self.clock.sleep(Duration::from_secs_f64((ROLL_SAMPLES as f64 / rate / 16.0).clamp(0.002, 0.05)));
        Ok(full)
    }

    /// The newest of the samples as a rolling trace.
    fn recorded_frame(&mut self, s: &Settings, ch: [Option<Vec<f32>>; 2]) -> Option<Frame> {
        let keep = s.screen_samples();
        let ch = ch.map(|d| d.map(|d| d[d.len().saturating_sub(keep)..].to_vec()));
        let len = ch.iter().flatten().map(Vec::len).max().filter(|&n| n >= 2)?;
        let dt = 1.0 / s.sample_rate();
        self.seq += 1;
        Some(Frame {
            dt,
            t0: s.t_right() - (len - 1) as f64 * dt,
            ch,
            hw_freq: [None, None],
            triggered: false,
            rolling: true,
            source: match self.taping.as_ref().is_some_and(|t| t.scope) {
                true => SourceKind::Scope,
                false => SourceKind::Demo,
            },
            seq: self.seq,
            time: self.clock.unix(),
            settings: *s,
            unprocessed: [None, None],
            overload: [false; 2],
        })
    }

    /// Close the file of a recording, if there is one, and put the scope back.
    fn finish_recording(&mut self, why: &str) {
        let Some(t) = self.taping.take() else {
            let mut record = self.shared.record.lock().unwrap();
            if *record == RecordState::Stop {
                *record = RecordState::Idle;
            }
            return;
        };
        // The scope is set up afresh for what comes next.
        self.scope_gen = 0;
        self.roll = None;
        self.shared.timeline.lock().unwrap().cut();
        let path = t.recording.path().display().to_string();
        let state = match t.recording.finish() {
            Ok(p) => RecordState::Done(format!("{} written to {path} ({why}).", p.text())),
            Err(e) => RecordState::Failed(e),
        };
        if let RecordState::Done(text) | RecordState::Failed(text) = &state {
            self.shared.log(format!("recording: {text}"));
        }
        self.set_record(state);
    }

    fn demo_roll_step(&mut self, s: &Settings) {
        let key = RollKey::of(s);
        if self.roll.as_ref().is_none_or(|r| r.key != key) {
            self.roll = Some(Roll::new(s, self.clock.now()));
        }
        let (taken, now) = self.roll.as_ref().unwrap().progress(s, self.clock.now());
        let len = taken.min(ROLL_SAMPLES as u64);
        let [a, b] = self.demo.roll(s, taken - len, len as usize);
        let ch = [s.ch[0].on.then_some(a), s.ch[1].on.then_some(b)];
        if let Some(f) = self.roll_frame(s, ch, now, SourceKind::Demo) {
            self.publish(f);
        }
        self.clock.sleep(roll_pause(s));
    }

    /// A capture of what the sound input has delivered, at the rate of the timebase.
    fn sound_step(&mut self, s: &Settings) {
        if self.sound.is_none() {
            // Not again at once after a failure.
            if self.last_search.is_some_and(|t| self.clock.since(t) < Duration::from_millis(1500)) {
                self.clock.sleep(Duration::from_millis(50));
                return;
            }
            match crate::sound::Recorder::start() {
                Ok(r) => {
                    self.shared.log("recording from the sound input");
                    (self.sound, self.heard, self.roll) = (Some(r), 0, None);
                    self.shared.set_status(Status::Sound);
                }
                Err(e) => {
                    self.shared.log(format!("sound input: {e}"));
                    self.shared.set_status(Status::Error(e));
                    self.last_search = Some(self.clock.now());
                    return;
                }
            }
        }
        let Some(recorder) = &mut self.sound else { return };
        if !recorder.alive() {
            let e = "the sound input stopped: is there one, and may the program use it?";
            self.shared.log(e);
            self.shared.set_status(Status::Error(e.into()));
            (self.sound, self.last_search) = (None, Some(self.clock.now()));
            return;
        }
        let n = s.screen_samples();
        let wanted = if s.roll() { ROLL_SAMPLES } else { n * 2 + 64 };
        let sound = (wanted as f64 / s.sample_rate() * crate::sound::RATE).ceil() as usize + 2;
        let (samples, total) = recorder.newest(sound);
        // Something new, and in a triggered capture enough to fill the record.
        if total == self.heard || (!s.roll() && samples.len() < sound) {
            self.shared.waiting.store(!s.roll(), Ordering::Relaxed);
            self.clock.sleep(Duration::from_millis(15));
            return;
        }
        self.heard = total;
        let have = if s.roll() {
            ((samples.len() as f64 / crate::sound::RATE * s.sample_rate()) as usize).min(wanted)
        } else {
            wanted
        };
        let [a, b] = crate::sound::resample(&samples, s.sample_rate(), have);
        let mut ch = [s.ch[0].on.then_some(a), s.ch[1].on.then_some(b)];
        for (c, d) in ch.iter_mut().enumerate() {
            if let Some(d) = d.as_mut().filter(|_| s.ch[c].invert) {
                d.iter_mut().for_each(|v| *v = -*v);
            }
        }
        if s.roll() {
            let now = total as f64 / crate::sound::RATE;
            if let Some(f) = self.roll_frame(s, ch, now, SourceKind::Sound) {
                self.publish(f);
            }
        } else {
            let expected = n as f64 * 0.5 + s.hpos * n as f64;
            match self.make_frame(s, ch, expected, SourceKind::Sound, None) {
                Some(f) => {
                    self.shared.waiting.store(false, Ordering::Relaxed);
                    self.publish(f);
                }
                None => self.shared.waiting.store(true, Ordering::Relaxed),
            }
        }
        self.clock.sleep(Duration::from_millis(30));
    }

    fn demo_step(&mut self, s: &Settings) {
        if s.roll() {
            return self.demo_roll_step(s);
        }
        let start = self.clock.now();
        let n = s.screen_samples();
        let expected = n as f64 * 0.5 + s.hpos * n as f64;
        let scene = *self.shared.demo_scene.lock().unwrap();
        let [a, b] = self.demo.capture(s, n * 2 + 64, scene, expected);
        let ch = [s.ch[0].on.then_some(a), s.ch[1].on.then_some(b)];
        match self.make_frame(s, ch, expected, SourceKind::Demo, None) {
            Some(f) => {
                self.shared.waiting.store(false, Ordering::Relaxed);
                self.publish(f);
            }
            None => self.shared.waiting.store(true, Ordering::Relaxed),
        }
        // Pace like a real capture: at least the acquisition time, ~40 fps max.
        let capture_time = Duration::from_secs_f64((HDIVS * s.tdiv()).min(2.0));
        let wait = capture_time.max(Duration::from_millis(25));
        if let Some(rest) = wait.checked_sub(self.clock.since(start)) {
            self.clock.sleep(rest);
        }
    }

    fn scope_roll_step(&mut self, s: &Settings, generation: u64) -> Result<(), String> {
        let d = self.scope.as_mut().unwrap();
        // Setting the scope up again would disturb the trace: only when it has to be.
        let key = RollKey::of(s);
        if self.scope_gen == 0 || self.roll.as_ref().is_none_or(|r| r.key != key) {
            d.verbose = true;
            crate::setup::configure(d, s)?;
            self.roll = Some(Roll::new(s, self.clock.now()));
        }
        self.scope_gen = generation;
        d.verbose = self.seq < 3;
        // Counted before the samples are fetched, so none older than the trace get in.
        let (taken, _) = self.roll.as_ref().unwrap().progress(s, self.clock.now());
        let len = taken.saturating_sub(ROLL_LAG).min(ROLL_SAMPLES as u64) as usize;
        let Some(raw) = d.get_data([s.ch[0].on, s.ch[1].on])? else {
            self.clock.sleep(Duration::from_millis(10));
            return Ok(());
        };
        let ch = std::array::from_fn(|c| {
            let samples = &raw[c].as_ref()?.samples;
            Some(to_values(s, c, &samples[samples.len() - len..]))
        });
        // The last sample is the one just taken.
        let (_, now) = self.roll.as_ref().unwrap().progress(s, self.clock.now());
        if let Some(f) = self.roll_frame(s, ch, now, SourceKind::Scope) {
            self.publish(f);
        }
        self.clock.sleep(roll_pause(s));
        Ok(())
    }

    fn scope_step(&mut self, s: &Settings, generation: u64) -> Result<(), String> {
        if s.roll() {
            return self.scope_roll_step(s, generation);
        }
        let d = self.scope.as_mut().unwrap();
        if self.scope_gen != generation {
            d.verbose = true;
            let mut wanted = *s;
            // One capture and no more would leave the software trigger with one to
            // look at.
            if wanted.trigger.mode == TrigMode::Single && self.shared.soft.lock().unwrap().condition.is_some() {
                wanted.trigger.mode = TrigMode::Normal;
            }
            crate::setup::configure(d, &wanted)?;
            self.scope_gen = generation;
            // Configuring re-arms the trigger and would drop an earlier force.
            self.send_force = true;
        }
        // Log the first few polls in full, then stay quiet.
        d.verbose = self.seq < 3;

        if s.trigger.mode != TrigMode::Auto {
            // Normal / Single: wait for a finished, triggered capture.
            let ready = if self.forcing {
                if std::mem::take(&mut self.send_force) {
                    d.force_trigger()?;
                }
                d.capture_finished()?
            } else {
                d.capture_ready()?
            };
            if !ready {
                self.shared.waiting.store(true, Ordering::Relaxed);
                self.clock.sleep(Duration::from_millis(10));
                return Ok(());
            }
        }
        // Which channel triggered, or whether the multi port did, only the scope knows.
        let seen = match s.trigger.external || s.alternating() || s.trigger.kind == TrigKind::Video {
            true => Some(d.triggered_channels()?),
            false => None,
        };
        let Some(raw) = d.get_data([s.ch[0].on, s.ch[1].on])? else {
            self.clock.sleep(Duration::from_millis(10));
            return Ok(());
        };
        let mut ch: [Option<Vec<f32>>; 2] = [None, None];
        let mut hw_freq = [None, None];
        for c in 0..2 {
            if let Some(b) = &raw[c] {
                ch[c] = Some(to_values(s, c, &b.samples));
                hw_freq[c] = b.freq;
            }
        }
        let expected = ADC_LEAD as f64 + s.hpos * SAMPLES as f64;
        match self.make_frame(s, ch, expected, SourceKind::Scope, seen) {
            Some(mut f) => {
                f.hw_freq = hw_freq;
                self.shared.waiting.store(false, Ordering::Relaxed);
                self.publish(f);
            }
            None => self.shared.waiting.store(true, Ordering::Relaxed),
        }
        // ~40 frames per second at most.
        self.clock.sleep(Duration::from_millis(15));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tries_opening_again_before_reporting() {
        let start = Instant::now();
        let mut o = Opening::default();
        assert_eq!([o.again(start), o.again(start), o.again(start)], [true, true, false]);
        // The next round counts anew, also for a failure just after opening.
        o.opened = Some(start);
        assert!(o.again(start + Duration::from_secs(1)));
        // A scope that has worked for a while and then fails is reported at once.
        o.opened = Some(start);
        assert!(!o.again(start + Duration::from_secs(60)));
        assert!(o.again(start + Duration::from_secs(61)));
    }
    use crate::settings::{MathOp, nearest_tdiv};

    fn pulses() -> Vec<f32> {
        // Rising crossings of 0.5 at 9.5, 29.5, 49.5.
        (0..60).map(|i| if i % 20 >= 10 { 1.0 } else { 0.0 }).collect()
    }

    #[test]
    fn only_a_catch_ends_a_single_shot_of_a_software_trigger_in_roll_mode() {
        let shared = Shared::new(Settings::default(), None);
        let mut runner = Runner::new(shared.clone(), egui::Context::default());
        let mut s = Settings { tdiv_idx: nearest_tdiv(500e-3), source: SourcePref::Demo, ..Settings::default() };
        s.trigger.mode = TrigMode::Single;
        *shared.settings.lock().unwrap() = s;
        // Nothing reaches this window, so nothing is caught.
        let kind = softtrig::Kind::Window;
        let condition = softtrig::Condition { kind, low: 50.0, high: 60.0, ..Default::default() };
        shared.soft.lock().unwrap().set(Some(condition));
        runner.roll = Some(Roll::new(&s, Instant::now()));
        let flat = || [Some(vec![0.0; 2000]), None];
        let f = runner.roll_frame(&s, flat(), 2.0, SourceKind::Demo).unwrap();
        assert!(f.rolling);
        runner.publish(f);
        assert!(!shared.single_done.load(Ordering::Relaxed));
        // A signal that enters it is.
        let mut d = vec![0.0; 3000];
        d[500..].fill(55.0);
        shared.soft.lock().unwrap().set(Some(softtrig::Condition {
            kind,
            low: 50.0,
            high: 60.0,
            enters: true,
            ..Default::default()
        }));
        runner.roll_frame(&s, flat(), 2.0, SourceKind::Demo);
        let mut caught = None;
        // The catch waits for the screen right of it to fill.
        d.resize(5000, 55.0);
        if let Some(f) = runner.roll_frame(&s, [Some(d), None], 20.0, SourceKind::Demo) {
            caught = Some(f.rolling);
            runner.publish(f);
        }
        assert_eq!(caught, Some(false));
        assert!(shared.single_done.load(Ordering::Relaxed));
    }

    #[test]
    fn a_timeout_longer_than_the_screen_before_the_trigger_is_still_caught() {
        let shared = Shared::new(Settings::default(), None);
        let mut runner = Runner::new(shared.clone(), egui::Context::default());
        // 5 s on screen, 0.75 s of it before the trigger point; a timeout of 1 s.
        let mut s = Settings { tdiv_idx: nearest_tdiv(500e-3), source: SourcePref::Demo, ..Settings::default() };
        s.trigger.mode = TrigMode::Single;
        let kind = softtrig::Kind::Timeout;
        shared.soft.lock().unwrap().set(Some(softtrig::Condition { kind, time: 1.0, ..Default::default() }));
        runner.roll = Some(Roll::new(&s, Instant::now()));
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
            if let Some(f) = runner.roll_frame(&s, samples(now), now, SourceKind::Demo)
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
        let mut f = crate::testutil::frame(Settings::default(), [None, None]);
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
        let s = Settings { tdiv_idx: 0, ..Settings::default() };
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
        let mut r = Runner::new(shared.clone(), egui::Context::default());
        r.step();
        assert!(shared.latest.lock().unwrap().is_none() && shared.waiting.load(Ordering::Relaxed));
        shared.force.store(true, Ordering::Relaxed);
        r.step();
        let f = shared.latest.lock().unwrap().clone().unwrap();
        assert!(!f.triggered);
        assert!(shared.single_done.swap(false, Ordering::Relaxed));
        // One request gives one capture.
        r.step();
        assert_eq!(shared.latest.lock().unwrap().as_ref().unwrap().seq, f.seq);
    }

    #[test]
    fn single_waits_for_a_capture_made_after_it_was_chosen() {
        for before in [TrigMode::Auto, TrigMode::Normal] {
            let mut s = Settings { source: SourcePref::Demo, ..Settings::default() };
            s.trigger.level = 1.65;
            s.trigger.mode = before;
            let shared = Shared::new(s, None);
            let mut r = Runner::new(shared.clone(), egui::Context::default());
            let n = s.screen_samples();
            let [a, b] = r.demo.capture(&s, n * 2 + 64, Scene::Standard, 0.0);
            let old = r.make_frame(&s, [Some(a), Some(b)], n as f64 * 0.5, SourceKind::Demo, None).unwrap();
            // Single is pressed while that capture is on its way.
            shared.settings.lock().unwrap().trigger.mode = TrigMode::Single;
            r.publish(old);
            assert!(!shared.single_done.load(Ordering::Relaxed), "{before:?}");
            r.step();
            assert!(shared.single_done.swap(false, Ordering::Relaxed), "{before:?}");
            assert_eq!(shared.latest.lock().unwrap().as_ref().unwrap().settings.trigger.mode, TrigMode::Single);
        }
    }

    fn slow(mode: TrigMode) -> Settings {
        let mut s = Settings { tdiv_idx: nearest_tdiv(0.5), source: SourcePref::Demo, ..Settings::default() };
        s.trigger.mode = mode;
        s
    }

    #[test]
    fn roll_mode_starts_below_the_slowest_ordinary_timebase() {
        assert!(!Settings { tdiv_idx: nearest_tdiv(0.2), ..Settings::default() }.roll());
        assert!(slow(TrigMode::Auto).roll());
    }

    #[test]
    fn a_rolling_trace_ends_at_the_right_edge_of_the_screen() {
        let s = slow(TrigMode::Auto);
        let mut r = Runner::new(Shared::new(s, None), egui::Context::default());
        r.roll = Some(Roll::new(&s, Instant::now()));
        assert!(r.roll_frame(&s, [Some(vec![0.0]), None], 0.0, SourceKind::Demo).is_none());
        let f = r.roll_frame(&s, [Some(vec![0.0; 100]), Some(vec![0.0; 100])], 0.1, SourceKind::Demo).unwrap();
        assert!(f.rolling && !f.triggered);
        assert!((f.t0 + 99.0 * f.dt - s.t_right()).abs() < 1e-9);
    }

    #[test]
    fn only_changes_to_the_samples_start_a_rolling_trace_again() {
        let s = slow(TrigMode::Auto);
        let mut other = s;
        (other.hpos, other.trigger.level, other.trigger.mode) = (0.7, 2.0, TrigMode::Normal);
        (other.ch[0].probe, other.ch[0].low_pass) = (10.0, 100.0);
        assert_eq!(RollKey::of(&s), RollKey::of(&other));
        for change in [
            |s: &mut Settings| s.tdiv_idx += 1,
            |s: &mut Settings| s.ch[0].vdiv_idx += 1,
            |s: &mut Settings| s.ch[1].offset_div += 0.5,
            |s: &mut Settings| s.ch[1].coupling = Coupling::AC,
            |s: &mut Settings| s.ch[1].on = false,
        ] {
            let mut other = s;
            change(&mut other);
            assert_ne!(RollKey::of(&s), RollKey::of(&other));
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
        r.roll_frame(s, [Some(d), None], now, SourceKind::Demo)
    }

    /// 5 s across the screen, the trigger point 1 s from its left edge.
    fn rolling(mode: TrigMode) -> (Runner, Settings) {
        let mut s = slow(mode);
        (s.hpos, s.trigger.level) = (0.2, 1.5);
        let mut r = Runner::new(Shared::new(s, None), egui::Context::default());
        r.roll = Some(Roll::new(&s, Instant::now()));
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
        assert!(r.shared.waiting.load(Ordering::Relaxed));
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
        *r.shared.settings.lock().unwrap() = s;
        look(&mut r, &s, &[2.0], 1.5);
        let f = look(&mut r, &s, &[2.0], 6.02).unwrap();
        assert!(f.triggered);
        r.publish(f);
        assert!(r.shared.single_done.load(Ordering::Relaxed));
    }

    #[test]
    fn forcing_in_roll_mode_keeps_the_screen_and_ends_a_single_shot() {
        let (mut r, s) = rolling(TrigMode::Single);
        *r.shared.settings.lock().unwrap() = s;
        assert!(look(&mut r, &s, &[], 1.0).unwrap().rolling);
        r.forcing = true;
        let f = look(&mut r, &s, &[], 1.1).unwrap();
        assert!(!f.triggered && !f.rolling);
        r.publish(f);
        assert!(r.shared.single_done.load(Ordering::Relaxed) && !r.forcing);
    }

    #[test]
    fn the_demo_signal_rolls_in() {
        let s = slow(TrigMode::Auto);
        let shared = Shared::new(s, None);
        let mut r = Runner::new(shared.clone(), egui::Context::default());
        r.step();
        r.step();
        r.step();
        let f = shared.latest.lock().unwrap().clone().unwrap();
        let first = f.ch[0].as_ref().unwrap().len();
        r.step();
        let g = shared.latest.lock().unwrap().clone().unwrap();
        assert!(g.rolling && g.ch[0].as_ref().unwrap().len() > first && g.seq > f.seq);
        // Stopping ends the trace.
        shared.settings.lock().unwrap().running = false;
        r.step();
        assert!(r.roll.is_none());
    }

    #[test]
    fn force_is_not_remembered_while_stopped() {
        let mut s = Settings { running: false, source: SourcePref::Demo, ..Settings::default() };
        s.trigger.mode = TrigMode::Normal;
        let shared = Shared::new(s, None);
        let mut r = Runner::new(shared.clone(), egui::Context::default());
        shared.force.store(true, Ordering::Relaxed);
        r.step();
        assert!(!r.forcing);
    }

    /// Average demo captures and return the CH1 rise time of the last frame.
    fn demo_rise(average: u16) -> (f64, f64) {
        let mut s = Settings { average, ..Settings::default() };
        s.trigger.level = 1.65;
        let mut r = Runner::new(Shared::new(s, None), egui::Context::default());
        let n = s.screen_samples();
        let mut last = None;
        for _ in 0..64 {
            let [a, b] = r.demo.capture(&s, n * 2 + 64, Scene::Standard, 0.0);
            last = r.make_frame(&s, [Some(a), Some(b)], n as f64 * 0.5, SourceKind::Demo, None).or(last);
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
        let mut r = Runner::new(Shared::new(s, None), egui::Context::default());
        for k in 0..40 {
            // A 20 sample ramp that crosses 0.5 at sample 500 + a fraction.
            let at = 500.0 + (k as f64 * 0.37).fract();
            let d = (0..1000).map(|i| ((i as f64 - at) / 20.0 + 0.5).clamp(0.0, 1.0) as f32).collect();
            let f = r.make_frame(&s, [Some(d), None], 500.0, SourceKind::Demo, None).unwrap();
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
        let mut r = Runner::new(shared, egui::Context::default());
        let mut s = Settings::default();
        s.trigger.alternate = true;
        (s.trigger.level, s.trigger.second.level) = (1.5, 1.5);
        s.trigger.second.slope = Slope::Falling;
        let ch = [Some(square_from(510)), Some(square_from(30))];
        let f = r.make_frame(&s, ch, 500.0, SourceKind::Scope, Some(3)).unwrap();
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
        assert!(r.make_frame(&s, one.clone(), 500.0, SourceKind::Scope, Some(1)).is_none());
        s.trigger.mode = TrigMode::Normal;
        assert!(r.make_frame(&s, one, 500.0, SourceKind::Scope, Some(1)).unwrap().triggered);
    }

    #[test]
    fn the_external_trigger_is_taken_on_the_scopes_word() {
        let shared = Shared::new(Settings::default(), None);
        let mut r = Runner::new(shared, egui::Context::default());
        let mut s = Settings::default();
        (s.trigger.external, s.trigger.level) = (true, 1.5);
        let ch = || [Some(square_from(510)), None];
        let f = r.make_frame(&s, ch(), 503.0, SourceKind::Scope, Some(1)).unwrap();
        // No channel moves the trigger point.
        assert!(f.triggered && (f.t0 / f.dt + 503.0).abs() < 1e-6);
        assert!(!r.make_frame(&s, ch(), 503.0, SourceKind::Scope, Some(0)).unwrap().triggered);
        s.trigger.mode = TrigMode::Normal;
        assert!(r.make_frame(&s, ch(), 503.0, SourceKind::Demo, None).is_none());
        assert!(trigger_places(&square_from(10), &s, 1e-6).is_empty());
    }
}
