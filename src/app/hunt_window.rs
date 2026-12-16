//! The trigger hunt: step the trigger level (and holdoff) until the scope triggers, with
//! nobody at the screen, and stop on the capture it caught.

use super::tool_window::contents;
use super::*;
use crate::hunt::{Hunt, MOST_DWELL, MOST_STEPS, Step};
use crate::lang::{fill, tr};

/// What a hunt in progress, or the last one, has to show.
#[derive(Default)]
pub(super) struct HuntState {
    pub running: Option<Hunt>,
    /// How it went, or what is wrong.
    pub note: String,
    /// The newest capture looked at.
    seen: u64,
    /// The capture that triggered, until it is put on screen.
    catch: Option<Arc<crate::acquisition::Frame>>,
}

/// A level in volts.
fn volts(v: &mut f64) -> egui::DragValue<'_> {
    egui::DragValue::new(v).speed(0.02).suffix(" V").max_decimals(3)
}

impl OscApp {
    pub(super) fn start_hunt(&mut self) {
        let (_, bad) = self.s.hunt.holdoff_list();
        if !bad.is_empty() {
            self.hunt.note = fill(tr("Not a holdoff between 100 ns and 30 s: {}"), &[&bad.join(", ")]);
            return;
        }
        self.cancel_auto_set();
        self.close_capture();
        self.stop_sweep(tr("Sweep stopped.").into());
        let (hunt, step) = Hunt::start(&self.s.hunt, self.s.settings, self.started.elapsed());
        // Captures between two looks must not be missed.
        self.core().send(Command::KeepRecent(32));
        self.hunt.seen = self.core().latest().map_or(0, |f| f.seq);
        self.hunt.running = Some(hunt);
        self.hunt.note.clear();
        self.take_hunt_step(step);
    }

    /// End the hunt and put the scope's settings back.
    pub(super) fn stop_hunt(&mut self, note: String) {
        let Some(hunt) = self.hunt.running.take() else { return };
        self.s.settings = hunt.original;
        self.hunt.note = note;
        self.reset_statistics();
    }

    fn take_hunt_step(&mut self, step: Step) {
        match step {
            Step::Wait => {}
            Step::Apply(s) => self.s.settings = s,
            Step::Done(text) => self.stop_hunt(text),
            Step::Caught { level, holdoff, tries } => {
                let Some(hunt) = self.hunt.running.take() else { return };
                // Stopped on the capture, at the settings that caught it.
                self.s.settings = hunt.wanted;
                self.s.settings.running = false;
                self.push_settings();
                self.reset_statistics();
                if let Some(f) = self.hunt.catch.take() {
                    self.show_seq(f.seq);
                    if self.past.scroll.is_none() {
                        self.frame = Some(f);
                        self.analyzed = None;
                    }
                }
                self.hunt.note = fill(
                    tr("Caught at {} with a holdoff of {}, after {} tries. The scope is stopped on the capture."),
                    &[&fmt_si(level, "V"), &fmt_si(holdoff, "s"), &tries],
                );
                self.message = Some(self.hunt.note.clone());
            }
        }
    }

    /// Each time round: new captures, the time, and what ends a hunt from outside.
    pub(super) fn check_hunt(&mut self) {
        let now = self.started.elapsed();
        let Some(hunt) = &self.hunt.running else { return };
        if self.s.settings != hunt.wanted || self.auto.is_some() {
            // Touching a control takes over, as with auto set.
            let kept = self.s.settings;
            self.stop_hunt(tr("Hunt stopped: the settings were changed.").into());
            self.s.settings.running = kept.running;
            return;
        }
        let frames = self.core().recent().read().newer_than(self.hunt.seen);
        for f in frames {
            self.hunt.seen = self.hunt.seen.max(f.seq);
            let Some(hunt) = &mut self.hunt.running else { return };
            let step = hunt.frame(&f);
            if matches!(step, Step::Caught { .. }) {
                self.hunt.catch = Some(f);
                self.take_hunt_step(step);
                return;
            }
        }
        let Some(hunt) = &mut self.hunt.running else { return };
        let step = hunt.tick(now);
        self.take_hunt_step(step);
    }

