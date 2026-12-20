//! Looking back: a strip of time under the screen to drag back through while the
//! scope goes on, with the captures marked on it, and what the screen then shows:
//! a capture, or a stretch of the signal between them.

use crate::settings::MAX_CHANNELS;
use std::time::Duration;

use super::corner::{self, Corner};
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
/// Seconds back over which the status pill's share of the time is taken, and the
/// least there must be of them.
const SEEN_OVER: f64 = 10.0;
const SEEN_LEAST: f64 = 1.0;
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
    /// Seconds the strip shows after zooming in on a stretch of it, instead of one of
    /// the spans to pick.
    zoom: Option<f64>,
    /// The time on the clock of the trigger point of what is on screen; for a stretch,
    /// of the screen's t = 0, which moves no more once it is there.
    pub(super) zero: f64,
}

/// What is looked at, to come back to.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Looked {
    at: f64,
    capture: Option<u64>,
    zero: f64,
}

impl Scroll {
    pub(super) fn looked(&self) -> Looked {
        Looked { at: self.at, capture: self.capture, zero: self.zero }
    }
}

/// What was done on the strip.
enum OnStrip {
    /// Clicked or dragged to this time.
    Go(f64),
    /// A stretch picked to zoom in on.
    Zoom(f64, f64),
}

fn text_width(ui: &Ui, text: &str, font: egui::FontId) -> f32 {
    ui.painter().layout_no_wrap(text.to_string(), font, egui::Color32::WHITE).size().x
}

/// Looking back: the captures kept, the place on the scrollback strip and playing.
pub(super) struct State {
    pub(super) history: std::collections::VecDeque<Arc<Frame>>,
    /// Looking back along the scrollback, and the frames made for it so far.
    pub(super) scroll: Option<timeline_bar::Scroll>,
    pub(super) scrolled_frames: u64,
    /// The dialog that asks which captures to save is open: everything, or what the
    /// strip shows.
    pub(super) save_series: Option<bool>,
    /// When the last step of playing the captures was taken.
    pub(super) playing: Option<Instant>,
    /// A stretch being picked on the scrollback strip to zoom in on: where the drag
    /// began and where it is, in seconds.
    pub(super) strip_select: Option<(f64, f64)>,
    /// Captures played per second.
    pub(super) play_rate: f64,
}

impl Default for State {
    fn default() -> Self {
        State {
            history: Default::default(),
            scroll: None,
            scrolled_frames: 0,
            save_series: None,
            playing: None,
            strip_select: None,
            play_rate: 10.0,
        }
    }
}

impl State {
    /// What is on screen is no longer enough for the view: it is cut from the recording.
    pub(super) fn cut_stretch(&mut self) {
        if let Some(scroll) = &mut self.scroll {
            (scroll.capture, scroll.made_for) = (None, None);
        }
    }
}

impl OscApp {
    /// Look at the signal around time `at`. The scope goes on.
    pub(super) fn scroll_to(&mut self, at: f64) {
        let Some((oldest, newest)) = self.core().timeline().read().span() else { return };
        let at = at.clamp(oldest, newest);
        let mark = self.core().timeline().read().mark_at(at);
        match mark {
            Some(i) => self.show_mark(i),
            None => self.look_at(at, None),
        }
    }

    /// Put capture `i` on screen, counted from the oldest.
    pub(super) fn show_mark(&mut self, i: usize) {
        let found = {
            let timeline = self.core().timeline().read();
            let i = i.min(timeline.marks().len().saturating_sub(1));
            timeline.marks().get(i).map(|m| (m.start + m.len as f64 * m.dt / 2.0, m.seq))
        };
        if let Some((middle, seq)) = found {
            self.look_at(middle, Some(seq));
        }
    }

    /// Put the capture numbered `seq` on screen, if it is still there.
    pub(super) fn show_seq(&mut self, seq: u64) -> bool {
        let at = self.core().timeline().read().position(seq);
        at.inspect(|&i| self.show_mark(i)).is_some()
    }

    pub(super) fn look_at(&mut self, at: f64, capture: Option<u64>) {
        let Some((_, newest)) = self.core().timeline().read().span() else { return };
        // Chosen: nothing to go back to, and a stretch starts where it is put.
        self.forget_origin();
        if capture.is_none() {
            self.pan.by = 0.0;
        }
        self.start_looking(at, newest);
        let middle = (self.st().t_left() + self.st().t_right()) / 2.0;
        let Some(scroll) = &mut self.past.scroll else { return };
        (scroll.at, scroll.capture, scroll.zero) = (at, capture, at - middle);
        scroll.made_for = None;
        self.show_scrolled();
    }

