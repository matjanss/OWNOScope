//! Audio tests: one window with a tab for each test. The Impedance tab sweeps a source
//! through a reference resistor in series with a loudspeaker driver (or anything else),
//! shows its impedance over frequency and fits the Thiele-Small parameters. Sweeping is
//! the Bode plot's machinery (`bode_window.rs`), with this window as the owner.

use super::bode_window::{BodeSetup, Chart, Owner, generator_rows, level_rows, popup_words};
use super::outputs::frequency_field;
use super::tool_window::contents;
use super::*;
use crate::bode::{self, Point};
use crate::impedance::{self, Impedance};
use crate::lang::{fill, tr};
use crate::ts_params;

/// The tests, one tab each. Others come as tabs of this window.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub(super) enum Tab {
    #[default]
    Impedance,
    /// An exponential sine sweep: response and distortion (`ess_tab.rs`).
    Sweep,
    /// Two-tone tests, multitone and noise of a chosen crest factor (`tones_tab.rs`).
    Multitone,
}

/// What the driver is loaded with for the second measurement, which gives Vas.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub(super) enum Loading {
    /// Mounted in a sealed box of known volume.
    #[default]
    Box,
    /// A known mass fixed to the cone.
    Mass,
}

/// Which of the two measurements.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) enum Slot {
    #[default]
    Free,
    Loaded,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct AudioSetup {
    pub tab: Tab,
    /// The sweep: the source, its range and level, and which channels are which (the
    /// first is the source's side of the resistor, the second the device).
    pub sweep: BodeSetup,
    /// The reference resistor, ohms.
    pub rref: f64,
    pub loading: Loading,
    pub box_litres: f64,
    pub added_grams: f64,
    /// The cone's effective diameter, centimetres, for Vas from a mass.
    pub diameter_cm: f64,
    /// The Sweep tab: what is swept, and which sound output plays it.
    pub ess: crate::ess_run::Setup,
    /// The source the program had before the sound input was chosen here, to go back to.
    pub scope_source: SourcePref,
    /// The Multitone tab. Its `source` and `rate` are the program's generator, copied in
    /// by `follow`; its level is in the unit of that source.
    pub tones: crate::tones::Test,
}

impl Default for AudioSetup {
    fn default() -> Self {
        let sweep = BodeSetup { from: 10.0, to: 2000.0, per_decade: 30, sine: true, ..BodeSetup::default() };
        AudioSetup {
            tab: Tab::Impedance,
            sweep,
            rref: 10.0,
            loading: Loading::Box,
            box_litres: 20.0,
            added_grams: 10.0,
            diameter_cm: 16.0,
            ess: Default::default(),
            scope_source: SourcePref::Auto,
            tones: Default::default(),
        }
    }
}

impl AudioSetup {
    /// Take the program's generator, with the levels that were set for another kind
    /// put back to the usual.
    pub fn follow(&mut self, kind: crate::stimulus::Kind, port: &str, rate: u32) {
        self.sweep.follow(kind, port, rate);
        if self.tones.source != kind {
            self.tones.level = kind.default_level();
        }
        (self.tones.source, self.tones.rate) = (kind, rate);
        self.ess.rate = rate;
    }

    pub fn sanitize(&mut self) {
        self.sweep.sanitize();
        let fit = |v: f64, d: f64, max: f64| if v.is_finite() { v.clamp(0.001, max) } else { d };
        self.rref = fit(self.rref, 10.0, 1e6);
        self.box_litres = fit(self.box_litres, 20.0, 10_000.0);
        self.added_grams = fit(self.added_grams, 10.0, 10_000.0);
        self.diameter_cm = fit(self.diameter_cm, 16.0, 200.0);
        self.ess.sanitize();
        self.tones.sanitize();
    }
}

/// What the window holds between frames.
#[derive(Default)]
pub(super) struct AudioState {
    /// The sound input the core was last told to listen to.
    pub(super) sent_input: Option<crate::sound::Choice>,
    free: Vec<Point>,
    loaded: Vec<Point>,
    /// The one being swept, and the one shown.
    target: Slot,
    shown: Slot,
}

impl AudioState {
    fn slot(&self, slot: Slot) -> &[Point] {
        match slot {
            Slot::Free => &self.free,
            Slot::Loaded => &self.loaded,
        }
    }
}

