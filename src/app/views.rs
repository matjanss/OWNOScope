//! The extra views: XY plot, zoom window and spectrum.

use super::screen::{draw_trace, grid, overlay_box, trace_points};
use super::*;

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
/// Vertical scale of the spectrum.
const DB_PER_DIV: f64 = 10.0;
const DB_DIVS: usize = 8;

/// Longest list of frequencies shown.
const COMPONENTS: usize = 20;

/// A level of the spectrum as text, in dB or as an RMS value in `unit`.
fn level_text(db: f32, linear: bool, unit: &str) -> String {
    if linear { fmt_si(spectrum::linear(db as f64), unit) } else { format!("{db:.1} dB{unit}") }
}

/// The next 1, 2 or 5 times a power of ten at or above `v`.
fn nice_step(v: f64) -> f64 {
    let ten = 10f64.powf(v.log10().floor());
    [1.0, 2.0, 5.0, 10.0].into_iter().map(|m| m * ten).find(|&s| s >= v * 0.999).unwrap_or(ten * 10.0)
}

/// A plot area with a margin for labels.
fn plot_area(ui: &mut Ui, margin: egui::Vec2) -> Option<(egui::Painter, Rect, egui::Response)> {
    let (rect, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, Color32::from_rgb(16, 19, 25));
    let plot = Rect::from_min_max(rect.min + margin, rect.max - vec2(margin.x, 6.0));
    if plot.width() < 50.0 || plot.height() < 30.0 {
        return None;
    }
    painter.rect_filled(plot, 2.0, BG);
    Some((painter, plot, resp))
}

