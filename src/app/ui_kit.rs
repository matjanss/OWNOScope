//! Our own small widgets in the style of the window (UI.md): cards, a segmented control,
//! icon buttons, a toggle and a stepper. Each is made of egui's own widgets or painted
//! from one response, so keyboard use and screen readers keep working.

use egui::{Align2, Color32, CornerRadius, FontId, Rect, Response, RichText, Sense, Stroke, Ui, vec2};

use super::icons;
use super::theme::{Palette, RADIUS, RADIUS_CARD, Semibold};

/// Height of a control: the window's 28 px target.
pub(super) const HEIGHT: f32 = 28.0;

/// Size of the title of a dialog or a section. Other text keeps the style's sizes.
pub(super) const TITLE: f32 = 15.0;
/// Between the edge of a dialog or notice and what it holds.
const DIALOG_MARGIN: i8 = 20;
/// Between the edge of a popup of settings and what it holds.
const POPUP_MARGIN: i8 = 16;
/// The margin right of a settings popup, whose scroll bar stands in the rest of it.
const BAR_MARGIN: i8 = 4;
/// What a settings popup's body has right of its rows, for its scroll bar.
pub(super) const BAR_ROOM: f32 = (POPUP_MARGIN - BAR_MARGIN) as f32;
/// The same for a menu or a drop-down list, whose lines have a highlight of their own.
const LIST_MARGIN: i8 = 10;

/// The title of a dialog, notice or section.
/// How far the mouse wheel was turned in this frame, in notches (away from the user is
/// positive), with the modifiers held. Read from the wheel's own events: egui makes a
/// sideways scroll of Shift and the wheel, and a zoom of Ctrl and the wheel.
pub(super) fn wheel_turn(ui: &Ui) -> Option<(f32, egui::Modifiers)> {
    ui.input(|i| {
        let mut turned: Option<(f32, egui::Modifiers)> = None;
        for event in &i.events {
            if let egui::Event::MouseWheel { unit, delta, modifiers, .. } = event {
                // Some systems turn Shift and the wheel into a sideways turn themselves.
                let d = if delta.y == 0.0 && modifiers.shift { delta.x } else { delta.y };
                let notches = match unit {
                    egui::MouseWheelUnit::Point => d / 50.0,
                    egui::MouseWheelUnit::Line => d,
                    egui::MouseWheelUnit::Page => d * 3.0,
                };
                let (sum, held) = turned.get_or_insert((0.0, *modifiers));
                (*sum, *held) = (*sum + notches, *modifiers);
            }
        }
        turned.filter(|(sum, _)| *sum != 0.0)
    })
}

pub(super) fn title(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).semibold().size(TITLE));
    ui.add_space(4.0);
}

/// The frame of a dialog or notice. egui's own gives it a menu's narrow margin.
pub(super) fn dialog_frame(style: &egui::Style) -> egui::Frame {
    egui::Frame::popup(style).inner_margin(egui::Margin::same(DIALOG_MARGIN))
}

/// A modal dialog of `width`, with its title.
pub(super) fn dialog<R>(
    ctx: &egui::Context,
    id: egui::Id,
    width: f32,
    heading: &str,
    body: impl FnOnce(&mut Ui) -> R,
) -> egui::ModalResponse<R> {
    egui::Modal::new(id).frame(dialog_frame(&ctx.global_style())).show(ctx, |ui| {
        ui.set_width(width);
        title(ui, heading);
        body(ui)
    })
}

/// egui's menu under `button`, with room around its lines: for menus and drop-down
/// lists. Tooltips share egui's menu margin, so it is not set for the whole window.
pub(super) fn drop_menu(button: &Response) -> egui::Popup<'_> {
    let frame = egui::Frame::popup(&button.ctx.global_style()).inner_margin(egui::Margin::same(LIST_MARGIN));
    egui::Popup::menu(button).frame(frame)
}

/// Give the submenus opened from here the room that `drop_menu` has.
pub(super) fn roomy_submenus(ui: &mut Ui) {
    ui.spacing_mut().menu_margin = egui::Margin::same(LIST_MARGIN);
}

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
    segmented_in(ui, pal, value, options, &[], &[], false)
}

/// Like `segmented`, with a tooltip for each choice (an empty one for none).
pub(super) fn segmented_hints<T: PartialEq + Copy>(
    ui: &mut Ui,
    pal: &Palette,
    value: &mut T,
    options: &[(T, RichText)],
    hints: &[&str],
) -> bool {
    segmented_in(ui, pal, value, options, hints, &[], false)
}

