//! The driver against the fake scope, on a clock that only moves when waited on.

use super::fake::{FakeScope, Trouble};
use super::*;
use crate::client::Open;
use crate::clock::Stepping;
use crate::link::stream::StreamLink;
use crate::lock::Locked;
use crate::registry::Registry;
use std::sync::Mutex;

struct Bench {
    scope: Sds1104xe,
    fake: FakeScope,
    clock: Arc<Stepping>,
    said: Arc<Mutex<Vec<String>>>,
}

fn bench() -> Bench {
    bench_of("SDS1104X-E")
}

fn bench_of(model: &str) -> Bench {
    let clock = Stepping::new(0.0);
    let fake = FakeScope::model(clock.clone(), model);
    let (f, c) = (fake.clone(), clock.clone());
    let open: Open = Box::new(move || Ok(Box::new(StreamLink::new(f.connect(), c.clone(), "fake"))));
    let said = Arc::new(Mutex::new(Vec::new()));
    let log = said.clone();
    let scope = Sds1104xe::open(open, clock.clone(), Box::new(move |l| log.locked().push(l))).unwrap();
    Bench { scope, fake, clock, said }
}

/// C1 and C2 on the fake's square, with a probe of 10 on C1.
fn want() -> Setup {
    let channel = |on, volts_per_div, offset, probe| Channel {
        on,
        coupling: Coupling::DC,
        volts_per_div,
        offset,
        probe,
        bandwidth_limit: false,
    };
    let condition = Condition { kind: Kind::Edge, slope: Slope::Rising, level: 0.15, holdoff: 100e-9 };
    Setup {
        channels: vec![
            channel(true, 0.1, 0.2, 10.0),
            channel(true, 0.05, 0.0, 10.0),
            channel(false, 1.0, 0.0, 10.0),
            channel(false, 1.0, 0.0, 1.0),
        ],
        time_per_div: 500e-6,
        sample_rate: 1e6,
        trigger_at: 0.5,
        peak_detect: false,
        trigger: Trigger { sweep: Sweep::Auto, on: TriggerOn::Channel { channel: 0, condition } },
    }
}

fn condition(setup: &mut Setup) -> &mut Condition {
    let TriggerOn::Channel { condition, .. } = &mut setup.trigger.on else { unreachable!() };
    condition
}

impl Bench {
    fn set_up(&mut self, want: &Setup) -> Setup {
        let took = self.scope.apply(want).unwrap();
        self.scope.start(Acquisition::Triggered).unwrap();
        took
    }

    /// The next capture within so many seconds.
    fn next(&mut self, seconds: f64) -> Option<Capture> {
        let start = self.clock.passed().as_secs_f64();
        while self.clock.passed().as_secs_f64() < start + seconds {
            match self.scope.poll(Duration::from_millis(10)).unwrap() {
                Event::Capture(c) => return Some(c),
                _ => self.clock.sleep(Duration::from_millis(10)),
            }
        }
        None
    }

    fn settings_sent(&self) -> usize {
        self.fake.heard().iter().filter(|m| !m.contains('?')).count()
    }
}

/// Every test ends so: nothing was said to the scope that the survey does not know, nor
/// by two connections at a time.
impl Drop for Bench {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            self.fake.with(|s| {
                assert_eq!(s.unknown, Vec::<String>::new());
                assert_eq!(s.most_connections, 1);
                assert!(!s.heard.iter().any(|(_, m)| m == "TDIV 2NS" || m == "SANU?" || m == "SANU? C2"));
            });
        }
    }
}

/// Where a channel crosses `level` nearest to `at`, in samples.
fn crossing(samples: &Samples, level: f64, rising: bool, at: f64) -> f64 {
    let above = |i: usize| samples.volts(i) > level;
    (1..samples.len())
        .filter(|&i| above(i) == rising && above(i - 1) != rising)
        .map(|i| i as f64 - 0.5)
        .min_by(|a, b| (a - at).abs().total_cmp(&(b - at).abs()))
        .expect("a crossing")
}

