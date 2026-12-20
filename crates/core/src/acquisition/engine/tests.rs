use super::*;
use ownoscope_instruments::clock::Stepping;
use ownoscope_instruments::driver::{Driver, Env, MemoryStore, Opening, Scan};
use ownoscope_instruments::scope::mock::MockDriver;
use ownoscope_instruments::scope::setup::TriggerOn;

/// The capture thread with the mock scope open: a 1 kHz sine of 1 V on CH1.
fn with_mock(s: Settings) -> (Arc<Shared>, Runner) {
    with_driver(s, MockDriver::default())
}

fn with_driver(s: Settings, driver: MockDriver) -> (Arc<Shared>, Runner) {
    let clock = Stepping::new(0.0);
    let shared = Shared::new(Settings { source: SourcePref::Scope, ..s }, None);
    let mut r = Runner::with_clock(shared.clone(), clock.clone());
    let found = driver.scan(&Scan::default()).remove(0);
    let env = Env { log: Box::new(|_| {}), store: Box::new(MemoryStore::default()), clock };
    let Opening::Ready(scope) = driver.open(found, env).unwrap() else { panic!("the mock scope is ready") };
    shared.on_scope(scope.as_ref());
    r.session.scope = Some(scope);
    (shared, r)
}

fn settings(tdiv: f64, mode: TrigMode) -> Settings {
    let mut s = Settings { time_per_div: tdiv, ..Settings::default() };
    (s.trigger.mode, s.trigger.level, s.ch[1].on) = (mode, 0.0, false);
    s
}

fn steps(r: &mut Runner, n: usize) {
    for _ in 0..n {
        r.step();
    }
}

fn latest(shared: &Shared) -> Option<Arc<Frame>> {
    shared.latest.locked().clone()
}

#[test]
fn four_channels_are_captured_and_shown_each_by_its_own_settings() {
    let mut s = settings(200e-6, TrigMode::Auto);
    s.ch.iter_mut().for_each(|c| c.on = true);
    let (shared, mut r) = with_driver(s, MockDriver::four_channels());
    steps(&mut r, 20);
    let f = latest(&shared).expect("a capture");
    assert_eq!(f.settings.channels(), 4);
    let peak = |c: usize| {
        f.ch[c]
            .as_ref()
            .unwrap_or_else(|| panic!("CH{} has no samples", c + 1))
            .iter()
            .fold(0.0f32, |m, v| m.max(v.abs()))
    };
    // Their own amplitudes: 1 V, 0.7 V (0.2 on 0.5), 0.5 V and 0.4 V (0.1 on 0.3).
    for (c, want) in [1.0, 0.7, 0.5, 0.4].into_iter().enumerate() {
        assert!((f64::from(peak(c)) - want).abs() < 0.08, "CH{}: {} V", c + 1, peak(c));
    }
    // One of them off: no samples, and the others as before.
    shared.settings.locked().ch[2].on = false;
    shared.generation.fetch_add(1, Ordering::Release);
    steps(&mut r, 20);
    let f = latest(&shared).unwrap();
    assert!(f.ch[2].is_none() && f.ch[3].is_some() && f.ch[0].is_some());
}

#[test]
fn captures_come_from_whatever_scope_the_session_has_open() {
    for mode in [TrigMode::Auto, TrigMode::Normal] {
        let (shared, mut r) = with_mock(settings(200e-6, mode));
        steps(&mut r, 20);
        let f = latest(&shared).unwrap_or_else(|| panic!("{mode:?}: no capture"));
        assert!(f.triggered && f.source == SourceKind::Scope, "{mode:?}");
        // Lined up on the trigger: the sine rises through 0 V at 0 s.
        let (v, dt) = (f.value_at(f.ch[0].as_ref().unwrap(), 0.0).unwrap(), f.dt);
        assert!(v.abs() < 0.1, "{mode:?}: {v} V at the trigger");
        // A 1 kHz sine moves less than a step in a few samples.
        assert!(f.value_at(f.ch[0].as_ref().unwrap(), 100.0 * dt).unwrap() > v + 0.1, "{mode:?}");
        assert!(shared.frames.load(Ordering::Relaxed) > 3, "{mode:?}");
        assert!(r.session.scope.is_some());
    }
}

