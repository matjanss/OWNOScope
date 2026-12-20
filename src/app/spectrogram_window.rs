//! The spectrogram window: a waterfall of the spectra of captures as they come, or of
//! the stretches of the capture on screen; flat, or as a surface in three dimensions.

use std::sync::Arc;

use super::controls::{channel_options, spectrum_sources};
use super::corner::{self, Corner};
use super::tool_window::contents;
use super::views::{SPANS, source_samples};
use super::*;
use crate::lang::{fill, tr};
use crate::spectrogram::{self, Axis, Painted, SEGMENTS, Scheme, Waterfall};
use crate::surface::{self, Camera, Grid, Style, View};

/// What the rows were made from: the captures' ranges, the source, the window,
/// whether they are within one capture, its segment and that capture.
type MadeWith = (analysis::Comparable, (usize, Option<MathOp>), Window, bool, usize, u64);

pub(super) struct Spectrogram {
    /// Of the capture on screen instead of over captures.
    pub(super) within: bool,
    segment: usize,
    /// How far down from the strongest the colours reach, in dB.
    range: f64,
    waterfall: Waterfall,
    painted: Painted,
    /// How far the wheel has turned towards another span.
    wheel: f32,
    /// Newest capture taken in, and what the rows were made with.
    seen: u64,
    made_with: Option<MadeWith>,
    /// The picture, and what it was made from.
    texture: Option<(Flat, egui::TextureHandle)>,
    /// The surface, and what it was made from.
    solid: Option<(Solid, Arc<egui::Mesh>, surface::Drawn)>,
    /// A cursor held on the surface: its frequency and how many rows before the newest.
    held: Option<(f64, usize)>,
}

impl Default for Spectrogram {
    fn default() -> Self {
        Spectrogram {
            within: false,
            segment: 512,
            range: 60.0,
            waterfall: Waterfall::default(),
            painted: Painted::default(),
            wheel: 0.0,
            seen: 0,
            made_with: None,
            texture: None,
            solid: None,
            held: None,
        }
    }
}

#[cfg(test)]
impl Spectrogram {
    pub(super) fn rows(&self) -> usize {
        self.waterfall.rows.len()
    }

    pub(super) fn look_within(&mut self) {
        self.within = true;
    }

    pub(super) fn triangles(&self) -> usize {
        self.solid.as_ref().map_or(0, |s| s.1.indices.len() / 3)
    }

    /// Where the surface was drawn, and whether a cursor is held on it.
    pub(super) fn picture_rect(&self) -> Option<Rect> {
        self.solid.as_ref().map(|s| s.0.rect)
    }

    pub(super) fn holds_cursor(&self) -> bool {
        self.held.is_some()
    }
}

/// Pixels across the flat picture.
const WIDTH: usize = 600;
/// Places across the surface.
const COLUMNS: usize = 220;
/// Rows that fill the picture over captures; fewer leave a part of it empty.
const FILLS: usize = 100;
/// Room beside the surface for the colour scale.
const SCALE_WIDTH: f32 = 70.0;

/// What a flat picture was made from: the rows, the axis, the levels and the colours.
type Flat = (u64, Axis, u64, u64, Scheme);

/// What a surface was drawn from.
#[derive(PartialEq)]
struct Solid {
    changes: u64,
    axis: Axis,
    top: u64,
    range: u64,
    pub(super) within: bool,
    colours: Scheme,
    style: Style,
    view: View,
    rect: Rect,
    background: Color32,
}

/// What both pictures are drawn from.
#[derive(Clone, Copy)]
struct Shown<'a> {
    rect: Rect,
    axis: Axis,
    /// The level at the top of the colours, in the spectrum's dB.
    top: f64,
    pal: &'a theme::Palette,
}

