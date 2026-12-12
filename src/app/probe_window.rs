//! The probe compensation helper: a judgement of the square wave on one channel,
//! updated while the probe's screw is turned.

use crate::settings::MAX_CHANNELS;
use super::controls::channel_options;
use super::tool_window::contents;
use super::*;
use crate::lang::tr;
use crate::probecomp::{self, Coach, Trend, Verdict};

#[derive(Default)]
pub(super) struct ProbeHelp {
    pub(super) channel: usize,
    coach: Coach,
    /// Why there is no judgement of the newest capture.
    problem: Option<&'static str>,
    /// The number of the newest capture judged, and its channel.
    seen: Option<(u64, usize)>,
}

impl OscApp {
    fn judge_probe(&mut self) {
        let Some(f) = self.frame.clone() else { return };
        let c = self.probe_help.channel.min(MAX_CHANNELS - 1);
        let help = &mut self.probe_help;
        if help.seen == Some((f.seq, c)) {
            return;
        }
        if help.seen.is_some_and(|(_, old)| old != c) {
            help.coach = Coach::default();
        }
        help.seen = Some((f.seq, c));
        let (from, to) = self.span();
        let result = match &f.ch[c] {
            None => Err(tr("The channel is off.")),
            Some(_) if analysis::overloaded(&f, c, from, to) => Err(tr("Overloaded: choose a wider range.")),
            Some(d) => {
                let r = f.range(from, to, d.len());
                probecomp::corner_error(&d[r], analysis::min_swing(&f.settings, c))
            }
        };
        let help = &mut self.probe_help;
        match result {
            Ok(error) => {
                help.coach.push(error);
                help.problem = None;
            }
            Err(why) => help.problem = Some(why),
        }
    }

    pub(super) fn probe_window(&mut self, ctx: &egui::Context) {
        if !self.show_probe {
            self.probe_help = ProbeHelp { channel: self.probe_help.channel, ..Default::default() };
            return;
        }
        self.judge_probe();
        tool_window("Probe compensation").fixed([380.0, 340.0]).show(
            self,
            ctx,
            |app| &mut app.show_probe,
            Self::probe_body,
        );
    }

    fn probe_body(&mut self, ui: &mut Ui) {
        let pal = self.ui_pal();
        let mut channel = self.probe_help.channel.min(MAX_CHANNELS - 1);
        let mut auto = false;
        let channels = channel_options(self.st(), self.ui_colours());
        contents(ui, |ui| {
            ui.label(tr("Set the probe to ×10, clip it to the scope's probe output (or another square wave of about \
                 1 kHz) and turn the small screw on the probe or its plug."));
            ui_kit::group(ui, pal, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui_kit::field(ui, pal, "channel", tr("Channel"), |ui| {
                        ui_kit::segmented(ui, pal, &mut channel, &channels);
                    });
                    auto = ui.button(tr("Auto set")).on_hover_text(tr("Show a few periods of the signal")).clicked();
                });
            });
            let help = &self.probe_help;
            let verdict = |ui: &mut Ui| {
                if let Some(why) = help.problem {
                    ui.label(RichText::new(why).color(pal.overload));
                    return;
                }
                let Some(error) = help.coach.now else {
                    ui.label(tr("Waiting for a capture."));
                    return;
                };
                let (title, text, colour) = match probecomp::verdict(error) {
                    Verdict::Good => (tr("Compensated"), tr("The corners are square."), pal.connected),
                    Verdict::Under => (tr("Under-compensated"), tr("The corners are rounded."), pal.overload),
                    Verdict::Over => (tr("Over-compensated"), tr("The corners peak."), pal.overload),
                };
                ui.label(RichText::new(title).size(20.0).semibold().color(colour));
                ui.label(format!("{text} Off by {:+.1} % of the step.", error * 100.0));
                // A needle: rounded to the left, peaked to the right, 20 % at the ends.
                let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 18.0), Sense::hover());
                let p = ui.painter_at(rect);
                p.rect_filled(rect, 3.0, pal.background);
                let x = |e: f64| rect.center().x + (e / 0.2).clamp(-1.0, 1.0) as f32 * (rect.width() / 2.0 - 4.0);
                let good = Rect::from_x_y_ranges(x(-probecomp::GOOD)..=x(probecomp::GOOD), rect.y_range());
                p.rect_filled(good, 0.0, pal.connected.gamma_multiply(0.35));
                p.line_segment([pos2(x(error), rect.top()), pos2(x(error), rect.bottom())], Stroke::new(3.0, colour));
                if probecomp::verdict(error) != Verdict::Good {
                    ui.label(match help.coach.trend {
                        Some(Trend::Better) => tr("Getting better: keep turning the same way."),
                        Some(Trend::Worse) => tr("Getting worse: turn the other way."),
                        None => tr("Turn the screw a little either way and watch."),
                    });
                }
            };
            ui_kit::group(ui, pal, verdict);
        });
        if channel != self.probe_help.channel {
            self.probe_help.channel = channel;
        }
        if auto {
            self.auto_set();
        }
    }
}
