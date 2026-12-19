//! The scope screen: grid, traces, markers and mouse handling.

use super::corner::{self, Corner};
use super::display::TraceStyle;
use super::panes::{self, Pane};
use super::*;
use crate::lang::{fill, tr};
use crate::settings::MAX_CHANNELS;

impl OscApp {
    /// The panes the screen is shared out into.
    pub(super) fn panes(&self, plot: Rect) -> Vec<Pane> {
        let on: [bool; MAX_CHANNELS] = std::array::from_fn(|c| self.st().ch[c].on);
        let math = self.s.math != MathOp::Off;
        panes::layout(plot, self.s.split, self.s.math_pane, on, math)
    }

    pub(super) fn scope(&mut self, ui: &mut Ui) {
        let bar = self.pan_bar_height(ui);
        let size = ui.available_size() - vec2(0.0, bar);
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
        if bar > 0.0 {
            self.pan_bar(ui);
        }
        let painter = ui.painter_at(rect);
        let pal = self.screen_pal();
        // The grid fills the block; the markers lie on it, inside its edges.
        let plot = pal.graph_block(&painter, rect);
        if plot.width() < 50.0 || plot.height() < 50.0 {
            return;
        }
        let st = *self.st();
        let panes = self.panes(plot);

        for k in 0..panes.len() {
            self.draw_pane(ui, &painter, &panes, k);
        }
        if self.s.decode_on {
            self.decode_annotations(ui, &ui.painter_at(plot), &panes);
        }
        for k in 0..panes.len() {
            self.draw_marks(ui, &painter, plot, &panes, k);
        }

        let clip = ui.painter_at(plot);
        let corner = corner::on_graph(rect);
        let beside = corner + vec2(corner::SIZE.x + 4.0, 0.0);
        self.corner_button(ui, corner, Corner::Screen);
        self.corner_button(ui, beside, Corner::References);
        let step = vec2(corner::SIZE.x + 4.0, 0.0);
        self.corner_button(ui, beside + step, Corner::Math);
        self.corner_button(ui, beside + step * 2.0, Corner::Decode);
        self.screen_chips(&clip, plot, &panes, step.x * 3.0 + corner::SIZE.x + 6.0);

        // Places on the screen, within one pane.
        let (tl, t_right) = self.view_times();
        let t_to_x = |pane: &Pane, t: f64| time_to_x(pane.plot, (tl, t_right), t);
        let x_to_t = |pane: &Pane, x: f32| tl + ((x - pane.plot.left()) / pane.plot.width()) as f64 * (t_right - tl);
        let v_to_y = |pane: &Pane, c: usize, v: f64| volts_to_y(pane, &st.ch[c], v);
        let y_to_v = |pane: &Pane, c: usize, y: f32| {
            let cs = &st.ch[c];
            (((pane.plot.center().y - y) / pane.div_h()) as f64 - cs.offset_div) * cs.vdiv()
        };
        // Voltage cursors measure against a channel or the math trace.
        let cursor_ch = self.cursor_channel();
        let (cursor_per_div, cursor_offset, _) = self.cursor_scale(cursor_ch);
        let cursor_pane = cursor_pane(&panes, cursor_ch);
        let cursor_to_y = |v: f64| {
            let pane = &panes[cursor_pane];
            pane.plot.center().y - ((v / cursor_per_div + cursor_offset) as f32) * pane.div_h()
        };
        let pick = |app: &Self, k: usize, p: Pos2| {
            let pane = &panes[k];
            let cursors = (k == cursor_pane).then_some(&cursor_to_y as &dyn Fn(f64) -> f32);
            app.pick_drag(p, pane, &|t| t_to_x(pane, t), &|c, v| v_to_y(pane, c, v), cursors)
        };

        let moving = matches!(self.drag, Some(Drag::Zoom(_) | Drag::Area(_)));
        // Not in a saved picture of the window, wherever the pointer happens to rest.
        let pointed = resp.hover_pos().filter(|p| !moving && plot.contains(*p));
        if let Some(p) = pointed.filter(|_| self.screenshot.is_none() && self.s.parts.pointer) {
            let pane = &panes[panes::at(&panes, p)];
            let t = x_to_t(pane, p.x);
            // How far down from the centre, in divisions.
            let div = ((pane.plot.center().y - p.y) / pane.div_h()) as f64;
            pointer_readout(&clip, pal, (plot, pane.plot), p, &self.pointer_lines(t, div, pane));
        }

        // ---- Interaction
        let ptr = resp.interact_pointer_pos().or(resp.hover_pos());
        // Take hold of what was under the pointer when the button went down: it has
        // moved on since.
        if resp.drag_started()
            && let Some(p) = ui.input(|i| i.pointer.press_origin()).or(ptr)
        {
            let k = panes::at(&panes, p);
            self.drag_pane = k;
            if resp.drag_started_by(egui::PointerButton::Secondary) {
                self.drag = Some(Drag::Pan);
                self.end_push();
            } else {
                self.drag = pick(self, k, p);
            }
            // Drawing a zone goes before everything else on the plot.
            if (self.drawing_zone || self.soft.drawing_zone)
                && panes[k].plot.contains(p)
                && self.drag != Some(Drag::Pan)
            {
                let c = if self.soft.drawing_zone { self.s.soft.channel } else { self.s.mask.channel };
                // On a split screen only where its channel is.
                self.drag = (panes.len() == 1 || panes[k].ch[c]).then_some(Drag::Zone(p));
            }
        }
        if self.drag == Some(Drag::Pan) && resp.dragged() {
            // The signal follows the pointer.
            let each_point = (t_right - tl) / panes[self.drag_pane.min(panes.len() - 1)].plot.width() as f64;
            self.move_by(-resp.drag_delta().x as f64 * each_point);
        }
        // The pane the drag began in.
        let held = &panes[self.drag_pane.min(panes.len() - 1)];
        if resp.dragged()
            && let (Some(d), Some(p)) = (self.drag, ptr)
        {
            // A level belongs to its channel's pane, and reaches a division beyond
            // the pane's top and bottom.
            // Markers move in steps of a tenth of a division.
            let tenth = |div: f64| (div * 10.0).round() / 10.0;
            let level = |c: usize| {
                let pane = &panes[panes::of_channel(&panes, c)];
                let y = p.y.clamp(pane.plot.top() - pane.div_h(), pane.plot.bottom() + pane.div_h());
                let per_div = st.ch[c].vdiv();
                tenth(y_to_v(pane, c, y) / per_div) * per_div
            };
            let ts = st.trigger.source.index();
            let cy = held.plot.center().y;
            // How far the view is moved, in parts of the screen's width.
            let moved = self.panned() / (t_right - tl);
            let st = &mut self.s.settings;
            match d {
                Drag::Offset(c) => {
                    let pane = &panes[panes::of_channel(&panes, c)];
                    let reach = st.limits.position(st.ch[c].volts_per_div);
                    st.ch[c].offset_div =
                        tenth(((pane.plot.center().y - p.y) / pane.div_h()) as f64).clamp(-reach, reach);
                }
                Drag::TrigLevel => st.trigger.level = level(ts),
                Drag::TrigLevel2 => st.trigger.level2 = level(ts),
                Drag::TrigSecond => st.trigger.second.level = level(st.alternate_source()),
                Drag::TrigPos => {
                    // A hundredth of the width is a tenth of a division.
                    let at = ((p.x - held.plot.left()) / held.plot.width()) as f64 + moved;
                    st.hpos = ((at * 100.0).round() / 100.0).clamp(0.0, 1.0);
                }
                Drag::Zoom(from_middle) => {
                    let middle = p - from_middle;
                    self.s.zoom_centre = x_to_t(held, middle.x.clamp(held.plot.left(), held.plot.right()));
                    self.s.zoom_middle = ((cy - middle.y) / held.div_h()) as f64;
                    self.s.zoom_middle = self.zoom_middle();
                }
                Drag::Area(from) | Drag::Zone(from) => {
                    let area = Rect::from_two_pos(from, p).intersect(held.plot);
                    clip.rect_filled(area, 0.0, pal.veil(22));
                    clip.rect_stroke(area, 0.0, Stroke::new(1.0, pal.delay), StrokeKind::Inside);
                }
                Drag::CursorT(i) => {
                    self.s.cursor_t[i] = x_to_t(held, p.x.clamp(held.plot.left(), held.plot.right()));
                }
                Drag::CursorV(i) => {
                    let pane = &panes[cursor_pane];
                    let y = p.y.clamp(pane.plot.top(), pane.plot.bottom());
                    self.s.cursor_v[i] =
                        (((pane.plot.center().y - y) / pane.div_h()) as f64 - cursor_offset) * cursor_per_div;
                }
                // Moved above; the rest are dragged on the spectrum, never on this screen.
                Drag::Pan | Drag::CursorF(_) | Drag::Spectrum(_) | Drag::SpectrumLog(..) => {}
            }
        }
        if resp.drag_stopped() {
            if let (Some(Drag::Area(from)), Some(to)) = (self.drag, ptr) {
                self.zoom_to_area(held.plot, from, to);
            }
            if let (Some(Drag::Zone(from)), Some(to)) = (self.drag, ptr) {
                let to = to.clamp(held.plot.min, held.plot.max);
                // A click is no zone.
                if (to.x - from.x).abs() > 4.0 && (to.y - from.y).abs() > 4.0 {
                    let trigger = self.soft.drawing_zone;
                    let c = if trigger { self.s.soft.channel } else { self.s.mask.channel };
                    let time = [x_to_t(held, from.x), x_to_t(held, to.x)];
                    let level = [y_to_v(held, c.index(), from.y), y_to_v(held, c.index(), to.y)];
                    if trigger {
                        self.add_trigger_zone(time, level);
                    } else {
                        self.add_zone(time, level);
                    }
                }
            }
            self.drag = None;
        }
        if resp.double_clicked() && ptr.is_some_and(|p| plot.contains(p)) {
            // A moved view goes back first.
            if self.put_back() {
            } else if self.panned() != 0.0 {
                self.pan_back();
            } else {
                self.zoom_out();
            }
        }
        let over = ui.input(|i| i.pointer.hover_pos()).filter(|_| resp.contains_pointer());
        if let Some(p) = resp.hover_pos() {
            let hovered = pick(self, panes::at(&panes, p), p);
            let icon = match self.drag.or(hovered) {
                _ if self.drag == Some(Drag::Pan) => Some(egui::CursorIcon::Grabbing),
                _ if self.drawing_zone || self.soft.drawing_zone => Some(egui::CursorIcon::Crosshair),
                // Hovering where an area would start: the ordinary pointer.
                Some(Drag::Area(_)) if self.drag.is_none() => None,
                Some(Drag::Area(_)) => Some(egui::CursorIcon::Crosshair),
                Some(Drag::Zoom(_)) => Some(egui::CursorIcon::Move),
                Some(Drag::TrigPos | Drag::CursorT(_)) => Some(egui::CursorIcon::ResizeHorizontal),
                Some(_) => Some(egui::CursorIcon::ResizeVertical),
                None => None,
            };
            if let Some(icon) = icon {
                ui.ctx().set_cursor_icon(icon);
            }
        }
        if over.is_some() {
            // The wheel over the screen: time/div; with Shift along the capture; with
            // Ctrl (⌘) the trigger position.
            if let Some((turn, held)) = ui_kit::wheel_turn(ui) {
                let wheel = match (held.shift, held.command) {
                    (true, _) => Wheel::Pan,
                    (false, true) => Wheel::Position,
                    (false, false) => Wheel::Time,
                };
                self.turn_wheel(wheel, turn);
            }
        }
    }

