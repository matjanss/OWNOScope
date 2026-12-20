//! The Sweep tab of the Audio tests window: an exponential sine sweep played once by the
//! sound output and recorded sample by sample on one channel, then deconvolved into the
//! frequency response, the harmonic distortion by order and the impulse response. The
//! steps are the core's (`ess_run::Run`, which remote control drives too); this file
//! carries them out and draws the result.

use std::sync::mpsc::{self, Receiver, TryRecvError};

use super::bode_window::Chart;
use super::outputs::{Command as Out, User};
use super::*;
use crate::acquisition::RecordState;
use crate::ess::Analysis;
use crate::ess_run::{Run, Step};
use crate::lang::{fill, tr};
use crate::stimulus::Kind;

/// What the result is shown as.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) enum View {
    #[default]
    Response,
    Distortion,
    Impulse,
}

/// What the source's last answer is to.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum Waiting {
    #[default]
    Nothing,
    Play,
    Fire,
}

/// What the tab holds between frames.
#[derive(Default)]
pub(super) struct EssState {
    run: Option<Run>,
    waiting: Waiting,
    reading: Option<Receiver<Result<Analysis, String>>>,
    pub(super) result: Option<Analysis>,
    pub(super) note: String,
    pub(super) view: View,
    path: std::path::PathBuf,
}

fn temporary_file() -> std::path::PathBuf {
    std::env::temp_dir().join(format!("ownoscope-sweep-{}.wav", std::process::id()))
}

impl OscApp {
    /// Whether a sweep is being made or read.
    pub(super) fn ess_busy(&self) -> bool {
        self.ess.run.is_some() || self.ess.reading.is_some() || self.tones_busy()
    }

    pub(super) fn start_ess(&mut self, ctx: &egui::Context) {
        if self.ess_busy() {
            return;
        }
        self.follow_generator();
        if self.s.generator.source != Kind::Sound {
            self.ess.note = tr("The sweep is played by the sound output: choose it as the generator.").into();
            return;
        }
        let mut setup = self.s.audio.ess;
        setup.sanitize();
        self.s.audio.ess = setup;
        // One scope, one source: whatever else runs on them ends first.
        self.take_generator(User::Audio, tr("the audio tests"));
        let device = self.s.generator.device();
        self.cancel_auto_set();
        self.close_capture();
        let path = temporary_file();
        match Run::start(self.s.settings, setup, path.clone(), self.started.elapsed()) {
            Ok((run, step)) => {
                self.outputs.open(User::Audio, device, false, ctx.clone());
                self.ess = EssState {
                    run: Some(run),
                    note: tr("Setting the scope up…").into(),
                    view: self.ess.view,
                    result: self.ess.result.take(),
                    path,
                    ..Default::default()
                };
                self.ess_step(step);
            }
            Err(e) => self.ess.note = fill(tr("Sweep not started: {}"), &[&e]),
        }
    }

    /// End a sweep: the scope's settings are put back and the source let go.
    pub(super) fn stop_ess(&mut self, note: String) {
        self.stop_tones(note.clone());
        let Some(run) = self.ess.run.take() else { return };
        self.s.settings = run.original;
        self.outputs.close(User::Audio);
        self.ess.waiting = Waiting::Nothing;
        if matches!(self.core().record(), RecordState::Start(..) | RecordState::Running(_)) {
            self.core().send(Command::Record(RecordState::Stop));
        }
        let _ = std::fs::remove_file(&self.ess.path);
        self.ess.note = note;
        self.reset_statistics();
    }

    fn ess_step(&mut self, step: Step) {
        match step {
            Step::Wait => {}
            Step::Apply(s) => {
                self.s.settings = s;
                self.push_settings();
            }
            Step::Play(signal, wave) => {
                self.ess.waiting = Waiting::Play;
                self.ess.note = tr("Arming the sound output…").into();
                self.outputs.send(User::Audio, Out::Play(signal, std::sync::Arc::new(wave)));
            }
            // Only the tone tests have a source that stays on.
            Step::Set(_) => {}
            Step::Record(path, seconds) => {
                self.push_settings();
                self.core().send(Command::Record(RecordState::Start(path, Some(seconds))));
            }
            Step::Fire => {
                self.ess.waiting = Waiting::Fire;
                self.ess.note = tr("Playing the sweep and recording…").into();
                self.outputs.send(User::Audio, Out::Fire);
            }
            Step::Analyse(job) => {
                // The scope and the source are free again while the numbers are made.
                if let Some(run) = self.ess.run.take() {
                    self.s.settings = run.original;
                }
                self.outputs.close(User::Audio);
                self.reset_statistics();
                let (send, receive) = mpsc::channel();
                std::thread::spawn(move || {
                    let _ = send.send(job.run());
                });
                self.ess.reading = Some(receive);
                self.ess.note = tr("Reading the recording…").into();
            }
            Step::Failed(why) => self.stop_ess(fill(tr("Sweep stopped: {}"), &[&why])),
        }
    }