/// `segmented_wide` where `offered` says which choices can be taken: the others are
/// greyed.
pub(super) fn segmented_wide_offered<T: PartialEq + Copy>(
    ui: &mut Ui,
    pal: &Palette,
    value: &mut T,
    options: &[(T, RichText)],
    offered: &[bool],
) -> bool {
    segmented_in(ui, pal, value, options, &[], offered, true)
}

/// Like `segmented`, over the whole width, the choices equally wide.
pub(super) fn segmented_wide<T: PartialEq + Copy>(
    ui: &mut Ui,
    pal: &Palette,
    value: &mut T,
    options: &[(T, RichText)],
) -> bool {
    segmented_in(ui, pal, value, options, &[], &[], true)
}

/// `segmented_wide` with a tooltip for each choice.
pub(super) fn segmented_wide_hints<T: PartialEq + Copy>(
    ui: &mut Ui,
    pal: &Palette,
    value: &mut T,
    options: &[(T, RichText)],
    hints: &[&str],
) -> bool {
    segmented_in(ui, pal, value, options, hints, &[], true)
}

fn segmented_in<T: PartialEq + Copy>(
    ui: &mut Ui,
    pal: &Palette,
    value: &mut T,
    options: &[(T, RichText)],
    hints: &[&str],
    offered: &[bool],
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
            if wide {
                // The width comes from the room, not from the words and their margins.
                ui.spacing_mut().button_padding.x = 2.0;
            }
            ui.horizontal(|ui| {
                for (i, (v, text)) in options.iter().enumerate() {
                    let there = offered.get(i).copied().unwrap_or(true);
                    let chosen = *value == *v && there;
                    let text = match (there, chosen) {
                        // Its own colour would make it look as if it could be taken.
                        (false, _) => text.clone().color(pal.ink2),
                        (true, true) => text.clone().color(pal.accent),
                        (true, false) => text.clone(),
                    };
                    let button = egui::Button::new(text)
                        .fill(if chosen { pal.accent_soft } else { Color32::TRANSPARENT })
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(RADIUS - 2))
                        .min_size(vec2(each, HEIGHT - 8.0));
                    let mut response = ui.add_enabled(there, button);
                    if let Some(hint) = hints.get(i).filter(|h| !h.is_empty()) {
                        response = response.on_hover_text(*hint);
                    }
                    if response.clicked() && !chosen {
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

pub(super) fn square_button(
    ui: &mut Ui,
    pal: &Palette,
    icon: &str,
    tip: &str,
    lit: bool,
    side: f32,
    size: f32,
) -> Response {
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

/// The width a `text_button` with an icon takes.
pub(super) fn text_button_width(ui: &Ui, icon: &str, text: &str) -> f32 {
    let label = egui::WidgetText::from(icons::with_label(icon, text, 14.0, Color32::WHITE));
    let galley = label.into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Button);
    galley.size().x + 2.0 * ui.spacing().button_padding.x
}

/// A filled button of a given width.
pub(super) fn run_button(ui: &mut Ui, icon: &str, text: &str, fill: Color32, width: f32) -> Response {
    let label = icons::with_label(icon, text, 14.0, Color32::WHITE);
    let button = egui::Button::new(label).fill(fill).stroke(Stroke::NONE).min_size(vec2(width.ceil(), HEIGHT));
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

/// A switch with its words after it; a click on the words turns it too.
pub(super) fn toggle_row(ui: &mut Ui, pal: &Palette, on: &mut bool, text: &str) -> Response {
    ui.horizontal(|ui| {
        let mut switch = toggle(ui, pal, on);
        let words = ui.add(egui::Label::new(text).wrap().selectable(false).sense(Sense::click()));
        if words.clicked() {
            *on = !*on;
            switch.mark_changed();
        }
        switch.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, ui.is_enabled(), *on, text));
        switch.union(words)
    })
    .inner
}

/// The quiet name in front of a control.
pub(super) fn name(ui: &mut Ui, pal: &Palette, text: &str) -> Response {
    ui.label(RichText::new(text).size(12.5).color(pal.ink2))
}

/// Rows of a name and its control, the controls under each other. Fill it with `row`.
pub(super) fn form(ui: &mut Ui, id: impl std::hash::Hash + std::fmt::Debug, rows: impl FnOnce(&mut Ui)) {
    egui::Grid::new(id).num_columns(2).spacing([10.0, 7.0]).min_col_width(0.0).show(ui, rows);
}

/// One line of a `form`.
pub(super) fn row<R>(ui: &mut Ui, pal: &Palette, text: &str, body: impl FnOnce(&mut Ui) -> R) -> R {
    name(ui, pal, text);
    let inner = ui.horizontal(body).inner;
    ui.end_row();
    inner
}

/// A name and its control that stay together in a `horizontal_wrapped` line: the two
/// go to the next line when they do not fit. `key` tells the fields of a line apart.
pub(super) fn field<R>(ui: &mut Ui, pal: &Palette, key: &str, text: &str, body: impl FnOnce(&mut Ui) -> R) -> R {
    let id = ui.scope_id().with(("field", key));
    // What it took the last time; before that, a line of its own.
    let known = ui.data(|d| d.get_temp::<f32>(id));
    let room = known.unwrap_or(ui.max_rect().width());
    let layout = egui::Layout::left_to_right(egui::Align::Center);
    let out = ui.allocate_ui_with_layout(vec2(room, HEIGHT), layout, |ui| {
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
        if !text.is_empty() {
            name(ui, pal, text);
        }
        body(ui)
    });
    let width = out.response.rect.width();
    if known != Some(width) {
        ui.data_mut(|d| d.insert_temp(id, width));
        ui.ctx().request_repaint();
    }
    out.inner
}

/// The width that the longest of the names of a few lines takes, for `line`.
pub(super) fn column(ui: &Ui, names: &[&str]) -> f32 {
    let width = |text: &&str| {
        ui.painter().layout_no_wrap(text.to_string(), FontId::proportional(12.5), Color32::WHITE).size().x
    };
    names.iter().map(width).fold(0.0, f32::max).ceil()
}

/// A line of a narrow panel: the name in a column of `column` points, so that the
/// controls of the lines start under each other, and the control in the rest.
pub(super) fn line<R>(ui: &mut Ui, pal: &Palette, column: f32, text: &str, body: impl FnOnce(&mut Ui) -> R) -> R {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let galley = ui.painter().layout_no_wrap(text.to_string(), FontId::proportional(12.5), pal.ink2);
        let (rect, response) = ui.allocate_exact_size(vec2(column.max(galley.size().x), HEIGHT - 4.0), Sense::hover());
        let at = egui::pos2(rect.left(), rect.center().y - galley.size().y / 2.0);
        ui.painter().galley(at, galley, pal.ink2);
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, text));
        body(ui)
    })
    .inner
}

