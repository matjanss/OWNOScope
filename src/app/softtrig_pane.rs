//! The software tab of the Trigger card, what the software trigger marks on the
//! screen, and keeping the capture thread told.

use super::controls::{line, time_value};
use super::screen::trigger_text;
use super::ui_kit;
use super::*;
use crate::lang::{fill, tr};
use crate::mask::Zone;
use crate::settings::MAX_CHANNELS;
use crate::softtrig::{self, Condition, Decoding, Field, Kind, Lasts, MAX_ZONES, Quiet, TIMES, TrigZone, Want};

/// What the tab says about every software trigger.
pub(super) const FEWER: &str = "Made in software: the program looks through the captures the scope hands out and keeps \
    those that match. What happens between two captures is missed, so it catches far less often than a \
    trigger in the scope would.";

/// Width of the boxes that hold a level.
const BOX: f32 = 72.0;

/// A level in the unit of a channel with `per_div` of it to a division.
fn level<'a>(v: &'a mut f64, per_div: f64, unit: &'static str) -> egui::DragValue<'a> {
    egui::DragValue::new(v).speed(per_div * 0.02).custom_formatter(move |v, _| fmt_si(v, unit))
}

/// A level between high and low, with a button that puts it in the middle of the
/// signal.
fn level_row(ui: &mut Ui, name: &str, v: &mut f64, channel: ChannelSettings, meas: Option<measure::ChanMeas>) {
    line(ui, name, |ui| {
        ui_kit::value_box(ui, BOX, level(v, channel.vdiv(), channel.unit()));
        if ui.small_button("50 %").on_hover_text(tr("Middle of the signal on screen")).clicked()
            && let Some(m) = meas
        {
            *v = (m.states.0 + m.states.1) / 2.0;
        }
    });
}

/// The software trigger as the window has it.
pub(super) struct State {
    /// The Software tab of the Trigger card is open.
    pub(super) tab: bool,
    /// Keep only the captures the software trigger matches.
    pub(super) on: bool,
    /// The next drag over the screen makes a zone of the software trigger, and
    /// what the trace is to do with it.
    pub(super) drawing_zone: bool,
    pub(super) zone_pass: bool,
}

impl Default for State {
    fn default() -> Self {
        State { tab: false, on: false, drawing_zone: false, zone_pass: true }
    }
}

impl OscApp {
    /// Whether the software trigger is choosing the captures: auto set and a sweep
    /// need every one of them.
    fn soft_wanted(&self) -> Option<Condition> {
        let busy = self.auto.is_some()
            || self.selftest.running.is_some()
            || self.bode.running.is_some()
            || self.opened.is_some();
        (self.soft.on && !busy).then(|| self.soft_condition())
    }

    /// The condition with the decoder as the side panel has it now.
    pub(super) fn soft_condition(&self) -> Condition {
        Condition { decoding: self.decoding(), ..self.s.soft.clone() }
    }

    /// The decoder as the side panel has it now.
    pub(super) fn decoding(&self) -> Decoding {
        let s = &self.s;
        Decoding {
            protocol: s.protocol,
            uart: s.uart,
            kline: s.kline,
            smartcard: s.smartcard,
            usb: s.usb,
            ps2: s.ps2,
            wiegand: s.wiegand,
            infrared: s.infrared,
            magstripe: s.magstripe,
            i2c: s.i2c,
            spi: s.spi,
            can: s.can,
            lin: s.lin,
            onewire: s.onewire,
            quadrature: s.quadrature,
            logic: s.logic,
        }
    }

    /// Tell the capture thread what to look for.
    pub(super) fn sync_soft(&mut self) {
        let wanted = self.soft_wanted();
        if self.core().soft_trigger().read().condition != wanted {
            self.core().send(Command::SoftTrigger(wanted));
        }
    }