    /// The channel whose trace passes nearest the pointer at time `t` in a pane (its
    /// Whole notches of the wheel, gathered while the same thing is turned.
    fn turn_wheel(&mut self, wheel: Wheel, turn: f32) {
        if self.wheel.0 != wheel {
            self.wheel = (wheel, 0.0);
        }
        self.wheel.1 += turn;
        // A touchpad's small nudges add up to a notch.
        while self.wheel.1.abs() >= 1.0 {
            let way = self.wheel.1.signum();
            self.wheel.1 -= way;
            // Turned away from the user: faster time/div, a larger trace, the trigger
            // point to the right.
            let st = &mut self.s.settings;
            match wheel {
                Wheel::Time => st.step_time(-way as isize),
                // A division a notch; turned towards the user, later in the capture.
                Wheel::Pan => {
                    let division = st.tdiv();
                    self.move_by(-way as f64 * division);
                }
                Wheel::Position => {
                    // In hundredths of the width, as the trigger position is set.
                    let hundredths = (st.hpos * 100.0).round() + 2.0 * way as f64;
                    st.hpos = (hundredths / 100.0).clamp(0.0, 1.0);
                }
            }
        }
    }

    /// The grid of one pane with its traces and what lies on them.
    fn draw_pane(&mut self, ui: &mut Ui, painter: &egui::Painter, panes: &[Pane], k: usize) {
        let pane = panes[k];
        let plot = pane.plot;
        let st = *self.st();
        let colours = self.screen_colours();
        let pal = self.screen_pal();
        let (tl, t_right) = self.view_times();
        let t_to_x = |t: f64| time_to_x(plot, (tl, t_right), t);
        let v_to_y = |c: usize, v: f64| volts_to_y(&pane, &st.ch[c], v);

        // Without the outermost lines: the block has its own border.
        let inside = painter.with_clip_rect(plot.shrink(2.0));
        pal.grid(&inside, plot, HDIVS as usize, VDIVS as usize, self.s.grid);
        if panes.len() > 1 {
            painter.rect_stroke(plot, 0.0, Stroke::new(1.0, pal.line), StrokeKind::Outside);
        }

        let clip = ui.painter_at(plot);

        // Reference traces (kept earlier) and what earlier captures left behind
        self.draw_references(&clip, plot, pane.ch, &t_to_x, &v_to_y);
        if self.shows_digital() {
            self.draw_digital(&clip, plot, pane.ch);
        } else if self.uses_raster() {
            self.draw_persistence(&clip, plot, pane.ch);
        }

        // Traces
        if let Some(f) = self.frame.clone() {
            for c in 0..MAX_CHANNELS {
                // Colour-graded persistence and the digital phosphor already hold
                // the newest capture.
                if !pane.ch[c] || !st.ch[c].on || self.graded_screen() || self.shows_digital() {
                    continue;
                }
                if let Some(d) = &f.ch[c] {
                    let stroke = Stroke::new(1.4, colours.ch(c));
                    self.trace(&clip, &f, d, (tl, t_right), plot, &t_to_x, |v| v_to_y(c, v), stroke);
                }
            }
            if pane.math
                && let Some(m) = analysis::math_trace(self.s.math, &f)
            {
                // The math trace has its own scale, with zero at the centre.
                let to_y = |v| plot.center().y - (v / m.per_div) as f32 * pane.div_h();
                self.trace(&clip, &f, &m.data, (tl, t_right), plot, &t_to_x, to_y, Stroke::new(1.2, colours.math()));
            }
        }

        // Dim what is left out of the readings.
        if self.gate().is_some() {
            let (from, to) = self.span();
            for (a, b) in [(plot.left(), t_to_x(from)), (t_to_x(to), plot.right())] {
                let outside = Rect::from_x_y_ranges(a..=b.max(a), plot.y_range());
                clip.rect_filled(outside, 0.0, pal.backdrop(110));
            }
        }

        self.draw_mask(&clip, pane.ch, &t_to_x, &v_to_y);
        self.draw_trigger_zones(&clip, pane.ch, &t_to_x, &v_to_y);
        self.draw_differences(ui, &clip, &pane, k == 0, &t_to_x);

        // What the software trigger kept the capture for
        for (from, to) in self.soft_spans() {
            let (a, b) = (t_to_x(from), t_to_x(to));
            let band = Rect::from_x_y_ranges((a - 1.0)..=(b + 1.0).max(a + 1.0), plot.y_range());
            clip.rect_filled(band, 0.0, pal.trigger.gamma_multiply(0.18));
        }

        // What a search found
        for ((from, to), looked_at) in self.matches_on_screen() {
            let (a, b) = (t_to_x(from), t_to_x(to));
            let band = Rect::from_x_y_ranges((a - 1.0)..=(b + 1.0).max(a + 1.0), plot.y_range());
            clip.rect_filled(band, 0.0, pal.delay.gamma_multiply(if looked_at { 0.30 } else { 0.12 }));
            if looked_at {
                let tip = pos2((a + b) / 2.0, plot.bottom() - 2.0);
                let mark = vec![tip, tip + vec2(6.0, 10.0), tip + vec2(-6.0, 10.0)];
                painter.add(egui::Shape::convex_polygon(mark, pal.delay, Stroke::NONE));
            }
        }

        // The part shown in the zoom window
        if self.s.zoom {
            let area = self.zoom_rect(plot, &t_to_x);
            clip.rect_filled(area, 0.0, pal.veil(14));
            clip.rect_stroke(area, 0.0, Stroke::new(1.0, pal.grid_axis), StrokeKind::Inside);
        }
    }

