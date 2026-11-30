//! The frequency counter window.

use super::*;
use crate::counter::{self, Counter};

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
            v.problem = Some("Roll mode: choose a faster timebase.");
            return;
        }
        for f in new_captures(&self.shared, &newest, &mut v.seen) {
            let Some((_, d)) = f.on_screen(c) else {
                v.problem = Some("The channel is off.");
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
        let mut open = true;
        let warning = self.ui_pal().overload;
        let colours = self.ui_colours();
        tool_window("Frequency counter").default_pos([520.0, 90.0]).open(&mut open).default_size([360.0, 220.0]).show(
            ctx,
            |ui| {
                let v = &mut self.counter;
                ui.horizontal(|ui| {
                    for c in 0..2 {
                        let name = self.s.settings.channel_label(c);
                        ui.selectable_value(&mut v.channel, c, RichText::new(name).color(colours.ch(c)));
                    }
                    ui.separator();
                    ui.label("Gate");
                    for g in GATES {
                        ui.selectable_value(&mut v.gate, g, fmt_knob(g, "s"));
                    }
                });
                let total = v.counter.total();
                let main = total.map_or("--".into(), |t| counter::text(t.hz, t.sigma));
                ui.label(RichText::new(main).monospace().size(28.0));
                match total {
                    Some(t) => ui.label(format!(
                        "± {}   from {} periods in {} captures",
                        fmt_si(t.sigma, "Hz"),
                        t.periods,
                        t.captures
                    )),
                    None => ui.label(""),
                };
                if let Some(why) = v.problem {
                    ui.label(RichText::new(why).color(warning));
                }
                if ui.button("Reset").clicked() {
                    v.counter.clear();
                }
                ui.label(
                    RichText::new(
                        "More periods on screen and a longer gate give finer readings. ± is the scatter of the \
                         edges; the accuracy is that of the scope's clock. A signal faster than half the sample \
                         rate reads wrong.",
                    )
                    .weak()
                    .small(),
                );
            },
        );
        self.show_counter = open;
    }
}
