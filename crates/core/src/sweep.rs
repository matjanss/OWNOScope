//! A stepped frequency sweep: ask the generator for a frequency, set the timebase and
//! the ranges for it, measure gain and phase between the channels, go on to the next.
//! A state machine like auto set, so the window and the bench tests drive it the same
//! way. Pure, tested.

use crate::settings::Pair;
use std::time::Duration;

use crate::acquisition::Frame;
use crate::analysis;
use crate::bode::{self, Point, Tone};
use crate::limits::Limits;
use crate::settings::{Acquire, Coupling, HDIVS, HOLDOFF_RANGE, Settings, Slope, TrigKind, TrigMode};

/// Captures averaged for each point.
pub const CAPTURES: usize = 4;
/// Periods the screen should hold at least.
const PERIODS: f64 = 5.0;
/// The slowest timebase: below it the scope runs in roll mode.
const SLOWEST: f64 = 200e-3;
/// Frequencies a sweep can ask for.
pub const LOWEST_HZ: f64 = 5.0;
pub const HIGHEST_HZ: f64 = 10e6;
/// Time for the AC coupling to settle after the sweep begins.
const START_SETTLE: f64 = 1.0;
/// A signal should span at least this many divisions, if a lower range allows it.
const SMALL_DIVS: f64 = 2.5;
/// A range is chosen so that the signal spans at most this many.
const FIT_DIVS: f64 = 6.0;
/// What CH2 reads with nothing on it, in volts at the input: noise (under 0.1 mV), and
/// crosstalk from CH1 that grows with the frequency (-40 dB at 5 MHz, measured).
const SILENT_VOLTS: f64 = 3e-4;
const CROSSTALK_AT: (f64, f64) = (0.02, 5e6);
/// Range changes after which a point that runs out of time is blamed on them.
const MANY_CHANGES: u32 = 3;
/// Frames that show another frequency before a point is given up.
const MISSES: u32 = 20;
/// How far from the frequency asked for a signal may be: for a generator that sets it
/// exactly, and for the coarse sine generator of the ESP32 (parts of it, plus hertz).
const EXACT: (f64, f64) = (0.03, 0.0);
const COARSE: (f64, f64) = (0.2, 130.0);

#[derive(Clone, Debug)]
#[allow(clippy::large_enum_variant)] // Passed on at once, as auto set's steps are.
pub enum Step {
    /// Keep feeding captures.
    Wait,
    /// Make the generator send this frequency, then call `generated`.
    Generate(f64),
    /// Use these settings and keep going.
    Apply(Settings),
    /// Over; the text says how it went.
    Done(String),
}

pub struct Sweep {
    /// What goes into the thing under test, then what comes out of it.
    pair: Pair,
    /// The settings to restore at the end.
    pub original: Settings,
    /// The settings captures must be taken with right now.
    pub wanted: Settings,
    frequencies: Vec<f64>,
    index: usize,
    /// The frequency the generator says it sends; `None` while it is being asked.
    sending: Option<f64>,
    /// The generator only knows roughly what it sends.
    pub coarse: bool,
    /// Seconds the source takes to put out what it is set to, waited on top.
    pub settle: f64,
    /// Captures start on the generator's sync, on the multi port.
    sync: bool,
    pub points: Vec<Point>,
    /// Frequencies given up, with the reason.
    pub skipped: Vec<(f64, String)>,
    tones: Vec<Tone>,
    since: Duration,
    /// When the frequency now sent was set up, and the range changes made for it.
    point_since: Duration,
    changes: u32,
    /// CH2 has shown a signal at some frequency.
    heard: bool,
    ready_after: Duration,
    fresh: bool,
    misses: u32,
    first: bool,
}

/// The fastest timebase of the scope whose screen holds `PERIODS` periods.
pub fn timebase(hz: f64, limits: &Limits) -> f64 {
    limits.time_at_least((PERIODS / hz / HDIVS).min(SLOWEST))
}

/// Whether CH2 holds more of this frequency than it would with nothing connected.
fn heard(t: &Tone, s: &Settings, pair: Pair) -> bool {
    let (input, output) = (t.input / s.ch[pair.a()].scale(), t.output / s.ch[pair.b()].scale());
    output > SILENT_VOLTS.max(input * CROSSTALK_AT.0 * t.hz / CROSSTALK_AT.1)
}