    /// The delay markers, cursors and edge markers of one pane. `whole` is the screen
    /// all panes share.
    fn draw_marks(&self, ui: &Ui, painter: &egui::Painter, whole: Rect, panes: &[Pane], k: usize) {
        let pane = panes[k];
        let plot = pane.plot;
        let st = *self.st();
        let colours = self.screen_colours();
        let pal = self.screen_pal();
        let (tl, t_right) = self.view_times();
        let t_to_x = |t: f64| time_to_x(plot, (tl, t_right), t);
        let v_to_y = |c: usize, v: f64| volts_to_y(&pane, &st.ch[c], v);
        let clip = ui.painter_at(plot);
        let last = k + 1 == panes.len();
        let box_at = pos2(whole.right() - 8.0, whole.bottom() - 8.0);

        // Delay markers
        if let Some(h) = self.analysis.delay.filter(|_| self.s.delay_shown) {
            let xa = t_to_x(h.t_from);
            let xb = t_to_x(h.t_to);
            let dash = Stroke::new(1.0, pal.delay.gamma_multiply(0.6));
            for x in [xa, xb] {
                clip.add(egui::Shape::dashed_line(&[pos2(x, plot.top()), pos2(x, plot.bottom())], dash, 4.0, 4.0));
            }
            // The arrow between them once.
            if k == 0 {
                let y = (plot.top() + 104.0).min(plot.center().y);
                let st_arrow = Stroke::new(1.3, pal.delay);
                clip.line_segment([pos2(xa, y), pos2(xb, y)], st_arrow);
                let dir = if xb >= xa { 1.0 } else { -1.0 };
                clip.line_segment([pos2(xb, y), pos2(xb - 7.0 * dir, y - 4.0)], st_arrow);
                clip.line_segment([pos2(xb, y), pos2(xb - 7.0 * dir, y + 4.0)], st_arrow);
                clip.text(
                    pos2((xa + xb) / 2.0, y - 4.0),
                    Align2::CENTER_BOTTOM,
                    format!("Δ {}", fmt_steady(h.delay(), "s").trim_start()),
                    FontId::monospace(13.0),
                    pal.delay,
                );
            }
        }

        // Cursors
        match self.s.cursor_mode {
            CursorMode::Time => {
                if self.s.raster {
                    let faint = Stroke::new(1.0, pal.cursor.gamma_multiply(0.4));
                    for (x, n) in raster_lines(self.s.cursor_t, tl, t_right).map(|(t, n)| (t_to_x(t), n)) {
                        clip.line_segment([pos2(x, plot.top()), pos2(x, plot.bottom())], faint);
                        // Numbered from T1, while there is room.
                        let [a, b] = self.s.cursor_t;
                        if (t_to_x(b) - t_to_x(a)).abs() > 18.0 {
                            let at = pos2(x + 2.0, plot.bottom() - 18.0);
                            let font = FontId::monospace(10.0);
                            clip.text(at, Align2::LEFT_BOTTOM, format!("{n}"), font, pal.cursor.gamma_multiply(0.7));
                        }
                    }
                }
                for (i, t) in self.s.cursor_t.iter().enumerate() {
                    let x = t_to_x(*t);
                    clip.line_segment([pos2(x, plot.top()), pos2(x, plot.bottom())], Stroke::new(1.2, pal.cursor));
                    clip.text(
                        pos2(x + 3.0, plot.bottom() - 4.0),
                        Align2::LEFT_BOTTOM,
                        format!("T{}", i + 1),
                        FontId::monospace(12.0),
                        pal.cursor,
                    );
                }
                // Last, so that it lies on the lines of every pane.
                if last {
                    let dt = self.s.cursor_t[1] - self.s.cursor_t[0];
                    let txt =
                        format!("ΔT {}   1/ΔT {}", fmt_steady(dt, "s"), fmt_steady(1.0 / dt.abs().max(1e-15), "Hz"));
                    let place = Movable { places: &self.s.text_at, graph: whole, name: "screen/cursor-t" };
                    let home = (box_at, Align2::RIGHT_BOTTOM);
                    pal.movable_box(ui, &ui.painter_at(whole), place, home, &txt, pal.cursor);
                }
            }
            CursorMode::Volts if k == cursor_pane(panes, self.cursor_channel()) => {
                let cursor_ch = self.cursor_channel();
                let (per_div, offset, unit) = self.cursor_scale(cursor_ch);
                for (i, v) in self.s.cursor_v.iter().enumerate() {
                    let y = plot.center().y - ((v / per_div + offset) as f32) * pane.div_h();
                    clip.line_segment([pos2(plot.left(), y), pos2(plot.right(), y)], Stroke::new(1.2, pal.cursor));
                    clip.text(
                        pos2(plot.left() + 4.0, y - 2.0),
                        Align2::LEFT_BOTTOM,
                        format!("V{} {}", i + 1, fmt_unit(*v, unit)),
                        FontId::monospace(12.0),
                        pal.cursor,
                    );
                }
                let dv = self.s.cursor_v[1] - self.s.cursor_v[0];
                let name = if cursor_ch == MATH_CURSOR { tr("Math").into() } else { st.channel_label(cursor_ch) };
                let txt = format!("{name} Δ {}", fmt_steady(dv, unit));
                let corner = pos2(plot.right() - 8.0, plot.bottom() - 8.0);
                let place = Movable { places: &self.s.text_at, graph: plot, name: "screen/cursor-v" };
                pal.movable_box(ui, &clip, place, (corner, Align2::RIGHT_BOTTOM), &txt, pal.cursor);
            }
            CursorMode::Volts | CursorMode::Off => {}
        }

        // Channel 0 V markers on the left edge
        let on_edge = |y: f32| y.clamp(plot.top() + FLAG.y / 2.0, plot.bottom() - FLAG.y / 2.0);
        for c in 0..MAX_CHANNELS {
            if !st.ch[c].on || !pane.ch[c] {
                continue;
            }
            pal.flag(painter, plot.left(), on_edge(v_to_y(c, 0.0)), true, colours.ch(c), &format!("{}", c + 1));
        }
        // Trigger level on the right edge
        let ts = st.trigger.source.index();
        let level_line = |y: f32| {
            clip.add(egui::Shape::dashed_line(
                &[pos2(plot.left(), y), pos2(plot.right(), y)],
                Stroke::new(1.0, pal.trigger),
                6.0,
                4.0,
            ));
        };
        // The external trigger has no level.
        if pane.ch[ts] && !st.trigger.external {
            let at = v_to_y(ts, st.trigger.level);
            let ty = at.clamp(plot.top(), plot.bottom());
            // The arrow says that the level is off the screen.
            let mark = if at < plot.top() - 0.5 {
                "↑"
            } else if at > plot.bottom() + 0.5 {
                "↓"
            } else {
                "T"
            };
            pal.flag(painter, plot.right(), on_edge(ty), false, pal.trigger, mark);
            if self.drag == Some(Drag::TrigLevel) {
                level_line(ty);
            }
        }
        if pane.ch[ts] && st.trigger.kind == TrigKind::Slope && !st.trigger.external {
            let y = v_to_y(ts, st.trigger.level2).clamp(plot.top(), plot.bottom());
            pal.flag(painter, plot.right(), on_edge(y), false, pal.trigger.gamma_multiply(0.75), "t");
            if self.drag == Some(Drag::TrigLevel2) {
                level_line(y);
            }
        }
        // The other channel's level when the channels alternate.
        let o = st.alternate_source();
        if pane.ch[o] && st.alternating() {
            let y = v_to_y(o, st.trigger.second.level).clamp(plot.top(), plot.bottom());
            pal.flag(painter, plot.right(), on_edge(y), false, colours.ch(o), "T");
            if self.drag == Some(Drag::TrigSecond) {
                level_line(y);
            }
        }
        // Trigger position on the top edge, at the edge when the view is moved off it.
        let tx = t_to_x(0.0).clamp(plot.left(), plot.right());
        let tri = vec![pos2(tx - 6.0, plot.top()), pos2(tx + 6.0, plot.top()), pos2(tx, plot.top() + 9.0)];
        painter.add(egui::Shape::convex_polygon(tri, pal.trigger, Stroke::NONE));
    }

