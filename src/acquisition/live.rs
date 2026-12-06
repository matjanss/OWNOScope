//! Reading without gaps for the scrollback, up to 100 kS/s: the scope streams as for
//! a recording, the blocks are joined, and what the screen shows is made from the
//! joined samples, triggered by the program.

use super::*;

/// Samples kept for making what the screen shows.
const KEPT: usize = 4 * ADC_SIZE;
/// Between two pictures of a signal that is not rolling.
const PICTURE: Duration = Duration::from_millis(25);
/// Without a trigger, Auto mode shows the signal as it is after so many screens, and
/// no sooner than this many seconds.
const AUTO_SCREENS: usize = 2;
const AUTO_SECONDS: f64 = 0.1;
/// For this long after the scope is set up, in seconds, what it counts was not all
/// written then (13 samples of it seen at 1 kS/s); `ROLL_LAG` older ones come on top.
const UNSETTLED: f64 = 0.04;

/// Whether these settings can be read without gaps. What only the scope can trigger
/// on, and each channel on its own, are left to ordinary captures. Roll mode triggers
/// in the program anyway.
pub(super) fn can(s: &Settings) -> bool {
    let by_scope = s.trigger.external || s.trigger.kind == TrigKind::Video;
    s.source != SourcePref::Sound && (s.roll() || s.sample_rate() <= stream::MOST_RATE && !by_scope && !s.alternating())
}

/// A change of any of these begins reading anew.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Key {
    roll: RollKey,
    multi: MultiOut,
    scope: bool,
}

