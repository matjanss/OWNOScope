//! The signal generator card, under the trigger's: a signal set by hand, on any of the
//! sources a sweep can use. Its output is never on at the start, and goes off when the
//! settings panel is hidden, the source is changed or the program ends.

use super::controls::fold_head;
use super::outputs::{self, Command, Device, User, frequency_field, level_field};
use super::*;
use crate::lang::{fill, tr};
use crate::stimulus::Kind;

/// Most presets kept.
const MOST_PRESETS: usize = 32;
/// The reference tones: 1 kHz and concert pitch A.
const TONES: [(&str, f64); 2] = [("1 kHz", 1000.0), ("A440", 440.0)];

/// The signal set and where it goes. Whether the output is on is not kept.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct GeneratorSetup {
    pub source: Kind,
    /// The source's serial port, address or sound device; empty to look for it.
    pub port: String,
    pub sine: bool,
    pub hz: f64,
    /// In the unit of the source.
    pub level: f64,
    /// The test generator puts the same on its second output.
    pub both: bool,
}

impl Default for GeneratorSetup {
    fn default() -> Self {
        let source = Kind::default();
        let level = source.default_level();
        GeneratorSetup { source, port: String::new(), sine: false, hz: 1000.0, level, both: false }
    }
}

impl GeneratorSetup {
    /// Keep to what the source can do.
    pub fn sanitize(&mut self) {
        self.sine |= self.source.sine_only();
        let (lowest, highest) = self.source.range(self.sine);
        self.hz = if self.hz.is_finite() { self.hz.clamp(lowest, highest) } else { 1000.0 };
        let (_, levels) = self.source.level();
        self.level = if self.level.is_finite() {
            self.level.clamp(*levels.start(), *levels.end())
        } else {
            self.source.default_level()
        };
    }

    /// The test generator's square wave has one level.
    fn has_level(&self) -> bool {
        self.sine || self.source != Kind::TestGenerator
    }

    fn device(&self) -> Device {
        Device { kind: self.source, port: self.port.clone() }
    }

    fn second(&self) -> bool {
        self.both && self.source == Kind::TestGenerator
    }

    fn command(&self) -> Command {
        Command::Set { hz: self.hz, sine: self.sine, level: self.level }
    }

    fn is(&self, p: &Preset) -> bool {
        self.sine == p.sine && self.hz == p.hz && (!self.has_level() || self.level == p.level)
    }
}

/// A signal saved under a name: not where it goes.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Preset {
    pub name: String,
    pub sine: bool,
    pub hz: f64,
    pub level: f64,
}

/// What the card holds between frames.
#[derive(Default)]
pub(super) struct GeneratorState {
    pub(super) on: bool,
    /// The device and second output of the link, while on.
    link: Option<(Device, bool)>,
    /// What the source was last asked to do.
    sent: Option<Command>,
    /// The frequency it says it puts out.
    pub(super) got: Option<f64>,
    /// Why the output went off.
    pub(super) note: String,
}

impl OscApp {
    /// Switch the card's output off, saying why.
    pub(super) fn generator_off(&mut self, note: String) {
        if !self.generator.on {
            return;
        }
        self.outputs.close(User::Card);
        self.generator = GeneratorState { note, ..Default::default() };
    }

    pub(super) fn generator_on(&mut self) {
        // One device, one user.
        if self.outputs.other(User::Card, &self.s.generator.device()) == Some(User::Bode) {
            self.stop_sweep(tr("Sweep stopped: the signal generator card took the generator.").into());
        }
        self.generator = GeneratorState { on: true, ..Default::default() };
    }