    /// An area dragged on the screen for the zone trigger.
    pub(super) fn add_trigger_zone(&mut self, time: [f64; 2], level: [f64; 2]) {
        let order = |[a, b]: [f64; 2]| [a.min(b), a.max(b)];
        let area = Zone { channel: self.s.soft.channel, time: order(time), level: order(level) };
        if self.s.soft.zones.len() < MAX_ZONES {
            self.s.soft.zones.push(TrigZone { area, pass: self.soft.zone_pass });
        }
        self.soft.drawing_zone = false;
    }

    /// The zone trigger's areas on the screen: solid to pass through, crossed to stay
    /// clear of.
    pub(super) fn draw_trigger_zones(
        &self,
        painter: &egui::Painter,
        here: [bool; MAX_CHANNELS],
        t_to_x: &dyn Fn(f64) -> f32,
        v_to_y: &dyn Fn(usize, f64) -> f32,
    ) {
        if self.s.soft.kind != Kind::Zone || !(self.soft.tab || self.soft.on) {
            return;
        }
        let pal = self.screen_pal();
        for z in self.s.soft.zones.iter().filter(|z| here[z.area.channel] && self.st().ch[z.area.channel].on) {
            let a = z.area;
            let area = Rect::from_two_pos(
                pos2(t_to_x(a.time[0]), v_to_y(a.channel.index(), a.level[0])),
                pos2(t_to_x(a.time[1]), v_to_y(a.channel.index(), a.level[1])),
            );
            let line = Stroke::new(1.0, pal.trigger);
            if z.pass {
                painter.rect_filled(area, 0.0, pal.trigger.gamma_multiply(0.22));
            } else {
                painter.line_segment([area.left_top(), area.right_bottom()], line);
                painter.line_segment([area.left_bottom(), area.right_top()], line);
            }
            painter.rect_stroke(area, 0.0, line, StrokeKind::Inside);
            let name = format!("CH{}", a.channel.index() + 1);
            painter.text(area.left_top() + vec2(3.0, 2.0), Align2::LEFT_TOP, name, FontId::monospace(11.0), pal.text);
        }
    }

    /// What the software trigger finds in the capture on screen.
    pub(super) fn soft_spans(&self) -> Vec<softtrig::Span> {
        let Some(f) = self.frame.as_ref().filter(|f| self.soft.on && !f.rolling) else { return Vec::new() };
        let (left, right) = (self.st().t_left(), self.st().t_right());
        softtrig::find(f, &self.soft_condition(), left, right).unwrap_or_default()
    }

