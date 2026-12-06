//! The session: having a scope, or the demo signal or the sound input in its place
//! (`SourcePref`). It looks for a scope, opens it through its driver (with
//! the FPGA image and the calibration kept for it), keeps the status, carries out
//! calibration requests and lets the scope go when it fails. While the engine
//! captures it does nothing, unless something goes wrong or a request needs the whole
//! scope.

use super::*;
use ownoscope_instruments::driver::{DeviceStore, Env, FolderStore, Opening as Opened};
use ownoscope_instruments::owon_vds::{device, firmware as images};
use ownoscope_instruments::scope::{self, Calibrated, Scope};

/// How often in a row opening the scope is tried again before its error is shown.
/// Straight after another program used the scope, the first try can fail while the
/// system takes it back.
const OPEN_AGAIN: u8 = 2;
/// A failure this soon after opening still belongs to opening.
const JUST_OPENED: Duration = Duration::from_secs(3);
/// Between two looks for a scope.
const SEARCH_EVERY: Duration = Duration::from_millis(1500);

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

/// What opening came to.
enum Got {
    Ready(Box<dyn Scope>),
    /// The FPGA image of this board generation has not been downloaded: the scope is
    /// let go of, and opened again once it is there.
    NeedFirmware(u32),
}

pub(super) struct Session {
    shared: Arc<Shared>,
    ctx: egui::Context,
    clock: Arc<dyn Clock>,
    /// The device that is open: the scope, the demo signal or the sound input.
    pub(super) scope: Option<Box<dyn Scope>>,
    /// Which of them it is.
    pub(super) kind: SourceKind,
    /// Waiting for the FPGA image of this board generation.
    pub(super) need_firmware: Option<u32>,
    last_search: Option<Instant>,
    opening: Opening,
    /// When the sound input last failed to start.
    sound_failed: Option<Instant>,
}

impl Session {
    pub(super) fn new(shared: Arc<Shared>, ctx: egui::Context, clock: Arc<dyn Clock>) -> Session {
        Session {
            shared,
            ctx,
            clock,
            scope: None,
            kind: SourceKind::Scope,
            need_firmware: None,
            last_search: None,
            opening: Opening::default(),
            sound_failed: None,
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
            self.last_search = None;
        }
        match s.source {
            SourcePref::Demo => {
                self.need_firmware = None;
                self.demo()
            }
            SourcePref::Sound => {
                self.need_firmware = None;
                self.sound(s)
            }
            SourcePref::Scope => {
                if self.kind != SourceKind::Scope {
                    self.scope = None;
                }
                self.scope.is_none() && self.try_connect()
            }
            // The scope when there is one, otherwise the demo signal.
            SourcePref::Auto => !self.has_scope() && (self.try_connect() || self.demo()),
        }
    }

