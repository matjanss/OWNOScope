//! The views beside the screen (trend, logger, Bode plot and the rest): each a window
//! of the system's own, which can be put anywhere, also on another monitor. Where the
//! system gives a program one window only, and in tests, they open inside it.

//!
//! A window of its own is drawn by itself: when it is used, and a few times a second
//! while the main window changes. It does not make the main window draw, nor the other
//! way round at the rate of the captures.

use std::sync::{Mutex, Weak};
use std::time::{Duration, Instant};

use egui::{Context, Event, Ui, ViewportBuilder, ViewportId, vec2};

use super::OscApp;
use crate::lang::{self, tr};

/// The shortest time between two pictures of a window that nobody is using.
const SELDOM: Duration = Duration::from_millis(100);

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
}

pub(super) fn tool_window(title: &'static str) -> ToolWindow {
    ToolWindow { title, pos: [40.0, 60.0], size: [400.0, 360.0], resizable: true }
}

impl ToolWindow {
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
        let builder = ViewportBuilder::default()
            .with_title(format!("{} — OWNO Scope", tr(self.title)))
            // The same as the main window's, so that one desktop entry fits both.
            .with_app_id("OWNOScope")
            .with_icon(super::brand::icon())
            .with_inner_size(self.size)
            .with_min_inner_size(vec2(280.0, 160.0));
        let id = ViewportId::from_hash_of(self.title);
        let shared = app.windows.app.clone();
        ctx.show_viewport_deferred(id, builder, move |ui, _| {
            let Some(app) = shared.upgrade() else { return };
            // Held only while the main window draws, which a file dialog opened from
            // there could interrupt: then this picture waits.
            let Ok(mut app) = app.try_lock() else {
                ui.ctx().request_repaint_after(SELDOM);
                return;
            };
            app.windows.drawn.insert(id, Instant::now());
            lang::choose(app.s.language);
            egui::CentralPanel::default().show(ui, |ui| {
                egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| body(&mut app, ui));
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
        let since = app.windows.drawn.get(&id).map_or(SELDOM, |t| t.elapsed());
        ctx.request_repaint_after_for(SELDOM.saturating_sub(since).max(Duration::from_millis(1)), id);
    }
}

/// Whether anything was done in a window: more than the pointer passing over it.
fn used(input: &egui::InputState) -> bool {
    let passing = |e: &Event| matches!(e, Event::PointerMoved(_) | Event::MouseMoved(_) | Event::PointerGone);
    input.pointer.any_down() || !input.events.iter().all(passing)
}
