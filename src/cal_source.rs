//! `--calibrate-source`: measure what a signal source really puts out with the scope
//! that is open (its output to CH1), and keep it for the sweeps (`source_cal`). The
//! procedure is the core's (`source_cal::Calibrator`), the window's button drives the
//! same one.

use std::time::{Duration, Instant};

use crate::headless::Session;
use crate::settings::{Settings, SourcePref};
use crate::source_cal::{self, Calibrator, Step};
use crate::stimulus::{self, Kind, SOUND_RATE};

pub fn kind_named(name: &str) -> Option<Kind> {
    match name.to_ascii_lowercase().as_str() {
        "test" | "esp32" | "testgenerator" => Some(Kind::TestGenerator),
        "siglent" | "sdg" => Some(Kind::Siglent),
        "jds6600" | "jds" => Some(Kind::Jds6600),
        "sound" => Some(Kind::Sound),
        _ => None,
    }
}

pub fn run(kind: Kind, port: &str, both: bool) -> Result<(), String> {
    let mut source = stimulus::open(kind, port, both, SOUND_RATE)?;
    let session = Session::start(Settings { source: SourcePref::Scope, ..Settings::default() });
    let began = Instant::now();
    let current = session.on_scope(&Settings { source: SourcePref::Scope, ..Settings::default() });
    let key = source_cal::key(&format!("{kind:?}"), port);
    let (mut machine, mut step) = Calibrator::start(current, kind, &key, began.elapsed());
    let (mut seen, mut shown) = (session.seq(), 0);
    let result = loop {
        let now = began.elapsed();
        step = match step {
            Step::Generate(signal) => {
                let got = source.set(&signal)?;
                machine.generated(got, began.elapsed())
            }
            Step::Off => {
                source.off()?;
                machine.generated(0.0, began.elapsed())
            }
            Step::Apply(s) => {
                session.push(s);
                Step::Wait
            }
            Step::Done(result) => break result,
            Step::Wait => {
                if machine.stalled(now) {
                    break Err(session
                        .trouble()
                        .err()
                        .unwrap_or_else(|| "no captures arrived: does the signal reach CH1?".into()));
                }
                match session.latest() {
                    Some(f) if f.seq > seen => {
                        seen = f.seq;
                        machine.frame(&f, now)
                    }
                    _ => {
                        std::thread::sleep(Duration::from_millis(2));
                        Step::Wait
                    }
                }
            }
        };
        for line in &machine.log[shown..] {
            println!("{line}");
        }
        shown = machine.log.len();
    };
    for line in &machine.log[shown..] {
        println!("{line}");
    }
    source.off()?;
    let cal = result?;
    cal.save()?;
    println!("{}: {}", kind.label(), cal.text());
    Ok(())
}
