//! The probe compensation helper: a judgement of the square wave on one channel,
//! updated while the probe's screw is turned.

use super::controls::channel_options;
use super::tool_window::contents;
use super::*;
use crate::lang::{fill, tr};
use crate::probecomp::{self, Coach, Trend, Verdict};
use crate::settings::MAX_CHANNELS;

/// What the probe has to be set: one trimmer, or several each acting on a part of the edge.
#[derive(Clone, Copy, PartialEq, Default)]
pub(super) enum ProbeKind {
    #[default]
    One,
    Several,
}

/// The trimmers of a probe with several, in the order they are set. Each is judged on the
/// part of the response it changes (`probecomp::BANDS`; the first by the flat top).
const STEPS: [Step; 3] = [
    Step {
        name: "Low frequency (at the plug)",
        does: "Turn until the top after the edge is flat: no slope, no sag.",
        view: (20e-6, 600e-6),
    },
    Step {
        name: "Mid (the knee)",
        does: "Turn until the knee after the edge is round and no more: no bump, no lag.",
        view: (2e-6, 60e-6),
    },
    Step {
        name: "High frequency (probe head or box)",
        does: "Turn until the first edge is sharp, with no overshoot or ringing.",
        view: (50e-9, 1.5e-6),
    },
];

/// The names and directions of the steps, for the list of translated texts.
#[cfg(test)]
pub(super) fn texts() -> Vec<&'static str> {
    STEPS.iter().flat_map(|s| [s.name, s.does]).collect()
}

struct Step {
    name: &'static str,
    does: &'static str,
    /// The time shown before and after the edge, in seconds.
    view: (f64, f64),
}

#[derive(Default)]
pub(super) struct ProbeHelp {
    pub(super) channel: usize,
    pub(super) kind: ProbeKind,
    pub(super) step: usize,
    /// One for each step; the first is all there is for a probe with one trimmer.
    pub(super) coaches: [Coach; 3],
    /// Why there is no judgement of the newest capture.
    pub(super) problem: Option<&'static str>,
    /// What the edge of the newest capture looks like at the step being set.
    view: Option<Vec<f32>>,
    /// A sample rate to judge the scope by instead of its own (tests).
    #[cfg(test)]
    pub(super) rate: Option<f64>,
    /// The number of the newest capture judged, its channel and step.
    pub(super) seen: Option<(u64, usize, usize)>,
}

impl OscApp {
    /// The steps this scope can judge: all for one that samples fast, else the first.
    pub(super) fn probe_steps(&self) -> usize {
        let rate = self.probe_rate();
        let fast = rate >= probecomp::FAST_RATE;
        if self.probe_help.kind == ProbeKind::Several && fast { STEPS.len() } else { 1 }
    }

    fn probe_rate(&self) -> f64 {
        #[cfg(test)]
        if let Some(rate) = self.probe_help.rate {
            return rate;
        }
        self.st().limits.sample_rates.max()
    }

    fn judge_probe(&mut self) {
        let Some(f) = self.frame.clone() else { return };
        let c = self.probe_help.channel.min(MAX_CHANNELS - 1);
        let steps = self.probe_steps();
        let help = &mut self.probe_help;
        help.step = help.step.min(steps - 1);
        let step = help.step;
        if help.seen == Some((f.seq, c, step)) {
            return;
        }
        if help.seen.is_some_and(|(_, old, _)| old != c) {
            help.coaches = Default::default();
        }
        help.seen = Some((f.seq, c, step));
        let (from, to) = self.span();
        let min_swing = analysis::min_swing(&f.settings, c);
        let result = match &f.ch[c] {
            None => Err(tr("The channel is off.")),
            Some(_) if analysis::overloaded(&f, c, from, to) => Err(tr("Overloaded: choose a wider range.")),
            Some(d) => {
                let d = &d[f.range(from, to, d.len())];
                let corner = probecomp::corner_error(d, min_swing);
                let mut errors = [corner.map(Some), Ok(None), Ok(None)];
                if steps > 1 {
                    match probecomp::spectrum(d, f.dt, min_swing) {
                        Ok(s) => {
                            for k in 1..steps {
                                errors[k] = Ok(s.band_error(probecomp::BANDS[k]));
                            }
                        }
                        Err(why) => (1..steps).for_each(|k| errors[k] = Err(why)),
                    }
                }
                let view = probecomp::edge_view(d, f.dt, min_swing, STEPS[step].view, 160);
                Ok((errors, view)).and_then(|(e, v)| match &e[step] {
                    Err(why) => Err(*why),
                    Ok(_) => Ok((e, v)),
                })
            }
        };
        let help = &mut self.probe_help;
        match result {
            Ok((errors, view)) => {
                for (k, e) in errors.iter().enumerate().take(steps) {
                    if let Ok(Some(e)) = e {
                        help.coaches[k].push(*e);
                    }
                }
                help.view = view;
                help.problem = if errors[step] == Ok(None) {
                    Some(tr("This timebase shows too few samples of what this screw changes: choose a faster one."))
                } else {
                    None
                };
            }
            Err(why) => {
                help.problem = Some(why);
                help.view = None;
            }
        }
    }

    pub(super) fn probe_window(&mut self, ctx: &egui::Context) {
        if !self.open.probe {
            self.probe_help = ProbeHelp { channel: self.probe_help.channel, ..Default::default() };
            return;
        }
        self.judge_probe();
        let height = if self.probe_help.kind == ProbeKind::Several { 640.0 } else { 340.0 };
        tool_window("Probe compensation").fixed([400.0, height]).show(
            self,
            ctx,
            |app| &mut app.open.probe,
            Self::probe_body,
        );
    }