    /// Stop following the live signal, the screen as it is.
    fn start_looking(&mut self, at: f64, newest: f64) {
        if self.past.scroll.is_some() {
            return;
        }
        self.cancel_auto_set();
        self.past.history.clear();
        let live = match self.opened {
            Some(_) => self.frame.clone(),
            None => self.core().latest().or_else(|| self.frame.clone()),
        };
        let ran = self.st().running;
        let scroll = Scroll { at, end: newest, live, ran, made_for: None, capture: None, zoom: None, zero: at };
        self.past.scroll = Some(scroll);
    }

    /// Look back at the capture on screen, whose trigger point was at `zero`: it stays
    /// where it is, to be moved from there.
    pub(super) fn hold(&mut self, zero: f64) {
        if self.past.scroll.is_some() {
            return;
        }
        let Some(f) = self.frame.clone() else { return };
        let Some((_, newest)) = self.core().timeline().read().span() else { return };
        let len = f.ch.iter().flatten().map(Vec::len).max().unwrap_or(0);
        let at = zero + f.t0 + len as f64 * f.dt / 2.0;
        let marked = self.core().timeline().read().position(f.seq).is_some();
        self.start_looking(at, newest);
        let settings = *self.st();
        if let Some(scroll) = &mut self.past.scroll {
            (scroll.zero, scroll.capture) = (zero, marked.then_some(f.seq));
            scroll.made_for = marked.then_some((at, settings));
        }
    }

    /// Look back again at what was looked at before.
    pub(super) fn look_back_at(&mut self, looked: Looked) {
        let Some(scroll) = &mut self.past.scroll else { return };
        (scroll.at, scroll.capture, scroll.zero) = (looked.at, looked.capture, looked.zero);
        scroll.made_for = None;
    }

    /// Which capture of how many is on screen. `None` for a stretch between them, and
    /// for the live signal while it runs.
    pub(super) fn mark_place(&self) -> Option<(usize, usize)> {
        let seq = match &self.past.scroll {
            Some(scroll) => scroll.capture?,
            None => self.frame.as_ref().filter(|_| !self.st().running)?.seq,
        };
        let timeline = self.core().timeline().read();
        Some((timeline.position(seq)?, timeline.marks().len()))
    }

    /// One or more captures back (negative) or forth from what is on screen. Where
    /// nothing is marked, half a screen.
    pub(super) fn step_capture(&mut self, by: isize) {
        let n = self.core().timeline().read().marks().len();
        if n == 0 {
            return self.step_scroll(by.signum() as f64);
        }
        let at = match (self.mark_place(), &self.past.scroll) {
            (Some((i, _)), _) => i as isize,
            // Between two captures: the next one that way is one step.
            (None, Some(scroll)) => {
                let after = self.core().timeline().read().marks_between(f64::MIN, scroll.at).end as isize;
                if by < 0 { after } else { after - 1 }
            }
            // From the newest, which is on screen.
            (None, None) => n as isize - 1,
        };
        self.show_mark((at + by).clamp(0, n as isize - 1) as usize);
    }

    /// Take the next step of playing the captures when it is due.
    pub(super) fn play_captures(&mut self, ctx: &egui::Context) {
        let Some(last) = self.past.playing else { return };
        let Some((i, n)) = self.mark_place().filter(|&(i, n)| i + 1 < n) else {
            self.past.playing = None;
            return;
        };
        let wait = Duration::from_secs_f64(1.0 / self.past.play_rate);
        if last.elapsed() >= wait {
            self.show_mark((i + 1).min(n - 1));
            self.past.playing = Some(Instant::now());
        }
        ctx.request_repaint_after(wait.saturating_sub(last.elapsed()));
    }

    /// Start or stop playing, from the first capture when at the end.
    fn toggle_play(&mut self) {
        if self.past.playing.take().is_some() {
            return;
        }
        if self.mark_place().is_none_or(|(i, n)| i + 1 >= n) {
            self.show_mark(0);
        }
        self.past.playing = Some(Instant::now());
    }

    /// Forget everything there is to look back at.
    pub(super) fn clear_looking_back(&mut self) {
        self.core().send(Command::ClearTimeline);
        self.core().send(Command::ClearRecent);
        (self.past.scroll, self.past.playing) = (None, None);
        self.forget_origin();
    }

