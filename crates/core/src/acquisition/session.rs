//! The session: having a scope, or the demo signal or the sound input in its place
//! (`SourcePref`). It looks for a scope when one is plugged in (`devices`), opens the
//! one the settings ask for through its driver (with the firmware and the calibration
//! kept for it), keeps the status, carries out
//! calibration requests and lets the scope go when it fails. While the engine
//! captures it does nothing, unless something goes wrong or a request needs the whole
//! scope.

use super::*;
use crate::devices::{self, Got};
use ownoscope_instruments::driver::{Candidate, Match, Scan, ScpiFound};
use ownoscope_instruments::lock::Locked;
use ownoscope_instruments::registry::{self, Fit};
use ownoscope_instruments::scope::{self, Calibrated, Scope};
use std::collections::HashMap;
use std::sync::mpsc;

/// How often in a row opening the scope is tried again before its error is shown.
/// Straight after another program used the scope, the first try can fail while the
/// system takes it back.
const OPEN_AGAIN: u8 = 2;
/// A failure this soon after opening still belongs to opening.
const JUST_OPENED: Duration = Duration::from_secs(3);
/// Between two looks for a scope, while one is there that could not be opened, and
/// where the system does not say when one is plugged in.
const SEARCH_EVERY: Duration = Duration::from_millis(1500);
/// Between two looks while nothing that fits is there, where the system says when a
/// device is plugged in: in case that was missed.
const LOOK_ANYWAY: Duration = Duration::from_secs(10);

#[derive(Default)]
pub(super) struct Opening {
    tried_again: u8,
    /// When the scope now in use was opened.
    pub(super) opened: Option<Instant>,
}

impl Opening {
    /// After a failure at `now`: whether to open once more without reporting it.
    pub(super) fn again(&mut self, now: Instant) -> bool {
        // A scope that has worked for a while starts afresh.
        if self.opened.take().is_some_and(|t| now.saturating_duration_since(t) >= JUST_OPENED) {
            self.tried_again = 0;
            return false;
        }
        let again = self.tried_again < OPEN_AGAIN;
        // Giving up, the next search starts counting anew.
        self.tried_again = if again { self.tried_again + 1 } else { 0 };
        again
    }
}

/// What a look for devices found, and why the one wanted cannot be used.
type Looked = (Scan, Option<String>);

pub(super) struct Session {
    shared: Arc<Shared>,
    clock: Arc<dyn Clock>,
    /// The device that is open: the scope, the demo signal or the sound input.
    pub(super) scope: Option<Box<dyn Scope>>,
    /// Which of them it is.
    pub(super) kind: SourceKind,
    /// Waiting for this firmware file.
    pub(super) need_firmware: Option<firmware::Request>,
    /// A device that went away to come back as this, by then.
    coming_back: Option<(Match, Instant)>,
    last_search: Option<Instant>,
    /// Until the next look, unless a device is plugged in or out.
    next_look: Duration,
    /// The count of plug-in events at the last look (`usb::changes`).
    seen: Option<u64>,
    opening: Opening,
    /// When the sound input last failed to start.
    sound_failed: Option<Instant>,
    /// What the sound input that is open was asked for.
    sound_opened: crate::sound::Choice,
    /// An instrument reached by messages being asked what it is, in a thread of its
    /// own: the address, and the answer when it comes.
    asking: Option<(String, mpsc::Receiver<Looked>)>,
    /// The USBTMC instruments for the source picker: the count of plug-in events and
    /// the time when last listed, the listing under way in a thread of its own, and
    /// the instruments' answers to `*IDN?` (asked once each).
    usbtmc: UsbtmcWatch,
}

type Asked = HashMap<String, Option<ScpiFound>>;

#[derive(Default)]
struct UsbtmcWatch {
    seen: Option<Option<u64>>,
    when: Option<Instant>,
    listing: Option<mpsc::Receiver<(Vec<devices::Instrument>, Asked)>>,
    asked: Asked,
}

impl Session {
    pub(super) fn new(shared: Arc<Shared>, clock: Arc<dyn Clock>) -> Session {
        Session {
            shared,
            clock,
            scope: None,
            kind: SourceKind::Scope,
            need_firmware: None,
            coming_back: None,
            last_search: None,
            next_look: SEARCH_EVERY,
            seen: None,
            opening: Opening::default(),
            sound_failed: None,
            sound_opened: Default::default(),
            asking: None,
            usbtmc: UsbtmcWatch::default(),
        }
    }