    fn probe_body(&mut self, ui: &mut Ui) {
        let pal = self.ui_pal();
        let mut channel = self.probe_help.channel.min(MAX_CHANNELS - 1);
        let (mut kind, mut step) = (self.probe_help.kind, self.probe_help.step);
        let steps = self.probe_steps();
        let mut auto = false;
        let channels = channel_options(self.st(), self.ui_colours());
        let rate = self.probe_rate();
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
                ui_kit::field(ui, pal, "trimmers", tr("Trimmers"), |ui| {
                    let options = [
                        (ProbeKind::One, RichText::new(tr("One"))),
                        (ProbeKind::Several, RichText::new(tr("Several"))),
                    ];
                    ui_kit::segmented_hints(
                        ui,
                        pal,
                        &mut kind,
                        &options,
                        &[
                            tr("A ×10 probe with one screw"),
                            tr("A fast probe with a screw at the plug and others at its head or box"),
                        ],
                    );
                });
            });
            if kind == ProbeKind::Several {
                if steps == 1 {
                    ui.label(
                        RichText::new(fill(
                            tr("This scope samples at {} MS/s at most, too slowly to see what the screws at the probe's head change: \
                                only the one at the plug can be set here. Use a scope of 500 MS/s or more for the others."),
                            &[&(rate / 1e6).round()],
                        ))
                        .color(pal.ink2),
                    );
                } else {
                    let options: Vec<(usize, RichText)> =
                        (0..steps).map(|k| (k, RichText::new(format!("{}", k + 1)))).collect();
                    ui_kit::field(ui, pal, "step", tr("Screw"), |ui| {
                        ui_kit::segmented(ui, pal, &mut step, &options);
                    });
                }
                let s = &STEPS[step.min(steps - 1)];
                ui.label(RichText::new(tr(s.name)).strong());
                ui.label(tr(s.does));
            }
            let help = &self.probe_help;
            let now = step.min(steps - 1);
            let verdict = |ui: &mut Ui| {
                if let Some(why) = help.problem {
                    ui.label(RichText::new(why).color(pal.overload));
                    return;
                }
                let Some(error) = help.coaches[now].now else {
                    ui.label(tr("Waiting for a capture."));
                    return;
                };
                let judged = if now == 0 { probecomp::verdict(error) } else { probecomp::verdict_band(error) };
                let (title, text, colour) = match judged {
                    Verdict::Good => (tr("Compensated"), tr("The corners are square."), pal.connected),
                    Verdict::Under => (tr("Under-compensated"), tr("The corners are rounded."), pal.overload),
                    Verdict::Over => (tr("Over-compensated"), tr("The corners peak."), pal.overload),
                };
                ui.label(RichText::new(title).size(20.0).semibold().color(colour));
                ui.label(format!(
                    "{text} {}",
                    fill(tr("Off by {} % of the step."), &[&format!("{:+.1}", error * 100.0)])
                ));
                // A needle: rounded to the left, peaked to the right, 20 % at the ends.
                let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 18.0), Sense::hover());
                let p = ui.painter_at(rect);
                p.rect_filled(rect, 3.0, pal.background);
                let x = |e: f64| rect.center().x + (e / 0.2).clamp(-1.0, 1.0) as f32 * (rect.width() / 2.0 - 4.0);
                let tolerance = if now == 0 { probecomp::GOOD } else { probecomp::GOOD_BAND };
                let good = Rect::from_x_y_ranges(x(-tolerance)..=x(tolerance), rect.y_range());
                p.rect_filled(good, 0.0, pal.connected.gamma_multiply(0.35));
                p.line_segment([pos2(x(error), rect.top()), pos2(x(error), rect.bottom())], Stroke::new(3.0, colour));
                if judged != Verdict::Good {
                    ui.label(match help.coaches[now].trend {
                        Some(Trend::Better) => tr("Getting better: keep turning the same way."),
                        Some(Trend::Worse) => tr("Getting worse: turn the other way."),
                        None => tr("Turn the screw a little either way and watch."),
                    });
                }
            };
            ui_kit::group(ui, pal, verdict);
            if let (ProbeKind::Several, None, Some(view)) = (kind, help.problem, &help.view) {
                {
                    ui.label(RichText::new(tr("The edge as it is, with the ideal one in grey")).color(pal.ink2));
                    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 120.0), Sense::hover());
                    let p = ui.painter_at(rect);
                    p.rect_filled(rect, 3.0, pal.background);
                    // The wave is drawn between -0.3 and 1.5 of the step, so that what goes over shows.
                    let (before, after) = STEPS[now].view;
                    let at = |t: f64, level: f64| {
                        pos2(
                            rect.left() + (t as f32 / (before + after) as f32) * rect.width(),
                            rect.bottom() - 4.0 - ((level + 0.3) / 1.8) as f32 * (rect.height() - 8.0),
                        )
                    };
                    let edge = before;
                    let ideal = [at(0.0, 0.0), at(edge, 0.0), at(edge, 1.0), at(before + after, 1.0)];
                    p.add(egui::Shape::line(ideal.to_vec(), Stroke::new(1.0, pal.ink2)));
                    let n = view.len();
                    let points: Vec<Pos2> = view
                        .iter()
                        .enumerate()
                        .map(|(i, &v)| at((i as f64 + 0.5) / n as f64 * (before + after), v as f64))
                        .collect();
                    p.add(egui::Shape::line(points, Stroke::new(1.5, pal.accent)));
                }
            }
        });
        if channel != self.probe_help.channel {
            self.probe_help.channel = channel;
        }
        if kind != self.probe_help.kind || step != self.probe_help.step {
            self.probe_help.kind = kind;
            self.probe_help.step = step;
            self.probe_help.seen = None;
        }
        if auto {
            self.auto_set();
        }
    }
}
