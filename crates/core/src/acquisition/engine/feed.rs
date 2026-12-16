//! Where a capture goes: shown, kept on the timeline, judged by the mask, counted.

use super::*;

impl Engine {
    /// Run `count` on the charge count, while it is wanted.
    pub(in crate::acquisition) fn charge(&self, count: impl FnOnce(&mut Charge)) {
        if self.shared.charge_on.load(Ordering::Relaxed) {
            count(&mut self.shared.charge.locked());
        }
    }

    pub(in crate::acquisition) fn publish(&mut self, frame: Frame) {
        // What is read without gaps is counted sample by sample already.
        if self.live.is_none() && self.taping.is_none() {
            self.charge(|c| c.add_capture(&frame));
        }
        // A capture the software trigger does not want ends here. Roll mode has looked
        // already, and a forced capture is wanted as it is.
        let software = {
            let mut soft = self.shared.soft.locked();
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
        self.shared.recent.locked().push(frame.clone());
        let failed = self.judge(&frame);
        self.keep(&frame, Some(Flags { matched: software && !self.forcing, failed }));
        // Here, not in the window, which draws nothing while it is minimised.
        if self.shared.log_running.load(Ordering::Relaxed)
            && let Some(log) = self.shared.logger.locked().as_mut()
        {
            log.add(&frame);
        }
        *self.shared.latest.locked() = Some(frame);
        self.shared.frames.fetch_add(1, Ordering::Relaxed);
        let mut s = self.shared.settings.locked();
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
    pub(in crate::acquisition) fn keep(&mut self, frame: &Frame, flags: Option<Flags>) {
        // A moving trace is no capture, and a recording's samples are kept already.
        if frame.rolling || self.taping.is_some() {
            return;
        }
        let corrections = self.shared.corrections.locked().clone();
        let scrollback = self.shared.scrollback.load(Ordering::Relaxed);
        let mut timeline = self.shared.timeline.locked();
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
    pub(in crate::acquisition) fn judge(&mut self, frame: &Arc<Frame>) -> bool {
        let mut test = self.shared.mask.locked();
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
}
