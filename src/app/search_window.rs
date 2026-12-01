//! The search window: what to look for, the matches, and stepping through them.

use super::tool_window::contents;
use super::*;
use crate::lang::tr;
use crate::search::{self, Match, What};

/// The outcome of the last search.
#[derive(Default)]
pub(super) struct Found {
    pub matches: Vec<Match>,
    /// The match looked at.
    pub at: Option<usize>,
    /// How many captures were searched.
    searched: usize,
}

impl OscApp {
    /// Search the capture history, or the capture on screen where there is none.
    pub(super) fn run_search(&mut self) {
        // The captures must hold still while their matches are looked at.
        self.s.settings.running = false;
        self.playing = None;
        let frames: Vec<Arc<Frame>> = {
            let h = self.shared.history.lock().unwrap();
            h.frames().cloned().collect()
        };
        let frames = match self.s.search_history && !frames.is_empty() {
            true => frames,
            false => self.frame.clone().into_iter().collect(),
        };
        let (from, to) = self.span();
        let refs: Vec<&Frame> = frames.iter().map(|f| &**f).collect();
        let matches = search::search(&refs, &self.s.search, from, to);
        self.found = Found { matches, at: None, searched: refs.len() };
        if !self.found.matches.is_empty() {
            self.show_match(0);
        }
    }

    pub(super) fn show_match(&mut self, i: usize) {
        let Some(m) = self.found.matches.get(i) else { return };
        let seq = m.seq;
        self.found.at = Some(i);
        if self.frame.as_ref().is_some_and(|f| f.seq == seq) && !self.st().running {
            return;
        }
        let at = {
            let h = self.shared.history.lock().unwrap();
            h.frames().position(|f| f.seq == seq)
        };
        match at {
            Some(at) => self.show_history(at),
            None => self.message = Some(tr("That capture is no longer kept: search again.").into()),
        }
    }

    /// The next match, or the one before.
    pub(super) fn step_match(&mut self, by: isize) {
        let n = self.found.matches.len();
        if n > 0 {
            let at = self.found.at.map_or(0, |i| (i as isize + by).rem_euclid(n as isize) as usize);
            self.show_match(at);
        }
    }

    /// The matches in the capture on screen, with whether each is the one looked at.
    pub(super) fn matches_on_screen(&self) -> Vec<((f64, f64), bool)> {
        let Some(f) = self.frame.as_ref().filter(|_| self.show_search && !self.st().running) else {
            return Vec::new();
        };
        self.found
            .matches
            .iter()
            .enumerate()
            .filter(|(_, m)| m.seq == f.seq)
            .filter_map(|(i, m)| Some((m.span?, self.found.at == Some(i))))
            .collect()
    }

    pub(super) fn search_window(&mut self, ctx: &egui::Context) {
        if !self.show_search {
            return;
        }
        tool_window("Search").default_size([380.0, 420.0]).show(
            self,
            ctx,
            |app| &mut app.show_search,
            Self::search_body,
        );
    }

