//! Measuring a source: the frequencies it gives for those asked for, the size of its
//! signal and, for the sound output, the time the signal takes to arrive. The output
//! of the source goes to CH1. A state machine like the sweep's, so that the window and
//! `--calibrate-source` drive it the same way (pure, tested).

use std::time::Duration;

use crate::acquisition::Frame;
use crate::analysis;
use crate::counter;
use crate::settings::{HDIVS, Pair, Settings};
use crate::source_cal::SourceCal;
use crate::stimulus::{Kind, SOUND_RATE, Signal};
use crate::sweep;

/// How many frequencies are measured, spread over the range.
pub const POINTS: usize = 8;
/// Captures read at each.
const CAPTURES: usize = 6;
/// Seconds the sound output is left silent to see what the scope reads without it.
const QUIET: f64 = 2.0;
/// Seconds a signal may take to be seen before it is called lost.
const LATEST: f64 = 5.0;
/// Captures a second of the VDS1022, for the guess of when a signal began.
const CAPTURE_RATE: f64 = 34.0;

#[derive(Clone, Debug)]
#[allow(clippy::large_enum_variant)] // Passed on at once, as the sweep's steps are.
pub enum Step {
    /// Keep feeding captures.
    Wait,
    /// Make the source put this out, then call `generated`.
    Generate(Signal),
    /// Switch the source off, then call `generated`.
    Off,
    /// Use these settings and keep going.
    Apply(Settings),
    /// Over: what was measured, or why not.
    Done(Result<SourceCal, String>),
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Phase {
    /// Frequencies, one after the other.
    Frequencies,
    /// The source is silent; the scope's own reading is taken.
    Quiet,
    /// The signal was asked for at `began`; `sent` is when the source answered.
    Appearing { began: Duration, sent: Option<Duration> },
}

pub struct Calibrator {
    kind: Kind,
    key: String,
    /// The settings to restore at the end.
    pub original: Settings,
    /// The settings captures must be taken with right now.
    pub wanted: Settings,
    frequencies: Vec<f64>,
    index: usize,
    /// Waiting for captures of the frequency now sent.
    sending: bool,
    phase: Phase,
    pairs: Vec<(f64, f64)>,
    /// The size read at the frequency nearest 1 kHz: where, and the part of the level.
    size: Option<(f64, f64)>,
    /// Frequencies and sizes read from the captures of this point.
    readings: Vec<(f64, f64)>,
    tries: usize,
    last_error: &'static str,
    fresh: bool,
    ready_after: Duration,
    /// When the last thing was asked of the source or the scope.
    since: Duration,
    /// The capture number from which on captures count, for the latency.
    after_seq: u64,
    quiet_vpp: f64,
    /// What was measured, while the delay is.
    partial: Option<SourceCal>,
    /// What happened at each point, for whoever shows it.
    pub log: Vec<String>,
}

/// The frequencies to measure at: evenly spread on a log scale.
pub fn frequencies(kind: Kind) -> Vec<f64> {
    let (lowest, highest) = kind.range(&kind.sweep_signal(1e3, true, kind.default_level()), SOUND_RATE);
    let (from, to) = (lowest.max(20.0), highest.min(1e6));
    (0..POINTS).map(|i| (from * (to / from).powf(i as f64 / (POINTS - 1) as f64)).round()).collect()
}

/// The settings to look at CH1 with.
fn base(current: Settings, kind: Kind) -> Settings {
    let mut s = sweep::prepared(current, Pair::default());
    s.ch[1].on = false;
    let (_, level) = kind.level();
    let vpp = if kind == Kind::Sound { 2.0 } else { kind.default_level().min(*level.end()) };
    s.ch[0].volts_per_div = s.limits.volts_at_least(vpp / 6.0);
    s.fit();
    s
}

fn swing(f: &Frame) -> Option<f64> {
    let (_, d) = f.on_screen(0)?;
    let (lo, hi) = d.iter().fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
    Some((hi - lo) as f64)
}

impl Calibrator {
    /// Start; `key` names the source (`source_cal::key`). The first step is to ask for
    /// the first frequency.
    pub fn start(current: Settings, kind: Kind, key: &str, now: Duration) -> (Calibrator, Step) {
        let wanted = base(current, kind);
        let frequencies = frequencies(kind);
        let calibrator = Calibrator {
            kind,
            key: key.to_string(),
            original: current,
            wanted,
            index: 0,
            sending: false,
            phase: Phase::Frequencies,
            pairs: Vec::new(),
            size: None,
            readings: Vec::new(),
            tries: 0,
            last_error: "no reading",
            fresh: true,
            ready_after: now,
            since: now,
            after_seq: 0,
            quiet_vpp: 0.0,
            partial: None,
            log: Vec::new(),
            frequencies,
        };
        let step = calibrator.ask();
        (calibrator, step)
    }

    fn level(&self) -> f64 {
        self.kind.default_level()
    }

    fn signal(&self, hz: f64) -> Signal {
        self.kind.sweep_signal(hz, true, self.level())
    }

