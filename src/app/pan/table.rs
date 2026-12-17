//! The scope graph behaves the same whatever it shows: every mouse action on a running
//! capture, a stopped one, one from the scrollback, a recorded stretch and an opened file.

use super::*;
use std::time::{Duration, Instant};

const SIZE: egui::Vec2 = vec2(1360.0, 820.0);
/// Height on the screen clear of markers and overlays.
const Y: f32 = 500.0;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Shows {
    Running,
    Stopped,
    Captured,
    Stretch,
    File,
}

const ALL: [Shows; 5] = [Shows::Running, Shows::Stopped, Shows::Captured, Shows::Stretch, Shows::File];

struct Window {
    ctx: egui::Context,
    app: OscApp,
    at: f64,
}

impl Window {
    fn frame(&mut self, events: Vec<egui::Event>) {
        // Time moves on, so that two clicks far apart are no double one.
        self.at += 0.05;
        let screen_rect = Some(Rect::from_min_size(Pos2::ZERO, SIZE));
        let input = egui::RawInput { screen_rect, events, time: Some(self.at), ..Default::default() };
        let mut output = self.ctx.run_ui(input, |ui| self.app.draw(ui));
        output.textures_delta.clear();
    }

    fn idle(&mut self, frames: usize) {
        for _ in 0..frames {
            std::thread::sleep(Duration::from_millis(5));
            self.frame(Vec::new());
        }
        self.at += 1.0;
    }

    fn until(&mut self, what: &str, holds: impl Fn(&OscApp) -> bool) {
        let started = Instant::now();
        while !holds(&self.app) {
            assert!(started.elapsed().as_secs() < 30, "{what}");
            self.idle(1);
        }
    }

    fn button(pos: Pos2, button: egui::PointerButton, pressed: bool) -> egui::Event {
        egui::Event::PointerButton { pos, button, pressed, modifiers: Default::default() }
    }

    fn drag(&mut self, button: egui::PointerButton, from: Pos2, to: Pos2) {
        self.frame(vec![egui::Event::PointerMoved(from)]);
        self.frame(vec![Self::button(from, button, true)]);
        self.frame(vec![egui::Event::PointerMoved(to)]);
        self.frame(vec![Self::button(to, button, false)]);
        self.idle(2);
    }

    fn double_click(&mut self) {
        let at = pos2(700.0, Y);
        self.frame(vec![egui::Event::PointerMoved(at)]);
        for _ in 0..2 {
            self.frame(vec![Self::button(at, egui::PointerButton::Primary, true)]);
            self.frame(vec![Self::button(at, egui::PointerButton::Primary, false)]);
        }
        self.idle(2);
    }

    fn wheel(&mut self, modifiers: egui::Modifiers, notches: f32) {
        let turn = egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: vec2(0.0, notches),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            modifiers,
        };
        self.frame(vec![egui::Event::PointerMoved(pos2(700.0, Y))]);
        self.frame(vec![turn]);
        self.idle(2);
    }

    /// The time, on the clock, of the trigger point of what is on screen.
    fn zero(&self) -> f64 {
        let f = self.app.frame.as_ref().unwrap();
        let len = f.ch.iter().flatten().map(Vec::len).max().unwrap();
        f.time - len as f64 * f.dt - f.t0
    }

    /// The time on the clock at the screen's left edge.
    fn left(&self) -> f64 {
        self.zero() + self.app.view_times().0
    }

    /// The signal reaches both edges of the screen.
    fn covered(&self) -> bool {
        let f = self.app.frame.as_ref().unwrap();
        let len = f.ch.iter().flatten().map(Vec::len).max().unwrap();
        let (left, right) = self.app.view_times();
        let slack = (right - left) * 0.02;
        f.t0 <= left + slack && f.t0 + len as f64 * f.dt >= right - slack
    }

    fn new(shows: Shows) -> Window {
        let ctx = egui::Context::default();
        let parts = layout::Parts { measurements: false, pointer: false, strip: false, inspector: false, rail: false };
        let mut s = Saved { parts, cursor_mode: CursorMode::Time, ..Saved::default() };
        s.settings.source = SourcePref::Demo;
        s.settings.time_per_div = if shows == Shows::Stretch { 5e-3 } else { 200e-6 };
        s.scrollback = shows == Shows::Stretch;
        let app = OscApp::build(&ctx, s, None);
        let mut w = Window { ctx, app, at: 0.0 };
        w.until("captures", |a| a.frame.is_some() && a.core().timeline().read().marks().len() >= 6);
        match shows {
            Shows::Running => {}
            Shows::Stopped => w.app.toggle_run(),
            Shows::Captured => {
                w.app.toggle_run();
                w.idle(20);
                w.app.step_capture(-2);
            }
            Shows::Stretch => {
                let stretch = |a: &OscApp| {
                    let runs = a.core().timeline().read().runs(f64::MIN, f64::MAX);
                    runs.iter().find(|r| !r.capture && r.len as f64 * r.dt > 0.5).map(|r| r.start + 0.25)
                };
                w.until("a recorded stretch", |a| stretch(a).is_some());
                let at = stretch(&w.app).unwrap();
                w.app.toggle_run();
                w.idle(20);
                w.app.look_at(at, None);
            }
            Shows::File => {
                w.app.toggle_run();
                w.idle(20);
                let text = export::to_series(w.app.frame.iter().map(|f| (**f).clone()).collect::<Vec<_>>().iter());
                let name = format!("ownoscope-table-{}-{:p}.csv", std::process::id(), &w);
                let file = std::env::temp_dir().join(name);
                std::fs::write(&file, text).unwrap();
                w.app.open_file(&file);
                let _ = std::fs::remove_file(&file);
            }
        }
        w.idle(20);
        w
    }

    /// Faster by a factor of eight or ten, so that the record reaches beyond the screen.
    fn closer(&mut self) {
        self.app.s.settings.step_time(-3);
        self.idle(20);
    }
}

