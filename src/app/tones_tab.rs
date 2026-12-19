//! The Multitone tab of the Audio tests window: the two-tone intermodulation tests, the
//! swept pair, a multitone and noise of a chosen crest factor, each played once by the
//! sound output and recorded sample by sample on one channel. The steps are the core's
//! (`ess_run::Run`, shared with the Sweep tab; the signals and their reading are
//! `tones.rs`); this file carries them out and draws the result.

use std::sync::mpsc::{self, Receiver, TryRecvError};

use super::bode_window::Chart;
use super::outputs::{Command as Out, Device, User};
use super::*;
use crate::acquisition::RecordState;
use crate::ess_run::{Outcome, Run, Step};
use crate::lang::{fill, tr};
use crate::tones::{Analysis, Kind as Test};

/// What the result is shown as.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) enum View {
    #[default]
    Spectrum,
    /// The multitone's tones, or the swept pair's products.
    Detail,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum Waiting {
    #[default]
    Nothing,
    Play,
    Fire,
}

/// What the tab holds between frames.
#[derive(Default)]
pub(super) struct TonesState {
    run: Option<Run>,
    waiting: Waiting,
    reading: Option<Receiver<Result<Outcome, String>>>,
    pub(super) result: Option<Analysis>,
    pub(super) note: String,
    pub(super) view: View,
    path: std::path::PathBuf,
}

fn temporary_file() -> std::path::PathBuf {
    std::env::temp_dir().join(format!("ownoscope-tones-{}.wav", std::process::id()))
}

impl OscApp {
    /// Whether a test is being played or read.
    pub(super) fn tones_busy(&self) -> bool {
        self.tones.run.is_some() || self.tones.reading.is_some()
    }

    pub(super) fn start_tones(&mut self, ctx: &egui::Context) {
        if self.ess_busy() {
            return;
        }
        let mut test = self.s.audio.tones;
        test.sanitize();
        self.s.audio.tones = test;
        let device = Device { kind: test.source, port: self.s.audio.tones_port.clone(), rate: test.rate };
        self.stop_sweep(tr("Sweep stopped: the audio tests started.").into());
        self.stop_calibration(tr("Calibration stopped: the audio tests started.").into());
        self.cancel_auto_set();
        self.close_capture();
        if self.outputs.other(User::Audio, &device) == Some(User::Card) {
            self.generator_off(tr("Switched off: the audio tests use this output.").into());
        }
        let path = temporary_file();
        match Run::start_tones(self.s.settings, test, path.clone(), self.started.elapsed()) {
            Ok((run, step)) => {
                self.outputs.open(User::Audio, device, false, ctx.clone());
                self.tones = TonesState {
                    run: Some(run),
                    note: tr("Setting the scope up…").into(),
                    view: self.tones.view,
                    result: self.tones.result.take(),
                    path,
                    ..Default::default()
                };
                self.tones_step(step);
            }
            Err(e) => self.tones.note = fill(tr("Test not started: {}"), &[&e]),
        }
    }

    /// End a test: the scope's settings are put back and the source let go.
    pub(super) fn stop_tones(&mut self, note: String) {
        let Some(run) = self.tones.run.take() else { return };
        self.s.settings = run.original;
        self.outputs.close(User::Audio);
        self.tones.waiting = Waiting::Nothing;
        if matches!(self.core().record(), RecordState::Start(..) | RecordState::Running(_)) {
            self.core().send(Command::Record(RecordState::Stop));
        }
        let _ = std::fs::remove_file(&self.tones.path);
        self.tones.note = note;
        self.reset_statistics();
    }

