//! The jitter window's "Breakdown" tab: the parts the time errors are made of.

use std::time::{Duration, Instant};

use super::trend::BINS;
use super::*;
use crate::jitter::breakdown::{Breakdown, Edge, FEWEST_CAPTURES, Parts, SHAPE_VALUES, Signal, Tone, Verdict};
use crate::lang::{fill, tr};

/// The parts are worked out anew this often at most: it takes some milliseconds.
const AGAIN: Duration = Duration::from_millis(400);
const DUTIES: [f64; 5] = [10.0, 25.0, 50.0, 75.0, 90.0];
const RATES: [f64; 6] = [9600.0, 19200.0, 115_200.0, 500e3, 1e6, 2e6];

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Chart {
    #[default]
    Histogram,
    OverTime,
    Spectrum,
    ByEdge,
}

#[derive(Default)]
pub(super) struct BreakdownView {
    data: bool,
    /// Per cent of a clock's period it should be high.
    duty: Option<f64>,
    /// The bit rate, when it is not to be found in the edges.
    rate: Option<f64>,
    chart: Chart,
    pub(super) found: Breakdown,
    parts: Option<Parts>,
    worked_out: Option<(Instant, u32)>,
}

impl BreakdownView {
    pub(super) fn restart(&mut self) {
        self.found = Breakdown::default();
        self.parts = None;
        self.worked_out = None;
    }

    fn duty(&self) -> f64 {
        self.duty.unwrap_or(50.0)
    }

    pub(super) fn signal(&self) -> Signal {
        if self.data { Signal::Data { rate: self.rate } } else { Signal::Clock { duty: self.duty() / 100.0 } }
    }

    #[cfg(test)]
    pub(super) fn set(&mut self, data: bool, chart: Chart) {
        (self.data, self.chart) = (data, chart);
    }

    fn work_out(&mut self) {
        let captures = self.found.captures;
        let due = match self.worked_out {
            Some((at, had)) => had != captures && (at.elapsed() >= AGAIN || had < FEWEST_CAPTURES),
            None => captures > 0,
        };
        if due {
            self.parts = self.found.parts();
            self.worked_out = Some((Instant::now(), captures));
        }
    }

    /// The controls beside the channel's. A change starts the collecting again.
    pub(super) fn controls(&mut self, ui: &mut Ui, pal: &theme::Palette) {
        let before = self.signal();
        ui_kit::field(ui, pal, "signal", "", |ui| {
            let kinds = [(false, RichText::new(tr("Clock"))), (true, RichText::new(tr("Data")))];
            ui_kit::segmented(ui, pal, &mut self.data, &kinds);
        });
        if self.data {
            ui_kit::field(ui, pal, "rate", tr("Bit rate"), |ui| {
                let name = |r: Option<f64>| r.map_or_else(|| tr("Auto").to_string(), |r| format!("{r:.0} bit/s"));
                let shown = name(self.rate);
                let (mut typed, mut picked) = (None, self.rate);
                ui_kit::type_or_pick(
                    ui,
                    "jitter rate",
                    130.0,
                    &shown,
                    |text| typed = Some(parse_rate(text)),
                    |ui| {
                        for rate in std::iter::once(None).chain(RATES.map(Some)) {
                            ui.selectable_value(&mut picked, rate, name(rate));
                        }
                    },
                );
                self.rate = match typed {
                    Some(typed) => typed,
                    None => picked,
                };
            });
        } else {
            ui_kit::field(ui, pal, "duty", tr("Intended duty"), |ui| {
                let name = |d: f64| format!("{d} %");
                let shown = name(self.duty());
                let (mut typed, mut picked) = (None, self.duty());
                ui_kit::type_or_pick(
                    ui,
                    "jitter duty",
                    90.0,
                    &shown,
                    |text| typed = text.trim().trim_end_matches('%').trim().replace(',', ".").parse::<f64>().ok(),
                    |ui| {
                        for duty in DUTIES {
                            ui.selectable_value(&mut picked, duty, name(duty));
                        }
                    },
                );
                let duty = typed.filter(|d| (0.1..=99.9).contains(d)).unwrap_or(picked);
                if duty != self.duty() {
                    self.duty = Some(duty);
                }
            });
        }
        if self.signal() != before {
            self.restart();
        }
    }

