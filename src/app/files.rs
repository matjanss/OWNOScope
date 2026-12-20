//! What a saved setting is part of, and the files and resets that follow from it:
//! the layout (how the program looks and where things are), the setup (the
//! measurement) and the preferences (how the program behaves), which no file carries
//! and no reset of these two touches.

use serde_json::{Map, Value};

use super::*;
use crate::lang::{fill, tr};

/// The saved settings of the layout: looks, places and what is open.
const LAYOUT: &[&str] = &[
    "traces",
    "sample_dots",
    "grid",
    "colours",
    "light_colours",
    "persist",
    "graded",
    "dpo",
    "dpo_decay",
    "dpo_bright",
    "dpo_scheme",
    "split",
    "math_pane",
    "appearance",
    "accent",
    "density",
    "slider_feel",
    "ui_scale",
    "dark_screen",
    "parts",
    "panel",
    "rail",
    "on_top",
    "xy",
    "zoom",
    "fft",
    "graph_heights",
    "scroll_span",
    "xy_phosphor",
    "xy_glow",
    "xy_bright",
    "xy_speed",
    "xy_look",
    "spectrogram_3d",
    "spectrogram_view",
    "spectrogram_style",
    "spectrogram_colours",
    "text_at",
];

/// How the program behaves on this computer.
const PREFERENCES: &[&str] = &[
    "language",
    "folder",
    "keep_screen_on",
    "ignore_crosstalk",
    "fetch_pause",
    "record_length",
    "run_in_auto",
    "identify_with_auto_set",
    "memory_mb",
    "scrollback",
    "keep_captures",
    "remote",
    "check_updates",
    "update_fetch",
    "update_prereleases",
    "scpi_log_asked",
    "scpi_log",
    "firmware_override",
    "generator_presets",
    "sound_input",
];

/// The entry that says a file is a layout.
const LAYOUT_MARK: &str = "ownoscope_layout";

/// The windows a layout keeps open or closed.
const WINDOWS: usize = 20;

fn object(s: &Saved) -> Map<String, Value> {
    match serde_json::to_value(s) {
        Ok(Value::Object(map)) => map,
        _ => Map::new(),
    }
}

/// `base` with the entries of `from` that `take` names.
fn overlay(base: &Saved, from: &Map<String, Value>, take: impl Fn(&str) -> bool) -> Result<Saved, String> {
    let mut map = object(base);
    for (key, value) in from {
        if take(key) {
            map.insert(key.clone(), value.clone());
        }
    }
    let mut s: Saved = serde_json::from_value(Value::Object(map)).map_err(|e| e.to_string())?;
    s.tidy();
    Ok(s)
}

fn of_setup(key: &str) -> bool {
    !LAYOUT.contains(&key) && !PREFERENCES.contains(&key)
}

impl Saved {
    /// These settings with the measurement of `setup`.
    pub(super) fn with_setup(&self, setup: &Saved) -> Saved {
        overlay(self, &object(setup), of_setup).unwrap_or_else(|_| self.clone())
    }

    /// With the interface as it first was.
    fn with_standard_layout(&self) -> Saved {
        overlay(self, &object(&Saved::default()), |k| LAYOUT.contains(&k)).unwrap_or_else(|_| self.clone())
    }

    /// With the measurement as it first was; the source stays.
    fn with_standard_setup(&self) -> Saved {
        let mut s = self.with_setup(&Saved::default());
        s.settings.source = self.settings.source;
        s.settings.running = self.settings.running;
        s
    }

    /// What a setup file holds.
    pub(super) fn setup_text(&self) -> Result<String, String> {
        let mut map = object(self);
        map.retain(|k, _| of_setup(k));
        serde_json::to_string_pretty(&map).map_err(|e| e.to_string())
    }
}

