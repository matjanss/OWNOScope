//! The engine: capturing from whatever the session has opened. Triggered captures,
//! roll mode, reading without gaps and recording, through the `Scope` interface;
//! the software trigger, frames, averaging and feeding the stores. It does not know
//! how the scope was found or which make it is: the demo signal and the sound input
//! are devices too (`demo::scope`, `sound::scope`).

use super::*;
use crate::settings::MAX_CHANNELS;
use ownoscope_instruments::lock::Locked;
use ownoscope_instruments::scope::{Acquisition, Error, Event, PortOut, Samples, Scope, Setup};
use session::text;

mod feed;
mod frames;
mod record;
#[cfg(test)]
mod tests;

/// What decides the samples roll mode collects: the timebase, and for each channel
/// whether it is on, its range, coupling and position. A change begins a new trace;
/// anything else leaves the collected samples as they are.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct RollKey {
    pub(super) tdiv: f64,
    pub(super) peak: bool,
    pub(super) ch: [(bool, f64, Coupling, f64); MAX_CHANNELS],
}

impl RollKey {
    pub(super) fn of(s: &Settings) -> Self {
        let ch = s.ch.map(|c| (c.on, c.volts_per_div, c.coupling, c.hardware_offset_div()));
        RollKey { tdiv: s.tdiv(), peak: s.peak(), ch }
    }
}

/// A trace being collected in roll mode.
pub(super) struct Roll {
    pub(super) key: RollKey,
    pub(super) started: Instant,
    /// What the triggering below was set up for.
    pub(super) watching: Option<(TriggerSettings, f64, Option<softtrig::Condition>)>,
    /// Earliest time, in seconds since the start, a trigger may happen at.
    pub(super) armed: f64,
    /// When a software trigger's condition was complete, while the screen right of
    /// that moment fills.
    pub(super) pending: Option<f64>,
    /// A capture is being shown in Normal mode: the moving trace stays away.
    pub(super) holding: bool,
}

impl Roll {
    pub(super) fn new(s: &Settings, now: Instant) -> Self {
        Roll { key: RollKey::of(s), started: now, watching: None, armed: 0.0, pending: None, holding: false }
    }

    /// Samples taken since the trace began, and for how long that has been, at `now`.
    pub(super) fn progress(&self, s: &Settings, now: Instant) -> (u64, f64) {
        let seconds = now.saturating_duration_since(self.started).as_secs_f64();
        ((seconds * s.sample_rate()) as u64, seconds)
    }
}

/// Times of samples are the computer's, and jitter by less than this.
pub(super) const SAME_MOMENT: f64 = 0.1;

/// How long to wait between two looks at a rolling trace.
pub(super) fn roll_pause(s: &Settings) -> Duration {
    Duration::from_secs_f64((1.0 / s.sample_rate()).clamp(0.04, 0.2))
}

/// A recording of every sample, as the capture thread keeps it.
pub(super) struct Taping {
    recording: stream::Recording,
    /// A change of this ends the recording.
    key: RollKey,
    /// The settings it began with.
    settings: Settings,
    /// The device it comes from.
    source: SourceKind,
    /// Samples the device has counted so far.
    made: u64,
    /// The scope's newest samples, for the screen; emptied at a gap.
    newest: [Vec<i16>; MAX_CHANNELS],
    /// The same from a converter of more than 8 bits (the sound input), which a byte
    /// cannot hold: as values. The timeline is not fed from it until run 107.
    wide: Option<[Vec<f32>; MAX_CHANNELS]>,
    /// Most samples per channel, when a length was asked for.
    limit: Option<u64>,
    /// When the screen was last given a trace.
    shown: Option<Instant>,
}

pub(super) struct Engine {
    pub(super) shared: Arc<Shared>,
    /// What time and pauses go by: the system's, or a test's.
    pub(super) clock: Arc<dyn Clock>,
    /// What the device the session opened is.
    pub(super) source: SourceKind,
    /// The settings generation the scope was last set up for; 0 to set it up afresh.
    pub(super) scope_gen: u64,
    pub(super) seq: u64,
    pub(super) averager: Averager,
    /// Settings generation the average was collected with.
    pub(super) averaged: u64,
    /// A forced capture has been asked for and not delivered yet.
    pub(super) forcing: bool,
    /// Where the next capture lies among samples read without gaps: its first one was
    /// so many before the newest.
    pub(super) back: usize,
    /// Whole samples `make_frame` moved the capture by, to line it up for the average.
    pub(super) shifted: isize,
    /// The scope still has to be told about it.
    pub(super) send_force: bool,
    /// The scope was told of a force that is no longer wanted.
    pub(super) cancel_force: bool,
    /// The level last asked of the multi port.
    pub(super) port_high: bool,
    /// The rolling trace, at timebases that have one.
    pub(super) roll: Option<Roll>,
    /// When the mask test last made a sound.
    pub(super) beeped: Option<Instant>,
    /// The recording being written.
    pub(super) taping: Option<Box<Taping>>,
    /// The settings the scope refused (their generation), and the status to give back
    /// once it takes some.
    refused: Option<(u64, Status)>,
    /// A recording failed in a way that means the scope is to be opened again.
    pub(super) scope_failed: bool,
    /// Reading without gaps, for the scrollback.
    pub(super) live: Option<Box<live::Live>>,
}