    /// Bring the source to what the card says, and take its answers.
    pub(super) fn check_generator(&mut self, ctx: &egui::Context) {
        if !self.generator.on {
            return;
        }
        if !self.s.parts.inspector {
            self.generator_off(tr("Switched off: the settings panel was hidden.").into());
            return;
        }
        let setup = &self.s.generator;
        let (device, second) = (setup.device(), setup.second());
        match &self.generator.link {
            Some((d, _)) if *d != device => {
                self.generator_off(tr("Switched off: the source was changed.").into());
                return;
            }
            // Opened again for one output or two.
            Some((_, s)) if *s == second => {}
            _ => {
                self.outputs.open(User::Card, device.clone(), second, ctx.clone());
                self.generator.link = Some((device, second));
                self.generator.sent = None;
            }
        }
        let wanted = self.s.generator.command();
        if self.generator.sent != Some(wanted) {
            self.outputs.send(User::Card, wanted);
            self.generator.sent = Some(wanted);
        }
        while let Some(answer) = self.outputs.answer(User::Card) {
            match answer {
                Ok(hz) => self.generator.got = Some(hz),
                Err(e) => {
                    self.generator_off(fill(tr("Switched off: {}"), &[&e]));
                    return;
                }
            }
        }
    }

    pub(super) fn generator_box(&mut self, ui: &mut Ui) {
        let pal = self.ui_pal();
        let mut on = self.generator.on;
        ui_kit::plain_card(ui, pal, false, 0.0, |ui| {
            let mut folded = !self.s.panel.generator_open;
            ui.horizontal(|ui| {
                let mark = |ui: &mut Ui| {
                    ui.label(icons::text(icons::WAVE_SQUARE, 15.0).color(pal.ink2));
                };
                fold_head(ui, pal, &mut folded, mark, tr("Signal generator"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if !folded {
                        let dots = ui_kit::dots_button(ui, pal, tr("Source of the signal"));
                        ui_kit::popup(&dots, |ui| self.generator_source(ui));
                    }
                    let (word, colour) = if on { (tr("On"), pal.accent) } else { (tr("Off"), pal.ink2) };
                    ui_kit::state_chip(ui, pal, word, colour);
                    if folded {
                        let g = &self.s.generator;
                        let wave = if g.sine { tr("Sine") } else { tr("Square") };
                        let summary = RichText::new(format!("{} · {wave}", fmt_si(g.hz, "Hz")));
                        ui.add(egui::Label::new(summary.size(12.0).color(pal.ink2)).truncate());
                    }
                });
            });
            self.s.panel.generator_open = !folded;
            if !folded {
                self.generator_rows(ui, &mut on);
            }
        });
        self.s.generator.sanitize();
        if on != self.generator.on {
            if on {
                self.generator_on();
            } else {
                self.generator_off(String::new());
            }
            ui.ctx().request_repaint();
        }
    }

    fn generator_rows(&mut self, ui: &mut Ui, on: &mut bool) {
        let pal = self.ui_pal();
        let column = ui_kit::column(ui, &[tr("Frequency"), tr("Level"), tr("Preset")]);
        let g = &mut self.s.generator;
        if g.source.sine_only() {
            let mut sine = true;
            ui_kit::segmented_wide(ui, pal, &mut sine, &[(true, RichText::new(tr("Sine")))]);
        } else {
            let waves = [(true, RichText::new(tr("Sine"))), (false, RichText::new(tr("Square")))];
            ui_kit::segmented_wide(ui, pal, &mut g.sine, &waves);
        }
        ui_kit::line(ui, pal, column, tr("Frequency"), |ui| {
            let (lowest, highest) = g.source.range(g.sine);
            ui_kit::value_box(ui, 80.0, frequency_field(&mut g.hz).range(lowest..=highest));
            for (name, hz) in TONES {
                if ui.button(name).on_hover_text(tr("A reference tone")).clicked() {
                    g.hz = hz;
                }
            }
        });
        ui_kit::line(ui, pal, column, tr("Level"), |ui| {
            if g.has_level() {
                let hint = match g.source {
                    Kind::TestGenerator => tr("About: the DAC's sine can only be halved, in three steps"),
                    Kind::Sound => tr("Of the loudest the program can play; the system's volume comes on top"),
                    _ => tr("Peak to peak, as the generator sets it into its load"),
                };
                ui_kit::value_box(ui, 80.0, level_field(&mut g.level, g.source)).on_hover_text(hint);
            } else {
                ui.label(RichText::new("3.3 Vpp").color(pal.ink2))
                    .on_hover_text(tr("The test generator's square wave has one level"));
            }
        });
        ui_kit::line(ui, pal, column, tr("Preset"), |ui| self.preset_box(ui));
        ui_kit::toggle_row(ui, pal, on, tr("Output"));
        let weak = |ui: &mut Ui, text: &str| {
            ui.add(egui::Label::new(RichText::new(text).weak().small()).wrap());
        };
        if let Some(got) = self.generator.got
            && (got - self.s.generator.hz).abs() > self.s.generator.hz * 5e-4
        {
            weak(ui, &fill(tr("Puts out {}"), &[&fmt_si(got, "Hz")]));
        }
        if !self.generator.note.is_empty() {
            weak(ui, &self.generator.note);
        }
    }

