//! Sessions of the capture thread on the real scope, recorded with everything that
//! went over USB and when (`tests/data/sessions/*.bin.gz`), and played back on a
//! stepping clock. What comes out (every frame shown, the timeline, a recording's
//! file) is written down in `tests/data/sessions/*.txt`: the layered rebuild must
//! leave it as it is, and send the same commands at the same steps. As without a
//! window, a single shot is stopped by `scpi::mind_single` after the step that ends it.
//!
//! To record them anew, with the generator wired as in CLAUDE.md:
//! `OWNOSCOPE_RECORD=1 cargo test --release record_sessions -- --ignored --test-threads=1`
//! (`OWNOSCOPE_SESSION=<name>` for one). After a deliberate change of what comes out,
//! `OWNOSCOPE_BLESS=1 cargo test sessions` writes the summaries anew: look at their
//! diff before committing them.

use std::fmt::Write as _;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::*;
use crate::settings::{Acquire, nearest_tdiv};
use crate::vds1022::blocks::{anonymize, data, open_recorded, recording_wanted};
use ownoscope_instruments::clock::Stepping;
use ownoscope_instruments::driver::{Env, MemoryStore, Opening};
use ownoscope_instruments::link::Link;
use ownoscope_instruments::link::fake::{self, Exchange, Recorder, Replay, Replayed, Tape};
use ownoscope_instruments::owon_vds::device;
use ownoscope_instruments::scope::Scope;

struct Session {
    name: &'static str,
    /// What the generator puts out.
    signal: &'static [&'static str],
    settings: Settings,
    scrollback: bool,
    /// Record every sample for so many seconds, from the start.
    record: Option<f64>,
    seconds: f64,
    /// A change of the settings halfway through.
    change: Option<fn(&mut Settings)>,
}

fn base(tdiv: f64, mode: TrigMode) -> Settings {
    let mut s = Settings { tdiv_idx: nearest_tdiv(tdiv), source: SourcePref::Scope, ..Settings::default() };
    s.trigger.mode = mode;
    s.ch[1].offset_div = -1.0;
    s
}

fn sessions() -> Vec<Session> {
    let one = |name, signal, settings, seconds| Session {
        name,
        signal,
        settings,
        scrollback: false,
        record: None,
        seconds,
        change: None,
    };
    let squares: &[&str] = &["square 1 1000", "square 2 250 duty=25"];
    let slow: &[&str] = &["square 1 2", "square 2 0.5 duty=25"];
    let mut v = vec![
        Session {
            change: Some(|s| (s.trigger.level, s.trigger.slope) = (2.5, Slope::Falling)),
            ..one("normal", squares, base(200e-6, TrigMode::Normal), 1.2)
        },
        one("single", squares, base(1e-3, TrigMode::Single), 0.6),
        one("auto fast", &["square 1 100000", "square 2 20000"], base(5e-6, TrigMode::Auto), 0.6),
        Session {
            change: Some(|s| s.trigger.kind = TrigKind::Pulse),
            ..one("normal pulse", squares, base(500e-6, TrigMode::Normal), 0.8)
        },
        one("roll", slow, base(0.5, TrigMode::Auto), 3.0),
        Session {
            settings: Settings { acquire: Acquire::Peak, hpos: 0.5, ..base(0.5, TrigMode::Normal) },
            ..one("roll normal peak", slow, base(0.5, TrigMode::Normal), 6.0)
        },
        Session { scrollback: true, ..one("scrollback", &["square 1 1000"], base(5e-3, TrigMode::Auto), 0.6) },
        Session {
            scrollback: true,
            change: Some(|s| s.hpos = 0.5),
            ..one("scrollback normal", &["square 1 50", "square 2 20"], base(50e-3, TrigMode::Normal), 1.5)
        },
        Session { record: Some(0.4), ..one("recording", &["square 1 50"], base(20e-3, TrigMode::Auto), 0.8) },
    ];
    // Two channels of fast squares do not compress well: one is enough there.
    for s in &mut v {
        if s.name.starts_with("scrollback") && s.signal.len() == 1 || s.name == "recording" {
            s.settings.ch[1].on = false;
        }
    }
    v
}

fn file(name: &str, extension: &str) -> PathBuf {
    data(&format!("sessions/{}.{extension}", name.replace(' ', "-")))
}

/// When a session's recording was made, and the steps it took.
#[derive(Serialize, Deserialize)]
struct Header {
    unix_start: f64,
    steps: u64,
    /// The step before which the settings were changed.
    changed_at: Option<u64>,
}

/// The VDS1022 opened through its driver on this link, with its FPGA loaded and the
/// factory's calibration.
fn open(link: Box<dyn Link>, clock: Arc<dyn Clock>) -> Box<dyn Scope> {
    let env = Env { log: Box::new(|_| {}), store: Box::new(MemoryStore::default()), clock };
    match device::open_link(link, env).unwrap() {
        Opening::Ready(scope) => scope,
        other => panic!("the recording begins with the FPGA loaded: {other:?}"),
    }
}

