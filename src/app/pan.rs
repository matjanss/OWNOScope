//! Looking along the signal: the screen is a window on it, moved by a drag with the
//! right button, Shift and the wheel, or the bar under the screen, the same way whatever
//! it shows. Within what was recorded without a gap it moves freely; pushed beyond the
//! end, it goes to what was recorded next. The trigger position stays as set.

use super::timeline_bar::Keep;
use super::*;
use crate::lang::tr;
use crate::timeline::Around;

/// A record that reaches beyond the screen by less than this part of the screen's width
/// has nothing to look along: it is the margin every record has.
const MARGIN: f64 = 0.03;

/// Height of the bar under the screen.
pub(super) const BAR: f32 = 10.0;
/// A screen lower than this keeps all its height.
const LOWEST: f32 = 120.0;

/// Pushing on beyond the end of the signal by this part of the screen's width goes to
/// what was recorded next to it.
const PUSH: f64 = 0.2;

#[derive(Default)]
pub(super) struct State {
    /// How far the view is asked to be moved, in seconds: later when positive. What the
    /// signal holds limits it ([`OscApp::panned`]).
    pub(super) by: f64,
    /// Whether the capture was running at the last frame: Run puts the view back.
    ran: bool,
    /// The ends of the continuous recording that the capture with this number is part
    /// of, as times from its trigger point.
    recorded: Option<(u64, f64, f64)>,
    /// How far the view was pushed beyond the end of the signal, in seconds.
    over: f64,
    /// Where the moving started, to go back to.
    origin: Option<Place>,
    /// Where the bar was drawn, for the tests to take hold of it.
    #[cfg(test)]
    bar: Option<Rect>,
}

/// What the screen shows and where on it: the live signal, or a place looked back at.
#[derive(Clone, Copy, PartialEq)]
struct Place {
    looked_at: Option<timeline_bar::Looked>,
    by: f64,
}

/// Where what is on screen lies on the timeline.
struct Located {
    /// The time on the clock of the frame's t = 0.
    zero: f64,
    around: Around,
}

impl OscApp {
    /// Where the capture on screen lies among what was recorded: nowhere for a file, with
    /// the scrollback keeping nothing, or for a capture that is not on it.
    fn locate(&self) -> Option<Located> {
        if self.opened.is_some() || self.keeping() == Keep::Nothing {
            return None;
        }
        let f = self.frame.as_ref()?;
        let len = f.ch.iter().flatten().map(Vec::len).max()?;
        let long = len as f64 * f.dt;
        let timeline = self.core().timeline().read();
        let (zero, at) = match &self.past.scroll {
            // A stretch lies where it was cut from.
            Some(scroll) if scroll.capture.is_none() => (scroll.zero, scroll.at),
            Some(scroll) => (scroll.zero, scroll.zero + f.t0 + long / 2.0),
            None => match timeline.position(f.seq) {
                Some(i) => {
                    let start = timeline.marks()[i].start;
                    (start - f.t0, start + long / 2.0)
                }
                // The moving trace of roll mode is no capture, but its samples are kept.
                None if f.rolling && self.s.scrollback => (f.time - long - f.t0, f.time - long / 2.0),
                None => return None,
            },
        };
        Some(Located { zero, around: timeline.around(at)? })
    }

    /// Take note of the continuous recording around what is on screen.
    pub(super) fn note_recorded(&mut self) {
        let found = self.locate().filter(|l| l.around.here.continuous);
        self.pan.recorded = found.and_then(|l| {
            let f = self.frame.as_ref()?;
            Some((f.seq, l.around.here.from - l.zero, l.around.here.to - l.zero - f.dt))
        });
    }

    /// The times, from the trigger point, of the first and last sample of the unbroken
    /// signal around what is on screen.
    fn unbroken(&self) -> Option<(f64, f64)> {
        let f = self.frame.as_ref()?;
        let len = f.ch.iter().flatten().map(Vec::len).max().filter(|&n| n > 1)?;
        let (mut first, mut last) = (f.t0, f.t0 + (len - 1) as f64 * f.dt);
        if let Some((_, from, to)) = self.pan.recorded.filter(|r| r.0 == f.seq) {
            (first, last) = (first.min(from), last.max(to));
        }
        Some((first, last))
    }

