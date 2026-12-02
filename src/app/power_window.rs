//! The power window: ripple, mains harmonics, and real and apparent power of the
//! capture on screen.

use super::tool_window::contents;
use super::*;
use crate::lang::tr;
use crate::power::{self, Harmonics};

#[derive(Default)]
pub(super) struct PowerView {
    /// The channel whose harmonics are shown.
    channel: usize,
    fundamental: Fundamental,
    typed: f64,
}

#[derive(Default, Clone, Copy, PartialEq)]
enum Fundamental {
    /// Looked for between 45 and 65 Hz.
    #[default]
    Mains,
    Typed,
}

#[cfg(test)]
impl PowerView {
    pub(super) fn use_typed(&mut self, hz: f64) {
        (self.fundamental, self.typed) = (Fundamental::Typed, hz);
    }
}

/// The harmonics as CSV.
fn harmonics_csv(h: &Harmonics, unit: &str) -> String {
    use std::fmt::Write;
    let mut out = format!("harmonic,frequency_Hz,rms_{unit},percent_of_fundamental\n");
    for x in &h.list {
        let hz = x.number as f64 * h.fundamental_hz;
        let _ = writeln!(out, "{},{hz:.4},{:.9e},{:.4}", x.number, x.rms, 100.0 * x.rms / h.list[0].rms);
    }
    out
}

impl OscApp {
    pub(super) fn power_window(&mut self, ctx: &egui::Context) {
        if !self.show_power {
            return;
        }
        tool_window("Power").default_pos([620.0, 50.0]).default_size([480.0, 520.0]).show(
            self,
            ctx,
            |app| &mut app.show_power,
            Self::power_body,
        );
    }

