//! Looking back: a strip of time under the screen to drag back through while the
//! scope goes on, with the captures marked on it, and what the screen then shows:
//! a capture, or a stretch of the signal between them.

use std::sync::atomic::Ordering;
use std::time::Duration;

use super::trend::span_text;
use super::ui_kit;
use super::*;
use crate::lang::{fill, tr};
use crate::timeline::{Loaded, MEGABYTES, View};

/// Stretches of time the strip can show, in seconds; 0 is all there is.
const SPANS: [f64; 4] = [10.0, 60.0, 300.0, 0.0];
/// Most samples of a channel put on screen at once.
const MOST_SHOWN: usize = 200_000;
const HEIGHT: f32 = 40.0;
/// Numbers for the frames made here, clear of those of captures.
const NUMBERS: u64 = 1 << 62;
/// Speeds to play at, in captures per second.
const PLAY_RATES: [f64; 4] = [2.0, 5.0, 10.0, 30.0];

/// Looking back along the timeline.
pub(super) struct Scroll {
    /// The time at the middle of the screen.
    pub(super) at: f64,
    /// The time at the right end of the strip: it stands still while looking back.
    end: f64,
    /// What was on screen before, to go back to.
    live: Option<Arc<Frame>>,
    /// Whether the scope was running at the last look.
    ran: bool,
    /// What the frame on screen was made for.
    made_for: Option<(f64, Settings)>,
    /// The number of the capture on screen, where it is one.
    pub(super) capture: Option<u64>,
}

fn text_width(ui: &Ui, text: &str, font: egui::FontId) -> f32 {
    ui.painter().layout_no_wrap(text.to_string(), font, egui::Color32::WHITE).size().x
}

impl OscApp {
    /// Look at the signal around time `at`. The scope goes on.
    pub(super) fn scroll_to(&mut self, at: f64) {
        let Some((oldest, newest)) = self.shared.timeline.lock().unwrap().span() else { return };
        let at = at.clamp(oldest, newest);
        let mark = self.shared.timeline.lock().unwrap().mark_at(at);
        match mark {
            Some(i) => self.show_mark(i),
            None => self.look_at(at, None),
        }
    }

    /// Put capture `i` on screen, counted from the oldest.
    pub(super) fn show_mark(&mut self, i: usize) {
        let found = {
            let timeline = self.shared.timeline.lock().unwrap();
            let i = i.min(timeline.marks().len().saturating_sub(1));
            timeline.marks().get(i).map(|m| (m.start + m.len as f64 * m.dt / 2.0, m.seq))
        };
        if let Some((middle, seq)) = found {
            self.look_at(middle, Some(seq));
        }
    }

    /// Put the capture numbered `seq` on screen, if it is still there.
    pub(super) fn show_seq(&mut self, seq: u64) -> bool {
        let at = self.shared.timeline.lock().unwrap().position(seq);
        at.inspect(|&i| self.show_mark(i)).is_some()
    }

    pub(super) fn look_at(&mut self, at: f64, capture: Option<u64>) {
        let Some((oldest, newest)) = self.shared.timeline.lock().unwrap().span() else { return };
        if self.scroll.is_none() {
            self.cancel_auto_set();
            self.history.clear();
            let live = match self.opened {
                Some(_) => self.frame.clone(),
                None => self.shared.latest.lock().unwrap().clone().or_else(|| self.frame.clone()),
            };
            let ran = self.st().running;
            self.scroll = Some(Scroll { at, end: newest, live, ran, made_for: None, capture: None });
        }
        let span = self.strip_span(newest - oldest);
        let Some(scroll) = &mut self.scroll else { return };
        (scroll.at, scroll.capture) = (at, capture);
        scroll.made_for = None;
        // The strip moves along when the place leaves it.
        if at > scroll.end || at < scroll.end - span {
            scroll.end = (at + span / 2.0).min(newest);
        }
        self.show_scrolled();
    }

    /// Which capture of how many is on screen. `None` for a stretch between them, and
    /// for the live signal while it runs.
    pub(super) fn mark_place(&self) -> Option<(usize, usize)> {
        let seq = match &self.scroll {
            Some(scroll) => scroll.capture?,
            None => self.frame.as_ref().filter(|_| !self.st().running)?.seq,
        };
        let timeline = self.shared.timeline.lock().unwrap();
        Some((timeline.position(seq)?, timeline.marks().len()))
    }

