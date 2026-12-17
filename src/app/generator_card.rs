//! The signal generator card, under the trigger's: a signal set by hand, on any of the
//! sources a sweep can use. Its output is never on at the start, and goes off when the
//! settings panel is hidden, the source is changed or the program ends.

use super::controls::fold_head;
use super::outputs::{self, Command, Device, User, frequency_field, level_field};
use super::*;
use crate::lang::{fill, tr};
use crate::stimulus::{self, Kind, Shape, Signal};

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
    /// The sound output's samples a second.
    pub rate: u32,
    /// Levels are in the unit of the source. What the source has not got is kept here
    /// and not sent.
    pub signal: Signal,
    /// The same goes to the second output.
    pub both: bool,
}

impl Default for GeneratorSetup {
    fn default() -> Self {
        let source = Kind::default();
        let signal = Signal { level: source.default_level(), offset: source.default_offset(), ..Signal::default() };
        GeneratorSetup { source, port: String::new(), rate: stimulus::SOUND_RATE, signal, both: false }
    }
}

impl GeneratorSetup {
    /// Keep to what the source can do.
    pub fn sanitize(&mut self) {
        let kind = self.source;
        self.rate = if self.rate == 0 { stimulus::SOUND_RATE } else { self.rate.clamp(8_000, 768_000) };
        let fallback = Signal::default();
        let keep = |v: &mut f64, (lowest, highest): (f64, f64), or: f64| {
            *v = if v.is_finite() { v.clamp(lowest, highest) } else { or };
        };
        let s = &mut self.signal;
        if !kind.shapes().contains(&s.shape) {
            s.shape = Shape::default();
        }
        keep(&mut s.duty, (0.1, 99.9), 50.0);
        keep(&mut s.width, (10e-9, 10.0), fallback.width);
        keep(&mut s.rise, (1e-9, 1.0), fallback.rise);
        keep(&mut s.fall, (1e-9, 1.0), fallback.fall);
        keep(&mut s.phase, (0.0, 360.0), 0.0);
        let (_, levels) = kind.level();
        keep(&mut s.level, (*levels.start(), *levels.end()), kind.default_level());
        let added = (0.0, *levels.end());
        keep(&mut s.noise, added, 0.0);
        keep(&mut s.hum, added, 0.0);
        keep(&mut s.spike, added, 0.0);
        keep(&mut s.hum_hz, (1.0, 1000.0), 50.0);
        keep(&mut s.every, (0.001, 60.0), 1.0);
        keep(&mut s.glide, (0.0, 600.0), 0.0);
        if let Some(offsets) = kind.offsets() {
            keep(&mut s.offset, (*offsets.start(), *offsets.end()), kind.default_offset());
        }
        // Last: how fast it goes depends on the rest.
        let range = kind.range(s, self.rate);
        keep(&mut s.hz, range, 1000.0);
    }

    /// Whether there is a second output for the phase to matter.
    fn two(&self) -> bool {
        self.both || self.source == Kind::Sound
    }

    /// The signal without what the source has not got.
    fn wanted(&self) -> Signal {
        let (kind, mut s) = (self.source, self.signal);
        if !kind.adds() {
            (s.noise, s.hum, s.spike) = (0.0, 0.0, 0.0);
        }
        if !kind.glides() {
            s.glide = 0.0;
        }
        if kind.offsets().is_none() {
            s.offset = 0.0;
        }
        if !self.two() {
            s.phase = 0.0;
        }
        s
    }

    fn device(&self) -> Device {
        Device { kind: self.source, port: self.port.clone(), rate: self.rate }
    }

    fn second(&self) -> bool {
        self.both && self.source != Kind::Sound
    }
}