impl OscApp {
    /// The points of one measurement (for the tests).
    #[cfg(test)]
    pub(super) fn audio_points(&self, slot: Slot) -> &[Point] {
        self.audio.slot(slot)
    }

    /// A sweep of this window has ended: keep its points.
    pub(super) fn audio_sweep_ended(&mut self, points: Vec<Point>) {
        match self.audio.target {
            Slot::Free => self.audio.free = points,
            Slot::Loaded => self.audio.loaded = points,
        }
    }

    /// For pictures: what the sweeps would read for a simulated driver (Re 6.4 Ω, Fs 45 Hz,
    /// Qms 4, Qes 0.5, Vas 60 l) in free air and in a 30 l box.
    pub(super) fn audio_demo(&mut self) {
        let (rref, re) = (self.s.audio.rref, 6.4);
        let reading = |hz: f64, fs: f64, qms: f64, qes: f64| {
            let x = qms * (hz / fs - fs / hz);
            let motional = re * qms / qes / (1.0 + x * x);
            let (zr, zi) =
                (re + motional, -re * qms / qes * x / (1.0 + x * x) + 2.0 * std::f64::consts::PI * hz * 0.4e-3);
            // The ratio the scope reads: Z / (Z + Rref).
            let (dr, di) = (zr + rref, zi);
            let d = dr * dr + di * di;
            let (hr, hi) = ((zr * dr + zi * di) / d, (zi * dr - zr * di) / d);
            Point { hz, gain_db: 20.0 * hr.hypot(hi).log10(), phase_deg: hi.atan2(hr).to_degrees(), coherence: None }
        };
        let k = (1.0 + 60.0f64 / 30.0).sqrt();
        let points = |fs: f64, qms: f64, qes: f64| {
            bode::frequencies(10.0, 2000.0, 30).into_iter().map(|hz| reading(hz, fs, qms, qes)).collect::<Vec<_>>()
        };
        self.audio.free = points(45.0, 4.0, 0.5);
        self.audio.loaded = points(45.0 * k, 4.0 * k, 0.5 * k);
        self.audio.shown = Slot::Free;
        self.s.audio.box_litres = 30.0;
        self.open.audio = true;
    }

