//! Decoding: the logic levels, the decoder controls and what is drawn on the screen.

use super::screen::{draw_trace, overlay_box};
use super::*;

/// Height of a logic trace, in points.
const LOGIC_HEIGHT: f32 = 12.0;

/// A threshold value, shown in the unit of its channel.
fn value<'a>(v: &'a mut f64, step: f64, unit: &'static str) -> egui::DragValue<'a> {
    egui::DragValue::new(v).speed(step).custom_formatter(move |v, _| fmt_si(v, unit))
}

impl OscApp {
    /// The visible part of a channel, and the time of its first sample.
    fn visible(&self, c: usize) -> Option<(&[f32], f64, &Frame)> {
        let f = self.frame.as_deref()?;
        let d = f.ch[c].as_ref()?;
        let r = f.range(self.st().t_left(), self.st().t_right(), d.len());
        let t0 = f.t0 + r.start as f64 * f.dt;
        Some((&d[r], t0, f))
    }

    /// The visible part of a channel as logic levels.
    pub(super) fn logic(&self, c: usize) -> Option<decode::Logic> {
        let (d, _, f) = self.visible(c)?;
        decode::digitize(d, &self.s.logic[c], crate::analysis::min_swing(&f.settings, c))
    }

    /// The visible part of the capture, decoded as serial data.
    pub(super) fn decoded(&self) -> Option<Result<decode::Decoded, &'static str>> {
        let c = self.s.uart.channel.min(1);
        let (_, t0, f) = self.visible(c)?;
        Some(match self.logic(c) {
            Some(logic) => decode::decode_uart(&logic, t0, f.dt, &self.s.uart),
            None => Err("no signal"),
        })
    }

    /// The logic trace and thresholds, and a box for every character along the bottom
    /// of the screen.
    pub(super) fn decode_annotations(
        &self,
        painter: &egui::Painter,
        plot: Rect,
        t_to_x: &dyn Fn(f64) -> f32,
        v_to_y: &dyn Fn(usize, f64) -> f32,
    ) {
        let c = self.s.uart.channel.min(1);
        let colour = CH_COLOR[c];
        let bottom = plot.bottom() - 34.0;
        let Some(decoded) = self.decoded() else { return };
        if self.s.logic_trace
            && let (Some(logic), Some((_, t0, f))) = (self.logic(c), self.visible(c))
        {
            if self.st().ch[c].on {
                let half = logic.hysteresis / 2.0;
                for v in [logic.level - half, logic.level + half] {
                    let y = v_to_y(c, v);
                    let ends = [pos2(plot.left(), y), pos2(plot.right(), y)];
                    let stroke = Stroke::new(1.0, colour.gamma_multiply(0.6));
                    painter.add(egui::Shape::dashed_line(&ends, stroke, 3.0, 5.0));
                }
            }
            let low = bottom - 34.0;
            let strip = Rect::from_x_y_ranges(plot.x_range(), low - LOGIC_HEIGHT - 2.0..=low + 2.0);
            painter.rect_filled(strip, 0.0, Color32::from_black_alpha(170));
            let y = |high: bool| if high { low - LOGIC_HEIGHT } else { low };
            // Only the changes are points, however long the capture is.
            let x = |i: f64| t_to_x(t0 + i * f.dt);
            let mut level = logic.levels[0];
            let mut pts = vec![pos2(x(0.0), y(level))];
            for (i, &next) in logic.levels.iter().enumerate() {
                if next != level {
                    let at = x(i as f64 - 0.5);
                    pts.extend([pos2(at, y(level)), pos2(at, y(next))]);
                    level = next;
                }
            }
            pts.push(pos2(x((logic.levels.len() - 1) as f64), y(level)));
            draw_trace(painter, pts, Stroke::new(1.2, colour));
        }
        let text = match decoded {
            Ok(d) => {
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
            Err(why) => format!("UART CH{}: {why}", self.s.uart.channel + 1),
        };
        overlay_box(painter, pos2(plot.left() + 8.0, plot.bottom() - 8.0), Align2::LEFT_BOTTOM, &text, colour);
    }

    /// Controls for the logic threshold of a channel.
    fn threshold_rows(&mut self, ui: &mut Ui, c: usize) {
        let unit = self.st().ch[c].unit();
        let step = self.st().ch[c].vdiv() / 50.0;
        let now = self.logic(c);
        let swing = self.frame.as_ref().map_or(0.0, |f| crate::analysis::min_swing(&f.settings, c));
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("CH{} threshold", c + 1)).color(CH_COLOR[c]));
            let th = &mut self.s.logic[c];
            ui.selectable_value(&mut th.manual, false, "Auto").on_hover_text("In the middle of the signal");
            if ui.selectable_label(th.manual, "Manual").clicked() && !th.manual {
                // Start from where the automatic threshold is now.
                if let Some(l) = &now {
                    (th.level, th.hysteresis) = (l.level, l.hysteresis);
                }
                th.manual = true;
            }
        });
        let th = &mut self.s.logic[c];
        if th.manual {
            ui.horizontal(|ui| {
                ui.label("Level");
                ui.add(value(&mut th.level, step, unit));
                ui.label("Hysteresis");
                ui.add(value(&mut th.hysteresis, step, unit).range(0.0..=f64::MAX));
            });
        } else {
            let text = match now {
                Some(l) => format!("{}, hysteresis {}", fmt_si(l.level, unit), fmt_si(l.hysteresis, unit)),
                None if swing > 0.0 => "no signal".into(),
                None => "--".into(),
            };
            ui.label(RichText::new(text).weak().small());
        }
    }

    pub(super) fn decode_box(&mut self, ui: &mut Ui) {
        egui::CollapsingHeader::new(RichText::new("Serial decode (UART)").strong()).default_open(cfg!(test)).show(
            ui,
            |ui| {
                ui.checkbox(&mut self.s.uart.on, "Decode");
                if !self.s.uart.on {
                    return;
                }
                let u = &mut self.s.uart;
                egui::Grid::new("ugrid").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                    ui.label("Channel");
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut u.channel, 0, RichText::new("CH1").color(CH_COLOR[0]));
                        ui.selectable_value(&mut u.channel, 1, RichText::new("CH2").color(CH_COLOR[1]));
                    });
                    ui.end_row();
                    ui.label("Baud rate");
                    let name = |b: u32| if b == 0 { "Automatic".into() } else { b.to_string() };
                    egui::ComboBox::from_id_salt("baud").width(110.0).selected_text(name(u.baud)).show_ui(ui, |ui| {
                        for b in std::iter::once(0).chain(decode::BAUD_RATES) {
                            ui.selectable_value(&mut u.baud, b, name(b));
                        }
                    });
                    ui.end_row();
                    ui.label("Data bits");
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut u.data_bits, 7, "7");
                        ui.selectable_value(&mut u.data_bits, 8, "8");
                    });
                    ui.end_row();
                    ui.label("Parity");
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut u.parity, Parity::None, "None");
                        ui.selectable_value(&mut u.parity, Parity::Even, "Even");
                        ui.selectable_value(&mut u.parity, Parity::Odd, "Odd");
                    });
                    ui.end_row();
                    ui.label("Idle level");
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut u.inverted, false, "High").on_hover_text("Logic-level serial");
                        ui.selectable_value(&mut u.inverted, true, "Low").on_hover_text("RS-232 levels");
                    });
                    ui.end_row();
                });
                let channel = self.s.uart.channel.min(1);
                self.threshold_rows(ui, channel);
                ui.checkbox(&mut self.s.logic_trace, "Show logic trace")
                    .on_hover_text("The levels the decoder reads, with its thresholds as dashed lines");
                if let Some(Ok(d)) = self.decoded() {
                    let text = decode::as_text(&d.characters);
                    if ui.add_enabled(!text.is_empty(), egui::Button::new("Copy text")).clicked() {
                        ui.ctx().copy_text(text.clone());
                    }
                    ui.add(egui::Label::new(RichText::new(text).monospace().small()).wrap());
                }
                ui.label(RichText::new("Decodes what is on screen. Stop to read it at leisure.").weak().small());
            },
        );
    }
}