fn swing(samples: &Samples) -> (f64, f64) {
    let volts = (0..samples.len()).map(|i| samples.volts(i));
    volts.fold((f64::MAX, f64::MIN), |(low, high), v| (low.min(v), high.max(v)))
}

#[test]
fn only_the_four_models_are_claimed_whatever_their_firmware() {
    use crate::driver::ScpiFound;
    let found = |maker: &str, model: &str, address: &str| ScpiFound {
        address: Address::parse(address, transport::SCPI_PORT).unwrap(),
        identity: Identity {
            maker: maker.into(),
            model: model.into(),
            firmware: "8.2.6.1.37R9".into(),
            ..Identity::default()
        },
    };
    let registry = Registry::standard();
    let claimed = |f: ScpiFound| registry.candidates(&Scan { scpi: vec![f], ..Scan::default() });
    for model in ["SDS1104X-E", "SDS1204X-E", "SDS1102X-E", "SDS1202X-E"] {
        let ours = claimed(found("Siglent Technologies", model, "host:5025"));
        assert_eq!((ours.len(), ours[0].connection.as_str()), (1, "scpi:tcp:host:5025"), "{model}");
    }
    for (maker, model) in [
        ("Siglent Technologies", "SDS1104X-U"),
        ("Siglent Technologies", "SDS1202X"),
        ("Siglent Technologies", "SDS1104X-C"),
        ("Siglent Technologies", "SDS1104X HD"),
        ("Siglent Technologies", "SDS2504X Plus"),
        ("RIGOL TECHNOLOGIES", "DS1104Z"),
    ] {
        let other = found(maker, model, "host:5025");
        assert!(registry.unclaimed(&other).unwrap().contains("not supported yet"), "{model}");
        assert!(claimed(other).is_empty(), "{model}");
    }
    // Only the raw socket, and the error says what to type.
    let vxi = claimed(found("Siglent Technologies", "SDS1104X-E", "scpi:vxi11:host:inst0")).remove(0);
    let env = Env {
        log: Box::new(|_| {}),
        store: Box::new(crate::driver::MemoryStore::default()),
        clock: crate::clock::system(),
    };
    let why = registry.open(vxi, env).unwrap_err().to_string();
    assert!(why.contains("type host:5025"), "{why}");
}

#[test]
fn the_window_gets_the_probe_factors_the_scope_has() {
    let b = bench();
    assert_eq!(b.scope.probes(), Some(vec![10.0, 10.0, 10.0, 1.0]));
    assert!(b.said.locked().is_empty());
}

#[test]
fn settings_are_taken_and_sent_once() {
    let mut b = bench();
    let want = want();
    assert_eq!(b.set_up(&want), want);
    b.fake.with(|s| {
        assert_eq!(s.inputs.map(|i| i.on), [true, true, false, false]);
        assert_eq!((s.inputs[0].vdiv, s.inputs[0].offset, s.inputs[1].vdiv), (1.0, -2.0, 0.5));
        // At the tip there, though sent at the input.
        assert!((s.level - 1.5).abs() < 1e-9, "{}", s.level);
        assert_eq!(s.depth, "70K");
        assert_eq!(s.tdiv, 500e-6);
    });
    // Nothing differs: nothing is sent but the mode, which it has too.
    let sent = b.settings_sent();
    assert_eq!(b.set_up(&want), want);
    assert_eq!(b.settings_sent(), sent);
    assert_eq!(b.scope.refresh().unwrap(), None);

    // Each thing by itself, and back.
    let changes: [fn(&mut Setup); 10] = [
        |s| s.channels[0].coupling = Coupling::AC,
        |s| s.channels[1].coupling = Coupling::Ground,
        |s| s.channels[0].bandwidth_limit = true,
        |s| s.channels[0].probe = 1.0,
        |s| s.channels[1].volts_per_div = 2.0,
        |s| s.channels[1].offset = -0.1,
        |s| (s.time_per_div, s.sample_rate) = (5e-9, 500e6),
        |s| s.trigger_at = 0.2,
        |s| condition(s).slope = Slope::Falling,
        |s| condition(s).holdoff = 0.05,
    ];
    for (i, change) in changes.iter().enumerate() {
        let mut other = want.clone();
        change(&mut other);
        let before = b.settings_sent();
        assert_eq!(b.set_up(&other), other, "change {i}");
        let sent = b.settings_sent() - before;
        assert!((1..=4).contains(&sent), "change {i}: {sent} settings");
        assert_eq!(b.set_up(&want), want, "back from {i}");
    }
}

