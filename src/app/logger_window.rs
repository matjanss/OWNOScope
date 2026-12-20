//! The slow logger's window: what to log, starting and stopping, and the charts.

use super::tool_window::contents;
use super::trend::{span_text, time_chart};
use super::*;
use crate::acquisition::RecordState;
use crate::awake::{Awake, Keep};
use crate::lang::{fill, tr};
use crate::logger::{INTERVALS, Logger, MATH};
use crate::stream;

fn interval_name(seconds: f64) -> String {
    match seconds {
        0.0 => tr("every capture").into(),
        s if s < 60.0 => format!("{s} s"),
        s if s < 3600.0 => format!("{} min", s / 60.0),
        s => format!("{} h", s / 3600.0),
    }
}

/// The data logger as the window has it.
#[derive(Default)]
pub(super) struct State {
    pub(super) logging: bool,
    /// Holds off sleep while logging.
    pub(super) awake: Option<crate::awake::Awake>,
    /// The column of the log charted.
    pub(super) shown: usize,
}

impl OscApp {
    /// Start logging, to a file as well if one is given.
    pub(super) fn start_log(&mut self, file: Option<PathBuf>) {
        match Logger::start(&self.s.log, self.s.math, file) {
            Ok(log) => {
                self.logger.shown = 0;
                self.core().send(LoggerCommand::Start(Box::new(log)));
                self.logger.logging = true;
                self.logger.awake = match Awake::new(Keep::Computer) {
                    Ok(a) => Some(a),
                    Err(e) => {
                        self.message = Some(format!("The computer may go to sleep during the log: {e}"));
                        None
                    }
                };
            }
            Err(e) => self.message = Some(format!("Could not start the log: {e}")),
        }
    }

    /// Record every sample to a file until stopped.
    pub(super) fn record_to(&mut self, path: PathBuf) {
        // The capture thread must have the settings shown.
        self.push_settings();
        self.core().send(Command::Record(RecordState::Start(path, None)));
    }

    /// Whether every sample is being recorded.
    pub(super) fn recording(&self) -> bool {
        matches!(self.core().record(), RecordState::Start(..) | RecordState::Running(_) | RecordState::Stop)
    }

    /// Keep the computer awake while a recording runs.
    pub(super) fn keep_awake_for_recording(&mut self) {
        match (self.recording(), self.tape_awake.is_some()) {
            (true, false) => self.tape_awake = Some(Awake::new(Keep::Computer).ok()),
            (false, true) => self.tape_awake = None,
            _ => {}
        }
    }

    /// End the log; its rows stay to be looked at and saved.
    pub(super) fn stop_log(&mut self) {
        self.core().send(LoggerCommand::Close);
        self.logger.logging = false;
        self.logger.awake = None;
    }

    pub(super) fn logger_window(&mut self, ctx: &egui::Context) {
        self.core().send(LoggerCommand::Running(self.logger.logging));
        let gate = self.gate().map(|_| self.span());
        if self.logger.logging && self.core().logger().read().as_ref().is_some_and(|log| log.span != gate) {
            self.core().send(LoggerCommand::Span(gate));
        }
        if !self.open.logger {
            return;
        }
        tool_window("Logger").lively().default_size([560.0, 460.0]).show(
            self,
            ctx,
            |app| &mut app.open.logger,
            Self::logger_body,
        );
    }

    fn logger_body(&mut self, ui: &mut Ui) {
        let mut setup = self.s.log.clone();
        let sleeping = self.logger.logging && self.logger.awake.as_mut().is_none_or(|a| !a.holds());
        let record = self.core().record();
        let (mut tape, mut end_tape) = (false, false);
        let (mut start, mut stop, mut save) = (None, false, None);
        contents(ui, |ui| {
            (tape, end_tape) = self.logger_tape(ui, &record);
            (start, stop) = self.logger_rows(ui, &mut setup);
            self.logger_table(ui, sleeping, &mut save);
        });
        self.s.log = setup;
        if let Some(to_file) = start {
            let file = to_file
                .then(|| rfd::FileDialog::new().add_filter("CSV", &["csv"]).set_file_name("log.csv").save_file());
            // Cancelled in the file dialog: nothing starts.
            if !matches!(file, Some(None)) {
                self.start_log(file.flatten());
            }
        }
        if stop {
            self.stop_log();
        }
        if let Some(text) = save {
            self.save_text(text, "log.csv");
        }
        if tape
            && let Some(path) = rfd::FileDialog::new()
                .add_filter("CSV", &["csv"])
                .add_filter("WAV sound", &["wav"])
                .set_file_name("recording.csv")
                .save_file()
        {
            self.record_to(path);
        }
        if end_tape {
            self.core().send(Command::Record(RecordState::Stop));
        }
    }

