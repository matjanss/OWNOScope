//! Checks that run without the window, through the same capture thread the app uses.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use crate::acquisition::Corrections;
use crate::acquisition::{self, CalState, Frame, RecordState, Shared, SourceKind, Status};
use crate::analysis;
use crate::autoset::{AutoSet, Step};
use crate::measure::{DelaySettings, Metric};
use crate::selftest::{self, SelfTest};
use crate::server::Server;
use crate::settings::{MathOp, Settings, SourcePref, fmt_knob, fmt_si};

/// The capture thread without a window.
pub struct Session {
    pub shared: Arc<Shared>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Session {
    pub fn start(settings: Settings) -> Session {
        let shared = Shared::new(settings, None);
        let thread = acquisition::spawn(shared.clone(), egui::Context::default());
        Session { shared, thread: Some(thread) }
    }

    /// Take probe corrections out of the captures from now on.
    pub fn correct(&self, corrections: &Corrections) {
        *self.shared.corrections.lock().unwrap() = corrections.clone();
        self.shared.generation.fetch_add(1, Ordering::Release);
    }

    /// Record every sample to a file for `seconds`, and say what was written.
    pub fn record(&self, s: &Settings, path: PathBuf, seconds: f64) -> Result<String, String> {
        // Once captures arrive, the scope or the demo signal is what it will be.
        self.next(s, 0, Duration::from_secs(15))?.ok_or("no capture arrived")?;
        *self.shared.record.lock().unwrap() = RecordState::Start(path, Some(seconds));
        let began = Instant::now();
        loop {
            match &*self.shared.record.lock().unwrap() {
                RecordState::Done(text) => return Ok(text.clone()),
                RecordState::Failed(e) => return Err(e.clone()),
                _ => {}
            }
            if began.elapsed() > Duration::from_secs_f64(seconds + 20.0) {
                return Err("the recording did not end".into());
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    pub fn push(&self, s: Settings) {
        self.shared.single_done.store(false, Ordering::Relaxed);
        *self.shared.settings.lock().unwrap() = s;
        self.shared.generation.fetch_add(1, Ordering::Release);
    }

    pub fn latest(&self) -> Option<Arc<Frame>> {
        self.shared.latest.lock().unwrap().clone()
    }

    /// Number of the newest capture, to ask for later ones.
    pub fn seq(&self) -> u64 {
        self.latest().map_or(0, |f| f.seq)
    }

    /// The first capture newer than `after` that was made with these settings.
    /// `Ok(None)` if none came in time.
    pub fn next(&self, s: &Settings, after: u64, timeout: Duration) -> Result<Option<Arc<Frame>>, String> {
        let waiting = Instant::now();
        let source = if s.source == SourcePref::Demo { SourceKind::Demo } else { SourceKind::Scope };
        loop {
            match &*self.shared.status.lock().unwrap() {
                Status::Error(e) => return Err(e.clone()),
                Status::NeedFirmware(_) => {
                    return Err("the scope needs its FPGA firmware: run --probe --download-firmware".into());
                }
                _ => {}
            }
            if let Some(f) = self.latest()
                && f.seq > after
                && f.source == source
                && f.settings == *s
            {
                return Ok(Some(f));
            }
            if waiting.elapsed() > timeout {
                return Ok(None);
            }
            std::thread::sleep(Duration::from_millis(3));
        }
    }

    /// Run the self-test; `progress` hears how far it is. The settings from before
    /// are in use again afterwards.
    pub fn self_test(&self, from: Settings, progress: &dyn Fn(f32)) -> Result<selftest::Report, String> {
        let start = Instant::now();
        let mut test = SelfTest::start(from, Duration::ZERO);
        let mut wanted = test.wanted;
        let mut seen = self.seq();
        self.push(wanted);
        loop {
            let f = self.next(&wanted, seen, Duration::from_secs(10))?.ok_or("no captures arrived")?;
            seen = f.seq;
            match test.frame(&f, start.elapsed()) {
                selftest::Step::Wait => {}
                selftest::Step::Apply(s) => {
                    progress(test.progress());
                    wanted = s;
                    self.push(s);
                }
                selftest::Step::Done(s, report) => {
                    self.push(s);
                    return Ok(report);
                }
            }
        }
    }

    /// Run auto set from some settings, as the button in the window does. Returns the
    /// settings it ends with and what it reports; they are in use afterwards.
    pub fn auto_set(&self, from: Settings, progress: &dyn Fn(Settings)) -> Result<(Settings, String), String> {
        let start = Instant::now();
        let mut auto = AutoSet::start(from, Duration::ZERO);
        let mut wanted = auto.wanted;
        // Only captures made from now on say anything.
        let mut seen = self.seq();
        self.push(wanted);
        loop {
            let f = self.next(&wanted, seen, Duration::from_secs(15))?.ok_or("no captures arrived")?;
            seen = f.seq;
            if start.elapsed() > auto.deadline() {
                return Err("auto set gave up".into());
            }
            match auto.frame(&f, start.elapsed()) {
                Step::Wait => {}
                Step::Apply(s) => {
                    progress(s);
                    wanted = s;
                    self.push(s);
                }
                Step::Done(s, text) => {
                    self.push(s);
                    return Ok((s, text));
                }
            }
        }
    }
}

impl Drop for Session {
    /// Wait for the capture thread, so it can stop the scope.
    fn drop(&mut self) {
        self.shared.quit.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Run auto set on the scope (or the demo signal) and print what it settles on.
pub fn autoset(demo: bool) -> Result<(), String> {
    let source = if demo { SourcePref::Demo } else { SourcePref::Scope };
    let from = Settings { source, ..Settings::default() };
    let session = Session::start(from);
    let start = Instant::now();
    let (settings, text) = session.auto_set(from, &|s| println!("  looking at {}/div", fmt_knob(s.tdiv(), "s")))?;
    println!("{text} ({:.1} s)", start.elapsed().as_secs_f64());
    // Let a capture with the final settings come in, then show its readings.
    std::thread::sleep(Duration::from_secs_f64(0.5 + 20.0 * settings.tdiv()));
    let f = session.next(&settings, session.seq(), Duration::from_secs(15))?.ok_or("no captures arrived")?;
    for (c, ch) in settings.ch.iter().enumerate().filter(|(_, ch)| ch.on) {
        println!("CH{}: {}/div, position {:+.2} div", c + 1, fmt_knob(ch.vdiv(), ch.unit()), ch.offset_div);
    }
    let t = settings.trigger;
    println!(
        "time {}/div, trigger CH{} at {}",
        fmt_knob(settings.tdiv(), "s"),
        t.source + 1,
        fmt_si(t.level, settings.ch[t.source].unit())
    );
    let a = analysis::analyze(&f, settings.t_left(), settings.t_right(), &DelaySettings::default(), MathOp::Off);
    println!("triggered: {}", f.triggered);
    for (c, m) in a.meas.iter().enumerate() {
        let Some(m) = m else { continue };
        let readings: Vec<String> = [Metric::Frequency, Metric::Vpp, Metric::Max, Metric::Min, Metric::Duty]
            .iter()
            .filter_map(|r| r.value(m).map(|v| format!("{} {}", r.label(), r.format_in(v, settings.ch[c].unit()))))
            .collect();
        let over = if a.clipped[c] { "  OVERLOAD" } else { "" };
        println!("CH{}: {}{over}", c + 1, readings.join(", "));
    }
    Ok(())
}

/// Listen for remote control with no window, until the program is ended.
pub fn serve(port: u16, network: bool, demo: bool) -> Result<(), String> {
    let source = if demo { SourcePref::Demo } else { SourcePref::Scope };
    let session = Session::start(Settings { source, ..Settings::default() });
    let server = Server::start(session.shared.clone(), egui::Context::default(), port, network)?;
    println!("listening on {} (end with Ctrl+C)", server.address);
    if network {
        println!("anyone on this network can set the scope and read its captures: there is no password");
    }
    // What happens to the scope, as the window's device log shows it.
    let mut shown = 0;
    loop {
        let log = session.shared.log.lock().unwrap();
        // The log drops its oldest lines when full.
        shown = shown.min(log.len());
        log.iter().skip(shown).for_each(|line| eprintln!("{line}"));
        shown = log.len();
        drop(log);
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// Run the self-test and print what it reads; whether it passed.
pub fn selftest(demo: bool) -> Result<bool, String> {
    let source = if demo { SourcePref::Demo } else { SourcePref::Scope };
    let from = Settings { source, ..Settings::default() };
    let session = Session::start(from);
    let report = session.self_test(from, &|_| {})?;
    for row in &report.rows {
        println!("{}", row.text());
    }
    println!("{}", report.verdict());
    Ok(report.passed())
}

/// Calibrate the scope's zero line without the window, or go back to the factory
/// values. Nothing may be connected to the inputs.
pub fn calibrate(wanted: CalState) -> Result<(), String> {
    let session = Session::start(Settings { source: SourcePref::Scope, running: false, ..Settings::default() });
    let started = Instant::now();
    loop {
        match &*session.shared.status.lock().unwrap() {
            Status::Connected(_) => break,
            Status::Error(e) => return Err(e.clone()),
            Status::NeedFirmware(_) => {
                return Err("the scope needs its FPGA firmware: run --probe --download-firmware".into());
            }
            _ => {}
        }
        if started.elapsed() > Duration::from_secs(10) {
            return Err("no scope found".into());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    *session.shared.calibration.lock().unwrap() = wanted;
    let (mut shown, mut tenth) = (0, -1);
    loop {
        // The tables and the like, as they are logged.
        let state = session.shared.calibration.lock().unwrap().clone();
        let log = session.shared.log.lock().unwrap();
        for line in log.iter().skip(shown).filter(|l| ["zero CH", "offset CH", "gain CH"].iter().any(|t| l.contains(t)))
        {
            println!("{line}");
        }
        shown = log.len();
        drop(log);
        match state {
            CalState::Done(text) => {
                println!("{text}");
                return Ok(());
            }
            CalState::Failed(e) => return Err(e),
            CalState::Running(done) if (done * 10.0) as i32 > tenth => {
                tenth = (done * 10.0) as i32;
                println!("{:.0} %", done * 100.0);
            }
            _ => {}
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Trigger on the signal on CH1 at every timebase and report how often the software
/// trigger finds the edge and where it is relative to the trigger point.
pub fn trigger_check() -> Result<(), String> {
    let mut s = Settings { source: SourcePref::Scope, ..Settings::default() };
    s.ch[0].vdiv_idx = 8;
    s.ch[0].offset_div = -1.0;
    s.trigger.level = 2.5;
    s.hpos = 0.5;
    let shared = Shared::new(s, None);
    let thread = acquisition::spawn(shared.clone(), egui::Context::default());
    println!("time/div  triggered   edge position in samples: mean  (min .. max)");
    let result = (|| {
        for tdiv_idx in 0..=crate::settings::nearest_tdiv(2e-3) {
            s.tdiv_idx = tdiv_idx;
            *shared.settings.lock().unwrap() = s;
            shared.generation.fetch_add(1, Ordering::Release);
            std::thread::sleep(Duration::from_millis(300) + Duration::from_secs_f64(20.0 * s.tdiv()));
            let (mut seen, mut count, mut hits) = (0, 0, Vec::new());
            let start = Instant::now();
            while count < 40 && start.elapsed() < Duration::from_secs(5) {
                if let Status::Error(e) = &*shared.status.lock().unwrap() {
                    return Err(e.clone());
                }
                if let Some(f) = shared.latest.lock().unwrap().clone()
                    && f.seq != seen
                    && f.settings == s
                {
                    seen = f.seq;
                    count += 1;
                    if f.triggered {
                        // Where the hardware put the edge, against where it belongs.
                        let expected = crate::vds1022::ADC_LEAD as f64 + s.hpos * crate::vds1022::SAMPLES as f64;
                        hits.push(-f.t0 / f.dt - expected);
                    }
                }
                std::thread::sleep(Duration::from_millis(3));
            }
            let mean = hits.iter().sum::<f64>() / hits.len().max(1) as f64;
            let (lo, hi) = hits.iter().fold((f64::MAX, f64::MIN), |(a, b), &v| (a.min(v), b.max(v)));
            let spread = if hits.is_empty() { String::new() } else { format!("{mean:+8.1}  ({lo:+.1} .. {hi:+.1})") };
            println!("{:>8}  {:>3} of {count:<3}  {spread}", fmt_knob(s.tdiv(), "s"), hits.len());
        }
        Ok(())
    })();
    shared.quit.store(true, Ordering::Relaxed);
    let _ = thread.join();
    result
}
