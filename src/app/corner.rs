//! The icons in the top left corner of the scope screen and of the views, and the
//! popups of settings they open. Those of cursors and math and of decoding are small
//! windows that stay open and can be dragged aside, as they are used while watching
//! the trace.

use super::screen::FLAG;
use super::*;
use crate::lang::tr;

/// Size of such an icon.
pub(super) const SIZE: egui::Vec2 = vec2(24.0, 22.0);

/// Where the icon of the graph in `block` goes: the same place on every graph, clear
/// of the channels' flags at the scope graph's left edge.
pub(super) fn on_graph(block: Rect) -> Pos2 {
    block.min + vec2(FLAG.x + 9.0, 13.0)
}

/// Width of what a popup holds.
pub(super) const WIDTH: f32 = 300.0;

/// What a popup keeps at least of the window's height, where it has to cover the view
/// it belongs to.
const LEAST_HEIGHT: f32 = 300.0;

/// One of the icons.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Corner {
    Screen,
    References,
    Math,
    Decode,
    Spectrum,
    Xy,
    Zoom,
    Spectrogram,
    Scrollback,
    Bode,
}

impl Corner {
    pub(super) const ALL: [Corner; 10] = [
        Corner::Scrollback,
        Corner::Bode,
        Corner::Screen,
        Corner::References,
        Corner::Math,
        Corner::Decode,
        Corner::Spectrum,
        Corner::Xy,
        Corner::Zoom,
        Corner::Spectrogram,
    ];

    /// Its name in `OWNOSCOPE_POPUP`, which opens it for a picture.
    fn name(self) -> &'static str {
        match self {
            Corner::Screen => "screen",
            Corner::References => "references",
            Corner::Math => "math",
            Corner::Decode => "decode",
            Corner::Spectrum => "spectrum",
            Corner::Xy => "xy",
            Corner::Zoom => "zoom",
            Corner::Spectrogram => "spectrogram",
            Corner::Scrollback => "scrollback",
            Corner::Bode => "bode",
        }
    }

    pub(super) fn named(name: &str) -> Option<Corner> {
        Corner::ALL.into_iter().find(|c| c.name() == name)
    }

    fn icon(self) -> &'static str {
        match self {
            Corner::References => icons::LINE_SEGMENTS,
            Corner::Math => icons::FUNCTION,
            Corner::Decode => icons::BINARY,
            _ => icons::SLIDERS,
        }
    }

    pub(super) fn words(self) -> &'static str {
        match self {
            Corner::Screen => tr("Screen settings"),
            Corner::References => tr("Reference traces"),
            Corner::Math => tr("Math & cursors"),
            Corner::Decode => tr("Serial decode"),
            Corner::Spectrum => tr("Spectrum settings"),
            Corner::Xy => tr("XY settings"),
            Corner::Zoom => tr("Zoom settings"),
            Corner::Spectrogram => tr("Spectrogram settings"),
            Corner::Scrollback => tr("Scrollback settings"),
            Corner::Bode => tr("Bode settings"),
        }
    }

    /// Whether the popup opens over its icon: for the views under the screen, so that
    /// it covers as little of them as it can.
    fn opens_upwards(self) -> bool {
        matches!(self, Corner::Spectrum | Corner::Zoom | Corner::Scrollback)
    }
}

