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
    /// Captures back or forth on the strip.
    Capture(isize),
    /// Screens' widths back or forth on the strip.
    Screen(isize),
    /// To the oldest that the scrollback keeps.
    Oldest,
    /// Back to the live signal.
    Live,
    /// Close the panel opened last.
    Close,
    /// The next or previous match of the search.
    Match(isize),
    /// The trigger level up or down by tenths of a division.
    Level(i32),
    /// The trigger's source channel.
    Source(usize),
}

/// Key, the modifiers held, what it does. Patterns with more modifiers come first: a
/// pattern without Shift or Alt also matches with them.
const KEYS: [(Key, Modifiers, Action); 47] = [
    (Key::PageUp, Modifiers::COMMAND.plus(Modifiers::SHIFT), Action::Level(10)),
    (Key::PageUp, Modifiers::COMMAND, Action::Level(1)),
    (Key::PageDown, Modifiers::COMMAND.plus(Modifiers::SHIFT), Action::Level(-10)),
    (Key::PageDown, Modifiers::COMMAND, Action::Level(-1)),
    (Key::Num1, Modifiers::COMMAND, Action::Source(0)),
    (Key::Num2, Modifiers::COMMAND, Action::Source(1)),
    (Key::Num3, Modifiers::COMMAND, Action::Source(2)),
    (Key::Num4, Modifiers::COMMAND, Action::Source(3)),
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
    (Key::E, Modifiers::NONE, Action::Slope),
    (Key::H, Modifiers::NONE, Action::HalfLevel),
    (Key::C, Modifiers::NONE, Action::Cursors),
    (Key::F1, Modifiers::NONE, Action::Help),
    (Key::PageUp, Modifiers::SHIFT, Action::Screen(-1)),
    (Key::PageDown, Modifiers::SHIFT, Action::Screen(1)),
    (Key::PageUp, Modifiers::NONE, Action::Capture(-1)),
    (Key::PageDown, Modifiers::NONE, Action::Capture(1)),
    (Key::End, Modifiers::NONE, Action::Oldest),
    (Key::Home, Modifiers::NONE, Action::Live),
    (Key::Escape, Modifiers::NONE, Action::Close),
];

/// Tapped, a channel's number switches it on or off; held, the arrows change its volts/div.
const NUMBERS: [Key; 4] = [Key::Num1, Key::Num2, Key::Num3, Key::Num4];

pub(super) const HELP: [(&str, &str); 28] = [
    ("Space", "Run / Stop"),
    ("S", "Single capture"),
    ("F", "Force trigger (Normal and Single)"),
    ("A", "Auto set / cancel"),
    ("← →", "Time/div: faster / slower"),
    ("↑ ↓", "CH1 trace larger / smaller (volts/div)"),
    ("Shift ↑ ↓", "CH2 trace larger / smaller"),
    ("Hold 1 to 4, ↑ ↓", "That channel's trace larger / smaller"),
    ("1  2  3  4", "Switch CH1 to CH4 on or off"),
    ("E", "Trigger edge: rising / falling"),
    ("H", "Trigger level to half of the signal"),
    ("C", "Cursors: off / time / level"),
    ("Ctrl arrows", "Move the first cursor; with Shift ten times as far"),
    ("Ctrl ← →", "Without time cursors: trigger position"),
    ("Ctrl PgUp PgDn", "Trigger level up / down; with Shift ten times as far"),
    ("Ctrl 1  2  3  4", "Trigger source CH1 to CH4"),
    ("Alt arrows", "Move the second cursor"),
    ("PgUp PgDn", "Scrollback: one capture back / forth"),
    ("Shift PgUp PgDn", "Scrollback: a screen's width back / forth"),
    ("End", "Scrollback: to the oldest kept"),
    ("Home", "Back to live"),
    ("Esc", "Close the panel opened last"),
    ("N / Shift N", "Search: next / previous match"),
    ("Wheel", "Over the screen: time/div"),
    ("Shift wheel", "Over the screen: along a capture that holds more than it shows"),
    ("Right drag", "Over the screen: along a capture that holds more than it shows"),
    ("Ctrl wheel", "Over the screen: trigger position"),
    ("F1", "This list"),
];

