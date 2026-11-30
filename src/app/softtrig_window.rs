//! The software trigger's window, what it marks on the screen, and keeping the
//! capture thread told.

use super::*;
use crate::softtrig::{self, Condition, Kind};

/// What the window says about every software trigger.
const FEWER: &str = "Made in software: the program looks through the captures the scope hands out and keeps \
    those that match. What happens between two captures is missed, so it catches far less often than a \
    trigger in the scope would.";

/// A level in the unit of a channel with `per_div` of it to a division.
fn level<'a>(v: &'a mut f64, per_div: f64, unit: &'static str) -> egui::DragValue<'a> {
    egui::DragValue::new(v).speed(per_div * 0.02).custom_formatter(move |v, _| fmt_si(v, unit))
}

impl OscApp {
    /// Whether the software trigger is choosing the captures: auto set and a sweep
    /// need every one of them.
    fn soft_wanted(&self) -> Option<Condition> {
        let busy = self.auto.is_some() || self.bode.running.is_some() || self.opened.is_some();
        (self.soft_on && !busy).then(|| self.s.soft.clone())
    }

    /// Tell the capture thread what to look for.
    pub(super) fn sync_soft(&mut self) {
        let wanted = self.soft_wanted();
        if self.shared.soft.lock().unwrap().set(wanted) {
            // The scope is set up for it again, and what is being averaged starts over.
            self.shared.generation.fetch_add(1, Ordering::Release);
        }
    }

    /// What the software trigger finds in the capture on screen.
    pub(super) fn soft_spans(&self) -> Vec<softtrig::Span> {
        let Some(f) = self.frame.as_ref().filter(|f| self.soft_on && !f.rolling) else { return Vec::new() };
        let (left, right) = (self.st().t_left(), self.st().t_right());
        softtrig::find(f, &self.s.soft, left, right).unwrap_or_default()
    }

    /// How the software trigger is doing, in a line.
    fn soft_counts(&self) -> String {
        let soft = self.shared.soft.lock().unwrap();
        if soft.looked == 0 {
            return if self.st().roll() { "Watching the moving trace".into() } else { "No capture yet".into() };
        }
        let rate = soft.rate().map_or(String::new(), |r| format!(", {r:.0} a second"));
        format!("{} captures looked at{rate}; {} kept", soft.looked, soft.kept)
    }

    /// The rows of a condition, below the choice of its kind.
    fn soft_rows(&mut self, ui: &mut Ui) {
        let colours = self.ui_colours();
        let st = self.s.settings;
        let meas = self.analysis.meas;
        let c = &mut self.s.soft;
        ui.label("Channel");
        ui.horizontal(|ui| {
            for ch in 0..2 {
                ui.selectable_value(&mut c.channel, ch, RichText::new(format!("CH{}", ch + 1)).color(colours.ch(ch)));
            }
        });
        ui.end_row();
        match c.kind {
            Kind::Runt => {
                ui.label("Pulse");
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut c.rising, true, "Positive");
                    ui.selectable_value(&mut c.rising, false, "Negative");
                });
                ui.end_row();
            }
            Kind::Window => {
                ui.label("When it");
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut c.enters, false, "Leaves");
                    ui.selectable_value(&mut c.enters, true, "Enters");
                });
                ui.end_row();
            }
        }
        let source = st.ch[c.channel];
        let (vd, unit) = (source.vdiv(), source.unit());
        ui.label("Levels");
        ui.horizontal(|ui| {
            ui.add(level(&mut c.low, vd, unit)).on_hover_text("The lower level");
            ui.label("to");
            ui.add(level(&mut c.high, vd, unit)).on_hover_text("The upper level");
            let hint = "A quarter and three quarters of the way from the lowest to the highest value on screen";
            if ui.small_button("From signal").on_hover_text(hint).clicked()
                && let Some(m) = meas[c.channel]
            {
                c.low = m.vmin + 0.25 * (m.vmax - m.vmin);
                c.high = m.vmin + 0.75 * (m.vmax - m.vmin);
            }
        });
        ui.end_row();
    }

    pub(super) fn soft_window(&mut self, ctx: &egui::Context) {
        if !self.show_soft {
            return;
        }
        // The counts move also while nothing is kept.
        if self.soft_on && self.st().running {
            ctx.request_repaint_after(std::time::Duration::from_millis(300));
        }
        let mut open = true;
        tool_window("Software trigger").open(&mut open).default_size([360.0, 320.0]).show(ctx, |ui| {
            if ui.checkbox(&mut self.soft_on, "Keep only the captures that match").changed() && self.soft_on {
                self.s.settings.running = true;
            }
            egui::Grid::new("soft_grid").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                ui.label("Look for");
                egui::ComboBox::from_id_salt("soft_kind").width(180.0).selected_text(self.s.soft.kind.label()).show_ui(
                    ui,
                    |ui| {
                        for kind in Kind::ALL {
                            ui.selectable_value(&mut self.s.soft.kind, kind, kind.label()).on_hover_text(kind.hint());
                        }
                    },
                );
                ui.end_row();
                self.soft_rows(ui);
            });
            ui.separator();
            let unit = self.s.settings.ch[self.s.soft.channel].unit();
            ui.label(RichText::new(self.s.soft.text(unit)).strong());
            if self.soft_on {
                ui.label(RichText::new(self.soft_counts()).monospace());
            }
            ui.label(RichText::new(FEWER).weak().small());
            if self.s.settings.trigger.mode != TrigMode::Auto && !self.s.settings.roll() {
                let narrowed = "In Normal and Single mode only captures the scope's own trigger fired on are looked \
                                at. Choose Auto to look at all.";
                ui.label(RichText::new(narrowed).weak().small());
            }
        });
        self.show_soft = open;
    }
}
