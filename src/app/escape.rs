//! What Esc closes: the graphs and cards of the main window that were opened since the
//! start, the newest first. Separate tool windows and what is shown from the start stay.

use super::*;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Panel {
    Zoom,
    Spectrum,
    Xy,
    Settings,
    Measurements,
    Strip,
    CursorsAndMath,
    Decoding,
}

impl Panel {
    const ALL: [Panel; 8] = [
        Panel::Zoom,
        Panel::Spectrum,
        Panel::Xy,
        Panel::Settings,
        Panel::Measurements,
        Panel::Strip,
        Panel::CursorsAndMath,
        Panel::Decoding,
    ];
}

#[derive(Default)]
pub(super) struct State {
    /// Which were shown when last looked; `None` before the first look.
    seen: Option<[bool; Panel::ALL.len()]>,
    /// Those opened since, the newest last.
    opened: Vec<Panel>,
}

impl OscApp {
    fn panel_shown(&mut self, panel: Panel) -> &mut bool {
        match panel {
            Panel::Zoom => &mut self.s.zoom,
            Panel::Spectrum => &mut self.s.fft,
            Panel::Xy => &mut self.s.xy,
            Panel::Settings => &mut self.s.parts.inspector,
            Panel::Measurements => &mut self.s.parts.measurements,
            Panel::Strip => &mut self.s.parts.strip,
            Panel::CursorsAndMath => &mut self.open.math,
            Panel::Decoding => &mut self.open.decode,
        }
    }

    /// Note what was opened and closed since the last frame, by whatever means.
    pub(super) fn note_panels(&mut self) {
        let now = Panel::ALL.map(|p| *self.panel_shown(p));
        let Some(before) = self.escape.seen.replace(now) else { return };
        for (i, panel) in Panel::ALL.into_iter().enumerate() {
            if before[i] != now[i] {
                self.escape.opened.retain(|&p| p != panel);
                if now[i] {
                    self.escape.opened.push(panel);
                }
            }
        }
    }

    /// Close the panel opened last; nothing without one.
    pub(super) fn close_last_panel(&mut self) {
        let Some(panel) = self.escape.opened.pop() else { return };
        *self.panel_shown(panel) = false;
        if panel == Panel::Zoom {
            self.zoom_back.clear();
        }
        self.escape.seen = Some(Panel::ALL.map(|p| *self.panel_shown(p)));
    }
}
