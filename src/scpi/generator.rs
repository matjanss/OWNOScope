//! `:GENerator`: a signal source driven over remote control, and a Bode sweep made with
//! it. The source is the client's own, opened when it is first needed (`SOURce`), so
//! that a source the window holds is busy here, as one device has one user. Nothing is
//! read from or written to files, calibrations included.

use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use super::{Instrument, Reply, choice, flag, number, switch, value};
use crate::acquisition::{Command, RecordState};
use crate::bode::{self, Point};
use crate::ess::Analysis;
use crate::ess_run::{Outcome, Run, Setup as EssSetup, Step as EssStep};
use crate::settings::{Chan, Pair};
use crate::stimulus::{self, Kind, SOUND_RATE, Shape, Signal, Stimulus, Wave};
use crate::sweep::{Step, Sweep};

/// What the shapes are called in commands, in the order of `SHAPES`.
const SHAPE_WORDS: [&str; 9] = ["SINe", "SQUare", "PULSe", "TRIangle", "RAMP", "RDOWn", "DC", "NOISe", "PINK"];
const SHAPES: [Shape; 9] = [
    Shape::Sine,
    Shape::Square,
    Shape::Pulse,
    Shape::Triangle,
    Shape::RampUp,
    Shape::RampDown,
    Shape::Dc,
    Shape::Noise,
    Shape::PinkNoise,
];
const KIND_WORDS: [&str; 4] = ["TEST", "SIGlent", "JDS6600", "SOUNd"];

/// The source a client has chosen and what it is told to put out.
pub struct Held {
    kind: Kind,
    port: String,
    signal: Signal,
    /// Whether the output is meant to be on.
    on: bool,
    /// The open source, and what it was opened as.
    source: Option<(Kind, String, Worker)>,
    points: Vec<Point>,
    summary: String,
    /// The reference resistor of the last impedance sweep, ohms.
    rref: f64,
    /// What the last exponential sine sweep read.
    ess: Option<Analysis>,
    tones: Option<crate::tones::Analysis>,
}

impl Default for Held {
    fn default() -> Self {
        let kind = Kind::TestGenerator;
        Held {
            kind,
            port: String::new(),
            signal: Signal {
                shape: Shape::Sine,
                level: kind.default_level(),
                ..kind.sweep_signal(1000.0, true, kind.default_level())
            },
            on: false,
            source: None,
            points: Vec::new(),
            summary: String::new(),
            rref: 10.0,
            ess: None,
            tones: None,
        }
    }
}

/// What the thread that owns a source is asked to do (a source need not be `Send`).
enum Job {
    Open(Kind, String),
    Set(Signal),
    /// Play a wave (armed, if the signal has a burst that waits).
    Play(Signal, Wave),
    Off,
    Fire,
}

/// A source on a thread of its own, spoken to one job at a time.
struct Worker {
    jobs: Option<Sender<Job>>,
    answers: Receiver<Result<f64, String>>,
    thread: Option<JoinHandle<()>>,
}

impl Worker {
    fn start() -> Worker {
        let (jobs, inbox) = mpsc::channel::<Job>();
        let (reply, answers) = mpsc::channel();
        let thread = std::thread::spawn(move || {
            let mut source: Option<Box<dyn Stimulus>> = None;
            for job in inbox {
                let answer = match job {
                    Job::Open(kind, port) => {
                        source = None;
                        stimulus::open(kind, &port, false, SOUND_RATE).map(|s| {
                            source = Some(s);
                            0.0
                        })
                    }
                    other => match &mut source {
                        None => Err("no source is open".to_string()),
                        Some(s) => match other {
                            Job::Set(signal) => s.set(&signal),
                            Job::Play(signal, wave) => s.arbitrary(&signal, &wave),
                            Job::Off => s.off().map(|()| 0.0),
                            _ => s.fire().map(|()| 0.0),
                        },
                    },
                };
                if reply.send(answer).is_err() {
                    return;
                }
            }
        });
        Worker { jobs: Some(jobs), answers, thread: Some(thread) }
    }

