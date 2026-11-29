//! The extra views: XY plot, zoom window and spectrum.

use super::screen::{draw_trace, grid, overlay_box, trace_points};
use super::*;

/// Zoom factors on offer.
pub(super) const ZOOMS: [f64; 7] = [2.0, 5.0, 10.0, 20.0, 50.0, 100.0, 200.0];
/// Parts of the full frequency range the spectrum can show, starting at 0 Hz.
pub(super) const SPANS: [f64; 7] = [1.0, 0.5, 0.2, 0.1, 0.05, 0.02, 0.01];
/// Vertical scale of the spectrum.
const DB_PER_DIV: f64 = 10.0;
const DB_DIVS: usize = 8;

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
        let half = (tr - tl) / ZOOMS[self.s.zoom_idx.min(ZOOMS.len() - 1)] / 2.0;
        let centre = self.s.zoom_centre.clamp(tl + half, tr - half);
        (centre - half, centre + half)
    }

    pub(super) fn zoom_view(&mut self, ui: &mut Ui) {
        let Some((painter, plot, resp)) = plot_area(ui, vec2(30.0, 6.0)) else { return };
        let st = *self.st();
        let (tl, tr) = self.zoom_range();
        grid(&painter, plot, HDIVS as usize, VDIVS as usize);
        let clip = ui.painter_at(plot);
        let t_to_x = |t: f64| plot.left() + ((t - tl) / (tr - tl)) as f32 * plot.width();
        let div_h = plot.height() / VDIVS as f32;
        if let Some(f) = &self.frame {
            for c in 0..2 {
                let cs = st.ch[c];
                if let (true, Some(d)) = (cs.on, &f.ch[c]) {
                    let v_to_y = |v: f64| plot.center().y - (v / cs.vdiv() + cs.offset_div) as f32 * div_h;
                    let pts = trace_points(f, d, tl, tr, plot, &t_to_x, v_to_y);
                    draw_trace(&clip, pts, Stroke::new(1.4, CH_COLOR[c]));
                }
            }
        }
        let label = format!(
            "ZOOM ×{}   {}/div   centre {}",
            ZOOMS[self.s.zoom_idx.min(ZOOMS.len() - 1)],
            fmt_si((tr - tl) / HDIVS, "s"),
            fmt_si((tl + tr) / 2.0, "s")
        );
        overlay_box(&clip, plot.left_top() + vec2(6.0, 6.0), Align2::LEFT_TOP, &label, Color32::from_gray(220));

        // Drag to pan, wheel to change the factor.
        if resp.dragged() {
            let dt = resp.drag_delta().x as f64 / plot.width() as f64 * (tr - tl);
            self.s.zoom_centre = (tl + tr) / 2.0 - dt;
        }
        if resp.hovered() {
            self.scroll_acc += ui.input(|i| i.smooth_scroll_delta().y);
            if self.scroll_acc.abs() > 40.0 {
                let i = self.s.zoom_idx;
                self.s.zoom_idx =
                    if self.scroll_acc > 0.0 { (i + 1).min(ZOOMS.len() - 1) } else { i.saturating_sub(1) };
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

    pub(super) fn spectrum_view(&mut self, ui: &mut Ui) {
        let Some((painter, plot, resp)) = plot_area(ui, vec2(42.0, 6.0)) else { return };
        let plot = Rect::from_min_max(plot.min, plot.max - vec2(0.0, 14.0));
        grid(&painter, plot, HDIVS as usize, DB_DIVS);
        let source = self.s.fft_source;
        let colour = CH_COLOR[source.min(1)];
        let spec = self.frame.as_ref().and_then(|f| {
            let d = f.ch[source.min(1)].as_ref()?;
            spectrum::spectrum(d, f.dt, self.s.fft_window)
        });
        let Some(spec) = spec else {
            overlay_box(&painter, plot.center(), Align2::CENTER_CENTER, "No signal for the spectrum", colour);
            return;
        };
        let span = spec.max_hz() * SPANS[self.s.fft_span.min(SPANS.len() - 1)];
        let peak = spec.peak();
        // Top of the scale: the next 10 dB above the strongest bin.
        let strongest = spec.db.iter().copied().fold(f32::MIN, f32::max) as f64;
        let top = ((strongest / DB_PER_DIV).floor() + 1.0).max(-8.0) * DB_PER_DIV;
        let x_of = |hz: f64| plot.left() + (hz / span) as f32 * plot.width();
        let y_of = |db: f64| plot.top() + ((top - db) / (DB_PER_DIV * DB_DIVS as f64)) as f32 * plot.height();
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
            let db = top - i as f64 * DB_PER_DIV;
            let y = y_of(db);
            let align = if i == 0 { Align2::RIGHT_TOP } else { Align2::RIGHT_CENTER };
            painter.text(pos2(plot.left() - 4.0, y), align, format!("{db:.0}"), FontId::monospace(10.0), GRID_AXIS);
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

        let db = match &self.frame {
            Some(f) if f.settings.ch[source.min(1)].current => "dBA",
            _ => "dBV",
        };
        let mut title = format!("FFT CH{} · {} · {db}", source + 1, self.s.fft_window.label());
        if let Some((hz, level)) = peak {
            title.push_str(&format!("   peak {} {level:.1} {db}", fmt_si(hz, "Hz")));
            if hz <= span {
                clip.circle_stroke(pos2(x_of(hz), y_of(level as f64)), 4.0, Stroke::new(1.2, Color32::WHITE));
            }
        }
        overlay_box(&clip, plot.right_top() + vec2(-6.0, 6.0), Align2::RIGHT_TOP, &title, colour);
        // Reading under the mouse pointer.
        if let Some(p) = resp.hover_pos().filter(|p| plot.contains(*p)) {
            let hz = ((p.x - plot.left()) / plot.width()) as f64 * span;
            let bin = ((hz / spec.bin_hz).round() as usize).min(spec.db.len() - 1);
            clip.line_segment([pos2(p.x, plot.top()), pos2(p.x, plot.bottom())], Stroke::new(1.0, CURSOR_COLOR));
            let text = format!("{}  {:.1} {db}", fmt_si(bin as f64 * spec.bin_hz, "Hz"), spec.db[bin]);
            overlay_box(&clip, plot.right_bottom() - vec2(6.0, 6.0), Align2::RIGHT_BOTTOM, &text, CURSOR_COLOR);
        }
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