    /// The least and most the view can be moved on the signal around it.
    pub(super) fn pan_limits(&self) -> (f64, f64) {
        const NONE: (f64, f64) = (0.0, 0.0);
        let Some((first, last)) = self.unbroken() else { return NONE };
        let (left, right) = (self.st().t_left(), self.st().t_right());
        let before = (left - first).max(0.0);
        let after = (last - right).max(0.0);
        if before + after <= (right - left) * MARGIN { NONE } else { (-before, after) }
    }

    /// How far the view is moved.
    pub(super) fn panned(&self) -> f64 {
        let (least, most) = self.pan_limits();
        self.pan.by.clamp(least, most)
    }

    /// The times at the screen's left and right edges, from the trigger point.
    pub(super) fn view_times(&self) -> (f64, f64) {
        let by = self.panned();
        (self.st().t_left() + by, self.st().t_right() + by)
    }

    /// Move the view `by` seconds from where it is, as far as the signal goes without a
    /// gap.
    pub(super) fn pan_by(&mut self, by: f64) {
        self.note_recorded();
        let (least, most) = self.pan_limits();
        // With nothing to look along, what was asked for stays for a later capture.
        if least < most {
            let to = (self.panned() + by).clamp(least, most);
            self.pan_to(to);
        }
    }

    /// Move the view `by` seconds along the signal, and on to what was recorded before
    /// or after it when pushed beyond its end.
    pub(super) fn move_by(&mut self, by: f64) {
        self.note_recorded();
        let (least, most) = self.pan_limits();
        let from = self.panned();
        let to = if least < most { (from + by).clamp(least, most) } else { from };
        let beyond = by - (to - from);
        if to != from {
            self.pan_to(to);
        }
        let screen = HDIVS * self.st().tdiv();
        if beyond.abs() <= screen * 1e-9 {
            self.pan.over = 0.0;
            return;
        }
        if self.pan.over * beyond < 0.0 {
            self.pan.over = 0.0;
        }
        self.pan.over += beyond;
        if self.pan.over.abs() >= screen * PUSH {
            self.pan.over = 0.0;
            self.go_next(beyond > 0.0);
        }
    }

    /// The next drag does not add to what an earlier one pushed.
    pub(super) fn end_push(&mut self) {
        self.pan.over = 0.0;
    }

    fn place(&self) -> Place {
        Place { looked_at: self.past.scroll.as_ref().map(timeline_bar::Scroll::looked), by: self.pan.by }
    }

    /// Remember where the moving started.
    fn set_out(&mut self) {
        if self.pan.origin.is_none() {
            self.pan.origin = Some(self.place());
        }
    }

    /// Put the view `by` seconds from its usual place, `by` being within the limits.
    fn pan_to(&mut self, by: f64) {
        if by == self.panned() {
            return;
        }
        self.set_out();
        // A running display stands still while it is moved, where it can be found again.
        if self.past.scroll.is_none()
            && self.st().running
            && let Some(l) = self.locate()
        {
            self.hold(l.zero);
        }
        self.pan.by = by;
        if self.past.scroll.is_none()
            && self.beyond_the_frame()
            && let Some(l) = self.locate()
        {
            self.hold(l.zero);
        }
        if self.past.scroll.is_some() {
            if self.beyond_the_frame() {
                self.past.cut_stretch();
            }
            self.show_scrolled();
        }
    }

    /// Whether the screen reaches beyond the samples of the frame into more of its
    /// recording.
    fn beyond_the_frame(&self) -> bool {
        let Some(f) = &self.frame else { return false };
        let Some((_, from, to)) = self.pan.recorded.filter(|r| r.0 == f.seq) else { return false };
        let len = f.ch.iter().flatten().map(Vec::len).max().unwrap_or(0);
        let (left, right) = self.view_times();
        let (first, last) = (f.t0, f.t0 + len.saturating_sub(1) as f64 * f.dt);
        let slack = (right - left) * MARGIN;
        (left < first - slack && from < first - slack) || (right > last + slack && to > last + slack)
    }