/// One of a few choices: side by side where there is room for them, as `segmented`
/// shows them, and a drop-down where there is not. Returns whether the choice changed.
pub(super) fn choose<T: PartialEq + Copy>(
    ui: &mut Ui,
    pal: &Palette,
    id: impl std::hash::Hash + std::fmt::Debug,
    value: &mut T,
    options: &[(T, RichText)],
    hints: &[&str],
) -> bool {
    let padding = 2.0 * ui.spacing().button_padding.x;
    let natural: f32 = options
        .iter()
        .map(|(_, text)| {
            let galley = egui::WidgetText::from(text.clone()).into_galley(
                ui,
                Some(egui::TextWrapMode::Extend),
                f32::INFINITY,
                egui::TextStyle::Button,
            );
            galley.size().x + padding + 2.0
        })
        .sum();
    if natural + 6.0 <= ui.available_width() {
        return segmented_hints(ui, pal, value, options, hints);
    }
    let all: Vec<T> = options.iter().map(|o| o.0).collect();
    let place = |v: &T| all.iter().position(|x| x == v).unwrap_or(0);
    let name = |v: &T| options[place(v)].1.text().to_string();
    let width = ui.available_width().min(180.0);
    pick(ui, id, width, value, &all, name).changed()
}

/// A card over the whole width that does not fold, for a group of controls or readings.
pub(super) fn group<R>(ui: &mut Ui, pal: &Palette, body: impl FnOnce(&mut Ui) -> R) -> R {
    plain_card(ui, pal, false, 0.0, body)
}

/// A slider over the room left, and its value in a box of `width` after it. `value` makes
/// the box, with the same value.
pub(super) fn slider(
    ui: &mut Ui,
    number: &mut f64,
    range: std::ops::RangeInclusive<f64>,
    width: f32,
    value: impl FnOnce(&mut f64) -> egui::DragValue<'_>,
) -> Response {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.spacing_mut().slider_width = (ui.available_width() - width - 8.0).clamp(30.0, 220.0);
        let slider = slide(ui, number, range);
        let boxed = value_box(ui, width, value(number));
        slider.union(boxed)
    })
    .inner
}

/// Where the window keeps how far a slider's knob moves for the pointer's movement.
fn feel_id() -> egui::Id {
    egui::Id::unique("ui_kit::slider_feel")
}

/// Sets how far a slider's knob moves for the pointer's movement: 1 follows the
/// pointer, less moves it by that part of the pointer's movement (the preference).
pub(super) fn set_slider_feel(ctx: &egui::Context, factor: f64) {
    ctx.data_mut(|d| d.insert_temp(feel_id(), factor));
}