/// A channel's samples as the scope gave them, as values at the probe tip: the
/// samples' own scale, then the probe, the current display and the inversion.
/// The rate a capture was taken at, as the scope says; the one asked for where it
/// does not say. Time on screen and every reading go by it: a scope may round the rate
/// asked for to one of its own.
pub(super) fn taken(s: &Settings, rate: f64) -> f64 {
    if rate.is_finite() && rate > 0.0 { rate } else { s.sample_rate() }
}

pub(super) fn values(s: &Settings, channels: &[Option<Samples>]) -> [Option<Vec<f32>>; MAX_CHANNELS] {
    std::array::from_fn(|c| {
        let d = channels.get(c)?.as_ref()?;
        let scale = s.ch[c].sign() * s.ch[c].scale();
        Some(d.raw.iter().map(|&x| ((x as f64 * d.volts_per_step + d.volts_at_zero) * scale) as f32).collect())
    })
}

/// A channel's samples as converter readings, which the timeline keeps: as the scope gave
/// them when its converter has eight bits (clamped, not cut: a wider code must never wrap
/// round to the other side of the screen), and made from the values at the probe tip for a
/// wider one, with `Settings::counts_per_div` to a division, so that its finer steps stay.
pub(super) fn counts(s: &Settings, channels: &[Option<Samples>]) -> [Option<Vec<i16>>; MAX_CHANNELS] {
    if s.limits.bits() <= 8 {
        return std::array::from_fn(|c| {
            Some(channels.get(c)?.as_ref()?.raw.iter().map(|&x| x.clamp(i8::MIN as i16, i8::MAX as i16)).collect())
        });
    }
    let per_div = s.counts_per_div();
    std::array::from_fn(|c| {
        let d = channels.get(c)?.as_ref()?;
        let scale = s.ch[c].sign() * s.ch[c].scale();
        Some(
            d.raw
                .iter()
                .map(|&x| s.ch[c].counts_at((x as f64 * d.volts_per_step + d.volts_at_zero) * scale, per_div))
                .collect(),
        )
    })
}

impl Engine {
    pub(super) fn new(shared: Arc<Shared>, clock: Arc<dyn Clock>) -> Engine {
        Engine {
            shared,
            clock,
            source: SourceKind::Scope,
            scope_gen: 0,
            seq: 0,
            averager: Averager::default(),
            averaged: 0,
            forcing: false,
            back: 0,
            shifted: 0,
            send_force: false,
            cancel_force: false,
            port_high: false,
            roll: None,
            beeped: None,
            taping: None,
            refused: None,
            scope_failed: false,
            live: None,
        }
    }

    /// The beginning of a step: the settings to work with, and their generation.
    pub(super) fn prepare(&mut self) -> (Settings, u64) {
        // A row of the log ends in time also when no capture arrives.
        if self.shared.log_running.load(Ordering::Relaxed)
            && let Some(log) = self.shared.logger.locked().as_mut()
        {
            log.tick(self.clock.unix());
        }
        // A force request first: whoever sends it has stored the settings before.
        if self.shared.force.swap(false, Ordering::Acquire) {
            self.forcing = true;
            self.send_force = true;
        }
        // Counter first: if the settings change in between, they are applied again next round.
        let generation = self.shared.generation.load(Ordering::Acquire);
        let s = *self.shared.settings.locked();
        if self.averaged != generation {
            self.averager.reset();
            self.averaged = generation;
        }
        // Auto mode captures by itself, and a stopped scope captures nothing.
        if !s.running || s.trigger.mode == TrigMode::Auto {
            self.cancel_force |= std::mem::take(&mut self.forcing);
        }
        (s, generation)
    }