pub(super) struct Live {
    key: Key,
    stitcher: stream::Stitcher,
    started: Instant,
    /// The newest converter readings.
    ring: [Vec<i8>; 2],
    /// Samples counted since the beginning, missing ones too; the ring ends here.
    end: u64,
    /// The frequencies of the scope's hardware counter, from the newest blocks.
    hw_freq: [Option<f64>; 2],
    /// Samples of the demo signal made so far.
    made: u64,
    /// Samples still to be left out: the first ones counted after the settings are
    /// sent are older ones.
    stale: usize,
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
    fn new(key: Key, rate: f64, now: Instant) -> Live {
        Live {
            key,
            stitcher: stream::Stitcher::new(rate),
            started: now,
            ring: Default::default(),
            end: 0,
            hw_freq: [None, None],
            made: 0,
            stale: if key.scope { ROLL_LAG as usize + (UNSETTLED * rate).ceil() as usize } else { 0 },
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
    fn add(&mut self, ch: [Option<&[i8]>; 2], lost: u64) {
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
    fn values(&self, s: &Settings, from: usize, to: usize) -> [Option<Vec<f32>>; 2] {
        std::array::from_fn(|c| {
            let d = &self.ring[c];
            (!d.is_empty()).then(|| to_values(s, c, &d[from.min(d.len())..to.min(d.len())]))
        })
    }
}

impl Runner {
    pub(super) fn live_step(&mut self, s: &Settings, generation: u64) -> Result<(), String> {
        let from_scope = self.scope.is_some() && s.source != SourcePref::Demo;
        let key = Key { roll: RollKey::of(s), multi: s.multi, scope: from_scope };
        // A scope set up for something else meanwhile has to be set up again.
        let again = from_scope && self.scope_gen == 0;
        if again || self.live.as_ref().is_none_or(|l| l.key != key) {
            if let Some(d) = self.scope.as_mut().filter(|_| from_scope) {
                d.verbose = true;
                crate::setup::configure_stream(d, s, s.peak())?;
                d.verbose = false;
            }
            self.shared.timeline.lock().unwrap().cut();
            self.live = Some(Box::new(Live::new(key, s.sample_rate(), self.clock.now())));
            self.roll = s.roll().then(|| Roll::new(s, self.clock.now()));
            self.averager.reset();
        }
        self.scope_gen = generation;
        if s.roll() && self.roll.is_none() {
            self.roll = Some(Roll::new(s, self.clock.now()));
        }

        let Some(live) = &mut self.live else { return Ok(()) };
        let rate = s.sample_rate();
        let ch: [Option<Vec<i8>>; 2];
        let lost;
        if from_scope {
            let d = self.scope.as_mut().ok_or("the scope is gone")?;
            let at = self.clock.since(live.started).as_secs_f64();
            let Some(blocks) = d.get_data([s.ch[0].on, s.ch[1].on])? else {
                self.clock.sleep(Duration::from_millis(5));
                return Ok(());
            };
            live.hw_freq = blocks.each_ref().map(|b| b.as_ref().and_then(|b| b.freq));
            let cursor = blocks.iter().flatten().next().map_or(0, |b| b.cursor);
            let samples = blocks.each_ref().map(|b| b.as_ref().map(|b| &b.samples[..]));
            // The first block only says where to go on from.
            let piece = live.stitcher.push(cursor, samples, at);
            let new = piece.map_or(0, |p| p.new);
            // A block that does not join is a gap, however short.
            lost = piece.map_or(0, |p| p.lost.max(p.gap as u64));
            let old = live.stale.min(new);
            live.stale -= old;
            let new = new - old;
            ch = samples.map(|d| d.map(|d| d[d.len() - new.min(d.len())..].to_vec()));
        } else {
            let taken = (self.clock.since(live.started).as_secs_f64() * rate) as u64;
            let due = taken - live.made;
            // As the scope would: only so much is held.
            let new = due.min(ROLL_SAMPLES as u64);
            lost = due - new;
            let [a, b] = match s.roll() {
                true => self.demo.roll(s, taken - new, new as usize),
                false => {
                    let scene = *self.shared.demo_scene.lock().unwrap();
                    self.demo.stream(s, scene, taken - new, new as usize)
                }
            };
            ch = [(0, a), (1, b)]
                .map(|(c, d)| s.ch[c].on.then(|| d.iter().map(|&v| s.ch[c].counts(v as f64)).collect()));
            live.made = taken;
        }
        let source = if from_scope { SourceKind::Scope } else { SourceKind::Demo };
        let new = [ch[0].as_deref(), ch[1].as_deref()];
        live.add(new, lost);
        if self.shared.charge_on.load(Ordering::Relaxed) {
            let values: [Option<Vec<f32>>; 2] = std::array::from_fn(|c| new[c].map(|d| to_values(s, c, d)));
            let values = values.each_ref().map(Option::as_deref);
            self.shared.charge.lock().unwrap().add_stream(s, source, values, lost, self.clock.unix());
        }
        let corrections = self.shared.corrections.lock().unwrap().clone();
        self.shared.timeline.lock().unwrap().add_stream(s, source, &corrections, new, lost, self.clock.unix());

        if s.roll() {
            let len = live.len().min(ROLL_SAMPLES);
            let values = live.values(s, live.len() - len, live.len());
            (self.back, self.shifted) = (len, 0);
            let now = live.end as f64 / rate;
            if let Some(f) = self.roll_frame(s, values, now, source) {
                self.publish(f);
            }
            self.clock.sleep(roll_pause(s));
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
        let corrections = self.shared.corrections.lock().unwrap().clone();
        let forcing = self.forcing;
        let Some(live) = &mut self.live else { return };
        let have = live.len();
        if have < 2 {
            return;
        }
        let (rate, dt) = (s.sample_rate(), 1.0 / s.sample_rate());
        // The record an ordinary capture would be, and where its trigger belongs.
        let record = ADC_SIZE;
        let expected = ADC_LEAD as f64 + s.hpos * SAMPLES as f64;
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
            filter(s, &corrections, dt, &mut values, &mut [None, None]);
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
        if let Some(mut f) = self.make_frame(s, values, expected, source, None) {
            f.hw_freq = hw_freq;
            if let Some(live) = &mut self.live {
                live.held = !auto;
            }
            self.shared.waiting.store(false, Ordering::Relaxed);
            self.publish(f);
        }
    }

    /// The newest samples as a moving trace, the last at the right edge.
    fn moving(&mut self, s: &Settings, mut ch: [Option<Vec<f32>>; 2], source: SourceKind) -> Option<Frame> {
        let len = ch.iter().flatten().map(Vec::len).max().filter(|&n| n >= 2)?;
        let dt = 1.0 / s.sample_rate();
        let mut unprocessed = [None, None];
        let corrections = self.shared.corrections.lock().unwrap().clone();
        filter(s, &corrections, dt, &mut ch, &mut unprocessed);
        self.seq += 1;
        Some(Frame {
            dt,
            t0: s.t_right() - (len - 1) as f64 * dt,
            ch,
            hw_freq: [None, None],
            triggered: false,
            rolling: true,
            source,
            seq: self.seq,
            time: self.clock.unix(),
            settings: *s,
            unprocessed,
            overload: [false; 2],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::nearest_tdiv;

    /// Run the demo signal for this long, by its clock, at this timebase.
    fn run_for(s: Settings, milliseconds: u64) -> (Arc<Shared>, Runner) {
        let shared = Shared::new(s, None);
        shared.scrollback.store(true, Ordering::Relaxed);
        // On a clock of its own: as fast as it computes, and the same on a slow machine.
        let clock = ownoscope_instruments::clock::Stepping::new(1.8e9);
        let mut runner = Runner::with_clock(shared.clone(), egui::Context::default(), clock.clone());
        while clock.passed() < Duration::from_millis(milliseconds) {
            runner.step();
        }
        (shared, runner)
    }

    fn demo(tdiv: f64, mode: TrigMode, level: f64) -> Settings {
        let mut s = Settings { tdiv_idx: nearest_tdiv(tdiv), source: SourcePref::Demo, ..Settings::default() };
        (s.trigger.mode, s.trigger.level) = (mode, level);
        s
    }

    #[test]
    fn only_what_the_program_can_trigger_is_read_without_gaps() {
        let mut s = demo(5e-3, TrigMode::Auto, 1.0);
        assert!(can(&s));
        s.tdiv_idx = nearest_tdiv(2e-3);
        assert!(!can(&s));
        s.tdiv_idx = nearest_tdiv(5e-3);
        s.trigger.external = true;
        assert!(!can(&s));
        // Roll mode triggers in the program anyway.
        s.tdiv_idx = nearest_tdiv(1.0);
        assert!(can(&s));
    }

    #[test]
    fn the_signal_is_kept_without_gaps_and_triggered() {
        let (shared, _) = run_for(demo(5e-3, TrigMode::Auto, 1.65), 700);
        let (a, b) = shared.timeline.lock().unwrap().span().unwrap();
        assert!(b - a > 0.4, "{}", b - a);
        let seen = shared.timeline.lock().unwrap().envelope(0, a, b, 50);
        assert!(seen.iter().all(Option::is_some), "{seen:?}");
        let f = shared.latest.lock().unwrap().clone().unwrap();
        assert!(f.triggered && !f.rolling);
        assert_eq!(f.ch[0].as_ref().unwrap().len(), ADC_SIZE);
        // The trigger is at the time 0, on a rising edge.
        let d = f.ch[0].as_ref().unwrap();
        assert!(f.value_at(d, -3e-5).unwrap() < 1.65 && f.value_at(d, 3e-5).unwrap() > 1.65);
        // And the capture is marked on what was read: cut out again it is the same.
        let timeline = shared.timeline.lock().unwrap();
        let again = timeline.capture(timeline.position(f.seq).unwrap()).unwrap();
        assert_eq!((again.t0, again.ch[0].as_ref()), (f.t0, Some(d)));
    }

    #[test]
    fn in_normal_mode_the_signal_is_kept_though_nothing_triggers() {
        // Far above the signal.
        let (shared, _) = run_for(demo(5e-3, TrigMode::Normal, 30.0), 400);
        let (a, b) = shared.timeline.lock().unwrap().span().unwrap();
        assert!(b - a > 0.2, "{}", b - a);
        let f = shared.latest.lock().unwrap().clone().unwrap();
        assert!(f.rolling && !f.triggered);
        assert!(shared.waiting.load(Ordering::Relaxed));
        assert!(shared.timeline.lock().unwrap().marks().is_empty());
    }

    #[test]
    fn a_single_shot_ends_on_a_trigger() {
        let (shared, _) = run_for(demo(5e-3, TrigMode::Single, 1.65), 400);
        assert!(shared.single_done.load(Ordering::Relaxed));
    }

    #[test]
    fn roll_mode_feeds_the_timeline_too() {
        let (shared, _) = run_for(demo(0.5, TrigMode::Auto, 1.65), 700);
        let (a, b) = shared.timeline.lock().unwrap().span().unwrap();
        assert!(b - a > 0.3, "{}", b - a);
        assert!(shared.latest.lock().unwrap().as_ref().unwrap().rolling);
    }

    #[test]
    fn fast_captures_are_placed_on_the_timeline_with_the_gaps_between() {
        let (shared, _) = run_for(demo(200e-6, TrigMode::Auto, 1.65), 300);
        let timeline = shared.timeline.lock().unwrap();
        let (a, b) = timeline.span().unwrap();
        let seen = timeline.envelope(0, a, b, 1000).iter().flatten().count();
        assert!(b - a > 0.1 && seen > 0 && seen < 800, "{} {seen}", b - a);
    }
}