/// A slider over `range` without its value, of the style's slider width. Slowed down
/// as `set_slider_feel` says: then the knob is not put where the pointer goes down,
/// but moved by part of how far it then goes.
pub(super) fn slide(ui: &mut Ui, number: &mut f64, range: std::ops::RangeInclusive<f64>) -> Response {
    let before = *number;
    let mut response = ui.add(egui::Slider::new(number, range.clone()).show_value(false));
    let factor = ui.ctx().data(|d| d.get_temp::<f64>(feel_id())).unwrap_or(1.0);
    if factor < 1.0 {
        let start_id = response.id.with("feel");
        if response.is_pointer_button_down_on() {
            let start = ui.data_mut(|d| *d.get_temp_mut_or(start_id, before));
            let moved = ui.input(|i| i.pointer.interact_pos().zip(i.pointer.press_origin()).map(|(p, o)| p.x - o.x));
            let span = range.end() - range.start();
            let width = response.rect.width().max(1.0) as f64;
            let new = (start + moved.unwrap_or(0.0) as f64 / width * span * factor).clamp(*range.start(), *range.end());
            *number = new;
            if new != before {
                response.mark_changed();
            }
        } else {
            ui.data_mut(|d| d.remove::<f64>(start_id));
        }
    }
    response
}

/// A list this long gets a box to search it.
const SEARCHED: usize = 14;

/// A drop-down of `width` over values: the chosen one on its button, the others in its
/// list, which can be searched when it is long. Returns the button, marked as changed
/// when another value was picked.
pub(super) fn pick<T: PartialEq + Clone>(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    width: f32,
    value: &mut T,
    all: &[T],
    name: impl Fn(&T) -> String,
) -> Response {
    pick_hints(ui, id, width, value, all, name, |_| "")
}

/// `pick` with a tooltip for each entry (an empty one for none).
pub(super) fn pick_hints<T: PartialEq + Clone>(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    width: f32,
    value: &mut T,
    all: &[T],
    name: impl Fn(&T) -> String,
    hint: impl Fn(&T) -> &'static str,
) -> Response {
    ui.push_id(id, |ui| {
        let mut button = choice_button(ui, width, &name(value));
        let searched = all.len() >= SEARCHED;
        let query_id = button.id.with("search");
        let opening = button.clicked();
        if opening {
            ui.data_mut(|d| d.remove::<String>(query_id));
        }
        let mut picked = None;
        let close = if searched {
            egui::PopupCloseBehavior::CloseOnClickOutside
        } else {
            egui::PopupCloseBehavior::CloseOnClick
        };
        drop_menu(&button).width(width).close_behavior(close).show(|ui| {
            ui.set_min_width((width - 12.0).max(if searched { 160.0 } else { 0.0 }));
            let mut query = ui.data(|d| d.get_temp::<String>(query_id)).unwrap_or_default();
            let mut enter = false;
            if searched {
                let edit = egui::TextEdit::singleline(&mut query)
                    .desired_width(f32::INFINITY)
                    .hint_text(crate::lang::tr("Search"));
                let field = ui.add(edit);
                if opening {
                    field.request_focus();
                }
                enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                ui.data_mut(|d| d.insert_temp(query_id, query.clone()));
            }
            let wanted = query.trim().to_lowercase();
            egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                for entry in all {
                    let text = name(entry);
                    if !text.to_lowercase().contains(&wanted) {
                        continue;
                    }
                    let mut line = ui.selectable_label(entry == value, text);
                    let hint = hint(entry);
                    if !hint.is_empty() {
                        line = line.on_hover_text(hint);
                    }
                    // Enter takes the first that matches.
                    if line.clicked() || enter {
                        picked = Some(entry.clone());
                        enter = false;
                        if searched {
                            ui.close();
                        }
                    }
                }
            });
        });
        if let Some(new) = picked
            && new != *value
        {
            *value = new;
            button.mark_changed();
        }
        button
    })
    .inner
}

/// [−] value [+] over a list of settings: the value is a drop-down. Takes `width`.
/// Returns the rect of the whole knob, for the mouse wheel.
pub(super) fn stepper(
    ui: &mut Ui,
    pal: &Palette,
    id: impl std::hash::Hash + std::fmt::Debug,
    width: f32,
    idx: &mut usize,
    len: usize,
    name: impl Fn(usize) -> String,
) -> Rect {
    let inner = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        let step = |ui: &mut Ui, icon, word| square_button(ui, pal, icon, word, false, STEP, 15.0);
        if step(ui, icons::MINUS, "−").clicked() && *idx > 0 {
            *idx -= 1;
        }
        select(ui, id, (width - 2.0 * (STEP + 3.0)).max(40.0), idx, len, &name);
        if step(ui, icons::PLUS, "+").clicked() && *idx + 1 < len {
            *idx += 1;
        }
    });
    inner.response.rect
}

