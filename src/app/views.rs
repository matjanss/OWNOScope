//! The extra views: XY plot, zoom window and spectrum.

use std::borrow::Cow;

use super::corner::{self, Corner};
use super::display::draw_dots;
use super::screen::FLAG;
use super::screen::draw_trace;
use super::spectrum_axes::{Axes, DB_DIVS, DB_PER_DIV};
use super::spectrum_cache::Of;
use super::tool_window::contents;
use super::*;
use crate::lang::{fill, tr};

/// Zoom factors on offer; an area dragged on the screen can have any in between.
pub(super) const ZOOMS: [f64; 7] = [2.0, 5.0, 10.0, 20.0, 50.0, 100.0, 200.0];
/// Largest zoom factors in time and in height.
pub(super) const MAX_ZOOM: f64 = 1000.0;
pub(super) const MAX_HEIGHT: f64 = 20.0;
/// Areas that can be gone back through.
const ZOOM_STEPS: usize = 32;
/// A dragged area narrower than this many points is a slip of the hand; one lower
/// than `MIN_AREA_HEIGHT` selects a stretch of time and keeps the whole height.
const MIN_AREA_WIDTH: f32 = 8.0;
const MIN_AREA_HEIGHT: f32 = 25.0;

/// Whether the zoom window is shown, and which part of the screen it shows.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Zoomed {
    pub on: bool,
    pub factor: f64,
    pub centre: f64,
    pub height: f64,
    pub middle: f64,
}

/// A zoom factor as text, with a decimal only where it says something.
pub(super) fn factor_text(f: f64) -> String {
    let text = if f < 100.0 { format!("{f:.1}") } else { format!("{f:.0}") };
    format!("×{}", text.strip_suffix(".0").unwrap_or(&text))
}
/// Parts of the full frequency range the spectrum can show, starting at 0 Hz.
pub(super) const SPANS: [f64; 7] = [1.0, 0.5, 0.2, 0.1, 0.05, 0.02, 0.01];

/// Hertz across a spectrum that reaches `max_hz`: `width` where one was set, else the
/// part of it that `SPANS[index]` says.
pub(super) fn spectrum_width(width: f64, index: usize, max_hz: f64) -> f64 {
    match width > 0.0 {
        true => width.min(max_hz),
        false => max_hz * SPANS[index.min(SPANS.len() - 1)],
    }
}
/// The window of the transform, with the shape number of a Kaiser window.
pub(super) fn window_choice(ui: &mut Ui, id: &str, window: &mut Window) {
    // The list names the kinds: a Kaiser window keeps its β while it stays one.
    let now = Window::ALL.into_iter().find(|w| window.same_kind(*w)).unwrap_or(*window);
    let mut kind = now;
    let hint = tr("Hann for general use, flat top for accurate levels, Kaiser to choose between them");
    let chosen = ui_kit::pick(ui, id, 120.0, &mut kind, &Window::ALL, |w| tr(w.label()).to_string());
    if chosen.on_hover_text(hint).changed() {
        *window = kind;
    }
    if let Window::Kaiser(tenths) = window {
        let mut beta = *tenths as f64 / 10.0;
        let range = *spectrum::KAISER.start() as f64 / 10.0..=*spectrum::KAISER.end() as f64 / 10.0;
        let drag = egui::DragValue::new(&mut beta).speed(0.05).range(range).prefix("β ").fixed_decimals(1);
        if ui_kit::value_box(ui, 60.0, drag).on_hover_text(tr("Higher leaks less and makes the peaks wider")).changed()
        {
            *tenths = (beta * 10.0).round() as u8;
        }
    }
}

/// Longest list of frequencies shown.
const COMPONENTS: usize = 20;

/// The line about the phase under the XY figure, of the part of the capture between
/// two times.
fn xy_phase_text(f: &Frame, (from, to): (f64, f64), pair: Pair) -> Option<String> {
    let [x, y] = pair.indices();
    let (a, b) = (f.ch[x].as_ref()?, f.ch[y].as_ref()?);
    let (x, y) = (x + 1, y + 1);
    let r = f.range(from, to, a.len().min(b.len()));
    let least = pair.indices().map(|c| analysis::min_swing(&f.settings, c));
    Some(match measure::xy_phase(&a[r.clone()], &b[r], f.dt, least) {
        Some(measure::XyPhase::Lag(hz, deg)) => {
            let way = if deg < 0.0 { tr("leads") } else { tr("lags") };
            format!("At {}: CH{y} {way} CH{x} by {:>5.1}°", fmt_steady(hz, "Hz"), deg.abs())
        }
        Some(measure::XyPhase::Frequencies(a, b)) => {
            format!("No phase: CH{x} {}, CH{y} {}", fmt_steady(a, "Hz"), fmt_steady(b, "Hz"))
        }
        None => tr("No phase: needs a signal on both and 3 periods on screen").into(),
    })
}

/// How the levels of the spectrum are written.
#[derive(Clone, Copy)]
struct Levels {
    linear: bool,
    db: spectrum::DbUnit,
    unit: &'static str,
}

impl Levels {
    /// A level of the spectrum as text, in dB or as an RMS value.
    fn text(self, db: f32) -> String {
        if self.linear {
            fmt_steady(spectrum::linear(db as f64), self.unit)
        } else {
            let (offset, name) = self.db.scale(self.unit);
            format!("{:>6.1} {name}", db as f64 + offset)
        }
    }
}

/// The lines about the channel measured: its power, the adjacent ones against it, and
/// the occupied bandwidth of what lies between the edges of the view.
fn channel_text(s: &spectrum::Spectrum, ch: &spectrum::ChannelSetup, view: (f64, f64), levels: Levels) -> String {
    let [below, main, above] = ch.powers(s);
    let db = |power: f64| 10.0 * power.max(1e-18).log10();
    let (from, to) = ch.band(0);
    let power = main.map_or(tr("outside the spectrum").into(), |p| levels.text(db(p) as f32));
    let beside = |p: Option<f64>| match p.zip(main) {
        Some((p, main)) => format!("{:>6.1} dBc", db(p) - db(main)),
        None => "--".into(),
    };
    let occupied = match s.occupied(view.0, view.1, ch.percent / 100.0) {
        Some((a, b)) => format!("{} ({} to {})", fmt_steady(b - a, "Hz"), fmt_steady(a, "Hz"), fmt_steady(b, "Hz")),
        None => "--".into(),
    };
    format!(
        "Channel {} to {}: {power}\nAdjacent: below {}, above {}\n{} % of the power in view: {occupied}",
        fmt_si(from, "Hz"),
        fmt_si(to, "Hz"),
        beside(below),
        beside(above),
        ch.percent,
    )
}

/// The next 1, 2 or 5 times a power of ten at or above `v`.
fn nice_step(v: f64) -> f64 {
    let ten = 10f64.powf(v.log10().floor());
    [1.0, 2.0, 5.0, 10.0].into_iter().map(|m| m * ten).find(|&s| s >= v * 0.999).unwrap_or(ten * 10.0)
}

/// Where on a graph the text beside its icon starts, from the left edge of its block.
const BESIDE_ICON: f32 = FLAG.x + 9.0 + corner::SIZE.x + 6.0;

/// How far down a graph the icon's row starts.
const ICON_TOP: f32 = 12.0;

/// Side of the button that closes a view.
const CLOSE: f32 = 18.0;
/// What the button takes from the right end of the panel's first row.
pub(super) const CLOSE_ROOM: f32 = CLOSE + 12.0;
/// What the close buttons close.
#[cfg(test)]
pub(super) const CLOSABLE: [&str; 5] = ["XY plot", "zoom window", "spectrum", "measurements", "scrollback"];

/// A × in the top right corner of the graph in `rect`, level with its icon; true when
/// clicked.
fn close_button(ui: &Ui, pal: &theme::Palette, rect: Rect, name: &'static str) -> bool {
    let at = Rect::from_min_size(pos2(rect.right() - CLOSE - 9.0, rect.top() + 15.0), vec2(CLOSE, CLOSE));
    // Made after the view, so that it is on top of it.
    let resp = ui.interact(at, ui.scope_id().with(("close", name)), Sense::click());
    let resp = resp.on_hover_text(fill(tr("Close the {}"), &[&tr(name)]));
    let painter = ui.painter();
    painter.rect_filled(at, 3.0, if resp.hovered() { pal.veil(40) } else { pal.backdrop(190) });
    let arm = at.shrink(5.0);
    let stroke = Stroke::new(1.5, if resp.hovered() { pal.text } else { pal.label });
    painter.line_segment([arm.left_top(), arm.right_bottom()], stroke);
    painter.line_segment([arm.left_bottom(), arm.right_top()], stroke);
    resp.clicked()
}

/// The × of a card, its top right corner `at`; true when clicked.
pub(super) fn card_close(ui: &mut Ui, pal: &theme::Palette, at: Pos2, name: &'static str) -> bool {
    let rect = Rect::from_min_size(at - vec2(CLOSE + 2.0, 0.0), vec2(CLOSE + 2.0, CLOSE + 2.0));
    let words = fill(tr("Close the {}"), &[&tr(name)]);
    // Its own place, so that nothing under it moves.
    let mut over = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    ui_kit::square_button(&mut over, pal, icons::CLOSE, &words, false, CLOSE + 2.0, 12.0).clicked()
}