/// A signal saved under a name: not where it goes.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Preset {
    pub name: String,
    pub signal: Signal,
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
        let wanted = Command::Set(self.s.generator.wanted());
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
                        let g = &self.s.generator.signal;
                        let shape = tr(g.shape.label());
                        let text = if g.shape.periodic() {
                            format!("{} · {shape}", fmt_si(g.hz, "Hz"))
                        } else {
                            shape.to_string()
                        };
                        let summary = RichText::new(text).size(12.0).color(pal.ink2);
                        ui.add(egui::Label::new(summary).truncate());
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
        let names = [
            tr("Shape"),
            tr("Frequency"),
            tr("Level"),
            tr("Voltage"),
            tr("Offset"),
            tr("Duty"),
            tr("Width"),
            tr("Added"),
        ];
        let more = [tr("Rise"), tr("Fall"), tr("Phase"), tr("Glide"), tr("Preset")];
        let column = ui_kit::column(ui, &[&names[..], &more[..]].concat());
        let g = &mut self.s.generator;
        let kind = g.source;
        let shape = g.signal.shape;
        ui_kit::line(ui, pal, column, tr("Shape"), |ui| {
            let width = ui.available_width().min(170.0);
            ui_kit::pick(ui, "generator shape", width, &mut g.signal.shape, kind.shapes(), |s| tr(s.label()).into());
        });
        if shape.periodic() {
            ui_kit::line(ui, pal, column, tr("Frequency"), |ui| {
                let (lowest, highest) = kind.range(&g.signal, g.rate);
                ui_kit::value_box(ui, 80.0, frequency_field(&mut g.signal.hz).range(lowest..=highest));
                for (name, hz) in TONES {
                    if ui.button(name).on_hover_text(tr("A reference tone")).clicked() {
                        g.signal.hz = hz;
                    }
                }
            });
        }
        if shape.sized() {
            ui_kit::line(ui, pal, column, tr("Level"), |ui| {
                let hint = match kind {
                    Kind::TestGenerator => tr("Peak to peak. A 3.3 V square about 1.65 V comes from the pin itself: \
                                               fast, with sharp edges"),
                    Kind::Sound => tr("Of the loudest the program can play; the system's volume comes on top"),
                    _ => tr("Peak to peak, as the generator sets it into its load"),
                };
                ui_kit::value_box(ui, 80.0, level_field(&mut g.signal.level, kind)).on_hover_text(hint);
            });
        }
        if let Some(offsets) = kind.offsets()
            && shape != Shape::Floating
        {
            let name = if shape == Shape::Dc { tr("Voltage") } else { tr("Offset") };
            ui_kit::line(ui, pal, column, name, |ui| {
                let field = egui::DragValue::new(&mut g.signal.offset).speed(0.01).range(offsets).suffix(" V");
                let field = ui_kit::value_box(ui, 80.0, field);
                if shape != Shape::Dc {
                    field.on_hover_text(tr("The voltage in the middle of the signal"));
                }
            });
        }
        let s = &mut g.signal;
        if shape == Shape::Square {
            ui_kit::line(ui, pal, column, tr("Duty"), |ui| {
                let field = egui::DragValue::new(&mut s.duty).speed(0.2).range(0.1..=99.9).suffix(" %");
                ui_kit::value_box(ui, 80.0, field).on_hover_text(tr("The part of a period it is high"));
            });
        }
        if shape == Shape::Pulse {
            ui_kit::line(ui, pal, column, tr("Width"), |ui| seconds_box(ui, &mut s.width, 1e-6, "µs"));
            if kind.edges() {
                ui_kit::line(ui, pal, column, tr("Rise"), |ui| seconds_box(ui, &mut s.rise, 1e-9, "ns"));
                ui_kit::line(ui, pal, column, tr("Fall"), |ui| seconds_box(ui, &mut s.fall, 1e-9, "ns"));
            }
        }
        if g.both || kind == Kind::Sound {
            let s = &mut g.signal;
            if shape.periodic() {
                ui_kit::line(ui, pal, column, tr("Phase"), |ui| {
                    let field = egui::DragValue::new(&mut s.phase).speed(1.0).range(0.0..=360.0).suffix("°");
                    ui_kit::value_box(ui, 80.0, field).on_hover_text(tr("How far the second output is ahead"));
                });
            }
        }
        if kind.adds() && shape != Shape::Floating {
            ui_kit::line(ui, pal, column, tr("Added"), |ui| added(ui, pal, kind, &mut g.signal));
        }
        if kind.glides() && shape.sized() {
            ui_kit::line(ui, pal, column, tr("Glide"), |ui| {
                let field = egui::DragValue::new(&mut g.signal.glide).speed(0.05).range(0.0..=600.0).suffix(" s");
                ui_kit::value_box(ui, 80.0, field).on_hover_text(tr("The time a change of level takes"));
            });
        }
        ui_kit::line(ui, pal, column, tr("Preset"), |ui| self.preset_box(ui));
        ui_kit::toggle_row(ui, pal, on, tr("Output"));
        let weak = |ui: &mut Ui, text: &str| {
            ui.add(egui::Label::new(RichText::new(text).weak().small()).wrap());
        };
        let asked = &self.s.generator;
        if let Some(got) = self.generator.got
            && asked.signal.shape.periodic()
            && (got - asked.signal.hz).abs() > asked.signal.hz * 5e-4
        {
            weak(ui, &fill(tr("Puts out {}"), &[&fmt_si(got, "Hz")]));
        }
        if self.generator.on
            && asked.source == Kind::Sound
            && let Some(note) = outputs::resampled_note(&asked.port, asked.rate)
        {
            weak(ui, &note);
        }
        if !self.generator.note.is_empty() {
            weak(ui, &self.generator.note);
        }
    }

    /// One box for the presets: pick one, or type a name to keep the signal under it.
    fn preset_box(&mut self, ui: &mut Ui) {
        let presets = &self.s.generator_presets;
        let shown = presets.iter().find(|p| self.s.generator.signal == p.signal).map_or("—", |p| &p.name).to_string();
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
            self.s.generator.signal = p.signal;
        }
        if let Some(i) = gone {
            self.s.generator_presets.remove(i);
        }
    }

    /// Keep the signal under a name, in place of one that had it.
    pub(super) fn save_preset(&mut self, name: String) {
        let preset = Preset { name, signal: self.s.generator.signal };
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
        if outputs::source_rows(ui, pal, column, &mut g.source, &mut g.port, &mut g.rate) {
            // Another unit, and another usual middle.
            (g.signal.level, g.signal.offset) = (g.source.default_level(), g.source.default_offset());
        }
        if g.source != Kind::Sound {
            ui_kit::toggle_row(ui, pal, &mut g.both, tr("Same on CH2"))
                .on_hover_text(tr("The generator puts the same on its second output"));
        }
    }
}