    /// The session has opened a device: it is set up afresh.
    pub(super) fn opened(&mut self, source: SourceKind) {
        (self.scope_gen, self.roll, self.port_high, self.source) = (0, None, false, source);
        self.refused = None;
    }

    /// The session has had the whole scope (a calibration): it is set up afresh, and
    /// nothing collected before still holds.
    pub(super) fn interrupted(&mut self) {
        (self.scope_gen, self.roll, self.live) = (0, None, None);
        self.averager.reset();
    }

    /// Put out the level asked of the multi port, where it is the program's to set.
    pub(super) fn port_level(&mut self, scope: &mut dyn Scope, s: &Settings) {
        if s.multi == MultiOut::Trigger || s.trigger.external {
            return;
        }
        if let Some(port) = scope.multi_port() {
            self.port_high = self.shared.multi_high.load(Ordering::Relaxed);
            if let Err(e) = port.output(PortOut::Level(self.port_high)) {
                // The next capture fails too, and says why.
                self.shared.log(format!("multi port: {e}"));
            }
        }
    }

    /// True while there is nothing to capture: stopped, or the mask test holds a
    /// capture the window has not seen yet.
    pub(super) fn idle(&mut self, s: &Settings) -> bool {
        // A trace that was stopped or left cannot be taken up again.
        if !s.running || !s.roll() {
            self.roll = None;
        }
        if !s.running {
            self.charge(Charge::pause);
            if self.live.take().is_some() {
                self.scope_gen = 0;
            }
            self.shared.timeline.locked().cut();
        }
        // The mask test stopped on a capture: nothing more until the window has seen it.
        if s.running && self.shared.mask.locked().halted.is_some() {
            self.shared.emit(api::Event::MaskHalted);
            self.clock.sleep(Duration::from_millis(10));
            return true;
        }
        if !s.running {
            self.shared.waiting.store(false, Ordering::Relaxed);
            self.clock.sleep(Duration::from_millis(30));
            return true;
        }
        false
    }

    /// Whether to read without gaps now. Leaving it, the scope is set up afresh.
    pub(super) fn live_wanted(&mut self, s: &Settings, scope: &dyn Scope) -> bool {
        let live = self.shared.gapless() && live::can(s, scope.capabilities());
        if !live
            && self.shared.declog_on.load(Ordering::Relaxed)
            && let Some(log) = self.shared.declog.locked().as_mut()
        {
            log.note = "the signal cannot be read without gaps here: choose a timebase of 5 ms/div or slower, \
                        or a device that streams"
                .into();
        }
        if !live && self.live.take().is_some() {
            (self.scope_gen, self.roll) = (0, None);
        }
        live
    }