    fn search_body(&mut self, ui: &mut Ui) {
        let mut q = self.s.search;
        let colours = self.ui_colours();
        let (mut go, mut step, mut show) = (false, 0, None);
        contents(ui, |ui| {
            let unit = self.frame.as_ref().map_or("V", |f| f.settings.ch[q.channel.min(1)].unit());
            egui::Grid::new("search_grid").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                ui.label(tr("Look for"));
                egui::ComboBox::from_id_salt("search_what").width(180.0).selected_text(tr(q.what.label())).show_ui(
                    ui,
                    |ui| {
                        for w in What::ALL {
                            ui.selectable_value(&mut q.what, w, tr(w.label()));
                        }
                    },
                );
                ui.end_row();
                ui.label(tr("Channel"));
                ui.horizontal(|ui| {
                    for c in 0..2 {
                        let name = RichText::new(format!("CH{}", c + 1)).color(colours.ch(c));
                        ui.selectable_value(&mut q.channel, c, name);
                    }
                });
                ui.end_row();
                if matches!(q.what, What::Edge | What::Pulse | What::Runt) {
                    ui.label(tr("Direction"));
                    ui.horizontal(|ui| {
                        let (up, down) = match q.what {
                            What::Edge => (tr("Rising"), tr("Falling")),
                            _ => (tr("Positive"), tr("Negative")),
                        };
                        let either = q.what == What::Edge && q.either;
                        if ui.selectable_label(q.rising && !either, up).clicked() {
                            (q.rising, q.either) = (true, false);
                        }
                        if ui.selectable_label(!q.rising && !either, down).clicked() {
                            (q.rising, q.either) = (false, false);
                        }
                        if q.what == What::Edge && ui.selectable_label(either, tr("Either")).clicked() {
                            q.either = true;
                        }
                    });
                    ui.end_row();
                }
                if q.what == What::Pulse {
                    ui.label(tr("Width"));
                    ui.horizontal(|ui| {
                        for (is, name) in [(WidthIs::Shorter, "<"), (WidthIs::Equal, "≈"), (WidthIs::Longer, ">")] {
                            ui.selectable_value(&mut q.width_is, is, name);
                        }
                        ui.add(controls::time_value(&mut q.width, 1e-9..=100.0));
                    });
                    ui.end_row();
                }
                if matches!(q.what, What::Edge | What::Pulse | What::Runt) {
                    ui.label(if q.what == What::Runt { tr("Levels") } else { tr("Level") });
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut q.auto_levels, tr("Auto"));
                        if !q.auto_levels {
                            let value = |v| egui::DragValue::new(v).speed(0.01).suffix(format!(" {unit}"));
                            ui.add(value(&mut q.low));
                            if q.what == What::Runt {
                                ui.label(tr("to"));
                                ui.add(value(&mut q.high));
                            }
                        }
                    });
                    ui.end_row();
                }
                if matches!(q.what, What::Reading | What::Rarest) {
                    ui.label(tr("Reading"));
                    egui::ComboBox::from_id_salt("search_metric")
                        .width(120.0)
                        .selected_text(tr(q.metric.label()))
                        .show_ui(ui, |ui| {
                            for m in Metric::ALL.into_iter().filter(|m| !m.uses_both_channels()) {
                                ui.selectable_value(&mut q.metric, m, tr(m.label()));
                            }
                        });
                    ui.end_row();
                }
                if q.what == What::Reading {
                    // Typed in the reading's own unit: Hz, s, V; percent as a fraction.
                    let stats = &self.meas_stats[q.channel.min(1)][q.metric as usize];
                    for (name, limit, usual) in [
                        (tr("Below"), &mut q.min, stats.mean() - 3.0 * stats.std()),
                        (tr("Above"), &mut q.max, stats.mean() + 3.0 * stats.std()),
                    ] {
                        ui.label(name);
                        ui.horizontal(|ui| {
                            let mut on = limit.is_some();
                            if ui.checkbox(&mut on, "").changed() {
                                *limit = on.then_some(usual);
                            }
                            if let Some(v) = limit {
                                let speed = (v.abs() * 0.01).max(1e-9);
                                let metric = q.metric;
                                ui.add(
                                    egui::DragValue::new(v)
                                        .speed(speed)
                                        .custom_formatter(move |v, _| metric.format_in(v, unit))
                                        .custom_parser(move |text| parse_limit(text, metric)),
                                );
                            }
                        });
                        ui.end_row();
                    }
                }
                ui.label(tr("Where"));
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.s.search_history, true, tr("Capture history"));
                    ui.selectable_value(&mut self.s.search_history, false, tr("This capture"));
                });
                ui.end_row();
            });
            ui.horizontal(|ui| {
                go = ui.button(tr("Search")).on_hover_text(tr("Stops the scope")).clicked();
                let any = !self.found.matches.is_empty();
                if ui.add_enabled(any, egui::Button::new("◀")).on_hover_text(tr("Previous match (Shift N)")).clicked()
                {
                    step = -1;
                }
                if ui.add_enabled(any, egui::Button::new("▶")).on_hover_text(tr("Next match (N)")).clicked() {
                    step = 1;
                }
                let n = self.found.matches.len();
                if self.found.searched > 0 {
                    let at = self.found.at.map_or(String::new(), |i| format!("{} of ", i + 1));
                    let more = if n >= search::MAX_MATCHES { " or more" } else { "" };
                    ui.label(format!(
                        "{at}{n}{more} match{} in {} capture{}",
                        if n == 1 { "" } else { "es" },
                        self.found.searched,
                        if self.found.searched == 1 { "" } else { "s" }
                    ));
                }
            });
            ui.separator();
            let height = ui.text_style_height(&egui::TextStyle::Monospace);
            let h = self.shared.history.lock().unwrap();
            egui::ScrollArea::vertical().auto_shrink([false, false]).show_rows(
                ui,
                height,
                self.found.matches.len(),
                |ui, rows| {
                    for i in rows {
                        let m = &self.found.matches[i];
                        let place = h.frames().position(|f| f.seq == m.seq);
                        let capture = place.map_or("–".into(), |p| format!("#{}", p + 1));
                        let at = m.span.map_or(String::new(), |s| format!("at {}", fmt_si(s.0, "s")));
                        let line = RichText::new(format!("{capture:<6} {at:<16} {}", m.text)).monospace();
                        if ui.selectable_label(self.found.at == Some(i), line).clicked() {
                            show = Some(i);
                        }
                    }
                },
            );
        });
        if q != self.s.search {
            // Matches of another question would mislead.
            self.found = Found::default();
        }
        self.s.search = q;
        if go {
            self.run_search();
        }
        if step != 0 {
            self.step_match(step);
        }
        if let Some(i) = show {
            self.show_match(i);
        }
    }
}

/// A limit as typed: a number with an optional metric prefix and unit, such as
/// "1.5k", "20 us" or "48 %".
fn parse_limit(text: &str, metric: Metric) -> Option<f64> {
    let text = text.trim();
    let end = text.find(|c: char| !(c.is_ascii_digit() || "+-.eE".contains(c))).unwrap_or(text.len());
    let number: f64 = text[..end].parse().ok()?;
    let rest = text[end..].trim();
    if matches!(metric, Metric::Duty | Metric::NegDuty | Metric::Overshoot | Metric::Preshoot) {
        return Some(number / 100.0);
    }
    let factor = match rest.chars().next() {
        Some('G') => 1e9,
        Some('M') => 1e6,
        Some('k') => 1e3,
        // "m" alone is milli; so is the m of "mV", "ms" and "mA".
        Some('m') => 1e-3,
        Some('u' | 'µ') => 1e-6,
        Some('n') => 1e-9,
        _ => 1.0,
    };
    Some(number * factor)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_are_typed_with_prefixes() {
        let near = |text, metric, want: f64| {
            let got = parse_limit(text, metric).unwrap();
            assert!((got - want).abs() <= want.abs() * 1e-9, "{text}: {got}");
        };
        near("1.5k", Metric::Frequency, 1500.0);
        near("2 MHz", Metric::Frequency, 2e6);
        near("20 us", Metric::Rise, 20e-6);
        near("-3.3", Metric::Min, -3.3);
        near("250mV", Metric::Vpp, 0.25);
        near("48 %", Metric::Duty, 0.48);
        near("1e3", Metric::Frequency, 1e3);
        assert_eq!(parse_limit("fast", Metric::Rise), None);
    }
}