impl OscApp {
    /// The windows that are part of the layout, by the name a layout file has for them.
    pub(super) fn layout_windows(&mut self) -> [(&'static str, &mut bool); WINDOWS] {
        [
            ("spectrogram", &mut self.open.spectrogram),
            ("trend", &mut self.open.trend),
            ("eye", &mut self.open.eye),
            ("jitter", &mut self.open.jitter),
            ("power", &mut self.open.power),
            ("bode", &mut self.open.bode),
            ("audio", &mut self.open.audio),
            ("counter", &mut self.open.counter),
            ("sequence", &mut self.open.sequence),
            ("mask", &mut self.open.mask),
            ("logger", &mut self.open.logger),
            ("declog", &mut self.open.declog),
            ("hunt", &mut self.open.hunt),
            ("charge", &mut self.open.charge),
            ("search", &mut self.open.search),
            ("probe", &mut self.open.probe),
            ("components", &mut self.open.components),
            ("decoded", &mut self.open.decoded),
            ("cursors", &mut self.open.math),
            ("decoding", &mut self.open.decode),
        ]
    }

    /// What a layout file holds.
    pub(super) fn layout_text(&mut self, ctx: &egui::Context) -> Result<String, String> {
        let mut map = object(&self.s);
        map.retain(|k, _| LAYOUT.contains(&k.as_str()));
        map.insert(LAYOUT_MARK.into(), 1.into());
        let open: Vec<Value> = self.layout_windows().into_iter().filter(|w| *w.1).map(|w| Value::from(w.0)).collect();
        map.insert("windows".into(), open.into());
        if let Some(panel) = egui::PanelState::load(ctx, self.inspector_id) {
            map.insert("inspector_width".into(), panel.size().x.into());
        }
        serde_json::to_string_pretty(&map).map_err(|e| e.to_string())
    }

    /// Take the layout of a layout file's text.
    pub(super) fn apply_layout(&mut self, ctx: &egui::Context, text: &str) -> Result<(), String> {
        let value: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let Value::Object(map) = value else { return Err("not a layout file".into()) };
        if !map.contains_key(LAYOUT_MARK) {
            return Err("not a layout file".into());
        }
        // What the file does not say is as it first was.
        self.s = overlay(&self.s.with_standard_layout(), &map, |k| LAYOUT.contains(&k))?;
        let open: Vec<&str> =
            map.get("windows").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
        for (name, shown) in self.layout_windows() {
            *shown = open.contains(&name);
        }
        forget_places(ctx);
        if let Some(width) = map.get("inspector_width").and_then(Value::as_f64) {
            set_inspector_width(ctx, self.inspector_id, width as f32);
        }
        Ok(())
    }

    /// Every setting of the interface as it first was.
    pub(super) fn reset_ui(&mut self, ctx: &egui::Context) {
        self.s = self.s.with_standard_layout();
        for (_, shown) in self.layout_windows() {
            *shown = false;
        }
        forget_places(ctx);
    }

    /// The measurement as it first was.
    pub(super) fn reset_setup(&mut self) {
        let s = self.s.with_standard_setup();
        self.take_setup(s);
        self.message = Some(tr("The setup is back to its start.").into());
    }

    /// Ask before the measurement's settings are given up.
    pub(super) fn reset_setup_dialog(&mut self, ctx: &egui::Context) {
        if !self.confirm_reset_setup {
            return;
        }
        let pal = self.ui_pal();
        let (mut reset, mut cancel) = (false, false);
        let modal = ui_kit::dialog(ctx, egui::Id::unique("reset setup"), 420.0, tr("Reset setup"), |ui| {
            ui.label(tr("Channels, timebase, trigger, cursors, math, decoders, measurements and the settings of \
                         the analysis tools go back to how they were at the first start."));
            ui.label(
                RichText::new(tr("The look of the window, calibration, firmware, source and saved files stay."))
                    .color(pal.ink2),
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                reset = ui.button(tr("Reset")).clicked();
                cancel = ui.button(tr("Cancel")).clicked();
            });
        });
        self.confirm_reset_setup = !(reset || cancel || modal.should_close());
        if reset {
            self.reset_setup();
        }
    }

    pub(super) fn save_layout(&mut self, ctx: &egui::Context) {
        let Some(path) = self.dialog().add_filter("Layout", &["json"]).set_file_name("layout.json").save_file() else {
            return;
        };
        let result = self.layout_text(ctx).and_then(|t| std::fs::write(&path, t).map_err(|e| e.to_string()));
        self.message = Some(match result {
            Ok(()) => format!("Saved {}", path.display()),
            Err(e) => format!("Could not save {}: {e}", path.display()),
        });
    }