impl OscApp {
    /// The visible part of the zoom window: (left, right) in seconds.
    pub(super) fn zoom_range(&self) -> (f64, f64) {
        let st = self.st();
        let (tl, tr) = (st.t_left(), st.t_right());
        let half = (tr - tl) / self.s.zoom_factor / 2.0;
        // Not `clamp`: at factor 1 rounding can leave no room between the limits.
        let centre = self.s.zoom_centre.max(tl + half).min(tr - half);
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
        let st = *self.st();
        let part = ((area.center().x - plot.left()) / plot.width()) as f64;
        self.s.zoom = true;
        self.s.zoom_factor = ((plot.width() / area.width()) as f64).min(MAX_ZOOM);
        self.s.zoom_centre = st.t_left() + part * (st.t_right() - st.t_left());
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
        let Some((painter, plot, resp)) = plot_area(ui, vec2(30.0, 6.0)) else { return };
        let st = *self.st();
        let (tl, tr) = self.zoom_range();
        grid(&painter, plot, HDIVS as usize, VDIVS as usize);
        let clip = ui.painter_at(plot);
        let t_to_x = |t: f64| plot.left() + ((t - tl) / (tr - tl)) as f32 * plot.width();
        let div_h = plot.height() / VDIVS as f32;
        let (height, middle) = (self.s.zoom_height, self.zoom_middle());
        if let Some(f) = &self.frame {
            for c in 0..2 {
                let cs = st.ch[c];
                if let (true, Some(d)) = (cs.on, &f.ch[c]) {
                    let v_to_y =
                        |v: f64| plot.center().y - ((v / cs.vdiv() + cs.offset_div - middle) * height) as f32 * div_h;
                    let pts = trace_points(f, d, tl, tr, plot, &t_to_x, v_to_y);
                    draw_trace(&clip, pts, Stroke::new(1.4, CH_COLOR[c]));
                }
            }
        }
        let mut label = format!(
            "ZOOM {}   {}/div   centre {}",
            factor_text(self.s.zoom_factor),
            fmt_si((tr - tl) / HDIVS, "s"),
            fmt_si((tl + tr) / 2.0, "s")
        );
        if height > 1.0 {
            label.push_str(&format!("\nheight {}", factor_text(height)));
            for (c, cs) in st.ch.iter().enumerate().filter(|(_, cs)| cs.on) {
                label.push_str(&format!("   CH{} {}/div", c + 1, fmt_si(cs.vdiv() / height, cs.unit())));
            }
        }
        overlay_box(&clip, plot.left_top() + vec2(6.0, 6.0), Align2::LEFT_TOP, &label, Color32::from_gray(220));

        // Drag to pan, wheel to change the factor, double click to go back.
        if resp.dragged() {
            let delta = resp.drag_delta();
            self.s.zoom_centre = (tl + tr) / 2.0 - delta.x as f64 / plot.width() as f64 * (tr - tl);
            self.s.zoom_middle = middle + (delta.y / div_h) as f64 / height;
        }
        if resp.double_clicked() {
            self.zoom_out();
        }
        if resp.hovered() {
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

    /// The visible part of the capture, decoded as serial data.
    pub(super) fn decoded(&self) -> Option<Result<decode::Decoded, &'static str>> {
        let f = self.frame.as_ref()?;
        let c = self.s.uart.channel.min(1);
        let d = f.ch[c].as_ref()?;
        let r = f.range(self.st().t_left(), self.st().t_right(), d.len());
        let t0 = f.t0 + r.start as f64 * f.dt;
        let swing = crate::analysis::min_swing(&f.settings, c);
        Some(decode::decode_uart(&d[r], t0, f.dt, &self.s.uart, swing))
    }

    /// A box for every character along the bottom of the screen.
    pub(super) fn uart_annotations(&self, painter: &egui::Painter, plot: Rect, t_to_x: &dyn Fn(f64) -> f32) {
        let colour = CH_COLOR[self.s.uart.channel.min(1)];
        let bottom = plot.bottom() - 34.0;
        let text = match self.decoded() {
            Some(Ok(d)) => {
                for ch in &d.characters {
                    let r = Rect::from_x_y_ranges(
                        t_to_x(ch.t_start) + 1.0..=t_to_x(ch.t_end) - 1.0,
                        bottom - 30.0..=bottom,
                    );
                    let edge = if ch.error.is_some() { OVERLOAD_COLOR } else { colour };
                    painter.rect_filled(r, 3.0, Color32::from_black_alpha(200));
                    painter.rect_stroke(r, 3.0, Stroke::new(1.0, edge), StrokeKind::Inside);
                    // Only write what fits.
                    if r.width() >= 20.0 {
                        let hex = format!("{:02X}", ch.value);
                        let ascii = decode::as_text(std::slice::from_ref(ch));
                        let font = FontId::monospace(11.0);
                        painter.text(r.center_top() + vec2(0.0, 2.0), Align2::CENTER_TOP, hex, font.clone(), edge);
                        if ascii.len() == 1 {
                            painter.text(r.center_bottom() - vec2(0.0, 2.0), Align2::CENTER_BOTTOM, ascii, font, edge);
                        }
                    }
                }
                let errors = d.characters.iter().filter(|c| c.error.is_some()).count();
                let errors = if errors > 0 { format!(", {errors} with errors") } else { String::new() };
                format!(
                    "UART CH{}  {:.0} baud  {} characters{errors}",
                    self.s.uart.channel + 1,
                    d.baud,
                    d.characters.len()
                )
            }
            Some(Err(why)) => format!("UART CH{}: {why}", self.s.uart.channel + 1),
            None => return,
        };
        overlay_box(painter, pos2(plot.left() + 8.0, plot.bottom() - 8.0), Align2::LEFT_BOTTOM, &text, colour);
    }

    /// CH1 horizontally against CH2 vertically.
    pub(super) fn xy_view(&mut self, ui: &mut Ui) {
        let (rect, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, Color32::from_rgb(16, 19, 25));
        let side = (rect.width().min(rect.height()) - 20.0).max(50.0);
        let plot = Rect::from_center_size(rect.center(), vec2(side, side));
        painter.rect_filled(plot, 2.0, BG);
        grid(&painter, plot, VDIVS as usize, VDIVS as usize);
        let clip = ui.painter_at(plot);
        let st = *self.st();
        let div = side / VDIVS as f32;
        let (tl, tr) = (st.t_left(), st.t_right());
        let trace = |f: &Frame| -> Option<Vec<Pos2>> {
            let (a, b) = (f.ch[0].as_ref()?, f.ch[1].as_ref()?);
            let r = f.range(tl, tr, a.len().min(b.len()));
            let to_div = |v: f32, c: usize| (v as f64 / st.ch[c].vdiv() + st.ch[c].offset_div) as f32;
            Some(r.map(|i| plot.center() + vec2(to_div(a[i], 0) * div, -to_div(b[i], 1) * div)).collect())
        };
        if self.s.persistence {
            let n = self.history.len();
            for (k, old) in self.history.iter().take(n.saturating_sub(1)).enumerate() {
                let fade = (k as f32 + 1.0) / n as f32;
                if let Some(pts) = trace(old) {
                    draw_trace(&clip, pts, Stroke::new(1.0, MATH_COLOR.gamma_multiply(0.05 + 0.3 * fade)));
                }
            }
        }
        let label = match self.frame.as_ref().and_then(|f| trace(f)) {
            Some(pts) => {
                draw_trace(&clip, pts, Stroke::new(1.2, MATH_COLOR));
                format!(
                    "XY   → CH1 {}/div   ↑ CH2 {}/div",
                    fmt_knob(st.ch[0].vdiv(), st.ch[0].unit()),
                    fmt_knob(st.ch[1].vdiv(), st.ch[1].unit())
                )
            }
            None => "XY needs both channels switched on".into(),
        };
        overlay_box(&clip, plot.left_top() + vec2(6.0, 6.0), Align2::LEFT_TOP, &label, Color32::from_gray(220));
    }

    /// The spectrum of the chosen channel, and the unit of that channel.
    pub(super) fn spectrum(&self) -> Option<(spectrum::Spectrum, &'static str)> {
        let f = self.frame.as_ref()?;
        let c = self.s.fft_source.min(1);
        let d = f.ch[c].as_ref()?;
        Some((spectrum::spectrum(d, f.dt, self.s.fft_window)?, f.settings.ch[c].unit()))
    }

    pub(super) fn spectrum_view(&mut self, ui: &mut Ui) {
        let linear = self.s.fft_linear;
        // Linear labels such as "500 mV" need more room.
        let margin = if linear { 54.0 } else { 42.0 };
        let Some((painter, plot, resp)) = plot_area(ui, vec2(margin, 6.0)) else { return };
        let plot = Rect::from_min_max(plot.min, plot.max - vec2(0.0, 14.0));
        grid(&painter, plot, HDIVS as usize, DB_DIVS);
        let source = self.s.fft_source;
        let colour = CH_COLOR[source.min(1)];
        let Some((spec, unit)) = self.spectrum() else {
            overlay_box(&painter, plot.center(), Align2::CENTER_CENTER, "No signal for the spectrum", colour);
            return;
        };
        let span = spec.max_hz() * SPANS[self.s.fft_span.min(SPANS.len() - 1)];
        let peak = spec.peak();
        let strongest = spec.db.iter().copied().fold(f32::MIN, f32::max) as f64;
        // Top of the scale in dB: the next 10 dB above the strongest bin.
        let top = ((strongest / DB_PER_DIV).floor() + 1.0).max(-8.0) * DB_PER_DIV;
        // Per division on the linear scale, which starts at zero.
        let per_div = nice_step((spectrum::linear(strongest) / DB_DIVS as f64).max(1e-6));
        let x_of = |hz: f64| plot.left() + (hz / span) as f32 * plot.width();
        let y_of = |db: f64| {
            let down = if linear {
                1.0 - spectrum::linear(db) / (per_div * DB_DIVS as f64)
            } else {
                (top - db) / (DB_PER_DIV * DB_DIVS as f64)
            };
            plot.top() + down as f32 * plot.height()
        };
        let clip = ui.painter_at(plot);

        // One point per pixel column, keeping the highest bin so narrow peaks survive.
        let bins = ((span / spec.bin_hz).ceil() as usize + 1).min(spec.db.len());
        let columns = (plot.width() as usize).max(1);
        let per = (bins as f64 / columns as f64).max(1.0);
        let mut pts = Vec::new();
        let mut at = 0.0;
        while (at as usize) < bins {
            let a = at as usize;
            let b = ((at + per) as usize).clamp(a + 1, bins);
            let (i, v) = (a..b).map(|i| (i, spec.db[i])).max_by(|x, y| x.1.total_cmp(&y.1)).unwrap_or((a, 0.0));
            pts.push(pos2(x_of(i as f64 * spec.bin_hz), y_of(v as f64).min(plot.bottom())));
            at += per;
        }
        draw_trace(&clip, pts, Stroke::new(1.2, colour));

        for i in 0..=DB_DIVS {
            let y = plot.top() + plot.height() * i as f32 / DB_DIVS as f32;
            let text = if linear {
                fmt_knob(per_div * (DB_DIVS - i) as f64, unit)
            } else {
                format!("{:.0}", top - i as f64 * DB_PER_DIV)
            };
            let align = if i == 0 { Align2::RIGHT_TOP } else { Align2::RIGHT_CENTER };
            painter.text(pos2(plot.left() - 4.0, y), align, text, FontId::monospace(10.0), GRID_AXIS);
        }
        let below = |x: f32, align: Align2, hz: f64| {
            let pos = pos2(x, plot.bottom() + 3.0);
            painter.text(pos, align, fmt_si(hz, "Hz"), FontId::monospace(11.0), Color32::from_gray(160));
        };
        painter.text(
            pos2(plot.left(), plot.bottom() + 3.0),
            Align2::LEFT_TOP,
            "0 Hz",
            FontId::monospace(11.0),
            Color32::from_gray(160),
        );
        below(plot.center().x, Align2::CENTER_TOP, span / 2.0);
        below(plot.right(), Align2::RIGHT_TOP, span);

        let scale = if linear { format!("{unit} RMS") } else { format!("dB{unit}") };
        let mut title = format!("FFT CH{} · {} · {scale}", source + 1, self.s.fft_window.label());
        if let Some((hz, level)) = peak {
            title.push_str(&format!("   peak {} {}", fmt_si(hz, "Hz"), level_text(level, linear, unit)));
            if hz <= span {
                clip.circle_stroke(pos2(x_of(hz), y_of(level as f64)), 4.0, Stroke::new(1.2, Color32::WHITE));
            }
        }
        overlay_box(&clip, plot.right_top() + vec2(-6.0, 6.0), Align2::RIGHT_TOP, &title, colour);

        if self.s.fft_cursors {
            let hz = self.s.fft_cursor;
            for (i, &f) in hz.iter().enumerate().filter(|(_, f)| **f <= span) {
                let x = x_of(f);
                clip.line_segment([pos2(x, plot.top()), pos2(x, plot.bottom())], Stroke::new(1.2, CURSOR_COLOR));
                let font = FontId::monospace(11.0);
                clip.text(
                    pos2(x + 3.0, plot.top() + 28.0),
                    Align2::LEFT_TOP,
                    format!("F{}", i + 1),
                    font,
                    CURSOR_COLOR,
                );
            }
            let db = hz.map(|f| spec.level_at(f));
            let difference = if linear {
                fmt_si(spectrum::linear(db[1] as f64) - spectrum::linear(db[0] as f64), unit)
            } else {
                format!("{:.1} dB", db[1] - db[0])
            };
            let text = format!(
                "F1 {}  {}\nF2 {}  {}\nΔF {}  Δ {difference}",
                fmt_si(hz[0], "Hz"),
                level_text(db[0], linear, unit),
                fmt_si(hz[1], "Hz"),
                level_text(db[1], linear, unit),
                fmt_si(hz[1] - hz[0], "Hz"),
            );
            overlay_box(&clip, plot.left_bottom() + vec2(6.0, -6.0), Align2::LEFT_BOTTOM, &text, CURSOR_COLOR);
        }

        // Grab a cursor where the button went down: the pointer has moved on since.
        if resp.drag_started() {
            let pressed = ui.input(|i| i.pointer.press_origin());
            self.drag = pressed.filter(|_| self.s.fft_cursors).and_then(|p| {
                let distance = |i: usize| (x_of(self.s.fft_cursor[i]) - p.x).abs();
                let i = if distance(0) <= distance(1) { 0 } else { 1 };
                (distance(i) < 8.0).then_some(Drag::CursorF(i))
            });
        }
        if resp.dragged()
            && let (Some(Drag::CursorF(i)), Some(p)) = (self.drag, resp.interact_pointer_pos())
        {
            let part = ((p.x - plot.left()) / plot.width()).clamp(0.0, 1.0);
            self.s.fft_cursor[i] = part as f64 * span;
        }
        if resp.drag_stopped() {
            self.drag = None;
        }
        let near_cursor =
            |p: Pos2| self.s.fft_cursors && self.s.fft_cursor.iter().any(|&f| f <= span && (x_of(f) - p.x).abs() < 8.0);
        if matches!(self.drag, Some(Drag::CursorF(_))) || resp.hover_pos().is_some_and(near_cursor) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }

        // Reading under the mouse pointer.
        if let Some(p) = resp.hover_pos().filter(|p| plot.contains(*p)) {
            let hz = ((p.x - plot.left()) / plot.width()) as f64 * span;
            let bin = ((hz / spec.bin_hz).round() as usize).min(spec.db.len() - 1);
            clip.line_segment([pos2(p.x, plot.top()), pos2(p.x, plot.bottom())], Stroke::new(1.0, CURSOR_COLOR));
            let level = level_text(spec.db[bin], linear, unit);
            let text = format!("{}  {level}", fmt_si(bin as f64 * spec.bin_hz, "Hz"));
            overlay_box(&clip, plot.right_bottom() - vec2(6.0, 6.0), Align2::RIGHT_BOTTOM, &text, CURSOR_COLOR);
        }
    }