impl OscApp {
    pub(super) fn handle_keys(&mut self, ctx: &egui::Context) {
        self.note_panels();
        // A focused control (a number being typed, a button) keeps its keys.
        if ctx.memory(|m| m.focused().is_some()) {
            return;
        }
        // Esc belongs to an open menu or dialog, and only closes a panel otherwise.
        let escape_free = !ctx.any_popup_open() && ctx.memory(|m| m.top_modal_layer().is_none());
        let mut held = self.number_held;
        let pressed: Vec<Action> = ctx.input_mut(|i| {
            // Before the table: the arrows are another channel's while a number is held.
            for (c, key) in NUMBERS.into_iter().enumerate() {
                if i.consume_key(Modifiers::NONE, key) && held.is_none_or(|h| h.0 != c) {
                    held = Some((c, false));
                }
            }
            let mut actions = Vec::new();
            if let Some((c, used)) = &mut held {
                for (arrow, by) in [(Key::ArrowUp, -1), (Key::ArrowDown, 1)] {
                    if i.consume_key(Modifiers::NONE, arrow) {
                        actions.push(Action::Volts(*c, by));
                        *used = true;
                    }
                }
            }
            actions.extend(
                KEYS.iter()
                    .filter(|(key, ..)| *key != Key::Escape || escape_free)
                    .filter_map(|&(key, modifiers, action)| i.consume_key(modifiers, key).then_some(action)),
            );
            if let Some((c, used)) = held {
                if i.key_released(NUMBERS[c]) {
                    held = None;
                    if !used {
                        actions.push(Action::Show(c));
                    }
                } else if !i.key_down(NUMBERS[c]) {
                    // Let go where it was not seen, as in a text field.
                    held = None;
                }
            }
            actions
        });
        self.number_held = held;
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
            Action::Time(by) => st.step_time(by),
            Action::Volts(c, by) => st.step_volts(c, by),
            Action::Show(c) => {
                if c < st.channels() {
                    st.ch[c].on = !st.ch[c].on;
                }
            }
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
                    && let Some(m) = meas[st.alternate_source()]
                {
                    let o = st.alternate_source();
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
            Action::Help => self.open.keys = !self.open.keys,
            Action::Nudge(cursor, steps, vertical) => self.nudge_cursor(cursor, steps, vertical),
            Action::Capture(by) => {
                self.past.playing = None;
                self.step_capture(by);
            }
            Action::Screen(by) => self.step_screens(by as f64),
            Action::Oldest => self.go_to_oldest(),
            Action::Live => {
                self.back_to_live();
                self.pan_back();
            }
            Action::Close => self.close_last_panel(),
            Action::Match(by) => self.step_match(by),
            Action::Level(by) => {
                // The level of the channel the trigger's settings show.
                let c = st.trigger.source;
                let per_div = st.ch[c].vdiv();
                let level = ((st.trigger.level / per_div * 10.0).round() + by as f64) / 10.0;
                // Within five divisions of the screen's middle.
                let offset = st.ch[c].offset_div;
                st.trigger.level = level.clamp(-5.0 - offset, 5.0 - offset) * per_div;
            }
            Action::Source(c) => {
                if c < st.channels() {
                    st.trigger.source = Chan::of(c);
                    st.trigger.external = false;
                }
            }
        }
    }

