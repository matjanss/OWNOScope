//! The views beside the screen (trend, logger, Bode plot and the rest): each a window
//! of the system's own, which can be put anywhere, also on another monitor. Where the
//! system gives a program one window only, and in tests, they open inside it.

//!
//! A window of its own is drawn by itself: when it is used, and a few times a second
//! while the main window changes. It does not make the main window draw, nor the other
//! way round at the rate of the captures.

use std::sync::{Mutex, Weak};
use std::time::{Duration, Instant};

use egui::{Context, Event, Ui, ViewportBuilder, ViewportId, WindowLevel, vec2};

use super::{OscApp, icons, ui_kit};
use crate::lang::{self, tr};

/// The shortest time between two pictures of a window that nobody is using.
const SELDOM: Duration = Duration::from_millis(100);

/// The same for a view that shows every capture as it comes.
const LIVELY: Duration = Duration::from_millis(33);

/// Where a window's flag "it is open" is kept.
pub(super) type OpenFlag = fn(&mut OscApp) -> &mut bool;

/// What the window shows, and what follows from what was done in it.
pub(super) type Body = fn(&mut OscApp, &mut Ui);

/// Draws part of a window's body in a closure of its own, so that it can return early.
pub(super) fn contents(ui: &mut Ui, body: impl FnOnce(&mut Ui)) {
    body(ui);
}

/// What the windows of their own need to reach the program and to be drawn seldom.
#[derive(Default)]
pub(super) struct Windows {
    /// The program, for the windows that are drawn by themselves. Empty in tests.
    pub app: Weak<Mutex<OscApp>>,
    /// When each was last drawn.
    drawn: std::collections::HashMap<ViewportId, Instant>,
}

pub(super) struct ToolWindow {
    title: &'static str,
    pos: [f32; 2],
    size: [f32; 2],
    resizable: bool,
    /// The shortest time between two pictures while nobody uses it.
    every: Duration,
}

pub(super) fn tool_window(title: &'static str) -> ToolWindow {
    ToolWindow { title, pos: [40.0, 60.0], size: [400.0, 360.0], resizable: true, every: SELDOM }
}

impl ToolWindow {
    /// For a view that moves with every capture (a waterfall): drawn more often than usual.
    pub(super) fn lively(mut self) -> Self {
        self.every = LIVELY;
        self
    }

    /// Where it opens inside the main window, clear of the toolbar and its buttons.
    /// A window of its own is placed by the system.
    pub(super) fn default_pos(mut self, pos: [f32; 2]) -> Self {
        self.pos = pos;
        self
    }

    pub(super) fn default_size(mut self, size: [f32; 2]) -> Self {
        self.size = size;
        self
    }

    /// Of a window that is as large as what it holds, inside the main window.
    pub(super) fn fixed(mut self, size: [f32; 2]) -> Self {
        (self.size, self.resizable) = (size, false);
        self
    }

    /// Call on every pass of the main window while the view may be open; `open` is
    /// cleared when the window is closed.
    pub(super) fn show(self, app: &mut OscApp, ctx: &Context, open: OpenFlag, body: Body) {
        if !*open(app) {
            return;
        }
        if ctx.embed_viewports() {
            let mut window = egui::Window::new(tr(self.title))
                .id(egui::Id::unique(self.title))
                .default_pos(self.pos)
                .resizable(self.resizable);
            if self.resizable {
                window = window.default_size(self.size);
            } else {
                window = window.default_width(self.size[0]);
            }
            let mut stays = true;
            window.open(&mut stays).show(ctx, |ui| body(app, ui));
            if !stays {
                *open(app) = false;
            }
            return;
        }
        let level = if app.s.on_top.contains(self.title) { WindowLevel::AlwaysOnTop } else { WindowLevel::Normal };
        let builder = ViewportBuilder::default()
            .with_title(format!("{} — OWNO Scope", tr(self.title)))
            // The same as the main window's, so that one desktop entry fits both.
            .with_app_id("OWNOScope")
            .with_icon(super::brand::icon())
            .with_inner_size(self.size)
            .with_min_inner_size(vec2(280.0, 160.0))
            .with_window_level(level);
        let (title, every) = (self.title, self.every);
        let id = ViewportId::from_hash_of(self.title);
        let shared = app.windows.app.clone();
        ctx.show_viewport_deferred(id, builder, move |ui, _| {
            let Some(app) = shared.upgrade() else { return };
            // Held only while the main window draws, which a file dialog opened from
            // there could interrupt: then this picture waits.
            let Ok(mut app) = app.try_lock() else {
                ui.ctx().request_repaint_after(every);
                return;
            };
            app.windows.drawn.insert(id, Instant::now());
            lang::choose(app.s.language);
            egui::CentralPanel::default().show(ui, |ui| {
                let corner = pin_place(ui.max_rect());
                egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| body(&mut app, ui));
                // Over the right end of the view's top row, which takes no room of its own;
                // added last, so that it is the one clicked.
                ui.scope_builder(egui::UiBuilder::new().max_rect(corner), |ui| app.pin_button(ui, title, !wayland()));
            });
            if ui.input(|i| i.viewport().close_requested()) {
                *open(&mut app) = false;
                ui.ctx().request_repaint_of(ViewportId::ROOT);
            } else if ui.input(used) {
                // What was chosen here may show in the main window too.
                ui.ctx().request_repaint_of(ViewportId::ROOT);
            }
        });
        // The main window changed: this one follows, but no more often than it needs.
        let since = app.windows.drawn.get(&id).map_or(every, |t| t.elapsed());
        ctx.request_repaint_after_for(every.saturating_sub(since).max(Duration::from_millis(1)), id);
    }
}

