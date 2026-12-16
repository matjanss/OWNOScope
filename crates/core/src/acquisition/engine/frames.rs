//! Building the frame that is shown from a capture or a rolling trace.

use super::*;

impl Engine {
    /// Build a frame from raw volts: filter, align on the software trigger, average.
    pub(in crate::acquisition) fn make_frame<const N: usize>(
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
        let corrections = self.shared.corrections.locked().clone();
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
            false => std::array::from_fn(|c| if c == t.source.index() { find(s, &ch[c]) } else { None }),
        };
        let cross = places[t.source].or_else(|| places.iter().flatten().next().copied());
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
        let software = self.shared.soft.locked().condition.is_some();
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
    pub(in crate::acquisition) fn roll_frame<const N: usize>(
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
        let corrections = self.shared.corrections.locked().clone();
        filter(s, &corrections, dt, &mut ch, &mut unprocessed);
        // Samples before and after the trigger point on screen.
        let before = s.hpos * s.screen_samples() as f64;
        let after = s.screen_samples() as f64 - before;
        let roll = self.roll.as_mut()?;
        let soft = self.shared.soft.locked().condition.clone();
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
}