/// Width of a stepper's − and + buttons.
const STEP: f32 = 20.0;

/// A drop-down over a list: the chosen entry centred on a button of `width`, the
/// entries of the open list left-aligned.
pub(super) fn select(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    width: f32,
    idx: &mut usize,
    len: usize,
    name: impl Fn(usize) -> String,
) -> Response {
    ui.push_id(id, |ui| {
        let button = choice_button(ui, width, &name(*idx));
        drop_menu(&button).width(width).show(|ui| {
            ui.set_min_width(width - 12.0);
            egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                for i in 0..len {
                    ui.selectable_value(idx, i, name(i));
                }
            });
        });
        button
    })
    .inner
}

/// The size of the words on buttons here, for the controls that lay out their own.
fn text_size(ui: &Ui) -> f32 {
    let style = ui.style();
    style.override_font_id.as_ref().map_or_else(|| egui::TextStyle::Button.resolve(style).size, |f| f.size)
}

/// The theme's highlight colour, for what the pointer is on.
fn highlight(ui: &Ui) -> Color32 {
    ui.visuals().selection.stroke.color
}

/// A button of `width` with its text and a down arrow in the middle, that opens a list of
/// choices. A long text gets smaller before it loses the end.
pub(super) fn choice_button(ui: &mut Ui, width: f32, text: &str) -> Response {
    const ARROW: f32 = 10.0;
    let ink = Color32::PLACEHOLDER;
    let arrow = FontId::new(ARROW, icons::family());
    let wide = |size: f32| ui.painter().layout_no_wrap(text.to_string(), FontId::proportional(size), ink).size().x;
    let mut size = text_size(ui);
    while size > 11.0 && wide(size) + ARROW + 6.0 > width {
        size -= 0.5;
    }
    let response = ui
        .scope(|ui| {
            ui.spacing_mut().button_padding.x = 1.0;
            // The arrow in the highlight colour while the pointer is on the button
            // (as it was a frame ago: the button is made after its words).
            let hovered = ui.ctx().read_response(ui.next_auto_id()).is_some_and(|r| r.hovered());
            let arrow_ink = if hovered { highlight(ui) } else { ink };
            let mut job = egui::text::LayoutJob::default();
            job.append(text, 0.0, egui::TextFormat::simple(FontId::proportional(size), ink));
            let gap = if text.is_empty() { 0.0 } else { 3.0 };
            let mut format = egui::TextFormat::simple(arrow, arrow_ink);
            format.valign = egui::Align::Center;
            job.append(icons::CARET_DOWN, gap, format);
            ui.add_sized(vec2(width, HEIGHT - 4.0), egui::Button::new(job).truncate())
        })
        .inner;
    // For screen readers: the words, without the arrow.
    response.widget_info(|| egui::WidgetInfo {
        label: Some(text.to_string()),
        current_text_value: Some(text.to_string()),
        ..egui::WidgetInfo::new(egui::Role::ComboBox)
    });
    response
}

