//! Fake scopes for the command sets' tests: one holds what a real one answered (its
//! report in `tests/data/scopes/`), keeps what it is told and answers with that; what
//! differs by make (the trigger's state, the waveform) each set's test gives.

use crate::lock::Locked;
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::*;
use crate::clock::Stepping;

pub(super) struct Fake {
    /// What each question without its `?` is answered with.
    pub values: HashMap<String, String>,
    pub answers: VecDeque<Vec<u8>>,
    idn: String,
    pub sent: Arc<Mutex<Vec<String>>>,
    /// The make's own answers; true when the message was dealt with.
    special: fn(&mut Fake, &str) -> bool,
}

impl Fake {
    pub fn new(report: &str, strip: fn(&str) -> &str, special: fn(&mut Fake, &str) -> bool) -> Fake {
        let mut values = HashMap::new();
        let mut idn = String::new();
        for line in report.lines() {
            if let Some((q, a)) = line.split_once("? -> ") {
                if q == "*IDN" {
                    idn = a.to_string();
                }
                values.insert(q.to_string(), strip(a).to_string());
            }
        }
        Fake { values, idn, answers: VecDeque::new(), sent: Arc::default(), special }
    }

    pub fn value(&self, key: &str) -> f64 {
        let text = self.values.get(key).unwrap_or_else(|| panic!("nothing under {key}"));
        scpi::number(text).unwrap_or_else(|| panic!("{key} is no number"))
    }

    pub fn say(&mut self, answer: &str) {
        self.answers.push_back(answer.as_bytes().to_vec());
    }
}

impl MessageLink for Fake {
    fn send(&mut self, message: &[u8], _: Duration) -> std::result::Result<(), Fault> {
        let text = String::from_utf8_lossy(message).to_string();
        self.sent.locked().push(text.clone());
        if text == "*IDN?" {
            let idn = self.idn.clone();
            self.say(&idn);
        } else if (self.special)(self, &text) {
        } else if let Some(q) = text.strip_suffix('?') {
            let a = self.values.get(q).unwrap_or_else(|| panic!("asked {q}")).clone();
            self.say(&a);
        } else if let Some((key, value)) = text.split_once(' ') {
            self.values.insert(key.to_string(), value.to_string());
        }
        Ok(())
    }

    fn receive(&mut self, _: Duration) -> std::result::Result<Vec<u8>, Fault> {
        self.answers.pop_front().ok_or(Fault::Timeout)
    }

    fn describe(&self) -> String {
        "fake".into()
    }
}

/// The 1 V square of 1 kHz at the BNC, rising at the trigger, at `t` seconds from it.
pub(super) fn square(t: f64) -> f64 {
    if (t * 1000.0).rem_euclid(1.0) < 0.5 { 0.5 } else { -0.5 }
}

pub(super) fn want() -> Setup {
    let ch = Channel { on: true, coupling: Coupling::DC, volts_per_div: 0.5, offset: 0.25 };
    let condition = Condition { kind: Kind::Edge, slope: Slope::Rising, level: 0.1, holdoff: 100e-9 };
    Setup {
        channels: vec![ch, Channel { on: false, offset: 0.0, ..ch }],
        time_per_div: 500e-6,
        sample_rate: 1e6,
        trigger_at: 0.2,
        peak_detect: false,
        trigger: Trigger { sweep: Sweep::Auto, on: TriggerOn::Channel { channel: 0, condition } },
    }
}

/// Open the fake and set it up.
pub(super) fn opened(fake: Fake, want: &Setup) -> (ScpiScope, Setup) {
    let mut scope = ScpiScope::open(Box::new(fake), Stepping::new(0.0), Box::new(|_| {})).unwrap();
    let took = scope.apply(want).unwrap();
    scope.start(Acquisition::Triggered).unwrap();
    (scope, took)
}

/// The next capture, or the error that came instead.
pub(super) fn next(scope: &mut ScpiScope) -> Result<Capture> {
    for _ in 0..100 {
        if let Event::Capture(c) = scope.poll(Duration::from_secs(1))? {
            return Ok(c);
        }
    }
    panic!("no capture");
}