    /// Small rounded labels along the top of the screen: the traces' scales on the
    /// left of their panes, after `taken` points for the settings button in the first,
    /// the timebase and what needs saying about the capture on the right.
    fn screen_chips(&self, painter: &egui::Painter, plot: Rect, panes: &[Pane], taken: f32) {
        let st = self.st();
        let colours = self.screen_colours();
        let pal = self.screen_pal();
        // Of each trace, with the pane it is in.
        let mut scales = Vec::new();
        for c in 0..MAX_CHANNELS {
            if st.ch[c].on {
                let cs = &st.ch[c];
                let coupling = match cs.coupling {
                    Coupling::DC => "",
                    Coupling::AC => " AC",
                    Coupling::GND => " GND",
                };
                scales.push((
                    panes::of_channel(panes, c),
                    format!(
                        "{} {}/div{coupling}{}{}{}",
                        st.channel_label(c),
                        fmt_knob(cs.vdiv(), cs.unit()),
                        if cs.probe != 1.0 { format!(" ×{}", cs.probe) } else { String::new() },
                        if cs.invert { " INV" } else { "" },
                        if cs.current { format!(" {}/A", fmt_knob(cs.volts_per_amp, "V")) } else { String::new() }
                    ),
                    colours.ch(c),
                ));
            }
        }
        if let Some(m) = self.frame.as_ref().and_then(|f| analysis::math_trace(self.s.math, f)) {
            let scale = if has_prefix(m.unit) { fmt_knob(m.per_div, m.unit) } else { fmt_unit(m.per_div, m.unit) };
            let name = match &self.s.math {
                MathOp::Formula(formula) => format!("Math {}", formula.text()),
                m => math_label(*m),
            };
            scales.push((panes::of_math(panes), format!("{name} {scale}/div"), colours.math()));
        }
        // How the capture on screen was made.
        let how = match &self.frame {
            Some(f) if f.settings.peak() => " Peak",
            Some(f) if f.settings.smoothing() > 1 => tr(" Hi-res"),
            _ => "",
        };
        // The timebase, and the time at the middle of the screen from the trigger.
        let mut right = vec![
            (format!("{}/div{how}", fmt_knob(st.tdiv(), "s")), pal.ink2),
            (fmt_steady((st.t_left() + st.t_right()) / 2.0 + self.panned(), "s"), pal.ink2),
        ];
        // Numbers that change are padded (monospace), so that the boxes to their left
        // stay put while they do.
        if let Some((i, n)) = self.mark_place().filter(|_| self.past.scroll.is_some() || !st.running) {
            let width = n.to_string().len();
            right.insert(0, (fill(tr("Capture {} of {}"), &[&format!("{:>width$}", i + 1), &n]), pal.demo));
        }
        if let Some(back) = self.scrolled_back() {
            right.insert(0, (fill(tr("{} back"), &[&format!("{:>8}", super::trend::span_text(back))]), pal.demo));
        }

        let room = painter.with_clip_rect(plot);
        let far = plot.right() - FLAG.x - 8.0;
        // The pane in the top right corner, where the right ones go, and where its
        // left ones ended.
        let corner = panes::at(panes, plot.right_top());
        let mut end = pos2(plot.left() + FLAG.x + 8.0 + taken, plot.top() + 12.0);
        for (k, pane) in panes.iter().enumerate() {
            let taken = if k == 0 { taken } else { 0.0 };
            let near = pane.plot.left() + FLAG.x + 8.0 + taken;
            let limit = pane.plot.right() - FLAG.x - 8.0;
            let mut at = pos2(near, pane.plot.top() + 12.0);
            for (_, text, colour) in scales.iter().filter(|s| s.0 == k) {
                let size = pal.overlay_size(&room, text);
                if at.x + size.x > limit && at.x > near {
                    at = pos2(near, at.y + size.y + 4.0);
                }
                pal.overlay_box(&room, at, Align2::LEFT_TOP, text, *colour);
                at.x += size.x + 8.0;
            }
            if k == corner {
                end = at;
            }
        }
        // On a narrow screen the right ones go under the left ones.
        let wide: f32 = right.iter().map(|(text, _)| pal.overlay_size(&room, text).x + 8.0).sum();
        let mut y = if end.x + wide <= far { plot.top() + 12.0 } else { end.y + 24.0 };
        let mut x = far;
        for (text, colour) in right.iter().rev() {
            pal.overlay_box(&room, pos2(x, y), Align2::RIGHT_TOP, text, *colour);
            x -= pal.overlay_size(&room, text).x + 8.0;
        }
        let mut warn = |text: &str, fill: Color32, ink: Color32| {
            y += 26.0;
            let galley = room.layout_no_wrap(text.to_string(), FontId::proportional(12.0), ink);
            let r = Align2::RIGHT_TOP.anchor_size(pos2(far, y), galley.size() + vec2(16.0, 5.0));
            room.rect_filled(r, CornerRadius::same(255), fill);
            room.galley(r.min + vec2(8.0, 2.5), galley, ink);
        };
        if self.frame.as_ref().is_some_and(|f| f.source == SourceKind::Demo) {
            warn(tr("DEMO SIGNAL"), pal.demo, pal.marker_text);
        }
        // A scope whose record is shorter than the screen leaves part of it empty.
        if let Some(f) = self.frame.as_ref().filter(|f| f.source == SourceKind::Scope && !f.rolling) {
            let covered = f.screen_covered();
            if covered < 0.95 {
                let text =
                    fill(tr("The scope's record fills {} % of the screen"), &[&format!("{:.0}", covered * 100.0)]);
                warn(&text, pal.demo, pal.marker_text);
            }
        }
        for c in 0..MAX_CHANNELS {
            if self.analysis.clipped[c] {
                let text = fill(tr("{} OVERLOAD – signal exceeds the screen range"), &[&st.channel_label(c)]);
                warn(&text, pal.stop, Color32::WHITE);
            }
        }
    }

    /// Whether the capture on screen was triggered, in a word, and a longer one for
    /// the pointer.
    pub(super) fn trigger_state(&self) -> (&'static str, &'static str) {
        let word = match (&self.opened, self.st().running) {
            (Some(_), _) => tr("File"),
            (None, _) if self.past.scroll.is_some() => tr("Looking back"),
            (None, false) => tr("Stopped"),
            (None, true) => match &self.frame {
                Some(f) if f.rolling => tr("Roll"),
                Some(f) if f.triggered => tr("Trig'd"),
                Some(f) if f.settings.trigger.mode != TrigMode::Auto => tr("Forced"),
                Some(_) => return (tr("No trigger"), tr("Auto (no trigger)")),
                None => "…",
            },
        };
        (word, word)
    }