    /// Whether a real scope is open, not the demo signal or the sound input.
    pub(super) fn has_scope(&self) -> bool {
        self.scope.is_some() && self.kind == SourceKind::Scope
    }

    /// Open or let go of a device as the settings and requests say. True when one was
    /// opened: the engine sets it up afresh.
    pub(super) fn step(&mut self, s: &Settings) -> bool {
        if self.shared.reconnect.swap(false, Ordering::Relaxed) {
            if self.kind == SourceKind::Scope {
                self.scope = None;
            }
            self.need_firmware = None;
            self.coming_back = None;
            self.last_search = None;
        }
        self.watch_usbtmc(s);
        match s.source {
            SourcePref::Demo => {
                self.need_firmware = None;
                self.demo()
            }
            SourcePref::Sound => {
                self.need_firmware = None;
                self.sound(s)
            }
            SourcePref::Scope | SourcePref::Device(_) => {
                if self.kind != SourceKind::Scope {
                    self.scope = None;
                }
                self.scope.is_none() && self.try_connect(s.source.device())
            }
            // The scope when there is one, otherwise the demo signal.
            SourcePref::Auto => !self.has_scope() && (self.try_connect(None) || self.demo()),
        }
    }

    /// Keep the list of USBTMC instruments up to date: listed again in a thread of its
    /// own when a device is plugged in or out (where the system does not say, from
    /// time to time), never asking the one open or the one the settings name.
    fn watch_usbtmc(&mut self, s: &Settings) {
        let w = &mut self.usbtmc;
        if let Some(listing) = &w.listing {
            match listing.try_recv() {
                Ok((listed, asked)) => {
                    w.asked = asked;
                    w.listing = None;
                    let mut have = self.shared.usbtmc.locked();
                    if *have != listed {
                        *have = listed;
                        drop(have);
                        self.shared.emit(Event::Devices);
                    }
                }
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => w.listing = None,
            }
            return;
        }
        let changes = usb::changes();
        let due = match (w.seen, w.when) {
            (Some(seen), _) if changes.is_some() => seen != changes,
            (Some(_), Some(when)) => self.clock.since(when) >= LOOK_ANYWAY,
            _ => true,
        };
        if !due {
            return;
        }
        (w.seen, w.when) = (Some(changes), Some(self.clock.now()));
        let mut leave: Vec<String> = self.shared.device.locked().iter().cloned().collect();
        leave.extend(s.source.device().map(str::to_string));
        let (tell, listing) = mpsc::channel();
        let (mut asked, clock) = (w.asked.clone(), self.clock.clone());
        std::thread::spawn(move || {
            let listed = devices::search_usb(&mut asked, &leave, clock);
            let _ = tell.send((listed, asked));
        });
        w.listing = Some(listing);
    }

    /// Show the demo signal. True when it was opened now.
    fn demo(&mut self) -> bool {
        // Unless there is something to say about the scope.
        if !matches!(*self.shared.status.locked(), Status::Error(_) | Status::NeedFirmware(_) | Status::Demo) {
            self.shared.set_status(Status::Demo);
        }
        if self.scope.is_some() && self.kind == SourceKind::Demo {
            return false;
        }
        let scene = self.shared.demo_scene.clone();
        self.scope = Some(Box::new(crate::demo::scope::DemoScope::new(scene, self.clock.clone())));
        self.kind = SourceKind::Demo;
        true
    }

    /// Listen to the sound input while it is shown. True when it was opened now.
    fn sound(&mut self, s: &Settings) -> bool {
        let choice = self.shared.sound_input.locked().clone();
        let mut open = self.scope.is_some() && self.kind == SourceKind::Sound;
        // Another input, or another rate: close this one and open that.
        if open && choice != self.sound_opened {
            self.scope = None;
            open = false;
            self.sound_failed = None;
        }
        // Nothing is recorded unless it is shown.
        if !s.running || !open {
            self.scope = None;
        }
        if !s.running || open {
            return false;
        }
        // Not again at once after a failure.
        if self.sound_failed.is_some_and(|t| self.clock.since(t) < SEARCH_EVERY) {
            return false;
        }
        match crate::sound::scope::SoundScope::open(&choice, self.clock.clone()) {
            Ok(sound) => {
                self.sound_opened = choice;
                self.shared.log("recording from the sound input");
                self.shared.set_status(Status::Sound);
                (self.scope, self.kind) = (Some(Box::new(sound) as Box<dyn Scope>), SourceKind::Sound);
                true
            }
            Err(e) => {
                self.shared.log(format!("sound input: {e}"));
                self.shared.set_status(Status::Error(e));
                self.sound_failed = Some(self.clock.now());
                false
            }
        }
    }

