//! The Calibrate button of the Signal generator card: measures the source the card has
//! chosen against the scope that is open (its output to CH1), with the core's procedure
//! (`source_cal::Calibrator`, which `--calibrate-source` drives too). The source is one
//! device with one user at a time, as for the sweep and the card's output.

use super::outputs::{Command, Device, User};
use super::*;
use crate::lang::{fill, tr};
use crate::source_cal::{self, Calibrator, SourceCal, Step};

/// What the card holds about calibrating, between frames.
#[derive(Default)]
pub(super) struct CalibrationState {
    run: Option<Calibrator>,
    /// How it went, or why it stopped.
    pub(super) note: String,
}

impl CalibrationState {
    pub(super) fn running(&self) -> bool {
        self.run.is_some()
    }
}

/// What the calibration of a source says, for a line under a button or a plot: how old
/// it is and what it found, or that there is none.
pub(super) fn describe(cal: Option<&SourceCal>, now: u64) -> String {
    let Some(cal) = cal else { return tr("Not calibrated").into() };
    let days = cal.days_old(now);
    let found = cal.text();
    match (cal.stale(now), days) {
        (true, _) if cal.lost => fill(tr("Stale, the connection was lost since: {}"), &[&found]),
        (true, Some(days)) => fill(tr("Stale, {} days old: {}"), &[&days, &found]),
        (true, None) => fill(tr("Stale, from the future: {}"), &[&found]),
        (false, Some(0)) => fill(tr("Calibrated today: {}"), &[&found]),
        (false, days) => fill(tr("Calibrated {} days ago: {}"), &[&days.unwrap_or(0), &found]),
    }
}

impl OscApp {
    /// The calibration kept for a source, if any.
    pub(super) fn source_calibration(device: &Device) -> Option<SourceCal> {
        SourceCal::load(&device.cal_key())
    }

    pub(super) fn start_calibration(&mut self, ctx: &egui::Context) {
        if self.source_cal.running() {
            return;
        }
        self.cancel_auto_set();
        self.close_capture();
        let device = self.s.generator.device();
        if self.outputs.other(User::Calibrate, &device) == Some(User::Bode) {
            self.stop_sweep(tr("Sweep stopped: the source is being calibrated.").into());
        }
        if self.outputs.other(User::Calibrate, &device) == Some(User::Audio) {
            self.stop_ess(tr("Sweep stopped: the source is being calibrated.").into());
        }
        self.generator_off(tr("Switched off: the source is being calibrated.").into());
        let (machine, step) =
            Calibrator::start(self.s.settings, device.kind, &device.cal_key(), self.started.elapsed());
        self.s.settings = machine.wanted;
        self.outputs.open(User::Calibrate, device, false, ctx.clone());
        self.source_cal = CalibrationState { run: Some(machine), note: tr("Calibrating…").into() };
        self.calibration_step(step);
    }

    /// Stop, with the scope's settings put back and the source let go.
    pub(super) fn stop_calibration(&mut self, note: String) {
        let Some(machine) = self.source_cal.run.take() else { return };
        self.s.settings = machine.original;
        self.outputs.close(User::Calibrate);
        self.source_cal.note = note;
        self.reset_statistics();
    }

    fn calibration_step(&mut self, step: Step) {
        match step {
            Step::Wait => {}
            Step::Generate(signal) => self.outputs.send(User::Calibrate, Command::Set(signal)),
            Step::Off => self.outputs.send(User::Calibrate, Command::Off),
            Step::Apply(s) => self.s.settings = s,
            Step::Done(result) => {
                let note = match result {
                    Ok(cal) => match cal.save() {
                        Ok(()) => fill(tr("Calibrated: {}"), &[&cal.text()]),
                        Err(e) => fill(tr("Calibration failed: {}"), &[&e]),
                    },
                    Err(e) => fill(tr("Calibration failed: {}"), &[&e]),
                };
                self.stop_calibration(note);
            }
        }
    }

    /// A new capture for the calibration.
    pub(super) fn calibration_frame(&mut self) {
        let (Some(f), Some(machine)) = (self.frame.clone(), &mut self.source_cal.run) else { return };
        let step = machine.frame(&f, self.started.elapsed());
        self.calibration_step(step);
    }

    /// Answers of the source, and what ends a calibration from outside.
    pub(super) fn check_calibration(&mut self) {
        let now = self.started.elapsed();
        let Some(machine) = &self.source_cal.run else { return };
        if self.s.settings != machine.wanted || self.auto.is_some() {
            // Touching a control takes over, as with the sweep.
            let kept = self.s.settings;
            self.stop_calibration(tr("Calibration stopped: the settings were changed.").into());
            self.s.settings.running = kept.running;
            return;
        }
        if machine.stalled(now) {
            self.stop_calibration(tr("Calibration stopped: no captures arrived. Is the output on CH1?").into());
            return;
        }
        let Some(answer) = self.outputs.answer(User::Calibrate) else { return };
        match answer {
            Ok(reply) => {
                let Some(machine) = &mut self.source_cal.run else { return };
                let step = machine.generated(reply.hz, now);
                self.calibration_step(step);
            }
            Err(e) => {
                source_cal::mark_lost(&self.s.generator.device().cal_key());
                self.stop_calibration(fill(tr("Calibration failed: {}"), &[&e]));
            }
        }
    }

    /// The card's rows: the button, and what is known of the source.
    pub(super) fn calibration_rows(&mut self, ui: &mut Ui, column: f32) {
        let pal = self.ui_pal();
        let device = self.s.generator.device();
        let running = self.source_cal.running();
        let sweeping = self.bode.running.is_some();
        ui_kit::line(ui, pal, column, tr("Calibration"), |ui| {
            let word = if running { tr("Stop") } else { tr("Calibrate") };
            let help =
                tr("Measures what this source really puts out, with the scope that is open. Connect its output to CH1");
            if ui.add_enabled(!sweeping, egui::Button::new(word)).on_hover_text(help).clicked() {
                if running {
                    self.stop_calibration(tr("Calibration stopped.").into());
                } else {
                    self.start_calibration(ui.ctx());
                }
            }
        });
        let weak = |ui: &mut Ui, text: &str| {
            ui.add(egui::Label::new(RichText::new(text).weak().small()).wrap());
        };
        match &self.source_cal.run {
            Some(machine) => {
                let (done, all) = machine.progress();
                weak(ui, &fill(tr("Calibrating, {} of {}"), &[&done, &all]));
                ui.add(egui::ProgressBar::new(done as f32 / all.max(1) as f32));
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
            }
            None => {
                weak(ui, &describe(Self::source_calibration(&device).as_ref(), source_cal::now()));
                if !self.source_cal.note.is_empty() {
                    weak(ui, &self.source_cal.note);
                }
            }
        }
    }
}
