//! The search window: what to look for, the matches, and stepping through them.

use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::time::Duration;

use super::controls::channel_options;
use super::tool_window::contents;
use super::trend::span_text;
use super::*;
use crate::decode::Protocol;
use crate::lang::{fill, tr};
use crate::search::{self, Place, Wanted, What};
use crate::softtrig::Decoding;
use crate::timeline_search::{self, Hit, Outcome, Progress};

/// The outcome of the last search.
#[derive(Default)]
pub(super) struct Found {
    pub hits: Vec<Hit>,
    /// The match looked at.
    pub at: Option<usize>,
    /// What was gone through, once a search has ended.
    done: Option<Done>,
    /// The decoder as it was set up for a search of decoded frames.
    decoding: Option<Decoding>,
    /// A search of the timeline that is going on.
    job: Option<Job>,
}

struct Done {
    seconds: f64,
    coarse: f64,
}

struct Job {
    progress: Arc<Progress>,
    result: mpsc::Receiver<Option<Outcome>>,
}

impl Drop for Job {
    fn drop(&mut self) {
        self.progress.cancel.store(true, Ordering::Relaxed);
    }
}

impl OscApp {
    #[cfg(test)]
    pub(super) fn searching(&self) -> bool {
        self.found.job.is_some()
    }

    /// Look for what is asked, where it is asked. The scope goes on.
    pub(super) fn run_search(&mut self) {
        self.playing = None;
        self.found = Found::default();
        if self.s.search.what == What::Frame {
            // So that what is found can be read on the screen.
            self.s.decode_on = true;
            self.found.decoding = Some(self.decoding());
        }
        if self.s.search_place == Place::Screen {
            return self.search_screen();
        }
        let (from, to) = match self.s.search_place {
            Place::Strip => match self.strip_range() {
                Some(range) => range,
                None => return self.search_screen(),
            },
            _ => (f64::MIN, f64::MAX),
        };
        if self.shared.timeline.lock().unwrap().is_empty() {
            return self.search_screen();
        }
        let progress = Arc::new(Progress::default());
        let (done, result) = mpsc::channel();
        let (shared, own, q) = (self.shared.clone(), progress.clone(), self.s.search);
        let decoding = self.decoding();
        std::thread::spawn(move || {
            let found = timeline_search::search(&shared.timeline, &q, &decoding, from, to, &own);
            let _ = done.send(found);
        });
        self.found.job = Some(Job { progress, result });
    }

    /// The capture on screen alone: it has to hold still while its matches are looked
    /// at.
    fn search_screen(&mut self) {
        if self.scroll.is_none() && self.st().running {
            let seq = self.frame.as_ref().map_or(0, |f| f.seq);
            if !self.show_seq(seq) {
                self.s.settings.running = false;
            }
        }
        let Some(f) = self.frame.clone() else { return };
        let (from, to) = self.span();
        let matches = match self.s.search.what {
            What::Frame => search::frames(&f, &self.decoding(), &self.s.search, from, to),
            _ => search::search(&[&f], &self.s.search, from, to),
        };
        let marked = self.shared.timeline.lock().unwrap().position(f.seq);
        let start = self.start_of(&f);
        let length = f.ch.iter().flatten().map(Vec::len).max().unwrap_or(0) as f64 * f.dt;
        let hits = matches.into_iter().map(|m| {
            let (a, b) = m.span.map_or((0.0, length), |(a, b)| (a - f.t0, b - f.t0));
            Hit { base: start, from: a, to: b, seq: marked.map(|_| f.seq), text: m.text }
        });
        self.found.hits = hits.collect();
        self.found.done = Some(Done { seconds: (to - from).min(length), coarse: 0.0 });
        self.found.at = (!self.found.hits.is_empty()).then_some(0);
    }

    /// When the first sample of a frame on screen was taken.
    fn start_of(&self, f: &Frame) -> f64 {
        let timeline = self.shared.timeline.lock().unwrap();
        match timeline.position(f.seq) {
            Some(i) => timeline.marks()[i].start,
            None => f.time - f.ch.iter().flatten().map(Vec::len).max().unwrap_or(0) as f64 * f.dt,
        }
    }

