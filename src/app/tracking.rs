//! The generator and the spectrum together (run 94): tune the generator to a peak, take
//! the span of the spectrum to the Bode sweep, and track: step the Signal generator card's
//! source across the span while the spectrum holds its peaks.

use super::generator_card::Mode;
use super::*;
use crate::lang::{fill, tr};
use crate::tracking::{self, Step, Track};
use std::time::Duration;

/// What the tracking sweep holds between frames.
pub(super) struct TrackState {
    pub(super) running: Option<Track>,
    /// What the card was before: its frequency and whether it was on.
    restore: Option<(f64, bool)>,
    /// The frequency the card was set to last, to see a hand on the control.
    set: f64,
    /// Where the sweep goes: the number of steps and the captures kept at each.
    pub(super) steps: u32,
    pub(super) captures: u32,
    pub(super) note: String,
}

impl Default for TrackState {
    fn default() -> Self {
        TrackState { running: None, restore: None, set: 0.0, steps: 50, captures: 3, note: String::new() }
    }
}

impl OscApp {
    /// The frequency to tune to: the marker, or else the strongest peak.
    fn tuning_frequency(&self) -> Option<f64> {
        self.s.fft_marker.or_else(|| self.spectrum().and_then(|(s, _)| s.peak()).map(|p| p.0))
    }

    /// Set the card's source to the marker or the peak, and switch it on.
    pub(super) fn tune_generator(&mut self) {
        let Some(hz) = self.tuning_frequency() else {
            self.track.note = tr("Nothing to tune to: there is no peak yet.").into();
            return;
        };
        if self.track.running.is_some() {
            self.stop_tracking(tr("Tracking stopped: the generator was tuned by hand.").into());
        }
        self.s.generator.signal.hz = hz;
        if !self.s.generator.signal.shape.periodic() || self.s.generator.mode != Mode::Steady {
            self.s.generator.signal.shape = ownoscope_instruments::generators::Shape::Sine;
            self.s.generator.mode = Mode::Steady;
        }
        self.s.generator.sanitize();
        let shown = self.s.generator.signal.hz;
        self.track.note = fill(tr("Generator tuned to {}."), &[&fmt_si(shown, "Hz")]);
        if !self.generator.on {
            self.generator_on();
        }
    }

    /// Give the Bode window the span on screen, as the sweep's range.
    pub(super) fn span_to_bode(&mut self) {
        let max = self.spectrum().map_or(self.sample_rate() / 2.0, |(s, _)| s.max_hz());
        let (from, to) = self.spectrum_edges(max);
        (self.s.bode.from, self.s.bode.to) = (from, to);
        self.s.bode.source = super::bode_window::Source::Sweep;
        self.s.bode.sanitize();
        self.open.bode = true;
        self.track.note = fill(
            tr("Bode sweep range set to {} to {}."),
            &[&fmt_si(self.s.bode.from, "Hz"), &fmt_si(self.s.bode.to, "Hz")],
        );
    }

    pub(super) fn start_tracking(&mut self) {
        let g = &self.s.generator;
        let why = match () {
            () if !self.s.settings.running => Some(tr("Start the scope first: tracking needs captures.")),
            () if !self.s.fft => Some(tr("Open the spectrum first.")),
            () if !g.signal.shape.periodic() || g.mode != Mode::Steady => {
                Some(tr("Tracking needs a steady, repeating signal on the generator card."))
            }
            _ => None,
        };
        if let Some(why) = why {
            self.track.note = why.into();
            return;
        }
        let max = self.spectrum().map_or(self.sample_rate() / 2.0, |(s, _)| s.max_hz());
        let (from, to) = self.spectrum_edges(max);
        // What the source can do.
        let (lowest, highest) = g.source.range(&g.signal, g.rate);
        // Not below the first bin: a drive there says nothing on the spectrum.
        let bin = self.spectrum().map_or(0.0, |(s, _)| s.bin_hz);
        let frequencies = tracking::frequencies(from.max(lowest).max(bin), to.min(highest), self.track.steps);
        let (frequencies, record) = (
            frequencies.into_iter().filter(|f| (lowest..=highest).contains(f)).collect(),
            crate::settings::HDIVS * self.s.settings.tdiv(),
        );
        let (track, step) =
            Track::start(frequencies, self.track.captures, record, g.source.settle(), self.started.elapsed());
        self.track.restore = Some((g.signal.hz, self.generator.on));
        self.s.fft_mode = spectrum::TraceMode::PeakHold;
        self.clear_spectrum_hold();
        self.track.running = Some(track);
        self.track.note = tr("Tracking…").into();
        if !self.generator.on {
            self.generator_on();
        }
        self.take_track_step(step);
    }