    /// Answers of the source and of the recording, and what ends a sweep from outside.
    pub(super) fn check_ess(&mut self, ctx: &egui::Context) {
        if let Some(reading) = &self.ess.reading {
            match reading.try_recv() {
                Ok(result) => {
                    self.ess.reading = None;
                    match result {
                        Ok(analysis) => {
                            self.ess.note = analysis.summary();
                            self.ess.result = Some(analysis);
                        }
                        Err(e) => self.ess.note = fill(tr("Sweep failed: {}"), &[&e]),
                    }
                }
                Err(TryRecvError::Empty) => ctx.request_repaint_after(std::time::Duration::from_millis(200)),
                Err(TryRecvError::Disconnected) => {
                    self.ess.reading = None;
                    self.ess.note = tr("Sweep failed: the reading stopped.").into();
                }
            }
        }
        let now = self.started.elapsed();
        let Some(run) = &self.ess.run else { return };
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
        if self.s.settings != run.wanted || self.auto.is_some() {
            // Touching a control takes over, as with the Bode sweep.
            let kept = self.s.settings;
            self.stop_ess(tr("Sweep stopped: the settings were changed.").into());
            self.s.settings.running = kept.running;
            return;
        }
        if let Some(answer) = self.outputs.answer(User::Audio) {
            let waiting = std::mem::take(&mut self.ess.waiting);
            match (answer, self.ess.run.as_mut()) {
                (Ok(_), Some(run)) => {
                    let step = match waiting {
                        Waiting::Play => run.armed(now),
                        Waiting::Fire => run.fired(now),
                        Waiting::Nothing => Step::Wait,
                    };
                    self.ess_step(step);
                }
                (Err(e), _) => {
                    self.stop_ess(fill(tr("Sweep stopped: {}"), &[&e]));
                    return;
                }
                _ => return,
            }
        }
        let record = self.core().record();
        let Some(run) = self.ess.run.as_mut() else { return };
        let step = run.poll(now, &record);
        self.ess_step(step);
    }

    /// For pictures: what a sweep of a simulated amplifier reads (a 60 Hz high-pass,
    /// a roll-off from 12 kHz, 0.3 % second and 0.1 % third harmonic).
    pub(super) fn ess_demo(&mut self) {
        use crate::ess::{Reading, Sweep, analyze};
        let rate = 96_000.0;
        let Ok(sweep) = Sweep::new(20.0, 20e3, 4.0, rate) else { return };
        let x = sweep.signal();
        let mut low = 0.0f64;
        let mut high = 0.0f64;
        let a_high = (-std::f64::consts::TAU * 60.0 / rate).exp();
        let a_low = (-std::f64::consts::TAU * 12e3 / rate).exp();
        let mut record = vec![0.0f32; (0.2 * rate) as usize];
        for (i, &v) in x.iter().enumerate() {
            let v = f64::from(v);
            // High-pass: the input less its low-passed self.
            high = (1.0 - a_high) * v + a_high * high;
            let passed = v - high;
            low = (1.0 - a_low) * passed + a_low * low;
            let y = low + 0.003 * (2.0 * sweep.phase(i)).sin() * low.abs().min(1.0) + 0.1 * 0.01 * low * low * low;
            record.push(y as f32);
        }
        record.extend(std::iter::repeat_n(0.0, (0.6 * rate) as usize));
        if let Ok(analysis) = analyze(&record, rate, &sweep, Reading::default()) {
            self.ess.note = analysis.summary();
            self.ess.result = Some(analysis);
        }
        self.s.audio.tab = super::audio_window::Tab::Sweep;
        self.open.audio = true;
    }

