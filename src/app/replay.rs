//! The XY view as a phosphor screen, drawn from the captures as they come or replayed
//! from the record on screen in time, as a recording made for a scope is watched.

use super::*;
use crate::lang::{fill, tr};
use crate::phosphor::Phosphor;

/// Pixels along each side of the screen's picture.
const PIXELS: usize = 480;
/// The speeds of a replay, against real time.
pub(super) const SPEEDS: [f64; 6] = [1.0, 0.3, 0.1, 0.03, 0.01, 0.001];
/// The most samples drawn for one picture.
const MOST: usize = 100_000;
/// Light shared out along what is drawn at once.
const ENERGY: f32 = 2500.0;

pub(super) struct Replay {
    screen: Phosphor,
    /// The sample the replay has reached, while one runs.
    at: Option<f64>,
    /// When the screen last faded.
    faded: Instant,
    /// The capture last drawn, and the view it was drawn in.
    drawn: Option<(u64, crate::settings::Settings)>,
    texture: Option<egui::TextureHandle>,
}

impl Default for Replay {
    fn default() -> Self {
        Replay { screen: Phosphor::new(PIXELS), at: None, faded: Instant::now(), drawn: None, texture: None }
    }
}

#[cfg(test)]
impl Replay {
    pub(super) fn start(&mut self) {
        self.at = Some(0.0);
    }

    pub(super) fn reached(&self) -> Option<f64> {
        self.at
    }
}

impl OscApp {
    /// The controls of the XY view's phosphor screen.
    pub(super) fn phosphor_rows(&mut self, ui: &mut Ui) {
        ui.checkbox(&mut self.s.xy_phosphor, tr("Phosphor screen"))
            .on_hover_text(tr("Brighter where the beam is slower, and fading, as on an analog scope"));
        if !self.s.xy_phosphor {
            self.replay.at = None;
            return;
        }
        egui::Grid::new("phosphor").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
            ui.label(tr("Afterglow"));
            let time = egui::DragValue::new(&mut self.s.xy_glow).speed(0.01).range(0.01..=10.0).suffix(" s");
            ui.add(time);
            ui.end_row();
            ui.label(tr("Brightness"));
            ui.add(egui::Slider::new(&mut self.s.xy_bright, 0.1..=10.0).logarithmic(true).show_value(false));
            ui.end_row();
            ui.label(tr("Replay"));
            ui.horizontal(|ui| {
                let playing = self.replay.at.is_some();
                let name = if playing { tr("■ Stop replay") } else { tr("▶ Replay the record") };
                if ui
                    .selectable_label(playing, name)
                    .on_hover_text(tr("Draw the capture on screen from its start to its end, again and again"))
                    .clicked()
                {
                    self.replay.at = (!playing).then_some(0.0);
                    self.replay.faded = Instant::now();
                    self.replay.screen.fade(0.0);
                    self.replay.drawn = None;
                }
                egui::ComboBox::from_id_salt("replay speed")
                    .width(60.0)
                    .selected_text(format!("×{}", self.s.xy_speed))
                    .show_ui(ui, |ui| {
                        for speed in SPEEDS {
                            ui.selectable_value(&mut self.s.xy_speed, speed, format!("×{speed}"));
                        }
                    });
            });
            ui.end_row();
        });
        if let (Some(at), Some(f)) = (self.replay.at, &self.frame) {
            let time = fill(tr("at {}"), &[&fmt_si(at * f.dt, "s")]);
            ui.label(RichText::new(time).weak().small());
        }
    }

    /// Bring the phosphor screen up to date and paint it into `plot`.
    pub(super) fn paint_phosphor(&mut self, ui: &Ui, plot: Rect) {
        let st = *self.st();
        let pal = self.screen_pal();
        let lit = self.screen_colours().math();
        let Some(f) = self.frame.clone() else { return };
        let (Some(a), Some(b)) = (&f.ch[0], &f.ch[1]) else { return };
        let len = a.len().min(b.len());
        let r = &mut self.replay;
        let side = r.screen.size() as f32;
        let div = side / VDIVS as f32;
        let place = |i: usize| {
            let to_div = |v: f32, c: usize| (v as f64 / st.ch[c].vdiv() + st.ch[c].offset_div) as f32;
            (side / 2.0 + to_div(a[i], 0) * div, side / 2.0 - to_div(b[i], 1) * div)
        };
        let passed = r.faded.elapsed().as_secs_f64().min(0.25);
        let fade = |r: &mut Replay, seconds: f64| {
            r.screen.fade((-seconds / self.s.xy_glow).exp() as f32);
            r.faded = Instant::now();
        };
        if let Some(at) = r.at.filter(|_| len > 1) {
            let wanted = (passed * self.s.xy_speed / f.dt).min(MOST as f64);
            // Not before there is a whole sample to move on by.
            let (from, to) = (at as usize % len, (at + wanted) as usize % len.max(1));
            if wanted >= 1.0 || from != to {
                fade(r, passed);
                let count = (wanted.ceil() as usize).max(1);
                // From the last sample drawn, so that the line has no gaps.
                let places = (0..=count).map(|k| place((from + k) % len));
                r.screen.trace(places, ENERGY / count as f32);
                r.at = Some((at + wanted) % len as f64);
            }
            ui.ctx().request_repaint();
        } else if r.drawn != Some((f.seq, st)) {
            // A view that changed starts the picture afresh.
            if r.drawn.is_some_and(|d| d.1.ch != st.ch) {
                r.screen.fade(0.0);
            }
            let since = r.faded.elapsed().as_secs_f64();
            fade(r, since);
            let range = f.range(st.t_left(), st.t_right(), len);
            let count = range.len().clamp(1, MOST);
            r.screen.trace(range.take(MOST).map(place), ENERGY / count as f32);
            r.drawn = Some((f.seq, st));
        }
        let colour = |c: Color32| [c.r(), c.g(), c.b()];
        let rgb = r.screen.picture(self.s.xy_bright, colour(pal.background), colour(lit));
        let image = egui::ColorImage::from_rgb([PIXELS, PIXELS], &rgb);
        let options = egui::TextureOptions::LINEAR;
        match &mut r.texture {
            Some(t) => t.set(image, options),
            None => r.texture = Some(ui.ctx().load_texture("phosphor", image, options)),
        }
        if let Some(t) = &r.texture {
            let uv = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
            ui.painter_at(plot).image(t.id(), plot, uv, Color32::WHITE);
        }
        pal.grid(&ui.painter_at(plot), plot, VDIVS as usize, VDIVS as usize, self.s.grid * 0.6);
    }
}