    /// One or more captures back (negative) or forth from what is on screen. Where
    /// nothing is marked, half a screen.
    pub(super) fn step_capture(&mut self, by: isize) {
        let n = self.shared.timeline.lock().unwrap().marks().len();
        if n == 0 {
            return self.step_scroll(by.signum() as f64);
        }
        let at = match (self.mark_place(), &self.scroll) {
            (Some((i, _)), _) => i as isize,
            // Between two captures: the next one that way is one step.
            (None, Some(scroll)) => {
                let after = self.shared.timeline.lock().unwrap().marks_between(f64::MIN, scroll.at).end as isize;
                if by < 0 { after } else { after - 1 }
            }
            // From the newest, which is on screen.
            (None, None) => n as isize - 1,
        };
        self.show_mark((at + by).clamp(0, n as isize - 1) as usize);
    }

    /// Take the next step of playing the captures when it is due.
    pub(super) fn play_captures(&mut self, ctx: &egui::Context) {
        let Some(last) = self.playing else { return };
        let Some((i, n)) = self.mark_place().filter(|&(i, n)| i + 1 < n) else {
            self.playing = None;
            return;
        };
        let wait = Duration::from_secs_f64(1.0 / self.play_rate);
        if last.elapsed() >= wait {
            self.show_mark((i + 1).min(n - 1));
            self.playing = Some(Instant::now());
        }
        ctx.request_repaint_after(wait.saturating_sub(last.elapsed()));
    }

    /// Start or stop playing, from the first capture when at the end.
    fn toggle_play(&mut self) {
        if self.playing.take().is_some() {
            return;
        }
        if self.mark_place().is_none_or(|(i, n)| i + 1 >= n) {
            self.show_mark(0);
        }
        self.playing = Some(Instant::now());
    }

    /// Forget everything there is to look back at.
    pub(super) fn clear_looking_back(&mut self) {
        self.shared.timeline.lock().unwrap().clear();
        self.shared.recent.lock().unwrap().clear();
        (self.scroll, self.playing) = (None, None);
    }

    /// Back to the live signal.
    pub(super) fn back_to_live(&mut self) {
        let Some(scroll) = self.scroll.take() else { return };
        self.frame = scroll.live;
        self.playing = None;
        self.analyzed = None;
        self.history.clear();
    }

    /// How far back the screen is, in seconds.
    pub(super) fn scrolled_back(&self) -> Option<f64> {
        let at = self.scroll.as_ref()?.at;
        let (_, newest) = self.shared.timeline.lock().unwrap().span()?;
        Some((newest - at).max(0.0))
    }

    /// Whether the screen is still to show the timeline, after what has happened since.
    pub(super) fn keep_scroll(&mut self) -> bool {
        let running = self.st().running;
        let Some(scroll) = &mut self.scroll else { return false };
        let started = running && !std::mem::replace(&mut scroll.ran, running);
        // What needs new captures takes the screen back.
        let wanted = !started
            && self.auto.is_none()
            && self.selftest.running.is_none()
            && self.bode.running.is_none()
            && !self.shared.timeline.lock().unwrap().is_empty();
        if wanted {
            self.show_scrolled();
        } else {
            self.back_to_live();
        }
        wanted
    }

    /// Put the stretch of the timeline on screen, when the place or the settings have
    /// changed.
    fn show_scrolled(&mut self) {
        let settings = *self.st();
        let Some(scroll) = &self.scroll else { return };
        let (at, capture) = (scroll.at, scroll.capture);
        // A capture is shown as it was; a stretch follows the screen's settings.
        if scroll.made_for.is_some_and(|made| capture.is_some() || made == (at, settings)) {
            return;
        }
        let frame = match capture {
            Some(seq) => {
                let timeline = self.shared.timeline.lock().unwrap();
                // One that has left the memory meanwhile stays on screen.
                timeline.position(seq).and_then(|i| timeline.capture(i))
            }
            None => {
                let seconds = HDIVS * settings.tdiv();
                // The screen's middle is `hpos` away from the trigger point.
                let view = self.shared.timeline.lock().unwrap().view(at, seconds, MOST_SHOWN);
                view.map(|view| {
                    self.scrolled_frames += 1;
                    self.frame_of(view, at, &settings)
                })
            }
        };
        let Some(frame) = frame else { return };
        if let Some(scroll) = &mut self.scroll {
            scroll.made_for = Some((at, settings));
        }
        self.frame = Some(Arc::new(frame));
        self.analyzed = None;
    }

