//! The right-hand inspector: channel, timebase and trigger cards (UI.md, layout A').

use super::*;
use crate::lang::tr;

impl OscApp {
    /// A card each for the channels, the timebase and the trigger.
    /// Returns the size its content came out.
    pub(super) fn inspector(&mut self, ui: &mut Ui) -> egui::Vec2 {
        let shown = egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            // Content wider than the panel overflows instead of widening the panel.
            ui.set_max_width(ui.available_width());
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            ui.columns(2, |c| {
                self.channel_box(&mut c[0], 0);
                self.channel_box(&mut c[1], 1);
            });
            self.horizontal_box(ui);
            self.trigger_box(ui);
            self.capture_status(ui);
        });
        shown.content_size
    }

    /// What is being recorded or tested at the moment.
    fn capture_status(&mut self, ui: &mut Ui) {
        let red = self.ui_pal().overload;
        if self.core().mask().read().running {
            ui.label(RichText::new(tr("● testing")).color(red));
        }
        if self.logging {
            ui.label(RichText::new(tr("● logging")).color(red));
        }
        if self.recording() {
            ui.label(RichText::new(tr("● recording")).color(red));
        }
    }
}