#[test]
fn what_it_rounds_or_refuses_is_said() {
    let mut b = bench();
    let mut odd = want();
    // 3.3 V at the tip is taken as 3.32.
    odd.channels[0].volts_per_div = 0.33;
    // A level off the screen goes to its end.
    condition(&mut odd).level = 30.0;
    // The scope has no such probe.
    odd.channels[1].probe = 7.0;
    let took = b.scope.apply(&odd).unwrap();
    assert_eq!(took.channels[0].volts_per_div, 0.33);
    assert_eq!(took.channels[1].probe, 5.0);
    let mut took_condition = took.clone();
    let level = condition(&mut took_condition).level;
    assert!((level - (0.2 + 4.5 * 0.33)).abs() < 0.02, "{level}");
    // The program is told, and once that is set nothing differs any more.
    let told = b.scope.refresh().unwrap().expect("a difference");
    assert_eq!(told, took);
    assert_eq!(b.scope.apply(&told).unwrap(), told);
    assert_eq!(b.scope.refresh().unwrap(), None);

    for change in [
        (|s: &mut Setup| s.peak_detect = true) as fn(&mut Setup),
        |s| s.trigger.on = TriggerOn::External { slope: Slope::Rising, holdoff: 0.0 },
        |s| condition(s).kind = Kind::Pulse { width_is: crate::scope::setup::WidthIs::Longer, width: 1e-6 },
    ] {
        let mut other = want();
        change(&mut other);
        let sent = b.fake.heard().len();
        assert!(matches!(b.scope.apply(&other), Err(Error::Unsupported(_))));
        assert_eq!(b.fake.heard().len(), sent);
    }
}

#[test]
fn the_depth_goes_by_the_channels_and_the_record_stays_the_same() {
    let mut b = bench();
    for (on, depth) in [
        ([true, false, false, false], "140K"),
        ([true, false, true, false], "140K"),
        ([true, true, false, false], "70K"),
        ([true, true, true, true], "70K"),
        ([false, true, false, true], "140K"),
        ([false, false, true, true], "70K"),
        ([false, false, false, true], "140K"),
    ] {
        let mut s = want();
        for c in 0..4 {
            s.channels[c].on = on[c];
        }
        b.set_up(&s);
        assert_eq!(b.fake.with(|s| s.depth), depth, "{on:?}");
        let c = b.next(10.0).expect("a capture");
        assert_eq!(c.channels.iter().map(Option::is_some).collect::<Vec<_>>(), on);
        assert!(c.channels.iter().flatten().all(|s| s.len() == RECORD), "{on:?}");
        assert!((c.sample_rate - 10e6).abs() < 1.0, "{on:?}: {}", c.sample_rate);
        assert!((c.trigger_at - 35000.0).abs() < 1.0, "{on:?}: {}", c.trigger_at);
    }
    // All off: one stays on.
    let mut s = want();
    s.channels.iter_mut().for_each(|c| c.on = false);
    let took = b.set_up(&s);
    assert_eq!(took.channels.iter().map(|c| c.on).collect::<Vec<_>>(), [true, false, false, false]);
}

