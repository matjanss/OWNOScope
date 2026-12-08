//! A simulated converter in a closed loop with auto range: captures are made with the
//! settings it asks for, as the scope would make them. It clips at the ends set by range
//! and position, rounds to counts, adds noise, spoils the captures taken while the input
//! settles and takes captures at the real rate. The scenarios hold auto range to the
//! behaviour in the manual (docs/features/acquisition.md, "Following the signal").

use std::f64::consts::TAU;

use super::*;
use crate::testutil::frame;

/// Captures a second with two channels, samples kept of each and their spacing.
const RATE: f64 = 34.0;
const SAMPLES: usize = 200;
const DT: f64 = 20e-6;
/// Noise at the input of a ×1 probe, and the least it is in converter steps (measured:
/// 0.9 mV at 5 mV/div; ±2 steps between the extremes at 1 V/div).
const NOISE_VOLTS: f64 = 0.9e-3;
const NOISE_COUNTS: f64 = 0.7;
/// How long the input moves after a change of range or position, and how far.
const SETTLING: f64 = 0.08;
const KICK_DIVS: f64 = 2.0;

/// The limits the manual gives.
const SETTLED_WITHIN: f64 = 3.0;
const BEST: f64 = 5.0;
const WIDER_OVER: f64 = 7.2;
const NO_SIGNAL: f64 = 0.03;

/// How long each scenario runs, long after it should have settled.
const LONG: f64 = 20.0;

/// Starting positions; every range is tried at each.
const POSITIONS: [f64; 3] = [0.0, -2.0, 3.0];

/// Volts at the probe tip at a time.
type Signal<'a> = &'a dyn Fn(f64) -> f64;

fn square(low: f64, high: f64, hz: f64) -> impl Fn(f64) -> f64 {
    move |t| if (t * hz).rem_euclid(1.0) < 0.5 { high } else { low }
}

fn sine(mid: f64, swing: f64, hz: f64) -> impl Fn(f64) -> f64 {
    move |t| mid + swing / 2.0 * (TAU * hz * t).sin()
}

fn nothing(_: f64) -> f64 {
    0.0
}

/// Repeatable noise.
struct Noise(u64);

impl Noise {
    fn uniform(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }

    fn normal(&mut self) -> f64 {
        let (a, b) = (self.uniform().max(1e-12), self.uniform());
        (-2.0 * a.ln()).sqrt() * (TAU * b).cos()
    }
}

/// What was changed, and when.
struct Step {
    at: f64,
    settings: Settings,
}

struct Run {
    start: Settings,
    steps: Vec<Step>,
}

impl Run {
    fn end(&self) -> Settings {
        self.steps.last().map_or(self.start, |s| s.settings)
    }

    fn last_change(&self) -> f64 {
        self.steps.last().map_or(0.0, |s| s.at)
    }

    fn from(&self) -> String {
        let ch = self.start.ch[0];
        format!("from {} V/div at {:+}", VDIV[ch.vdiv_idx], ch.offset_div)
    }

    /// The ranges and positions a channel has had after `since`, one after the other.
    fn visited(&self, c: usize, since: f64) -> Vec<(usize, f64)> {
        let mut had = self.start;
        for s in self.steps.iter().filter(|s| s.at < since) {
            had = s.settings;
        }
        let mut got = vec![(had.ch[c].vdiv_idx, had.ch[c].offset_div)];
        for s in self.steps.iter().filter(|s| s.at >= since) {
            let next = (s.settings.ch[c].vdiv_idx, s.settings.ch[c].offset_div);
            if got.last() != Some(&next) {
                got.push(next);
            }
        }
        got
    }

    fn levels(&self) -> Vec<f64> {
        let mut got = vec![self.start.trigger.level];
        for s in &self.steps {
            if got.last() != Some(&s.settings.trigger.level) {
                got.push(s.settings.trigger.level);
            }
        }
        got
    }
}

