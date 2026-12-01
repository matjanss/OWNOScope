//! The software trigger's window, what it marks on the screen, and keeping the
//! capture thread told.

use super::controls::time_value;
use super::tool_window::contents;
use super::*;
use crate::lang::{fill, tr};
use crate::mask::Zone;
use crate::softtrig::{self, Condition, Decoding, Field, Kind, Lasts, MAX_ZONES, Quiet, TIMES, TrigZone, Want};

/// What the window says about every software trigger.
pub(super) const FEWER: &str = "Made in software: the program looks through the captures the scope hands out and keeps \
    those that match. What happens between two captures is missed, so it catches far less often than a \
    trigger in the scope would.";

/// A level in the unit of a channel with `per_div` of it to a division.
fn level<'a>(v: &'a mut f64, per_div: f64, unit: &'static str) -> egui::DragValue<'a> {
    egui::DragValue::new(v).speed(per_div * 0.02).custom_formatter(move |v, _| fmt_si(v, unit))
}

/// A level between high and low, with a button that puts it in the middle of the
/// signal.
fn level_row(ui: &mut Ui, name: &str, v: &mut f64, channel: ChannelSettings, meas: Option<measure::ChanMeas>) {
    ui.label(name);
    ui.horizontal(|ui| {
        ui.add(level(v, channel.vdiv(), channel.unit()));
        if ui.small_button("50 %").on_hover_text(tr("Middle of the signal on screen")).clicked()
            && let Some(m) = meas
        {
            *v = (m.vmin + m.vmax) / 2.0;
        }
    });
    ui.end_row();
}

impl OscApp {
    /// Whether the software trigger is choosing the captures: auto set and a sweep
    /// need every one of them.
    fn soft_wanted(&self) -> Option<Condition> {
        let busy = self.auto.is_some()
            || self.selftest.running.is_some()
            || self.bode.running.is_some()
            || self.opened.is_some();
        (self.soft_on && !busy).then(|| self.soft_condition())
    }

    /// The condition with the decoder as the side panel has it now.
    pub(super) fn soft_condition(&self) -> Condition {
        let s = &self.s;
        let decoding = Decoding {
            protocol: s.protocol,
            uart: s.uart,
            kline: s.kline,
            smartcard: s.smartcard,
            usb: s.usb,
            infrared: s.infrared,
            magstripe: s.magstripe,
            i2c: s.i2c,
            spi: s.spi,
            can: s.can,
            lin: s.lin,
            onewire: s.onewire,
            logic: s.logic,
        };
        Condition { decoding, ..s.soft.clone() }
    }

    /// Tell the capture thread what to look for.
    pub(super) fn sync_soft(&mut self) {
        let wanted = self.soft_wanted();
        if self.shared.soft.lock().unwrap().set(wanted) {
            // The scope is set up for it again, and what is being averaged starts over.
            self.shared.generation.fetch_add(1, Ordering::Release);
        }
    }

    /// An area dragged on the screen for the zone trigger.
    pub(super) fn add_trigger_zone(&mut self, time: [f64; 2], level: [f64; 2]) {
        let order = |[a, b]: [f64; 2]| [a.min(b), a.max(b)];
        let area = Zone { channel: self.s.soft.channel, time: order(time), level: order(level) };
        if self.s.soft.zones.len() < MAX_ZONES {
            self.s.soft.zones.push(TrigZone { area, pass: self.zone_pass });
        }
        self.drawing_trigger_zone = false;
    }

