//! The settings' tab for the icon rail: what is on it and in what order, dragged or
//! moved with arrows, and what else it can take.

use super::shortcuts::{self, SEPARATOR, Shortcut};
use super::theme::Palette;
use super::ui_kit;
use super::*;
use crate::lang::{fill, tr};

/// Height of the two lists, and of one row of them.
const LIST: f32 = 270.0;
const ROW: f32 = 24.0;

/// `rail` with the entry at `from` put before what now is at `to`.
fn moved(rail: &mut Vec<String>, from: usize, to: usize) {
    if from >= rail.len() {
        return;
    }
    let entry = rail.remove(from);
    let to = if to > from { to - 1 } else { to };
    rail.insert(to.min(rail.len()), entry);
}

/// The icon and name of an entry, cut short where the name does not fit in `width`.
/// The grip says that it can be dragged.
fn name_in(ui: &mut Ui, pal: &Palette, rect: Rect, grip: bool, icon: Option<&str>, name: &str) {
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let mut x = rect.left();
    let mut put = |width: f32, text: &str, size: f32, colour: Color32| {
        let font = egui::FontId::new(size, icons::family());
        painter.text(pos2(x + width / 2.0, rect.center().y), egui::Align2::CENTER_CENTER, text, font, colour);
        x += width;
    };
    if grip {
        put(18.0, icons::DOTS_VERTICAL, 14.0, pal.ink2);
    }
    if let Some(icon) = icon {
        put(22.0, icon, 15.0, pal.ink);
    }
    let mut job = egui::text::LayoutJob::simple_singleline(
        name.to_string(),
        egui::TextStyle::Body.resolve(ui.style()),
        if icon.is_some() { pal.ink } else { pal.ink2 },
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(rect.right() - x - 4.0);
    let galley = ui.painter().layout_job(job);
    painter.galley(pos2(x + 4.0, rect.center().y - galley.size().y / 2.0), galley, pal.ink);
}

impl OscApp {
    pub(super) fn rail_rows(&mut self, ui: &mut Ui) {
        let pal = self.ui_pal();
        let table = shortcuts::all();
        ui.columns(2, |c| {
            self.on_rail_list(&mut c[0], pal, &table);
            self.available_list(&mut c[1], pal, &table);
        });
        ui.add_space(6.0);
        if ui.button(tr("Standard rail")).on_hover_text(tr("The icons of a first start, in their order")).clicked() {
            self.s.rail = shortcuts::standard_rail();
        }
    }

    fn on_rail_list(&mut self, ui: &mut Ui, pal: &Palette, table: &[Shortcut]) {
        ui.label(tr("On the rail"));
        // What was asked for this pass: an entry to another place, or off the rail.
        let (mut to_move, mut remove) = (None, None);
        egui::ScrollArea::vertical().id_salt("on rail").max_height(LIST).auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
            // Near the top or bottom while dragging: the list follows.
            let dragging = egui::DragAndDrop::has_payload_of_type::<usize>(ui.ctx());
            let pointer = ui.ctx().pointer_interact_pos();
            if dragging && let Some(p) = pointer {
                let clip = ui.clip_rect();
                let step = if p.y < clip.top() + ROW {
                    8.0
                } else if p.y > clip.bottom() - ROW {
                    -8.0
                } else {
                    0.0
                };
                if step != 0.0 && clip.x_range().contains(p.x) {
                    ui.scroll_with_delta(vec2(0.0, step));
                    ui.ctx().request_repaint();
                }
            }
            let count = self.s.rail.len();
            for (i, id) in self.s.rail.iter().enumerate() {
                let (icon, name) = match table.iter().find(|s| s.id == id) {
                    Some(s) => (Some(s.icon), s.name()),
                    None if id == SEPARATOR => (None, tr("Separator")),
                    // Of a newer version: kept, and not shown.
                    None => continue,
                };
                let row = ui.horizontal(|ui| {
                    let width = (ui.available_width() - 3.0 * (22.0 + 2.0) - ui_kit::BAR_ROOM).max(40.0);
                    let (rect, grip) = ui.allocate_exact_size(vec2(width, ROW), Sense::drag());
                    name_in(ui, pal, rect, true, icon, name);
                    grip.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
                    grip.dnd_set_drag_payload(i);
                    grip.on_hover_cursor(egui::CursorIcon::Grab).on_hover_text(name);
                    let button = |ui: &mut Ui, icon, tip: &str, on: bool| {
                        ui.add_enabled_ui(on, |ui| ui_kit::square_button(ui, pal, icon, tip, false, 22.0, 12.0))
                            .inner
                            .on_hover_text(tip)
                            .clicked()
                    };
                    if button(ui, icons::CARET_UP, tr("Move up"), i > 0) {
                        to_move = Some((i, i.saturating_sub(1)));
                    }
                    if button(ui, icons::CARET_DOWN, tr("Move down"), i + 1 < count) {
                        to_move = Some((i, i + 2));
                    }
                    if button(ui, icons::CLOSE, tr("Remove"), true) {
                        remove = Some(i);
                    }
                });
                // A dragged entry goes before or after the row it is over.
                let rect = row.response.rect;
                let after = pointer.is_some_and(|p| p.y > rect.center().y);
                if row.response.dnd_hover_payload::<usize>().is_some() {
                    let y = if after { rect.bottom() + 1.0 } else { rect.top() - 1.0 };
                    ui.painter().hline(rect.x_range(), y, Stroke::new(2.0, pal.accent));
                }
                if let Some(from) = row.response.dnd_release_payload::<usize>() {
                    to_move = Some((*from, i + usize::from(after)));
                }
            }
        });
        if let Some((from, to)) = to_move {
            moved(&mut self.s.rail, from, to);
        }
        if let Some(i) = remove {
            self.s.rail.remove(i);
        }
    }

    fn available_list(&mut self, ui: &mut Ui, pal: &Palette, table: &[Shortcut]) {
        ui.label(tr("Available"));
        let mut add = None;
        egui::ScrollArea::vertical().id_salt("available").max_height(LIST).auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
            let rest = table.iter().filter(|s| !self.s.rail.iter().any(|id| id == s.id));
            let entries =
                std::iter::once((SEPARATOR, None, tr("Separator"))).chain(rest.map(|s| (s.id, Some(s.icon), s.name())));
            for (id, icon, name) in entries {
                let width = (ui.available_width() - ui_kit::BAR_ROOM).max(40.0);
                let (rect, row) = ui.allocate_exact_size(vec2(width, ROW), Sense::click());
                if row.hovered() || row.has_focus() {
                    ui.painter().rect_filled(rect, egui::CornerRadius::same(6), pal.raised);
                }
                let (plus, rest) = rect.split_left_right_at_x(rect.left() + 20.0);
                let font = egui::FontId::new(12.0, icons::family());
                ui.painter().text(plus.center(), egui::Align2::CENTER_CENTER, icons::PLUS, font, pal.ink2);
                name_in(ui, pal, rest, false, icon, name);
                let words = fill(tr("Add {}"), &[&name]);
                row.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &words));
                if row.on_hover_text(name).clicked() {
                    add = Some(id);
                }
            }
        });
        if let Some(id) = add {
            self.s.rail.push(id.to_string());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_moves_before_another() {
        let rail = || ["a", "b", "c"].map(String::from).to_vec();
        for (from, to, want) in
            [(0, 2, "bac"), (0, 3, "bca"), (2, 0, "cab"), (1, 1, "abc"), (1, 2, "abc"), (5, 0, "abc")]
        {
            let mut r = rail();
            moved(&mut r, from, to);
            assert_eq!(r.concat(), want, "{from} to {to}");
        }
    }
}