    fn tones_step(&mut self, step: Step) {
        match step {
            Step::Wait => {}
            Step::Apply(s) => {
                self.s.settings = s;
                self.push_settings();
            }
            Step::Play(signal, wave) => {
                self.tones.waiting = Waiting::Play;
                self.tones.note = tr("Arming the sound output…").into();
                self.outputs.send(User::Audio, Out::Play(signal, std::sync::Arc::new(wave)));
            }
            Step::Set(signal) => {
                self.tones.waiting = Waiting::Play;
                self.tones.note = tr("Setting the generator…").into();
                self.outputs.send(User::Audio, Out::Set(signal));
            }
            Step::Record(path, seconds) => {
                self.push_settings();
                self.core().send(Command::Record(RecordState::Start(path, Some(seconds))));
            }
            Step::Fire => {
                self.tones.waiting = Waiting::Fire;
                self.tones.note = tr("Playing the signal and recording…").into();
                self.outputs.send(User::Audio, Out::Fire);
            }
            Step::Analyse(job) => {
                if let Some(run) = self.tones.run.take() {
                    self.s.settings = run.original;
                }
                self.outputs.close(User::Audio);
                self.reset_statistics();
                let (send, receive) = mpsc::channel();
                std::thread::spawn(move || {
                    let _ = send.send(job.read());
                });
                self.tones.reading = Some(receive);
                self.tones.note = tr("Reading the recording…").into();
            }
            Step::Failed(why) => self.stop_tones(fill(tr("Test stopped: {}"), &[&why])),
        }
    }

    /// Answers of the source and of the recording, and what ends a test from outside.
    pub(super) fn check_tones(&mut self, ctx: &egui::Context) {
        if let Some(reading) = &self.tones.reading {
            match reading.try_recv() {
                Ok(result) => {
                    self.tones.reading = None;
                    match result {
                        Ok(Outcome::Tones(analysis)) => {
                            self.tones.note = analysis.summary();
                            self.tones.result = Some(analysis);
                        }
                        Ok(Outcome::Sweep(_)) => self.tones.note = tr("Test failed: the reading stopped.").into(),
                        Err(e) => self.tones.note = fill(tr("Test failed: {}"), &[&e]),
                    }
                }
                Err(TryRecvError::Empty) => ctx.request_repaint_after(std::time::Duration::from_millis(200)),
                Err(TryRecvError::Disconnected) => {
                    self.tones.reading = None;
                    self.tones.note = tr("Test failed: the reading stopped.").into();
                }
            }
        }
        let now = self.started.elapsed();
        let Some(run) = &self.tones.run else { return };
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
        if self.s.settings != run.wanted || self.auto.is_some() {
            let kept = self.s.settings;
            self.stop_tones(tr("Test stopped: the settings were changed.").into());
            self.s.settings.running = kept.running;
            return;
        }
        if let Some(answer) = self.outputs.answer(User::Audio) {
            let waiting = std::mem::take(&mut self.tones.waiting);
            match (answer, self.tones.run.as_mut()) {
                (Ok(_), Some(run)) => {
                    let step = match waiting {
                        Waiting::Play => run.armed(now),
                        Waiting::Fire => run.fired(now),
                        Waiting::Nothing => Step::Wait,
                    };
                    self.tones_step(step);
                }
                (Err(e), _) => {
                    self.stop_tones(fill(tr("Test stopped: {}"), &[&e]));
                    return;
                }
                _ => return,
            }
        }
        let record = self.core().record();
        let Some(run) = self.tones.run.as_mut() else { return };
        let step = run.poll(now, &record);
        self.tones_step(step);
    }

    /// For pictures: what a two-tone test of a simulated amplifier reads (0.8 % second
    /// and 1.5 % third order distortion).
    pub(super) fn tones_demo(&mut self) {
        let mut test = crate::tones::Test::default();
        test.sanitize();
        let rate = f64::from(test.rate);
        let Ok(played) = test.samples() else { return };
        let mut record = vec![0.0f32; (0.3 * rate) as usize];
        record.extend(played.iter().map(|&v| {
            let x = f64::from(v);
            (x + 0.008 * x * x + 0.015 * x * x * x) as f32
        }));
        record.extend(std::iter::repeat_n(0.0, (0.5 * rate) as usize));
        if let Ok(analysis) = test.analyze(&record, rate) {
            self.tones.note = analysis.summary();
            self.tones.result = Some(analysis);
        }
        self.s.audio.tab = super::audio_window::Tab::Multitone;
        self.open.audio = true;
    }

