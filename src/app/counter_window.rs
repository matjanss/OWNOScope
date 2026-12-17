//! The frequency counter window.

use super::controls::channel_options;
use super::tool_window::contents;
use super::*;
use crate::counter::{self, Counter};
use crate::lang::tr;
use crate::settings::MAX_CHANNELS;

/// The gate times on offer, in seconds.
const GATES: [f64; 4] = [0.1, 1.0, 10.0, 100.0];

pub(super) struct CounterView {
    /// The channels that are counted.
    shown: [bool; MAX_CHANNELS],
    gate: f64,
    pub(super) counted: [Counted; MAX_CHANNELS],
}

impl Default for CounterView {
    fn default() -> Self {
        CounterView { shown: [true; MAX_CHANNELS], gate: 1.0, counted: Default::default() }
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
        let channels = self.s.settings.channels();
        let v = &mut self.counter;
        for (c, counted) in v.counted.iter_mut().enumerate() {
            if c < channels && v.shown[c] {
                counted.collect(self.core.core(), self.frame.as_ref(), c, v.gate);
            } else {
                counted.forget();
            }
        }
    }

    pub(super) fn counter_window(&mut self, ctx: &egui::Context) {
        if !self.open.counter {
            // Nothing is kept for a closed window.
            self.counter.counted.iter_mut().for_each(Counted::forget);
            return;
        }
        self.collect_counter();
        tool_window("Frequency counter").default_pos([520.0, 90.0]).default_size([360.0, 430.0]).show(
            self,
            ctx,
            |app| &mut app.open.counter,
            Self::counter_body,
        );
    }

    fn counter_body(&mut self, ui: &mut Ui) {
        let pal = self.ui_pal();
        let channels = channel_options(&self.s.settings, self.ui_colours());
        contents(ui, |ui| {
            let v = &mut self.counter;
            ui_kit::group(ui, pal, |ui| {
                ui_kit::field(ui, pal, "gate", tr("Gate"), |ui| {
                    let gates = GATES.map(|g| (g, RichText::new(fmt_knob(g, "s"))));
                    ui_kit::segmented(ui, pal, &mut v.gate, &gates);
                });
            });
            for (c, name) in channels {
                ui_kit::group(ui, pal, |ui| {
                    ui.horizontal(|ui| {
                        let switch = ui_kit::toggle(ui, pal, &mut v.shown[c]);
                        let label = name.text().to_string();
                        switch.widget_info(|| {
                            egui::WidgetInfo::selected(egui::Role::CheckBox, true, v.shown[c], &label)
                        });
                        ui.label(name);
                    });
                    if v.shown[c] {
                        reading(ui, pal, &v.counted[c]);
                    }
                });
            }
            if ui.button(tr("Reset")).clicked() {
                v.counted.iter_mut().for_each(|c| c.counter.clear());
            }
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

/// One channel's frequency, large, and what it was made from.
fn reading(ui: &mut Ui, pal: &theme::Palette, c: &Counted) {
    let total = c.counter.total();
    // The unit stays where it is when the number of decimals changes.
    let main = total.map_or("--".into(), |t| {
        let text = counter::text(t.hz, t.sigma);
        let (number, unit) = text.rsplit_once(' ').unwrap_or((&text, ""));
        format!("{number:<11} {unit}")
    });
    ui.label(RichText::new(main).monospace().size(24.0));
    if let Some(t) = total {
        let sigma = fmt_steady(t.sigma, "Hz");
        ui.monospace(format!("± {}, {} periods in {} captures", sigma.trim_start(), t.periods, t.captures));
    }
    if let Some(why) = c.problem {
        ui.label(RichText::new(why).color(pal.overload));
    }
}