    pub(super) fn body(&mut self, ui: &mut Ui, pal: &theme::Palette, ui_pal: &theme::Palette, colour: Color32) {
        self.work_out();
        ui_kit::group(ui, ui_pal, |ui| self.card(ui, ui_pal));
        let charts = [
            (Chart::Histogram, RichText::new(tr("Histogram"))),
            (Chart::OverTime, RichText::new(tr("Over time"))),
            (Chart::Spectrum, RichText::new(tr("Spectrum"))),
            (Chart::ByEdge, RichText::new(tr("By edge"))),
        ];
        ui_kit::segmented(ui, ui_pal, &mut self.chart, &charts);
        let note = match self.chart {
            Chart::Histogram => tr("Bars: the time errors. Line: what the parts above would give."),
            Chart::OverTime => tr("Each edge of the newest capture. Rising edges filled, falling edges as rings."),
            Chart::Spectrum => {
                tr("Size of a tone in the time errors. A tone is counted where it rises above the line.")
            }
            Chart::ByEdge if self.data => tr("Mean time error after runs of 1, 2, 3 and 4 or more bits."),
            Chart::ByEdge => tr("Filled bars: rising edges. Outlined bars: falling edges."),
        };
        ui.label(RichText::new(note).weak().small());
        let runs = if self.chart == Chart::ByEdge && self.data { 100.0 } else { 0.0 };
        let size = vec2(ui.available_width(), (ui.available_height() - 6.0 - runs).max(120.0));
        match self.chart {
            Chart::Histogram => self.histogram(ui, pal, size, colour),
            Chart::OverTime => over_time(ui, pal, size, self.found.last(), colour),
            Chart::Spectrum => self.spectrum(ui, pal, size, colour),
            Chart::ByEdge => {
                self.by_edge(ui, pal, size, colour);
                if self.data {
                    self.runs(ui, ui_pal);
                }
            }
        }
    }

    fn card(&self, ui: &mut Ui, pal: &theme::Palette) {
        let Some(p) = &self.parts else {
            ui.label(tr("Waiting for captures."));
            return;
        };
        ui.add(egui::Label::new(RichText::new(verdict(p, self.found.captures)).strong()).wrap());
        let time = |v: f64| fmt_si(v, "s");
        egui::Grid::new("jitter parts").num_columns(4).spacing([12.0, 3.0]).show(ui, |ui| {
            let row = |ui: &mut Ui, what: String, value: String, note: String, bar: Option<f64>| {
                ui_kit::name(ui, pal, &what);
                ui.monospace(value);
                let (rect, _) = ui.allocate_exact_size(vec2(80.0, 10.0), Sense::hover());
                if let Some(size) = bar.filter(|_| p.total > 0.0) {
                    let width = rect.width() * (size / p.total).clamp(0.0, 1.0) as f32;
                    let filled = Rect::from_min_size(rect.min, vec2(width, rect.height()));
                    ui.painter().rect_filled(filled, 2.0, pal.accent);
                }
                ui_kit::name(ui, pal, &note);
                ui.end_row();
            };
            let enough = self.found.captures >= FEWEST_CAPTURES;
            row(ui, tr("Total, peak to peak").into(), time(p.total), fill(tr("{} edges"), &[&p.edges]), Some(p.total));
            row(ui, tr("Rest, RMS").into(), time(p.rest), tr("random and unexplained").into(), None);
            if !enough {
                return;
            }
            let none = || tr("none found").to_string();
            let found = p.deterministic > 0.0;
            let value = if found { time(p.deterministic) } else { none() };
            let note = if found { tr("at most").to_string() } else { String::new() };
            row(ui, tr("Parts found, peak to peak").into(), value, note, found.then_some(p.deterministic));
            for Tone { hz, peak_to_peak, from_sampling } in &p.tones {
                let what = fill(tr("Tone at {}"), &[&fmt_si(*hz, "Hz")]);
                let note = if *from_sampling { tr("may be sampling: not counted") } else { "" };
                row(ui, what, time(*peak_to_peak), note.into(), (!from_sampling).then_some(*peak_to_peak));
            }
            if p.tones.is_empty() {
                let (value, note) = match p.tone_range {
                    Some((from, to)) => {
                        (none(), fill(tr("looked from {} to {}"), &[&fmt_si(from, "Hz"), &fmt_si(to, "Hz")]))
                    }
                    None => ("--".into(), tr("too few edges to look").into()),
                };
                row(ui, tr("Tones").into(), value, note, None);
            }
            let note = match p.duty {
                Some(duty) => fill(tr("measured duty {} %"), &[&format!("{:.2}", 100.0 * duty)]),
                None => tr("high pulses against whole bits").into(),
            };
            let (value, bar) = match p.distortion_found {
                true => (signed(p.distortion), Some(p.distortion.abs())),
                false => (none(), None),
            };
            row(ui, tr("Duty-cycle distortion").into(), value, note, bar);
            if self.data {
                let value = match p.pattern {
                    Some(size) => time(size),
                    None if p.pattern_looked => none(),
                    None => "--".into(),
                };
                let note = if p.pattern_looked { "" } else { tr("too few run lengths to compare") };
                row(ui, tr("Data-dependent").into(), value, note.into(), p.pattern);
            }
        });
        if let Some(floor) = p.placed_to {
            let text = fill(
                tr("The edges are faster than the samples: they alone give about {} RMS. Choose a faster timebase."),
                &[&fmt_si(floor, "s")],
            );
            ui.add(egui::Label::new(RichText::new(text).small().color(pal.overload)).wrap());
        }
        ui.label(
            RichText::new(tr(
                "Includes the noise and timing of this scope and its probes: measure a clean source to learn the floor.",
            ))
            .weak()
            .small(),
        );
    }