/// The settings a sweep starts from: the two channels alone, AC coupled around the middle
/// of the screen, triggered on the input at 0 V without waiting for it.
pub fn prepared(current: Settings, pair: Pair) -> Settings {
    let mut s = current;
    s.running = true;
    s.average = 1;
    s.acquire = Acquire::Sample;
    s.hpos = 0.5;
    // Others would only take time, and a sweep waits for captures with exactly these.
    s.ch.iter_mut().for_each(|ch| ch.on = false);
    for c in pair.both() {
        let ch = &mut s.ch[c];
        ch.on = true;
        ch.coupling = Coupling::AC;
        ch.offset_div = 0.0;
        ch.low_pass = 0.0;
        // Room for a 5 V square wave with a x1 probe.
        ch.volts_per_div = s.limits.volts_at_least(1.0);
    }
    s.trigger.kind = TrigKind::Edge;
    s.trigger.source = pair.a();
    s.trigger.slope = Slope::Rising;
    s.trigger.mode = TrigMode::Auto;
    s.trigger.level = 0.0;
    s.trigger.holdoff = *HOLDOFF_RANGE.start();
    s.fit();
    s
}

impl Sweep {
    /// Start a sweep; `now` is any steadily increasing clock. The first step is to
    /// generate the first frequency.
    pub fn start(current: Settings, pair: Pair, frequencies: Vec<f64>, now: Duration) -> (Sweep, Step) {
        let frequencies: Vec<f64> = frequencies.into_iter().filter(|f| (LOWEST_HZ..=HIGHEST_HZ).contains(f)).collect();
        let sweep = Sweep {
            pair,
            original: current,
            wanted: prepared(current, pair),
            index: 0,
            sending: None,
            coarse: false,
            settle: 0.0,
            sync: false,
            points: Vec::new(),
            skipped: Vec::new(),
            tones: Vec::new(),
            since: now,
            point_since: now,
            changes: 0,
            heard: false,
            ready_after: now,
            fresh: true,
            misses: 0,
            first: true,
            frequencies,
        };
        let step = sweep.ask();
        (sweep, step)
    }

    /// Capture on the generator's sync output, wired to the multi port: every
    /// capture then starts at the same place of the signal. Call before `generated`.
    pub fn use_sync(&mut self) {
        self.sync = true;
        let t = &mut self.wanted.trigger;
        (t.external, t.alternate, t.mode) = (true, false, TrigMode::Normal);
    }

    fn ask(&self) -> Step {
        match self.frequencies.get(self.index) {
            Some(&hz) => Step::Generate(hz),
            None => Step::Done(self.summary()),
        }
    }

    fn summary(&self) -> String {
        if self.frequencies.is_empty() {
            return format!("Nothing to sweep: choose frequencies from {LOWEST_HZ} Hz to {} MHz.", HIGHEST_HZ / 1e6);
        }
        let mut text = format!("Sweep done: {} of {} points.", self.points.len(), self.frequencies.len());
        if let Some((hz, why)) = self.skipped.first() {
            text = format!("{text} {} left out, first at {hz} Hz: {why}.", self.skipped.len());
        }
        text
    }

    /// Done points and points in all.
    pub fn progress(&self) -> (usize, usize) {
        (self.index, self.frequencies.len())
    }

    /// The generator now sends `hz`. Returns the settings to use.
    pub fn generated(&mut self, hz: f64, now: Duration) -> Step {
        self.sending = Some(hz);
        self.wanted.time_per_div = timebase(hz, &self.wanted.limits);
        self.changed(now);
        (self.point_since, self.changes) = (now, 0);
        if std::mem::take(&mut self.first) {
            self.ready_after += Duration::from_secs_f64(START_SETTLE);
            self.point_since += Duration::from_secs_f64(START_SETTLE);
        }
        Step::Apply(self.wanted)
    }

    /// Captures made before now, or too soon after, say nothing about the new state.
    fn changed(&mut self, now: Duration) {
        let record = HDIVS * self.wanted.tdiv();
        self.ready_after = now + Duration::from_secs_f64(1.2 * record + 0.12 + self.settle);
        self.since = now;
        self.tones.clear();
        self.fresh = true;
        self.misses = 0;
    }

    /// How long a point may take before it is given up, range changes and all.
    fn patience(&self) -> Duration {
        Duration::from_secs_f64(8.0 + 30.0 * HDIVS * self.wanted.tdiv())
    }

