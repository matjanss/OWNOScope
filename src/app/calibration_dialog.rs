//! The self-calibration window.

use super::*;

impl OscApp {
    pub(super) fn open_calibration(&mut self) {
        self.calibration_open = true;
    }

    pub(super) fn calibration_dialog(&mut self, ctx: &egui::Context) {
        if !self.calibration_open {
            return;
        }
        let state = self.shared.calibration.lock().unwrap().clone();
        let connected = matches!(*self.shared.status.lock().unwrap(), Status::Connected(_));
        let own = self.shared.own_calibration.load(Ordering::Relaxed);
        let busy = matches!(state, CalState::Start | CalState::Reset | CalState::Running(_));
        let (mut ask, mut close) = (None, false);
        let modal = egui::Modal::new(egui::Id::unique("calibration")).show(ctx, |ui| {
            ui.set_width(460.0);
            ui.heading("Self-calibration");
            ui.add_space(6.0);
            ui.label(
                "Sets where 0 V appears, for every range of both channels and wherever the trace is moved. \
                 It takes under a minute. The result is kept on this computer; nothing is written to the \
                 scope. The amplification stays as the factory set it.",
            );
            ui.add_space(6.0);
            ui.label(
                RichText::new("Disconnect everything from CH1 and CH2 first, and let the scope warm up.").strong(),
            );
            ui.add_space(6.0);
            let in_use = match (connected, own) {
                (false, _) => "No scope is connected.",
                (true, false) => "In use now: the factory calibration.",
                (true, true) => "In use now: your own calibration of this scope.",
            };
            ui.label(RichText::new(in_use).weak());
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
                        if ui.button(RichText::new("Start").strong()).clicked() {
                            ask = Some(CalState::Start);
                        }
                        if own && ui.button("Use factory values").on_hover_text("Delete your calibration").clicked() {
                            ask = Some(CalState::Reset);
                        }
                    });
                }
                close = ui.button(if busy { "Cancel" } else { "Close" }).clicked();
            });
        });
        if let Some(state) = ask {
            *self.shared.calibration.lock().unwrap() = state;
        }
        // A click beside the window must not stop a running calibration.
        if close || (modal.should_close() && !busy) {
            *self.shared.calibration.lock().unwrap() = CalState::Idle;
            self.calibration_open = false;
        }
    }
}
