//! Our own small widgets in the style of the window (UI.md): cards, a segmented control,
//! icon buttons, a toggle and a stepper. Each is made of egui's own widgets or painted
//! from one response, so keyboard use and screen readers keep working.

use egui::{Align2, Color32, CornerRadius, FontId, Rect, Response, RichText, Sense, Stroke, Ui, vec2};

use super::icons;
use super::theme::{Palette, RADIUS, RADIUS_CARD};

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
    segmented_in(ui, pal, value, options, false)
}

/// Like `segmented`, over the whole width, the choices equally wide.
pub(super) fn segmented_wide<T: PartialEq + Copy>(
    ui: &mut Ui,
    pal: &Palette,
    value: &mut T,
    options: &[(T, RichText)],
) -> bool {
    segmented_in(ui, pal, value, options, true)
}

fn segmented_in<T: PartialEq + Copy>(
    ui: &mut Ui,
    pal: &Palette,
    value: &mut T,
    options: &[(T, RichText)],
    wide: bool,
) -> bool {
    let mut changed = false;
    // The frame's margin and stroke take 6 px; the gaps between choices 2 px each.
    let each = if wide {
        (ui.available_width() - 6.0 - 2.0 * (options.len() as f32 - 1.0)) / options.len() as f32
    } else {
        0.0
    };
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
                        .min_size(vec2(each, HEIGHT - 8.0));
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
    square_button(ui, pal, icon, tip, lit, HEIGHT, 17.0)
}

/// A tile of the tool rail.
pub(super) fn rail_button(ui: &mut Ui, pal: &Palette, icon: &str, tip: &str, lit: bool) -> Response {
    square_button(ui, pal, icon, tip, lit, 36.0, 19.0)
}

/// The short line between two groups of the tool rail.
pub(super) fn rail_separator(ui: &mut Ui, pal: &Palette) {
    let (rect, _) = ui.allocate_exact_size(vec2(20.0, 9.0), Sense::hover());
    ui.painter().hline(rect.x_range(), rect.center().y, Stroke::new(1.0, pal.line2));
}

fn square_button(ui: &mut Ui, pal: &Palette, icon: &str, tip: &str, lit: bool, side: f32, size: f32) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(side, side), Sense::click());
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
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, icon, FontId::new(size, icons::family()), colour);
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

/// A quiet button with a word and a caret, that opens a menu.
pub(super) fn menu_text_button(ui: &mut Ui, pal: &Palette, text: &str) -> Response {
    let mut job = egui::text::LayoutJob::default();
    job.append(text, 0.0, egui::TextFormat::simple(FontId::proportional(14.0), pal.ink2));
    job.append(icons::CARET_DOWN, 6.0, egui::TextFormat::simple(FontId::new(12.0, icons::family()), pal.ink2));
    ui.add(egui::Button::new(job).frame_when_inactive(false).min_size(vec2(0.0, HEIGHT)))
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
        select(ui, id, (ui.available_width() - HEIGHT - 6.0 - 18.0).max(40.0), idx, len, &name);
        if icon_button(ui, pal, icons::PLUS, "+", false).clicked() && *idx + 1 < len {
            *idx += 1;
        }
    });
    inner.response.rect
}

/// A drop-down over a list, as wide as the room: the look of the stepper's middle.
pub(super) fn select(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    width: f32,
    idx: &mut usize,
    len: usize,
    name: impl Fn(usize) -> String,
) {
    egui::ComboBox::from_id_salt(id).width(width).selected_text(name(*idx)).show_ui(ui, |ui| {
        for i in 0..len {
            ui.selectable_value(idx, i, name(i));
        }
    });
}

/// A pill that is lit when on: a choice among many, such as one reading to show.
pub(super) fn chip(ui: &mut Ui, pal: &Palette, on: &mut bool, text: &str) -> Response {
    let text = RichText::new(text).size(13.0);
    let button = egui::Button::new(if *on { text.color(pal.accent) } else { text })
        .fill(if *on { pal.accent_soft } else { pal.well })
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(255))
        .min_size(vec2(0.0, HEIGHT - 4.0));
    let mut response = ui.add(button);
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    response
}

/// A small pill that says how things stand, in the colour of what it is about.
pub(super) fn state_chip(ui: &mut Ui, pal: &Palette, text: &str, colour: Color32) -> Response {
    let galley = ui.painter().layout_no_wrap(text.to_string(), FontId::proportional(11.5), colour);
    let (rect, response) = ui.allocate_exact_size(galley.size() + vec2(14.0, 5.0), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(255), pal.well);
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, colour);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, text));
    response
}

