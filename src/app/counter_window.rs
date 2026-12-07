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
    pub(super) counted: Counted,
}

impl Default for CounterView {
    fn default() -> Self {
        CounterView { channel: 0, gate: 1.0, counted: Counted::default() }
    }
}

/// The counter of one channel over the captures, as the counter window and the views
/// that show a frequency keep it.
#[derive(Default)]
pub(super) struct Counted {
    pub(super) counter: Counter,
    /// What the readings belong to, and the newest capture taken in.
    made_with: Option<(analysis::Comparable, usize, u64)>,
    seen: u64,
    problem: Option<&'static str>,
}

impl Counted {
    /// Count the captures not counted yet, of channel `c` over `gate` seconds.
    pub(super) fn collect(&mut self, core: &Core, newest: Option<&Arc<Frame>>, c: usize, gate: f64) {
        let Some(newest) = newest else { return };
        let with = (analysis::comparable(newest), c, gate.to_bits());
        if self.made_with != Some(with) {
            self.made_with = Some(with);
            self.counter.clear();
            self.seen = 0;
        }
        if newest.rolling {
            self.problem = Some(tr("Roll mode: choose a faster timebase."));
            return;
        }
        for f in new_captures(core, newest, &mut self.seen) {
            let Some((_, d)) = f.on_screen(c) else {
                self.problem = Some(tr("The channel is off."));
                continue;
            };
            match counter::count(d, f.dt, analysis::min_swing(&f.settings, c)) {
                Ok(r) => {
                    self.problem = None;
                    self.counter.add(f.time, r, gate);
                }
                Err(why) => {
                    self.problem = Some(why);
                    self.counter.clear();
                }
            }
        }
    }

    /// Nothing kept while nothing shows it.
    pub(super) fn forget(&mut self) {
        self.made_with = None;
    }

    /// The frequency in a line: the count and its scatter, or why there is none.
    pub(super) fn line(&self) -> String {
        match self.counter.total() {
            Some(t) => format!("{}  ± {}", counter::text(t.hz, t.sigma), fmt_steady(t.sigma, "Hz").trim_start()),
            None => self.problem.unwrap_or("--").to_string(),
        }
    }
}

/// The gate of the counter lines in other views.
pub(super) const VIEW_GATE: f64 = 1.0;

impl OscApp {
    /// Count the captures not counted yet.
    fn collect_counter(&mut self) {
        let v = &mut self.counter;
        v.counted.collect(self.core.core(), self.frame.as_ref(), v.channel, v.gate);
    }

    pub(super) fn counter_window(&mut self, ctx: &egui::Context) {
        if !self.show_counter {
            // Nothing is kept for a closed window.
            self.counter.counted.forget();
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
            let c = &mut v.counted;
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
                let total = c.counter.total();
                // The unit stays where it is when the number of decimals changes.
                let main = total.map_or("--".into(), |t| {
                    let text = counter::text(t.hz, t.sigma);
                    let (number, unit) = text.rsplit_once(' ').unwrap_or((&text, ""));
                    format!("{number:<11} {unit}")
                });
                ui.label(RichText::new(main).monospace().size(28.0));
                match total {
                    Some(t) => ui.monospace(format!(
                        "± {}\nfrom {} periods in {} captures",
                        fmt_steady(t.sigma, "Hz"),
                        t.periods,
                        t.captures
                    )),
                    None => ui.label(""),
                };
                if let Some(why) = c.problem {
                    ui.label(RichText::new(why).color(pal.overload));
                }
                if ui.button(tr("Reset")).clicked() {
                    c.counter.clear();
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