#[test]
fn a_record_can_be_made_shorter_and_longer_again() {
    let mut b = bench();
    let mut s = want();
    for (record, shared, alone) in [(7000, "7K", "14K"), (RECORD, "70K", "140K")] {
        b.scope.set_record(record);
        assert_eq!(b.scope.capabilities().record, record);
        assert_eq!(b.scope.capabilities().on_screen, record * 5 / 7);
        for (second, depth) in [(true, shared), (false, alone)] {
            s.channels[1].on = second;
            b.set_up(&s);
            assert_eq!(b.fake.with(|s| s.depth), depth);
            let c = b.next(10.0).expect("a capture");
            assert_eq!(c.channels[0].as_ref().unwrap().len(), record);
        }
    }
    b.scope.set_record(1234);
    assert_eq!(b.scope.capabilities().record, RECORD);
}

#[test]
fn captures_have_the_right_volts_and_the_trigger_in_its_place() {
    let mut b = bench();
    for at in [0.1, 0.5, 0.75] {
        for (slope, tdiv) in [(Slope::Rising, 500e-6), (Slope::Falling, 200e-6), (Slope::Rising, 20e-9)] {
            let mut s = want();
            (s.trigger_at, s.time_per_div) = (at, tdiv);
            condition(&mut s).slope = slope;
            b.set_up(&s);
            let c = b.next(5.0).expect("a capture");
            // Ten divisions of the program's screen lie in the middle of fourteen.
            let points = c.channels[0].as_ref().unwrap().len() as f64;
            let expected = points * (2.0 + at * 10.0) / 14.0;
            // A delay within 0.5 % of a division of the one wanted is not sent again.
            let within = (points / 14.0 * 0.005).max(1.5);
            assert!((c.trigger_at - expected).abs() <= within, "{at} {tdiv}: {} of {expected}", c.trigger_at);
            let found = crossing(c.channels[0].as_ref().unwrap(), 0.15, slope == Slope::Rising, c.trigger_at);
            assert!((found - c.trigger_at).abs() <= 2.0, "{at} {tdiv}: {found}, {}", c.trigger_at);
        }
    }
    let mut s = want();
    s.channels.iter_mut().for_each(|c| c.on = true);
    b.set_up(&s);
    let c = b.next(10.0).expect("a capture");
    // At the input, whatever the probe: 0.31 V and its parts.
    for (channel, high) in [0.31, 0.155, 0.0775, 0.031].into_iter().enumerate() {
        let samples = c.channels[channel].as_ref().unwrap();
        let (low, top) = swing(samples);
        let step = samples.volts_per_step * 1.6;
        assert!(low.abs() <= step && (top - high).abs() <= step, "C{}: {low} to {top}", channel + 1);
    }
}

#[test]
fn any_channel_can_be_the_triggers() {
    let mut b = bench();
    for source in 0..4 {
        let mut s = want();
        s.channels.iter_mut().for_each(|c| (c.on, c.volts_per_div, c.offset) = (true, 0.02, 0.0));
        let level = [0.06, 0.07, 0.04, 0.015][source];
        let c = Condition { kind: Kind::Edge, slope: Slope::Falling, level, holdoff: 100e-9 };
        s.trigger = Trigger { sweep: Sweep::Normal, on: TriggerOn::Channel { channel: source, condition: c } };
        assert_eq!(b.set_up(&s), s, "C{}", source + 1);
        let c = b.next(10.0).expect("a capture");
        let found = crossing(c.channels[source].as_ref().unwrap(), level, false, c.trigger_at);
        assert!((found - c.trigger_at).abs() <= 2.0, "C{}", source + 1);
    }
}