    /// Move a cursor by a thousandth of the screen's width or height per step. The
    /// arrows across the cursor's direction do nothing.
    /// Without time cursors the first cursor's sideways keys move the trigger position
    /// instead, a tenth of a division a step.
    pub(super) fn nudge_cursor(&mut self, cursor: usize, steps: i32, vertical: bool) {
        match (self.s.cursor_mode, vertical) {
            (CursorMode::Off | CursorMode::Volts, false) if cursor == 0 => {
                let st = &mut self.s.settings;
                st.hpos = (((st.hpos * 100.0).round() + steps as f64) / 100.0).clamp(0.0, 1.0);
            }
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
        tool_window("Keyboard shortcuts").fixed([440.0, 600.0]).show(
            self,
            ctx,
            |app| &mut app.open.keys,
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

    /// One frame with these keys going down (true) or up.
    fn frame(app: &mut OscApp, ctx: &egui::Context, keys: &[(Key, bool)], modifiers: Modifiers) {
        let events = keys
            .iter()
            .map(|&(key, pressed)| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers })
            .collect();
        let input = egui::RawInput { events, ..Default::default() };
        let mut output = ctx.run_ui(input, |ui| app.handle_keys(ui.ctx()));
        output.textures_delta.clear();
    }

    /// A key tapped.
    fn press(app: &mut OscApp, key: Key, modifiers: Modifiers) {
        frame(app, &egui::Context::default(), &[(key, true), (key, false)], modifiers);
    }

    #[test]
    fn a_number_held_with_an_arrow_is_that_channels_volts() {
        let ctx = egui::Context::default();
        let mut s = Saved::default();
        s.settings.source = SourcePref::Demo;
        let mut app = OscApp::build(&ctx, s, None);
        let start = *app.st();
        let keys = egui::Context::default();
        let none = Modifiers::NONE;
        frame(&mut app, &keys, &[(Key::Num2, true)], none);
        frame(&mut app, &keys, &[(Key::ArrowUp, true)], none);
        frame(&mut app, &keys, &[(Key::ArrowUp, false)], none);
        frame(&mut app, &keys, &[(Key::Num2, false)], none);
        assert_eq!((app.st().range(0), app.st().range(1)), (start.range(0), start.range(1) - 1));
        // Used with an arrow, the channel is not switched; tapped it is.
        assert!(app.st().ch[1].on);
        press(&mut app, Key::Num2, none);
        assert!(!app.st().ch[1].on);
        // Afterwards the arrows are CH1's again.
        press(&mut app, Key::ArrowUp, none);
        assert_eq!(app.st().range(0), start.range(0) - 1);
    }

    #[test]
    fn keys_work_the_controls() {
        let ctx = egui::Context::default();
        let mut s = Saved::default();
        s.settings.source = SourcePref::Demo;
        let mut app = OscApp::build(&ctx, s, None);
        let start = *app.st();

        press(&mut app, Key::ArrowRight, Modifiers::NONE);
        assert_eq!(app.st().timebase(), start.timebase() + 1);
        press(&mut app, Key::ArrowUp, Modifiers::NONE);
        assert_eq!(app.st().range(0), start.range(0) - 1);
        // With Shift only CH2 moves.
        press(&mut app, Key::ArrowDown, Modifiers::SHIFT);
        assert_eq!(app.st().range(0), start.range(0) - 1);
        assert_eq!(app.st().range(1), start.range(1) + 1);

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
        assert!(app.open.keys);
        // Ctrl (Command on a Mac) and Alt move the two cursors, and nothing else.
        let (cursors, tdiv, vdiv) = (app.s.cursor_t, app.st().timebase(), app.st().range(0));
        let step = (app.st().t_right() - app.st().t_left()) / 1000.0;
        press(&mut app, Key::ArrowRight, Modifiers::COMMAND);
        press(&mut app, Key::ArrowLeft, Modifiers::ALT);
        press(&mut app, Key::ArrowLeft, Modifiers::ALT.plus(Modifiers::SHIFT));
        press(&mut app, Key::ArrowUp, Modifiers::COMMAND);
        assert!((app.s.cursor_t[0] - cursors[0] - step).abs() < 1e-12, "{:?}", app.s.cursor_t);
        assert!((app.s.cursor_t[1] - cursors[1] + 11.0 * step).abs() < 1e-12);
        assert_eq!((app.st().timebase(), app.st().range(0)), (tdiv, vdiv));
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
    fn keys_move_through_the_scrollback() {
        let ctx = egui::Context::default();
        let mut s = Saved::default();
        s.settings.source = SourcePref::Demo;
        let mut app = OscApp::build(&ctx, s, None);
        let started = std::time::Instant::now();
        while app.core().timeline().read().marks().len() < 6 {
            assert!(started.elapsed().as_secs() < 20, "no captures kept");
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        app.s.settings.running = false;
        app.core().send(Command::Stop);
        press(&mut app, Key::End, Modifiers::NONE);
        assert_eq!(app.mark_place().map(|p| p.0), Some(0));
        press(&mut app, Key::PageDown, Modifiers::NONE);
        assert_eq!(app.mark_place().map(|p| p.0), Some(1));
        // A screen's width, at least to the next capture.
        press(&mut app, Key::PageDown, Modifiers::SHIFT);
        assert!(app.mark_place().is_some_and(|p| p.0 >= 2), "{:?}", app.mark_place());
        press(&mut app, Key::PageUp, Modifiers::SHIFT);
        assert!(app.mark_place().is_some_and(|p| p.0 <= 1), "{:?}", app.mark_place());
        press(&mut app, Key::Home, Modifiers::NONE);
        assert!(app.past.scroll.is_none());
        press(&mut app, Key::End, Modifiers::NONE);
        assert!(app.past.scroll.is_some());
        // Esc leaves the scrollback as it is.
        press(&mut app, Key::Escape, Modifiers::NONE);
        assert!(app.past.scroll.is_some());
        app.close();
    }

    #[test]
    fn escape_closes_the_panel_opened_last() {
        let ctx = egui::Context::default();
        let mut s = Saved::default();
        s.settings.source = SourcePref::Demo;
        // Shown from the start, as a saved window has it.
        s.fft = true;
        let mut app = OscApp::build(&ctx, s, None);
        let none = Modifiers::NONE;
        press(&mut app, Key::Escape, none);
        assert!(app.s.fft && app.s.parts.strip && app.s.parts.measurements);
        app.s.zoom = true;
        press(&mut app, Key::C, none);
        app.open.math = true;
        press(&mut app, Key::C, none);
        press(&mut app, Key::Escape, none);
        assert!(!app.open.math && app.s.zoom);
        press(&mut app, Key::Escape, none);
        assert!(!app.s.zoom && app.s.fft);
        press(&mut app, Key::Escape, none);
        assert!(app.s.fft && app.s.parts.strip && app.s.parts.inspector);
        // Closed and opened again, it counts as opened.
        app.s.parts.measurements = false;
        press(&mut app, Key::C, none);
        app.s.parts.measurements = true;
        press(&mut app, Key::Escape, none);
        assert!(!app.s.parts.measurements);
        app.close();
    }

    #[test]
    fn keys_move_the_trigger() {
        let ctx = egui::Context::default();
        let mut s = Saved::default();
        s.settings.source = SourcePref::Demo;
        s.settings.trigger.level = 0.0;
        s.settings.hpos = 0.5;
        let mut app = OscApp::build(&ctx, s, None);
        let per_div = app.st().ch[0].vdiv();
        press(&mut app, Key::PageUp, Modifiers::COMMAND);
        assert!((app.st().trigger.level - 0.1 * per_div).abs() < 1e-9);
        press(&mut app, Key::PageDown, Modifiers::COMMAND.plus(Modifiers::SHIFT));
        assert!((app.st().trigger.level + 0.9 * per_div).abs() < 1e-9);
        // Never beyond five divisions from the middle of the screen.
        for _ in 0..10 {
            press(&mut app, Key::PageDown, Modifiers::COMMAND.plus(Modifiers::SHIFT));
        }
        let lowest = (-5.0 - app.st().ch[0].offset_div) * per_div;
        assert!((app.st().trigger.level - lowest).abs() < 1e-9);
        press(&mut app, Key::Num2, Modifiers::COMMAND);
        assert_eq!(app.st().trigger.source, Chan::CH2);
        // Showing CH2 is the 2 key alone.
        assert!(app.st().ch[1].on);
        press(&mut app, Key::Num1, Modifiers::COMMAND);
        assert_eq!(app.st().trigger.source, Chan::CH1);
        // The position, without time cursors, a hundredth of the width a step.
        app.s.cursor_mode = CursorMode::Off;
        press(&mut app, Key::ArrowRight, Modifiers::COMMAND);
        assert!((app.st().hpos - 0.51).abs() < 1e-9);
        press(&mut app, Key::ArrowLeft, Modifiers::COMMAND.plus(Modifiers::SHIFT));
        assert!((app.st().hpos - 0.41).abs() < 1e-9);
        app.close();
    }
}