    fn histogram(&self, ui: &mut Ui, pal: &theme::Palette, size: egui::Vec2, colour: Color32) {
        let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 3.0, pal.background);
        let rect = plot(rect);
        let Some((low, high, count)) = measure::histogram(self.found.errors(None), BINS) else { return };
        let all: u32 = count.iter().sum();
        let model = match &self.parts {
            Some(parts) if high > low => self.found.model(parts, low, high, BINS),
            _ => Vec::new(),
        };
        let top = count.iter().map(|&n| n as f64 / all as f64).chain(model.iter().copied()).fold(1e-9, f64::max);
        let width = rect.width() / BINS as f32;
        let y = |share: f64| rect.bottom() - (rect.height() - 4.0) * (share / top) as f32;
        for (i, &n) in count.iter().enumerate() {
            let x = rect.left() + i as f32 * width;
            let bar = Rect::from_min_max(pos2(x + 0.5, y(n as f64 / all as f64)), pos2(x + width - 0.5, rect.bottom()));
            p.rect_filled(bar, 0.0, colour.gamma_multiply(0.7));
        }
        let line = model.iter().enumerate().map(|(i, &m)| pos2(rect.left() + (i as f32 + 0.5) * width, y(m))).collect();
        p.add(egui::Shape::line(line, egui::Stroke::new(1.5, pal.text)));
        if let Some(at) = resp.hover_pos() {
            let i = (((at.x - rect.left()) / width) as usize).min(BINS - 1);
            let step = (high - low) / BINS as f64;
            let (from, to) = (signed(low + i as f64 * step), signed(low + (i + 1) as f64 * step));
            resp.on_hover_text_at_pointer(format!("{from} … {to}: {}", count[i]));
        }
        ends(&p, rect, pal, &signed(low), &signed(high), "");
    }

    fn spectrum(&self, ui: &mut Ui, pal: &theme::Palette, size: egui::Vec2, colour: Color32) {
        let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 3.0, pal.background);
        let rect = plot(rect);
        let lines = self.found.spectrum();
        let Some(&(last, ..)) = lines.last() else { return };
        let top = lines.iter().map(|l| l.1.max(l.2)).fold(1e-15, f64::max) * 1.1;
        let x = |hz: f64| rect.left() + rect.width() * (hz / last) as f32;
        let y = |size: f64| rect.bottom() - rect.height() * (size / top) as f32;
        let slow = self.parts.as_ref().and_then(|p| p.tone_range).map_or(0.0, |r| r.0);
        p.rect_filled(Rect::from_min_max(rect.min, pos2(x(slow), rect.bottom())), 0.0, pal.grid.gamma_multiply(0.5));
        let limit = lines.iter().filter(|l| l.0 >= slow).map(|l| pos2(x(l.0), y(l.2))).collect();
        p.add(egui::Shape::line(limit, egui::Stroke::new(1.0, pal.label)));
        p.add(egui::Shape::line(lines.iter().map(|l| pos2(x(l.0), y(l.1))).collect(), egui::Stroke::new(1.2, colour)));
        for tone in self.parts.iter().flat_map(|p| &p.tones).filter(|t| !t.from_sampling) {
            let at = pos2(x(tone.hz), y(tone.peak_to_peak).max(rect.top() + 14.0));
            let text = fmt_si(tone.hz, "Hz");
            p.text(at, egui::Align2::CENTER_BOTTOM, text, egui::FontId::proportional(11.0), pal.text);
        }
        if let Some(at) = resp.hover_pos() {
            let i = (((at.x - rect.left()) / rect.width()) * lines.len() as f32) as usize;
            let l = lines[i.min(lines.len() - 1)];
            resp.on_hover_text_at_pointer(format!("{}: {}", fmt_si(l.0, "Hz"), fmt_si(l.1, "s")));
        }
        ends(&p, rect, pal, "0 Hz", &fmt_si(last, "Hz"), &fmt_si(top, "s"));
    }

    fn by_edge(&self, ui: &mut Ui, pal: &theme::Palette, size: egui::Vec2, colour: Color32) {
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 3.0, pal.background);
        let rect = plot(rect);
        let Some((low, high, _)) = measure::histogram(self.found.errors(None), BINS) else { return };
        // Both in the same steps: the ends are added to each and taken out again.
        let side = |rising| {
            let (.., mut count) = measure::histogram(self.found.errors(Some(rising)).chain([low, high]), BINS)?;
            count[0] -= 1;
            count[BINS - 1] -= 1;
            Some(count)
        };
        let (Some(up), Some(down)) = (side(true), side(false)) else { return };
        let most = up.iter().chain(&down).copied().max().unwrap_or(1).max(1) as f32;
        let width = rect.width() / BINS as f32;
        for (counts, rising) in [(up, true), (down, false)] {
            for (i, &n) in counts.iter().enumerate().filter(|(_, n)| **n > 0) {
                let x = rect.left() + i as f32 * width;
                let top = rect.bottom() - (rect.height() - 4.0) * n as f32 / most;
                let bar = Rect::from_min_max(pos2(x + 0.5, top), pos2(x + width - 0.5, rect.bottom()));
                if rising {
                    p.rect_filled(bar, 0.0, colour.gamma_multiply(0.6));
                } else {
                    p.rect_stroke(bar, 0.0, egui::Stroke::new(1.0, pal.text), egui::StrokeKind::Inside);
                }
            }
        }
        ends(&p, rect, pal, &signed(low), &signed(high), "");
    }

    fn runs(&self, ui: &mut Ui, pal: &theme::Palette) {
        ui_kit::group(ui, pal, |ui| {
            egui::Grid::new("jitter runs").num_columns(5).striped(true).spacing([12.0, 3.0]).show(ui, |ui| {
                for title in [tr("Bits before"), "1", "2", "3", "4+"] {
                    ui_kit::name(ui, pal, title);
                }
                ui.end_row();
                let [falling, rising] = self.found.by_run();
                for (name, side) in [(tr("↑ Rising"), rising), (tr("↓ Falling"), falling)] {
                    ui_kit::name(ui, pal, name);
                    for (mean, count) in side {
                        ui.monospace(if count > 0 { signed(mean) } else { "--".into() })
                            .on_hover_text(fill(tr("{} edges"), &[&count]));
                    }
                    ui.end_row();
                }
            });
        });
    }
}

