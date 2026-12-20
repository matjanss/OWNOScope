//! What a long record costs, step by step (run 63; the figures are in docs/history/testplan-results.md).
//! Not a check: it only prints. In a release build:
//!
//! `cargo test --release -p ownoscope-core timing -- --ignored --nocapture`
//!
//! The window's steps are timed by the test of the same name in the app.

use std::hint::black_box;
use std::time::Instant;

use super::engine::{counts, values};
use super::*;
use crate::analysis;
use crate::measure::DelaySettings;
use crate::settings::{Acquire, MathOp};
use crate::testutil::frame;
use ownoscope_instruments::scope::Samples;

/// The best of a few runs, in milliseconds: what the step costs, without what else the
/// computer was doing.
fn time<T>(name: &str, mut step: impl FnMut() -> T) {
    let mut best = f64::INFINITY;
    let mut spent = 0.0;
    for _ in 0..5 {
        let start = Instant::now();
        black_box(step());
        let ms = start.elapsed().as_secs_f64() * 1e3;
        best = best.min(ms);
        spent += ms;
        if spent > 1000.0 {
            break;
        }
    }
    println!("  {name:<44}{best:>10.2} ms");
}

/// Two channels of a sine with a count of noise, `period` samples long, CH2 a quarter
/// of it behind.
fn long_record(len: usize, period: usize, s: &Settings) -> Vec<Option<Samples>> {
    let mut seed = 1u32;
    (0..2)
        .map(|c| {
            let raw = (0..len)
                .map(|i| {
                    seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    let turns = (i + c * period / 4) as f64 / period as f64;
                    (50.0 * (turns * std::f64::consts::TAU).sin()) as i16 + (seed >> 30) as i16 - 1
                })
                .collect();
            Some(Samples { raw, volts_per_step: s.ch[c].vdiv() / 25.0, volts_at_zero: 0.0 })
        })
        .collect()
}

fn run(len: usize, period: usize) {
    println!("\n{len} samples a channel, two channels, a period of {period} samples ({} periods)", len / period);
    let mut s = Settings::default();
    s.trigger.level = 0.0;
    let rate = s.sample_rate();
    let dt = 1.0 / rate;
    let raw = long_record(len, period, &s);
    time("codes to volts (values)", || values(&s, &raw));
    time("codes to counts (for the timeline)", || counts(&s, &raw));
    let ch = values(&s, &raw);
    // What a pool of buffers would leave of it.
    let mut kept = [vec![0.0f32; len], vec![0.0f32; len]];
    time("codes to volts, into buffers used again", || {
        for (to, from) in kept.iter_mut().zip(raw.iter().flatten()) {
            for (v, &x) in to.iter_mut().zip(&from.raw) {
                *v = (x as f64 * from.volts_per_step + from.volts_at_zero) as f32;
            }
        }
        kept[0][len / 2]
    });
    time("a copy of the volts", || ch.clone());

    let shared = Shared::new(s, None);
    let mut engine = Engine::new(shared, clock::system());
    // `make_frame` takes the samples with it, so each run needs a copy: its time is
    // the line above.
    let mut make = |name: &str, s: Settings| {
        time(name, || engine.make_frame(&s, rate, ch.clone(), (len / 2) as f64, SourceKind::Demo, None))
    };
    make("make_frame, no filter (with the copy)", s);
    let mut filtered = s;
    for c in &mut filtered.ch {
        c.low_pass = rate / 50.0;
    }
    make("make_frame, low-pass (with the copy)", filtered);
    filtered.ch.iter_mut().for_each(|c| c.filter = Filter::BandPass);
    filtered.ch.iter_mut().for_each(|c| c.upper = rate / 10.0);
    make("make_frame, band-pass (with the copy)", filtered);
    let mut averaged = s;
    averaged.average = 16;
    make("make_frame, average of 16 (with the copy)", averaged);
    let mut fine = s;
    fine.acquire = Acquire::HighRes;
    make("make_frame, high resolution (with the copy)", fine);

    let mut f = frame(s, ch);
    f.dt = dt;
    f.t0 = -(len as f64) / 2.0 * dt;
    let (left, right) = (f.t0, f.t0 + len as f64 * dt);
    let one = f.ch[0].as_ref().unwrap();
    time("software trigger (runt condition), one channel", || softtrig::find(&f, &Default::default(), left, right));
    time("levels (levels::find), one channel", || crate::levels::find(one, 0.1));
    time("edges at one level, one channel", || measure::edges(one, 0.0, dt, 0.0, 0.2, Slope::Rising));
    time("measurements, one channel", || measure::measure(one, f.t0, dt, 0.1));
    let delay = DelaySettings::default();
    let [ma, mb] = [0, 1].map(|c| measure::measure(f.ch[c].as_ref().unwrap(), f.t0, dt, 0.1).unwrap());
    let other = f.ch[1].as_ref().unwrap();
    time("  of the analysis: phase", || measure::phase(one, other, f.t0, dt, &ma, &mb));
    time("  of the analysis: delay", || {
        measure::delay(&f, &delay, left, right, [0.1; 2], &[Some(ma), Some(mb), None, None])
    });
    time("analysis (both channels, phase, delay)", || analysis::analyze(&f, left, right, &delay, MathOp::Off));
    time("clipping check, one channel", || analysis::overloaded(&f, 0, left, right));
    time("onto the timeline (both channels)", || {
        let mut timeline = Timeline::default();
        timeline.add_capture(&f, &Default::default(), Some(Flags { matched: false, failed: false }));
        timeline
    });
}

#[test]
#[ignore]
fn timing_of_long_records() {
    for len in [5_000, 1_000_000, 10_000_000] {
        // Ten periods, and one every hundred samples.
        for period in [len / 10, 100] {
            run(len, period);
        }
    }
}