    pub(super) fn components_window(&mut self, ctx: &egui::Context) {
        if !self.s.fft || self.s.xy {
            return;
        }
        let mut open = self.show_components;
        egui::Window::new("Frequency list").open(&mut open).default_size([360.0, 320.0]).show(ctx, |ui| {
            let Some((spec, unit)) = self.spectrum() else {
                ui.label("No signal for the spectrum.");
                return;
            };
            let linear = self.s.fft_linear;
            let found = spec.components(COMPONENTS);
            let Some(strongest) = found.first().map(|c| c.db) else {
                ui.label("No frequency stands out of the noise.");
                return;
            };
            // Frequency, level, and level against the strongest.
            let mut rows = vec![["DC".to_string(), level_text(spec.db[0], linear, unit), String::new()]];
            rows.extend(
                found.iter().map(|c| {
                    [fmt_si(c.hz, "Hz"), level_text(c.db, linear, unit), format!("{:.1} dB", c.db - strongest)]
                }),
            );
            let heads = ["Frequency", "Level (RMS)", "To strongest"];
            if ui.button("Copy").on_hover_text("As tab-separated text").clicked() {
                let lines: Vec<String> =
                    std::iter::once(heads.join("\t")).chain(rows.iter().map(|r| r.join("\t"))).collect();
                ui.ctx().copy_text(lines.join("\n"));
            }
            egui::ScrollArea::vertical().show(ui, |ui| {
                egui::Grid::new("components").num_columns(3).striped(true).spacing([18.0, 3.0]).show(ui, |ui| {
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
        self.show_components = open;
    }

    /// Waveform (or XY) on top, with the zoom window and spectrum below when chosen.
    pub(super) fn central(&mut self, ui: &mut Ui) {
        if self.s.xy {
            self.xy_view(ui);
            return;
        }
        let extra = self.s.zoom as usize + self.s.fft as usize;
        if extra == 0 {
            self.scope(ui);
            return;
        }
        let size = ui.available_size();
        let gap = ui.spacing().item_spacing.y;
        let main = (size.y * [1.0, 0.58, 0.46][extra]).floor();
        let each = ((size.y - main) / extra as f32 - gap).floor().max(40.0);
        ui.allocate_ui(vec2(size.x, main), |ui| self.scope(ui));
        if self.s.zoom {
            ui.allocate_ui(vec2(size.x, each), |ui| self.zoom_view(ui));
        }
        if self.s.fft {
            ui.allocate_ui(vec2(size.x, each), |ui| self.spectrum_view(ui));
        }
    }
}