fn over_time(ui: &mut Ui, pal: &theme::Palette, size: egui::Vec2, edges: &[Edge], colour: Color32) {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 3.0, pal.background);
    let rect = plot(rect);
    let (Some(first), Some(last)) = (edges.first(), edges.last()) else { return };
    let span = (last.t - first.t).max(1e-15);
    let most = edges.iter().map(|e| e.error.abs()).fold(1e-15, f64::max);
    let inside = rect.shrink(6.0);
    let at = |e: &Edge| {
        let x = inside.left() + inside.width() * ((e.t - first.t) / span) as f32;
        pos2(x, inside.center().y - inside.height() / 2.0 * (e.error / most) as f32)
    };
    p.hline(rect.x_range(), rect.center().y, egui::Stroke::new(1.0, pal.grid_axis));
    for e in edges {
        if e.rising {
            p.circle_filled(at(e), 2.5, colour);
        } else {
            p.circle_stroke(at(e), 2.5, egui::Stroke::new(1.0, colour));
        }
    }
    if let Some(pointer) = resp.hover_pos() {
        let near = edges.iter().min_by(|a, b| (at(a).x - pointer.x).abs().total_cmp(&(at(b).x - pointer.x).abs()));
        if let Some(e) = near {
            resp.on_hover_text_at_pointer(signed(e.error));
        }
    }
    ends(&p, rect, pal, "0 s", &fmt_si(span, "s"), &format!("±{}", fmt_si(most, "s")));
}

