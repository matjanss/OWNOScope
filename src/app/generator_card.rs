//! The signal generator card, under the trigger's: a signal set by hand, on any of the
//! sources a sweep can use. Its output is never on at the start, and goes off when the
//! settings panel is hidden, the source is changed or the program ends.

use super::controls::fold_head;
use super::outputs::{self, Command, Device, Program, User, frequency_field, level_field};
use super::tool_window::{contents, tool_window};
use super::*;
use crate::lang::{fill, tr};
use crate::stimulus::{self, Burst, BurstKind, Kind, MOST_STEPS, ModKind, Modulation, Shape, Signal, Step, Wave};
use ownoscope_instruments::generators::pattern::{self, Fault, Pattern, Protocol};

/// Most presets kept.
const MOST_PRESETS: usize = 32;
/// The reference tones: 1 kHz and concert pitch A.
const TONES: [(&str, f64); 2] = [("1 kHz", 1000.0), ("A440", 440.0)];

/// What is done with the shape.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub(super) enum Mode {
    #[default]
    Steady,
    Modulated,
    Burst,
    Sequence,
    /// A digital pattern.
    Pattern,
}

impl Mode {
    pub const ALL: [Mode; 5] = [Mode::Steady, Mode::Modulated, Mode::Burst, Mode::Sequence, Mode::Pattern];

    pub fn label(self) -> &'static str {
        match self {
            Mode::Steady => "Steady",
            Mode::Modulated => "Modulated",
            Mode::Burst => "Burst",
            Mode::Sequence => "Sequence",
            Mode::Pattern => "Pattern",
        }
    }
}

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
    pub mode: Mode,
    /// Used in `Mode::Burst` and `Mode::Modulated`; `signal`'s own stay empty.
    pub burst: Burst,
    pub modulation: Modulation,
    /// Used in `Mode::Sequence`.
    pub sequence: Sequence,
    /// Used in `Mode::Pattern`, with its bytes as typed.
    pub pattern: Pattern,
    pub pattern_hex: String,
    /// The file the wave of `Shape::Arbitrary` is from.
    pub wave_file: String,
    /// The wave read from it, and why not.
    #[serde(skip)]
    pub wave: Option<std::sync::Arc<Wave>>,
    #[serde(skip)]
    pub wave_note: String,
}

/// The steps of a sequence and how they are gone through.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Sequence {
    pub steps: Vec<Step>,
    pub repeat: bool,
    /// The generator keeps the time, not this program.
    pub by_generator: bool,
}

impl Default for Sequence {
    fn default() -> Self {
        let step = |hz| Step { hz, level: Kind::default().default_level(), dwell: 1.0 };
        Sequence { steps: vec![step(200.0), step(1000.0), step(5000.0)], repeat: true, by_generator: false }
    }
}

/// The shortest step, and the longest.
fn dwells(by_generator: bool) -> std::ops::RangeInclusive<f64> {
    (if by_generator { 1e-3 } else { 0.1 })..=600.0
}

impl Default for GeneratorSetup {
    fn default() -> Self {
        let source = Kind::default();
        let signal = Signal { level: source.default_level(), offset: source.default_offset(), ..Signal::default() };
        GeneratorSetup {
            source,
            port: String::new(),
            rate: stimulus::SOUND_RATE,
            signal,
            both: false,
            mode: Mode::default(),
            burst: Burst::default(),
            modulation: Modulation::default(),
            sequence: Sequence::default(),
            pattern: Pattern::default(),
            pattern_hex: pattern::hex(&Pattern::default().data),
            wave_file: String::new(),
            wave: None,
            wave_note: String::new(),
        }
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
        let b = &mut self.burst;
        b.cycles = b.cycles.clamp(1, 1_000_000);
        keep(&mut b.width, (10e-6, 60.0), Burst::default().width);
        keep(&mut b.period, (100e-6, 60.0), Burst::default().period);
        (s.burst, s.modulation) = (None, None);
        let m = &mut self.modulation;
        let fallback = Modulation::default();
        keep(&mut m.rate, (0.05, 10e3), fallback.rate);
        keep(&mut m.depth, (0.0, 100.0), fallback.depth);
        keep(&mut m.shift, (0.0, 360.0), fallback.shift);
        let shaped = self.composed();
        let needs_period = shaped.modulation.is_some() || shaped.burst.is_some_and(|b| b.kind != BurstKind::Edge);
        if needs_period && !self.signal.shape.periodic() {
            self.signal.shape = Shape::default();
        }
        // Last: how fast it goes depends on the rest.
        let range = kind.range(&self.composed(), self.rate);
        keep(&mut self.signal.hz, range, 1000.0);
        // What goes around or beside the frequency stays within the range too.
        let hz = self.signal.hz;
        let m = &mut self.modulation;
        keep(&mut m.other, range, fallback.other);
        keep(&mut m.deviation, (0.0, (hz - range.0).min(range.1 - hz).max(0.0)), 0.0);
        self.sanitize_steps();
    }