/// One capture of the channels that are on.
fn capture(s: &Settings, signals: [Signal; 2], t: f64, since_change: f64, noise: &mut Noise) -> Frame {
    // Where in the signal's period a capture starts is chance.
    let phase = noise.uniform() * 0.02;
    let data = [0, 1].map(|c| {
        let ch = s.ch[c];
        ch.on.then(|| {
            let raw: Vec<f64> = (0..SAMPLES).map(|i| signals[c](t + phase + i as f64 * DT)).collect();
            // AC coupling takes the mean away; a second of the signal tells it (in steps
            // that do not fall in with a signal of a round frequency).
            let mean = match ch.coupling {
                Coupling::AC => (0..1000).map(|i| signals[c](t + i as f64 * 0.997e-3)).sum::<f64>() / 1000.0,
                _ => 0.0,
            };
            let sigma = (NOISE_VOLTS * ch.scale()).max(NOISE_COUNTS * ch.vdiv() / COUNTS_PER_DIV);
            let kick = KICK_DIVS * ch.vdiv() * (1.0 - since_change / SETTLING).max(0.0);
            raw.iter().map(|v| ch.volts(ch.counts(v - mean + kick + sigma * noise.normal()) as f64) as f32).collect()
        })
    });
    frame(*s, data)
}

/// Run auto range for `seconds`, making every change it asks for.
fn run(start: Settings, follow: Follow, signals: [Signal; 2], seconds: f64) -> Run {
    let mut auto = AutoRange::default();
    let mut noise = Noise(0x9E37_79B9_7F4A_7C15);
    let (mut s, mut changed) = (start, f64::MIN);
    let mut steps = Vec::new();
    for n in 0..(seconds * RATE) as usize {
        let t = n as f64 / RATE;
        let f = capture(&s, signals, t, t - changed, &mut noise);
        if let Some(next) = auto.frame(&f, &s, follow, Duration::from_secs_f64(t + 0.1)) {
            if next.ch != s.ch {
                changed = t;
            }
            s = next;
            steps.push(Step { at: t, settings: s });
        }
    }
    Run { start, steps }
}

/// Every starting range at every starting position, for CH1.
fn starts() -> Vec<Settings> {
    let mut all = Vec::new();
    for idx in 0..VDIV.len() {
        for position in POSITIONS {
            let mut s = Settings::default();
            s.ch[1].on = false;
            (s.ch[0].vdiv_idx, s.ch[0].offset_div) = (idx, position);
            all.push(s);
        }
    }
    all
}

const CH1: Follow = Follow { ranges: [true, false], level: false };
const BOTH: Follow = Follow { ranges: [true, true], level: false };
const WITH_LEVEL: Follow = Follow { ranges: [true, false], level: true };

/// Collects what is wrong, so that one run of a scenario says all of it.
#[derive(Default)]
struct Faults(Vec<String>);

impl Faults {
    fn check(&mut self, fine: bool, what: impl FnOnce() -> String) {
        if !fine {
            self.0.push(what());
        }
    }

    #[track_caller]
    fn done(self) {
        let n = self.0.len();
        let first: Vec<&str> = self.0.iter().take(8).map(String::as_str).collect();
        assert!(n == 0, "{n} faults, the first:\n  {}", first.join("\n  "));
    }
}

/// Settled in time after the signal's last change at `since`, with nothing changing
/// afterwards and no setting visited twice on the way.
fn calm(faults: &mut Faults, r: &Run, c: usize, since: f64) {
    let last = r.last_change();
    faults.check(last <= since + SETTLED_WITHIN, || {
        format!("{}: still changing {:.1} s after the signal", r.from(), last - since)
    });
    let had = r.visited(c, since);
    let twice = had.iter().enumerate().any(|(i, a)| had[..i].contains(a));
    faults.check(!twice, || format!("{}: back to a setting it had left: {}", r.from(), shown(&had)));
}

fn shown(had: &[(usize, f64)]) -> String {
    had.iter().take(8).map(|&(i, p)| format!("{} at {p:+.2}", VDIV[i])).collect::<Vec<_>>().join(", ")
}

/// The finest range at which `swing` volts takes at most `BEST` divisions.
fn best(s: &Settings, c: usize, swing: f64) -> usize {
    VDIV.iter().position(|v| swing / (v * s.ch[c].scale()) <= BEST).unwrap_or(VDIV.len() - 1)
}

