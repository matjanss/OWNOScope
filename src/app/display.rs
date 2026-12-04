//! How the screen looks: dots, persistence and its picture, colours and the grid.

use std::time::Instant;

use super::screen::trace_points;
use super::*;
use crate::lang::{fill, tr};
use crate::persistence::{self, COLS, Persist, ROWS, Raster};

/// Size of the settings button on the screen.
const GRAPH_BUTTON: egui::Vec2 = vec2(24.0, 22.0);

/// Side of the square that marks a sample, in points.
const DOT: f32 = 1.8;

/// Colours of the traces.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Colours {
    channels: [[u8; 3]; 2],
    math: [u8; 3],
}

impl Default for Colours {
    fn default() -> Self {
        Colours { channels: [[245, 212, 66], [62, 199, 240]], math: [232, 106, 216] }
    }
}

impl Colours {
    /// Dark enough to read on a light background.
    pub fn light() -> Self {
        Colours { channels: [[130, 90, 0], [0, 98, 158]], math: [172, 30, 156] }
    }

    pub fn ch(&self, c: usize) -> Color32 {
        let [r, g, b] = self.channels[c.min(1)];
        Color32::from_rgb(r, g, b)
    }

    pub fn math(&self) -> Color32 {
        let [r, g, b] = self.math;
        Color32::from_rgb(r, g, b)
    }
}

/// What the persistence or digital phosphor picture was drawn for. Any change starts
/// it again.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct View {
    ch: [ChannelSettings; 2],
    tdiv_idx: usize,
    hpos: f64,
    dots: bool,
    persist: Persist,
    source: SourceKind,
}

/// The persistence picture and what is needed to keep it up to date.
pub(super) struct Screen {
    pub raster: Raster,
    view: Option<View>,
    /// The capture last added.
    added: Option<u64>,
    /// Seconds spent running: persistence times do not pass while stopped.
    clock: f64,
    ticked: Instant,
    texture: Option<egui::TextureHandle>,
    /// What the texture was made with, to know when to make it again.
    painted: Option<(bool, Colours, bool, [bool; 2])>,
}

impl Default for Screen {
    fn default() -> Self {
        Screen {
            raster: Raster::default(),
            view: None,
            added: None,
            clock: 0.0,
            ticked: Instant::now(),
            texture: None,
            painted: None,
        }
    }
}

/// The colour of a place that `hits` of `captures` captures went through: blue for
/// rare, over green and yellow to red for every time.
pub(super) fn graded(hits: u32, captures: u32) -> Color32 {
    // A logarithm, so that what happens once in a hundred times can still be told
    // from what happens once in a thousand.
    let v = if captures <= 1 { 1.0 } else { (hits.max(1) as f32).ln() / (captures as f32).ln() };
    heat(v)
}

/// From blue at 0 over green and yellow to red at 1.
pub(super) fn heat(v: f32) -> Color32 {
    const STOPS: [[f32; 3]; 5] =
        [[40.0, 70.0, 200.0], [30.0, 190.0, 220.0], [60.0, 210.0, 80.0], [250.0, 220.0, 50.0], [240.0, 60.0, 40.0]];
    let x = v.clamp(0.0, 1.0) * (STOPS.len() - 1) as f32;
    let i = (x as usize).min(STOPS.len() - 2);
    let mix = |k: usize| (STOPS[i][k] + (STOPS[i + 1][k] - STOPS[i][k]) * (x - i as f32)) as u8;
    Color32::from_rgb(mix(0), mix(1), mix(2))
}

/// The samples of a trace between two times as separate points.
pub(super) fn dot_points(
    f: &Frame,
    d: &[f32],
    tl: f64,
    right: f64,
    t_to_x: &dyn Fn(f64) -> f32,
    v_to_y: impl Fn(f64) -> f32,
) -> Vec<Pos2> {
    let r = f.range(tl, right, d.len());
    r.filter(|&i| d[i].is_finite()).map(|i| pos2(t_to_x(f.t0 + i as f64 * f.dt), v_to_y(d[i] as f64))).collect()
}

