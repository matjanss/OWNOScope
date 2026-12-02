//! Looking back at earlier captures: a bar under the screen to step and play through
//! them while stopped, and the side panel's settings and files.

use std::time::Duration;

use super::trend::span_text;
use super::*;
use crate::history::{self, LENGTHS};
use crate::lang::{fill, tr};

/// Speeds to play at, in captures per second.
const PLAY_RATES: [f64; 4] = [2.0, 5.0, 10.0, 30.0];

impl OscApp {
    /// Which capture of how many is on screen, while looking back.
    pub(super) fn history_place(&self) -> Option<(usize, usize)> {
        let seq = self.viewing?;
        let h = self.shared.history.lock().unwrap();
        (h.len() > 0).then(|| (h.position(seq), h.len()))
    }

    /// Put capture `i` of the history on screen and stop there.
    pub(super) fn show_history(&mut self, i: usize) {
        let frame = {
            let h = self.shared.history.lock().unwrap();
            h.get(i.min(h.len().saturating_sub(1))).cloned()
        };
        let Some(f) = frame else { return };
        self.cancel_auto_set();
        self.s.settings.running = false;
        self.viewing = Some(f.seq);
        self.frame = Some(f);
        self.analyzed = None;
    }

    /// One or more captures back (negative) or forth from the one on screen.
    pub(super) fn step_history(&mut self, by: isize) {
        let at = match self.history_place() {
            Some((i, _)) => i,
            // From the newest, which is on screen.
            None => self.shared.history.lock().unwrap().len().saturating_sub(1),
        };
        self.show_history(at.saturating_add_signed(by));
    }

    /// Take the next step of playing the history when it is due.
    pub(super) fn play_history(&mut self, ctx: &egui::Context) {
        let Some(last) = self.playing else { return };
        let Some((i, n)) = self.history_place().filter(|&(i, n)| i + 1 < n) else {
            self.playing = None;
            return;
        };
        let wait = Duration::from_secs_f64(1.0 / self.play_rate);
        if last.elapsed() >= wait {
            self.show_history((i + 1).min(n - 1));
            self.playing = Some(Instant::now());
        }
        ctx.request_repaint_after(wait.saturating_sub(last.elapsed()));
    }

    /// Start or stop playing, from the first capture when at the end.
    fn toggle_play(&mut self) {
        if self.playing.take().is_some() {
            return;
        }
        if self.history_place().is_none_or(|(i, n)| i + 1 >= n) {
            self.show_history(0);
        }
        self.playing = Some(Instant::now());
    }