    /// Go to what was recorded after what is on screen, or before it.
    fn go_next(&mut self, later: bool) {
        let Some(l) = self.locate() else { return };
        let Some(to) = (if later { l.around.after } else { l.around.before }) else { return };
        self.set_out();
        let origin = self.pan.origin;
        self.past.playing = None;
        let half = HDIVS * self.st().tdiv() / 2.0;
        if to.continuous {
            // Its start, coming from before; its end, coming from after.
            let at = if later { to.from + half } else { to.to - half };
            self.look_at(at.clamp(to.from, to.to), None);
        } else {
            self.scroll_to((to.from + to.to) / 2.0);
            let (least, most) = self.pan_limits();
            self.pan.by = if later { least } else { most };
            self.show_scrolled();
        }
        self.pan.origin = origin;
        self.note_recorded();
    }

    /// Back to where the moving started; whether that was somewhere else.
    pub(super) fn put_back(&mut self) -> bool {
        let Some(origin) = self.pan.origin.take() else { return false };
        if origin == self.place() {
            return false;
        }
        match origin.looked_at {
            None => self.back_to_live(),
            Some(looked) => self.look_back_at(looked),
        }
        self.pan.by = origin.by;
        if self.past.scroll.is_some() {
            self.show_scrolled();
        }
        self.note_recorded();
        true
    }

    /// The view is where it was chosen to be: nothing to go back to.
    pub(super) fn forget_origin(&mut self) {
        (self.pan.origin, self.pan.over) = (None, 0.0);
    }

    pub(super) fn pan_back(&mut self) {
        self.pan.by = 0.0;
        self.forget_origin();
    }

    /// Run puts the view back, however it was pressed.
    pub(super) fn follow_pan(&mut self) {
        let running = self.st().running;
        if running && !std::mem::replace(&mut self.pan.ran, running) {
            self.pan_back();
        }
        self.pan.ran = running;
        self.note_recorded();
    }

    /// The room the bar takes under the screen: none with nothing to look along, while
    /// the screen is live (moving it holds it, and the bar comes), or on a screen too
    /// low to give it away.
    pub(super) fn pan_bar_height(&self, ui: &Ui) -> f32 {
        let (least, most) = self.pan_limits();
        let room = ui.available_height() >= LOWEST;
        let live = self.st().running && self.past.scroll.is_none();
        if least < most && !self.s.xy && room && !live { BAR + ui.spacing().item_spacing.y } else { 0.0 }
    }

