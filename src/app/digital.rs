//! The digital phosphor of the scope screen: brighter where the traces are often or
//! long, and fading. The captures light a `Phosphor` of each channel, shown as one
//! picture over the grid; all of it is computed here, without shaders.

use crate::settings::MAX_CHANNELS;
use std::time::{Duration, Instant};

use super::display::TraceStyle;
use super::display::{View, heat};
use super::screen::trace_points;
use super::*;
use crate::lang::tr;
use crate::persistence::{COLS, ROWS};
use crate::phosphor::{Phosphor, level};

/// The colours of the digital phosphor.
#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
pub enum Scheme {
    /// Each channel in its colour.
    #[default]
    Trace,
    /// Blue where rare, red where it always is.
    Temperature,
    /// The green of an old tube.
    Green,
}

impl Scheme {
    pub const ALL: [Scheme; 3] = [Scheme::Trace, Scheme::Temperature, Scheme::Green];

    pub fn label(self) -> &'static str {
        match self {
            Scheme::Trace => "Trace colours",
            Scheme::Temperature => "Temperature",
            Scheme::Green => "Green",
        }
    }
}

/// What the picture was made with, to know when to make it again.
type Look = (f32, Scheme, display::Colours, bool, [bool; MAX_CHANNELS]);

pub(super) struct Digital {
    /// The light of each channel; empty while the phosphor is off.
    channels: Vec<Phosphor>,
    view: Option<View>,
    /// The capture last drawn.
    added: Option<u64>,
    /// When the light last faded.
    faded: Instant,
    /// One picture for the whole screen or CH1's pane, one for CH2's.
    texture: [Option<egui::TextureHandle>; MAX_CHANNELS],
    painted: [Option<Look>; MAX_CHANNELS],
}

impl Default for Digital {
    fn default() -> Self {
        Digital {
            channels: Vec::new(),
            view: None,
            added: None,
            faded: Instant::now(),
            texture: Default::default(),
            painted: [None; MAX_CHANNELS],
        }
    }
}

impl Digital {
    /// Start again with a dark screen.
    pub(super) fn clear(&mut self) {
        self.channels.clear();
        self.added = None;
        self.painted = [None; MAX_CHANNELS];
    }

    /// All the light there is.
    #[cfg(test)]
    pub(super) fn light(&self) -> f32 {
        self.channels.iter().flat_map(|p| p.glow()).sum()
    }
}

impl OscApp {
    /// Whether the screen shows the digital phosphor instead of the live traces. Roll
    /// mode's moving trace would only smear, and the history shows single captures.
    pub(super) fn shows_digital(&self) -> bool {
        self.s.dpo && self.past.scroll.is_none() && !self.frame.as_ref().is_some_and(|f| f.rolling)
    }

    /// Fade the light and let a new capture add to it.
    pub(super) fn update_digital(&mut self, ctx: &egui::Context) {
        let passed = self.digital.faded.elapsed().as_secs_f64();
        self.digital.faded = Instant::now();
        // Looking back through the history paints nothing new and loses nothing.
        if self.s.dpo && (self.past.scroll.is_some()) {
            return;
        }
        if !self.shows_digital() || self.s.xy {
            if !self.digital.channels.is_empty() {
                self.digital = Digital::default();
            }
            return;
        }
        let Some(f) = self.frame.clone() else { return };
        let view = self.view_of(&f);
        if self.digital.view != Some(view) {
            self.digital.clear();
            self.digital.view = Some(view);
        }
        let running = self.st().running;
        let mut lit = false;
        if running {
            let part = (-passed / self.s.dpo_decay).exp() as f32;
            for p in &mut self.digital.channels {
                lit |= p.fade(part);
            }
            if lit {
                self.digital.painted = [None; MAX_CHANNELS];
            }
        }
        if self.digital.added != Some(f.seq) && self.has_its_place(&f) {
            if self.digital.channels.is_empty() {
                self.digital.channels = (0..MAX_CHANNELS).map(|_| Phosphor::new(COLS, ROWS)).collect();
            }
            for c in 0..MAX_CHANNELS {
                if let (true, Some(d)) = (self.st().ch[c].on, &f.ch[c]) {
                    let st = *self.st();
                    let times = self.view_times();
                    expose(&mut self.digital.channels[c], &f, d, times, &st, c, self.s.traces);
                }
            }
            self.digital.added = Some(f.seq);
            self.digital.painted = [None; MAX_CHANNELS];
            lit = true;
        }
        // The light goes on fading when no captures come.
        if running && lit {
            ctx.request_repaint_after(Duration::from_millis(33));
        }
    }

    /// Draw the phosphor of the channels `here` over a plot.
    pub(super) fn draw_digital(&mut self, painter: &egui::Painter, plot: Rect, here: [bool; MAX_CHANNELS]) {
        if self.digital.channels.is_empty() || here == [false; MAX_CHANNELS] {
            return;
        }
        let on: [bool; MAX_CHANNELS] = std::array::from_fn(|c| here[c] && self.st().ch[c].on);
        let slot = here.iter().position(|&h| h).unwrap_or(0);
        let dark = self.screen_pal().dark;
        let look = (self.s.dpo_bright, self.s.dpo_scheme, self.screen_colours(), dark, on);
        if self.digital.painted[slot] != Some(look) {
            let image = self.digital_image(on);
            let options = egui::TextureOptions::LINEAR;
            match &mut self.digital.texture[slot] {
                Some(t) => t.set(image, options),
                None => {
                    self.digital.texture[slot] = Some(painter.ctx().load_texture("digital phosphor", image, options))
                }
            }
            self.digital.painted[slot] = Some(look);
        }
        if let Some(t) = &self.digital.texture[slot] {
            let whole = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
            painter.image(t.id(), plot, whole, Color32::WHITE);
        }
    }