#[test]
fn a_single_shot_ends_with_its_capture_and_a_force_without_a_trigger() {
    let (shared, mut r) = with_mock(settings(200e-6, TrigMode::Single));
    steps(&mut r, 10);
    assert!(shared.single_done.swap(false, Ordering::Relaxed));
    // The core has stopped.
    assert!(!shared.settings.locked().running);
    // Nothing reaches 5 V: waiting, until forced.
    (shared.settings.locked().trigger.level, shared.settings.locked().running) = (5.0, true);
    shared.generation.fetch_add(1, Ordering::Release);
    let seen = shared.frames.load(Ordering::Relaxed);
    steps(&mut r, 10);
    assert!(shared.waiting.load(Ordering::Relaxed));
    assert_eq!(shared.frames.load(Ordering::Relaxed), seen);
    shared.force.store(true, Ordering::Relaxed);
    steps(&mut r, 3);
    assert!(!latest(&shared).unwrap().triggered);
    assert!(shared.single_done.load(Ordering::Relaxed));
}

/// A scope that keeps a force to itself, as one whose capture is still on its way,
/// and writes down what it was asked.
struct Slow {
    inner: Box<dyn Scope>,
    asked: Arc<Mutex<Vec<&'static str>>>,
}

impl Scope for Slow {
    fn identity(&self) -> &ownoscope_instruments::scope::Identity {
        self.inner.identity()
    }
    fn capabilities(&self) -> &ownoscope_instruments::scope::Capabilities {
        self.inner.capabilities()
    }
    fn apply(&mut self, want: &Setup) -> ownoscope_instruments::scope::Result<Setup> {
        self.inner.apply(want)
    }
    fn start(&mut self, how: Acquisition) -> ownoscope_instruments::scope::Result<()> {
        self.inner.start(how)
    }
    fn poll(&mut self, wait: Duration) -> ownoscope_instruments::scope::Result<Event> {
        self.inner.poll(wait)
    }
    fn force_trigger(&mut self) -> ownoscope_instruments::scope::Result<()> {
        self.asked.locked().push("force");
        Ok(())
    }
    fn cancel_force(&mut self) {
        self.asked.locked().push("cancel");
    }
    fn stop(&mut self) -> ownoscope_instruments::scope::Result<()> {
        self.inner.stop()
    }
}

#[test]
fn a_force_left_behind_by_stopping_is_taken_back() {
    let mut s = settings(200e-6, TrigMode::Normal);
    s.trigger.level = 5.0;
    let (shared, mut r) = with_mock(s);
    let asked = Arc::new(Mutex::new(Vec::new()));
    let inner = r.session.scope.take().unwrap();
    r.session.scope = Some(Box::new(Slow { inner, asked: asked.clone() }));
    steps(&mut r, 2);
    shared.force.store(true, Ordering::Relaxed);
    steps(&mut r, 2);
    assert_eq!(*asked.locked(), ["force"], "told once");
    let run = |on: bool| {
        shared.settings.locked().running = on;
        shared.generation.fetch_add(1, Ordering::Release);
    };
    run(false);
    steps(&mut r, 2);
    run(true);
    steps(&mut r, 2);
    assert_eq!(*asked.locked(), ["force", "cancel"]);
    assert!(latest(&shared).is_none());
}

/// A scope that takes no trigger on a falling edge.
struct Picky(Box<dyn Scope>);

impl Scope for Picky {
    fn identity(&self) -> &ownoscope_instruments::scope::Identity {
        self.0.identity()
    }
    fn capabilities(&self) -> &ownoscope_instruments::scope::Capabilities {
        self.0.capabilities()
    }
    fn apply(&mut self, want: &Setup) -> ownoscope_instruments::scope::Result<Setup> {
        match &want.trigger.on {
            TriggerOn::Channel { condition, .. }
                if condition.slope == ownoscope_instruments::scope::setup::Slope::Falling =>
            {
                Err(Error::Unsupported("no falling edge here".into()))
            }
            _ => self.0.apply(want),
        }
    }
    fn start(&mut self, how: Acquisition) -> ownoscope_instruments::scope::Result<()> {
        self.0.start(how)
    }
    fn poll(&mut self, wait: Duration) -> ownoscope_instruments::scope::Result<Event> {
        self.0.poll(wait)
    }
    fn force_trigger(&mut self) -> ownoscope_instruments::scope::Result<()> {
        self.0.force_trigger()
    }
    fn cancel_force(&mut self) {
        self.0.cancel_force()
    }
    fn stop(&mut self) -> ownoscope_instruments::scope::Result<()> {
        self.0.stop()
    }
}

