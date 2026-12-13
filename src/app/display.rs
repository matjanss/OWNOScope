//! How the screen looks: how traces are drawn, persistence and its picture, colours and the grid.

use crate::settings::MAX_CHANNELS;
use std::time::Instant;

use super::panes::{MathPane, Split};
use super::screen::trace_points;
use super::*;
use crate::lang::{fill, tr};
use crate::persistence::{self, COLS, Persist, ROWS, Raster};

/// Side of the square that is a sample drawn as a dot, in points.
const DOT: f32 = 1.8;
/// Side of the square that marks a sample on a line, and how far apart samples must
/// be for the marks to be drawn.
const MARK: f32 = 3.6;
const MARK_APART: f32 = 8.0;

/// How a trace is drawn from its samples.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum TraceStyle {
    /// Smooth curves between the samples, where they are few on the screen.
    #[default]
    Sinc,
    /// A monotone cubic through the samples: smooth, and no overshoot at edges.
    Smooth,
    /// Straight lines from sample to sample.
    Linear,
    /// The samples alone.
    Dots,
}

/// Colours of the traces.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Colours {
    #[serde(deserialize_with = "colours_from_file")]
    channels: [[u8; 3]; MAX_CHANNELS],
    math: [u8; 3],
}

/// Files from when there were two channels still read: the others have their own colours.
fn colours_from_file<'de, D: serde::Deserializer<'de>>(d: D) -> Result<[[u8; 3]; MAX_CHANNELS], D::Error> {
    // What a file of two holds is read as a prefix: the others keep their own colours.
    let mut out = Colours::default().channels;
    crate::settings::read_list(d, &mut out)?;
    Ok(out)
}

impl Default for Colours {
    fn default() -> Self {
        Colours { channels: [[245, 212, 66], [62, 199, 240], [120, 226, 110], [255, 128, 96]], math: [232, 106, 216] }
    }
}

impl Colours {
    /// Dark enough to read on a light background.
    pub fn light() -> Self {
        Colours { channels: [[130, 90, 0], [0, 98, 158], [26, 120, 40], [172, 48, 18]], math: [172, 30, 156] }
    }

    pub fn ch(&self, c: usize) -> Color32 {
        let [r, g, b] = self.channels[c.min(MAX_CHANNELS - 1)];
        Color32::from_rgb(r, g, b)
    }

    pub fn math(&self) -> Color32 {
        let [r, g, b] = self.math;
        Color32::from_rgb(r, g, b)
    }
}

/// How the XY view looks: its own, apart from the screen's.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct XyLook {
    /// The samples alone instead of lines between them.
    pub samples_only: bool,
    /// Brightness of the grid, 1 as designed.
    pub grid: f32,
    /// The figure's colour on a dark screen, and on a light one.
    colour: [u8; 3],
    light_colour: [u8; 3],
    /// The last captures faintly behind the newest.
    pub trail: bool,
}

impl Default for XyLook {
    fn default() -> Self {
        XyLook::like(false, 1.0, &Colours::default(), &Colours::light(), false)
    }
}

impl XyLook {
    /// As the screen is set: what saved settings from before the view had its own take.
    pub fn like(dots: bool, grid: f32, colours: &Colours, light_colours: &Colours, trail: bool) -> Self {
        XyLook { samples_only: dots, grid, colour: colours.math, light_colour: light_colours.math, trail }
    }

    pub fn colour(&self, dark: bool) -> Color32 {
        let [r, g, b] = if dark { self.colour } else { self.light_colour };
        Color32::from_rgb(r, g, b)
    }

    fn colour_mut(&mut self, dark: bool) -> &mut [u8; 3] {
        if dark { &mut self.colour } else { &mut self.light_colour }
    }
}

/// The brightness of a grid, in per cent of how it is designed.
fn grid_slider(ui: &mut Ui, grid: &mut f32) {
    let mut percent = (*grid * 100.0) as f64;
    fn value(v: &mut f64) -> egui::DragValue<'_> {
        egui::DragValue::new(v).range(0.0..=200.0).fixed_decimals(0).suffix(" %")
    }
    if ui_kit::slider(ui, &mut percent, 0.0..=200.0, 56.0, value).changed() {
        *grid = percent as f32 / 100.0;
    }
}