    /// Under the screen while stopped: where in the history the screen is.
    pub(super) fn history_bar(&mut self, ui: &mut Ui) {
        if self.st().running {
            return;
        }
        let n = self.shared.history.lock().unwrap().len();
        if n < 2 {
            return;
        }
        let at = self.history_place().map_or(n - 1, |p| p.0);
        let (when, gap) = {
            let h = self.shared.history.lock().unwrap();
            let newest = h.get(n - 1).map_or(0.0, |f| f.time);
            let when = h.get(at).filter(|f| f.time > 0.0).map(|f| {
                fill(
                    tr("{} before the last ({} UTC)"),
                    &[&span_text(newest - f.time), &acquisition::clock_text(f.time)],
                )
            });
            (when, h.gap(at))
        };
        let mut go = None;
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr("History")).semibold());
            for (text, to, hint) in [
                ("|◀", 0, tr("First")),
                ("◀", at.saturating_sub(1), tr("Back (PgUp)")),
                ("▶", at + 1, tr("Forth (PgDn)")),
            ] {
                if ui.button(text).on_hover_text(hint).clicked() {
                    go = Some(to);
                }
            }
            if ui.button("▶|").on_hover_text(tr("Last")).clicked() {
                go = Some(n - 1);
            }
            let mut number = at + 1;
            if ui.add(egui::Slider::new(&mut number, 1..=n).suffix(format!(" of {n}"))).changed() {
                go = Some(number - 1);
            }
            let playing = self.playing.is_some();
            if ui.selectable_label(playing, if playing { tr("■ Stop playing") } else { tr("▶ Play") }).clicked() {
                self.toggle_play();
            }
            egui::ComboBox::from_id_salt("play_rate")
                .width(64.0)
                .selected_text(format!("{}/s", self.play_rate))
                .show_ui(ui, |ui| {
                    for r in PLAY_RATES {
                        ui.selectable_value(&mut self.play_rate, r, format!("{r}/s"));
                    }
                });
            ui.toggle_value(&mut self.show_search, tr("Search"));
            let mut text = when.unwrap_or_default();
            if let Some((step, dead)) = gap {
                text.push_str(&format!(
                    "   {} after the one before, {} of it not seen",
                    fmt_si(step, "s"),
                    fmt_si(dead, "s")
                ));
            }
            ui.add(egui::Label::new(RichText::new(text).weak().small()).truncate());
        });
        ui.separator();
        if let Some(i) = go {
            self.playing = None;
            self.show_history(i);
        }
    }

    pub(super) fn history_box(&mut self, ui: &mut Ui) {
        ui_kit::card(
            ui,
            self.ui_pal(),
            "Capture history",
            RichText::new(tr("Capture history")).semibold(),
            cfg!(test),
            |ui| {
                let (n, bytes, rate) = {
                    let h = self.shared.history.lock().unwrap();
                    let span = h.get(0).zip(h.get(h.len().saturating_sub(1)));
                    let rate = span.map(|(a, b)| b.time - a.time).filter(|&t| t > 0.0 && h.len() > 1).map(|t| {
                        let seen: f64 = h.frames().map(|f| history::duration(f)).sum();
                        ((h.len() - 1) as f64 / t, (seen / t).min(1.0))
                    });
                    (h.len(), h.bytes(), rate)
                };
                let each = bytes.checked_div(n).unwrap_or(2 * SCREEN_SAMPLES * size_of::<f32>());
                let size = |count: usize| format!("{:.0} MB", (count * each) as f64 / 1e6);
                ui.horizontal(|ui| {
                    ui.label(tr("Keep"));
                    let name = |count: usize| match count {
                        0 => tr("none").to_string(),
                        c => fill(tr("{} captures ({})"), &[&c, &size(c)]),
                    };
                    egui::ComboBox::from_id_salt("history_length")
                        .width(160.0)
                        .selected_text(name(self.s.history_length))
                        .show_ui(ui, |ui| {
                            for l in LENGTHS {
                                ui.selectable_value(&mut self.s.history_length, l, name(l));
                            }
                        });
                });
                ui.label(RichText::new(format!("{n} kept, {:.1} MB of memory", bytes as f64 / 1e6)).small());
                if let Some((per_second, seen)) = rate {
                    ui.label(
                        RichText::new(format!(
                            "{per_second:.1} captures per second, together {:.3} % of the time",
                            seen * 100.0
                        ))
                        .small(),
                    )
                    .on_hover_text(tr("Between two captures the scope does not look: that is the dead time"));
                }
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(n > 0, egui::Button::new(tr("Save series…")))
                        .on_hover_text(format!(
                            "All captures kept, in one CSV file of about {:.0} MB; File → Open capture reads it",
                            (n * each) as f64 * 4.0 / 1e6
                        ))
                        .clicked()
                    {
                        let text = export::to_series(self.shared.history.lock().unwrap().frames().map(|f| &**f));
                        self.save_text(text, "series.csv");
                    }
                    if ui.button(tr("Open series…")).clicked() {
                        self.open_capture();
                    }
                    ui.toggle_value(&mut self.show_search, tr("Search…"))
                        .on_hover_text(tr("Find edges, pulses, runts or unusual readings in the captures"));
                    if ui.add_enabled(n > 0, egui::Button::new(tr("Clear"))).clicked() {
                        self.shared.history.lock().unwrap().clear();
                        (self.viewing, self.playing) = (None, None);
                    }
                });
                ui.label(
                    RichText::new(tr("Stop to step through them. Ranges or timebase changed: the list starts again. \
                         With Normal triggering only triggered captures are kept."))
                    .weak()
                    .small(),
                );
            },
        );
    }
}
