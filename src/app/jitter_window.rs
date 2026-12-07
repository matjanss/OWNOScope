//! The jitter window: the timing of one signal's edges over captures.

use super::controls::channel_options;
use super::counter_window::{Counted, VIEW_GATE};
use super::tool_window::contents;
use super::trend::histogram_chart;
use super::*;
use crate::jitter::{Jitter, Quantity};
use crate::lang::tr;
use crate::settings::Slope;

pub(super) struct JitterView {
    channel: usize,
    slope: Slope,
    /// Whose histogram is shown.
    shown: Quantity,
    jitter: Jitter,
    seen: u64,
    made_with: Option<(analysis::Comparable, usize, Slope)>,
    problem: Option<&'static str>,
    /// The channel's frequency, counted over the same captures.
    counted: Counted,
}

impl Default for JitterView {
    fn default() -> Self {
        JitterView {
            channel: 0,
            slope: Slope::Rising,
            shown: Quantity::Period,
            jitter: Jitter::default(),
            seen: 0,
            made_with: None,
            problem: None,
            counted: Counted::default(),
        }
    }
}

impl JitterView {
    fn restart(&mut self) {
        self.jitter = Jitter::default();
        self.seen = 0;
        self.problem = None;
    }

    #[cfg(test)]
    pub(super) fn captures(&self) -> u32 {
        self.jitter.captures
    }
}

impl OscApp {
    fn collect_jitter(&mut self) {
        let Some(newest) = self.frame.clone() else { return };
        let v = &mut self.jitter;
        let c = v.channel.min(1);
        let with = (analysis::comparable(&newest), c, v.slope);
        if v.made_with.as_ref() != Some(&with) {
            v.made_with = Some(with);
            v.restart();
        }
        self.jitter.counted.collect(self.core.core(), Some(&newest), c, VIEW_GATE);
        for f in new_captures(self.core.core(), &newest, &mut self.jitter.seen) {
            let v = &mut self.jitter;
            v.problem = match f.on_screen(c) {
                Some((t0, d)) => v.jitter.add(d, t0, f.dt, v.slope, analysis::min_swing(&f.settings, c)).err(),
                None => Some(tr("the channel is off")),
            };
        }
    }

    pub(super) fn jitter_window(&mut self, ctx: &egui::Context) {
        if !self.show_jitter {
            self.jitter.restart();
            self.jitter.made_with = None;
            self.jitter.counted.forget();
            return;
        }
        self.collect_jitter();
        tool_window("Jitter").default_pos([600.0, 80.0]).default_size([520.0, 500.0]).show(
            self,
            ctx,
            |app| &mut app.show_jitter,
            Self::jitter_body,
        );
    }

    fn jitter_body(&mut self, ui: &mut Ui) {
        let mut save = None;
        let pal = self.screen_pal();
        let ui_pal = self.ui_pal();
        let warning = ui_pal.overload;
        let colours = self.screen_colours();
        let channels = channel_options(&self.s.settings, self.ui_colours());
        let step = self.frame.as_ref().map_or(0.0, |f| f.dt);
        contents(ui, |ui| {
            let v = &mut self.jitter;
            ui_kit::group(ui, ui_pal, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui_kit::field(ui, ui_pal, "channel", "", |ui| {
                        ui_kit::segmented(ui, ui_pal, &mut v.channel, &channels);
                    });
                    ui_kit::field(ui, ui_pal, "slope", "", |ui| {
                        let edges = [
                            (Slope::Rising, RichText::new(tr("↑ Rising"))),
                            (Slope::Falling, RichText::new(tr("↓ Falling"))),
                        ];
                        ui_kit::segmented(ui, ui_pal, &mut v.slope, &edges);
                    });
                    if ui.button(tr("Reset")).clicked() {
                        v.restart();
                    }
                    if ui.button(tr("Save values…")).clicked() {
                        save = Some(v.jitter.to_csv());
                    }
                });
            });
            if let Some(why) = v.problem {
                ui.label(RichText::new(why).color(warning));
            }
            ui.horizontal(|ui| {
                ui_kit::name(ui, ui_pal, tr("Frequency"));
                ui.monospace(v.counted.line()).on_hover_text(tr("The frequency counter, over a gate of 1 s"));
            });
            ui_kit::group(ui, ui_pal, |ui| {
                egui::Grid::new("jitter readings").num_columns(6).striped(true).spacing([12.0, 3.0]).show(ui, |ui| {
                    for title in ["", tr("Mean"), tr("RMS jitter"), tr("Peak to peak"), tr("Lowest"), tr("Count")] {
                        ui_kit::name(ui, ui_pal, title);
                    }
                    ui.end_row();
                    for q in Quantity::ALL {
                        ui.selectable_value(&mut v.shown, q, tr(q.label()));
                        match v.jitter.summary(q) {
                            Some(s) => {
                                for value in [s.mean, s.std, s.max - s.min, s.min] {
                                    ui.monospace(fmt_steady(value, "s"));
                                }
                                ui.monospace(format!("{:>6}", s.count));
                            }
                            None => {
                                for _ in 0..5 {
                                    ui.monospace("--");
                                }
                            }
                        }
                        ui.end_row();
                    }
                });
                ui.label(
                    RichText::new(format!(
                        "{} captures. Time interval error is against a clock fitted to each capture. Edges are \
                         placed between samples {} apart: noise on a slow edge adds jitter of its own.",
                        v.jitter.captures,
                        fmt_si(step, "s")
                    ))
                    .weak()
                    .small(),
                );
            });
            let values: Vec<f64> = v.jitter.values(v.shown).collect();
            let size = vec2(ui.available_width(), (ui.available_height() - 6.0).max(80.0));
            let color = colours.ch(v.channel.min(1));
            histogram_chart(ui, pal, size, &values, color, &|v| fmt_si(v, "s"));
        });
        if let Some(text) = save {
            self.save_text(text, "jitter.csv");
        }
    }
}
