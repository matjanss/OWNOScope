//! The bench tests: what the generator sends and what the scope must then read.

use std::io::{BufRead, BufReader, Write};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::acquisition::api::{ChargeCommand, LoggerCommand, MaskCommand};
use crate::acquisition::{Command, Frame};
use crate::analysis::{self, Analysis};
use crate::autorange::{AutoRange, Follow};
use crate::bode;
use crate::capture;
use crate::correction::Correction;
use crate::counter::{self, Counter};
use crate::decode::stack::{self, ReadAs};
use crate::decode::{
    self, FrameError, Parity, Protocol, UartSettings, Wires, can, events, i2c, infrared, kline, lin, magstripe,
    onewire, ps2, quadrature, smartcard, spi, spi::SpiSettings, split, usb, wiegand,
};
use crate::export;
use crate::eye::Eye;
use crate::formula::Formula;
use crate::jitter::breakdown::{Breakdown, Parts, Signal, Verdict};
use crate::jitter::{Jitter, Quantity};
use crate::logger::{self, Logger};
use crate::mask::{Envelope, Mask, Zone};
use crate::mcp;
use crate::measure::{self, ChanMeas, DelaySettings, Metric};
use crate::power;
use crate::probecomp;
use crate::scpi::number;
use crate::search;
use crate::server::Server;
use crate::settings::MAX_CHANNELS;
use crate::settings::{
    Acquire, COUNTS_PER_DIV, Chan, Coupling, Filter, MathOp, MultiOut, Settings, Slope, SourcePref, TDIV, TrigKind,
    TrigMode, VDIV, WidthIs, fmt_knob, fmt_si, nearest_tdiv,
};
use crate::softtrig::{self, Condition, Decoding, Field, Kind as SoftKind, Lasts, TrigZone, Want};
use crate::spectrogram::{self, Waterfall};
use crate::spectrum::{self, ChannelSetup, Hold, TraceMode, Window};
use crate::stimulus::{Burst, BurstKind, ModKind, Modulation, Shape, Signal as Generated, Step};
use crate::sweep;
use crate::timeline_search;
use serde_json::{Value, json};

use super::Rig;
use crate::generator::{field, lines, sequence_lines};

/// High level of the generator.
const HIGH: f64 = 3.3;
/// Captures a reading is averaged over.
const CAPTURES: usize = 8;

type Check = Result<String, String>;

pub(super) struct Case {
    pub name: String,
    pub run: Box<dyn Fn(&mut Rig) -> Check>,
}

fn case(name: impl Into<String>, run: impl Fn(&mut Rig) -> Check + 'static) -> Case {
    Case { name: name.into(), run: Box::new(run) }
}

/// Both channels at 1 V/div, 0 V placed so that 0 to 3.3 V fits, triggered on CH1.
pub(super) fn base(tdiv: f64) -> Settings {
    let mut s = Settings { source: SourcePref::Scope, time_per_div: nearest_tdiv(tdiv), ..Settings::default() };
    s.ch[0].offset_div = 0.0;
    s.ch[1].offset_div = -3.5;
    s.trigger.level = HIGH / 2.0;
    s
}

/// Fail unless `got` is within `tolerance` of `want`.
fn near(what: &str, got: f64, want: f64, tolerance: f64) -> Result<(), String> {
    if (got - want).abs() <= tolerance {
        Ok(())
    } else {
        Err(format!("{what} is {got:.6e}, expected {want:.6e} ± {tolerance:.2e}"))
    }
}

fn analyses(frames: &[Arc<Frame>]) -> Vec<Analysis> {
    let delay = DelaySettings::default();
    frames
        .iter()
        .map(|f| analysis::analyze(f, f.settings.t_left(), f.settings.t_right(), &delay, MathOp::Off))
        .collect()
}

/// A reading averaged over the captures; every capture must have it.
fn mean(all: &[Analysis], what: &str, get: impl Fn(&Analysis) -> Option<f64>) -> Result<f64, String> {
    let values: Vec<f64> = all.iter().filter_map(&get).collect();
    if values.len() < all.len() {
        return Err(format!("{what} missing in {} of {} captures", all.len() - values.len(), all.len()));
    }
    Ok(values.iter().sum::<f64>() / values.len() as f64)
}

fn reading(all: &[Analysis], c: usize, what: &str, get: impl Fn(&ChanMeas) -> Option<f64>) -> Result<f64, String> {
    mean(all, &format!("CH{} {what}", c + 1), |a| a.meas[c].and_then(|m| get(&m)))
}

fn not_clipped(all: &[Analysis]) -> Result<(), String> {
    match all.iter().any(|a| a.clipped.contains(&true)) {
        true => Err("a channel is overloaded".into()),
        false => Ok(()),
    }
}

fn dc_levels(rig: &mut Rig) -> Check {
    let mut seen = Vec::new();
    for (one, two) in [(0.0, 0.0), (0.8, 2.5), (2.5, 0.8)] {
        rig.signal(&[&format!("dc 1 {one}"), &format!("dc 2 {two}")])?;
        let mut s = base(1e-3);
        s.trigger.mode = TrigMode::Auto;
        let all = analyses(&rig.capture(s, CAPTURES)?);
        for (c, want) in [(0, one), (1, two)] {
            let got = reading(&all, c, "mean", |m| Some(m.mean))?;
            // The DAC is no voltage reference.
            near(&format!("CH{} level", c + 1), got, want, 0.25)?;
            seen.push(format!("{got:.2}"));
        }
    }
    Ok(format!("read {} V", seen.join(", ")))
}

/// The signal generator card's commands, read back on both channels.
fn generator_card(rig: &mut Rig) -> Check {
    let mut seen = Vec::new();
    // A square on both from the pins, the reference tone A440, and shapes of the DAC.
    let shapes = [
        (Shape::Square, 1000.0, 3.3),
        (Shape::Square, 440.0, 3.3),
        (Shape::Sine, 1000.0, 2.0),
        (Shape::Triangle, 2000.0, 2.0),
        (Shape::RampUp, 500.0, 2.0),
        (Shape::Pulse, 1000.0, 1.0),
        (Shape::Sine, 20e3, 2.0),
    ];
    for (shape, hz, level) in shapes {
        rig.signal(&["off"])?;
        let signal = Generated { shape, hz, level, offset: 1.65, ..Generated::default() };
        let lines = lines(&signal, true);
        let out = field(&rig.signal(&lines.iter().map(String::as_str).collect::<Vec<_>>())?, "hz")?;
        let mut s = base(1.0 / hz);
        s.trigger.mode = TrigMode::Auto;
        let all = analyses(&rig.capture(s, CAPTURES)?);
        for c in 0..2 {
            let what = format!("CH{} {} {hz} Hz", c + 1, shape.label());
            let got = reading(&all, c, "frequency", |m| m.freq)?;
            near(&format!("{what} frequency"), got, out, out * 0.002)?;
            let vpp = reading(&all, c, "Vpp", |m| Some(m.vpp))?;
            // The pins overshoot; the DAC's sizes are good to a few percent.
            near(&format!("{what} Vpp"), vpp, level, if level > 3.0 { 0.7 } else { 0.25 })?;
            seen.push(format!("{what} {vpp:.2} V"));
        }
    }
    Ok(seen.join(", "))
}

/// The part of the screen where channel `c` is away from the middle of its wave.
fn sounding(f: &Frame, c: usize) -> Result<f64, String> {
    let (_, d) = f.on_screen(c).ok_or("no samples")?;
    Ok(d.iter().filter(|&&v| (v - 1.65).abs() > 0.5).count() as f64 / d.len().max(1) as f64)
}

/// Fire the generator once and take the capture it sets off.
fn fired(rig: &mut Rig, s: Settings) -> Result<Arc<Frame>, String> {
    rig.scope.push(s);
    std::thread::sleep(Duration::from_secs(1));
    let seen = rig.scope.seq();
    rig.signal(&["fire"])?;
    let f = rig.scope.next(&s, seen, Duration::from_secs(5))?.ok_or("firing set off no capture")?;
    rig.last = Some(f.clone());
    Ok(f)
}

/// Bursts of cycles and gates, one burst when fired, and single edges, as the
/// generator card asks for them, on both channels.
fn bursts(rig: &mut Rig) -> Check {
    let mut seen = Vec::new();
    let square = Generated { shape: Shape::Square, hz: 1000.0, level: 2.0, offset: 1.65, ..Generated::default() };
    let cycles = Burst { cycles: 5, ..Burst::default() };
    let gate = Burst { kind: BurstKind::Gate, ..Burst::default() };
    // 20 ms on the screen: two periods of 10 ms.
    let mut s = base(2e-3);
    s.trigger.mode = TrigMode::Auto;
    for (what, burst, part) in [("5 cycles", cycles, 0.5), ("2 ms gate", gate, 0.2)] {
        rig.signal(&["off"])?;
        let lines = lines(&Generated { burst: Some(burst), ..square }, true);
        rig.signal(&lines.iter().map(String::as_str).collect::<Vec<_>>())?;
        for f in rig.capture(s, CAPTURES)? {
            for c in 0..2 {
                near(&format!("CH{} {what}", c + 1), sounding(&f, c)?, part, 0.02)?;
            }
        }
        seen.push(what.to_string());
    }
    // Once: the screen is quiet but for one burst from the trigger on.
    s.trigger.mode = TrigMode::Normal;
    s.trigger.level = 2.2;
    rig.signal(&["off"])?;
    let once = lines(&Generated { burst: Some(Burst { once: true, ..cycles }), ..square }, true);
    rig.signal(&once.iter().map(String::as_str).collect::<Vec<_>>())?;
    for _ in 0..3 {
        let f = fired(rig, s)?;
        for c in 0..2 {
            near(&format!("CH{} burst once", c + 1), sounding(&f, c)?, 0.25, 0.02)?;
        }
    }
    seen.push("once".to_string());
    rig.signal(&["off"])?;
    let edge = Burst { kind: BurstKind::Edge, ..Burst::default() };
    let edge = lines(&Generated { burst: Some(edge), ..square }, true);
    rig.signal(&edge.iter().map(String::as_str).collect::<Vec<_>>())?;
    for (slope, before, after) in [(Slope::Rising, 0.65, 2.65), (Slope::Falling, 2.65, 0.65)] {
        s.trigger.slope = slope;
        s.trigger.level = 1.65;
        let f = fired(rig, s)?;
        for c in 0..2 {
            let (_, d) = f.on_screen(c).ok_or("no samples")?;
            let mean = |part: &[f32]| part.iter().map(|&v| v as f64).sum::<f64>() / part.len().max(1) as f64;
            near(&format!("CH{} before the {slope:?} edge", c + 1), mean(&d[..d.len() / 10]), before, 0.25)?;
            near(&format!("CH{} after the {slope:?} edge", c + 1), mean(&d[2 * d.len() / 3..]), after, 0.25)?;
        }
        seen.push(format!("{slope:?} edge"));
    }
    Ok(seen.join(", "))
}

/// The frequency channel `c` shows between two times after the trigger, from its
/// upward crossings of the middle.
fn crossing_rate(f: &Frame, c: usize, from: f64, to: f64) -> Result<f64, String> {
    let d = f.ch[c].as_ref().ok_or("no samples")?;
    let r = f.range(from, to, d.len());
    // Counted once it is well above after having been well below: noise on a slow
    // slope crosses the middle more than once.
    let mut below = false;
    let mut ups = Vec::new();
    for i in r {
        if d[i] < 1.55 {
            below = true;
        } else if d[i] > 1.75 && below {
            below = false;
            ups.push(i);
        }
    }
    match ups.as_slice() {
        [first, .., last] => Ok((ups.len() - 1) as f64 / ((last - first) as f64 * f.dt)),
        _ => Ok(0.0),
    }
}

/// The largest distance from the middle between two times.
fn reach(f: &Frame, c: usize, from: f64, to: f64) -> Result<f64, String> {
    let d = f.ch[c].as_ref().ok_or("no samples")?;
    Ok(d[f.range(from, to, d.len())].iter().fold(0.0, |top, &v| f64::max(top, (v as f64 - 1.65).abs())))
}

/// The five modulations as the generator card asks for them, on both channels. A
/// square on CH2 of a second signal is not needed: the trigger is on the modulated
/// signal, and each look is over more than a period of the modulation.
fn modulations(rig: &mut Rig) -> Check {
    let mut seen = Vec::new();
    let sine = Generated { shape: Shape::Sine, hz: 10e3, level: 2.0, offset: 1.65, ..Generated::default() };
    let with = |kind| Modulation { kind, rate: 100.0, depth: 100.0, deviation: 5e3, other: 20e3, shift: 180.0 };
    // 20 ms on the screen: two periods of the modulation.
    let mut s = base(2e-3);
    s.trigger.mode = TrigMode::Auto;
    for kind in ModKind::ALL {
        rig.signal(&["off"])?;
        let lines = lines(&Generated { modulation: Some(with(kind)), ..sine }, true);
        rig.signal(&lines.iter().map(String::as_str).collect::<Vec<_>>())?;
        for f in rig.capture(s, CAPTURES)? {
            let (left, right) = (f.settings.t_left(), f.settings.t_right());
            for c in 0..2 {
                // Looks of 1 ms (10 periods of the carrier) all over the screen.
                let looks: Vec<f64> = (0..19).map(|i| left + (right - left) * i as f64 / 19.0).collect();
                let each = |get: &dyn Fn(f64) -> Result<f64, String>| {
                    let all = looks.iter().map(|&t| get(t)).collect::<Result<Vec<_>, _>>()?;
                    let low = all.iter().copied().fold(f64::INFINITY, f64::min);
                    let high = all.iter().copied().fold(0.0, f64::max);
                    Ok::<_, String>((low, high))
                };
                let (small, large) = each(&|t| reach(&f, c, t, t + 0.5e-3))?;
                let (slow, fast) = each(&|t| crossing_rate(&f, c, t, t + 1e-3))?;
                let what = |part: &str| format!("CH{} {} {part}", c + 1, kind.label());
                near(&what("largest"), large, 1.0, 0.2)?;
                match kind {
                    ModKind::Am => near(&what("smallest"), small, 0.0, 0.25)?,
                    ModKind::Ask => near(&what("smallest"), small, 0.0, 0.1)?,
                    ModKind::Fm => {
                        near(&what("slowest"), slow, 5.4e3, 800.0)?;
                        near(&what("fastest"), fast, 14.6e3, 800.0)?;
                    }
                    ModKind::Fsk => {
                        near(&what("slowest"), slow, 10e3, 300.0)?;
                        near(&what("fastest"), fast, 20e3, 600.0)?;
                    }
                    // A turn of half a period is one crossing more or less.
                    ModKind::Psk => near(&what("size throughout"), small, 1.0, 0.2)?,
                }
            }
        }
        seen.push(kind.label().to_string());
    }
    Ok(seen.join(", "))
}

/// A sequence the generator times, on both channels: three steps of 4 ms, over and over.
fn sequences(rig: &mut Rig) -> Check {
    let step = |hz, level| Step { hz, level, dwell: 4e-3 };
    let steps = [step(2e3, 2.0), step(5e3, 1.0), step(10e3, 2.0)];
    let sine = Generated { shape: Shape::Sine, level: 2.0, offset: 1.65, ..Generated::default() };
    let lines = sequence_lines(&sine, &steps, true, true);
    rig.signal(&lines.iter().map(String::as_str).collect::<Vec<_>>())?;
    // Triggered on the start of nothing in particular: each step is looked for in 20 ms.
    let mut s = base(2e-3);
    s.trigger.mode = TrigMode::Auto;
    let mut seen = Vec::new();
    for f in rig.capture(s, CAPTURES)? {
        let (left, right) = (f.settings.t_left(), f.settings.t_right());
        for c in 0..2 {
            // Looks of 1.5 ms every 0.5 ms; those within one step read it.
            let mut count = [0; 3];
            let mut t = left;
            while t + 1.5e-3 < right {
                let (hz, size) = (crossing_rate(&f, c, t, t + 1.5e-3)?, reach(&f, c, t, t + 1.5e-3)?);
                for (i, p) in steps.iter().enumerate() {
                    if (hz - p.hz).abs() < p.hz * 0.05 && (size - p.level / 2.0).abs() < 0.2 {
                        count[i] += 1;
                    }
                }
                t += 0.5e-3;
            }
            // A step of 4 ms has about five whole looks in it.
            if count.iter().any(|&n| n < 3) {
                return Err(format!("CH{}: the steps were seen {count:?} times", c + 1));
            }
        }
    }
    seen.push("three steps on both channels".to_string());
    Ok(seen.join(", "))
}

/// A square with an offset in each coupling. The VDS1022 does not ground an input
/// itself: the driver puts a grounded channel at 0 V.
fn couplings(rig: &mut Rig) -> Check {
    rig.signal(&["wave 1 square 1000 1 offset=2", "wave 2 square 1000 1 offset=1"])?;
    let mut seen = Vec::new();
    for (coupling, means, swing) in
        [(Coupling::DC, [2.0, 1.0], 1.0), (Coupling::AC, [0.0, 0.0], 1.0), (Coupling::GND, [0.0, 0.0], 0.0)]
    {
        let mut s = base(1e-3);
        s.trigger.mode = TrigMode::Auto;
        for c in &mut s.ch {
            c.coupling = coupling;
            c.offset_div = -1.0;
        }
        let all = analyses(&rig.capture(s, CAPTURES)?);
        for (c, want) in means.into_iter().enumerate() {
            let mean = reading(&all, c, "mean", |m| Some(m.mean))?;
            let vpp = reading(&all, c, "Vpp", |m| Some(m.vpp))?;
            let what = format!("CH{} {coupling:?}", c + 1);
            // The DAC is no voltage reference; ground is exact.
            let within = if coupling == Coupling::GND { 0.0 } else { 0.25 };
            near(&format!("{what} mean"), mean, want, within)?;
            near(&format!("{what} swing"), vpp, swing, if swing == 0.0 { 0.0 } else { 0.3 })?;
            seen.push(format!("{what} {mean:.2} V {vpp:.2} Vpp"));
        }
    }
    Ok(seen.join(", "))
}

/// What both channels read of one signal at several sensitivities: the swing in
/// volts, which must not depend on the range.
fn sensitivities(
    rig: &mut Rig,
    from: Settings,
    ranges: &[f64],
    what: &str,
    get: impl Fn(&ChanMeas) -> f64,
) -> Result<[Vec<f64>; 2], String> {
    let mut read: [Vec<f64>; 2] = Default::default();
    for &volts in ranges {
        let mut s = from;
        let range = VDIV.into_iter().find(|&v| v >= volts * 0.999).ok_or("no such range")?;
        for c in &mut s.ch {
            c.volts_per_div = range;
            // A signal from 0 V up is put around the middle of the screen.
            c.offset_div = if c.coupling == Coupling::AC { 0.0 } else { (-HIGH / 2.0 / volts).max(-4.0) };
        }
        let all = analyses(&rig.capture(s, CAPTURES)?);
        not_clipped(&all).map_err(|e| format!("{e} at {volts} V/div"))?;
        for (c, read) in read.iter_mut().enumerate() {
            read.push(reading(&all, c, what, |m| Some(get(m)))?);
        }
    }
    Ok(read)
}

/// Each reading against the one at the last, widest range.
fn agree(read: &[Vec<f64>; 2], ranges: &[f64], part: f64) -> Check {
    let mut text = Vec::new();
    for (c, read) in read.iter().enumerate() {
        let last = *read.last().ok_or("nothing read")?;
        for (&got, &volts) in read.iter().zip(ranges) {
            near(&format!("CH{} at {volts} V/div", c + 1), got, last, last * part)?;
        }
        let all: Vec<String> = read.iter().map(|v| format!("{v:.3}")).collect();
        text.push(format!("CH{} {}", c + 1, all.join(", ")));
    }
    Ok(format!("{} V at {ranges:?} V/div", text.join("; ")))
}

/// A 3.3 V square wave reads the same from 500 mV to 2 V a division.
fn ranges_of_a_square(rig: &mut Rig) -> Check {
    rig.signal(&["pair 1000"])?;
    let ranges = [0.5, 1.0, 2.0];
    let read = sensitivities(rig, base(500e-6), &ranges, "top - base", |m| m.top - m.base)?;
    agree(&read, &ranges, 0.04)
}

/// The DAC's smallest sine, about 0.4 Vpp, from 100 mV to 500 mV a division.
fn ranges_of_a_small_sine(rig: &mut Rig) -> Check {
    rig.signal(&["sine 2 1000 atten=18", "sine 1 1000 atten=18"])?;
    let ranges = [0.1, 0.2, 0.5];
    let read = sensitivities(rig, around_zero(500e-6), &ranges, "RMS", |m| m.rms)?;
    for read in &read {
        near("size of the small sine", read[0] * 2.0 * std::f64::consts::SQRT_2, 0.42, 0.1)?;
    }
    agree(&read, &ranges, 0.06)
}

/// Square waves on both channels, each with its own frequency and duty cycle.
fn square(rig: &mut Rig, hz: [f64; 2], duty: [f64; 2]) -> Check {
    let mut set = [(0.0, 0.0); 2];
    for c in 0..2 {
        let answer = rig.signal(&[&format!("square {} {} duty={}", c + 1, hz[c], duty[c])])?;
        set[c] = (field(&answer, "hz")?, field(&answer, "duty")? / 100.0);
    }
    // About five periods of the slower channel.
    let s = base(0.5 / hz[0].min(hz[1]));
    let frames = rig.capture(s, CAPTURES)?;
    let all = analyses(&frames);
    not_clipped(&all)?;
    let mut text = Vec::new();
    for c in 0..2 {
        let f = reading(&all, c, "frequency", |m| m.freq)?;
        near(&format!("CH{} frequency", c + 1), f, set[c].0, set[c].0 * 0.005)?;
        let swing = reading(&all, c, "amplitude", |m| Some(m.top - m.base))?;
        // A x1 probe passes only a few MHz: higher up, the amplitude says nothing.
        if set[c].0 <= 200e3 {
            near(&format!("CH{} amplitude", c + 1), swing, HIGH, 0.5)?;
        }
        text.push(format!("CH{} {f:.4e} Hz {swing:.2} V", c + 1));
        // Edges take too large a part of shorter periods.
        if set[c].0 <= 1.5e6 {
            let d = reading(&all, c, "duty", |m| m.duty)?;
            near(&format!("CH{} duty", c + 1), d, set[c].1, 0.02)?;
            text.push(format!("{:.1} %", d * 100.0));
        }
    }
    Ok(text.join(", "))
}

fn pair(rig: &mut Rig, hz: f64, delay: f64) -> Check {
    let answer = rig.signal(&[&format!("pair {hz} delay={:.0}ns", delay * 1e9)])?;
    let (hz, delay) = (field(&answer, "hz")?, field(&answer, "delay")? * 1e-9);
    let s = base(0.3 / hz);
    let frames = rig.capture(s, CAPTURES)?;
    let all = analyses(&frames);
    let got = mean(&all, "delay", |a| a.delay.map(|d| d.delay()))?;
    near("delay", got, delay, (delay * 0.01).max(2.0 * frames[0].dt))?;
    let phase = reading(&all, 1, "phase", |m| m.phase)?;
    let want = 360.0 * delay * hz;
    near("phase", phase, want, (720.0 * frames[0].dt * hz).max(3.0))?;
    Ok(format!("delay {got:.4e} s (set {delay:.4e}), phase {phase:.1}°"))
}

/// The DAC's sine waves in opposite phase, AC coupled.
fn sine(rig: &mut Rig) -> Check {
    rig.signal(&["sine 1 1000", "sine 2 1000 phase=180"])?;
    let mut s = base(1e-3);
    for c in &mut s.ch {
        (c.coupling, c.offset_div) = (Coupling::AC, 0.0);
    }
    s.trigger.level = 0.0;
    let frames = rig.capture(s, CAPTURES)?;
    let all = analyses(&frames);
    not_clipped(&all)?;
    let f = reading(&all, 0, "frequency", |m| m.freq)?;
    // It runs from the ESP32's internal oscillator, which is only roughly right.
    near("frequency", f, 1000.0, 150.0)?;
    let crest = reading(&all, 0, "crest factor", |m| m.crest)?;
    near("crest factor", crest, std::f64::consts::SQRT_2, 0.1)?;
    // Readings just either side of 180° have opposite signs.
    let phase = reading(&all, 1, "phase", |m| m.phase.map(f64::abs))?;
    near("phase", phase, 180.0, 5.0)?;
    let full = reading(&all, 0, "Vpp", |m| Some(m.vpp))?;
    rig.signal(&["sine 1 1000 atten=6", "sine 2 1000 phase=180"])?;
    let half = reading(&analyses(&rig.capture(s, CAPTURES)?), 0, "Vpp", |m| Some(m.vpp))?;
    near("Vpp at -6 dB over Vpp", half / full, 0.5, 0.08)?;
    Ok(format!("{f:.1} Hz, crest {crest:.3}, phase {phase:.1}°, {full:.2} V and {half:.2} V"))
}

