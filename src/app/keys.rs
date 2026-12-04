//! Keyboard shortcuts.

use egui::{Key, Modifiers};

use super::controls::level_to_signal;
use super::tool_window::contents;
use super::*;
use crate::lang::tr;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Action {
    Run,
    Single,
    Force,
    AutoSet,
    /// Steps along the time/div list.
    Time(isize),
    /// Steps along the volts/div list of a channel.
    Volts(usize, isize),
    Show(usize),
    Slope,
    HalfLevel,
    Cursors,
    Help,
    /// Move a cursor (first or second) by some steps; sideways, or up and down.
    Nudge(usize, i32, bool),
    /// Captures back or forth in the history.
    History(isize),
    /// The next or previous match of the search.
    Match(isize),
}

/// Key, the modifiers held, what it does. Patterns with more modifiers come first: a
/// pattern without Shift or Alt also matches with them.
const KEYS: [(Key, Modifiers, Action); 36] = [
    (Key::ArrowLeft, Modifiers::COMMAND.plus(Modifiers::SHIFT), Action::Nudge(0, -10, false)),
    (Key::ArrowLeft, Modifiers::COMMAND, Action::Nudge(0, -1, false)),
    (Key::ArrowRight, Modifiers::COMMAND.plus(Modifiers::SHIFT), Action::Nudge(0, 10, false)),
    (Key::ArrowRight, Modifiers::COMMAND, Action::Nudge(0, 1, false)),
    (Key::ArrowDown, Modifiers::COMMAND.plus(Modifiers::SHIFT), Action::Nudge(0, -10, true)),
    (Key::ArrowDown, Modifiers::COMMAND, Action::Nudge(0, -1, true)),
    (Key::ArrowUp, Modifiers::COMMAND.plus(Modifiers::SHIFT), Action::Nudge(0, 10, true)),
    (Key::ArrowUp, Modifiers::COMMAND, Action::Nudge(0, 1, true)),
    (Key::ArrowLeft, Modifiers::ALT.plus(Modifiers::SHIFT), Action::Nudge(1, -10, false)),
    (Key::ArrowLeft, Modifiers::ALT, Action::Nudge(1, -1, false)),
    (Key::ArrowRight, Modifiers::ALT.plus(Modifiers::SHIFT), Action::Nudge(1, 10, false)),
    (Key::ArrowRight, Modifiers::ALT, Action::Nudge(1, 1, false)),
    (Key::ArrowDown, Modifiers::ALT.plus(Modifiers::SHIFT), Action::Nudge(1, -10, true)),
    (Key::ArrowDown, Modifiers::ALT, Action::Nudge(1, -1, true)),
    (Key::ArrowUp, Modifiers::ALT.plus(Modifiers::SHIFT), Action::Nudge(1, 10, true)),
    (Key::ArrowUp, Modifiers::ALT, Action::Nudge(1, 1, true)),
    (Key::ArrowUp, Modifiers::SHIFT, Action::Volts(1, -1)),
    (Key::ArrowDown, Modifiers::SHIFT, Action::Volts(1, 1)),
    (Key::N, Modifiers::SHIFT, Action::Match(-1)),
    (Key::N, Modifiers::NONE, Action::Match(1)),
    (Key::Space, Modifiers::NONE, Action::Run),
    (Key::S, Modifiers::NONE, Action::Single),
    (Key::F, Modifiers::NONE, Action::Force),
    (Key::A, Modifiers::NONE, Action::AutoSet),
    (Key::ArrowLeft, Modifiers::NONE, Action::Time(-1)),
    (Key::ArrowRight, Modifiers::NONE, Action::Time(1)),
    (Key::ArrowUp, Modifiers::NONE, Action::Volts(0, -1)),
    (Key::ArrowDown, Modifiers::NONE, Action::Volts(0, 1)),
    (Key::Num1, Modifiers::NONE, Action::Show(0)),
    (Key::Num2, Modifiers::NONE, Action::Show(1)),
    (Key::E, Modifiers::NONE, Action::Slope),
    (Key::H, Modifiers::NONE, Action::HalfLevel),
    (Key::C, Modifiers::NONE, Action::Cursors),
    (Key::F1, Modifiers::NONE, Action::Help),
    (Key::PageUp, Modifiers::NONE, Action::History(-1)),
    (Key::PageDown, Modifiers::NONE, Action::History(1)),
];