/// Check that a capture is the square with its rising edge at the trigger, in volts at
/// the BNC.
pub(super) fn check_square(c: &Capture) {
    let s = c.channels[0].as_ref().unwrap();
    let at = c.trigger_at.round() as usize;
    assert!((s.volts(at - 2) + 0.5).abs() < 0.03, "{}", s.volts(at - 2));
    assert!((s.volts(at + 2) - 0.5).abs() < 0.03, "{}", s.volts(at + 2));
}

/// Open the fake, set it up, take one capture and check it is the square, whatever the
/// make; give back what the fake was told.
pub(super) fn sets_and_captures(fake: Fake) -> Vec<String> {
    let sent = fake.sent.clone();
    let (mut scope, took) = opened(fake, &want());
    assert_eq!(took, want());
    let c = next(&mut scope).unwrap();
    assert!(c.channels[1].is_none());
    let s = c.channels[0].as_ref().unwrap();
    // The screen's ten divisions of 500 µs are within what came.
    let seconds = |i: f64| (i - c.trigger_at) / c.sample_rate;
    assert!(seconds(0.0) <= -0.999e-3 && seconds(s.len() as f64) >= 3.999e-3, "{} {}", c.trigger_at, s.len());
    check_square(&c);
    // A trigger that is not there is refused.
    let mut peak = want();
    peak.peak_detect = true;
    assert!(matches!(scope.apply(&peak), Err(Error::Unsupported(_))));
    scope.stop().unwrap();
    sent.locked().clone()
}

#[test]
fn each_make_claims_its_own() {
    let id = |maker: &str, model: &str| Identity { maker: maker.into(), model: model.into(), ..Identity::default() };
    let of = |maker, model| Family::of(&id(maker, model));
    assert_eq!(of("Siglent Technologies", "SDS1104X-E"), Some(Family::SiglentOld));
    assert_eq!(of("RIGOL TECHNOLOGIES", "DS1104Z"), Some(Family::Rigol));
    assert_eq!(of("RIGOL TECHNOLOGIES", "DS1054Z"), Some(Family::Rigol));
    assert_eq!(of("HAMEG", "HMO3054"), Some(Family::Hameg));
    let new = ["SDS2504X Plus", "SDS2104X+", "SDS814X HD", "SDS1204X HD", "SDS2354X HD", "SDS5104X", "SDS6104 H12 Pro"];
    for model in new {
        assert_eq!(of("Siglent Technologies", model), Some(Family::SiglentNew), "{model}");
    }
    let old =
        ["SDS1204X-E", "SDS1202X-E", "SDS1202X", "SDS1102X+", "SDS1104X-U", "SDS1104X-C", "SDS2104X", "SDS2352X-E"];
    for model in old {
        assert_eq!(of("Siglent Technologies", model), Some(Family::SiglentOld), "{model}");
    }
    // Another screen and other waveforms, or known from one source only.
    for model in ["SDS1104CML+", "SDS1072CNL", "SDS1052DL+", "SDS2304", "SDS1102CFL", "SDS3054", "SDG1032X"] {
        assert_eq!(of("Siglent Technologies", model), None, "{model}");
    }
    assert_eq!(of("RIGOL TECHNOLOGIES", "DS2072A"), None);
}

#[test]
fn an_x_plus_without_the_new_commands_is_refused() {
    let refuses = |model: &str, firmware: &str| {
        let id = Identity {
            maker: "Siglent Technologies".into(),
            model: model.into(),
            firmware: firmware.into(),
            ..Identity::default()
        };
        Family::of(&id).unwrap().refuses(&id).is_some()
    };
    assert!(refuses("SDS2104X Plus", "5.4.1.3.5R2"));
    assert!(!refuses("SDS2104X Plus", "5.4.1.3.5R3"));
    assert!(!refuses("SDS2504X Plus", "5.4.0.1.6.2R5"));
    assert!(!refuses("SDS2504X Plus", "something else"));
    assert!(!refuses("SDS2354X HD", "1.2.2.9R1"));
    assert!(!refuses("SDS1104X-E", "8.1.6.1.26"));
}