    pub(super) fn tones_tab(&mut self, ui: &mut Ui) {
        let pal = self.ui_pal();
        let busy = self.tones_busy() || self.ess_busy();
        let count = self.st().channels();
        let mut setup = self.s.audio.clone();
        let (mut start, mut stop, mut save) = (false, false, false);
        ui_kit::group(ui, pal, |ui| {
            egui::CollapsingHeader::new(tr("Setup")).default_open(self.tones.result.is_none()).show(ui, |ui| {
                let words = [
                    tr("Test"),
                    tr("Generator"),
                    tr("Device"),
                    tr("Sample rate"),
                    tr("Level"),
                    tr("From"),
                    tr("To"),
                    tr("Duration"),
                    tr("Tones an octave"),
                    tr("Steps an octave"),
                    tr("Spacing"),
                    tr("Crest factor"),
                    tr("Input"),
                ];
                let column = ui_kit::column(ui, &words);
                ui.add_enabled_ui(!busy, |ui| {
                    let t = &mut setup.tones;
                    ui_kit::line(ui, pal, column, tr("Test"), |ui| {
                        let all = Test::ALL;
                        let width = ui.available_width().min(180.0);
                        ui_kit::pick(ui, "tones test", width, &mut t.kind, &all, |k| tr(k.label()).into());
                    });
                    if super::outputs::source_rows(ui, pal, column, &mut t.source, &mut setup.tones_port, &mut t.rate) {
                        t.level = t.source.default_level();
                    }
                    ui_kit::line(ui, pal, column, tr("Level"), |ui| {
                        ui_kit::value_box(ui, 80.0, outputs::level_field(&mut t.level, t.source))
                            .on_hover_text(tr("Of the loudest the program can play (the sound output; the system's volume comes on top), or the size of the pair from lowest to highest point"));
                    });
                    let banded = matches!(t.kind, Test::Multitone | Test::Noise | Test::Swept);
                    if banded {
                        ui_kit::line(ui, pal, column, tr("From"), |ui| {
                            ui_kit::value_box(ui, 80.0, outputs::frequency_field(&mut t.f1));
                        });
                        ui_kit::line(ui, pal, column, tr("To"), |ui| {
                            ui_kit::value_box(ui, 80.0, outputs::frequency_field(&mut t.f2));
                        });
                    }
                    match t.kind {
                        Test::Multitone | Test::Swept => {
                            let name =
                                if t.kind == Test::Swept { tr("Steps an octave") } else { tr("Tones an octave") };
                            ui_kit::line(ui, pal, column, name, |ui| {
                                let drag = egui::DragValue::new(&mut t.per_octave).speed(0.1).range(0.5..=12.0);
                                ui_kit::value_box(ui, 60.0, drag);
                            });
                        }
                        _ => {}
                    }
                    if t.kind == Test::Swept {
                        ui_kit::line(ui, pal, column, tr("Spacing"), |ui| {
                            ui_kit::value_box(ui, 80.0, outputs::frequency_field(&mut t.spacing))
                                .on_hover_text(tr("The distance between the two tones; the pair moves up with it"));
                        });
                    }
                    if t.kind == Test::Noise {
                        ui_kit::line(ui, pal, column, tr("Crest factor"), |ui| {
                            let drag = egui::DragValue::new(&mut t.crest_db)
                                .speed(0.1)
                                .range(crate::tones::CREST)
                                .suffix(" dB");
                            ui_kit::value_box(ui, 80.0, drag).on_hover_text(tr(
                                "Peak over RMS of the noise: 12 dB is what plain noise has; a lower one is a signal \
                                 with the same power and lower peaks",
                            ));
                        });
                    }
                    if t.kind != Test::Swept {
                        ui_kit::line(ui, pal, column, tr("Duration"), |ui| {
                            let drag = egui::DragValue::new(&mut t.seconds).speed(0.1).suffix(" s");
                            ui_kit::value_box(ui, 80.0, drag);
                        });
                    }
                    ui_kit::line(ui, pal, column, tr("Input"), |ui| {
                        let channels: Vec<_> =
                            (0..count).map(|c| (Chan::of(c), RichText::new(format!("CH{}", c + 1)))).collect();
                        ui_kit::segmented(ui, pal, &mut t.input, &channels);
                    });
                });
            });
            ui.label(
                RichText::new(fill(
                    tr("The sound output plays the signal once (the test generator, for the three fixed pairs, keeps it on). Connect what comes out of the system under test to \
                        CH{}, AC coupled; the range is the one set for that channel. The scope's converter has 8 \
                        bits, so it cannot see distortion much below 0.5 %."),
                    &[&(setup.tones.input.index() + 1)],
                ))
                .weak()
                .small(),
            );
            ui.horizontal_wrapped(|ui| {
                if busy {
                    stop = ui.button(tr("■ Stop")).clicked();
                    if let Some(run) = self.tones.run.as_ref().filter(|r| r.recording()) {
                        let done = run.progress(self.started.elapsed()) as f32;
                        ui.add(egui::ProgressBar::new(done).desired_width(160.0));
                    }
                } else {
                    start =
                        ui.button(tr("▶ Play and read")).on_hover_text(tr("Play the signal and record it")).clicked();
                    save = ui.add_enabled(self.tones.result.is_some(), egui::Button::new(tr("Save CSV…"))).clicked();
                }
            });
            if !self.tones.note.is_empty() {
                ui.label(&self.tones.note);
            }
        });
        setup.tones.sanitize();
        self.s.audio = setup;
        if start {
            self.start_tones(ui.ctx());
        }
        if stop {
            self.stop_tones(tr("Test stopped.").into());
        }
        let Some(result) = self.tones.result.clone() else { return };
        if save {
            self.save_text(result.csv(), "tones.csv");
        }
        let has_detail = !result.tones.is_empty() || !result.curves.is_empty();
        let mut view = if has_detail { self.tones.view } else { View::Spectrum };
        if has_detail {
            let detail = if result.curves.is_empty() { tr("Tones") } else { tr("Products") };
            ui_kit::segmented(
                ui,
                pal,
                &mut view,
                &[(View::Spectrum, RichText::new(tr("Spectrum"))), (View::Detail, RichText::new(detail))],
            );
            self.tones.view = view;
        }
        let pal = self.screen_pal();
        let colours = self.screen_colours();
        let size = vec2(ui.available_width(), (ui.available_height() - 90.0).clamp(160.0, 1000.0));
        let (spectrum_name, spectrum_steps): (&str, &[f64]) = if result.kind == Test::Noise {
            (tr("Spectrum, against its mean"), &[1.0, 2.0, 5.0, 10.0])
        } else {
            (tr("Spectrum, against the reference tone"), &[5.0, 10.0, 20.0, 50.0])
        };
        match view {
            View::Spectrum => {
                let chart =
                    Chart { name: spectrum_name, unit: " dB", steps: spectrum_steps, level: Some(0.0), mark: None };
                chart.draw(ui, pal, size, &result.spectrum, None, colours.ch(0));
                if !result.note.is_empty() {
                    ui.label(
                        RichText::new(fill(tr("The pair at {}, the worst of the steps"), &[&result.note]))
                            .weak()
                            .small(),
                    );
                }
            }
            View::Detail if !result.curves.is_empty() => {
                let curves: Vec<(&[(f64, f64)], Color32)> =
                    result.curves.iter().enumerate().map(|(i, (_, c))| (c.as_slice(), colours.ch(i))).collect();
                let chart = Chart {
                    name: tr("Products against the pair's tones"),
                    unit: " dB",
                    steps: &[5.0, 10.0, 20.0, 50.0],
                    level: None,
                    mark: None,
                };
                chart.draw_all(ui, pal, size, &curves, None);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(tr("Difference tone")).color(colours.ch(0)).small());
                    ui.label(RichText::new(tr("Third order")).color(colours.ch(1)).small());
                });
            }
            View::Detail => {
                let chart = Chart {
                    name: tr("Level of each tone, against their mean"),
                    unit: " dB",
                    steps: &[0.5, 1.0, 2.0, 5.0, 10.0],
                    level: Some(0.0),
                    mark: None,
                };
                chart.draw(ui, pal, size, &result.tones, None, colours.ch(0));
            }
        }
        if !result.products.is_empty() {
            egui::CollapsingHeader::new(tr("Products")).default_open(true).show(ui, |ui| {
                egui::Grid::new("tone products").show(ui, |ui| {
                    for p in &result.products {
                        ui.label(&p.name);
                        ui.label(format!("{:.0} Hz", p.hz));
                        ui.label(format!("{:.1} dB", p.db));
                        ui.end_row();
                    }
                });
            });
        }
    }
}
