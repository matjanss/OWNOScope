//! Which parts of the window are shown: the screen always, and the top bar, which
//! holds the way back to everything else; the rest can be hidden to give the screen
//! the room.

use serde::{Deserialize, Serialize};

use super::*;
use crate::lang::tr;

/// The parts of the window that can be hidden, all shown at first.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Parts {
    /// The card of readings and the delay below the screen.
    pub measurements: bool,
    /// The readout of time and levels beside the mouse pointer.
    pub pointer: bool,
    /// The scrollback's strip and its buttons.
    pub strip: bool,
    /// The panel of channel, timebase and trigger settings at the right.
    pub inspector: bool,
    /// The column of tool icons at the left.
    pub rail: bool,
}

impl Default for Parts {
    fn default() -> Self {
        Parts { measurements: true, pointer: true, strip: true, inspector: true, rail: true }
    }
}

/// How the cards of the panel stand.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct PanelState {
    /// The channel cards without probe, filter and position.
    pub channels_folded: bool,
    /// The Timebase and Trigger cards as one line.
    pub timebase_folded: bool,
    pub trigger_folded: bool,
}

/// Size of the arrow that hides and shows the settings panel.
pub(super) const ARROW: egui::Vec2 = vec2(12.0, 40.0);

impl Parts {
    /// Each part with its name and what it is, for the switches.
    fn all(&mut self) -> [(&mut bool, &'static str, &'static str); 5] {
        [
            (&mut self.inspector, tr("Settings panel"), tr("Channels, timebase and trigger at the right")),
            (&mut self.rail, tr("Tool icons"), tr("The column of tools at the left; the Tools menu has them too")),
            (&mut self.measurements, tr("Measurements"), tr("The readings and the delay below the screen")),
            (&mut self.strip, tr("Scrollback strip"), tr("Hidden, the scrollback still keeps what it is set to")),
            (&mut self.pointer, tr("Readout at the pointer"), tr("Time and levels beside the mouse pointer")),
        ]
    }
}

impl OscApp {
    /// The arrow on the settings panel's edge that hides it, and at the window's edge
    /// brings it back: the preferences' switch, close at hand. `at` is its top left
    /// corner.
    pub(super) fn panel_arrow(&mut self, ui: &mut Ui, at: Pos2) {
        let pal = self.ui_pal();
        let shown = self.s.parts.inspector;
        let rect = Rect::from_min_size(at, ARROW);
        let button = ui.interact(rect, egui::Id::unique("panel arrow"), Sense::click());
        let lit = button.hovered() || button.has_focus();
        let edge = Stroke::new(1.0, if lit { pal.accent } else { pal.line });
        ui.painter().rect(rect, egui::CornerRadius::same(6), pal.card, edge, egui::StrokeKind::Inside);
        let icon = if shown { icons::CARET_RIGHT } else { icons::CARET_LEFT };
        let font = egui::FontId::new(10.0, icons::family());
        let colour = if lit { pal.ink } else { pal.ink2 };
        ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, icon, font, colour);
        let words = if shown { tr("Hide the settings panel") } else { tr("Show the settings panel") };
        button.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, words));
        if button.on_hover_text(words).clicked() {
            self.s.parts.inspector = !shown;
        }
    }

    /// The switches of the preferences.
    pub(super) fn parts_rows(&mut self, ui: &mut Ui) {
        let pal = self.ui_pal();
        for (on, name, hint) in self.s.parts.all() {
            ui_kit::toggle_row(ui, pal, on, name).on_hover_text(hint);
        }
        ui.label(RichText::new(tr("The top bar stays: its Settings button brings back what is hidden.")).weak());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn older_settings_show_every_part_and_hidden_ones_stay_hidden() {
        let s: Saved = serde_json::from_str("{}").unwrap();
        assert_eq!(s.parts, Parts::default());
        let mut s = Saved::default();
        s.parts.measurements = false;
        s.parts.inspector = false;
        let back: Saved = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back.parts, Parts { measurements: false, inspector: false, ..Default::default() });
    }
}