#[test]
fn a_setting_the_scope_has_not_got_is_said_and_the_scope_kept() {
    let (shared, mut r) = with_mock(settings(200e-6, TrigMode::Auto));
    let inner = r.session.scope.take().unwrap();
    r.session.scope = Some(Box::new(Picky(inner)));
    let slope = |slope| {
        shared.settings.locked().trigger.slope = slope;
        shared.generation.fetch_add(1, Ordering::Release);
    };
    steps(&mut r, 3);
    let status = shared.status.locked().clone();
    slope(crate::settings::Slope::Falling);
    steps(&mut r, 5);
    assert_eq!(*shared.status.locked(), Status::Error("no falling edge here".into()));
    assert!(r.session.scope.is_some());
    let said = shared.log.locked().iter().filter(|l| l.contains("no falling edge")).count();
    assert_eq!(said, 1);
    let seen = shared.frames.load(Ordering::Relaxed);
    slope(crate::settings::Slope::Rising);
    steps(&mut r, 5);
    assert_eq!(*shared.status.locked(), status);
    assert!(shared.frames.load(Ordering::Relaxed) > seen);
}

#[test]
fn roll_mode_rolls_from_the_scope_s_chunks() {
    let (shared, mut r) = with_mock(settings(500e-3, TrigMode::Auto));
    steps(&mut r, 30);
    let f = latest(&shared).expect("no trace");
    assert!(f.rolling && f.source == SourceKind::Scope);
    assert!(f.ch[0].as_ref().unwrap().len() > 10);
}

#[test]
fn a_scope_without_self_calibration_says_so() {
    let (shared, mut r) = with_mock(settings(200e-6, TrigMode::Auto));
    steps(&mut r, 5);
    assert!(r.engine.scope_gen != 0);
    *shared.calibration.locked() = CalState::Start;
    r.step();
    assert_eq!(*shared.calibration.locked(), CalState::Failed("this scope does not calibrate itself".into()));
    // It is set up afresh after it.
    assert_eq!(r.engine.scope_gen, 0);
    steps(&mut r, 5);
    assert!(r.engine.scope_gen != 0);
}

#[test]
fn a_failing_scope_is_let_go_of_and_opened_again() {
    let (shared, mut r) = with_mock(settings(200e-6, TrigMode::Auto));
    r.session.failed("USB gone".into());
    assert!(r.session.scope.is_none());
    assert_eq!(*shared.status.locked(), Status::Connecting);
}

/// The capture thread with the demo signal, on a clock of its own.
fn with_demo(s: Settings) -> (Arc<Shared>, Runner, Arc<Stepping>) {
    let clock = Stepping::new(0.0);
    let shared = Shared::new(Settings { source: SourcePref::Demo, ..s }, None);
    let r = Runner::with_clock(shared.clone(), clock.clone());
    (shared, r, clock)
}

#[test]
fn the_demo_signal_is_a_device_the_session_opens() {
    let mut s = settings(200e-6, TrigMode::Normal);
    s.trigger.level = 1.65;
    let (shared, mut r, _) = with_demo(s);
    steps(&mut r, 10);
    assert_eq!(r.session.kind, SourceKind::Demo);
    assert!(r.session.scope.is_some() && !r.session.has_scope());
    assert_eq!(*shared.status.locked(), Status::Demo);
    let f = latest(&shared).expect("a capture");
    assert!(f.triggered && f.source == SourceKind::Demo);
    // The demo's CH1 rises through the trigger level at the trigger.
    let ch1 = f.ch[0].as_ref().unwrap();
    assert!(f.value_at(ch1, -20.0 * f.dt).unwrap() < 0.5 && f.value_at(ch1, 20.0 * f.dt).unwrap() > 2.8);
    // It has no calibration.
    *shared.calibration.locked() = CalState::Start;
    r.step();
    assert_eq!(*shared.calibration.locked(), CalState::Failed("no scope is connected".into()));
}

