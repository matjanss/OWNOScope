//! Measurement table and delay statistics below the screen.

use super::*;

impl OscApp {
    fn metric_menu(&mut self, ui: &mut Ui) {
        // Stay open while ticking several boxes.
        egui::containers::menu::MenuButton::new("Measurements")
            .config(
                egui::containers::menu::MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside),
            )
            .ui(ui, |ui| {
                for m in Metric::ALL {
                    let mut on = self.s.metrics.contains(&m);
                    if ui.checkbox(&mut on, m.label()).changed() {
                        // Keep the table in the fixed order.
                        self.s.metrics = Metric::ALL
                            .into_iter()
                            .filter(|&x| if x == m { on } else { self.s.metrics.contains(&x) })
                            .collect();
                    }
                }
                ui.separator();
                if ui.button("Standard set").clicked() {
                    self.s.metrics = Metric::defaults();
                }
            });
    }

    fn measurement_table(&self, ui: &mut Ui) {
        let columns = self.s.metrics.len() + 1;
        egui::Grid::new("meas").num_columns(columns).striped(true).spacing([18.0, 3.0]).show(ui, |ui| {
            ui.label("");
            for m in &self.s.metrics {
                ui.label(RichText::new(m.label()).weak());
            }
            ui.end_row();
            for c in 0..2 {
                ui.label(RichText::new(format!("CH{}", c + 1)).color(CH_COLOR[c]).strong());
                let meas = self.analysis.meas[c].filter(|_| self.st().ch[c].on);
                // Clipped readings are shown in red with a warning.
                let clipped = self.analysis.clipped[c];
                for &metric in &self.s.metrics {
                    match meas.and_then(|m| metric.value(&m)) {
                        Some(v) => {
                            let t = RichText::new(metric.format(v)).monospace();
                            ui.label(if clipped { t.color(OVERLOAD_COLOR) } else { t });
                        }
                        None => {
                            ui.label(RichText::new("--").weak());
                        }
                    }
                }
                ui.end_row();
                if !self.s.statistics || !self.st().ch[c].on {
                    continue;
                }
                type Pick = fn(&Stats) -> f64;
                let rows: [(&str, Pick); 4] =
                    [("mean", Stats::mean), ("min", |s| s.min), ("max", |s| s.max), ("σ", Stats::std)];
                for (name, pick) in rows {
                    ui.label(RichText::new(name).weak().small());
                    for &metric in &self.s.metrics {
                        let stats = &self.meas_stats[c][metric as usize];
                        let text = if stats.n == 0 { "--".into() } else { metric.format(pick(stats)) };
                        ui.label(RichText::new(text).monospace().weak());
                    }
                    ui.end_row();
                }
            }
        });
    }

    pub(super) fn bottom_panel(&mut self, ui: &mut Ui) {
        ui.add_space(4.0);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                self.metric_menu(ui);
                ui.checkbox(&mut self.s.statistics, "Statistics")
                    .on_hover_text("Mean, extremes and spread of every reading over the triggered captures");
            });
            ui.add_space(8.0);
            egui::ScrollArea::horizontal()
                .id_salt("meas_scroll")
                .auto_shrink([false, true])
                .show(ui, |ui| self.measurement_table(ui));
        });
        ui.separator();
        ui.horizontal(|ui| {
            let d = self.s.delay;
            ui.label(
                RichText::new(format!(
                    "Delay CH{}{} → CH{}{}",
                    d.from_ch + 1,
                    d.from_slope.symbol(),
                    d.to_ch + 1,
                    d.to_slope.symbol()
                ))
                .strong(),
            );
            let now = self.analysis.delay.map_or("--".into(), |h| fmt_si(h.delay(), "s"));
            let trusted = self.analysis.delay.is_none() || self.analysis.delay_is_valid(&d);
            let color = if trusted { Color32::WHITE } else { OVERLOAD_COLOR };
            ui.label(RichText::new(now).monospace().size(18.0).color(color)).on_hover_text(if trusted {
                ""
            } else {
                "Overload: not counted in the statistics"
            });
            ui.separator();
            let s = &self.stats;
            if s.n > 0 {
                ui.label(
                    RichText::new(format!(
                        "mean {}   min {}   max {}   σ {}   n = {}",
                        fmt_si(s.mean(), "s"),
                        fmt_si(s.min, "s"),
                        fmt_si(s.max, "s"),
                        fmt_si(s.std(), "s"),
                        s.n
                    ))
                    .monospace(),
                );
            } else {
                ui.label(RichText::new("no edges found yet").weak());
            }
            if ui.small_button("Reset").on_hover_text("Clear all statistics").clicked() {
                self.reset_statistics();
            }
            sparkline(ui, &self.stats);
        });
        if let Some(m) = &self.message {
            ui.label(RichText::new(m).weak().small());
        }
    }
}

pub(super) fn sparkline(ui: &mut Ui, stats: &Stats) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width().clamp(60.0, 260.0), 30.0), Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 3.0, BG);
    if stats.history.len() < 2 {
        return;
    }
    let (lo, hi) = stats.history.iter().fold((f64::MAX, f64::MIN), |(a, b), &v| (a.min(v), b.max(v)));
    let span = (hi - lo).max(1e-15);
    let n = stats.history.len();
    let pts: Vec<Pos2> = stats
        .history
        .iter()
        .enumerate()
        .map(|(i, v)| {
            pos2(
                rect.left() + 2.0 + (rect.width() - 4.0) * i as f32 / (n - 1) as f32,
                rect.bottom() - 3.0 - (rect.height() - 6.0) * ((v - lo) / span) as f32,
            )
        })
        .collect();
    p.line(pts, Stroke::new(1.0, DELAY_COLOR.gamma_multiply(0.8)));
}