    pub(super) fn audio_window(&mut self, ctx: &egui::Context) {
        if !self.open.audio {
            if self.bode.owner == Owner::Audio {
                self.stop_sweep(tr("Sweep stopped.").into());
            }
            self.stop_ess(tr("Sweep stopped.").into());
            return;
        }
        if self.bode.running.is_some() && self.bode.owner == Owner::Audio {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        tool_window("Audio tests").default_size([620.0, 700.0]).show(
            self,
            ctx,
            |app| &mut app.open.audio,
            Self::audio_body,
        );
    }

    fn audio_sweeping(&self) -> bool {
        self.bode.running.is_some() && self.bode.owner == Owner::Audio
    }

    /// Tell the core which sound input to listen to, when that changed.
    pub(super) fn follow_sound_input(&mut self) {
        self.s.sound_input.sanitize();
        if self.audio.sent_input.as_ref() != Some(&self.s.sound_input) {
            self.core().send(Command::SoundInput(self.s.sound_input.clone()));
            self.audio.sent_input = Some(self.s.sound_input.clone());
        }
    }

    /// What the tests record with: the scope, or the computer's sound input, which has a
    /// better converter at low frequencies. It is the program's source: the same as
    /// "Sound input" in Settings, whose device and rate are these.
    fn input_card(&mut self, ui: &mut Ui) {
        let pal = self.ui_pal();
        let busy = self.audio_sweeping() || self.ess_busy() || self.tones_busy();
        let mut sound = self.s.settings.source == SourcePref::Sound;
        let was = sound;
        ui_kit::group(ui, pal, |ui| {
            let column = ui_kit::column(ui, &[tr("Input"), tr("Device"), tr("Sample rate")]);
            ui.add_enabled_ui(!busy, |ui| {
                ui_kit::line(ui, pal, column, tr("Input"), |ui| {
                    ui_kit::segmented_hints(
                        ui,
                        pal,
                        &mut sound,
                        &[(false, RichText::new(tr("Scope"))), (true, RichText::new(tr("Sound card")))],
                        &[
                            tr("Record with the scope's inputs"),
                            tr("Record with the computer's sound input: left is CH1, right CH2"),
                        ],
                    );
                });
                if sound {
                    outputs::input_rows(ui, pal, column, &mut self.s.sound_input);
                }
            });
            if sound {
                let note =
                    tr("Left is CH1, right CH2. A sample at full scale reads as 1 V: levels are fractions of full \
                     scale, and 0 dBFS is 1 V. Feed it a line level, never a loudspeaker's output");
                ui.label(RichText::new(note).weak().small());
            }
        });
        if sound != was {
            if sound {
                if self.s.settings.source != SourcePref::Sound {
                    self.s.audio.scope_source = self.s.settings.source;
                }
                self.s.settings.source = SourcePref::Sound;
            } else {
                self.s.settings.source = self.s.audio.scope_source;
            }
        }
    }

    fn audio_body(&mut self, ui: &mut Ui) {
        let pal = self.ui_pal();
        let sweeping = self.audio_sweeping();
        contents(ui, |ui| {
            self.input_card(ui);
            let mut tab = self.s.audio.tab;
            ui.add_enabled_ui(!sweeping && !self.ess_busy(), |ui| {
                ui_kit::segmented(
                    ui,
                    pal,
                    &mut tab,
                    &[
                        (Tab::Impedance, RichText::new(tr("Impedance"))),
                        (Tab::Sweep, RichText::new(tr("Sweep"))),
                        (Tab::Multitone, RichText::new(tr("Multitone"))),
                    ],
                );
            });
            self.s.audio.tab = tab;
            match tab {
                Tab::Impedance => self.impedance_tab(ui),
                Tab::Sweep => self.sweep_tab(ui),
                Tab::Multitone => self.tones_tab(ui),
            }
        });
    }

    /// The points shown: the live sweep, or the measurement chosen.
    fn impedance_points(&self) -> Vec<Point> {
        if self.audio_sweeping() { self.bode.swept.clone() } else { self.audio.slot(self.audio.shown).to_vec() }
    }

    fn impedance_tab(&mut self, ui: &mut Ui) {
        let pal = self.ui_pal();
        let sweeping = self.audio_sweeping();
        let (colours, count) = (self.ui_colours(), self.st().channels());
        let external = self.st().limits.trigger.external;
        let mut setup = self.s.audio.clone();
        let mut shared = self.s.generator.chosen();
        let (mut start, mut stop, mut clear, mut save) = (None, false, false, false);
        let was = setup.sweep.pair;
        ui_kit::group(ui, pal, |ui| {
            egui::CollapsingHeader::new(tr("Setup")).default_open(self.audio.free.is_empty()).show(ui, |ui| {
                let column = ui_kit::column(ui, &popup_words());
                ui.add_enabled_ui(!sweeping, |ui| {
                    let labels = [tr("Source side"), tr("Device")];
                    decoding::pair_lines(ui, pal, colours, (column, count), labels, &mut setup.sweep.pair);
                    ui_kit::line(ui, pal, column, tr("Resistor"), |ui| {
                        let drag = egui::DragValue::new(&mut setup.rref).speed(0.1).suffix(" Ω");
                        ui_kit::value_box(ui, 80.0, drag).on_hover_text(tr(
                            "The reference resistor between the source and the device. Its size should be near the \
                         device's: about 10 Ω for a loudspeaker driver",
                        ));
                    });
                    generator_rows(ui, pal, column, &mut setup.sweep, &mut shared, external);
                    ui_kit::line(ui, pal, column, tr("From"), |ui| {
                        ui_kit::value_box(ui, 80.0, frequency_field(&mut setup.sweep.from));
                    });
                    ui_kit::line(ui, pal, column, tr("To"), |ui| {
                        ui_kit::value_box(ui, 80.0, frequency_field(&mut setup.sweep.to));
                    });
                    level_rows(ui, pal, column, &mut setup.sweep);
                    ui_kit::line(ui, pal, column, tr("Points per decade"), |ui| {
                        let drag = egui::DragValue::new(&mut setup.sweep.per_decade).speed(0.2).range(1..=100);
                        ui_kit::value_box(ui, 48.0, drag);
                    });
                    ui_kit::line(ui, pal, column, tr("Second measurement"), |ui| {
                        ui_kit::segmented(
                            ui,
                            pal,
                            &mut setup.loading,
                            &[
                                (Loading::Box, RichText::new(tr("In a box"))),
                                (Loading::Mass, RichText::new(tr("Added mass"))),
                            ],
                        );
                    });
                    match setup.loading {
                        Loading::Box => {
                            ui_kit::line(ui, pal, column, tr("Box volume"), |ui| {
                                let drag = egui::DragValue::new(&mut setup.box_litres).speed(0.1).suffix(" l");
                                ui_kit::value_box(ui, 80.0, drag);
                            });
                        }
                        Loading::Mass => {
                            ui_kit::line(ui, pal, column, tr("Added mass"), |ui| {
                                let drag = egui::DragValue::new(&mut setup.added_grams).speed(0.1).suffix(" g");
                                ui_kit::value_box(ui, 80.0, drag);
                            });
                            ui_kit::line(ui, pal, column, tr("Cone diameter"), |ui| {
                                let drag = egui::DragValue::new(&mut setup.diameter_cm).speed(0.1).suffix(" cm");
                                ui_kit::value_box(ui, 80.0, drag);
                            });
                        }
                    }
                });
            });
            let [a, b] = setup.sweep.pair.indices().map(|c| c + 1);
            ui.label(
                RichText::new(fill(
                    tr("CH{} measures the source's side of the resistor, CH{} the device across it."),
                    &[&a, &b],
                ))
                .weak()
                .small(),
            );
            ui.horizontal_wrapped(|ui| {
                if let Some(sweep) = self.bode.running.as_ref().filter(|_| sweeping) {
                    stop = ui.button(tr("■ Stop sweep")).clicked();
                    let (done, all) = sweep.progress();
                    ui.add(
                        egui::ProgressBar::new(done as f32 / all.max(1) as f32)
                            .desired_width(160.0)
                            .text(format!("{done} of {all}")),
                    );
                } else {
                    if ui.button(tr("▶ Free air")).on_hover_text(tr("Sweep the driver as it is")).clicked() {
                        start = Some(Slot::Free);
                    }
                    let free_there = ts_params::free_air(&self.impedance_of(Slot::Free)).is_some();
                    let loaded_button = ui
                        .add_enabled(free_there, egui::Button::new(tr("▶ Loaded")))
                        .on_hover_text(tr("Sweep it again in the box or with the mass, after a free-air sweep"));
                    if loaded_button.clicked() {
                        start = Some(Slot::Loaded);
                    }
                    clear = ui.button(tr("Clear")).clicked();
                }
            });
            if !self.bode.note.is_empty() && (sweeping || self.audio_note_is_ours()) {
                ui.label(&self.bode.note);
            }
        });
        let points = self.impedance_points();
        let curve = impedance::curve(&points, setup.rref);
        if !sweeping && !self.audio.free.is_empty() && !self.audio.loaded.is_empty() {
            let mut shown = self.audio.shown;
            ui_kit::segmented(
                ui,
                pal,
                &mut shown,
                &[(Slot::Free, RichText::new(tr("Free air"))), (Slot::Loaded, RichText::new(tr("Loaded")))],
            );
            self.audio.shown = shown;
        }
        if curve.is_empty() {
            ui.label(tr("No points yet."));
        }
        let free = ts_params::free_air(&self.impedance_of_setup(Slot::Free, setup.rref));
        let loaded = self.impedance_of_setup(Slot::Loaded, setup.rref);
        results_card(ui, pal, &setup, free.as_ref(), &loaded);
        self.impedance_charts(ui, &setup, &curve);
        ui.horizontal_wrapped(|ui| {
            save = ui.add_enabled(!curve.is_empty(), egui::Button::new(tr("Save CSV…"))).clicked();
            if ui.add_enabled(!curve.is_empty(), egui::Button::new(tr("Copy"))).clicked() {
                ui.ctx().copy_text(impedance::csv(&curve));
            }
        });
        setup.sanitize();
        self.s.generator.choose(shared);
        // What was measured is of other channels.
        if setup.sweep.pair != was {
            self.audio.free.clear();
            self.audio.loaded.clear();
        }
        self.s.audio = setup;
        if clear {
            self.audio.free.clear();
            self.audio.loaded.clear();
            self.bode.note.clear();
        }
        if let Some(slot) = start {
            self.audio.target = slot;
            self.audio.shown = slot;
            self.start_sweep_as(ui.ctx(), Owner::Audio);
        }
        if stop {
            self.stop_sweep(tr("Sweep stopped.").into());
        }
        if save {
            self.save_text(impedance::csv(&curve), "impedance.csv");
        }
    }

    /// The note belongs to whoever swept last; ours only while this window is the owner.
    fn audio_note_is_ours(&self) -> bool {
        self.bode.owner == Owner::Audio
    }

    fn impedance_of(&self, slot: Slot) -> Vec<Impedance> {
        self.impedance_of_setup(slot, self.s.audio.rref)
    }

    fn impedance_of_setup(&self, slot: Slot, rref: f64) -> Vec<Impedance> {
        impedance::curve(self.audio.slot(slot), rref)
    }

    fn impedance_charts(&mut self, ui: &mut Ui, setup: &AudioSetup, curve: &[Impedance]) {
        let pal = self.screen_pal();
        let colours = self.screen_colours();
        let height = ((ui.available_height() - 90.0) / 2.0).clamp(90.0, 1000.0);
        let size = vec2(ui.available_width(), height);
        let range = Some((setup.sweep.from, setup.sweep.to));
        let mags: Vec<(f64, f64)> = curve.iter().map(|z| (z.hz, z.magnitude)).collect();
        let phases: Vec<(f64, f64)> = curve.iter().map(|z| (z.hz, z.phase_deg)).collect();
        let magnitude = Chart {
            name: tr("Impedance"),
            unit: " Ω",
            steps: &[1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0],
            level: None,
            mark: None,
        };
        magnitude.draw(ui, pal, size, &mags, range, colours.ch(1));
        let phase = Chart {
            name: tr("Phase"),
            unit: "°",
            steps: &[5.0, 15.0, 45.0, 90.0, 180.0],
            level: Some(0.0),
            mark: None,
        };
        phase.draw(ui, pal, size, &phases, range, colours.ch(1));
    }
}

/// What the free-air curve gives, and Vas where there is a loaded one.
fn results_card(
    ui: &mut Ui,
    pal: &theme::Palette,
    setup: &AudioSetup,
    free: Option<&ts_params::FreeAir>,
    loaded: &[Impedance],
) {
    let none = "—".to_string();
    let show = |v: Option<f64>, unit: &str, digits: usize| match v {
        Some(v) => format!("{v:.digits$} {unit}"),
        None => none.clone(),
    };
    ui_kit::group(ui, pal, |ui| {
        let (mut vas, mut mms) = (None, None);
        if let Some(f) = free {
            match setup.loading {
                Loading::Box => vas = ts_params::vas_from_box(f, loaded, setup.box_litres),
                Loading::Mass => {
                    if let Some((v, m)) = ts_params::vas_from_mass(f, loaded, setup.added_grams, setup.diameter_cm) {
                        (vas, mms) = (Some(v), Some(m));
                    }
                }
            }
        }
        let rows = [
            ("Re", show(free.map(|f| f.re), "Ω", 2)),
            ("Fs", show(free.map(|f| f.fs), "Hz", 1)),
            ("Zmax", show(free.map(|f| f.zmax), "Ω", 1)),
            ("Qms", show(free.map(|f| f.qms), "", 2)),
            ("Qes", show(free.map(|f| f.qes), "", 2)),
            ("Qts", show(free.map(|f| f.qts), "", 2)),
            ("Vas", show(vas, "l", 1)),
            ("Mms", show(mms, "g", 1)),
        ];
        let rows = rows.into_iter().filter(|(n, _)| *n != "Mms" || setup.loading == Loading::Mass);
        ui.horizontal_wrapped(|ui| {
            for (name, value) in rows {
                ui.label(RichText::new(format!("{name} {value}")).monospace());
            }
        });
        if free.is_none() {
            ui.label(RichText::new(tr("Sweep the driver in free air for its parameters.")).weak().small());
        }
    });
}