/// On screen, and the position moved only if the signal from `low` to `high` would not
/// have been where it was put.
fn placed(faults: &mut Faults, r: &Run, c: usize, low: f64, high: f64) {
    let (s, was) = (r.end().ch[c], r.start.ch[c].offset_div);
    let (bottom, top) = (low / s.vdiv() + s.offset_div, high / s.vdiv() + s.offset_div);
    faults.check(bottom >= -4.05 && top <= 4.05, || format!("{}: shown from {bottom:.2} to {top:.2} div", r.from()));
    let fitted = low / s.vdiv() + was >= -3.8 && high / s.vdiv() + was <= 3.8;
    faults.check(!fitted || (s.offset_div - was).abs() < 1e-9, || {
        format!("{}: position moved to {:+.2} though the signal fitted", r.from(), s.offset_div)
    });
}

/// A steady signal on CH1 from every start: settled, calm, the best range, placed.
fn steady(signal: Signal, low: f64, high: f64, change: impl Fn(&mut Settings)) {
    let mut faults = Faults::default();
    for mut s in starts() {
        change(&mut s);
        let r = run(s, CH1, [signal, &nothing], LONG);
        calm(&mut faults, &r, 0, 0.0);
        let (got, want) = (r.end().ch[0].vdiv_idx, best(&s, 0, high - low));
        faults.check(got == want, || format!("{}: ends at {} V/div, best is {}", r.from(), VDIV[got], VDIV[want]));
        placed(&mut faults, &r, 0, low, high);
    }
    faults.done();
}

/// CH1 with nothing but `signal`, which is no signal: the finest range that shows it
/// where the position puts it, and the position never moved.
fn quiet(signal: Signal, reach: f64) {
    let mut faults = Faults::default();
    for s in starts() {
        let r = run(s, CH1, [signal, &nothing], LONG);
        calm(&mut faults, &r, 0, 0.0);
        let ch = r.end().ch[0];
        faults.check(r.visited(0, 0.0).iter().all(|&(_, p)| p == s.ch[0].offset_div), || {
            format!("{}: position moved: {}", r.from(), shown(&r.visited(0, 0.0)))
        });
        let want = (0..VDIV.len())
            .find(|&i| {
                let v = VDIV[i] * ch.scale();
                s.ch[0].offset_div.abs() + (reach + 3.0 * NOISE_VOLTS * ch.scale()) / v <= 4.0
            })
            .unwrap_or(VDIV.len() - 1);
        // A range either way where the noise is near an edge.
        faults.check(ch.vdiv_idx.abs_diff(want) <= 1, || {
            format!("{}: ends at {} V/div, finest that shows it is {}", r.from(), VDIV[ch.vdiv_idx], VDIV[want])
        });
    }
    faults.done();
}

#[test]
#[ignore = "run 65: fails until step 5"]
fn a_steady_square() {
    steady(&square(0.0, 3.3, 1000.0), 0.0, 3.3, |_| {});
}

#[test]
#[ignore = "run 65: fails until step 5"]
fn a_steady_sine() {
    steady(&sine(0.0, 1.5, 1000.0), -0.75, 0.75, |_| {});
}

#[test]
#[ignore = "run 65: fails until step 5"]
fn a_small_square() {
    steady(&square(-0.06, 0.06, 1000.0), -0.06, 0.06, |_| {});
}

#[test]
fn an_offset_far_from_zero() {
    // 2 V of signal on 6 V: only coarse ranges can bring it on screen.
    let mut faults = Faults::default();
    for s in starts() {
        let r = run(s, CH1, [&square(5.0, 7.0, 1000.0), &nothing], LONG);
        calm(&mut faults, &r, 0, 0.0);
        placed(&mut faults, &r, 0, 5.0, 7.0);
        let got = r.end().ch[0].vdiv_idx;
        faults.check(VDIV[got] == 1.0, || format!("{}: ends at {} V/div, not 1", r.from(), VDIV[got]));
    }
    faults.done();
}

#[test]
#[ignore = "run 65: fails until step 5"]
fn a_ten_times_probe() {
    steady(&square(0.0, 33.0, 1000.0), 0.0, 33.0, |s| s.ch[0].probe = 10.0);
}

#[test]
#[ignore = "run 65: fails until step 5"]
fn an_inverted_channel() {
    // The signal as shown is upside down.
    let mut faults = Faults::default();
    for mut s in starts() {
        s.ch[0].invert = true;
        // `Signal` is what is shown: inversion is in `counts` and `volts`.
        let r = run(s, CH1, [&square(-3.3, 0.0, 1000.0), &nothing], LONG);
        calm(&mut faults, &r, 0, 0.0);
        placed(&mut faults, &r, 0, -3.3, 0.0);
        faults.check(r.end().ch[0].vdiv_idx == best(&s, 0, 3.3), || format!("{}: wrong range", r.from()));
    }
    faults.done();
}

