//! Reference traces: up to eight named captures shown behind the live ones. They are
//! kept in memory; each can be saved as a capture file and loaded again.

use super::screen::{draw_trace, trace_points};
use super::*;

pub(super) const MAX: usize = 8;

/// One colour for each place, pale so that none passes for a live trace.
const COLOURS: [Color32; MAX] = [
    Color32::from_rgb(215, 215, 215),
    Color32::from_rgb(190, 160, 235),
    Color32::from_rgb(150, 215, 160),
    Color32::from_rgb(235, 165, 165),
    Color32::from_rgb(160, 185, 240),
    Color32::from_rgb(220, 195, 135),
    Color32::from_rgb(135, 210, 205),
    Color32::from_rgb(225, 160, 205),
];

pub(super) struct Reference {
    pub name: String,
    pub frame: Arc<Frame>,
    pub shown: bool,
    /// Place in `COLOURS`.
    colour: usize,
}

impl OscApp {
    /// Keep a capture as a reference. `false` when all places are taken.
    pub(super) fn add_reference(&mut self, name: Option<String>, frame: Arc<Frame>) -> bool {
        let Some(colour) = (0..MAX).find(|i| self.references.iter().all(|r| r.colour != *i)) else {
            return false;
        };
        let name = name.unwrap_or_else(|| format!("Ref {}", colour + 1));
        self.references.push(Reference { name, frame, shown: true, colour });
        true
    }

    /// Draw the shown references, each with its name at the right end of its traces.
    pub(super) fn draw_references(
        &self,
        painter: &egui::Painter,
        plot: Rect,
        t_to_x: &dyn Fn(f64) -> f32,
        v_to_y: &dyn Fn(usize, f64) -> f32,
    ) {
        let st = self.st();
        let (tl, tr) = (st.t_left(), st.t_right());
        for r in self.references.iter().filter(|r| r.shown) {
            let colour = COLOURS[r.colour].gamma_multiply(0.65);
            for c in 0..2 {
                // A reference in volts says nothing on a scale in amps.
                let same_unit = r.frame.settings.ch[c].current == st.ch[c].current;
                let (true, Some(d)) = (st.ch[c].on && same_unit, &r.frame.ch[c]) else { continue };
                let pts = trace_points(&r.frame, d, tl, tr, plot, t_to_x, |v| v_to_y(c, v));
                let end = pts.iter().rev().find(|p| p.y.is_finite() && plot.x_range().contains(p.x)).copied();
                draw_trace(painter, pts, Stroke::new(1.2, colour));
                if let Some(end) = end {
                    let at = pos2(end.x.min(plot.right() - 4.0), end.y.clamp(plot.top() + 14.0, plot.bottom()));
                    painter.text(at, Align2::RIGHT_BOTTOM, &r.name, FontId::proportional(12.0), colour);
                }
            }
        }
    }

    pub(super) fn references_box(&mut self, ui: &mut Ui) {
        egui::CollapsingHeader::new(RichText::new("Reference traces").strong()).default_open(cfg!(test)).show(
            ui,
            |ui| {
                let free = self.references.len() < MAX;
                ui.horizontal(|ui| {
                    let can_keep = free && self.frame.is_some();
                    if ui
                        .add_enabled(can_keep, egui::Button::new("Keep screen"))
                        .on_hover_text("Keep the capture on screen as a reference")
                        .clicked()
                        && let Some(f) = self.frame.clone()
                    {
                        self.add_reference(None, f);
                    }
                    if ui
                        .add_enabled(free, egui::Button::new("Load…"))
                        .on_hover_text("One or more saved CSV captures")
                        .clicked()
                    {
                        self.load_references();
                    }
                });
                let (mut remove, mut save) = (None, None);
                for (i, r) in self.references.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut r.shown, "").on_hover_text("Show");
                        let edit = egui::TextEdit::singleline(&mut r.name).desired_width(130.0).char_limit(40);
                        ui.add(edit.text_color(COLOURS[r.colour]));
                        if ui.small_button("Save…").clicked() {
                            save = Some(i);
                        }
                        if ui.small_button("✖").on_hover_text("Remove").clicked() {
                            remove = Some(i);
                        }
                    });
                }
                if let Some(i) = save {
                    let f = self.references[i].frame.clone();
                    let name = format!("{}.csv", self.references[i].name.replace(['/', '\\'], "_"));
                    self.save_text(export::to_csv(&f, &f.settings), &name);
                }
                if let Some(i) = remove {
                    self.references.remove(i);
                }
                let note = match self.references.len() {
                    0 => "Up to eight, gone when the program closes unless saved.".to_string(),
                    n => format!("{n} of {MAX}. Gone when the program closes unless saved."),
                };
                ui.label(RichText::new(note).weak().small());
            },
        );
    }
}
