//! Measurement table and delay statistics below the screen.

use super::*;

impl OscApp {
    pub(super) fn bottom_panel(&mut self, ui: &mut Ui) {
        ui.add_space(4.0);
        egui::Grid::new("meas").num_columns(10).striped(true).spacing([18.0, 3.0]).show(ui, |ui| {
            for h in ["", "Frequency", "Period", "Vpp", "Max", "Min", "Mean", "RMS", "Duty", "Rise"] {
                ui.label(RichText::new(h).weak());
            }
            ui.end_row();
            for c in 0..2 {
                ui.label(RichText::new(format!("CH{}", c + 1)).color(CH_COLOR[c]).strong());
                let hw = self.frame.as_ref().and_then(|f| f.hw_freq[c]);
                match (self.st().ch[c].on, self.analysis.meas[c]) {
                    (true, Some(m)) => {
                        // Clipped readings are shown in red with a warning.
                        let clipped = self.analysis.clipped[c];
                        let mono = |s: String| {
                            let t = RichText::new(s).monospace();
                            if clipped { t.color(OVERLOAD_COLOR) } else { t }
                        };
                        let freq = m.freq.or(hw);
                        ui.label(mono(freq.map_or("--".into(), |f| fmt_si(f, "Hz"))));
                        ui.label(mono(m.period.or(freq.map(|f| 1.0 / f)).map_or("--".into(), |p| fmt_si(p, "s"))));
                        ui.label(mono(fmt_si(m.vpp, "V")));
                        ui.label(mono(fmt_si(m.vmax, "V")));
                        ui.label(mono(fmt_si(m.vmin, "V")));
                        ui.label(mono(fmt_si(m.mean, "V")));
                        ui.label(mono(fmt_si(m.rms, "V")));
                        ui.label(mono(m.duty.map_or("--".into(), |d| format!("{:.1} %", d * 100.0))));
                        ui.label(mono(m.rise.map_or("--".into(), |r| fmt_si(r, "s"))));
                    }
                    _ => {
                        for _ in 0..9 {
                            ui.label(RichText::new("--").weak());
                        }
                    }
                }
                ui.end_row();
            }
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
            if ui.small_button("Reset").on_hover_text("Clear the delay statistics").clicked() {
                self.stats = Stats::default();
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