#[test]
#[ignore = "run 65: fails until step 5"]
fn ac_coupling() {
    steady(&square(5.0, 6.5, 1000.0), -0.75, 0.75, |s| s.ch[0].coupling = Coupling::AC);
}

#[test]
fn turned_down_and_up_in_steps() {
    let signal = |t: f64| {
        let swing = [3.0, 0.8, 0.2, 0.8, 3.0][((t / 6.0) as usize).min(4)];
        swing * square(-0.5, 0.5, 1000.0)(t)
    };
    let mut faults = Faults::default();
    for s in starts() {
        for (i, swing) in [3.0, 0.8, 0.2, 0.8, 3.0].into_iter().enumerate() {
            let r = run(s, CH1, [&signal, &nothing], 6.0 * (i + 1) as f64);
            calm(&mut faults, &r, 0, 6.0 * i as f64);
            let ch = r.end().ch[0];
            let divisions = swing / ch.vdiv();
            faults.check(divisions <= WIDER_OVER && ch.vdiv_idx <= best(&s, 0, swing) + 1, || {
                format!("{}: {swing} V is {divisions:.1} div", r.from())
            });
        }
    }
    faults.done();
}

#[test]
fn turned_down_slowly() {
    // From 3 V to 0.1 V over 30 s: ever finer, never back.
    let signal = |t: f64| (3.0 * (0.1f64 / 3.0).powf((t / 30.0).min(1.0))) * square(-0.5, 0.5, 1000.0)(t);
    let mut faults = Faults::default();
    for s in starts() {
        let r = run(s, CH1, [&signal, &nothing], 40.0);
        let had: Vec<usize> = r.visited(0, 3.0).iter().map(|v| v.0).collect();
        faults.check(had.windows(2).all(|w| w[1] <= w[0]), || {
            format!("{}: widened again: {}", r.from(), shown(&r.visited(0, 3.0)))
        });
        let divisions = 0.1 / r.end().ch[0].vdiv();
        faults.check(divisions >= 2.0, || format!("{}: ends {divisions:.1} div tall", r.from()));
    }
    faults.done();
}

#[test]
#[ignore = "run 65: fails until step 5"]
fn vanishing_and_returning() {
    let signal = |t: f64| if (8.0..16.0).contains(&t) { 0.0 } else { square(0.0, 3.3, 1000.0)(t) };
    let mut faults = Faults::default();
    for s in starts() {
        let gone = run(s, CH1, [&signal, &nothing], 16.0);
        calm(&mut faults, &gone, 0, 8.0);
        let ch = gone.end().ch[0];
        faults.check(ch.vdiv_idx <= 2, || format!("{}: no signal, left at {} V/div", gone.from(), VDIV[ch.vdiv_idx]));
        let back = run(s, CH1, [&signal, &nothing], 30.0);
        calm(&mut faults, &back, 0, 16.0);
        let got = back.end().ch[0].vdiv_idx;
        faults.check(got == best(&s, 0, 3.3), || format!("{}: back at {} V/div", back.from(), VDIV[got]));
    }
    faults.done();
}

#[test]
#[ignore = "run 65: fails until step 5"]
fn noise_only() {
    quiet(&nothing, 0.0);
}

#[test]
#[ignore = "run 65: fails until step 5"]
fn mains_pickup_of_20_mv() {
    quiet(&sine(0.0, 0.02, 50.0), 0.01);
}

#[test]
#[ignore = "run 65: fails until step 5"]
fn mains_pickup_of_40_to_100_mv() {
    // Over the no-signal value: followed as a signal, and steady.
    let mut faults = Faults::default();
    for swing in [0.04, 0.05, 0.06, 0.1] {
        for s in starts() {
            let r = run(s, CH1, [&sine(0.0, swing, 50.0), &nothing], LONG);
            calm(&mut faults, &r, 0, 0.0);
            let divisions = swing / r.end().ch[0].vdiv();
            faults.check(divisions <= WIDER_OVER, || format!("{}: {swing} V is {divisions:.1} div", r.from()));
        }
    }
    faults.done();
}