    /// Back to the live signal.
    pub(super) fn back_to_live(&mut self) {
        let Some(scroll) = self.past.scroll.take() else { return };
        self.frame = scroll.live;
        self.past.playing = None;
        self.analyzed = None;
        self.past.history.clear();
        self.pan_back();
    }

    /// How far back the screen is, in seconds.
    pub(super) fn scrolled_back(&self) -> Option<f64> {
        let at = self.past.scroll.as_ref()?.at;
        let (_, newest) = self.core().timeline().read().span()?;
        Some((newest - at).max(0.0))
    }

    /// Whether the screen is still to show the timeline, after what has happened since.
    pub(super) fn keep_scroll(&mut self) -> bool {
        let running = self.st().running;
        let Some(scroll) = &mut self.past.scroll else { return false };
        let ran = std::mem::replace(&mut scroll.ran, running);
        let started = running && !ran;
        // What needs new captures takes the screen back.
        let wanted = !started
            && self.auto.is_none()
            && self.selftest.running.is_none()
            && self.bode.running.is_none()
            && !self.core().timeline().read().is_empty();
        if wanted {
            self.show_scrolled();
        } else {
            self.back_to_live();
        }
        wanted
    }

    /// Put what is looked at on screen, when the place or the settings have changed,
    /// and have the strip follow it.
    pub(super) fn show_scrolled(&mut self) {
        self.note_recorded();
        let settings = *self.st();
        let panned = self.panned();
        let Some(scroll) = &self.past.scroll else { return };
        let capture = scroll.capture;
        // The time at the screen's middle: of a stretch from where it was put and how
        // far it was moved, of a capture from its own middle.
        let at = match capture {
            None => scroll.zero + panned + (settings.t_left() + settings.t_right()) / 2.0,
            Some(seq) => {
                let timeline = self.core().timeline().read();
                let mark = timeline.position(seq).map(|i| &timeline.marks()[i]);
                mark.map_or(scroll.at, |m| m.start + m.len as f64 * m.dt / 2.0 + panned)
            }
        };
        let moved = at != scroll.at;
        // A stretch held at the end of a recording that goes on is not to creep after it.
        if capture.is_none() {
            self.pan.by = panned;
        }
        let made = scroll.made_for.is_some_and(|made| capture.is_some() || made == (at, settings));
        let frame = match capture {
            _ if made => None,
            // A capture is shown as it was.
            Some(seq) => {
                let timeline = self.core().timeline().read();
                // One that has left the memory meanwhile stays on screen.
                timeline.position(seq).and_then(|i| timeline.capture(i))
            }
            // A stretch follows the screen's settings.
            None => {
                let seconds = HDIVS * settings.tdiv();
                let view = self.core().timeline().read().view(at, seconds, MOST_SHOWN);
                view.map(|view| {
                    self.past.scrolled_frames += 1;
                    let zero = self.past.scroll.as_ref().map_or(at, |s| s.zero);
                    self.frame_of(view, zero, &settings)
                })
            }
        };
        if let Some(scroll) = &self.past.scroll
            && moved
        {
            self.keep_in_strip(at, scroll.end);
        }
        let Some(scroll) = &mut self.past.scroll else { return };
        scroll.at = at;
        let Some(frame) = frame else { return };
        scroll.made_for = Some((at, settings));
        // A capture has its own trigger point; a stretch comes out where it was.
        let len = frame.ch.iter().flatten().map(Vec::len).max().unwrap_or(0);
        scroll.zero = frame.time - len as f64 * frame.dt - frame.t0;
        self.frame = Some(Arc::new(frame));
        self.analyzed = None;
        self.note_recorded();
    }

    /// The strip moves along when the place leaves it.
    fn keep_in_strip(&mut self, at: f64, end: f64) {
        let Some((oldest, newest)) = self.core().timeline().read().span() else { return };
        let span = self.strip_span(newest - oldest);
        if let Some(scroll) = &mut self.past.scroll
            && (at > end || at < end - span)
        {
            scroll.end = (at + span / 2.0).min(newest);
        }
    }

