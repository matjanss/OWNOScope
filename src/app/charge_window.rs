//! The charge counter's window: the shunt, starting and stopping, the totals and the
//! curves.

use super::controls::sensitivity_box;
use super::tool_window::contents;
use super::trend::{span_text, time_chart};
use super::*;
use crate::awake::{Awake, Keep};
use crate::charge::{self, Charge, Total};
use crate::lang::{fill, tr};

/// A curve of one value against another, such as volts against the charge taken.
fn curve(
    ui: &mut Ui,
    pal: &theme::Palette,
    size: egui::Vec2,
    points: &[(f64, f64)],
    color: Color32,
    [x_unit, y_unit]: [&str; 2],
) {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 3.0, pal.background);
    let range = |of: fn(&(f64, f64)) -> f64| {
        let (a, b) = points.iter().map(of).fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
        // A value that never changes still needs room to be drawn in.
        let margin = if b > a { 0.0 } else { (b.abs() * 0.01).max(1e-12) };
        (a - margin, b + margin)
    };
    if points.is_empty() {
        return;
    }
    let ((x0, x1), (y0, y1)) = (range(|p| p.0), range(|p| p.1));
    let plot = rect.shrink2(vec2(4.0, 16.0));
    let at = |&(x, y): &(f64, f64)| {
        pos2(
            plot.left() + ((x - x0) / (x1 - x0)) as f32 * plot.width(),
            plot.bottom() - ((y - y0) / (y1 - y0)) as f32 * plot.height(),
        )
    };
    let line: Vec<Pos2> = points.iter().map(at).collect();
    if line.len() < 2 {
        p.circle_filled(line[0], 2.0, color);
    } else {
        p.line(line, Stroke::new(1.2, color));
    }
    let font = FontId::monospace(11.0);
    p.text(rect.left_top() + vec2(4.0, 2.0), Align2::LEFT_TOP, fmt_si(y1, y_unit), font.clone(), pal.label);
    p.text(rect.left_bottom() + vec2(4.0, -2.0), Align2::LEFT_BOTTOM, fmt_si(y0, y_unit), font.clone(), pal.label);
    p.text(rect.right_bottom() + vec2(-4.0, -2.0), Align2::RIGHT_BOTTOM, fmt_si(x1, x_unit), font, pal.label);
    if let Some(pointer) = resp.hover_pos() {
        let far = |q: &&(f64, f64)| (at(q).x - pointer.x).abs();
        if let Some(q) = points.iter().min_by(|a, b| far(a).total_cmp(&far(b))) {
            p.circle_filled(at(q), 3.0, pal.cursor);
            resp.on_hover_text_at_pointer(format!("{}\n{}", fmt_si(q.1, y_unit), fmt_si(q.0, x_unit)));
        }
    }
}

/// How much of the time the count saw, in words.
fn seen_text(t: &Total) -> String {
    match t.is_estimate() {
        false => fill(tr("{} counted, every sample"), &[&span_text(t.time)]),
        true => {
            let percent = format!("{:.1}", t.share() * 100.0);
            fill(tr("{} counted — an estimate, {} % of the time seen"), &[&span_text(t.time), &percent])
        }
    }
}

impl OscApp {
    pub(super) fn start_count(&mut self) {
        self.core().send(ChargeCommand::On(true));
        self.core().send(ChargeCommand::Start);
        self.charge_awake = match Awake::new(Keep::Computer) {
            Ok(a) => Some(a),
            Err(e) => {
                self.message = Some(format!("The computer may go to sleep during the count: {e}"));
                None
            }
        };
    }

    pub(super) fn stop_count(&mut self) {
        self.core().send(ChargeCommand::Stop);
        self.charge_awake = None;
    }

    pub(super) fn charge_window(&mut self, ctx: &egui::Context) {
        // Read while the window is open, for the zero, and while counting.
        let wanted = self.open.charge || self.core().charge().read().running;
        if self.core().charge_on() && !wanted {
            self.core().send(ChargeCommand::Pause);
        }
        if self.core().charge_on() != wanted {
            self.core().send(ChargeCommand::On(wanted));
        }
        if !self.open.charge {
            return;
        }
        tool_window("Charge").default_size([520.0, 560.0]).show(
            self,
            ctx,
            |app| &mut app.open.charge,
            Self::charge_body,
        );
    }

    fn charge_body(&mut self, ui: &mut Ui) {
        let ui_pal = self.ui_pal();
        let pal = self.screen_pal();
        let colours = self.screen_colours();
        let st = *self.st();
        let sleeping = self.charge_awake.as_mut().is_some_and(|a| !a.holds());
        let mut volts_per_amp = st.ch[0].volts_per_amp;
        let (mut start, mut stop, mut zero, mut clear, mut save) = (false, false, false, false, None);
        let core = self.core().clone();
        let count = core.charge().read();
        let c: &Charge = &count;
        contents(ui, |ui| {
            (start, stop, zero, clear, save) = self.charge_settings(ui, c, &mut volts_per_amp);
            charge_warnings(ui, ui_pal, c, &st, sleeping);
            if let Some(r) = c.reading() {
                let volts = r.volts.map_or(String::new(), |v| format!("   {}", fmt_steady(v, "V")));
                ui.label(RichText::new(format!("{}{volts}", fmt_steady(r.amps, "A"))).monospace());
            }
            let total = c.total();
            if total.time <= 0.0 {
                ui.label(
                    RichText::new(tr(
                        "Counts every sample at 5 ms/div and slower with the scrollback on; faster than \
                             that, an estimate from the captures.",
                    ))
                    .weak()
                    .small(),
                );
                return;
            }
            charge_counted(ui, c, &total, (pal, ui_pal), colours);
        });
        drop(count);
        if volts_per_amp != st.ch[0].volts_per_amp {
            self.s.settings.ch[0].volts_per_amp = volts_per_amp;
        }
        if start {
            self.start_count();
        }
        if stop {
            self.stop_count();
        }
        if zero {
            core.send(ChargeCommand::SetZero);
        }
        if clear {
            core.send(ChargeCommand::ClearZero);
        }
        if let Some(text) = save {
            self.save_text(text, "charge.csv");
        }
    }