#[test]
fn the_timeline_is_fed_nothing_when_captures_are_not_kept() {
    // Captures only, then the signal between them too at 5 ms/div, read without
    // gaps; neither when nothing is to be kept.
    for (scrollback, keep, tdiv) in [(false, true, 200e-6), (true, true, 5e-3), (true, false, 5e-3)] {
        let (shared, mut r, _) = with_demo(settings(tdiv, TrigMode::Auto));
        shared.scrollback.store(scrollback, Ordering::Relaxed);
        shared.keep_captures.store(keep, Ordering::Relaxed);
        steps(&mut r, 40);
        assert!(latest(&shared).is_some());
        assert_eq!(r.engine.live.is_some(), scrollback && keep);
        let timeline = shared.timeline.locked();
        assert_eq!(!timeline.is_empty(), keep, "{scrollback} {keep}");
        if keep {
            assert!(!timeline.marks().is_empty());
        }
    }
}

#[test]
fn the_demo_signal_is_recorded_like_the_scope() {
    let (shared, mut r, clock) = with_demo(settings(5e-3, TrigMode::Auto));
    let path = std::env::temp_dir().join(format!("ownoscope-demo-{}.csv", std::process::id()));
    *shared.record.locked() = RecordState::Start(path.clone(), Some(0.5));
    while clock.passed() < Duration::from_secs(1) {
        r.step();
    }
    let state = shared.record.locked().clone();
    let _ = std::fs::remove_file(&path);
    // 0.5 s at 100 kS/s.
    assert!(matches!(&state, RecordState::Done(text) if text.contains("50000")), "{state:?}");
}

#[test]
fn the_sound_input_is_captured_like_a_scope() {
    let clock = Stepping::new(0.0);
    let mut s = settings(1e-3, TrigMode::Normal);
    (s.source, s.ch[1].on, s.trigger.level) = (SourcePref::Sound, true, 0.0);
    s.ch[1].invert = true;
    let shared = Shared::new(s, None);
    shared.scrollback.store(true, Ordering::Relaxed);
    let mut r = Runner::with_clock(shared.clone(), clock.clone());
    let (input, dead) = crate::sound::scope::tests::tone(&clock);
    r.session.scope = Some(Box::new(crate::sound::scope::SoundScope::on(input, clock.clone())));
    (r.session.kind, r.engine.source) = (SourceKind::Sound, SourceKind::Sound);
    while clock.passed() < Duration::from_millis(500) {
        r.step();
    }
    // 1 ms/div is no timebase it records at: ordinary captures.
    assert!(r.engine.live.is_none());
    let f = latest(&shared).expect("a capture");
    assert!(f.triggered && f.source == SourceKind::Sound);
    let (ch1, ch2) = (f.ch[0].as_ref().unwrap(), f.ch[1].as_ref().unwrap());
    // Half full scale, rising through 0 V at the trigger; CH2 a quarter, inverted
    // twice.
    assert!(f.value_at(ch1, 0.0).unwrap().abs() < 0.02);
    assert!((ch1.iter().fold(0.0f32, |a, &b| a.max(b)) - 0.5).abs() < 0.01);
    assert!(f.value_at(ch2, 50e-6).unwrap() > 0.0);
    // Recording every sample needs the timebase of its own rate.
    *shared.record.locked() = RecordState::Start(std::env::temp_dir().join("never.csv"), None);
    r.step();
    assert!(
        matches!(&*shared.record.locked(), RecordState::Failed(e) if e.contains("its own rate")),
        "{:?}",
        shared.record.locked()
    );
    // A recorder that stops lets the sound input go, and says why.
    *dead.locked() = true;
    steps(&mut r, 3);
    assert!(r.session.scope.is_none());
    assert!(matches!(&*shared.status.locked(), Status::Error(e) if e.contains("sound input stopped")));
}

/// The sound input has 16 bits, and reading without gaps keeps them (run 107; a byte of each
/// showed 4.5 V for a half-volt tone, the codes wrapped round).
#[test]
fn the_sound_input_is_read_without_gaps_in_sixteen_bits() {
    let (shared, r, top) = sound_at_its_own_rate(Duration::from_millis(500), None);
    assert!(r.engine.live.is_some());
    // The timeline holds the tone whole: the readings are 16 bits, not a byte.
    let timeline = shared.timeline.locked();
    let (from, to) = timeline.span().expect("something on the timeline");
    let view = timeline.view(from, (to - from) / 1000.0, 1000).expect("a view");
    let per_div = view.made.settings.counts_per_div();
    let wide = view.ch[0]
        .as_ref()
        .unwrap()
        .iter()
        .map(|&x| view.made.settings.ch[0].volts_at(x as f64, per_div))
        .fold(0.0, f64::max);
    assert!((wide - 0.5).abs() < 0.01, "timeline top {wide}");
    assert!((top - 0.5).abs() < 0.01, "top {top}");
}