    /// Take up the outcome of a search that has ended.
    pub(super) fn poll_search(&mut self, ctx: &egui::Context) {
        let Some(job) = &self.found.job else { return };
        let outcome = match job.result.try_recv() {
            Ok(outcome) => outcome,
            Err(mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(50));
                return;
            }
            Err(mpsc::TryRecvError::Disconnected) => None,
        };
        self.found = Found { decoding: self.found.decoding.take(), ..Found::default() };
        let Some(outcome) = outcome else { return };
        self.found.done = Some(Done { seconds: outcome.seconds, coarse: outcome.coarse });
        self.found.hits = outcome.hits;
        if !self.found.hits.is_empty() {
            self.show_match(0);
        }
    }

    pub(super) fn show_match(&mut self, i: usize) {
        let Some(hit) = self.found.hits.get(i) else { return };
        let (at, to, seq) = (hit.at(), hit.base + hit.to, hit.seq);
        let whole = matches!(self.s.search.what, What::Reading | What::Rarest);
        self.found.at = Some(i);
        // The capture it lies in, if that shows it; else the stretch around it.
        let capture = seq.and_then(|seq| {
            let timeline = self.shared.timeline.lock().unwrap();
            let i = timeline.position(seq)?;
            let m = &timeline.marks()[i];
            let s = &m.made.settings;
            let (left, right) = (m.trigger() + s.t_left(), m.trigger() + s.t_right());
            (at >= left - m.dt && at <= right + m.dt).then_some(seq)
        });
        if let Some(seq) = capture {
            // Not made anew if it is there already: a view of it may have been set.
            if self.scroll.is_some() && self.frame.as_ref().is_some_and(|f| f.seq == seq) {
                return;
            }
            self.show_seq(seq);
            return;
        }
        if self.frame.as_ref().is_some_and(|f| Some(f.seq) == seq) && self.shared.timeline.lock().unwrap().is_empty() {
            return;
        }
        let kept = self.shared.timeline.lock().unwrap().span().is_some_and(|(oldest, _)| to >= oldest - 1e-3);
        match kept {
            true => self.look_at(if whole { (at + to) / 2.0 } else { at }, None),
            false => self.message = Some(tr("That is no longer kept: search again.").into()),
        }
    }

    /// The next match, or the one before.
    pub(super) fn step_match(&mut self, by: isize) {
        let n = self.found.hits.len();
        if n > 0 {
            let at = self.found.at.map_or(0, |i| (i as isize + by).rem_euclid(n as isize) as usize);
            self.show_match(at);
        }
    }

    /// The matches in what is on screen, with whether each is the one looked at.
    pub(super) fn matches_on_screen(&self) -> Vec<((f64, f64), bool)> {
        let held = self.scroll.is_some() || !self.st().running;
        let Some(f) = self.frame.as_ref().filter(|_| self.show_search && held) else {
            return Vec::new();
        };
        if matches!(self.s.search.what, What::Reading | What::Rarest) || self.found.hits.is_empty() {
            return Vec::new();
        }
        let start = self.start_of(f);
        let length = f.ch.iter().flatten().map(Vec::len).max().unwrap_or(0) as f64 * f.dt;
        let here = self.found.hits.iter().enumerate().filter_map(|(i, h)| {
            let shift = h.base - start;
            let (a, b) = (shift + h.from, shift + h.to);
            (b >= 0.0 && a <= length).then(|| ((f.t0 + a, f.t0 + b), self.found.at == Some(i)))
        });
        here.collect()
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
        let pal = self.ui_pal();
        let channels = channel_options(&self.s.settings, self.ui_colours());
        let (mut go, mut step, mut show, mut cancel) = (false, 0, None, false);
        contents(ui, |ui| {
            let unit = self.frame.as_ref().map_or("V", |f| f.settings.ch[q.channel.min(1)].unit());
            let question = |ui: &mut Ui| {
                ui_kit::form(ui, "search_grid", |ui| {
                    ui_kit::row(ui, pal, tr("Look for"), |ui| {
                        let name = |w: &What| tr(w.label()).to_string();
                        ui_kit::pick(ui, "search_what", 180.0, &mut q.what, &What::ALL, name);
                    });
                    if q.what != What::Frame {
                        ui_kit::row(ui, pal, tr("Channel"), |ui| {
                            ui_kit::segmented(ui, pal, &mut q.channel, &channels);
                        });
                    } else {
                        ui_kit::row(ui, pal, tr("Decoder"), |ui| {
                            let name = |p: &Protocol| tr(p.label()).to_string();
                            ui_kit::pick(ui, "search_protocol", 180.0, &mut self.s.protocol, &Protocol::ALL, name);
                        });
                        let protocol = self.s.protocol;
                        let mut wanted = q.wanted_of(protocol);
                        ui_kit::row(ui, pal, tr("Field"), |ui| {
                            let all: Vec<(Wanted, RichText)> =
                                Wanted::of(protocol).into_iter().map(|w| (w, RichText::new(tr(w.label())))).collect();
                            if ui_kit::segmented(ui, pal, &mut wanted, &all) {
                                q.wanted = wanted;
                            }
                        });
                        if wanted != Wanted::Error {
                            ui_kit::row(ui, pal, tr("Value (hex)"), |ui| {
                                let value = egui::DragValue::new(&mut q.value).range(0..=0x1FFF_FFFF);
                                ui_kit::value_box(ui, 90.0, value.hexadecimal(2, false, true));
                            });
                        }
                        if protocol == Protocol::I2c && wanted == Wanted::Address {
                            ui_kit::row(ui, pal, tr("Direction"), |ui| {
                                let ways = [(None, tr("Either")), (Some(false), tr("Write")), (Some(true), tr("Read"))];
                                let ways = ways.map(|(v, text)| (v, RichText::new(text)));
                                ui_kit::segmented(ui, pal, &mut q.read, &ways);
                            });
                        }
                        ui.label("");
                        ui.add(egui::Label::new(
                            RichText::new(tr("Channels, bit rate and thresholds are set under Decode")).weak(),
                        ));
                        ui.end_row();
                    }
                    if matches!(q.what, What::Edge | What::Pulse | What::Runt) {
                        ui_kit::row(ui, pal, tr("Direction"), |ui| {
                            let edge = q.what == What::Edge;
                            let (up, down) =
                                if edge { (tr("Rising"), tr("Falling")) } else { (tr("Positive"), tr("Negative")) };
                            // 0 up, 1 down, 2 either.
                            let mut way = match (edge && q.either, q.rising) {
                                (true, _) => 2,
                                (false, true) => 0,
                                (false, false) => 1,
                            };
                            let mut ways = vec![(0, RichText::new(up)), (1, RichText::new(down))];
                            if edge {
                                ways.push((2, RichText::new(tr("Either"))));
                            }
                            if ui_kit::segmented(ui, pal, &mut way, &ways) {
                                match way {
                                    2 => q.either = true,
                                    w => (q.rising, q.either) = (w == 0, false),
                                }
                            }
                        });
                    }
                    if q.what == What::Pulse {
                        ui_kit::row(ui, pal, tr("Width"), |ui| {
                            let is = [(WidthIs::Shorter, "<"), (WidthIs::Equal, "≈"), (WidthIs::Longer, ">")];
                            let is = is.map(|(v, text)| (v, RichText::new(text)));
                            ui_kit::segmented(ui, pal, &mut q.width_is, &is);
                            ui_kit::value_box(ui, 80.0, controls::time_value(&mut q.width, 1e-9..=100.0));
                        });
                    }
                    if matches!(q.what, What::Edge | What::Pulse | What::Runt) {
                        let word = if q.what == What::Runt { tr("Levels") } else { tr("Level") };
                        ui_kit::row(ui, pal, word, |ui| {
                            ui_kit::chip(ui, pal, &mut q.auto_levels, tr("Auto"));
                            if !q.auto_levels {
                                let value = |v| egui::DragValue::new(v).speed(0.01).suffix(format!(" {unit}"));
                                ui_kit::value_box(ui, 72.0, value(&mut q.low));
                                if q.what == What::Runt {
                                    ui_kit::name(ui, pal, tr("to"));
                                    ui_kit::value_box(ui, 72.0, value(&mut q.high));
                                }
                            }
                        });
                    }
                    if matches!(q.what, What::Reading | What::Rarest) {
                        ui_kit::row(ui, pal, tr("Reading"), |ui| {
                            let all: Vec<Metric> =
                                Metric::ALL.into_iter().filter(|m| !m.uses_both_channels()).collect();
                            let name = |m: &Metric| tr(m.label()).to_string();
                            ui_kit::pick(ui, "search_metric", 140.0, &mut q.metric, &all, name);
                        });
                    }
                    if q.what == What::Reading {
                        // Typed in the reading's own unit: Hz, s, V; percent as a fraction.
                        let stats = &self.meas_stats[q.channel.min(1)][q.metric as usize];
                        for (name, limit, usual) in [
                            (tr("Below"), &mut q.min, stats.mean() - 3.0 * stats.std()),
                            (tr("Above"), &mut q.max, stats.mean() + 3.0 * stats.std()),
                        ] {
                            ui_kit::row(ui, pal, name, |ui| {
                                let mut on = limit.is_some();
                                if ui_kit::toggle(ui, pal, &mut on).changed() {
                                    *limit = on.then_some(usual);
                                }
                                if let Some(v) = limit {
                                    let speed = (v.abs() * 0.01).max(1e-9);
                                    let metric = q.metric;
                                    let drag = egui::DragValue::new(v)
                                        .speed(speed)
                                        .custom_formatter(move |v, _| metric.format_in(v, unit))
                                        .custom_parser(move |text| parse_limit(text, metric));
                                    ui_kit::value_box(ui, 90.0, drag);
                                }
                            });
                        }
                    }
                    ui_kit::row(ui, pal, tr("Where"), |ui| {
                        let places = [
                            (Place::Screen, RichText::new(tr("This screen"))),
                            (Place::Strip, RichText::new(tr("The strip's span"))),
                            (Place::All, RichText::new(tr("Everything"))),
                        ];
                        ui_kit::segmented(ui, pal, &mut self.s.search_place, &places);
                    });
                });
                ui.horizontal(|ui| {
                    if let Some(job) = &self.found.job {
                        let done = job.progress.done.load(Ordering::Relaxed) as f32 / 1000.0;
                        ui.add(egui::ProgressBar::new(done).desired_width(180.0).show_percentage());
                        cancel = ui.button(tr("Cancel")).clicked();
                        return;
                    }
                    go = ui.button(tr("Search")).clicked();
                    let any = !self.found.hits.is_empty();
                    if ui
                        .add_enabled(any, egui::Button::new("◀"))
                        .on_hover_text(tr("Previous match (Shift N)"))
                        .clicked()
                    {
                        step = -1;
                    }
                    if ui.add_enabled(any, egui::Button::new("▶")).on_hover_text(tr("Next match (N)")).clicked() {
                        step = 1;
                    }
                });
                if let Some(done) = &self.found.done {
                    let n = self.found.hits.len();
                    let number = if n >= search::MAX_MATCHES { format!("≥ {n}") } else { n.to_string() };
                    let at = self.found.at.map_or("–".into(), |i| (i + 1).to_string());
                    ui.label(fill(tr("Match {} of {}, in {} of signal"), &[&at, &number, &span_text(done.seconds)]));
                    if done.coarse > 0.0 {
                        let text = fill(
                            tr("{} left out: the range there is too coarse for these levels, or does not reach them."),
                            &[&span_text(done.coarse)],
                        );
                        ui.label(RichText::new(text).color(pal.demo));
                    }
                }
            };
            ui_kit::group(ui, pal, question);
            let height = ui.text_style_height(&egui::TextStyle::Monospace);
            let timeline = self.shared.timeline.lock().unwrap();
            let newest = timeline.span().map_or(0.0, |s| s.1);
            egui::ScrollArea::vertical().auto_shrink([false, false]).show_rows(
                ui,
                height,
                self.found.hits.len(),
                |ui, rows| {
                    for i in rows {
                        let hit = &self.found.hits[i];
                        // The capture it lies in, or how long ago it was.
                        let place = hit.seq.and_then(|seq| timeline.position(seq));
                        let (name, at) = match place {
                            Some(p) => {
                                let m = &timeline.marks()[p];
                                let at = hit.base - m.start + hit.from + m.t0;
                                (format!("#{}", p + 1), format!("at {}", fmt_si(at, "s")))
                            }
                            None => (format!("−{}", span_text((newest - hit.at()).max(0.0))), String::new()),
                        };
                        let at = if matches!(q.what, What::Reading | What::Rarest) { String::new() } else { at };
                        let line = RichText::new(format!("{name:<8} {at:<16} {}", hit.text)).monospace();
                        if ui.selectable_label(self.found.at == Some(i), line).clicked() {
                            show = Some(i);
                        }
                    }
                },
            );
        });
        if cancel {
            self.found = Found::default();
        }
        let changed = self.found.decoding.as_ref().is_some_and(|d| *d != self.decoding());
        if q != self.s.search || changed {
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
