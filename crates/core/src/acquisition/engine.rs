//! The engine: capturing from whatever the session has opened. Triggered captures,
//! roll mode, reading without gaps and recording, through the `Scope` interface;
//! the software trigger, frames, averaging and feeding the stores. It does not know
//! how the scope was found or which make it is: the demo signal and the sound input
//! are devices too (`demo::scope`, `sound::scope`).

use super::*;
use crate::settings::MAX_CHANNELS;
use ownoscope_instruments::scope::{Acquisition, Error, Event, PortOut, Samples, Scope, Setup};
use session::text;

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
    newest: [Vec<i8>; MAX_CHANNELS],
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

/// A channel's samples as the scope gave them, as converter counts (the VDS1022's
/// eight bits, which the timeline keeps).
pub(super) fn counts(channels: &[Option<Samples>]) -> [Option<Vec<i8>>; MAX_CHANNELS] {
    std::array::from_fn(|c| Some(channels.get(c)?.as_ref()?.raw.iter().map(|&x| x as i8).collect()))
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
            && let Some(log) = self.shared.logger.lock().unwrap().as_mut()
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
        let s = *self.shared.settings.lock().unwrap();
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
            self.shared.timeline.lock().unwrap().cut();
        }
        // The mask test stopped on a capture: nothing more until the window has seen it.
        if s.running && self.shared.mask.lock().unwrap().halted.is_some() {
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
            && let Some(log) = self.shared.declog.lock().unwrap().as_mut()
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
            None => self.shared.status.lock().unwrap().clone(),
        };
        self.refused = Some((generation, before));
        self.shared.set_status(Status::Error(why));
        self.scope_gen = 0;
    }

    /// Run `count` on the charge count, while it is wanted.
    pub(super) fn charge(&self, count: impl FnOnce(&mut Charge)) {
        if self.shared.charge_on.load(Ordering::Relaxed) {
            count(&mut self.shared.charge.lock().unwrap());
        }
    }

    pub(super) fn publish(&mut self, frame: Frame) {
        // What is read without gaps is counted sample by sample already.
        if self.live.is_none() && self.taping.is_none() {
            self.charge(|c| c.add_capture(&frame));
        }
        // A capture the software trigger does not want ends here. Roll mode has looked
        // already, and a forced capture is wanted as it is.
        let software = {
            let mut soft = self.shared.soft.lock().unwrap();
            if !self.forcing && !frame.settings.roll() && !frame.rolling && !soft.judge(&frame) {
                drop(soft);
                self.keep(&frame, None);
                self.shared.waiting.store(true, Ordering::Relaxed);
                // The window shows how many have been looked at.
                self.shared.emit(api::Event::Looked);
                return;
            }
            // Roll mode's moving trace is no catch.
            soft.condition.is_some() && !frame.rolling
        };
        // A single shot with averaging stops once the average is complete. Roll mode
        // does not average.
        let triggered = frame.triggered;
        let mode = frame.settings.trigger.mode;
        let average = frame.settings.averaged() as usize;
        let complete = average <= 1 || self.averager.len() >= average;
        let frame = Arc::new(frame);
        self.shared.recent.lock().unwrap().push(frame.clone());
        let failed = self.judge(&frame);
        self.keep(&frame, Some(Flags { matched: software && !self.forcing, failed }));
        // Here, not in the window, which draws nothing while it is minimised.
        if self.shared.log_running.load(Ordering::Relaxed)
            && let Some(log) = self.shared.logger.lock().unwrap().as_mut()
        {
            log.add(&frame);
        }
        *self.shared.latest.lock().unwrap() = Some(frame);
        self.shared.frames.fetch_add(1, Ordering::Relaxed);
        let mut s = self.shared.settings.lock().unwrap();
        // A forced capture ends a single shot too, however far the average got.
        // The software trigger's captures count as triggered, and are not averaged.
        let done = (triggered && complete) || software || self.forcing;
        self.forcing = false;
        // Single may have been chosen while this capture was on its way: only one made
        // in that mode ends it.
        let single = [s.trigger.mode, mode] == [TrigMode::Single; 2] && done && s.running;
        if single {
            // Stopped here, not by a front end, which may not be looking.
            s.running = false;
            self.shared.single_done.store(true, Ordering::Relaxed);
            self.shared.generation.fetch_add(1, Ordering::Release);
        }
        drop(s);
        self.shared.emit(api::Event::Frame);
        if single {
            self.shared.emit(api::Event::SingleDone);
        }
    }

    /// Put a capture on the timeline: marked, or with no `flags` only its samples,
    /// which scrollback keeps of those the software trigger did not want too.
    pub(super) fn keep(&mut self, frame: &Frame, flags: Option<Flags>) {
        // A moving trace is no capture, and a recording's samples are kept already.
        if frame.rolling || self.taping.is_some() {
            return;
        }
        let corrections = self.shared.corrections.lock().unwrap().clone();
        let scrollback = self.shared.scrollback.load(Ordering::Relaxed);
        let mut timeline = self.shared.timeline.lock().unwrap();
        // Read under the timeline's lock, which `Command::KeepCaptures` takes too: once
        // switched off, no capture comes onto it, not even one on its way.
        if !self.shared.keep_captures.load(Ordering::Relaxed) {
            return;
        }
        if self.live.is_some() {
            // Its samples are on the timeline: it only has to be marked.
            if let Some(flags) = flags {
                let back = self.back.saturating_add_signed(-self.shifted);
                timeline.mark_stream(frame, back, &corrections, flags);
            }
        } else if flags.is_some() || scrollback {
            timeline.add_capture(frame, &corrections, flags);
        }
    }

    /// Run the mask test on a capture, with its sound. True if it failed.
    pub(super) fn judge(&mut self, frame: &Arc<Frame>) -> bool {
        let mut test = self.shared.mask.lock().unwrap();
        let passed = test.passed;
        let failed = test.add(frame);
        // The multi port is high from a capture that failed to the next that passes.
        if frame.settings.multi == MultiOut::PassFail && (failed || test.passed > passed || !test.running) {
            self.shared.multi_high.store(failed, Ordering::Relaxed);
        }
        // Not more than one sound a second.
        if failed && test.beep && self.beeped.is_none_or(|t| self.clock.since(t) >= Duration::from_secs(1)) {
            self.beeped = Some(self.clock.now());
            crate::beep::beep();
        }
        failed
    }

    /// Build a frame from raw volts: filter, align on the software trigger, average.
    pub(super) fn make_frame<const N: usize>(
        &mut self,
        s: &Settings,
        rate: f64,
        ch: [Option<Vec<f32>>; N],
        expected: f64,
        source: SourceKind,
        seen: Option<u32>,
    ) -> Option<Frame> {
        let mut ch = crate::settings::pad(ch);
        let dt = 1.0 / rate;
        let mut unprocessed: [Option<Vec<f32>>; MAX_CHANNELS] = Default::default();
        let corrections = self.shared.corrections.lock().unwrap().clone();
        filter(s, &corrections, dt, &mut ch, &mut unprocessed);
        self.shifted = 0;
        let t = &s.trigger;
        // Only accept a crossing close to where the trigger should be. A forced
        // capture did not wait for one, so it is shown as it came.
        let find = |own: &Settings, data: &Option<Vec<f32>>| {
            let cross = data.as_ref().and_then(|d| find_trigger(d, own, dt, expected));
            cross.filter(|x| !self.forcing && (x - expected).abs() <= trigger_window(s))
        };
        // Alternating, each channel has its own trigger, and with it its own place.
        let places: [Option<f64>; MAX_CHANNELS] = match s.alternating() {
            true => std::array::from_fn(|c| find(&s.triggering_on(c), &ch[c])),
            false => std::array::from_fn(|c| if c == t.source { find(s, &ch[c]) } else { None }),
        };
        let cross = places[t.source].or(places[1 - t.source]);
        // Neither the multi port nor a video signal's sync is found in the samples:
        // the scope's word and place are all there is.
        let by_scope = t.external || (t.kind == TrigKind::Video && !s.alternating());
        // In Normal and Single mode the scope hands out only what it triggered on. A
        // pulse can be too short for the samples to show: then take its word. So too
        // for the external trigger, which no channel shows.
        let trusted = cross.is_none()
            && !self.forcing
            && source == SourceKind::Scope
            && match by_scope {
                true => seen.is_some_and(|bits| bits != 0),
                false => t.kind != TrigKind::Edge && t.mode != TrigMode::Auto && !s.alternating(),
            };
        let triggered = cross.is_some() || trusted;
        // A single shot of alternating channels waits for both.
        let half = s.alternating() && t.mode == TrigMode::Single && places.contains(&None);
        if (!triggered || half) && !self.forcing && t.mode != TrigMode::Auto {
            return None;
        }
        // Put every channel's trigger where the first channel's is.
        if let Some(c) = cross {
            for i in 0..MAX_CHANNELS {
                if let Some(x) = places[i].filter(|&x| x != c)
                    && let Some(d) = &mut ch[i]
                {
                    unprocessed[i].get_or_insert_with(|| d.clone());
                    *d = processing::slide(d, x - c);
                    if let Some(u) = &mut unprocessed[i] {
                        *u = processing::slide(u, x - c);
                    }
                }
            }
        }
        let mut c = cross.unwrap_or(expected);
        // Averaging would mix what the software trigger looks for into the rest.
        let software = self.shared.soft.lock().unwrap().condition.is_some();
        if s.averaged() > 1 && trusted && by_scope && !software {
            // The scope has lined these up itself.
            ch = self.averager.add(ch, s.averaged() as usize);
        } else if s.averaged() > 1 && cross.is_some() && !software {
            // Put every capture's trigger between the same two samples before adding
            // it up. Whole samples only: resampling would widen fast edges.
            let by = c.ceil() as isize - expected.ceil() as isize;
            for i in 0..MAX_CHANNELS {
                if let Some(d) = &mut ch[i] {
                    unprocessed[i].get_or_insert_with(|| d.clone());
                    *d = processing::shift(d, by);
                    if let Some(u) = &mut unprocessed[i] {
                        *u = processing::shift(u, by);
                    }
                }
            }
            c -= by as f64;
            self.shifted = by;
            ch = self.averager.add(ch, s.averaged() as usize);
            // The averaged trace says best where the trigger is within that sample.
            let (level, slope) = t.point();
            c = ch[t.source]
                .as_ref()
                .and_then(|d| soft_trigger(d, level, s.trigger_hysteresis(), slope, c))
                .filter(|x| (x - c).abs() <= 1.0)
                .unwrap_or(c);
        } else {
            // An untriggered capture has no place in the average.
            self.averager.reset();
        }
        self.seq += 1;
        Some(Frame {
            dt,
            t0: -c * dt,
            ch,
            hw_freq: Default::default(),
            triggered,
            rolling: false,
            source,
            seq: self.seq,
            time: self.clock.unix(),
            settings: *s,
            unprocessed,
            overload: [false; MAX_CHANNELS],
        })
    }

    /// What there is to show of a rolling trace, `now` seconds after it began: the
    /// newest samples, the last of them at the right edge of the screen. In Normal and
    /// Single mode the program looks for the trigger itself, and a capture is made
    /// once the screen to the right of it has filled. `None`: nothing new to show.
    pub(super) fn roll_frame<const N: usize>(
        &mut self,
        s: &Settings,
        rate: f64,
        ch: [Option<Vec<f32>>; N],
        now: f64,
        source: SourceKind,
    ) -> Option<Frame> {
        let mut ch = crate::settings::pad(ch);
        let dt = 1.0 / rate;
        let len = ch.iter().flatten().map(Vec::len).max()?;
        if len < 2 {
            return None;
        }
        let mut unprocessed: [Option<Vec<f32>>; MAX_CHANNELS] = Default::default();
        let corrections = self.shared.corrections.lock().unwrap().clone();
        filter(s, &corrections, dt, &mut ch, &mut unprocessed);
        // Samples before and after the trigger point on screen.
        let before = s.hpos * s.screen_samples() as f64;
        let after = s.screen_samples() as f64 - before;
        let roll = self.roll.as_mut()?;
        let soft = self.shared.soft.lock().unwrap().condition.clone();
        let watched = Some((s.trigger, s.hpos, soft.clone()));
        if roll.watching != watched {
            // Only what happens from now on counts, and the screen left of the
            // trigger point has to be full.
            let from = if roll.watching.is_some() { now } else { 0.0 };
            roll.armed = from.max(before * dt);
            roll.watching = watched;
            roll.pending = None;
            roll.holding = false;
        }
        let waiting = s.trigger.mode != TrigMode::Auto || soft.is_some();
        let mut found = None;
        if waiting && !self.forcing {
            let places = match &soft {
                Some(c) => softtrig::places(c, s, dt, &ch),
                None => ch[s.trigger.source].as_ref().map(|d| trigger_places(d, s, dt)).unwrap_or_default(),
            };
            // When each sample was taken.
            let at = |x: f64| now - (len as f64 - 1.0 - x) * dt;
            if soft.is_none() {
                found = places.into_iter().find(|&x| x + after <= (len - 1) as f64 && at(x) >= roll.armed);
            } else {
                // What a software trigger saw may have scrolled out of sight, or no
                // longer show, by the time the screen has filled: keep its moment.
                if roll.pending.is_none() {
                    roll.pending = places.iter().find(|&&x| at(x) >= roll.armed).map(|&x| at(x));
                }
                if let Some(moment) = roll.pending
                    && moment + after * dt <= now
                {
                    let estimate = (len - 1) as f64 - (now - moment) / dt;
                    // The same place in these samples, if it is still to be seen.
                    let near = |x: &f64| (x - estimate).abs() * dt <= SAME_MOMENT;
                    let nearest = |a: &f64, b: &f64| (a - estimate).abs().total_cmp(&(b - estimate).abs());
                    let x = places.into_iter().filter(near).min_by(nearest).unwrap_or(estimate);
                    found = (x >= 0.0).then_some(x);
                    roll.pending = None;
                }
            }
            if let Some(x) = found {
                // The next one after this capture is complete. The margin covers the
                // jitter of the times, which are the computer's.
                let pause = (after * dt).max(s.trigger.holdoff).max(3.0 * dt + 0.05);
                roll.armed = at(x) + pause;
            }
        }
        self.shared.waiting.store(waiting && found.is_none() && !self.forcing, Ordering::Relaxed);
        let capture = found.is_some() || self.forcing;
        if capture {
            // A software trigger's catch stays on screen in Auto mode too.
            roll.holding = s.trigger.mode == TrigMode::Normal || (soft.is_some() && s.trigger.mode == TrigMode::Auto);
        } else if roll.holding && waiting {
            return None;
        }
        self.seq += 1;
        Some(Frame {
            dt,
            t0: match found {
                Some(x) => -x * dt,
                None => s.t_right() - (len - 1) as f64 * dt,
            },
            ch,
            hw_freq: Default::default(),
            triggered: found.is_some(),
            rolling: !capture,
            source,
            seq: self.seq,
            time: self.clock.unix(),
            settings: *s,
            unprocessed,
            overload: [false; MAX_CHANNELS],
        })
    }

    /// Carry out what is asked of the recording. True while there is one: it takes
    /// the place of the ordinary captures.
    pub(super) fn record_step(&mut self, s: &Settings, mut scope: Option<&mut (dyn Scope + 'static)>) -> bool {
        let state = self.shared.record.lock().unwrap().clone();
        match state {
            RecordState::Start(path, seconds) => match self.start_recording(s, scope.as_deref_mut(), &path, seconds) {
                Ok(taping) => {
                    self.taping = Some(Box::new(taping));
                    self.roll = None;
                    self.live = None;
                    self.shared.timeline.lock().unwrap().cut();
                    self.set_record(RecordState::Running(Default::default()));
                }
                Err(e) => {
                    self.shared.log(format!("recording: {e}"));
                    self.set_record(RecordState::Failed(e));
                }
            },
            RecordState::Stop => self.finish_recording("stopped"),
            RecordState::Running(_) => {}
            _ => return false,
        }
        let Some(taping) = &self.taping else { return false };
        let why = if !s.running {
            Some("the scope was stopped")
        } else if RollKey::of(s) != taping.key {
            Some("the timebase or a channel was changed")
        } else if scope.is_none() || taping.source != self.source {
            Some("the signal's source changed")
        } else {
            None
        };
        if let Some(why) = why {
            self.finish_recording(why);
            return false;
        }
        let had_scope = scope.is_some();
        match self.record_samples(scope) {
            Ok(false) => {}
            Ok(true) => self.finish_recording("the time asked for is full"),
            Err(e) => {
                self.finish_recording(&e);
                // The connection may be what failed: open it again.
                self.scope_failed = had_scope && e.contains("USB");
            }
        }
        true
    }

    pub(super) fn set_record(&self, state: RecordState) {
        let mut record = self.shared.record.lock().unwrap();
        // A stop asked for meanwhile is not to be lost.
        if !(*record == RecordState::Stop && matches!(state, RecordState::Running(_))) {
            *record = state;
        }
        let now = record.clone();
        drop(record);
        self.shared.emit(api::Event::Record(now));
    }

    pub(super) fn start_recording(
        &mut self,
        s: &Settings,
        scope: Option<&mut (dyn Scope + 'static)>,
        path: &Path,
        seconds: Option<f64>,
    ) -> Result<Taping, String> {
        self.finish_recording("another was started");
        let rate = s.sample_rate();
        if !s.running {
            return Err("the scope is stopped".into());
        }
        let Some(scope) = scope else { return Err("no scope is connected".into()) };
        if scope.capabilities().streaming.is_none() {
            return Err(match self.source {
                SourceKind::Sound => "the sound input is not recorded this way: use a sound recorder".into(),
                _ => "this scope cannot hand out every sample".into(),
            });
        }
        if rate > stream::MOST_RATE {
            return Err("too fast to keep up with: choose 5 ms/div or slower".into());
        }
        let columns: Vec<String> =
            (0..MAX_CHANNELS).filter(|&c| s.ch[c].on).map(|c| format!("ch{}_{}", c + 1, s.ch[c].unit())).collect();
        let recording = stream::Recording::create(path, rate, &columns)?;
        self.set_up(scope, s, &crate::setup::streaming(s, false), Acquisition::Stream).map_err(text)?;
        self.shared.log(format!("recording every sample to {}", path.display()));
        Ok(Taping {
            recording,
            key: RollKey::of(s),
            settings: *s,
            source: self.source,
            made: 0,
            newest: Default::default(),
            limit: seconds.map(|t| (t * rate).round().max(1.0) as u64),
            shown: None,
        })
    }

    /// Fetch the samples that are new and write them. True once the length asked for
    /// is reached.
    pub(super) fn record_samples(&mut self, scope: Option<&mut (dyn Scope + 'static)>) -> Result<bool, String> {
        let Some(t) = &mut self.taping else { return Ok(false) };
        let s = t.settings;
        let rate = s.sample_rate();
        let scope = scope.ok_or("the scope is gone")?;
        let Event::Chunk(chunk) = scope.poll(Duration::from_millis(5)).map_err(text)? else {
            self.clock.sleep(Duration::from_millis(5));
            return Ok(false);
        };
        let new = chunk.len();
        let lost = chunk.start().saturating_sub(t.made);
        let gap = lost > 0;
        t.made = chunk.end;
        // The screen is shown the newest samples, not only those new now.
        for (c, d) in counts(&chunk.channels).into_iter().enumerate() {
            let kept = &mut t.newest[c];
            if gap {
                kept.clear();
            }
            kept.extend(d.unwrap_or_default());
            kept.drain(..kept.len().saturating_sub(ROLL_SAMPLES));
        }
        let seen: [Option<Vec<f32>>; MAX_CHANNELS] =
            std::array::from_fn(|c| s.ch[c].on.then(|| to_values(&s, c, &t.newest[c])));
        // Not beyond the length asked for.
        let left = t.limit.map(|l| l.saturating_sub(t.recording.progress.samples + t.recording.progress.lost));
        let take = left.map_or(new as u64, |l| l.saturating_sub(lost).min(new as u64)) as usize;
        if self.shared.gapless() {
            let counts: [Option<Vec<i8>>; MAX_CHANNELS] = std::array::from_fn(|c| {
                let d = seen[c].as_ref()?;
                Some(d[d.len().saturating_sub(new)..].iter().map(|&v| s.ch[c].counts(v as f64)).collect())
            });
            let counts: [Option<&[i8]>; MAX_CHANNELS] = std::array::from_fn(|c| counts[c].as_deref());
            let corrections = self.shared.corrections.lock().unwrap().clone();
            self.shared.timeline.lock().unwrap().add_stream(
                &s,
                t.source,
                &corrections,
                counts,
                lost,
                self.clock.unix(),
            );
        }
        let fresh = seen.each_ref().map(|d| d.as_ref().map(|d| &d[d.len().saturating_sub(new)..]));
        let source = t.source;
        if self.shared.charge_on.load(Ordering::Relaxed) {
            self.shared.charge.lock().unwrap().add_stream(&s, source, fresh, lost, self.clock.unix());
        }
        if take > 0 || lost > 0 {
            let channels: Vec<&[f32]> = seen
                .iter()
                .flatten()
                .map(|d| {
                    let from = d.len().saturating_sub(new);
                    &d[from..from + take.min(d.len() - from)]
                })
                .collect();
            t.recording.write(&channels, lost, gap)?;
        }
        let progress = t.recording.progress;
        let full = t.limit.is_some_and(|l| progress.samples + progress.lost >= l);
        // The screen shows the newest samples, some twenty times a second.
        let show = t.shown.is_none_or(|at| self.clock.since(at) >= Duration::from_millis(50));
        if show {
            t.shown = Some(self.clock.now());
        }
        let frame = show.then(|| self.recorded_frame(&s, seen)).flatten();
        self.set_record(RecordState::Running(progress));
        if let Some(f) = frame {
            self.publish(f);
        }
        // A small part of the time a block holds: the fetching takes its own.
        self.clock.sleep(Duration::from_secs_f64((ROLL_SAMPLES as f64 / rate / 16.0).clamp(0.002, 0.05)));
        Ok(full)
    }

    /// The newest of the samples as a rolling trace.
    pub(super) fn recorded_frame(&mut self, s: &Settings, ch: [Option<Vec<f32>>; MAX_CHANNELS]) -> Option<Frame> {
        let keep = s.screen_samples();
        let ch = ch.map(|d| d.map(|d| d[d.len().saturating_sub(keep)..].to_vec()));
        let len = ch.iter().flatten().map(Vec::len).max().filter(|&n| n >= 2)?;
        let dt = 1.0 / s.sample_rate();
        self.seq += 1;
        Some(Frame {
            dt,
            t0: s.t_right() - (len - 1) as f64 * dt,
            ch,
            hw_freq: Default::default(),
            triggered: false,
            rolling: true,
            source: self.taping.as_ref().map_or(self.source, |t| t.source),
            seq: self.seq,
            time: self.clock.unix(),
            settings: *s,
            unprocessed: Default::default(),
            overload: [false; MAX_CHANNELS],
        })
    }

    /// Close the file of a recording, if there is one, and put the scope back.
    pub(super) fn finish_recording(&mut self, why: &str) {
        let Some(t) = self.taping.take() else {
            let mut record = self.shared.record.lock().unwrap();
            if *record == RecordState::Stop {
                *record = RecordState::Idle;
            }
            return;
        };
        // The scope is set up afresh for what comes next.
        self.scope_gen = 0;
        self.roll = None;
        self.shared.timeline.lock().unwrap().cut();
        let path = t.recording.path().display().to_string();
        let state = match t.recording.finish() {
            Ok(p) => RecordState::Done(format!("{} written to {path} ({why}).", p.text())),
            Err(e) => RecordState::Failed(e),
        };
        if let RecordState::Done(text) | RecordState::Failed(text) = &state {
            self.shared.log(format!("recording: {text}"));
        }
        self.set_record(state);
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
            if wanted.trigger.mode == TrigMode::Single && self.shared.soft.lock().unwrap().condition.is_some() {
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

#[cfg(test)]
mod tests {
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
        shared.on_scope(scope.capabilities());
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
        shared.latest.lock().unwrap().clone()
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
        shared.settings.lock().unwrap().ch[2].on = false;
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
        assert!(!shared.settings.lock().unwrap().running);
        // Nothing reaches 5 V: waiting, until forced.
        (shared.settings.lock().unwrap().trigger.level, shared.settings.lock().unwrap().running) = (5.0, true);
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
            self.asked.lock().unwrap().push("force");
            Ok(())
        }
        fn cancel_force(&mut self) {
            self.asked.lock().unwrap().push("cancel");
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
        assert_eq!(*asked.lock().unwrap(), ["force"], "told once");
        let run = |on: bool| {
            shared.settings.lock().unwrap().running = on;
            shared.generation.fetch_add(1, Ordering::Release);
        };
        run(false);
        steps(&mut r, 2);
        run(true);
        steps(&mut r, 2);
        assert_eq!(*asked.lock().unwrap(), ["force", "cancel"]);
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
            shared.settings.lock().unwrap().trigger.slope = slope;
            shared.generation.fetch_add(1, Ordering::Release);
        };
        steps(&mut r, 3);
        let status = shared.status.lock().unwrap().clone();
        slope(crate::settings::Slope::Falling);
        steps(&mut r, 5);
        assert_eq!(*shared.status.lock().unwrap(), Status::Error("no falling edge here".into()));
        assert!(r.session.scope.is_some());
        let said = shared.log.lock().unwrap().iter().filter(|l| l.contains("no falling edge")).count();
        assert_eq!(said, 1);
        let seen = shared.frames.load(Ordering::Relaxed);
        slope(crate::settings::Slope::Rising);
        steps(&mut r, 5);
        assert_eq!(*shared.status.lock().unwrap(), status);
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
        *shared.calibration.lock().unwrap() = CalState::Start;
        r.step();
        assert_eq!(
            *shared.calibration.lock().unwrap(),
            CalState::Failed("this scope does not calibrate itself".into())
        );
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
        assert_eq!(*shared.status.lock().unwrap(), Status::Connecting);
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
        assert_eq!(*shared.status.lock().unwrap(), Status::Demo);
        let f = latest(&shared).expect("a capture");
        assert!(f.triggered && f.source == SourceKind::Demo);
        // The demo's CH1 rises through the trigger level at the trigger.
        let ch1 = f.ch[0].as_ref().unwrap();
        assert!(f.value_at(ch1, -20.0 * f.dt).unwrap() < 0.5 && f.value_at(ch1, 20.0 * f.dt).unwrap() > 2.8);
        // It has no calibration.
        *shared.calibration.lock().unwrap() = CalState::Start;
        r.step();
        assert_eq!(*shared.calibration.lock().unwrap(), CalState::Failed("no scope is connected".into()));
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
            let timeline = shared.timeline.lock().unwrap();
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
        *shared.record.lock().unwrap() = RecordState::Start(path.clone(), Some(0.5));
        while clock.passed() < Duration::from_secs(1) {
            r.step();
        }
        let state = shared.record.lock().unwrap().clone();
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
        // Not read without gaps: the sound input does not stream.
        assert!(r.engine.live.is_none());
        let f = latest(&shared).expect("a capture");
        assert!(f.triggered && f.source == SourceKind::Sound);
        let (ch1, ch2) = (f.ch[0].as_ref().unwrap(), f.ch[1].as_ref().unwrap());
        // Half full scale, rising through 0 V at the trigger; CH2 a quarter, inverted
        // twice.
        assert!(f.value_at(ch1, 0.0).unwrap().abs() < 0.02);
        assert!((ch1.iter().fold(0.0f32, |a, &b| a.max(b)) - 0.5).abs() < 0.01);
        assert!(f.value_at(ch2, 50e-6).unwrap() > 0.0);
        // It is not recorded this way.
        *shared.record.lock().unwrap() = RecordState::Start(std::env::temp_dir().join("never.csv"), None);
        r.step();
        assert!(matches!(&*shared.record.lock().unwrap(), RecordState::Failed(e) if e.contains("sound recorder")));
        // A recorder that stops lets the sound input go, and says why.
        *dead.lock().unwrap() = true;
        steps(&mut r, 3);
        assert!(r.session.scope.is_none());
        assert!(matches!(&*shared.status.lock().unwrap(), Status::Error(e) if e.contains("sound input stopped")));
    }
}