    /// The zone trigger's areas on the screen: solid to pass through, crossed to stay
    /// clear of.
    pub(super) fn draw_trigger_zones(
        &self,
        painter: &egui::Painter,
        t_to_x: &dyn Fn(f64) -> f32,
        v_to_y: &dyn Fn(usize, f64) -> f32,
    ) {
        if self.s.soft.kind != Kind::Zone || !(self.show_soft || self.soft_on) {
            return;
        }
        let pal = self.screen_pal();
        for z in self.s.soft.zones.iter().filter(|z| self.st().ch[z.area.channel].on) {
            let a = z.area;
            let area = Rect::from_two_pos(
                pos2(t_to_x(a.time[0]), v_to_y(a.channel, a.level[0])),
                pos2(t_to_x(a.time[1]), v_to_y(a.channel, a.level[1])),
            );
            let line = Stroke::new(1.0, pal.trigger);
            if z.pass {
                painter.rect_filled(area, 0.0, pal.trigger.gamma_multiply(0.22));
            } else {
                painter.line_segment([area.left_top(), area.right_bottom()], line);
                painter.line_segment([area.left_bottom(), area.right_top()], line);
            }
            painter.rect_stroke(area, 0.0, line, StrokeKind::Inside);
            let name = format!("CH{}", a.channel + 1);
            painter.text(area.left_top() + vec2(3.0, 2.0), Align2::LEFT_TOP, name, FontId::monospace(11.0), pal.text);
        }
    }

    /// What the software trigger finds in the capture on screen.
    pub(super) fn soft_spans(&self) -> Vec<softtrig::Span> {
        let Some(f) = self.frame.as_ref().filter(|f| self.soft_on && !f.rolling) else { return Vec::new() };
        let (left, right) = (self.st().t_left(), self.st().t_right());
        softtrig::find(f, &self.soft_condition(), left, right).unwrap_or_default()
    }

    /// How the software trigger is doing, in a line.
    fn soft_counts(&self) -> String {
        let soft = self.shared.soft.lock().unwrap();
        if soft.looked == 0 {
            return if self.st().roll() { tr("Watching the moving trace").into() } else { tr("No capture yet").into() };
        }
        let rate = soft.rate().map_or(String::new(), |r| format!(", {r:.0} a second"));
        fill(tr("{} captures looked at{}; {} kept"), &[&soft.looked, &rate, &soft.kept])
    }