    pub(super) fn sweep_tab(&mut self, ui: &mut Ui) {
        let pal = self.ui_pal();
        let busy = self.ess_busy();
        let count = self.st().channels();
        let mut setup = self.s.audio.clone();
        let mut shared = self.s.generator.chosen();
        let (mut start, mut stop, mut save) = (false, false, false);
        ui_kit::group(ui, pal, |ui| {
            egui::CollapsingHeader::new(tr("Setup")).default_open(self.ess.result.is_none()).show(ui, |ui| {
                let words = [
                    tr("Generator"),
                    tr("Level"),
                    tr("From"),
                    tr("To"),
                    tr("Duration"),
                    tr("Input"),
                    tr("Impulse response"),
                    tr("Highest harmonic"),
                ];
                let column = ui_kit::column(ui, &words);
                ui.add_enabled_ui(!busy, |ui| {
                    super::outputs::source_line(ui, pal, column, &mut shared);
                    if shared.kind != Kind::Sound {
                        // The sweep is a wave played whole: only the sound output does that here.
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(tr("The sweep needs the sound output.")).weak());
                            if ui.button(tr("Use the sound output")).clicked() {
                                shared = generator_card::Chosen {
                                    kind: Kind::Sound,
                                    port: String::new(),
                                    rate: shared.rate,
                                };
                            }
                        });
                    }
                    ui_kit::line(ui, pal, column, tr("Level"), |ui| {
                        ui_kit::value_box(ui, 80.0, outputs::level_field(&mut setup.ess.level, Kind::Sound))
                            .on_hover_text(tr("Of the loudest the program can play; the system's volume comes on top"));
                    });
                    ui_kit::line(ui, pal, column, tr("From"), |ui| {
                        ui_kit::value_box(ui, 80.0, outputs::frequency_field(&mut setup.ess.f1));
                    });
                    ui_kit::line(ui, pal, column, tr("To"), |ui| {
                        ui_kit::value_box(ui, 80.0, outputs::frequency_field(&mut setup.ess.f2));
                    });
                    ui_kit::line(ui, pal, column, tr("Duration"), |ui| {
                        let drag = egui::DragValue::new(&mut setup.ess.seconds).speed(0.1).suffix(" s");
                        ui_kit::value_box(ui, 80.0, drag).on_hover_text(tr(
                            "A longer sweep is quieter against the noise and takes longer; 5 to 10 seconds is usual",
                        ));
                    });
                    ui_kit::line(ui, pal, column, tr("Input"), |ui| {
                        let channels: Vec<_> =
                            (0..count).map(|c| (Chan::of(c), RichText::new(format!("CH{}", c + 1)))).collect();
                        ui_kit::segmented(ui, pal, &mut setup.ess.input, &channels);
                    });
                    ui_kit::line(ui, pal, column, tr("Impulse response"), |ui| {
                        let mut ms = setup.ess.reading.gate * 1e3;
                        let drag = egui::DragValue::new(&mut ms).speed(1.0).suffix(" ms").range(5.0..=2000.0);
                        ui_kit::value_box(ui, 80.0, drag).on_hover_text(tr(
                            "How much of the impulse response counts: what comes later, a room's reflections for \
                             one, is cut off. It also sets how finely the response is resolved",
                        ));
                        setup.ess.reading.gate = ms / 1e3;
                    });
                    ui_kit::line(ui, pal, column, tr("Highest harmonic"), |ui| {
                        let drag =
                            egui::DragValue::new(&mut setup.ess.reading.orders).range(2..=crate::ess::MOST_ORDER);
                        ui_kit::value_box(ui, 48.0, drag);
                    });
                });
            });
            ui.label(
                RichText::new(fill(
                    tr("The sound output plays the sweep once. Connect what comes out of the system under test to CH{}, \
                        AC coupled; the range is the one set for that channel."),
                    &[&(setup.ess.input.index() + 1)],
                ))
                .weak()
                .small(),
            );
            ui.horizontal_wrapped(|ui| {
                if busy {
                    stop = ui.button(tr("■ Stop")).clicked();
                    if let Some(run) = self.ess.run.as_ref().filter(|r| r.recording()) {
                        let done = run.progress(self.started.elapsed()) as f32;
                        ui.add(egui::ProgressBar::new(done).desired_width(160.0));
                    }
                } else {
                    start = ui
                        .add_enabled(shared.kind == Kind::Sound, egui::Button::new(tr("▶ Sweep")))
                        .on_hover_text(tr("Play the sweep and record it"))
                        .clicked();
                    save = ui.add_enabled(self.ess.result.is_some(), egui::Button::new(tr("Save CSV…"))).clicked();
                }
            });
            if !self.ess.note.is_empty() {
                ui.label(&self.ess.note);
            }
        });
        setup.ess.sanitize();
        self.s.audio = setup;
        self.s.generator.choose(shared);
        if start {
            self.start_ess(ui.ctx());
        }
        if stop {
            self.stop_ess(tr("Sweep stopped.").into());
        }
        let Some(result) = self.ess.result.clone() else { return };
        if save {
            self.save_text(result.csv(), "sweep.csv");
        }
        let mut view = self.ess.view;
        ui_kit::segmented(
            ui,
            pal,
            &mut view,
            &[
                (View::Response, RichText::new(tr("Response"))),
                (View::Distortion, RichText::new(tr("Distortion"))),
                (View::Impulse, RichText::new(tr("Impulse response"))),
            ],
        );
        self.ess.view = view;
        self.sweep_chart(ui, &result, view);
    }

    fn sweep_chart(&mut self, ui: &mut Ui, result: &Analysis, view: View) {
        let pal = self.screen_pal();
        let colours = self.screen_colours();
        let size = vec2(ui.available_width(), (ui.available_height() - 24.0).clamp(160.0, 1000.0));
        let range = result.response.first().zip(result.response.last()).map(|(a, b)| (a.0, b.0));
        match view {
            View::Response => {
                let chart = Chart {
                    name: tr("Response"),
                    unit: " dB",
                    steps: &[1.0, 2.0, 5.0, 10.0, 20.0, 50.0],
                    level: Some(0.0),
                    mark: None,
                };
                chart.draw(ui, pal, size, &result.response, range, colours.ch(0));
            }
            View::Distortion => {
                // Each order in dB against the fundamental it comes from, and the sum.
                let total: Vec<(f64, f64)> =
                    result.thd.iter().map(|&(hz, p)| (hz, 20.0 * (p / 100.0).max(1e-9).log10())).collect();
                let mut curves: Vec<(&[(f64, f64)], Color32)> =
                    result.harmonics.iter().enumerate().map(|(i, h)| (h.as_slice(), colours.ch((i + 1) % 4))).collect();
                curves.push((&total, pal.text));
                let chart = Chart {
                    name: tr("Distortion against the fundamental"),
                    unit: " dB",
                    steps: &[2.0, 5.0, 10.0, 20.0, 50.0],
                    level: None,
                    mark: None,
                };
                chart.draw_all(ui, pal, size, &curves, range);
                ui.horizontal_wrapped(|ui| {
                    for (i, _) in result.harmonics.iter().enumerate() {
                        ui.label(RichText::new(format!("H{}", i + 2)).color(colours.ch((i + 1) % 4)).small());
                    }
                    ui.label(RichText::new(tr("THD")).small());
                });
            }
            View::Impulse => impulse_chart(ui, pal, size, result, colours.ch(0)),
        }
    }
}