#[test]
fn fetches_are_kept_apart_and_only_new_captures_come() {
    let mut b = bench();
    b.set_up(&want());
    let mut last = None;
    for _ in 0..10 {
        let c = b.next(5.0).expect("a capture");
        assert_ne!(Some(&c), last.as_ref(), "the same one again");
        last = Some(c);
    }
    let fetches = |b: &Bench| -> Vec<Instant> {
        b.fake.with(|s| s.heard.iter().filter(|(_, m)| m.contains("WF?")).map(|(t, _)| *t).collect())
    };
    let times = fetches(&b);
    assert_eq!(times.len(), 20);
    assert!(times.windows(2).all(|w| w[1] - w[0] >= PAUSE), "{times:?}");
    b.scope.set_fetch_pause(Duration::ZERO);
    let start = b.clock.passed();
    for _ in 0..10 {
        b.next(5.0).expect("a capture");
    }
    assert!(b.clock.passed() - start < Duration::from_secs(5));

    // Slowly: a record takes 1.4 s, and each comes once.
    b.scope.set_fetch_pause(PAUSE);
    let mut s = want();
    (s.time_per_div, s.channels[1].on) = (0.1, false);
    b.set_up(&s);
    let (start, mut seen) = (b.clock.passed(), 0);
    while b.clock.passed() - start < Duration::from_secs(15) {
        seen += usize::from(matches!(b.scope.poll(Duration::from_millis(10)).unwrap(), Event::Capture(_)));
    }
    assert!((9..=11).contains(&seen), "{seen}");
}

#[test]
fn auto_runs_free_where_normal_waits_and_a_force_brings_one() {
    let mut b = bench();
    let mut s = want();
    condition(&mut s).level = 0.5;
    b.set_up(&s);
    assert!(b.next(3.0).is_some());
    s.trigger.sweep = Sweep::Normal;
    b.set_up(&s);
    assert_eq!(b.next(5.0), None);
    b.scope.force_trigger().unwrap();
    assert!(b.next(3.0).is_some());
    // One, and it waits again.
    assert_eq!(b.next(5.0), None);
    assert!(b.fake.heard().iter().any(|m| m == "TRMD NORM"));
    b.scope.force_trigger().unwrap();
    b.scope.cancel_force();
    assert_eq!(b.next(5.0), None);
    // Forced again after a setting made meanwhile.
    b.scope.force_trigger().unwrap();
    s.channels[0].volts_per_div = 0.2;
    b.set_up(&s);
    assert!(b.next(5.0).is_some());
}

#[test]
fn single_is_one_capture_of_all_channels() {
    let mut b = bench();
    let mut s = want();
    s.trigger.sweep = Sweep::Single;
    for _ in 0..2 {
        let before = b.fake.heard().iter().filter(|m| *m == "TRMD SINGLE").count();
        b.set_up(&s);
        assert!(b.next(5.0).is_some());
        assert_eq!(b.next(5.0), None);
        let sent = b.fake.heard().iter().filter(|m| *m == "TRMD SINGLE").count() - before;
        assert_eq!(sent, 1);
        assert_eq!(b.fake.heard().iter().filter(|m| *m == "ARM").count(), 0);
    }
    // Without a trigger it waits, told once; a setting arms it anew.
    condition(&mut s).level = 0.5;
    b.set_up(&s);
    let sent = b.fake.heard().iter().filter(|m| *m == "TRMD SINGLE").count();
    assert_eq!(b.next(5.0), None);
    assert_eq!(b.fake.heard().iter().filter(|m| *m == "TRMD SINGLE").count(), sent + 1);
    condition(&mut s).level = 0.15;
    b.set_up(&s);
    assert!(b.next(5.0).is_some());
    // Forced: one, and the scope is left stopped.
    condition(&mut s).level = 0.5;
    b.set_up(&s);
    b.scope.force_trigger().unwrap();
    assert!(b.next(5.0).is_some());
    assert_eq!(b.next(3.0), None);
    assert_eq!(b.fake.heard().last().map(String::as_str), Some("*OPC?"));
    assert_eq!(b.scope.state.mode, Mode::Stop);
}