/// A time typed in a unit of `unit` seconds.
fn seconds_box(ui: &mut Ui, seconds: &mut f64, unit: f64, name: &str) {
    let mut shown = *seconds / unit;
    let speed = (shown / 100.0).max(0.1);
    let field = egui::DragValue::new(&mut shown).speed(speed).range(1.0..=1e7).suffix(format!(" {name}"));
    if ui_kit::value_box(ui, 80.0, field).changed() {
        *seconds = shown * unit;
    }
}

/// What is added to the shape: a button that says what, and its popup.
fn added(ui: &mut Ui, pal: &theme::Palette, kind: Kind, s: &mut Signal) {
    let what: Vec<&str> = [(s.noise > 0.0, "Noise"), (s.hum > 0.0, "Hum"), (s.spike > 0.0, "Spikes")]
        .into_iter()
        .filter(|(on, _)| *on)
        .map(|(_, name)| tr(name))
        .collect();
    let shown = if what.is_empty() { tr("Nothing").to_string() } else { what.join(", ") };
    let button = ui.button(shown).on_hover_text(tr("Noise, mains hum and spikes on top of the shape"));
    ui_kit::popup(&button, |ui| {
        ui.set_max_width(280.0);
        let column = ui_kit::column(ui, &[tr("Noise"), tr("Hum"), tr("Hum frequency"), tr("Spikes"), tr("Every")]);
        let level = |ui: &mut Ui, value: &mut f64| {
            let (unit, range) = kind.level();
            let speed = range.end() / 400.0;
            let field = egui::DragValue::new(value).speed(speed).range(0.0..=*range.end());
            let unit = if unit == "Vpp" { "V" } else { "%" };
            ui_kit::value_box(ui, 80.0, field.suffix(format!(" {unit}")));
        };
        ui_kit::line(ui, pal, column, tr("Noise"), |ui| level(ui, &mut s.noise));
        ui_kit::line(ui, pal, column, tr("Hum"), |ui| level(ui, &mut s.hum));
        ui_kit::line(ui, pal, column, tr("Hum frequency"), |ui| {
            let field = egui::DragValue::new(&mut s.hum_hz).range(1.0..=1000.0).suffix(" Hz");
            ui_kit::value_box(ui, 80.0, field);
        });
        ui_kit::line(ui, pal, column, tr("Spikes"), |ui| level(ui, &mut s.spike));
        ui_kit::line(ui, pal, column, tr("Every"), |ui| {
            let field = egui::DragValue::new(&mut s.every).speed(0.01).range(0.001..=60.0).suffix(" s");
            ui_kit::value_box(ui, 80.0, field);
        });
    });
}
