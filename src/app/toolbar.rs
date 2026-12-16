//! Top bar: run controls and connection status.

use super::ui_kit::{self, icon_button};
use super::*;
use crate::lang::{fill, tr};

/// How fast the window draws and captures come.
pub(super) struct Rates {
    pub(super) fps: f64,
    /// Seconds between the last two captures, and the count and time of the last.
    pub(super) capture_every: f64,
    pub(super) frame_seen: (u64, Option<Instant>),
    pub(super) fps_count: u32,
    pub(super) fps_t: Instant,
    pub(super) last_frames: u64,
}

impl Default for Rates {
    fn default() -> Self {
        Rates {
            fps: 0.0,
            capture_every: 0.0,
            frame_seen: (0, None),
            fps_count: 0,
            fps_t: Instant::now(),
            last_frames: 0,
        }
    }
}

impl OscApp {
    pub(super) fn top_bar(&mut self, ui: &mut Ui) {
        let pal = self.ui_pal();
        let middle = ui.max_rect().center().x;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.add_space(2.0);
            let running = self.st().running;
            let (icon, txt, col) =
                if running { (icons::STOP, tr("Stop"), pal.stop) } else { (icons::PLAY, tr("Run"), pal.run) };
            // One width for both words, so the buttons after it stay where they are.
            let width = [(icons::STOP, tr("Stop")), (icons::PLAY, tr("Run"))]
                .map(|(i, word)| ui_kit::text_button_width(ui, i, word))
                .into_iter()
                .fold(0.0, f32::max);
            if ui_kit::run_button(ui, icon, txt, col, width)
                .on_hover_text(tr("Start or stop live capture (space bar)"))
                .clicked()
            {
                self.toggle_run();
            }
            if ui_kit::text_button(ui, pal, Some(icons::CAMERA), tr("Single"), None)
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
                Some(icons::SPARKLE),
                if busy { tr("Cancel auto set") } else { tr("Auto set") },
                None,
            )
            .on_hover_text(tr("Find V/div, time/div and trigger level for the signals on the inputs (A)"))
            .clicked()
            {
                self.toggle_auto_set();
            }
            if ui_kit::text_button(ui, pal, Some(icons::MAGNIFYING_GLASS), tr("Identify"), None)
                .on_hover_text(tr("Name what is on the inputs and offer the trigger and decoder for it"))
                .clicked()
            {
                self.identify_now();
            }