#[test]
#[ignore = "run 65: fails until step 5"]
fn a_swing_about_the_no_signal_value() {
    let mut faults = Faults::default();
    for swing in [0.8 * NO_SIGNAL, NO_SIGNAL, 1.2 * NO_SIGNAL] {
        for s in starts() {
            let r = run(s, CH1, [&square(-swing / 2.0, swing / 2.0, 1000.0), &nothing], LONG);
            calm(&mut faults, &r, 0, 0.0);
            let divisions = swing / r.end().ch[0].vdiv();
            faults.check(divisions <= WIDER_OVER, || format!("{}: {swing} V is {divisions:.1} div", r.from()));
        }
    }
    faults.done();
}

#[test]
#[ignore = "run 65: fails until step 5"]
fn a_single_spike_changes_nothing() {
    // 3.3 V that fits, and once a spike far over the screen, in one capture.
    let signal = |t: f64| square(0.0, 3.3, 1000.0)(t) + if (8.0..8.0 + 0.5 / RATE).contains(&t) { 20.0 } else { 0.0 };
    let mut s = Settings::default();
    s.ch[1].on = false;
    let mut faults = Faults::default();
    let r = run(s, CH1, [&signal, &nothing], LONG);
    faults.check(r.visited(0, 7.0).len() == 1, || format!("moved: {}", shown(&r.visited(0, 7.0))));
    faults.done();
}

#[test]
#[ignore = "run 65: fails until step 5"]
fn slow_but_within_the_wait() {
    // 1 Hz: each capture is flat, the wait of 1.2 s holds a period.
    let mut faults = Faults::default();
    for s in starts() {
        let r = run(s, CH1, [&square(0.0, 3.3, 1.0), &nothing], LONG);
        calm(&mut faults, &r, 0, 1.0);
        let got = r.end().ch[0].vdiv_idx;
        faults.check(got == best(&s, 0, 3.3), || format!("{}: ends at {} V/div", r.from(), VDIV[got]));
    }
    faults.done();
}

#[test]
#[ignore = "run 65: fails until step 5"]
fn both_channels_at_once() {
    let mut faults = Faults::default();
    for mut s in starts() {
        s.ch[1].on = true;
        s.ch[1].vdiv_idx = VDIV.len() - 1 - s.ch[0].vdiv_idx;
        let r = run(s, BOTH, [&square(0.0, 3.3, 1000.0), &sine(0.0, 0.3, 5000.0)], LONG);
        for (c, swing) in [(0, 3.3), (1, 0.3)] {
            calm(&mut faults, &r, c, 0.0);
            let got = r.end().ch[c].vdiv_idx;
            faults.check(got == best(&s, c, swing), || format!("{}: CH{} at {} V/div", r.from(), c + 1, VDIV[got]));
        }
    }
    faults.done();
}

#[test]
fn the_level_goes_to_the_middle_once() {
    let mut faults = Faults::default();
    for mut s in starts() {
        s.trigger.level = 8.0;
        let r = run(s, WITH_LEVEL, [&square(0.0, 3.3, 1000.0), &nothing], LONG);
        let got = r.levels();
        faults.check(got.len() == 2 && (got[1] - 1.65).abs() < 0.2 * 3.3, || format!("{}: {got:?}", r.from()));
        faults.check(r.last_change() <= SETTLED_WITHIN, || format!("{}: still changing", r.from()));
    }
    faults.done();
}

#[test]
#[ignore = "run 65: fails until step 5"]
fn the_level_stays_with_noise() {
    let mut faults = Faults::default();
    for s in starts() {
        let r = run(s, WITH_LEVEL, [&nothing, &nothing], LONG);
        let got = r.levels();
        faults.check(got.len() == 1, || format!("{}: moved {} times", r.from(), got.len() - 1));
    }
    faults.done();
}

#[test]
#[ignore = "run 65: fails until step 5"]
fn the_level_stays_with_a_slow_signal() {
    // 0.5 Hz at a fast timebase: only the rare capture with an edge shows both levels.
    let mut s = Settings::default();
    s.ch[1].on = false;
    let mut faults = Faults::default();
    let r = run(s, WITH_LEVEL, [&square(0.0, 3.3, 0.5), &nothing], LONG);
    faults.check(r.levels().len() == 1, || format!("moved to {:?}", &r.levels()[..r.levels().len().min(8)]));
    faults.done();
}