    /// A stretch of the timeline as a capture, filtered as its settings ask.
    fn frame_of(&self, view: View, at: f64, now: &Settings) -> Frame {
        let mut settings = view.made.settings;
        let mut ch: [Option<Vec<f32>>; 2] = std::array::from_fn(|c| {
            view.ch[c].as_ref().map(|d| d.iter().map(|&x| settings.ch[c].volts(x as f64) as f32).collect())
        });
        let mut unprocessed = [None, None];
        acquisition::filter(&settings, &view.made.corrections, view.dt, &mut ch, &mut unprocessed);
        let len = ch.iter().flatten().map(Vec::len).max().unwrap_or(0);
        let (t0, triggered) = match view.capture {
            Some(capture) => capture,
            // The stretch lies where it was on the timeline.
            None => {
                (settings.tdiv_idx, settings.hpos) = (now.tdiv_idx, now.hpos);
                (now.t_left() + (view.start - (at - HDIVS * now.tdiv() / 2.0)), false)
            }
        };
        Frame {
            dt: view.dt,
            t0,
            ch,
            hw_freq: [None, None],
            triggered,
            rolling: false,
            source: view.made.source,
            seq: NUMBERS + self.scrolled_frames,
            time: view.start + len as f64 * view.dt,
            settings,
            unprocessed,
            overload: [false; 2],
        }
    }

    /// Seconds from one end of the strip to the other, of `all` that there are.
    fn strip_span(&self, all: f64) -> f64 {
        match SPANS[self.s.scroll_span.min(SPANS.len() - 1)] {
            0.0 => all.max(1.0),
            span => span,
        }
    }

    /// A step back (-1) or forth (1): half a screen, or to the next capture.
    pub(super) fn step_scroll(&mut self, way: f64) {
        let half = HDIVS * self.st().tdiv() / 2.0;
        let at = {
            let timeline = self.shared.timeline.lock().unwrap();
            let Some((_, newest)) = timeline.span() else { return };
            let from = self.scroll.as_ref().map_or(newest - half, |s| s.at);
            timeline.step(from, way * half)
        };
        self.scroll_to(at);
    }