/// One channel switched off altogether: the other keeps reading correctly, and the
/// scope hands out at least as many captures as with both.
fn one_channel(rig: &mut Rig) -> Check {
    rig.signal(&["square 1 1000000", "square 2 1000000"])?;
    let mut text = Vec::new();
    // Where the sample rate is at its limit, and where a capture is slow to fetch.
    for tdiv in [500e-9, 200e-6] {
        let mut rates = Vec::new();
        for on in [[true, true], [true, false], [false, true]] {
            let mut s = base(tdiv);
            for c in 0..2 {
                s.ch[c].on = on[c];
            }
            s.sanitize();
            let mut frames = rig.capture(s, 1)?;
            let from = Instant::now();
            let first = frames[0].seq;
            std::thread::sleep(Duration::from_millis(1500));
            let last = rig.scope.latest().ok_or("no capture")?;
            rates.push((last.seq - first) as f64 / from.elapsed().as_secs_f64());
            frames = rig.capture(s, CAPTURES)?;
            for c in 0..2 {
                if frames.iter().any(|f| f.ch[c].is_some() != on[c]) {
                    return Err(format!(
                        "CH{} is {} but captures say otherwise",
                        c + 1,
                        if on[c] { "on" } else { "off" }
                    ));
                }
            }
            // At the fastest sample rate, a changed rate would show as a wrong frequency.
            if tdiv < 1e-6 {
                let all = analyses(&frames);
                for c in (0..2).filter(|&c| on[c]) {
                    let hz = reading(&all, c, "frequency", |m| m.freq)?;
                    near(&format!("CH{} frequency", c + 1), hz, 1e6, 1e4)?;
                }
            }
        }
        for alone in [rates[1], rates[2]] {
            if alone < 0.85 * rates[0] {
                return Err(format!("{alone:.0} captures/s with one channel, {:.0} with both", rates[0]));
            }
        }
        text.push(format!(
            "{}/div: {:.0} captures/s with both, {:.0} CH1 alone, {:.0} CH2 alone",
            fmt_si(tdiv, "s"),
            rates[0],
            rates[1],
            rates[2]
        ));
    }
    Ok(text.join("; "))
}

/// Two pulses of different widths: readings limited to one of them see only that one.
fn gated_readings(rig: &mut Rig) -> Check {
    rig.signal(&["clear", "pulse 1 100us 200us", "pulse 1 300us 200us", "run"])?;
    let mut s = base(100e-6);
    s.hpos = 0.9;
    // At the end of the long pulse; the short one ran from -800 to -700 µs.
    (s.trigger.kind, s.trigger.width_is, s.trigger.width) = (TrigKind::Pulse, WidthIs::Longer, 200e-6);
    s.trigger.mode = TrigMode::Normal;
    let frames = rig.capture(s, CAPTURES)?;
    let mut text = Vec::new();
    for (from, to, want) in [(-850e-6, -650e-6, 100e-6), (-350e-6, 50e-6, 300e-6)] {
        let delay = DelaySettings::default();
        let all: Vec<Analysis> = frames.iter().map(|f| analysis::analyze(f, from, to, &delay, MathOp::Off)).collect();
        let width = reading(&all, 0, "positive width", |m| m.pos_width)?;
        near("width between the cursors", width, want, 3e-6)?;
        let level = reading(&all, 0, "mean", |m| Some(m.mean))?;
        near("mean between the cursors", level, HIGH * want / (to - from), 0.3)?;
        text.push(format!("{} to {}: {}", fmt_si(from, "s"), fmt_si(to, "s"), fmt_si(width, "s")));
    }
    Ok(text.join(", "))
}

/// Every triggered capture goes into the history with its time; saved and read again
/// they are the same.
fn capture_history(rig: &mut Rig) -> Check {
    rig.signal(&["clear", "pulse 1 100us 100us", "run period=200ms"])?;
    let mut s = base(100e-6);
    (s.trigger.mode, s.hpos) = (TrigMode::Normal, 0.3);
    rig.scope.core.send(Command::ClearTimeline);
    rig.capture(s, 10)?;
    let kept: Vec<Arc<Frame>> = {
        let timeline = rig.scope.core.timeline().read();
        let own: Vec<usize> = (0..timeline.marks().len()).filter(|&i| timeline.marks()[i].made.settings == s).collect();
        let newest = &own[own.len().saturating_sub(8)..];
        newest.iter().filter_map(|&i| timeline.capture(i)).map(Arc::new).collect()
    };
    if kept.len() != 8 || kept.iter().any(|f| !f.triggered || f.settings != s) {
        return Err(format!("{} captures kept", kept.len()));
    }
    // One burst each 200 ms, so one capture for each.
    let steps: Vec<f64> = kept.windows(2).map(|w| w[1].time - w[0].time).collect();
    for step in &steps {
        near("time from one capture to the next", *step, 0.2, 0.06)?;
    }
    let text = export::to_series(kept.iter().map(|f| &**f));
    let back = export::from_series(&text, s)?;
    let same = |(a, b): (&export::Capture, &Arc<Frame>)| {
        (a.frame.time - b.time).abs() < 1e-5
            && a.frame.ch[0].as_ref().zip(b.ch[0].as_ref()).is_some_and(|(x, y)| x.len() == y.len())
    };
    if back.len() != 8 || !back.iter().zip(&kept).all(same) {
        return Err("the saved series reads back differently".into());
    }
    let mean = steps.iter().sum::<f64>() / steps.len() as f64;
    Ok(format!("8 kept, {} apart, {:.0} kB as a file", fmt_si(mean, "s"), text.len() as f64 / 1e3))
}

/// Pulses of two widths and a frequency that changes: the search finds each.
fn search_events(rig: &mut Rig) -> Check {
    rig.signal(&["clear", "pulse 1 200us 200us", "pulse 1 40us 200us", "pulse 1 200us 200us", "run"])?;
    let mut s = base(200e-6);
    s.trigger.mode = TrigMode::Normal;
    (s.trigger.kind, s.trigger.width_is, s.trigger.width) = (TrigKind::Pulse, WidthIs::Shorter, 80e-6);
    // Triggered at the end of the short pulse; the long one after it starts 400 µs on.
    s.hpos = 0.5;
    let frames = rig.capture(s, CAPTURES)?;
    let refs: Vec<&Frame> = frames.iter().map(|f| &**f).collect();
    let find = |q: search::Query| search::search(&refs, &q, s.t_left(), s.t_right());
    let q = search::Query { what: search::What::Pulse, width: 80e-6, ..Default::default() };
    let short = find(q);
    if short.len() != CAPTURES {
        return Err(format!("{} short pulses in {CAPTURES} captures", short.len()));
    }
    let long = find(search::Query { width_is: WidthIs::Equal, width: 200e-6, ..q });
    if long.len() < CAPTURES {
        return Err(format!("{} long pulses in {CAPTURES} captures", long.len()));
    }
    // Edges: both directions of three pulses at most, the short one's among them.
    let edges = find(search::Query { either: true, ..Default::default() });
    if edges.len() < 4 * CAPTURES {
        return Err(format!("only {} edges", edges.len()));
    }
    // The DAC gives a level in between: a runt among full pulses is not possible with
    // the generator's pattern, so only that none is found is checked.
    let runts = find(search::Query { what: search::What::Runt, ..Default::default() });
    if !runts.is_empty() {
        return Err(format!("{} runts in full pulses: {}", runts.len(), runts[0].text));
    }
    Ok(format!("{} short, {} long pulses, {} edges", short.len(), long.len(), edges.len()))
}

/// A log with a row each half second follows a level that changes.
fn slow_log(rig: &mut Rig) -> Check {
    rig.signal(&["dc 1 0.8"])?;
    let mut s = base(1e-3);
    s.trigger.mode = TrigMode::Auto;
    rig.capture(s, 1)?;
    let setup = logger::Setup { interval: 0.5, of: [true, false, false, false, false], metrics: vec![Metric::Mean] };
    let log = Logger::start(&setup, MathOp::Off, None)?;
    rig.scope.core.send(LoggerCommand::Start(Box::new(log)));
    rig.scope.core.send(LoggerCommand::Running(true));
    std::thread::sleep(Duration::from_millis(1700));
    rig.signal(&["dc 1 2.5"])?;
    std::thread::sleep(Duration::from_millis(1700));
    rig.scope.core.send(LoggerCommand::Close);
    let log = rig.scope.core.logger().read();
    let log = log.as_ref().ok_or("the log is gone")?;
    if !(6..=8).contains(&log.rows.len()) {
        return Err(format!("{} rows in 3.4 s", log.rows.len()));
    }
    let level = |r: &logger::Row| r.cells[0].map(|c| c.mean).ok_or("a row without a value");
    let (first, last) = (level(&log.rows[0])?, level(&log.rows[log.rows.len() - 1])?);
    near("level in the first row", first, 0.8, 0.25)?;
    near("level in the last row", last, 2.5, 0.25)?;
    let captures: u32 = log.rows.iter().map(|r| r.captures).sum();
    Ok(format!("{} rows of {captures} captures, {first:.2} V then {last:.2} V", log.rows.len()))
}

/// Charge counted through an imagined 10 Ω shunt: a 20 Hz square on CH1 (mean 1.65 V,
/// so 165 mA) and 1 V on CH2, from every sample and from captures.
fn charge_count(rig: &mut Rig) -> Check {
    rig.signal(&["square 1 20", "dc 2 1"])?;
    let count = |rig: &mut Rig, tdiv: f64, gapless: bool| -> Result<String, String> {
        let mut s = base(tdiv);
        s.ch[0].volts_per_amp = 10.0;
        s.ch[1].offset_div = 0.0;
        s.trigger.mode = TrigMode::Auto;
        rig.scope.core.send(Command::Scrollback(gapless));
        rig.capture(s, 1)?;
        rig.scope.core.send(ChargeCommand::Start);
        rig.scope.core.send(ChargeCommand::On(true));
        std::thread::sleep(Duration::from_secs(6));
        rig.scope.core.send(ChargeCommand::On(false));
        let total = rig.scope.core.charge().read().total();
        let watt_hours = total.watt_hours.ok_or("no energy")?;
        let amps = total.amp_hours * 3600.0 / total.time;
        near("seconds counted", total.time, 6.0, 0.8)?;
        // Captures of 10 ms/div hold two periods, so each has the right mean.
        near("mean current", amps, HIGH / 2.0 / 10.0, 0.008)?;
        // CH2 is level, so the energy is its voltage times the charge.
        near("mean voltage", watt_hours / total.amp_hours, 1.0, 0.1)?;
        if total.is_estimate() == gapless {
            return Err(format!("{:.1} % of the time seen", total.share() * 100.0));
        }
        Ok(format!("{:.1} mA over {:.1} s, {:.0} % seen", amps * 1e3, total.time, total.share() * 100.0))
    };
    let whole = count(rig, 0.1, true);
    let estimate = whole.as_ref().ok().map(|_| count(rig, 0.01, false));
    rig.scope.core.send(Command::Scrollback(false));
    rig.scope.core.send(Command::ClearTimeline);
    let (whole, estimate) = (whole?, estimate.ok_or("not run")??);
    Ok(format!("every sample: {whole}; captures: {estimate}"))
}

/// A mask from a square wave passes it, and fails it once its duty cycle changes.
fn mask_test(rig: &mut Rig) -> Check {
    rig.signal(&["square 1 1000"])?;
    let s = base(200e-6);
    let first = rig.capture(s, 1)?;
    let vdiv = s.ch[0].vdiv();
    let envelope =
        Envelope::around(&first[0], 0, s.t_left(), s.t_right(), 0.2 * s.tdiv(), 0.4 * vdiv).ok_or("no mask")?;
    let run = |rig: &mut Rig| -> Result<(u64, u64), String> {
        rig.scope.core.send(MaskCommand::Running(true));
        std::thread::sleep(Duration::from_millis(1500));
        rig.scope.core.send(MaskCommand::Running(false));
        let t = rig.scope.core.mask().read();
        Ok((t.passed, t.failed))
    };
    rig.scope.core.send(MaskCommand::Set(Mask { envelopes: vec![envelope], zones: Vec::new() }));
    let good = run(rig)?;
    rig.signal(&["square 1 1000 duty=30"])?;
    std::thread::sleep(Duration::from_millis(300));
    let bad = run(rig)?;
    rig.scope.core.send(MaskCommand::Set(Mask::default()));
    if good.0 < 20 || good.1 > 0 {
        return Err(format!("the same signal: {} passed, {} failed", good.0, good.1));
    }
    if bad.1 < 20 || bad.0 > 0 {
        return Err(format!("another duty cycle: {} passed, {} failed", bad.0, bad.1));
    }
    Ok(format!("the same signal passed {} times, with 30 % duty it failed {} times", good.0, bad.1))
}

/// The DAC's sine as a single tone, and a square wave's spectrum held over many
/// captures.
fn spectrum_quality(rig: &mut Rig) -> Check {
    rig.signal(&["sine 1 10000"])?;
    let mut s = base(100e-6);
    (s.ch[0].coupling, s.ch[0].offset_div, s.trigger.level) = (Coupling::AC, 0.0, 0.0);
    let frames = rig.capture(s, CAPTURES)?;
    let d = frames[0].ch[0].as_ref().ok_or("no CH1")?;
    let q = spectrum::quality(d, frames[0].dt).ok_or("no quality")?;
    near("fundamental", q.fundamental, 10e3, 1500.0)?;
    // A coarse DAC: some distortion, but a recognisable sine.
    if !(0.001..0.15).contains(&q.thd) || !(15.0..55.0).contains(&q.sinad) || q.sfdr < q.sinad - 3.0 {
        return Err(format!("{q:?}"));
    }
    rig.signal(&["square 1 1000"])?;
    let frames = rig.capture(base(2e-3), CAPTURES)?;
    let mut text = Vec::new();
    let mut levels = Vec::new();
    for mode in [TraceMode::PeakHold, TraceMode::Average, TraceMode::MinHold] {
        let mut hold = Hold::default();
        for f in &frames {
            let d = f.ch[0].as_ref().ok_or("no CH1")?;
            hold.add(mode, spectrum::spectrum(d, f.dt, Window::FlatTop).ok_or("no spectrum")?);
        }
        let held = hold.result(mode).ok_or("nothing held")?;
        let found = held.markable(8, 6.0);
        let first = found.first().ok_or("no peak")?;
        near("held fundamental", first.hz, 1000.0, 25.0)?;
        let third = found.iter().any(|c| held.harmonic(c.hz, first.hz) == Some(3));
        if !third {
            return Err(format!("no third harmonic in {}", mode.label()));
        }
        levels.push(held.level_at(5000.0));
        text.push(format!("{} {:.1} dB", mode.label(), first.db));
    }
    if !(levels[0] >= levels[1] && levels[1] >= levels[2]) {
        return Err(format!("peak, average and minimum out of order: {levels:?}"));
    }
    Ok(format!(
        "sine THD {:.2} %, SINAD {:.1} dB, SFDR {:.1} dB; square: {}",
        q.thd * 100.0,
        q.sinad,
        q.sfdr,
        text.join(", ")
    ))
}

/// A capture compared with an earlier one: the same signal differs by noise, a level
/// lower by the difference.
fn compare_reference(rig: &mut Rig) -> Check {
    rig.signal(&["dc 1 2.5"])?;
    let mut s = base(1e-3);
    s.trigger.mode = TrigMode::Auto;
    let reference = rig.capture(s, 1)?[0].clone();
    let room = (0.2 * s.tdiv(), 0.4 * s.ch[0].vdiv());
    let against = |f: &Frame| analysis::compare(f, &reference, 0, s.t_left(), s.t_right(), room).ok_or("nothing");
    let same = against(&rig.capture(s, 2)?[1])?;
    if same.rms > 0.1 || same.outside > 0.01 {
        return Err(format!("the same level: RMS {:.3} V, {:.1} % outside", same.rms, same.outside * 100.0));
    }
    rig.signal(&["dc 1 0.8"])?;
    let lower = against(&rig.capture(s, 2)?[1])?;
    near("RMS difference", lower.rms, 1.7, 0.3)?;
    near("part outside", lower.outside, 1.0, 0.01)?;
    Ok(format!("same level: RMS {:.3} V; 1.7 V lower: RMS {:.2} V, all outside", same.rms, lower.rms))
}

/// Five seconds of every sample at 100 kS/s: each period of a 1 kHz square has to
/// be 100 samples, so none is missing and none is there twice.
fn gapless_recording(rig: &mut Rig) -> Check {
    rig.signal(&["square 1 1000"])?;
    let s = base(5e-3);
    let file = std::env::temp_dir().join("ownoscope-bench-record.csv");
    rig.scope.push(s);
    let text = rig.scope.record(&s, file.clone(), 5.0)?;
    let csv = std::fs::read_to_string(&file).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(&file);
    let ch1: Vec<f32> = csv.lines().skip(1).filter_map(|l| l.split(',').nth(1)?.parse().ok()).collect();
    if !text.contains("no gaps") || ch1.len() != 500_000 {
        return Err(format!("{} samples: {text}", ch1.len()));
    }
    let edges = measure::edges(&ch1, 0.0, 1.0, HIGH / 2.0, 0.5, Slope::Rising);
    let periods: Vec<f64> = edges.windows(2).map(|w| w[1] - w[0]).collect();
    // The first may be cut off by the start of the file.
    let wrong = periods.iter().skip(1).filter(|&&p| (p - 100.0).abs() > 2.0).count();
    if periods.len() < 4990 || wrong > 0 {
        return Err(format!("{} periods, {wrong} of them not 100 samples", periods.len()));
    }
    let mean = periods.iter().skip(1).sum::<f64>() / (periods.len() - 1) as f64;
    Ok(format!("500000 samples, {} periods of {mean:.4} samples each, none off by more than 2", periods.len()))
}

/// The scrollback's reading without gaps: at each timebase the timeline holds one
/// stretch in which every period of a square is as long as it was sent, the program's
/// trigger puts the edge at 0, and Normal mode shows what does not trigger.
fn scrollback(rig: &mut Rig) -> Check {
    rig.scope.core.send(Command::Scrollback(true));
    let result = scrollback_at(rig);
    rig.scope.core.send(Command::Scrollback(false));
    rig.scope.core.send(Command::ClearTimeline);
    result
}

/// A short pulse among long ones, five times a second: a search over the scrollback's
/// continuous stretch finds every one, with the scope going on.
fn timeline_search(rig: &mut Rig) -> Check {
    rig.signal(&["clear", "pulse 1 200us 200us", "pulse 1 40us 200us", "run period=200ms"])?;
    rig.scope.core.send(Command::Scrollback(true));
    rig.scope.core.send(Command::ClearTimeline);
    rig.scope.push(base(5e-3));
    std::thread::sleep(Duration::from_secs(6));
    let timeline = rig.scope.core.timeline();
    let span = timeline.read().span();
    let q =
        search::Query { what: search::What::Pulse, width_is: WidthIs::Shorter, width: 100e-6, ..Default::default() };
    let found = span.and_then(|(_, newest)| {
        let progress = Default::default();
        timeline_search::search(timeline, &q, &Default::default(), newest - 4.0, newest, &progress)
    });
    rig.scope.core.send(Command::Scrollback(false));
    rig.scope.core.send(Command::ClearTimeline);
    let found = found.ok_or("nothing on the timeline")?;
    let n = found.hits.len();
    if !(19..=21).contains(&n) {
        return Err(format!("{n} short pulses found in 4 s, not 20"));
    }
    for pair in found.hits.windows(2) {
        near("time from one short pulse to the next", pair[1].at() - pair[0].at(), 0.2, 0.002)?;
    }
    Ok(format!("{n} short pulses in 4 s, 200 ms apart"))
}

/// Decoded frames are found: a byte every 200 ms over the scrollback's continuous
/// stretch, and an I2C address in kept captures.
fn frame_search(rig: &mut Rig) -> Check {
    rig.signal(&["clear", "uart 1 9600 8N1 31 5a 33", "run period=200ms"])?;
    rig.scope.core.send(Command::Scrollback(true));
    rig.scope.core.send(Command::ClearTimeline);
    let mut s = base(5e-3);
    s.trigger.slope = Slope::Falling;
    rig.scope.push(s);
    std::thread::sleep(Duration::from_secs(6));
    let q = search::Query { what: search::What::Frame, value: 0x5A, ..Default::default() };
    let mut decoding = Decoding::default();
    decoding.uart.baud = 9600;
    let find = |rig: &Rig, q: &search::Query, d: &Decoding, seconds: f64| {
        let timeline = rig.scope.core.timeline();
        let newest = timeline.read().span().map_or(0.0, |s| s.1);
        timeline_search::search(timeline, q, d, newest - seconds, newest, &Default::default())
    };
    let found = find(rig, &q, &decoding, 4.0);
    let faults = find(rig, &search::Query { wanted: search::Wanted::Error, ..q }, &decoding, 4.0);
    rig.scope.core.send(Command::Scrollback(false));
    rig.scope.core.send(Command::ClearTimeline);
    let (found, faults) = found.zip(faults).ok_or("the search was cancelled")?;
    let n = found.hits.len();
    if !(19..=21).contains(&n) || !faults.hits.is_empty() {
        return Err(format!("byte 5A found {n} times in 4 s, not 20; {} errors", faults.hits.len()));
    }
    for pair in found.hits.windows(2) {
        near("time from one 5A to the next", pair[1].at() - pair[0].at(), 0.2, 0.002)?;
    }
    // Captures of an I2C write, searched for its address.
    rig.signal(&["stop", "clear", "i2c 50 w 00 a5 ff", "run period=20ms"])?;
    let mut s = base(50e-6);
    (s.trigger.slope, s.trigger.source, s.trigger.mode, s.hpos) = (Slope::Falling, Chan::CH2, TrigMode::Normal, 0.1);
    rig.capture(s, 3)?;
    rig.scope.core.send(Command::ClearTimeline);
    rig.capture(s, 10)?;
    let q = search::Query { wanted: search::Wanted::Address, value: 0x50, read: Some(false), ..q };
    let decoding = Decoding { protocol: Protocol::I2c, ..Decoding::default() };
    let marks = rig.scope.core.timeline().read().marks().len();
    let writes = find(rig, &q, &decoding, 60.0).ok_or("cancelled")?.hits.len();
    let reads = find(rig, &search::Query { read: Some(true), ..q }, &decoding, 60.0).ok_or("cancelled")?.hits.len();
    // One triggered on an edge within a transfer holds no address, and a capture may
    // arrive while the marks are counted.
    if writes * 5 < marks * 4 || writes > marks + 2 || marks < 10 || reads != 0 {
        return Err(format!("{writes} writes to 50 and {reads} reads found in {marks} captures"));
    }
    Ok(format!("{n} of byte 5A in 4 s; write to 50 in {writes} of {marks} captures"))
}

/// The periods of CH1 in the `seconds` that ended a moment ago, in samples.
fn kept_periods(rig: &Rig, seconds: f64) -> Result<Vec<f64>, String> {
    let timeline = rig.scope.core.timeline().read();
    let (_, newest) = timeline.span().ok_or("nothing on the timeline")?;
    let view = timeline.view(newest - seconds / 2.0, seconds, 1_000_000).ok_or("no view")?;
    let cs = &view.made.settings.ch[0];
    let d: Vec<f32> = view.ch[0].as_ref().ok_or("no CH1")?.iter().map(|&x| cs.volts(x as f64) as f32).collect();
    if (d.len() as f64) < 0.9 * seconds / view.dt {
        return Err(format!("only {} samples without a gap", d.len()));
    }
    // With peak detect each pair is a lowest and a highest reading: their middle
    // crosses the level once at an edge.
    let step = if view.made.settings.peak() { 2 } else { 1 };
    let d: Vec<f32> = d.chunks(step).map(|c| c.iter().sum::<f32>() / c.len() as f32).collect();
    let edges = measure::edges(&d, 0.0, 1.0, HIGH / 2.0, 0.5, Slope::Rising);
    Ok(edges.windows(2).map(|w| (w[1] - w[0]) * step as f64).collect())
}

fn scrollback_at(rig: &mut Rig) -> Check {
    let mut text = Vec::new();
    // Timebase, the square's frequency, peak detect, seconds looked at.
    for (tdiv, hz, peak, seconds) in [
        (5e-3, 1000.0, false, 4.0),
        (20e-3, 200.0, false, 3.0),
        (200e-3, 20.0, false, 4.0),
        (1.0, 4.0, false, 6.0),
        (1.0, 4.0, true, 6.0),
    ] {
        rig.signal(&[&format!("square 1 {hz}")])?;
        let mut s = base(tdiv);
        s.ch[1].on = true;
        if peak {
            s.acquire = Acquire::Peak;
        }
        rig.scope.push(s);
        std::thread::sleep(Duration::from_secs_f64(seconds + 1.0 + 12.0 * tdiv));
        let name = format!("{}/div{}", fmt_si(tdiv, "s"), if peak { " peak" } else { "" });
        let periods = kept_periods(rig, seconds).map_err(|e| format!("{name}: {e}"))?;
        let want = s.sample_rate() / hz;
        let wrong = periods.iter().filter(|&&p| (p - want).abs() > 0.02 * want + 2.0).count();
        if (periods.len() as f64) < 0.8 * seconds * hz || wrong > 0 {
            return Err(format!("{name}: {} periods, {wrong} of them not {want} samples", periods.len()));
        }
        let f = rig.scope.latest().ok_or("no picture")?;
        if s.roll() {
            if !f.rolling {
                return Err(format!("{name}: the screen does not roll"));
            }
        } else {
            let d = f.ch[0].as_ref().ok_or("no CH1")?;
            let (before, after) = (f.value_at(d, -0.1 / hz), f.value_at(d, 0.1 / hz));
            if !f.triggered || before.is_none_or(|v| v > HIGH / 2.0) || after.is_none_or(|v| v < HIGH / 2.0) {
                return Err(format!("{name}: no rising edge at the trigger point: {before:?} {after:?}"));
            }
        }
        text.push(format!("{name}: {} periods", periods.len()));
    }
    // Normal mode with a level the signal never reaches.
    let mut s = base(5e-3);
    (s.trigger.mode, s.trigger.level) = (TrigMode::Normal, 4.5);
    rig.signal(&["square 1 1000"])?;
    rig.scope.push(s);
    std::thread::sleep(Duration::from_secs(1));
    if !rig.scope.latest().is_some_and(|f| f.rolling && !f.triggered) {
        return Err("Normal mode without a trigger shows no moving trace".into());
    }
    kept_periods(rig, 0.5)?;
    // And with one it does: single captures, which then stay.
    s.trigger.level = HIGH / 2.0;
    let f = rig.capture(s, 3)?;
    if f.iter().any(|f| !f.triggered || f.rolling) {
        return Err("Normal mode did not trigger".into());
    }
    Ok(text.join(", "))
}