    /// The scope failed while capturing: report it, or open it once more first.
    pub(super) fn failed(&mut self, e: String) {
        if self.kind != SourceKind::Scope {
            self.shared.set_status(Status::Error(e));
            self.sound_failed = Some(self.clock.now());
            self.scope = None;
            return;
        }
        if self.opening.again(self.clock.now()) {
            self.shared.log("opening the scope again");
            self.shared.set_status(Status::Connecting);
        } else {
            self.shared.set_status(Status::Error(e));
        }
        self.lost();
    }

    /// Let the scope go, and look for it again after the usual pause.
    pub(super) fn lost(&mut self) {
        self.scope = None;
        *self.shared.device.locked() = None;
        self.last_search = Some(self.clock.now());
        self.next_look = SEARCH_EVERY;
    }

    /// Whether to look for scopes now: at the start, after the pause the last look
    /// set, and at once when a device was plugged in or out.
    fn time_to_look(&mut self) -> bool {
        let changes = usb::changes();
        let due = match self.last_search {
            None => true,
            Some(t) => self.clock.since(t) >= self.next_look || (changes.is_some() && changes != self.seen),
        };
        if due {
            self.last_search = Some(self.clock.now());
            self.seen = changes;
        }
        due
    }

    /// Look for a scope and open the first that fits `want` (any scope when `None`).
    /// True when one is ready.
    fn try_connect(&mut self, want: Option<&str>) -> bool {
        let Some((found, trouble)) = self.look(want) else { return false };
        let all = devices::registry().candidates(&found);
        let listed: Vec<devices::Found> = all.iter().map(devices::Found::from).collect();
        let changed = *self.shared.devices.locked() != listed;
        *self.shared.devices.locked() = listed;
        if changed {
            self.shared.emit(Event::Devices);
        }
        let fitting: Vec<(Candidate, Fit)> = match self.coming_back.take() {
            // Only the device that went away to come back, while it may.
            Some((back, by)) if self.clock.now() < by => {
                let again = devices::registry().reappeared(&found, &back);
                self.coming_back = Some((back, by));
                again.map(|c| (c, Fit::Yes)).into_iter().collect()
            }
            _ => all
                .into_iter()
                .map(|c| {
                    let fit = want.map_or(Fit::Yes, |w| registry::fit(w, &c));
                    (c, fit)
                })
                .filter(|(_, fit)| *fit != Fit::No)
                .collect(),
        };
        // Until a device is plugged in, unless the system does not say when.
        self.next_look = if usb::changes().is_some() { LOOK_ANYWAY } else { SEARCH_EVERY };
        if fitting.is_empty() {
            if self.coming_back.is_some() {
                self.next_look = SEARCH_EVERY;
                return false;
            }
            self.need_firmware = None;
            self.opening = Opening::default();
            let st = self.shared.status.locked().clone();
            if let Some(why) = trouble {
                // An address that does not answer, or answers as something else: asked
                // again after the usual pause, as no plug-in event says when it is back.
                self.next_look = SEARCH_EVERY;
                // That it has to be switched off and on is worth more than that it
                // still does not answer.
                if matches!(&st, Status::Error(e) if e.contains(scope::STOPPED)) {
                    return false;
                }
                if st != Status::Error(why.clone()) {
                    self.shared.log(why.clone());
                    self.shared.set_status(Status::Error(why));
                }
                return false;
            }
            // Includes errors: once the scope is gone, its last error no longer applies.
            if !matches!(st, Status::Demo | Status::Searching) {
                self.shared.set_status(Status::Searching);
            }
            return false;
        }
        self.coming_back = None;
        // Don't keep reopening the scope while its firmware is still missing.
        let override_file = self.shared.firmware.locked().clone();
        if let Some(request) = &self.need_firmware {
            self.next_look = SEARCH_EVERY;
            if matches!(firmware::load(request, override_file.as_deref()), Ok(None)) {
                return false;
            }
        }
        for (candidate, fit) in fitting {
            // One that is there and was not opened is tried again soon.
            self.next_look = SEARCH_EVERY;
            self.shared.set_status(Status::Connecting);
            self.shared.log(format!("found {} ({})", candidate.label, candidate.connection));
            let sh = self.shared.clone();
            let env = devices::env(move |l| sh.log(l), self.clock.clone());
            let opened = devices::open(candidate.clone(), env, override_file.as_deref());
            if let Ok(Got::Ready(scope)) = &opened
                && let Fit::Serial(serial) = &fit
                && scope.identity().serial != *serial
            {
                let name = registry::named(&candidate, &scope.identity().serial);
                self.shared.log(format!("{name} is not the scope asked for ({})", want.unwrap_or_default()));
                // Not opened again for it until a device is plugged in or out.
                self.next_look = LOOK_ANYWAY;
                continue;
            }
            let ready = self.take(opened, &candidate);
            self.shared.emit(Event::Devices);
            return ready;
        }
        let st = self.shared.status.locked().clone();
        if matches!(st, Status::Connecting) {
            self.shared.set_status(Status::Searching);
        }
        false
    }