    fn power_body(&mut self, ui: &mut Ui) {
        let mut save = None;
        let warning = self.ui_pal().overload;
        let ui_colours = self.ui_colours();
        let pal = self.screen_pal();
        let colours = self.screen_colours();
        let frame = self.frame.clone();
        contents(ui, |ui| {
            let Some(f) = frame else {
                ui.label(tr("Waiting for a capture."));
                return;
            };
            let st = f.settings;
            let v = &mut self.power;
            // The channel's samples on screen, unless it is off.
            let shown = [0, 1].map(|c| f.on_screen(c).map(|(_, d)| d));
            let (from, to) = (st.t_left(), st.t_right());
            let overloaded = [0, 1].map(|c| analysis::overloaded(&f, c, from, to));
            if overloaded.contains(&true) {
                ui.label(RichText::new(tr("Overloaded: these readings are wrong.")).color(warning));
            }
            ui.label(RichText::new(tr("Ripple")).semibold());
            egui::Grid::new("ripple").num_columns(4).spacing([16.0, 2.0]).show(ui, |ui| {
                for title in ["", tr("Mean"), tr("AC RMS"), tr("Peak to peak")] {
                    ui.label(RichText::new(title).weak());
                }
                ui.end_row();
                for c in 0..2 {
                    let Some(r) = shown[c].and_then(power::ripple) else { continue };
                    ui.label(RichText::new(st.channel_label(c)).color(ui_colours.ch(c)));
                    for value in [r.mean, r.ac_rms, r.peak_to_peak] {
                        ui.monospace(fmt_si(value, st.ch[c].unit()));
                    }
                    ui.end_row();
                }
            });
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Fundamental"));
                ui.selectable_value(&mut v.fundamental, Fundamental::Mains, tr("Mains"))
                    .on_hover_text(tr("Looked for between 45 and 65 Hz"));
                if ui.selectable_value(&mut v.fundamental, Fundamental::Typed, tr("Typed")).clicked() && v.typed <= 0.0
                {
                    v.typed = 50.0;
                }
                if v.fundamental == Fundamental::Typed {
                    ui.add(egui::DragValue::new(&mut v.typed).speed(0.1).range(0.1..=1e6).suffix(" Hz"));
                }
            });
            // Both channels share the frequency: that of the voltage, where there is one.
            let reference = if st.ch[0].current && !st.ch[1].current { 1 } else { 0 };
            let hz = match v.fundamental {
                Fundamental::Typed => Some(v.typed),
                Fundamental::Mains => [reference, 1 - reference]
                    .iter()
                    .find_map(|&c| shown[c].and_then(|d| power::mains_frequency(d, f.dt))),
            };

            ui.label(RichText::new(tr("Real and apparent power")).semibold());
            let pair = match (st.ch[0].current, st.ch[1].current) {
                (false, true) => Some((0, 1)),
                (true, false) => Some((1, 0)),
                _ => None,
            };
            match pair {
                _ if st.alternating() => {
                    ui.label(tr("Alternating channels were not captured at the same time."));
                }
                None => {
                    ui.label(tr(
                        "Needs the voltage on one channel and the current on the other: set that channel to show \
                         Amps and give its shunt's or probe's sensitivity.",
                    ));
                }
                Some((u, i)) => {
                    let found = shown[u].zip(shown[i]).and_then(|(u, i)| power::power(u, i, f.dt, hz));
                    match found {
                        None => {
                            ui.label(tr("Both channels have to be on."));
                        }
                        Some(p) => {
                            egui::Grid::new("power").num_columns(4).spacing([16.0, 2.0]).show(ui, |ui| {
                                let ratio = |v: Option<f64>| v.map_or("--".into(), |v| format!("{v:.3}"));
                                let items = [
                                    (tr("Real"), fmt_si(p.real, "W")),
                                    (tr("Apparent"), fmt_si(p.apparent, "VA")),
                                    (tr("Reactive"), fmt_si(p.reactive, "var")),
                                    (tr("Power factor"), ratio(p.factor)),
                                    (tr("Voltage RMS"), fmt_si(p.volts_rms, "V")),
                                    (tr("Current RMS"), fmt_si(p.amps_rms, "A")),
                                    (tr("Cos φ of fundamentals"), ratio(p.displacement)),
                                ];
                                for (k, (name, value)) in items.into_iter().enumerate() {
                                    ui.label(RichText::new(name).weak());
                                    ui.monospace(value);
                                    if k % 2 == 1 {
                                        ui.end_row();
                                    }
                                }
                            });
                            if !p.whole {
                                ui.label(
                                    RichText::new(tr("Over the whole screen: no whole periods of the fundamental."))
                                        .weak()
                                        .small(),
                                );
                            }
                        }
                    }
                }
            }
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(RichText::new(tr("Harmonics")).semibold());
                for c in 0..2 {
                    ui.selectable_value(&mut v.channel, c, st.channel_label(c));
                }
            });
            let c = v.channel.min(1);
            let found = hz.zip(shown[c]).and_then(|(hz, d)| power::harmonics(d, f.dt, hz));
            let Some(h) = found else {
                ui.label(tr("No fundamental: show at least one period, better ten (20 ms/div for the mains), of a \
                     signal that has it."));
                return;
            };
            let unit = st.ch[c].unit();
            ui.monospace(format!(
                "{}   fundamental {} RMS   THD {:.2} %   {} periods",
                fmt_si(h.fundamental_hz, "Hz"),
                fmt_si(h.list[0].rms, unit),
                100.0 * h.thd,
                h.periods
            ));
            // Bars from the second harmonic, against the largest of them.
            let most = h.list.iter().skip(1).map(|x| x.rms).fold(h.list[0].rms * 0.01, f64::max);
            let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 90.0), Sense::hover());
            let p = ui.painter_at(rect);
            p.rect_filled(rect, 3.0, pal.background);
            let width = rect.width() / h.list.len().max(2) as f32;
            for (k, x) in h.list.iter().enumerate().skip(1) {
                let height = (rect.height() - 4.0) * (x.rms / most) as f32;
                let left = rect.left() + k as f32 * width;
                let bar = Rect::from_min_max(
                    pos2(left + 0.5, rect.bottom() - height),
                    pos2(left + width - 0.5, rect.bottom()),
                );
                p.rect_filled(bar, 0.0, colours.ch(c));
            }
            let font = FontId::monospace(10.0);
            let scale = format!("{:.1} % of the fundamental", 100.0 * most / h.list[0].rms);
            p.text(rect.left_top() + vec2(4.0, 2.0), Align2::LEFT_TOP, scale, font, pal.label);
            if let Some(at) = resp.hover_pos() {
                let k = (((at.x - rect.left()) / width) as usize).min(h.list.len() - 1);
                let x = h.list[k];
                resp.on_hover_text_at_pointer(format!(
                    "harmonic {}: {}  {:.2} %",
                    x.number,
                    fmt_si(x.rms, unit),
                    100.0 * x.rms / h.list[0].rms
                ));
            }
            if ui.button(tr("Save harmonics…")).clicked() {
                save = Some(harmonics_csv(&h, unit));
            }
            egui::ScrollArea::vertical().auto_shrink([false, true]).show(ui, |ui| {
                egui::Grid::new("harmonics").num_columns(4).striped(true).spacing([16.0, 2.0]).show(ui, |ui| {
                    for x in &h.list {
                        ui.monospace(x.number.to_string());
                        ui.monospace(fmt_si(x.number as f64 * h.fundamental_hz, "Hz"));
                        ui.monospace(fmt_si(x.rms, unit));
                        ui.monospace(format!("{:.2} %", 100.0 * x.rms / h.list[0].rms));
                        ui.end_row();
                    }
                });
            });
        });
        if let Some(text) = save {
            self.save_text(text, "harmonics.csv");
        }
    }
}