/// The rows that choose the frequencies across the picture. `from` is moved back
/// where the span leaves it no room.
fn frequencies(ui: &mut Ui, pal: &theme::Palette, column: f32, span: &mut usize, from: &mut f64, max_hz: f64) {
    let last = SPANS.len() - 1;
    ui_kit::line(ui, pal, column, tr("Span"), |ui| {
        let all: [usize; SPANS.len()] = std::array::from_fn(|i| i);
        let mut chosen = (*span).min(last);
        let name = |i: &usize| fmt_si(max_hz * SPANS[*i], "Hz");
        let picked = ui_kit::pick(ui, "spectrogram span", 90.0, &mut chosen, &all, name);
        if picked.on_hover_text(tr("Or turn the wheel over the picture")).changed() {
            *span = chosen;
        }
    });
    let width = max_hz * SPANS[(*span).min(last)];
    if width < max_hz {
        ui_kit::line(ui, pal, column, tr("Starts at"), |ui| {
            let drag = egui::DragValue::new(from)
                .speed(width / 200.0)
                .range(0.0..=max_hz - width)
                .custom_formatter(|v, _| fmt_si(v, "Hz"));
            ui_kit::value_box(ui, 80.0, drag).on_hover_text(tr("Or drag the picture sideways"));
        });
    }
    *from = from.clamp(0.0, (max_hz - width).max(0.0));
}

impl OscApp {
    /// Take in what is new since the last look.
    fn collect_spectrogram(&mut self) {
        let Some(newest) = self.frame.clone() else { return };
        let c = self.spectrogram_source();
        let math = self.s.math;
        let math_of = (c == MATH_CURSOR).then_some(math);
        let window = self.s.spectrogram_window;
        let (within, segment) = (self.spectrogram.within, self.spectrogram.segment);
        // Within one capture the rows are that capture's; over captures they go on.
        let which = if within { newest.seq } else { 0 };
        let with = (analysis::comparable(&newest), (c, math_of), window, within, segment, which);
        let g = &mut self.spectrogram;
        if g.made_with.as_ref() != Some(&with) {
            g.made_with = Some(with);
            g.seen = 0;
            let changes = g.waterfall.changes + 1;
            g.waterfall = Waterfall { changes, ..Default::default() };
        } else if within {
            return;
        }
        if within {
            if let Some(d) = source_samples(&newest, c, math) {
                let changes = g.waterfall.changes;
                g.waterfall = spectrogram::within(&d, newest.t0, newest.dt, window, segment);
                g.waterfall.changes += changes;
            }
            return;
        }
        let mut frames = self.core.core().recent().read().newer_than(g.seen);
        if g.seen == 0 || !frames.iter().any(|f| f.seq == newest.seq) {
            frames = vec![newest.clone()];
        }
        g.seen = newest.seq;
        for f in frames {
            if analysis::comparable(&f) == analysis::comparable(&newest)
                && let Some(d) = source_samples(&f, c, math)
                && let Some(s) = spectrum::spectrum(&d, f.dt, window)
            {
                self.spectrogram.waterfall.push(f.time, s);
            }
        }
    }

    pub(super) fn spectrogram_window(&mut self, ctx: &egui::Context) {
        if !self.open.spectrogram {
            // Nothing is kept for a closed window.
            self.spectrogram.waterfall.clear();
            self.spectrogram.made_with = None;
            return;
        }
        self.collect_spectrogram();
        tool_window("Spectrogram").lively().default_pos([60.0, 120.0]).default_size([760.0, 600.0]).show(
            self,
            ctx,
            |app| &mut app.open.spectrogram,
            Self::spectrogram_body,
        );
    }