    /// What the pointer reads at time `t`, `div` divisions above the centre: its
    /// distance from the cursors, and per trace the level at its height and the
    /// signal at that time.
    pub(super) fn pointer_lines(&self, t: f64, div: f64, pane: &Pane) -> Vec<(String, Color32)> {
        let st = self.st();
        let colours = self.screen_colours();
        let pal = self.screen_pal();
        // Every number takes its prefix and decimals from the scale it is read on, not
        // from itself, so that the box keeps its width while the pointer moves.
        let tdiv = st.tdiv();
        let mut lines = vec![(format!("t {}", steady(Some(t), tdiv, "s", false)), pal.text)];
        if self.s.cursor_mode == CursorMode::Time {
            let [a, b] = self.s.cursor_t.map(|c| steady(Some(t - c), tdiv, "s", true));
            lines.push((fill(tr("from T1 {}  T2 {}"), &[&a, &b]), pal.cursor));
        }
        let mut trace = |name: &str, level: f64, signal: Option<f64>, per_div: f64, unit: &str, color| {
            let mut text = fill(tr("{} here {}"), &[&name, &steady(Some(level), per_div, unit, false)]);
            text.push_str(&fill(tr("  signal {}"), &[&steady(signal, per_div, unit, false)]));
            lines.push((text, color));
        };
        for c in 0..MAX_CHANNELS {
            let cs = &st.ch[c];
            if cs.on && pane.ch[c] {
                let signal = self.frame.as_ref().and_then(|f| f.value_at(f.ch[c].as_ref()?, t));
                let name = st.channel_label(c);
                trace(&name, (div - cs.offset_div) * cs.vdiv(), signal, cs.vdiv(), cs.unit(), colours.ch(c));
            }
        }
        if pane.math
            && let Some(f) = &self.frame
            && let Some(m) = analysis::math_trace(self.s.math, f)
        {
            trace(tr("Math"), div * m.per_div, f.value_at(&m.data, t), m.per_div, m.unit, colours.math());
        }
        let c = self.cursor_channel();
        let measured = if c == MATH_CURSOR { pane.math } else { pane.ch[c] };
        if self.s.cursor_mode == CursorMode::Volts && measured {
            let (per_div, offset, unit) = self.cursor_scale(c);
            let level = (div - offset) * per_div;
            let [a, b] = self.s.cursor_v.map(|v| steady(Some(level - v), per_div, unit, true));
            lines.push((fill(tr("from V1 {}  V2 {}"), &[&a, &b]), pal.cursor));
        }
        lines
    }

    /// What a drag starting at `p` in `pane` takes hold of. `cursor_to_y` is given
    /// where the voltage cursors are in that pane.
    pub(super) fn pick_drag(
        &self,
        p: Pos2,
        pane: &Pane,
        t_to_x: &dyn Fn(f64) -> f32,
        v_to_y: &dyn Fn(usize, f64) -> f32,
        cursor_to_y: Option<&dyn Fn(f64) -> f32>,
    ) -> Option<Drag> {
        let st = self.st();
        let plot = pane.plot;
        let t = &st.trigger;
        let (ts, o) = (t.source.index(), st.alternate_source());
        let (first, second) = (pane.ch[ts], pane.ch[o] && st.alternating());
        if p.x > plot.right() - FLAG.x && !t.external && (first || second) {
            let far = |c: usize, level: f64| (v_to_y(c, level).clamp(plot.top(), plot.bottom()) - p.y).abs();
            let own = first.then(|| {
                let slope = t.kind == TrigKind::Slope && far(ts, t.level2) < far(ts, t.level);
                match slope {
                    true => (far(ts, t.level2), Drag::TrigLevel2),
                    false => (far(ts, t.level), Drag::TrigLevel),
                }
            });
            let other = second.then(|| (far(o, t.second.level), Drag::TrigSecond));
            return match (own, other) {
                (Some(a), Some(b)) => Some(if b.0 < a.0 { b.1 } else { a.1 }),
                (a, b) => a.or(b).map(|d| d.1),
            };
        }
        if p.y < plot.top() + 10.0 && p.y >= plot.top() - 4.0 {
            return Some(Drag::TrigPos);
        }
        if p.x < plot.left() + FLAG.x {
            // Nearest visible channel marker
            let mut best: Option<(usize, f32)> = None;
            for c in 0..MAX_CHANNELS {
                if st.ch[c].on && pane.ch[c] {
                    let y = v_to_y(c, 0.0).clamp(plot.top(), plot.bottom());
                    let d = (y - p.y).abs();
                    if best.is_none_or(|(_, bd)| d < bd) {
                        best = Some((c, d));
                    }
                }
            }
            return best.map(|(c, _)| Drag::Offset(c));
        }
        match self.s.cursor_mode {
            CursorMode::Time => {
                for i in 0..2 {
                    if (t_to_x(self.s.cursor_t[i]) - p.x).abs() < 6.0 {
                        return Some(Drag::CursorT(i));
                    }
                }
            }
            CursorMode::Volts => {
                if let Some(cursor_to_y) = cursor_to_y {
                    for i in 0..2 {
                        if (cursor_to_y(self.s.cursor_v[i]) - p.y).abs() < 6.0 {
                            return Some(Drag::CursorV(i));
                        }
                    }
                }
            }
            CursorMode::Off => {}
        }
        if !plot.contains(p) {
            return None;
        }
        // The shaded part moves the zoom window; it can be only a few points wide.
        if self.s.zoom {
            let area = self.zoom_rect(plot, t_to_x);
            if area.expand(5.0).contains(p) {
                return Some(Drag::Zoom(p - area.center()));
            }
        }
        // Anywhere else selects an area to zoom into.
        Some(Drag::Area(p))
    }
}

impl OscApp {
    /// The channel the voltage cursors belong to; CH1 if the math trace is off.
    pub(super) fn cursor_channel(&self) -> usize {
        match self.s.cursor_ch {
            MATH_CURSOR if self.s.math == MathOp::Off => 0,
            c => c.min(MATH_CURSOR),
        }
    }

    /// Value per division, position of zero in divisions, and unit for the cursors.
    pub(super) fn cursor_scale(&self, c: usize) -> (f64, f64, &'static str) {
        if c == MATH_CURSOR {
            // The math trace has zero at the centre.
            let math = self.frame.as_ref().and_then(|f| analysis::math_trace(self.s.math, f));
            return math.map_or((1.0, 0.0, "V"), |m| (m.per_div, 0.0, m.unit));
        }
        let cs = &self.st().ch[c];
        (cs.vdiv(), cs.offset_div, cs.unit())
    }
}

/// Where a time between `from` and `to` lies in a plot.
fn time_to_x(plot: Rect, (from, to): (f64, f64), t: f64) -> f32 {
    plot.left() + ((t - from) / (to - from)) as f32 * plot.width()
}

/// Where a value of a channel lies in a pane.
fn volts_to_y(pane: &Pane, cs: &ChannelSettings, v: f64) -> f32 {
    pane.plot.center().y - ((v / cs.vdiv() + cs.offset_div) as f32) * pane.div_h()
}

/// The pane of the trace the voltage cursors measure.
fn cursor_pane(panes: &[Pane], cursor_ch: usize) -> usize {
    match cursor_ch {
        MATH_CURSOR => panes::of_math(panes),
        c => panes::of_channel(panes, c),
    }
}

/// Lines closer together than this part of the screen would only fill it.
const MOST_RASTER_LINES: f64 = 200.0;

/// The times between `from` and `to` that lie a whole number of cursor distances from
/// the first cursor, each with that number; without the two cursors themselves.
pub(super) fn raster_lines([a, b]: [f64; 2], from: f64, to: f64) -> impl Iterator<Item = (f64, i64)> {
    let step = b - a;
    let usable = step.is_finite() && step.abs() * MOST_RASTER_LINES >= to - from && step != 0.0;
    let (mut first, mut last) = (0, -1);
    if usable {
        let (x, y) = ((from - a) / step, (to - a) / step);
        let (lo, hi) = (x.min(y).ceil(), x.max(y).floor());
        // Cursors far off the screen still say where the lines are.
        if lo.abs() < 1e9 && hi.abs() < 1e9 {
            (first, last) = (lo as i64, hi as i64);
        }
    }
    (first..=last).filter(|&n| n != 0 && n != 1).map(move |n| (a + n as f64 * step, n))
}