    pub(super) fn load_layout(&mut self, ctx: &egui::Context) {
        let Some(path) = self.dialog().add_filter("Layout", &["json"]).pick_file() else {
            return;
        };
        let result = std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| self.apply_layout(ctx, &t));
        self.message = Some(match result {
            Ok(()) => fill(tr("Layout loaded from {}"), &[&path.display()]),
            Err(e) => format!("Could not load {}: {e}", path.display()),
        });
    }
}

/// Windows, panels and cards go back where they first were.
fn forget_places(ctx: &egui::Context) {
    ctx.memory_mut(|m| {
        m.reset_areas();
        m.data.clear();
    });
}

fn set_inspector_width(ctx: &egui::Context, id: egui::Id, width: f32) {
    if width.is_finite() {
        let outer_rect = Rect::from_min_size(Pos2::ZERO, vec2(width.clamp(320.0, 700.0), 0.0));
        ctx.data_mut(|d| d.insert_persisted(id, egui::PanelState { outer_rect }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A new setting must be put with the layout, the preferences or, here, the setup:
    /// that decides which file carries it and which reset puts it back.
    #[test]
    fn every_saved_setting_is_layout_setup_or_preference() {
        const SETUP: &[&str] = &[
            "settings",
            "delay",
            "math",
            "math_pair",
            "formula",
            "cursor_mode",
            "cursor_t",
            "cursor_v",
            "cursor_ch",
            "xy_pair",
            "gate",
            "raster",
            "zoom_factor",
            "zoom_centre",
            "zoom_height",
            "zoom_middle",
            "fft_source",
            "fft_window",
            "fft_span",
            "fft_width",
            "fft_from",
            "fft_marker",
            "fft_reference",
            "fft_excursion",
            "fft_limit_line",
            "fft_noise_floor",
            "fft_zoom",
            "fft_channel",
            "fft_phase",
            "fft_quality",
            "fft_linear",
            "fft_log",
            "fft_db_unit",
            "fft_ref",
            "fft_cursors",
            "fft_cursor",
            "fft_mode",
            "spectrogram_span",
            "spectrogram_from",
            "spectrogram_source",
            "spectrogram_window",
            "spectrogram_log",
            "metrics",
            "statistics",
            "delay_shown",
            "version",
            "decode_on",
            "protocol",
            "uart",
            "kline",
            "smartcard",
            "usb",
            "quadrature",
            "ps2",
            "wiegand",
            "infrared",
            "magstripe",
            "pn532",
            "i2c",
            "spi",
            "can",
            "lin",
            "onewire",
            "logic",
            "logic_trace",
            "decode_labels",
            "list_bytes",
            "trend",
            "search",
            "search_place",
            "log",
            "declog",
            "hunt",
            "mask",
            "bode",
            "audio",
            "generator",
            "auto_range",
            "auto_level",
            "correction",
            "soft",
        ];
        let keys: Vec<String> = object(&Saved::default()).keys().cloned().collect();
        for key in &keys {
            let places = [SETUP, LAYOUT, PREFERENCES].iter().filter(|list| list.contains(&key.as_str())).count();
            assert_eq!(places, 1, "{key}");
        }
        for key in SETUP.iter().chain(LAYOUT).chain(PREFERENCES) {
            assert!(keys.iter().any(|k| k == key), "{key} is not saved");
        }
    }

    #[test]
    fn setups_and_resets_keep_to_their_side() {
        let mut mine =
            Saved { grid: 0.5, math: MathOp::Add(Default::default()), run_in_auto: false, ..Saved::default() };
        mine.settings.source = SourcePref::Demo;
        mine.settings.step_time(2);
        let other = Saved { grid: 2.0, math: MathOp::Sub(Default::default()), memory_mb: 64, ..Saved::default() };
        // An older setup file holds a layout too: it is left alone.
        let read: Saved = serde_json::from_str(&serde_json::to_string(&other).unwrap()).unwrap();
        let loaded = mine.with_setup(&read);
        assert!(
            loaded.math == MathOp::Sub(Default::default()) && loaded.grid == 0.5 && loaded.memory_mb == mine.memory_mb
        );
        let text = other.setup_text().unwrap();
        assert!(!text.contains("\"grid\"") && !text.contains("\"memory_mb\""), "{text}");

        let ui = mine.with_standard_layout();
        assert!(ui.grid == 1.0 && ui.math == MathOp::Add(Default::default()) && !ui.run_in_auto);
        let setup = mine.with_standard_setup();
        assert!(setup.math == MathOp::Off && setup.grid == 0.5 && !setup.run_in_auto);
        assert_eq!(setup.settings.source, SourcePref::Demo);
        assert_eq!(setup.settings.time_per_div, Settings::default().time_per_div);
    }

    #[test]
    fn a_layout_comes_back_from_its_file_and_reset_ui_puts_the_first_one_back() {
        let ctx = egui::Context::default();
        let mut app = OscApp::build(&ctx, Saved::default(), None);
        let screen_rect = Some(Rect::from_min_size(Pos2::ZERO, vec2(1360.0, 820.0)));
        ctx.run_ui(egui::RawInput { screen_rect, ..Default::default() }, |ui| app.draw(ui)).textures_delta.clear();
        let panel = app.inspector_id;
        (app.s.grid, app.s.xy, app.open.trend) = (0.5, true, true);
        set_inspector_width(&ctx, panel, 400.0);
        let text = app.layout_text(&ctx).unwrap();
        app.s.math = MathOp::Add(Default::default());
        app.reset_ui(&ctx);
        assert!(app.s.grid == 1.0 && !app.s.xy && !app.open.trend && app.s.math == MathOp::Add(Default::default()));
        assert!(egui::PanelState::load(&ctx, panel).is_none());
        app.apply_layout(&ctx, &text).unwrap();
        assert!(app.s.grid == 0.5 && app.s.xy && app.open.trend && app.s.math == MathOp::Add(Default::default()));
        assert_eq!(egui::PanelState::load(&ctx, panel).unwrap().size().x, 400.0);
        assert!(app.apply_layout(&ctx, &app.s.setup_text().unwrap()).is_err());
        // Every view and tool window of the rail is one that a layout keeps.
        for tool in shortcuts::standard_rail().iter().filter_map(|id| shortcuts::find(id)) {
            let shortcuts::Act::Show(shown) = tool.act else { panic!("{} shows nothing", tool.id) };
            app.reset_ui(&ctx);
            let on = !*shown(&mut app);
            *shown(&mut app) = on;
            let held = app.layout_text(&ctx).unwrap();
            app.reset_ui(&ctx);
            app.apply_layout(&ctx, &held).unwrap();
            assert_eq!(*shown(&mut app), on, "{}", tool.label);
        }
        // The rail is part of the layout.
        app.s.rail = vec!["run".into(), "-".into(), "gone".into()];
        let held = app.layout_text(&ctx).unwrap();
        app.reset_ui(&ctx);
        assert_eq!(app.s.rail, shortcuts::standard_rail());
        app.apply_layout(&ctx, &held).unwrap();
        assert_eq!(app.s.rail, ["run", "-", "gone"]);
        app.close();
    }
}

#[cfg(test)]
mod one_place {
    use std::collections::{BTreeMap, BTreeSet};

    /// A setting is changed in one place only: no two files of the window hand the
    /// same one to a control. This sees what is edited as `&mut self.s.name` or
    /// `&mut s.name`, not what goes through another name.
    #[test]
    fn no_setting_is_edited_from_two_files() {
        // Not controls of one setting: the measurement as a whole (each card edits its
        // own part), a correction that Bode's result and the channel card give and take
        // away, and the XY view's look, whose two files edit different parts of it.
        const ALLOWED: &[&str] = &["settings", "correction", "xy_look"];
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/app");
        let mut edited: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            // Esc only closes panels: a shortcut, not a second place.
            if path.ends_with("escape.rs") {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            let code = text.split("#[cfg(test)]\nmod ").next().unwrap_or_default();
            for start in ["&mut self.s.", "&mut app.s.", "&mut s."] {
                for (at, found) in code.match_indices(start) {
                    let name: String =
                        code[at + found.len()..].chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
                    let file = path.file_name().unwrap().to_string_lossy().into_owned();
                    edited.entry(name).or_default().insert(file);
                }
            }
        }
        assert!(edited.contains_key("grid"), "the search finds nothing");
        let twice: Vec<_> =
            edited.iter().filter(|(name, files)| files.len() > 1 && !ALLOWED.contains(&name.as_str())).collect();
        assert!(twice.is_empty(), "edited in two places: {twice:?}");
    }
}
