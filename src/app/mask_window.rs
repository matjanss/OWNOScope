//! The mask test's window, its drawing on the screen, and what a failure does.

use crate::settings::MAX_CHANNELS;
use super::controls::channel_options;
use super::tool_window::contents;
use super::*;
use crate::lang::{fill, tr};
use crate::mask::{Envelope, Zone};

/// How the next mask is made.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct MaskSetup {
    pub channel: usize,
    /// Room to either side, in time divisions.
    pub time: f64,
    /// Room above and below, in the channel's divisions.
    pub level: f64,
}

impl Default for MaskSetup {
    fn default() -> Self {
        MaskSetup { channel: 0, time: 0.2, level: 0.4 }
    }
}

impl MaskSetup {
    pub fn sanitize(&mut self) {
        self.channel = self.channel.min(MAX_CHANNELS - 1);
        let within = |v: f64, usual: f64| if v.is_finite() { v.clamp(0.0, 5.0) } else { usual };
        self.time = within(self.time, 0.2);
        self.level = within(self.level, 0.4);
    }
}

impl OscApp {
    /// Make the limits of a channel from the capture on screen.
    pub(super) fn make_mask(&mut self) {
        let setup = self.s.mask;
        let (from, to) = self.span();
        let envelope = self.frame.as_ref().and_then(|f| {
            let level = setup.level * f.settings.ch[setup.channel].vdiv();
            Envelope::around(f, setup.channel, from, to, setup.time * f.settings.tdiv(), level)
        });
        let Some(envelope) = envelope else {
            self.message = Some(format!("CH{} has nothing on screen to make a mask from.", setup.channel + 1));
            return;
        };
        let mut mask = self.core().mask().read().mask.clone();
        mask.envelopes.retain(|e| e.channel != setup.channel);
        mask.envelopes.push(envelope);
        self.core().send(Command::Mask(MaskCommand::Set(mask)));
    }

    /// An area dragged on the screen that the trace has to stay out of.
    pub(super) fn add_zone(&mut self, time: [f64; 2], level: [f64; 2]) {
        let order = |[a, b]: [f64; 2]| [a.min(b), a.max(b)];
        let mut mask = self.core().mask().read().mask.clone();
        mask.zones.push(Zone { channel: self.s.mask.channel, time: order(time), level: order(level) });
        self.core().send(Command::Mask(MaskCommand::Set(mask)));
        self.drawing_zone = false;
    }

    /// A failure that stops the test also stops the scope, on the capture that failed.
    pub(super) fn check_mask(&mut self) {
        let failed = self.core().mask().read().halted.clone();
        let Some(f) = failed else { return };
        self.cancel_auto_set();
        self.s.settings.running = false;
        // Before the capture thread is let go again, it has to know that it is stopped.
        self.push_settings();
        self.core().send(Command::Mask(MaskCommand::Seen));
        self.show_seq(f.seq);
        if self.scroll.is_none() {
            self.frame = Some(f);
            self.analyzed = None;
        }
        self.show_mask = true;
        self.message = Some(tr("The mask test stopped the scope on a failing capture.").into());
    }

    /// The failing captures still on the timeline, as places among its marks.
    pub(super) fn failures(&self) -> Vec<usize> {
        let timeline = self.core().timeline().read();
        timeline.marks().iter().enumerate().filter(|(_, m)| m.flags.failed).map(|(i, _)| i).collect()
    }

    /// Look at the failing capture before the one on screen, or at the newest.
    pub(super) fn show_failure(&mut self) {
        let failures = self.failures();
        let here = self.scroll.as_ref().and(self.mark_place()).map(|p| p.0);
        let before = failures.iter().rev().find(|&&i| here.is_none_or(|at| i < at));
        if let Some(&i) = before.or(failures.last()) {
            self.show_mark(i);
        }
    }

