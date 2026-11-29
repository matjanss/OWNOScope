//! Decoding: the logic levels, the decoder controls and what is drawn on the screen.

use super::screen::{draw_trace, overlay_box};
use super::*;

/// Height of a logic trace, in points.
const LOGIC_HEIGHT: f32 = 12.0;

/// Height of a character box.
const BOX_HEIGHT: f32 = 30.0;
/// Height of a line of status text at the bottom of the screen.
const STATUS_HEIGHT: f32 = 22.0;

/// A decoded channel: which one, and what was read or why nothing was.
type Channel = (usize, Result<decode::Decoded, &'static str>);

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

    /// The visible part of the chosen channels, decoded as serial data. Empty while
    /// nothing has been captured.
    pub(super) fn decoded(&self) -> Vec<Channel> {
        if self.frame.is_none() {
            return Vec::new();
        }
        let channels = self.s.uart.channels().iter();
        channels
            .map(|&c| {
                let result = match (self.visible(c), self.logic(c)) {
                    (Some((_, t0, f)), Some(logic)) => decode::decode_uart(&logic, t0, f.dt, &self.s.uart),
                    (Some(_), None) => Err("no signal"),
                    (None, _) => Err("channel is off"),
                };
                (c, result)
            })
            .collect()
    }

    /// The logic traces and thresholds, and for each decoded channel a box for every
    /// character along the bottom of the screen.
    pub(super) fn decode_annotations(
        &self,
        painter: &egui::Painter,
        plot: Rect,
        t_to_x: &dyn Fn(f64) -> f32,
        v_to_y: &dyn Fn(usize, f64) -> f32,
    ) {
        let decoded = self.decoded();
        if self.s.logic_trace {
            for &(c, _) in &decoded {
                if let (true, Some(logic)) = (self.st().ch[c].on, self.logic(c)) {
                    let half = logic.hysteresis / 2.0;
                    for v in [logic.level - half, logic.level + half] {
                        let y = v_to_y(c, v);
                        let ends = [pos2(plot.left(), y), pos2(plot.right(), y)];
                        let stroke = Stroke::new(1.0, CH_COLOR[c].gamma_multiply(0.6));
                        painter.add(egui::Shape::dashed_line(&ends, stroke, 3.0, 5.0));
                    }
                }
            }
        }
        // From the bottom up: the status lines, then a lane for each channel, with CH1
        // above CH2 in both.
        let mut bottom = plot.bottom() - 12.0 - STATUS_HEIGHT * decoded.len() as f32;
        for (c, result) in decoded.iter().rev() {
            let colour = CH_COLOR[*c];
            if let Ok(d) = result {
                character_boxes(painter, &d.characters, bottom, colour, self.s.uart.data_bits, t_to_x);
            }
            bottom -= BOX_HEIGHT + 4.0;
            if self.s.logic_trace
                && let (Some(logic), Some((_, t0, f))) = (self.logic(*c), self.visible(*c))
            {
                logic_trace(painter, plot, &logic.levels, bottom, colour, &|i| t_to_x(t0 + i * f.dt));
                bottom -= LOGIC_HEIGHT + 8.0;
            }
        }
        for (k, (c, result)) in decoded.iter().rev().enumerate() {
            let text = match result {
                Ok(d) => {
                    let errors = d.characters.iter().filter(|c| c.error.is_some()).count();
                    let errors = if errors > 0 { format!(", {errors} with errors") } else { String::new() };
                    format!("UART CH{}  {:.0} baud  {} characters{errors}", c + 1, d.baud, d.characters.len())
                }
                Err(why) => format!("UART CH{}: {why}", c + 1),
            };
            let at = pos2(plot.left() + 8.0, plot.bottom() - 8.0 - STATUS_HEIGHT * k as f32);
            overlay_box(painter, at, Align2::LEFT_BOTTOM, &text, CH_COLOR[*c]);
        }
    }

    pub(super) fn decoded_window(&mut self, ctx: &egui::Context) {
        if !self.s.uart.on {
            return;
        }
        let mut open = self.show_decoded;
        egui::Window::new("Decoded list").open(&mut open).default_size([380.0, 360.0]).show(ctx, |ui| {
            let decoded = self.decoded();
            let rows = decode::in_order(
                decoded.iter().filter_map(|(c, r)| Some((*c, r.as_ref().ok()?.characters.as_slice()))),
            );
            let bits = self.s.uart.data_bits;
            let cells = |(c, ch): &(usize, decode::Character)| {
                [
                    fmt_si(ch.t_start, "s"),
                    format!("CH{}", c + 1),
                    decode::hex(ch.value, bits),
                    decode::as_text(std::slice::from_ref(ch)),
                    ch.error.map_or("", decode::FrameError::label).to_string(),
                ]
            };
            let mut save = false;
            ui.horizontal(|ui| {
                let any = !rows.is_empty();
                if ui.add_enabled(any, egui::Button::new("Copy")).on_hover_text("As tab-separated text").clicked() {
                    let lines: Vec<String> = std::iter::once(decode::LIST_HEADS.join("\t"))
                        .chain(rows.iter().map(|r| cells(r).join("\t")))
                        .collect();
                    ui.ctx().copy_text(lines.join("\n"));
                }
                save = ui.add_enabled(any, egui::Button::new("Save CSV…")).clicked();
                ui.label(RichText::new(format!("{} characters", rows.len())).weak());
            });
            if save {
                // Made before the dialog opens: what was on screen when asked.
                self.save_text(decode::to_csv(&rows, bits), "decoded.csv");
            }
            for (c, result) in &decoded {
                if let Err(why) = result {
                    ui.label(RichText::new(format!("CH{}: {why}", c + 1)).color(CH_COLOR[*c]));
                }
            }
            ui.separator();
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                egui::Grid::new("decoded").num_columns(5).striped(true).spacing([14.0, 3.0]).show(ui, |ui| {
                    for head in decode::LIST_HEADS {
                        ui.label(RichText::new(head).weak());
                    }
                    ui.end_row();
                    for row in &rows {
                        let colour = if row.1.error.is_some() { OVERLOAD_COLOR } else { CH_COLOR[row.0] };
                        for cell in cells(row) {
                            ui.label(RichText::new(cell).monospace().color(colour));
                        }
                        ui.end_row();
                    }
                });
            });
        });
        self.show_decoded = open;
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
                        ui.selectable_value(&mut u.channel, decode::BOTH, "Both")
                            .on_hover_text("Two lines in the same format, such as send and receive");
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
                        for bits in 5..=9 {
                            ui.selectable_value(&mut u.data_bits, bits, bits.to_string());
                        }
                    });
                    ui.end_row();
                    ui.label("Parity");
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut u.parity, Parity::None, "None");
                        ui.selectable_value(&mut u.parity, Parity::Even, "Even");
                        ui.selectable_value(&mut u.parity, Parity::Odd, "Odd");
                    });
                    ui.end_row();
                    ui.label("Stop bits");
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut u.stop_bits, 1, "1");
                        ui.selectable_value(&mut u.stop_bits, 2, "2");
                    });
                    ui.end_row();
                    ui.label("Bit order");
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut u.msb_first, false, "LSB first").on_hover_text("The usual order");
                        ui.selectable_value(&mut u.msb_first, true, "MSB first");
                    });
                    ui.end_row();
                    ui.label("Idle level");
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut u.inverted, false, "High").on_hover_text("Logic-level serial");
                        ui.selectable_value(&mut u.inverted, true, "Low").on_hover_text("RS-232 levels");
                    });
                    ui.end_row();
                });
                for &c in self.s.uart.channels() {
                    self.threshold_rows(ui, c);
                }
                ui.checkbox(&mut self.s.logic_trace, "Show logic trace")
                    .on_hover_text("The levels the decoder reads, with its thresholds as dashed lines");
                ui.toggle_value(&mut self.show_decoded, "List")
                    .on_hover_text("Every character with its time; can be copied or saved to a file");
                let decoded = self.decoded();
                let both = decoded.len() > 1;
                for (c, result) in decoded {
                    let Ok(d) = result else { continue };
                    let text = decode::as_text(&d.characters);
                    let label = if both { format!("Copy CH{} text", c + 1) } else { "Copy text".into() };
                    if ui.add_enabled(!text.is_empty(), egui::Button::new(label)).clicked() {
                        ui.ctx().copy_text(text.clone());
                    }
                    ui.add(egui::Label::new(RichText::new(text).monospace().small().color(CH_COLOR[c])).wrap());
                }
                ui.label(RichText::new("Decodes what is on screen. Stop to read it at leisure.").weak().small());
            },
        );
    }
}