            // From the right: help, settings, tools, save, open; the status in
            // what is left between them and the run controls.
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let help = icon_button(ui, pal, icons::QUESTION, tr("Help"), false);
                ui_kit::drop_menu(&help).show(|ui| {
                    for id in ["documentation", "shortcuts", "device-log", "about"] {
                        self.menu_entry(ui, id);
                    }
                });
                if icon_button(ui, pal, icons::GEAR, tr("Settings"), self.show_settings).clicked() {
                    self.show_settings = !self.show_settings;
                }
                let tools = ui_kit::menu_text_button(ui, pal, tr("Tools"));
                ui_kit::drop_menu(&tools).show(|ui| self.tools_menu(ui));
                let save = icon_button(ui, pal, icons::DOWNLOAD, tr("Save and export"), false);
                ui_kit::drop_menu(&save).show(|ui| self.save_menu(ui));
                let open = icon_button(ui, pal, icons::FOLDER_OPEN, tr("Open"), false);
                ui_kit::drop_menu(&open).show(|ui| self.open_menu(ui));
                self.status_pill(ui, middle);
            });
        });
    }

    /// What can be read from files.
    fn open_menu(&mut self, ui: &mut Ui) {
        self.menu_entry(ui, "open-capture");
        self.menu_entry(ui, "load-references");
        ui.separator();
        for id in ["load-setup", "reset-setup", "load-layout"] {
            self.menu_entry(ui, id);
        }
    }

    /// What can be written to files.
    fn save_menu(&mut self, ui: &mut Ui) {
        for id in ["save-csv", "export", "test-report", "print-report", "save-image", "save-picture"] {
            self.menu_entry(ui, id);
        }
        ui.separator();
        for id in ["save-setup", "reset-setup", "save-layout"] {
            self.menu_entry(ui, id);
        }
    }

    fn seen_words(&self) -> Option<String> {
        self.seen_unsaid().map(|percent| fill(tr("{} % seen"), &[&format!("{percent:>3}")]))
    }

    /// A pill with a dot and what the program is connected to, in the middle of the
    /// bar (at `middle`) where there is room, else in what is left of it.
    fn status_pill(&mut self, ui: &mut Ui, middle: f32) {
        let pal = self.ui_pal();
        let status = self.status();
        let waiting = self.core().waiting();
        let source = self.frame.as_ref().map(|f| f.source);
        // The dot's colour, the words that matter, what goes with them, and what only
        // the pointer shows.
        let (dot, main, more, tip) = match &status {
            _ if let Some(o) = &self.opened => {
                (pal.ink2, fill(tr("File {} — Run goes back to the live signal"), &[&o.name]), vec![], String::new())
            }
            Status::Connected(info) => {
                // The rate the scope took, which may not be the one asked for.
                let rate = self.frame.as_ref().map_or(self.sample_rate(), |f| 1.0 / f.dt);
                // Numbers padded, so that the words around them stay put.
                let mut more = vec![crate::settings::fmt_steady(rate, "S/s")];
                if let Some(d) = self.frame.as_ref().and_then(|f| f.ch.iter().flatten().next()) {
                    more.push(format!("{:>5.1} kpts", d.len() as f64 / 1000.0));
                }
                // An instrument on a slow network or line: the time each capture takes.
                // Only in Auto mode: otherwise the wait may be for the trigger.
                let by_messages = self.core().device().is_some_and(|d| d.starts_with("scpi:"));
                let auto = self.st().trigger.mode == TrigMode::Auto && self.st().running;
                if by_messages && auto && self.rates.capture_every >= 1.0 {
                    more.push(fill(tr("slow: {} s per capture"), &[&format!("{:>4.1}", self.rates.capture_every)]));
                } else {
                    more.push(format!("{:>2.0} fps", self.rates.fps));
                    more.extend(self.seen_words());
                }
                let model = info.split(" · ").next().unwrap_or(info).to_string();
                if waiting && self.st().running {
                    let what = if self.soft.on { tr("software trigger") } else { tr("trigger") };
                    (pal.trigger, fill(tr("Waiting for {}"), &[&what]), more, info.clone())
                } else {
                    (pal.connected, model, more, info.clone())
                }
            }
            Status::Error(e) => (pal.error, e.clone(), vec![], e.clone()),
            Status::Sound => {
                (pal.demo, tr("Sound input · 1 V is full scale, not calibrated").into(), vec![], String::new())
            }
            Status::Connecting => match self.st().source.device() {
                Some(d) => (pal.trigger, fill(tr("Connecting to {}…"), &[&d]), vec![], String::new()),
                None => (pal.trigger, tr("Connecting to the scope…").into(), vec![], String::new()),
            },
            Status::NeedFirmware(_) => {
                let hint = if self.firmware_dismissed { tr(" (Settings → Reconnect)") } else { "" };
                (pal.trigger, fill(tr("Scope found — it needs its firmware{}"), &[&hint]), vec![], String::new())
            }
            Status::Searching | Status::Starting if self.st().source.scope_only() => {
                (pal.trigger, tr("Looking for the scope… plug it in").into(), vec![], String::new())
            }
            _ if source == Some(SourceKind::Demo) || !self.st().source.scope_only() => {
                let mut more = vec![format!("{:>2.0} fps", self.rates.fps)];
                more.extend(self.seen_words());
                (pal.demo, tr("DEMO SIGNAL — no scope connected").into(), more, String::new())
            }
            _ => (pal.trigger, tr("Looking for the scope…").into(), vec![], String::new()),
        };
        let room = ui.available_rect_before_wrap().shrink2(vec2(8.0, 0.0));
        let response = ui.allocate_rect(ui.available_rect_before_wrap(), Sense::hover());
        if room.width() < 60.0 {
            return;
        }
        let words = std::iter::once(main.clone()).chain(more.iter().cloned()).collect::<Vec<_>>().join("  ");
        let colour = if matches!(status, Status::Error(_)) { pal.error } else { pal.ink };
        let font = egui::FontId::monospace(12.0);
        let layout = |main: &str, more: &[String], wrap: f32| {
            let mut job = egui::text::LayoutJob::default();
            job.append(main, 0.0, egui::TextFormat::simple(font.clone(), colour));
            for m in more {
                job.append(m, 12.0, egui::TextFormat::simple(font.clone(), pal.ink2));
            }
            job.wrap = egui::text::TextWrapping::truncate_at_width(wrap);
            ui.painter().layout_job(job)
        };
        // Dot and margins take 38 points; a longer text is cut off.
        let most = (room.width() - 38.0).max(10.0);
        let galley = layout(&main, &more, most);
        // One width, that of the longest text this source has shown or will show
        // while it runs, so that the pill does not change size with what it says.
        let key = format!("{:?}", self.st().source);
        if self.pill_width.0 != key {
            self.pill_width = (key, 0.0);
        }
        let steady = [tr("Waiting for {}"), tr("Looking for the scope…")]
            .iter()
            .map(|t| fill(t, &[&tr("software trigger")]))
            .map(|t| layout(&t, &more, most).size().x)
            .fold(galley.size().x, f32::max);
        self.pill_width.1 = self.pill_width.1.max(steady);
        let text = self.pill_width.1.min(most);
        let width = text + 38.0;
        let left = (middle - width / 2.0).min(room.right() - width).max(room.left());
        let pill = egui::Rect::from_min_size(egui::pos2(left, room.center().y - 14.0), vec2(width, 28.0));
        let painter = ui.painter();
        painter.rect(pill, 14.0, pal.well, egui::Stroke::new(1.0, pal.line), egui::StrokeKind::Inside);
        painter.circle_filled(egui::pos2(pill.left() + 16.0, pill.center().y), 3.5, dot);
        // The text centred in what the dot leaves.
        let x = pill.left() + 26.0 + (text - galley.size().x) / 2.0;
        painter.galley(egui::pos2(x, pill.center().y - galley.size().y / 2.0), galley, colour);
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &words));
        if !tip.is_empty() && response.hover_pos().is_some_and(|p| pill.contains(p)) {
            response.on_hover_text(tip);
        }
    }

    pub(super) fn single(&mut self) {
        self.close_capture();
        self.s.settings.trigger.mode = TrigMode::Single;
        self.s.settings.running = true;
    }

    pub(super) fn can_force(&self) -> bool {
        self.st().running && self.st().trigger.mode != TrigMode::Auto
    }

    pub(super) fn force_trigger(&mut self) {
        if self.can_force() {
            // The capture thread must have the settings that allow it.
            self.push_settings();
            self.core().send(Command::Force);
        }
    }

    pub(super) fn toggle_auto_set(&mut self) {
        if self.auto.is_some() {
            self.cancel_auto_set();
        } else {
            self.auto_set();
        }
    }

    /// Run or Stop from the window (its button and the space bar). Run from Stop sets
    /// the trigger to Auto, so that it is seen that captures come, unless Preferences
    /// say otherwise; remote control's Run and Single leave the mode as it is.
    pub(super) fn toggle_run(&mut self) {
        // On an opened capture the button always means Run.
        let r = self.opened.is_some() || !self.s.settings.running;
        if r && !self.s.settings.running && self.s.run_in_auto {
            self.s.settings.trigger.mode = TrigMode::Auto;
        }
        self.close_capture();
        self.s.settings.running = r;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::SourcePref;

    #[test]
    fn run_from_stop_starts_in_auto_unless_preferences_say_otherwise() {
        let ctx = egui::Context::default();
        let mut s = super::super::Saved::default();
        s.settings.source = SourcePref::Demo;
        let mut app = OscApp::build(&ctx, s, None);
        app.s.settings.running = false;
        app.s.settings.trigger.mode = TrigMode::Normal;
        app.toggle_run();
        assert!(app.st().running && app.st().trigger.mode == TrigMode::Auto);
        // Stop leaves the mode, and so does Run while running (there is none).
        app.s.settings.trigger.mode = TrigMode::Normal;
        app.toggle_run();
        assert!(!app.st().running && app.st().trigger.mode == TrigMode::Normal);
        // Single is not Run.
        app.single();
        assert_eq!(app.st().trigger.mode, TrigMode::Single);
        // Switched off in Settings, Run keeps the mode it finds.
        app.s.settings.running = false;
        app.s.run_in_auto = false;
        app.toggle_run();
        assert!(app.st().running && app.st().trigger.mode == TrigMode::Single);
        app.close();
    }
}