    /// How the software trigger is doing, in a line.
    fn soft_counts(&self) -> String {
        let soft = self.core().soft_trigger().read();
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
            line(ui, tr("Next zone"), |ui| {
                ui.selectable_value(&mut self.soft.zone_pass, true, tr("Pass through"));
                ui.selectable_value(&mut self.soft.zone_pass, false, tr("Stay clear"));
            });
        }
        if c.kind != Kind::Pattern {
            line(ui, tr("Channel"), |ui| {
                for ch in 0..self.s.settings.channels() {
                    let name = RichText::new(format!("CH{}", ch + 1)).color(colours.ch(ch));
                    let on = self.s.settings.ch[ch].on;
                    if ui.add_enabled(on, egui::Button::selectable(c.channel == Chan::of(ch), name)).clicked() {
                        c.channel = Chan::of(ch);
                    }
                }
            });
        }
        match c.kind {
            Kind::Protocol => {}
            Kind::Zone => {
                let room = c.zones.len() < MAX_ZONES;
                let button =
                    ui.add_enabled(room, egui::Button::new(tr("Draw a zone")).selected(self.soft.drawing_zone));
                if button.on_hover_text(tr("Then drag over the screen")).clicked() {
                    self.soft.drawing_zone = !self.soft.drawing_zone;
                    self.drawing_zone = false;
                }
                let mut remove = None;
                for (i, z) in c.zones.iter().enumerate() {
                    let a = z.area;
                    let unit = st.ch[a.channel].unit();
                    line(
                        ui,
                        RichText::new(format!("CH{}", a.channel.index() + 1)).color(colours.ch(a.channel.index())),
                        |ui| {
                            let does = if z.pass { tr("through") } else { tr("clear of") };
                            let [t0, t1] = a.time.map(|t| fmt_si(t, "s"));
                            let [v0, v1] = a.level.map(|v| fmt_unit(v, unit));
                            if ui.small_button("×").on_hover_text(tr("Remove this zone")).clicked() {
                                remove = Some(i);
                            }
                            let text = format!("{does}\n{t0} to {t1}\n{v0} to {v1}");
                            ui.label(RichText::new(text).small());
                        },
                    );
                }
                if let Some(i) = remove {
                    c.zones.remove(i);
                }
                return;
            }
            Kind::Runt => {
                line(ui, tr("Pulse"), |ui| {
                    ui.selectable_value(&mut c.rising, true, tr("Positive"));
                    ui.selectable_value(&mut c.rising, false, tr("Negative"));
                });
            }
            Kind::Window => {
                line(ui, tr("When it"), |ui| {
                    ui.selectable_value(&mut c.enters, false, tr("Leaves"));
                    ui.selectable_value(&mut c.enters, true, tr("Enters"));
                });
            }
            Kind::Timeout => {
                line(ui, tr("Stays"), |ui| {
                    ui.selectable_value(&mut c.quiet, Quiet::Either, tr("Without an edge"));
                    ui.selectable_value(&mut c.quiet, Quiet::High, tr("High"));
                    ui.selectable_value(&mut c.quiet, Quiet::Low, tr("Low"));
                });
                line(ui, tr("Longer than"), |ui| {
                    ui_kit::value_box(ui, BOX, time_value(&mut c.time, TIMES));
                });
                let n = c.channel;
                level_row(ui, tr("Level"), &mut c.levels[n], st.ch[n], meas[n]);
                return;
            }
            Kind::Pattern => {
                for n in 0..st.channels() {
                    line(ui, RichText::new(format!("CH{}", n + 1)).color(colours.ch(n)), |ui| {
                        ui.selectable_value(&mut c.pattern[n], Want::Any, tr("Any"));
                        ui.selectable_value(&mut c.pattern[n], Want::High, tr("High"));
                        ui.selectable_value(&mut c.pattern[n], Want::Low, tr("Low"));
                    });
                    if c.pattern[n] != Want::Any {
                        level_row(ui, tr("  level"), &mut c.levels[n], st.ch[n], meas[n]);
                    }
                }
                line(ui, tr("Lasting"), |ui| {
                    ui.selectable_value(&mut c.lasts, Lasts::Any, tr("Any time"));
                    ui.selectable_value(&mut c.lasts, Lasts::Longer, tr("Longer"));
                    ui.selectable_value(&mut c.lasts, Lasts::Shorter, tr("Shorter"));
                });
                if c.lasts != Lasts::Any {
                    ui_kit::value_box(ui, BOX, time_value(&mut c.time, TIMES));
                }
                return;
            }
        }
        let source = st.ch[c.channel];
        let (vd, unit) = (source.vdiv(), source.unit());
        line(ui, tr("Levels"), |ui| {
            ui_kit::value_box(ui, BOX, level(&mut c.low, vd, unit)).on_hover_text(tr("The lower level"));
            ui.label(tr("to"));
            ui_kit::value_box(ui, BOX, level(&mut c.high, vd, unit)).on_hover_text(tr("The upper level"));
        });
        let hint = tr("A quarter and three quarters of the way from the low to the high level of the signal on screen");
        if ui.button(tr("From signal")).on_hover_text(hint).clicked()
            && let Some(m) = meas[c.channel]
        {
            let (low, high) = m.states;
            c.low = low + 0.25 * (high - low);
            c.high = low + 0.75 * (high - low);
        }
    }

    /// What the protocol trigger looks for. The decoder itself is set up in the
    /// side panel.
    fn protocol_rows(&mut self, ui: &mut Ui) {
        line(ui, tr("Decoder"), |ui| self.decoder_in_use(ui));
        self.s.soft.decoding.protocol = self.s.protocol;
        let field = self.s.soft.field_in_use();
        line(ui, tr("Field"), |ui| {
            for &f in Field::of(self.s.protocol) {
                if ui.selectable_label(field == f, tr(f.label())).clicked() {
                    self.s.soft.field = f;
                }
            }
        });
        line(ui, tr("Value (hex)"), |ui| {
            ui.add(egui::DragValue::new(&mut self.s.soft.value).range(0..=0x1FFF_FFFF).hexadecimal(2, false, true));
        });
        if self.s.protocol == Protocol::I2c && field == Field::Address {
            line(ui, tr("Direction"), |ui| {
                let read = &mut self.s.soft.read;
                ui.selectable_value(read, None, tr("Either"));
                ui.selectable_value(read, Some(false), tr("Write"));
                ui.selectable_value(read, Some(true), tr("Read"));
            });
        }
    }

    /// The counts move also while nothing is kept.
    pub(super) fn soft_repaint(&self, ctx: &egui::Context) {
        if self.soft.tab && self.soft.on && self.st().running {
            ctx.request_repaint_after(std::time::Duration::from_millis(300));
        }
    }

    /// The Software tab of the Trigger card. It shows the scope's own trigger too,
    /// whose captures it picks from.
    pub(super) fn software_trigger(&mut self, ui: &mut Ui) {
        let pal = self.ui_pal();
        let small = |text: String| RichText::new(text).size(12.0).color(pal.ink2);
        let st = self.st();
        let source = if st.trigger.external || st.alternating() {
            String::new()
        } else {
            format!("CH{} ", st.trigger.source.index() + 1)
        };
        let scope = fill(tr("Scope trigger: {}"), &[&format!("{source}{}", trigger_text(st))]);
        ui.add(egui::Label::new(small(scope)).truncate());
        self.trigger_mode(ui);
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            if ui_kit::toggle(ui, pal, &mut self.soft.on).changed() && self.soft.on {
                self.s.settings.running = true;
            }
            ui.label(tr("Keep only the captures that match"));
        });
        line(ui, tr("Look for"), |ui| {
            let name = |k: &Kind| tr(k.label()).to_string();
            let hint = |k: &Kind| tr(k.hint());
            ui_kit::pick_hints(ui, "soft_kind", 180.0, &mut self.s.soft.kind, &Kind::ALL, name, hint);
        });
        self.soft_rows(ui);
        let units = std::array::from_fn(|c| self.s.settings.ch[c].unit());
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
            ui.label(RichText::new(longer).color(pal.overload));
        } else if c.kind == Kind::Timeout && !self.s.settings.roll() {
            let hint = tr("At this timebase a stop is seen only when a capture holds it. From 500 ms/div on \
                        (roll mode) the signal is watched without gaps.");
            ui.label(small(hint.into()));
        }
        if self.soft.on {
            ui.label(RichText::new(self.soft_counts()).monospace().size(12.0));
        }
        ui.label(small(tr(FEWER).into()));
        if self.s.soft.kind == Kind::Zone && self.s.settings.roll() {
            let none = tr("No zones in roll mode: a moving trace has no trigger point to measure them from.");
            ui.label(RichText::new(none).color(pal.overload));
        }
        if self.s.settings.trigger.mode != TrigMode::Auto && !self.s.settings.roll() {
            let narrowed = tr("In Normal and Single mode only captures the scope's own trigger fired on are looked \
                            at. Choose Auto to look at all.");
            ui.label(small(narrowed.into()));
        }
    }
}