#[test]
fn a_knob_turned_on_the_scope_is_followed() {
    let mut b = bench();
    b.set_up(&want());
    b.next(5.0).expect("a capture");
    b.fake.with(|s| (s.inputs[0].vdiv, s.tdiv) = (2.0, 1e-3));
    // The record under way is not handed out with the wrong scale.
    while b.scope.state.tdiv != 1e-3 {
        assert!(!matches!(b.scope.poll(Duration::from_millis(10)).unwrap(), Event::Capture(_)));
    }
    let now = b.scope.refresh().unwrap().expect("a change");
    assert_eq!((now.channels[0].volts_per_div, now.time_per_div), (0.2, 1e-3));
    assert_eq!(b.set_up(&now), now);
    let c = b.next(5.0).expect("a capture");
    let (low, top) = swing(c.channels[0].as_ref().unwrap());
    assert!(low.abs() < 0.015 && (top - 0.31).abs() < 0.015, "{low} to {top}");
}

/// Its questions take longer than a fetch, so they are not asked after every capture.
#[test]
fn the_knobs_are_looked_at_once_a_second() {
    let mut b = bench();
    b.set_up(&want());
    b.scope.set_fetch_pause(Duration::ZERO);
    b.next(5.0).expect("a capture");
    let asked = |b: &Bench| b.fake.heard().iter().filter(|c| *c == "TDIV?").count();
    let before = asked(&b);
    let start = b.scope.clock.now();
    let mut captures = 0;
    while b.scope.clock.since(start) < Duration::from_millis(3500) {
        captures += usize::from(matches!(b.scope.poll(Duration::from_millis(10)).unwrap(), Event::Capture(_)));
    }
    let checks = asked(&b) - before;
    assert!((3..=4).contains(&checks) && captures > 2 * checks, "{checks} checks for {captures} captures");
}

/// The survey lost five answers while the scope went on.
#[test]
fn a_lost_answer_is_survived_and_no_command_goes_twice() {
    for trouble in [
        Trouble::Lose("INR?".into()),
        Trouble::Close("INR?".into()),
        Trouble::Lose("C1:WF? DAT2".into()),
        Trouble::Lose("C1:OFST?".into()),
    ] {
        let mut b = bench();
        b.set_up(&want());
        b.next(5.0).expect("a capture");
        let sent = b.settings_sent();
        b.fake.trouble(trouble.clone());
        assert!(b.next(30.0).is_some(), "{trouble:?}");
        assert!(b.next(5.0).is_some(), "{trouble:?}");
        assert_eq!(b.settings_sent(), sent, "{trouble:?}");
        assert_eq!(b.said.locked().len(), 1, "{trouble:?}");
    }
    // While it is set up: what was taken is not sent again.
    let mut b = bench();
    b.fake.trouble(Trouble::Lose("C1:CPL?".into()));
    let other = {
        let mut s = want();
        s.time_per_div = 1e-3;
        s.sample_rate = 500e3;
        s
    };
    assert_eq!(b.set_up(&other), other);
    let heard = b.fake.heard();
    let timebases = heard.iter().filter(|m| m.starts_with("TDIV ")).count();
    assert_eq!(timebases, 1);
    assert!(b.next(5.0).is_some());
}

/// The same where it is the answer to a setting's `*OPC?` that does not come, or Single
/// that is waiting.
#[test]
fn an_answer_lost_in_the_middle_of_settings_or_of_single() {
    let mut b = bench();
    b.fake.trouble(Trouble::Lose("*OPC?".into()));
    let mut s = want();
    s.trigger.sweep = Sweep::Single;
    assert_eq!(b.set_up(&s), s);
    let heard = b.fake.heard();
    for m in heard.iter().filter(|m| !m.contains('?')) {
        assert_eq!(heard.iter().filter(|h| *h == m).count(), 1, "{m}");
    }
    assert!(b.next(5.0).is_some());

    let mut b = bench();
    condition(&mut s).level = 0.5;
    b.set_up(&s);
    assert_eq!(b.next(1.0), None);
    b.fake.trouble(Trouble::Lose("SAST?".into()));
    assert_eq!(b.next(10.0), None);
    assert_eq!(b.fake.heard().iter().filter(|m| *m == "TRMD SINGLE").count(), 1);
}