    fn call(&self, job: Job) -> Result<f64, String> {
        let lost = || "the source's thread has ended".to_string();
        self.jobs.as_ref().ok_or_else(lost)?.send(job).map_err(|_| lost())?;
        self.answers.recv().map_err(|_| lost())?
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.jobs = None;
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Held {
    /// The source, opened as the client chose it.
    fn open(&mut self) -> Result<&Worker, String> {
        if !self.source.as_ref().is_some_and(|(k, p, _)| *k == self.kind && *p == self.port) {
            // The old one goes first: it may hold the port.
            self.source = None;
            let worker = Worker::start();
            worker.call(Job::Open(self.kind, self.port.clone()))?;
            self.source = Some((self.kind, self.port.clone(), worker));
        }
        Ok(self.source.as_ref().map(|s| &s.2).expect("opened above"))
    }

    /// Put out the signal, or silence.
    fn apply(&mut self) -> Result<f64, String> {
        let (on, signal, kind) = (self.on, self.signal, self.kind);
        if !on {
            if let Some((_, _, source)) = &self.source {
                source.call(Job::Off)?;
            }
            return Ok(0.0);
        }
        let (name, range) = kind.level();
        if !range.contains(&signal.level) {
            return Err(format!("{} takes a level from {} to {} {name}", kind.label(), range.start(), range.end()));
        }
        self.open()?.call(Job::Set(signal))
    }
}

impl Instrument {
    /// The commands under `:GENerator`; `path` is what follows it.
    pub(super) fn generator(&mut self, path: &[&str], query: bool, args: &[&str]) -> Result<Option<Reply>, String> {
        let arg = || args.first().copied().ok_or_else(|| "the command needs a value".to_string());
        let g = &mut self.generator;
        let reply = match (path, query) {
            (["SOUR"], true) => {
                let open = g.source.is_some();
                Some(Reply::Text(format!("{},{},{}", g.kind.label(), g.port, if open { "open" } else { "closed" })))
            }
            (["SOUR"], false) => {
                let kind = Kind::ALL[choice(arg()?, &KIND_WORDS)?];
                g.kind = kind;
                g.port = args.get(1).map(|p| p.trim_matches('"').to_string()).unwrap_or_default();
                g.signal.level = kind.default_level();
                g.signal.offset = kind.default_offset();
                if g.on {
                    g.apply()?;
                }
                None
            }
            (["SHAP"], true) => {
                let at = SHAPES.iter().position(|s| *s == g.signal.shape).unwrap_or(0);
                Some(Reply::Text(SHAPE_WORDS[at].chars().filter(|c| !c.is_ascii_lowercase()).collect()))
            }
            (["SHAP"], false) => {
                let shape = SHAPES[choice(arg()?, &SHAPE_WORDS)?];
                if !g.kind.shapes().contains(&shape) {
                    return Err(format!("{} has no {}", g.kind.label(), shape.label()));
                }
                g.signal.shape = shape;
                self.generator_refresh()?;
                None
            }
            (["FREQ"], true) => Some(value(g.signal.hz)),
            (["FREQ"], false) => {
                g.signal.hz = number(arg()?)?;
                self.generator_refresh()?;
                None
            }
            (["LEV"], true) => Some(value(g.signal.level)),
            (["LEV"], false) => {
                g.signal.level = number(arg()?)?;
                self.generator_refresh()?;
                None
            }
            (["OFFS"], true) => Some(value(g.signal.offset)),
            (["OFFS"], false) => {
                g.signal.offset = number(arg()?)?;
                self.generator_refresh()?;
                None
            }
            (["DUTY"], true) => Some(value(g.signal.duty)),
            (["DUTY"], false) => {
                g.signal.duty = number(arg()?)?.clamp(0.0, 100.0);
                self.generator_refresh()?;
                None
            }
            (["OUTP"], true) => Some(flag(g.on)),
            (["OUTP"], false) => {
                g.on = switch(arg()?)?;
                if let Err(e) = g.apply() {
                    g.on = false;
                    return Err(e);
                }
                None
            }
            (["FIR"], false) => {
                g.open()?.call(Job::Fire)?;
                None
            }
            (["SWE", "RUN"], _) => {
                let a = |i: usize| -> Result<f64, String> {
                    number(args.get(i).ok_or(":GENerator:SWEep:RUN from,to,points per decade[,CH1,CH2]")?)
                };
                let (from, to, per_decade) = (a(0)?, a(1)?, a(2)?);
                if !(1.0..=1000.0).contains(&per_decade) || from <= 0.0 || to < from {
                    return Err("sweep from <= to in hertz, 1 to 1000 points per decade".into());
                }
                let channels = self.settings().channels();
                let pair = match (args.get(3), args.get(4)) {
                    (Some(x), Some(y)) => Pair::new(
                        Chan::new(super::channel(x, channels)?, channels),
                        Chan::new(super::channel(y, channels)?, channels),
                    ),
                    (None, None) => Pair::default(),
                    _ => return Err("name both channels of the pair, or neither".into()),
                };
                let summary = self.generator_sweep(from, to, per_decade as u32, pair)?;
                self.generator.summary = summary.clone();
                query.then_some(Reply::Text(summary))
            }
            (["SWE", "STAT"], true) => Some(Reply::Text(g.summary.clone())),
            (["SWE", "POIN"], true) => Some(Reply::Text(g.points.len().to_string())),
            // Frequency, gain in dB and phase in degrees of each point, points between semicolons.
            (["SWE", "DATA"], true) => Some(Reply::Text(
                g.points
                    .iter()
                    .map(|p| format!("{:e},{:.3},{:.2}", p.hz, p.gain_db, p.phase_deg))
                    .collect::<Vec<_>>()
                    .join(";"),
            )),
            // The impedance of a device in series with a reference resistor: rref,from,to,
            // points per decade[,CH<source side>,CH<device>], like the sweep.
            (["IMP", "RUN"], _) => {
                let a = |i: usize| -> Result<f64, String> {
                    number(args.get(i).ok_or(":GENerator:IMPedance:RUN rref,from,to,points per decade[,CH1,CH2]")?)
                };
                let (rref, from, to, per_decade) = (a(0)?, a(1)?, a(2)?, a(3)?);
                if !(rref.is_finite() && rref > 0.0) {
                    return Err("the reference resistor is a number of ohms above 0".into());
                }
                if !(1.0..=1000.0).contains(&per_decade) || from <= 0.0 || to < from {
                    return Err("sweep from <= to in hertz, 1 to 1000 points per decade".into());
                }
                let channels = self.settings().channels();
                let pair = match (args.get(4), args.get(5)) {
                    (Some(x), Some(y)) => Pair::new(
                        Chan::new(super::channel(x, channels)?, channels),
                        Chan::new(super::channel(y, channels)?, channels),
                    ),
                    (None, None) => Pair::default(),
                    _ => return Err("name both channels of the pair, or neither".into()),
                };
                let summary = self.generator_sweep(from, to, per_decade as u32, pair)?;
                self.generator.rref = rref;
                let found = crate::impedance::curve(&self.generator.points, rref);
                let summary = match crate::ts_params::free_air(&found) {
                    Some(f) => format!("{summary}; {}", parameters(&f)),
                    None => format!("{summary}; no resonance peak to read parameters from"),
                };
                self.generator.summary = summary.clone();
                query.then_some(Reply::Text(summary))
            }
            // Frequency in hertz, size in ohms and phase in degrees of each point.
            (["IMP", "DATA"], true) => Some(Reply::Text(
                crate::impedance::curve(&g.points, g.rref)
                    .iter()
                    .map(|z| format!("{:e},{:.4},{:.2}", z.hz, z.magnitude, z.phase_deg))
                    .collect::<Vec<_>>()
                    .join(";"),
            )),
            // Re, Fs, Zmax, Qms, Qes and Qts of the last impedance sweep, as a driver in free air.
            (["IMP", "RES"], true) => Some(Reply::Text(
                crate::ts_params::free_air(&crate::impedance::curve(&g.points, g.rref))
                    .map_or_else(|| "none".to_string(), |f| parameters(&f)),
            )),
            // An exponential sine sweep played by the sound output and recorded on one
            // channel: from,to,seconds[,gate in ms[,highest harmonic[,CH<input>]]].
            (["ESS", "RUN"], _) => {
                let a = |i: usize| -> Result<f64, String> {
                    number(args.get(i).ok_or(":GENerator:ESS:RUN from,to,seconds[,gate ms[,orders[,CH1]]]")?)
                };
                let mut setup = EssSetup { level: g.signal.level, ..EssSetup::default() };
                (setup.f1, setup.f2, setup.seconds) = (a(0)?, a(1)?, a(2)?);
                if args.len() > 3 {
                    setup.reading.gate = a(3)? / 1e3;
                }
                if args.len() > 4 {
                    setup.reading.orders = a(4)? as usize;
                }
                if let Some(c) = args.get(5) {
                    let channels = self.settings().channels();
                    setup.input = Chan::new(super::channel(c, channels)?, channels);
                }
                let before = setup;
                setup.sanitize();
                if before.f1 != setup.f1 || before.f2 != setup.f2 || before.seconds != setup.seconds {
                    return Err("sweep from 1 Hz to at most 0.45 of the sample rate, 0.5 to 10 seconds".into());
                }
                let summary = self.generator_ess(setup)?;
                self.generator.summary = summary.clone();
                query.then_some(Reply::Text(summary))
            }
            // A test of `tones.rs` played by the sound output and recorded on one channel:
            // kind[,seconds[,CH<input>[,from,to[,tones or steps an octave, or the noise's crest
            // factor in dB[,spacing]]]]]; the kind is SMPTE, DIN, CCIF, SWEPT, MULTITONE or NOISE.
            (["TON", "RUN"], _) => {
                use crate::tones::{Kind as Tk, Test};
                let usage = ":GENerator:TONes:RUN kind[,seconds[,CH1[,from,to[,count[,spacing]]]]]";
                let kind = match args.first().ok_or(usage)?.to_ascii_uppercase().as_str() {
                    "SMPTE" => Tk::Smpte,
                    "DIN" => Tk::Din,
                    "CCIF" => Tk::Ccif,
                    "SWEPT" => Tk::Swept,
                    "MULTITONE" | "MULTI" => Tk::Multitone,
                    "NOISE" => Tk::Noise,
                    other => return Err(format!("{other}: SMPTE, DIN, CCIF, SWEPT, MULTITONE or NOISE")),
                };
                let mut test = Test { kind, level: g.signal.level, ..Test::default() };
                if let Some(v) = args.get(1) {
                    test.seconds = number(v)?;
                }
                if let Some(c) = args.get(2) {
                    let channels = self.settings().channels();
                    test.input = Chan::new(super::channel(c, channels)?, channels);
                }
                if args.len() > 4 {
                    (test.f1, test.f2) = (number(args[3])?, number(args[4])?);
                }
                if let Some(v) = args.get(5) {
                    let x = number(v)?;
                    if kind == Tk::Noise { test.crest_db = x } else { test.per_octave = x }
                }
                if let Some(v) = args.get(6) {
                    test.spacing = number(v)?;
                }
                let before = test;
                test.sanitize();
                if before.seconds != test.seconds && kind != Tk::Swept {
                    return Err("1 to 10 seconds".into());
                }
                test.check()?;
                let summary = self.generator_tones(test)?;
                self.generator.summary = summary.clone();
                query.then_some(Reply::Text(summary))
            }
            (["TON", "STAT"], true) => {
                Some(Reply::Text(g.tones.as_ref().map_or_else(|| "none".to_string(), crate::tones::Analysis::summary)))
            }
            // The rows of the last test between semicolons: series,frequency,value (the
            // spectrum, the tones, the swept test's products, then the named products and figures).
            (["TON", "DATA"], true) => Some(Reply::Text(
                g.tones.as_ref().map(|a| a.csv().lines().skip(1).collect::<Vec<_>>().join(";")).unwrap_or_default(),
            )),
            (["ESS", "STAT"], true) => {
                Some(Reply::Text(g.ess.as_ref().map_or_else(|| "none".to_string(), crate::ess::Analysis::summary)))
            }
            // One row for each frequency of the response, between semicolons: the frequency,
            // the response in dB, each harmonic in dB below the fundamental (empty where
            // there is none) and THD in per cent.
            (["ESS", "DATA"], true) => Some(Reply::Text(
                g.ess.as_ref().map(|a| a.csv().lines().skip(1).collect::<Vec<_>>().join(";")).unwrap_or_default(),
            )),
            _ => return Err(format!("unknown generator command {:?}", path.join(":"))),
        };
        Ok(reply)
    }

    fn generator_ess(&mut self, setup: EssSetup) -> Result<String, String> {
        let mut setup = setup;
        setup.rate = SOUND_RATE;
        let outcome = self.generator_played(move |current, path| Run::start(current, setup, path, Duration::ZERO))?;
        let Outcome::Sweep(analysis) = outcome else { return Err("the recording was not a sweep's".into()) };
        let summary = analysis.summary();
        self.generator.ess = Some(analysis);
        Ok(summary)
    }

    /// A test of `tones.rs`, the same way.
    fn generator_tones(&mut self, test: crate::tones::Test) -> Result<String, String> {
        let mut test = test;
        test.rate = SOUND_RATE;
        let outcome =
            self.generator_played(move |current, path| Run::start_tones(current, test, path, Duration::ZERO))?;
        let Outcome::Tones(analysis) = outcome else { return Err("the recording was not a test's".into()) };
        let summary = analysis.summary();
        self.generator.tones = Some(analysis);
        Ok(summary)
    }

    /// Something played once by the sound output and recorded on one channel: like the
    /// window's, it ends with the scope's settings back and the source off. The recording
    /// passes through a file of the temporary folder that is removed after.
    fn generator_played(
        &mut self,
        start: impl FnOnce(crate::settings::Settings, std::path::PathBuf) -> Result<(Run, EssStep), String>,
    ) -> Result<Outcome, String> {
        if self.generator.kind != Kind::Sound {
            return Err("this is played by the sound output: :GENerator:SOURce SOUNd".into());
        }
        self.generator.open()?;
        self.generator.on = false;
        self.generator.ess = None;
        self.generator.tones = None;
        let began = Instant::now();
        let path = std::env::temp_dir().join(format!("ownoscope-remote-sweep-{}.wav", std::process::id()));
        let original = self.settings();
        let (mut run, mut step) = start(original, path.clone())?;
        let mut wanted = self.settings();
        let result = loop {
            match step {
                EssStep::Apply(s) => {
                    self.send(Command::Load(s));
                    wanted = self.settings();
                    step = EssStep::Wait;
                    continue;
                }
                EssStep::Play(signal, wave) => {
                    let played = self.generator.open().and_then(|g| g.call(Job::Play(signal, wave)));
                    match played {
                        Ok(_) => step = run.armed(began.elapsed()),
                        Err(e) => break Err(format!("sweep stopped: {e}")),
                    }
                    continue;
                }
                EssStep::Set(_) => break Err("only the sound output plays these from here".into()),
                EssStep::Record(path, seconds) => {
                    self.core.send(Command::Record(RecordState::Start(path, Some(seconds))));
                    step = EssStep::Wait;
                    continue;
                }
                EssStep::Fire => {
                    match self.generator.open().and_then(|g| g.call(Job::Fire)) {
                        Ok(_) => step = run.fired(began.elapsed()),
                        Err(e) => break Err(format!("sweep stopped: {e}")),
                    }
                    continue;
                }
                EssStep::Analyse(job) => break job.read(),
                EssStep::Failed(why) => break Err(format!("sweep stopped: {why}")),
                EssStep::Wait => {}
            }
            if let Err(e) = self.trouble() {
                break Err(e);
            }
            if self.settings() != wanted {
                break Err("sweep stopped: the settings were changed".into());
            }
            std::thread::sleep(Duration::from_millis(5));
            step = run.poll(began.elapsed(), &self.core.record());
        };
        if matches!(self.core.record(), RecordState::Start(..) | RecordState::Running(_)) {
            self.core.send(Command::Record(RecordState::Stop));
        }
        let _ = std::fs::remove_file(&path);
        self.send(Command::Load(original));
        if let Some((_, _, source)) = &self.generator.source {
            let _ = source.call(Job::Off);
        }
        result
    }

    /// A setting changed: the signal follows while the output is on.
    fn generator_refresh(&mut self) -> Result<(), String> {
        if self.generator.on { self.generator.apply().map(drop) } else { Ok(()) }
    }

    /// A stepped sweep over the held source, between the pair's channels. Like the
    /// window's, it ends with the scope's settings back and the source off.
    fn generator_sweep(&mut self, from: f64, to: f64, per_decade: u32, pair: Pair) -> Result<String, String> {
        let kind = self.generator.kind;
        let (sine, level) = (self.generator.signal.shape != Shape::Square, self.generator.signal.level);
        let point = kind.sweep_signal(from, sine, level);
        let (lowest, highest) = kind.range(&point, SOUND_RATE);
        let frequencies = bode::frequencies(from.max(lowest), to.min(highest), per_decade);
        self.generator.open()?;
        self.generator.on = false;
        self.generator.points.clear();
        let began = Instant::now();
        let (mut sweep, mut step) = Sweep::start(self.settings(), pair, frequencies, Duration::ZERO);
        // No calibration is read here, so the test generator's fast sine is the coarse one.
        sweep.coarse = sine && kind == Kind::TestGenerator && to > crate::generator::FASTEST_WAVE;
        sweep.settle = kind.settle();
        let original = sweep.original;
        self.send(Command::Load(sweep.wanted));
        let mut wanted = self.settings();
        let mut seen = self.latest().map_or(0, |f| f.seq);
        let result = loop {
            let now = began.elapsed();
            match step {
                Step::Generate(hz) => {
                    let signal = kind.sweep_signal(hz, sine, level);
                    let set = self.generator.open().and_then(|g| g.call(Job::Set(signal)));
                    match set {
                        Ok(got) => step = sweep.generated(got, began.elapsed()),
                        Err(e) => break Err(format!("sweep stopped: {e}")),
                    }
                    continue;
                }
                Step::Apply(s) => {
                    self.send(Command::Load(s));
                    wanted = self.settings();
                    step = Step::Wait;
                    continue;
                }
                Step::Done(text) => break Ok(text),
                Step::Wait => {}
            }
            if let Err(e) = self.trouble() {
                break Err(e);
            }
            if sweep.stalled(now) {
                break Err(sweep.stalled_text().into());
            }
            if self.settings() != wanted {
                break Err("sweep stopped: the settings were changed".into());
            }
            let Some(f) = self.latest().filter(|f| f.seq > seen) else {
                std::thread::sleep(Duration::from_millis(3));
                continue;
            };
            seen = f.seq;
            step = sweep.frame(&f, now);
            self.generator.points.clone_from(&sweep.points);
        };
        self.send(Command::Load(original));
        if let Some((_, _, source)) = &self.generator.source {
            let _ = source.call(Job::Off);
        }
        result
    }
}

/// The parameters of a free-air curve as `Re=…,Fs=…` words.
fn parameters(f: &crate::ts_params::FreeAir) -> String {
    format!("Re={:.3},Fs={:.2},Zmax={:.3},Qms={:.3},Qes={:.3},Qts={:.3}", f.re, f.fs, f.zmax, f.qms, f.qes, f.qts)
}
