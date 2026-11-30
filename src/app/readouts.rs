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
        let colours = self.ui_colours();
        let columns = self.s.metrics.len() + 1;
        egui::Grid::new("meas").num_columns(columns).striped(true).spacing([18.0, 3.0]).show(ui, |ui| {
            ui.label("");
            for m in &self.s.metrics {
                ui.label(RichText::new(m.label()).weak());
            }
            ui.end_row();
            for c in 0..2 {
                let on = self.st().ch[c].on;
                self.reading_rows(
                    ui,
                    RichText::new(format!("CH{}", c + 1)).color(colours.ch(c)),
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
                    RichText::new("Math").color(colours.math()),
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
        ui.label(name.strong());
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
            [("mean", Stats::mean), ("min", |s| s.min), ("max", |s| s.max), ("σ", Stats::std)];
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

    pub(super) fn histogram_window(&mut self, ctx: &egui::Context) {
        let mut open = self.show_histogram;
        let pal = self.screen_pal();
        egui::Window::new("Delay histogram").open(&mut open).default_size([520.0, 300.0]).show(ctx, |ui| {
            let stats = &self.stats;
            let Some((lo, hi, count)) = measure::histogram(stats.history.iter().copied(), 60) else {
                ui.label("No delay measured yet.");
                return;
            };
            ui.label(
                RichText::new(format!(
                    "{} values   mean {}   σ {}   peak to peak {}",
                    stats.history.len(),
                    fmt_si(stats.mean(), "s"),
                    fmt_si(stats.std(), "s"),
                    fmt_si(hi - lo, "s")
                ))
                .monospace(),
            );
            let size = vec2(ui.available_width(), (ui.available_height() - 20.0).max(80.0));
            let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
            let p = ui.painter_at(rect);
            p.rect_filled(rect, 3.0, pal.background);
            let most = count.iter().copied().max().unwrap_or(1).max(1) as f32;
            let width = rect.width() / count.len() as f32;
            for (i, &n) in count.iter().enumerate() {
                let height = (rect.height() - 4.0) * n as f32 / most;
                let x = rect.left() + i as f32 * width;
                let bar =
                    Rect::from_min_max(pos2(x + 0.5, rect.bottom() - height), pos2(x + width - 0.5, rect.bottom()));
                p.rect_filled(bar, 0.0, pal.delay.gamma_multiply(0.75));
            }
            if let Some(at) = resp.hover_pos() {
                let i = (((at.x - rect.left()) / width) as usize).min(count.len() - 1);
                let step = (hi - lo) / count.len() as f64;
                let text = format!(
                    "{} … {}: {}",
                    fmt_si(lo + i as f64 * step, "s"),
                    fmt_si(lo + (i + 1) as f64 * step, "s"),
                    count[i]
                );
                resp.on_hover_text_at_pointer(text);
            }
            ui.horizontal(|ui| {
                ui.label(RichText::new(fmt_si(lo, "s")).monospace().small());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(fmt_si(hi, "s")).monospace().small());
                });
            });
        });
        self.show_histogram = open;
    }

    pub(super) fn bottom_panel(&mut self, ui: &mut Ui) {
        ui.add_space(4.0);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                self.metric_menu(ui);
                ui.checkbox(&mut self.s.statistics, "Statistics")
                    .on_hover_text("Mean, extremes and spread of every reading over the triggered captures");
                if let Some((a, b)) = self.gate() {
                    ui.label(RichText::new("Between cursors").color(self.ui_pal().overload).small()).on_hover_text(
                        format!("Readings use only {} to {} (Math & cursors)", fmt_si(a, "s"), fmt_si(b, "s")),
                    );
                }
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
            let color = if trusted { ui.visuals().strong_text_color() } else { self.ui_pal().overload };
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
            ui.toggle_value(&mut self.show_histogram, "Histogram")
                .on_hover_text("How the recent delays are spread (jitter)");
            sparkline(ui, self.screen_pal(), &self.stats);
        });
        if let Some(m) = &self.message {
            ui.label(RichText::new(m).weak().small());
        }
    }
}

fn sparkline(ui: &mut Ui, pal: &theme::Palette, stats: &Stats) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width().clamp(60.0, 260.0), 30.0), Sense::hover());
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