    pub(super) fn hunt_window(&mut self, ctx: &egui::Context) {
        if !self.show_hunt {
            // Nothing hunts behind a closed window.
            self.stop_hunt(tr("Hunt stopped.").into());
            return;
        }
        if self.hunt.running.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        tool_window("Trigger hunt").default_size([440.0, 380.0]).show(
            self,
            ctx,
            |app| &mut app.show_hunt,
            Self::hunt_body,
        );
    }

    fn hunt_body(&mut self, ui: &mut Ui) {
        let mut setup = self.s.hunt.clone();
        let ui_pal = self.ui_pal();
        let pal = self.screen_pal();
        let hunting = self.hunt.running.is_some();
        let source = self.s.settings.trigger.source;
        let (mut start, mut stop) = (false, false);
        contents(ui, |ui| {
            ui_kit::group(ui, ui_pal, |ui| {
                ui.add_enabled_ui(!hunting, |ui| {
                    let words = [tr("Levels"), tr("Holdoffs"), tr("Wait at each step"), tr("Passes")];
                    let column = ui_kit::column(ui, &words);
                    ui_kit::line(ui, ui_pal, column, tr("Levels"), |ui| {
                        ui_kit::value_box(ui, 80.0, volts(&mut setup.from));
                        ui.label(tr("to"));
                        ui_kit::value_box(ui, 80.0, volts(&mut setup.to));
                        ui.label(tr("in"));
                        let steps = egui::DragValue::new(&mut setup.steps).range(1..=MOST_STEPS).suffix(tr(" steps"));
                        ui_kit::value_box(ui, 80.0, steps);
                    });
                    ui_kit::line(ui, ui_pal, column, tr("Holdoffs"), |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut setup.holdoffs)
                                .hint_text(tr("as set, or a list: 100 ns, 2 ms, 1 s"))
                                .desired_width(ui.available_width().min(260.0)),
                        );
                    });
                    ui_kit::line(ui, ui_pal, column, tr("Wait at each step"), |ui| {
                        let wait =
                            egui::DragValue::new(&mut setup.dwell).range(0.1..=MOST_DWELL).speed(0.1).suffix(" s");
                        ui_kit::value_box(ui, 80.0, wait);
                    });
                    ui_kit::line(ui, ui_pal, column, tr("Passes"), |ui| {
                        let mut forever = setup.passes == 0;
                        if ui_kit::chip(ui, ui_pal, &mut forever, tr("Until caught")).clicked() {
                            setup.passes = if forever { 0 } else { 1 };
                        }
                        if !forever {
                            let n = egui::DragValue::new(&mut setup.passes).range(1..=10_000);
                            ui_kit::value_box(ui, 70.0, n);
                        }
                    });
                });
                ui.horizontal_wrapped(|ui| {
                    if hunting {
                        stop = ui.button(tr("■ Stop hunt")).clicked();
                    } else {
                        start = ui
                            .add_enabled(self.opened.is_none(), egui::Button::new(tr("▶ Start hunt")))
                            .on_hover_text(tr("Normal mode, one level after the other, until the scope triggers"))
                            .clicked();
                    }
                    ui.label(fill(tr("Triggers on CH{}"), &[&(source.index() + 1)]));
                });
            });
            ui.label(
                RichText::new(tr("Choose levels beyond the swing of the ordinary signal, or its first edge ends the \
                     hunt; levels beyond five divisions of the screen are left out. The scope is put in Normal mode and set back when the hunt ends; it stops on the capture \
                     that triggered."))
                .weak()
                .small(),
            );
            if let Some(h) = &self.hunt.running {
                let (step, pass) = h.place();
                let (level, holdoff) = h.trying();
                ui.label(fill(
                    tr("Step {} of {}, pass {}: {} with a holdoff of {}; {} s so far"),
                    &[
                        &step,
                        &h.steps(),
                        &pass,
                        &fmt_si(level, "V"),
                        &fmt_si(holdoff, "s"),
                        &format!("{:.0}", h.elapsed(self.started.elapsed())),
                    ],
                ));
            }
            if !self.hunt.note.is_empty() {
                ui.label(RichText::new(&self.hunt.note).color(pal.overload));
            }
        });
        self.s.hunt = setup;
        if start {
            self.start_hunt();
        }
        if stop {
            self.stop_hunt(tr("Hunt stopped.").into());
        }
    }
}
