//! The self-calibration window.

use super::ui_kit;
use super::*;
use crate::calibration;
use crate::lang::tr;

/// What the calibration window's amplification part is set to.
pub(super) struct State {
    /// What the calibration window's amplification part is set to.
    pub(super) gain_channel: usize,
    pub(super) gain_volts: f64,
}

impl Default for State {
    fn default() -> Self {
        State { gain_channel: 0, gain_volts: 3.3 }
    }
}

impl OscApp {
    pub(super) fn open_calibration(&mut self) {
        self.open.calibration = true;
    }

    pub(super) fn calibration_dialog(&mut self, ctx: &egui::Context) {
        if !self.open.calibration {
            return;
        }
        let state = self.core().calibration();
        let connected = matches!(self.status(), Status::Connected(_));
        let own = self.core().own_calibration();
        let busy = matches!(state, CalState::Start | CalState::Gain(..) | CalState::Reset | CalState::Running(_));
        let (mut ask, mut close) = (None, false);
        let pal = self.ui_pal();
        let channels = [0, 1].map(|c| (c, RichText::new(format!("CH{}", c + 1)).color(self.ui_colours().ch(c))));
        let modal = ui_kit::dialog(ctx, egui::Id::unique("calibration"), 460.0, tr("Calibration"), |ui| {
            ui_kit::group(ui, pal, |ui| {
                ui.label(RichText::new(tr("Zero line")).semibold());
                ui.add_space(6.0);
                ui.label(tr(
                    "Sets where 0 V appears, for every range of both channels and wherever the trace is moved. \
                 It takes under a minute. The result is kept on this computer; nothing is written to the \
                 scope.",
                ));
                ui.add_space(6.0);
                ui.label(
                    RichText::new(tr("Disconnect everything from CH1 and CH2 first, and let the scope warm up."))
                        .semibold(),
                );
                ui.add_space(6.0);
                let in_use = match (connected, own) {
                    (false, _) => tr("No scope is connected."),
                    (true, false) => tr("In use now: the factory calibration."),
                    (true, true) => tr("In use now: your own calibration of this scope."),
                };
                ui.label(RichText::new(in_use).weak());
            });
            ui.add_space(6.0);
            ui_kit::group(ui, pal, |ui| {
                ui.label(RichText::new(tr("Amplification, from a known voltage")).semibold());
                ui.label(tr(
                    "Put a steady voltage you know (measured with a good meter) straight on one input, no ×10 \
                 probe, and enter it. The ranges it fills between 1.5 and 4.6 divisions are set; repeat \
                 with other voltages for other ranges.",
                ));
                ui.horizontal(|ui| {
                    ui_kit::segmented(ui, pal, &mut self.calibration.gain_channel, &channels);
                    let volts = egui::DragValue::new(&mut self.calibration.gain_volts)
                        .speed(0.001)
                        .range(-23.0..=23.0)
                        .max_decimals(4)
                        .suffix(" V");
                    ui_kit::value_box(ui, 90.0, volts);
                    let fits = calibration::gain_ranges(self.calibration.gain_volts);
                    ui.add_enabled_ui(connected && !busy && !fits.is_empty(), |ui| {
                        if ui.button(tr("Set amplification")).clicked() {
                            ask = Some(CalState::Gain(self.calibration.gain_channel, self.calibration.gain_volts));
                        }
                    });
                    let names: Vec<String> =
                        fits.iter().map(|&vb| format!("{}/div", fmt_knob(VDIV[vb], "V"))).collect();
                    let text = if names.is_empty() { tr("fits no range").into() } else { names.join(", ") };
                    ui.label(RichText::new(text).weak());
                });
            });
            match &state {
                CalState::Done(text) => {
                    ui.add_space(6.0);
                    ui.label(text);
                }
                CalState::Failed(e) => {
                    ui.add_space(6.0);
                    ui.colored_label(self.ui_pal().error, e);
                }
                CalState::Running(done) => {
                    ui.add_space(6.0);
                    ui.add(egui::ProgressBar::new(*done).show_percentage());
                }
                _ => {}
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if !busy {
                    ui.add_enabled_ui(connected, |ui| {
                        if ui.button(RichText::new(tr("Zero line")).semibold()).clicked() {
                            ask = Some(CalState::Start);
                        }
                        if own
                            && ui
                                .button(tr("Use factory values"))
                                .on_hover_text(tr("Delete your calibration"))
                                .clicked()
                        {
                            ask = Some(CalState::Reset);
                        }
                    });
                }
                close = ui.button(if busy { tr("Cancel") } else { tr("Close") }).clicked();
            });
        });
        if let Some(state) = ask {
            self.core().send(Command::Calibrate(state));
        }
        // A click beside the window must not stop a running calibration.
        if close || (modal.should_close() && !busy) {
            self.core().send(Command::Calibrate(CalState::Idle));
            self.open.calibration = false;
        }
    }
}