/// `--capture` on the scope that is already open: auto set, then several captures
/// with their readings.
fn capture_for_scripts(rig: &mut Rig) -> Check {
    rig.signal(&["square 1 2000"])?;
    let file = std::env::temp_dir().join("ownoscope-bench-capture.csv");
    let mut args = vec!["--capture".to_string(), file.display().to_string()];
    args.extend(["--count", "5", "--json", "--autoset"].map(String::from));
    let o = capture::Options::parse(&args)?;
    // It opens the scope for itself.
    rig.release_scope();
    let metrics = [Metric::Frequency, Metric::Duty];
    let out = capture::run(&o, Settings::default(), &metrics, DelaySettings::default(), &Default::default());
    rig.take_scope();
    let v: serde_json::Value = serde_json::from_str(&out?).map_err(|e| e.to_string())?;
    let captures = v["captures"].as_array().ok_or("no list of captures")?;
    for c in captures {
        let hz = c["channels"][0]["readings"]["Frequency"].as_f64().ok_or("a capture without a frequency")?;
        near("frequency", hz, 2000.0, 20.0)?;
    }
    let text = std::fs::read_to_string(&file).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(&file);
    let kept = export::from_series(&text, Settings::default())?.len();
    if captures.len() != 5 || kept != 5 {
        return Err(format!("{} captures listed, {kept} in the file", captures.len()));
    }
    Ok("auto set, 5 captures in the file, 2 kHz in each".into())
}

/// The power of a square wave's fundamental, its third harmonic as the channel
/// beside it, and the bandwidth that holds 90 % of the power.
fn channel_power(rig: &mut Rig) -> Check {
    rig.signal(&["square 1 2000"])?;
    let frames = rig.capture(base(2e-3), 1)?;
    let f = &frames[0];
    let (_, d) = f.on_screen(0).ok_or("no CH1")?;
    let spec = spectrum::spectrum(d, f.dt, Window::KAISER_DEFAULT).ok_or("no spectrum")?;
    let setup = ChannelSetup { on: true, centre: 2000.0, width: 1000.0, spacing: 4000.0, percent: 90.0 };
    // The channel below would reach past 0 Hz.
    let [None, Some(main), Some(above)] = setup.powers(&spec) else {
        return Err("not the channels expected".into());
    };
    let rms = HIGH * 2.0 / std::f64::consts::PI / std::f64::consts::SQRT_2;
    near("channel power as RMS", main.sqrt(), rms, 0.1)?;
    near("third harmonic", 10.0 * (above / main).log10(), -9.54, 1.0)?;
    let (a, b) = spec.occupied(0.0, 40e3, 0.9).ok_or("no occupied bandwidth")?;
    if !(a > 1500.0 && a < 2500.0 && b > 5500.0) {
        return Err(format!("90 % of the power from {a:.0} to {b:.0} Hz"));
    }
    let beside = 10.0 * (above / main).log10();
    Ok(format!("{:.3} V RMS, third harmonic {beside:.2} dBc, 90 % from {a:.0} to {b:.0} Hz", main.sqrt()))
}

/// The frequency counter against the generator's own clock.
fn frequency_counter(rig: &mut Rig) -> Check {
    let answer = rig.signal(&["square 1 12345"])?;
    let want = field(&answer, "hz")?;
    let s = base(2e-3);
    let mut counter = Counter::default();
    let mut single = 0.0;
    for f in rig.capture(s, 20)? {
        let (_, d) = f.on_screen(0).ok_or("no CH1")?;
        let r = counter::count(d, f.dt, analysis::min_swing(&f.settings, 0))?;
        single = r.sigma;
        counter.add(f.time, r, 100.0);
    }
    let t = counter.total().ok_or("no reading")?;
    // The two crystals may differ by this much.
    near("frequency", t.hz, want, 2e-4 * want)?;
    if t.captures < 20 || t.sigma > 2e-5 * want {
        return Err(format!("± {:.3} Hz from {} captures", t.sigma, t.captures));
    }
    Ok(format!(
        "{} ({:+.0} ppm), ± {:.4} Hz; one capture ± {single:.3} Hz",
        counter::text(t.hz, t.sigma),
        1e6 * (t.hz / want - 1.0),
        t.sigma
    ))
}

/// A correction that says the signal arrives at half its size: it must come out
/// doubled, and the samples as captured be kept.
fn probe_correction(rig: &mut Rig) -> Check {
    rig.signal(&["square 1 1000"])?;
    let point = |hz, gain_db| bode::Point { hz, gain_db, phase_deg: 0.0, coherence: None };
    let curve = Correction::new(&[point(1.0, 0.0), point(10.0, -6.0206)]).ok_or("no curve")?;
    let s = base(1e-3);
    let plain = analyses(&rig.capture(s, CAPTURES)?);
    let before = reading(&plain, 0, "amplitude", |m| Some(m.top - m.base))?;
    rig.scope.correct(&[Some(Arc::new(curve)), None, None, None]);
    let frames = rig.capture(s, CAPTURES);
    rig.scope.correct(&Default::default());
    let frames = frames?;
    if frames.iter().any(|f| f.unprocessed[0].is_none() || f.unprocessed[1].is_some()) {
        return Err("the samples as captured were not kept as they should be".into());
    }
    let all = analyses(&frames);
    let after = reading(&all, 0, "amplitude", |m| Some(m.top - m.base))?;
    near("corrected amplitude", after, 2.0 * before, 0.3)?;
    near("frequency", reading(&all, 0, "frequency", |m| m.freq)?, 1000.0, 10.0)?;
    Ok(format!("{before:.2} V read as {after:.2} V"))
}

fn spectrum_of_a_square(rig: &mut Rig) -> Check {
    rig.signal(&["square 1 1000"])?;
    let frames = rig.capture(base(2e-3), 1)?;
    let f = &frames[0];
    let d = f.ch[0].as_ref().ok_or("no CH1")?;
    let spec = spectrum::spectrum(d, f.dt, Window::FlatTop).ok_or("no spectrum")?;
    let found = spec.components(3);
    if found.len() < 3 {
        return Err(format!("only {} components", found.len()));
    }
    let mut text = Vec::new();
    for (k, c) in found.iter().enumerate() {
        let n = (2 * k + 1) as f64;
        near(&format!("harmonic {n}"), c.hz, 1000.0 * n, 25.0)?;
        let below = (c.db - found[0].db) as f64;
        near(&format!("harmonic {n} level"), below, -20.0 * n.log10(), 1.5)?;
        text.push(format!("{:.0} Hz {below:.1} dB", c.hz));
    }
    Ok(text.join(", "))
}

/// A serial test: the words sent and the format.
#[derive(Clone)]
struct Serial {
    cfg: UartSettings,
    words: Vec<u16>,
    /// Which word is spoiled, and how.
    fault: Option<(usize, FrameError)>,
}

impl Serial {
    fn new(baud: u32, format: UartSettings, words: Vec<u16>) -> Serial {
        Serial { cfg: UartSettings { baud, ..format }, words, fault: None }
    }

    /// The generator command that sends this on a channel, starting at `at` seconds.
    fn command(&self, ch: usize, at: f64) -> String {
        let c = &self.cfg;
        let parity = match c.parity {
            Parity::None => 'N',
            Parity::Even => 'E',
            Parity::Odd => 'O',
        };
        let words: Vec<String> = self.words.iter().map(|w| format!("{w:x}")).collect();
        let mut line = format!(
            "uart {} {} {}{parity}{} {} at={:.0}ns",
            ch + 1,
            c.baud,
            c.data_bits,
            c.stop_bits,
            words.join(" "),
            at * 1e9
        );
        if c.msb_first {
            line.push_str(" order=msb");
        }
        if c.inverted {
            line.push_str(" idle=low");
        }
        if let Some((word, fault)) = self.fault {
            let kind = if fault == FrameError::Parity { "parity" } else { "stop" };
            line.push_str(&format!(" fault={kind} word={word}"));
        }
        line
    }

    /// Whether the characters read are exactly what was sent.
    fn matches(&self, read: &[decode::Character]) -> Result<(), String> {
        let got: Vec<(u16, Option<FrameError>)> = read.iter().map(|c| (c.value, c.error)).collect();
        let want: Vec<(u16, Option<FrameError>)> =
            self.words.iter().enumerate().map(|(i, &w)| (w, self.fault.filter(|f| f.0 == i).map(|f| f.1))).collect();
        if got == want {
            return Ok(());
        }
        let show = |list: &[(u16, Option<FrameError>)]| {
            let words: Vec<String> =
                list.iter().map(|(v, e)| format!("{v:X}{}", e.map_or("", |e| e.label()))).collect();
            words.join(" ")
        };
        Err(format!("read [{}], sent [{}]", show(&got), show(&want)))
    }
}

/// The shortest timebase whose screen holds `seconds`.
fn timebase_holding(seconds: f64) -> Result<f64, String> {
    TDIV.into_iter().find(|&t| 10.0 * t >= seconds).ok_or_else(|| "too long for the slowest timebase".into())
}

/// Decode the visible part of a channel as the window does.
fn decode_channel(f: &Frame, c: usize, cfg: &UartSettings) -> Result<decode::Decoded, String> {
    let d = f.ch[c].as_ref().ok_or("channel off")?;
    let r = f.range(f.settings.t_left(), f.settings.t_right(), d.len());
    let t0 = f.t0 + r.start as f64 * f.dt;
    let logic = decode::digitize(&d[r], &Default::default(), analysis::min_swing(&f.settings, c))
        .ok_or_else(|| format!("CH{}: no signal", c + 1))?;
    decode::decode_uart(&logic, t0, f.dt, cfg).map_err(|e| format!("CH{}: {e}", c + 1))
}

/// Send words on one channel, with a trigger pulse on the other just before them, so
/// that every capture holds the whole message.
fn capture_message(rig: &mut Rig, serial: &Serial, ch: usize) -> Result<Vec<Arc<Frame>>, String> {
    let marker = 1 - ch;
    let bit = 1.0 / serial.cfg.baud as f64;
    // Stop, parity and start bits included, and two idle bits at each end.
    let length = (serial.words.len() as f64 * 13.0 + 8.0) * bit;
    let pulse = (length / 100.0).max(1e-6);
    rig.signal(&[
        &format!("pulse {} {:.0}ns {:.0}ns", marker + 1, pulse * 1e9, pulse * 1e9),
        &serial.command(ch, 4.0 * pulse),
    ])?;
    let tdiv = timebase_holding((length + 4.0 * pulse) * 1.15)?;
    // The next repetition must not begin on the same screen, which the timebase may
    // have made much longer than the message.
    let rest = (length / 2.0).max(5e-3);
    rig.signal(&[&format!("run period={:.0}ns", (10.0 * tdiv + rest) * 1e9)])?;
    let mut s = base(tdiv);
    s.hpos = 0.05;
    s.trigger.source = Chan::of(marker);
    s.trigger.mode = TrigMode::Normal;
    rig.capture(s, CAPTURES)
}

/// What is read on one channel must be what was sent.
fn serial_one(rig: &mut Rig, serial: &Serial, ch: usize, automatic_rate: bool) -> Check {
    let frames = capture_message(rig, serial, ch)?;
    let cfg = UartSettings {
        channel: Wires::One(Chan::of(ch)),
        baud: if automatic_rate { 0 } else { serial.cfg.baud },
        ..serial.cfg
    };
    let mut rate = 0.0;
    for f in &frames {
        let read = decode_channel(f, ch, &cfg)?;
        serial.matches(&read.characters)?;
        near("bit rate", read.baud, serial.cfg.baud as f64, serial.cfg.baud as f64 * 0.02)?;
        rate = read.baud;
    }
    let samples_per_bit = 1.0 / (frames[0].dt * serial.cfg.baud as f64);
    Ok(format!(
        "{} words in {CAPTURES} captures, {rate:.0} baud, {samples_per_bit:.0} samples per bit",
        serial.words.len()
    ))
}

/// Different words on both channels at once.
fn serial_both(rig: &mut Rig) -> Check {
    let send = [b"Hello".as_slice(), b"OWON!"]
        .map(|t| Serial::new(9600, UartSettings::default(), t.iter().map(|&b| b as u16).collect()));
    rig.signal(&[&send[0].command(0, 1e-3), &send[1].command(1, 2e-3)])?;
    let length = 9e-3;
    rig.signal(&[&format!("run period={:.0}ns", (length + 6e-3) * 1e9)])?;
    // Long enough for a whole message wherever the capture begins.
    let mut s = base(5e-3);
    s.trigger.mode = TrigMode::Auto;
    let cfg = UartSettings { channel: Wires::Both, baud: 9600, ..Default::default() };
    let frames = rig.capture(s, CAPTURES)?;
    for f in &frames {
        for c in 0..2 {
            let read = decode_channel(f, c, &cfg)?.characters;
            let n = send[c].words.len();
            let whole = read.windows(n).any(|w| send[c].matches(w).is_ok());
            if !whole {
                return Err(format!("CH{}: {} is not in {}", c + 1, "the message", decode::as_text(&read)));
            }
        }
    }
    Ok(format!("both messages in {CAPTURES} captures"))
}

/// A serial message read as a protocol's messages: what each says and its check.
fn serial_messages(rig: &mut Rig, kind: ReadAs, bytes: &[u8], want: &[&str]) -> Check {
    let mut cfg = UartSettings { baud: 9600, ..Default::default() };
    cfg.read_as(kind);
    let serial = Serial::new(cfg.baud, cfg, bytes.iter().map(|&b| b as u16).collect());
    let frames = capture_message(rig, &serial, 0)?;
    for f in &frames {
        let read = decode_channel(f, 0, &cfg)?;
        let got: Vec<String> = stack::read(kind, &read.characters, read.baud, cfg.character_bits())
            .iter()
            .map(|m| format!("{} | {} | {}", m.name, m.content, m.note))
            .collect();
        if got != want {
            return Err(format!("read {got:?}"));
        }
    }
    Ok(format!("{} messages in {CAPTURES} captures", want.len()))
}

fn message_cases() -> Vec<Case> {
    let of = |name: &str, kind, bytes: &'static [u8], want: &'static [&'static str]| {
        case(name, move |rig: &mut Rig| serial_messages(rig, kind, bytes, want))
    };
    vec![
        of(
            "modbus rtu",
            ReadAs::ModbusRtu,
            &[0x11, 0x03, 0x00, 0x6b, 0x00, 0x03, 0x76, 0x87],
            &["#17 read holding registers | request: 3 from 107 | CRC ok"],
        ),
        of(
            "modbus ascii",
            ReadAs::ModbusAscii,
            b":1103006B00037E\r\n",
            &["#17 read holding registers | request: 3 from 107 | LRC ok"],
        ),
        of(
            "nmea",
            ReadAs::Nmea,
            b"$GPZDA,201530,04,07,2026*48\r\n",
            &["GPZDA time and date | time 201530, day 04, month 07, year 2026 | checksum ok"],
        ),
        of("at commands", ReadAs::At, b"AT+CSQ\r\nOK\r\n", &["command | AT+CSQ | ", "result | OK | "]),
        of(
            "midi",
            ReadAs::Midi,
            &[0x90, 60, 100, 64, 100, 0xb0, 7, 90],
            &["note on ch1 | C4 velocity 100 | ", "note on ch1 | E4 velocity 100 | ", "control ch1 | volume 90 | "],
        ),
    ]
}

fn serial_cases() -> Vec<Case> {
    let plain = UartSettings::default();
    let text = |t: &[u8]| t.iter().map(|&b| b as u16).collect::<Vec<u16>>();
    let hello = text(b"Hello, OWON!");
    let format = |data_bits, parity, stop_bits| UartSettings { data_bits, parity, stop_bits, ..plain };
    let mut list: Vec<(String, Serial, usize, bool)> = Vec::new();
    for baud in [1200, 9600, 115_200, 460_800, 1_000_000] {
        list.push((format!("uart {baud} 8N1"), Serial::new(baud, plain, hello.clone()), 0, true));
    }
    list.push(("uart on CH2".into(), Serial::new(19_200, plain, hello.clone()), 1, false));
    let words = vec![0x00, 0x01, 0x15, 0x0a, 0x1f, 0x10, 0x05];
    for (name, f) in [
        ("5N1", format(5, Parity::None, 1)),
        ("6E2", format(6, Parity::Even, 2)),
        ("7E1", format(7, Parity::Even, 1)),
        ("8O2", format(8, Parity::Odd, 2)),
        ("9N1", format(9, Parity::None, 1)),
        ("9E1 msb", UartSettings { msb_first: true, ..format(9, Parity::Even, 1) }),
        ("8N1 msb", UartSettings { msb_first: true, ..plain }),
        ("8N1 idle low", UartSettings { inverted: true, ..plain }),
    ] {
        let mut sent = words.clone();
        if f.data_bits == 9 {
            sent.extend([0x1ff, 0x155, 0x100]);
        }
        list.push((format!("uart {name}"), Serial::new(9600, f, sent), 0, false));
    }
    for (name, f, fault) in
        [("parity fault", format(8, Parity::Even, 1), FrameError::Parity), ("stop fault", plain, FrameError::Framing)]
    {
        let mut serial = Serial::new(9600, f, hello.clone());
        serial.fault = Some((3, fault));
        list.push((format!("uart {name}"), serial, 0, false));
    }
    let mut cases: Vec<Case> = list
        .into_iter()
        .map(|(name, serial, ch, auto)| case(name, move |rig| serial_one(rig, &serial, ch, auto)))
        .collect();
    cases.push(case("uart both channels", serial_both));
    cases
}

/// Send transfers on a clocked bus and capture them, triggered on any clock pulse:
/// with half a screen longer than the transfers, they are on screen whole.
fn capture_bus(rig: &mut Rig, commands: &[String]) -> Result<Vec<Arc<Frame>>, String> {
    let mut length = 0.0;
    for c in commands {
        // Each answer gives the length of the pattern so far.
        length = field(&rig.signal(&[c])?, "length")? * 1e-9;
    }
    let tdiv = timebase_holding(2.4 * length)?;
    // The next repetition must stay off the screen where it can.
    let rest = (10.0 * tdiv).max(5e-3);
    rig.signal(&[&format!("run period={:.0}ns", (length + rest) * 1e9)])?;
    let mut s = base(tdiv);
    s.hpos = 0.5;
    s.trigger.mode = TrigMode::Normal;
    rig.capture(s, CAPTURES)
}

/// Both channels of a capture as logic levels, as the window makes them.
fn bus_logic(f: &Frame) -> Result<([decode::Logic; 2], f64), String> {
    let r = f.range(f.settings.t_left(), f.settings.t_right(), f.ch[0].as_ref().ok_or("CH1 off")?.len());
    let channel = |c: usize| {
        let d = f.ch[c].as_ref().ok_or("channel off")?;
        decode::digitize(&d[r.clone()], &Default::default(), analysis::min_swing(&f.settings, c))
            .ok_or_else(|| format!("CH{}: no signal", c + 1))
    };
    Ok(([channel(0)?, channel(1)?], f.t0 + r.start as f64 * f.dt))
}

/// Every capture must show exactly these I2C events in a row, and nothing broken.
fn i2c_case(rig: &mut Rig, commands: &[&str], want: &str) -> Check {
    let frames = capture_bus(rig, &commands.iter().map(|c| c.to_string()).collect::<Vec<_>>())?;
    for f in &frames {
        let ([scl, sda], t0) = bus_logic(f)?;
        let read = i2c::as_text(&i2c::decode(&scl, &sda, t0, f.dt)?);
        if !read.contains(want) || read.contains('?') {
            return Err(format!("read [{read}], sent [{want}]"));
        }
    }
    Ok(format!("{want} in {CAPTURES} captures"))
}

/// Every capture must show these SPI words in a row, and no short one.
fn spi_case(rig: &mut Rig, command: &str, cfg: SpiSettings, want: &str) -> Check {
    let frames = capture_bus(rig, &[command.to_string()])?;
    let mut rate = 0.0;
    for f in &frames {
        let ([clock, data], t0) = bus_logic(f)?;
        let read = spi::decode(&clock, &data, t0, f.dt, &cfg)?;
        let text = spi::as_text(&read.words, cfg.bits);
        if !text.contains(want) || text.contains('?') {
            return Err(format!("read [{text}], sent [{want}]"));
        }
        rate = read.rate;
    }
    Ok(format!("{want} in {CAPTURES} captures, clock {}", fmt_si(rate, "Hz")))
}

/// One frame on CH1, read by the generator's `command`: every capture must decode as
/// `want`.
fn line_case(
    rig: &mut Rig,
    command: &str,
    want: &str,
    read: impl Fn(&decode::Logic, f64, f64) -> Result<String, &'static str>,
) -> Check {
    let frames = capture_bus(rig, &[command.to_string()])?;
    for f in &frames {
        let d = f.ch[0].as_ref().ok_or("CH1 off")?;
        let r = f.range(f.settings.t_left(), f.settings.t_right(), d.len());
        let t0 = f.t0 + r.start as f64 * f.dt;
        let logic = decode::digitize(&d[r], &Default::default(), analysis::min_swing(&f.settings, 0))
            .ok_or("CH1: no signal")?;
        let got = read(&logic, t0, f.dt)?;
        if got != want {
            return Err(format!("read [{got}], sent [{want}]"));
        }
    }
    Ok(format!("{} in {CAPTURES} captures", want.replace('\n', " / ")))
}

fn can_case(rig: &mut Rig, command: &str, rate: u32, want: &str) -> Check {
    line_case(rig, command, want, |logic, t0, dt| {
        let d = can::decode(logic, t0, dt, &Default::default())?;
        if (d.rate / rate as f64 - 1.0).abs() > 0.02 {
            return Err("the bit rate was not found");
        }
        // A good check sum depends only on what is compared already.
        let mut events = d.events;
        events.iter_mut().filter(|e| e.name == "CRC").for_each(|e| e.value = None);
        Ok(events::as_text(&events, "identifier"))
    })
}

fn lin_case(rig: &mut Rig, command: &str, baud: u32, want: &str) -> Check {
    line_case(rig, command, want, |logic, t0, dt| {
        let d = lin::decode(logic, t0, dt, &Default::default())?;
        if (d.baud / baud as f64 - 1.0).abs() > 0.02 {
            return Err("the bit rate was not found");
        }
        Ok(events::as_text(&d.events, "break"))
    })
}

fn line_cases() -> Vec<Case> {
    let mut cases = Vec::new();
    for (name, command, rate, want) in [
        (
            "can 125k",
            "can 1 123 de ad 00 00 rate=125k",
            125_000,
            "identifier 123 length 4 DE AD 00 00 CRC (ok) acknowledge (yes)",
        ),
        (
            "can 500k",
            "can 1 123 de ad 00 00",
            500_000,
            "identifier 123 length 4 DE AD 00 00 CRC (ok) acknowledge (yes)",
        ),
        (
            "can extended",
            "can 1 18daf110 02 10 03 00 00 00 00 00 ext=1 rate=250k",
            250_000,
            "identifier 18DAF110 (extended) length 8 02 10 03 00 00 00 00 00 CRC (ok) acknowledge (yes)",
        ),
        (
            "can remote",
            "can 1 321 remote=1 length=2",
            500_000,
            "identifier 321 (remote) length 2 CRC (ok) acknowledge (yes)",
        ),
        ("can no answer", "can 1 123 55 aa ack=0", 500_000, "identifier 123 length 2 55 AA CRC (ok) acknowledge (no)"),
        (
            "can bad crc",
            "can 1 123 55 aa fault=crc",
            500_000,
            "identifier 123 length 2 55 AA CRC (bad, should be 1095) acknowledge (yes)",
        ),
        ("can error frame", "can 1 123 55 aa fault=error", 500_000, "identifier 123 stuff error (six equal bits)"),
    ] {
        cases.push(case(name, move |rig| can_case(rig, command, rate, want)));
    }
    for (name, command, baud, want) in [
        ("lin 19200", "lin 1 23 12 00 ff", 19_200, "break sync identifier 23 12 00 FF checksum 4A (enhanced, ok)"),
        (
            "lin 9600 classic",
            "lin 1 05 a5 5a baud=9600 checksum=classic",
            9600,
            "break sync identifier 05 A5 5A checksum 00 (classic, ok)",
        ),
        (
            "lin bad check sum",
            "lin 1 23 12 00 ff fault=checksum",
            19_200,
            "break sync identifier 23 12 00 FF checksum 4B (bad)",
        ),
        (
            "lin bad parity",
            "lin 1 23 12 00 ff fault=parity",
            19_200,
            "break sync identifier 23 (bad parity, byte 23) 12 00 FF checksum CA (enhanced, ok)",
        ),
        ("lin header only", "lin 1 23", 19_200, "break sync identifier 23 no answer"),
    ] {
        cases.push(case(name, move |rig| lin_case(rig, command, baud, want)));
    }
    for (name, command, want) in [
        ("1-wire", "onewire 1 cc 44", "reset presence ROM command CC (skip ROM) 44"),
        ("1-wire no presence", "onewire 1 cc be presence=0", "reset no presence ROM command CC (skip ROM) BE"),
    ] {
        cases.push(case(name, move |rig| {
            line_case(rig, command, want, |logic, t0, dt| {
                Ok(events::as_text(&onewire::decode(logic, t0, dt)?, "reset"))
            })
        }));
    }
    cases
}