    /// The rows of a condition, below the choice of its kind.
    fn soft_rows(&mut self, ui: &mut Ui) {
        if self.s.soft.kind == Kind::Protocol {
            return self.protocol_rows(ui);
        }
        let colours = self.ui_colours();
        let st = self.s.settings;
        let meas = self.analysis.meas;
        let c = &mut self.s.soft;
        if c.kind == Kind::Zone {
            ui.label(tr("Next zone"));
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.zone_pass, true, tr("Pass through"));
                ui.selectable_value(&mut self.zone_pass, false, tr("Stay clear"));
            });
            ui.end_row();
        }
        if c.kind != Kind::Pattern {
            ui.label(tr("Channel"));
            ui.horizontal(|ui| {
                for ch in 0..2 {
                    let name = RichText::new(format!("CH{}", ch + 1)).color(colours.ch(ch));
                    ui.selectable_value(&mut c.channel, ch, name);
                }
            });
            ui.end_row();
        }
        match c.kind {
            Kind::Protocol => {}
            Kind::Zone => {
                ui.label("");
                let room = c.zones.len() < MAX_ZONES;
                let button =
                    ui.add_enabled(room, egui::Button::new(tr("Draw a zone")).selected(self.drawing_trigger_zone));
                if button.on_hover_text(tr("Then drag over the screen")).clicked() {
                    self.drawing_trigger_zone = !self.drawing_trigger_zone;
                    self.drawing_zone = false;
                }
                ui.end_row();
                let mut remove = None;
                for (i, z) in c.zones.iter().enumerate() {
                    let a = z.area;
                    let unit = st.ch[a.channel].unit();
                    ui.label(RichText::new(format!("CH{}", a.channel + 1)).color(colours.ch(a.channel)));
                    ui.horizontal(|ui| {
                        let does = if z.pass { tr("through") } else { tr("clear of") };
                        let [t0, t1] = a.time.map(|t| fmt_si(t, "s"));
                        let [v0, v1] = a.level.map(|v| fmt_unit(v, unit));
                        ui.label(RichText::new(format!("{does} {t0} to {t1}, {v0} to {v1}")).small());
                        if ui.small_button("×").on_hover_text(tr("Remove this zone")).clicked() {
                            remove = Some(i);
                        }
                    });
                    ui.end_row();
                }
                if let Some(i) = remove {
                    c.zones.remove(i);
                }
                return;
            }
            Kind::Runt => {
                ui.label(tr("Pulse"));
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut c.rising, true, tr("Positive"));
                    ui.selectable_value(&mut c.rising, false, tr("Negative"));
                });
                ui.end_row();
            }
            Kind::Window => {
                ui.label(tr("When it"));
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut c.enters, false, tr("Leaves"));
                    ui.selectable_value(&mut c.enters, true, tr("Enters"));
                });
                ui.end_row();
            }
            Kind::Timeout => {
                ui.label(tr("Stays"));
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut c.quiet, Quiet::Either, tr("Without an edge"));
                    ui.selectable_value(&mut c.quiet, Quiet::High, tr("High"));
                    ui.selectable_value(&mut c.quiet, Quiet::Low, tr("Low"));
                });
                ui.end_row();
                ui.label(tr("Longer than"));
                ui.add(time_value(&mut c.time, TIMES));
                ui.end_row();
                let n = c.channel;
                level_row(ui, tr("Level"), &mut c.levels[n], st.ch[n], meas[n]);
                return;
            }
            Kind::Pattern => {
                for n in 0..2 {
                    ui.label(RichText::new(format!("CH{}", n + 1)).color(colours.ch(n)));
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut c.pattern[n], Want::Any, tr("Any"));
                        ui.selectable_value(&mut c.pattern[n], Want::High, tr("High"));
                        ui.selectable_value(&mut c.pattern[n], Want::Low, tr("Low"));
                    });
                    ui.end_row();
                    if c.pattern[n] != Want::Any {
                        level_row(ui, tr("  level"), &mut c.levels[n], st.ch[n], meas[n]);
                    }
                }
                ui.label(tr("Lasting"));
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut c.lasts, Lasts::Any, tr("Any time"));
                    ui.selectable_value(&mut c.lasts, Lasts::Longer, tr("Longer"));
                    ui.selectable_value(&mut c.lasts, Lasts::Shorter, tr("Shorter"));
                    if c.lasts != Lasts::Any {
                        ui.add(time_value(&mut c.time, TIMES));
                    }
                });
                ui.end_row();
                return;
            }
        }
        let source = st.ch[c.channel];
        let (vd, unit) = (source.vdiv(), source.unit());
        ui.label(tr("Levels"));
        ui.horizontal(|ui| {
            ui.add(level(&mut c.low, vd, unit)).on_hover_text(tr("The lower level"));
            ui.label(tr("to"));
            ui.add(level(&mut c.high, vd, unit)).on_hover_text(tr("The upper level"));
            let hint = tr("A quarter and three quarters of the way from the lowest to the highest value on screen");
            if ui.small_button(tr("From signal")).on_hover_text(hint).clicked()
                && let Some(m) = meas[c.channel]
            {
                c.low = m.vmin + 0.25 * (m.vmax - m.vmin);
                c.high = m.vmin + 0.75 * (m.vmax - m.vmin);
            }
        });
        ui.end_row();
    }

    /// What the protocol trigger looks for. The decoder itself is set up in the
    /// side panel.
    fn protocol_rows(&mut self, ui: &mut Ui) {
        ui.label(tr("Decoder"));
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("soft_protocol").selected_text(tr(self.s.protocol.label())).show_ui(
                ui,
                |ui| {
                    for p in Protocol::ALL {
                        ui.selectable_value(&mut self.s.protocol, p, tr(p.label()));
                    }
                },
            );
            ui.checkbox(&mut self.s.decode_on, tr("Show"))
                .on_hover_text(tr("Its channels, bit rate and thresholds are set under Decode in the side panel"));
        });
        ui.end_row();
        self.s.soft.decoding.protocol = self.s.protocol;
        let field = self.s.soft.field_in_use();
        ui.label(tr("Field"));
        ui.horizontal(|ui| {
            for &f in Field::of(self.s.protocol) {
                if ui.selectable_label(field == f, tr(f.label())).clicked() {
                    self.s.soft.field = f;
                }
            }
        });
        ui.end_row();
        ui.label(tr("Value (hex)"));
        ui.add(egui::DragValue::new(&mut self.s.soft.value).range(0..=0x1FFF_FFFF).hexadecimal(2, false, true));
        ui.end_row();
        if self.s.protocol == Protocol::I2c && field == Field::Address {
            ui.label(tr("Direction"));
            ui.horizontal(|ui| {
                let read = &mut self.s.soft.read;
                ui.selectable_value(read, None, tr("Either"));
                ui.selectable_value(read, Some(false), tr("Write"));
                ui.selectable_value(read, Some(true), tr("Read"));
            });
            ui.end_row();
        }
    }

    pub(super) fn soft_window(&mut self, ctx: &egui::Context) {
        if !self.show_soft {
            self.drawing_trigger_zone = false;
            return;
        }
        // The counts move also while nothing is kept.
        if self.soft_on && self.st().running {
            ctx.request_repaint_after(std::time::Duration::from_millis(300));
        }
        tool_window("Software trigger").default_size([360.0, 320.0]).show(
            self,
            ctx,
            |app| &mut app.show_soft,
            Self::soft_body,
        );
    }

    fn soft_body(&mut self, ui: &mut Ui) {
        contents(ui, |ui| {
            if ui.checkbox(&mut self.soft_on, tr("Keep only the captures that match")).changed() && self.soft_on {
                self.s.settings.running = true;
            }
            egui::Grid::new("soft_grid").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                ui.label(tr("Look for"));
                egui::ComboBox::from_id_salt("soft_kind")
                    .width(180.0)
                    .selected_text(tr(self.s.soft.kind.label()))
                    .show_ui(ui, |ui| {
                        for kind in Kind::ALL {
                            ui.selectable_value(&mut self.s.soft.kind, kind, tr(kind.label()))
                                .on_hover_text(tr(kind.hint()));
                        }
                    });
                ui.end_row();
                self.soft_rows(ui);
            });
            ui.separator();
            let units = self.s.settings.ch.map(|c| c.unit());
            ui.label(RichText::new(self.soft_condition().text(units)).semibold());
            let c = &self.s.soft;
            let timed = c.kind == Kind::Timeout || (c.kind == Kind::Pattern && c.lasts != Lasts::Any);
            // A stretch longer than what is looked at can never be seen.
            let looked = HDIVS * self.s.settings.tdiv();
            if timed && c.time >= looked {
                let longer = fill(
                    tr("The time is longer than the {} on screen: choose a slower timebase."),
                    &[&fmt_si(looked, "s")],
                );
                ui.label(RichText::new(longer).color(self.ui_pal().overload));
            } else if c.kind == Kind::Timeout && !self.s.settings.roll() {
                let hint = tr("At this timebase a stop is seen only when a capture holds it. From 500 ms/div on \
                            (roll mode) the signal is watched without gaps.");
                ui.label(RichText::new(hint).weak().small());
            }
            if self.soft_on {
                ui.label(RichText::new(self.soft_counts()).monospace());
            }
            ui.label(RichText::new(tr(FEWER)).weak().small());
            if self.s.soft.kind == Kind::Zone && self.s.settings.roll() {
                let none = tr("No zones in roll mode: a moving trace has no trigger point to measure them from.");
                ui.label(RichText::new(none).color(self.ui_pal().overload));
            }
            if self.s.settings.trigger.mode != TrigMode::Auto && !self.s.settings.roll() {
                let narrowed =
                    tr("In Normal and Single mode only captures the scope's own trigger fired on are looked \
                                at. Choose Auto to look at all.");
                ui.label(RichText::new(narrowed).weak().small());
            }
        });
    }
}