/// The real scope, opened through a recorder from the start.
fn open_taped(clock: Arc<dyn Clock>) -> (Box<dyn Scope>, Arc<Mutex<Tape>>) {
    let usb = usb::Link::open(vds1022::find().expect("no scope on USB")).expect("open the scope");
    let recorder = Recorder::new(Box::new(usb), clock.clone());
    let tape = recorder.tape.clone();
    (open(Box::new(recorder), clock), tape)
}

/// The same on a recording.
fn open_replayed(exchanges: Vec<Exchange>, clock: Arc<Stepping>) -> (Box<dyn Scope>, Arc<Mutex<Replayed>>) {
    let replay = Replay::new(exchanges, clock.clone(), 512);
    let state = replay.state.clone();
    (open(Box::new(replay), clock), state)
}

/// The capture thread with a scope that is open already, as these sessions set it up.
fn runner(session: &Session, clock: Arc<dyn Clock>, d: Box<dyn Scope>, record_to: &Path) -> (Arc<Shared>, Runner) {
    let shared = Shared::new(session.settings, None);
    shared.scrollback.store(session.scrollback, Ordering::Relaxed);
    if let Some(seconds) = session.record {
        *shared.record.lock().unwrap() = RecordState::Start(record_to.to_path_buf(), Some(seconds));
    }
    let mut r = Runner::with_clock(shared.clone(), egui::Context::default(), clock);
    r.session.scope = Some(d);
    shared.set_status(Status::Connected("recorded".into()));
    (shared, r)
}

fn change(shared: &Shared, f: fn(&mut Settings)) {
    f(&mut shared.settings.lock().unwrap());
    shared.generation.fetch_add(1, Ordering::Release);
}

#[test]
#[ignore]
fn record_sessions() {
    if !recording_wanted() {
        eprintln!("set OWNOSCOPE_RECORD=1 to record from the scope");
        return;
    }
    let only = std::env::var("OWNOSCOPE_SESSION").ok();
    let port = crate::generator::find_port().unwrap();
    let mut generator = crate::generator::Generator::open(&port).unwrap();
    let clock = clock::system();
    // Once to load the FPGA if it has to be, so that no upload is recorded.
    drop(open_recorded(clock.clone()));
    for session in sessions().iter().filter(|s| only.as_ref().is_none_or(|o| o == s.name)) {
        for c in ["off", "clear"].iter().chain(session.signal) {
            generator.command(c).unwrap();
        }
        clock.sleep(Duration::from_millis(100));
        let unix_start = clock.unix();
        let (d, tape) = open_taped(clock.clone());
        let csv = std::env::temp_dir().join(format!("ownoscope-session-{}.csv", std::process::id()));
        let (shared, mut r) = runner(session, clock.clone(), d, &csv);
        let start = clock.now();
        let (mut steps, mut changed_at) = (0, None);
        while clock.since(start).as_secs_f64() < session.seconds {
            if let Some(f) = session.change
                && changed_at.is_none()
                && clock.since(start).as_secs_f64() >= session.seconds / 2.0
            {
                change(&shared, f);
                changed_at = Some(steps);
            }
            r.step();
            crate::scpi::mind_single(&shared, &r.engine.ctx);
            steps += 1;
        }
        // Before the scope is let go of, which is not a step.
        let mut exchanges = std::mem::take(&mut tape.lock().unwrap().exchanges);
        let _ = std::fs::remove_file(&csv);
        anonymize(&mut exchanges);
        let header = Header { unix_start, steps, changed_at };
        fake::save(&file(session.name, "bin.gz"), &serde_json::to_string(&header).unwrap(), &exchanges).unwrap();
        let log = shared.log.lock().unwrap();
        let errors: Vec<_> = log.iter().filter(|l| l.contains("error")).collect();
        assert!(errors.is_empty(), "{}: {errors:?}", session.name);
        eprintln!(
            "{}: {steps} steps, {} exchanges, {} frames",
            session.name,
            exchanges.len(),
            shared.frames.load(Ordering::Relaxed)
        );
    }
}

/// A short checksum of samples, to the tenth of a millivolt.
fn sum(d: &[f32]) -> String {
    let h = d.iter().fold(0xcbf29ce484222325u64, |h, &v| {
        let q = if v.is_finite() { (v as f64 * 1e4).round() as i64 } else { i64::MIN };
        (h ^ q as u64).wrapping_mul(0x100000001b3)
    });
    format!("{:08x}", h >> 32)
}