    /// The shunt and the buttons. Returns which were pressed: start, stop, zero, clear
    /// zero, and the CSV to save.
    fn charge_settings(
        &self,
        ui: &mut Ui,
        c: &Charge,
        volts_per_amp: &mut f64,
    ) -> (bool, bool, bool, bool, Option<String>) {
        let ui_pal = self.ui_pal();
        let st = *self.st();
        let (mut start, mut stop, mut zero, mut clear, mut save) = (false, false, false, false, None);
        ui_kit::group(ui, ui_pal, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui_kit::field(ui, ui_pal, "shunt", tr("Shunt on CH1"), |ui| {
                    sensitivity_box(ui, 0, volts_per_amp);
                });
                ui.label(
                    RichText::new(if st.ch[1].on && !st.ch[1].current {
                        tr("CH2 reads the voltage")
                    } else {
                        tr("For energy, switch CH2 on and wire it to the voltage")
                    })
                    .weak()
                    .small(),
                );
            });
            ui.horizontal_wrapped(|ui| {
                if c.running {
                    stop = ui.button(tr("■ Stop")).clicked();
                } else {
                    start = ui.button(tr("▶ Start")).on_hover_text(tr("Begins again from zero")).clicked();
                }
                zero = ui
                    .add_enabled(c.reading().is_some(), egui::Button::new(tr("Zero")))
                    .on_hover_text(tr("With no current flowing: take what is read now off the count"))
                    .clicked();
                if let Some(offset) = c.zero() {
                    clear = ui.button(tr("Clear zero")).clicked();
                    ui.label(fill(tr("{} taken off"), &[&fmt_si(offset, "A")]));
                }
                if !c.is_empty() && ui.button(tr("Save CSV…")).clicked() {
                    save = Some(c.csv());
                }
            });
        });
        (start, stop, zero, clear, save)
    }
}

fn warn(ui: &mut Ui, ui_pal: &theme::Palette, text: &str) {
    ui.label(RichText::new(text).color(ui_pal.overload));
}

/// Why the count is not to be trusted, or is not running.
fn charge_warnings(ui: &mut Ui, ui_pal: &theme::Palette, c: &Charge, st: &Settings, sleeping: bool) {
    if !st.ch[0].on {
        warn(ui, ui_pal, tr("CH1 is off: nothing is counted."));
    }
    if !st.running {
        warn(ui, ui_pal, tr("The scope is stopped: nothing is counted."));
    }
    if charge::coupled_wrong(&st.ch[0]) {
        warn(ui, ui_pal, tr("CH1 needs DC coupling to read a current."));
    }
    if c.zero_is_stale(&st.ch[0]) {
        warn(ui, ui_pal, tr("CH1 has been set differently since Zero: take it again."));
    }
    if c.other_source {
        warn(ui, ui_pal, tr("Not counting: the signal now comes from somewhere else than the count."));
    }
    if sleeping {
        warn(ui, ui_pal, tr("The computer is not being kept awake."));
    }
}

/// The charge and energy counted, and their charts.
fn charge_counted(
    ui: &mut Ui,
    c: &Charge,
    total: &Total,
    (pal, ui_pal): (&theme::Palette, &theme::Palette),
    colours: display::Colours,
) {
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(fmt_si(total.amp_hours, "Ah")).monospace().size(ui_kit::TITLE));
        if let Some(wh) = total.watt_hours {
            ui.add_space(12.0);
            ui.label(RichText::new(fmt_si(wh, "Wh")).monospace().size(ui_kit::TITLE));
        }
    });
    ui.label(seen_text(total));
    if total.clipped {
        warn(ui, ui_pal, tr("The current went beyond the screen range: the count is too small."));
    }
    let points: Vec<_> = c.points().collect();
    if points.is_empty() {
        return;
    }
    let against: Vec<(f64, f64)> = points.iter().filter_map(|p| Some((p.amp_hours, p.volts?))).collect();
    let charts = if against.is_empty() { 2.0 } else { 3.0 };
    let height = ((ui.available_height() - charts * 24.0) / charts).clamp(70.0, 1000.0);
    let size = vec2(ui.available_width(), height);
    let times: Vec<f64> = points.iter().map(|p| p.at).collect();
    let amps: Vec<f64> = points.iter().map(|p| p.amps).collect();
    let taken: Vec<f64> = points.iter().map(|p| p.amp_hours).collect();
    ui.label(RichText::new(tr("Current")).weak().small());
    time_chart(ui, pal, size, &times, &amps, colours.ch(0), &|v| fmt_si(v, "A"));
    ui.label(RichText::new(tr("Charge counted")).weak().small());
    time_chart(ui, pal, size, &times, &taken, colours.ch(0), &|v| fmt_si(v, "Ah"));
    if !against.is_empty() {
        ui.label(RichText::new(tr("Voltage against charge")).weak().small());
        curve(ui, pal, size, &against, colours.ch(1), ["Ah", "V"]);
    }
}