/// What the persistence or digital phosphor picture was drawn for. Any change starts
/// it again.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct View {
    ch: [ChannelSettings; MAX_CHANNELS],
    time_per_div: f64,
    hpos: f64,
    traces: TraceStyle,
    persist: Persist,
    source: SourceKind,
}

/// Colour by rate, the colours, a dark screen and the channels shown.
type Look = (bool, Colours, bool, [bool; MAX_CHANNELS]);

/// The persistence picture and what is needed to keep it up to date.
pub(super) struct Screen {
    pub raster: Raster,
    view: Option<View>,
    /// The capture last added.
    added: Option<u64>,
    /// Seconds spent running: persistence times do not pass while stopped.
    clock: f64,
    ticked: Instant,
    /// One picture for the whole screen or CH1's pane, one for CH2's.
    texture: [Option<egui::TextureHandle>; MAX_CHANNELS],
    /// What each texture was made with, to know when to make it again.
    painted: [Option<Look>; MAX_CHANNELS],
}

impl Default for Screen {
    fn default() -> Self {
        Screen {
            raster: Raster::default(),
            view: None,
            added: None,
            clock: 0.0,
            ticked: Instant::now(),
            texture: Default::default(),
            painted: [None; MAX_CHANNELS],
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
    draw_squares(painter, points, DOT, colour);
}

fn draw_squares(painter: &egui::Painter, points: &[Pos2], side: f32, colour: Color32) {
    let mut mesh = egui::Mesh::default();
    for &p in points {
        mesh.add_colored_rect(Rect::from_center_size(p, vec2(side, side)), colour);
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// Whether samples that far apart on the screen, in points, are marked on their line.
pub(super) fn marked(apart: f32) -> bool {
    apart >= MARK_APART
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
    /// One trace of a capture, as a line or as dots. A line gets marks on the
    /// samples where they are far enough apart to be told from what joins them.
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
        let style = self.s.traces;
        if style == TraceStyle::Dots {
            draw_dots(painter, &dot_points(f, d, tl, t_right, t_to_x, v_to_y), stroke.color);
            return;
        }
        let line = trace_points(f, d, style, (tl, t_right), plot, t_to_x, &v_to_y);
        super::screen::draw_trace(painter, line, stroke);
        if self.s.sample_dots && marked(t_to_x(f.t0 + f.dt) - t_to_x(f.t0)) {
            draw_squares(painter, &dot_points(f, d, tl, t_right, t_to_x, v_to_y), MARK, stroke.color);
        }
    }

    /// Whether the screen shows the persistence picture.
    pub(super) fn uses_raster(&self) -> bool {
        // The digital phosphor takes the place of persistence.
        if self.s.dpo {
            return false;
        }
        // Roll mode's moving trace would only smear: it is drawn plain.
        if self.frame.as_ref().is_some_and(|f| f.rolling) {
            return false;
        }
        self.s.persist != Persist::Off
    }

    /// Whether the picture takes the place of the live traces.
    pub(super) fn graded_screen(&self) -> bool {
        self.s.graded && self.uses_raster()
    }

    /// Bring the persistence picture up to date.
    pub(super) fn update_persistence(&mut self, ctx: &egui::Context) {
        // Looking back through the history paints nothing new.
        if self.scroll.is_some() {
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
            self.screen.painted = [None; MAX_CHANNELS];
        }
        if self.screen.raster.expire(self.screen.clock, self.s.persist) {
            self.screen.painted = [None; MAX_CHANNELS];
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
            time_per_div: st.time_per_div,
            hpos: st.hpos,
            traces: self.s.traces,
            persist: self.s.persist,
            source: f.source,
        }
    }

    /// Whether a capture belongs in a picture of the view as it is: while running, one
    /// from before a change of the controls does not.
    pub(super) fn has_its_place(&self, f: &Frame) -> bool {
        let st = self.st();
        let current =
            f.settings.ch == st.ch && f.settings.time_per_div == st.time_per_div && f.settings.hpos == st.hpos;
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
        if self.s.traces == TraceStyle::Dots {
            persistence::dot_spans(dot_points(f, d, tl, t_right, &t_to_x, v_to_y).into_iter().map(xy))
        } else {
            let points = trace_points(f, d, self.s.traces, (tl, t_right), area, &t_to_x, v_to_y);
            persistence::line_spans(points.into_iter().map(xy))
        }
    }

    pub(super) fn clear_persistence(&mut self) {
        self.screen.raster.clear();
        self.screen.added = None;
        self.screen.painted = [None; MAX_CHANNELS];
        self.history.clear();
    }

    /// Draw the persistence picture of the channels `here` over a plot.
    pub(super) fn draw_persistence(&mut self, painter: &egui::Painter, plot: Rect, here: [bool; MAX_CHANNELS]) {
        if here == [false; MAX_CHANNELS] {
            return;
        }
        let on: [bool; MAX_CHANNELS] = std::array::from_fn(|c| here[c] && self.st().ch[c].on);
        let slot = here.iter().position(|&h| h).unwrap_or(0);
        let look = (self.s.graded, self.screen_colours(), self.screen_pal().dark, on);
        if self.screen.painted[slot] != Some(look) {
            let image = self.persistence_image(on);
            let options = egui::TextureOptions::LINEAR;
            match &mut self.screen.texture[slot] {
                Some(t) => t.set(image, options),
                None => self.screen.texture[slot] = Some(painter.ctx().load_texture("persistence", image, options)),
            }
            self.screen.painted[slot] = Some(look);
        }
        if let Some(t) = &self.screen.texture[slot] {
            let whole = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
            painter.image(t.id(), plot, whole, Color32::WHITE);
        }
    }

    fn persistence_image(&self, on: [bool; MAX_CHANNELS]) -> egui::ColorImage {
        let raster = &self.screen.raster;
        let captures = raster.captures();
        let mut pixels = vec![Color32::TRANSPARENT; COLS * ROWS];
        if self.s.graded {
            // The more frequent of the two channels decides a shared place.
            let counts: [&[u32]; MAX_CHANNELS] = std::array::from_fn(|c| if on[c] { raster.channel(c) } else { &[] });
            for (i, p) in pixels.iter_mut().enumerate() {
                let hits = counts.iter().filter_map(|c| c.get(i)).copied().max().unwrap_or(0);
                if hits > 0 {
                    let colour = graded(hits, captures);
                    // The same colours, deeper on a light screen.
                    *p = if self.screen_pal().dark { colour } else { colour.lerp_to_gamma(Color32::BLACK, 0.2) };
                }
            }
        } else {
            for c in (0..MAX_CHANNELS).filter(|&c| on[c]) {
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

    /// Everything about how the scope screen looks.
    pub(super) fn graph_rows(&mut self, ui: &mut Ui) {
        let pal = self.ui_pal();
        let words = [tr("Traces"), tr("Persistence"), tr("Grid"), tr("Colours"), tr("Split"), tr("Math")];
        let column = ui_kit::column(ui, &words);
        self.split_rows(ui, column);
        ui.separator();
        self.look_rows(ui, column);
        ui_kit::toggle_row(ui, pal, &mut self.s.parts.pointer, tr("Readout at the pointer"))
            .on_hover_text(tr("Time and levels beside the mouse pointer"));
        self.text_back_row(ui, "screen");
        ui.separator();
        self.digital_rows(ui, column);
        ui.separator();
        // The digital phosphor takes the place of persistence.
        if self.s.dpo {
            ui.label(RichText::new(tr("Persistence is off with digital phosphor.")).weak().small());
            return;
        }
        self.persistence_row(ui, column);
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
                let text = fill(tr("{} captures on screen"), &[&self.screen.raster.captures()]);
                ui.label(RichText::new(text).weak().small());
            });
            ui.label(
                RichText::new(tr("Starts again when ranges, timebase or trigger point change. XY shows the last 10."))
                    .weak()
                    .small(),
            );
        }
    }

    /// Whether the screen is split, and where the math trace then goes.
    fn split_rows(&mut self, ui: &mut Ui, column: f32) {
        let pal = self.ui_pal();
        ui_kit::line(ui, pal, column, tr("Split"), |ui| {
            let kinds = Split::ALL.map(|s| (s, RichText::new(tr(s.label()))));
            let hint = tr("A pane for each channel, all with the same time/div");
            ui_kit::choose(ui, pal, "split", &mut self.s.split, &kinds, &["", hint, hint]);
        });
        if self.s.split != Split::Off && self.s.math != MathOp::Off {
            ui_kit::line(ui, pal, column, tr("Math"), |ui| {
                let width = ui.available_width().min(150.0);
                let channels = self.st().channels();
                let all: Vec<MathPane> =
                    MathPane::ALL.into_iter().filter(|m| m.channel().is_none_or(|c| c < channels)).collect();
                ui_kit::pick(ui, "math pane", width, &mut self.s.math_pane, &all, |m| tr(m.label()).into());
            });
        }
    }

    pub(super) fn persistence_row(&mut self, ui: &mut Ui, column: f32) {
        let pal = self.ui_pal();
        ui_kit::line(ui, pal, column, tr("Persistence"), |ui| {
            let width = ui.available_width().min(150.0);
            let all: Vec<Persist> = Persist::all().collect();
            ui_kit::pick(ui, "persist", width, &mut self.s.persist, &all, |p| persist_text(*p))
                .on_hover_text(tr("How long earlier captures stay on the screen"));
        });
    }

    /// How the screen's traces are drawn, its grid and its colours.
    fn look_rows(&mut self, ui: &mut Ui, column: f32) {
        let pal = self.ui_pal();
        ui_kit::line(ui, pal, column, tr("Traces"), |ui| {
            let kinds = [
                (TraceStyle::Sinc, RichText::new("Sin(x)/x")),
                (TraceStyle::Smooth, RichText::new(tr("Smooth"))),
                (TraceStyle::Linear, RichText::new(tr("Linear"))),
                (TraceStyle::Dots, RichText::new(tr("Dots"))),
            ];
            let hints = [
                tr("Smooth curves between samples. On very fast edges they add some overshoot of their own"),
                tr("A smooth curve through the samples that never overshoots: flat tops stay flat"),
                tr("Straight lines from sample to sample"),
                tr("Only the samples, with nothing drawn between them"),
            ];
            ui_kit::choose(ui, pal, "traces", &mut self.s.traces, &kinds, &hints);
        });
        ui_kit::toggle_row(ui, pal, &mut self.s.sample_dots, tr("Display dots"))
            .on_hover_text(tr("A dot on each sample of a line, when the samples are far enough apart"));
        ui_kit::line(ui, pal, column, tr("Grid"), |ui| grid_slider(ui, &mut self.s.grid));
        // Those of the screen as it is now: dark and light each have a set.
        let dark = self.screen_pal().dark;
        let standard = if dark { Colours::default() } else { Colours::light() };
        let channels = self.st().channels();
        ui_kit::line(ui, pal, column, tr("Colours"), |ui| {
            let colours = if dark { &mut self.s.colours } else { &mut self.s.light_colours };
            ui.spacing_mut().item_spacing.x = 3.0;
            ui.spacing_mut().button_padding.x = 4.0;
            for c in 0..channels {
                ui.color_edit_button_srgb(&mut colours.channels[c]).on_hover_text(format!("CH{}", c + 1));
            }
            ui.color_edit_button_srgb(&mut colours.math).on_hover_text(tr("Math"));
            if ui.small_button(tr("Standard")).clicked() {
                *colours = standard;
            }
        });
    }

    /// The XY view's own traces, grid and colour.
    pub(super) fn xy_look_rows(&mut self, ui: &mut Ui, column: f32) {
        let pal = self.ui_pal();
        let dark = self.screen_pal().dark;
        let look = self.s.xy_look.get_or_insert_default();
        ui_kit::line(ui, pal, column, tr("Traces"), |ui| {
            let kinds = [(false, RichText::new(tr("Linear"))), (true, RichText::new(tr("Dots")))];
            let hints =
                [tr("Straight lines from sample to sample"), tr("Only the samples, with nothing drawn between them")];
            ui_kit::choose(ui, pal, "xy traces", &mut look.samples_only, &kinds, &hints);
        });
        ui_kit::line(ui, pal, column, tr("Grid"), |ui| grid_slider(ui, &mut look.grid));
        ui_kit::line(ui, pal, column, tr("Colours"), |ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            ui.spacing_mut().button_padding.x = 4.0;
            ui.color_edit_button_srgb(look.colour_mut(dark));
            if ui.small_button(tr("Standard")).clicked() {
                *look.colour_mut(dark) = *XyLook::default().colour_mut(dark);
            }
        });
    }
}