    fn digital_image(&self, on: [bool; MAX_CHANNELS]) -> egui::ColorImage {
        let gain = self.s.dpo_bright;
        let dark = self.screen_pal().dark;
        // Deeper on a light screen.
        let deep = |c: Color32| if dark { c } else { c.lerp_to_gamma(Color32::BLACK, 0.2) };
        let mut pixels = vec![Color32::TRANSPARENT; COLS * ROWS];
        let glows: Vec<&[f32]> = self.digital.channels.iter().map(|p| p.glow()).collect();
        match self.s.dpo_scheme {
            Scheme::Trace => {
                for (c, &glow) in glows.iter().enumerate() {
                    if !on[c] {
                        continue;
                    }
                    let colour = self.screen_colours().ch(c);
                    for (p, &light) in pixels.iter_mut().zip(glow) {
                        if light > 0.0 {
                            *p = p.blend(colour.gamma_multiply(level(light, gain)));
                        }
                    }
                }
            }
            scheme => {
                let green = deep(Color32::from_rgb(90, 255, 130));
                for (i, p) in pixels.iter_mut().enumerate() {
                    // The brightest channel decides a shared place.
                    let light = (0..MAX_CHANNELS).filter(|&c| on[c]).map(|c| glows[c][i]).fold(0.0f32, f32::max);
                    if light <= 0.0 {
                        continue;
                    }
                    let v = level(light, gain);
                    *p = if scheme == Scheme::Green {
                        green.gamma_multiply(v)
                    } else {
                        deep(heat(v)).gamma_multiply((v * 4.0).min(1.0))
                    };
                }
            }
        }
        egui::ColorImage::new([COLS, ROWS], pixels)
    }

    /// The controls of the digital phosphor, in the screen's settings.
    pub(super) fn digital_rows(&mut self, ui: &mut Ui, column: f32) {
        let pal = self.ui_pal();
        ui_kit::toggle_row(ui, pal, &mut self.s.dpo, tr("Digital phosphor")).on_hover_text(tr(
            "Brighter where the signal is often or long, and fading, as on a digital phosphor scope",
        ));
        if !self.s.dpo {
            return;
        }
        ui_kit::line(ui, pal, column, tr("Decay"), |ui| {
            let step = self.s.dpo_decay * 0.02;
            let time =
                egui::DragValue::new(&mut self.s.dpo_decay).speed(step).range(0.05..=30.0).max_decimals(2).suffix(" s");
            ui_kit::value_box(ui, 64.0, time);
        });
        ui_kit::line(ui, pal, column, tr("Brightness"), |ui| {
            ui.add(egui::Slider::new(&mut self.s.dpo_bright, 0.1..=10.0).logarithmic(true).show_value(false));
        });
        let kinds = Scheme::ALL.map(|s| (s, RichText::new(tr(s.label()))));
        ui_kit::choose(ui, pal, "phosphor colours", &mut self.s.dpo_scheme, &kinds, &["", "", ""]);
        if ui.button(tr("Clear")).clicked() {
            self.digital.clear();
        }
    }
}

/// Let the beam draw a capture's trace of channel `c` once. A level trace across the
/// whole screen gives each pixel it passes one unit of light, whatever the timebase;
/// a steep edge shares as little over many pixels.
fn expose(
    p: &mut Phosphor,
    f: &Frame,
    d: &[f32],
    (tl, t_right): (f64, f64),
    st: &Settings,
    c: usize,
    style: TraceStyle,
) {
    let dots = style == TraceStyle::Dots;
    let area = Rect::from_min_size(Pos2::ZERO, vec2(COLS as f32, ROWS as f32));
    let t_to_x = |t: f64| ((t - tl) / (t_right - tl)) as f32 * area.width();
    let cs = st.ch[c];
    let per_div = ROWS as f32 / VDIVS as f32;
    let v_to_y = |v: f64| area.center().y - ((v / cs.vdiv() + cs.offset_div) as f32) * per_div;
    let range = f.range(tl, t_right, d.len());
    // Few samples are joined as the screen joins them; many are taken as they are,
    // since each stands for the same time.
    let points: Vec<Pos2> = if !dots && range.len() * 4 < COLS {
        trace_points(f, d, style, (tl, t_right), area, &t_to_x, v_to_y)
    } else {
        range.map(|i| pos2(t_to_x(f.t0 + i as f64 * f.dt), v_to_y(d[i] as f64))).collect()
    };
    let (Some(first), Some(last)) = (points.first(), points.last()) else { return };
    let energy = (last.x - first.x).abs() / (points.len().max(2) - 1) as f32;
    if dots {
        points.iter().filter(|p| p.y.is_finite()).for_each(|q| p.light(q.x, q.y, energy));
    } else {
        p.trace(points.iter().map(|q| (q.x, q.y)), energy);
    }
}