pub(super) const HELP: [(&str, &str); 16] = [
    ("Space", "Run / Stop"),
    ("S", "Single capture"),
    ("F", "Force trigger (Normal and Single)"),
    ("A", "Auto set / cancel"),
    ("← →", "Time/div: faster / slower"),
    ("↑ ↓", "CH1 trace larger / smaller (volts/div)"),
    ("Shift ↑ ↓", "CH2 trace larger / smaller"),
    ("1  2", "Switch CH1 / CH2 on or off"),
    ("E", "Trigger edge: rising / falling"),
    ("H", "Trigger level to half of the signal"),
    ("C", "Cursors: off / time / level"),
    ("Ctrl arrows", "Move the first cursor; with Shift ten times as far"),
    ("Alt arrows", "Move the second cursor"),
    ("PgUp PgDn", "Capture history: one back / forth"),
    ("N / Shift N", "Search: next / previous match"),
    ("F1", "This list"),
];

/// A list index moved by `by`, staying inside a list of `len`.
fn step(i: usize, by: isize, len: usize) -> usize {
    i.saturating_add_signed(by).min(len - 1)
}

impl OscApp {
    pub(super) fn handle_keys(&mut self, ctx: &egui::Context) {
        // A focused control (a number being typed, a button) keeps its keys.
        if ctx.memory(|m| m.focused().is_some()) {
            return;
        }
        let pressed: Vec<Action> = ctx.input_mut(|i| {
            KEYS.iter()
                .filter_map(|&(key, modifiers, action)| i.consume_key(modifiers, key).then_some(action))
                .collect()
        });
        for action in pressed {
            self.key_action(action);
        }
    }

    fn key_action(&mut self, action: Action) {
        let meas = self.analysis.meas;
        let st = &mut self.s.settings;
        match action {
            Action::Run => self.toggle_run(),
            Action::Single => self.single(),
            Action::Force => self.force_trigger(),
            Action::AutoSet => self.toggle_auto_set(),
            Action::Time(by) => st.tdiv_idx = step(st.tdiv_idx, by, TDIV.len()),
            Action::Volts(c, by) => st.ch[c].vdiv_idx = step(st.ch[c].vdiv_idx, by, VDIV.len()),
            Action::Show(c) => st.ch[c].on = !st.ch[c].on,
            Action::Slope => {
                st.trigger.slope = match st.trigger.slope {
                    Slope::Rising => Slope::Falling,
                    Slope::Falling => Slope::Rising,
                }
            }
            Action::HalfLevel => {
                if let Some(m) = meas[st.trigger.source] {
                    level_to_signal(&mut st.trigger, m.states.0, m.states.1);
                }
                if st.alternating()
                    && let Some(m) = meas[1 - st.trigger.source]
                {
                    let o = 1 - st.trigger.source;
                    st.edit_trigger_of(o, |t| level_to_signal(t, m.states.0, m.states.1));
                }
            }
            Action::Cursors => {
                self.s.cursor_mode = match self.s.cursor_mode {
                    CursorMode::Off => CursorMode::Time,
                    CursorMode::Time => CursorMode::Volts,
                    CursorMode::Volts => CursorMode::Off,
                }
            }
            Action::Help => self.show_keys = !self.show_keys,
            Action::Nudge(cursor, steps, vertical) => self.nudge_cursor(cursor, steps, vertical),
            Action::History(by) => self.step_history(by),
            Action::Match(by) => self.step_match(by),
        }
    }

    /// Move a cursor by a thousandth of the screen's width or height per step. The
    /// arrows across the cursor's direction do nothing.
    pub(super) fn nudge_cursor(&mut self, cursor: usize, steps: i32, vertical: bool) {
        match (self.s.cursor_mode, vertical) {
            (CursorMode::Time, false) => {
                let st = self.st();
                self.s.cursor_t[cursor] += steps as f64 * (st.t_right() - st.t_left()) / 1000.0;
            }
            (CursorMode::Volts, true) => {
                let (per_div, ..) = self.cursor_scale(self.cursor_channel());
                self.s.cursor_v[cursor] += steps as f64 * per_div * VDIVS / 1000.0;
            }
            _ => {}
        }
    }