    /// A stretch of the timeline as a capture, filtered as its settings ask.
    fn frame_of(&self, view: View, zero: f64, now: &Settings) -> Frame {
        let mut settings = view.made.settings;
        let mut ch: [Option<Vec<f32>>; MAX_CHANNELS] = std::array::from_fn(|c| {
            view.ch[c].as_ref().map(|d| {
                d.iter().map(|&x| settings.ch[c].volts_at(x as f64, settings.counts_per_div()) as f32).collect()
            })
        });
        let mut unprocessed = Default::default();
        acquisition::filter(&settings, &view.made.corrections, view.dt, &mut ch, &mut unprocessed);
        let len = ch.iter().flatten().map(Vec::len).max().unwrap_or(0);
        let (t0, triggered) = match view.capture {
            Some(capture) => capture,
            // The stretch lies where it was on the timeline.
            None => {
                (settings.time_per_div, settings.hpos) = (now.time_per_div, now.hpos);
                (view.start - zero, false)
            }
        };
        Frame {
            dt: view.dt,
            t0,
            ch,
            hw_freq: Default::default(),
            triggered,
            rolling: false,
            source: view.made.source,
            seq: NUMBERS + self.past.scrolled_frames,
            time: view.start + len as f64 * view.dt,
            settings,
            unprocessed,
            overload: [false; MAX_CHANNELS],
        }
    }

    /// Seconds from one end of the strip to the other, of `all` that there are.
    fn strip_span(&self, all: f64) -> f64 {
        if let Some(zoom) = self.past.scroll.as_ref().and_then(|s| s.zoom) {
            return zoom;
        }
        match SPANS[self.s.scroll_span.min(SPANS.len() - 1)] {
            0.0 => all.max(1.0),
            span => span,
        }
    }

    /// Let the strip show the stretch from `a` to `b` (at least a screen's worth), and
    /// the screen its middle.
    pub(super) fn zoom_strip(&mut self, a: f64, b: f64) {
        let Some((oldest, newest)) = self.core().timeline().read().span() else { return };
        let screen = HDIVS * self.st().tdiv();
        let (a, b) = (a.max(oldest), b.min(newest));
        let middle = (a + b) / 2.0;
        let span = (b - a).max(screen);
        self.past.playing = None;
        self.scroll_to(middle);
        if let Some(scroll) = &mut self.past.scroll {
            scroll.zoom = Some(span);
            scroll.end = (middle + span / 2.0).min(newest);
        }
    }

    /// A step back (-1) or forth (1): half a screen, or to the next capture.
    pub(super) fn step_scroll(&mut self, way: f64) {
        self.step_screens(way * 0.5);
    }

    /// Back (negative) or forth by screens' widths of time, at least to the next
    /// capture. From the live signal, from the newest screen's worth.
    pub(super) fn step_screens(&mut self, screens: f64) {
        let screen = HDIVS * self.st().tdiv();
        let at = {
            let timeline = self.core().timeline().read();
            let Some((_, newest)) = timeline.span() else { return };
            let from = self.past.scroll.as_ref().map_or(newest - screen / 2.0, |s| s.at);
            timeline.step(from, screens * screen)
        };
        self.past.playing = None;
        self.scroll_to(at);
    }

    /// To the oldest that is kept: its first capture, or the start of the signal.
    pub(super) fn go_to_oldest(&mut self) {
        let Some((oldest, _)) = self.core().timeline().read().span() else { return };
        self.past.playing = None;
        self.scroll_to(oldest + HDIVS * self.st().tdiv() / 2.0);
    }

    /// The strip under the screen, in a card of its own.
    pub(super) fn timeline_bar(&mut self, ui: &mut Ui) {
        let pal = self.ui_pal();
        // No margin at the sides and below: the strip fills the card, its ends in line
        // with the graphs' edges.
        let card = egui::Frame::NONE
            .fill(pal.card)
            .stroke(Stroke::new(1.0, pal.line))
            .corner_radius(CornerRadius::same(theme::RADIUS_CARD));
        card.show(ui, |ui| {
            ui.set_width(ui.available_width());
            let corner = ui.max_rect().right_top() + vec2(-6.0, 8.0);
            self.scrollback_body(ui);
            if views::card_close(ui, pal, corner, "scrollback") {
                self.s.parts.strip = false;
            }
        });
    }

    /// The rows of the card beside its strip.
    fn scrollback_head<R>(ui: &mut Ui, below: i8, body: impl FnOnce(&mut Ui) -> R) -> R {
        let margin = egui::Margin { left: 8, right: 8, top: 8, bottom: below };
        egui::Frame::NONE
            .inner_margin(margin)
            .show(ui, |ui| {
                // The first row ends before the card's ×.
                ui.set_max_width(ui.available_width() - views::CLOSE_ROOM);
                body(ui)
            })
            .inner
    }

