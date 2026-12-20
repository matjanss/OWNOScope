//! Recording every sample to a file.

use super::*;

impl Engine {
    /// Carry out what is asked of the recording. True while there is one: it takes
    /// the place of the ordinary captures.
    pub(in crate::acquisition) fn record_step(
        &mut self,
        s: &Settings,
        mut scope: Option<&mut (dyn Scope + 'static)>,
    ) -> bool {
        let state = self.shared.record.locked().clone();
        match state {
            RecordState::Start(path, seconds) => match self.start_recording(s, scope.as_deref_mut(), &path, seconds) {
                Ok(taping) => {
                    self.taping = Some(Box::new(taping));
                    self.roll = None;
                    self.live = None;
                    self.shared.timeline.locked().cut();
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

    pub(in crate::acquisition) fn set_record(&self, state: RecordState) {
        let mut record = self.shared.record.locked();
        // A stop asked for meanwhile is not to be lost.
        if !(*record == RecordState::Stop && matches!(state, RecordState::Running(_))) {
            *record = state;
        }
        let now = record.clone();
        drop(record);
        self.shared.emit(api::Event::Record(now));
    }

    pub(in crate::acquisition) fn start_recording(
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
        let Some(streaming) = scope.capabilities().streaming else {
            return Err("this scope cannot hand out every sample".into());
        };
        if rate > streaming.up_to {
            return Err(match self.source {
                SourceKind::Sound => "the sound input records at its own rate: choose the timebase that fits it".into(),
                _ => "too fast to keep up with: choose 5 ms/div or slower".into(),
            });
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
            wide: (scope.capabilities().bits > 8).then(Default::default),
            limit: seconds.map(|t| (t * rate).round().max(1.0) as u64),
            shown: None,
        })
    }

    /// Fetch the samples that are new and write them. True once the length asked for
    /// is reached.
    pub(in crate::acquisition) fn record_samples(
        &mut self,
        scope: Option<&mut (dyn Scope + 'static)>,
    ) -> Result<bool, String> {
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
        if let Some(wide) = &mut t.wide {
            for (c, d) in values(&s, &chunk.channels).into_iter().enumerate() {
                if gap {
                    wide[c].clear();
                }
                wide[c].extend(d.unwrap_or_default());
                let over = wide[c].len().saturating_sub(ROLL_SAMPLES);
                wide[c].drain(..over);
            }
        } else {
            for (c, d) in counts(&s, &chunk.channels).into_iter().enumerate() {
                let kept = &mut t.newest[c];
                if gap {
                    kept.clear();
                }
                kept.extend(d.unwrap_or_default());
                kept.drain(..kept.len().saturating_sub(ROLL_SAMPLES));
            }
        }
        let seen: [Option<Vec<f32>>; MAX_CHANNELS] = std::array::from_fn(|c| {
            s.ch[c].on.then(|| match &t.wide {
                Some(wide) => wide[c].clone(),
                None => to_values(&s, c, &t.newest[c]),
            })
        });
        // Not beyond the length asked for.
        let left = t.limit.map(|l| l.saturating_sub(t.recording.progress.samples + t.recording.progress.lost));
        let take = left.map_or(new as u64, |l| l.saturating_sub(lost).min(new as u64)) as usize;
        if self.shared.gapless() && t.wide.is_none() {
            let counts: [Option<Vec<i16>>; MAX_CHANNELS] = std::array::from_fn(|c| {
                let d = seen[c].as_ref()?;
                Some(
                    d[d.len().saturating_sub(new)..]
                        .iter()
                        .map(|&v| s.ch[c].counts_at(v as f64, s.counts_per_div()))
                        .collect(),
                )
            });
            let counts: [Option<&[i16]>; MAX_CHANNELS] = std::array::from_fn(|c| counts[c].as_deref());
            let corrections = self.shared.corrections.locked().clone();
            self.shared.timeline.locked().add_stream(&s, t.source, &corrections, counts, lost, self.clock.unix());
        }
        let fresh = seen.each_ref().map(|d| d.as_ref().map(|d| &d[d.len().saturating_sub(new)..]));
        let source = t.source;
        if self.shared.charge_on.load(Ordering::Relaxed) {
            self.shared.charge.locked().add_stream(&s, source, fresh, lost, self.clock.unix());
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
    pub(in crate::acquisition) fn recorded_frame(
        &mut self,
        s: &Settings,
        ch: [Option<Vec<f32>>; MAX_CHANNELS],
    ) -> Option<Frame> {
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
    pub(in crate::acquisition) fn finish_recording(&mut self, why: &str) {
        let Some(t) = self.taping.take() else {
            let mut record = self.shared.record.locked();
            if *record == RecordState::Stop {
                *record = RecordState::Idle;
            }
            return;
        };
        // The scope is set up afresh for what comes next.
        self.scope_gen = 0;
        self.roll = None;
        self.shared.timeline.locked().cut();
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
}