    pub(super) fn stop_tracking(&mut self, note: String) {
        if self.track.running.take().is_none() {
            return;
        }
        // The peaks stay on screen in peak hold: they are what the sweep was for.
        if let Some((hz, on)) = self.track.restore.take() {
            self.s.generator.signal.hz = hz;
            if !on {
                self.generator_off(String::new());
            }
        }
        self.track.note = note;
    }

    fn take_track_step(&mut self, step: Step) {
        match step {
            Step::Wait => {}
            Step::Generate(hz) => {
                self.s.generator.signal.hz = hz;
                self.track.set = hz;
                // The source takes a moment: the card sends it on the next update.
                let now = self.started.elapsed() + Duration::from_millis(100);
                if let Some(t) = &mut self.track.running {
                    t.generated(now);
                }
            }
            Step::Done(text) => self.stop_tracking(text),
        }
    }

    /// A new capture for the tracking sweep.
    pub(super) fn track_frame(&mut self) {
        let Some(f) = self.frame.clone() else { return };
        let now = self.started.elapsed();
        let Some(t) = &mut self.track.running else { return };
        let step = t.frame(f.seq, now);
        self.take_track_step(step);
    }

    /// What ends a tracking sweep from outside.
    pub(super) fn check_tracking(&mut self) {
        let Some(t) = &self.track.running else { return };
        let now = self.started.elapsed();
        let why = match () {
            () if !self.generator.on => Some(tr("Tracking stopped: the generator went off.")),
            () if self.s.generator.signal.hz != self.track.set => {
                Some(tr("Tracking stopped: the generator was changed."))
            }
            () if !self.s.fft => Some(tr("Tracking stopped: the spectrum was closed.")),
            () if t.stalled(now) => Some(tr("Tracking gave up: no captures arrived.")),
            _ => None,
        };
        if let Some(why) = why {
            self.stop_tracking(why.into());
        }
    }

    /// The popup's rows: tune, take the span to Bode, track.
    pub(super) fn tracking_rows(&mut self, ui: &mut Ui) {
        let pal = self.ui_pal();
        ui_kit::name(ui, pal, tr("Generator"));
        ui.vertical(|ui| {
            if ui
                .button(tr("Tune to marker or peak"))
                .on_hover_text(tr("Sets the Signal generator card to this frequency and switches it on"))
                .clicked()
            {
                self.tune_generator();
            }
            if ui
                .button(tr("Sweep this span in Bode"))
                .on_hover_text(tr("Takes the frequencies on screen as the range of the Bode window's sweep"))
                .clicked()
            {
                self.span_to_bode();
            }
        });
        match self.track.running.as_ref().map(Track::progress) {
            Some((done, all)) => {
                ui.horizontal(|ui| {
                    if ui.button(tr("Stop tracking")).clicked() {
                        self.stop_tracking(tr("Tracking stopped.").into());
                    }
                    ui.label(format!("{done} / {all}"));
                });
            }
            None => {
                ui.vertical(|ui| {
                    if ui
                        .button(tr("Track this span"))
                        .on_hover_text(tr(
                            "Steps the generator card's source across the span and holds the peaks: what the \
                             thing under test does at each frequency, harmonics and spurs included",
                        ))
                        .clicked()
                    {
                        self.start_tracking();
                    }
                });
                ui.horizontal(|ui| {
                    let steps = egui::DragValue::new(&mut self.track.steps).range(2..=tracking::MOST_STEPS);
                    ui_kit::value_box(ui, 60.0, steps.suffix(tr(" steps")));
                    let kept = egui::DragValue::new(&mut self.track.captures).range(tracking::CAPTURES);
                    ui_kit::value_box(ui, 60.0, kept.suffix(tr(" captures each")));
                });
            }
        }
        if !self.track.note.is_empty() {
            ui.label(RichText::new(self.track.note.clone()).weak().small());
        }
    }
}
