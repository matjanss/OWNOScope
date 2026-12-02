//! Our own small widgets in the style of the window (UI.md): cards, a segmented control,
//! icon buttons, a toggle and a stepper. Each is made of egui's own widgets or painted
//! from one response, so keyboard use and screen readers keep working.

use egui::{Align2, Color32, CornerRadius, FontId, Rect, Response, RichText, Sense, Stroke, Ui, vec2};

use super::icons;
use super::theme::{Palette, RADIUS, RADIUS_CARD, Semibold};

/// Height of a control: the window's 28 px target.
pub(super) const HEIGHT: f32 = 28.0;

/// A card: a rounded block one step above the panel with a hairline border and a
/// header that folds it. `open` is remembered per `id`.
pub(super) fn card<R>(
    ui: &mut Ui,
    pal: &Palette,
    id: impl std::hash::Hash + std::fmt::Debug,
    title: RichText,
    default_open: bool,
    body: impl FnOnce(&mut Ui) -> R,
) -> Option<R> {
    let id = ui.make_persistent_id(("card", id));
    let mut open = ui.data_mut(|d| *d.get_persisted_mut_or(id, default_open));
    let frame = egui::Frame::NONE
        .fill(pal.card)
        .stroke(Stroke::new(1.0, pal.line))
        .corner_radius(CornerRadius::same(RADIUS_CARD))
        .inner_margin(egui::Margin::symmetric(10, 8));
    let out = frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        let header = ui.horizontal(|ui| {
            let caret = if open { icons::CARET_DOWN } else { icons::CARET_RIGHT };
            ui.label(icons::text(caret, 12.0).color(pal.ink2));
            ui.label(title);
        });
        let click = ui.interact(header.response.rect, id.with("head"), Sense::click());
        if click.clicked() {
            open = !open;
            ui.data_mut(|d| d.insert_persisted(id, open));
        }
        click.on_hover_cursor(egui::CursorIcon::PointingHand);
        if open {
            ui.add_space(4.0);
            Some(body(ui))
        } else {
            None
        }
    });
    out.inner
}

/// A group of choices in one rounded track; the chosen one is lit. Returns whether the
/// choice changed.
pub(super) fn segmented<T: PartialEq + Copy>(
    ui: &mut Ui,
    pal: &Palette,
    value: &mut T,
    options: &[(T, RichText)],
) -> bool {
    let mut changed = false;
    egui::Frame::NONE
        .fill(pal.well)
        .stroke(Stroke::new(1.0, pal.line))
        .corner_radius(CornerRadius::same(RADIUS))
        .inner_margin(egui::Margin::same(2))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.horizontal(|ui| {
                for (v, text) in options {
                    let chosen = *value == *v;
                    let text = if chosen { text.clone().color(pal.accent) } else { text.clone() };
                    let button = egui::Button::new(text)
                        .fill(if chosen { pal.accent_soft } else { Color32::TRANSPARENT })
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(RADIUS - 2))
                        .min_size(vec2(0.0, HEIGHT - 8.0));
                    if ui.add(button).clicked() && !chosen {
                        *value = *v;
                        changed = true;
                    }
                }
            });
        });
    changed
}

/// A square button with an icon and a tooltip; `lit` shows it as switched on.
pub(super) fn icon_button(ui: &mut Ui, pal: &Palette, icon: &str, tip: &str, lit: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(HEIGHT, HEIGHT), Sense::click());
    let hover = response.hovered() || response.has_focus();
    if ui.is_rect_visible(rect) {
        let fill = match (lit, hover) {
            (true, _) => pal.accent_soft,
            (false, true) => pal.raised,
            _ => Color32::TRANSPARENT,
        };
        ui.painter().rect_filled(rect, CornerRadius::same(RADIUS), fill);
        if response.has_focus() {
            ui.painter().rect_stroke(
                rect,
                CornerRadius::same(RADIUS),
                Stroke::new(1.5, pal.accent),
                egui::StrokeKind::Inside,
            );
        }
        let colour = if lit {
            pal.accent
        } else if hover {
            pal.ink
        } else {
            pal.ink2
        };
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, icon, FontId::new(17.0, icons::family()), colour);
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tip));
    response.on_hover_text(tip)
}

/// An icon with a word, for the top bar; `fill` makes it one of the two filled buttons.
pub(super) fn text_button(
    ui: &mut Ui,
    pal: &Palette,
    icon: Option<&str>,
    text: &str,
    fill: Option<Color32>,
) -> Response {
    let colour = if fill.is_some() {
        Color32::WHITE
    } else if ui.is_enabled() {
        pal.ink
    } else {
        pal.ink2
    };
    let label: egui::WidgetText = match icon {
        Some(i) => icons::with_label(i, text, 14.0, colour).into(),
        None => RichText::new(text).color(colour).into(),
    };
    let mut button = egui::Button::new(label).min_size(vec2(0.0, HEIGHT));
    if let Some(f) = fill {
        button = button.fill(f).stroke(Stroke::NONE);
    }
    ui.add(button)
}

/// A switch: a pill that is lit when on.
pub(super) fn toggle(ui: &mut Ui, pal: &Palette, on: &mut bool) -> Response {
    let (rect, mut response) = ui.allocate_exact_size(vec2(34.0, 18.0), Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, *on, ""));
    let (track, knob) = if *on { (pal.accent, pal.on_accent) } else { (pal.line2, pal.ink) };
    let r = rect.height() / 2.0;
    ui.painter().rect_filled(rect, CornerRadius::same(r as u8), track);
    let x = if *on { rect.right() - r } else { rect.left() + r };
    ui.painter().circle_filled(egui::pos2(x, rect.center().y), r - 3.0, knob);
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(2.0),
            CornerRadius::same(r as u8 + 2),
            Stroke::new(1.5, pal.accent),
            egui::StrokeKind::Outside,
        );
    }
    response
}

/// A switch with its words after it.
pub(super) fn toggle_row(ui: &mut Ui, pal: &Palette, on: &mut bool, text: &str) -> Response {
    ui.horizontal(|ui| {
        let r = toggle(ui, pal, on);
        ui.label(text);
        r
    })
    .inner
}

/// [−] value [+] over a list of settings: the value is a drop-down. Returns the rect of
/// the whole knob, for the mouse wheel.
pub(super) fn stepper(
    ui: &mut Ui,
    pal: &Palette,
    id: impl std::hash::Hash + std::fmt::Debug,
    idx: &mut usize,
    len: usize,
    name: impl Fn(usize) -> String,
) -> Rect {
    let inner = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        if icon_button(ui, pal, icons::MINUS, "−", false).clicked() && *idx > 0 {
            *idx -= 1;
        }
        egui::ComboBox::from_id_salt(id)
            .width(ui.available_width().min(96.0) - HEIGHT)
            .selected_text(name(*idx))
            .show_ui(ui, |ui| {
                for i in 0..len {
                    ui.selectable_value(idx, i, name(i));
                }
            });
        if icon_button(ui, pal, icons::PLUS, "+", false).clicked() && *idx + 1 < len {
            *idx += 1;
        }
    });
    inner.response.rect
}
