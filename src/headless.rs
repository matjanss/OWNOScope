//! Checks that run without the window, through the same capture thread the app uses.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::acquisition::Corrections;
use crate::acquisition::{CalState, Command, Core, Event, Frame, RecordState, SourceKind, Status};
use crate::analysis;
use crate::autoset::{AutoSet, Step};
use crate::measure::{DelaySettings, Metric};
use crate::selftest::{self, SelfTest};
use crate::server::Server;
use crate::settings::{MathOp, Settings, SourcePref, fmt_knob, fmt_si};

/// The capture thread without a window.
pub struct Session {
    pub core: Core,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Session {
    pub fn start(settings: Settings) -> Session {
        let core = Core::new(settings, None);
        let thread = core.spawn();
        Session { core, thread: Some(thread) }
    }

    /// Take probe corrections out of the captures from now on.
    pub fn correct(&self, corrections: &Corrections) {
        self.core.send(Command::Corrections(corrections.clone()));
    }

    /// Record every sample to a file for `seconds`, and say what was written.
    pub fn record(&self, s: &Settings, path: PathBuf, seconds: f64) -> Result<String, String> {
        // Once captures arrive, the scope or the demo signal is what it will be.
        self.next(s, 0, Duration::from_secs(15))?.ok_or("no capture arrived")?;
        self.core.send(Command::Record(RecordState::Start(path, Some(seconds))));
        let began = Instant::now();
        loop {
            match &self.core.record() {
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
        self.core.send(Command::Load(s));
    }

    pub fn latest(&self) -> Option<Arc<Frame>> {
        self.core.latest()
    }

    /// Number of the newest capture, to ask for later ones.
    pub fn seq(&self) -> u64 {
        self.latest().map_or(0, |f| f.seq)
    }

    /// An error where waiting for the scope is no use.
    pub fn trouble(&self) -> Result<(), String> {
        match self.core.status() {
            Status::Error(e) => Err(e),
            Status::NeedFirmware(_) => Err("the scope needs its FPGA firmware: run --probe --download-firmware".into()),
            _ => Ok(()),
        }
    }

    /// These settings as the core has them for the scope that is open: what it has not
    /// got has become the nearest it has.
    pub fn on_scope(&self, s: &Settings) -> Settings {
        let mut s = Settings { limits: self.core.limits(), ..*s };
        s.fit();
        s
    }

    /// The same, once a scope has been opened.
    fn opened(&self, s: &Settings) -> Result<Settings, String> {
        let waiting = Instant::now();
        while !self.core.limits().known() {
            self.trouble()?;
            if waiting.elapsed() > Duration::from_secs(15) {
                return Err("no scope was opened".into());
            }
            std::thread::sleep(Duration::from_millis(3));
        }
        Ok(self.on_scope(s))
    }

    /// The first capture newer than `after` that was made with these settings.
    /// `Ok(None)` if none came in time.
    pub fn next(&self, s: &Settings, after: u64, timeout: Duration) -> Result<Option<Arc<Frame>>, String> {
        let waiting = Instant::now();
        let source = if s.source == SourcePref::Demo { SourceKind::Demo } else { SourceKind::Scope };
        loop {
            self.trouble()?;
            if let Some(f) = self.latest()
                && f.seq > after
                && f.source == source
                && f.settings == self.on_scope(s)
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
        let mut test = SelfTest::start(self.opened(&from)?, start.elapsed());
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
        let mut auto = AutoSet::start(self.opened(&from)?, start.elapsed());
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
        self.core.send(Command::Quit);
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
        t.source.index() + 1,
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
    let server = Server::start(session.core.clone(), port, network)?;
    println!("listening on {} (end with Ctrl+C)", server.address);
    if network {
        println!("anyone on this network can set the scope and read its captures: there is no password");
    }
    // What happens to the scope, as the window's device log shows it.
    let (tell, told) = std::sync::mpsc::channel();
    let events = session.core.subscribe(move |e| {
        if matches!(e, Event::Log(_)) {
            let _ = tell.send(());
        }
    });
    for line in session.core.log_lines().read().iter() {
        eprintln!("{line}");
    }
    loop {
        for e in events.events() {
            if let Event::Log(line) = e {
                eprintln!("{line}");
            }
        }
        let _ = told.recv();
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
        match &session.core.status() {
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
    session.core.send(Command::Calibrate(wanted));
    let (mut shown, mut tenth) = (0, -1);
    loop {
        // The tables and the like, as they are logged.
        let state = session.core.calibration();
        let log = session.core.log_lines().read();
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
    s.ch[0].volts_per_div = 2.0;
    s.ch[0].offset_div = -1.0;
    s.trigger.level = 2.5;
    s.hpos = 0.5;
    let core = Core::new(s, None);
    let thread = core.spawn();
    println!("time/div  triggered   edge position in samples: mean  (min .. max)");
    let result = (|| {
        for tdiv in crate::settings::TDIV.into_iter().filter(|&t| t <= 2e-3) {
            s.time_per_div = tdiv;
            core.send(Command::Load(s));
            std::thread::sleep(Duration::from_millis(300) + Duration::from_secs_f64(20.0 * s.tdiv()));
            let (mut seen, mut count, mut hits) = (0, 0, Vec::new());
            let start = Instant::now();
            while count < 40 && start.elapsed() < Duration::from_secs(5) {
                if let Status::Error(e) = &core.status() {
                    return Err(e.clone());
                }
                if let Some(f) = core.latest()
                    && f.seq != seen
                    && f.settings == s
                {
                    seen = f.seq;
                    count += 1;
                    if f.triggered {
                        // Where the hardware put the edge, against where it belongs.
                        let expected = crate::vds1022::trigger_place(s.hpos);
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
    core.send(Command::Quit);
    let _ = thread.join();
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use ownoscope_instruments::mock_scpi::{self, server};

    /// On a scope that is not the VDS1022: captures of settings it has not got arrive,
    /// and auto set ends on its own ranges.
    #[test]
    fn another_scope_is_set_by_what_it_has() {
        let mock = server::MockScpiScope::start(server::Options::default()).unwrap();
        let source = SourcePref::parse(&format!("scpi:tcp:127.0.0.1:{}", mock.tcp)).unwrap();
        let mut s =
            Settings { source, time_per_div: 10.0, acquire: crate::settings::Acquire::Peak, ..Settings::default() };
        s.trigger.kind = crate::settings::TrigKind::Slope;
        let session = Session::start(s);
        let f = session.next(&s, 0, Duration::from_secs(20)).unwrap().expect("a capture");
        assert_eq!(f.settings.tdiv(), 0.1);
        let (found, _) = session.auto_set(s, &|_| {}).unwrap();
        let has = mock_scpi::capabilities();
        assert!(found.ch.iter().all(|c| has.volts_per_div.contains(&c.volts_per_div)), "{found:?}");
        // 1 kHz of 2 V and 10 kHz of 0.36 V, which share the screen.
        assert!((0.5..=1.0).contains(&found.ch[0].volts_per_div) && found.tdiv() <= 500e-6, "{found:?}");
    }
}