    fn scrollback_body(&mut self, ui: &mut Ui) {
        let file = self.core().timeline().read().loaded();
        let span = self.core().timeline().read().span();
        // A single opened capture has nothing to look back at, and with nothing kept
        // only an opened series does.
        let nothing = file.is_none() && (self.opened.is_some() || self.keeping() == Keep::Nothing);
        let Some((oldest, newest)) = span.filter(|_| !nothing) else {
            self.scrollback_stub(ui);
            return;
        };
        let n = self.core().timeline().read().marks().len();
        let place = self.mark_place();
        let pal = self.ui_pal();
        let mut step = None;
        let mut go = None;
        let (mut live, mut play, mut save, mut clear, mut open) = (false, false, false, false, false);
        let looking = self.past.scroll.is_some();
        Self::scrollback_head(ui, 0, |ui| {
            self.roll_notice(ui);
            ui.horizontal_wrapped(|ui| {
                self.scrollback_corner(ui);
                ui.label(RichText::new(tr("Scrollback")).semibold()).on_hover_text(tr(
                    "Drag along the strip to look back; the scope goes on. Shift+drag or drag with the right \
                 button to zoom in on a stretch",
                ));
                self.scrollback_span(ui);
                self.scrollback_steps(ui, (n, place), (&mut go, &mut step, &mut play));
                ui_kit::chip(ui, pal, &mut self.open.search, tr("Search…"))
                    .on_hover_text(tr("Find edges, pulses, runts or unusual readings in what is kept"));
                save = ui.add_enabled(n > 0, egui::Button::new(tr("Save series…"))).clicked();
                open = ui.button(tr("Open series…")).clicked();
                clear = ui.button(tr("Clear")).clicked();
                if self.opened.is_none() {
                    live = ui
                        .add_enabled(looking, egui::Button::new(tr("Back to live")))
                        .on_hover_text(tr("Home"))
                        .clicked();
                }
            });
            let text = self.strip_text(oldest, newest, file);
            ui.add(egui::Label::new(RichText::new(text).weak().small()).truncate())
                .on_hover_text(tr("Between two captures the scope does not look: that is the dead time"));
        });
        let on_strip = self.strip(ui, oldest, newest);
        let to = match on_strip {
            Some(OnStrip::Go(at)) => Some(at),
            Some(OnStrip::Zoom(a, b)) => {
                self.zoom_strip(a, b);
                None
            }
            None => None,
        };
        if live {
            self.back_to_live();
        } else if clear {
            self.back_to_live();
            self.clear_looking_back();
        } else if play {
            self.toggle_play();
        } else if let Some(by) = step {
            self.past.playing = None;
            self.step_capture(by);
        } else if let Some(i) = go {
            self.past.playing = None;
            self.show_mark(i);
        } else if let Some(at) = to {
            self.past.playing = None;
            self.scroll_to(at);
        }
        if open {
            self.open_capture();
        }
        if save {
            self.past.save_series = Some(false);
        }
        // The strip goes on also while no capture comes.
        if self.st().running {
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        }
    }

    /// How much the strip shows.
    fn scrollback_span(&mut self, ui: &mut Ui) {
        let names = [tr("10 s"), tr("1 min"), tr("5 min"), tr("All")];
        // Zoomed in on a stretch, the span is its own until another is picked.
        let zoomed = self.past.scroll.as_ref().and_then(|s| s.zoom);
        let before = if zoomed.is_some() { SPANS.len() } else { self.s.scroll_span };
        let mut span = before;
        ui_kit::pick(ui, "scroll_span", 64.0, &mut span, &[0, 1, 2, 3], |&i| match (names.get(i), zoomed) {
            (Some(name), _) => name.to_string(),
            (None, Some(zoom)) => span_text(zoom),
            (None, None) => String::new(),
        });
        if span != before {
            self.s.scroll_span = span.min(SPANS.len() - 1);
            if let Some(scroll) = &mut self.past.scroll {
                scroll.zoom = None;
            }
        }
    }