    fn sanitize_steps(&mut self) {
        let sequencing = self.mode == Mode::Sequence && self.source.modes();
        if sequencing && !self.signal.shape.periodic() {
            self.signal.shape = Shape::default();
        }
        let steps = &mut self.sequence.steps;
        steps.truncate(MOST_STEPS);
        if steps.is_empty() {
            steps.push(Step { level: self.source.default_level(), ..Step::default() });
        }
        let dwell = dwells(self.sequence.by_generator);
        for i in 0..self.sequence.steps.len() {
            let mut step = self.sequence.steps[i];
            let (_, levels) = self.source.level();
            step.level = step.level.clamp(*levels.start(), *levels.end());
            let (low, high) = self.step_range(step.level);
            step.hz = step.hz.clamp(low, high);
            step.dwell = step.dwell.clamp(*dwell.start(), *dwell.end());
            self.sequence.steps[i] = step;
        }
    }

    /// The frequencies a step of this level can have.
    fn step_range(&self, level: f64) -> (f64, f64) {
        // Timed by the test generator, every step comes out of its converter.
        if self.sequence.by_generator && self.source == Kind::TestGenerator {
            return (0.05, 50e3);
        }
        self.source.range(&Signal { level, ..self.composed() }, self.rate)
    }

    /// What the source is to be asked to do.
    fn command(&self) -> Command {
        let signal = self.wanted();
        if self.mode == Mode::Pattern && self.source.modes() {
            return match self.pattern_ready() {
                Ok(pattern) => Command::Pattern(signal, pattern),
                Err(_) => Command::Off,
            };
        }
        if signal.shape == Shape::Arbitrary {
            return match &self.wave {
                Some(wave) => Command::Play(signal, wave.clone()),
                None => Command::Off,
            };
        }
        if self.mode != Mode::Sequence || !self.source.modes() {
            return Command::Set(signal);
        }
        let Sequence { ref steps, repeat, by_generator } = self.sequence;
        Command::Run(Program { signal, steps: steps.clone(), repeat, by_generator })
    }

    /// The signal with what the mode does to it.
    fn composed(&self) -> Signal {
        let burst = (self.mode == Mode::Burst && self.source.modes()).then_some(self.burst);
        let modulation = (self.mode == Mode::Modulated && self.source.modes()).then_some(self.modulation);
        Signal { burst, modulation, ..self.signal }
    }

    /// The burst, where one is put out.
    fn bursting(&self) -> Option<Burst> {
        self.composed().burst
    }

    /// Take over a signal and what is done to it.
    fn take(&mut self, signal: Signal) {
        self.signal = Signal { burst: None, modulation: None, ..signal };
        self.mode = match (signal.burst, signal.modulation) {
            (Some(_), _) => Mode::Burst,
            (None, Some(_)) => Mode::Modulated,
            (None, None) => Mode::Steady,
        };
        if let Some(modulation) = signal.modulation {
            self.modulation = modulation;
        }
        if let Some(burst) = signal.burst {
            self.burst = burst;
        }
    }

    /// The pattern with its bytes read, or what is wrong with it.
    pub fn pattern_ready(&self) -> Result<Pattern, String> {
        let mut pattern = self.pattern.clone();
        pattern.data = pattern::parse_hex(&self.pattern_hex)?;
        pattern.check()?;
        if self.source == Kind::Sound && !pattern.for_sound() {
            return Err(fill(tr("The sound output cannot play {}"), &[&pattern.protocol.label()]));
        }
        Ok(pattern)
    }

    /// Read the wave from the file named, and play it once a second if it is the
    /// shape's first time.
    fn load_wave(&mut self) {
        match stimulus::wave_from_file(std::path::Path::new(&self.wave_file)) {
            Ok(wave) => {
                self.signal.hz = (1.0 / wave.seconds()).clamp(0.05, 1e6);
                self.wave = Some(std::sync::Arc::new(wave));
                self.wave_note.clear();
            }
            Err(e) => (self.wave, self.wave_note) = (None, e),
        }
    }