    fn ask(&self) -> Step {
        Step::Generate(self.signal(self.frequencies[self.index]))
    }

    /// Done points and points in all (the delay counts as one more for the sound output).
    pub fn progress(&self) -> (usize, usize) {
        let extra = usize::from(self.kind == Kind::Sound);
        let done = self.index + if self.phase == Phase::Frequencies { 0 } else { 1 };
        (done, self.frequencies.len() + extra)
    }

    fn patience(&self) -> Duration {
        Duration::from_secs_f64(8.0 + 30.0 * HDIVS * self.wanted.tdiv() + 10.0 * self.kind.settle())
    }

    /// No capture has come for too long: the measuring cannot go on.
    pub fn stalled(&self, now: Duration) -> bool {
        now.saturating_sub(self.since) > 2 * self.patience()
    }

    /// The source did what was asked, and says it puts out `hz`.
    pub fn generated(&mut self, _hz: f64, now: Duration) -> Step {
        match self.phase {
            Phase::Frequencies => {
                let hz = self.frequencies[self.index];
                self.wanted.time_per_div = sweep::timebase(hz, &self.wanted.limits);
                self.sending = true;
                self.readings.clear();
                (self.tries, self.fresh) = (0, true);
                self.settle(now);
                Step::Apply(self.wanted)
            }
            Phase::Quiet => {
                self.wanted.time_per_div = sweep::timebase(1e3, &self.wanted.limits);
                self.fresh = true;
                self.settle(now);
                self.ready_after = now + Duration::from_secs_f64(QUIET);
                Step::Apply(self.wanted)
            }
            Phase::Appearing { began, .. } => {
                self.phase = Phase::Appearing { began, sent: Some(now) };
                Step::Wait
            }
        }
    }

    /// Captures made before now, or too soon after, say nothing about the new state.
    fn settle(&mut self, now: Duration) {
        let record = HDIVS * self.wanted.tdiv();
        self.ready_after = now + Duration::from_secs_f64(1.2 * record + 0.12 + self.kind.settle());
        self.since = now;
    }

    fn finish_point(&mut self) -> Step {
        let hz = self.frequencies[self.index];
        let good = self.readings.len();
        if good * 2 < CAPTURES {
            self.log.push(format!("asked {hz:>10.1} Hz   not measured: {}", self.last_error));
        } else {
            let n = good as f64;
            let measured = self.readings.iter().map(|r| r.0).sum::<f64>() / n;
            let vpp = self.readings.iter().map(|r| r.1).sum::<f64>() / n;
            self.log.push(format!(
                "asked {hz:>10.1} Hz   measured {measured:>12.3} Hz  ({:+.3} %)   {vpp:.3} Vpp",
                100.0 * (measured / hz - 1.0)
            ));
            // The size is read near 1 kHz, where nothing rolls off.
            if self.kind != Kind::Sound
                && self.size.is_none_or(|(at, _)| (hz / 1e3).ln().abs() < (at / 1e3).ln().abs())
            {
                self.size = Some((hz, vpp / self.level()));
            }
            self.pairs.push((hz, measured));
        }
        self.sending = false;
        self.index += 1;
        if self.index < self.frequencies.len() {
            return self.ask();
        }
        let mut cal = match SourceCal::new(&self.key, crate::source_cal::now(), &self.pairs) {
            Ok(cal) => cal,
            Err(e) => return Step::Done(Err(e)),
        };
        cal.amplitude = self.size.map(|(_, a)| a);
        if self.kind == Kind::Sound {
            self.phase = Phase::Quiet;
            self.partial = Some(cal);
            return Step::Off;
        }
        Step::Done(Ok(cal))
    }

    /// Look at a new capture.
    pub fn frame(&mut self, f: &Frame, now: Duration) -> Step {
        match self.phase {
            Phase::Frequencies => self.read(f, now),
            Phase::Quiet => self.listen(f, now),
            Phase::Appearing { began, sent } => self.appear(f, now, began, sent),
        }
    }

    fn read(&mut self, f: &Frame, now: Duration) -> Step {
        if !self.sending {
            return Step::Wait;
        }
        if now.saturating_sub(self.since) > self.patience() {
            self.last_error = "no usable capture arrived: does the signal reach CH1?";
            return self.finish_point();
        }
        if f.settings != self.wanted || now < self.ready_after || std::mem::take(&mut self.fresh) {
            return Step::Wait;
        }
        let Some((_, d)) = f.on_screen(0) else { return Step::Wait };
        self.tries += 1;
        match counter::count(d, f.dt, analysis::min_swing(&f.settings, 0)) {
            Ok(r) => self.readings.push((r.hz, swing(f).unwrap_or(0.0))),
            Err(e) => self.last_error = e,
        }
        // A capture now and then has an edge too few or out of place, as with a coarse sine.
        if self.tries >= CAPTURES { self.finish_point() } else { Step::Wait }
    }