    /// What is there to open, when it is time to look. An address on the network or
    /// a serial line is asked what it is in a thread of its own, as that can take
    /// seconds: meanwhile the status says it is being connected to, and quitting or
    /// choosing another source does not wait for it.
    fn look(&mut self, want: Option<&str>) -> Option<Looked> {
        let Some(address) = want.filter(|w| registry::address(w).is_some()) else {
            self.asking = None;
            return self.time_to_look().then(|| devices::search(want, self.clock.clone()));
        };
        if let Some((asked, answer)) = &self.asking
            && asked == address
        {
            return match answer.try_recv() {
                Ok(found) => {
                    self.asking = None;
                    // The next question after the usual pause from now.
                    self.last_search = Some(self.clock.now());
                    Some(found)
                }
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.asking = None;
                    None
                }
            };
        }
        // Another address is wanted now: the old question is left to end alone.
        self.asking = None;
        if !self.time_to_look() {
            return None;
        }
        let st = self.shared.status.locked().clone();
        if !matches!(st, Status::Error(_) | Status::Connecting) {
            self.shared.log(format!("asking {address} what it is"));
            self.shared.set_status(Status::Connecting);
        }
        let (tell, answer) = mpsc::channel();
        let (wanted, clock) = (address.to_string(), self.clock.clone());
        std::thread::spawn(move || {
            let _ = tell.send(devices::search(Some(&wanted), clock));
        });
        self.asking = Some((address.to_string(), answer));
        None
    }

    /// Take what opening came to. True when the scope is ready.
    fn take(&mut self, opened: Result<Got, String>, candidate: &Candidate) -> bool {
        match opened {
            Ok(Got::Ready(mut scope)) => {
                let id = scope.identity();
                let mut info = format!("{} · {}", id.model, id.serial);
                if !id.hardware.is_empty() {
                    info = format!("{info} · board {}", id.hardware);
                }
                let name = registry::named(candidate, &id.serial);
                self.shared.log(format!("ready: {info} ({name})"));
                self.shared.set_status(Status::Connected(info));
                *self.shared.device.locked() = Some(name);
                let own = scope.calibration().is_some_and(|c| c.own_values());
                self.shared.own_calibration.store(own, Ordering::Relaxed);
                self.shared.untried.store(scope.untried(), Ordering::Relaxed);
                self.opening.opened = Some(self.clock.now());
                (self.scope, self.kind) = (Some(scope), SourceKind::Scope);
                self.need_firmware = None;
                true
            }
            Ok(Got::NeedFirmware(request)) => {
                self.shared
                    .log(format!("{} needs {}, which has not been downloaded yet", candidate.label, request.name));
                self.shared.set_status(Status::NeedFirmware(request.clone()));
                self.need_firmware = Some(request);
                false
            }
            Ok(Got::Reconnect(back, within)) => {
                self.shared.log(format!("{} restarts: waiting for it to come back", candidate.label));
                self.coming_back = Some((back, self.clock.now() + within));
                false
            }
            Err(e) => {
                self.shared.log(format!("connect failed: {e}"));
                self.opening.opened = None;
                if !self.opening.again(self.clock.now()) {
                    self.shared.set_status(Status::Error(e));
                }
                self.need_firmware = None;
                false
            }
        }
    }

    /// Carry out a request for self-calibration. True if there was one: the engine
    /// then sets the scope up afresh, and nothing collected before still holds.
    pub(super) fn calibrate(&mut self) -> bool {
        let wanted = self.shared.calibration.locked().clone();
        if !matches!(wanted, CalState::Start | CalState::Gain(..) | CalState::Reset) {
            return false;
        }
        let shared = self.shared.clone();
        let mut progress = |done: f32| keep_calibrating(&shared, done);
        let scope = self.scope.as_mut().filter(|_| self.kind == SourceKind::Scope);
        let result = match scope.map(|s| s.calibration()) {
            None => Err("no scope is connected".to_string()),
            Some(None) => Err("this scope does not calibrate itself".to_string()),
            Some(Some(cal)) => {
                let result = match wanted {
                    CalState::Reset => cal.forget().map(|_| "The factory values are in use again.".to_string()),
                    CalState::Gain(c, volts) => {
                        *self.shared.calibration.locked() = CalState::Running(0.0);
                        self.shared.log(format!("setting the amplification of CH{} from {volts} V", c + 1));
                        cal.gain(c, volts, &mut progress).map(|done| {
                            details(&shared, &done);
                            format!(
                                "CH{} set from {volts} V: the ranges were up to {:.1} % off, and are now within \
                                 {:.1} %. Run the self-calibration again for the zero line of these ranges.",
                                c + 1,
                                done.before,
                                done.after
                            )
                        })
                    }
                    _ => {
                        *self.shared.calibration.locked() = CalState::Running(0.0);
                        self.shared.log("calibrating");
                        cal.zero(&mut progress).map(|done| {
                            details(&shared, &done);
                            format!(
                                "Calibrated. The zero line was up to {:.1} counts off with the factory values, and \
                                 is now within {:.1} (25 counts are one division).",
                                done.before, done.after
                            )
                        })
                    }
                };
                self.shared.own_calibration.store(cal.own_values(), Ordering::Relaxed);
                result.map_err(text)
            }
        };
        let mut state = self.shared.calibration.locked();
        // Unless it was cancelled.
        if matches!(*state, CalState::Start | CalState::Gain(..) | CalState::Reset | CalState::Running(_)) {
            *state = match result {
                Ok(text) => CalState::Done(text),
                Err(e) => CalState::Failed(e),
            };
            self.shared.log(format!("calibration: {:?}", *state));
        } else {
            self.shared.log("calibration cancelled");
        }
        let now = state.clone();
        drop(state);
        self.shared.emit(Event::Calibration(now));
        true
    }
}