impl OscApp {
    /// The icon with its top left corner `at`, and the popup it opens. Draw it after
    /// what it lies on, so that it takes the clicks there.
    pub(super) fn corner_button(&mut self, ui: &mut Ui, at: Pos2, which: Corner) {
        // The scrollback's strip is a panel, the others lie on a graph.
        let pal = if which == Corner::Scrollback { self.ui_pal() } else { self.screen_pal() };
        let rect = Rect::from_min_size(at, SIZE);
        // Drags too, so that one starting here does not take hold of something behind.
        let button = ui.interact(rect, ui.scope_id().with(("corner", which.name())), Sense::click_and_drag());
        let lit = button.hovered() || button.has_focus();
        ui.painter().rect_filled(rect, egui::CornerRadius::same(10), pal.chip_fill());
        let font = egui::FontId::new(14.0, icons::family());
        let mut colour = if lit { pal.text } else { pal.text.gamma_multiply(0.7) };
        // Lit while what it sets is on.
        let on = match which {
            Corner::Math => self.s.math != MathOp::Off || self.s.cursor_mode != CursorMode::Off,
            Corner::Decode => self.s.decode_on,
            _ => false,
        };
        if on {
            colour = self.ui_pal().accent;
            let ring = Stroke::new(1.0, colour);
            ui.painter().rect_stroke(rect, egui::CornerRadius::same(10), ring, egui::StrokeKind::Inside);
        }
        ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, which.icon(), font, colour);
        let words = which.words();
        button.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, words));
        let button = button.on_hover_text(words);
        // These two are windows: the icon opens and closes them.
        if let Some(shown) = self.floating(which) {
            if button.clicked() {
                *shown = !*shown;
            }
            return;
        }
        // Not in the frame of a click, such as on the menu item that asked for it: the
        // popup would take that for a click beside it and close.
        if self.open_popup == Some(which) && ui.input(|i| i.pointer.any_click()) {
            ui.ctx().request_repaint();
        } else if self.open_popup == Some(which) {
            self.open_popup = None;
            ui_kit::open_menu(&button);
        }
        let window = ui.ctx().content_rect().height();
        // The frame's margins and some air.
        let most = window - 60.0;
        let (room, upwards) = if which.opens_upwards() {
            ((at.y - 100.0).clamp(LEAST_HEIGHT.min(most), most), true)
        } else {
            ((window - rect.bottom() - 40.0).clamp(LEAST_HEIGHT.min(most), most), false)
        };
        ui_kit::settings_popup(&button, upwards, |ui| {
            // The rows, and right of them to near the popup's edge the scroll bar.
            ui.set_width(WIDTH + ui_kit::BAR_ROOM);
            // A long popup may end between two rows: its bar says that there is more.
            let scroll = &mut ui.spacing_mut().scroll;
            (scroll.dormant_handle_opacity, scroll.floating_width) = (0.5, 4.0);
            // As wide as that also where the rows are not, or the bar moves in.
            egui::ScrollArea::vertical().auto_shrink([false, true]).min_scrolled_height(room).max_height(room).show(
                ui,
                |ui| {
                    ui.set_width(WIDTH);
                    self.corner_body(ui, which);
                },
            );
        });
    }

    pub(super) fn corner_body(&mut self, ui: &mut Ui, which: Corner) {
        match which {
            Corner::Screen => self.graph_rows(ui),
            Corner::References => self.reference_rows(ui),
            Corner::Math => self.math_cursor_rows(ui),
            Corner::Decode => self.decode_rows(ui),
            Corner::Spectrum => self.spectrum_settings(ui),
            Corner::Xy => self.xy_rows(ui),
            Corner::Zoom => self.zoom_rows(ui),
            Corner::Spectrogram => self.spectrogram_rows(ui),
            Corner::Scrollback => self.scrollback_rows(ui),
            Corner::Bode => self.bode_rows(ui),
        }
    }

    /// The switch of a popup that is a window of its own.
    fn floating(&mut self, which: Corner) -> Option<&mut bool> {
        match which {
            Corner::Math => Some(&mut self.show_math),
            Corner::Decode => Some(&mut self.show_decode),
            _ => None,
        }
    }

    /// The windows of cursors and math and of decoding. Each is dragged by any place
    /// without a control, and stays where it was put.
    pub(super) fn floating_windows(&mut self, ctx: &egui::Context) {
        for (which, aside) in [(Corner::Math, 0.0), (Corner::Decode, WIDTH + 60.0)] {
            if !self.floating(which).is_some_and(|shown| *shown) {
                continue;
            }
            let pal = self.ui_pal();
            let screen = ctx.content_rect();
            // Under the icons at first.
            let at = screen.min + vec2(70.0 + aside, 90.0);
            let mut close = false;
            egui::Window::new(which.words())
                .id(egui::Id::unique(("floating", which.name())))
                .title_bar(false)
                .resizable(false)
                .frame(ui_kit::dialog_frame(&ctx.global_style()))
                .default_pos(at)
                .show(ctx, |ui| {
                    ui.set_width(WIDTH + ui_kit::BAR_ROOM);
                    ui.horizontal(|ui| {
                        ui_kit::title(ui, which.words());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                            let words = tr("Close");
                            close = ui_kit::square_button(ui, pal, icons::CLOSE, words, false, 22.0, 14.0).clicked();
                        });
                    });
                    let room = (screen.height() - 150.0).max(200.0);
                    // A long one may end between two rows: its bar says that there is more.
                    let scroll = &mut ui.spacing_mut().scroll;
                    (scroll.dormant_handle_opacity, scroll.floating_width) = (0.5, 4.0);
                    let area = egui::ScrollArea::vertical().auto_shrink([false, true]);
                    area.min_scrolled_height(room).max_height(room).show(ui, |ui| {
                        ui.set_width(WIDTH);
                        self.corner_body(ui, which);
                    });
                });
            if close && let Some(shown) = self.floating(which) {
                *shown = false;
            }
        }
    }
}
