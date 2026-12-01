//! The jitter window: the timing of one signal's edges over captures.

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
        for f in new_captures(&self.shared, &newest, &mut self.jitter.seen) {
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
            return;
        }
        self.collect_jitter();
        tool_window("Jitter").default_pos([600.0, 80.0]).default_size([520.0, 420.0]).show(
            self,
            ctx,
            |app| &mut app.show_jitter,
            Self::jitter_body,
        );
    }

    fn jitter_body(&mut self, ui: &mut Ui) {
        let mut save = None;
        let pal = self.screen_pal();
        let warning = self.ui_pal().overload;
        let colours = self.screen_colours();
        let step = self.frame.as_ref().map_or(0.0, |f| f.dt);
        contents(ui, |ui| {
            let v = &mut self.jitter;
            ui.horizontal_wrapped(|ui| {
                for c in 0..2 {
                    ui.selectable_value(&mut v.channel, c, self.s.settings.channel_label(c));
                }
                ui.separator();
                ui.selectable_value(&mut v.slope, Slope::Rising, tr("↑ Rising"));
                ui.selectable_value(&mut v.slope, Slope::Falling, tr("↓ Falling"));
                ui.separator();
                if ui.button(tr("Reset")).clicked() {
                    v.restart();
                }
                if ui.button(tr("Save values…")).clicked() {
                    save = Some(v.jitter.to_csv());
                }
            });
            if let Some(why) = v.problem {
                ui.label(RichText::new(why).color(warning));
            }
            egui::Grid::new("jitter readings").num_columns(6).striped(true).spacing([12.0, 2.0]).show(ui, |ui| {
                for title in ["", tr("Mean"), tr("RMS jitter"), tr("Peak to peak"), tr("Lowest"), tr("Count")] {
                    ui.label(RichText::new(title).weak());
                }
                ui.end_row();
                for q in Quantity::ALL {
                    ui.selectable_value(&mut v.shown, q, tr(q.label()));
                    match v.jitter.summary(q) {
                        Some(s) => {
                            for value in [s.mean, s.std, s.max - s.min, s.min] {
                                ui.monospace(fmt_si(value, "s"));
                            }
                            ui.monospace(s.count.to_string());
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
                    "{} captures. Time interval error is against a clock fitted to each capture. Edges are placed \
                     between samples {} apart: noise on a slow edge adds jitter of its own.",
                    v.jitter.captures,
                    fmt_si(step, "s")
                ))
                .weak()
                .small(),
            );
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
