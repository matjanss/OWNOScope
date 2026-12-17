//! Looking along a capture that holds more than the screen shows: the view is moved
//! from its usual place, by a drag with the right button, Shift and the wheel, or the
//! bar under the screen. The trigger position stays as set.

use super::*;
use crate::lang::tr;

/// A record that reaches beyond the screen by less than this part of the screen's width
/// has nothing to look along: it is the margin every record has.
const MARGIN: f64 = 0.03;

/// Height of the bar under the screen.
const BAR: f32 = 10.0;
/// A screen lower than this keeps all its height.
const LOWEST: f32 = 120.0;

#[derive(Default)]
pub(super) struct State {
    /// How far the view is asked to be moved, in seconds: later when positive. What the
    /// capture holds limits it ([`OscApp::panned`]).
    by: f64,
    /// Whether the capture was running at the last frame: Run puts the view back.
    ran: bool,
    /// Where the bar was drawn, for the tests to take hold of it.
    #[cfg(test)]
    bar: Option<Rect>,
}

impl OscApp {
    /// The least and most the view can be moved on the capture on screen.
    pub(super) fn pan_limits(&self) -> (f64, f64) {
        const NONE: (f64, f64) = (0.0, 0.0);
        let Some(f) = &self.frame else { return NONE };
        let Some(len) = f.ch.iter().flatten().map(Vec::len).max().filter(|&n| n > 1) else { return NONE };
        let (left, right) = (self.st().t_left(), self.st().t_right());
        let before = (left - f.t0).max(0.0);
        let after = (f.t0 + (len - 1) as f64 * f.dt - right).max(0.0);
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

    /// Move the view `by` seconds from where it is.
    pub(super) fn pan_by(&mut self, by: f64) {
        let (least, most) = self.pan_limits();
        // With nothing to look along, what was asked for stays for a later capture.
        if least < most {
            self.pan.by = (self.panned() + by).clamp(least, most);
        }
    }

    pub(super) fn pan_back(&mut self) {
        self.pan.by = 0.0;
    }

    /// Run puts the view back, however it was pressed.
    pub(super) fn follow_pan(&mut self) {
        let running = self.st().running;
        if running && !std::mem::replace(&mut self.pan.ran, running) {
            self.pan_back();
        }
        self.pan.ran = running;
    }

    /// The room the bar takes under the screen: none with nothing to look along, or on
    /// a screen too low to give it away.
    pub(super) fn pan_bar_height(&self, ui: &Ui) -> f32 {
        let (least, most) = self.pan_limits();
        let room = ui.available_height() >= LOWEST;
        if least < most && !self.s.xy && room { BAR + ui.spacing().item_spacing.y } else { 0.0 }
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
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ScrollBar, true, tr("Part of the capture shown")));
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
mod table;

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