    /// The strip under the screen.
    pub(super) fn timeline_bar(&mut self, ui: &mut Ui) {
        let file = self.shared.timeline.lock().unwrap().loaded();
        // A single opened capture has nothing to look back at.
        if self.opened.is_some() && file.is_none() {
            return;
        }
        let Some((oldest, newest)) = self.shared.timeline.lock().unwrap().span() else { return };
        let n = self.shared.timeline.lock().unwrap().marks().len();
        let place = self.mark_place();
        let pal = self.ui_pal();
        let mut step = None;
        let mut go = None;
        let (mut live, mut play, mut save, mut clear, mut open) = (false, false, false, false, false);
        let looking = self.scroll.is_some();
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(tr("Scrollback")).semibold())
                .on_hover_text(tr("Drag along the strip to look back; the scope goes on"));
            let names = [tr("10 s"), tr("1 min"), tr("5 min"), tr("All")];
            ui_kit::pick(ui, "scroll_span", 64.0, &mut self.s.scroll_span, &[0, 1, 2, 3], |&i| {
                names[i.min(3)].to_string()
            });
            if ui.button("|◀").on_hover_text(tr("First capture")).clicked() {
                go = Some(0);
            }
            if ui.button("◀").on_hover_text(tr("Capture before (PgUp)")).clicked() {
                step = Some(-1);
            }
            if ui.add_enabled(looking, egui::Button::new("▶")).on_hover_text(tr("Capture after (PgDn)")).clicked() {
                step = Some(1);
            }
            if ui.add_enabled(n > 0, egui::Button::new("▶|")).on_hover_text(tr("Last capture")).clicked() {
                go = Some(n.saturating_sub(1));
            }
            // Digits differ in width: the room is that of the widest number, so that the
            // buttons after it do not move while stepping or while captures come in.
            let number = place.map_or("–".into(), |p| (p.0 + 1).to_string());
            let digits = n.to_string().len().max(4);
            let widest = ["0", "8"].map(|d| fill(tr("{} of {}"), &[&d.repeat(digits), &d.repeat(digits)]));
            let room =
                widest.iter().map(|t| text_width(ui, t, egui::TextStyle::Body.resolve(ui.style()))).fold(0.0, f32::max);
            let label = egui::Label::new(fill(tr("{} of {}"), &[&number, &n])).extend();
            ui.add_sized([room, ui.spacing().interact_size.y], label);
            let mut playing = self.playing.is_some();
            let word = if playing { tr("■ Stop") } else { tr("▶ Play") };
            let words = [tr("■ Stop"), tr("▶ Play")];
            let wide = words.iter().map(|w| text_width(ui, w, egui::FontId::proportional(13.0))).fold(0.0, f32::max)
                + 2.0 * ui.spacing().button_padding.x;
            play = ui.add_enabled_ui(n > 1, |ui| ui_kit::chip_wide(ui, pal, &mut playing, word, wide).changed()).inner;
            ui_kit::pick(ui, "play_rate", 58.0, &mut self.play_rate, &PLAY_RATES, |r| format!("{r}/s"));
            ui_kit::chip(ui, pal, &mut self.show_search, tr("Search…"))
                .on_hover_text(tr("Find edges, pulses, runts or unusual readings in what is kept"));
            save = ui.add_enabled(n > 0, egui::Button::new(tr("Save series…"))).clicked();
            open = ui.button(tr("Open series…")).clicked();
            clear = ui.button(tr("Clear")).clicked();
            if self.opened.is_none() {
                live = ui.add_enabled(looking, egui::Button::new(tr("Back to live"))).clicked();
            }
        });
        let text = self.strip_text(oldest, newest, file);
        ui.add(egui::Label::new(RichText::new(text).weak().small()).truncate())
            .on_hover_text(tr("Between two captures the scope does not look: that is the dead time"));
        let to = self.strip(ui, oldest, newest);
        if live {
            self.back_to_live();
        } else if clear {
            self.back_to_live();
            self.clear_looking_back();
        } else if play {
            self.toggle_play();
        } else if let Some(by) = step {
            self.playing = None;
            self.step_capture(by);
        } else if let Some(i) = go {
            self.playing = None;
            self.show_mark(i);
        } else if let Some(at) = to {
            self.playing = None;
            self.scroll_to(at);
        }
        if open {
            self.open_capture();
        }
        if save {
            self.save_series = Some(false);
        }
        // The strip goes on also while no capture comes.
        if self.st().running {
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        }
        ui.separator();
    }

    /// The line above the strip: where the screen is, and how much of the time the
    /// captures saw.
    fn strip_text(&self, oldest: f64, newest: f64, file: Option<Loaded>) -> String {
        let timed = file.is_none_or(|f| f.timed);
        let mut text = Vec::new();
        if let Some(scroll) = &self.scroll {
            let how = self.frame.as_ref().map_or(String::new(), |f| {
                let s = &f.settings;
                let mut how: Vec<String> = (0..2)
                    .filter(|&c| s.ch[c].on)
                    .map(|c| format!("CH{} {}/div", c + 1, fmt_knob(s.ch[c].vdiv(), s.ch[c].unit())))
                    .collect();
                how.push(format!("{}S/s", fmt_si(1.0 / f.dt, "")));
                how.join(", ")
            });
            if timed {
                let at = self.frame.as_ref().filter(|_| scroll.capture.is_some()).map_or(scroll.at, |f| f.time);
                let args: [&dyn std::fmt::Display; 2] = [&span_text(newest - at), &acquisition::clock_text(at)];
                text.push(fill(tr("{} before the newest ({} UTC)"), &args));
            }
            text.push(how);
        } else {
            text.push(fill(tr("{} kept"), &[&span_text(newest - oldest)]));
        }
        let place = self.mark_place();
        let timeline = self.shared.timeline.lock().unwrap();
        if timed
            && let Some((i, _)) = place
            && i > 0
        {
            let step = timeline.marks()[i].trigger() - timeline.marks()[i - 1].trigger();
            text.push(fill(tr("{} after the one before"), &[&fmt_si(step.max(0.0), "s")]));
        }
        // Over what the strip shows.
        let right = self.scroll.as_ref().map_or(newest, |s| s.end);
        let left = (right - self.strip_span(newest - oldest)).max(oldest);
        let marks = timeline.marks_between(left, right).len();
        if timed && marks > 1 && right > left {
            let seen = (timeline.seen(left, right) / (right - left)).min(1.0);
            let percent = match seen * 100.0 {
                p if p < 1.0 => format!("{p:.3}"),
                p if p < 10.0 => format!("{p:.1}"),
                p => format!("{p:.0}"),
            };
            let rate = format!("{:.1}", marks as f64 / (right - left));
            text.push(fill(tr("{} captures a second, {} % of the time seen"), &[&rate, &percent]));
        }
        text.join("   ")
    }

    /// The times at the two ends of the strip.
    pub(super) fn strip_range(&self) -> Option<(f64, f64)> {
        let (oldest, newest) = self.shared.timeline.lock().unwrap().span()?;
        let right = self.scroll.as_ref().map_or(newest, |s| s.end);
        Some((right - self.strip_span(newest - oldest), right + 1e-3))
    }

    /// The captures that are saved: all, or those the strip shows.
    fn series_range(&self, all: bool) -> std::ops::Range<usize> {
        let Some((from, to)) = self.strip_range() else { return 0..0 };
        let timeline = self.shared.timeline.lock().unwrap();
        match all {
            true => 0..timeline.marks().len(),
            false => timeline.marks_between(from, to),
        }
    }

    /// Which captures to write to a file: asked before the file's name.
    pub(super) fn save_series_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut all) = self.save_series else { return };
        let pal = self.ui_pal();
        let chosen = self.series_range(all);
        // A line of text for each sample, of about twenty characters.
        let bytes: usize = {
            let timeline = self.shared.timeline.lock().unwrap();
            timeline.marks().range(chosen.clone()).map(|m| m.len * 20).sum()
        };
        let (mut save, mut cancel) = (false, false);
        let modal = ui_kit::dialog(ctx, egui::Id::unique("save series"), 420.0, tr("Save series"), |ui| {
            let ranges = [(false, RichText::new(tr("What the strip shows"))), (true, RichText::new(tr("Everything")))];
            ui_kit::segmented(ui, pal, &mut all, &ranges);
            ui.add_space(6.0);
            let size = format!("{:.0}", (bytes as f64 / 1e6).max(1.0));
            ui.label(fill(
                tr("{} captures, in one CSV file of about {} MB; Open capture reads it."),
                &[&chosen.len(), &size],
            ));
            ui.label(RichText::new(tr("The signal between captures is not written.")).weak());
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                save = ui.add_enabled(!chosen.is_empty(), egui::Button::new(tr("Save…"))).clicked();
                cancel = ui.button(tr("Cancel")).clicked();
            });
        });
        self.save_series = (!(save || cancel || modal.should_close())).then_some(all);
        if save {
            let chosen = self.series_range(all);
            let text = {
                let timeline = self.shared.timeline.lock().unwrap();
                let frames: Vec<Frame> = chosen.filter_map(|i| timeline.capture(i)).collect();
                export::to_series(frames.iter())
            };
            self.save_text(text, "series.csv");
        }
    }

    /// The signal over time, and where the screen is on it. Returns the time clicked
    /// or dragged to.
    fn strip(&mut self, ui: &mut Ui, oldest: f64, newest: f64) -> Option<f64> {
        let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), HEIGHT), Sense::click_and_drag());
        let pal = self.screen_pal();
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 3.0, pal.background);
        let span = self.strip_span(newest - oldest);
        let right = self.scroll.as_ref().map_or(newest, |s| s.end);
        let left = right - span;
        let x_of = |t: f64| rect.left() + ((t - left) / span) as f32 * rect.width();

        let colours = self.screen_colours();
        let columns = rect.width().max(1.0) as usize;
        let st = *self.st();
        let div = rect.height() / VDIVS as f32;
        for c in 0..2 {
            if !st.ch[c].on {
                continue;
            }
            let seen = self.shared.timeline.lock().unwrap().envelope(c, left, right, columns);
            let cs = &st.ch[c];
            let y = |v: f32| {
                let divisions = (v as f64 / cs.vdiv() + cs.offset_div) as f32;
                (rect.center().y - divisions * div).clamp(rect.top(), rect.bottom())
            };
            let stroke = Stroke::new(1.0, colours.ch(c).gamma_multiply(0.85));
            for (k, column) in seen.iter().enumerate() {
                if let Some((low, high)) = *column {
                    let x = rect.left() + k as f32 + 0.5;
                    let (top, bottom) = (y(high), y(low));
                    painter.vline(x, top - 0.5..=bottom.max(top) + 0.5, stroke);
                }
            }
        }
        // Captures that failed the mask or that the software trigger caught.
        {
            let timeline = self.shared.timeline.lock().unwrap();
            for m in timeline.marks().range(timeline.marks_between(left, right)) {
                let colour = match (m.flags.failed, m.flags.matched) {
                    (true, _) => pal.stop,
                    (_, true) => pal.cursor,
                    _ => continue,
                };
                let x = x_of(m.trigger());
                painter.vline(x, rect.bottom() - 7.0..=rect.bottom(), Stroke::new(2.0, colour));
            }
        }
        if let Some(scroll) = &self.scroll {
            let tdiv = match scroll.capture {
                Some(_) => self.frame.as_ref().map_or(self.st().tdiv(), |f| f.settings.tdiv()),
                None => self.st().tdiv(),
            };
            let half = HDIVS * tdiv / 2.0;
            let (a, b) = (x_of(scroll.at - half), x_of(scroll.at + half));
            let wide = (b - a).max(2.0);
            let place = Rect::from_min_size(pos2((a + b - wide) / 2.0, rect.top()), vec2(wide, rect.height()));
            painter.rect_filled(place, 1.0, pal.cursor.gamma_multiply(0.25));
            let outline = Stroke::new(1.5, pal.text);
            painter.rect_stroke(place.expand2(vec2(1.5, 0.0)), 2.0, outline, egui::StrokeKind::Inside);
        }
        let ago = format!("−{}", span_text(newest - left));
        pal.overlay_box(&painter, rect.left_top() + vec2(3.0, 2.0), Align2::LEFT_TOP, &ago, pal.ink2);
        let end = match newest - right {
            gone if gone < 0.05 => tr("now").to_string(),
            gone => format!("−{}", span_text(gone)),
        };
        pal.overlay_box(&painter, rect.right_top() + vec2(-3.0, 2.0), Align2::RIGHT_TOP, &end, pal.ink2);

        if response.hovered() {
            // The wheel changes how much the strip shows, sideways it moves along.
            let wheel = ui.input(|i| i.smooth_scroll_delta);
            if wheel.x.abs() > wheel.y.abs() {
                if let Some(scroll) = &mut self.scroll {
                    let moved = scroll.end - (wheel.x / rect.width()) as f64 * span;
                    scroll.end = moved.max(oldest + span).min(newest);
                }
            } else {
                let notch = ui.input(|i| {
                    i.events.iter().find_map(|e| match e {
                        egui::Event::MouseWheel { delta, .. } if delta.y != 0.0 => Some(delta.y),
                        _ => None,
                    })
                });
                if let Some(turn) = notch {
                    let i = self.s.scroll_span.min(SPANS.len() - 1);
                    self.s.scroll_span = if turn < 0.0 { (i + 1).min(SPANS.len() - 1) } else { i.saturating_sub(1) };
                }
            }
        }
        let pointer = response.interact_pointer_pos()?;
        (response.clicked() || response.dragged())
            .then(|| left + ((pointer.x - rect.left()) / rect.width()).clamp(0.0, 1.0) as f64 * span)
    }

    /// The rows of the preferences.
    pub(super) fn scrollback_rows(&mut self, ui: &mut Ui) {
        let pal = self.ui_pal();
        ui_kit::toggle_row(ui, pal, &mut self.s.scrollback, tr("Always-on scrollback"));
        ui.label(
            RichText::new(tr("Keeps the signal between captures too. At 5 ms/div and slower it is then read \
                              without gaps and triggered by the program, and the multi port gives no trigger \
                              pulses. Off: only captures are kept."))
            .weak(),
        );
        ui.add_space(6.0);
        ui_kit::line(ui, pal, 0.0, tr("Memory"), |ui| {
            let name = |&mb: &usize| if mb < 1024 { format!("{mb} MB") } else { format!("{} GB", mb / 1024) };
            ui_kit::pick(ui, "memory_mb", 100.0, &mut self.s.memory_mb, &MEGABYTES, name);
        });
        let bytes = self.shared.timeline.lock().unwrap().bytes();
        ui.horizontal(|ui| {
            ui.label(fill(tr("{} MB in use"), &[&format!("{:.1}", bytes as f64 / 1e6)]));
            if ui.add_enabled(bytes > 0, egui::Button::new(tr("Clear"))).clicked() {
                self.back_to_live();
                self.clear_looking_back();
            }
        });
    }

    /// Pass the preference on to the capture thread.
    pub(super) fn push_scrollback(&mut self) {
        let on = self.s.scrollback;
        if self.shared.scrollback.swap(on, Ordering::Relaxed) != on {
            self.shared.generation.fetch_add(1, Ordering::Release);
        }
    }
}