/// A chart without the strip its scale is written in.
fn plot(rect: Rect) -> Rect {
    Rect::from_min_max(rect.min, pos2(rect.right(), rect.bottom() - SCALE))
}

const SCALE: f32 = 16.0;

/// The scale's ends under a chart, and its height at the top left.
fn ends(p: &egui::Painter, rect: Rect, pal: &theme::Palette, left: &str, right: &str, top: &str) {
    let font = egui::FontId::proportional(11.0);
    let inside = rect.shrink(4.0);
    let under = rect.bottom() + SCALE - 2.0;
    p.text(pos2(inside.left(), under), egui::Align2::LEFT_BOTTOM, left, font.clone(), pal.label);
    p.text(pos2(inside.right(), under), egui::Align2::RIGHT_BOTTOM, right, font.clone(), pal.label);
    p.text(inside.left_top(), egui::Align2::LEFT_TOP, top, font, pal.label);
}

/// A typed bit rate, such as "9600", "115200 bit/s" or "1,5M"; `None` (also "Auto")
/// leaves it to be found.
fn parse_rate(text: &str) -> Option<f64> {
    let text = text.trim().trim_end_matches("bit/s").trim();
    let (number, factor) = match text.strip_suffix(['k', 'K']) {
        Some(number) => (number, 1e3),
        None => text.strip_suffix('M').map_or((text, 1.0), |number| (number, 1e6)),
    };
    let rate = factor * number.trim().replace(',', ".").parse::<f64>().ok()?;
    (rate.is_finite() && rate > 0.0).then_some(rate)
}

fn signed(v: f64) -> String {
    let text = fmt_si(v, "s");
    if v > 0.0 { format!("+{text}") } else { text }
}

fn verdict(p: &Parts, captures: u32) -> String {
    match p.verdict {
        Verdict::Collecting if captures < FEWEST_CAPTURES => {
            fill(tr("Collecting: {} of {} captures"), &[&captures, &FEWEST_CAPTURES])
        }
        Verdict::Collecting => fill(tr("Collecting: {} of {} edges"), &[&p.edges, &SHAPE_VALUES]),
        Verdict::Little => tr("Little jitter: at or near what can be measured here").into(),
        Verdict::Periodic(hz) => fill(tr("Mostly periodic: a tone at {}"), &[&fmt_si(hz, "Hz")]),
        Verdict::Duty => tr("Mostly duty-cycle distortion").into(),
        Verdict::Pattern => tr("Mostly data-dependent: it follows the bits before each edge").into(),
        Verdict::Random => tr("Mostly random: little of it is a tone, a duty error or follows the bits").into(),
        Verdict::Mixed => tr("Mixed: no one part is the larger half").into(),
        Verdict::CannotTell => tr("Cannot tell: too little to look for every part. Show more edges").into(),
        Verdict::Unexplained => {
            tr("Not explained: the histogram does not have the shape these parts would give").into()
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_typed_bit_rate() {
        let read = super::parse_rate;
        assert_eq!((read("9600"), read("115200 bit/s"), read("1,5M")), (Some(9600.0), Some(115_200.0), Some(1.5e6)));
        assert_eq!((read("Auto"), read("-5"), read("")), (None, None, None));
    }
}
