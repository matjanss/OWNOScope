//! Top bar: run controls and connection status.

use super::*;
use crate::lang::{fill, tr};

impl OscApp {
    pub(super) fn top_bar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            self.wordmark.show(ui);
            ui.separator();
            let running = self.st().running;
            let (txt, col) = if running {
                (tr("■ Stop"), Color32::from_rgb(170, 50, 50))
            } else {
                (tr("▶ Run"), Color32::from_rgb(40, 140, 70))
            };
            if ui
                .add(
                    egui::Button::new(RichText::new(txt).strong().color(Color32::WHITE))
                        .fill(col)
                        .min_size(vec2(78.0, 26.0)),
                )
                .on_hover_text(tr("Start or stop live capture (space bar)"))
                .clicked()
            {
                self.toggle_run();
            }
            if ui
                .add(egui::Button::new(tr("Single")).min_size(vec2(60.0, 26.0)))
                .on_hover_text(tr("Capture one triggered frame, then stop (S)"))
                .clicked()
            {
                self.single();
            }
            if ui
                .add_enabled(self.can_force(), egui::Button::new(tr("Force")).min_size(vec2(52.0, 26.0)))
                .on_hover_text(tr("Capture now without waiting for the trigger (F)"))
                .on_disabled_hover_text(tr("For Normal and Single mode while running: Auto captures by itself"))
                .clicked()
            {
                self.force_trigger();
            }
            let busy = self.auto.is_some();
            if ui
                .add(
                    egui::Button::new(if busy { tr("Cancel auto set") } else { tr("Auto set") })
                        .min_size(vec2(70.0, 26.0)),
                )
                .on_hover_text(tr("Find V/div, time/div and trigger level for the signals on the inputs (A)"))
                .clicked()
            {
                self.toggle_auto_set();
            }
            ui.separator();
            ui.menu_button(tr("File"), |ui| {
                if ui
                    .button(tr("Open capture…"))
                    .on_hover_text(tr(
                        "Look at a saved capture (CSV, or a BIN or CAP file of OWON's software): zoom, cursors, \
                         readings, spectrum, decoding",
                    ))
                    .clicked()
                {
                    self.open_capture();
                }
                if ui
                    .button(tr("Save CSV…"))
                    .on_hover_text(tr("Save the frame on screen as a spreadsheet file"))
                    .clicked()
                {
                    self.save_csv();
                }
                ui.menu_button(tr("Export"), |ui| {
                    for (format, ending, name) in crate::convert::FORMATS {
                        if ui.button(format!("{name} (.{ending})…")).clicked() {
                            self.export_as(format);
                        }
                    }
                })
                .response
                .on_hover_text(tr("The frame on screen for other programs"));
                if ui
                    .button(tr("Test report…"))
                    .on_hover_text(tr(
                        "A web page with a picture of the window, the settings, readings and mask counts",
                    ))
                    .clicked()
                {
                    self.test_report(false);
                }
                if ui
                    .button(tr("Print report…"))
                    .on_hover_text(tr("The same report, opened in the browser to print"))
                    .clicked()
                {
                    self.test_report(true);
                }
                if ui.button(tr("Save image…")).on_hover_text(tr("Save a picture of the window")).clicked() {
                    self.save_image();
                }
                if ui
                    .button(tr("Save whole capture as image…"))
                    .on_hover_text(tr("Every sample of the record, also beside the screen, as an SVG drawing"))
                    .clicked()
                {
                    self.save_picture();
                }
                if ui
                    .button(tr("Load references…"))
                    .on_hover_text(tr("Show saved CSV captures behind the traces, up to eight"))
                    .clicked()
                {
                    self.load_references();
                }
                ui.separator();
                if ui.button(tr("Save setup…")).clicked() {
                    self.save_setup();
                }
                if ui.button(tr("Load setup…")).clicked() {
                    self.load_setup();
                }
                ui.separator();
                if ui.button(tr("Settings…")).on_hover_text(tr("Appearance, and keeping the screen awake")).clicked()
                {
                    self.show_settings = true;
                }
                if ui.button(tr("Self-test…")).on_hover_text(tr("Zero line and noise of every range")).clicked() {
                    self.selftest.open = true;
                }
                if ui
                    .button(tr("Calibration…"))
                    .on_hover_text(tr("The zero line, and the amplification from a known voltage"))
                    .clicked()
                {
                    self.open_calibration();
                }
            });
            if ui.button(tr("Device log")).clicked() {
                self.show_log = !self.show_log;
            }
            if ui.button(tr("Keys")).on_hover_text(tr("Keyboard shortcuts (F1)")).clicked() {
                self.show_keys = !self.show_keys;
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(format!("{:.0} fps", self.fps)).weak().monospace());
                let status = self.shared.status.lock().unwrap().clone();
                let waiting = self.shared.waiting.load(Ordering::Relaxed);
                let source = self.frame.as_ref().map(|f| f.source);
                let pal = self.ui_pal();
                let (text, color) = match &status {
                    _ if let Some(o) = &self.opened => {
                        (fill(tr("● File {} — Run goes back to the live signal"), &[&o.name]), pal.text)
                    }
                    Status::Connected(info) => {
                        if waiting && self.st().running {
                            let what = if self.soft_on { tr("software trigger") } else { tr("trigger") };
                            (fill(tr("● Waiting for {} · {}"), &[&what, info]), pal.trigger)
                        } else {
                            (fill(tr("● Scope connected · {}"), &[info]), pal.connected)
                        }
                    }
                    Status::Error(e) => (format!("● {e}"), pal.error),
                    Status::Sound => (tr("● Sound input · 1 V is full scale, not calibrated").into(), pal.demo),
                    Status::Connecting => (tr("● Connecting to the scope…").into(), pal.trigger),
                    Status::NeedFirmware(_) => {
                        let hint = if self.firmware_dismissed { tr(" (Scope connection → Reconnect)") } else { "" };
                        (fill(tr("● Scope found — it needs its firmware{}"), &[&hint]), pal.trigger)
                    }
                    Status::Searching | Status::Starting if self.st().source == SourcePref::Scope => {
                        (tr("● Looking for the scope… plug it in").into(), pal.trigger)
                    }
                    _ => {
                        if source == Some(SourceKind::Demo) || self.st().source != SourcePref::Scope {
                            (tr("● DEMO SIGNAL — no scope connected").into(), pal.demo)
                        } else {
                            (tr("● Looking for the scope…").into(), pal.trigger)
                        }
                    }
                };
                ui.add(egui::Label::new(RichText::new(text).color(color).strong()).truncate());
            });
        });
    }

    pub(super) fn single(&mut self) {
        self.close_capture();
        self.s.settings.trigger.mode = TrigMode::Single;
        self.s.settings.running = true;
        self.shared.single_done.store(false, Ordering::Relaxed);
    }

    pub(super) fn can_force(&self) -> bool {
        self.st().running && self.st().trigger.mode != TrigMode::Auto
    }

    pub(super) fn force_trigger(&mut self) {
        if self.can_force() {
            // The capture thread must have the settings that allow it.
            self.push_settings();
            self.shared.force.store(true, Ordering::Release);
        }
    }

    pub(super) fn toggle_auto_set(&mut self) {
        if self.auto.is_some() {
            self.cancel_auto_set();
        } else {
            self.auto_set();
        }
    }

    pub(super) fn toggle_run(&mut self) {
        // On an opened capture the button always means Run.
        let r = self.opened.is_some() || !self.s.settings.running;
        self.close_capture();
        self.s.settings.running = r;
        if r && self.s.settings.trigger.mode == TrigMode::Single {
            self.shared.single_done.store(false, Ordering::Relaxed);
        }
    }
}