/// The logic levels as a square trace standing on `low`. `x` places a sample.
fn logic_trace(
    painter: &egui::Painter,
    plot: Rect,
    levels: &[bool],
    low: f32,
    colour: Color32,
    x: &dyn Fn(f64) -> f32,
) {
    let strip = Rect::from_x_y_ranges(plot.x_range(), low - LOGIC_HEIGHT - 2.0..=low + 2.0);
    painter.rect_filled(strip, 0.0, Color32::from_black_alpha(170));
    let y = |high: bool| if high { low - LOGIC_HEIGHT } else { low };
    let Some(&first) = levels.first() else { return };
    // Only the changes are points, however long the capture is.
    let mut level = first;
    let mut pts = vec![pos2(x(0.0), y(level))];
    for (i, &next) in levels.iter().enumerate() {
        if next != level {
            let at = x(i as f64 - 0.5);
            pts.extend([pos2(at, y(level)), pos2(at, y(next))]);
            level = next;
        }
    }
    pts.push(pos2(x((levels.len() - 1) as f64), y(level)));
    draw_trace(painter, pts, Stroke::new(1.2, colour));
}

/// A box for every character, standing on `bottom`.
fn character_boxes(
    painter: &egui::Painter,
    characters: &[decode::Character],
    bottom: f32,
    colour: Color32,
    data_bits: u8,
    t_to_x: &dyn Fn(f64) -> f32,
) {
    for ch in characters {
        let x = t_to_x(ch.t_start) + 1.0..=t_to_x(ch.t_end) - 1.0;
        let r = Rect::from_x_y_ranges(x, bottom - BOX_HEIGHT..=bottom);
        let edge = if ch.error.is_some() { OVERLOAD_COLOR } else { colour };
        painter.rect_filled(r, 3.0, Color32::from_black_alpha(200));
        painter.rect_stroke(r, 3.0, Stroke::new(1.0, edge), StrokeKind::Inside);
        // Only write what fits.
        let hex = decode::hex(ch.value, data_bits);
        if r.width() >= 7.0 * hex.len() as f32 + 6.0 {
            let ascii = decode::as_text(std::slice::from_ref(ch));
            let font = FontId::monospace(11.0);
            painter.text(r.center_top() + vec2(0.0, 2.0), Align2::CENTER_TOP, hex, font.clone(), edge);
            if ascii.len() == 1 {
                painter.text(r.center_bottom() - vec2(0.0, 2.0), Align2::CENTER_BOTTOM, ascii, font, edge);
            }
        }
    }
}