/// A box of `width` that is typed into, with an arrow at its end that opens a list. What
/// is typed is taken on Enter or when the box is left, not on Escape: `typed` gets it.
/// `list` draws the choices. Returns the box's response.
pub(super) fn type_or_pick(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    width: f32,
    shown: &str,
    typed: impl FnOnce(&str),
    list: impl FnOnce(&mut Ui),
) -> Response {
    // The arrow's part: wide enough to hit without aiming.
    const ARROW: f32 = 24.0;
    let id = ui.make_persistent_id(id);
    let (rect, whole) = ui.allocate_exact_size(vec2(width, HEIGHT - 4.0), Sense::hover());
    let look = ui.visuals().widgets.inactive;
    ui.painter().rect_filled(rect, look.corner_radius, look.weak_bg_fill);
    let words = Rect::from_min_max(rect.min, egui::pos2(rect.right() - ARROW, rect.bottom()));
    let end = Rect::from_min_max(egui::pos2(words.right(), rect.top()), rect.max);

    let edit_id = id.with("edit");
    let kept = ui.data(|d| d.get_temp::<String>(edit_id));
    let mut text = kept.unwrap_or_else(|| shown.to_string());
    // A long value gets smaller before it loses its end.
    let wide =
        |size: f32| ui.painter().layout_no_wrap(text.clone(), FontId::proportional(size), Color32::WHITE).size().x;
    let mut size = text_size(ui);
    while size > 11.0 && wide(size) + 6.0 > words.width() {
        size -= 0.5;
    }
    let edit = egui::TextEdit::singleline(&mut text)
        .id(edit_id)
        .frame(egui::Frame::NONE)
        .margin(egui::Margin::symmetric(2, 0))
        .font(FontId::proportional(size))
        .desired_width(words.width() - 4.0)
        .align(Align2::CENTER_CENTER);
    let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(words));
    let field = inner.put(words, edit);
    if field.gained_focus() {
        // All selected, so that typing replaces it.
        let mut state = egui::TextEdit::load_state(ui.ctx(), edit_id).unwrap_or_default();
        let all =
            egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(text.chars().count()));
        state.cursor.set_char_range(Some(all));
        state.store(ui.ctx(), edit_id);
    }
    if field.has_focus() {
        ui.painter().rect_stroke(rect, look.corner_radius, ui.visuals().selection.stroke, egui::StrokeKind::Inside);
        ui.data_mut(|d| d.insert_temp(edit_id, text));
    } else {
        if field.lost_focus() && !ui.input(|i| i.key_pressed(egui::Key::Escape)) && text != shown {
            typed(&text);
        }
        ui.data_mut(|d| d.remove::<String>(edit_id));
    }

    let arrow = ui.interact(end, id.with("arrow"), Sense::click());
    let lit = arrow.hovered() || arrow.has_focus();
    let colour = if lit { highlight(ui) } else { look.text_color() };
    if lit {
        let round = egui::CornerRadius { nw: 0, sw: 0, ..look.corner_radius };
        ui.painter().rect_filled(end, round, ui.visuals().selection.bg_fill.gamma_multiply(0.6));
    }
    ui.painter().text(
        end.center(),
        Align2::CENTER_CENTER,
        icons::CARET_DOWN,
        FontId::new(10.0, icons::family()),
        colour,
    );
    let name = format!("{shown} {}", icons::CARET_DOWN);
    arrow.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, &name));
    drop_menu(&arrow).show(list);
    whole.union(field)
}

/// A value that can be dragged or typed, in a box of a fixed width: a longer text
/// must not push the panel wider.
pub(super) fn value_box(ui: &mut Ui, width: f32, value: egui::DragValue<'_>) -> Response {
    ui.scope(|ui| {
        ui.spacing_mut().button_padding.x = 2.0;
        ui.add_sized(vec2(width, HEIGHT - 6.0), value)
    })
    .inner
}

/// A pill that is lit when on: a choice among many, such as one reading to show.
pub(super) fn chip(ui: &mut Ui, pal: &Palette, on: &mut bool, text: &str) -> Response {
    chip_wide(ui, pal, on, text, 0.0)
}

/// A pill at least `width` wide, for one whose words change: what follows stays put.
pub(super) fn chip_wide(ui: &mut Ui, pal: &Palette, on: &mut bool, text: &str, width: f32) -> Response {
    let text = RichText::new(text).size(13.0);
    let button = egui::Button::new(if *on { text.color(pal.accent) } else { text })
        .fill(if *on { pal.accent_soft } else { pal.well })
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(255))
        .min_size(vec2(width, HEIGHT - 4.0));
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

/// The menu that a `dots_button` opens, under it; it stays open while its controls
/// are used.
pub(super) fn popup(button: &Response, body: impl FnOnce(&mut Ui)) {
    menu(button, Align2::RIGHT_TOP, button.rect.right_bottom(), true, POPUP_MARGIN, body);
}

/// A popup of settings to the right of its button, below or over it, with controls
/// that look as they do elsewhere in the window and not as the lines of a menu.
pub(super) fn settings_popup(button: &Response, upwards: bool, body: impl FnOnce(&mut Ui)) {
    let (pivot, at) = if upwards {
        (Align2::LEFT_BOTTOM, button.rect.left_top())
    } else {
        (Align2::LEFT_TOP, button.rect.left_bottom())
    };
    menu(button, pivot, at, false, BAR_MARGIN, body);
}

/// Like `popup`, over the button: for one at the bottom of the window.
pub(super) fn popup_above(button: &Response, body: impl FnOnce(&mut Ui)) {
    menu(button, Align2::LEFT_BOTTOM, button.rect.left_top(), true, POPUP_MARGIN, body);
}

/// Which button's menu is open.
fn open_menu_id() -> egui::Id {
    egui::Id::unique("open menu")
}

/// Open the menu of `button` as a click on it would.
pub(super) fn open_menu(button: &Response) {
    button.ctx.data_mut(|d| {
        d.remove::<u64>(button.id.with("drawn"));
        d.insert_temp(open_menu_id(), button.id);
    });
}