/// A K-line request and its reply must be read: both on CH1, or each end's on its own
/// channel and told apart by which goes low.
fn kline_case(rig: &mut Rig, split_ends: bool) -> Check {
    let reply_on = if split_ends { 2 } else { 1 };
    let commands = [
        "uart 1 10400 8N1 c1 33 f1 81 66".to_string(),
        format!("uart {reply_on} 10400 8N1 83 f1 11 c1 e9 8f be at=12ms"),
    ];
    let frames = capture_bus(rig, &commands)?;
    for f in &frames {
        let (logics, t0) = if split_ends {
            let (a, b) = (f.ch[0].as_ref().ok_or("CH1 off")?, f.ch[1].as_ref().ok_or("CH2 off")?);
            let r = f.range(f.settings.t_left(), f.settings.t_right(), a.len().min(b.len()));
            let t0 = f.t0 + r.start as f64 * f.dt;
            let least = analysis::min_swing(&f.settings, 0);
            let split = split::split(&a[r.clone()], &b[r], &Default::default(), least)?;
            if split.unclear > 0 {
                return Err(format!("{} stretches from neither end clearly", split.unclear));
            }
            (Vec::from(split.ends), t0)
        } else {
            let d = f.ch[0].as_ref().ok_or("CH1 off")?;
            let r = f.range(f.settings.t_left(), f.settings.t_right(), d.len());
            let t0 = f.t0 + r.start as f64 * f.dt;
            let least = analysis::min_swing(&f.settings, 0);
            let one = decode::digitize(&d[r], &Default::default(), least).ok_or("CH1: no signal")?;
            (vec![one], t0)
        };
        let cfg = decode::UartSettings { baud: kline::USUAL_RATE, ..Default::default() };
        let mut bytes = Vec::new();
        for (end, logic) in logics.iter().enumerate() {
            let read = decode::decode_uart(logic, t0, f.dt, &cfg)?;
            let from = split_ends.then_some(end);
            bytes.extend(read.characters.into_iter().map(|ch| kline::Sent { from, ch }));
        }
        bytes.sort_by(|a, b| a.ch.t_start.total_cmp(&b.ch.t_start));
        let events = kline::read(&bytes);
        let got = events::as_text(&events, "format");
        let ends = if split_ends { [", from the CH1 end", ", from the CH2 end"] } else { ["", ""] };
        let want = format!(
            "format C1 (functional address{}) target 33 source F1 service 81 (start communication) checksum 66 (ok)\n\
             format 83 (physical address{}) target F1 source 11 service C1 (reply: start communication) E9 8F \
             checksum BE (ok)",
            ends[0], ends[1]
        );
        if got != want {
            return Err(format!("read [{got}], sent [{want}]"));
        }
    }
    Ok(format!("request and reply in {CAPTURES} captures"))
}

/// Play a line the generator has no command for: each channel's (level, seconds)
/// stretches, sent as the pulses where it is high.
pub(super) fn as_pulses(channels: &[Vec<(bool, f64)>]) -> Vec<String> {
    let mut commands = Vec::new();
    for (c, line) in channels.iter().enumerate() {
        // In whole 50 ns from the pattern's start, which is a little after the channel's.
        let place = |t: f64| ((t + 1e-6) / 50e-9).round() as u64 * 50;
        let (mut at, mut high_since) = (0.0, None);
        for &(level, time) in line.iter().chain(&[(false, 0.0)]) {
            match (level, high_since) {
                (true, None) => high_since = Some(at),
                (false, Some(from)) => {
                    let (from, to) = (place(from), place(at));
                    commands.push(format!("pulse {} {}ns 150ns at={from}ns", c + 1, to - from));
                    high_since = None;
                }
                _ => {}
            }
            at += time;
        }
    }
    commands
}

/// Every capture must show these fields in a row, read from the played lines.
fn played_case(
    rig: &mut Rig,
    channels: &[Vec<(bool, f64)>],
    want: &str,
    read: impl Fn(&[decode::Logic], f64, f64) -> Result<String, &'static str>,
) -> Check {
    let frames = capture_bus(rig, &as_pulses(channels))?;
    for f in &frames {
        let mut logics = Vec::new();
        let mut t0 = 0.0;
        for c in 0..channels.len() {
            let d = f.ch[c].as_ref().ok_or("channel off")?;
            let r = f.range(f.settings.t_left(), f.settings.t_right(), d.len());
            t0 = f.t0 + r.start as f64 * f.dt;
            let least = analysis::min_swing(&f.settings, c);
            logics.push(decode::digitize(&d[r], &Default::default(), least).ok_or("no signal")?);
        }
        let got = read(&logics, t0, f.dt)?;
        if !got.contains(want) || got.contains("not whole") {
            return Err(format!("read [{got}], sent [{want}]"));
        }
    }
    Ok(format!("{} in {CAPTURES} captures", want.replace('\n', " / ")))
}

/// As `played_case`, for lines that rest high: the generator rests low, so they are
/// sent upside down and turned over when read.
fn resting_high_case(
    rig: &mut Rig,
    channels: &[Vec<(bool, f64)>],
    want: &str,
    read: impl Fn(&[decode::Logic], f64, f64) -> Result<String, &'static str>,
) -> Check {
    let upside: Vec<Vec<_>> = channels.iter().map(|line| line.iter().map(|&(l, t)| (!l, t)).collect()).collect();
    played_case(rig, &upside, want, |logics, t0, dt| {
        let turned: Vec<decode::Logic> =
            logics.iter().map(|l| decode::Logic { levels: l.levels.iter().map(|v| !v).collect(), ..*l }).collect();
        read(&turned, t0, dt)
    })
}

/// An encoder going three periods forwards and two counts back.
fn quadrature_case(rig: &mut Rig) -> Check {
    const STATES: [(bool, bool); 4] = [(false, false), (true, false), (true, true), (false, true)];
    let states: Vec<_> = (0..=12).chain([11, 10]).map(|i| STATES[i % 4]).collect();
    // It rests where it starts and where it ends.
    let line = |of: fn(&(bool, bool)) -> bool| -> Vec<(bool, f64)> { states.iter().map(|s| (of(s), 100e-6)).collect() };
    let want = "forward (12 counts, 10.00 kcounts/s) reverse (2 counts, 10.00 kcounts/s)";
    played_case(rig, &[line(|s| s.0), line(|s| s.1)], "forward (12 counts", |l, t0, dt| {
        let d = quadrature::decode(&l[0], &l[1], t0, dt, &Default::default())?;
        // Where the pattern ends both lines go back to rest, which counts too.
        let right = d.events.first().is_some_and(|e| e.note.starts_with("12 counts"));
        Ok(if right { events::as_text(&d.events, "forward|reverse") } else { format!("not whole: {want}") })
    })
}

fn ps2_case(rig: &mut Rig) -> Check {
    const HALF: f64 = 40e-6;
    let (mut clock, mut data) = (vec![(true, 100e-6)], vec![(true, 100e-6)]);
    for value in [0x1cu8, 0xf0, 0x1c] {
        let mut bits = vec![false];
        bits.extend((0..8).map(|k| value >> k & 1 == 1));
        bits.extend([value.count_ones().is_multiple_of(2), true]);
        for bit in bits {
            clock.extend([(true, HALF / 2.0), (false, HALF), (true, HALF / 2.0)]);
            data.extend([(bit, HALF / 2.0), (bit, HALF), (bit, HALF / 2.0)]);
        }
        clock.push((true, 300e-6));
        data.push((true, 300e-6));
    }
    resting_high_case(rig, &[clock, data], "1C (A down) F0 (release) 1C (A up)", |l, t0, dt| {
        Ok(events::as_text(&ps2::decode(&l[0], &l[1], t0, dt)?, "data|host").replace('\n', " "))
    })
}

fn wiegand_case(rig: &mut Rig) -> Check {
    // Facility 18, card 34567, with its two parity bits.
    let body = format!("{:08b}{:016b}", 18, 34567);
    let ones = |part: &str| part.matches('1').count();
    let sent = format!("{}{body}{}", ones(&body[..12]) % 2, 1 - ones(&body[12..]) % 2);
    let mut lines = [vec![(true, 100e-6)], vec![(true, 100e-6)]];
    for bit in sent.chars() {
        let one = (bit == '1') as usize;
        lines[one].extend([(false, 100e-6), (true, 900e-6)]);
        lines[1 - one].push((true, 1e-3));
    }
    resting_high_case(rig, &lines, "facility 18 (26 bit, parity ok) card 34567", |l, t0, dt| {
        Ok(events::as_text(&wiegand::decode(&l[0], &l[1], t0, dt)?, "facility|bits"))
    })
}

fn decoder_cases() -> Vec<Case> {
    vec![
        case("quadrature", quadrature_case),
        case("ps2", ps2_case),
        case("wiegand", wiegand_case),
        case("infrared nec", |rig| {
            // As the sending diode is driven: high while it sends.
            let line: Vec<_> = infrared::nec_line(0x00, 0x45, false).into_iter().map(|(l, t)| (!l, t)).collect();
            played_case(rig, &[line], "NEC address 00 command 45 (CH−) check BA (ok)", |l, t0, dt| {
                Ok(events::as_text(&infrared::decode(&l[0], t0, dt)?, "NEC"))
            })
        }),
        case("magnetic stripe", |rig| {
            let changes = magstripe::track_changes(";4012888888881881=2512?", false, 40);
            let mut at = 0;
            let mut line = Vec::new();
            for (k, &c) in changes.iter().enumerate() {
                line.push((k % 2 == 0, (c - at) as f64 * 1e-5));
                at = c;
            }
            line.push((changes.len().is_multiple_of(2), 4e-3));
            played_case(rig, &[line], "start 3B (;) 34 (4) 30 (0) 31 (1) 32 (2)", |l, t0, dt| {
                let d = magstripe::decode(&magstripe::edges(&l[0].levels), t0, dt)?;
                let text = events::as_text(&d.events, "start");
                let whole = d.events.iter().all(|e| !e.error) && d.events.len() == 24;
                Ok(if whole { text } else { format!("{} fields, not whole: {text}", d.events.len()) })
            })
        }),
        case("smartcard pps", |rig| {
            let (slow, other) = (104.2e-6, 104.2e-6 * 512.0 / 372.0);
            let mut bytes: Vec<(u8, f64)> = [0x3b, 0x02, 0x80, 0x31].map(|b| (b, slow)).to_vec();
            // F 512, D 1: the rate becomes lower, which this timebase can follow.
            bytes.extend([0xff, 0x10, 0x91, 0x7e, 0xff, 0x10, 0x91, 0x7e].map(|b| (b, slow)));
            bytes.extend([0x00, 0xa4, 0x04, 0x00, 0x02].map(|b| (b, other)));
            let want = "CLA 00 INS A4 (select) P1 04 P2 00 P3 02";
            played_case(rig, &[smartcard::line(&bytes, false)], want, |l, t0, dt| {
                Ok(events::as_text(&smartcard::decode(&l[0], t0, dt)?.events, "ATR|PPS|CLA"))
            })
        }),
        case("can fd", |rig| {
            let line = can::fd_line(0x123, false, true, &[0xde, 0xad, 0xbe, 0xef], (500e3, 2e6));
            let want = "identifier 123 (FD, fast data) length 4 DE AD BE EF stuff count";
            played_case(rig, &[line], want, |l, t0, dt| {
                let d = can::decode(&l[0], t0, dt, &Default::default())?;
                if d.events.iter().take(8).any(|e| e.error) {
                    return Err("errors in the frame");
                }
                Ok(events::as_text(&d.events, "identifier"))
            })
        }),
        case("usb low speed", |rig| {
            let mut packets = usb::packet_line(0xd, &[5, 0], true);
            packets.extend(usb::packet_line(0x3, &[0x80, 0x06, 0x00, 0x01], true));
            packets.extend(usb::packet_line(0x2, &[], true));
            let plus = packets.iter().map(|&(p, _, t)| (p, t)).collect();
            let minus = packets.iter().map(|&(_, m, t)| (m, t)).collect();
            let want = "PID C3 (DATA0) 80 06 00 01 CRC";
            played_case(rig, &[plus, minus], want, |l, t0, dt| {
                let cfg = usb::UsbSettings { lines: Default::default(), low_speed: true };
                let events = usb::decode(&l[0], &l[1], t0, dt, &cfg)?;
                let text = events::as_text(&events, "PID");
                if !(text.contains("(SETUP) address 05") && text.contains("(ACK)")) {
                    return Err("the token or the handshake is missing");
                }
                Ok(text)
            })
        }),
    ]
}

fn bus_cases() -> Vec<Case> {
    let mut cases =
        vec![case("k-line", |rig| kline_case(rig, false)), case("k-line from both ends", |rig| kline_case(rig, true))];
    for (name, commands, want) in [
        ("i2c write", &["i2c 50 w 00 a5 ff"][..], "S 50W+ 00+ A5+ FF+ P"),
        ("i2c read 400k", &["i2c 68 r 12 34 56 rate=400k"], "S 68R+ 12+ 34+ 56- P"),
        ("i2c repeated start", &["i2c 50 w 10 stop=0", "i2c 50 r de ad"], "S 50W+ 10+ Sr 50R+ DE+ AD- P"),
        ("i2c no answer", &["i2c 3c w 01 02 nack=0 rate=10k"], "S 3CW- 01+ 02+ P"),
    ] {
        cases.push(case(name, move |rig| i2c_case(rig, commands, want)));
    }
    let plain = SpiSettings::default();
    let falling = SpiSettings { falling: true, ..plain };
    let bytes = "a5 01 80 ff 3c";
    let want = "A5 01 80 FF 3C";
    for (mode, cfg) in [(0, plain), (1, falling), (2, falling), (3, plain)] {
        let command = format!("spi {bytes} mode={mode}");
        cases.push(case(format!("spi mode {mode}"), move |rig| spi_case(rig, &command, cfg, want)));
    }
    for (name, command, cfg, want) in [
        ("spi 1 MHz", "spi a5 01 80 ff 3c rate=1000000", plain, want),
        ("spi 12 bits", "spi abc 123 fff 000 801 bits=12", SpiSettings { bits: 12, ..plain }, "ABC 123 FFF 000 801"),
        ("spi 16 bits", "spi beef 0001 8000 bits=16", SpiSettings { bits: 16, ..plain }, "BEEF 0001 8000"),
        (
            "spi 4 bits lsb",
            "spi 1 8 f 3 order=lsb bits=4",
            SpiSettings { bits: 4, msb_first: false, ..plain },
            "01 08 0F 03",
        ),
        ("spi long pauses", "spi 55 aa 0f pause=100us", plain, "55 AA 0F"),
    ] {
        cases.push(case(name, move |rig| spi_case(rig, command, cfg, want)));
    }
    cases
}

fn pulses(rig: &mut Rig, width: f64) -> Check {
    rig.signal(&[&format!("pulse 1 {:.0}ns 5us count=3", width * 1e9), "run period=5ms"])?;
    let mut s = base(2e-6);
    s.hpos = 0.2;
    s.trigger.mode = TrigMode::Normal;
    let frames = rig.capture(s, CAPTURES)?;
    let all = analyses(&frames);
    let got = reading(&all, 0, "+width", |m| m.pos_width)?;
    // The player's own steps and the probe's edges.
    near("width", got, width, 60e-9 + width * 0.02)?;
    Ok(format!("{got:.3e} s (sent {width:.3e})"))
}

/// Auto set from the default settings on a square wave.
fn auto_set(rig: &mut Rig, ch: usize, hz: f64) -> Check {
    let answer = rig.signal(&[&format!("square {} {hz}", ch + 1)])?;
    let hz = field(&answer, "hz")?;
    let from = Settings { source: SourcePref::Scope, ..Settings::default() };
    let (s, report) = rig.scope.auto_set(from, &|_| {})?;
    let frames = rig.capture(s, 3)?;
    let all = analyses(&frames);
    if s.trigger.source.index() != ch {
        return Err(format!("triggers on CH{}: {report}", s.trigger.source.index() + 1));
    }
    if !frames.iter().all(|f| f.triggered) {
        return Err(format!("not triggered: {report}"));
    }
    let periods = 10.0 * s.tdiv() * hz;
    if !(1.99..=8.01).contains(&periods) {
        return Err(format!("{periods:.1} periods on screen: {report}"));
    }
    if all.iter().any(|a| a.clipped[ch]) {
        return Err(format!("CH{} is overloaded: {report}", ch + 1));
    }
    let got = reading(&all, ch, "frequency", |m| m.freq)?;
    near("frequency", got, hz, hz * 0.01)?;
    // The idle channel must not be zoomed in on its noise.
    let idle = 1 - ch;
    if all.iter().any(|a| a.clipped[idle]) {
        return Err(format!("idle CH{} left overloaded at {}/div", idle + 1, fmt_knob(s.ch[idle].vdiv(), "V")));
    }
    Ok(format!("{report} {periods:.1} periods on screen"))
}