/// The number of a channel, on its colour.
pub(super) fn badge(ui: &mut Ui, text: &str, colour: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(6), colour);
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        FontId::proportional(13.0),
        Color32::from_rgb(0x10, 0x14, 0x1c),
    );
}

/// Three dots that open a menu of the less used settings. Returns the button's response;
/// pass it to `popup`.
pub(super) fn dots_button(ui: &mut Ui, pal: &Palette, tip: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(HEIGHT - 6.0, HEIGHT - 6.0), Sense::click());
    let hover = response.hovered() || response.has_focus();
    if hover {
        ui.painter().rect_filled(rect, CornerRadius::same(RADIUS), pal.raised);
    }
    let colour = if hover { pal.ink } else { pal.ink2 };
    for dx in [-5.0, 0.0, 5.0] {
        ui.painter().circle_filled(rect.center() + vec2(dx, 0.0), 1.6, colour);
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tip));
    response.on_hover_text(tip)
}

/// The menu that a `dots_button` opens; it stays open while its controls are used.
pub(super) fn popup(button: &Response, body: impl FnOnce(&mut Ui)) {
    egui::Popup::menu(button)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .align(egui::RectAlign::BOTTOM_END)
        .show(|ui| {
            ui.set_min_width(230.0);
            body(ui);
        });
}

/// A label, a slider and a box with the value and its unit, in one row.
pub(super) fn slider_row(
    ui: &mut Ui,
    pal: &Palette,
    label: &str,
    value: &mut f64,
    range: std::ops::RangeInclusive<f64>,
    decimals: usize,
    unit: &str,
) -> bool {
    let mut changed = false;
    let span = range_len(&range);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.label(RichText::new(label).size(12.5).color(pal.ink2));
        let room = (ui.available_width() - 92.0).max(40.0);
        ui.spacing_mut().slider_width = room;
        changed |= ui.add(egui::Slider::new(value, range.clone()).show_value(false)).changed();
        changed |= ui
            .add(
                egui::DragValue::new(value)
                    .range(range)
                    .speed(span * 0.004)
                    .fixed_decimals(decimals)
                    .suffix(format!(" {unit}"))
                    .min_decimals(decimals),
            )
            .changed();
    });
    changed
}

fn range_len(r: &std::ops::RangeInclusive<f64>) -> f64 {
    r.end() - r.start()
}

/// A card that does not fold, of a fixed height so that cards side by side line up;
/// `outline` draws it with the accent's border (the selected channel).
pub(super) fn plain_card<R>(
    ui: &mut Ui,
    pal: &Palette,
    outline: bool,
    height: f32,
    body: impl FnOnce(&mut Ui) -> R,
) -> R {
    let stroke = if outline { Stroke::new(1.5, pal.accent) } else { Stroke::new(1.0, pal.line) };
    egui::Frame::NONE
        .fill(pal.card)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(RADIUS_CARD))
        .inner_margin(egui::Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height(height);
            ui.spacing_mut().item_spacing = vec2(6.0, 7.0);
            body(ui)
        })
        .inner
}

/// Tabs as text with a line under the chosen one, over a hairline.
pub(super) fn tabs<T: PartialEq + Copy>(ui: &mut Ui, pal: &Palette, value: &mut T, options: &[(T, String)]) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 16.0;
        for (v, text) in options {
            let chosen = *value == *v;
            let colour = if chosen { pal.accent } else { pal.ink2 };
            let galley = ui.painter().layout_no_wrap(text.clone(), FontId::proportional(13.5), colour);
            let (rect, response) = ui.allocate_exact_size(vec2(galley.size().x, HEIGHT + 2.0), Sense::click());
            let colour = if chosen {
                pal.accent
            } else if response.hovered() {
                pal.ink
            } else {
                pal.ink2
            };
            ui.painter().text(rect.center(), Align2::CENTER_CENTER, text, FontId::proportional(13.5), colour);
            if chosen {
                let y = rect.bottom() + 2.0;
                ui.painter().line_segment(
                    [egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)],
                    Stroke::new(2.0, pal.accent),
                );
            }
            response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, chosen, text));
            if response.clicked() {
                *value = *v;
            }
            response.on_hover_cursor(egui::CursorIcon::PointingHand);
        }
    });
    // The hairline under all tabs, below the chosen one's line.
    let y = ui.cursor().top() + 3.0;
    ui.painter().hline(ui.max_rect().x_range(), y, Stroke::new(1.0, pal.line));
    ui.add_space(8.0);
}
