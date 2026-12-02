//! The self-test window.

use super::ui_kit;
use super::*;
use crate::lang::tr;
use crate::selftest::{SelfTest, Step};

impl OscApp {
    pub(super) fn start_selftest(&mut self) {
        self.close_capture();
        self.cancel_auto_set();
        let test = SelfTest::start(self.s.settings, self.started.elapsed());
        self.s.settings = test.wanted;
        self.selftest.report = None;
        self.selftest.message = None;
        self.selftest.running = Some(test);
    }

    /// End a running test and return to the settings from before it.
    pub(super) fn stop_selftest(&mut self, why: &str) {
        if let Some(test) = self.selftest.running.take() {
            self.s.settings = test.original;
            self.selftest.message = Some(why.to_string());
        }
    }

    pub(super) fn selftest_frame(&mut self) {
        let now = self.started.elapsed();
        let (Some(test), Some(f)) = (&mut self.selftest.running, &self.frame) else { return };
        match test.frame(f, now) {
            Step::Wait => {}
            Step::Apply(s) => self.s.settings = s,
            Step::Done(s, report) => {
                self.s.settings = s;
                self.selftest.report = Some(report);
                self.selftest.running = None;
                self.reset_statistics();
            }
        }
    }

    /// Touching a control, or stopping, takes over from the test.
    pub(super) fn check_selftest(&mut self) {
        let Some(test) = &self.selftest.running else { return };
        if self.s.settings != test.wanted {
            let kept = self.s.settings.running;
            self.stop_selftest(tr("Stopped: the settings were changed."));
            self.s.settings.running = kept;
        } else if self.started.elapsed() > test.deadline() {
            self.stop_selftest(tr("Gave up: no captures arrived."));
        }
    }

    pub(super) fn selftest_dialog(&mut self, ctx: &egui::Context) {
        if !self.selftest.open {
            self.stop_selftest(tr("Stopped."));
            return;
        }
        if self.selftest.running.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        let (mut start, mut close) = (false, false);
        let pal = self.ui_pal();
        let modal = egui::Modal::new(egui::Id::unique("selftest")).show(ctx, |ui| {
            ui.set_width(500.0);
            ui.heading(tr("Self-test"));
            ui.add_space(6.0);
            ui.label(tr("Reads the zero line and the noise of every range of both channels, DC coupled. It takes \
                 about half a minute and puts your settings back."));
            ui.add_space(6.0);
            ui.label(RichText::new(tr("Disconnect CH1 and CH2 first, or hold both inputs at 0 V.")).semibold());
            if let Some(test) = &self.selftest.running {
                ui.add_space(6.0);
                ui.add(egui::ProgressBar::new(test.progress()).show_percentage());
            }
            if let Some(message) = &self.selftest.message {
                ui.add_space(6.0);
                ui.label(message);
            }
            if let Some(report) = &self.selftest.report {
                ui.add_space(6.0);
                ui_kit::group(ui, pal, |ui| {
                    let colour = if report.passed() { pal.connected } else { pal.error };
                    ui.label(RichText::new(report.verdict()).color(colour).semibold());
                    egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                        for row in &report.rows {
                            let text = RichText::new(row.text()).monospace().small();
                            ui.label(if row.passed() { text } else { text.color(pal.error) });
                        }
                    });
                    if ui.button(tr("Copy")).clicked() {
                        let rows: Vec<String> = report.rows.iter().map(|r| r.text()).collect();
                        ui.ctx().copy_text(format!("{}\n{}\n", report.verdict(), rows.join("\n")));
                    }
                });
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if self.selftest.running.is_none() {
                    start = ui.button(RichText::new(tr("Start")).semibold()).clicked();
                }
                close = ui.button(if self.selftest.running.is_some() { tr("Cancel") } else { tr("Close") }).clicked();
            });
        });
        if start {
            self.start_selftest();
        }
        // A click beside the window must not stop a running test.
        if close || (modal.should_close() && self.selftest.running.is_none()) {
            self.stop_selftest(tr("Stopped."));
            self.selftest.open = false;
        }
    }
}

/// The self-test of the window.
#[derive(Default)]
pub(super) struct SelfTestState {
    pub open: bool,
    pub running: Option<SelfTest>,
    pub report: Option<crate::selftest::Report>,
    pub message: Option<String>,
}
