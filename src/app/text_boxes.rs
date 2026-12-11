//! Boxes of text on the graphs that can be dragged elsewhere. A box's place is kept
//! as its top left corner in parts of its graph's width and height, so that it follows
//! the graph's size; a double click puts it back.

use std::cell::RefCell;
use std::collections::BTreeMap;

use eframe::egui::{self, Align2, Color32, CursorIcon, Pos2, Rect, Sense, Ui, Vec2};
use serde::{Deserialize, Serialize};

use super::*;
use crate::lang::tr;

/// Where boxes were dragged to, by name; a name starts with its graph's, as in
/// "spectrum/marker". Boxes in their own places are not listed.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub(super) struct TextPlaces(RefCell<BTreeMap<String, [f32; 2]>>);

impl TextPlaces {
    pub fn get(&self, name: &str) -> Option<[f32; 2]> {
        self.0.borrow().get(name).copied()
    }

    pub fn set(&self, name: &str, at: [f32; 2]) {
        if at.iter().all(|v| v.is_finite()) {
            self.0.borrow_mut().insert(name.into(), at);
        }
    }

    pub fn remove(&self, name: &str) {
        self.0.borrow_mut().remove(name);
    }

    /// Whether a box of this graph was moved.
    pub fn any(&self, graph: &str) -> bool {
        self.0.borrow().keys().any(|k| of(k, graph))
    }

    /// Every box of this graph back in its own place.
    pub fn put_back(&self, graph: &str) {
        self.0.borrow_mut().retain(|k, _| !of(k, graph));
    }
}

fn of(name: &str, graph: &str) -> bool {
    name.strip_prefix(graph).is_some_and(|rest| rest.starts_with('/'))
}

/// A box of text that can be moved: where it stands unless dragged elsewhere.
pub(super) struct Movable<'a> {
    pub places: &'a TextPlaces,
    /// Its graph; a moved box stays inside.
    pub graph: Rect,
    pub name: &'a str,
}

impl Movable<'_> {
    /// Where a box of `size` stands that has `home` as its own place.
    pub fn rect(&self, home: Pos2, size: Vec2) -> Rect {
        match self.places.get(self.name) {
            Some([x, y]) => {
                let at = self.graph.min + Vec2::new(x * self.graph.width(), y * self.graph.height());
                Rect::from_min_size(self.inside(at, size), size)
            }
            None => Rect::from_min_size(home, size),
        }
    }

    fn inside(&self, at: Pos2, size: Vec2) -> Pos2 {
        let room = (self.graph.size() - size).max(Vec2::ZERO);
        self.graph.min + (at - self.graph.min).clamp(Vec2::ZERO, room)
    }

    /// Take the pointer on the box standing at `r`: nothing under it is dragged or
    /// clicked. To be called after the graph's own interaction, to lie on top of it.
    fn take(&self, ui: &Ui, r: Rect, text: &str) {
        let id = ui.scope_id().with(("text box", self.name));
        let resp = ui.interact(r.intersect(self.graph), id, Sense::click_and_drag());
        // Read out by what it says.
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, text));
        if resp.drag_started()
            && let Some(p) = ui.input(|i| i.pointer.press_origin())
        {
            ui.data_mut(|d| d.insert_temp(id, p - r.min));
        }
        if resp.dragged()
            && let Some(p) = resp.interact_pointer_pos()
        {
            let grip: Vec2 = ui.data(|d| d.get_temp(id)).unwrap_or_default();
            let at = self.inside(p - grip, r.size()) - self.graph.min;
            self.places.set(self.name, [at.x / self.graph.width(), at.y / self.graph.height()]);
        }
        if resp.double_clicked() {
            self.places.remove(self.name);
        }
        if resp.dragged() {
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        } else if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::Grab);
        }
    }
}

impl theme::Palette {
    /// `overlay_box` that can be dragged within its graph; `at` and `align` are its
    /// own place.
    pub(super) fn movable_box(
        &self,
        ui: &Ui,
        p: &egui::Painter,
        place: Movable,
        (at, align): (Pos2, Align2),
        text: &str,
        color: Color32,
    ) {
        let size = self.overlay_size(p, text);
        let r = place.rect(align.anchor_size(at, size).min, size);
        self.overlay_box(p, r.min, Align2::LEFT_TOP, text, color);
        place.take(ui, r, text);
    }
}

impl OscApp {
    /// The button of a graph's popup that puts its moved boxes of text back.
    pub(super) fn text_back_row(&mut self, ui: &mut Ui, graph: &str) {
        let button = ui.add_enabled(self.s.text_at.any(graph), egui::Button::new(tr("Put all text back")));
        let hint = tr("Drag a box of text on the graph to move it; a double click puts it back");
        if button.on_hover_text(hint).on_disabled_hover_text(hint).clicked() {
            self.s.text_at.put_back(graph);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{pos2, vec2};

    #[test]
    fn a_moved_box_stays_inside_its_graph_and_is_put_back_by_graph() {
        let places = TextPlaces::default();
        let graph = Rect::from_min_size(pos2(100.0, 50.0), vec2(400.0, 200.0));
        let size = vec2(80.0, 20.0);
        let place = Movable { places: &places, graph, name: "screen/a" };
        assert_eq!(place.rect(pos2(110.0, 60.0), size).min, pos2(110.0, 60.0));
        places.set("screen/a", [0.5, 0.5]);
        assert_eq!(place.rect(Pos2::ZERO, size).min, pos2(300.0, 150.0));
        places.set("screen/a", [0.99, -1.0]);
        assert_eq!(place.rect(Pos2::ZERO, size).min, pos2(420.0, 50.0));

        places.set("spectrum/a", [0.1, 0.1]);
        assert!(places.any("screen") && places.any("spectrum") && !places.any("screen/a"));
        places.put_back("screen");
        assert!(!places.any("screen") && places.any("spectrum"));
        let text = serde_json::to_string(&places).unwrap();
        assert_eq!(serde_json::from_str::<TextPlaces>(&text).unwrap(), places);
    }
}