/// The lines a calibration gives about what it set, into the log.
fn details(shared: &Shared, done: &Calibrated) {
    for line in &done.details {
        shared.log(line.clone());
    }
}

/// Show how far a calibration is. False once it is to stop.
fn keep_calibrating(shared: &Shared, done: f32) -> bool {
    let mut state = shared.calibration.locked();
    let going = matches!(*state, CalState::Running(_)) && !shared.quit.load(Ordering::Relaxed);
    if going {
        *state = CalState::Running(done);
        drop(state);
        shared.emit(Event::Calibration(CalState::Running(done)));
    }
    going
}

/// A device's error as the log and the status show it.
pub(super) fn text(e: scope::Error) -> String {
    devices::text(e)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tries_opening_again_before_reporting() {
        let start = Instant::now();
        let mut o = Opening::default();
        assert_eq!([o.again(start), o.again(start), o.again(start)], [true, true, false]);
        // The next round counts anew, also for a failure just after opening.
        o.opened = Some(start);
        assert!(o.again(start + Duration::from_secs(1)));
        // A scope that has worked for a while and then fails is reported at once.
        o.opened = Some(start);
        assert!(!o.again(start + Duration::from_secs(60)));
        assert!(o.again(start + Duration::from_secs(61)));
    }

    /// The capture thread asked for an address on the network: the mock SCPI scope
    /// served on this computer.
    #[test]
    fn a_scope_on_the_network_is_found_at_its_address_and_captures() {
        use ownoscope_instruments::mock_scpi::server::{MockScpiScope, Options};
        let mock = MockScpiScope::start(Options::default()).unwrap();
        let want = format!("scpi:tcp:127.0.0.1:{}", mock.tcp);
        let s = Settings { source: SourcePref::parse(&want).unwrap(), ..Settings::default() };
        let shared = Shared::new(s, None);
        let mut r = Runner::new(shared.clone());
        let start = Instant::now();
        while shared.frames.load(Ordering::Relaxed) < 3 && start.elapsed() < Duration::from_secs(20) {
            r.step();
        }
        assert!(shared.frames.load(Ordering::Relaxed) >= 3, "status {:?}", shared.status.locked());
        assert_eq!(shared.device.locked().clone(), Some(want));
        assert!(mock.captures() >= 3);
        // And stays open.
        let more = Instant::now();
        while more.elapsed() < Duration::from_secs(1) {
            r.step();
        }
        assert!(matches!(*shared.status.locked(), Status::Connected(_)), "{:?}", shared.log.locked());

        // An address where nothing answers is said so.
        let s = Settings { source: SourcePref::parse("scpi:tcp:127.0.0.1:1").unwrap(), ..Settings::default() };
        let shared = Shared::new(s, None);
        let mut r = Runner::new(shared.clone());
        // The capture thread does not wait for the answer.
        let asked = Instant::now();
        r.step();
        assert_eq!(*shared.status.locked(), Status::Connecting);
        assert!(asked.elapsed() < Duration::from_secs(1));
        while !matches!(*shared.status.locked(), Status::Error(_)) && asked.elapsed() < Duration::from_secs(10) {
            r.step();
        }
        let status = shared.status.locked().clone();
        assert!(
            matches!(&status, Status::Error(e) if e.contains("127.0.0.1:1") && e.contains("refused")),
            "{status:?}"
        );
    }

    /// The SDS1104X-E's driver under the capture thread: its probe factors come into the
    /// settings, a change goes to it, and a hang is said until it answers again.
    #[test]
    fn an_sds1104xe_is_captured_and_its_hang_stays_on_the_screen() {
        use ownoscope_instruments::clock::System;
        use ownoscope_instruments::sds1104xe::fake::{FakeScope, Trouble};
        let fake = FakeScope::new(Arc::new(System));
        let port = fake.serve("127.0.0.1", 0).unwrap();
        let want = format!("scpi:tcp:127.0.0.1:{port}");
        let mut s = Settings { source: SourcePref::parse(&want).unwrap(), ..Settings::default() };
        s.ch[0].bandwidth_limit = true;
        let shared = Shared::new(s, None);
        *shared.fetch_pause.locked() = Duration::from_millis(50);
        let mut r = Runner::new(shared.clone());
        let mut until = |what: &str, done: &dyn Fn() -> bool| {
            let start = Instant::now();
            while !done() {
                assert!(start.elapsed() < Duration::from_secs(60), "{what}: {:?}", shared.status.locked());
                r.step();
            }
        };
        until("captures", &|| shared.frames.load(Ordering::Relaxed) >= 2);
        let now = *shared.settings.locked();
        assert_eq!((now.channels(), now.ch[0].probe, now.ch[3].probe), (4, 10.0, 1.0));
        assert!(fake.with(|s| s.inputs[0].limited && s.inputs[0].probe == 10.0));

        let stopped = || matches!(&*shared.status.locked(), Status::Error(e) if e.contains(scope::STOPPED));
        fake.trouble(Trouble::Hang(1));
        until("the hang", &stopped);
        // Other words do not take its place while it keeps silent.
        let start = Instant::now();
        until("silence", &|| {
            assert!(stopped() || start.elapsed() < Duration::from_millis(1), "{:?}", shared.status.locked());
            start.elapsed() > Duration::from_secs(8)
        });
        fake.power_cycle();
        let before = shared.frames.load(Ordering::Relaxed);
        until("working again", &|| shared.frames.load(Ordering::Relaxed) > before);
    }
}