    /// No capture has come for too long: the sweep cannot go on.
    pub fn stalled(&self, now: Duration) -> bool {
        self.sending.is_some() && now.saturating_sub(self.since) > 2 * self.patience()
    }

    /// Why no capture may be arriving.
    pub fn stalled_text(&self) -> &'static str {
        match self.sync {
            true => "Sweep gave up: no captures arrived. Is the generator's sync output on the multi port?",
            false => "Sweep gave up: no captures arrived.",
        }
    }

    fn skip(&mut self, why: &str) -> Step {
        self.skipped.push((self.frequencies[self.index], why.into()));
        self.next()
    }

    fn next(&mut self) -> Step {
        self.index += 1;
        self.sending = None;
        if self.index >= self.frequencies.len() && !self.points.is_empty() && !self.heard {
            // Noise is no response.
            self.points.clear();
            let out = self.pair.b().index() + 1;
            return Step::Done(format!("Sweep stopped: no signal on CH{out} at any frequency. Is it on the output?"));
        }
        self.ask()
    }

    /// Look at a new capture.
    pub fn frame(&mut self, f: &Frame, now: Duration) -> Step {
        let Some(hz) = self.sending else { return Step::Wait };
        let limit = self.patience() + Duration::from_secs_f64(10.0 * self.settle);
        if now.saturating_sub(self.point_since) > limit {
            return self.skip(match () {
                () if self.changes >= MANY_CHANGES => "the ranges do not settle",
                () if self.tones.is_empty() => "no usable capture",
                () => "too few captures",
            });
        }
        if f.settings != self.wanted || now < self.ready_after || (self.sync && !f.triggered) {
            return Step::Wait;
        }
        // The first one may have been on its way since before the change.
        if std::mem::take(&mut self.fresh) {
            return Step::Wait;
        }
        let [a, b] = self.pair.indices();
        let (Some(x), Some(y)) = (&f.ch[a], &f.ch[b]) else { return Step::Wait };
        let s = self.wanted;
        let range = f.range(s.t_left(), s.t_right(), x.len().min(y.len()));
        let (x, y) = (&x[range.clone()], &y[range]);
        // Ranges first: an overloaded or tiny signal is measured badly.
        let mut wanted = s;
        for (c, d) in [(a, x), (b, y)] {
            let (volts, idx) = (s.limits.volts(), s.range(c));
            let (lo, hi) = d.iter().fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
            let divs = (hi - lo) as f64 / s.ch[c].vdiv();
            if analysis::overloaded(f, c, s.t_left(), s.t_right()) {
                if idx + 1 >= volts.len() {
                    return self.skip(&format!("CH{} is overloaded even at the widest range", c + 1));
                }
                wanted.step_volts(c, 2);
            } else if divs < SMALL_DIVS && idx > 0 {
                let swing = (hi - lo) as f64 / s.ch[c].scale();
                wanted.ch[c].volts_per_div = s.limits.volts_at_least(swing / FIT_DIVS).min(volts[idx]);
            }
        }
        if wanted != s {
            self.wanted = wanted;
            self.changed(now);
            self.changes += 1;
            return Step::Apply(wanted);
        }
        // Only a capture that shows the frequency asked for counts.
        let (part, apart) = if self.coarse { COARSE } else { EXACT };
        let tone = bode::tone(x, y, f.dt, (!self.coarse).then_some(hz))
            .filter(|t| (t.hz - hz).abs() < (part * hz + apart).max(1.0 / (x.len() as f64 * f.dt)))
            .filter(|t| t.input >= crate::analysis::min_swing(&s, a) / 2.0);
        let Some(tone) = tone else {
            self.misses += 1;
            let why = format!("CH{} does not show this frequency", a + 1);
            return if self.misses >= MISSES { self.skip(&why) } else { Step::Wait };
        };
        self.tones.push(tone);
        if self.tones.len() < CAPTURES {
            return Step::Wait;
        }
        let Some(mean) = bode::mean_tone(&self.tones) else { return self.skip("no reading") };
        self.heard |= heard(&mean, &s, self.pair);
        bode::insert(&mut self.points, mean.point());
        self.next()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Chan;
    use crate::testutil::frame;
    use std::f64::consts::TAU;

    /// The capture a scope would make of a sine of `hz` into a first-order low-pass
    /// at `corner`, with these settings, clipped at the converter's limits.
    fn capture(s: Settings, hz: f64, amplitude: f64, corner: f64) -> Frame {
        let dt = HDIVS * s.tdiv() / 5000.0;
        let r = hz / corner;
        let (gain, lag) = (1.0 / (1.0 + r * r).sqrt(), r.atan());
        let wave = |c: usize, a: f64, lag: f64| -> Vec<f32> {
            let (lo, hi) = s.ch[c].adc_range();
            (0..5000).map(|i| (a * (TAU * hz * i as f64 * dt - lag).sin()).clamp(lo, hi) as f32).collect()
        };
        let mut f = frame(s, [Some(wave(0, amplitude, 0.0)), Some(wave(1, amplitude * gain, lag))]);
        f.dt = dt;
        f.t0 = s.t_left();
        f
    }

    /// Run a sweep against that filter.
    fn run(frequencies: Vec<f64>, amplitude: f64, corner: f64) -> Sweep {
        let (mut sweep, mut step) = Sweep::start(Settings::default(), Pair::default(), frequencies, Duration::ZERO);
        let (mut now, mut hz) = (Duration::ZERO, 0.0);
        for _ in 0..2000 {
            step = match step {
                Step::Generate(f) => {
                    hz = f;
                    sweep.generated(f, now)
                }
                Step::Done(_) => return sweep,
                Step::Apply(_) | Step::Wait => {
                    now += Duration::from_millis(300);
                    sweep.frame(&capture(sweep.wanted, hz, amplitude, corner), now)
                }
            };
        }
        panic!("the sweep did not end: {:?}", sweep.progress());
    }

    #[test]
    fn a_filter_is_swept_with_the_ranges_following_the_signal() {
        let sweep = run(bode::frequencies(100.0, 100e3, 3), 1.5, 1e3);
        assert_eq!(sweep.points.len(), 10, "{:?}", sweep.skipped);
        for p in &sweep.points {
            let r = p.hz / 1e3;
            assert!((p.gain_db + 10.0 * (1.0 + r * r).log10()).abs() < 0.1, "{p:?}");
            assert!(bode::wrap(p.phase_deg + r.atan().to_degrees()).abs() < 0.5, "{p:?}");
        }
        // The output 40 dB down needed a far lower range than the input.
        assert!(sweep.wanted.ch[1].volts_per_div < sweep.wanted.ch[0].volts_per_div);
    }

    #[test]
    fn a_signal_too_large_for_the_first_range_widens_it() {
        let sweep = run(vec![1000.0], 12.0, 1e6);
        assert_eq!(sweep.points.len(), 1);
        assert!(sweep.wanted.ch[0].volts_per_div > 1.0);
    }

    #[test]
    fn frequencies_that_do_not_show_are_left_out() {
        // The generator claims 2 kHz while the signal stays at 1 kHz.
        let (mut sweep, _) = Sweep::start(Settings::default(), Pair::default(), vec![2000.0], Duration::ZERO);
        let mut now = Duration::ZERO;
        sweep.generated(2000.0, now);
        for _ in 0..200 {
            now += Duration::from_millis(100);
            if let Step::Done(text) = sweep.frame(&capture(sweep.wanted, 700.0, 1.0, 1e6), now) {
                assert!(text.contains("0 of 1") && text.contains("does not show"), "{text}");
                return;
            }
        }
        panic!("not given up");
    }

    #[test]
    fn a_synchronised_sweep_takes_only_captures_the_sync_started() {
        let (mut sweep, _) = Sweep::start(Settings::default(), Pair::default(), vec![1000.0], Duration::ZERO);
        sweep.use_sync();
        sweep.settle = 0.5;
        let Step::Apply(s) = sweep.generated(1000.0, Duration::ZERO) else { panic!("no settings") };
        assert!(s.trigger.external && s.trigger.mode == TrigMode::Normal);
        // The settings stay as they are when tidied, or the sweep would stop itself.
        let mut tidied = s;
        tidied.sanitize();
        assert_eq!(tidied, s);
        let mut now = Duration::ZERO;
        let mut untriggered = capture(sweep.wanted, 1000.0, 1.0, 1e6);
        untriggered.triggered = false;
        for _ in 0..30 {
            now += Duration::from_millis(100);
            assert!(matches!(sweep.frame(&untriggered, now), Step::Wait));
        }
        assert!(sweep.points.is_empty() && sweep.stalled_text().contains("multi port"));
        let mut done = false;
        for _ in 0..30 {
            now += Duration::from_millis(100);
            let mut f = capture(sweep.wanted, 1000.0, 1.0, 1e6);
            f.triggered = true;
            done |= matches!(sweep.frame(&f, now), Step::Done(_));
        }
        assert!(done && sweep.points.len() == 1, "{:?}", sweep.skipped);
    }

    /// Sweep with `change` made to every capture; the text it ends with.
    fn run_with(frequencies: Vec<f64>, change: impl Fn(&Settings, &mut Frame)) -> (Sweep, String) {
        let (mut sweep, mut step) = Sweep::start(Settings::default(), Pair::default(), frequencies, Duration::ZERO);
        let (mut now, mut hz) = (Duration::ZERO, 0.0);
        for _ in 0..4000 {
            step = match step {
                Step::Generate(f) => {
                    hz = f;
                    sweep.generated(f, now)
                }
                Step::Done(text) => return (sweep, text),
                Step::Apply(_) | Step::Wait => {
                    now += Duration::from_millis(100);
                    let mut f = capture(sweep.wanted, hz, 1.0, 1e9);
                    change(&sweep.wanted, &mut f);
                    sweep.frame(&f, now)
                }
            };
        }
        panic!("the sweep did not end: {:?}", sweep.progress());
    }

    #[test]
    fn ranges_that_go_back_and_forth_do_not_hold_up_the_sweep() {
        // CH2 clips at fine ranges and shows nothing at wide ones.
        let (sweep, text) = run_with(vec![1000.0, 2000.0], |s, f| {
            let (_, high) = s.ch[1].adc_range();
            let v = if s.ch[1].vdiv() < 1.0 { high as f32 } else { 0.0 };
            f.ch[1] = Some(vec![v; 5000]);
        });
        assert!(sweep.points.is_empty());
        assert!(text.contains("0 of 2") && text.contains("ranges do not settle"), "{text}");
    }

    #[test]
    fn nothing_on_ch2_is_said_so() {
        let noise = |_: &Settings, f: &mut Frame| {
            f.ch[1] = Some((0..5000u32).map(|i| (i.wrapping_mul(2654435761) >> 28) as f32 * 1e-4).collect());
        };
        let (sweep, text) = run_with(vec![100.0, 1000.0, 1e4], noise);
        assert!(text.contains("no signal on CH2"), "{text}");
        assert!(sweep.points.is_empty());
        // A stopband beside a passband is a response, however deep.
        let (sweep, text) = run_with(vec![100.0, 1000.0, 1e4], |s, f| {
            if f.ch[0].as_ref().is_some_and(|_| s.tdiv() < 1e-3) {
                noise(s, f);
            }
        });
        assert_eq!(sweep.points.len(), 3, "{text}");
    }

    /// Also where the scope's limits are not known, as on the bench.
    #[test]
    fn a_sweep_takes_ch1_and_ch2_alone() {
        let mut s = Settings::default();
        s.ch.iter_mut().for_each(|ch| ch.on = true);
        assert_eq!(prepared(s, Pair::default()).ch.map(|ch| ch.on), [true, true, false, false]);
        let high = Pair::new(Chan::of(3), Chan::of(2));
        let p = prepared(s, high);
        assert_eq!(p.ch.map(|ch| ch.on), [false, false, true, true]);
        assert_eq!(p.trigger.source, Chan::of(3));
    }

    #[test]
    fn timebases_hold_several_periods() {
        for hz in [5.0, 130.0, 1000.0, 99e3, 5e6] {
            let screen = HDIVS * timebase(hz, &Limits::default());
            let tdiv = screen / HDIVS;
            assert!(HDIVS * tdiv * hz >= PERIODS * 0.99 || tdiv >= SLOWEST * 0.99, "{hz}");
            assert!(screen * hz < 14.0, "{hz}: {}", screen * hz);
        }
        let (_, step) = Sweep::start(Settings::default(), Pair::default(), vec![1.0], Duration::ZERO);
        assert!(matches!(step, Step::Done(t) if t.starts_with("Nothing to sweep")));
    }
}