/// A graph that fills what is left: its block, the plot in it and what the pointer
/// does there.
fn plot_area(ui: &mut Ui, pal: &theme::Palette) -> Option<(egui::Painter, Rect, Rect, egui::Response)> {
    let (rect, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
    let painter = ui.painter_at(rect);
    let plot = pal.graph_block(&painter, rect);
    (plot.width() >= 50.0 && plot.height() >= 30.0).then_some((painter, rect, plot, resp))
}

/// A number of an axis, written on the graph itself.
fn axis_label(painter: &egui::Painter, pal: &theme::Palette, at: Pos2, align: Align2, text: String, colour: Color32) {
    let galley = painter.layout_no_wrap(text, FontId::monospace(10.0), colour);
    let place = align.anchor_size(at, galley.size());
    painter.rect_filled(place.expand2(vec2(2.0, 0.0)), 2.0, pal.backdrop(150));
    painter.galley(place.min, galley, colour);
}

/// The lowest a graph can be dragged, as long as the window has room for it.
const LEAST_GRAPH: f32 = 90.0;
/// How far from the border between two graphs the pointer can take hold of it.
const BORDER_REACH: f32 = 4.0;

/// The heights of the graphs shown (screen, zoom window, spectrum) out of `size`, with
/// `gap` between two. Without weights of the user's own the screen gets the larger
/// share.
fn graph_heights(weights: Option<[f32; 3]>, shown: [bool; 3], size: f32, gap: f32) -> [f32; 3] {
    let extra = shown[1] as usize + shown[2] as usize;
    let Some(weights) = weights else {
        let main = (size * [1.0, 0.58, 0.46][extra]).floor();
        let each = ((size - main) / extra.max(1) as f32 - gap).floor().max(40.0);
        return std::array::from_fn(|i| if i == 0 { main } else { each * shown[i] as u8 as f32 });
    };
    let room = size - extra as f32 * gap;
    let least = LEAST_GRAPH.min(room / (extra + 1) as f32);
    // Those that would be too low get the least, the others share what is left.
    let mut low = [false; 3];
    loop {
        let sharing = |i: usize| shown[i] && !low[i];
        let sum: f32 = (0..3).filter(|&i| sharing(i)).map(|i| weights[i]).sum();
        let left = room - least * low.iter().filter(|&&l| l).count() as f32;
        let height = |i: usize| left * weights[i] / sum;
        match (0..3).find(|&i| sharing(i) && height(i) < least - 0.01) {
            Some(i) => low[i] = true,
            None => {
                return std::array::from_fn(|i| match (shown[i], low[i]) {
                    (false, _) => 0.0,
                    (true, true) => least,
                    (true, false) => height(i),
                });
            }
        }
    }
}

/// The weights after the border below graph `above` was dragged, so that it is `height`
/// high: it and graph `below` share what the two had, the others stay.
fn dragged_heights(
    weights: Option<[f32; 3]>,
    heights: [f32; 3],
    (above, below): (usize, usize),
    height: f32,
) -> [f32; 3] {
    // From what is on screen; a hidden graph keeps its usual size against the screen.
    let mut w = weights.unwrap_or_else(|| {
        std::array::from_fn(|i| if heights[i] > 0.0 { heights[i] } else { heights[0] * 0.27 / 0.46 })
    });
    let both = heights[above] + heights[below];
    let height = height.clamp(LEAST_GRAPH.min(both / 2.0), both - LEAST_GRAPH.min(both / 2.0));
    let weight = w[above] + w[below];
    w[above] = weight * height / both;
    w[below] = weight - w[above];
    w
}

/// The least part of the converter's range a signal spans for quality readings.
const SMALLEST_FILL: f64 = 0.03;

/// The record of a source of the spectrum: a channel's samples, or the math trace
/// worked out from them. Where the math trace has no value (a division by nearly
/// zero) its mean stands in, so that the rest can still be transformed.
pub(super) fn source_samples(f: &Frame, source: usize, math: MathOp) -> Option<Cow<'_, [f32]>> {
    if source != MATH_CURSOR {
        return Some(Cow::Borrowed(f.ch.get(source)?.as_deref()?));
    }
    let mut data = analysis::math_trace(math, f)?.data;
    let finite = || data.iter().copied().filter(|v| v.is_finite());
    let count = finite().count();
    if count == 0 {
        return None;
    }
    if count < data.len() {
        let mean = (finite().map(f64::from).sum::<f64>() / count as f64) as f32;
        data.iter_mut().filter(|v| !v.is_finite()).for_each(|v| *v = mean);
    }
    Some(Cow::Owned(data))
}

impl OscApp {
    /// The visible part of the zoom window: (left, right) in seconds.
    pub(super) fn zoom_range(&self) -> (f64, f64) {
        let (tl, t_right) = self.view_times();
        let half = (t_right - tl) / self.s.zoom_factor / 2.0;
        // Not `clamp`: at factor 1 rounding can leave no room between the limits.
        let centre = self.s.zoom_centre.max(tl + half).min(t_right - half);
        (centre - half, centre + half)
    }

    /// Middle of the zoom window in divisions above the centre, kept on the screen.
    pub(super) fn zoom_middle(&self) -> f64 {
        let limit = VDIVS / 2.0 * (1.0 - 1.0 / self.s.zoom_height);
        self.s.zoom_middle.clamp(-limit, limit)
    }

    /// The part of the main screen that the zoom window shows.
    pub(super) fn zoom_rect(&self, plot: Rect, t_to_x: &dyn Fn(f64) -> f32) -> Rect {
        let (a, b) = self.zoom_range();
        let div_h = plot.height() / VDIVS as f32;
        let middle = plot.center().y - self.zoom_middle() as f32 * div_h;
        let half = plot.height() / 2.0 / self.s.zoom_height as f32;
        Rect::from_x_y_ranges(t_to_x(a)..=t_to_x(b), middle - half..=middle + half)
    }

    pub(super) fn zoomed(&self) -> Zoomed {
        let s = &self.s;
        Zoomed {
            on: s.zoom,
            factor: s.zoom_factor,
            centre: s.zoom_centre,
            height: s.zoom_height,
            middle: s.zoom_middle,
        }
    }

    /// Show the area between two corners of the main screen in the zoom window.
    pub(super) fn zoom_to_area(&mut self, plot: Rect, a: Pos2, b: Pos2) {
        let area = Rect::from_two_pos(a, b).intersect(plot);
        if area.width() < MIN_AREA_WIDTH {
            return;
        }
        if !self.s.zoom {
            self.zoom_back.clear();
        }
        self.zoom_back.push(self.zoomed());
        if self.zoom_back.len() > ZOOM_STEPS {
            self.zoom_back.remove(0);
        }
        let part = ((area.center().x - plot.left()) / plot.width()) as f64;
        self.s.zoom = true;
        self.s.zoom_factor = ((plot.width() / area.width()) as f64).min(MAX_ZOOM);
        let (tl, t_right) = self.view_times();
        self.s.zoom_centre = tl + part * (t_right - tl);
        (self.s.zoom_height, self.s.zoom_middle) = if area.height() < MIN_AREA_HEIGHT {
            (1.0, 0.0)
        } else {
            let div_h = plot.height() / VDIVS as f32;
            let height = ((plot.height() / area.height()) as f64).min(MAX_HEIGHT);
            (height, ((plot.center().y - area.center().y) / div_h) as f64)
        };
    }

    /// Back to what was shown before the last area was zoomed into; with none left,
    /// the zoom window closes.
    pub(super) fn zoom_out(&mut self) {
        if !self.s.zoom {
            self.zoom_back.clear();
            return;
        }
        let z = self.zoom_back.pop().unwrap_or(Zoomed { on: false, height: 1.0, middle: 0.0, ..self.zoomed() });
        let s = &mut self.s;
        (s.zoom, s.zoom_factor, s.zoom_centre) = (z.on, z.factor, z.centre);
        (s.zoom_height, s.zoom_middle) = (z.height, z.middle);
    }