    fn listen(&mut self, f: &Frame, now: Duration) -> Step {
        if f.settings != self.wanted || now < self.ready_after || std::mem::take(&mut self.fresh) {
            return Step::Wait;
        }
        self.quiet_vpp = swing(f).unwrap_or(0.0);
        self.after_seq = f.seq;
        self.phase = Phase::Appearing { began: now, sent: None };
        self.since = now;
        Step::Generate(self.signal(1e3))
    }

    fn appear(&mut self, f: &Frame, now: Duration, began: Duration, sent: Option<Duration>) -> Step {
        let took = now.saturating_sub(began).as_secs_f64();
        if took > LATEST {
            return Step::Done(Err("the signal never reached the scope".into()));
        }
        if f.seq <= self.after_seq || swing(f).is_none_or(|w| w <= 10.0 * self.quiet_vpp.max(0.01)) {
            return Step::Wait;
        }
        // The capture before this one was made some time before it arrived: half of that
        // is the best guess of where the signal began.
        let floor = sent.map_or(0.0, |s| s.saturating_sub(began).as_secs_f64());
        let latency = (took - 0.5 / CAPTURE_RATE).max(floor);
        match self.partial.take() {
            Some(mut cal) => {
                cal.latency = Some(latency);
                Step::Done(Ok(cal))
            }
            None => Step::Done(Err("nothing was measured".into())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::frame;
    use std::f64::consts::TAU;

    /// The capture of a sine of `hz` and `volts` peak to peak, with these settings.
    fn capture(s: Settings, hz: f64, volts: f64, seq: u64) -> Frame {
        let dt = HDIVS * s.tdiv() / 5000.0;
        let (lo, hi) = s.ch[0].adc_range();
        let wave: Vec<f32> =
            (0..5000).map(|i| (volts / 2.0 * (TAU * hz * i as f64 * dt).sin()).clamp(lo, hi) as f32).collect();
        let mut f = frame(s, [Some(wave), None]);
        (f.dt, f.t0, f.seq) = (dt, s.t_left(), seq);
        f
    }

    /// A source that gives `ratio` times the frequency asked for, and `size` of the
    /// level, driven to the end. For the sound output the signal arrives `delay` late.
    fn run(kind: Kind, ratio: f64, size: f64, delay: Duration) -> (Calibrator, Result<SourceCal, String>) {
        let (mut c, mut step) = Calibrator::start(Settings::default(), kind, "test:", Duration::ZERO);
        let (mut now, mut seq) = (Duration::ZERO, 1);
        let (mut hz, mut asked_at, mut on) = (0.0, None, false);
        for _ in 0..5000 {
            step = match step {
                Step::Generate(signal) => {
                    (hz, asked_at, on) = (signal.hz * ratio, Some(now), true);
                    c.generated(hz, now)
                }
                Step::Off => {
                    (on, asked_at) = (false, None);
                    c.generated(0.0, now)
                }
                Step::Done(r) => return (c, r),
                Step::Apply(_) | Step::Wait => {
                    now += Duration::from_millis(30);
                    seq += 1;
                    let arrived = asked_at.is_some_and(|t| now >= t + delay);
                    let volts = if on && arrived { size * kind.default_level() } else { 0.001 };
                    c.frame(&capture(c.wanted, hz, volts, seq), now)
                }
            };
        }
        panic!("the calibration did not end: {:?}", c.progress());
    }

    #[test]
    fn a_source_is_measured_across_its_own_range() {
        for kind in Kind::ALL {
            let f = frequencies(kind);
            assert_eq!(f.len(), POINTS);
            assert!(f.windows(2).all(|w| w[0] < w[1]), "{kind:?}: {f:?}");
            let (lowest, highest) = kind.range(&kind.sweep_signal(1e3, true, kind.default_level()), SOUND_RATE);
            assert!(f[0] >= lowest && f[POINTS - 1] <= highest, "{kind:?}: {f:?}");
        }
    }

    #[test]
    fn a_source_that_is_one_percent_high_and_three_percent_small_is_found_so() {
        let (c, cal) = run(Kind::Siglent, 1.01, 0.97, Duration::ZERO);
        let cal = cal.unwrap();
        assert_eq!(cal.freq.len(), POINTS, "{:?}", c.log);
        assert!(cal.freq.iter().all(|&(a, m)| (m / a - 1.01).abs() < 2e-3), "{:?}", cal.freq);
        assert!((cal.amplitude.unwrap() - 0.97).abs() < 0.02, "{:?}", cal.amplitude);
        assert_eq!(cal.latency, None);
        assert_eq!(c.log.len(), POINTS);
    }

    #[test]
    fn the_sound_output_has_its_delay_measured() {
        let (_, cal) = run(Kind::Sound, 1.0, 1.0, Duration::from_millis(300));
        let latency = cal.unwrap().latency.unwrap();
        assert!((0.28..0.36).contains(&latency), "{latency}");
    }

    #[test]
    fn a_signal_that_never_comes_is_reported() {
        let (c, cal) = run(Kind::Siglent, 1.0, 0.0, Duration::ZERO);
        assert!(cal.is_err(), "{:?}", c.log);
        assert!(c.log.iter().all(|l| l.contains("not measured")));
    }
}