/// The impulse response against time, as a band of the samples' extremes.
fn impulse_chart(ui: &mut Ui, pal: &theme::Palette, size: egui::Vec2, a: &Analysis, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 3.0, pal.background);
    let font = FontId::monospace(11.0);
    p.text(rect.right_top() + vec2(-6.0, 3.0), Align2::RIGHT_TOP, tr("Impulse response"), font.clone(), pal.label);
    let plot = Rect::from_min_max(rect.min + vec2(8.0, 18.0), rect.max - vec2(8.0, 16.0));
    if a.ir.len() < 2 || plot.width() < 40.0 || plot.height() < 30.0 {
        return;
    }
    let top = a.ir.iter().fold(1e-12f32, |t, v| t.max(v.abs()));
    let middle = plot.center().y;
    p.line_segment([pos2(plot.left(), middle), pos2(plot.right(), middle)], Stroke::new(1.0, pal.grid_axis));
    let columns = plot.width() as usize;
    for c in 0..columns {
        let from = c * a.ir.len() / columns;
        let to = ((c + 1) * a.ir.len() / columns).max(from + 1).min(a.ir.len());
        let (lo, hi) = a.ir[from..to].iter().fold((f32::MAX, f32::MIN), |(l, h), &v| (l.min(v), h.max(v)));
        let x = plot.left() + c as f32;
        let y = |v: f32| middle - v / top * plot.height() / 2.0;
        p.line_segment([pos2(x, y(hi)), pos2(x, y(lo))], Stroke::new(1.0, color));
    }
    let seconds = a.ir.len() as f64 / a.rate;
    p.text(
        pos2(plot.left(), plot.bottom() + 2.0),
        Align2::LEFT_TOP,
        format!("{:.1} ms", a.ir_start * 1e3),
        font.clone(),
        pal.label,
    );
    p.text(
        pos2(plot.right(), plot.bottom() + 2.0),
        Align2::RIGHT_TOP,
        format!("{:.0} ms", (a.ir_start + seconds) * 1e3),
        font,
        pal.label,
    );
}