    /// The bar under the screen: the whole record, with the part on screen lit.
    pub(super) fn pan_bar(&mut self, ui: &mut Ui) {
        let pal = self.screen_pal();
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), BAR), Sense::click_and_drag());
        #[cfg(test)]
        {
            self.pan.bar = Some(rect);
        }
        let (left, right) = (self.st().t_left(), self.st().t_right());
        let (least, most) = self.pan_limits();
        let (first, last) = (left + least, right + most);
        let x = |t: f64| rect.left() + ((t - first) / (last - first)) as f32 * rect.width();
        let (from, to) = self.view_times();
        let radius = CornerRadius::same((BAR / 2.0) as u8);
        ui.painter().rect(rect, radius, pal.background, Stroke::new(1.0, pal.line), StrokeKind::Inside);
        // At least wide enough to take hold of.
        let width = (x(to) - x(from)).max(16.0);
        let middle = ((x(from) + x(to)) / 2.0).clamp(rect.left() + width / 2.0, rect.right() - width / 2.0);
        let handle = Rect::from_center_size(pos2(middle, rect.center().y), vec2(width, BAR - 2.0));
        let lit = resp.hovered() || resp.dragged();
        ui.painter().rect_filled(handle, radius, pal.veil(if lit { 110 } else { 70 }));
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ScrollBar, true, tr("Part of the signal shown")));
        let each_point = (last - first) / rect.width() as f64;
        if resp.drag_started()
            && let Some(p) = ui.input(|i| i.pointer.press_origin())
            && !handle.x_range().contains(p.x)
        {
            // Taken hold of beside the handle: it comes there first.
            self.pan_by((p.x - middle) as f64 * each_point);
        }
        if resp.dragged() {
            self.pan_by(resp.drag_delta().x as f64 * each_point);
        } else if resp.clicked()
            && let Some(p) = resp.interact_pointer_pos()
        {
            self.pan_by((p.x - middle) as f64 * each_point);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draw(app: &mut OscApp, ctx: &egui::Context, events: Vec<egui::Event>) {
        let screen_rect = Some(Rect::from_min_size(Pos2::ZERO, vec2(1360.0, 820.0)));
        let input = egui::RawInput { screen_rect, events, ..Default::default() };
        ctx.run_ui(input, |ui| app.draw(ui)).textures_delta.clear();
    }

    /// Stop, and take in what was still on its way.
    fn stop(app: &mut OscApp, ctx: &egui::Context) {
        app.toggle_run();
        for _ in 0..20 {
            std::thread::sleep(std::time::Duration::from_millis(10));
            draw(app, ctx, Vec::new());
        }
    }

    #[test]
    fn a_stopped_capture_is_looked_along_and_run_goes_back() {
        let ctx = egui::Context::default();
        let mut s = Saved::default();
        s.settings.source = SourcePref::Demo;
        s.settings.time_per_div = 200e-6;
        let mut app = OscApp::build(&ctx, s, None);
        let started = std::time::Instant::now();
        while app.frame.is_none() {
            assert!(started.elapsed().as_secs() < 20, "no capture");
            std::thread::sleep(std::time::Duration::from_millis(10));
            draw(&mut app, &ctx, Vec::new());
        }
        stop(&mut app, &ctx);
        // Ten times slower, the screen holds the whole record: nothing to look along.
        app.s.settings.step_time(3);
        assert_eq!(app.pan_limits(), (0.0, 0.0));
        app.pan_by(1e-3);
        assert_eq!(app.panned(), 0.0);
        app.s.settings.step_time(-3);
        let (least, most) = app.pan_limits();
        assert!(least < 0.0 && most > 0.0, "{least} {most}");
        let (left, _) = app.view_times();
        app.pan_by(1.0);
        assert_eq!((app.panned(), app.view_times().0), (most, left + most));
        // Dragged back from the end, not from where it was asked to be.
        app.pan_by(-most);
        assert!(app.panned().abs() < 1e-12);
        app.pan_by(least);
        draw(&mut app, &ctx, Vec::new());
        assert_eq!(app.panned(), least);
        app.toggle_run();
        draw(&mut app, &ctx, Vec::new());
        assert_eq!(app.pan.by, 0.0);
        app.close();
    }

    #[test]
    fn the_right_button_and_the_bar_drag_the_view() {
        let ctx = egui::Context::default();
        let parts = layout::Parts { measurements: false, pointer: false, strip: false, inspector: false, rail: false };
        let mut s = Saved { parts, ..Saved::default() };
        s.settings.source = SourcePref::Demo;
        let mut app = OscApp::build(&ctx, s, None);
        let started = std::time::Instant::now();
        while app.frame.is_none() {
            assert!(started.elapsed().as_secs() < 20, "no capture");
            std::thread::sleep(std::time::Duration::from_millis(10));
            draw(&mut app, &ctx, Vec::new());
        }
        stop(&mut app, &ctx);
        let drag = |app: &mut OscApp, button, from: Pos2, to: Pos2| {
            let press =
                |pos, pressed| egui::Event::PointerButton { pos, button, pressed, modifiers: Default::default() };
            draw(app, &ctx, vec![egui::Event::PointerMoved(from)]);
            draw(app, &ctx, vec![press(from, true)]);
            draw(app, &ctx, vec![egui::Event::PointerMoved(to)]);
            draw(app, &ctx, vec![press(to, false)]);
            draw(app, &ctx, Vec::new());
        };
        let before = app.s.settings;
        // Pulled to the right, the signal comes from earlier.
        drag(&mut app, egui::PointerButton::Secondary, pos2(400.0, 300.0), pos2(600.0, 300.0));
        let moved = app.panned();
        assert!(moved < 0.0, "{moved}");
        assert!(!app.s.zoom, "no area was zoomed into");
        assert_eq!(app.s.settings.hpos, before.hpos);
        // The bar is at the bottom of the screen; its handle goes where it is clicked.
        let bar = app.pan.bar.expect("a bar");
        let at = pos2(bar.right() - 4.0, bar.center().y);
        drag(&mut app, egui::PointerButton::Primary, at, at);
        assert!(app.panned() > moved, "{} {moved}", app.panned());
        app.close();
    }
}