    /// Show the demo signal. True when it was opened now.
    fn demo(&mut self) -> bool {
        // Unless there is something to say about the scope.
        if !matches!(*self.shared.status.lock().unwrap(), Status::Error(_) | Status::NeedFirmware(_) | Status::Demo) {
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
        let open = self.scope.is_some() && self.kind == SourceKind::Sound;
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
        match crate::sound::scope::SoundScope::open(self.clock.clone()) {
            Ok(sound) => {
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
        self.last_search = Some(self.clock.now());
    }

    fn try_connect(&mut self) -> bool {
        if self.last_search.is_some_and(|t| self.clock.since(t) < SEARCH_EVERY) {
            return false;
        }
        self.last_search = Some(self.clock.now());
        let Some(found) = vds1022::find() else {
            self.need_firmware = None;
            self.opening = Opening::default();
            let st = self.shared.status.lock().unwrap().clone();
            // Includes errors: once the scope is gone, its last error no longer applies.
            if !matches!(st, Status::Demo | Status::Searching) {
                self.shared.set_status(Status::Searching);
            }
            return false;
        };
        // Don't keep reopening the scope while its firmware is still missing.
        let override_file = self.shared.firmware.lock().unwrap().clone();
        if let Some(g) = self.need_firmware
            && matches!(firmware::load(g, override_file.as_deref()), Ok(None))
        {
            return false;
        }
        self.shared.set_status(Status::Connecting);
        self.shared.log("found a VDS1022 on USB");
        let link = usb::Link::open(found).map(|l| Box::new(l) as Box<dyn ownoscope_instruments::link::Link>);
        let opened = link.and_then(|link| self.open(link, override_file.as_deref()));
        let ready = self.take(opened);
        redraw(&self.ctx);
        ready
    }

    /// Open the scope on this link, uploading its FPGA image if it has to be.
    fn open(
        &self,
        link: Box<dyn ownoscope_instruments::link::Link>,
        override_file: Option<&Path>,
    ) -> Result<Got, String> {
        let sh = self.shared.clone();
        let env = Env { log: Box::new(move |l| sh.log(l)), store: store(), clock: self.clock.clone() };
        let ready = |opened: Opened| match opened {
            Opened::Ready(scope) => Ok(Got::Ready(scope)),
            other => Err(format!("the scope could not be started ({other:?})")),
        };
        match device::open_link(link, env).map_err(text)? {
            Opened::NeedsFirmware(request, resume) => {
                let generation = images::images()
                    .iter()
                    .find(|i| i.name == request.name)
                    .map(|i| i.generation)
                    .ok_or_else(|| format!("no FPGA firmware known by the name {}", request.name))?;
                // Without the image the scope is let go of (`resume` with it).
                let Some(bitstream) = firmware::load(generation, override_file)? else {
                    return Ok(Got::NeedFirmware(generation));
                };
                ready(resume(bitstream.data).map_err(text)?)
            }
            opened => ready(opened),
        }
    }

    /// Take what opening came to. True when the scope is ready.
    fn take(&mut self, opened: Result<Got, String>) -> bool {
        match opened {
            Ok(Got::Ready(mut scope)) => {
                let id = scope.identity();
                let info = format!("VDS1022 · {} · board {}", id.serial, id.hardware);
                self.shared.log(format!("ready: {info}"));
                self.shared.set_status(Status::Connected(info));
                let own = scope.calibration().is_some_and(|c| c.own_values());
                self.shared.own_calibration.store(own, Ordering::Relaxed);
                self.opening.opened = Some(self.clock.now());
                (self.scope, self.kind) = (Some(scope), SourceKind::Scope);
                self.need_firmware = None;
                true
            }
            Ok(Got::NeedFirmware(g)) => {
                self.shared.log(format!("the FPGA firmware for board generation {g} has not been downloaded yet"));
                self.shared.set_status(Status::NeedFirmware(g));
                self.need_firmware = Some(g);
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
        let wanted = self.shared.calibration.lock().unwrap().clone();
        if !matches!(wanted, CalState::Start | CalState::Gain(..) | CalState::Reset) {
            return false;
        }
        let (shared, ctx) = (self.shared.clone(), self.ctx.clone());
        let mut progress = |done: f32| keep_calibrating(&shared, &ctx, done);
        let scope = self.scope.as_mut().filter(|_| self.kind == SourceKind::Scope);
        let result = match scope.map(|s| s.calibration()) {
            None => Err("no scope is connected".to_string()),
            Some(None) => Err("this scope does not calibrate itself".to_string()),
            Some(Some(cal)) => {
                let result = match wanted {
                    CalState::Reset => cal.forget().map(|_| "The factory values are in use again.".to_string()),
                    CalState::Gain(c, volts) => {
                        *self.shared.calibration.lock().unwrap() = CalState::Running(0.0);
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
                        *self.shared.calibration.lock().unwrap() = CalState::Running(0.0);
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
        let mut state = self.shared.calibration.lock().unwrap();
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
        drop(state);
        redraw(&self.ctx);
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
fn keep_calibrating(shared: &Shared, ctx: &egui::Context, done: f32) -> bool {
    let mut state = shared.calibration.lock().unwrap();
    let going = matches!(*state, CalState::Running(_)) && !shared.quit.load(Ordering::Relaxed);
    if going {
        *state = CalState::Running(done);
        redraw(ctx);
    }
    going
}

/// A device's error as the log and the status show it.
pub(super) fn text(e: scope::Error) -> String {
    e.to_string()
}

/// Where the scope's own files are kept: beside the settings, under the names they
/// have always had.
fn store() -> Box<dyn DeviceStore> {
    match calibration::folder() {
        Some(folder) => Box::new(FolderStore { folder }),
        None => Box::new(NoFolder),
    }
}

/// Where there is no folder for the user's files: nothing is kept.
struct NoFolder;

impl DeviceStore for NoFolder {
    fn read(&self, _: &str) -> scope::Result<Option<Vec<u8>>> {
        Ok(None)
    }

    fn write(&mut self, _: &str, _: &[u8]) -> scope::Result<()> {
        Err(scope::Error::Failed("no folder to keep the calibration in".into()))
    }

    fn remove(&mut self, _: &str) -> scope::Result<()> {
        Ok(())
    }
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
}