/// A menu of controls that `button` opens and closes, as is a click beside it.
///
/// Not an `egui::Popup`: egui keeps one of those open at a time, so a drop-down in the
/// menu would close the menu.
fn menu(button: &Response, pivot: Align2, at: egui::Pos2, lines: bool, right: i8, body: impl FnOnce(&mut Ui)) {
    let ctx = button.ctx.clone();
    let open_id = open_menu_id();
    let list_id = button.id.with("had a list");
    let drawn_id = button.id.with("drawn");
    let pass = ctx.cumulative_pass_nr();
    // A button that was gone for a while (its view closed) comes back without its menu.
    let gone = ctx.data(|d| d.get_temp::<u64>(drawn_id)).is_some_and(|last| last + 1 < pass);
    if gone && ctx.data(|d| d.get_temp::<egui::Id>(open_id)) == Some(button.id) {
        ctx.data_mut(|d| d.remove::<egui::Id>(open_id));
    }
    ctx.data_mut(|d| d.insert_temp(drawn_id, pass));
    let mut open = ctx.data(|d| d.get_temp::<egui::Id>(open_id)) == Some(button.id);
    if button.clicked() {
        open = !open;
        ctx.data_mut(|d| {
            d.remove::<bool>(list_id);
            if open {
                d.insert_temp(open_id, button.id);
            } else {
                d.remove::<egui::Id>(open_id);
            }
        });
    }
    if !open {
        return;
    }
    // The lines of a menu are as wide as the menu.
    let layout = if lines {
        egui::Layout::top_down_justified(egui::Align::Min)
    } else {
        egui::Layout::top_down(egui::Align::Min)
    };
    let shown = egui::Area::new(button.id.with("menu"))
        .order(egui::Order::Foreground)
        .pivot(pivot)
        .fixed_pos(at)
        .layout(layout)
        .show(&ctx, |ui| {
            if lines {
                egui::containers::menu::menu_style(ui.style_mut());
            }
            let margin = egui::Margin { right, ..egui::Margin::same(POPUP_MARGIN) };
            egui::Frame::popup(ui.style()).inner_margin(margin).show(ui, |ui| {
                ui.set_min_width(230.0);
                ui.set_max_width(if lines { 320.0 } else { f32::INFINITY });
                body(ui);
            });
        });
    // A drop-down in the menu may reach beyond it: a click while one was open, or
    // the Escape that closed it, is not meant for the menu.
    let had_list = ctx.data(|d| d.get_temp::<bool>(list_id)).unwrap_or(false);
    let has_list = egui::Popup::is_any_open(&ctx);
    ctx.data_mut(|d| d.insert_temp(list_id, has_list));
    let rect = shown.response.rect;
    let away = ctx.input(|i| {
        i.pointer.any_click() && i.pointer.interact_pos().is_some_and(|p| !rect.contains(p))
            || i.key_pressed(egui::Key::Escape)
    });
    if away && !had_list && !button.clicked() {
        ctx.data_mut(|d| d.remove::<egui::Id>(open_id));
    }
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
        .inner_margin(egui::Margin::symmetric(8, 9))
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
    // Long words move closer together, and then get smaller, before they widen the
    // panel.
    let words = |size: f32| -> f32 {
        let width =
            |text: &str| ui.painter().layout_no_wrap(text.to_string(), FontId::proportional(size), pal.ink).size().x;
        options.iter().map(|(_, text)| width(text)).sum()
    };
    let gaps = (options.len() as f32 - 1.0).max(1.0);
    let mut size = 13.5;
    while size > 11.0 && words(size) + 8.0 * gaps > ui.available_width() {
        size -= 0.5;
    }
    let gap = ((ui.available_width() - words(size)) / gaps).clamp(4.0, 16.0).floor();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for (v, text) in options {
            let chosen = *value == *v;
            let colour = if chosen { pal.accent } else { pal.ink2 };
            let galley = ui.painter().layout_no_wrap(text.clone(), FontId::proportional(size), colour);
            let (rect, response) = ui.allocate_exact_size(vec2(galley.size().x, HEIGHT + 2.0), Sense::click());
            let colour = if chosen {
                pal.accent
            } else if response.hovered() {
                pal.ink
            } else {
                pal.ink2
            };
            ui.painter().text(rect.center(), Align2::CENTER_CENTER, text, FontId::proportional(size), colour);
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

#[cfg(test)]
mod tests {
    use super::*;

    fn click(at: egui::Pos2) -> Vec<egui::Event> {
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        vec![egui::Event::PointerMoved(at), button(true), button(false)]
    }

    #[derive(Default)]
    struct Seen {
        dots: Option<Rect>,
        list: Option<Rect>,
        second: Option<Rect>,
        chosen: usize,
    }

    fn frame(ctx: &egui::Context, seen: &mut Seen, events: Vec<egui::Event>) {
        let screen = Rect::from_min_size(egui::Pos2::ZERO, vec2(600.0, 400.0));
        let input = egui::RawInput { screen_rect: Some(screen), events, ..Default::default() };
        (seen.dots, seen.list, seen.second) = (None, None, None);
        let mut out = ctx.run_ui(input, |ui| {
            ui.add_space(20.0);
            ui.indent("in", |ui| {
                ui.add_space(250.0);
            });
            let dots = ui.button("dots");
            seen.dots = Some(dots.rect);
            popup_above(&dots, |ui| {
                let list =
                    egui::ComboBox::from_id_salt("list").selected_text(format!("{}", seen.chosen)).show_ui(ui, |ui| {
                        for i in 0..3 {
                            let r = ui.selectable_value(&mut seen.chosen, i, format!("entry {i}"));
                            if i == 1 {
                                seen.second = Some(r.rect);
                            }
                        }
                    });
                seen.list = Some(list.response.rect);
            });
        });
        out.textures_delta.clear();
    }

    /// Picking from a drop-down in a menu keeps the menu open; a click beside it and
    /// Escape close it.
    #[test]
    fn a_drop_down_in_a_menu_works() {
        let ctx = egui::Context::default();
        let mut seen = Seen::default();
        let settle = |seen: &mut Seen, events| {
            frame(&ctx, seen, events);
            frame(&ctx, seen, Vec::new());
            frame(&ctx, seen, Vec::new());
        };
        settle(&mut seen, Vec::new());
        let dots = seen.dots.unwrap().center();
        settle(&mut seen, click(dots));
        let list = seen.list.expect("the menu is open").center();
        settle(&mut seen, click(list));
        let second = seen.second.expect("the list is open").center();
        settle(&mut seen, click(second));
        assert_eq!(seen.chosen, 1);
        assert!(seen.list.is_some(), "choosing closed the menu");
        settle(&mut seen, click(egui::pos2(550.0, 20.0)));
        assert!(seen.list.is_none(), "a click beside it leaves the menu open");
        settle(&mut seen, click(dots));
        assert!(seen.list.is_some());
        let escape = egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        };
        settle(&mut seen, vec![escape]);
        assert!(seen.list.is_none());
    }

    /// A long list is searched: typing leaves the entries that match, Enter takes the
    /// first.
    #[test]
    fn a_long_list_is_searched() {
        let ctx = egui::Context::default();
        let names: Vec<String> = (0..20).map(|i| format!("entry {i}")).collect();
        let mut value = names[0].clone();
        let mut rect = Rect::NOTHING;
        let mut run = |value: &mut String, events: Vec<egui::Event>| {
            for events in [events, Vec::new(), Vec::new()] {
                let screen = Rect::from_min_size(egui::Pos2::ZERO, vec2(400.0, 500.0));
                let input = egui::RawInput { screen_rect: Some(screen), events, ..Default::default() };
                let mut out = ctx.run_ui(input, |ui| {
                    rect = pick(ui, "long", 120.0, value, &names, |n| n.clone()).rect;
                });
                out.textures_delta.clear();
            }
            rect
        };
        let at = run(&mut value, Vec::new()).center();
        run(&mut value, click(at));
        run(&mut value, vec![egui::Event::Text("17".into())]);
        let enter = egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        };
        run(&mut value, vec![enter]);
        assert_eq!(value, "entry 17");
    }

    /// Typing into a `type_or_pick` replaces what it showed; Enter takes it, Escape not.
    #[test]
    fn a_value_is_typed_into_its_drop_down() {
        let ctx = egui::Context::default();
        let mut value = String::from("10");
        let mut rect = Rect::NOTHING;
        let mut run = |value: &mut String, events: Vec<egui::Event>| {
            for events in [events, Vec::new()] {
                let screen = Rect::from_min_size(egui::Pos2::ZERO, vec2(300.0, 200.0));
                let input = egui::RawInput { screen_rect: Some(screen), events, ..Default::default() };
                let mut out = ctx.run_ui(input, |ui| {
                    let shown = value.clone();
                    let take = |t: &str| *value = t.to_string();
                    rect = type_or_pick(ui, "box", 80.0, &shown, take, |_| {}).rect;
                });
                out.textures_delta.clear();
            }
            rect
        };
        let key = |key| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        };
        let at = run(&mut value, Vec::new()).left_center() + vec2(20.0, 0.0);
        run(&mut value, click(at));
        run(&mut value, vec![egui::Event::Text("25".into())]);
        run(&mut value, vec![key(egui::Key::Enter)]);
        assert_eq!(value, "25");
        run(&mut value, click(at));
        run(&mut value, vec![egui::Event::Text("7".into())]);
        run(&mut value, vec![key(egui::Key::Escape)]);
        assert_eq!(value, "25");
    }
}
