//! The first time a driver that is untried on a real scope is used: asking whether to
//! log what is said to the instrument, for the report when something is wrong.

use super::ui_kit;
use super::*;
use crate::lang::tr;

impl OscApp {
    /// Once per frame, after the other questions.
    pub(super) fn log_question(&mut self, ctx: &egui::Context) {
        if self.dialog_log {
            return self.draw_log_question(ctx);
        }
        // Only the real window asks, and one question at a time.
        if !self.updates.enabled
            || self.s.check_updates.is_none()
            || self.updates.asking()
            || self.s.scpi_log_asked
            || self.log_question_later
            || !matches!(self.status(), Status::Connected(_))
            || !self.core().untried_driver()
            || ownoscope_instruments::link::log::path().is_some()
        {
            return;
        }
        self.draw_log_question(ctx);
    }

    fn draw_log_question(&mut self, ctx: &egui::Context) {
        let mut answer = None;
        let modal =
            ui_kit::dialog(ctx, egui::Id::unique("log question"), 480.0, tr("Log this scope's traffic?"), |ui| {
                ui.label(tr("The driver for this scope has not been tried on a real one, so something may be wrong. \
                 A log of what is said to the scope shows what, if you report it."));
                ui.add_space(6.0);
                ui.label(tr("The log is a file on this computer; nothing is sent anywhere. It holds the scope's \
                 serial number and network address."));
                ui.add_space(6.0);
                ui.label(RichText::new(tr("You can change this later under Settings → Scope connection.")).weak());
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.button(RichText::new(tr("Log it")).semibold()).clicked() {
                        answer = Some(true);
                    }
                    if ui.button(tr("Do not log")).clicked() {
                        answer = Some(false);
                    }
                });
            });
        let Some(log) = answer else {
            self.log_question_later = modal.should_close();
            return;
        };
        self.s.scpi_log_asked = true;
        if log {
            self.s.scpi_log = true;
            match crate::scpi_log::start_in_data_folder() {
                // Connected again, so that the log has it from the start.
                Ok(()) => self.core().send(Command::Reconnect),
                Err(e) => {
                    self.s.scpi_log = false;
                    self.message = Some(e);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_question_draws_and_waits_for_an_answer() {
        let ctx = egui::Context::default();
        let mut app = OscApp::build(&ctx, Saved::default(), None);
        for _ in 0..3 {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| app.draw_log_question(ui.ctx()));
            output.textures_delta.clear();
        }
        assert!(!app.s.scpi_log_asked && !app.s.scpi_log);
    }
}
