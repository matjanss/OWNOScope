//! Keyboard shortcuts.

use egui::{Key, Modifiers};

use super::controls::level_to_signal;
use super::*;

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
    /// Captures back or forth in the history.
    History(isize),
    /// The next or previous match of the search.
    Match(isize),
}

/// Key, whether Shift is held, what it does.
const KEYS: [(Key, bool, Action); 20] = [
    // Shifted keys come first: a pattern without Shift also matches with it.
    (Key::ArrowUp, true, Action::Volts(1, -1)),
    (Key::ArrowDown, true, Action::Volts(1, 1)),
    (Key::N, true, Action::Match(-1)),
    (Key::N, false, Action::Match(1)),
    (Key::Space, false, Action::Run),
    (Key::S, false, Action::Single),
    (Key::F, false, Action::Force),
    (Key::A, false, Action::AutoSet),
    (Key::ArrowLeft, false, Action::Time(-1)),
    (Key::ArrowRight, false, Action::Time(1)),
    (Key::ArrowUp, false, Action::Volts(0, -1)),
    (Key::ArrowDown, false, Action::Volts(0, 1)),
    (Key::Num1, false, Action::Show(0)),
    (Key::Num2, false, Action::Show(1)),
    (Key::E, false, Action::Slope),
    (Key::H, false, Action::HalfLevel),
    (Key::C, false, Action::Cursors),
    (Key::F1, false, Action::Help),
    (Key::PageUp, false, Action::History(-1)),
    (Key::PageDown, false, Action::History(1)),
];

const HELP: [(&str, &str); 14] = [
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
                .filter_map(|&(key, shift, action)| {
                    let modifiers = if shift { Modifiers::SHIFT } else { Modifiers::NONE };
                    i.consume_key(modifiers, key).then_some(action)
                })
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
                    level_to_signal(&mut st.trigger, m.vmin, m.vmax);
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
            Action::History(by) => self.step_history(by),
            Action::Match(by) => self.step_match(by),
        }
    }

    pub(super) fn keys_window(&mut self, ctx: &egui::Context) {
        let mut open = self.show_keys;
        egui::Window::new("Keyboard shortcuts").open(&mut open).resizable(false).show(ctx, |ui| {
            egui::Grid::new("keys").num_columns(2).striped(true).spacing([18.0, 3.0]).show(ui, |ui| {
                for (key, what) in HELP {
                    ui.label(RichText::new(key).monospace());
                    ui.label(what);
                    ui.end_row();
                }
            });
        });
        self.show_keys = open;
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
        // Ctrl+S and the like are not ours.
        press(&mut app, Key::Space, Modifiers::CTRL);
        assert!(app.st().running);
        use eframe::App as _;
        app.on_exit();
    }

    #[test]
    fn list_steps_stop_at_the_ends() {
        assert_eq!(step(0, -1, 5), 0);
        assert_eq!(step(4, 1, 5), 4);
        assert_eq!(step(2, 1, 5), 3);
    }
}
