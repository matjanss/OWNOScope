//! Reference traces: up to eight named captures shown behind the live ones. They are
//! kept in memory; each can be saved as a capture file and loaded again.

use super::panes::Pane;
use super::screen::{draw_trace, trace_points};
use super::ui_kit;
use super::*;
use crate::lang::{fill, tr};
use crate::settings::MAX_CHANNELS;

pub(super) const MAX: usize = 8;

pub(super) struct Reference {
    pub name: String,
    pub frame: Arc<Frame>,
    pub shown: bool,
    /// Place in the palette's references.
    colour: usize,
}

#[cfg(test)]
impl Reference {
    pub(super) fn colour_place(&self) -> usize {
        self.colour
    }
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

    /// The reference compared with, and how far each channel on screen is from it.
    pub(super) fn differences(&self) -> Option<(&Reference, [Option<analysis::Difference>; MAX_CHANNELS])> {
        let r = self.references.iter().find(|r| Some(r.colour) == self.compare)?;
        let f = self.frame.as_ref()?;
        let (from, to) = self.span();
        let d = std::array::from_fn(|c| {
            let st = self.st();
            if !st.ch[c].on {
                return None;
            }
            // The same room as the mask test gives.
            let room = (self.s.mask.time * f.settings.tdiv(), self.s.mask.level * f.settings.ch[c].vdiv());
            analysis::compare(f, &r.frame, c, from, to, room)
        });
        Some((r, d))
    }

    /// The difference traces, around the middle of the screen on their channel's
    /// scale, and their figures.
    pub(super) fn draw_differences(
        &self,
        ui: &Ui,
        painter: &egui::Painter,
        pane: &Pane,
        first: bool,
        t_to_x: &dyn Fn(f64) -> f32,
    ) {
        let plot = pane.plot;
        let Some((r, differences)) = self.differences() else { return };
        let Some(f) = &self.frame else { return };
        let st = self.st();
        let (tl, t_right) = (st.t_left(), st.t_right());
        let colours = self.screen_colours();
        let mut y = plot.bottom() - 8.0;
        let mut any = false;
        for (c, d) in differences.iter().enumerate().rev() {
            let Some(d) = d else { continue };
            any = true;
            if !pane.ch[c] {
                continue;
            }
            let per_div = st.ch[c].vdiv();
            let to_y = |v: f64| plot.center().y - (v / per_div) as f32 * pane.div_h();
            let pts = trace_points(f, &d.data, self.s.traces, (tl, t_right), plot, t_to_x, to_y);
            draw_trace(painter, pts, Stroke::new(1.0, colours.ch(c).gamma_multiply(0.6)));
            let unit = st.ch[c].unit();
            let text = format!(
                "CH{} − {}: max {}  RMS {}  {:>5.1} % outside",
                c + 1,
                r.name,
                fmt_steady(d.max, unit),
                fmt_steady(d.rms, unit),
                d.outside * 100.0
            );
            let at = pos2(plot.left() + 28.0, y);
            let name = format!("screen/difference-{c}");
            let place = Movable { places: &self.s.text_at, graph: plot, name: &name };
            self.screen_pal().movable_box(ui, painter, place, (at, Align2::LEFT_BOTTOM), &text, colours.ch(c));
            y -= 24.0;
        }
        if !any && first {
            let text = format!("{}: no channel to compare", r.name);
            let at = pos2(plot.left() + 28.0, y);
            let place = Movable { places: &self.s.text_at, graph: plot, name: "screen/difference" };
            let pal = self.screen_pal();
            pal.movable_box(ui, painter, place, (at, Align2::LEFT_BOTTOM), &text, pal.text);
        }
    }

    /// Draw the shown references, each with its name at the right end of its traces.
    pub(super) fn draw_references(
        &self,
        painter: &egui::Painter,
        plot: Rect,
        here: [bool; MAX_CHANNELS],
        t_to_x: &dyn Fn(f64) -> f32,
        v_to_y: &dyn Fn(usize, f64) -> f32,
    ) {
        let st = self.st();
        let (tl, t_right) = (st.t_left(), st.t_right());
        for r in self.references.iter().filter(|r| r.shown) {
            let colour = self.screen_pal().references[r.colour].gamma_multiply(0.65);
            for c in 0..MAX_CHANNELS {
                // A reference in volts says nothing on a scale in amps.
                let same_unit = r.frame.settings.ch[c].current == st.ch[c].current;
                let (true, Some(d)) = (here[c] && st.ch[c].on && same_unit, &r.frame.ch[c]) else { continue };
                let pts = trace_points(&r.frame, d, self.s.traces, (tl, t_right), plot, t_to_x, |v| v_to_y(c, v));
                let end = pts.iter().rev().find(|p| p.y.is_finite() && plot.x_range().contains(p.x)).copied();
                draw_trace(painter, pts, Stroke::new(1.2, colour));
                if let Some(end) = end {
                    let at = pos2(end.x.min(plot.right() - 4.0), end.y.clamp(plot.top() + 14.0, plot.bottom()));
                    painter.text(at, Align2::RIGHT_BOTTOM, &r.name, FontId::proportional(12.0), colour);
                }
            }
        }
    }

    /// What the popup of the reference traces holds.
    pub(super) fn reference_rows(&mut self, ui: &mut Ui) {
        let pal = self.ui_pal();
        ui_kit::title(ui, tr("Reference traces"));
        let free = self.references.len() < MAX;
        ui.horizontal(|ui| {
            let can_keep = free && self.frame.is_some();
            if ui
                .add_enabled(can_keep, egui::Button::new(tr("Keep screen")))
                .on_hover_text(tr("Keep the capture on screen as a reference"))
                .clicked()
                && let Some(f) = self.frame.clone()
            {
                self.add_reference(None, f);
            }
            if ui
                .add_enabled(free, egui::Button::new(tr("Load…")))
                .on_hover_text(tr("One or more saved CSV captures"))
                .clicked()
            {
                self.load_references();
            }
        });
        let (mut remove, mut save) = (None, None);
        let colours = self.ui_pal().references;
        for (i, r) in self.references.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                ui_kit::toggle(ui, pal, &mut r.shown).on_hover_text(tr("Show"));
                let edit = egui::TextEdit::singleline(&mut r.name).desired_width(100.0).char_limit(40);
                ui.add(edit.text_color(colours[r.colour]));
                let mut compared = self.compare == Some(r.colour);
                if ui_kit::chip(ui, pal, &mut compared, "Δ")
                    .on_hover_text(tr(
                        "Show the difference from this reference: the trace, its largest and RMS value, \
                                 and how much leaves the room set in the mask test",
                    ))
                    .changed()
                {
                    self.compare = compared.then_some(r.colour);
                }
                if ui.small_button(tr("Save…")).clicked() {
                    save = Some(i);
                }
                if ui.small_button("×").on_hover_text(tr("Remove")).clicked() {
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
            let gone = self.references.remove(i).colour;
            self.compare = self.compare.filter(|&c| c != gone);
        }
        let note = match self.references.len() {
            0 => tr("Up to eight, gone when the program closes unless saved.").to_string(),
            n => fill(tr("{} of {}. Gone when the program closes unless saved."), &[&n, &MAX]),
        };
        ui.label(RichText::new(note).weak().small());
    }
}