/// Single chosen while the scope runs must give a capture made in Single mode.
fn single(rig: &mut Rig) -> Check {
    rig.signal(&["square 1 1000"])?;
    const TRIES: usize = 30;
    for k in 0..TRIES {
        let mut s = base(2e-3);
        s.trigger.mode = if k % 2 == 0 { TrigMode::Auto } else { TrigMode::Normal };
        rig.capture(s, 1)?;
        s.trigger.mode = TrigMode::Single;
        rig.scope.push(s);
        let start = Instant::now();
        while rig.scope.core.settings().running {
            if start.elapsed() > Duration::from_secs(5) {
                return Err("Single never finished".into());
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        let f = rig.scope.latest().ok_or("no capture")?;
        if f.settings.trigger.mode != TrigMode::Single {
            return Err(format!("try {}: stopped on a capture from before", k + 1));
        }
    }
    Ok(format!("{TRIES} of {TRIES} stopped on a new capture"))
}

/// Normal mode gets nothing without a trigger; a force gets exactly one capture.
fn force(rig: &mut Rig) -> Check {
    rig.signal(&["dc 1 1.0"])?;
    let mut s = base(200e-6);
    s.trigger.mode = TrigMode::Normal;
    s.trigger.level = 2.5;
    rig.scope.push(s);
    std::thread::sleep(Duration::from_millis(300));
    let before = rig.scope.seq();
    if rig.scope.next(&s, before, Duration::from_secs(1))?.is_some() {
        return Err("a capture arrived without a trigger".into());
    }
    rig.scope.core.send(Command::Force);
    let f = rig.scope.next(&s, before, Duration::from_secs(3))?.ok_or("force gave no capture")?;
    if rig.scope.next(&s, f.seq, Duration::from_secs(1))?.is_some() {
        return Err("force gave more than one capture".into());
    }
    Ok("nothing without a trigger, one capture when forced".into())
}

/// The trigger level near the ends of its reach, five divisions from the centre. An
/// AC coupled square wave around 0 V and the zero line four divisions off centre put
/// such a level inside the signal.
fn far_levels(rig: &mut Rig) -> Check {
    rig.signal(&["square 1 1000"])?;
    let mut text = Vec::new();
    for divisions in [4.9, 5.0, -4.9, -5.0] {
        for slope in [Slope::Rising, Slope::Falling] {
            let mut s = around_zero(200e-6);
            let side = f64::signum(divisions);
            s.ch[0].offset_div = 4.0 * side;
            s.trigger.level = (divisions - 4.0 * side) * s.ch[0].vdiv();
            (s.trigger.slope, s.trigger.mode) = (slope, TrigMode::Normal);
            let name = format!("{divisions:+} div {}", slope.symbol());
            let frames = rig.capture(s, CAPTURES).map_err(|e| format!("{name}: {e}"))?;
            for f in &frames {
                let d = f.ch[0].as_ref().ok_or("no CH1")?;
                // Two samples either side of the trigger point.
                let at = |t: f64| f.value_at(d, t).ok_or("trigger point outside the record");
                let (before, after) = (at(-3.0 * f.dt)?, at(3.0 * f.dt)?);
                let rises = after > before;
                if !f.triggered || rises != (slope == Slope::Rising) || (after - before).abs() < 1.0 {
                    return Err(format!("{name}: no edge at the trigger point ({before:.2} to {after:.2} V)"));
                }
            }
            text.push(name);
        }
    }
    Ok(text.join(", "))
}

/// Pulses of three widths, 100 µs apart, and the pauses between them. Positive:
/// 5, 20 and 80 µs high. Negative: 5, 20 and 80 µs low between 100 µs highs.
/// Which channel a trigger test uses, and whether it is shown upside down.
#[derive(Clone, Copy)]
struct Input {
    c: usize,
    invert: bool,
}

const CH1: Input = Input { c: 0, invert: false };

impl Input {
    /// Settings that show this input's signal and trigger on it.
    fn settings(self, tdiv: f64) -> Settings {
        let mut s = base(tdiv);
        s.trigger.source = Chan::of(self.c);
        if self.invert {
            s.ch[self.c].invert = true;
            // The signal is now below 0 V.
            s.ch[self.c].offset_div = 3.5;
        }
        s.trigger.level = self.shown(HIGH / 2.0);
        s
    }

    /// A level of the generator as the channel shows it.
    fn shown(self, volts: f64) -> f64 {
        if self.invert { -volts } else { volts }
    }

    /// The direction on screen of an edge that the generator makes.
    fn slope(self, generator: Slope) -> Slope {
        if self.invert { generator.other() } else { generator }
    }
}

fn pulse_train(rig: &mut Rig, c: usize, negative: bool) -> Result<(), String> {
    let pulses: &[&str] = if negative {
        &["pulse 1 100us 2us", "pulse 1 100us 3us", "pulse 1 100us 17us", "pulse 1 100us 63us"]
    } else {
        &["pulse 1 5us 100us", "pulse 1 20us 100us", "pulse 1 80us 100us"]
    };
    for pulse in pulses {
        rig.signal(&[&pulse.replacen("pulse 1", &format!("pulse {}", c + 1), 1)])?;
    }
    rig.signal(&["run period=5ms"])?;
    Ok(())
}

/// The width of the pulse or edge that ends at the trigger point, for each capture:
/// from the last crossing of `begin` before it to the crossing of `end` there.
fn widths_at_trigger(
    frames: &[Arc<Frame>],
    c: usize,
    begin: (f64, Slope),
    end: (f64, Slope),
) -> Result<Vec<f64>, String> {
    frames
        .iter()
        .map(|f| {
            let d = f.ch[c].as_ref().ok_or("the channel is missing")?;
            let crossings = |(level, slope): (f64, Slope)| measure::edges(d, f.t0, f.dt, level, 0.2, slope);
            let near = (3.0 * f.dt).max(0.02 * f.settings.tdiv());
            let at = crossings(end).into_iter().find(|t| t.abs() <= near).ok_or("nothing ends at the trigger point")?;
            let from = crossings(begin).into_iter().rfind(|&t| t < at);
            // A pause that began before the record counts as very long.
            Ok(from.map_or(f64::INFINITY, |t| at - t))
        })
        .collect()
}

/// A pulse trigger must fire at the end of pulses of the widths asked for, and not
/// at all when there is none.
fn pulse_trigger(rig: &mut Rig, input: Input, negative: bool) -> Check {
    pulse_train(rig, input.c, negative)?;
    // As it shows on screen.
    let slope = input.slope(if negative { Slope::Falling } else { Slope::Rising });
    let mut text = Vec::new();
    for (is, set, low, high) in [
        (WidthIs::Longer, 40e-6, 40e-6, f64::INFINITY),
        (WidthIs::Longer, 10e-6, 10e-6, f64::INFINITY),
        (WidthIs::Shorter, 10e-6, 0.0, 10e-6),
        (WidthIs::Equal, 5e-6, 4.5e-6, 5.5e-6),
        (WidthIs::Equal, 20e-6, 18e-6, 22e-6),
        (WidthIs::Equal, 80e-6, 72e-6, 88e-6),
    ] {
        let mut s = input.settings(100e-6);
        s.hpos = 0.5;
        let t = &mut s.trigger;
        (t.kind, t.mode, t.slope, t.width_is, t.width) = (TrigKind::Pulse, TrigMode::Normal, slope, is, set);
        let name = format!("{} {}", is.symbol(), fmt_si(set, "s"));
        let frames = rig.capture(s, CAPTURES).map_err(|e| format!("{name}: {e}"))?;
        let half = input.shown(HIGH / 2.0);
        let got = widths_at_trigger(&frames, input.c, (half, slope), (half, slope.other()))
            .map_err(|e| format!("{name}: {e}"))?;
        // The long rest between repetitions is a negative pulse too.
        if got.iter().any(|&w| !(low..=high).contains(&w)) {
            return Err(format!("{name}: triggered on widths {got:?}"));
        }
        text.push(name);
    }
    // Nothing is shorter than 2 µs.
    let mut s = input.settings(100e-6);
    let t = &mut s.trigger;
    (t.kind, t.mode, t.slope) = (TrigKind::Pulse, TrigMode::Normal, slope);
    (t.width_is, t.width) = (WidthIs::Shorter, 2e-6);
    rig.scope.push(s);
    std::thread::sleep(Duration::from_millis(300));
    let before = rig.scope.seq();
    if rig.scope.next(&s, before, Duration::from_secs(1))?.is_some() {
        return Err("triggered on a pulse shorter than 2 µs where there is none".into());
    }
    Ok(format!("{}; nothing at < 2 µs", text.join(", ")))
}

/// A slope trigger on the sine generator, whose edges take about 200 µs from 0.8 to
/// 2.5 V.
fn slope_trigger(rig: &mut Rig, input: Input, generator: Slope) -> Check {
    rig.signal(&[&format!("sine {} 1000", input.c + 1)])?;
    let mut s = input.settings(100e-6);
    s.hpos = 0.5;
    let slope = input.slope(generator);
    let levels = [input.shown(0.8), input.shown(2.5)];
    let (low, high) = (levels[0].min(levels[1]), levels[0].max(levels[1]));
    let t = &mut s.trigger;
    (t.kind, t.mode, t.slope, t.level, t.level2) = (TrigKind::Slope, TrigMode::Normal, slope, high, low);
    let (first, second) = if slope == Slope::Rising { (low, high) } else { (high, low) };
    let mut took = 0.0;
    for (is, set, fires) in [
        (WidthIs::Longer, 50e-6, true),
        (WidthIs::Longer, 400e-6, false),
        (WidthIs::Shorter, 400e-6, true),
        (WidthIs::Shorter, 50e-6, false),
        // Set to what the first of these found.
        (WidthIs::Equal, 0.0, true),
        (WidthIs::Equal, 100e-6, false),
    ] {
        s.trigger.width_is = is;
        s.trigger.width = if set > 0.0 { set } else { took };
        let name = format!("{} {}", is.symbol(), fmt_si(s.trigger.width, "s"));
        if fires {
            let frames = rig.capture(s, CAPTURES).map_err(|e| format!("{name}: {e}"))?;
            let got = widths_at_trigger(&frames, input.c, (first, slope), (second, slope))
                .map_err(|e| format!("{name}: {e}"))?;
            took = got.iter().sum::<f64>() / got.len() as f64;
            near(&format!("{name}: edge time"), took, 195e-6, 80e-6)?;
        } else {
            rig.scope.push(s);
            std::thread::sleep(Duration::from_millis(300));
            let before = rig.scope.seq();
            if rig.scope.next(&s, before, Duration::from_secs(1))?.is_some() {
                return Err(format!("{name}: triggered on an edge of about {}", fmt_si(took, "s")));
            }
        }
    }
    Ok(format!("edges of {} fire and stay quiet as set", fmt_si(took, "s")))
}

/// With a holdoff longer than a burst of pulses, every capture triggers on its first
/// pulse; the number of pulses after the trigger point tells which one it was.
fn holdoff(rig: &mut Rig) -> Check {
    // Five pulses 100 µs apart, every 3 ms or so.
    rig.signal(&["pulse 1 50us 50us count=5", "run period=3ms"])?;
    let mut s = base(100e-6);
    s.hpos = 0.5;
    s.trigger.mode = TrigMode::Normal;
    let after = |frames: &[Arc<Frame>]| -> Result<Vec<usize>, String> {
        frames
            .iter()
            .map(|f| {
                let d = f.ch[0].as_ref().ok_or("no CH1")?;
                let rising = measure::edges(d, f.t0, f.dt, HIGH / 2.0, 0.5, Slope::Rising);
                Ok(rising.iter().filter(|&&t| t > -20e-6 && t < 480e-6).count())
            })
            .collect()
    };
    let short = after(&rig.capture(s, 30)?)?;
    if short.iter().all(|&n| n == 5) {
        return Err("every capture began at the first pulse without a holdoff too: the test proves nothing".into());
    }
    s.trigger.holdoff = 1e-3;
    let long = after(&rig.capture(s, 30)?)?;
    let first = long.iter().filter(|&&n| n == 5).count();
    // The generator's pauses are only good to a millisecond: allow one stray.
    if first + 1 < long.len() {
        return Err(format!("pulses after the trigger point with 1 ms holdoff: {long:?}"));
    }
    let before = short.iter().filter(|&&n| n == 5).count();
    Ok(format!("first pulse in {before} of 30 captures without holdoff, {first} of 30 with 1 ms"))
}

/// Whether any capture with these settings arrives within a second and a half.
fn arrives(rig: &mut Rig, s: Settings) -> Result<Option<Arc<Frame>>, String> {
    rig.scope.push(s);
    std::thread::sleep(Duration::from_millis(500));
    let before = rig.scope.seq();
    rig.scope.next(&s, before, Duration::from_millis(1500))
}

/// Two unrelated square waves, each channel triggered on its own edge.
fn alternate_trigger(rig: &mut Rig) -> Check {
    rig.signal(&["square 1 1000", "square 2 1370"])?;
    let mut s = base(200e-6);
    (s.hpos, s.trigger.alternate, s.trigger.mode) = (0.5, true, TrigMode::Normal);
    s.trigger.second.level = HIGH / 2.0;
    for slope in [Slope::Rising, Slope::Falling] {
        s.trigger.second.slope = slope;
        for f in &rig.capture(s, CAPTURES)? {
            for (c, way) in [(0, Slope::Rising), (1, slope)] {
                let d = f.ch[c].as_ref().ok_or("a channel is missing")?;
                let side = |t: f64| f.value_at(d, t).map(|v| v > HIGH / 2.0);
                let want = (side(-5.0 * f.dt), side(5.0 * f.dt));
                let rising = way == Slope::Rising;
                if want != (Some(!rising), Some(rising)) {
                    return Err(format!("CH{} has no {} edge at the trigger point", c + 1, way.symbol()));
                }
            }
        }
    }
    // The scope's own condition, per channel: CH1 out of reach, so that only CH2 can
    // bring captures. Its high time is 365 µs.
    s.trigger.level = 10.0;
    let mut text = Vec::new();
    for (kind, name) in [(TrigKind::Pulse, "pulse"), (TrigKind::Slope, "slope")] {
        let o = &mut s.trigger.second;
        (o.kind, o.slope, o.width_is) = (kind, Slope::Rising, WidthIs::Longer);
        (o.level, o.level2) = match kind {
            TrigKind::Slope => (0.8 * HIGH, 0.2 * HIGH),
            _ => (HIGH / 2.0, o.level2),
        };
        o.width = if kind == TrigKind::Pulse { 1e-3 } else { 50e-6 };
        if arrives(rig, s)?.is_some() {
            return Err(format!("CH2 triggered on a {name} longer than {}", fmt_si(s.trigger.second.width, "s")));
        }
        s.trigger.second.width_is = WidthIs::Shorter;
        arrives(rig, s)?.ok_or_else(|| format!("no capture for a {name} shorter than the limit on CH2"))?;
        text.push(name);
    }
    Ok(format!("both traces on their edges, {} conditions held on CH2", text.join(" and ")))
}

/// With nothing wired to the multi port, the external trigger sees nothing.
fn external_trigger(rig: &mut Rig) -> Check {
    rig.signal(&["square 1 1000"])?;
    let mut s = base(200e-6);
    (s.trigger.external, s.trigger.mode) = (true, TrigMode::Normal);
    if arrives(rig, s)?.is_some() {
        return Err("a capture arrived: is something wired to the multi port?".into());
    }
    rig.scope.core.send(Command::Force);
    let before = rig.scope.seq();
    rig.scope.next(&s, before, Duration::from_secs(3))?.ok_or("force gave no capture")?;
    s.trigger.mode = TrigMode::Auto;
    let free = rig.capture(s, CAPTURES)?;
    if free.iter().any(|f| f.triggered) {
        return Err("a free-running capture counts as triggered".into());
    }
    // And back to the channel.
    (s.trigger.external, s.trigger.mode) = (false, TrigMode::Normal);
    rig.capture(s, CAPTURES)?;
    Ok("no trigger from the unwired port, force and auto work, CH1 triggers again after it".into())
}

/// The multi port as an output: the scope takes the settings and keeps capturing. The
/// level itself is not measured.
fn multi_port(rig: &mut Rig) -> Check {
    rig.signal(&["square 1 1000"])?;
    let mut s = base(200e-6);
    s.trigger.mode = TrigMode::Normal;
    for multi in [MultiOut::Level, MultiOut::PassFail, MultiOut::Trigger] {
        s.multi = multi;
        for high in [true, false, true] {
            rig.scope.core.send(Command::MultiHigh(high));
            rig.capture(s, 2)?;
        }
    }
    rig.scope.core.send(Command::MultiHigh(false));
    Ok("captures go on with each use of the port and both levels (level not measured)".into())
}

/// Holdoff times beyond a second.
fn long_holdoff(rig: &mut Rig) -> Check {
    rig.signal(&["square 1 1000"])?;
    let mut s = base(200e-6);
    s.trigger.mode = TrigMode::Normal;
    s.trigger.holdoff = 2.0;
    rig.scope.push(s);
    let mut seen = rig.scope.seq();
    let mut times = Vec::new();
    while times.len() < 3 {
        let f = rig.scope.next(&s, seen, Duration::from_secs(6))?.ok_or("no capture within 6 s")?;
        seen = f.seq;
        times.push(f.time);
    }
    let apart = (times[2] - times[0]) / 2.0;
    near("time between captures", apart, 2.0, 0.1)?;
    Ok(format!("captures {apart:.3} s apart with 2 s holdoff"))
}

/// Rows of a spectrogram follow the frequency of the signal.
fn spectrogram_rows(rig: &mut Rig) -> Check {
    let mut waterfall = Waterfall::default();
    let mut text = Vec::new();
    for hz in [1000.0, 3000.0] {
        rig.signal(&[&format!("square 1 {hz}")])?;
        for f in rig.capture(base(2e-3), CAPTURES)? {
            let d = f.ch[0].as_ref().ok_or("no CH1")?;
            waterfall.push(f.time, spectrum::spectrum(d, f.dt, Window::Hann).ok_or("no spectrum")?);
            let (found, _) = waterfall.rows.back().and_then(|r| r.spectrum.peak()).ok_or("no peak")?;
            near("the row's peak", found, hz, 20.0)?;
        }
        text.push(format!("{hz} Hz"));
    }
    // And the stretches of one capture, which holds the signal throughout.
    let f = rig.capture(base(2e-3), 1)?.remove(0);
    let cut = spectrogram::within(f.ch[0].as_ref().ok_or("no CH1")?, f.t0, f.dt, Window::Hann, 1024);
    for r in &cut.rows {
        near("a stretch's peak", r.spectrum.peak().ok_or("no peak")?.0, 3000.0, 100.0)?;
    }
    Ok(format!(
        "{} rows peaked at {}, {} stretches at 3 kHz",
        waterfall.rows.len(),
        text.join(" then "),
        cut.rows.len()
    ))
}

/// A narrow span computed in fine steps finds a tone between the transform's bins.
fn zoom_spectrum(rig: &mut Rig) -> Check {
    let answer = rig.signal(&["square 1 1234"])?;
    let hz = field(&answer, "hz")?;
    // A record of 40 ms: bins 25 Hz apart before padding.
    let mut errors = Vec::new();
    for f in rig.capture(base(2e-3), CAPTURES)? {
        let d = f.ch[0].as_ref().ok_or("no CH1")?;
        let z = spectrum::zoom(d, f.dt, Window::Hann, hz - 100.0, hz + 100.0, 801).ok_or("no zoom")?;
        let (found, level) = z.peak().ok_or("no peak")?;
        near("zoomed peak", found, hz, 1.0)?;
        // The fundamental of 0 to 3.3 V: 1.486 V RMS.
        near("its level in dBV", level as f64, 3.4, 0.6)?;
        errors.push((found - hz).abs());
    }
    let worst = errors.iter().fold(0.0f64, |a, &b| a.max(b));
    Ok(format!("{hz} Hz found within {worst:.2} Hz, bins 25 Hz apart"))
}

/// Serial data has no period: no frequency from the samples, nor from the scope's
/// counter.
fn no_period_of_data(rig: &mut Rig) -> Check {
    rig.signal(&["clear", "uart 1 9600 8N1 48 65 6c 6c 6f", "run period=20ms"])?;
    let mut s = base(500e-6);
    // Held off past the message, so that every capture begins where it does: of its end
    // alone, two edges, a period would be read.
    (s.trigger.slope, s.trigger.mode, s.hpos, s.trigger.holdoff) = (Slope::Falling, TrigMode::Normal, 0.05, 10e-3);
    let all = analyses(&rig.capture(s, CAPTURES)?);
    for m in all.iter().map(|a| a.meas[0].ok_or("no CH1")) {
        let m = m?;
        if m.freq.is_some() || m.duty.is_some() || m.spacing.is_none() {
            return Err(format!("frequency {:?}, duty {:?}, edge spacing {:?}", m.freq, m.duty, m.spacing));
        }
    }
    Ok(format!("no frequency in {} captures", all.len()))
}

/// The eye of a serial line: its bit rate is recovered and the eye is open.
fn eye_diagram(rig: &mut Rig) -> Check {
    let words: Vec<String> = (0..60u32).map(|i| format!("{:x}", (i * 97 + 0x35) % 256)).collect();
    rig.signal(&[&format!("uart 1 9600 8N1 {}", words.join(" ")), "run period=70ms"])?;
    let mut text = Vec::new();
    for rate in [None, Some(9600.0)] {
        let mut eye = Eye::default();
        for f in rig.capture(base(1e-3), CAPTURES)? {
            let (t0, d) = f.on_screen(0).ok_or("no CH1")?;
            eye.add(d, t0, f.dt, rate, 0.2)?;
        }
        near("bit rate", 1.0 / eye.unit.mean(), 9600.0, 20.0)?;
        let (height, width) = (eye.height().ok_or("no height")?, eye.width().ok_or("no width")?);
        if height < 2.5 || width < 0.9 / 9600.0 {
            return Err(format!("eye {height:.2} V high and {} wide", fmt_si(width, "s")));
        }
        text.push(format!(
            "{:.1} bit/s, {height:.2} V, {:.1} % open, jitter {} RMS",
            1.0 / eye.unit.mean(),
            100.0 * width * 9600.0,
            fmt_si(eye.jitter.std(), "s")
        ));
    }
    Ok(text.join("; rate given: "))
}

/// A steady square wave has next to no jitter; periods that take turns show it.
fn edge_jitter(rig: &mut Rig) -> Check {
    rig.signal(&["square 1 10000"])?;
    let mut steady = Jitter::default();
    for f in rig.capture(base(100e-6), CAPTURES)? {
        let (t0, d) = f.on_screen(0).ok_or("no CH1")?;
        steady.add(d, t0, f.dt, Slope::Rising, 0.2)?;
    }
    let s = steady.summary(Quantity::Period).ok_or("no period")?;
    near("period", s.mean, 100e-6, 0.05e-6)?;
    if s.std > 0.3e-6 {
        return Err(format!("a square wave jitters {} RMS", fmt_si(s.std, "s")));
    }
    // Periods of 200 and 204 µs in turn.
    for k in 0..60 {
        let at = 202 * k - 2 * (k % 2);
        rig.signal(&[&format!("pulse 1 50us 50us at={at}us")])?;
    }
    rig.signal(&["run period=14ms"])?;
    let mut uneven = Jitter::default();
    let mut used = 0;
    for f in rig.capture(base(200e-6), 4 * CAPTURES)? {
        let mut one = Jitter::default();
        let (t0, d) = f.on_screen(0).ok_or("no CH1")?;
        // A capture with the pause between two runs of the pattern in it says nothing.
        if one.add(d, t0, f.dt, Slope::Rising, 0.2).is_ok()
            && one.summary(Quantity::Period).is_some_and(|p| p.max < 250e-6)
        {
            uneven.add(d, t0, f.dt, Slope::Rising, 0.2)?;
            used += 1;
        }
    }
    if used < 4 {
        return Err(format!("only {used} captures within the pattern"));
    }
    let p = uneven.summary(Quantity::Period).ok_or("no period")?;
    near("mean period", p.mean, 202e-6, 0.5e-6)?;
    near("period jitter", p.std, 2e-6, 0.2e-6)?;
    let c = uneven.summary(Quantity::CycleToCycle).ok_or("no cycle to cycle")?;
    // +4 and -4 µs in turn. The extremes also hold the generator's stray ones.
    near("cycle to cycle jitter", c.std, 4e-6, 0.3e-6)?;
    Ok(format!("square: period jitter {} RMS; 200 and 204 µs in turn: {} RMS", fmt_si(s.std, "s"), fmt_si(p.std, "s")))
}

/// The jitter breakdown of CH1's signal as it is now.
fn broken_down(rig: &mut Rig, signal: Signal) -> Result<Parts, String> {
    let mut found = Breakdown::default();
    for f in rig.capture(base(20e-6), 150)? {
        let (t0, d) = f.on_screen(0).ok_or("no CH1")?;
        // Captures that begin where the pattern does would show the same stretch of it
        // time after time, and what repeats then looks like a tone. A pause within a
        // capture is refused by itself.
        if d[..d.len() / 20].iter().any(|&v| (v as f64) > HIGH / 2.0) {
            let _ = found.add(d, t0, f.dt, signal, 0.2);
        }
    }
    let parts = found.parts().filter(|_| found.captures >= 20);
    parts.ok_or_else(|| format!("only {} captures could be used", found.captures))
}

/// 500 periods of 4 µs, each edge moved by what `moved` says for its time and whether
/// it rises, in nanoseconds.
fn jittered(rig: &mut Rig, mut moved: impl FnMut(f64, bool) -> f64) -> Result<(), String> {
    rig.signal(&["clear"])?;
    for k in 0..500 {
        let up = 1000.0 + 4000.0 * k as f64;
        let (rise, fall) = (up + moved(up, true), up + 2000.0 + moved(up + 2000.0, false));
        rig.signal(&[&format!("pulse 1 {:.0}ns 200ns at={rise:.0}ns", fall - rise)])?;
    }
    rig.signal(&["run period=4ms"])?;
    Ok(())
}

/// A number of a Gaussian spread of 1, the same each time for the same `k`.
fn scattered(k: u64) -> f64 {
    let mixed = |x: u64| {
        let x = x.wrapping_add(0x9e37_79b9_7f4a_7c15).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let x = (x ^ (x >> 29)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((x ^ (x >> 32)) >> 11) as f64 / (1u64 << 53) as f64
    };
    (-2.0 * (1.0 - mixed(2 * k)).ln()).sqrt() * (std::f64::consts::TAU * mixed(2 * k + 1)).cos()
}

/// Jitter of a known kind is put into a signal and has to come out as that kind, and a
/// steady signal must be given none.
fn jitter_parts(rig: &mut Rig) -> Check {
    const CLOCK: Signal = Signal::Clock { duty: 0.5 };
    let tones = |p: &Parts| p.tones.iter().filter(|t| !t.from_sampling).copied().collect::<Vec<_>>();
    let ns = |v: f64| fmt_si(v, "s");
    let mut text = Vec::new();
    let mut say = |what: &str, p: &Parts| {
        let line = format!(
            "{what}: {:?}, rest {}, duty {}{}, tones {:?}, pattern {:?}",
            p.verdict,
            ns(p.rest),
            ns(p.distortion),
            if p.distortion_found { "" } else { " (not claimed)" },
            tones(p).iter().map(|t| format!("{} {}", fmt_si(t.hz, "Hz"), ns(t.peak_to_peak))).collect::<Vec<_>>(),
            p.pattern.map(ns),
        );
        println!("      {line}");
        text.push(line);
    };

    rig.signal(&["square 1 250000"])?;
    let square = broken_down(rig, CLOCK)?;
    say("hardware square", &square);

    // The pattern player is steady but for a cycle of three edges of its own, 6 µs long.
    jittered(rig, |_, _| 0.0)?;
    let steady = broken_down(rig, CLOCK)?;
    say("steady pattern", &steady);
    // Tones that are not the player's.
    let others = |p: &Parts| {
        let own = |hz: f64| (hz * 12e-6 - (hz * 12e-6).round()).abs() / 12e-6 < 2e3;
        tones(p).into_iter().filter(|t| !own(t.hz)).collect::<Vec<_>>()
    };

    jittered(rig, |t, _| 80.0 * (std::f64::consts::TAU * 40e3 * t * 1e-9).sin())?;
    let toned = broken_down(rig, CLOCK)?;
    say("tone", &toned);

    jittered(rig, |_, rising| if rising { 0.0 } else { 200.0 })?;
    let wide = broken_down(rig, CLOCK)?;
    say("duty", &wide);

    let mut k = 0;
    jittered(rig, |_, _| {
        k += 1;
        60.0 * scattered(k)
    })?;
    let noisy = broken_down(rig, CLOCK)?;
    say("random", &noisy);

    // Bits of 2 µs, with and without the edges after a single bit coming late.
    let mut data = Vec::new();
    for late in [0.0, 150.0] {
        rig.signal(&["clear"])?;
        let (mut up, mut run, mut level) = (0.0, 0, false);
        for k in 0..900u64 {
            let bit = scattered(k + 10_000) > 0.0 && k < 899;
            run += 1;
            if bit != level {
                let t = 1000.0 + 2000.0 * k as f64 + if run == 1 { late } else { 0.0 };
                if bit {
                    up = t;
                } else {
                    rig.signal(&[&format!("pulse 1 {:.0}ns 200ns at={up:.0}ns", t - up)])?;
                }
                (level, run) = (bit, 0);
            }
        }
        rig.signal(&["run period=4ms"])?;
        data.push(broken_down(rig, Signal::Data { rate: Some(500e3) })?);
        say(if late > 0.0 { "data, late singles" } else { "data" }, &data[data.len() - 1]);
    }

    if !tones(&square).is_empty() || square.distortion.abs() > 10e-9 || square.rest > 3e-9 {
        return Err("a part in a hardware square wave".into());
    }
    if !others(&steady).is_empty() {
        return Err("a tone in the steady pattern that is not the player's".into());
    }
    let found = tones(&toned);
    let tone = found.first().ok_or("the tone was not found")?;
    near("tone frequency", tone.hz, 40e3, 2e3)?;
    near("tone size", tone.peak_to_peak, 160e-9, 30e-9)?;
    if !matches!(toned.verdict, Verdict::Periodic(_)) {
        return Err(format!("the tone's verdict is {:?}", toned.verdict));
    }
    near("distortion added", wide.distortion - steady.distortion, 200e-9, 25e-9)?;
    if !others(&wide).is_empty() || !others(&noisy).is_empty() {
        return Err("a tone where none was put".into());
    }
    near("random jitter", noisy.rest, (60e-9f64.powi(2) + steady.rest.powi(2)).sqrt(), 12e-9)?;
    if data[0].pattern.is_some_and(|p| p > 40e-9) || !tones(&data[0]).is_empty() {
        return Err("a part in steady data".into());
    }
    near("pattern", data[1].pattern.ok_or("no pattern found")?, 150e-9, 40e-9)?;
    Ok(text.join("; "))
}

/// A 50 Hz square wave as voltage and, on CH2 shown as amps, as a current that comes
/// later: its harmonics are known, and so is the power.
fn power_readings(rig: &mut Rig) -> Check {
    let answer = rig.signal(&["pair 50 delay=2ms"])?;
    let (hz, delay) = (field(&answer, "hz")?, field(&answer, "delay")? * 1e-9);
    let mut s = base(20e-3);
    (s.ch[1].current, s.ch[1].volts_per_amp) = (true, 1.0);
    let mut text = String::new();
    for f in rig.capture(s, 4)? {
        let (_, volts) = f.on_screen(0).ok_or("no CH1")?;
        let (_, amps) = f.on_screen(1).ok_or("no CH2")?;
        let found = power::mains_frequency(volts, f.dt).ok_or("no mains frequency")?;
        near("fundamental", found, hz, 0.1)?;
        let h = power::harmonics(volts, f.dt, found).ok_or("no harmonics")?;
        // A square wave from 0 to 3.3 V.
        near("fundamental RMS", h.list[0].rms, HIGH * std::f64::consts::SQRT_2 / std::f64::consts::PI, 0.08)?;
        near("third harmonic", h.list[2].rms / h.list[0].rms, 1.0 / 3.0, 0.015)?;
        near("second harmonic", h.list[1].rms / h.list[0].rms, 0.0, 0.015)?;
        // The odd harmonics up to the 40th.
        near("THD", h.thd, 0.47, 0.02)?;
        let p = power::power(volts, amps, f.dt, Some(found)).ok_or("no power")?;
        // Both high for the part of a period the delay leaves.
        let want = HIGH * HIGH * (0.5 - delay * hz);
        near("real power", p.real, want, 0.25)?;
        near("apparent power", p.apparent, HIGH * HIGH / 2.0, 0.3)?;
        text = format!(
            "{found:.2} Hz, {:.3} V, THD {:.1} %; {:.2} W of {:.2} VA",
            h.list[0].rms,
            100.0 * h.thd,
            p.real,
            p.apparent
        );
    }
    Ok(text)
}

/// Both channels on one signal read no phase between them.
fn in_phase(rig: &mut Rig) -> Check {
    rig.signal(&["pair 1000"])?;
    let all = analyses(&rig.capture(base(500e-6), CAPTURES)?);
    let phase = reading(&all, 1, "phase", |m| m.phase)?;
    near("phase", phase, 0.0, 2.0)?;
    let duty = reading(&all, 0, "+duty", |m| m.duty)?;
    let low = reading(&all, 0, "-width", |m| Some(m.neg_width? / m.period?))?;
    near("+duty and -duty together", duty + low, 1.0, 0.01)?;
    Ok(format!("phase {phase:.2}°, +duty and -duty make {:.1} %", (duty + low) * 100.0))
}

/// AC coupled settings around 0 V.
fn around_zero(tdiv: f64) -> Settings {
    let mut s = base(tdiv);
    for c in &mut s.ch {
        (c.coupling, c.offset_div) = (Coupling::AC, 0.0);
    }
    s.trigger.level = 0.0;
    s
}

fn crest_of_a_square(rig: &mut Rig) -> Check {
    rig.signal(&["square 1 1000"])?;
    let all = analyses(&rig.capture(around_zero(500e-6), CAPTURES)?);
    let crest = reading(&all, 0, "crest factor", |m| m.crest)?;
    // The peak includes noise and overshoot.
    near("crest factor", crest, 1.0, 0.1)?;
    Ok(format!("{crest:.3}"))
}

/// CH2 shown as a current: in phase with the voltage, then against it.
fn power_factor(rig: &mut Rig) -> Check {
    let mut text = Vec::new();
    for (phase, want) in [(0, 1.0), (180, -1.0)] {
        rig.signal(&["sine 1 1000", &format!("sine 2 1000 phase={phase}")])?;
        let mut s = around_zero(1e-3);
        (s.ch[1].current, s.ch[1].volts_per_amp, s.ch[1].volts_per_div) = (true, 1.0, s.ch[0].volts_per_div);
        let all = analyses(&rig.capture(s, CAPTURES)?);
        let got = reading(&all, 1, "power factor", |m| m.power_factor)?;
        near("power factor", got, want, 0.02)?;
        text.push(format!("{got:.3}"));
    }
    Ok(text.join(" and "))
}

/// The linear spectrum reads the RMS value of a sine.
fn linear_spectrum(rig: &mut Rig) -> Check {
    rig.signal(&["sine 1 1000"])?;
    let frames = rig.capture(around_zero(2e-3), 1)?;
    let all = analyses(&frames);
    let rms = reading(&all, 0, "RMS", |m| Some(m.rms))?;
    let f = &frames[0];
    let d = f.ch[0].as_ref().ok_or("no CH1")?;
    let spec = spectrum::spectrum(d, f.dt, Window::FlatTop).ok_or("no spectrum")?;
    let (_, level) = spec.peak().ok_or("no peak")?;
    let peak = spectrum::linear(level as f64);
    // The DAC's sine has some distortion, which only the RMS reading includes.
    near("peak level", peak, rms, rms * 0.04)?;
    Ok(format!("peak {peak:.3} V, RMS {rms:.3} V"))
}

/// Spread of the samples that lie on the high level of a square wave.
fn noise_on_top(f: &Frame) -> f64 {
    let high: Vec<f64> = f.ch[0].iter().flatten().map(|&v| v as f64).filter(|v| (v - HIGH).abs() < 0.25).collect();
    let mean = high.iter().sum::<f64>() / high.len() as f64;
    (high.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / high.len() as f64).sqrt()
}

/// Averaging lowers the noise and leaves edges and fast sines as they are.
fn averaging(rig: &mut Rig) -> Check {
    rig.signal(&["square 1 1000"])?;
    let mut s = base(200e-6);
    let one = rig.capture(s, CAPTURES)?;
    s.average = 16;
    // Enough captures to fill the average.
    let many = rig.capture(s, 24)?.split_off(16);
    let noise = |f: &[Arc<Frame>]| f.iter().map(|f| noise_on_top(f)).sum::<f64>() / f.len() as f64;
    let rise = |f: &[Arc<Frame>]| reading(&analyses(f), 0, "rise time", |m| m.rise);
    let (n1, n16) = (noise(&one), noise(&many));
    let (r1, r16) = (rise(&one)?, rise(&many)?);
    if n16 > 0.6 * n1 {
        return Err(format!("noise {n1:.4} V without, {n16:.4} V with Average 16"));
    }
    // Alignment is to the nearest sample.
    near("rise time with Average 16", r16, r1, one[0].dt)?;
    // About ten samples in a period.
    rig.signal(&["sine 1 100000"])?;
    let mut s = around_zero(500e-6);
    // Only next to the trigger, which sits 15 % into the screen: the DAC's sine wanders,
    // so further away captures drift apart and their average shrinks (to 92 % at the far
    // end).
    let amplitude = |rig: &mut Rig, s: Settings, n: usize| -> Result<f64, String> {
        let frames = rig.capture(s, n)?;
        let mut sum = 0.0;
        for f in &frames[n - CAPTURES..] {
            let (_, d) = f.on_screen(0).ok_or("no CH1")?;
            let near_trigger = &d[..d.len() * 3 / 10];
            sum += (near_trigger.iter().map(|&v| (v as f64).powi(2)).sum::<f64>() / near_trigger.len() as f64).sqrt();
        }
        Ok(sum / CAPTURES as f64)
    };
    let plain = amplitude(rig, s, CAPTURES)?;
    s.average = 16;
    let averaged = amplitude(rig, s, 24)?;
    near("sine RMS with Average 16", averaged, plain, plain * 0.05)?;
    Ok(format!(
        "noise {:.0} → {:.0} mV, rise {r1:.2e} → {r16:.2e} s, fast sine {:.1} % of its size",
        n1 * 1e3,
        n16 * 1e3,
        100.0 * averaged / plain
    ))
}

/// Wrong decoder settings must not give a clean reading of the wrong thing.
fn serial_wrong_settings(rig: &mut Rig) -> Check {
    let even = UartSettings { parity: Parity::Even, ..Default::default() };
    let serial = Serial::new(9600, even, b"Hello, OWON!".iter().map(|&b| b as u16).collect());
    let frames = capture_message(rig, &serial, 0)?;
    let (mut parity, mut rate) = (0, 0);
    for f in &frames {
        let odd = UartSettings { parity: Parity::Odd, ..serial.cfg };
        let read = decode_channel(f, 0, &odd)?.characters;
        if read.is_empty() || read.iter().any(|c| c.error.is_none()) {
            return Err(format!("odd parity on even: {} without an error", decode::as_text(&read)));
        }
        parity += read.len();
        let slow = UartSettings { baud: 4800, ..serial.cfg };
        let read = decode_channel(f, 0, &slow)?.characters;
        if read.iter().all(|c| c.error.is_none()) {
            return Err(format!("4800 baud on 9600 reads {} without an error", decode::as_text(&read)));
        }
        rate += read.iter().filter(|c| c.error.is_some()).count();
    }
    Ok(format!("wrong parity: all {parity} characters marked; half the rate: {rate} marked"))
}

/// A capture saved to a file reads the same when opened with other settings in force.
fn saved_capture(rig: &mut Rig) -> Check {
    rig.signal(&["pair 1000 delay=100us"])?;
    let frames = rig.capture(base(500e-6), 1)?;
    let live = &frames[0];
    let text = export::to_csv(live, &live.settings);
    let opened = export::from_csv(&text, base(20e-3))?;
    let both = analyses(&[live.clone(), Arc::new(opened.frame)]);
    let (a, b) = (&both[0], &both[1]);
    let pairs = [
        ("frequency", a.meas[0].and_then(|m| m.freq), b.meas[0].and_then(|m| m.freq)),
        ("Vpp", a.meas[1].map(|m| m.vpp), b.meas[1].map(|m| m.vpp)),
        ("delay", a.delay.map(|d| d.delay()), b.delay.map(|d| d.delay())),
    ];
    for (what, live, saved) in pairs {
        let (Some(live), Some(saved)) = (live, saved) else { return Err(format!("{what} is missing")) };
        near(&format!("{what} from the file"), saved, live, live.abs() * 0.002)?;
    }
    Ok(format!("{} lines; frequency, Vpp and delay agree", text.lines().count()))
}

/// Rolling captures with these settings until one passes `done`, which it returns,
/// with the time that took.
fn roll_until(
    rig: &mut Rig,
    s: Settings,
    seconds: f64,
    done: impl Fn(&Frame) -> bool,
) -> Result<(Arc<Frame>, f64), String> {
    rig.scope.push(s);
    let (started, mut seen) = (Instant::now(), rig.scope.seq());
    while started.elapsed().as_secs_f64() < seconds {
        let f = rig.scope.next(&s, seen, Duration::from_secs(5))?.ok_or("the trace stopped moving")?;
        seen = f.seq;
        rig.last = Some(f.clone());
        if done(&f) {
            return Ok((f, started.elapsed().as_secs_f64()));
        }
    }
    Err(format!("not there after {seconds} s"))
}

fn samples(f: &Frame) -> usize {
    f.ch[0].as_ref().map_or(0, Vec::len)
}

/// Slow squares at 500 ms/div: the trace grows at the sample rate until it fills the
/// screen, reads right, and its newest end follows the signal at once.
fn roll(rig: &mut Rig) -> Check {
    rig.signal(&["square 1 1", "square 2 2 duty=25"])?;
    let mut s = base(0.5);
    // Samples the scope never wrote would then read below the signal.
    s.ch[0].offset_div = 0.5;
    let (first, after) = roll_until(rig, s, 3.0, |f| samples(f) >= 1000)?;
    near("seconds for the first 1000 samples", after, 1.0, 0.4)?;
    if !first.rolling || first.triggered {
        return Err("not a rolling trace".into());
    }
    let lowest = first.ch[0].iter().flatten().fold(f32::MAX, |a, &v| a.min(v));
    if lowest < -0.3 {
        return Err(format!("the trace begins with samples from before it: {lowest:.2} V"));
    }
    let (full, _) = roll_until(rig, s, 8.0, |f| samples(f) >= 5090)?;
    let all = analyses(std::slice::from_ref(&full));
    not_clipped(&all)?;
    let mut text = Vec::new();
    for (c, hz, duty) in [(0, 1.0, 0.5), (1, 2.0, 0.25)] {
        let f = reading(&all, c, "frequency", |m| m.freq)?;
        near(&format!("CH{} frequency", c + 1), f, hz, hz * 0.005)?;
        near(&format!("CH{} duty", c + 1), reading(&all, c, "duty", |m| m.duty)?, duty, 0.01)?;
        near(&format!("CH{} amplitude", c + 1), reading(&all, c, "amplitude", |m| Some(m.top - m.base))?, HIGH, 0.5)?;
        text.push(format!("CH{} {f:.4} Hz", c + 1));
    }
    // A steady level, then a step: how soon it shows at the right edge.
    rig.signal(&["level 1 0"])?;
    let newest =
        |f: &Frame, high: bool| f.ch[0].as_ref().is_some_and(|d| d.iter().rev().take(20).all(|&v| (v > 1.6) == high));
    roll_until(rig, s, 3.0, |f| newest(f, false))?;
    rig.signal(&["level 1 1"])?;
    let (_, late) = roll_until(rig, s, 3.0, |f| newest(f, true))?;
    near("seconds until a step shows", late, 0.0, 0.4)?;
    Ok(format!("{}, a step shows after {late:.2} s", text.join(", ")))
}

/// A slower timebase, a change that starts the trace again, and the way back to an
/// ordinary timebase.
fn roll_changes(rig: &mut Rig) -> Check {
    rig.signal(&["square 1 2"])?;
    let mut s = base(2.0);
    let (f, _) = roll_until(rig, s, 8.0, |f| samples(f) >= 1250)?;
    let all = analyses(std::slice::from_ref(&f));
    let hz = reading(&all, 0, "frequency", |m| m.freq)?;
    near("frequency at 2 s/div", hz, 2.0, 0.02)?;
    // Another trigger level leaves the trace alone, another range does not.
    s.trigger.level = 1.0;
    let (kept, _) = roll_until(rig, s, 2.0, |_| true)?;
    if samples(&kept) < 1250 {
        return Err(format!("the trigger level cut the trace to {} samples", samples(&kept)));
    }
    s.step_volts(0, 1);
    roll_until(rig, s, 3.0, |f| samples(f) < 500)?;
    let (f, _) = roll_until(rig, s, 8.0, |f| samples(f) >= 1000)?;
    let swing = reading(&analyses(std::slice::from_ref(&f)), 0, "amplitude", |m| Some(m.top - m.base))?;
    near("amplitude after a change of range", swing, HIGH, 0.5)?;
    // The slowest timebase gives its first samples within a second or two.
    let (slow, after) = roll_until(rig, base(100.0), 5.0, |f| samples(f) >= 10)?;
    rig.signal(&["square 1 1000"])?;
    let frames = rig.capture(base(500e-6), CAPTURES)?;
    let back = reading(&analyses(&frames), 0, "frequency", |m| m.freq)?;
    near("frequency back at 500 µs/div", back, 1000.0, 5.0)?;
    Ok(format!("{hz:.3} Hz at 2 s/div, {} samples after {after:.1} s at 100 s/div, then {back:.1} Hz", samples(&slow)))
}

/// Normal and Single at 500 ms/div, on one pulse every 7 s.
fn roll_triggers(rig: &mut Rig) -> Check {
    rig.signal(&["pulse 1 100ms 100ms", "run period=7s"])?;
    let mut s = base(0.5);
    s.hpos = 0.2;
    s.trigger.mode = TrigMode::Normal;
    let right = s.t_right();
    // The pulse must be at the trigger point and the screen filled to its right.
    let check = |f: &Frame| -> Result<(), String> {
        let d = f.ch[0].as_ref().ok_or("no CH1")?;
        let at = |t: f64| f.value_at(d, t).ok_or("the trace does not reach across the screen");
        let (before, after) = (at(-0.02)?, at(0.02)?);
        if before > 1.0 || after < 2.3 {
            return Err(format!("{before:.2} V before the trigger point, {after:.2} V after it"));
        }
        at(right - 0.01)?;
        Ok(())
    };
    let (first, _) = roll_until(rig, s, 25.0, |f| f.triggered)?;
    check(&first)?;
    // The next one, a period later: the moving trace must not come in between.
    let (started, mut seen) = (Instant::now(), first.seq);
    let second = loop {
        match rig.scope.next(&s, seen, Duration::from_secs(10))? {
            Some(f) if f.rolling => return Err("the trace rolled on after a capture in Normal mode".into()),
            Some(f) => break f,
            None if started.elapsed().as_secs() < 10 => seen = rig.scope.seq(),
            None => return Err("no second capture".into()),
        }
    };
    let between = started.elapsed().as_secs_f64();
    check(&second)?;
    near("seconds between captures", between, 7.0, 0.5)?;

    s.trigger.mode = TrigMode::Single;
    let chosen = Instant::now();
    let (single, took) = roll_until(rig, s, 15.0, |f| f.triggered)?;
    check(&single)?;
    // The screen right of the trigger point takes 4 s.
    if chosen.elapsed().as_secs_f64() < 3.9 {
        return Err(format!("Single stopped after {took:.1} s, on a pulse from before"));
    }
    if rig.scope.core.settings().running {
        return Err("Single did not stop".into());
    }
    // Out of reach: nothing but the moving trace, until a force.
    s.trigger.mode = TrigMode::Normal;
    s.trigger.level = 5.0;
    roll_until(rig, s, 3.0, |f| f.rolling)?;
    rig.scope.core.send(Command::Force);
    let (forced, took) = roll_until(rig, s, 2.0, |f| !f.rolling)?;
    if forced.triggered {
        return Err("a forced capture reads as triggered".into());
    }
    Ok(format!(
        "captures {between:.2} s apart, Single after {:.1} s, forced after {took:.2} s",
        chosen.elapsed().as_secs_f64()
    ))
}

/// High resolution on a steady level: the same mean, much less noise and finer steps.
fn high_resolution(rig: &mut Rig) -> Check {
    rig.signal(&["dc 1 1.5", "square 2 1k"])?;
    let mut got = Vec::new();
    for acquire in [Acquire::Sample, Acquire::HighRes] {
        let mut s = base(1e-3);
        (s.acquire, s.trigger.mode) = (acquire, TrigMode::Auto);
        // Triggered by nothing on the steady channel: the square gives the other reading.
        s.trigger.source = Chan::CH2;
        s.trigger.level = HIGH / 2.0;
        let frames = rig.capture(s, CAPTURES)?;
        let all = analyses(&frames);
        let mean = reading(&all, 0, "mean", |m| Some(m.mean))?;
        let noise = frames
            .iter()
            .filter_map(|f| f.ch[0].as_ref())
            .map(|d| {
                let m = d.iter().map(|&x| x as f64).sum::<f64>() / d.len() as f64;
                (d.iter().map(|&x| (x as f64 - m).powi(2)).sum::<f64>() / d.len() as f64).sqrt()
            })
            .sum::<f64>()
            / frames.len() as f64;
        let hz = reading(&all, 1, "frequency", |m| m.freq)?;
        near("CH2 frequency", hz, 1000.0, 5.0)?;
        got.push((mean, noise));
    }
    let [(mean, noise), (smooth_mean, smooth_noise)] = [got[0], got[1]];
    near("mean with high resolution", smooth_mean, mean, 0.02)?;
    if smooth_noise > 0.6 * noise {
        return Err(format!("noise is {smooth_noise:.4} V rms with high resolution, {noise:.4} V without"));
    }
    let step = base(1e-3).ch[0].vdiv() / COUNTS_PER_DIV;
    Ok(format!(
        "noise {:.2} counts rms, {:.2} with high resolution; mean {mean:.3} and {smooth_mean:.3} V",
        noise / step,
        smooth_noise / step
    ))
}

/// Pulses far shorter than the time between two samples: peak detect must show every
/// one of them, plain sampling hardly any.
fn peak_detect(rig: &mut Rig) -> Check {
    // 150 ns every 20 ms or so, at 20 µs and 2 ms between samples (roll mode).
    rig.signal(&["pulse 1 150ns 20ms", "run period=21ms"])?;
    let mut text = Vec::new();
    for tdiv in [10e-3, 1.0] {
        let mut seen = [0, 0];
        for (k, acquire) in [Acquire::Sample, Acquire::Peak].into_iter().enumerate() {
            let mut s = base(tdiv);
            s.acquire = acquire;
            s.average = 16;
            let frames = if s.roll() {
                // Five seconds of trace.
                vec![roll_until(rig, s, 12.0, |f| samples(f) >= 2500)?.0]
            } else {
                rig.capture(s, CAPTURES)?
            };
            for f in &frames {
                let d = f.ch[0].as_ref().ok_or("no CH1")?;
                // Pulses are far apart: every rise is one.
                let rises: Vec<usize> =
                    d.windows(2).enumerate().filter(|(_, w)| w[0] < 1.6 && w[1] >= 1.6).map(|(i, _)| i).collect();
                if acquire == Acquire::Peak {
                    // They come at even intervals, so a missing one leaves a double gap.
                    let mut gaps: Vec<usize> = rises.windows(2).map(|w| w[1] - w[0]).collect();
                    gaps.sort_unstable();
                    let (Some(&usual), Some(&longest)) = (gaps.get(gaps.len() / 2), gaps.last()) else {
                        return Err(format!("{}/div: peak detect shows {} pulses", fmt_knob(tdiv, "s"), rises.len()));
                    };
                    if longest as f64 > 1.5 * usual as f64 {
                        return Err(format!(
                            "{}/div: pulses {usual} samples apart, but one gap is {longest}",
                            fmt_knob(tdiv, "s")
                        ));
                    }
                }
                seen[k] += rises.len();
            }
            if acquire == Acquire::Peak {
                // The idle channel must stay idle, noise peaks and all.
                for a in analyses(&frames) {
                    if a.meas[1].is_some_and(|m| m.freq.is_some()) {
                        return Err("noise on CH2 is read as a signal".into());
                    }
                }
            }
        }
        if seen[0] * 4 > seen[1] {
            return Err(format!("plain sampling shows {} pulses, peak detect {}", seen[0], seen[1]));
        }
        text.push(format!("{}/div: {} pulses with peak detect, {} without", fmt_knob(tdiv, "s"), seen[1], seen[0]));
    }
    Ok(text.join("; "))
}

/// Run a Bode sweep as the window does, with `commands` making the generator send a
/// frequency; the last answer must give it.
fn run_sweep(
    rig: &mut Rig,
    frequencies: Vec<f64>,
    coarse: bool,
    mut commands: impl FnMut(f64) -> Vec<String>,
    mut answered: impl FnMut(&str) -> Result<(), String>,
) -> Result<Vec<bode::Point>, String> {
    let began = Instant::now();
    let (mut sweep, mut step) = sweep::Sweep::start(base(1e-3), Default::default(), frequencies, Duration::ZERO);
    sweep.coarse = coarse;
    let mut seen = rig.scope.seq();
    loop {
        step = match step {
            sweep::Step::Generate(hz) => {
                let commands = commands(hz);
                let commands: Vec<&str> = commands.iter().map(String::as_str).collect();
                let answer = rig.signal(&commands)?;
                answered(&answer)?;
                sweep.generated(field(&answer, "hz")?, began.elapsed())
            }
            sweep::Step::Done(text) => {
                return if sweep.skipped.is_empty() { Ok(sweep.points) } else { Err(text) };
            }
            sweep::Step::Apply(s) => {
                rig.scope.push(s);
                sweep::Step::Wait
            }
            sweep::Step::Wait => {
                let f = rig.scope.next(&sweep.wanted, seen, Duration::from_secs(20))?.ok_or("no captures arrived")?;
                seen = f.seq;
                rig.last = Some(f.clone());
                sweep.frame(&f, began.elapsed())
            }
        };
    }
}

/// CH2 a known time later than CH1: 0 dB, and a phase that grows with frequency.
fn bode_sweep_delay(rig: &mut Rig) -> Check {
    const DELAY: f64 = 2e-6;
    let began = Instant::now();
    let frequencies = bode::frequencies(20.0, 100e3, 3);
    // The delay the generator can make differs a little from one frequency to another.
    let mut delays = Vec::new();
    let points = run_sweep(
        rig,
        frequencies,
        false,
        |hz| vec![format!("pair {hz:.0} delay={:.0}ns", DELAY * 1e9)],
        |answer| {
            delays.push((field(answer, "hz")?, field(answer, "delay")? * 1e-9));
            Ok(())
        },
    )?;
    let (mut worst_gain, mut worst_phase) = (0.0f64, 0.0f64);
    for p in &points {
        let closest = delays.iter().min_by(|a, b| (a.0 - p.hz).abs().total_cmp(&(b.0 - p.hz).abs()));
        let delay = closest.map_or(DELAY, |d| d.1);
        let phase = bode::wrap(p.phase_deg + 360.0 * p.hz * delay);
        near(&format!("gain at {:.0} Hz", p.hz), p.gain_db, 0.0, 0.3)?;
        near(&format!("phase error at {:.0} Hz", p.hz), phase, 0.0, 1.5)?;
        (worst_gain, worst_phase) = (worst_gain.max(p.gain_db.abs()), worst_phase.max(phase.abs()));
    }
    Ok(format!(
        "{} points 20 Hz to 100 kHz in {:.0} s: gain within {worst_gain:.2} dB, phase within {worst_phase:.2}°",
        points.len(),
        began.elapsed().as_secs_f64()
    ))
}

/// The DAC's sine, half as large and upside down on CH2: -6 dB and 180°.
fn bode_sweep_sine(rig: &mut Rig) -> Check {
    let points = run_sweep(
        rig,
        vec![200.0, 1e3, 5e3, 20e3, 80e3],
        true,
        // One frequency for both outputs: CH1 comes last, for its answer.
        |hz| vec!["off".into(), format!("sine 2 {hz:.0} atten=6 phase=180"), format!("sine 1 {hz:.0}")],
        |_| Ok(()),
    )?;
    let mut text = Vec::new();
    for p in &points {
        near(&format!("gain at {:.0} Hz", p.hz), p.gain_db, -6.0, 0.8)?;
        near(&format!("phase at {:.0} Hz", p.hz), bode::wrap(p.phase_deg - 180.0), 0.0, 4.0)?;
        text.push(format!("{:.0} Hz {:.2} dB {:.1}°", p.hz, p.gain_db, p.phase_deg));
    }
    Ok(text.join(", "))
}

/// Output 2 held low, so CH2 sees only noise and crosstalk: no plot of that.
fn bode_sweep_silent(rig: &mut Rig) -> Check {
    let frequencies = bode::frequencies(20.0, 5e6, 3);
    let square = |hz: f64| vec!["off".into(), format!("square 1 {hz:.0}")];
    match run_sweep(rig, frequencies, false, square, |_| Ok(())) {
        Err(e) if e.contains("no signal on CH2") => Ok(e),
        Ok(points) if points.is_empty() => Ok("no points".into()),
        Ok(points) => Err(format!("{} points of nothing", points.len())),
        Err(e) => Err(e),
    }
}

/// A signal on CH2 that has nothing to do with the sweep: it must still end.
fn bode_sweep_unrelated(rig: &mut Rig) -> Check {
    let began = Instant::now();
    let mut first = true;
    let result = run_sweep(
        rig,
        vec![200.0, 5e3, 100e3],
        false,
        |hz| {
            let mut commands = vec![format!("square 1 {hz:.0}")];
            if std::mem::take(&mut first) {
                commands.insert(0, "square 2 1234".into());
            }
            commands
        },
        |_| Ok(()),
    );
    let took = began.elapsed().as_secs_f64();
    if took > 120.0 {
        return Err(format!("took {took:.0} s"));
    }
    Ok(match result {
        Ok(points) => format!("ended after {took:.0} s with {} points", points.len()),
        Err(e) => format!("ended after {took:.0} s: {e}"),
    })
}

/// Both outputs the same square wave but for a delay: its harmonics give the response
/// at many frequencies at once.
fn bode_from_captures(rig: &mut Rig) -> Check {
    const DELAY: f64 = 5e-6;
    rig.signal(&[&format!("pair 1000 delay={:.0}ns", DELAY * 1e9)])?;
    let mut transfer = bode::Transfer::default();
    for f in rig.capture(base(500e-6), 2 * CAPTURES)? {
        if let [Some(x), Some(y), ..] = &f.ch {
            transfer.add(x, y, f.dt);
        }
    }
    let points: Vec<bode::Point> = transfer.points(20).into_iter().filter(|p| p.hz < 30e3).collect();
    if points.len() < 6 {
        return Err(format!("only {} points", points.len()));
    }
    for p in &points {
        near(&format!("gain at {:.0} Hz", p.hz), p.gain_db, 0.0, 0.5)?;
        near(&format!("phase error at {:.0} Hz", p.hz), bode::wrap(p.phase_deg + 360.0 * p.hz * DELAY), 0.0, 4.0)?;
        near(&format!("coherence at {:.0} Hz", p.hz), p.coherence.unwrap_or(0.0), 1.0, 0.05)?;
    }
    let last = points.last().map_or(0.0, |p| p.hz);
    Ok(format!("{} points up to {} from {} captures", points.len(), fmt_si(last, "Hz"), transfer.count))
}

/// A generator turned by hand: a point appears for each frequency it rests at.
fn bode_by_hand(rig: &mut Rig) -> Check {
    let mut steady = bode::Steady::default();
    let mut points = Vec::new();
    for hz in [1000.0, 2500.0, 4000.0] {
        rig.signal(&[&format!("pair {hz} delay=5000ns")])?;
        for f in rig.capture(base(500e-6), CAPTURES)? {
            if let [Some(x), Some(y), ..] = &f.ch
                && let Some(p) = bode::tone(x, y, f.dt, None).and_then(|t| steady.push(t))
            {
                bode::insert(&mut points, p);
            }
        }
    }
    if points.len() != 3 {
        return Err(format!("{} points for 3 frequencies", points.len()));
    }
    for (p, hz) in points.iter().zip([1000.0, 2500.0, 4000.0]) {
        near("frequency", p.hz, hz, 0.005 * hz)?;
        near("phase", p.phase_deg, -360.0 * hz * 5e-6, 1.5)?;
        near("gain", p.gain_db, 0.0, 0.3)?;
    }
    Ok("3 points at 1, 2.5 and 4 kHz".into())
}

/// Two square waves, one a quarter period late, combined by formulas.
fn math_formulas(rig: &mut Rig) -> Check {
    rig.signal(&["pair 1000 delay=250000ns"])?;
    let s = base(500e-6);
    let frames = rig.capture(s, CAPTURES)?;
    let read = |text: &str| -> Vec<Analysis> {
        let op = MathOp::Formula(Formula::new(text));
        let delay = DelaySettings::default();
        frames.iter().map(|f| analysis::analyze(f, s.t_left(), s.t_right(), &delay, op)).collect()
    };
    let math = |all: &[Analysis], what: &str, get: fn(&ChanMeas) -> Option<f64>| {
        mean(all, what, |a| a.math.and_then(|m| get(&m)))
    };
    // Different for half of every half period: twice the frequency.
    let all = read("ch1 xor ch2");
    let hz = math(&all, "XOR frequency", |m| m.freq)?;
    near("XOR frequency", hz, 2000.0, 10.0)?;
    let both = math(&read("ch1 and ch2"), "AND mean", |m| Some(m.mean))?;
    near("AND mean", both, 0.25, 0.02)?;
    let sum = math(&read("(ch1 + ch2) / 2"), "half the sum, mean", |m| Some(m.mean))?;
    near("half the sum, mean", sum, HIGH / 2.0, 0.15)?;
    // The area under a square wave of ±1.65 V rises and falls by 1.65 V × 500 µs.
    let area = math(&read("int(ch1 - mean(ch1))"), "integral, Vpp", |m| Some(m.vpp))?;
    // The record is a little longer than five periods, so its mean leaves a slope.
    near("integral, peak to peak", area, HIGH / 2.0 * 500e-6, 2e-4)?;
    Ok(format!("XOR {hz:.0} Hz, AND {both:.3}, integral {} peak to peak", fmt_si(area, "Vs")))
}

/// A 1 kHz square through the channel filters: a high-pass takes its mean away, a
/// band-pass around 3 kHz leaves the third harmonic, a band-stop there removes it.
fn filters(rig: &mut Rig) -> Check {
    rig.signal(&["square 1 1000"])?;
    let with = |rig: &mut Rig, filter: Filter, from: f64, to: f64| -> Result<(Analysis, Vec<f64>), String> {
        let mut s = base(500e-6);
        (s.ch[0].filter, s.ch[0].low_pass, s.ch[0].upper) = (filter, from, to);
        // The trace is centred once the mean is gone: trigger without waiting.
        let frames = rig.capture(s, CAPTURES)?;
        let f = frames.last().ok_or("no capture")?;
        let d = f.ch[0].as_ref().ok_or("CH1 is off")?;
        let spec = spectrum::spectrum(d, f.dt, Window::FlatTop).ok_or("no spectrum")?;
        let levels = [1000.0, 3000.0].map(|hz| spectrum::linear(spec.level_at(hz) as f64)).to_vec();
        Ok((analyses(&frames)[0], levels))
    };
    let (_, raw) = with(rig, Filter::LowPass, 0.0, 10e3)?;
    let (high, _) = with(rig, Filter::HighPass, 100.0, 10e3)?;
    let mean = high.meas[0].ok_or("no readings")?.mean;
    near("mean after the high-pass", mean, 0.0, 0.1)?;
    let (pass, levels) = with(rig, Filter::BandPass, 2400.0, 3800.0)?;
    let hz = pass.meas[0].and_then(|m| m.freq).ok_or("no frequency after the band-pass")?;
    near("frequency after the band-pass", hz, 3000.0, 60.0)?;
    near("third harmonic kept", levels[1] / raw[1], 1.0, 0.15)?;
    near("fundamental after the band-pass", levels[0] / raw[0], 0.0, 0.2)?;
    let (_, stopped) = with(rig, Filter::BandStop, 2400.0, 3800.0)?;
    near("third harmonic after the band-stop", stopped[1] / raw[1], 0.0, 0.1)?;
    near("fundamental after the band-stop", stopped[0] / raw[0], 1.0, 0.1)?;
    Ok(format!(
        "high-pass mean {mean:.3} V, band-pass {hz:.0} Hz, third harmonic stopped to {:.3}",
        stopped[1] / raw[1]
    ))
}

/// The phase the XY view shows, for a known delay.
fn xy_view_phase(rig: &mut Rig) -> Check {
    let answer = rig.signal(&["pair 1000 delay=125000ns"])?;
    let want = 360.0 * field(&answer, "delay")? * 1e-9 * field(&answer, "hz")?;
    let mut seen = Vec::new();
    for f in rig.capture(base(500e-6), CAPTURES)? {
        let (Some(a), Some(b)) = (&f.ch[0], &f.ch[1]) else { return Err("a channel is off".into()) };
        match measure::xy_phase(a, b, f.dt, [0.3; 2]) {
            Some(measure::XyPhase::Lag(_, deg)) => {
                near("phase", deg, want, 1.5)?;
                seen.push(deg);
            }
            other => return Err(format!("no phase: {other:?}")),
        }
    }
    Ok(format!("{:.2}° for {want:.2}°", seen.iter().sum::<f64>() / seen.len() as f64))
}

/// A square wave straight from the generator has square corners, on both channels.
fn probe_corners(rig: &mut Rig) -> Check {
    rig.signal(&["square 1 1000", "square 2 1000"])?;
    let mut worst = [0.0f64; 2];
    for f in rig.capture(base(200e-6), CAPTURES)? {
        // The one that fails is the one kept.
        rig.last = Some(f.clone());
        for c in 0..2 {
            // As the window judges it: the samples on the screen.
            let (_, d) = f.on_screen(c).ok_or("a channel is off")?;
            let error = probecomp::corner_error(d, 0.3)?;
            if error.abs() > worst[c].abs() {
                worst[c] = error;
            }
        }
    }
    for c in 0..2 {
        near(&format!("CH{} corner error", c + 1), worst[c], 0.0, 0.02)?;
    }
    Ok(format!("corners off by {:+.2} % and {:+.2} % at most", worst[0] * 100.0, worst[1] * 100.0))
}

/// Peak detect on a fast-edged square: each pair of samples is a lowest and a highest
/// reading in either order, so a pair at an edge must not count as two more edges.
fn peak_timing(rig: &mut Rig) -> Check {
    let answer = rig.signal(&["square 1 100000 duty=30", "square 2 100000"])?;
    let hz = field(&answer, "hz")?;
    let mut s = base(10e-6);
    s.acquire = Acquire::Peak;
    let frames = rig.capture(s, CAPTURES)?;
    if !frames.iter().all(|f| f.settings.peak()) {
        return Err("peak detect is not on at 10 µs/div".into());
    }
    let mut worst = [(0.0f64, 0.0f64); 2];
    for f in &frames {
        rig.last = Some(f.clone());
        let a = analyses(std::slice::from_ref(f));
        let duty = [0.3, 0.5];
        for c in 0..2 {
            let m = a[0].meas[c].ok_or("a channel is off")?;
            let got = m.freq.ok_or(format!("CH{} has no frequency", c + 1))?;
            near(&format!("CH{} frequency", c + 1), got, hz, hz * 0.01)?;
            let d = m.duty.ok_or(format!("CH{} has no duty", c + 1))?;
            near(&format!("CH{} duty", c + 1), d, duty[c], 0.03)?;
            worst[c].0 = worst[c].0.max((got / hz - 1.0).abs());
            worst[c].1 = worst[c].1.max((d - duty[c]).abs());
        }
    }
    Ok(format!(
        "frequency off by {:.2} % and {:.2} %, duty by {:.1} and {:.1} points at most",
        worst[0].0 * 100.0,
        worst[1].0 * 100.0,
        worst[0].1 * 100.0,
        worst[1].1 * 100.0
    ))
}

/// Captures a software trigger keeps.
fn soft_capture(rig: &mut Rig, s: Settings, c: &Condition, count: usize) -> Result<Vec<Arc<Frame>>, String> {
    rig.scope.core.send(Command::SoftTrigger(Some(c.clone())));
    let frames = rig.capture(s, count);
    let counts = {
        let counts = {
            let soft = rig.scope.core.soft_trigger().read();
            (soft.looked, soft.kept)
        };
        rig.scope.core.send(Command::SoftTrigger(None));
        counts
    };
    let frames = frames.map_err(|e| format!("{e} ({} looked at, {} kept)", counts.0, counts.1))?;
    for f in &frames {
        let (from, to) = (f.settings.t_left(), f.settings.t_right());
        if softtrig::find(f, c, from, to).is_none() && !f.settings.roll() {
            return Err("a capture was kept that does not match".into());
        }
    }
    Ok(frames)
}

/// A software trigger must keep nothing of this signal.
fn soft_nothing(rig: &mut Rig, s: Settings, c: &Condition) -> Result<u64, String> {
    // Let the signal settle before counting.
    rig.scope.push(s);
    std::thread::sleep(Duration::from_secs_f64(0.3 + 20.0 * s.tdiv()));
    rig.scope.core.send(Command::SoftTrigger(Some(c.clone())));
    rig.scope.push(s);
    std::thread::sleep(Duration::from_millis(1500));
    let (looked, kept) = {
        let soft = rig.scope.core.soft_trigger().read();
        (soft.looked, soft.kept)
    };
    rig.scope.core.send(Command::SoftTrigger(None));
    if kept > 0 || looked < 5 {
        return Err(format!("{kept} of {looked} captures kept, expected none of several"));
    }
    Ok(looked)
}

/// A whole pulse of 10 µs and one of 1.5 µs, which a 50 kHz low-pass makes a runt of.
const WHOLE: &str = "pulse 1 10us 40us";
const SHORT: &str = "pulse 1 1500ns 40us";

fn soft_pulses() -> Settings {
    let mut s = base(20e-6);
    s.ch[0].low_pass = 50e3;
    s.trigger.level = 0.5;
    s
}

fn soft_runt(rig: &mut Rig) -> Check {
    let c = Condition { kind: SoftKind::Runt, low: 0.5, high: 2.4, ..Condition::default() };
    rig.signal(&[WHOLE, "run period=1ms"])?;
    let looked = soft_nothing(rig, soft_pulses(), &c)?;
    rig.signal(&["stop", "clear", WHOLE, SHORT, "run period=1ms"])?;
    let frames = soft_capture(rig, soft_pulses(), &c, CAPTURES)?;
    let f = &frames[0];
    let spans = softtrig::find(f, &c, f.settings.t_left(), f.settings.t_right()).unwrap_or_default();
    Ok(format!("nothing of {looked} without one; {} runt at {:.1} µs", spans.len(), spans[0].0 * 1e6))
}

fn soft_window(rig: &mut Rig) -> Check {
    // Left only by a pulse that gets above 2.4 V.
    let c = Condition { kind: SoftKind::Window, low: -1.0, high: 2.4, ..Condition::default() };
    rig.signal(&[SHORT, "run period=1ms"])?;
    let looked = soft_nothing(rig, soft_pulses(), &c)?;
    rig.signal(&["stop", "clear", WHOLE, SHORT, "run period=1ms"])?;
    soft_capture(rig, soft_pulses(), &c, CAPTURES)?;
    soft_capture(rig, soft_pulses(), &Condition { enters: true, ..c }, CAPTURES)?;
    Ok(format!("nothing of {looked} below the top; leaving and entering kept"))
}

fn soft_timeout(rig: &mut Rig) -> Check {
    // A steady square has an edge every 50 µs; a burst ends in 1.6 ms of silence.
    let c =
        Condition { kind: SoftKind::Timeout, time: 200e-6, levels: [HIGH / 2.0; MAX_CHANNELS], ..Condition::default() };
    rig.signal(&["square 1 10000"])?;
    let s = base(100e-6);
    let looked = soft_nothing(rig, s, &c)?;
    rig.signal(&["off", "clear", "pulse 1 20us 20us count=10", "run period=2ms"])?;
    soft_capture(rig, s, &c, CAPTURES)?;
    Ok(format!("nothing of {looked} while it ran; the stop of a burst kept"))
}

/// A signal that stops while the trace rolls.
fn soft_timeout_rolling(rig: &mut Rig) -> Check {
    let c =
        Condition { kind: SoftKind::Timeout, time: 1.0, levels: [HIGH / 2.0; MAX_CHANNELS], ..Condition::default() };
    rig.signal(&["square 1 10"])?;
    let mut s = base(500e-3);
    // Half the screen before the trigger point, so that the edge before it is in sight.
    (s.trigger.mode, s.hpos) = (TrigMode::Single, 0.5);
    rig.scope.core.send(Command::SoftTrigger(Some(c)));
    let result = (|| {
        rig.scope.push(s);
        // The trace rolls and nothing is caught while the signal runs.
        std::thread::sleep(Duration::from_secs(4));
        if !rig.scope.core.settings().running {
            return Err("caught a timeout while the signal ran".to_string());
        }
        rig.signal(&["off"])?;
        let stopped = Instant::now();
        while rig.scope.core.settings().running {
            if stopped.elapsed() > Duration::from_secs(12) {
                return Err("the stop of the signal was not caught".into());
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let f = rig.scope.latest().ok_or("no capture")?;
        rig.last = Some(f.clone());
        let d = f.ch[0].as_ref().ok_or("CH1 is off")?;
        let edges = measure::edges(d, f.t0, f.dt, HIGH / 2.0, 0.2, Slope::Rising);
        let last = *edges.last().ok_or("no edge in the capture")?;
        // The trigger point is a second after the last edge of either direction.
        near("time from the last rising edge", -last, 1.05, 0.1)?;
        Ok(format!(
            "caught {:.2} s after the stop, the last edge {:.2} s before",
            stopped.elapsed().as_secs_f64(),
            -last
        ))
    })();
    rig.scope.core.send(Command::SoftTrigger(None));
    result
}

fn soft_pattern(rig: &mut Rig) -> Check {
    // CH1 high and CH2 still low for the 100 µs the second is late.
    let answer = rig.signal(&["pair 1000 delay=100us"])?;
    let delay = field(&answer, "delay")? * 1e-9;
    let s = base(200e-6);
    let c = Condition {
        kind: SoftKind::Pattern,
        pattern: [Want::High, Want::Low, Want::Any, Want::Any],
        levels: [HIGH / 2.0; MAX_CHANNELS],
        lasts: Lasts::Longer,
        time: delay * 0.5,
        ..Condition::default()
    };
    soft_capture(rig, s, &c, CAPTURES)?;
    soft_nothing(rig, s, &Condition { time: delay * 1.5, ..c.clone() })?;
    soft_nothing(rig, s, &Condition { lasts: Lasts::Shorter, time: delay * 0.5, ..c.clone() })?;
    soft_capture(rig, s, &Condition { lasts: Lasts::Shorter, time: delay * 1.5, ..c }, CAPTURES)?;
    Ok(format!("kept and refused by how long the pattern held ({:.1} µs)", delay * 1e6))
}

/// The runt of `soft_runt` again, told apart by areas: the whole pulse is at 10 µs
/// after the trigger or the runt is.
fn soft_zone(rig: &mut Rig) -> Check {
    rig.signal(&[WHOLE, "run period=1ms"])?;
    let s = soft_pulses();
    // High up in the middle of the whole pulse, which begins at the trigger point.
    let area = Zone { channel: Chan::CH1, time: [3e-6, 8e-6], level: [2.4, 4.0] };
    let zone = |pass| Condition { kind: SoftKind::Zone, zones: vec![TrigZone { area, pass }], ..Condition::default() };
    soft_capture(rig, s, &zone(true), CAPTURES)?;
    let looked = soft_nothing(rig, s, &zone(false))?;
    // Only short pulses reach no higher.
    rig.signal(&["stop", "clear", SHORT, "run period=1ms"])?;
    soft_capture(rig, s, &zone(false), CAPTURES)?;
    soft_nothing(rig, s, &zone(true))?;
    Ok(format!("kept and refused by the area ({looked} looked at)"))
}

/// `commands` make a signal that holds the value of `c`, `other` one that does not.
fn soft_value(rig: &mut Rig, other: &str, commands: &str, s: Settings, c: &Condition) -> Result<u64, String> {
    rig.signal(&["clear", other, "run period=20ms"])?;
    let looked = soft_nothing(rig, s, c)?;
    rig.signal(&["stop", "clear", commands, "run period=20ms"])?;
    soft_capture(rig, s, c, CAPTURES)?;
    Ok(looked)
}

/// NMEA sentences every 500 ms, followed for 5 s at 100 kS/s and written to a file: each
/// sentence once, its checksum right, 500 ms apart by the scope's clock.
fn decoded_log(rig: &mut Rig) -> Check {
    let sentence = b"$GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,*47\r\n";
    let hex: Vec<String> = sentence.iter().map(|b| format!("{b:02x}")).collect();
    rig.signal(&["clear", &format!("uart 1 9600 8N1 {}", hex.join(" ")), "run period=500ms"])?;
    rig.scope.push(base(5e-3));
    std::thread::sleep(Duration::from_millis(500));
    let path = std::env::temp_dir().join(format!("ownoscope-bench-declog-{}.csv", std::process::id()));
    let log = crate::declog::DecodedLog::start(crate::declog::Setup::default(), Some(path.clone()))?;
    rig.scope.core.send(Command::DecodedLog(crate::acquisition::api::DecodedLogCommand::Start(Box::new(log))));
    std::thread::sleep(Duration::from_secs(5));
    rig.scope.core.send(Command::DecodedLog(crate::acquisition::api::DecodedLogCommand::Stop));
    std::thread::sleep(Duration::from_millis(200));
    let guard = rig.scope.core.declog().read();
    let log = guard.as_ref().ok_or("no log")?;
    let entries: Vec<&crate::declog::Entry> = log.entries().collect();
    let n = entries.len();
    let file = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(&path);
    // The first or last may be cut off by the log's ends.
    let whole: Vec<&&crate::declog::Entry> = entries.iter().filter(|e| !e.partial).collect();
    if !(9..=11).contains(&n) || whole.len() + 2 < n || file.lines().count() != n + 1 {
        return Err(format!(
            "{n} messages ({} whole) in 5 s, not 10; {} lines in the file",
            whole.len(),
            file.lines().count()
        ));
    }
    if let Some(e) = whole.iter().find(|e| e.note != "checksum ok") {
        return Err(format!("a sentence with the note {:?}", e.note));
    }
    for pair in whole.windows(2) {
        near("time from one sentence to the next", pair[1].seconds - pair[0].seconds, 0.5, 0.003)?;
    }
    Ok(format!("{n} sentences in 5 s, every one with its checksum right, 500 ms apart"))
}

/// A rare spike (1 V up for an instant, once a second) on a steady 1 V: levels above it
/// are tried without a trigger, and the hunt ends on the first level it crosses.
fn trigger_hunt(rig: &mut Rig) -> Check {
    use crate::hunt::{Hunt, Setup, Step};
    rig.signal(&["wave 1 flat 1 0 offset=1.0 spike=1.0 every=1s", "wave 2 flat 1 0 offset=1.0"])?;
    let mut s = base(5e-3);
    s.ch[0].offset_div = 0.0;
    rig.scope.core.send(Command::KeepRecent(32));
    let run = |rig: &mut Rig, setup: Setup| -> Result<Step, String> {
        let began = Instant::now();
        let (mut hunt, first) = Hunt::start(&setup, s, began.elapsed());
        let Step::Apply(applied) = first else { return Err("no first step".into()) };
        rig.scope.push(applied);
        let mut seen = rig.scope.core.latest().map_or(0, |f| f.seq);
        loop {
            if began.elapsed().as_secs() > 60 {
                return Err("the hunt did not end".into());
            }
            for f in rig.scope.core.recent().read().newer_than(seen) {
                seen = seen.max(f.seq);
                if let step @ Step::Caught { .. } = hunt.frame(&f) {
                    return Ok(step);
                }
            }
            match hunt.tick(began.elapsed()) {
                Step::Wait => std::thread::sleep(Duration::from_millis(20)),
                Step::Apply(next) => rig.scope.push(next),
                done => return Ok(done),
            }
        }
    };
    // Above the spike: nothing triggers.
    let above = Setup { from: 2.4, to: 2.8, steps: 2, dwell: 2.5, passes: 1, ..Setup::default() };
    match run(rig, above)? {
        Step::Done(text) if text.contains("2 tries") => {}
        other => return Err(format!("above the spike: {other:?}")),
    }
    // Across it: the first level catches it.
    let across = Setup { from: 1.5, to: 1.8, steps: 2, dwell: 4.0, passes: 1, ..Setup::default() };
    match run(rig, across)? {
        Step::Caught { level, tries, .. } if (level - 1.5).abs() < 1e-9 && tries == 1 => {
            Ok("nothing above the 2 V spike in 2 tries; caught at 1.5 V on the first".into())
        }
        other => Err(format!("across the spike: {other:?}")),
    }
}

fn soft_protocol_uart(rig: &mut Rig) -> Check {
    let mut c = Condition { kind: SoftKind::Protocol, value: 0x5A, ..Condition::default() };
    c.decoding.uart.baud = 9600;
    let mut s = base(500e-6);
    // The start bit of the first word.
    (s.trigger.slope, s.hpos) = (Slope::Falling, 0.1);
    let looked = soft_value(rig, "uart 1 9600 8N1 31 32", "uart 1 9600 8N1 31 5a", s, &c)?;
    Ok(format!("byte 5A kept, {looked} without it refused"))
}

fn soft_protocol_i2c(rig: &mut Rig) -> Check {
    let mut c = Condition { kind: SoftKind::Protocol, field: Field::Address, value: 0x42, ..Condition::default() };
    c.decoding.protocol = Protocol::I2c;
    let mut s = base(50e-6);
    (s.trigger.slope, s.trigger.source, s.hpos) = (Slope::Falling, Chan::CH2, 0.1);
    let looked = soft_value(rig, "i2c 43 w 10", "i2c 42 w 10", s, &c)?;
    soft_nothing(rig, s, &Condition { read: Some(true), ..c })?;
    Ok(format!("address 42 kept, {looked} to another refused, and as a read"))
}

fn soft_protocol_can(rig: &mut Rig) -> Check {
    let mut c = Condition { kind: SoftKind::Protocol, field: Field::Identifier, value: 0x123, ..Condition::default() };
    c.decoding.protocol = Protocol::Can;
    c.decoding.can.rate = 125_000;
    let mut s = base(200e-6);
    (s.trigger.slope, s.hpos) = (Slope::Falling, 0.1);
    let looked = soft_value(rig, "can 1 124 11 22 rate=125k", "can 1 123 11 22 rate=125k", s, &c)?;
    Ok(format!("identifier 123 kept, {looked} with another refused"))
}

/// Whether auto range says why it does what it does (`OWNOSCOPE_AUTORANGE_LOG`).
fn logging() -> bool {
    std::env::var_os("OWNOSCOPE_AUTORANGE_LOG").is_some()
}

fn step(name: &str) {
    if logging() {
        eprintln!("-- {name}");
    }
}

/// Auto range and "Keep on the signal" at work on the scope, as in the window: one
/// follower from when it is switched on, and what it did, for a case that fails.
struct Follower {
    auto: AutoRange,
    s: Settings,
    began: Instant,
    notes: Vec<String>,
}

/// One stretch of following: how many changes, and when the last of them was made.
struct Stretch {
    changes: usize,
    last: f64,
}

impl Follower {
    fn new(s: Settings) -> Follower {
        Follower { auto: AutoRange::default(), s, began: Instant::now(), notes: Vec::new() }
    }

    fn run(&mut self, rig: &mut Rig, seconds: f64) -> Result<Stretch, String> {
        let wanted = Follow { ranges: [true, true, true, true], level: true };
        let from = Instant::now();
        let mut stretch = Stretch { changes: 0, last: 0.0 };
        rig.scope.push(self.s);
        let mut seen = rig.scope.seq();
        while from.elapsed().as_secs_f64() < seconds {
            let f = rig.scope.next(&self.s, seen, Duration::from_secs(5))?.ok_or("no capture")?;
            seen = f.seq;
            rig.last = Some(f.clone());
            let next = self.auto.frame(&f, &self.s, wanted, self.began.elapsed());
            for note in self.auto.take_notes() {
                if logging() {
                    eprintln!("{note}");
                }
                self.notes.push(note.to_string());
            }
            if let Some(next) = next {
                self.s = next;
                stretch = Stretch { changes: stretch.changes + 1, last: from.elapsed().as_secs_f64() };
                rig.scope.push(self.s);
            }
        }
        Ok(stretch)
    }

    /// A failure with the last decisions that led to it.
    fn why(&self, what: String) -> String {
        let from = self.notes.len().saturating_sub(12);
        format!("{what}\n{}", self.notes[from..].join("\n"))
    }

    /// Follow, then hold it to the 3 s it has to settle in and to changing nothing
    /// for a while afterwards.
    fn settles(&mut self, rig: &mut Rig, what: &str) -> Result<usize, String> {
        step(what);
        let first = self.run(rig, 6.0)?;
        if first.last > SETTLED_WITHIN {
            return Err(self.why(format!("{what}: still changing after {:.1} s", first.last)));
        }
        let after = self.run(rig, 4.0)?;
        if after.changes > 0 {
            return Err(self.why(format!("{what}: {} changes after it had settled", after.changes)));
        }
        Ok(first.changes)
    }
}

/// Seconds auto range has to be finished in.
const SETTLED_WITHIN: f64 = 3.0;
const SQUARES: [&str; 2] = ["square 1 1000", "square 2 5000"];

/// Both squares from 0 to 3.3 V on screen and tall enough, and the level on CH1's.
fn fits(s: &Settings) -> Result<(), String> {
    for c in 0..2 {
        let ch = s.ch[c];
        let (bottom, top) = (ch.offset_div, HIGH / ch.vdiv() + ch.offset_div);
        if !(bottom >= -4.1 && top <= 4.1 && top - bottom >= 2.0) {
            return Err(format!("CH{} takes {bottom:.1} to {top:.1} divisions", c + 1));
        }
    }
    near("trigger level", s.trigger.level, HIGH / 2.0, 0.4)
}

fn ranges(s: &Settings) -> String {
    format!("{} and {} V/div", s.ch[0].vdiv(), s.ch[1].vdiv())
}

/// Both channels at one range, and the level above the signal.
fn started_at(idx: usize) -> Settings {
    let mut s = base(200e-6);
    (s.ch[0].volts_per_div, s.ch[1].volts_per_div, s.trigger.level) = (VDIV[idx], VDIV[idx], 8.0);
    s
}

fn from_range(rig: &mut Rig, idx: usize, what: &str) -> Result<(Follower, usize), String> {
    rig.signal(&SQUARES)?;
    let mut f = Follower::new(started_at(idx));
    let changes = f.settles(rig, what)?;
    fits(&f.s).map_err(|e| f.why(e))?;
    Ok((f, changes))
}

fn ranging_coarse(rig: &mut Rig) -> Check {
    let (f, changes) = from_range(rig, 9, "coarse")?;
    Ok(format!("{changes} changes to {}", ranges(&f.s)))
}

fn ranging_overload(rig: &mut Rig) -> Check {
    let (a, _) = from_range(rig, 4, "clipping at 0.1 V/div")?;
    let (b, _) = from_range(rig, 0, "clipping at 5 mV/div")?;
    Ok(format!("{} and {}", ranges(&a.s), ranges(&b.s)))
}

fn ranging_steady(rig: &mut Rig) -> Check {
    let mut got = Vec::new();
    for idx in [2, 6, 9] {
        let (f, _) = from_range(rig, idx, "steady")?;
        got.push((f.s.range(0), f.s.range(1)));
    }
    if got.iter().any(|&g| g != got[0]) {
        return Err(format!("the same signal gave ranges {got:?}"));
    }
    Ok(format!("ranges {:?} from every start", got[0]))
}

/// AC coupled, so that a small wave on the generator's offset can be brought on screen.
fn ac(idx: usize) -> Settings {
    let mut s = started_at(idx);
    (s.ch[0].coupling, s.ch[1].coupling, s.trigger.level) = (Coupling::AC, Coupling::AC, 0.0);
    s
}

/// The coupling capacitors take a moment after being switched in.
fn ac_follower(rig: &mut Rig, s: Settings) -> Result<Follower, String> {
    rig.scope.push(s);
    let began = Instant::now();
    let mut seen = rig.scope.seq();
    while began.elapsed().as_secs_f64() < 1.5 {
        seen = rig.scope.next(&s, seen, Duration::from_secs(5))?.ok_or("no capture")?.seq;
    }
    Ok(Follower::new(s))
}

/// Each channel's wave of `vpp` takes a fair part of the screen and no more.
fn sized(f: &Follower, vpp: f64) -> Result<(), String> {
    for c in 0..2 {
        let divisions = vpp / f.s.ch[c].vdiv();
        if !(2.0..=7.2).contains(&divisions) {
            return Err(f.why(format!("CH{}: {vpp} V takes {divisions:.1} divisions", c + 1)));
        }
    }
    Ok(())
}

fn ranging_turned_down(rig: &mut Rig) -> Check {
    rig.signal(&["wave 1 square 1000 1.8", "wave 2 sine 500 1.8"])?;
    let mut f = ac_follower(rig, ac(7))?;
    f.settles(rig, "1.8 V")?;
    sized(&f, 1.8)?;
    let mut got = vec![ranges(&f.s)];
    for vpp in [0.35, 1.8] {
        rig.signal(&[&format!("ramp 1 {vpp}"), &format!("ramp 2 {vpp}")])?;
        f.settles(rig, &format!("stepped to {vpp} V"))?;
        sized(&f, vpp)?;
        got.push(ranges(&f.s));
    }
    // Turned down slowly: ever finer, never wider again.
    step("ramped down");
    rig.signal(&["ramp 1 0.2 time=8s", "ramp 2 0.2 time=8s"])?;
    let mut had = f.s;
    for _ in 0..12 {
        f.run(rig, 1.0)?;
        if (0..2).any(|c| f.s.ch[c].volts_per_div > had.ch[c].volts_per_div) {
            return Err(f.why("widened while the signal was ramped down".into()));
        }
        had = f.s;
    }
    sized(&f, 0.2)?;
    got.push(ranges(&f.s));
    Ok(got.join(", then "))
}

/// The inputs with nothing on them: the finest range (or near it, where what the
/// input picks up needs it), the position as it was, then nothing more.
fn goes_quiet(rig: &mut Rig, f: &mut Follower) -> Result<usize, String> {
    let back = f.s;
    rig.signal(&["off"])?;
    step("quiet");
    // What was on the inputs dies away first, and may be followed down on the way.
    let first = f.run(rig, 12.0)?;
    let after = f.run(rig, 8.0)?;
    let quiet = [0, 1].map(|c| f.s.range(c));
    let moved = (0..2).any(|c| f.s.ch[c].offset_div != back.ch[c].offset_div);
    // A channel that keeps picking up more than 30 mV is not quiet, and is followed to
    // where that fills its screen; the other goes to the finest range.
    if !quiet.contains(&0) || quiet.iter().any(|&i| i > 2) || first.changes > 6 || moved {
        let what = format!("quiet inputs at {quiet:?}, {} changes, position moved: {moved}", first.changes);
        return Err(f.why(what));
    }
    if first.last > SETTLED_WITHIN || after.changes > 0 {
        let what = format!("quiet: last change at {:.1} s, {} more later", first.last, after.changes);
        return Err(f.why(what));
    }
    Ok(first.changes)
}

fn ranging_quiet(rig: &mut Rig) -> Check {
    let (mut f, _) = from_range(rig, 7, "before")?;
    let changes = goes_quiet(rig, &mut f)?;
    Ok(format!("{changes} changes to {}", ranges(&f.s)))
}

fn ranging_return(rig: &mut Rig) -> Check {
    let (mut f, _) = from_range(rig, 7, "before")?;
    goes_quiet(rig, &mut f)?;
    rig.signal(&SQUARES)?;
    let changes = f.settles(rig, "signal back")?;
    fits(&f.s).map_err(|e| f.why(e))?;
    Ok(format!("{changes} changes back to {}", ranges(&f.s)))
}

/// A hum like mains pickup: under the no-signal value on CH1, well over it on CH2.
fn ranging_pickup(rig: &mut Rig) -> Check {
    rig.signal(&["wave 1 flat 1 0 offset=0.5 hum=0.015", "wave 2 flat 1 0 offset=0.5 hum=0.08"])?;
    let mut got = Vec::new();
    for idx in [0, 5, 9] {
        // A capture long enough to hold the hum's whole period: a shorter one shows the
        // part the trigger happens to fall on.
        let s = Settings { time_per_div: 2e-3, ..ac(idx) };
        let mut f = ac_follower(rig, s)?;
        f.settles(rig, "pickup")?;
        let (a, b) = (f.s.range(0), 0.08 / f.s.ch[1].vdiv());
        if a > 2 || !(2.0..=7.2).contains(&b) || f.s.ch[0].offset_div != 0.0 {
            let what = format!("from {idx}: CH1 at range {a}, CH2's hum takes {b:.1} divisions");
            return Err(f.why(what));
        }
        got.push(ranges(&f.s));
    }
    Ok(got.join("; "))
}

/// The position stays where it was put while the signal fits there; the level goes
/// to the middle of the signal, and stays when the signal goes.
fn ranging_position_and_level(rig: &mut Rig) -> Check {
    rig.signal(&SQUARES)?;
    let mut s = started_at(9);
    (s.ch[0].offset_div, s.ch[1].offset_div) = (-2.0, -3.0);
    let mut f = Follower::new(s);
    f.settles(rig, "position")?;
    fits(&f.s).map_err(|e| f.why(e))?;
    let kept = [f.s.ch[0].offset_div, f.s.ch[1].offset_div];
    if kept != [-2.0, -3.0] {
        return Err(f.why(format!("positions moved to {kept:?} though the signals fitted")));
    }
    let level = f.s.trigger.level;
    rig.signal(&["float 1", "float 2"])?;
    f.run(rig, 8.0)?;
    if f.s.trigger.level != level {
        return Err(f.why(format!("the level followed the noise to {}", f.s.trigger.level)));
    }
    Ok(format!("positions kept, level {level:.2} V and left there"))
}

/// The scope set and read through the TCP port.
fn scpi_over_tcp(rig: &mut Rig) -> Check {
    rig.signal(&["square 1 1000", "square 2 5000"])?;
    let server = Server::start(rig.scope.core.clone(), 0, false)?;
    let mut out = std::net::TcpStream::connect(server.address).map_err(|e| e.to_string())?;
    out.set_read_timeout(Some(Duration::from_secs(40))).map_err(|e| e.to_string())?;
    let mut lines = BufReader::new(out.try_clone().map_err(|e| e.to_string())?).lines();
    let mut ask = |line: &str| -> Result<String, String> {
        out.write_all(format!("{line}\n").as_bytes()).map_err(|e| e.to_string())?;
        if !line.ends_with('?') && !line.contains("? ") {
            return Ok(String::new());
        }
        lines.next().ok_or("the connection closed")?.map_err(|e| e.to_string())
    };
    ask(":TIM:SCAL 10ms;:CHAN1:SCAL 5;:CHAN2:SCAL 5")?;
    let found = ask(":AUToset?")?;
    ask(":CAPTure? 10")?;
    let mut text = Vec::new();
    for (c, hz) in [(1, 1000.0), (2, 5000.0)] {
        let read = ask(&format!(":MEASure:FREQuency? CH{c}"))?;
        near(&format!("CH{c} frequency"), number(&read)?, hz, hz * 0.002)?;
        let vpp = number(&ask(&format!(":MEASure:VPP? CH{c}"))?)?;
        near(&format!("CH{c} Vpp"), vpp, HIGH, 0.6)?;
        text.push(format!("CH{c} {read} Hz {vpp:.2} V"));
    }
    let points: usize =
        ask(":WAVeform:PREamble? CH1")?.split(',').next().and_then(|p| p.parse().ok()).ok_or("no preamble")?;
    let got = ask(":WAVeform:DATA? CH1")?.split(',').count();
    if got != points || points < 1000 {
        return Err(format!("{got} samples of {points}"));
    }
    ask(":SINGle")?;
    std::thread::sleep(Duration::from_secs(1));
    let state = ask(":TRIGger:STATus?")?;
    let error = ask(":SYSTem:ERRor?")?;
    if state != "STOP" || !error.starts_with("0,") {
        return Err(format!("after a single shot: {state}, {error}"));
    }
    Ok(format!("{found} {}; {points} samples", text.join(", ")))
}

/// Go/no-go over remote control: a mask made from a good signal, then a single shot
/// of the good one passes and of another frequency fails.
fn scpi_pass_fail(rig: &mut Rig) -> Check {
    rig.signal(&["square 1 1000"])?;
    let server = Server::start(rig.scope.core.clone(), 0, false)?;
    let mut out = std::net::TcpStream::connect(server.address).map_err(|e| e.to_string())?;
    out.set_read_timeout(Some(Duration::from_secs(20))).map_err(|e| e.to_string())?;
    let mut lines = BufReader::new(out.try_clone().map_err(|e| e.to_string())?).lines();
    let mut ask = |line: &str| -> Result<String, String> {
        out.write_all(format!("{line}\n").as_bytes()).map_err(|e| e.to_string())?;
        if !line.ends_with('?') && !line.contains("? ") {
            return Ok(String::new());
        }
        lines.next().ok_or("the connection closed")?.map_err(|e| e.to_string())
    };
    ask(":TIM:SCAL 200us;:CHAN1:SCAL 1;:TRIG:SOUR CH1;:TRIG:LEV 1.6;:TRIG:MODE AUTO;:RUN")?;
    ask(":CAPTure? 10")?;
    ask(":CAPTure:RELease")?;
    // A division above and below: the fast edge's overshoot is caught by a sample in
    // some captures and not in others (up to 0.3 V more, seen with the generator).
    ask(":MASK:CREate CH1,0.2,1")?;
    let made = ask(":WAVeform:PREamble? CH1")?;
    ask(":MASK:STATe ON")?;
    let shot = |ask: &mut dyn FnMut(&str) -> Result<String, String>| -> Result<String, String> {
        ask(":SINGle")?;
        ask(":CAPTure? 5")?;
        ask(":MASK:RESult?")
    };
    let mut seen = Vec::new();
    for _ in 0..3 {
        seen.push(shot(&mut ask)?);
    }
    rig.signal(&["square 1 1300"])?;
    for _ in 0..3 {
        seen.push(shot(&mut ask)?);
    }
    let counts = ask(":MASK:COUNt?")?;
    let error = ask(":SYSTem:ERRor?")?;
    ask(":MASK:STATe OFF;:MASK:CLEar;:TRIG:MODE AUTO;:RUN")?;
    let want = ["PASS", "PASS", "PASS", "FAIL", "FAIL", "FAIL"];
    if seen != want || counts != "3,3" || !error.starts_with("0,") {
        return Err(format!("{seen:?}, counted {counts}, {error}; mask made at {made}"));
    }
    Ok(format!("{} then {}; counted {counts}", seen[0], seen[3]))
}

/// An agent's tools, over the TCP port to the scope.
fn mcp_tools(rig: &mut Rig) -> Check {
    rig.signal(&["square 1 1000", "square 2 1000"])?;
    let server = Server::start(rig.scope.core.clone(), 0, false)?;
    let link = mcp::Link::there(&server.address.to_string())?;
    let calls = [
        ("scope_control", json!({ "action": "auto_set" })),
        ("scope_measure", json!({})),
        ("scope_waveform", json!({ "channel": 1, "max_points": 200 })),
    ];
    let input: String = calls
        .iter()
        .enumerate()
        .map(|(id, (name, arguments))| {
            let params = json!({ "name": name, "arguments": arguments });
            format!("{}\n", json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": params }))
        })
        .collect();
    let mut output = Vec::new();
    mcp::serve(link, input.as_bytes(), &mut output)?;
    let mut texts = Vec::new();
    for line in String::from_utf8_lossy(&output).lines() {
        let reply: Value = serde_json::from_str(line).map_err(|e| e.to_string())?;
        let text = reply["result"]["content"][0]["text"].as_str().ok_or("no text")?.to_string();
        if reply["result"]["isError"] != false {
            return Err(text);
        }
        texts.push(text);
    }
    let measured: Value = serde_json::from_str(&texts[1]).map_err(|e| e.to_string())?;
    for c in ["CH1", "CH2"] {
        let hz = measured[c]["Frequency"].as_f64().ok_or_else(|| format!("{c} has no frequency: {measured}"))?;
        near(&format!("{c} frequency"), hz, 1000.0, 2.0)?;
    }
    let wave: Value = serde_json::from_str(&texts[2]).map_err(|e| e.to_string())?;
    let values: Vec<f64> =
        wave["CH1"]["values"].as_array().ok_or("no values")?.iter().filter_map(Value::as_f64).collect();
    let (low, high) = values.iter().fold((f64::MAX, f64::MIN), |(a, b), &v| (a.min(v), b.max(v)));
    near("swing of the waveform", high - low, HIGH, 0.6)?;
    Ok(format!("auto set, readings of both channels and {} values", values.len()))
}

/// As many changes as the generator takes (it ran out of memory from 2400 on).
fn longest_pattern(rig: &mut Rig) -> Check {
    let answer = rig.signal(&["clear", "pulse 1 5us 5us count=2000", "run period=40ms"])?;
    if !answer.contains("running") {
        return Err(format!("the generator says {answer}"));
    }
    let frames = rig.capture(base(5e-6), 3)?;
    let got = reading(&analyses(&frames), 0, "frequency", |m| m.freq)?;
    near("frequency", got, 100e3, 1e3)?;
    Ok(format!("4000 changes play: {got:.0} Hz"))
}

/// The generator holding both inputs at 0 V.
fn self_test(rig: &mut Rig) -> Check {
    rig.signal(&["level 1 0", "level 2 0"])?;
    let from = base(1e-3);
    let report = rig.scope.self_test(from, &|_| {})?;
    let failed: Vec<String> = report.rows.iter().filter(|r| !r.passed()).map(|r| r.text()).collect();
    if report.passed() { Ok(report.verdict()) } else { Err(format!("{}: {}", report.verdict(), failed.join("; "))) }
}

pub(super) fn all() -> Vec<Case> {
    let mut cases = vec![case("dc levels", dc_levels), case("couplings", couplings)];
    for (hz, duty) in [(50.0, 50.0), (1e3, 20.0), (100e3, 50.0), (1e6, 50.0), (10e6, 50.0)] {
        cases.push(case(format!("square {hz} Hz"), move |rig| square(rig, [hz; 2], [duty, 100.0 - duty])));
    }
    cases.push(case("square independent", |rig| square(rig, [1e3, 3e3], [50.0, 25.0])));
    for (hz, delay) in [(1e3, 100e-6), (100e3, 2e-6), (1e6, 250e-9)] {
        cases.push(case(format!("delay at {hz} Hz"), move |rig| pair(rig, hz, delay)));
    }
    cases.push(case("sine", sine));
    cases.push(case("ranges square", ranges_of_a_square));
    cases.push(case("ranges small sine", ranges_of_a_small_sine));
    cases.push(case("spectrum", spectrum_of_a_square));
    cases.extend(serial_cases());
    cases.extend(message_cases());
    cases.extend(bus_cases());
    cases.extend(line_cases());
    cases.extend(decoder_cases());
    for width in [200e-9, 2e-6] {
        cases.push(case(format!("pulse {:.0} ns", width * 1e9), move |rig| pulses(rig, width)));
    }
    cases.push(case("far trigger levels", far_levels));
    cases.push(case("holdoff", holdoff));
    for (where_, input) in [
        ("", CH1),
        (" on CH2", Input { c: 1, invert: false }),
        (" inverted", Input { c: 0, invert: true }),
        (" CH2 inverted", Input { c: 1, invert: true }),
    ] {
        for (kind, negative) in [("positive", false), ("negative", true)] {
            cases.push(case(format!("trigger {kind} pulse{where_}"), move |rig| pulse_trigger(rig, input, negative)));
        }
        for (kind, slope) in [("rising", Slope::Rising), ("falling", Slope::Falling)] {
            cases.push(case(format!("trigger {kind} slope{where_}"), move |rig| slope_trigger(rig, input, slope)));
        }
    }
    cases.push(case("in phase", in_phase));
    cases.push(case("crest of a square", crest_of_a_square));
    cases.push(case("power factor", power_factor));
    cases.push(case("linear spectrum", linear_spectrum));
    cases.push(case("averaging", averaging));
    cases.push(case("uart wrong settings", serial_wrong_settings));
    cases.push(case("no period of serial data", no_period_of_data));
    cases.push(case("saved capture", saved_capture));
    for hz in [2.0, 50.0, 1e3, 100e3, 1e6, 10e6] {
        cases.push(case(format!("auto set {hz} Hz"), move |rig| auto_set(rig, 0, hz)));
    }
    cases.push(case("auto set on CH2", |rig| auto_set(rig, 1, 1e3)));
    cases.push(case("single while running", single));
    cases.push(case("force trigger", force));
    cases.push(case("roll", roll));
    cases.push(case("roll changes", roll_changes));
    cases.push(case("roll triggers", roll_triggers));
    cases.push(case("one channel", one_channel));
    cases.push(case("readings between cursors", gated_readings));
    cases.push(case("capture history", capture_history));
    cases.push(case("search", search_events));
    cases.push(case("slow log", slow_log));
    cases.push(case("mask test", mask_test));
    cases.push(case("spectrum quality", spectrum_quality));
    cases.push(case("channel power", channel_power));
    cases.push(case("counter", frequency_counter));
    cases.push(case("probe correction", probe_correction));
    cases.push(case("compare with reference", compare_reference));
    cases.push(case("capture for scripts", capture_for_scripts));
    cases.push(case("gapless recording", gapless_recording));
    cases.push(case("scrollback", scrollback));
    cases.push(case("timeline search", timeline_search));
    cases.push(case("frame search", frame_search));
    cases.push(case("charge count", charge_count));
    cases.push(case("peak detect", peak_detect));
    cases.push(case("high resolution", high_resolution));
    cases.push(case("bode sweep delay", bode_sweep_delay));
    cases.push(case("bode sweep sine", bode_sweep_sine));
    cases.push(case("bode sweep silent", bode_sweep_silent));
    cases.push(case("bode sweep unrelated", bode_sweep_unrelated));
    cases.push(case("bode from captures", bode_from_captures));
    cases.push(case("bode by hand", bode_by_hand));
    cases.push(case("math formulas", math_formulas));
    cases.push(case("longest pattern", longest_pattern));
    cases.push(case("filters", filters));
    cases.push(case("xy phase", xy_view_phase));
    cases.push(case("probe corners", probe_corners));
    cases.push(case("peak detect timing", peak_timing));
    cases.push(case("software runt trigger", soft_runt));
    cases.push(case("software window trigger", soft_window));
    cases.push(case("software timeout trigger", soft_timeout));
    cases.push(case("software timeout rolling", soft_timeout_rolling));
    cases.push(case("software pattern trigger", soft_pattern));
    cases.push(case("software zone trigger", soft_zone));
    cases.push(case("software uart trigger", soft_protocol_uart));
    cases.push(case("decoded log", decoded_log));
    cases.push(case("trigger hunt", trigger_hunt));
    cases.push(case("software i2c trigger", soft_protocol_i2c));
    cases.push(case("software can trigger", soft_protocol_can));
    for (name, run) in [
        ("coarse", ranging_coarse as fn(&mut Rig) -> Check),
        ("overload", ranging_overload),
        ("steady", ranging_steady),
        ("turned down", ranging_turned_down),
        ("quiet", ranging_quiet),
        ("return", ranging_return),
        ("pickup", ranging_pickup),
        ("position and level", ranging_position_and_level),
    ] {
        cases.push(case(format!("auto ranging: {name}"), run));
    }
    cases.push(case("generator card", generator_card));
    cases.push(case("bursts", bursts));
    cases.push(case("modulations", modulations));
    cases.push(case("sequences", sequences));
    cases.push(case("scpi over tcp", scpi_over_tcp));
    cases.push(case("scpi pass fail", scpi_pass_fail));
    cases.push(case("mcp tools", mcp_tools));
    cases.push(case("self-test", self_test));
    cases.push(case("alternate trigger", alternate_trigger));
    cases.push(case("external trigger unwired", external_trigger));
    cases.push(case("multi port", multi_port));
    cases.push(case("long holdoff", long_holdoff));
    cases.push(case("spectrogram", spectrogram_rows));
    cases.push(case("zoom spectrum", zoom_spectrum));
    cases.push(case("eye diagram", eye_diagram));
    cases.push(case("jitter", edge_jitter));
    cases.push(case("jitter parts", jitter_parts));
    cases.push(case("power readings", power_readings));
    cases
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::frame;

    #[test]
    fn serial_commands_say_the_whole_format() {
        let cfg = UartSettings {
            data_bits: 9,
            parity: Parity::Even,
            stop_bits: 2,
            msb_first: true,
            inverted: true,
            ..Default::default()
        };
        let mut s = Serial::new(9600, cfg, vec![0x1ff, 5]);
        s.fault = Some((1, FrameError::Parity));
        assert_eq!(s.command(1, 2e-6), "uart 2 9600 9E2 1ff 5 at=2000ns order=msb idle=low fault=parity word=1");
    }

    #[test]
    fn a_decoded_message_must_equal_what_was_sent() {
        // 8N1 at 9600 on a 1 µs grid: idle, "A", idle.
        let bits = [true, true, false, true, false, false, false, false, false, true, false, true, true, true];
        let per = 1e6 / 9600.0;
        let d: Vec<f32> = (0..(bits.len() as f64 * per) as usize)
            .map(|i| if bits[(i as f64 / per) as usize] { 3.3 } else { 0.0 })
            .collect();
        let mut settings = base(200e-6);
        settings.hpos = 0.0;
        let mut f = frame(settings, [Some(d), None]);
        (f.t0, f.dt) = (0.0, 1e-6);
        let cfg = UartSettings { baud: 9600, ..Default::default() };
        let read = decode_channel(&f, 0, &cfg).unwrap();
        let sent = Serial::new(9600, UartSettings::default(), vec![b'A' as u16]);
        sent.matches(&read.characters).unwrap();
        let other = Serial::new(9600, UartSettings::default(), vec![b'B' as u16]);
        assert_eq!(other.matches(&read.characters).unwrap_err(), "read [41], sent [42]");
        assert!(decode_channel(&f, 1, &cfg).is_err());
    }

    #[test]
    fn every_test_has_its_own_name_and_a_screen_long_enough() {
        let names: Vec<String> = all().into_iter().map(|c| c.name).collect();
        let mut unique = names.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), names.len());
        assert_eq!(timebase_holding(21e-3), Ok(5e-3));
        assert!(timebase_holding(3000.0).is_err());
    }
}