/// A recording from the sound input writes the samples as heard.
#[test]
fn a_recording_from_the_sound_input_keeps_its_sixteen_bits() {
    let path = std::env::temp_dir().join(format!("ownoscope-sound-{}.csv", std::process::id()));
    let (shared, _r, _) = sound_at_its_own_rate(Duration::from_millis(600), Some((path.clone(), 0.3)));
    let state = shared.record.locked().clone();
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let _ = std::fs::remove_file(&path);
    assert!(matches!(state, RecordState::Done(_)), "{state:?}");
    let top =
        text.lines().skip(1).filter_map(|l| l.split(',').next_back()?.trim().parse::<f64>().ok()).fold(0.0, f64::max);
    assert!((top - 0.5).abs() < 0.01, "top {top}");
    assert!(text.lines().count() > 10_000, "{}", text.lines().count());
}

/// The sound input at the timebase of its own rate for `long`, recording where asked;
/// the top of the screen's CH1.
fn sound_at_its_own_rate(long: Duration, record: Option<(std::path::PathBuf, f64)>) -> (Arc<Shared>, Runner, f32) {
    let clock = Stepping::new(0.0);
    let (input, _dead) = crate::sound::scope::tests::tone(&clock);
    let scope = crate::sound::scope::SoundScope::on(input, clock.clone());
    let tdiv = scope.capabilities().on_screen as f64 / (crate::settings::HDIVS * crate::sound::RATE);
    let mut s = settings(tdiv, TrigMode::Auto);
    s.source = SourcePref::Sound;
    let shared = Shared::new(s, None);
    shared.scrollback.store(true, Ordering::Relaxed);
    shared.keep_captures.store(true, Ordering::Relaxed);
    shared.on_scope(&scope);
    let mut r = Runner::with_clock(shared.clone(), clock.clone());
    r.session.scope = Some(Box::new(scope));
    (r.session.kind, r.engine.source) = (SourceKind::Sound, SourceKind::Sound);
    if let Some((path, seconds)) = record {
        *shared.record.locked() = RecordState::Start(path, Some(seconds));
    }
    while clock.passed() < long {
        r.step();
    }
    let f = latest(&shared).expect("a picture");
    let top = f.ch[0].as_ref().unwrap().iter().fold(0.0f32, |a, &b| a.max(b));
    (shared, r, top)
}

#[test]
fn a_code_wider_than_a_byte_clamps_and_does_not_wrap() {
    let wide =
        Samples { raw: vec![0, 127, 128, 300, -128, -129, -4000, 32767], volts_per_step: 1.0, volts_at_zero: 0.0 };
    let got = counts(&Settings::default(), &[Some(wide)])[0].clone().unwrap();
    assert_eq!(got, vec![0, 127, 127, 127, -128, -128, -128, 127]);
}

#[test]
fn a_wider_converter_keeps_its_fine_steps_in_the_timeline_readings() {
    use ownoscope_instruments::owon_vds::device;
    for bits in [12u8, 16] {
        let mut capabilities = device::capabilities(5);
        capabilities.bits = bits;
        let s = Settings { limits: crate::limits::Limits::of(&capabilities), ..Settings::default() };
        let per_div = s.counts_per_div();
        assert_eq!(per_div, 25.0 * 2f64.powi(i32::from(bits) - 8));
        let step = s.ch[0].vdiv() / per_div;
        let raw: Vec<i16> = vec![0, 1, -1, 1000, -1000];
        let wide = Samples { raw: raw.clone(), volts_per_step: step, volts_at_zero: 0.0 };
        let got = counts(&s, &[Some(wide)])[0].clone().unwrap();
        // The reading holds the channel's offset, as the VDS1022's does; every step stays.
        let offset = (s.ch[0].offset_div * per_div).round() as i16;
        assert_eq!(got, raw.iter().map(|x| x + offset).collect::<Vec<_>>(), "{bits} bits");
        // And back: the values at the probe tip are what the samples were.
        let back = s.ch[0].volts_at(got[3] as f64, per_div);
        assert!((back - 1000.0 * step).abs() < 1e-9, "{back}");
    }
}