    pub(super) fn zoom_view(&mut self, ui: &mut Ui) {
        let pal = self.screen_pal();
        let Some((painter, block, plot, resp)) = plot_area(ui, pal) else { return };
        let st = *self.st();
        let (tl, t_right) = self.zoom_range();
        // Without the outermost lines: the block has its own border.
        pal.grid(&painter.with_clip_rect(plot.shrink(2.0)), plot, HDIVS as usize, VDIVS as usize, self.s.grid);
        let colours = self.screen_colours();
        let clip = ui.painter_at(plot);
        let t_to_x = |t: f64| plot.left() + ((t - tl) / (t_right - tl)) as f32 * plot.width();
        let div_h = plot.height() / VDIVS as f32;
        let (height, middle) = (self.s.zoom_height, self.zoom_middle());
        if let Some(f) = &self.frame {
            for c in 0..crate::settings::MAX_CHANNELS {
                let cs = st.ch[c];
                if let (true, Some(d)) = (cs.on, &f.ch[c]) {
                    let v_to_y =
                        |v: f64| plot.center().y - ((v / cs.vdiv() + cs.offset_div - middle) * height) as f32 * div_h;
                    let stroke = Stroke::new(1.4, colours.ch(c));
                    self.trace(&clip, f, d, (tl, t_right), plot, &t_to_x, v_to_y, stroke);
                }
            }
        }
        // The scope screen's cursors, at the same times and levels.
        let (per_div, offset, unit) = self.cursor_scale(self.cursor_channel());
        let level_y = |v: f64| plot.center().y - ((v / per_div + offset - middle) * height) as f32 * div_h;
        self.zoom_cursors(&clip, plot, (tl, t_right), unit, &level_y);
        let mut label = format!(
            "ZOOM {}   {}/div   centre {}",
            factor_text(self.s.zoom_factor),
            fmt_si((t_right - tl) / HDIVS, "s"),
            fmt_si((tl + t_right) / 2.0, "s")
        );
        if height > 1.0 {
            label.push_str(&format!("\nheight {}", factor_text(height)));
            for (c, cs) in st.ch.iter().enumerate().filter(|(_, cs)| cs.on) {
                let name = self.st().channel_label(c);
                label.push_str(&format!("   {name} {}/div", fmt_si(cs.vdiv() / height, cs.unit())));
            }
        }
        let place = Movable { places: &self.s.text_at, graph: block, name: "zoom/title" };
        let home = (block.min + vec2(BESIDE_ICON, ICON_TOP), Align2::LEFT_TOP);
        pal.movable_box(ui, &ui.painter_at(block), place, home, &label, pal.text);
        self.corner_button(ui, corner::on_graph(block), Corner::Zoom);

        // Drag a cursor, or elsewhere to pan; wheel to change the factor, double click
        // to go back.
        let near = |p: Pos2| match self.s.cursor_mode {
            CursorMode::Time => (0..2).find(|&i| (t_to_x(self.s.cursor_t[i]) - p.x).abs() < 6.0).map(Drag::CursorT),
            CursorMode::Volts => (0..2).find(|&i| (level_y(self.s.cursor_v[i]) - p.y).abs() < 6.0).map(Drag::CursorV),
            CursorMode::Off => None,
        };
        let hovered = resp.hover_pos().and_then(near);
        if resp.drag_started() {
            self.drag = ui.input(|i| i.pointer.press_origin()).and_then(near);
        }
        let held = self.drag.filter(|d| resp.dragged() && matches!(d, Drag::CursorT(_) | Drag::CursorV(_)));
        match held.or(hovered) {
            Some(Drag::CursorT(_)) => ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal),
            Some(Drag::CursorV(_)) => ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical),
            _ => {}
        }
        if let (Some(d), Some(p)) = (held, resp.interact_pointer_pos()) {
            let p = p.clamp(plot.min, plot.max);
            match d {
                Drag::CursorT(i) => {
                    self.s.cursor_t[i] = tl + ((p.x - plot.left()) / plot.width()) as f64 * (t_right - tl);
                }
                Drag::CursorV(i) => {
                    let div = ((plot.center().y - p.y) / div_h) as f64 / height + middle;
                    self.s.cursor_v[i] = (div - offset) * per_div;
                }
                _ => {}
            }
        } else if resp.dragged() {
            let delta = resp.drag_delta();
            self.s.zoom_centre = (tl + t_right) / 2.0 - delta.x as f64 / plot.width() as f64 * (t_right - tl);
            self.s.zoom_middle = middle + (delta.y / div_h) as f64 / height;
        }
        if resp.drag_stopped() {
            self.drag = None;
        }
        if resp.double_clicked() {
            self.zoom_out();
        }
        if resp.contains_pointer() {
            self.scroll_acc += ui.input(|i| i.smooth_scroll_delta().y);
            if self.scroll_acc.abs() > 40.0 {
                let now = self.s.zoom_factor;
                let next = if self.scroll_acc > 0.0 {
                    ZOOMS.into_iter().find(|&z| z > now * 1.001)
                } else {
                    ZOOMS.into_iter().rev().find(|&z| z < now / 1.001)
                };
                self.s.zoom_factor = next.unwrap_or(now);
                self.scroll_acc = 0.0;
            }
        }
    }

    /// The cursor lines in the zoom window. `level_y` places a level of the voltage
    /// cursors.
    fn zoom_cursors(
        &self,
        clip: &egui::Painter,
        plot: Rect,
        (tl, t_right): (f64, f64),
        unit: &str,
        level_y: &dyn Fn(f64) -> f32,
    ) {
        let pal = self.screen_pal();
        let line = Stroke::new(1.2, pal.cursor);
        let font = FontId::monospace(12.0);
        let t_to_x = |t: f64| plot.left() + ((t - tl) / (t_right - tl)) as f32 * plot.width();
        match self.s.cursor_mode {
            CursorMode::Time => {
                if self.s.raster {
                    let faint = Stroke::new(1.0, pal.cursor.gamma_multiply(0.4));
                    for (t, _) in screen::raster_lines(self.s.cursor_t, tl, t_right) {
                        clip.line_segment([pos2(t_to_x(t), plot.top()), pos2(t_to_x(t), plot.bottom())], faint);
                    }
                }
                for (i, &t) in self.s.cursor_t.iter().enumerate() {
                    let x = t_to_x(t);
                    clip.line_segment([pos2(x, plot.top()), pos2(x, plot.bottom())], line);
                    let at = pos2(x + 3.0, plot.bottom() - 4.0);
                    clip.text(at, Align2::LEFT_BOTTOM, format!("T{}", i + 1), font.clone(), pal.cursor);
                }
            }
            CursorMode::Volts => {
                for (i, &v) in self.s.cursor_v.iter().enumerate() {
                    let y = level_y(v);
                    clip.line_segment([pos2(plot.left(), y), pos2(plot.right(), y)], line);
                    let text = format!("V{} {}", i + 1, fmt_unit(v, unit));
                    clip.text(pos2(plot.left() + 4.0, y - 2.0), Align2::LEFT_BOTTOM, text, font.clone(), pal.cursor);
                }
            }
            CursorMode::Off => {}
        }
    }

    /// What the popup of the zoom window holds.
    pub(super) fn zoom_rows(&mut self, ui: &mut Ui) {
        let pal = self.ui_pal();
        let column = ui_kit::column(ui, &[tr("Factor"), tr("Height")]);
        let s = &mut self.s;
        ui_kit::line(ui, pal, column, tr("Factor"), |ui| {
            ui_kit::pick(ui, "zoomf", 80.0, &mut s.zoom_factor, &ZOOMS, |z| factor_text(*z));
        });
        ui_kit::line(ui, pal, column, tr("Height"), |ui| {
            ui.label(factor_text(s.zoom_height));
            if ui.add_enabled(s.zoom_height > 1.0, egui::Button::new(tr("Whole height"))).clicked() {
                (s.zoom_height, s.zoom_middle) = (1.0, 0.0);
            }
        });
        for hint in [
            tr("Move it by dragging the shaded part or the zoom screen; the wheel there changes the factor."),
            tr("Drag over an area of the screen to zoom into it, double click to go back."),
        ] {
            ui.label(RichText::new(hint).weak().small());
        }
        self.text_back_row(ui, "zoom");
    }

    /// What the popup of the XY view holds.
    pub(super) fn xy_rows(&mut self, ui: &mut Ui) {
        let pal = self.ui_pal();
        let words = [tr("Across"), tr("Up"), tr("Traces"), tr("Grid"), tr("Colours")];
        let column = ui_kit::column(ui, &words);
        let (colours, count) = (self.ui_colours(), self.st().channels());
        let labels = [tr("Across"), tr("Up")];
        decoding::pair_lines(ui, pal, colours, (column, count), labels, &mut self.s.xy_pair);
        ui.separator();
        self.xy_look_rows(ui, column);
        ui.separator();
        self.phosphor_rows(ui);
        // The phosphor screen has its own afterglow.
        if !self.s.xy_phosphor {
            ui.separator();
            let look = &mut self.s.xy_look;
            ui_kit::toggle_row(ui, pal, &mut look.trail, tr("Persistence"))
                .on_hover_text(tr("The last 10 captures faintly behind the newest"));
        }
        ui.separator();
        self.text_back_row(ui, "xy");
    }

    /// One channel horizontally against another vertically: CH1 and CH2 unless chosen.
    pub(super) fn xy_view(&mut self, ui: &mut Ui) {
        let (rect, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
        let painter = ui.painter_at(rect);
        let pal = self.screen_pal();
        pal.graph_block(&painter, rect);
        // Square, so that equal steps of the two channels look equal.
        let side = (rect.width().min(rect.height()) - 20.0).max(50.0);
        let plot = Rect::from_center_size(rect.center(), vec2(side, side));
        painter.rect_filled(plot, 2.0, pal.background);
        let look = self.xy_look();
        pal.grid(&painter, plot, VDIVS as usize, VDIVS as usize, look.grid);
        let colour = look.colour(pal.dark);
        let clip = ui.painter_at(plot);
        let st = *self.st();
        let div = side / VDIVS as f32;
        let (tl, t_right) = self.view_times();
        let pair = self.s.xy_pair;
        let [x, y] = pair.indices();
        let trace = |f: &Frame| -> Option<Vec<Pos2>> {
            let (a, b) = (f.ch[x].as_ref()?, f.ch[y].as_ref()?);
            let r = f.range(tl, t_right, a.len().min(b.len()));
            let to_div = |v: f32, c: usize| (v as f64 / st.ch[c].vdiv() + st.ch[c].offset_div) as f32;
            Some(r.map(|i| plot.center() + vec2(to_div(a[i], x) * div, -to_div(b[i], y) * div)).collect())
        };
        if self.s.xy_phosphor {
            self.paint_phosphor(ui, plot);
        } else if look.trail {
            let n = self.past.history.len();
            for (k, old) in self.past.history.iter().take(n.saturating_sub(1)).enumerate() {
                let fade = (k as f32 + 1.0) / n as f32;
                if let Some(pts) = trace(old) {
                    draw_trace(&clip, pts, Stroke::new(1.0, colour.gamma_multiply(0.05 + 0.3 * fade)));
                }
            }
        }
        let label = match self.frame.as_ref().and_then(|f| trace(f)) {
            Some(pts) => {
                if self.s.xy_phosphor {
                    // Painted already.
                } else if look.samples_only {
                    draw_dots(&clip, &pts, colour);
                } else {
                    draw_trace(&clip, pts, Stroke::new(1.2, colour));
                }
                format!(
                    "XY   → CH{} {}/div   ↑ CH{} {}/div",
                    x + 1,
                    fmt_knob(st.ch[x].vdiv(), st.ch[x].unit()),
                    y + 1,
                    fmt_knob(st.ch[y].vdiv(), st.ch[y].unit())
                )
            }
            None => fill(tr("XY needs CH{} and CH{} switched on"), &[&(x + 1), &(y + 1)]),
        };
        // The icon is in the view's corner; where the figure reaches there, its name
        // moves aside.
        let left = (plot.left() + 6.0).max(rect.left() + BESIDE_ICON);
        let place = Movable { places: &self.s.text_at, graph: rect, name: "xy/title" };
        pal.movable_box(ui, &painter, place, (pos2(left, rect.top() + ICON_TOP), Align2::LEFT_TOP), &label, pal.text);
        if let Some(text) = self.frame.as_ref().and_then(|f| xy_phase_text(f, self.span(), pair)) {
            let place = Movable { places: &self.s.text_at, graph: rect, name: "xy/phase" };
            let home = (plot.left_bottom() + vec2(6.0, -6.0), Align2::LEFT_BOTTOM);
            pal.movable_box(ui, &painter, place, home, &text, pal.text);
        }
        self.corner_button(ui, corner::on_graph(rect), Corner::Xy);
    }

    /// What the spectrum is of: a channel (0 or 1), or the math trace (`MATH_CURSOR`).
    pub(super) fn spectrum_source(&self) -> usize {
        self.s.fft_source.min(MATH_CURSOR)
    }

    /// The operation behind the math trace, when the spectrum is of it: another one
    /// makes another spectrum.
    pub(super) fn spectrum_math(&self) -> Option<MathOp> {
        (self.spectrum_source() == MATH_CURSOR).then_some(self.s.math)
    }

    /// The samples of the chosen source that the spectrum is about, and where in the
    /// record the first of them lies.
    pub(super) fn spectrum_samples<'a>(&self, f: &'a Frame) -> Option<(usize, Cow<'a, [f32]>)> {
        let d = source_samples(f, self.spectrum_source(), self.s.math)?;
        // Without a gate the whole record, also the part beside the screen.
        if self.gate().is_none() {
            return Some((0, d));
        }
        let (from, to) = self.span();
        let r = f.range(from, to, d.len());
        let first = r.start;
        Some((
            first,
            match d {
                Cow::Borrowed(d) => Cow::Borrowed(&d[r]),
                Cow::Owned(d) => Cow::Owned(d[r].to_vec()),
            },
        ))
    }

    /// The unit of the spectrum's source in a capture.
    pub(super) fn spectrum_unit(&self, f: &Frame) -> &'static str {
        match self.spectrum_source() {
            MATH_CURSOR => analysis::math_trace(self.s.math, f).map_or("", |m| m.unit),
            c => f.settings.ch[c].unit(),
        }
    }

    /// What the kept results of the capture on screen are worked out from.
    fn spectrum_key(&self) -> Option<Of> {
        Some(Of {
            frame: self.frame.clone()?,
            source: self.spectrum_source(),
            math: self.spectrum_math(),
            window: self.s.fft_window,
            gate: self.gate().map(|_| self.span()),
        })
    }

    /// The phase of a frequency in the capture on screen, against its trigger.
    pub(super) fn phase_of(&self, hz: f64) -> Option<f64> {
        let of = self.spectrum_key()?;
        self.spectrum_state.cache.phase(&of, hz, || {
            let f = &of.frame;
            // The samples may be a stretch out of the record.
            let (first, d) = self.spectrum_samples(f)?;
            spectrum::phase_at(&d, f.t0 + first as f64 * f.dt, f.dt, of.window, hz)
        })
    }

    /// The spectrum of one capture, and the unit of the source.
    pub(super) fn spectrum_of(&self, f: &Frame) -> Option<(spectrum::Spectrum, &'static str)> {
        let s = spectrum::spectrum(&self.spectrum_samples(f)?.1, f.dt, self.s.fft_window)?;
        Some((s, self.spectrum_unit(f)))
    }

    /// The spectrum shown: that of the capture on screen, or the one held over many.
    pub(super) fn spectrum(&self) -> Option<(Arc<spectrum::Spectrum>, &'static str)> {
        let of = self.spectrum_key()?;
        let live = self.spectrum_state.cache.live(&of, || self.spectrum_of(&of.frame).map(|s| s.0))?;
        let key = (self.s.fft_mode, self.spectrum_state.hold.count);
        let held = self.spectrum_state.cache.held(key, || self.spectrum_state.hold.result(self.s.fft_mode));
        let unit = self.spectrum_unit(&of.frame);
        Some((held.filter(|h| h.bin_hz == live.bin_hz).unwrap_or(live), unit))
    }

    /// The span of the spectrum computed in finer steps, when it holds fewer of the
    /// transform's steps than there are places to draw. Spectra held over captures
    /// are not computed again.
    fn zoom_fft(&self, step: f64, from: f64, until: f64, places: usize) -> Option<Arc<spectrum::Zoomed>> {
        let narrow = (until - from) / step < places as f64;
        if !(self.s.fft_zoom && narrow && self.s.fft_mode == spectrum::TraceMode::Live) {
            return None;
        }
        let of = self.spectrum_key()?;
        self.spectrum_state.cache.zoom(&of, (from.to_bits(), until.to_bits(), places), || {
            let f = &of.frame;
            spectrum::zoom(&self.spectrum_samples(f)?.1, f.dt, of.window, from, until, places)
        })
    }

    /// Hertz across the spectrum of `max_hz`: the one set, or the fixed fraction an older
    /// file chose.
    pub(super) fn fft_width(&self, max_hz: f64) -> f64 {
        spectrum_width(self.s.fft_width, self.s.fft_span, max_hz)
    }

    /// The frequencies at the left and right edge of the spectrum.
    pub(super) fn spectrum_edges(&self, max_hz: f64) -> (f64, f64) {
        let width = self.fft_width(max_hz);
        let from = self.s.fft_from.clamp(0.0, (max_hz - width).max(0.0));
        (from, from + width)
    }

    /// Put the marker on the strongest peak (0), or on the next one lower (-1) or
    /// higher (1) in frequency than it is. With no marker yet, all of them go to the
    /// strongest.
    pub(super) fn move_marker(&mut self, to: i32) {
        let Some((spec, _)) = self.spectrum() else { return };
        // All of them, not only as many as the list shows: stepping must not stop
        // while there are peaks further on.
        let found = spec.markable(usize::MAX, self.s.fft_excursion);
        // Not the peak the marker is on.
        let apart = 2.0 * spec.bin_hz;
        let all = found.iter().map(|c| c.hz);
        let next = match self.s.fft_marker {
            Some(here) if to > 0 => all.filter(|&hz| hz > here + apart).min_by(f64::total_cmp),
            Some(here) if to < 0 => all.filter(|&hz| hz < here - apart).max_by(f64::total_cmp),
            _ => found.first().map(|c| c.hz),
        };
        let Some(hz) = next else { return };
        self.s.fft_marker = Some(hz);
        // Brought into view.
        let (from, until) = self.spectrum_edges(spec.max_hz());
        if hz < from || hz > until {
            self.s.fft_from = (hz - (until - from) / 2.0).clamp(0.0, (spec.max_hz() - (until - from)).max(0.0));
        }
    }

    /// Lines of THD, SNR and the like for the capture on screen.
    pub(super) fn quality_text(&self) -> Option<String> {
        let of = self.spectrum_key()?;
        self.spectrum_state.cache.quality(&of, || self.judge_quality(&of.frame))
    }

    fn judge_quality(&self, f: &Frame) -> Option<String> {
        let d = &self.spectrum_samples(f)?.1;
        let (lo, hi) = d.iter().fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
        // The share of the converter's range the signal fills; a computed trace has
        // no converter.
        let (fill, noise) = match self.spectrum_source() {
            MATH_CURSOR => (None, ((hi - lo) as f64) < analysis::math_trace(self.s.math, f)?.min_swing),
            c => {
                let (bottom, top) = f.settings.ch[c].adc_range_at(f.settings.counts_per_div());
                let fill = ((hi - lo) as f64 / (top - bottom)).clamp(1e-3, 1.0);
                (Some(fill), fill < SMALLEST_FILL)
            }
        };
        // A few steps of the converter are noise, whatever tone is strongest in it.
        if noise {
            return Some(match fill {
                Some(_) => tr("Quality: the signal is too small to judge\n(use a lower volts/div)").into(),
                None => tr("Quality: the math trace is too small to judge").into(),
            });
        }
        let Some(q) = spectrum::quality(d, f.dt) else {
            return Some(tr("Quality: no tone with enough periods on screen\n(choose a slower timebase)").into());
        };
        let mut text = format!(
            "Tone {}   THD {:>7.3} % ({:>6.1} dB)   SNR {:>5.1} dB\nSINAD {:>5.1} dB   SFDR {:>5.1} dB",
            fmt_steady(q.fundamental, "Hz"),
            q.thd * 100.0,
            20.0 * q.thd.max(1e-9).log10(),
            q.snr,
            q.sinad,
            q.sfdr,
        );
        if let Some(fill) = fill {
            let bits = f.settings.limits.bits();
            text += &format!(
                "   ENOB {:>4.1} bits\n{:>3.0} % of range: ideal {bits}-bit SNR {:>2.0} dB, THD below {:>5.2} % not measurable",
                spectrum::enob(q.sinad, fill),
                fill * 100.0,
                spectrum::ideal_snr(bits, fill),
                // Where the converter's own distortion lies, some 45 dB down at full swing (8 bits).
                100.0 * 10f64.powf(-(spectrum::reliable_db(bits) as f64) / 20.0) / fill,
            );
        }
        Some(text)
    }

    /// The unit of the spectrum's source in the capture on screen.
    pub(super) fn spectrum_colour(&self, colours: display::Colours) -> Color32 {
        match self.spectrum_source() {
            MATH_CURSOR => colours.math(),
            c => colours.ch(c),
        }
    }

    pub(super) fn spectrum_view(&mut self, ui: &mut Ui) {
        // Zoomed in, a bar under the spectrum shows where in the band the view is.
        let band = self
            .spectrum()
            .map(|(s, _)| (s.max_hz(), s.bin_hz))
            .filter(|&(max, _)| self.fft_width(max) < max * 0.999 && ui.available_height() >= 120.0);
        let Some((max, bin)) = band else {
            if let Some(at) = self.spectrum_plot(ui) {
                self.corner_button(ui, at, Corner::Spectrum);
            }
            return;
        };
        let size = ui.available_size() - vec2(0.0, pan::BAR + ui.spacing().item_spacing.y);
        ui.allocate_ui(size, |ui| {
            if let Some(at) = self.spectrum_plot(ui) {
                self.corner_button(ui, at, Corner::Spectrum);
            }
        });
        self.spectrum_bar(ui, max, bin);
    }

    /// The bar under a zoomed spectrum: the whole band, with the part shown lit. On a
    /// logarithmic axis it is drawn in the logarithm, as the spectrum is.
    fn spectrum_bar(&mut self, ui: &mut Ui, max: f64, bin: f64) {
        let pal = self.screen_pal();
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), pan::BAR), Sense::click_and_drag());
        let (from, until) = self.spectrum_edges(max);
        let log = self.s.fft_log;
        let low = from.max(bin);
        // Where a frequency lies along the bar, 0 to 1.
        let along = |hz: f64| if log { (hz.max(bin) / bin).ln() / (max / bin).ln() } else { hz / max };
        let x = |hz: f64| rect.left() + along(hz) as f32 * rect.width();
        let radius = CornerRadius::same((pan::BAR / 2.0) as u8);
        ui.painter().rect(rect, radius, pal.background, Stroke::new(1.0, pal.line), StrokeKind::Inside);
        let (a, b) = (x(if log { low } else { from }), x(until));
        let width = (b - a).max(16.0);
        let middle = ((a + b) / 2.0).clamp(rect.left() + width / 2.0, rect.right() - width / 2.0);
        let handle = Rect::from_center_size(pos2(middle, rect.center().y), vec2(width, pan::BAR - 2.0));
        let lit = resp.hovered() || resp.dragged();
        ui.painter().rect_filled(handle, radius, pal.veil(if lit { 110 } else { 70 }));
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ScrollBar, true, tr("Part of the band shown")));
        // Moving the handle by `dx` pixels, as the part of the view's own width that
        // the drag on the spectrum counts in (positive moves towards lower frequencies).
        let shown = if log { (until / low).ln() / (max / bin).ln() } else { (until - from) / max };
        let moves = |dx: f32| -(dx / rect.width()) as f64 / shown.max(1e-9);
        let mut by = 0.0;
        if resp.drag_started()
            && let Some(p) = ui.input(|i| i.pointer.press_origin())
            && !handle.x_range().contains(p.x)
        {
            by += moves(p.x - middle);
        }
        if resp.dragged() {
            by += moves(resp.drag_delta().x);
        } else if resp.clicked()
            && let Some(p) = resp.interact_pointer_pos()
        {
            by += moves(p.x - middle);
        }
        if by != 0.0 {
            let (a, b) = if log {
                spectrum_axes::pan_log((low, until), by, bin, max)
            } else {
                spectrum_axes::pan_linear((from, until), by, max)
            };
            (self.s.fft_from, self.s.fft_width) = (a, b - a);
        }
    }

    /// The spectrum itself. Returns the place of its icon.
    fn spectrum_plot(&mut self, ui: &mut Ui) -> Option<Pos2> {
        let linear = self.s.fft_linear;
        // The column of the level axis; linear labels such as "500 mV" need more room.
        let column = if linear { 56.0 } else { 34.0 };
        let pal = self.screen_pal();
        let (painter, block, plot, resp) = plot_area(ui, pal)?;
        let icon = corner::on_graph(block);
        // The phases get the lower part, over the same frequencies.
        let (plot, phases) = if self.s.fft_phase && plot.height() > 120.0 {
            let split = plot.bottom() - (plot.height() * 0.3).floor();
            let lower = Rect::from_min_max(pos2(plot.left(), split + 6.0), plot.max);
            (Rect::from_min_max(plot.min, pos2(plot.right(), split)), Some(lower))
        } else {
            (plot, None)
        };
        let bottom = phases.map_or(plot.bottom(), |p| p.bottom());
        let log = self.s.fft_log;
        // A logarithmic axis draws its own lines, at 1, 2 and 5 of each decade.
        let inside = painter.with_clip_rect(plot.shrink(2.0));
        pal.grid(&inside, plot, if log { 1 } else { HDIVS as usize }, DB_DIVS, self.s.grid);
        let colours = self.screen_colours();
        let colour = self.spectrum_colour(colours);
        let Some((spec, unit)) = self.spectrum() else {
            let place = Movable { places: &self.s.text_at, graph: plot, name: "spectrum/none" };
            let home = (plot.center(), Align2::CENTER_CENTER);
            pal.movable_box(ui, &painter, place, home, tr("No signal for the spectrum"), colour);
            // Another source may have one.
            return Some(icon);
        };
        let (from, until) = self.spectrum_edges(spec.max_hz());
        let span = until - from;
        let zoomed = self.zoom_fft(spec.bin_hz, from, until, (plot.width() as usize).max(2));
        // The level at a frequency, from the finer steps where there are any.
        let level_at = |hz: f64| zoomed.as_ref().and_then(|z| z.level_at(hz)).unwrap_or_else(|| spec.level_at(hz));
        // The strongest, read more finely when the span holds it.
        let peak = spec.peak().map(|(hz, level)| match &zoomed {
            Some(z) if hz >= from && hz <= until => z.peak().unwrap_or((hz, level)),
            _ => (hz, level),
        });
        let strongest = spec.db.iter().copied().fold(f32::MIN, f32::max) as f64;
        let levels = Levels { linear, db: self.s.fft_db_unit, unit };
        let (offset, db_name) = self.s.fft_db_unit.scale(unit);
        // Top of the scale, in the unit shown: the reference level, or the next 10 dB
        // above the strongest bin.
        let follows = (((strongest + offset) / DB_PER_DIV).floor() + 1.0).max(-8.0) * DB_PER_DIV;
        let top = self.s.fft_ref.unwrap_or(follows);
        // Per division on the linear scale, which starts at zero.
        let per_div = nice_step((spectrum::linear(strongest) / DB_DIVS as f64).max(1e-6));
        let axes = Axes::new(plot, (from, until), spec.bin_hz, log, linear, top, offset, per_div);
        let low = axes.low;
        let x_of = |hz: f64| axes.x_of(hz);
        let hz_of = |x: f32| axes.hz_of(x);
        let y_of = |db: f64| axes.y_of(db);
        let clip = ui.painter_at(plot);
        // The channels measured, behind the trace.
        let channel = self.s.fft_channel;
        if channel.on {
            for side in -1..=1 {
                let (a, b) = channel.band(side);
                let area = Rect::from_x_y_ranges(x_of(a)..=x_of(b), plot.y_range());
                let colour = pal.delay.gamma_multiply(if side == 0 { 0.16 } else { 0.07 });
                clip.rect_filled(area, 0.0, colour);
            }
        }

        let pts = trace_points(&axes, &spec, zoomed.as_deref());
        draw_trace(&clip, pts, Stroke::new(1.2, colour));

        // Both axes' numbers are inside the graph. The levels stand at its left edge,
        // beside the icon where they would be under it.
        let under = Rect::from_min_size(icon, corner::SIZE).expand(4.0);
        for i in 0..=DB_DIVS {
            let y = plot.top() + plot.height() * i as f32 / DB_DIVS as f32;
            let text = if linear {
                fmt_knob(per_div * (DB_DIVS - i) as f64, unit)
            } else {
                format!("{:.0}", top - i as f64 * DB_PER_DIV)
            };
            // The first and last stand clear of the rounded corners.
            let left = plot.left() + if i == 0 || i == DB_DIVS { 7.0 } else { 3.0 };
            let x = if y + 6.0 > under.top() && y - 6.0 < under.bottom() { under.right() } else { left };
            let (y, align) = match i {
                0 => (y + 1.0, Align2::LEFT_TOP),
                DB_DIVS => (y - 1.0, Align2::LEFT_BOTTOM),
                _ => (y, Align2::LEFT_CENTER),
            };
            axis_label(&painter, pal, pos2(x, y), align, text, pal.grid_axis);
        }
        // The frequencies stand along the bottom, written once the phases are drawn.
        let mut frequencies: Vec<(f32, Align2, f64)> = Vec::new();
        if log {
            // Lines at 1, 2 and 5 of each decade, the decades named where there is room.
            let stroke = Stroke::new(1.0, pal.grid.gamma_multiply(self.s.grid.min(1.0)));
            let mut named = f32::MIN;
            let mut decade = 10f64.powf(low.log10().floor());
            while decade <= until {
                for (k, step) in [1.0, 2.0, 5.0].into_iter().enumerate() {
                    let hz = decade * step;
                    if hz < low || hz > until {
                        continue;
                    }
                    let x = x_of(hz);
                    clip.line_segment([pos2(x, plot.top()), pos2(x, plot.bottom())], stroke);
                    let clear = x > plot.left() + column + 16.0 && plot.right() - x > 24.0;
                    if k == 0 && x - named > 48.0 && clear {
                        frequencies.push((x, Align2::CENTER_BOTTOM, hz));
                        named = x;
                    }
                }
                decade *= 10.0;
            }
        } else {
            frequencies = vec![
                (plot.left() + column, Align2::LEFT_BOTTOM, from),
                (plot.center().x, Align2::CENTER_BOTTOM, from + span / 2.0),
                (plot.right() - 6.0, Align2::RIGHT_BOTTOM, until),
            ];
        }

        let scale = match (linear, db_name.as_str()) {
            (true, _) => format!("{unit} RMS"),
            (false, "dBm") => tr("dBm into 50 Ω").into(),
            (false, name) => name.into(),
        };
        let name = match self.spectrum_source() {
            MATH_CURSOR => tr("Math").to_string(),
            c => self.st().channel_label(c),
        };
        let mut title = format!("FFT {name} · {} · {scale}", self.s.fft_window.label());
        if zoomed.is_some() {
            title.push_str(" · zoom");
        }
        if self.s.fft_mode != spectrum::TraceMode::Live {
            let count = self.spectrum_state.hold.count;
            title.push_str(&format!(" · {} of {count:>5}", self.s.fft_mode.label().to_lowercase()));
        }
        if let Some((hz, level)) = peak {
            title.push_str(&format!("   peak {} {}", fmt_steady(hz, "Hz"), levels.text(level)));
            if hz >= from && hz <= until {
                clip.circle_stroke(pos2(x_of(hz), y_of(level as f64)), 4.0, Stroke::new(1.2, pal.delay));
            }
        }
        // The title stands top right; the quality box beside it where there is room,
        // otherwise below, and the marker's box below that if the two would meet.
        let quality = self.s.fft_quality.then(|| self.quality_text()).flatten();
        let title_size = pal.overlay_size(&clip, &title);
        let quality_size = quality.as_ref().map_or(egui::Vec2::ZERO, |t| pal.overlay_size(&clip, t));
        // The icon is top left and the × top right: a title that would reach the one
        // goes under them.
        let beside_icon = BESIDE_ICON + column;
        let under_icon = ICON_TOP + corner::SIZE.y + 4.0;
        let title_top =
            if title_size.x + BESIDE_ICON + CLOSE_ROOM + 6.0 <= plot.width() { ICON_TOP } else { under_icon };
        let below_title = (title_top + title_size.y + 3.0).max(under_icon);
        // Beside the title and the icon where there is room.
        let beside_title =
            title_top == ICON_TOP && title_size.x + quality_size.x + beside_icon + CLOSE_ROOM + 12.0 <= plot.width();
        let (quality_left, quality_top) =
            if beside_title { (beside_icon, ICON_TOP) } else { (column + 4.0, below_title) };
        let marked = spec.markable(COMPONENTS, self.s.fft_excursion);
        if self.s.fft_noise_floor
            && let Some(floor) = spec.noise_floor()
        {
            let y = y_of(floor as f64);
            if y > plot.top() && y < plot.bottom() {
                let colour = pal.label.gamma_multiply(0.8);
                let line = [pos2(plot.left(), y), pos2(plot.right(), y)];
                clip.add(egui::Shape::dashed_line(&line, Stroke::new(1.0, colour), 2.0, 4.0));
                let font = FontId::monospace(10.0);
                let text = fill(tr("noise floor {}"), &[&levels.text(floor)]);
                clip.text(pos2(plot.left() + column + 4.0, y - 1.0), Align2::LEFT_BOTTOM, text, font, colour);
            }
        }
        if let Some(strongest) = marked.first() {
            // The converter's limit says nothing about a computed trace.
            if self.s.fft_limit_line && self.spectrum_source() != MATH_CURSOR {
                let y = y_of((strongest.db - spectrum::reliable_db(self.st().limits.bits())) as f64);
                if y < plot.bottom() {
                    let line = [pos2(plot.left(), y), pos2(plot.right(), y)];
                    let stroke = Stroke::new(1.0, pal.overload.gamma_multiply(0.55));
                    clip.add(egui::Shape::dashed_line(&line, stroke, 7.0, 5.0));
                    let font = FontId::monospace(10.0);
                    let at = pos2(plot.right() - 4.0, y + 1.0);
                    clip.text(
                        at,
                        Align2::RIGHT_TOP,
                        fill(tr("{}-bit limit"), &[&self.st().limits.bits().to_string()]),
                        font,
                        pal.overload.gamma_multiply(0.8),
                    );
                }
            }
            // Numbers of the harmonics of the strongest.
            for c in &marked {
                if let Some(n) = spec.harmonic(c.hz, strongest.hz).filter(|&n| n > 1)
                    && c.hz >= from
                    && c.hz <= until
                {
                    let at = pos2(x_of(c.hz), y_of(c.db as f64) - 2.0);
                    clip.text(at, Align2::CENTER_BOTTOM, format!("{n}"), FontId::monospace(10.0), pal.delay);
                }
            }
        }
        if let Some(lower) = phases {
            let in_view: Vec<(f64, f64)> = marked
                .iter()
                .filter(|c| c.hz >= from && c.hz <= until)
                .filter_map(|c| Some((c.hz, self.phase_of(c.hz)?)))
                .collect();
            self.phase_strip(ui, lower, &in_view, &x_of, colour);
        }
        for (x, align, hz) in frequencies {
            axis_label(&painter, pal, pos2(x, bottom - 2.0), align, fmt_si(hz, "Hz"), pal.label);
        }
        // The boxes of text, drawn after the graph's own interaction: they lie on it.
        let mut marker_box = None;
        if let Some(hz) = self.s.fft_marker {
            let level = level_at(hz);
            let mut text = format!("M {}  {}", fmt_steady(hz, "Hz"), levels.text(level));
            // Of noise it would say nothing.
            let strong = marked.first().is_some_and(|c| level > c.db - spectrum::reliable_db(self.st().limits.bits()));
            if let Some(deg) = self.s.fft_phase.then(|| self.phase_of(hz)).flatten().filter(|_| strong) {
                text.push_str(&format!("  {deg:>6.1}°"));
            }
            if let Some(r) = self.s.fft_reference {
                let other = level_at(r);
                let difference = if linear {
                    fmt_steady(spectrum::linear(level as f64) - spectrum::linear(other as f64), unit)
                } else {
                    format!("{:>6.1} dB", level - other)
                };
                text.push_str(&format!("\nfrom R: {}  {difference}", fmt_steady(hz - r, "Hz")));
            }
            // One mark for both while the marker is where it was compared from.
            let reference = self.s.fft_reference;
            let marks = match reference {
                Some(r) if (x_of(r) - x_of(hz)).abs() < 6.0 => [("", None), ("R M", Some(hz))],
                _ => [("R", reference), ("M", Some(hz))],
            };
            for (name, at) in marks {
                if let Some(at) = at.filter(|&at| at >= from && at <= until) {
                    let tip = pos2(x_of(at), y_of(level_at(at) as f64).min(plot.bottom()) - 2.0);
                    let mark = vec![tip, tip + vec2(-5.0, -9.0), tip + vec2(5.0, -9.0)];
                    clip.add(egui::Shape::convex_polygon(mark, pal.delay, Stroke::NONE));
                    let font = FontId::monospace(10.0);
                    clip.text(tip + vec2(7.0, -4.0), Align2::LEFT_BOTTOM, name, font, pal.delay);
                }
            }
            let beside = pal.overlay_size(&clip, &text).x + quality_size.x + 18.0 <= plot.width();
            let top = if beside { below_title } else { below_title.max(quality_top + quality_size.y + 3.0) };
            let at = plot.right_top() + vec2(-6.0, top);
            marker_box = Some((at, text));
        }
        let right = if title_top == ICON_TOP { CLOSE_ROOM } else { 6.0 };
        let title_at = plot.right_top() + vec2(-right, title_top);

        let mut cursor_box = None;
        if self.s.fft_cursors {
            let hz = self.s.fft_cursor;
            for (i, &f) in hz.iter().enumerate().filter(|(_, f)| **f >= from && **f <= until) {
                let x = x_of(f);
                clip.line_segment([pos2(x, plot.top()), pos2(x, plot.bottom())], Stroke::new(1.2, pal.cursor));
                let font = FontId::monospace(11.0);
                clip.text(pos2(x + 3.0, plot.top() + 28.0), Align2::LEFT_TOP, format!("F{}", i + 1), font, pal.cursor);
            }
            let db = hz.map(level_at);
            let difference = if linear {
                fmt_steady(spectrum::linear(db[1] as f64) - spectrum::linear(db[0] as f64), unit)
            } else {
                format!("{:>6.1} dB", db[1] - db[0])
            };
            let text = format!(
                "F1 {}  {}\nF2 {}  {}\nΔF {}  Δ {difference}",
                fmt_steady(hz[0], "Hz"),
                levels.text(db[0]),
                fmt_steady(hz[1], "Hz"),
                levels.text(db[1]),
                fmt_steady(hz[1] - hz[0], "Hz"),
            );
            // Above the frequencies and beside the levels.
            cursor_box = Some((plot.left_bottom() + vec2(column + 4.0, -18.0), text));
        }

        // Grab a cursor where the button went down: the pointer has moved on since.
        if resp.drag_started() {
            let pressed = ui.input(|i| i.pointer.press_origin());
            self.drag = pressed.filter(|_| self.s.fft_cursors).and_then(|p| {
                let distance = |i: usize| (x_of(self.s.fft_cursor[i]) - p.x).abs();
                let i = if distance(0) <= distance(1) { 0 } else { 1 };
                (distance(i) < 8.0).then_some(Drag::CursorF(i))
            });
            // Anywhere else the spectrum itself is moved sideways.
            if self.drag.is_none() {
                self.drag = Some(if log { Drag::SpectrumLog(axes.low, until) } else { Drag::Spectrum(from) });
            }
        }
        if resp.dragged()
            && let (Some(p), Some(origin)) = (resp.interact_pointer_pos(), ui.input(|i| i.pointer.press_origin()))
        {
            let moved = ((p.x - origin.x) / plot.width()) as f64;
            let (bin, max) = (spec.bin_hz, spec.max_hz());
            match self.drag {
                Some(Drag::Spectrum(began)) => {
                    let (a, b) = spectrum_axes::pan_linear((began, began + span), moved, max);
                    (self.s.fft_from, self.s.fft_width) = (a, b - a);
                }
                Some(Drag::SpectrumLog(low, until)) => {
                    let (a, b) = spectrum_axes::pan_log((low, until), moved, bin, max);
                    (self.s.fft_from, self.s.fft_width) = (a, b - a);
                }
                _ => {}
            }
        }
        // The wheel zooms about the pointer, which keeps the frequency under it (turned
        // away from the user: closer, as on the scope screen).
        if resp.hovered()
            && let (Some(p), Some((turn, _))) = (resp.hover_pos().filter(|p| plot.contains(*p)), ui_kit::wheel_turn(ui))
        {
            let part = ((p.x - plot.left()) / plot.width()) as f64;
            let factor = 1.3f64.powf(turn as f64);
            let (bin, max) = (spec.bin_hz, spec.max_hz());
            let (a, b) = match log {
                true => spectrum_axes::zoom_log((axes.low, until), part, factor, bin, max),
                false => spectrum_axes::zoom_linear((from, until), part, factor, bin, max),
            };
            (self.s.fft_from, self.s.fft_width) = (a, b - a);
        }
        // A click puts the marker there, or on a peak close by.
        if resp.clicked()
            && let Some(p) = resp.interact_pointer_pos().filter(|p| plot.contains(*p))
        {
            let all = spec.markable(usize::MAX, self.s.fft_excursion);
            let near = all.iter().find(|c| (x_of(c.hz) - p.x).abs() < 8.0);
            let hz = near.map_or(hz_of(p.x), |c| c.hz);
            self.s.fft_marker = Some(hz);
        }
        if resp.dragged()
            && let (Some(Drag::CursorF(i)), Some(p)) = (self.drag, resp.interact_pointer_pos())
        {
            self.s.fft_cursor[i] = hz_of(p.x.clamp(plot.left(), plot.right()));
        }
        if resp.drag_stopped() {
            self.drag = None;
        }
        let near_cursor = |p: Pos2| {
            self.s.fft_cursors && self.s.fft_cursor.iter().any(|&f| f <= until && (x_of(f) - p.x).abs() < 8.0)
        };
        if matches!(self.drag, Some(Drag::CursorF(_))) || resp.hover_pos().is_some_and(near_cursor) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }

        let places = &self.s.text_at;
        let place = |name| Movable { places, graph: plot, name };
        if let Some((at, text)) = &marker_box {
            pal.movable_box(ui, &clip, place("spectrum/marker"), (*at, Align2::RIGHT_TOP), text, pal.delay);
        }
        if let Some(text) = &quality {
            let home = (plot.left_top() + vec2(quality_left, quality_top), Align2::LEFT_TOP);
            pal.movable_box(ui, &clip, place("spectrum/quality"), home, text, pal.text);
        }
        pal.movable_box(ui, &clip, place("spectrum/title"), (title_at, Align2::RIGHT_TOP), &title, colour);
        if let Some((at, text)) = &cursor_box {
            pal.movable_box(ui, &clip, place("spectrum/cursors"), (*at, Align2::LEFT_BOTTOM), text, pal.cursor);
        }
        let mut taken_below = 0.0;
        if channel.on {
            let text = channel_text(&spec, &channel, (from, until), levels);
            taken_below = pal.overlay_size(&clip, &text).y + 3.0;
            let home = (plot.right_bottom() - vec2(6.0, 18.0), Align2::RIGHT_BOTTOM);
            pal.movable_box(ui, &clip, place("spectrum/channel"), home, &text, pal.text);
        }

        // Reading under the mouse pointer.
        let over = ui.input(|i| i.pointer.hover_pos()).filter(|_| resp.contains_pointer());
        if let Some(p) = over.filter(|p| plot.contains(*p)) {
            let hz = hz_of(p.x);
            let bin = ((hz / spec.bin_hz).round() as usize).min(spec.db.len() - 1);
            let (hz, level) = match &zoomed {
                Some(_) => (hz, level_at(hz)),
                None => (bin as f64 * spec.bin_hz, spec.db[bin]),
            };
            clip.line_segment([pos2(p.x, plot.top()), pos2(p.x, plot.bottom())], Stroke::new(1.0, pal.cursor));
            let text = format!("{}  {}", fmt_steady(hz, "Hz"), levels.text(level));
            let at = plot.right_bottom() - vec2(6.0, 18.0 + taken_below);
            pal.movable_box(ui, &clip, place("spectrum/pointer"), (at, Align2::RIGHT_BOTTOM), &text, pal.cursor);
        }
        Some(icon)
    }

    /// The phase of each frequency found, as a stem from 0°.
    fn phase_strip(&self, ui: &Ui, rect: Rect, found: &[(f64, f64)], x_of: &dyn Fn(f64) -> f32, colour: Color32) {
        let pal = self.screen_pal();
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 2.0, pal.background);
        pal.grid(&painter, rect, HDIVS as usize, 4, self.s.grid);
        let y_of = |deg: f64| rect.center().y - (deg / 360.0) as f32 * rect.height();
        for (deg, align) in [(180.0, Align2::LEFT_TOP), (0.0, Align2::LEFT_CENTER), (-180.0, Align2::LEFT_BOTTOM)] {
            let at = pos2(rect.left() + 3.0, y_of(deg));
            painter.text(at, align, format!("{deg:.0}°"), FontId::monospace(10.0), pal.grid_axis);
        }
        let clip = ui.painter_at(rect);
        // The strongest come first: their numbers are written, as far as they fit.
        let mut written: Vec<f32> = Vec::new();
        for &(hz, deg) in found {
            let (x, y) = (x_of(hz), y_of(deg));
            clip.line_segment([pos2(x, y_of(0.0)), pos2(x, y)], Stroke::new(1.2, colour));
            clip.circle_filled(pos2(x, y), 3.0, colour);
            if written.iter().all(|w| (w - x).abs() > 48.0) {
                written.push(x);
                let (align, dy) = if deg > 0.0 { (Align2::LEFT_TOP, 0.0) } else { (Align2::LEFT_BOTTOM, 0.0) };
                clip.text(pos2(x + 5.0, y + dy), align, format!("{deg:.0}°"), FontId::monospace(10.0), pal.text);
            }
        }
        let text = tr("PHASE at the trigger (cosine)");
        clip.text(rect.right_top() + vec2(-6.0, 3.0), Align2::RIGHT_TOP, text, FontId::monospace(10.0), pal.label);
    }

    pub(super) fn components_window(&mut self, ctx: &egui::Context) {
        if !self.s.fft || self.s.xy {
            return;
        }
        tool_window("Frequency list").default_size([360.0, 320.0]).show(
            self,
            ctx,
            |app| &mut app.open.components,
            Self::components_body,
        );
    }

    fn components_body(&mut self, ui: &mut Ui) {
        contents(ui, |ui| {
            let Some((spec, unit)) = self.spectrum() else {
                ui.label(tr("No signal for the spectrum."));
                return;
            };
            let levels = Levels { linear: self.s.fft_linear, db: self.s.fft_db_unit, unit };
            let pal = self.ui_pal();
            ui.horizontal(|ui| {
                ui_kit::name(ui, pal, tr("A peak must rise"));
                let drag = egui::DragValue::new(&mut self.s.fft_excursion).speed(0.2).range(0.0..=60.0).suffix(" dB");
                ui_kit::value_box(ui, 64.0, drag)
                    .on_hover_text(tr("Above the dips beside it; smaller bumps are not listed or marked"));
            });
            let found = spec.markable(COMPONENTS, self.s.fft_excursion);
            let Some(strongest) = found.first().map(|c| c.db) else {
                ui.label(tr("No frequency stands out of the noise."));
                return;
            };
            // Frequency, level, level against the strongest, harmonic number and phase.
            let empty = String::new;
            let mut rows = vec![[tr("DC").to_string(), levels.text(spec.db[0]), empty(), empty(), empty()]];
            let fundamental = found[0].hz;
            rows.extend(found.iter().map(|c| {
                let harmonic = spec.harmonic(c.hz, fundamental).map_or(String::new(), |n| n.to_string());
                let below = format!("{:>6.1} dB", c.db - strongest);
                let phase = self.phase_of(c.hz).map_or(String::new(), |deg| format!("{deg:>6.1}°"));
                [fmt_steady(c.hz, "Hz"), levels.text(c.db), below, harmonic, phase]
            }));
            let heads = [tr("Frequency"), tr("Level (RMS)"), tr("To strongest"), tr("Harmonic"), tr("Phase")];
            if ui.button(tr("Copy")).on_hover_text(tr("As tab-separated text")).clicked() {
                let lines: Vec<String> =
                    std::iter::once(heads.join("\t")).chain(rows.iter().map(|r| r.join("\t"))).collect();
                ui.ctx().copy_text(lines.join("\n"));
            }
            egui::ScrollArea::vertical().show(ui, |ui| {
                egui::Grid::new("components").num_columns(5).striped(true).spacing([18.0, 3.0]).show(ui, |ui| {
                    for head in heads {
                        ui.label(RichText::new(head).weak());
                    }
                    ui.end_row();
                    for row in &rows {
                        for cell in row {
                            ui.label(RichText::new(cell).monospace());
                        }
                        ui.end_row();
                    }
                });
            });
        });
    }

    /// Waveform (or XY) on top, with the zoom window and spectrum below when chosen.
    pub(super) fn central(&mut self, ui: &mut Ui) {
        let pal = self.screen_pal();
        if self.s.xy {
            let rect = ui.available_rect_before_wrap();
            self.xy_view(ui);
            if close_button(ui, pal, rect, "XY plot") {
                self.s.xy = false;
            }
            return;
        }
        let shown = [true, self.s.zoom, self.s.fft];
        if !(self.s.zoom || self.s.fft) {
            self.scope(ui);
            return;
        }
        let size = ui.available_size();
        let gap = ui.spacing().item_spacing.y;
        let heights = graph_heights(self.s.graph_heights, shown, size.y, gap);
        // Where each graph shown ends and begins, for the borders between them.
        let mut places: Vec<(usize, Rect)> = Vec::new();
        let main = ui.allocate_ui(vec2(size.x, heights[0]), |ui| self.scope(ui));
        places.push((0, main.response.rect));
        if shown[1] {
            let rect = ui.allocate_ui(vec2(size.x, heights[1]), |ui| self.zoom_view(ui)).response.rect;
            places.push((1, rect));
            if close_button(ui, pal, rect, "zoom window") {
                self.s.zoom = false;
                self.zoom_back.clear();
            }
        }
        if shown[2] {
            let rect = ui.allocate_ui(vec2(size.x, heights[2]), |ui| self.spectrum_view(ui)).response.rect;
            places.push((2, rect));
            if close_button(ui, pal, rect, "spectrum") {
                self.s.fft = false;
            }
        }
        // Made after the graphs, so that they are on top of them.
        for pair in places.windows(2) {
            self.graph_border(ui, pair[0], pair[1], heights);
        }
    }

    /// The border between two graphs: drag it to give one more height and the other
    /// less, double click it for the usual heights.
    fn graph_border(&mut self, ui: &Ui, above: (usize, Rect), below: (usize, Rect), heights: [f32; 3]) {
        let (top, bottom) = (above.1.bottom(), below.1.top());
        let middle = (top + bottom) / 2.0;
        let area = Rect::from_x_y_ranges(above.1.x_range(), top - BORDER_REACH / 2.0..=bottom + BORDER_REACH / 2.0);
        let id = ui.scope_id().with(("graph border", above.0, below.0));
        let resp = ui.interact(area, id, Sense::click_and_drag());
        if resp.hovered() || resp.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
            drag_handle(ui.painter(), pos2(area.center().x, middle), false, self.ui_pal().accent);
        }
        if resp.double_clicked() {
            self.s.graph_heights = None;
        } else if resp.dragged()
            && let Some(p) = resp.interact_pointer_pos()
        {
            let height = p.y - (middle - top) - above.1.top();
            self.s.graph_heights = Some(dragged_heights(self.s.graph_heights, heights, (above.0, below.0), height));
        }
    }
}