/// A small square at every point, as one shape.
pub(super) fn draw_dots(painter: &egui::Painter, points: &[Pos2], colour: Color32) {
    let mut mesh = egui::Mesh::default();
    for &p in points {
        mesh.add_colored_rect(Rect::from_center_size(p, vec2(DOT, DOT)), colour);
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// A choice of persistence in the chosen language.
fn persist_text(p: Persist) -> String {
    match p {
        Persist::Off => tr("Off").into(),
        Persist::Recent => fill(tr("Last {} captures"), &[&crate::persistence::RECENT]),
        Persist::Infinite => tr("Infinite").into(),
        Persist::Seconds(_) => p.label(),
    }
}

impl OscApp {
    /// One trace of a capture, as lines or as dots.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn trace(
        &self,
        painter: &egui::Painter,
        f: &Frame,
        d: &[f32],
        (tl, t_right): (f64, f64),
        plot: Rect,
        t_to_x: &dyn Fn(f64) -> f32,
        v_to_y: impl Fn(f64) -> f32,
        stroke: Stroke,
    ) {
        if self.s.dots {
            draw_dots(painter, &dot_points(f, d, tl, t_right, t_to_x, v_to_y), stroke.color);
        } else {
            super::screen::draw_trace(painter, trace_points(f, d, tl, t_right, plot, t_to_x, v_to_y), stroke);
        }
    }

    /// Whether the screen shows the persistence picture; the plain afterglow of the
    /// last captures is drawn without one.
    pub(super) fn uses_raster(&self) -> bool {
        // The digital phosphor takes the place of persistence.
        if self.s.dpo {
            return false;
        }
        // Roll mode's moving trace would only smear: it is drawn plain.
        if self.frame.as_ref().is_some_and(|f| f.rolling) {
            return false;
        }
        match self.s.persist {
            Persist::Off => false,
            Persist::Recent => self.s.graded,
            _ => true,
        }
    }

    /// Whether the picture takes the place of the live traces.
    pub(super) fn graded_screen(&self) -> bool {
        self.s.graded && self.uses_raster()
    }

    /// Bring the persistence picture up to date.
    pub(super) fn update_persistence(&mut self, ctx: &egui::Context) {
        // Looking back through the history paints nothing new.
        if self.viewing.is_some() {
            return;
        }
        let passed = self.screen.ticked.elapsed().as_secs_f64();
        self.screen.ticked = Instant::now();
        let st = *self.st();
        if st.running {
            self.screen.clock += passed;
        }
        if !self.uses_raster() || self.s.xy {
            if self.screen.view.is_some() {
                self.screen = Screen::default();
            }
            return;
        }
        let Some(f) = self.frame.clone() else { return };
        let view = self.view_of(&f);
        if self.screen.view != Some(view) {
            self.clear_persistence();
            self.screen.view = Some(view);
        }
        if self.screen.added != Some(f.seq) && self.has_its_place(&f) {
            let spans = std::array::from_fn(|c| match &f.ch[c] {
                Some(d) if st.ch[c].on => self.spans(&f, d, c),
                _ => Vec::new(),
            });
            self.screen.raster.add(spans, self.screen.clock, self.s.persist);
            self.screen.added = Some(f.seq);
            self.screen.painted = None;
        }
        if self.screen.raster.expire(self.screen.clock, self.s.persist) {
            self.screen.painted = None;
        }
        // Old captures leave even when no new ones arrive.
        if st.running && matches!(self.s.persist, Persist::Seconds(_)) {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }

    pub(super) fn view_of(&self, f: &Frame) -> View {
        let st = self.st();
        View {
            ch: st.ch,
            tdiv_idx: st.tdiv_idx,
            hpos: st.hpos,
            dots: self.s.dots,
            persist: self.s.persist,
            source: f.source,
        }
    }

    /// Whether a capture belongs in a picture of the view as it is: while running, one
    /// from before a change of the controls does not.
    pub(super) fn has_its_place(&self, f: &Frame) -> bool {
        let st = self.st();
        let current = f.settings.ch == st.ch && f.settings.tdiv_idx == st.tdiv_idx && f.settings.hpos == st.hpos;
        current || !st.running
    }

    /// The cells of the picture that a trace of channel `c` covers.
    fn spans(&self, f: &Frame, d: &[f32], c: usize) -> Vec<persistence::Span> {
        let st = self.st();
        let (tl, t_right) = (st.t_left(), st.t_right());
        let area = Rect::from_min_size(Pos2::ZERO, vec2(COLS as f32, ROWS as f32));
        let t_to_x = |t: f64| ((t - tl) / (t_right - tl)) as f32 * area.width();
        let cs = st.ch[c];
        let per_div = ROWS as f32 / VDIVS as f32;
        let v_to_y = |v: f64| area.center().y - ((v / cs.vdiv() + cs.offset_div) as f32) * per_div;
        let xy = |p: Pos2| (p.x, p.y);
        if self.s.dots {
            persistence::dot_spans(dot_points(f, d, tl, t_right, &t_to_x, v_to_y).into_iter().map(xy))
        } else {
            let points = trace_points(f, d, tl, t_right, area, &t_to_x, v_to_y);
            persistence::line_spans(points.into_iter().map(xy))
        }
    }

    pub(super) fn clear_persistence(&mut self) {
        self.screen.raster.clear();
        self.screen.added = None;
        self.screen.painted = None;
        self.history.clear();
    }

    /// Draw the persistence picture over the plot.
    pub(super) fn draw_persistence(&mut self, painter: &egui::Painter, plot: Rect) {
        let on = [self.st().ch[0].on, self.st().ch[1].on];
        let look = (self.s.graded, self.screen_colours(), self.screen_pal().dark, on);
        if self.screen.painted != Some(look) {
            let image = self.persistence_image();
            let options = egui::TextureOptions::LINEAR;
            match &mut self.screen.texture {
                Some(t) => t.set(image, options),
                None => self.screen.texture = Some(painter.ctx().load_texture("persistence", image, options)),
            }
            self.screen.painted = Some(look);
        }
        if let Some(t) = &self.screen.texture {
            let whole = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
            painter.image(t.id(), plot, whole, Color32::WHITE);
        }
    }

    fn persistence_image(&self) -> egui::ColorImage {
        let raster = &self.screen.raster;
        let captures = raster.captures();
        let mut pixels = vec![Color32::TRANSPARENT; COLS * ROWS];
        if self.s.graded {
            // The more frequent of the two channels decides a shared place.
            let counts = [raster.channel(0), raster.channel(1)];
            for (i, p) in pixels.iter_mut().enumerate() {
                let hits = counts.iter().filter_map(|c| c.get(i)).copied().max().unwrap_or(0);
                if hits > 0 {
                    let colour = graded(hits, captures);
                    // The same colours, deeper on a light screen.
                    *p = if self.screen_pal().dark { colour } else { colour.lerp_to_gamma(Color32::BLACK, 0.2) };
                }
            }
        } else {
            for c in (0..2).filter(|&c| self.st().ch[c].on) {
                let colour = self.screen_colours().ch(c).gamma_multiply(0.4);
                for (p, &hits) in pixels.iter_mut().zip(raster.channel(c)) {
                    if hits > 0 {
                        *p = p.blend(colour);
                    }
                }
            }
        }
        egui::ColorImage::new([COLS, ROWS], pixels)
    }

    /// The button in the top left corner of the scope screen and the settings it
    /// opens. Returns the room it takes, for what is drawn beside it.
    pub(super) fn graph_button(&mut self, ui: &mut Ui, at: Pos2) -> f32 {
        let pal = self.screen_pal();
        let rect = Rect::from_min_size(at, GRAPH_BUTTON);
        // Drags too, so that one starting here does not take hold of something on the
        // screen behind it.
        let button = ui.interact(rect, ui.scope_id().with("graph settings"), Sense::click_and_drag());
        let lit = button.hovered() || button.has_focus();
        ui.painter().rect_filled(rect, egui::CornerRadius::same(10), pal.chip_fill());
        let font = egui::FontId::new(14.0, icons::family());
        let colour = if lit { pal.text } else { pal.text.gamma_multiply(0.7) };
        ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, icons::SLIDERS, font, colour);
        let words = tr("Screen settings");
        button.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, words));
        let button = button.on_hover_text(words);
        if std::mem::take(&mut self.open_graph_menu) {
            ui_kit::open_menu(&button);
        }
        ui_kit::popup_below(&button, |ui| self.graph_settings(ui));
        GRAPH_BUTTON.x
    }

    /// Everything about how the scope screen looks.
    fn graph_settings(&mut self, ui: &mut Ui) {
        let pal = self.ui_pal();
        ui.set_width(300.0);
        // The least window leaves less height than all of it takes.
        let room = ui.ctx().content_rect().height() - 140.0;
        egui::ScrollArea::vertical().min_scrolled_height(room).max_height(room).show(ui, |ui| self.graph_rows(ui, pal));
    }

    fn graph_rows(&mut self, ui: &mut Ui, pal: &'static theme::Palette) {
        let captures = self.screen.raster.captures();
        let words = [tr("Traces"), tr("Persistence"), tr("Grid"), tr("Colours")];
        let column = ui_kit::column(ui, &words);
        ui_kit::line(ui, pal, column, tr("Traces"), |ui| {
            let kinds = [(false, RichText::new(tr("Lines"))), (true, RichText::new(tr("Dots")))];
            let hints = ["", tr("Only the samples, with nothing drawn between them")];
            ui_kit::choose(ui, pal, "traces", &mut self.s.dots, &kinds, &hints);
        });
        ui_kit::line(ui, pal, column, tr("Grid"), |ui| {
            let mut percent = (self.s.grid * 100.0) as f64;
            fn value(v: &mut f64) -> egui::DragValue<'_> {
                egui::DragValue::new(v).range(0.0..=200.0).fixed_decimals(0).suffix(" %")
            }
            if ui_kit::slider(ui, &mut percent, 0.0..=200.0, 56.0, value).changed() {
                self.s.grid = percent as f32 / 100.0;
            }
        });
        // Those of the screen as it is now: dark and light each have a set.
        let dark = self.screen_pal().dark;
        let standard = if dark { Colours::default() } else { Colours::light() };
        ui_kit::line(ui, pal, column, tr("Colours"), |ui| {
            let colours = if dark { &mut self.s.colours } else { &mut self.s.light_colours };
            ui.spacing_mut().item_spacing.x = 3.0;
            ui.spacing_mut().button_padding.x = 4.0;
            for c in 0..2 {
                ui.color_edit_button_srgb(&mut colours.channels[c]).on_hover_text(format!("CH{}", c + 1));
            }
            ui.color_edit_button_srgb(&mut colours.math).on_hover_text(tr("Math"));
            if ui.small_button(tr("Standard")).clicked() {
                *colours = standard;
            }
        });
        ui.add_enabled_ui(self.s.appearance != theme::Appearance::Dark, |ui| self.dark_screen_row(ui));
        ui.separator();
        self.digital_rows(ui, column);
        ui.separator();
        // The digital phosphor takes the place of persistence.
        if self.s.dpo {
            ui.label(RichText::new(tr("Persistence is off with digital phosphor.")).weak().small());
            return;
        }
        ui_kit::line(ui, pal, column, tr("Persistence"), |ui| {
            let width = ui.available_width().min(150.0);
            let all: Vec<Persist> = Persist::all().collect();
            ui_kit::pick(ui, "persist", width, &mut self.s.persist, &all, |p| persist_text(*p))
                .on_hover_text(tr("How long earlier captures stay on the screen"));
        });
        ui.add_enabled_ui(self.s.persist != Persist::Off, |ui| {
            ui_kit::toggle_row(ui, pal, &mut self.s.graded, tr("Colour by rate"))
                .on_hover_text(tr("Colour each place by how often the signal goes through it: blue rarely, red always"))
                .on_disabled_hover_text(tr("Needs persistence"));
        });
        if self.uses_raster() {
            ui.horizontal(|ui| {
                if ui.button(tr("Clear")).clicked() {
                    self.clear_persistence();
                }
                let text = fill(tr("{} captures on screen"), &[&captures]);
                ui.label(RichText::new(text).weak().small());
            });
            ui.label(
                RichText::new(tr("Starts again when ranges, timebase or trigger point change. XY shows the last 10."))
                    .weak()
                    .small(),
            );
        }
    }
}
