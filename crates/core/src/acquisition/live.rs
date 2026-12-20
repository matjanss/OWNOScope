//! Reading without gaps for the scrollback, up to 100 kS/s: the scope streams as for
//! a recording, the blocks are joined, and what the screen shows is made from the
//! joined samples, triggered by the program.

use super::engine::Engine;
use super::*;
use crate::settings::MAX_CHANNELS;
use ownoscope_instruments::lock::Locked;
use ownoscope_instruments::scope::{Acquisition, Capabilities, Event, Scope};

/// Samples kept for making what the screen shows.
const KEPT: usize = 4 * ADC_SIZE;
/// Between two pictures of a signal that is not rolling.
const PICTURE: Duration = Duration::from_millis(25);
/// Without a trigger, Auto mode shows the signal as it is after so many screens, and
/// no sooner than this many seconds.
const AUTO_SCREENS: usize = 2;
const AUTO_SECONDS: f64 = 0.1;

/// Whether these settings can be read without gaps from a device that can do this.
/// What only the scope can trigger on, and each channel on its own, are left to
/// ordinary captures. Roll mode triggers in the program anyway.
///
/// Not from a converter of more than 8 bits (the sound input): the ring and the timeline's
/// pieces keep the readings as a byte, and 16 bits do not fit it (run 107 widens them).
pub(super) fn can(s: &Settings, device: &Capabilities) -> bool {
    if device.bits > 8 {
        return false;
    }
    let by_scope = s.trigger.external || s.trigger.kind == TrigKind::Video;
    let up_to = device.streaming.map_or(0.0, |st| st.up_to);
    device.streaming.is_some() && (s.roll() || s.sample_rate() <= up_to && !by_scope && !s.alternating())
}

/// A change of any of these begins reading anew.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Key {
    roll: engine::RollKey,
    multi: MultiOut,
    source: SourceKind,
}

pub(super) struct Live {
    key: Key,
    /// The newest converter readings.
    ring: [Vec<i8>; MAX_CHANNELS],
    /// Samples counted since the beginning, missing ones too; the ring ends here.
    end: u64,
    /// The frequencies of the scope's hardware counter, from the newest blocks.
    hw_freq: [Option<f64>; MAX_CHANNELS],
    /// The trigger and its place on screen that the following was set up for.
    watching: Option<(TriggerSettings, f64)>,
    /// First sample a trigger may be at.
    armed: u64,
    /// A capture has been shown in Normal or Single mode: it stays.
    held: bool,
    /// Where the sample count stood at the last capture.
    last: u64,
    /// When the screen was last given a picture.
    shown: Option<Instant>,
}

impl Live {
    fn new(key: Key) -> Live {
        Live {
            key,
            ring: Default::default(),
            end: 0,
            hw_freq: Default::default(),
            watching: None,
            armed: 0,
            held: false,
            last: 0,
            shown: None,
        }
    }

    fn len(&self) -> usize {
        self.ring.iter().map(Vec::len).max().unwrap_or(0)
    }

    /// Take `lost` missing samples and then these.
    fn add(&mut self, ch: [Option<&[i8]>; MAX_CHANNELS], lost: u64) {
        if lost > 0 {
            self.ring.iter_mut().for_each(Vec::clear);
            self.end += lost;
        }
        self.end += ch.iter().flatten().map(|d| d.len()).max().unwrap_or(0) as u64;
        for (ring, new) in self.ring.iter_mut().zip(ch) {
            if let Some(new) = new {
                ring.extend_from_slice(new);
                ring.drain(..ring.len().saturating_sub(KEPT));
            }
        }
    }

    /// Samples `from..to` of the ring, as values.
    fn values(&self, s: &Settings, from: usize, to: usize) -> [Option<Vec<f32>>; MAX_CHANNELS] {
        std::array::from_fn(|c| {
            let d = &self.ring[c];
            (!d.is_empty()).then(|| to_values(s, c, &d[from.min(d.len())..to.min(d.len())]))
        })
    }
}

