//! Measurement table and delay statistics below the screen.

use super::*;
use crate::lang::{fill, tr};

impl OscApp {
    fn metric_menu(&mut self, ui: &mut Ui) {
        // Stay open while ticking several boxes.
        egui::containers::menu::MenuButton::new(tr("Measurements"))
            .config(
                egui::containers::menu::MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside),
            )
            .ui(ui, |ui| {
                for m in Metric::ALL {
                    let mut on = self.s.metrics.contains(&m);
                    if ui.checkbox(&mut on, tr(m.label())).changed() {
                        // Keep the table in the fixed order.
                        self.s.metrics = Metric::ALL
                            .into_iter()
                            .filter(|&x| if x == m { on } else { self.s.metrics.contains(&x) })
                            .collect();
                    }
                }
                ui.separator();
                if ui.button(tr("Standard set")).clicked() {
                    self.s.metrics = Metric::defaults();
                }
            });
    }

    fn measurement_table(&self, ui: &mut Ui) {
        let colours = self.ui_colours();
        let columns = self.s.metrics.len() + 1;
        egui::Grid::new("meas").num_columns(columns).striped(true).spacing([18.0, 3.0]).show(ui, |ui| {
            ui.label("");
            for m in &self.s.metrics {
                ui.label(RichText::new(tr(m.label())).weak());
            }
            ui.end_row();
            for c in 0..2 {
                let on = self.st().ch[c].on;
                self.reading_rows(
                    ui,
                    RichText::new(self.st().channel_label(c)).color(colours.ch(c)),
                    self.analysis.meas[c].filter(|_| on),
                    self.analysis.clipped[c],
                    on.then_some(&self.meas_stats[c]),
                    // The unit the readings were calculated in.
                    self.frame.as_ref().map_or("V", |f| f.settings.ch[c].unit()),
                );
            }
            if let Some(m) = self.frame.as_ref().and_then(|f| analysis::math_trace(self.s.math, f)) {
                self.reading_rows(
                    ui,
                    RichText::new(tr("Math")).color(colours.math()),
                    self.analysis.math,
                    self.analysis.math_clipped,
                    Some(&self.math_stats),
                    m.unit,
                );
            }
        });
    }

    /// The table rows of one trace: its readings and, if wanted, their statistics.
    fn reading_rows(
        &self,
        ui: &mut Ui,
        name: RichText,
        meas: Option<measure::ChanMeas>,
        clipped: bool,
        stats: Option<&[Stats; Metric::ALL.len()]>,
        unit: &str,
    ) {
        ui.label(name.semibold());
        for &metric in &self.s.metrics {
            match meas.and_then(|m| metric.value(&m)) {
                Some(v) => {
                    // Clipped readings are shown in red with a warning.
                    let t = RichText::new(metric.format_in(v, unit)).monospace();
                    let wrong = clipped || metric.uses_both_channels() && self.analysis.clipped.contains(&true);
                    ui.label(if wrong { t.color(self.ui_pal().overload) } else { t });
                }
                None => {
                    ui.label(RichText::new("--").weak());
                }
            }
        }
        ui.end_row();
        let Some(stats) = stats.filter(|_| self.s.statistics) else { return };
        type Pick = fn(&Stats) -> f64;
        let rows: [(&str, Pick); 4] =
            [(tr("mean"), Stats::mean), (tr("min"), |s| s.min), (tr("max"), |s| s.max), ("σ", Stats::std)];
        for (name, pick) in rows {
            ui.label(RichText::new(name).weak().small());
            for &metric in &self.s.metrics {
                let stats = &stats[metric as usize];
                let text = if stats.n == 0 { "--".into() } else { metric.format_in(pick(stats), unit) };
                ui.label(RichText::new(text).monospace().weak());
            }
            ui.end_row();
        }
    }

    pub(super) fn bottom_panel(&mut self, ui: &mut Ui) {
        ui.add_space(4.0);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                self.metric_menu(ui);
                ui.checkbox(&mut self.s.statistics, tr("Statistics"))
                    .on_hover_text(tr("Mean, extremes and spread of every reading over the triggered captures"));
                ui.toggle_value(&mut self.show_trend, tr("Trend"))
                    .on_hover_text(tr("A chart and histogram of one reading over the triggered captures"));
                if let Some((a, b)) = self.gate() {
                    ui.label(RichText::new(tr("Between cursors")).color(self.ui_pal().overload).small()).on_hover_text(
                        fill(tr("Readings use only {} to {} (Math & cursors)"), &[&fmt_si(a, "s"), &fmt_si(b, "s")]),
                    );
                }
            });
            ui.add_space(8.0);
            egui::ScrollArea::horizontal()
                .id_salt("meas_scroll")
                .auto_shrink([false, true])
                .show(ui, |ui| self.measurement_table(ui));
        });
        if !self.s.delay_shown {
            return;
        }
        ui.separator();
        // Wrapped: a wider panel would be drawn across the side panel.
        ui.horizontal_wrapped(|ui| {
            let d = self.s.delay;
            ui.label(
                RichText::new(fill(
                    tr("Delay CH{}{} → CH{}{}"),
                    &[&(d.from_ch + 1), &d.from_slope.symbol(), &(d.to_ch + 1), &d.to_slope.symbol()],
                ))
                .semibold(),
            );
            let now = self.analysis.delay.map_or("--".into(), |h| fmt_si(h.delay(), "s"));
            let trusted = self.analysis.delay.is_none() || self.analysis.delay_is_valid(&d);
            let color = if trusted { ui.visuals().strong_text_color() } else { self.ui_pal().overload };
            ui.label(RichText::new(now).monospace().size(18.0).color(color)).on_hover_text(if trusted {
                ""
            } else {
                tr("Overload: not counted in the statistics")
            });
            ui.separator();
            let s = &self.stats;
            if s.n > 0 {
                ui.label(
                    RichText::new(fill(
                        tr("mean {}   min {}   max {}   σ {}   n = {}"),
                        &[
                            &fmt_si(s.mean(), "s"),
                            &fmt_si(s.min, "s"),
                            &fmt_si(s.max, "s"),
                            &fmt_si(s.std(), "s"),
                            &s.n,
                        ],
                    ))
                    .monospace(),
                );
            } else {
                ui.label(RichText::new(tr("no edges found yet")).weak());
            }
            if ui.small_button(tr("Reset")).on_hover_text(tr("Clear all statistics")).clicked() {
                self.reset_statistics();
            }
            if ui
                .small_button(tr("Trend"))
                .on_hover_text(tr("The recent delays over time, and how they are spread"))
                .clicked()
            {
                self.s.trend.trace = trend::DELAY;
                self.show_trend = true;
            }
            sparkline(ui, self.screen_pal(), &self.stats);
        });
        if let Some(m) = &self.message {
            ui.label(RichText::new(m).weak().small());
        }
    }
}

fn sparkline(ui: &mut Ui, pal: &theme::Palette, stats: &Stats) {
    // What is left of the row, or a short chart at the start of the next one.
    let width = ui.available_size_before_wrap().x.clamp(60.0, 260.0);
    let (rect, _) = ui.allocate_exact_size(vec2(width, 30.0), Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 3.0, pal.background);
    let recent = stats.history.range(stats.history.len().saturating_sub(300)..);
    if stats.history.len() < 2 {
        return;
    }
    let (lo, hi) = recent.clone().fold((f64::MAX, f64::MIN), |(a, b), &v| (a.min(v), b.max(v)));
    let span = (hi - lo).max(1e-15);
    let n = recent.len();
    let pts: Vec<Pos2> = recent
        .enumerate()
        .map(|(i, v)| {
            pos2(
                rect.left() + 2.0 + (rect.width() - 4.0) * i as f32 / (n - 1) as f32,
                rect.bottom() - 3.0 - (rect.height() - 6.0) * ((v - lo) / span) as f32,
            )
        })
        .collect();
    p.line(pts, Stroke::new(1.0, pal.delay.gamma_multiply(0.8)));
}
