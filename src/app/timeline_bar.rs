//! The always-on scrollback: a strip of time under the screen to drag back through
//! while the scope goes on, and the part of it the screen then shows.

use std::sync::atomic::Ordering;
use std::time::Duration;

use super::trend::span_text;
use super::ui_kit;
use super::*;
use crate::lang::{fill, tr};
use crate::timeline::View;

/// Stretches of time the strip can show, in seconds; 0 is all there is.
const SPANS: [f64; 4] = [10.0, 60.0, 300.0, 0.0];
/// Most samples of a channel put on screen at once.
const MOST_SHOWN: usize = 200_000;
const HEIGHT: f32 = 40.0;
/// Numbers for the frames made here, clear of those of captures.
const NUMBERS: u64 = 1 << 62;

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
}

impl OscApp {
    /// Look at the signal around time `at`. The scope goes on.
    pub(super) fn scroll_to(&mut self, at: f64) {
        let Some((oldest, newest)) = self.shared.timeline.lock().unwrap().span() else { return };
        let at = at.clamp(oldest, newest);
        if self.scroll.is_none() {
            self.cancel_auto_set();
            (self.viewing, self.playing) = (None, None);
            self.history.clear();
            let live = self.shared.latest.lock().unwrap().clone().or_else(|| self.frame.clone());
            self.scroll = Some(Scroll { at, end: newest, live, ran: self.st().running, made_for: None });
        }
        let span = self.strip_span(newest - oldest);
        let Some(scroll) = &mut self.scroll else { return };
        scroll.at = at;
        // The strip moves along when the place leaves it.
        if at > scroll.end || at < scroll.end - span {
            scroll.end = (at + span / 2.0).min(newest);
        }
        self.show_scrolled();
    }

    /// Back to the live signal.
    pub(super) fn back_to_live(&mut self) {
        let Some(scroll) = self.scroll.take() else { return };
        self.frame = scroll.live;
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
        let wanted = self.s.scrollback
            && !started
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
        let at = scroll.at;
        if scroll.made_for == Some((at, settings)) {
            return;
        }
        let seconds = HDIVS * settings.tdiv();
        // The screen's middle is `hpos` away from the trigger point.
        let view = self.shared.timeline.lock().unwrap().view(at, seconds, MOST_SHOWN);
        let Some(view) = view else { return };
        self.scrolled_frames += 1;
        let frame = self.frame_of(view, at, &settings);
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
        let corrections = self.shared.corrections.lock().unwrap().clone();
        acquisition::filter(&settings, &corrections, view.dt, &mut ch, &mut unprocessed);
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
        if !self.s.scrollback || self.opened.is_some() {
            return;
        }
        let Some((oldest, newest)) = self.shared.timeline.lock().unwrap().span() else { return };
        let mut step = None;
        let mut live = false;
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr("Scrollback")).semibold())
                .on_hover_text(tr("Drag along the strip to look back; the scope goes on"));
            let names = [tr("10 s"), tr("1 min"), tr("5 min"), tr("All")];
            ui_kit::pick(ui, "scroll_span", 70.0, &mut self.s.scroll_span, &[0, 1, 2, 3], |&i| {
                names[i.min(3)].to_string()
            });
            if ui.button("◀").on_hover_text(tr("Half a screen or one capture back")).clicked() {
                step = Some(-1.0);
            }
            if ui.add_enabled(self.scroll.is_some(), egui::Button::new("▶")).clicked() {
                step = Some(1.0);
            }
            if ui.add_enabled(self.scroll.is_some(), egui::Button::new(tr("Back to live"))).clicked() {
                live = true;
            }
            let text = match &self.scroll {
                Some(scroll) => {
                    let settings = self.frame.as_ref().map(|f| f.settings);
                    let how = settings.map_or(String::new(), |s| {
                        let mut how: Vec<String> = (0..2)
                            .filter(|&c| s.ch[c].on)
                            .map(|c| format!("CH{} {}/div", c + 1, fmt_knob(s.ch[c].vdiv(), s.ch[c].unit())))
                            .collect();
                        how.push(format!("{}S/s", fmt_si(s.sample_rate(), "")));
                        how.join(", ")
                    });
                    fill(
                        tr("{} before now ({} UTC)   {}"),
                        &[&span_text(newest - scroll.at), &acquisition::clock_text(scroll.at), &how],
                    )
                }
                None => fill(tr("{} kept"), &[&span_text(newest - oldest)]),
            };
            ui.add(egui::Label::new(RichText::new(text).weak().small()).truncate());
        });
        let to = self.strip(ui, oldest, newest);
        if live {
            self.back_to_live();
        } else if let Some(way) = step {
            self.step_scroll(way);
        } else if let Some(at) = to {
            self.scroll_to(at);
        }
        // The strip goes on also while no capture comes.
        if self.st().running {
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        }
        ui.separator();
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
        if let Some(scroll) = &self.scroll {
            let half = HDIVS * self.st().tdiv() / 2.0;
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
            RichText::new(tr("Keeps what the scope has seen in memory (at most 256 MB), to drag back through \
                              while it goes on. At 5 ms/div and slower the signal is read without gaps and \
                              triggered by the program, and the multi port gives no trigger pulses."))
            .weak(),
        );
        ui.add_space(6.0);
        let bytes = self.shared.timeline.lock().unwrap().bytes();
        ui.horizontal(|ui| {
            ui.label(fill(tr("{} MB in use"), &[&format!("{:.1}", bytes as f64 / 1e6)]));
            if ui.add_enabled(bytes > 0, egui::Button::new(tr("Clear"))).clicked() {
                self.back_to_live();
                self.shared.timeline.lock().unwrap().clear();
            }
        });
    }

    /// Pass the preference on to the capture thread.
    pub(super) fn push_scrollback(&mut self) {
        // An opened capture is not live: nothing arrives to be kept anyway.
        let on = self.s.scrollback;
        if self.shared.scrollback.swap(on, Ordering::Relaxed) != on {
            self.shared.generation.fetch_add(1, Ordering::Release);
            if !on {
                self.back_to_live();
                self.shared.timeline.lock().unwrap().clear();
            }
        }
    }
}