/// The short line that shows a border can be dragged: lying for a border that moves up
/// and down, standing for one that moves sideways.
pub(super) fn drag_handle(painter: &egui::Painter, centre: Pos2, standing: bool, colour: Color32) {
    let half = if standing { vec2(0.0, 24.0) } else { vec2(24.0, 0.0) };
    painter.line_segment([centre - half, centre + half], Stroke::new(2.0, colour));
}

/// The trace as one point per pixel column, keeping the highest bin so that narrow peaks
/// survive; the finer steps of a zoom are drawn as they are.
fn trace_points(axes: &Axes, spec: &spectrum::Spectrum, zoomed: Option<&spectrum::Zoomed>) -> Vec<Pos2> {
    let Axes { plot, from, until, log, .. } = *axes;
    let (x_of, y_of) = (|hz: f64| axes.x_of(hz), |db: f64| axes.y_of(db).min(plot.bottom()));
    if let Some(z) = zoomed {
        return z.db.iter().enumerate().map(|(i, &v)| pos2(x_of(z.from + i as f64 * z.step), y_of(v as f64))).collect();
    }
    let bins = ((until / spec.bin_hz).ceil() as usize + 1).min(spec.db.len());
    let columns = (plot.width() as usize).max(1);
    let loudest =
        |a: usize, b: usize| (a..b).map(|i| (i, spec.db[i])).max_by(|x, y| x.1.total_cmp(&y.1)).unwrap_or((a, 0.0));
    let mut pts = Vec::new();
    if log {
        // Column by column, each bin at most once, so that the few bins of the lowest
        // decades are not drawn as steps.
        let mut last = usize::MAX;
        for col in 0..columns {
            let x = plot.left() + col as f32;
            let a = ((axes.hz_of(x) / spec.bin_hz).round() as usize).max(1);
            let b = ((axes.hz_of(x + 1.0) / spec.bin_hz).round() as usize).clamp(a + 1, bins.max(a + 1));
            if a >= bins || a == last {
                continue;
            }
            last = a;
            let (i, v) = loudest(a, b.min(bins));
            pts.push(pos2(x_of(i as f64 * spec.bin_hz), y_of(v as f64)));
        }
    } else {
        let per = ((axes.span() / spec.bin_hz) / columns as f64).max(1.0);
        let mut at = (from / spec.bin_hz).floor();
        while (at as usize) < bins {
            let a = at as usize;
            let b = ((at + per) as usize).clamp(a + 1, bins);
            let (i, v) = loudest(a, b);
            pts.push(pos2(x_of(i as f64 * spec.bin_hz), y_of(v as f64)));
            at += per;
        }
    }
    pts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn graph_heights_follow_the_dragged_border() {
        let all = [true; 3];
        // As before until a border is dragged.
        assert_eq!(graph_heights(None, [true, false, true], 600.0, 8.0), [348.0, 0.0, 244.0]);
        let before = graph_heights(None, all, 600.0, 8.0);
        let weights = dragged_heights(None, before, (1, 2), before[1] + 30.0);
        let after = graph_heights(Some(weights), all, 600.0, 8.0);
        let room = 600.0 - 16.0;
        assert!((after.iter().sum::<f32>() - room).abs() < 0.1, "{after:?}");
        // The two at the border trade, in the proportions asked for.
        let scale = room / before.iter().sum::<f32>();
        assert!((after[0] - before[0] * scale).abs() < 0.1, "{after:?}");
        assert!((after[1] - (before[1] + 30.0) * scale).abs() < 0.1, "{after:?}");
        // Dragged too far, a graph keeps its least height.
        let weights = dragged_heights(Some(weights), after, (0, 1), 10_000.0);
        let after = graph_heights(Some(weights), all, 600.0, 8.0);
        assert!((after[1] - LEAST_GRAPH).abs() < 0.1, "{after:?}");
        // Nor does a small window or a closed view make one of them vanish.
        let small = graph_heights(Some([100.0, 1.0, 1.0]), all, 400.0, 8.0);
        assert!(small[1] >= LEAST_GRAPH && small[2] >= LEAST_GRAPH, "{small:?}");
        let two = graph_heights(Some(weights), [true, false, true], 600.0, 8.0);
        assert_eq!(two[1], 0.0);
        assert!((two[0] + two[2] - 592.0).abs() < 0.1, "{two:?}");
    }
}