    pub(super) fn keys_window(&mut self, ctx: &egui::Context) {
        tool_window("Keyboard shortcuts").fixed([380.0, 460.0]).show(
            self,
            ctx,
            |app| &mut app.show_keys,
            Self::keys_body,
        );
    }

    fn keys_body(&mut self, ui: &mut Ui) {
        let pal = self.ui_pal();
        contents(ui, |ui| {
            super::ui_kit::group(ui, pal, |ui| {
                egui::Grid::new("keys").num_columns(2).striped(true).spacing([18.0, 3.0]).show(ui, |ui| {
                    for (key, what) in HELP {
                        ui.label(RichText::new(tr(key)).monospace());
                        ui.label(tr(what));
                        ui.end_row();
                    }
                });
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(app: &mut OscApp, key: Key, modifiers: Modifiers) {
        let ctx = egui::Context::default();
        let event = egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers };
        let input = egui::RawInput { events: vec![event], ..Default::default() };
        let mut output = ctx.run_ui(input, |ui| app.handle_keys(ui.ctx()));
        output.textures_delta.clear();
    }

    #[test]
    fn keys_work_the_controls() {
        let ctx = egui::Context::default();
        let mut s = Saved::default();
        s.settings.source = SourcePref::Demo;
        let mut app = OscApp::build(&ctx, s, None);
        let start = *app.st();

        press(&mut app, Key::ArrowRight, Modifiers::NONE);
        assert_eq!(app.st().tdiv_idx, start.tdiv_idx + 1);
        press(&mut app, Key::ArrowUp, Modifiers::NONE);
        assert_eq!(app.st().ch[0].vdiv_idx, start.ch[0].vdiv_idx - 1);
        // With Shift only CH2 moves.
        press(&mut app, Key::ArrowDown, Modifiers::SHIFT);
        assert_eq!(app.st().ch[0].vdiv_idx, start.ch[0].vdiv_idx - 1);
        assert_eq!(app.st().ch[1].vdiv_idx, start.ch[1].vdiv_idx + 1);

        press(&mut app, Key::Num2, Modifiers::NONE);
        assert!(!app.st().ch[1].on);
        press(&mut app, Key::E, Modifiers::NONE);
        assert_eq!(app.st().trigger.slope, Slope::Falling);
        press(&mut app, Key::Space, Modifiers::NONE);
        assert!(!app.st().running);
        press(&mut app, Key::S, Modifiers::NONE);
        assert!(app.st().running && app.st().trigger.mode == TrigMode::Single);
        press(&mut app, Key::C, Modifiers::NONE);
        assert_eq!(app.s.cursor_mode, CursorMode::Time);
        press(&mut app, Key::F1, Modifiers::NONE);
        assert!(app.show_keys);
        // Ctrl (Command on a Mac) and Alt move the two cursors, and nothing else.
        let (cursors, tdiv, vdiv) = (app.s.cursor_t, app.st().tdiv_idx, app.st().ch[0].vdiv_idx);
        let step = (app.st().t_right() - app.st().t_left()) / 1000.0;
        press(&mut app, Key::ArrowRight, Modifiers::COMMAND);
        press(&mut app, Key::ArrowLeft, Modifiers::ALT);
        press(&mut app, Key::ArrowLeft, Modifiers::ALT.plus(Modifiers::SHIFT));
        press(&mut app, Key::ArrowUp, Modifiers::COMMAND);
        assert!((app.s.cursor_t[0] - cursors[0] - step).abs() < 1e-12, "{:?}", app.s.cursor_t);
        assert!((app.s.cursor_t[1] - cursors[1] + 11.0 * step).abs() < 1e-12);
        assert_eq!((app.st().tdiv_idx, app.st().ch[0].vdiv_idx), (tdiv, vdiv));
        app.s.cursor_mode = CursorMode::Volts;
        let level = app.s.cursor_v;
        press(&mut app, Key::ArrowUp, Modifiers::ALT);
        assert!(app.s.cursor_v[1] > level[1] && app.s.cursor_v[0] == level[0]);
        // Ctrl+S and the like are not ours.
        press(&mut app, Key::Space, Modifiers::CTRL);
        assert!(app.st().running);
        app.close();
    }

    #[test]
    fn list_steps_stop_at_the_ends() {
        assert_eq!(step(0, -1, 5), 0);
        assert_eq!(step(4, 1, 5), 4);
        assert_eq!(step(2, 1, 5), 3);
    }
}