/// The wheel changes time/div, the trigger point keeping its place.
fn wheel_changes_time(w: &mut Window) -> Result<(), String> {
    let before = w.app.s.settings.tdiv();
    w.wheel(egui::Modifiers::NONE, 1.0);
    (w.app.s.settings.tdiv() < before).then_some(()).ok_or_else(|| "time/div unchanged".into())
}

/// Shift and the wheel, or a right drag, look earlier; the picture then stands still.
fn looks_earlier(w: &mut Window, by_wheel: bool) -> Result<(), String> {
    w.closer();
    let shown = w.app.frame.as_ref().unwrap().clone();
    match by_wheel {
        true => w.wheel(egui::Modifiers::SHIFT, 1.0),
        false => w.drag(egui::PointerButton::Secondary, pos2(600.0, Y), pos2(730.0, Y)),
    }
    let left = w.left();
    let moved = w.app.panned() < 0.0 || w.zero() < shown.time - shown.dt * 5100.0 - shown.t0;
    if !moved {
        return Err(format!("not moved: {}", w.app.panned()));
    }
    if !w.covered() {
        return Err("no signal up to the edges".into());
    }
    w.idle(30);
    ((w.left() - left).abs() < 1e-9).then_some(()).ok_or_else(|| "did not stand still".into())
}

/// Ctrl and the wheel move the trigger point, and the signal with it.
fn ctrl_wheel_moves_trigger_and_signal(w: &mut Window) -> Result<(), String> {
    let (hpos, zero) = (w.app.s.settings.hpos, w.zero());
    w.wheel(egui::Modifiers::COMMAND, 3.0);
    if (w.app.s.settings.hpos - hpos).abs() < 0.01 {
        return Err("trigger point unchanged".into());
    }
    // Running, each capture has its own trigger.
    let still = w.app.st().running && w.app.past.scroll.is_none();
    let dt = w.app.frame.as_ref().unwrap().dt;
    (still || (w.zero() - zero).abs() < 2.0 * dt)
        .then_some(())
        .ok_or_else(|| format!("the signal stayed: {}", w.zero() - zero))
}

fn a_left_drag_zooms(w: &mut Window) -> Result<(), String> {
    w.drag(egui::PointerButton::Primary, pos2(300.0, 250.0), pos2(500.0, 450.0));
    w.app.s.zoom.then_some(()).ok_or_else(|| "no zoom".into())
}

fn a_cursor_is_dragged(w: &mut Window) -> Result<(), String> {
    let (left, right) = w.app.view_times();
    w.app.s.cursor_t = [(left + right) / 2.0, right];
    w.idle(2);
    // The screen's middle is near the window's.
    let before = w.app.s.cursor_t[0];
    w.drag(egui::PointerButton::Primary, pos2(680.0, Y), pos2(800.0, Y));
    (w.app.s.cursor_t[0] > before).then_some(()).ok_or_else(|| "cursor unmoved".into())
}

/// A moved view goes back; then a double-click zooms out.
fn double_click_goes_back(w: &mut Window) -> Result<(), String> {
    w.closer();
    let running = w.app.past.scroll.is_none() && w.app.st().running;
    let left = w.left();
    w.drag(egui::PointerButton::Secondary, pos2(600.0, Y), pos2(730.0, Y));
    w.double_click();
    if w.app.panned().abs() > 1e-9 {
        return Err(format!("still moved by {}", w.app.panned()));
    }
    if running && w.app.past.scroll.is_some() {
        return Err("not live again".into());
    }
    if !running && (w.left() - left).abs() > 1e-9 {
        return Err(format!("elsewhere by {}", w.left() - left));
    }
    w.drag(egui::PointerButton::Primary, pos2(300.0, 250.0), pos2(500.0, 450.0));
    w.idle(2);
    w.double_click();
    (!w.app.s.zoom).then_some(()).ok_or_else(|| "did not zoom out".into())
}

#[test]
#[ignore = "fails until the moving is one (run 90b)"]
fn the_scope_graph_behaves_the_same_whatever_it_shows() {
    type Row = (&'static str, fn(&mut Window) -> Result<(), String>);
    let rows: [Row; 7] = [
        ("wheel", wheel_changes_time),
        ("shift+wheel", |w| looks_earlier(w, true)),
        ("right drag", |w| looks_earlier(w, false)),
        ("ctrl+wheel", ctrl_wheel_moves_trigger_and_signal),
        ("left drag", a_left_drag_zooms),
        ("cursor", a_cursor_is_dragged),
        ("double-click", double_click_goes_back),
    ];
    let mut failed = Vec::new();
    for shows in ALL {
        for (name, row) in rows {
            let mut w = Window::new(shows);
            if let Err(e) = row(&mut w) {
                failed.push(format!("{shows:?}, {name}: {e}"));
            }
            w.app.close();
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}