impl OscApp {
    /// The pin at a window's top right: keep it above the other windows.
    /// `allowed` where the system lets a program keep a window on top.
    fn pin_button(&mut self, ui: &mut Ui, title: &str, allowed: bool) -> egui::Rect {
        let pal = self.ui_pal();
        let on = self.s.on_top.contains(title);
        let tip = match allowed {
            true => tr("Always on top: keep this window above the others"),
            false => tr("Wayland does not let a program keep its window on top: use the window's own menu (Alt+Space)"),
        };
        let pin = ui.add_enabled_ui(allowed, |ui| ui_kit::square_button(ui, pal, icons::PUSH_PIN, tip, on, PIN, 14.0));
        let pin = pin.inner.on_disabled_hover_text(tip);
        if pin.clicked() {
            if on {
                self.s.on_top.remove(title);
            } else {
                self.s.on_top.insert(title.into());
            }
        }
        pin.rect
    }
}

/// Where the pin goes in a window whose contents fill `inside`: its top right corner.
fn pin_place(inside: egui::Rect) -> egui::Rect {
    egui::Rect::from_min_size(inside.right_top() + vec2(-PIN, 0.0), vec2(PIN, PIN))
}

/// The pin's side.
const PIN: f32 = 24.0;

/// Whether the windows are Wayland's, which keeps no window on top for a program.
fn wayland() -> bool {
    cfg!(any(target_os = "linux", target_os = "freebsd")) && std::env::var_os("WAYLAND_DISPLAY").is_some()
}

/// Whether anything was done in a window: more than the pointer passing over it.
fn used(input: &egui::InputState) -> bool {
    let passing = |e: &Event| matches!(e, Event::PointerMoved(_) | Event::MouseMoved(_) | Event::PointerGone);
    input.pointer.any_down() || !input.events.iter().all(passing)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::SourcePref;
    use egui::{PointerButton, Pos2};

    #[test]
    fn the_pin_keeps_a_window_on_top_where_the_system_lets_it() {
        let ctx = Context::default();
        let mut s = super::super::Saved::default();
        s.settings.source = SourcePref::Demo;
        let mut app = OscApp::build(&ctx, s, None);
        let mut rect = egui::Rect::NOTHING;
        let frame = |app: &mut OscApp, allowed: bool, rect: &mut egui::Rect, events: Vec<Event>| {
            let screen = egui::Rect::from_min_size(Pos2::ZERO, vec2(300.0, 100.0));
            let input = egui::RawInput { screen_rect: Some(screen), events, ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| *rect = app.pin_button(ui, "Trend", allowed));
            out.textures_delta.clear();
        };
        let click = |app: &mut OscApp, allowed: bool, rect: &mut egui::Rect| {
            frame(app, allowed, rect, vec![]);
            let at = rect.center();
            let button = |pressed| Event::PointerButton {
                pos: at,
                button: PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            };
            for events in [vec![Event::PointerMoved(at), button(true)], vec![button(false)], vec![]] {
                frame(app, allowed, rect, events);
            }
        };
        click(&mut app, true, &mut rect);
        assert!(app.s.on_top.contains("Trend"));
        click(&mut app, false, &mut rect);
        assert!(app.s.on_top.contains("Trend"), "a pin that cannot work changed");
        click(&mut app, true, &mut rect);
        assert!(app.s.on_top.is_empty());
        app.close();
    }
}