impl Engine {
    pub(super) fn live_step(
        &mut self,
        s: &Settings,
        generation: u64,
        scope: &mut (dyn Scope + 'static),
    ) -> Result<(), String> {
        let source = self.source;
        let key = Key { roll: engine::RollKey::of(s), multi: s.multi, source };
        // A scope set up for something else meanwhile has to be set up again.
        if self.scope_gen == 0 || self.live.as_ref().is_none_or(|l| l.key != key) {
            self.set_up(scope, s, &crate::setup::streaming(s, s.peak()), Acquisition::Stream)
                .map_err(super::session::text)?;
            self.shared.timeline.locked().cut();
            self.live = Some(Box::new(Live::new(key)));
            self.roll = s.roll().then(|| engine::Roll::new(s, self.clock.now()));
            self.averager.reset();
        }
        self.scope_gen = generation;
        if s.roll() && self.roll.is_none() {
            self.roll = Some(engine::Roll::new(s, self.clock.now()));
        }

        let Some(live) = &mut self.live else { return Ok(()) };
        let rate = s.sample_rate();
        let Event::Chunk(chunk) = scope.poll(Duration::from_millis(5)).map_err(session::text)? else {
            self.clock.sleep(Duration::from_millis(5));
            return Ok(());
        };
        live.hw_freq = std::array::from_fn(|c| chunk.frequency.get(c).copied().flatten());
        // Samples the scope missed lie between the end of the last chunk and this one.
        let lost = chunk.start().saturating_sub(live.end);
        let ch = engine::counts(&chunk.channels);
        let new: [Option<&[i8]>; MAX_CHANNELS] = std::array::from_fn(|c| ch[c].as_deref());
        live.add(new, lost);
        if self.shared.charge_on.load(Ordering::Relaxed) {
            let values: [Option<Vec<f32>>; MAX_CHANNELS] = std::array::from_fn(|c| new[c].map(|d| to_values(s, c, d)));
            let values = values.each_ref().map(Option::as_deref);
            self.shared.charge.locked().add_stream(s, source, values, lost, self.clock.unix());
        }
        if self.shared.declog_on.load(Ordering::Relaxed)
            && let Some(log) = self.shared.declog.locked().as_mut()
        {
            let c = log.setup.channel.index();
            match new[c] {
                Some(d) => log.feed(s, &to_values(s, c, d), lost, self.clock.unix()),
                None => log.note = format!("CH{} is switched off", c + 1),
            }
        }
        let corrections = self.shared.corrections.locked().clone();
        let mut timeline = self.shared.timeline.locked();
        // Read under the timeline's lock, which `Command::KeepCaptures` takes too: once
        // switched off, nothing more comes onto it.
        if self.shared.keep_captures.load(Ordering::Relaxed) {
            timeline.add_stream(s, source, &corrections, new, lost, self.clock.unix());
        }
        drop(timeline);

        if s.roll() {
            let len = live.len().min(ROLL_SAMPLES);
            let values = live.values(s, live.len() - len, live.len());
            (self.back, self.shifted) = (len, 0);
            let now = live.end as f64 / rate;
            if let Some(f) = self.roll_frame(s, rate, values, now, source) {
                self.publish(f);
            }
            self.clock.sleep(engine::roll_pause(s));
        } else {
            if self.forcing || live.shown.is_none_or(|t| self.clock.since(t) >= PICTURE) {
                live.shown = Some(self.clock.now());
                self.live_picture(s, source);
            }
            // A small part of the time a block holds: the fetching takes its own.
            self.clock.sleep(Duration::from_secs_f64((ROLL_SAMPLES as f64 / rate / 16.0).clamp(0.002, 0.02)));
        }
        Ok(())
    }

    /// Trigger on the joined samples and publish what the screen is to show.
    fn live_picture(&mut self, s: &Settings, source: SourceKind) {
        let corrections = self.shared.corrections.locked().clone();
        let forcing = self.forcing;
        let Some(live) = &mut self.live else { return };
        let have = live.len();
        if have < 2 {
            return;
        }
        let (rate, dt) = (s.sample_rate(), 1.0 / s.sample_rate());
        // The record an ordinary capture would be, and where its trigger belongs.
        let record = ADC_SIZE;
        let expected = vds1022::trigger_place(s.hpos);
        let before = expected.round().clamp(0.0, record as f64) as u64;
        let first = live.end - have as u64;
        let t = s.trigger;
        if live.watching != Some((t, s.hpos)) {
            // Only what happens from now on counts.
            live.armed = if live.watching.is_some() { live.end.saturating_sub(record as u64) } else { 0 };
            live.watching = Some((t, s.hpos));
            live.held = false;
            live.last = live.end;
        }
        let auto = t.mode == TrigMode::Auto;
        let full = have >= record;
        // Where a trigger may be, so that the record around it is all there.
        let lowest = live.armed.max(first + before);
        let highest = live.end.saturating_sub(record as u64 - before);
        let mut found = None;
        if full && !forcing && lowest <= highest {
            let mut values = live.values(s, 0, have);
            filter(s, &corrections, dt, &mut values, &mut Default::default());
            if let Some(d) = &values[t.source] {
                let mut places = trigger_places(d, s, dt)
                    .into_iter()
                    .map(|x| first + x.round() as u64)
                    .filter(|&x| (lowest..=highest).contains(&x));
                // Auto shows the newest; otherwise each one in turn, the oldest first.
                found = if auto { places.next_back() } else { places.next() };
            }
        }
        let patience = (AUTO_SCREENS * s.screen_samples()).max((AUTO_SECONDS * rate) as usize) as u64;
        let from = if forcing {
            full.then(|| live.end - record as u64)
        } else if let Some(x) = found {
            Some(x - before)
        } else {
            (full && auto && live.end.saturating_sub(live.last) >= patience).then(|| live.end - record as u64)
        };
        let Some(from) = from else {
            self.shared.waiting.store(!auto, Ordering::Relaxed);
            // Until something triggers, the signal is shown as it goes by.
            if !auto && !live.held {
                let len = have.min(s.screen_samples());
                let values = live.values(s, have - len, have);
                if let Some(f) = self.moving(s, values, source) {
                    self.publish(f);
                }
            }
            return;
        };
        let at = (from - first) as usize;
        let values = live.values(s, at, at + record);
        if let Some(x) = found {
            let holdoff = (t.holdoff * rate) as u64;
            live.armed = x + (record as u64 - before).max(holdoff).max(1);
        }
        live.last = live.end;
        self.back = (live.end - from) as usize;
        let hw_freq = live.hw_freq;
        if let Some(mut f) = self.make_frame(s, rate, values, expected, source, None) {
            f.hw_freq = hw_freq;
            if let Some(live) = &mut self.live {
                live.held = !auto;
            }
            self.shared.waiting.store(false, Ordering::Relaxed);
            self.publish(f);
        }
    }

    /// The newest samples as a moving trace, the last at the right edge.
    fn moving(&mut self, s: &Settings, mut ch: [Option<Vec<f32>>; MAX_CHANNELS], source: SourceKind) -> Option<Frame> {
        let len = ch.iter().flatten().map(Vec::len).max().filter(|&n| n >= 2)?;
        let dt = 1.0 / s.sample_rate();
        let mut unprocessed = Default::default();
        let corrections = self.shared.corrections.locked().clone();
        filter(s, &corrections, dt, &mut ch, &mut unprocessed);
        self.seq += 1;
        Some(Frame {
            dt,
            t0: s.t_right() - (len - 1) as f64 * dt,
            ch,
            hw_freq: Default::default(),
            triggered: false,
            rolling: true,
            source,
            seq: self.seq,
            time: self.clock.unix(),
            settings: *s,
            unprocessed,
            overload: [false; MAX_CHANNELS],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Run the demo signal for this long, by its clock, at this timebase.
    fn run_for(s: Settings, milliseconds: u64) -> (Arc<Shared>, Runner) {
        let shared = Shared::new(s, None);
        shared.scrollback.store(true, Ordering::Relaxed);
        // On a clock of its own: as fast as it computes, and the same on a slow machine.
        let clock = ownoscope_instruments::clock::Stepping::new(1.8e9);
        let mut runner = Runner::with_clock(shared.clone(), clock.clone());
        while clock.passed() < Duration::from_millis(milliseconds) {
            runner.step();
        }
        (shared, runner)
    }

    fn demo(tdiv: f64, mode: TrigMode, level: f64) -> Settings {
        let mut s = Settings { time_per_div: tdiv, source: SourcePref::Demo, ..Settings::default() };
        (s.trigger.mode, s.trigger.level) = (mode, level);
        s
    }

    #[test]
    fn only_what_the_program_can_trigger_is_read_without_gaps() {
        let mut device = ownoscope_instruments::owon_vds::device::capabilities(5);
        let can = |s: &Settings, device: &Capabilities| super::can(s, device);
        let mut s = demo(5e-3, TrigMode::Auto, 1.0);
        assert!(can(&s, &device));
        s.time_per_div = 2e-3;
        assert!(!can(&s, &device));
        s.time_per_div = 5e-3;
        s.trigger.external = true;
        assert!(!can(&s, &device));
        // Roll mode triggers in the program anyway.
        s.time_per_div = 1.0;
        assert!(can(&s, &device));
        // Not from a device that does not stream, such as the sound input.
        device.streaming = None;
        assert!(!can(&s, &device));
    }

    #[test]
    fn the_signal_is_kept_without_gaps_and_triggered() {
        let (shared, _) = run_for(demo(5e-3, TrigMode::Auto, 1.65), 700);
        let (a, b) = shared.timeline.locked().span().unwrap();
        assert!(b - a > 0.4, "{}", b - a);
        let seen = shared.timeline.locked().envelope(0, a, b, 50);
        assert!(seen.iter().all(Option::is_some), "{seen:?}");
        let f = shared.latest.locked().clone().unwrap();
        assert!(f.triggered && !f.rolling);
        assert_eq!(f.ch[0].as_ref().unwrap().len(), ADC_SIZE);
        // The trigger is at the time 0, on a rising edge.
        let d = f.ch[0].as_ref().unwrap();
        assert!(f.value_at(d, -3e-5).unwrap() < 1.65 && f.value_at(d, 3e-5).unwrap() > 1.65);
        // And the capture is marked on what was read: cut out again it is the same.
        let timeline = shared.timeline.locked();
        let again = timeline.capture(timeline.position(f.seq).unwrap()).unwrap();
        assert_eq!((again.t0, again.ch[0].as_ref()), (f.t0, Some(d)));
    }

    #[test]
    fn in_normal_mode_the_signal_is_kept_though_nothing_triggers() {
        // Far above the signal.
        let (shared, _) = run_for(demo(5e-3, TrigMode::Normal, 30.0), 400);
        let (a, b) = shared.timeline.locked().span().unwrap();
        assert!(b - a > 0.2, "{}", b - a);
        let f = shared.latest.locked().clone().unwrap();
        assert!(f.rolling && !f.triggered);
        assert!(shared.waiting.load(Ordering::Relaxed));
        assert!(shared.timeline.locked().marks().is_empty());
    }

    #[test]
    fn the_decoded_log_reads_without_gaps_though_the_scrollback_is_off() {
        let s = demo(5e-3, TrigMode::Auto, 1.65);
        let shared = Shared::new(s, None);
        let log = crate::declog::DecodedLog::start(crate::declog::Setup::default(), None).unwrap();
        *shared.declog.locked() = Some(log);
        shared.declog_on.store(true, Ordering::Relaxed);
        let clock = ownoscope_instruments::clock::Stepping::new(1.8e9);
        let mut runner = Runner::with_clock(shared.clone(), clock.clone());
        while clock.passed() < Duration::from_millis(900) {
            runner.step();
        }
        assert!(runner.engine.live.is_some());
        let elapsed = shared.declog.locked().as_ref().unwrap().elapsed();
        assert!(elapsed > 0.5, "{elapsed}");
        // A timebase too fast to read without gaps says so.
        let mut fast = demo(200e-6, TrigMode::Auto, 1.65);
        fast.time_per_div = 200e-6;
        *shared.settings.locked() = fast;
        shared.generation.fetch_add(1, Ordering::Relaxed);
        for _ in 0..50 {
            runner.step();
        }
        assert!(shared.declog.locked().as_ref().unwrap().note.contains("without gaps"));
    }

    #[test]
    fn a_single_shot_ends_on_a_trigger() {
        let (shared, _) = run_for(demo(5e-3, TrigMode::Single, 1.65), 400);
        assert!(shared.single_done.load(Ordering::Relaxed));
    }

    #[test]
    fn roll_mode_feeds_the_timeline_too() {
        let (shared, _) = run_for(demo(0.5, TrigMode::Auto, 1.65), 700);
        let (a, b) = shared.timeline.locked().span().unwrap();
        assert!(b - a > 0.3, "{}", b - a);
        assert!(shared.latest.locked().as_ref().unwrap().rolling);
    }

    #[test]
    fn fast_captures_are_placed_on_the_timeline_with_the_gaps_between() {
        let (shared, _) = run_for(demo(200e-6, TrigMode::Auto, 1.65), 300);
        let timeline = shared.timeline.locked();
        let (a, b) = timeline.span().unwrap();
        let seen = timeline.envelope(0, a, b, 1000).iter().flatten().count();
        assert!(b - a > 0.1 && seen > 0 && seen < 800, "{} {seen}", b - a);
    }
}