    /// The limits and zones on the screen.
    pub(super) fn draw_mask(
        &self,
        painter: &egui::Painter,
        here: [bool; MAX_CHANNELS],
        t_to_x: &dyn Fn(f64) -> f32,
        v_to_y: &dyn Fn(usize, f64) -> f32,
    ) {
        let test = self.core().mask().read();
        if !(self.show_mask || test.running) {
            return;
        }
        let pal = self.screen_pal();
        let st = self.st();
        for e in test.mask.envelopes.iter().filter(|e| here[e.channel] && st.ch[e.channel].on) {
            for limit in [&e.lower, &e.upper] {
                // Every few samples are enough for a line on screen.
                let step = (limit.len() / 1000).max(1);
                let points: Vec<Pos2> = limit
                    .iter()
                    .enumerate()
                    .step_by(step)
                    .map(|(i, &v)| pos2(t_to_x(e.t0 + i as f64 * e.dt), v_to_y(e.channel, v as f64)))
                    .collect();
                painter.add(egui::Shape::line(points, Stroke::new(1.0, pal.overload.gamma_multiply(0.8))));
            }
        }
        for z in test.mask.zones.iter().filter(|z| here[z.channel] && st.ch[z.channel].on) {
            let area = Rect::from_two_pos(
                pos2(t_to_x(z.time[0]), v_to_y(z.channel, z.level[0])),
                pos2(t_to_x(z.time[1]), v_to_y(z.channel, z.level[1])),
            );
            painter.rect_filled(area, 0.0, pal.overload.gamma_multiply(0.22));
            painter.rect_stroke(area, 0.0, Stroke::new(1.0, pal.overload), StrokeKind::Inside);
            let name = format!("CH{}", z.channel + 1);
            painter.text(area.left_top() + vec2(3.0, 2.0), Align2::LEFT_TOP, name, FontId::monospace(11.0), pal.text);
        }
    }

    pub(super) fn mask_window(&mut self, ctx: &egui::Context) {
        if !self.show_mask {
            self.drawing_zone = false;
            return;
        }
        tool_window("Mask test").default_size([360.0, 470.0]).show(
            self,
            ctx,
            |app| &mut app.show_mask,
            Self::mask_body,
        );
    }