/// Play a session back and write down what came out.
fn replay(session: &Session) -> String {
    let (header, exchanges) = fake::load(&file(session.name, "bin.gz")).unwrap();
    let header: Header = serde_json::from_str(&header).unwrap();
    let total = exchanges.len();
    let clock = Stepping::new(header.unix_start);
    let (d, state) = open_replayed(exchanges, clock.clone());
    let csv = std::env::temp_dir().join(format!(
        "ownoscope-replay-{}-{}.csv",
        session.name.replace(' ', "-"),
        std::process::id()
    ));
    let (shared, mut r) = runner(session, clock.clone(), d, &csv);
    let mut out = String::new();
    let mut frames = 0;
    for step in 0..header.steps {
        if let Some(f) = session.change.filter(|_| header.changed_at == Some(step)) {
            change(&shared, f);
            let _ = writeln!(out, "step {step}: settings changed");
        }
        r.step();
        crate::scpi::mind_single(&shared, &r.engine.ctx);
        if let Some(why) = &state.lock().unwrap().diverged {
            panic!("{}: at step {step} the capture thread {why}", session.name);
        }
        let now = shared.frames.load(Ordering::Relaxed);
        if now != frames {
            let f = shared.latest.lock().unwrap().clone().unwrap();
            let channels: Vec<String> = f.ch.iter().flatten().map(|d| format!("{} {}", d.len(), sum(d))).collect();
            let _ = writeln!(
                out,
                "step {step} @{:.4}: {} frame {}{}{} t0 {:.4e} dt {:.3e} at +{:.4} [{}]{}",
                clock.passed().as_secs_f64(),
                now - frames,
                f.seq,
                if f.triggered { " triggered" } else { "" },
                if f.rolling { " rolling" } else { "" },
                f.t0,
                f.dt,
                f.time - header.unix_start,
                channels.join(", "),
                f.hw_freq.iter().flatten().map(|h| format!(" {h:.1} Hz")).collect::<String>(),
            );
            frames = now;
        }
    }
    let state = state.lock().unwrap();
    assert_eq!(state.used, total, "{}: the recording was not played back to its end", session.name);
    let _ = writeln!(out, "after {} steps, {:.4} s:", header.steps, clock.passed().as_secs_f64());
    let _ = writeln!(
        out,
        "waiting {}, single done {}",
        shared.waiting.load(Ordering::Relaxed),
        shared.single_done.load(Ordering::Relaxed)
    );
    let timeline = shared.timeline.lock().unwrap();
    if let Some((a, b)) = timeline.span() {
        let _ = writeln!(out, "timeline from +{:.4} to +{:.4}", a - header.unix_start, b - header.unix_start);
        for c in 0..2 {
            let columns = timeline.envelope(c, a, b, 20);
            let text: Vec<String> =
                columns.iter().map(|e| e.map_or("-".into(), |(lo, hi)| format!("{lo:.2}..{hi:.2}"))).collect();
            let _ = writeln!(out, "  CH{} {}", c + 1, text.join(" "));
        }
    }
    for m in timeline.marks() {
        let _ = writeln!(
            out,
            "mark {} at +{:.4}, {} samples, t0 {:.4e}{}",
            m.seq,
            m.start - header.unix_start,
            m.len,
            m.t0,
            if m.triggered { " triggered" } else { "" }
        );
    }
    drop(timeline);
    let record = shared.record.lock().unwrap().clone();
    if session.record.is_some() {
        let text = std::fs::read_to_string(&csv).unwrap_or_default();
        let _ = std::fs::remove_file(&csv);
        let values: Vec<f32> =
            text.lines().skip(1).flat_map(|l| l.split(',').map(|x| x.parse::<f32>().unwrap_or(f32::NAN))).collect();
        let lines = text.lines().count();
        let shown = match &record {
            RecordState::Done(t) => format!("done: {}", t.split(" written").next().unwrap_or(t)),
            other => format!("{other:?}"),
        };
        let _ = writeln!(out, "recording {shown}; file of {lines} lines, {}", sum(&values));
    }
    out
}

#[test]
fn sessions_play_back_as_they_were() {
    let bless = std::env::var_os("OWNOSCOPE_BLESS").is_some();
    let mut differ = Vec::new();
    for session in sessions() {
        let now = replay(&session);
        let path = file(session.name, "txt");
        if bless {
            std::fs::write(&path, &now).unwrap();
            continue;
        }
        let before = std::fs::read_to_string(&path).unwrap_or_default();
        if now != before {
            let new = path.with_extension("txt.new");
            std::fs::write(&new, &now).unwrap();
            let at = before.lines().zip(now.lines()).position(|(a, b)| a != b);
            differ.push(format!("{}: from line {} on, see {}", session.name, at.map_or(0, |a| a + 1), new.display()));
        }
    }
    assert!(differ.is_empty(), "what comes out differs: {differ:#?}");
}
