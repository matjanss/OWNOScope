//! Making an exponential sine sweep measurement (`ess.rs`): set the scope up to record
//! every sample of one channel, arm the sound output with the sweep as a burst that
//! waits, start the recording, fire, wait for the recording to end and read it. A state
//! machine like the stepped sweep, so that the window and remote control drive it the
//! same way (pure, tested).

use std::path::PathBuf;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::acquisition::RecordState;
use crate::ess::{self, Analysis, Reading, Sweep};
use crate::settings::{Chan, HDIVS, Pair, Settings};
use crate::stimulus::{Kind, SOUND_RATE, Shape, Signal, Wave};
use crate::stream::MOST_RATE;
use crate::sweep;
use crate::tones::{self, Test};
use ownoscope_instruments::generators::{Burst, BurstKind};

/// Seconds the scope is given to take its settings.
const SETTLE: f64 = 0.8;
/// Seconds the recording may take to begin.
const BEGIN: f64 = 15.0;
/// Seconds the recording may take beyond its length to end.
const END: f64 = 20.0;
/// Seconds recorded before the sweep, for the time the sound takes to come out and the
/// time between the start of the recording and the firing.
const LEAD: f64 = 1.0;

/// What is asked for.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Setup {
    pub f1: f64,
    pub f2: f64,
    pub seconds: f64,
    /// The sound output's level, per cent of the loudest the program plays.
    pub level: f64,
    /// The channel the system's output is on.
    pub input: Chan,
    pub reading: Reading,
    /// The sound output's samples a second.
    pub rate: u32,
}

impl Default for Setup {
    fn default() -> Self {
        Setup {
            f1: 20.0,
            f2: 20e3,
            seconds: 5.0,
            level: Kind::Sound.default_level(),
            input: Chan::CH1,
            reading: Reading::default(),
            rate: SOUND_RATE,
        }
    }
}

impl Setup {
    /// What the numbers are to be, if anything is: the sweep has to fit what the sound
    /// output plays, and what the scope records.
    pub fn sanitize(&mut self) {
        let d = Setup::default();
        let fit = |v: f64, d: f64, lo: f64, hi: f64| if v.is_finite() { v.clamp(lo, hi) } else { d };
        self.f1 = fit(self.f1, d.f1, 1.0, 10e3);
        self.rate = self.rate.clamp(8_000, 384_000);
        self.f2 = fit(self.f2, d.f2, 2.0, 0.45 * f64::from(self.rate));
        self.f1 = self.f1.min(self.f2 / 2.0);
        self.seconds = fit(self.seconds, d.seconds, ess::LEAST_SECONDS, ess::MOST_SECONDS);
        let (_, level) = Kind::Sound.level();
        self.level = fit(self.level, d.level, *level.start(), *level.end());
        self.reading.gate = fit(self.reading.gate, d.reading.gate, 0.005, 2.0);
        self.reading.orders = self.reading.orders.clamp(2, ess::MOST_ORDER);
    }
}

/// What the caller is to do next.
#[derive(Clone, Debug)]
#[allow(clippy::large_enum_variant)] // Passed on at once.
pub enum Step {
    /// Keep polling.
    Wait,
    /// Use these settings (and tell the capture thread), then keep polling.
    Apply(Settings),
    /// Have the sound output play this, armed: it waits to be fired. Then call `armed`.
    Play(Signal, Wave),
    /// Have the source put out this and keep on doing so. Then call `armed`; there is
    /// nothing to fire.
    Set(Signal),
    /// Start recording to this file for so many seconds.
    Record(PathBuf, f64),
    /// Fire the sound output. Then call `fired`.
    Fire,
    /// The recording is done: read it (this takes seconds).
    Analyse(Job),
    /// It cannot go on, for this reason.
    Failed(String),
}

/// A recording to read.
#[derive(Clone, Debug)]
pub struct Job {
    path: PathBuf,
    reader: Reader,
}

