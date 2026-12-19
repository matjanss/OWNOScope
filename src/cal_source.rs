//! `--calibrate-source`: measure what a signal source really puts out with the scope
//! that is open (its output to CH1), and keep it for the sweeps (`source_cal`).

use std::time::{Duration, Instant};

use crate::counter;
use crate::headless::Session;
use crate::settings::{Pair, Settings, SourcePref};
use crate::source_cal::{self, SourceCal};
use crate::stimulus::{self, Kind, SOUND_RATE, Stimulus};
use crate::sweep;

/// How many frequencies are measured, spread over the range.
const POINTS: usize = 8;
/// Captures read at each.
const CAPTURES: usize = 6;

pub fn kind_named(name: &str) -> Option<Kind> {
    match name.to_ascii_lowercase().as_str() {
        "test" | "esp32" | "testgenerator" => Some(Kind::TestGenerator),
        "siglent" | "sdg" => Some(Kind::Siglent),
        "jds6600" | "jds" => Some(Kind::Jds6600),
        "sound" => Some(Kind::Sound),
        _ => None,
    }
}

/// The frequencies to measure at: evenly spread on a log scale.
fn frequencies(kind: Kind) -> Vec<f64> {
    let (lowest, highest) = kind.range(&kind.sweep_signal(1e3, true, kind.default_level()), SOUND_RATE);
    let (from, to) = (lowest.max(20.0), highest.min(1e6));
    (0..POINTS).map(|i| from * (to / from).powf(i as f64 / (POINTS - 1) as f64).round()).map(|f| f.round()).collect()
}

/// The settings to look at CH1 with.
fn settings(session: &Session, kind: Kind, hz: f64) -> Settings {
    let mut s = sweep::prepared(
        session.on_scope(&Settings { source: SourcePref::Scope, ..Settings::default() }),
        Pair::default(),
    );
    let (_, level) = kind.level();
    let vpp = if kind == Kind::Sound { 2.0 } else { kind.default_level().min(*level.end()) };
    s.ch[0].volts_per_div = s.limits.volts_at_least(vpp / 6.0);
    s.time_per_div = sweep::timebase(hz, &s.limits);
    s
}

/// The frequency and size of what arrives, over some captures.
fn read(session: &Session, s: Settings, settle: f64) -> Result<(f64, f64), String> {
    session.push(s);
    std::thread::sleep(Duration::from_secs_f64(settle + 0.3 + 20.0 * s.tdiv()));
    let (mut seen, mut hz, mut vpp, mut got, mut good) = (session.seq(), 0.0, 0.0, 0, 0);
    let mut last = "no reading";
    while got < CAPTURES {
        let timeout = Duration::from_secs_f64(5.0 + 20.0 * s.tdiv());
        let f = session.next(&s, seen, timeout)?.ok_or("no capture arrived: does the signal reach CH1?")?;
        seen = f.seq;
        let (_, d) = f.on_screen(0).ok_or("no CH1")?;
        got += 1;
        let r = match counter::count(d, f.dt, crate::analysis::min_swing(&f.settings, 0)) {
            Ok(r) => r,
            Err(e) => {
                last = e;
                continue;
            }
        };
        let (lo, hi) = d.iter().fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
        hz += r.hz;
        vpp += (hi - lo) as f64;
        good += 1;
    }
    // A capture now and then has an edge too few or out of place, as with a coarse sine.
    if good * 2 < CAPTURES {
        return Err(last.into());
    }
    Ok((hz / good as f64, vpp / good as f64))
}

/// Seconds from the command until the scope sees the signal.
fn latency(session: &Session, source: &mut dyn Stimulus, kind: Kind) -> Result<f64, String> {
    let s = settings(session, kind, 1e3);
    source.off()?;
    session.push(s);
    std::thread::sleep(Duration::from_secs(2));
    let seen = session.seq();
    let level = stimulus::level_at(kind.default_level(), &[], 1e3);
    let began = Instant::now();
    source.set(&kind.sweep_signal(1e3, true, level))?;
    let sent = began.elapsed();
    let floor = |f: &crate::acquisition::Frame| {
        let (_, d) = f.on_screen(0)?;
        let (lo, hi) = d.iter().fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
        Some((hi - lo) as f64)
    };
    let quiet = session.latest().and_then(|f| floor(&f)).unwrap_or(0.0);
    while began.elapsed() < Duration::from_secs(5) {
        if let Some(f) = session.latest()
            && f.seq > seen
            && floor(&f).is_some_and(|w| w > 10.0 * quiet.max(0.01))
        {
            // The capture before this one was made some time before it arrived: half of
            // that is the best guess of where the signal began.
            return Ok((began.elapsed().as_secs_f64() - 0.5 / 34.0).max(sent.as_secs_f64()));
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    Err("the signal never reached the scope".into())
}

pub fn run(kind: Kind, port: &str, both: bool) -> Result<(), String> {
    let mut source = stimulus::open(kind, port, both, SOUND_RATE)?;
    let session = Session::start(Settings { source: SourcePref::Scope, ..Settings::default() });
    let level = kind.default_level();
    let mut pairs = Vec::new();
    let mut size = None;
    for hz in frequencies(kind) {
        let signal = kind.sweep_signal(hz, true, level);
        source.set(&signal)?;
        let s = settings(&session, kind, hz);
        let (measured, vpp) = match read(&session, s, kind.settle()) {
            Ok(r) => r,
            Err(e) => {
                println!("asked {hz:>10.1} Hz   not measured: {e}");
                continue;
            }
        };
        println!(
            "asked {hz:>10.1} Hz   measured {measured:>12.3} Hz  ({:+.3} %)   {vpp:.3} Vpp",
            100.0 * (measured / hz - 1.0)
        );
        // The size is read at the middle frequency nearest 1 kHz, where nothing rolls off.
        if kind != Kind::Sound && size.is_none_or(|(at, _): (f64, f64)| (hz / 1e3).ln().abs() < (at / 1e3).ln().abs()) {
            size = Some((hz, vpp / level));
        }
        pairs.push((hz, measured));
    }
    let key = source_cal::key(&format!("{kind:?}"), port);
    let mut cal = SourceCal::new(&key, source_cal::now(), &pairs)?;
    cal.amplitude = size.map(|(_, a)| a);
    if kind == Kind::Sound {
        cal.latency = Some(latency(&session, source.as_mut(), kind)?);
    }
    source.off()?;
    cal.save()?;
    println!("{}: {}", kind.label(), cal.text());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_source_is_measured_across_its_own_range() {
        for kind in Kind::ALL {
            let f = frequencies(kind);
            assert_eq!(f.len(), POINTS);
            assert!(f.windows(2).all(|w| w[0] < w[1]), "{kind:?}: {f:?}");
            let (lowest, highest) = kind.range(&kind.sweep_signal(1e3, true, kind.default_level()), SOUND_RATE);
            assert!(f[0] >= lowest && f[POINTS - 1] <= highest, "{kind:?}: {f:?}");
        }
        assert_eq!(kind_named("ESP32"), Some(Kind::TestGenerator));
        assert_eq!(kind_named("tv"), None);
    }
}