    /// Stepping through the captures and playing them; `n` of them, at `place`.
    fn scrollback_steps(
        &mut self,
        ui: &mut Ui,
        (n, place): (usize, Option<(usize, usize)>),
        (go, step, play): (&mut Option<usize>, &mut Option<isize>, &mut bool),
    ) {
        let pal = self.ui_pal();
        let looking = self.past.scroll.is_some();
        if ui.button("|◀").on_hover_text(tr("First capture")).clicked() {
            *go = Some(0);
        }
        if ui.button("◀").on_hover_text(tr("Capture before (PgUp)")).clicked() {
            *step = Some(-1);
        }
        if ui.add_enabled(looking, egui::Button::new("▶")).on_hover_text(tr("Capture after (PgDn)")).clicked() {
            *step = Some(1);
        }
        if ui.add_enabled(n > 0, egui::Button::new("▶|")).on_hover_text(tr("Last capture")).clicked() {
            *go = Some(n.saturating_sub(1));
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
        let mut playing = self.past.playing.is_some();
        let word = if playing { tr("■ Stop") } else { tr("▶ Play") };
        let words = [tr("■ Stop"), tr("▶ Play")];
        let wide = words.iter().map(|w| text_width(ui, w, egui::FontId::proportional(13.0))).fold(0.0, f32::max)
            + 2.0 * ui.spacing().button_padding.x;
        *play = ui.add_enabled_ui(n > 1, |ui| ui_kit::chip_wide(ui, pal, &mut playing, word, wide).changed()).inner;
        ui_kit::pick(ui, "play_rate", 58.0, &mut self.past.play_rate, &PLAY_RATES, |r| format!("{r}/s"));
    }

    /// The icon of the scrollback's settings, at the strip's left.
    fn scrollback_corner(&mut self, ui: &mut Ui) {
        let (rect, _) = ui.allocate_exact_size(corner::SIZE, Sense::hover());
        self.corner_button(ui, rect.min, Corner::Scrollback);
    }

    /// What is left of the strip while there is nothing to look back at: its settings
    /// are still reached.
    fn scrollback_stub(&mut self, ui: &mut Ui) {
        Self::scrollback_head(ui, 8, |ui| {
            self.roll_notice(ui);
            ui.horizontal(|ui| {
                self.scrollback_corner(ui);
                let words = match self.keeping() {
                    Keep::Nothing => tr("Scrollback off"),
                    _ => tr("Scrollback"),
                };
                ui.label(RichText::new(words).weak());
            });
        });
    }

    /// Show the strip and open its settings.
    pub(super) fn open_scrollback_settings(&mut self) {
        self.s.parts.strip = true;
        self.open_popup = Some(Corner::Scrollback);
    }

    /// Says that a moving trace of roll mode is not kept with captures only, and
    /// points at the setting that would.
    fn roll_notice(&mut self, ui: &mut Ui) {
        if !self.roll_not_kept() {
            return;
        }
        let pal = self.ui_pal();
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(tr("The moving trace of roll mode is not kept: the scrollback keeps captures only."))
                    .color(pal.ink2),
            );
            if ui.button(tr("Scrollback settings")).clicked() {
                self.open_scrollback_settings();
            }
        });
    }

    /// A moving trace is on screen that the scrollback does not keep, though it keeps
    /// captures.
    pub(super) fn roll_not_kept(&self) -> bool {
        let rolling = self.frame.as_ref().is_some_and(|f| f.rolling);
        rolling && self.past.scroll.is_none() && self.opened.is_none() && self.keeping() == Keep::Captures
    }

    /// The line above the strip: where the screen is, and how much of the time the
    /// captures saw.
    fn strip_text(&self, oldest: f64, newest: f64, file: Option<Loaded>) -> String {
        let timed = file.is_none_or(|f| f.timed);
        let mut text = Vec::new();
        if let Some(scroll) = &self.past.scroll {
            let how = self.frame.as_ref().map_or(String::new(), |f| {
                let s = &f.settings;
                let mut how: Vec<String> = (0..MAX_CHANNELS)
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
        let timeline = self.core().timeline().read();
        if timed
            && let Some((i, _)) = place
            && i > 0
        {
            let step = timeline.marks()[i].trigger() - timeline.marks()[i - 1].trigger();
            text.push(fill(tr("{} after the one before"), &[&fmt_si(step.max(0.0), "s")]));
        }
        // Over what the strip shows.
        let right = self.past.scroll.as_ref().map_or(newest, |s| s.end);
        let left = (right - self.strip_span(newest - oldest)).max(oldest);
        let marks = timeline.marks_between(left, right).len();
        if timed && marks > 1 && right > left {
            let percent = percent_text(timeline.seen(left, right) / (right - left));
            let rate = format!("{:.1}", marks as f64 / (right - left));
            text.push(fill(tr("{} captures a second, {} % of the time seen"), &[&rate, &percent]));
        }
        text.join("   ")
    }

    /// The share of the time the captures see, for the status pill where the strip
    /// does not say it: hidden, or with nothing kept. `None` also while stopped and
    /// where there is no telling.
    pub(super) fn seen_unsaid(&self) -> Option<String> {
        let keep = self.keeping();
        if (self.s.parts.strip && keep != Keep::Nothing) || !self.st().running {
            return None;
        }
        let frame = self.frame.as_ref()?;
        let share = match keep {
            // Nothing to count it from but the rate. Roll mode and a recording read
            // without gaps, and the captures do not say how much.
            Keep::Nothing => {
                if frame.rolling
                    || matches!(self.core().record(), acquisition::RecordState::Running(_))
                    || self.rates.fps <= 0.0
                {
                    return None;
                }
                let samples = frame.ch.iter().flatten().map(Vec::len).max()?;
                self.rates.fps * samples as f64 * frame.dt
            }
            _ if self.roll_not_kept() => return None,
            // As the strip counts it, over the last seconds.
            _ => {
                let timeline = self.core().timeline().read();
                let (oldest, newest) = timeline.span()?;
                let left = (newest - SEEN_OVER).max(oldest);
                if newest - left < SEEN_LEAST {
                    return None;
                }
                timeline.seen(left, newest) / (newest - left)
            }
        };
        Some(percent_text(share))
    }

    /// The times at the two ends of the strip.
    pub(super) fn strip_range(&self) -> Option<(f64, f64)> {
        let (oldest, newest) = self.core().timeline().read().span()?;
        let right = self.past.scroll.as_ref().map_or(newest, |s| s.end);
        Some((right - self.strip_span(newest - oldest), right + 1e-3))
    }

    /// The captures that are saved: all, or those the strip shows.
    fn series_range(&self, all: bool) -> std::ops::Range<usize> {
        let Some((from, to)) = self.strip_range() else { return 0..0 };
        let timeline = self.core().timeline().read();
        match all {
            true => 0..timeline.marks().len(),
            false => timeline.marks_between(from, to),
        }
    }

    /// Which captures to write to a file: asked before the file's name.
    pub(super) fn save_series_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut all) = self.past.save_series else { return };
        let pal = self.ui_pal();
        let chosen = self.series_range(all);
        // A line of text for each sample, of about twenty characters.
        let bytes: usize = {
            let timeline = self.core().timeline().read();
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
        self.past.save_series = (!(save || cancel || modal.should_close())).then_some(all);
        if save {
            let chosen = self.series_range(all);
            let text = {
                let timeline = self.core().timeline().read();
                let frames: Vec<Frame> = chosen.filter_map(|i| timeline.capture(i)).collect();
                export::to_series(frames.iter())
            };
            self.save_text(text, "series.csv");
        }
    }

    /// The signal over time, and where the screen is on it. Returns the time clicked
    /// or dragged to, or the stretch picked with Shift or the right button.
    fn strip(&mut self, ui: &mut Ui, oldest: f64, newest: f64) -> Option<OnStrip> {
        let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), HEIGHT), Sense::click_and_drag());
        let pal = self.screen_pal();
        let painter = ui.painter_at(rect);
        // The card's lower corners are the strip's.
        let round = theme::RADIUS_CARD - 1;
        painter.rect_filled(rect, CornerRadius { nw: 0, ne: 0, sw: round, se: round }, pal.background);
        let span = self.strip_span(newest - oldest);
        let right = self.past.scroll.as_ref().map_or(newest, |s| s.end);
        let left = right - span;
        let x_of = |t: f64| rect.left() + ((t - left) / span) as f32 * rect.width();

        let colours = self.screen_colours();
        let columns = rect.width().max(1.0) as usize;
        let st = *self.st();
        let div = rect.height() / VDIVS as f32;
        for c in 0..MAX_CHANNELS {
            if !st.ch[c].on {
                continue;
            }
            let seen = self.core().timeline().read().envelope(c, left, right, columns);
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
            let timeline = self.core().timeline().read();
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
        if let Some(scroll) = &self.past.scroll {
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
                if let Some(scroll) = &mut self.past.scroll {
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
                    // Out of a zoom, to the spans to pick.
                    if let Some(scroll) = &mut self.past.scroll {
                        scroll.zoom = None;
                    }
                    let i = self.s.scroll_span.min(SPANS.len() - 1);
                    self.s.scroll_span = if turn < 0.0 { (i + 1).min(SPANS.len() - 1) } else { i.saturating_sub(1) };
                }
            }
        }
        let t_of = |x: f32| left + ((x - rect.left()) / rect.width()).clamp(0.0, 1.0) as f64 * span;
        let pointer = response.interact_pointer_pos();
        let picks = ui.input(|i| i.modifiers.shift) || response.dragged_by(egui::PointerButton::Secondary);
        if response.drag_started()
            && picks
            && let Some(p) = pointer
        {
            self.past.strip_select = Some((t_of(p.x), t_of(p.x)));
        }
        if let Some((from, to)) = &mut self.past.strip_select {
            if let Some(p) = pointer.filter(|_| response.dragged()) {
                *to = t_of(p.x);
            }
            let (a, b) = (from.min(*to), from.max(*to));
            let picked = Rect::from_x_y_ranges(x_of(a)..=x_of(b), rect.y_range());
            painter.rect_filled(picked, 1.0, pal.cursor.gamma_multiply(0.2));
            painter.rect_stroke(picked, 1.0, Stroke::new(1.0, pal.cursor), egui::StrokeKind::Inside);
            if !response.dragged() {
                self.past.strip_select = None;
                // A stretch too narrow to see was a slip.
                return (x_of(b) - x_of(a) >= 4.0).then_some(OnStrip::Zoom(a, b));
            }
            return None;
        }
        let pointer = pointer?;
        (response.clicked() || response.dragged()).then(|| OnStrip::Go(t_of(pointer.x)))
    }

    /// What the scrollback keeps, as its settings offer it.
    pub(super) fn keeping(&self) -> Keep {
        match (self.s.keep_captures, self.s.scrollback) {
            (false, _) => Keep::Nothing,
            (true, false) => Keep::Captures,
            (true, true) => Keep::Everything,
        }
    }

    pub(super) fn set_keeping(&mut self, keep: Keep) {
        (self.s.keep_captures, self.s.scrollback) = (keep != Keep::Nothing, keep == Keep::Everything);
        if keep == Keep::Nothing {
            // The core stops first, so that no capture comes after the clearing.
            self.push_scrollback();
            // What there was is let go: the memory is given back.
            self.back_to_live();
            self.clear_looking_back();
        }
    }

    /// The rows of the scrollback's popup.
    pub(super) fn scrollback_rows(&mut self, ui: &mut Ui) {
        let pal = self.ui_pal();
        ui.label(tr("Keep"));
        let mut keep = self.keeping();
        let options = Keep::ALL.map(|k| (k, RichText::new(k.label())));
        if ui_kit::segmented(ui, pal, &mut keep, &options) {
            self.set_keeping(keep);
        }
        ui.label(RichText::new(keep.explained()).weak());
        if keep == Keep::Everything && self.st().limits.streaming.is_none() {
            ui.label(fill(tr("{} Only its captures are kept."), &[&controls::no_stream()]));
        }
        ui.add_space(6.0);
        ui_kit::line(ui, pal, 0.0, tr("Memory"), |ui| {
            let name = |&mb: &usize| if mb < 1024 { format!("{mb} MB") } else { format!("{} GB", mb / 1024) };
            ui_kit::pick(ui, "memory_mb", 100.0, &mut self.s.memory_mb, &MEGABYTES, name);
        });
        let bytes = self.core().timeline().read().bytes();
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
        if self.core().keep_captures() != self.s.keep_captures {
            self.core().send(Command::KeepCaptures(self.s.keep_captures));
        }
        if self.core().scrollback() != self.s.scrollback {
            self.core().send(Command::Scrollback(self.s.scrollback));
        }
    }
}

