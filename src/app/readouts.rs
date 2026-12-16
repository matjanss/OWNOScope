//! Measurement table and delay statistics below the screen.

use super::theme::Semibold;
use super::ui_kit;
use super::*;
use crate::lang::{fill, tr};

impl OscApp {
    /// The readings in equal, right-aligned columns that fill the card; where they
    /// would get too narrow, the table scrolls sideways.
    fn measurement_table(&mut self, ui: &mut Ui) {
        // The last column ends before the card's ×.
        let room = ui.available_width() - NAME_WIDTH - views::CLOSE_ROOM;
        let columns = self.s.metrics.len().max(1) as f32;
        let width = (room / columns - GAP).max(NARROWEST);
        egui::ScrollArea::horizontal().id_salt("meas_scroll").auto_shrink([false, true]).show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(GAP, 2.0);
            ui.spacing_mut().interact_size.y = ROW;
            self.table_rows(ui, width);
        });
    }

    fn table_rows(&mut self, ui: &mut Ui, width: f32) {
        let colours = self.ui_colours();
        let pal = self.ui_pal();
        ui.horizontal(|ui| {
            name_cell(ui, |ui| {
                let settings = tr("Measurement settings");
                let (rect, button) = ui.allocate_exact_size(vec2(ROW + 4.0, ROW), Sense::click());
                let colour = if button.hovered() || button.has_focus() { pal.ink } else { pal.ink2 };
                let font = egui::FontId::new(15.0, icons::family());
                ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, icons::SLIDERS, font, colour);
                button.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, settings));
                let button = button.on_hover_text(settings);
                ui_kit::popup_above(&button, |ui| self.measure_settings(ui));
            });
            for m in &self.s.metrics {
                cell(ui, width, RichText::new(tr(m.label())).size(11.0).color(pal.ink2));
            }
        });
        for c in 0..self.st().channels() {
            let on = self.st().ch[c].on;
            self.reading_rows(
                ui,
                width,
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
                width,
                RichText::new(tr("Math")).color(colours.math()),
                self.analysis.math,
                self.analysis.math_clipped,
                Some(&self.math_stats),
                m.unit,
            );
        }
    }

    /// The table rows of one trace: its readings and, if wanted, their statistics.
    #[allow(clippy::too_many_arguments)]
    fn reading_rows(
        &self,
        ui: &mut Ui,
        width: f32,
        name: RichText,
        meas: Option<measure::ChanMeas>,
        clipped: bool,
        stats: Option<&[Stats; Metric::ALL.len()]>,
        unit: &str,
    ) {
        let pal = self.ui_pal();
        ui.horizontal(|ui| {
            name_cell(ui, |ui| {
                ui.add(egui::Label::new(name.semibold()).truncate());
            });
            for &metric in &self.s.metrics {
                let text = match meas.and_then(|m| metric.value(&m)) {
                    Some(v) => {
                        // Clipped readings are shown in red with a warning.
                        let t = RichText::new(metric.steady_in(v, unit).trim_start()).monospace().size(12.5);
                        let wrong = clipped || metric.uses_both_channels() && self.analysis.clipped.contains(&true);
                        if wrong { t.color(pal.overload) } else { t }
                    }
                    None => RichText::new("--").weak(),
                };
                cell(ui, width, text);
            }
        });
        let Some(stats) = stats.filter(|_| self.s.statistics) else { return };
        type Pick = fn(&Stats) -> f64;
        let rows: [(&str, Pick); 4] =
            [(tr("mean"), Stats::mean), (tr("min"), |s| s.min), (tr("max"), |s| s.max), ("σ", Stats::std)];
        for (name, pick) in rows {
            ui.horizontal(|ui| {
                name_cell(ui, |ui| {
                    ui.label(RichText::new(name).color(pal.ink2).size(11.0));
                });
                for &metric in &self.s.metrics {
                    let stats = &stats[metric as usize];
                    let text = if stats.n == 0 { "--".into() } else { metric.steady_in(pick(stats), unit) };
                    cell(ui, width, RichText::new(text.trim_start()).monospace().size(12.0).color(pal.ink2));
                }
            });
        }
    }

    /// The card under the screen: the readings, and the delay between edges.
    pub(super) fn bottom_panel(&mut self, ui: &mut Ui) {
        let pal = self.ui_pal();
        if !self.s.parts.measurements {
            // Hidden: only a message, when there is one.
            if let Some(m) = &self.message {
                ui.add(egui::Label::new(RichText::new(m).color(pal.ink2).size(12.0)).truncate());
            }
            return;
        }
        ui_kit::plain_card(ui, pal, false, 0.0, |ui| {
            let corner = ui.max_rect().right_top();
            ui.spacing_mut().item_spacing.y = 4.0;
            self.measurement_table(ui);
            if let Some((a, b)) = self.gate() {
                let tip = fill(tr("Readings use only {} to {} (Math & cursors)"), &[&fmt_si(a, "s"), &fmt_si(b, "s")]);
                ui.label(RichText::new(tr("Gated")).color(pal.overload).size(11.0)).on_hover_text(tip);
            }
            // The delay is switched in the measurements' popup alone.
            if self.s.delay_shown {
                let y = ui.cursor().top() + 1.0;
                ui.painter().hline(ui.max_rect().x_range(), y, Stroke::new(1.0, pal.line));
                ui.add_space(4.0);
                self.delay_line(ui);
            }
            if let Some(m) = &self.message {
                ui.add(egui::Label::new(RichText::new(m).color(pal.ink2).size(12.0)).truncate());
            }
            if views::card_close(ui, pal, corner, "measurements") {
                self.s.parts.measurements = false;
            }
        });
    }

    /// One line, never wrapped: the delay in large figures, its recent course, and as
    /// many of the statistics as there is room for.
    fn delay_line(&mut self, ui: &mut Ui) {
        let pal = self.ui_pal();
        let d = self.s.delay;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            let name = fill(
                tr("Delay CH{}{} → CH{}{}"),
                &[&(d.from_ch.index() + 1), &d.from_slope.symbol(), &(d.to_ch.index() + 1), &d.to_slope.symbol()],
            );
            ui.label(RichText::new(name).monospace().size(12.0).color(pal.ink2));
            let now = fmt_steady(self.analysis.delay.map_or(f64::NAN, |h| h.delay()), "s");
            let trusted = self.analysis.delay.is_none() || self.analysis.delay_is_valid(&d);
            let colour = if trusted { pal.ink } else { pal.overload };
            ui.label(RichText::new(now).monospace().size(18.0).color(colour)).on_hover_text(if trusted {
                ""
            } else {
                tr("Overload: not counted in the statistics")
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.small_button(tr("Reset")).on_hover_text(tr("Clear all statistics")).clicked() {
                    self.reset_statistics();
                }
                if ui
                    .small_button(tr("Trend"))
                    .on_hover_text(tr("The recent delays over time, and how they are spread"))
                    .clicked()
                {
                    self.s.trend.trace = trend::DELAY;
                    self.open.trend = true;
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| self.delay_history(ui));
            });
        });
    }

    fn delay_history(&self, ui: &mut Ui) {
        let pal = self.ui_pal();
        let s = &self.stats;
        if s.n == 0 {
            ui.add(egui::Label::new(RichText::new(tr("no edges found yet")).color(pal.ink2)).truncate());
            return;
        }
        let full = ui.available_width();
        if full >= SPARKLINE {
            sparkline(ui, pal, s);
        }
        // A delay is never negative: no room for a sign is needed.
        let time = |v: f64| fmt_steady(v, "s").trim_start().to_string();
        let shown = [
            format!("{} {}", tr("mean"), time(s.mean())),
            format!("σ {}", time(s.std())),
            format!("n = {:<4}", s.n),
            format!("{} {}", tr("min"), time(s.min)),
            format!("{} {}", tr("max"), time(s.max)),
        ];
        let all = shown.join("   ");
        for text in &shown {
            let galley = ui.painter().layout_no_wrap(text.clone(), egui::FontId::monospace(12.0), pal.ink2);
            if galley.size().x > ui.available_width() {
                break;
            }
            ui.label(RichText::new(text).monospace().size(12.0).color(pal.ink2)).on_hover_text(&all);
        }
    }
}

/// Width of the trace names' column, the space between columns, the least width of a
/// column of readings and the height of a row.
const NAME_WIDTH: f32 = 44.0;
const GAP: f32 = 8.0;
const NARROWEST: f32 = 68.0;
const ROW: f32 = 18.0;
const SPARKLINE: f32 = 110.0;

fn name_cell(ui: &mut Ui, body: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(vec2(NAME_WIDTH - GAP, ROW), Layout::left_to_right(Align::Center), |ui| {
        ui.set_min_width(NAME_WIDTH - GAP);
        body(ui);
    });
}

fn cell(ui: &mut Ui, width: f32, text: RichText) {
    ui.allocate_ui_with_layout(vec2(width, ROW), Layout::right_to_left(Align::Center), |ui| {
        ui.set_min_width(width);
        ui.add(egui::Label::new(text).truncate());
    });
}

fn sparkline(ui: &mut Ui, pal: &theme::Palette, stats: &Stats) {
    let (rect, _) = ui.allocate_exact_size(vec2(SPARKLINE, 22.0), Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 4.0, pal.well);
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
    p.line(pts, Stroke::new(1.0, pal.delay));
}