#[test]
fn a_hung_scope_is_said_to_need_switching_off_and_on() {
    let mut b = bench();
    b.set_up(&want());
    b.next(5.0).expect("a capture");
    b.fake.trouble(Trouble::Hang(1));
    let start = b.clock.passed();
    let why = loop {
        match b.scope.poll(Duration::from_millis(10)) {
            Ok(_) => b.clock.sleep(Duration::from_millis(10)),
            Err(e) => break e,
        }
        assert!(b.clock.passed() - start < Duration::from_secs(60));
    };
    assert_eq!(why, Error::Gone(STOPPED.into()));
    // One new connection, one question over it, and no more.
    let heard = b.fake.heard();
    let hung = heard.iter().rposition(|m| m.contains("WF?")).unwrap();
    assert_eq!(heard[hung + 1..], ["*IDN?"]);
    b.fake.power_cycle();
}

#[test]
fn two_answers_lost_within_a_minute_are_a_hang() {
    let mut b = bench();
    b.set_up(&want());
    b.fake.trouble(Trouble::Lose("INR?".into()));
    b.next(30.0).expect("a capture");
    b.fake.trouble(Trouble::Lose("INR?".into()));
    let mut polls = (0..1000).map(|_| b.scope.poll(Duration::from_millis(10)));
    assert_eq!(polls.find_map(Result::err), Some(Error::Gone(STOPPED.into())));
}

#[test]
fn it_is_opened_by_its_address_over_a_real_socket() {
    let fake = FakeScope::new(crate::clock::system());
    let port = fake.serve("127.0.0.1", 0).unwrap();
    let address = Address::parse(&format!("127.0.0.1:{port}"), 0).unwrap();
    let found = crate::registry::identify(&address, crate::clock::system()).unwrap();
    let registry = Registry::standard();
    let candidate = registry.candidates(&Scan { scpi: vec![found], ..Scan::default() }).remove(0);
    let env = Env {
        log: Box::new(|_| {}),
        store: Box::new(crate::driver::MemoryStore::default()),
        clock: crate::clock::system(),
    };
    let Ok(Opening::Ready(mut scope)) = registry.open(candidate, env) else { panic!("not opened") };
    scope.apply(&want()).unwrap();
    scope.start(Acquisition::Triggered).unwrap();
    let start = Instant::now();
    loop {
        if let Event::Capture(c) = scope.poll(Duration::from_millis(10)).unwrap() {
            assert_eq!(c.channels[0].as_ref().unwrap().len(), RECORD);
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(60), "no capture");
    }
}

/// A model of two channels: two in what it can, and nothing asked of C3 and C4, which it
/// has not got (the fake does not answer them, and the test's end looks for them).
#[test]
fn a_two_channel_model_is_asked_about_its_two_alone() {
    let mut b = bench_of("SDS1202X-E");
    assert_eq!(b.scope.capabilities().channels, 2);
    let mut s = want();
    s.channels.truncate(2);
    let took = b.set_up(&s);
    assert_eq!(took.channels.len(), 2);
    let c = b.next(5.0).expect("a capture");
    assert_eq!(c.channels.len(), 2);
    assert!(c.channels.iter().all(|c| c.as_ref().is_some_and(|c| c.len() == RECORD)));
    assert_eq!(b.fake.with(|f| f.depth), "70K");
    s.channels[1].on = false;
    b.set_up(&s);
    assert!(b.next(5.0).is_some());
    assert_eq!(b.fake.with(|f| f.depth), "140K");
    s.trigger.sweep = Sweep::Single;
    b.set_up(&s);
    assert!(b.next(5.0).is_some());
    // Four channels asked for are not taken from a scope of two.
    assert!(matches!(b.scope.apply(&want()), Err(Error::Unsupported(_))));
    assert!(!b.fake.heard().iter().any(|m| m.starts_with("C3") || m.starts_with("C4")));
}