/// A share of the time (1 is all of it) in percent, with the digits it needs.
fn percent_text(share: f64) -> String {
    match share.min(1.0) * 100.0 {
        p if p < 1.0 => format!("{p:.3}"),
        p if p < 10.0 => format!("{p:.1}"),
        p => format!("{p:.0}"),
    }
}

/// What the scrollback keeps.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Keep {
    /// The signal between captures too, read without gaps where that can be done.
    Everything,
    Captures,
    Nothing,
}

impl Keep {
    pub(super) const ALL: [Keep; 3] = [Keep::Everything, Keep::Captures, Keep::Nothing];

    pub(super) fn label(self) -> &'static str {
        match self {
            Keep::Everything => tr("Everything"),
            Keep::Captures => tr("Captures only"),
            Keep::Nothing => tr("Nothing"),
        }
    }

    fn explained(self) -> &'static str {
        match self {
            Keep::Everything => {
                tr("The signal between captures too, and the moving trace of roll mode. At 5 ms/div and slower it \
                 is read without gaps and triggered by the program, and the multi port gives no trigger pulses.")
            }
            Keep::Captures => {
                tr("Only the captures: the trace of roll mode, which is no capture, is not kept. The scope's own \
                 trigger and the multi port's pulses at every speed.")
            }
            Keep::Nothing => {
                tr("No scrollback: no strip, nothing to step back through or search, no memory taken. The mask \
                 test, logger and statistics still count every capture.")
            }
        }
    }
}