    /// Whether there is a second output for the phase to matter.
    fn two(&self) -> bool {
        self.both || self.source == Kind::Sound
    }

    /// The signal without what the source has not got.
    fn wanted(&self) -> Signal {
        let (kind, mut s) = (self.source, self.composed());
        if !kind.adds() {
            (s.noise, s.hum, s.spike) = (0.0, 0.0, 0.0);
        }
        if !kind.glides() || s.burst.is_some() || s.modulation.is_some() || self.mode == Mode::Sequence {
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

    pub(super) fn device(&self) -> Device {
        Device { kind: self.source, port: self.port.clone(), rate: self.rate }
    }

    /// Which source, where, and its sample rate: what every window shares.
    pub(super) fn chosen(&self) -> Chosen {
        Chosen { kind: self.source, port: self.port.clone(), rate: self.rate }
    }

    /// Take another window's choice of source. Another kind has another unit and another
    /// usual middle.
    pub(super) fn choose(&mut self, c: Chosen) {
        if c.kind != self.source {
            (self.signal.level, self.signal.offset) = (c.kind.default_level(), c.kind.default_offset());
        }
        (self.source, self.port, self.rate) = (c.kind, c.port, c.rate);
    }

    fn second(&self) -> bool {
        self.both && self.source != Kind::Sound
    }
}

/// The program's one generator, as the windows that do not own it change it.
#[derive(Clone, PartialEq, Debug)]
pub(super) struct Chosen {
    pub kind: Kind,
    pub port: String,
    pub rate: u32,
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
    /// How often it was fired since it was last set.
    fired: u32,
    /// The step of a sequence the program is at.
    step: Option<usize>,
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
        self.take_generator(User::Card, tr("the signal generator card"));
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
        if self.generator.sent.as_ref() != Some(&wanted) {
            self.outputs.send(User::Card, wanted.clone());
            self.generator.sent = Some(wanted);
            self.generator.fired = 0;
            self.generator.step = None;
        }
        let device_key = self.s.generator.device().cal_key();
        while let Some(answer) = self.outputs.answer(User::Card) {
            match answer {
                Ok(reply) => {
                    self.generator.got = Some(reply.hz);
                    self.generator.step = reply.step.or(self.generator.step);
                }
                Err(e) => {
                    crate::source_cal::mark_lost(&device_key);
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
                fold_head(ui, pal, &mut folded, mark, tr("Signal generator"), None);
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
            tr("File"),
            tr("Protocol"),
            tr("Baud"),
            tr("Format"),
            tr("Address"),
            tr("SPI mode"),
            tr("Rest"),
            tr("Count"),
            tr("Bytes"),
            tr("Fault"),
            tr("Every"),
            tr("Calibration"),
        ];
        let more = [tr("Rise"), tr("Fall"), tr("Phase"), tr("Glide"), tr("Preset")];
        let burst_names = [tr("Mode"), tr("Burst"), tr("Cycles"), tr("Open"), tr("Every")];
        let mod_names = [tr("Type"), tr("Rate"), tr("Depth"), tr("Deviation"), tr("Other"), tr("Shift")];
        let step_names = [tr("Steps"), tr("Timed by")];
        let column =
            ui_kit::column(ui, &[&names[..], &more[..], &burst_names[..], &mod_names[..], &step_names[..]].concat());
        let g = &mut self.s.generator;
        let kind = g.source;
        let shape = g.signal.shape;
        let bursting = g.bursting().map(|b| b.kind);
        // A single edge has no shape of its own.
        let edge = bursting == Some(BurstKind::Edge);
        let modulated = g.composed().modulation.is_some();
        // The steps give their own frequencies and levels.
        let stepped = g.mode == Mode::Sequence && kind.modes();
        let patterned = g.mode == Mode::Pattern && kind.modes();
        if patterned {
            pattern_rows(ui, pal, column, g);
        }
        if !edge && !patterned {
            let shapes: Vec<Shape> = kind
                .shapes()
                .iter()
                .copied()
                .filter(|s| (bursting.is_none() && !modulated && !stepped) || s.periodic())
                .collect();
            ui_kit::line(ui, pal, column, tr("Shape"), |ui| {
                let width = ui.available_width().min(170.0);
                ui_kit::pick(ui, "generator shape", width, &mut g.signal.shape, &shapes, |s| tr(s.label()).into());
            });
        }
        if shape == Shape::Arbitrary && !patterned {
            if g.wave.is_none() && g.wave_note.is_empty() && !g.wave_file.is_empty() {
                g.load_wave();
            }
            ui_kit::line(ui, pal, column, tr("File"), |ui| {
                let name = std::path::Path::new(&g.wave_file).file_name().map(|n| n.to_string_lossy().into_owned());
                let shown = name.unwrap_or_else(|| tr("Choose…").into());
                let hint = tr(
                    "A sound file (WAV), an .oszi file or a capture (CSV): its first channel, all of it, is played over and over",
                );
                if ui.button(shown).on_hover_text(hint).clicked()
                    && let Some(path) = rfd::FileDialog::new().add_filter("Signal", &["wav", "oszi", "csv"]).pick_file()
                {
                    g.wave_file = path.to_string_lossy().into_owned();
                    g.load_wave();
                }
            });
            if let Some(wave) = &g.wave {
                let text = fill(tr("{} samples, {} long"), &[&wave.samples.len(), &fmt_si(wave.seconds(), "s")]);
                ui.add(egui::Label::new(RichText::new(text).weak().small()).wrap());
            } else if !g.wave_note.is_empty() {
                ui.add(egui::Label::new(RichText::new(&g.wave_note).weak().small()).wrap());
            }
        }
        if shape.periodic() && !edge && !stepped && !patterned {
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
        if ((shape.sized() || edge) && !stepped && !patterned) || (patterned && kind == Kind::Sound) {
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
            && !patterned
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
        if shape == Shape::Square && !edge && !patterned {
            ui_kit::line(ui, pal, column, tr("Duty"), |ui| {
                let field = egui::DragValue::new(&mut s.duty).speed(0.2).range(0.1..=99.9).suffix(" %");
                ui_kit::value_box(ui, 80.0, field).on_hover_text(tr("The part of a period it is high"));
            });
        }
        if shape == Shape::Pulse && !edge && !patterned {
            ui_kit::line(ui, pal, column, tr("Width"), |ui| seconds_box(ui, &mut s.width, 1e-6, "µs"));
            if kind.edges() {
                ui_kit::line(ui, pal, column, tr("Rise"), |ui| seconds_box(ui, &mut s.rise, 1e-9, "ns"));
                ui_kit::line(ui, pal, column, tr("Fall"), |ui| seconds_box(ui, &mut s.fall, 1e-9, "ns"));
            }
        }
        if g.both || kind == Kind::Sound {
            let s = &mut g.signal;
            if shape.periodic() && !edge && !patterned {
                ui_kit::line(ui, pal, column, tr("Phase"), |ui| {
                    let field = egui::DragValue::new(&mut s.phase).speed(1.0).range(0.0..=360.0).suffix("°");
                    ui_kit::value_box(ui, 80.0, field).on_hover_text(tr("How far the second output is ahead"));
                });
            }
        }
        if kind.adds() && shape != Shape::Floating && !patterned {
            ui_kit::line(ui, pal, column, tr("Added"), |ui| added(ui, pal, kind, &mut g.signal));
        }
        if kind.glides() && shape.sized() && bursting.is_none() && !modulated && !stepped && !patterned {
            ui_kit::line(ui, pal, column, tr("Glide"), |ui| {
                let field = egui::DragValue::new(&mut g.signal.glide).speed(0.05).range(0.0..=600.0).suffix(" s");
                ui_kit::value_box(ui, 80.0, field).on_hover_text(tr("The time a change of level takes"));
            });
        }
        let mut edit = false;
        if kind.modes() {
            mode_rows(ui, pal, column, g);
            if g.mode == Mode::Sequence {
                sequence_rows(ui, pal, column, &mut g.sequence, &mut edit);
            }
        }
        self.open.sequence |= edit;
        ui_kit::line(ui, pal, column, tr("Preset"), |ui| self.preset_box(ui));
        ui_kit::toggle_row(ui, pal, on, tr("Output"));
        self.fire_button(ui);
        self.calibration_rows(ui, column);
        let weak = |ui: &mut Ui, text: &str| {
            ui.add(egui::Label::new(RichText::new(text).weak().small()).wrap());
        };
        let asked = &self.s.generator;
        if let Some(at) = self.generator.step.filter(|_| self.generator.on) {
            weak(ui, &fill(tr("Step {} of {}"), &[&(at + 1), &asked.sequence.steps.len()]));
        }
        if let Some(got) = self.generator.got
            && asked.mode != Mode::Sequence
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

    /// The window the steps are edited in.
    pub(super) fn sequence_window(&mut self, ctx: &egui::Context) {
        if !self.open.sequence {
            return;
        }
        tool_window("Sequence").default_pos([420.0, 110.0]).default_size([400.0, 320.0]).show(
            self,
            ctx,
            |app| &mut app.open.sequence,
            Self::sequence_body,
        );
    }

    fn sequence_body(&mut self, ui: &mut Ui) {
        let pal = self.ui_pal();
        let now = self.generator.step.filter(|_| self.generator.on);
        contents(ui, |ui| {
            let g = &mut self.s.generator;
            if g.mode != Mode::Sequence || !g.source.modes() {
                ui.label(RichText::new(tr("The card's Mode is not Sequence: these steps are not put out.")).weak());
            }
            let kind = g.source;
            let dwell = dwells(g.sequence.by_generator);
            let ranges: Vec<_> = g.sequence.steps.iter().map(|p| g.step_range(p.level)).collect();
            let count = g.sequence.steps.len();
            let mut gone = None;
            ui_kit::group(ui, pal, |ui| {
                egui::Grid::new("sequence steps").num_columns(5).spacing([10.0, 4.0]).show(ui, |ui| {
                    for name in ["#", tr("Frequency"), tr("Level"), tr("Dwell")] {
                        ui_kit::name(ui, pal, name);
                    }
                    ui.end_row();
                    for (i, step) in g.sequence.steps.iter_mut().enumerate() {
                        let number = RichText::new(format!("{}", i + 1));
                        ui.label(if now == Some(i) { number.color(pal.accent).strong() } else { number });
                        let (low, high) = ranges[i];
                        ui_kit::value_box(ui, 90.0, frequency_field(&mut step.hz).range(low..=high));
                        ui_kit::value_box(ui, 80.0, level_field(&mut step.level, kind));
                        let field = egui::DragValue::new(&mut step.dwell).speed(0.01).range(dwell.clone()).suffix(" s");
                        ui_kit::value_box(ui, 70.0, field);
                        if ui.add_enabled(count > 1, egui::Button::new("×")).on_hover_text(tr("Remove")).clicked() {
                            gone = Some(i);
                        }
                        ui.end_row();
                    }
                });
            });
            if let Some(i) = gone {
                g.sequence.steps.remove(i);
            }
            if ui.add_enabled(count < MOST_STEPS, egui::Button::new(tr("Add step"))).clicked() {
                let next = g.sequence.steps.last().copied().unwrap_or_default();
                g.sequence.steps.push(next);
            }
        });
        self.s.generator.sanitize();
    }

    /// Under the output switch, where a burst or an edge waits for it.
    fn fire_button(&mut self, ui: &mut Ui) {
        let Some(burst) = self.s.generator.bursting().filter(|b| b.waits()) else { return };
        let word = match burst.kind {
            BurstKind::Edge if self.generator.fired.is_multiple_of(2) => tr("Rising edge"),
            BurstKind::Edge => tr("Falling edge"),
            _ => tr("Fire"),
        };
        if ui.add_enabled(self.generator.on, egui::Button::new(word)).clicked() {
            self.outputs.send(User::Card, Command::Fire);
            self.generator.fired += 1;
        }
    }

    /// One box for the presets: pick one, or type a name to keep the signal under it.
    fn preset_box(&mut self, ui: &mut Ui) {
        let presets = &self.s.generator_presets;
        let composed = self.s.generator.composed();
        let shown = presets.iter().find(|p| composed == p.signal).map_or("—", |p| &p.name).to_string();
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
            let signal = p.signal;
            self.s.generator.take(signal);
        }
        if let Some(i) = gone {
            self.s.generator_presets.remove(i);
        }
    }

    /// Keep the signal under a name, in place of one that had it.
    pub(super) fn save_preset(&mut self, name: String) {
        let preset = Preset { name, signal: self.s.generator.composed() };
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

/// The mode, and what belongs to it.
fn mode_rows(ui: &mut Ui, pal: &theme::Palette, column: f32, g: &mut GeneratorSetup) {
    ui_kit::line(ui, pal, column, tr("Mode"), |ui| {
        let width = ui.available_width().min(170.0);
        ui_kit::pick(ui, "generator mode", width, &mut g.mode, &Mode::ALL, |m| tr(m.label()).into());
    });
    if g.mode == Mode::Modulated {
        modulation_rows(ui, pal, column, &mut g.modulation);
    }
    if g.mode == Mode::Burst {
        let b = &mut g.burst;
        ui_kit::line(ui, pal, column, tr("Burst"), |ui| {
            let width = ui.available_width().min(170.0);
            ui_kit::pick(ui, "generator burst", width, &mut b.kind, &BurstKind::ALL, |k| tr(k.label()).into());
        });
        match b.kind {
            BurstKind::Cycles => ui_kit::line(ui, pal, column, tr("Cycles"), |ui| {
                let field = egui::DragValue::new(&mut b.cycles).speed(0.1).range(1..=1_000_000);
                ui_kit::value_box(ui, 80.0, field).on_hover_text(tr("Periods of the signal in one burst"));
            }),
            BurstKind::Gate => ui_kit::line(ui, pal, column, tr("Open"), |ui| {
                seconds_box(ui, &mut b.width, 1e-3, "ms");
            }),
            BurstKind::Edge => {}
        }
        if b.kind != BurstKind::Edge {
            if !b.once {
                ui_kit::line(ui, pal, column, tr("Every"), |ui| seconds_box(ui, &mut b.period, 1e-3, "ms"));
            }
            ui_kit::toggle_row(ui, pal, &mut b.once, tr("Only when fired"));
        }
    }
}

/// The rows of a digital pattern.
fn pattern_rows(ui: &mut Ui, pal: &theme::Palette, column: f32, g: &mut GeneratorSetup) {
    let sound = g.source == Kind::Sound;
    let protocols: &[Protocol] = if sound { &Protocol::SOUND } else { &Protocol::ALL };
    let p = &mut g.pattern;
    ui_kit::line(ui, pal, column, tr("Protocol"), |ui| {
        let width = ui.available_width().min(170.0);
        ui_kit::pick(ui, "generator protocol", width, &mut p.protocol, protocols, |v| v.label().into());
    });
    let protocol = p.protocol;
    if protocol != Protocol::Pulse {
        let name = match protocol {
            Protocol::Uart | Protocol::Lin => tr("Baud"),
            _ => tr("Rate"),
        };
        ui_kit::line(ui, pal, column, name, |ui| {
            let field = egui::DragValue::new(&mut p.rate).speed(10.0).range(50.0..=2e6).suffix(" Hz");
            ui_kit::value_box(ui, 80.0, field).on_hover_text(tr("Bits a second"));
        });
    }
    if protocol == Protocol::Uart {
        ui_kit::line(ui, pal, column, tr("Format"), |ui| {
            ui.add(egui::TextEdit::singleline(&mut p.format).desired_width(60.0))
                .on_hover_text(tr("Data bits, parity (N, E, O) and stop bits, such as 8N1"));
        });
    }
    if matches!(protocol, Protocol::I2c | Protocol::Can | Protocol::Lin) {
        ui_kit::line(ui, pal, column, tr("Address"), |ui| {
            let field = egui::DragValue::new(&mut p.address).range(0..=0x1fff_ffff).hexadecimal(2, false, true);
            ui_kit::value_box(ui, 80.0, field);
        });
    }
    if protocol == Protocol::I2c {
        ui_kit::toggle_row(ui, pal, &mut p.read, tr("Read"));
    }
    if protocol == Protocol::Spi {
        ui_kit::line(ui, pal, column, tr("SPI mode"), |ui| {
            let field = egui::DragValue::new(&mut p.mode).range(0..=3);
            ui_kit::value_box(ui, 80.0, field).on_hover_text(tr("Clock polarity and phase, 0 to 3"));
        });
    }
    if protocol == Protocol::Pulse {
        ui_kit::line(ui, pal, column, tr("Width"), |ui| seconds_box(ui, &mut p.width, 1e-6, "µs"));
        ui_kit::line(ui, pal, column, tr("Rest"), |ui| seconds_box(ui, &mut p.gap, 1e-6, "µs"));
        ui_kit::line(ui, pal, column, tr("Count"), |ui| {
            ui_kit::value_box(ui, 80.0, egui::DragValue::new(&mut p.count).range(1..=100));
        });
    }
    if protocol.has_data() {
        ui_kit::line(ui, pal, column, tr("Bytes"), |ui| {
            ui.add(egui::TextEdit::singleline(&mut g.pattern_hex).desired_width(ui.available_width().min(170.0)))
                .on_hover_text(tr("Hexadecimal bytes, such as 48 65 6c 6c 6f"));
        });
    }
    let p = &mut g.pattern;
    let faults = protocol.faults();
    if !faults.is_empty() {
        let mut all = vec![Fault::None];
        all.extend(faults);
        ui_kit::line(ui, pal, column, tr("Fault"), |ui| {
            let width = ui.available_width().min(170.0);
            ui_kit::pick(ui, "generator fault", width, &mut p.fault, &all, |f| tr(f.label()).into());
        });
    }
    if !faults.contains(&p.fault) {
        p.fault = Fault::None;
    }
    ui_kit::line(ui, pal, column, tr("Every"), |ui| seconds_box(ui, &mut p.period, 1e-3, "ms"));
    if let Err(why) = g.pattern_ready() {
        ui.add(egui::Label::new(RichText::new(why).weak().small()).wrap());
    }
}

fn modulation_rows(ui: &mut Ui, pal: &theme::Palette, column: f32, m: &mut Modulation) {
    ui_kit::line(ui, pal, column, tr("Type"), |ui| {
        let width = ui.available_width().min(170.0);
        ui_kit::pick(ui, "generator modulation", width, &mut m.kind, &ModKind::ALL, |k| tr(k.label()).into());
    });
    let hertz = |ui: &mut Ui, value: &mut f64, range: std::ops::RangeInclusive<f64>| {
        ui_kit::value_box(ui, 80.0, frequency_field(value).range(range))
    };
    ui_kit::line(ui, pal, column, tr("Rate"), |ui| {
        hertz(ui, &mut m.rate, 0.05..=10e3).on_hover_text(tr("Times a second the modulation goes round"));
    });
    let number = |ui: &mut Ui, value: &mut f64, most: f64, unit: &str| {
        let field = egui::DragValue::new(value).speed(0.5).range(0.0..=most).suffix(unit);
        ui_kit::value_box(ui, 80.0, field);
    };
    match m.kind {
        ModKind::Am => ui_kit::line(ui, pal, column, tr("Depth"), |ui| number(ui, &mut m.depth, 100.0, " %")),
        ModKind::Fm => ui_kit::line(ui, pal, column, tr("Deviation"), |ui| {
            hertz(ui, &mut m.deviation, 0.0..=crate::sweep::HIGHEST_HZ);
        }),
        ModKind::Fsk => ui_kit::line(ui, pal, column, tr("Other"), |ui| {
            hertz(ui, &mut m.other, 0.05..=crate::sweep::HIGHEST_HZ).on_hover_text(tr("The frequency it switches to"));
        }),
        ModKind::Psk => ui_kit::line(ui, pal, column, tr("Shift"), |ui| number(ui, &mut m.shift, 360.0, "°")),
        ModKind::Ask => {}
    }
}

fn sequence_rows(ui: &mut Ui, pal: &theme::Palette, column: f32, q: &mut Sequence, edit: &mut bool) {
    ui_kit::line(ui, pal, column, tr("Steps"), |ui| {
        let text = fill(tr("{} steps · Edit…"), &[&q.steps.len()]);
        *edit = ui.button(text).on_hover_text(tr("The frequency, level and time of each step")).clicked();
    });
    ui_kit::line(ui, pal, column, tr("Timed by"), |ui| {
        let width = ui.available_width().min(170.0);
        let name = |by: &bool| if *by { tr("Generator") } else { tr("This program") };
        ui_kit::pick(ui, "sequence timing", width, &mut q.by_generator, &[false, true], |b| name(b).into())
            .on_hover_text(tr("The generator keeps exact time, down to 1 ms; this program takes 0.1 s at least"));
    });
    ui_kit::toggle_row(ui, pal, &mut q.repeat, tr("Repeat"));
}

/// A time typed in a unit of `unit` seconds.
fn seconds_box(ui: &mut Ui, seconds: &mut f64, unit: f64, name: &str) {
    let mut shown = *seconds / unit;
    let speed = (shown / 100.0).max(0.1);
    let field = egui::DragValue::new(&mut shown).speed(speed).range(0.01..=1e7).suffix(format!(" {name}"));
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