/// Thin lines through the pointer, and a box of readings beside it that stays
/// inside the plot.
fn pointer_readout(
    painter: &egui::Painter,
    pal: &theme::Palette,
    (plot, pane): (Rect, Rect),
    at: Pos2,
    lines: &[(String, Color32)],
) {
    let faint = Stroke::new(1.0, pal.veil(45));
    painter.line_segment([pos2(at.x, pane.top()), pos2(at.x, pane.bottom())], faint);
    painter.line_segment([pos2(pane.left(), at.y), pos2(pane.right(), at.y)], faint);
    let galleys: Vec<_> = lines
        .iter()
        .map(|(text, color)| (painter.layout_no_wrap(text.clone(), FontId::monospace(12.0), *color), *color))
        .collect();
    let width = galleys.iter().map(|(g, _)| g.size().x).fold(0.0, f32::max) + 10.0;
    let height = galleys.iter().map(|(g, _)| g.size().y).sum::<f32>() + 6.0;
    // Below and right of the pointer, or on the other side where there is no room.
    let gap = 14.0;
    let x = if at.x + gap + width <= plot.right() { at.x + gap } else { at.x - gap - width };
    let y = if at.y + gap + height <= plot.bottom() { at.y + gap } else { at.y - gap - height };
    let r = Rect::from_min_size(pos2(x.max(plot.left()), y.max(plot.top())), vec2(width, height));
    painter.rect_filled(r, CornerRadius::same(3), pal.backdrop(200));
    let mut line = r.min + vec2(5.0, 3.0);
    for (galley, color) in galleys {
        let below = galley.size().y;
        painter.galley(line, galley, color);
        line.y += below;
    }
}

/// A value for a readout that keeps its width: prefix and decimals from `per_div` (the
/// scale's volts or seconds to a division), and room for ten divisions and a sign.
fn steady(v: Option<f64>, per_div: f64, unit: &str, plus: bool) -> String {
    let (factor, prefix) = match per_div.abs() * 1.00005 {
        _ if !has_prefix(unit) => (1.0, ""),
        a if a < 1e-9 => (1e12, "p"),
        a if a < 1e-6 => (1e9, "n"),
        a if a < 1e-3 => (1e6, "µ"),
        a if a < 1.0 => (1e3, "m"),
        a if a < 1e3 => (1.0, ""),
        a if a < 1e6 => (1e-3, "k"),
        _ => (1e-6, "M"),
    };
    let division = (per_div.abs() * factor).max(1e-3);
    let decimals = if division >= 99.9 {
        1
    } else if division >= 9.99 {
        2
    } else {
        3
    };
    let width = format!("{:.decimals$}", -10.0 * division).len();
    let number = match v.filter(|v| v.is_finite()) {
        Some(v) => {
            // No "-0.000".
            let scale = 10f64.powi(decimals as i32);
            let x = (v * factor * scale).round() / scale + 0.0;
            if plus { format!("{x:+.decimals$}") } else { format!("{x:.decimals$}") }
        }
        None => "--".into(),
    };
    format!("{number:>width$} {prefix}{unit}").trim_end().to_string()
}

/// What the trigger waits for, in a line.
pub(super) fn trigger_text(st: &Settings) -> String {
    if st.trigger.external {
        return format!("Ext/Multi {}", st.trigger.slope.symbol());
    }
    if st.alternating() {
        let [a, b] = [0, 1].map(|c| condition_text(&st.triggering_on(c)));
        return format!("alternate {a} | {b}");
    }
    condition_text(st)
}

/// What the source channel waits for.
fn condition_text(st: &Settings) -> String {
    let t = &st.trigger;
    let unit = st.ch[t.source].unit();
    let level = fmt_si(t.level, unit);
    let width = format!("{} {}", t.width_is.symbol(), fmt_si(t.width, "s"));
    match t.kind {
        TrigKind::Edge => format!("{} {level}", t.slope.symbol()),
        TrigKind::Video => match t.sync {
            VideoSync::LineNumber => format!("{} video line {}", t.standard.label(), t.line),
            sync => format!("{} video, {}", t.standard.label(), sync.label().to_lowercase()),
        },
        TrigKind::Pulse => {
            let sign = if t.slope == Slope::Rising { "+" } else { "−" };
            format!("{sign}pulse {width} {level}")
        }
        TrigKind::Slope => {
            let (low, high) = t.slope_levels();
            format!("slope {} {width} {} … {}", t.slope.symbol(), fmt_si(low, unit), fmt_si(high, unit))
        }
    }
}

pub(super) fn math_label(m: MathOp) -> String {
    let [a, b] = m.pair().unwrap_or_default().indices().map(|c| c + 1);
    match m {
        MathOp::Off => tr("Off").into(),
        MathOp::Add(_) => fill(tr("CH{} + CH{}"), &[&a, &b]),
        MathOp::Sub(_) => fill(tr("CH{} − CH{}"), &[&a, &b]),
        MathOp::Mul(_) => fill(tr("CH{} × CH{}"), &[&a, &b]),
        MathOp::Div(_) => fill(tr("CH{} ÷ CH{}"), &[&a, &b]),
        MathOp::Inv1(_) => fill(tr("Invert CH{}"), &[&a]),
        MathOp::Inv2(_) => fill(tr("Invert CH{}"), &[&b]),
        MathOp::Formula(_) => tr("Formula").into(),
    }
}

/// Screen points for one trace: decimated (min/max per pixel) when dense,
/// when sparse joined by straight lines, sin(x)/x interpolated or a smooth monotone curve, as `style` says.
/// Peak detect's samples are pairs of lowest and highest, not points of a curve:
/// they are never interpolated so.
pub(super) fn trace_points(
    f: &Frame,
    d: &[f32],
    style: TraceStyle,
    (tl, right): (f64, f64),
    plot: Rect,
    t_to_x: &dyn Fn(f64) -> f32,
    v_to_y: impl Fn(f64) -> f32,
) -> Vec<Pos2> {
    let r = f.range(tl, right, d.len());
    let a = r.start.saturating_sub(1);
    let b = (r.end + 1).min(d.len());
    if b <= a + 1 {
        return Vec::new();
    }
    let n = b - a;
    let w = plot.width().max(1.0) as usize;
    let mut pts = Vec::with_capacity(w * 2);
    if n > w * 3 {
        // min/max per pixel column
        let per = n as f64 / w as f64;
        for col in 0..w {
            let i0 = a + (col as f64 * per) as usize;
            let i1 = (a + ((col + 1) as f64 * per) as usize).min(b).max(i0 + 1);
            let (mut lo, mut hi) = (f32::MAX, f32::MIN);
            let (mut ilo, mut ihi) = (i0, i0);
            for (i, &v) in d[i0..i1].iter().enumerate() {
                if v < lo {
                    lo = v;
                    ilo = i0 + i;
                }
                if v > hi {
                    hi = v;
                    ihi = i0 + i;
                }
            }
            let x = t_to_x(f.t0 + (i0 as f64 + i1 as f64) * 0.5 * f.dt);
            if lo > hi {
                pts.push(pos2(x, f32::NAN));
                continue;
            }
            let (first, second) = if ilo <= ihi { (lo, hi) } else { (hi, lo) };
            pts.push(pos2(x, v_to_y(first as f64)));
            if hi != lo {
                pts.push(pos2(x, v_to_y(second as f64)));
            }
        }
    } else if style == TraceStyle::Smooth && n <= w && !f.settings.peak() && d[a..b].iter().all(|v| v.is_finite()) {
        // monotone cubic through the samples: no ringing, flat tops stay flat
        let steps = (w / n.max(1)).clamp(4, 128);
        for i in a..b - 1 {
            let (y0, y1) = (d[i] as f64, d[i + 1] as f64);
            let (m0, m1) = (slope(d, i), slope(d, i + 1));
            for s in 0..steps {
                let u = s as f64 / steps as f64;
                let y = hermite(y0, y1, m0, m1, u);
                pts.push(pos2(t_to_x(f.t0 + (i as f64 + u) * f.dt), v_to_y(y)));
            }
        }
        pts.push(pos2(t_to_x(f.t0 + (b - 1) as f64 * f.dt), v_to_y(d[b - 1] as f64)));
    } else if n * 4 < w && style == TraceStyle::Sinc && !f.settings.peak() && d[a..b].iter().all(|v| v.is_finite()) {
        // sin(x)/x reconstruction for very few samples on screen
        let steps = (w / n.max(1)).clamp(4, 128);
        let half = 12i64;
        for i in a..b - 1 {
            for s in 0..steps {
                let x = i as f64 + s as f64 / steps as f64;
                let mut acc = 0.0f64;
                let k0 = (x.floor() as i64 - half).max(0);
                let k1 = (x.floor() as i64 + half).min(d.len() as i64 - 1);
                for k in k0..=k1 {
                    let u = x - k as f64;
                    let sinc = if u.abs() < 1e-9 {
                        1.0
                    } else {
                        (std::f64::consts::PI * u).sin() / (std::f64::consts::PI * u)
                    };
                    // Lanczos window keeps ringing down
                    let lu = u / half as f64;
                    let win = if lu.abs() < 1e-9 {
                        1.0
                    } else if lu.abs() >= 1.0 {
                        0.0
                    } else {
                        (std::f64::consts::PI * lu).sin() / (std::f64::consts::PI * lu)
                    };
                    acc += d[k as usize] as f64 * sinc * win;
                }
                pts.push(pos2(t_to_x(f.t0 + x * f.dt), v_to_y(acc)));
            }
        }
        pts.push(pos2(t_to_x(f.t0 + (b - 1) as f64 * f.dt), v_to_y(d[b - 1] as f64)));
    } else {
        for i in a..b {
            pts.push(pos2(t_to_x(f.t0 + i as f64 * f.dt), v_to_y(d[i] as f64)));
        }
    }
    pts
}

