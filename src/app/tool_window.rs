//! The views beside the screen (trend, logger, Bode plot and the rest): each a window
//! of the system's own, which can be put anywhere, also on another monitor. Where the
//! system gives a program one window only, and in tests, they open inside it.

use egui::{Context, Ui, ViewportBuilder, ViewportClass, ViewportId, vec2};

pub(super) struct ToolWindow<'a> {
    title: &'static str,
    pos: [f32; 2],
    size: [f32; 2],
    resizable: bool,
    open: Option<&'a mut bool>,
}

pub(super) fn tool_window<'a>(title: &'static str) -> ToolWindow<'a> {
    ToolWindow { title, pos: [40.0, 60.0], size: [400.0, 360.0], resizable: true, open: None }
}

impl<'a> ToolWindow<'a> {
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

    /// Cleared when the window is closed.
    pub(super) fn open(mut self, open: &'a mut bool) -> Self {
        self.open = Some(open);
        self
    }

    pub(super) fn show(self, ctx: &Context, body: impl FnOnce(&mut Ui)) {
        if self.open.as_deref() == Some(&false) {
            return;
        }
        if ctx.embed_viewports() {
            let mut window = egui::Window::new(self.title).default_pos(self.pos).resizable(self.resizable);
            if self.resizable {
                window = window.default_size(self.size);
            } else {
                window = window.default_width(self.size[0]);
            }
            if let Some(open) = self.open {
                window = window.open(open);
            }
            window.show(ctx, body);
            return;
        }
        let builder = ViewportBuilder::default()
            .with_title(format!("{} — OWNO Scope", self.title))
            // The same as the main window's, so that one desktop entry fits both.
            .with_app_id("OWNOScope")
            .with_icon(super::brand::icon())
            .with_inner_size(self.size)
            .with_min_inner_size(vec2(280.0, 160.0));
        let id = ViewportId::from_hash_of(self.title);
        let mut body = Some(body);
        let mut closed = false;
        ctx.show_viewport_immediate(id, builder, |ui, class| {
            // `embed_viewports` has been seen to: this is a window of its own.
            debug_assert!(class != ViewportClass::EmbeddedWindow);
            egui::CentralPanel::default().show(ui, |ui| {
                egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    if let Some(body) = body.take() {
                        body(ui);
                    }
                });
            });
            closed = ui.input(|i| i.viewport().close_requested());
        });
        if closed && let Some(open) = self.open {
            *open = false;
        }
    }
}
