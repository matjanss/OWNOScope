//! The frequency counter window.

use super::controls::channel_options;
use super::tool_window::contents;
use super::*;
use crate::counter::{self, Counter};
use crate::lang::tr;

/// The gate times on offer, in seconds.
const GATES: [f64; 4] = [0.1, 1.0, 10.0, 100.0];

pub(super) struct CounterView {
    channel: usize,
    gate: f64,
    pub(super) counter: Counter,
    /// What the readings belong to, and the newest capture taken in.
    made_with: Option<(analysis::Comparable, usize, u64)>,
    seen: u64,
    problem: Option<&'static str>,
}

impl Default for CounterView {
    fn default() -> Self {
        CounterView { channel: 0, gate: 1.0, counter: Counter::default(), made_with: None, seen: 0, problem: None }
    }
}

impl OscApp {
    /// Count the captures not counted yet.
    fn collect_counter(&mut self) {
        let Some(newest) = self.frame.clone() else { return };
        let v = &mut self.counter;
        let c = v.channel;
        let with = (analysis::comparable(&newest), c, v.gate.to_bits());
        if v.made_with != Some(with) {
            v.made_with = Some(with);
            v.counter.clear();
            v.seen = 0;
        }
        if newest.rolling {
            v.problem = Some(tr("Roll mode: choose a faster timebase."));
            return;
        }
        for f in new_captures(&self.shared, &newest, &mut v.seen) {
            let Some((_, d)) = f.on_screen(c) else {
                v.problem = Some(tr("The channel is off."));
                continue;
            };
            match counter::count(d, f.dt, analysis::min_swing(&f.settings, c)) {
                Ok(r) => {
                    v.problem = None;
                    v.counter.add(f.time, r, v.gate);
                }
                Err(why) => {
                    v.problem = Some(why);
                    v.counter.clear();
                }
            }
        }
    }

    pub(super) fn counter_window(&mut self, ctx: &egui::Context) {
        if !self.show_counter {
            // Nothing is kept for a closed window.
            self.counter.made_with = None;
            return;
        }
        self.collect_counter();
        tool_window("Frequency counter").default_pos([520.0, 90.0]).default_size([360.0, 330.0]).show(
            self,
            ctx,
            |app| &mut app.show_counter,
            Self::counter_body,
        );
    }

    fn counter_body(&mut self, ui: &mut Ui) {
        let pal = self.ui_pal();
        let channels = channel_options(&self.s.settings, self.ui_colours());
        contents(ui, |ui| {
            let v = &mut self.counter;
            ui_kit::group(ui, pal, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui_kit::field(ui, pal, "channel", "", |ui| {
                        ui_kit::segmented(ui, pal, &mut v.channel, &channels);
                    });
                    ui_kit::field(ui, pal, "gate", tr("Gate"), |ui| {
                        let gates = GATES.map(|g| (g, RichText::new(fmt_knob(g, "s"))));
                        ui_kit::segmented(ui, pal, &mut v.gate, &gates);
                    });
                });
            });
            ui_kit::group(ui, pal, |ui| {
                let total = v.counter.total();
                // The unit stays where it is when the number of decimals changes.
                let main = total.map_or("--".into(), |t| {
                    let text = counter::text(t.hz, t.sigma);
                    let (number, unit) = text.rsplit_once(' ').unwrap_or((&text, ""));
                    format!("{number:<13} {unit}")
                });
                ui.label(RichText::new(main).monospace().size(28.0));
                match total {
                    Some(t) => ui.monospace(format!(
                        "± {}   from {:>6} periods in {:>4} captures",
                        fmt_steady(t.sigma, "Hz"),
                        t.periods,
                        t.captures
                    )),
                    None => ui.label(""),
                };
                if let Some(why) = v.problem {
                    ui.label(RichText::new(why).color(pal.overload));
                }
                if ui.button(tr("Reset")).clicked() {
                    v.counter.clear();
                }
            });
            ui.label(
                RichText::new(tr(
                    "More periods on screen and a longer gate give finer readings. ± is the scatter of the \
                         edges; the accuracy is that of the scope's clock. A signal faster than half the sample \
                         rate reads wrong.",
                ))
                .weak()
                .small(),
            );
        });
    }
}
