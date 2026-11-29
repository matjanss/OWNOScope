//! Checks that run without the window, through the same capture thread the app uses.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use crate::acquisition::{self, Frame, Shared, SourceKind, Status};
use crate::analysis;
use crate::autoset::{AutoSet, Step};
use crate::measure::{DelaySettings, Metric};
use crate::settings::{MathOp, Settings, SourcePref, fmt_knob, fmt_si};

/// Run auto set on the scope (or the demo signal) and print what it settles on.
pub fn autoset(demo: bool) -> Result<(), String> {
    let source = if demo { SourcePref::Demo } else { SourcePref::Scope };
    let start = Instant::now();
    let mut auto = AutoSet::start(Settings { source, ..Settings::default() }, Duration::ZERO);
    let shared = Shared::new(auto.wanted, None);
    let thread = acquisition::spawn(shared.clone(), egui::Context::default());
    let mut seen = 0;
    let mut next = || -> Result<Arc<Frame>, String> {
        let waiting = Instant::now();
        loop {
            if let Status::Error(e) = &*shared.status.lock().unwrap() {
                return Err(e.clone());
            }
            if let Some(f) = shared.latest.lock().unwrap().clone()
                && f.seq != seen
                && (f.source == SourceKind::Demo) == demo
            {
                seen = f.seq;
                return Ok(f);
            }
            if waiting.elapsed() > Duration::from_secs(15) {
                return Err("no captures arrived".into());
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    let push = |s: Settings| {
        *shared.settings.lock().unwrap() = s;
        shared.generation.fetch_add(1, Ordering::Release);
    };
    let result = (|| {
        let (settings, text) = loop {
            let f = next()?;
            if start.elapsed() > auto.deadline() {
                return Err("auto set gave up".into());
            }
            match auto.frame(&f, start.elapsed()) {
                Step::Wait => {}
                Step::Apply(s) => {
                    println!("  looking at {}/div", fmt_knob(s.tdiv(), "s"));
                    push(s);
                }
                Step::Done(s, text) => break (s, text),
            }
        };
        println!("{text} ({:.1} s)", start.elapsed().as_secs_f64());
        push(settings);
        // Let a capture with the final settings come in, then show its readings.
        std::thread::sleep(Duration::from_secs_f64(0.5 + 20.0 * settings.tdiv()));
        let f = loop {
            let f = next()?;
            if f.settings == settings {
                break f;
            }
        };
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
    })();
    shared.quit.store(true, Ordering::Relaxed);
    let _ = thread.join();
    result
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
        for tdiv_idx in 0..=15 {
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