/// The curve's slope at sample `k` per sample interval (Fritsch-Carlson): zero at a
/// turning point or flat stretch, so the curve never leaves the range of its neighbours.
fn slope(d: &[f32], k: usize) -> f64 {
    let before = (k > 0).then(|| d[k] as f64 - d[k - 1] as f64);
    let after = (k + 1 < d.len()).then(|| d[k + 1] as f64 - d[k] as f64);
    match (before, after) {
        (Some(a), Some(b)) if a * b > 0.0 => 2.0 * a * b / (a + b),
        (Some(_), Some(_)) => 0.0,
        (Some(x), None) | (None, Some(x)) => x,
        (None, None) => 0.0,
    }
}

/// The cubic from `y0` to `y1` with slopes `m0` and `m1`, at `u` from 0 to 1.
fn hermite(y0: f64, y1: f64, m0: f64, m1: f64, u: f64) -> f64 {
    let (u2, u3) = (u * u, u * u * u);
    (2.0 * u3 - 3.0 * u2 + 1.0) * y0 + (u3 - 2.0 * u2 + u) * m0 + (-2.0 * u3 + 3.0 * u2) * y1 + (u3 - u2) * m1
}

/// Draw a trace, broken where there is no value.
pub(super) fn draw_trace(painter: &egui::Painter, pts: Vec<Pos2>, stroke: Stroke) {
    for part in pts.split(|p| !p.y.is_finite()) {
        if part.len() >= 2 {
            painter.line(part.to_vec(), stroke);
        }
    }
}

impl theme::Palette {
    /// Division lines, the centre axes with their fine ticks and the frame.
    /// `brightness` is 1 for the grid as designed, 0 for hardly any.
    pub fn grid(&self, painter: &egui::Painter, plot: Rect, columns: usize, rows: usize, brightness: f32) {
        // Towards or away from the background.
        let bg = self.background;
        let shade = |c: Color32| {
            let part = |c: u8, bg: u8| (bg as f32 + (c as f32 - bg as f32) * brightness).clamp(0.0, 255.0) as u8;
            Color32::from_rgb(part(c.r(), bg.r()), part(c.g(), bg.g()), part(c.b(), bg.b()))
        };
        let (minor, axis) = (shade(self.grid), shade(self.grid_axis));
        for i in 0..=columns {
            let x = plot.left() + plot.width() * i as f32 / columns as f32;
            let col = if i * 2 == columns { axis } else { minor };
            painter.line_segment([pos2(x, plot.top()), pos2(x, plot.bottom())], Stroke::new(1.0, col));
        }
        for i in 0..=rows {
            let y = plot.top() + plot.height() * i as f32 / rows as f32;
            let col = if i * 2 == rows { axis } else { minor };
            painter.line_segment([pos2(plot.left(), y), pos2(plot.right(), y)], Stroke::new(1.0, col));
        }
        let centre = plot.center();
        for i in 0..columns * 5 {
            let x = plot.left() + plot.width() * i as f32 / (columns * 5) as f32;
            painter.line_segment([pos2(x, centre.y - 3.0), pos2(x, centre.y + 3.0)], Stroke::new(1.0, axis));
        }
        for i in 0..rows * 5 {
            let y = plot.top() + plot.height() * i as f32 / (rows * 5) as f32;
            painter.line_segment([pos2(centre.x - 3.0, y), pos2(centre.x + 3.0, y)], Stroke::new(1.0, axis));
        }
        painter.rect_stroke(plot, 2.0, Stroke::new(1.0, axis), StrokeKind::Inside);
    }

    /// A small tab on the screen's left or right edge `x`, at height `y`.
    pub fn flag(&self, p: &egui::Painter, x: f32, y: f32, left: bool, color: Color32, label: &str) {
        let (from, round) = match left {
            true => (x, CornerRadius { nw: 0, sw: 0, ne: 5, se: 5 }),
            false => (x - FLAG.x, CornerRadius { nw: 5, sw: 5, ne: 0, se: 0 }),
        };
        let r = Rect::from_min_size(pos2(from, y - FLAG.y / 2.0), FLAG);
        p.rect_filled(r, round, color);
        p.text(r.center(), Align2::CENTER_CENTER, label, FontId::monospace(12.0), self.marker_text);
    }

    /// The patch behind a label on a plot: a faint grey that hides the traces under it.
    pub fn chip_fill(&self) -> Color32 {
        let bg = self.background;
        let mix = |c: u8| (c as f32 * 0.86 + 128.0 * 0.14) as u8;
        Color32::from_rgb(mix(bg.r()), mix(bg.g()), mix(bg.b())).gamma_multiply(0.92)
    }

    pub fn overlay_box(&self, p: &egui::Painter, at: Pos2, align: Align2, text: &str, color: Color32) {
        let galley = p.layout_no_wrap(text.to_string(), FontId::monospace(12.0), color);
        let r = align.anchor_size(at, galley.size() + OVERLAY_PADDING);
        p.rect_filled(r, CornerRadius::same(10), self.chip_fill());
        p.galley(r.min + OVERLAY_PADDING / 2.0, galley, color);
    }

    /// The room `overlay_box` takes for a text, to keep boxes off each other.
    pub fn overlay_size(&self, p: &egui::Painter, text: &str) -> egui::Vec2 {
        p.layout_no_wrap(text.to_string(), FontId::monospace(12.0), self.text).size() + OVERLAY_PADDING
    }
}

/// Room around the text of an overlay box, both sides together.
const OVERLAY_PADDING: egui::Vec2 = vec2(16.0, 5.0);