/// What a recording is to be read as.
#[derive(Clone, Copy, Debug)]
enum Reader {
    Sweep { sweep: Sweep, reading: Reading },
    Tones(Test),
}

/// What a recording said.
#[derive(Clone, PartialEq, Debug)]
pub enum Outcome {
    Sweep(Analysis),
    Tones(tones::Analysis),
}

impl Job {
    /// The first channel of the recording, read. The file is removed.
    pub fn read(&self) -> Result<Outcome, String> {
        let read = std::fs::read(&self.path).map_err(|e| format!("could not read the recording: {e}"));
        let _ = std::fs::remove_file(&self.path);
        let signal = crate::signal_files::read(&read?)?;
        let record = signal.ch.iter().flatten().next().ok_or("the recording holds no channel")?;
        let rate = 1.0 / signal.dt;
        match self.reader {
            Reader::Sweep { sweep, reading } => {
                let sweep = Sweep::new(sweep.f1, sweep.f2, sweep.seconds, rate)?;
                ess::analyze(record, rate, &sweep, reading).map(Outcome::Sweep)
            }
            Reader::Tones(test) => test.analyze(record, rate).map(Outcome::Tones),
        }
    }

    /// The same, for a job of a sweep.
    pub fn run(&self) -> Result<Analysis, String> {
        match self.read()? {
            Outcome::Sweep(a) => Ok(a),
            Outcome::Tones(_) => Err("this is not a sweep".into()),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Phase {
    Settling { until: Duration },
    Arming { since: Duration },
    Starting { since: Duration },
    Firing,
    Recording { ends: Duration },
    Over,
}

pub struct Run {
    /// The settings captures must be taken with right now.
    pub wanted: Settings,
    /// The settings to restore at the end.
    pub original: Settings,
    reader: Reader,
    path: PathBuf,
    /// Seconds recorded, and the rate it is at.
    seconds: f64,
    rate: f64,
    phase: Phase,
    /// The recording was seen to start.
    seen: bool,
    /// What the signal is played as, kept for the step that asks for it.
    signal: Signal,
    wave: Option<Wave>,
    /// The source keeps its signal on, with nothing to fire.
    steady: bool,
}

/// The settings to record `input` with: AC coupled, the slowest sample rate the scope
/// can hand out every sample at its best, every other channel off.
/// The highest sample rate the scope that is open hands out every sample at.
fn most_rate(s: &Settings) -> f64 {
    s.limits.streaming.map_or(MOST_RATE, |st| st.up_to)
}

fn recording_settings(current: Settings, input: Chan) -> Settings {
    let mut s = sweep::prepared(current, Pair::new(input, input.partner()));
    for (c, ch) in s.ch.iter_mut().enumerate() {
        ch.on = c == input.index();
    }
    // The range the user chose: the system's output may be quiet.
    s.ch[input.index()].volts_per_div = current.ch[input.index()].volts_per_div;
    // The highest rate that is handed out without gaps.
    let per_div = s.limits.on_screen as f64 / (HDIVS * most_rate(&s));
    s.time_per_div = s.limits.time_at_least(per_div);
    s.fit();
    s
}

impl Run {
    /// Start with the scope as it is now; `path` is where the recording goes.
    pub fn start(current: Settings, setup: Setup, path: PathBuf, now: Duration) -> Result<(Run, Step), String> {
        let wanted = recording_settings(current, setup.input);
        let rate = wanted.sample_rate();
        if rate > most_rate(&wanted) * 1.01 {
            return Err("this scope cannot hand out every sample fast enough for the sweep".into());
        }
        // The sound output plays the sweep at its rate, the record is read at the scope's.
        let played = Sweep::new(setup.f1, setup.f2, setup.seconds, f64::from(setup.rate))?;
        Sweep::new(setup.f1, setup.f2, setup.seconds, rate)?;
        let samples = played.signal();
        let sweep = Sweep { f1: setup.f1, f2: setup.f2, seconds: setup.seconds, rate };
        let reader = Reader::Sweep { sweep, reading: setup.reading };
        let seconds = LEAD + setup.seconds + setup.reading.gate + 0.5;
        Run::begin(current, wanted, &samples, setup.rate, setup.level, seconds, reader, path, now)
    }

    /// The same for one of the tests of `tones.rs`.
    pub fn start_tones(current: Settings, test: Test, path: PathBuf, now: Duration) -> Result<(Run, Step), String> {
        test.check()?;
        let wanted = recording_settings(current, test.input);
        let rate = wanted.sample_rate();
        if rate > most_rate(&wanted) * 1.01 {
            return Err("this scope cannot hand out every sample fast enough".into());
        }
        if rate < 2.5 * test.top() {
            return Err(format!("the scope records {rate:.0} samples a second: too few for {:.0} Hz", test.top()));
        }
        let seconds = LEAD + test.duration() + 0.5;
        if let Some(signal) = test.steady() {
            let (mut run, step) =
                Run::begin(current, wanted, &[], 48_000, 1.0, seconds, Reader::Tones(test), path, now)?;
            (run.signal, run.wave, run.steady) = (signal, None, true);
            return Ok((run, step));
        }
        let samples = test.samples()?;
        Run::begin(current, wanted, &samples, test.rate, test.level, seconds, Reader::Tones(test), path, now)
    }

    #[allow(clippy::too_many_arguments)]
    fn begin(
        current: Settings,
        wanted: Settings,
        samples: &[f32],
        out_rate: u32,
        level: f64,
        seconds: f64,
        reader: Reader,
        path: PathBuf,
        now: Duration,
    ) -> Result<(Run, Step), String> {
        let rate = wanted.sample_rate();
        // No samples: a source that keeps a signal on, which the caller puts in.
        let wave = if samples.is_empty() { None } else { Some(Wave::new(samples, 1.0 / f64::from(out_rate))?) };
        let burst = Burst { kind: BurstKind::Cycles, cycles: 1, once: true, ..Burst::default() };
        let signal = Signal {
            shape: Shape::Arbitrary,
            hz: wave.as_ref().map_or(1e3, |w| 1.0 / w.seconds()),
            burst: Some(burst),
            ..Kind::Sound.sweep_signal(1e3, true, level)
        };
        let run = Run {
            wanted,
            original: current,
            reader,
            path,
            seconds,
            rate,
            phase: Phase::Settling { until: now + Duration::from_secs_f64(SETTLE) },
            seen: false,
            signal,
            wave,
            steady: false,
        };
        Ok((run, Step::Apply(wanted)))
    }

    /// Samples a second of the recording.
    pub fn rate(&self) -> f64 {
        self.rate
    }

    /// Seconds the recording lasts.
    pub fn seconds(&self) -> f64 {
        self.seconds
    }

    /// Seconds the whole thing takes, about.
    pub fn takes(&self) -> f64 {
        SETTLE + self.seconds + 1.0
    }

    /// Whether it is waiting for the recording to end: the part that takes time.
    pub fn recording(&self) -> bool {
        matches!(self.phase, Phase::Recording { .. })
    }

    /// How far it is, 0 to 1, by the clock.
    pub fn progress(&self, now: Duration) -> f64 {
        match self.phase {
            Phase::Recording { ends } => (1.0 - ends.saturating_sub(now).as_secs_f64() / self.seconds).clamp(0.0, 1.0),
            Phase::Over => 1.0,
            _ => 0.0,
        }
    }

    /// The source took the signal and waits.
    pub fn armed(&mut self, now: Duration) -> Step {
        if !matches!(self.phase, Phase::Arming { .. }) {
            return Step::Wait;
        }
        self.phase = Phase::Starting { since: now };
        Step::Record(self.path.clone(), self.seconds)
    }

    /// The source was fired.
    pub fn fired(&mut self, now: Duration) -> Step {
        if self.phase == Phase::Firing {
            self.phase = Phase::Recording { ends: now + Duration::from_secs_f64(self.seconds - 0.2) };
        }
        Step::Wait
    }

    fn fail(&mut self, why: impl Into<String>) -> Step {
        self.phase = Phase::Over;
        Step::Failed(why.into())
    }

    /// Called often, with what the recording is doing.
    pub fn poll(&mut self, now: Duration, record: &RecordState) -> Step {
        match self.phase {
            Phase::Settling { until } if now >= until => {
                self.phase = Phase::Arming { since: now };
                match &self.wave {
                    Some(wave) => Step::Play(self.signal, wave.clone()),
                    None => Step::Set(self.signal),
                }
            }
            Phase::Arming { since } if now.saturating_sub(since).as_secs_f64() > BEGIN => {
                self.fail("the sound output did not answer")
            }
            Phase::Starting { since } => {
                match record {
                    RecordState::Start(..) => self.seen = true,
                    RecordState::Running(_) if self.steady => {
                        // Already on: the recording is what has begun.
                        self.seen = true;
                        self.phase = Phase::Recording { ends: now + Duration::from_secs_f64(self.seconds - 0.2) };
                        return Step::Wait;
                    }
                    RecordState::Running(_) => {
                        self.seen = true;
                        self.phase = Phase::Firing;
                        return Step::Fire;
                    }
                    RecordState::Failed(e) if self.seen => return self.fail(format!("the recording failed: {e}")),
                    _ => {}
                }
                if now.saturating_sub(since).as_secs_f64() > BEGIN {
                    return self.fail("the recording did not begin");
                }
                Step::Wait
            }
            Phase::Recording { ends } => match record {
                RecordState::Done(_) => {
                    self.phase = Phase::Over;
                    Step::Analyse(Job { path: self.path.clone(), reader: self.reader })
                }
                RecordState::Failed(e) => self.fail(format!("the recording failed: {e}")),
                RecordState::Idle | RecordState::Stop => self.fail("the recording was stopped"),
                _ if now > ends + Duration::from_secs_f64(END) => self.fail("the recording did not end"),
                _ => Step::Wait,
            },
            _ => Step::Wait,
        }
    }

    /// Seconds each step is waited for, for a caller that gives up: nothing arrives while
    /// the scope is gone.
    pub fn over(&self) -> bool {
        self.phase == Phase::Over
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stream::Progress;

    fn at(s: f64) -> Duration {
        Duration::from_secs_f64(s)
    }

    fn started() -> (Run, Settings) {
        let current = Settings::default();
        let (run, step) = Run::start(current, Setup::default(), PathBuf::from("ess-test.wav"), at(0.0)).unwrap();
        let Step::Apply(s) = step else { panic!("{step:?}") };
        (run, s)
    }

    #[test]
    fn the_scope_records_one_channel_as_fast_as_it_hands_out_every_sample() {
        let (run, s) = started();
        assert_eq!(s.ch.iter().filter(|c| c.on).count(), 1);
        assert!(s.ch[0].on && s.sample_rate() <= MOST_RATE * 1.01);
        assert!(s.sample_rate() > 0.4 * MOST_RATE, "{}", s.sample_rate());
        assert_eq!(run.rate(), s.sample_rate());
        // The sweep and the lead and the end of it.
        assert!((run.seconds() - (1.0 + 5.0 + 0.1 + 0.5)).abs() < 1e-9);
    }

    #[test]
    fn it_goes_through_arming_recording_firing_and_reading() {
        let (mut run, _) = started();
        let idle = RecordState::Idle;
        assert!(matches!(run.poll(at(0.5), &idle), Step::Wait));
        // The scope has had its time: the source is asked to wait with the sweep.
        let Step::Play(signal, wave) = run.poll(at(1.0), &idle) else { panic!() };
        assert_eq!(signal.shape, Shape::Arbitrary);
        assert!(signal.burst.is_some_and(|b| b.once && b.cycles == 1));
        assert!((wave.seconds() - 5.0).abs() < 1e-3);
        assert!((1.0 / signal.hz - wave.seconds()).abs() < 1e-9);
        let Step::Record(path, seconds) = run.armed(at(1.1)) else { panic!() };
        assert_eq!(path, PathBuf::from("ess-test.wav"));
        assert!((seconds - 6.6).abs() < 1e-9);
        // An old result left from before is not taken for this recording's.
        let old = RecordState::Done("old".into());
        assert!(matches!(run.poll(at(1.2), &old), Step::Wait));
        assert!(matches!(run.poll(at(1.3), &RecordState::Start(path.clone(), Some(seconds))), Step::Wait));
        assert!(matches!(run.poll(at(1.4), &RecordState::Running(Progress::default())), Step::Fire));
        assert!(matches!(run.fired(at(1.5)), Step::Wait));
        assert!(run.recording());
        assert!(matches!(run.poll(at(3.0), &RecordState::Running(Progress::default())), Step::Wait));
        assert!(run.progress(at(4.0)) > 0.3 && run.progress(at(4.0)) < 0.6);
        let Step::Analyse(job) = run.poll(at(8.0), &RecordState::Done("written".into())) else { panic!() };
        assert!(matches!(job.reader, Reader::Sweep { sweep, .. } if sweep.rate == run.rate()));
        assert!(run.over());
    }

    #[test]
    fn a_recording_that_fails_or_never_comes_ends_the_run() {
        let (mut run, _) = started();
        run.poll(at(1.0), &RecordState::Idle);
        run.armed(at(1.0));
        run.poll(at(1.1), &RecordState::Start(PathBuf::new(), None));
        assert!(
            matches!(run.poll(at(1.2), &RecordState::Failed("no scope".into())), Step::Failed(e) if e.contains("no scope"))
        );

        let (mut run, _) = started();
        run.poll(at(1.0), &RecordState::Idle);
        run.armed(at(1.0));
        assert!(matches!(run.poll(at(30.0), &RecordState::Idle), Step::Failed(_)));

        let (mut run, _) = started();
        run.poll(at(1.0), &RecordState::Idle);
        run.armed(at(1.0));
        run.poll(at(1.1), &RecordState::Running(Progress::default()));
        run.fired(at(1.2));
        assert!(matches!(run.poll(at(2.0), &RecordState::Stop), Step::Failed(_)));
    }

    #[test]
    fn a_sweep_the_scope_cannot_record_is_refused() {
        let setup = Setup { f2: 80e3, ..Setup::default() };
        assert!(Run::start(Settings::default(), setup, PathBuf::new(), at(0.0)).is_err());
        let mut setup = Setup { f1: f64::NAN, seconds: 100.0, level: 500.0, ..Setup::default() };
        setup.sanitize();
        assert!(Run::start(Settings::default(), setup, PathBuf::new(), at(0.0)).is_ok());
        assert!(setup.seconds <= ess::MOST_SECONDS && setup.level <= 100.0 && setup.f1 >= 1.0);
    }

    #[test]
    fn a_recording_on_disk_is_read_and_removed() {
        // A flat system: the sweep itself, 1 s late, written as a one-channel WAV at the
        // scope's rate.
        let (run, _) = started();
        let rate = run.rate();
        let sweep = Sweep::new(20.0, 20e3, 5.0, rate).unwrap();
        let mut record = vec![0.0f32; rate as usize];
        record.extend(sweep.signal());
        record.extend(std::iter::repeat_n(0.0, (0.6 * rate) as usize));
        let path = std::env::temp_dir().join(format!("ownoscope-ess-test-{}.wav", std::process::id()));
        let mut wav = Vec::new();
        wav.extend(b"RIFF");
        wav.extend((36 + 4 * record.len() as u32).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(16u32.to_le_bytes());
        wav.extend(3u16.to_le_bytes());
        wav.extend(1u16.to_le_bytes());
        wav.extend((rate as u32).to_le_bytes());
        wav.extend((rate as u32 * 4).to_le_bytes());
        wav.extend(4u16.to_le_bytes());
        wav.extend(32u16.to_le_bytes());
        wav.extend(b"data");
        wav.extend((4 * record.len() as u32).to_le_bytes());
        for v in &record {
            wav.extend(v.to_le_bytes());
        }
        std::fs::write(&path, wav).unwrap();
        let job = Job { path: path.clone(), reader: Reader::Sweep { sweep, reading: Reading::default() } };
        let a = job.run().unwrap();
        assert!((a.delay - 1.0).abs() < 2e-3, "{}", a.delay);
        assert!(!path.exists());
        assert!(job.run().is_err());
    }

    #[test]
    fn a_tone_test_goes_the_same_way_with_its_own_signal() {
        let test = Test { kind: tones::Kind::Din, seconds: 3.0, ..Test::default() };
        let (mut run, step) = Run::start_tones(Settings::default(), test, PathBuf::from("tones.wav"), at(0.0)).unwrap();
        assert!(matches!(step, Step::Apply(s) if s.ch.iter().filter(|c| c.on).count() == 1));
        assert!((run.seconds() - (1.0 + 3.0 + 0.5)).abs() < 1e-9);
        let Step::Play(signal, wave) = run.poll(at(1.0), &RecordState::Idle) else { panic!() };
        assert!((wave.seconds() - 3.0).abs() < 1e-3 && signal.burst.is_some_and(|b| b.once));
        assert!(matches!(run.armed(at(1.1)), Step::Record(..)));
        // The swept test is as long as its steps.
        let mut swept = Test { kind: tones::Kind::Swept, ..Test::default() };
        swept.sanitize();
        let (run, _) = Run::start_tones(Settings::default(), swept, PathBuf::new(), at(0.0)).unwrap();
        assert!((run.seconds() - (1.5 + swept.duration())).abs() < 1e-9);
        // A pair the sound output's rate cannot hold is refused.
        let low = Test { kind: tones::Kind::Ccif, rate: 32_000, ..Test::default() };
        assert!(Run::start_tones(Settings::default(), low, PathBuf::new(), at(0.0)).is_err());
    }

    #[test]
    fn the_test_generator_keeps_its_pair_on_and_the_run_has_nothing_to_fire() {
        let mut test = Test { kind: tones::Kind::Din, source: Kind::TestGenerator, seconds: 3.0, ..Test::default() };
        test.sanitize();
        let (mut run, _) = Run::start_tones(Settings::default(), test, PathBuf::from("t.wav"), at(0.0)).unwrap();
        let Step::Set(signal) = run.poll(at(1.0), &RecordState::Idle) else { panic!() };
        // 250 Hz and, as the second sine, 8 kHz a quarter of its size: together the level asked for.
        assert_eq!((signal.hz, signal.hum_hz), (250.0, 8000.0));
        assert!(
            (signal.level + signal.hum - test.level).abs() < 1e-9 && (signal.level / signal.hum - 4.0).abs() < 1e-9
        );
        assert!(matches!(run.armed(at(1.1)), Step::Record(..)));
        assert!(matches!(run.poll(at(1.4), &RecordState::Running(Progress::default())), Step::Wait));
        assert!(run.recording());
        assert!(matches!(run.poll(at(6.0), &RecordState::Done("w".into())), Step::Analyse(_)));
        // Only the fixed pairs, and only these two sources.
        let swept = Test { kind: tones::Kind::Noise, source: Kind::TestGenerator, ..Test::default() };
        assert!(Run::start_tones(Settings::default(), swept, PathBuf::new(), at(0.0)).is_err());
        let siglent = Test { source: Kind::Siglent, ..Test::default() };
        assert!(Run::start_tones(Settings::default(), siglent, PathBuf::new(), at(0.0)).is_err());
    }
}
