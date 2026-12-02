//! Top bar: run controls and connection status.

use super::ui_kit::{self, icon_button};
use super::*;
use crate::lang::{fill, tr};

impl OscApp {
    pub(super) fn top_bar(&mut self, ui: &mut Ui) {
        let pal = self.ui_pal();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            self.mark.show(ui, 24.0);
            ui.add_space(4.0);
            let running = self.st().running;
            let (icon, txt, col) =
                if running { (icons::STOP, tr("Stop"), pal.stop) } else { (icons::PLAY, tr("Run"), pal.run) };
            if ui_kit::text_button(ui, pal, Some(icon), txt, Some(col))
                .on_hover_text(tr("Start or stop live capture (space bar)"))
                .clicked()
            {
                self.toggle_run();
            }
            if ui_kit::text_button(ui, pal, None, tr("Single"), None)
                .on_hover_text(tr("Capture one triggered frame, then stop (S)"))
                .clicked()
            {
                self.single();
            }
            let can_force = self.can_force();
            if ui
                .add_enabled_ui(can_force, |ui| ui_kit::text_button(ui, pal, Some(icons::LIGHTNING), tr("Force"), None))
                .inner
                .on_hover_text(tr("Capture now without waiting for the trigger (F)"))
                .on_disabled_hover_text(tr("For Normal and Single mode while running: Auto captures by itself"))
                .clicked()
            {
                self.force_trigger();
            }
            let busy = self.auto.is_some();
            if ui_kit::text_button(
                ui,
                pal,
                Some(icons::MAGIC_WAND),
                if busy { tr("Cancel auto set") } else { tr("Auto set") },
                None,
            )
            .on_hover_text(tr("Find V/div, time/div and trigger level for the signals on the inputs (A)"))
            .clicked()
            {
                self.toggle_auto_set();
            }
            ui.add_space(6.0);
            ui.menu_button(icons::with_label(icons::FOLDER_OPEN, tr("File"), 14.0, pal.ink), |ui| {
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
            ui.menu_button(icons::with_label(icons::WRENCH, tr("Tools"), 14.0, pal.ink), |ui| self.tools_menu(ui));

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.menu_button(icons::text(icons::QUESTION, 16.0), |ui| {
                    if ui.button(tr("Keyboard shortcuts")).on_hover_text(tr("Keyboard shortcuts (F1)")).clicked() {
                        self.show_keys = !self.show_keys;
                    }
                    if ui.button(tr("Device log")).clicked() {
                        self.show_log = !self.show_log;
                    }
                    if ui.button(tr("About OWNO Scope")).clicked() {
                        self.show_settings = true;
                        self.prefs_section = theme::Section::About;
                    }
                });
                if icon_button(ui, pal, icons::GEAR, tr("Settings…"), self.show_settings).clicked() {
                    self.show_settings = !self.show_settings;
                }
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
                egui::Frame::NONE
                    .fill(pal.card)
                    .stroke(egui::Stroke::new(1.0, pal.line))
                    .corner_radius(egui::CornerRadius::same(255))
                    .inner_margin(egui::Margin::symmetric(12, 4))
                    .show(ui, |ui| {
                        ui.add(egui::Label::new(RichText::new(text).color(color).semibold()).truncate());
                    });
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
