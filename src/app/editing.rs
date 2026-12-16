//! Cutting, deleting and pasting between the time cursors. An edited capture is shown
//! like an opened file, and Run goes back to the live signal.

use super::*;
use crate::edit;
use crate::lang::{fill, tr};

/// Edits that can be taken back.
const UNDOS: usize = 16;

#[derive(Default)]
pub(super) struct Editing {
    copied: Option<edit::Clip>,
    /// The captures before each edit, the newest last.
    before: Vec<Arc<Frame>>,
}

#[derive(Clone, Copy)]
pub(super) enum Edit {
    Copy,
    Cut,
    Delete,
    Keep,
    Paste,
}

impl OscApp {
    /// The samples between the time cursors.
    fn between_cursors(&self, f: &Frame) -> std::ops::Range<usize> {
        let [a, b] = self.s.cursor_t;
        let len = f.ch.iter().flatten().map(Vec::len).max().unwrap_or(0);
        f.range(a.min(b), a.max(b), len)
    }

    pub(super) fn edit_capture(&mut self, what: Edit) {
        let Some(f) = self.frame.clone() else { return };
        let range = self.between_cursors(&f);
        if matches!(what, Edit::Copy | Edit::Cut) {
            self.editing.copied = Some(edit::copy(&f, range.clone()));
        }
        let result = match what {
            Edit::Copy => return,
            Edit::Cut | Edit::Delete => edit::delete(&f, range),
            Edit::Keep => edit::keep(&f, range),
            Edit::Paste => match &self.editing.copied {
                Some(clip) => edit::insert(&f, range.start, clip),
                None => return,
            },
        };
        match result {
            Ok(new) => {
                self.editing.before.push(f);
                if self.editing.before.len() > UNDOS {
                    self.editing.before.remove(0);
                }
                self.show_edited(new);
            }
            Err(why) => self.message = Some(why),
        }
    }

    pub(super) fn undo_edit(&mut self) {
        if let Some(old) = self.editing.before.pop() {
            self.show_edited((*old).clone());
        }
    }

    /// Put an edited capture on the screen.
    fn show_edited(&mut self, mut frame: Frame) {
        // A number of its own, so that nothing worked out of the old one is kept.
        frame.seq = self.frame.as_ref().map_or(0, |f| f.seq) + 1;
        frame.source = SourceKind::File;
        if self.opened.is_none() {
            let before = std::mem::take(&mut self.editing.before);
            let view = *self.st();
            self.show_capture(export::Capture { frame, view }, std::path::Path::new("edited capture"));
            self.editing.before = before;
            return;
        }
        self.frame = Some(Arc::new(frame));
        self.past.history.clear();
        (self.past.scroll, self.past.playing) = (None, None);
        self.reset_statistics();
        self.analyzed = None;
        self.analyze();
    }

    /// Forget the edits of a capture that has left the screen.
    pub(super) fn forget_edits(&mut self) {
        self.editing.before.clear();
    }

    /// The buttons under the time cursors.
    pub(super) fn editing_rows(&mut self, ui: &mut Ui) {
        let stopped = !self.st().running && self.frame.is_some();
        let have = self.editing.copied.as_ref().map(edit::Clip::len);
        let mut chosen = None;
        let mut undo = false;
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Edit"));
            let buttons = [
                (Edit::Cut, tr("Cut"), tr("Take the stretch between the cursors out, and remember it")),
                (Edit::Copy, tr("Copy"), tr("Remember the stretch between the cursors")),
                (Edit::Paste, tr("Paste"), tr("Put the remembered stretch in at the first cursor")),
                (Edit::Delete, tr("Delete"), tr("Take the stretch between the cursors out")),
                (Edit::Keep, tr("Keep only"), tr("Throw away all but the stretch between the cursors")),
            ];
            for (what, name, hint) in buttons {
                let on = stopped && (!matches!(what, Edit::Paste) || have.is_some());
                let button = ui.add_enabled(on, egui::Button::new(name).small()).on_hover_text(hint);
                if button.on_disabled_hover_text(tr("Stop first; Paste needs something copied")).clicked() {
                    chosen = Some(what);
                }
            }
            if ui.add_enabled(!self.editing.before.is_empty(), egui::Button::new(tr("Undo")).small()).clicked() {
                undo = true;
            }
        });
        if let Some(samples) = have {
            ui.label(RichText::new(fill(tr("{} samples remembered"), &[&samples])).weak().small());
        }
        if let Some(what) = chosen {
            self.edit_capture(what);
        }
        if undo {
            self.undo_edit();
        }
    }
}