    fn mask_body(&mut self, ui: &mut Ui) {
        let mut setup = self.s.mask;
        let pal = self.screen_pal();
        let ui_pal = self.ui_pal();
        let overload = ui_pal.overload;
        let channels = channel_options(&self.s.settings, self.ui_colours());
        let (mut make, mut failures) = (false, false);
        contents(ui, |ui| {
            let limits = |ui: &mut Ui| {
                ui_kit::form(ui, "mask_grid", |ui| {
                    ui_kit::row(ui, ui_pal, tr("Channel"), |ui| {
                        ui_kit::segmented(ui, ui_pal, &mut setup.channel, &channels);
                    });
                    let room =
                        |v| egui::DragValue::new(v).speed(0.01).range(0.0..=5.0).suffix(" div").fixed_decimals(2);
                    ui_kit::row(ui, ui_pal, tr("Room sideways"), |ui| {
                        ui_kit::value_box(ui, 80.0, room(&mut setup.time));
                    });
                    ui_kit::row(ui, ui_pal, tr("Room up and down"), |ui| {
                        ui_kit::value_box(ui, 80.0, room(&mut setup.level));
                    });
                });
                ui.horizontal_wrapped(|ui| {
                    make = ui
                        .button(tr("Make from this capture"))
                        .on_hover_text(tr("Limits around the channel's trace on screen"))
                        .clicked();
                    if ui_kit::chip(ui, ui_pal, &mut self.drawing_zone, tr("Draw a zone"))
                        .on_hover_text(tr("Then drag over the screen: the trace must stay out of that area"))
                        .changed()
                    {
                        self.drawing_trigger_zone = false;
                    }
                });
                let test = self.core().mask().read().clone();
                let mut remove = None;
                for (i, z) in test.mask.zones.iter().enumerate() {
                    ui.horizontal(|ui| {
                        let unit = self.s.settings.ch[z.channel].unit();
                        ui.label(
                            RichText::new(format!(
                                "Zone CH{}: {} to {}, {} to {}",
                                z.channel + 1,
                                fmt_si(z.time[0], "s"),
                                fmt_si(z.time[1], "s"),
                                fmt_unit(z.level[0], unit),
                                fmt_unit(z.level[1], unit)
                            ))
                            .small(),
                        );
                        if ui.small_button("×").on_hover_text(tr("Remove this zone")).clicked() {
                            remove = Some(i);
                        }
                    });
                }
                if let Some(i) = remove {
                    let mut mask = test.mask.clone();
                    mask.zones.remove(i);
                    self.core().send(Command::Mask(MaskCommand::Set(mask)));
                }
                for e in &test.mask.envelopes {
                    ui.label(RichText::new(fill(tr("Limits on CH{}"), &[&(e.channel + 1)])).small());
                }
                if !test.mask.is_empty() && ui.button(tr("Remove the mask")).clicked() {
                    self.core().send(Command::Mask(MaskCommand::Running(false)));
                    self.core().send(Command::Mask(MaskCommand::Set(Default::default())));
                }
            };
            ui_kit::group(ui, ui_pal, limits);
            let results = |ui: &mut Ui| {
                let mut test = self.core().mask().read().clone();
                let core = self.core().clone();
                if ui_kit::toggle_row(ui, ui_pal, &mut test.stop_on_fail, tr("Stop on a failure")).changed() {
                    core.send(Command::Mask(MaskCommand::StopOnFail(test.stop_on_fail)));
                }
                if ui_kit::toggle_row(ui, ui_pal, &mut test.beep, tr("Beep on a failure")).changed() {
                    core.send(Command::Mask(MaskCommand::Beep(test.beep)));
                }
                ui.horizontal(|ui| {
                    if test.running {
                        if ui.button(tr("■ Stop test")).clicked() {
                            core.send(Command::Mask(MaskCommand::Running(false)));
                        }
                    } else if ui.add_enabled(!test.mask.is_empty(), egui::Button::new(tr("▶ Start test"))).clicked() {
                        core.send(Command::Mask(MaskCommand::Running(true)));
                        self.s.settings.running = true;
                    }
                    if ui.button(tr("Reset counts")).clicked() {
                        core.send(Command::Mask(MaskCommand::ResetCounts));
                    }
                });
                let total = test.passed + test.failed;
                let verdict = match (total, test.failed) {
                    (0, _) => RichText::new(tr("Nothing tested yet")).weak(),
                    (_, 0) => RichText::new(tr("PASS")).color(pal.connected).semibold().size(22.0),
                    _ => RichText::new(tr("FAIL")).color(overload).semibold().size(22.0),
                };
                ui.label(verdict);
                let share = if total > 0 { test.failed as f64 / total as f64 * 100.0 } else { 0.0 };
                ui.label(
                    RichText::new(format!(
                        "{total:>6} tested   {:>6} passed\n{:>6} failed ({share:>6.2} %)",
                        test.passed, test.failed
                    ))
                    .monospace(),
                );
                let kept = self.failures().len();
                failures = ui
                    .add_enabled(kept > 0, egui::Button::new(fill(tr("Look at the failures ({})"), &[&kept])))
                    .on_hover_text(tr("Shows the newest, then at each click the one before"))
                    .clicked();
                ui.label(
                    RichText::new(tr("Only triggered captures are judged: use a trigger that holds the signal still."))
                        .weak()
                        .small(),
                );
            };
            ui_kit::group(ui, ui_pal, results);
        });
        self.s.mask = setup;
        if make {
            self.make_mask();
        }
        if failures {
            self.show_failure();
        }
    }
}