    fn spectrogram_body(&mut self, ui: &mut Ui) {
        let pal = self.screen_pal();
        let ui_pal = self.ui_pal();
        let channels = channel_options(&self.s.settings, self.ui_colours());
        contents(ui, |ui| {
            // What the picture is, of what, and what is changed often: the rest is in its corner.
            ui_kit::group(ui, ui_pal, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui_kit::field(ui, ui_pal, "picture", "", |ui| {
                        let kinds = [(false, RichText::new(tr("Flat"))), (true, RichText::new("3D"))];
                        ui_kit::segmented(ui, ui_pal, &mut self.s.spectrogram_3d, &kinds);
                    });
                    ui_kit::field(ui, ui_pal, "channel", "", |ui| {
                        let colours = self.ui_colours();
                        let mut source = self.spectrogram_source();
                        let (options, hints) = spectrum_sources(channels.clone(), colours, self.s.math, source);
                        if ui_kit::segmented_hints(ui, ui_pal, &mut source, &options, &hints) {
                            self.s.spectrogram_source = source;
                        }
                    });
                    ui_kit::field(ui, ui_pal, "window", tr("Window"), |ui| {
                        super::views::window_choice(ui, "spectrogram window", &mut self.s.spectrogram_window);
                    });
                    ui_kit::field(ui, ui_pal, "range", tr("Colours over"), |ui| {
                        let range = &mut self.spectrogram.range;
                        let drag = egui::DragValue::new(range).speed(0.5).range(20.0..=100.0).suffix(" dB");
                        ui_kit::value_box(ui, 64.0, drag);
                    });
                    if self.s.spectrogram_3d {
                        ui_kit::field(ui, ui_pal, "height", tr("Height"), |ui| {
                            let height = &mut self.s.spectrogram_view.height;
                            let mut percent = *height * 100.0;
                            let [low, high] = surface::HEIGHT.map(|h| h * 100.0);
                            let drag = egui::DragValue::new(&mut percent).speed(0.5).range(low..=high);
                            if ui_kit::value_box(ui, 64.0, drag.suffix(" %").max_decimals(0)).changed() {
                                *height = percent / 100.0;
                            }
                        });
                    }
                });
            });
            let max_hz = self.spectrogram.waterfall.rows.front().map(|r| r.spectrum.max_hz());
            let range = max_hz.map(|max_hz| {
                let width = max_hz * self.span_part();
                let from = &mut self.s.spectrogram_from;
                *from = from.clamp(0.0, (max_hz - width).max(0.0));
                (*from, *from + width)
            });
            let g = &mut self.spectrogram;
            let (Some(max_hz), Some((from, until))) = (max_hz, range) else {
                self.corner_alone(ui);
                ui.label(tr("No signal for the spectrum."));
                return;
            };
            if g.waterfall.rows.is_empty() {
                self.corner_alone(ui);
                return;
            }
            let top = g.waterfall.rows.iter().map(|r| r.peak).fold(f32::MIN, f32::max) as f64;
            // In steps, so that the colours do not flicker from capture to capture.
            let top = (top / 5.0).ceil() * 5.0;
            let bin = g.waterfall.rows[0].spectrum.bin_hz;
            let axis = Axis::new(from, until, self.s.spectrogram_log, bin);
            let room = if self.s.spectrogram_3d { 0.0 } else { 20.0 };
            let size = vec2(ui.available_width().max(100.0), (ui.available_height() - room).max(100.0));
            let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
            let shown = Shown { rect, axis, top, pal };
            if self.s.spectrogram_3d {
                self.solid_picture(ui, &resp, shown);
            } else {
                self.flat_picture(ui, resp, shown, max_hz);
            }
            self.corner_button(ui, rect.left_top() + vec2(6.0, 6.0), Corner::Spectrogram);
        });
    }

    /// Dragged sideways, narrower or wider with the wheel, and read by pointing.
    fn flat_picture(&mut self, ui: &mut Ui, resp: egui::Response, shown: Shown, max_hz: f64) {
        let Shown { rect, axis, top, pal } = shown;
        let (from, until) = (self.s.spectrogram_from, self.s.spectrogram_from + max_hz * self.span_part());
        let colours = self.s.spectrogram_colours;
        let unit = self.spectrogram_unit();
        let g = &mut self.spectrogram;
        let rows = g.waterfall.rows.len();
        let key = (g.waterfall.changes, axis, g.range.to_bits(), top.to_bits(), colours);
        if g.texture.as_ref().is_none_or(|t| t.0 != key) {
            let levels = g.painted.picture(&g.waterfall, axis, WIDTH, top, g.range);
            let table: [[u8; 3]; 256] = std::array::from_fn(|i| colours.colour(i as f32 / 255.0));
            let rgb: Vec<u8> = levels.iter().flat_map(|&v| table[v as usize]).collect();
            let image = egui::ColorImage::from_rgb([WIDTH, rows], &rgb);
            let options = egui::TextureOptions::NEAREST;
            g.texture = Some((key, ui.ctx().load_texture("spectrogram", image, options)));
        }
        if resp.dragged() {
            let moved = (resp.drag_delta().x / rect.width()) as f64 * (until - from);
            self.s.spectrogram_from = (from - moved).clamp(0.0, (max_hz - (until - from)).max(0.0));
        }
        if let Some(p) = ui.input(|i| i.pointer.hover_pos()).filter(|_| resp.contains_pointer()) {
            g.wheel += ui.input(|i| i.smooth_scroll_delta().y);
            if g.wheel.abs() > 40.0 {
                let now = self.s.spectrogram_span;
                let next = if g.wheel > 0.0 { (now + 1).min(SPANS.len() - 1) } else { now.saturating_sub(1) };
                let part = ((p.x - rect.left()) / rect.width()) as f64;
                // The frequency under the pointer stays there.
                let at = axis.at(part);
                self.s.spectrogram_span = next;
                self.s.spectrogram_from = (at - part * max_hz * SPANS[next]).max(0.0);
                g.wheel = 0.0;
            }
        }
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 0.0, pal.background);
        // Over captures the picture fills from the top until there are enough rows.
        let filled = if g.within { 1.0 } else { (rows as f32 / FILLS as f32).min(1.0) };
        let picture = Rect::from_min_size(rect.min, vec2(rect.width(), rect.height() * filled));
        if let Some((_, texture)) = &g.texture {
            let uv = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
            p.image(texture.id(), picture, uv, Color32::WHITE);
        }
        let newest = g.waterfall.rows.back().map_or(0.0, |r| r.time);
        let within = g.within;
        let (first, last) = (g.waterfall.rows[0].time, newest);
        let label = |at: Pos2, align: Align2, text: String| pal.overlay_box(&p, at, align, &text, pal.text);
        // Beside the corner's icon.
        label(rect.left_top() + vec2(36.0, 8.0), Align2::LEFT_TOP, when(within, newest, first));
        label(picture.left_bottom() + vec2(4.0, -4.0), Align2::LEFT_BOTTOM, when(within, newest, last));
        let (under, _) = ui.allocate_exact_size(vec2(rect.width(), 14.0), Sense::hover());
        let colour = ui.visuals().text_color();
        let font = FontId::monospace(11.0);
        for (x, align, part) in [
            (under.left(), Align2::LEFT_TOP, 0.0),
            (under.center().x, Align2::CENTER_TOP, 0.5),
            (under.right(), Align2::RIGHT_TOP, 1.0),
        ] {
            ui.painter().text(pos2(x, under.top()), align, fmt_si(axis.at(part), "Hz"), font.clone(), colour);
        }
        if let Some(at) = resp.hover_pos().filter(|p| picture.contains(*p)) {
            let hz = axis.at(((at.x - rect.left()) / rect.width()) as f64);
            let row = (((at.y - picture.top()) / picture.height()) * rows as f32) as usize;
            if let Some(r) = g.waterfall.rows.get(row.min(rows - 1)) {
                let (offset, name) = self.s.fft_db_unit.scale(unit);
                let level = r.spectrum.level_at(hz) as f64 + offset;
                let time = when(within, newest, r.time);
                resp.on_hover_text_at_pointer(format!("{}  {level:.1} {name}\n{time}", fmt_si(hz, "Hz")));
            }
        }
    }

    /// The part of the whole range of frequencies that the picture spans.
    fn span_part(&self) -> f64 {
        SPANS[self.s.spectrogram_span.min(SPANS.len() - 1)]
    }

    /// Turn, move and zoom the view of the surface as the pointer asks.
    fn move_view(&mut self, ui: &mut Ui, resp: &egui::Response, rect: Rect) {
        let view = &mut self.s.spectrogram_view;
        let moves = ui.input(|i| i.modifiers.shift)
            || resp.dragged_by(egui::PointerButton::Secondary)
            || resp.dragged_by(egui::PointerButton::Middle);
        let by = resp.drag_delta();
        if resp.dragged() && moves {
            view.pan = [view.pan[0] + by.x / rect.width(), view.pan[1] + by.y / rect.height()];
        } else if resp.dragged() {
            view.turn(by.x, by.y);
        }
        if let Some(p) = ui.input(|i| i.pointer.hover_pos()).filter(|_| resp.contains_pointer()) {
            // The wheel and a pinch; the window itself does not scroll then.
            let wheel = ui.input_mut(|i| std::mem::take(&mut i.smooth_scroll_delta.y));
            let factor = (wheel / 300.0).exp() * ui.input(|i| i.zoom_delta());
            let zoom = (view.zoom * factor).clamp(surface::ZOOM[0], surface::ZOOM[1]);
            if zoom != view.zoom {
                // What is under the pointer stays there.
                let k = zoom / view.zoom;
                let from_middle = [(p.x - rect.center().x) / rect.width(), (p.y - rect.center().y) / rect.height()];
                view.pan = std::array::from_fn(|i| from_middle[i] + (view.pan[i] - from_middle[i]) * k);
                view.zoom = zoom;
            }
        }
        if resp.double_clicked() {
            *view = View { height: view.height, ..Default::default() };
            self.spectrogram.held = None;
        }
        view.sanitize();
    }

    fn solid_picture(&mut self, ui: &mut Ui, resp: &egui::Response, shown: Shown) {
        let Shown { rect, axis, top, pal } = shown;
        self.move_view(ui, resp, rect);
        let (view, style, colours) = (self.s.spectrogram_view, self.s.spectrogram_style, self.s.spectrogram_colours);
        let unit = self.spectrogram_unit();
        let (offset, db_name) = self.s.fft_db_unit.scale(unit);
        let space = [rect.left(), rect.top(), (rect.width() - SCALE_WIDTH).max(60.0), rect.height()];
        let camera = Camera::new(view, space);
        let g = &mut self.spectrogram;
        let (range, within, rows) = (g.range, g.within, g.waterfall.rows.len());
        // The newest at the front; over captures the older ones fill in behind it.
        let full = if within { rows } else { rows.max(FILLS) };
        let vs: Vec<f32> = (0..rows).map(|r| 1.0 - (rows - 1 - r) as f32 / (full.max(2) - 1) as f32).collect();
        let key = Solid {
            changes: g.waterfall.changes,
            axis,
            top: top.to_bits(),
            range: range.to_bits(),
            within,
            colours,
            style,
            view,
            rect,
            background: pal.background,
        };
        if g.solid.as_ref().is_none_or(|s| s.0 != key) {
            let levels = g.painted.picture(&g.waterfall, axis, COLUMNS, top, range);
            let grid = Grid { columns: COLUMNS, vs: &vs, levels: &levels };
            let table: [[u8; 3]; 256] = std::array::from_fn(|i| colours.colour(i as f32 / 255.0));
            let colour = |level: f32| table[(level * 255.0).clamp(0.0, 255.0) as usize];
            let background = [pal.background.r(), pal.background.g(), pal.background.b()];
            let drawn = surface::draw(&grid, &camera, style, colour, background);
            let mut mesh = egui::Mesh::default();
            mesh.indices.clone_from(&drawn.mesh.indices);
            mesh.vertices = drawn
                .mesh
                .points
                .iter()
                .zip(&drawn.mesh.colours)
                .map(|(p, c)| egui::epaint::Vertex {
                    pos: pos2(p[0], p[1]),
                    uv: egui::epaint::WHITE_UV,
                    color: Color32::from_rgb(c[0], c[1], c[2]),
                })
                .collect();
            g.solid = Some((key, Arc::new(mesh), drawn));
        }
        let Some((_, mesh, drawn)) = &g.solid else { return };

        let p = ui.painter_at(rect);
        p.rect_filled(rect, 0.0, pal.background);
        let at = |u: f32, v: f32, l: f32| {
            let q = camera.project(u, v, l).0;
            pos2(q[0], q[1])
        };
        let line = Stroke::new(1.0, pal.grid);
        let [eye_u, eye_v] = camera.eye();
        // The edges towards the eye, where the labels go, and those away from it.
        let near = |eye: f32| if eye >= 0.5 { 1.0 } else { 0.0 };
        let (front_u, front_v) = (near(eye_u), near(eye_v));
        let (back_u, back_v) = (1.0 - front_u, 1.0 - front_v);

        // What to mark along each axis: the place and the words.
        let frequencies: Vec<(f32, String)> =
            axis.ticks(6).into_iter().map(|hz| (axis.part(hz) as f32, mark(hz, "Hz"))).collect();
        let bottom = top - range;
        let levels: Vec<(f32, f64)> = surface::ticks(bottom + offset, top + offset, 4)
            .into_iter()
            .map(|db| (((db - offset - bottom) / range) as f32, db))
            .collect();
        let newest = g.waterfall.rows.back().map_or(0.0, |r| r.time);
        let oldest = g.waterfall.rows.front().map_or(0.0, |r| r.time);
        // Where in depth a time lies, between the rows around it.
        let depth = |time: f64| {
            let after = g.waterfall.rows.partition_point(|r| r.time < time).clamp(1, rows.max(2) - 1);
            let (Some(a), Some(b)) = (g.waterfall.rows.get(after - 1), g.waterfall.rows.get(after)) else {
                return vs[0];
            };
            let part = ((time - a.time) / (b.time - a.time).max(1e-12)).clamp(0.0, 1.0) as f32;
            vs[after - 1] + (vs[after] - vs[after - 1]) * part
        };
        let times: Vec<(f32, String)> = if within {
            surface::ticks(oldest, newest, 5).into_iter().map(|t| (depth(t), mark(t, "s"))).collect()
        } else {
            surface::ticks(0.0, newest - oldest, 4)
                .into_iter()
                .map(|age| {
                    let words = if age == 0.0 { "0 s".into() } else { format!("−{}", mark(age, "s")) };
                    (depth(newest - age), words)
                })
                .collect()
        };

        // The floor and the two walls behind.
        for (u, _) in &frequencies {
            p.line_segment([at(*u, 0.0, 0.0), at(*u, 1.0, 0.0)], line);
            p.line_segment([at(*u, back_v, 0.0), at(*u, back_v, 1.0)], line);
        }
        for (v, _) in &times {
            p.line_segment([at(0.0, *v, 0.0), at(1.0, *v, 0.0)], line);
            p.line_segment([at(back_u, *v, 0.0), at(back_u, *v, 1.0)], line);
        }
        for (l, _) in &levels {
            p.line_segment([at(0.0, back_v, *l), at(1.0, back_v, *l)], line);
            p.line_segment([at(back_u, 0.0, *l), at(back_u, 1.0, *l)], line);
        }
        for (a, b) in
            [((0.0, 0.0), (1.0, 0.0)), ((1.0, 0.0), (1.0, 1.0)), ((1.0, 1.0), (0.0, 1.0)), ((0.0, 1.0), (0.0, 0.0))]
        {
            p.line_segment([at(a.0, a.1, 0.0), at(b.0, b.1, 0.0)], Stroke::new(1.0, pal.grid_axis));
        }
        p.add(egui::Shape::Mesh(mesh.clone()));

        // Labels outside the edges, away from the middle of the floor.
        let font = FontId::monospace(11.0);
        let outwards = |from: Pos2, inner: Pos2, words: &str| {
            let away = (from - inner).normalized();
            let align = Align2([
                if away.x > 0.3 {
                    Align::Min
                } else if away.x < -0.3 {
                    Align::Max
                } else {
                    Align::Center
                },
                if away.y > 0.3 {
                    Align::Min
                } else if away.y < -0.3 {
                    Align::Max
                } else {
                    Align::Center
                },
            ]);
            p.text(from + away * 6.0, align, words, font.clone(), pal.label);
        };
        for (u, words) in &frequencies {
            outwards(at(*u, front_v, 0.0), at(*u, back_v, 0.0), words);
        }
        for (v, words) in &times {
            outwards(at(front_u, *v, 0.0), at(back_u, *v, 0.0), words);
        }
        // The level at the upright edge farthest left of the two at the sides.
        let (a, b) = ((back_u, front_v), (front_u, back_v));
        let corner = if at(a.0, a.1, 0.0).x < at(b.0, b.1, 0.0).x { a } else { b };
        for (l, db) in levels.iter().filter(|l| l.0 > 0.01) {
            let place = at(corner.0, corner.1, *l);
            p.text(place - vec2(6.0, 0.0), Align2::RIGHT_CENTER, format!("{db:.0}"), font.clone(), pal.label);
        }

        // The colours and their levels.
        let bar = Rect::from_min_max(
            pos2(rect.right() - 52.0, rect.top() + 30.0),
            pos2(rect.right() - 40.0, rect.bottom() - 14.0),
        );
        if bar.height() > 40.0 {
            const STEPS: usize = 64;
            for i in 0..STEPS {
                let c = colours.colour((i as f32 + 0.5) / STEPS as f32);
                let y = |i: usize| bar.bottom() - bar.height() * i as f32 / STEPS as f32;
                let step = Rect::from_min_max(pos2(bar.left(), y(i + 1)), pos2(bar.right(), y(i)));
                p.rect_filled(step, 0.0, Color32::from_rgb(c[0], c[1], c[2]));
            }
            for (l, db) in &levels {
                let y = bar.bottom() - bar.height() * l;
                p.line_segment([pos2(bar.right(), y), pos2(bar.right() + 3.0, y)], Stroke::new(1.0, pal.label));
                let place = pos2(bar.right() + 5.0, y);
                p.text(place, Align2::LEFT_CENTER, format!("{db:.0}"), font.clone(), pal.label);
            }
            p.text(pos2(rect.right() - 6.0, rect.top() + 8.0), Align2::RIGHT_TOP, &db_name, font.clone(), pal.label);
        }

        // The cursor: held, or under the pointer; lines along both axes through it.
        let pointed = ui
            .input(|i| i.pointer.hover_pos())
            .filter(|_| resp.contains_pointer())
            .filter(|_| !resp.dragged())
            .and_then(|q| drawn.pick([q.x, q.y], 14.0));
        let column_of = |hz: f64| ((axis.part(hz) * COLUMNS as f64).floor().max(0.0) as usize).min(COLUMNS - 1);
        let hz_of = |column: usize| axis.at((column as f64 + 0.5) / COLUMNS as f64);
        if resp.clicked() && !resp.double_clicked() {
            g.held = match g.held {
                Some(_) => None,
                None => pointed.map(|(c, r)| (hz_of(c), rows - 1 - r)),
            };
        }
        let cursor = g.held.map(|(hz, back)| (column_of(hz), (rows - 1).saturating_sub(back))).or(pointed);
        if let Some((column, row)) = cursor
            && let Some(r) = g.waterfall.rows.get(row)
        {
            let place = |c: usize, r: usize| {
                let q = drawn.place(c, r);
                pos2(q[0], q[1])
            };
            let ink = Stroke::new(1.2, pal.cursor);
            p.line((0..COLUMNS).map(|c| place(c, row)).collect::<Vec<_>>(), ink);
            p.line((0..rows).map(|r| place(column, r)).collect::<Vec<_>>(), ink);
            p.circle_filled(place(column, row), 3.5, pal.cursor);
            let hz = g.held.map_or(hz_of(column), |h| h.0);
            let level = r.spectrum.level_at(hz) as f64 + offset;
            let text = format!("{}  {level:.1} {db_name}  {}", fmt_si(hz, "Hz"), when(within, newest, r.time));
            let place = Movable { places: &self.s.text_at, graph: rect, name: "spectrogram/cursor" };
            pal.movable_box(ui, &p, place, (rect.left_top() + vec2(36.0, 8.0), Align2::LEFT_TOP), &text, pal.text);
        }
    }

    /// What the spectrogram is of: its own choice, apart from the spectrum's.
    pub(super) fn spectrogram_source(&self) -> usize {
        self.s.spectrogram_source.min(MATH_CURSOR)
    }

    /// The unit of what the spectrogram is of.
    fn spectrogram_unit(&self) -> &'static str {
        let source = self.spectrogram_source();
        self.frame.as_ref().map_or("", |f| match source {
            MATH_CURSOR => analysis::math_trace(self.s.math, f).map_or("", |m| m.unit),
            c => f.settings.ch[c].unit(),
        })
    }

    /// The popup's icon where there is no picture to put it on.
    fn corner_alone(&mut self, ui: &mut Ui) {
        let (rect, _) = ui.allocate_exact_size(corner::SIZE, Sense::hover());
        self.corner_button(ui, rect.min, Corner::Spectrogram);
    }

    /// Which captures, which part of them and which frequencies make the picture.
    fn waterfall_data_rows(&mut self, ui: &mut Ui, column: f32) {
        let pal = self.ui_pal();
        ui_kit::line(ui, pal, column, tr("Rows"), |ui| {
            let kinds = [(false, RichText::new(tr("Over captures"))), (true, RichText::new(tr("Within the capture")))];
            let hints = [
                tr("A row for each capture, the newest at the bottom"),
                tr("Rows for stretches of the capture on screen, from its start to its end"),
            ];
            ui_kit::choose(ui, pal, "waterfall rows", &mut self.spectrogram.within, &kinds, &hints);
        });
        if self.spectrogram.within {
            ui_kit::line(ui, pal, column, tr("Segment"), |ui| {
                let name = |n: &usize| format!("{n} samples");
                ui_kit::pick(ui, "segment", 110.0, &mut self.spectrogram.segment, &SEGMENTS, name)
                    .on_hover_text(tr("Longer stretches: finer frequencies, coarser times"));
            });
        }
        if let Some(max_hz) = self.spectrogram.waterfall.rows.front().map(|r| r.spectrum.max_hz()) {
            let (span, from) = (&mut self.s.spectrogram_span, &mut self.s.spectrogram_from);
            frequencies(ui, pal, column, span, from, max_hz);
        }
        ui.horizontal(|ui| {
            if !self.spectrogram.within && ui.button(tr("Clear")).clicked() {
                self.spectrogram.waterfall.clear();
            }
            if ui.button(tr("Save values…")).clicked() {
                self.save_text(spectrogram::to_csv(&self.spectrogram.waterfall), "spectrogram.csv");
            }
        });
    }

    /// What the popup of the spectrogram holds.
    pub(super) fn spectrogram_rows(&mut self, ui: &mut Ui) {
        let pal = self.ui_pal();
        let solid = self.s.spectrogram_3d;
        let words =
            [tr("Rows"), tr("Segment"), tr("Span"), tr("Starts at"), tr("Colours"), tr("Frequencies"), tr("Draw as")];
        let column = ui_kit::column(ui, &words);
        self.waterfall_data_rows(ui, column);
        ui.separator();
        let s = &mut self.s;
        ui_kit::line(ui, pal, column, tr("Colours"), |ui| {
            let name = |c: &Scheme| tr(c.label()).to_string();
            ui_kit::pick(ui, "waterfall colours", 130.0, &mut s.spectrogram_colours, &Scheme::ALL, name);
        });
        ui_kit::line(ui, pal, column, tr("Frequencies"), |ui| {
            let kinds = [(false, RichText::new(tr("Linear"))), (true, RichText::new(tr("Logarithmic")))];
            ui_kit::choose(ui, pal, "waterfall axis", &mut s.spectrogram_log, &kinds, &["", ""]);
        });
        self.text_back_row(ui, "spectrogram");
        let s = &mut self.s;
        if !solid {
            return;
        }
        ui.separator();
        ui_kit::line(ui, pal, column, tr("Draw as"), |ui| {
            let kinds = [
                (Style::Surface, RichText::new(tr("Surface"))),
                (Style::Mesh, RichText::new(tr("Mesh"))),
                (Style::Lines, RichText::new(tr("Lines"))),
            ];
            ui_kit::choose(ui, pal, "waterfall style", &mut s.spectrogram_style, &kinds, &["", "", ""]);
        });
        if ui.button(tr("Reset view")).clicked() {
            s.spectrogram_view = View::default();
        }
        let hint = tr(
            "Drag to turn, Shift-drag or right-drag to move, wheel to zoom, double click to reset. Click to hold the cursor.",
        );
        ui.label(RichText::new(hint).weak().small());
    }
}

/// A round value beside an axis, without the zeros that `fmt_si` pads it with.
fn mark(value: f64, unit: &str) -> String {
    if value.abs() < 1e-12 {
        return format!("0 {unit}");
    }
    let long = fmt_si(value, unit);
    match long.split_once(' ') {
        Some((number, rest)) if number.contains('.') => {
            format!("{} {rest}", number.trim_end_matches('0').trim_end_matches('.'))
        }
        _ => long,
    }
}

/// The time of a row as words.
fn when(within: bool, newest: f64, time: f64) -> String {
    match within {
        true => fmt_si(time, "s"),
        false => fill(tr("{} s before the newest"), &[&format!("{:.1}", newest - time)]),
    }
}

#[cfg(test)]
mod tests {
    use super::mark;

    #[test]
    fn axis_marks_are_short() {
        assert_eq!(mark(0.0, "Hz"), "0 Hz");
        assert_eq!(mark(5000.0, "Hz"), "5 kHz");
        assert_eq!(mark(1.5, "s"), "1.5 s");
        assert_eq!(mark(100.0, "Hz"), "100 Hz");
    }
}