/// The size of a marker on the screen's edge.
pub(super) const FLAG: egui::Vec2 = vec2(20.0, 18.0);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Acquire;

    /// What the window pays for a long record (run 63; figures in docs/history/testplan-results.md, the
    /// rest in the core's test of the same name). It only prints:
    /// `cargo test --release -p ownoscope timing -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn timing_of_long_records() {
        use crate::persistence::{self, COLS, Persist, ROWS, Raster};
        use std::hint::black_box;
        let time = |name: &str, step: &mut dyn FnMut()| {
            let best = (0..5)
                .map(|_| {
                    let start = std::time::Instant::now();
                    step();
                    start.elapsed().as_secs_f64() * 1e3
                })
                .fold(f64::INFINITY, f64::min);
            println!("  {name:<44}{best:>10.2} ms");
        };
        let area = Rect::from_min_size(Pos2::ZERO, vec2(COLS as f32, ROWS as f32));
        for len in [5_000usize, 1_000_000, 10_000_000] {
            // A slow sine, and one whose every pixel column spans its whole height.
            for period in [len / 10, 100] {
                println!("\n{len} samples, one channel, a period of {period} samples");
                let d: Vec<f32> =
                    (0..len).map(|i| 150.0 * (i as f32 / period as f32 * std::f32::consts::TAU).sin()).collect();
                let mut f = crate::testutil::frame(Settings::default(), [Some(d), None]);
                f.dt = 1e-3 / len as f64;
                let d = f.ch[0].as_ref().unwrap();
                let t_to_x = |t: f64| (t / 1e-3) as f32 * COLS as f32;
                let v_to_y = |v: f64| ROWS as f32 / 2.0 - v as f32;
                let points = || trace_points(&f, d, TraceStyle::Linear, (0.0, 1e-3), area, &t_to_x, v_to_y);
                time("trace points (1000 pixels across)", &mut || {
                    black_box(points());
                });
                let drawn = points();
                let spans = || persistence::line_spans(drawn.iter().map(|p| (p.x, p.y)));
                time("persistence: the cells a trace covers", &mut || {
                    black_box(spans());
                });
                let one = spans();
                let cells: usize = one.iter().map(|s| (s.high - s.low) as usize + 1).sum();
                let mut raster = Raster::default();
                // With the last ten kept, each capture adds one and takes one out.
                for i in 0..persistence::RECENT {
                    raster.add([one.clone(), Vec::new(), Vec::new(), Vec::new()], i as f64, Persist::Recent);
                }
                time("persistence: counting them in and out", &mut || {
                    raster.add([one.clone(), Vec::new(), Vec::new(), Vec::new()], 100.0, Persist::Recent);
                });
                println!("  ({} points, {cells} cells)", drawn.len());
            }
        }
    }

    /// The line drawn for eight samples of a clean step on a wide plot: how far it
    /// goes beyond the samples' own values, and its number of points.
    fn step(style: TraceStyle, settings: Settings) -> (f32, usize) {
        let d = vec![0.0f32, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0];
        let f = Frame {
            dt: 10e-9,
            t0: 0.0,
            ch: [Some(d.clone()), None, None, None],
            hw_freq: Default::default(),
            triggered: true,
            rolling: false,
            source: SourceKind::Demo,
            seq: 0,
            time: 0.0,
            settings,
            unprocessed: Default::default(),
            overload: [false; MAX_CHANNELS],
        };
        let plot = Rect::from_min_size(Pos2::ZERO, vec2(800.0, 400.0));
        let pts = trace_points(&f, &d, style, (0.0, 70e-9), plot, &|t| (t / 70e-9) as f32 * 800.0, |v| v as f32);
        let beyond = pts.iter().map(|p| (p.y - 1.0).max(-p.y)).fold(0.0, f32::max);
        (beyond, pts.len())
    }

    #[test]
    fn only_sin_x_over_x_overshoots_and_never_with_peak_detect() {
        let (beyond, points) = step(TraceStyle::Sinc, Settings::default());
        assert!(beyond > 0.05 && points > 100, "{beyond} {points}");
        assert_eq!(step(TraceStyle::Linear, Settings::default()), (0.0, 8));
        let peak = Settings { acquire: Acquire::Peak, ..Settings::default() };
        assert!(peak.peak());
        assert_eq!(step(TraceStyle::Sinc, peak), (0.0, 8));
    }

    #[test]
    fn the_smooth_curve_passes_the_samples_and_never_overshoots() {
        let (beyond, points) = step(TraceStyle::Smooth, Settings::default());
        assert_eq!(beyond, 0.0);
        assert!(points > 8, "{points}");
        let peak = Settings { acquire: Acquire::Peak, ..Settings::default() };
        assert_eq!(step(TraceStyle::Smooth, peak), (0.0, 8));
        // Sampled values are kept, and a bump between three samples stays under its top.
        let d = [0.0f32, 1.0, 0.5, 0.5, 0.0];
        for k in 0..4 {
            assert_eq!(
                super::hermite(d[k] as f64, d[k + 1] as f64, super::slope(&d, k), super::slope(&d, k + 1), 0.0),
                d[k] as f64
            );
            for s in 0..=20 {
                let y = super::hermite(
                    d[k] as f64,
                    d[k + 1] as f64,
                    super::slope(&d, k),
                    super::slope(&d, k + 1),
                    s as f64 / 20.0,
                );
                let (lo, hi) = (d[k].min(d[k + 1]) as f64, d[k].max(d[k + 1]) as f64);
                assert!(y >= lo - 1e-12 && y <= hi + 1e-12, "{k} {s} {y}");
            }
        }
    }

    #[test]
    fn samples_are_marked_once_they_are_far_apart() {
        assert!(!super::super::display::marked(4.0));
        assert!(super::super::display::marked(40.0));
    }

    /// A box of changing values keeps its size: trailing spaces count.
    #[test]
    fn steady_values_keep_the_size_of_a_box() {
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(Default::default(), |ui| {
            let pal = theme::palette(true, theme::Accent::Lime);
            let size = |v: f64| pal.overlay_size(ui.painter(), &format!("peak {}", fmt_steady(v, "Hz")));
            for v in [-999.9e3, 0.0, 1.5, 20e-3, f64::NAN] {
                assert_eq!(size(v), size(1000.0), "{v}");
            }
        });
        out.textures_delta.clear();
    }

    #[test]
    fn raster_lines_repeat_at_the_cursor_distance() {
        let numbers = |c, from, to| raster_lines(c, from, to).map(|l| l.1).collect::<Vec<_>>();
        assert_eq!(numbers([1.0, 2.0], 0.0, 4.5), [-1, 2, 3]);
        // Counted from T1 towards T2, also leftwards.
        assert_eq!(numbers([3.0, 2.0], 0.0, 4.5), [-1, 2, 3]);
        let times: Vec<f64> = raster_lines([10.0, 10.5], 0.0, 1.0).map(|l| l.0).collect();
        assert_eq!(times, [0.0, 0.5, 1.0]);
        assert!(numbers([1.0, 1.0], 0.0, 4.0).is_empty());
        // Too close to tell apart.
        assert!(numbers([0.0, 1e-3], 0.0, 4.0).is_empty());
    }
}

#[cfg(test)]
mod readout_tests {
    use super::steady;

    #[test]
    fn a_readout_keeps_its_width_over_the_whole_screen() {
        for (per_div, unit) in [(5e-3, "V"), (0.2, "V"), (1.0, "V"), (50.0, "V"), (1e-4, "s"), (2.0, "A"), (0.5, "V²")]
        {
            let widths: std::collections::BTreeSet<usize> = [-9.99, -1.0, -0.0004, 0.0, 0.0004, 0.5, 1.0, 9.99]
                .into_iter()
                .map(|d| Some(d * per_div))
                .chain([None])
                .flat_map(|v| [false, true].map(|plus| steady(v, per_div, unit, plus).chars().count()))
                .collect();
            assert_eq!(widths.len(), 1, "{per_div} {unit}: {widths:?}");
        }
        assert_eq!(steady(Some(-0.00001), 1.0, "V", false), "  0.000 V");
        assert_eq!(steady(Some(0.5), 0.2, "V", true), " +500.0 mV");
    }
}

/// What the wheel over the screen changes.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(super) enum Wheel {
    #[default]
    Time,
    /// The view along the capture, a division a notch.
    Pan,
    /// The trigger position, a fifth of a division a notch.
    Position,
}