    /// Recording every sample to a file. Returns whether to start or end it.
    fn logger_tape(&self, ui: &mut Ui, record: &RecordState) -> (bool, bool) {
        let pal = self.screen_pal();
        let ui_pal = self.ui_pal();
        let rate = self.s.settings.sample_rate();
        let running = self.s.settings.running && self.opened.is_none();
        let streams = self.st().limits.streaming.is_some();
        let (mut tape, mut end_tape) = (false, false);
        let title = RichText::new(tr("Every sample, without gaps")).semibold();
        let open = *record != RecordState::Idle || cfg!(test);
        ui_kit::card(ui, ui_pal, "Every sample, without gaps", title, open, |ui| {
            ui.horizontal_wrapped(|ui| match &record {
                RecordState::Start(..) | RecordState::Running(_) | RecordState::Stop => {
                    end_tape = ui.button(tr("■ Stop recording")).clicked();
                }
                _ => {
                    let fits = running && streams && rate <= stream::MOST_RATE;
                    tape = ui
                        .add_enabled(fits, egui::Button::new(tr("● Record to a file…")))
                        .on_hover_text(tr("CSV, or a WAV file of 32-bit numbers if the name ends in .wav"))
                        .clicked();
                    if fits {
                        ui.label(format!("at {}", fmt_si(rate, "S/s")));
                    } else if !streams {
                        ui.label(controls::no_stream());
                    } else if running {
                        ui.label(tr("Choose 5 ms/div or slower."));
                    } else {
                        ui.label(tr("The scope is stopped."));
                    }
                }
            });
            match &record {
                RecordState::Running(p) => ui.label(p.text()),
                RecordState::Done(text) => ui.label(text),
                RecordState::Failed(e) => ui.label(RichText::new(e).color(pal.error)),
                _ => ui.label(
                    RichText::new(tr(
                        "The channels that are on, as sampled (no filter or probe correction). Changing the \
                                 timebase or a channel ends it.",
                    ))
                    .weak()
                    .small(),
                ),
            };
        });
        (tape, end_tape)
    }

