//! Background acquisition: talks to the scope (or the demo signal), applies the
//! software trigger, and hands finished frames to the UI.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use crate::demo::Demo;
use crate::firmware;
use crate::measure;
use crate::processing::{self, Averager};
use crate::settings::{Coupling, HDIVS, Settings, Slope, SourcePref, TrigKind, TrigMode, WidthIs};
use crate::vds1022::{self, ADC_LEAD, ROLL_SAMPLES, SAMPLES, Vds1022};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SourceKind {
    Demo,
    Scope,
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
            a.current != b.current || a.scale() != b.scale()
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
            for d in [&mut f.ch[c], &mut f.unprocessed[c]].into_iter().flatten() {
                d.iter_mut().for_each(|v| *v = (*v as f64 * factor) as f32);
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
    Searching,
    Connecting,
    Connected(String),
    /// The scope is waiting for the FPGA image of this board generation.
    NeedFirmware(u32),
    Error(String),
}

pub struct Shared {
    pub settings: Mutex<Settings>,
    pub generation: AtomicU64,
    pub latest: Mutex<Option<Arc<Frame>>>,
    pub status: Mutex<Status>,
    pub waiting: AtomicBool,
    pub single_done: AtomicBool,
    /// Request to capture without waiting for the trigger (Normal and Single).
    pub force: AtomicBool,
    pub log: Mutex<VecDeque<String>>,
    pub firmware: Mutex<Option<PathBuf>>,
    pub reconnect: AtomicBool,
    pub quit: AtomicBool,
    pub frames: AtomicU64,
}

impl Shared {
    pub fn new(settings: Settings, firmware: Option<PathBuf>) -> Arc<Self> {
        Arc::new(Shared {
            settings: Mutex::new(settings),
            generation: AtomicU64::new(1),
            latest: Mutex::new(None),
            status: Mutex::new(Status::Starting),
            waiting: AtomicBool::new(false),
            single_done: AtomicBool::new(false),
            force: AtomicBool::new(false),
            log: Mutex::new(VecDeque::new()),
            firmware: Mutex::new(firmware),
            reconnect: AtomicBool::new(false),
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
    let d = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    let s = d.as_secs();
    format!("{:02}:{:02}:{:02}.{:03}", (s / 3600) % 24, (s / 60) % 60, s % 60, d.subsec_millis())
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
    let t = &s.trigger;
    let hyst = s.trigger_hysteresis();
    // Where a stretch of time begins and where it ends.
    let (begin, end) = match t.kind {
        TrigKind::Edge => return soft_trigger(data, t.level, hyst, t.slope, expected),
        TrigKind::Pulse => ((t.level, t.slope), (t.level, t.slope.other())),
        TrigKind::Slope => {
            let (low, high) = t.slope_levels();
            let (first, second) = if t.slope == Slope::Rising { (low, high) } else { (high, low) };
            ((first, t.slope), (second, t.slope))
        }
    };
    let crossings = |(level, slope): (f64, Slope)| measure::edges(data, 0.0, 1.0, level, hyst, slope);
    let (begins, ends) = (crossings(begin), crossings(end));
    let mut previous = f64::NEG_INFINITY;
    let mut best: Option<f64> = None;
    for &x in &ends {
        // The last beginning since the end before.
        let before = begins.partition_point(|&b| b <= x);
        if let Some(&b) = begins[..before].last()
            && b >= previous
            && width_fits((x - b) * dt, dt, t.width_is, t.width)
            && best.is_none_or(|bx| (x - expected).abs() < (bx - expected).abs())
        {
            best = Some(x);
        }
        previous = x;
    }
    best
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

/// Filter the channels that ask for it, keeping their samples as captured.
fn low_pass(s: &Settings, dt: f64, ch: &mut [Option<Vec<f32>>; 2], unprocessed: &mut [Option<Vec<f32>>; 2]) {
    for c in 0..2 {
        let cutoff = s.ch[c].low_pass;
        if let Some(d) = &mut ch[c]
            && cutoff > 0.0
        {
            unprocessed[c] = Some(d.clone());
            processing::low_pass(d, dt, cutoff);
        }
    }
}

pub fn spawn(shared: Arc<Shared>, ctx: egui::Context) -> thread::JoinHandle<()> {
    thread::Builder::new().name("acquisition".into()).spawn(move || run(shared, ctx)).expect("spawn acquisition thread")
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
    ch: [(bool, usize, Coupling, f64); 2],
}

impl RollKey {
    fn of(s: &Settings) -> Self {
        let ch = s.ch.map(|c| (c.on, c.vdiv_idx, c.coupling, c.hardware_offset_div()));
        RollKey { tdiv_idx: s.tdiv_idx, ch }
    }
}

/// A trace being collected in roll mode.
struct Roll {
    key: RollKey,
    started: Instant,
}

impl Roll {
    fn new(s: &Settings) -> Self {
        Roll { key: RollKey::of(s), started: Instant::now() }
    }

    /// Samples taken since the trace began, and for how long that has been.
    fn progress(&self, s: &Settings) -> (u64, f64) {
        let seconds = self.started.elapsed().as_secs_f64();
        ((seconds * s.sample_rate()) as u64, seconds)
    }
}

/// How long to wait between two looks at a rolling trace.
fn roll_pause(s: &Settings) -> Duration {
    Duration::from_secs_f64((1.0 / s.sample_rate()).clamp(0.04, 0.2))
}

struct Runner {
    shared: Arc<Shared>,
    ctx: egui::Context,
    demo: Demo,
    scope: Option<Vds1022>,
    scope_gen: u64,
    need_firmware: Option<u32>,
    last_search: Option<Instant>,
    seq: u64,
    averager: Averager,
    /// Settings generation the average was collected with.
    averaged: u64,
    /// A forced capture has been asked for and not delivered yet.
    forcing: bool,
    /// The scope still has to be told about it.
    send_force: bool,
    /// The rolling trace, at timebases that have one.
    roll: Option<Roll>,
}

fn run(shared: Arc<Shared>, ctx: egui::Context) {
    let mut r = Runner::new(shared.clone(), ctx);
    shared.log("acquisition started");
    while !shared.quit.load(Ordering::Relaxed) {
        r.step();
    }
}

impl Runner {
    fn new(shared: Arc<Shared>, ctx: egui::Context) -> Self {
        Runner {
            shared,
            ctx,
            demo: Demo::new(),
            scope: None,
            scope_gen: 0,
            need_firmware: None,
            last_search: None,
            seq: 0,
            averager: Averager::default(),
            averaged: 0,
            forcing: false,
            send_force: false,
            roll: None,
        }
    }

    fn step(&mut self) {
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
        if s.source == SourcePref::Demo {
            self.scope = None;
            self.need_firmware = None;
        } else if self.scope.is_none() {
            self.try_connect();
        }

        // A trace that was stopped or left cannot be taken up again.
        if !s.running || !s.roll() {
            self.roll = None;
        }

        if !s.running {
            self.shared.waiting.store(false, Ordering::Relaxed);
            if self.scope.is_none() && self.need_firmware.is_none() && s.source != SourcePref::Scope {
                self.shared.set_status(Status::Demo);
            }
            thread::sleep(Duration::from_millis(30));
            return;
        }

        if self.scope.is_some() {
            if let Err(e) = self.scope_step(&s, generation) {
                self.shared.log(format!("error: {e}"));
                self.shared.set_status(Status::Error(e));
                self.scope = None;
                self.last_search = Some(Instant::now());
            }
            return;
        }

        if s.source == SourcePref::Scope {
            thread::sleep(Duration::from_millis(100));
            return;
        }
        if !matches!(*self.shared.status.lock().unwrap(), Status::Error(_) | Status::NeedFirmware(_)) {
            self.shared.set_status(Status::Demo);
        }
        self.demo_step(&s);
    }

    fn try_connect(&mut self) {
        if self.last_search.is_some_and(|t| t.elapsed() < Duration::from_millis(1500)) {
            return;
        }
        self.last_search = Some(Instant::now());
        let Some(info) = vds1022::find() else {
            self.need_firmware = None;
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
        match self.open_scope(info, override_file.as_deref()) {
            Ok(Opened::Ready(d)) => {
                let info = format!("VDS1022 · {} · board {}", d.dev.serial, d.dev.version);
                self.shared.log(format!("ready: {info}"));
                self.shared.set_status(Status::Connected(info));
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
                self.shared.set_status(Status::Error(e));
                self.need_firmware = None;
            }
        }
        self.ctx.request_repaint();
    }

    fn open_scope(&self, info: nusb::DeviceInfo, override_file: Option<&Path>) -> Result<Opened, String> {
        let sh = self.shared.clone();
        let mut d = Vds1022::open(info, Box::new(move |l| sh.log(l)))?;
        d.read_flash()?;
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

    fn publish(&mut self, frame: Frame) {
        // A single shot with averaging stops once the average is complete.
        let triggered = frame.triggered;
        let mode = frame.settings.trigger.mode;
        let complete = frame.settings.average <= 1 || self.averager.len() >= frame.settings.average as usize;
        *self.shared.latest.lock().unwrap() = Some(Arc::new(frame));
        self.shared.frames.fetch_add(1, Ordering::Relaxed);
        let s = self.shared.settings.lock().unwrap();
        // A forced capture ends a single shot too, however far the average got.
        let done = (triggered && complete) || self.forcing;
        self.forcing = false;
        // Single may have been chosen while this capture was on its way: only one made
        // in that mode ends it.
        let single = [s.trigger.mode, mode] == [TrigMode::Single; 2];
        if done && single {
            self.shared.single_done.store(true, Ordering::Relaxed);
        }
        drop(s);
        self.ctx.request_repaint();
    }

    /// Build a frame from raw volts: filter, align on the software trigger, average.
    fn make_frame(
        &mut self,
        s: &Settings,
        mut ch: [Option<Vec<f32>>; 2],
        expected: f64,
        source: SourceKind,
    ) -> Option<Frame> {
        let dt = 1.0 / s.sample_rate();
        let mut unprocessed: [Option<Vec<f32>>; 2] = [None, None];
        low_pass(s, dt, &mut ch, &mut unprocessed);
        let t = &s.trigger;
        let cross = ch[t.source].as_ref().and_then(|d| find_trigger(d, s, dt, expected));
        // Only accept a crossing close to where the trigger should be. A forced
        // capture did not wait for one, so it is shown as it came.
        let cross = cross.filter(|x| !self.forcing && (x - expected).abs() <= trigger_window(s));
        // In Normal and Single mode the scope hands out only what it triggered on. A
        // pulse can be too short for the samples to show: then take its word.
        let trusted = cross.is_none()
            && t.kind != TrigKind::Edge
            && t.mode != TrigMode::Auto
            && source == SourceKind::Scope
            && !self.forcing;
        let triggered = cross.is_some() || trusted;
        if !triggered && !self.forcing && t.mode != TrigMode::Auto {
            return None;
        }
        let mut c = cross.unwrap_or(expected);
        if s.average > 1 && cross.is_some() {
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
            ch = self.averager.add(ch, s.average as usize);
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
            settings: *s,
            unprocessed,
            overload: [false; 2],
        })
    }

    /// The moving trace of roll mode, made of the newest samples: the last of them
    /// sits at the right edge of the screen.
    fn roll_frame(&mut self, s: &Settings, mut ch: [Option<Vec<f32>>; 2], source: SourceKind) -> Option<Frame> {
        let dt = 1.0 / s.sample_rate();
        let len = ch.iter().flatten().map(Vec::len).max()?;
        if len < 2 {
            return None;
        }
        let mut unprocessed: [Option<Vec<f32>>; 2] = [None, None];
        low_pass(s, dt, &mut ch, &mut unprocessed);
        self.seq += 1;
        Some(Frame {
            dt,
            t0: s.t_right() - (len - 1) as f64 * dt,
            ch,
            hw_freq: [None, None],
            triggered: false,
            rolling: true,
            source,
            seq: self.seq,
            settings: *s,
            unprocessed,
            overload: [false; 2],
        })
    }

    fn demo_roll_step(&mut self, s: &Settings) {
        let key = RollKey::of(s);
        if self.roll.as_ref().is_none_or(|r| r.key != key) {
            self.roll = Some(Roll::new(s));
        }
        let (taken, _) = self.roll.as_ref().unwrap().progress(s);
        let len = taken.min(ROLL_SAMPLES as u64);
        let [a, b] = self.demo.roll(s, taken - len, len as usize);
        let ch = [s.ch[0].on.then_some(a), s.ch[1].on.then_some(b)];
        if let Some(f) = self.roll_frame(s, ch, SourceKind::Demo) {
            self.publish(f);
        }
        thread::sleep(roll_pause(s));
    }

    fn demo_step(&mut self, s: &Settings) {
        if s.roll() {
            self.shared.waiting.store(false, Ordering::Relaxed);
            return self.demo_roll_step(s);
        }
        let start = Instant::now();
        let n = s.screen_samples();
        let raw = self.demo.capture(s, n * 2 + 64);
        let [a, b] = raw;
        let ch = [s.ch[0].on.then_some(a), s.ch[1].on.then_some(b)];
        let expected = n as f64 * 0.5 + s.hpos * n as f64;
        match self.make_frame(s, ch, expected, SourceKind::Demo) {
            Some(f) => {
                self.shared.waiting.store(false, Ordering::Relaxed);
                self.publish(f);
            }
            None => self.shared.waiting.store(true, Ordering::Relaxed),
        }
        // Pace like a real capture: at least the acquisition time, ~40 fps max.
        let capture_time = Duration::from_secs_f64((HDIVS * s.tdiv()).min(2.0));
        let wait = capture_time.max(Duration::from_millis(25));
        if let Some(rest) = wait.checked_sub(start.elapsed()) {
            thread::sleep(rest);
        }
    }

    fn scope_roll_step(&mut self, s: &Settings, generation: u64) -> Result<(), String> {
        let d = self.scope.as_mut().unwrap();
        // Setting the scope up again would disturb the trace: only when it has to be.
        let key = RollKey::of(s);
        if self.scope_gen == 0 || self.roll.as_ref().is_none_or(|r| r.key != key) {
            d.verbose = true;
            d.configure(s)?;
            self.roll = Some(Roll::new(s));
        }
        self.scope_gen = generation;
        d.verbose = self.shared.frames.load(Ordering::Relaxed) < 3;
        // Counted before the samples are fetched, so none older than the trace get in.
        let (taken, _) = self.roll.as_ref().unwrap().progress(s);
        let len = taken.min(ROLL_SAMPLES as u64) as usize;
        let Some(raw) = d.get_data([s.ch[0].on, s.ch[1].on])? else {
            thread::sleep(Duration::from_millis(10));
            return Ok(());
        };
        let ch = std::array::from_fn(|c| {
            let samples = &raw[c].as_ref()?.samples;
            Some(to_values(s, c, &samples[samples.len() - len..]))
        });
        if let Some(f) = self.roll_frame(s, ch, SourceKind::Scope) {
            self.publish(f);
        }
        thread::sleep(roll_pause(s));
        Ok(())
    }

    fn scope_step(&mut self, s: &Settings, generation: u64) -> Result<(), String> {
        if s.roll() {
            self.shared.waiting.store(false, Ordering::Relaxed);
            return self.scope_roll_step(s, generation);
        }
        let d = self.scope.as_mut().unwrap();
        if self.scope_gen != generation {
            d.verbose = true;
            d.configure(s)?;
            self.scope_gen = generation;
            // Configuring re-arms the trigger and would drop an earlier force.
            self.send_force = true;
        }
        // Log the first few polls in full, then stay quiet.
        d.verbose = self.shared.frames.load(Ordering::Relaxed) < 3;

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
                thread::sleep(Duration::from_millis(10));
                return Ok(());
            }
        }
        let Some(raw) = d.get_data([s.ch[0].on, s.ch[1].on])? else {
            thread::sleep(Duration::from_millis(10));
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
        match self.make_frame(s, ch, expected, SourceKind::Scope) {
            Some(mut f) => {
                f.hw_freq = hw_freq;
                self.shared.waiting.store(false, Ordering::Relaxed);
                self.publish(f);
            }
            None => self.shared.waiting.store(true, Ordering::Relaxed),
        }
        // ~40 frames per second at most.
        thread::sleep(Duration::from_millis(15));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{MathOp, nearest_tdiv};

    fn pulses() -> Vec<f32> {
        // Rising crossings of 0.5 at 9.5, 29.5, 49.5.
        (0..60).map(|i| if i % 20 >= 10 { 1.0 } else { 0.0 }).collect()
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
            let [a, b] = r.demo.capture(&s, n * 2 + 64);
            let old = r.make_frame(&s, [Some(a), Some(b)], n as f64 * 0.5, SourceKind::Demo).unwrap();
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
        assert!(r.roll_frame(&s, [Some(vec![0.0]), None], SourceKind::Demo).is_none());
        let f = r.roll_frame(&s, [Some(vec![0.0; 100]), Some(vec![0.0; 100])], SourceKind::Demo).unwrap();
        assert!(f.rolling && !f.triggered);
        assert!((f.t0 + 99.0 * f.dt - s.t_right()).abs() < 1e-9);
    }

    #[test]
    fn only_changes_to_the_samples_start_a_rolling_trace_again() {
        let s = slow(TrigMode::Auto);
        let mut other = s;
        (other.hpos, other.trigger.level, other.trigger.mode) = (0.7, 2.0, TrigMode::Normal);
        (other.ch[0].probe, other.ch[0].low_pass) = (10, 100.0);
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
            let [a, b] = r.demo.capture(&s, n * 2 + 64);
            last = r.make_frame(&s, [Some(a), Some(b)], n as f64 * 0.5, SourceKind::Demo).or(last);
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
            let f = r.make_frame(&s, [Some(d), None], 500.0, SourceKind::Demo).unwrap();
            let d = f.ch[0].as_ref().unwrap();
            let x = -f.t0 / f.dt;
            let (i, frac) = (x as usize, x.fract() as f32);
            let at_trigger = d[i] + (d[i + 1] - d[i]) * frac;
            assert!((at_trigger - 0.5).abs() < 1e-3, "{at_trigger}");
            // The slope survives: still 1/20 per sample.
            assert!((d[505] - d[495] - 0.5).abs() < 0.01, "{}", d[505] - d[495]);
        }
    }
}