    /// Capture from the scope. An error is the scope's: the session lets it go.
    pub(super) fn capture(
        &mut self,
        scope: &mut (dyn Scope + 'static),
        s: &Settings,
        generation: u64,
        live: bool,
    ) -> Result<(), String> {
        // What was changed on the scope itself, once it has what was asked of it.
        if self.scope_gen == generation
            && let Some(got) = scope.refresh().map_err(text).inspect_err(|e| self.shared.log(format!("error: {e}")))?
        {
            self.shared.take_setup(&got);
            return Ok(());
        }
        let done = match live {
            true => self.live_step(s, generation, scope),
            false => self.scope_step(scope, s, generation),
        };
        if let Err(e) = &done {
            self.shared.log(format!("error: {e}"));
            self.charge(Charge::pause);
        }
        done
    }

    /// Set the scope up and start it.
    pub(super) fn set_up(
        &mut self,
        scope: &mut dyn Scope,
        s: &Settings,
        setup: &Setup,
        how: Acquisition,
    ) -> Result<(), Error> {
        if let Some(port) = scope.multi_port() {
            let out = match s.multi {
                MultiOut::Trigger => PortOut::Trigger,
                // As it is: only `port_level` changes it.
                MultiOut::PassFail | MultiOut::Level => PortOut::Level(self.port_high),
            };
            port.output(out)?;
        }
        scope.apply(setup)?;
        scope.start(how)
    }

    fn refuse(&mut self, generation: u64, why: String) {
        self.shared.log(format!("not possible on this scope: {why}"));
        let before = match self.refused.take() {
            Some((_, before)) => before,
            None => self.shared.status.locked().clone(),
        };
        self.refused = Some((generation, before));
        self.shared.set_status(Status::Error(why));
        self.scope_gen = 0;
    }

    pub(super) fn scope_roll_step(
        &mut self,
        scope: &mut dyn Scope,
        s: &Settings,
        generation: u64,
    ) -> Result<(), String> {
        // Setting the scope up again would disturb the trace: only when it has to be.
        let key = RollKey::of(s);
        if self.scope_gen == 0 || self.roll.as_ref().is_none_or(|r| r.key != key) {
            self.set_up(scope, s, &crate::setup::setup(s), Acquisition::Roll).map_err(text)?;
            // From when `start` returned, as the scope's own count of the trace.
            self.roll = Some(Roll::new(s, self.clock.now()));
        }
        self.scope_gen = generation;
        // The scope hands out the samples of the trace that it still holds.
        let Event::Chunk(chunk) = scope.poll(Duration::from_millis(10)).map_err(text)? else {
            self.clock.sleep(Duration::from_millis(10));
            return Ok(());
        };
        let ch = values(s, &chunk.channels);
        // The last sample is the one just taken.
        let (_, now) = self.roll.as_ref().unwrap().progress(s, self.clock.now());
        if let Some(f) = self.roll_frame(s, taken(s, chunk.sample_rate), ch, now, self.source) {
            self.publish(f);
        }
        self.clock.sleep(roll_pause(s));
        Ok(())
    }

    pub(super) fn scope_step(&mut self, scope: &mut dyn Scope, s: &Settings, generation: u64) -> Result<(), String> {
        if std::mem::take(&mut self.cancel_force) {
            scope.cancel_force();
        }
        scope.set_fetch_pause(*self.shared.fetch_pause.locked());
        let record = self.shared.record_length.load(Ordering::Relaxed);
        if record != scope.capabilities().record && scope.capabilities().records.contains(&record) {
            scope.set_record(record);
            // The settings go by it, and the scope is set up again.
            self.shared.on_scope(scope);
            return Ok(());
        }
        // A scope without roll mode is captured as at any other timebase.
        if s.roll() && scope.capabilities().roll.is_some() {
            return self.scope_roll_step(scope, s, generation);
        }
        if self.refused.as_ref().is_some_and(|(refused, _)| *refused == generation) {
            self.clock.sleep(Duration::from_millis(50));
            return Ok(());
        }
        if self.scope_gen != generation {
            let mut wanted = *s;
            // One capture and no more would leave the software trigger with one to
            // look at.
            if wanted.trigger.mode == TrigMode::Single && self.shared.soft.locked().condition.is_some() {
                wanted.trigger.mode = TrigMode::Normal;
            }
            // A force not handed out yet is asked for again after it (the driver's).
            match self.set_up(scope, &wanted, &crate::setup::setup(&wanted), Acquisition::Triggered) {
                // The scope has not got what was asked: say so and wait for another
                // setting, rather than opening it again and again.
                Err(Error::Unsupported(why)) => {
                    self.refuse(generation, why);
                    return Ok(());
                }
                done => done.map_err(text)?,
            }
            if let Some((_, before)) = self.refused.take() {
                self.shared.set_status(before);
            }
            self.scope_gen = generation;
        }
        let normal = s.trigger.mode != TrigMode::Auto;
        if normal && self.forcing && std::mem::take(&mut self.send_force) {
            scope.force_trigger().map_err(text)?;
        }
        // Normal and Single: a finished, triggered capture, or the forced one.
        let Event::Capture(capture) = scope.poll(Duration::from_millis(10)).map_err(text)? else {
            if normal {
                self.shared.waiting.store(true, Ordering::Relaxed);
            }
            self.clock.sleep(Duration::from_millis(10));
            return Ok(());
        };
        // Which channel triggered, or whether the multi port did, only the scope knows.
        let by_scope = s.trigger.external || s.alternating() || s.trigger.kind == TrigKind::Video;
        let seen = capture
            .triggered
            .filter(|_| by_scope)
            .map(|t| t.iter().enumerate().fold(0, |bits, (c, &on)| bits | (on as u32) << c));
        let ch = values(s, &capture.channels);
        let hw_freq = std::array::from_fn(|c| capture.frequency.get(c).copied().flatten());
        match self.make_frame(s, taken(s, capture.sample_rate), ch, capture.trigger_at, self.source, seen) {
            Some(mut f) => {
                f.hw_freq = hw_freq;
                self.shared.waiting.store(false, Ordering::Relaxed);
                self.publish(f);
            }
            None => self.shared.waiting.store(true, Ordering::Relaxed),
        }
        // ~40 frames per second at most.
        self.clock.sleep(Duration::from_millis(15));
        Ok(())
    }
}