    /// What a row of the log holds, and the buttons. Returns a log to start (`true`:
    /// to a file), and whether to stop.
    fn logger_rows(&self, ui: &mut Ui, setup: &mut crate::logger::Setup) -> (Option<bool>, bool) {
        let ui_pal = self.ui_pal();
        let count = self.st().channels();
        let (mut start, mut stop) = (None, false);
        let what = |ui: &mut Ui| {
            ui.add_enabled_ui(!self.logger.logging, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui_kit::field(ui, ui_pal, "interval", tr("A row"), |ui| {
                        let name = |i: &f64| interval_name(*i);
                        ui_kit::pick(ui, "log_interval", 110.0, &mut setup.interval, &INTERVALS, name);
                    });
                    ui_kit::field(ui, ui_pal, "traces", tr("of"), |ui| {
                        // The scope's channels, and one chosen before that it has not got.
                        for c in 0..MATH {
                            if c < count || setup.of[c] {
                                ui_kit::chip(ui, ui_pal, &mut setup.of[c], &format!("CH{}", c + 1));
                            }
                        }
                        ui_kit::chip(ui, ui_pal, &mut setup.of[MATH], tr("Math"));
                    });
                    ui_kit::roomy_submenus(ui);
                    egui::containers::menu::MenuButton::new(format!("{} readings", setup.metrics.len()))
                        .config(
                            egui::containers::menu::MenuConfig::new()
                                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside),
                        )
                        .ui(ui, |ui| {
                            ui.set_max_width(300.0);
                            ui.horizontal_wrapped(|ui| {
                                for m in Metric::ALL {
                                    let mut on = setup.metrics.contains(&m);
                                    if ui_kit::chip(ui, ui_pal, &mut on, tr(m.label())).changed() {
                                        setup.metrics = Metric::ALL
                                            .into_iter()
                                            .filter(|&x| if x == m { on } else { setup.metrics.contains(&x) })
                                            .collect();
                                    }
                                }
                            });
                        });
                });
            });
            ui.horizontal_wrapped(|ui| {
                if self.logger.logging {
                    stop = ui.button(tr("■ Stop log")).clicked();
                } else {
                    if ui
                        .button(tr("▶ Log to a file…"))
                        .on_hover_text(tr("Each row is written as soon as it is complete"))
                        .clicked()
                    {
                        start = Some(true);
                    }
                    if ui.button(tr("▶ Log")).on_hover_text(tr("Kept in memory until saved")).clicked() {
                        start = Some(false);
                    }
                }
            });
        };
        ui_kit::group(ui, ui_pal, what);
        (start, stop)
    }

    /// The log's state and charts.
    fn logger_table(&mut self, ui: &mut Ui, sleeping: bool, save: &mut Option<String>) {
        let colours = self.screen_colours();
        let pal = self.screen_pal();
        let core = self.core().clone();
        let guard = core.logger().read();
        let Some(log) = guard.as_ref() else {
            ui.label(
                RichText::new(tr("Mean, lowest and highest of each reading over the captures of every row. \
                         The scope must be running; the computer is kept awake."))
                .weak()
                .small(),
            );
            return;
        };
        let span = log.rows.first().zip(log.rows.last()).map_or(0.0, |(a, b)| b.time - a.time);
        let state = if self.logger.logging { tr("Logging") } else { tr("Ended") };
        ui.label(fill(tr("{}: {} rows over {}"), &[&state, &(log.rows.len() + log.dropped), &span_text(span)]));
        if let Some(path) = log.file() {
            ui.label(RichText::new(path.display().to_string()).weak().small());
        }
        if let Some(p) = &log.problem {
            ui.label(RichText::new(p).color(pal.error));
        }
        if sleeping {
            ui.label(RichText::new(tr("The computer is not being kept awake.")).color(pal.overload));
        }
        if self.logger.logging && !self.s.settings.running {
            ui.label(RichText::new(tr("The scope is stopped: nothing is logged.")).color(pal.overload));
        }
        if !log.rows.is_empty() && ui.button(tr("Save CSV…")).clicked() {
            *save = Some(log.csv());
        }
        if log.rows.is_empty() {
            return;
        }
        self.logger.shown = self.logger.shown.min(log.columns.len() - 1);
        ui.horizontal(|ui| {
            let all: Vec<usize> = (0..log.columns.len()).collect();
            let name = |i: &usize| log.columns[*i].label();
            ui_kit::pick(ui, "log_column", 180.0, &mut self.logger.shown, &all, name);
        });
        let column = log.columns[self.logger.shown];
        let mut times = Vec::new();
        // Lowest, mean and highest.
        let mut values: [Vec<f64>; 3] = Default::default();
        for r in &log.rows {
            if let Some(c) = r.cells[self.logger.shown] {
                times.push(r.time);
                for (v, x) in values.iter_mut().zip([c.min, c.mean, c.max]) {
                    v.push(x);
                }
            }
        }
        if times.is_empty() {
            ui.label(tr("No capture has had this reading yet."));
            return;
        }
        let unit = log.units[column.trace].as_str();
        let text = |v: f64| column.metric.format_in(v, unit);
        let color = if column.trace == MATH { colours.math() } else { colours.ch(column.trace) };
        let height = ((ui.available_height() - 90.0) / 2.0).clamp(80.0, 1000.0);
        let width = ui.available_width();
        ui.label(RichText::new(tr("Mean of each row")).weak().small());
        time_chart(ui, pal, vec2(width, height), &times, &values[1], color, &text);
        ui.label(RichText::new(tr("Lowest and highest of each row")).weak().small());
        // Both in one chart: each time twice.
        let doubled: Vec<f64> = times.iter().flat_map(|&t| [t, t]).collect();
        let range: Vec<f64> = (0..times.len()).flat_map(|i| [values[0][i], values[2][i]]).collect();
        time_chart(ui, pal, vec2(width, height), &doubled, &range, color.gamma_multiply(0.7), &text);
    }
}