    /// One box for the presets: pick one, or type a name to keep the signal under it.
    fn preset_box(&mut self, ui: &mut Ui) {
        let presets = &self.s.generator_presets;
        let shown = presets.iter().find(|p| self.s.generator.is(p)).map_or("—", |p| &p.name).to_string();
        let (mut typed, mut picked, mut gone) = (None, None, None);
        let width = (ui.available_width() - 8.0).min(170.0);
        ui_kit::type_or_pick(
            ui,
            "generator preset",
            width,
            &shown,
            |text| typed = Some(text.trim().to_string()),
            |ui| {
                if presets.is_empty() {
                    ui.label(RichText::new(tr("Nothing saved yet")).weak());
                }
                for (i, p) in presets.iter().enumerate() {
                    ui.horizontal(|ui| {
                        if ui.selectable_label(p.name == shown, &p.name).clicked() {
                            picked = Some(i);
                        }
                        if ui.small_button("×").on_hover_text(tr("Remove")).clicked() {
                            gone = Some(i);
                        }
                    });
                }
            },
        )
        .on_hover_text(tr("Pick a saved signal, or type a name and press Enter to keep this one"));
        if let Some(name) = typed.filter(|n| !n.is_empty() && n != "—") {
            self.save_preset(name);
        }
        if let Some(p) = picked.and_then(|i| self.s.generator_presets.get(i)) {
            let g = &mut self.s.generator;
            (g.sine, g.hz, g.level) = (p.sine, p.hz, p.level);
        }
        if let Some(i) = gone {
            self.s.generator_presets.remove(i);
        }
    }

    /// Keep the signal under a name, in place of one that had it.
    pub(super) fn save_preset(&mut self, name: String) {
        let g = &self.s.generator;
        let preset = Preset { name, sine: g.sine, hz: g.hz, level: g.level };
        let presets = &mut self.s.generator_presets;
        match presets.iter().position(|p| p.name == preset.name) {
            Some(at) => presets[at] = preset,
            None if presets.len() < MOST_PRESETS => presets.push(preset),
            None => {}
        }
    }

    /// The card's "..." menu: which source, where, and its second output.
    fn generator_source(&mut self, ui: &mut Ui) {
        let pal = self.ui_pal();
        ui.set_max_width(300.0);
        let column = ui_kit::column(ui, &[tr("Generator"), tr("Device"), tr("Where")]);
        let g = &mut self.s.generator;
        if outputs::source_rows(ui, pal, column, &mut g.source, &mut g.port) {
            // Another unit.
            g.level = g.source.default_level();
        }
        if g.source == Kind::TestGenerator {
            ui_kit::toggle_row(ui, pal, &mut g.both, tr("Same on CH2"))
                .on_hover_text(tr("The test generator puts the same on its second output"));
        }
    }
}
