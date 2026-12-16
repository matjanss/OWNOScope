//! The decoded log's window: follow a serial line, show its messages as they come and
//! write them to a file for as long as wanted.

use super::tool_window::contents;
use super::trend::span_text;
use super::*;
use crate::acquisition::api::DecodedLogCommand;
use crate::awake::{Awake, Keep};
use crate::declog::{DecodedLog, Format};
use crate::decode::{BAUD_RATES, Parity, stack::ReadAs};
use crate::lang::{fill, tr};
use crate::stream;

/// A decoding of the scrollback in a thread of its own.
pub(super) struct Job {
    done: std::sync::mpsc::Receiver<Result<(), String>>,
    cancel: Arc<std::sync::atomic::AtomicBool>,
    path: PathBuf,
}

/// How far back from the newest sample the scrollback can be decoded, in seconds; 0 is
/// all of it.
const BACK: [f64; 6] = [10.0, 60.0, 600.0, 3600.0, 86_400.0, 0.0];

fn back_name(seconds: f64) -> String {
    match seconds {
        0.0 => tr("All of it").into(),
        s if s < 60.0 => format!("{s} s"),
        s if s < 3600.0 => format!("{} min", s / 60.0),
        s if s < 86_400.0 => format!("{} h", s / 3600.0),
        _ => format!("1 {}", tr("day")),
    }
}

/// What the decoded log's window holds.
pub(super) struct State {
    pub(super) filter: String,
    /// Decoding the scrollback in a thread, and how far back it reaches.
    pub(super) job: Option<declog_window::Job>,
    pub(super) back: f64,
    /// Holds off sleep while a decoded log runs.
    pub(super) awake: Option<Option<crate::awake::Awake>>,
}

impl Default for State {
    fn default() -> Self {
        State { filter: String::new(), job: None, back: 60.0, awake: None }
    }
}

impl OscApp {
    /// Decode what the scrollback holds, in a thread, to `path`; the messages then show
    /// in the list.
    pub(super) fn decode_scrollback(&mut self, path: PathBuf) {
        let Some((first, last)) = self.core().timeline().read().span() else {
            self.message = Some(tr("The scrollback is empty.").into());
            return;
        };
        let from = if self.declog.back > 0.0 { (last - self.declog.back).max(first) } else { first };
        let (setup, core) = (self.s.declog, self.core().another());
        let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (send, done) = std::sync::mpsc::channel();
        let (stop, file) = (cancel.clone(), path.clone());
        std::thread::spawn(move || {
            let made = crate::declog::from_timeline(setup, Some(file), core.timeline(), (from, last), &stop);
            let _ = send.send(made.map(|log| core.send(DecodedLogCommand::Show(Box::new(log)))));
        });
        self.declog.job = Some(Job { done, cancel, path });
    }

    /// Start logging to `path`.
    pub(super) fn start_declog(&mut self, path: PathBuf) {
        // The capture thread must have the settings shown.
        self.push_settings();
        match DecodedLog::start(self.s.declog, Some(path)) {
            Ok(log) => self.core().send(DecodedLogCommand::Start(Box::new(log))),
            Err(e) => self.message = Some(format!("Could not start the log: {e}")),
        }
    }

    pub(super) fn declog_window(&mut self, ctx: &egui::Context) {
        let running = self.core().declog().read().as_ref().is_some_and(|l| l.running);
        // Hold off sleep while it runs.
        match (running, self.declog.awake.is_some()) {
            (true, false) => self.declog.awake = Some(Awake::new(Keep::Computer).ok()),
            (false, true) => self.declog.awake = None,
            _ => {}
        }
        if let Some(job) = &self.declog.job
            && let Ok(result) = job.done.try_recv()
        {
            let path = job.path.display();
            self.message = Some(match result {
                Ok(()) => fill(tr("The scrollback was decoded to {}."), &[&path]),
                Err(e) => format!("{}: {e}", tr("Could not decode the scrollback")),
            });
            self.declog.job = None;
        }
        if self.declog.job.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
        if !self.open.declog {
            return;
        }
        tool_window("Decoded log").default_size([620.0, 520.0]).show(
            self,
            ctx,
            |app| &mut app.open.declog,
            Self::declog_body,
        );
    }

    fn declog_body(&mut self, ui: &mut Ui) {
        let mut setup = self.s.declog;
        let core = self.core().clone();
        let running = core.declog().read().as_ref().is_some_and(|l| l.running);
        let rate = self.s.settings.sample_rate();
        let streams = self.st().limits.streaming.is_some();
        let follows =
            streams && DecodedLog::start(setup, None).is_ok_and(|l| l.follows(rate)) && rate <= stream::MOST_RATE;
        let sleeping = running && self.declog.awake.as_mut().and_then(Option::as_mut).is_some_and(|a| !a.holds());
        let (mut start, mut stop, mut from_scrollback, mut cancel_job) = (false, false, false, false);
        let mut back = self.declog.back;
        contents(ui, |ui| {
            (start, stop) = self.declog_setup(ui, &mut setup, running, follows);
            (from_scrollback, cancel_job) = self.declog_from_scrollback(ui, &mut back, running);
            self.declog_messages(ui, sleeping);
        });
        self.s.declog = setup;
        self.declog.back = back;
        if cancel_job && let Some(job) = &self.declog.job {
            job.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        if from_scrollback {
            let format = self.s.declog.format;
            let file = rfd::FileDialog::new()
                .add_filter(format.label(), &[format.extension()])
                .set_file_name(format!("decoded.{}", format.extension()))
                .save_file();
            if let Some(path) = file {
                self.decode_scrollback(path);
            }
        }
        if start {
            let format = self.s.declog.format;
            let file = rfd::FileDialog::new()
                .add_filter(format.label(), &[format.extension()])
                .set_file_name(format!("decoded.{}", format.extension()))
                .save_file();
            if let Some(path) = file {
                self.start_declog(path);
            }
        }
        if stop {
            self.core().send(DecodedLogCommand::Stop);
        }
    }

    /// The line's settings and the button that starts or stops the log.
    fn declog_setup(
        &self,
        ui: &mut Ui,
        setup: &mut crate::declog::Setup,
        running: bool,
        follows: bool,
    ) -> (bool, bool) {
        let colours = self.ui_colours();
        let ui_pal = self.ui_pal();
        let rate = self.s.settings.sample_rate();
        let streams = self.st().limits.streaming.is_some();
        let count = self.st().channels();
        let (mut start, mut stop) = (false, false);
        ui_kit::group(ui, ui_pal, |ui| {
            ui.add_enabled_ui(!running, |ui| {
                let words = [
                    tr("Channel"),
                    tr("Baud rate"),
                    tr("Data bits"),
                    tr("Parity"),
                    tr("Stop bits"),
                    tr("Idle level"),
                    tr("Read as"),
                    tr("File format"),
                ];
                let column = ui_kit::column(ui, &words);
                let u = &mut setup.uart;
                decoding::channel_line(ui, ui_pal, colours, (column, count), tr("Channel"), &mut setup.channel);
                ui_kit::line(ui, ui_pal, column, tr("Baud rate"), |ui| {
                    let (mut typed, mut picked) = (None, u.baud);
                    ui_kit::type_or_pick(
                        ui,
                        "declog baud",
                        110.0,
                        &u.baud.to_string(),
                        |text| typed = text.trim().parse::<u32>().ok().filter(|b| (50..=2_000_000).contains(b)),
                        |ui| {
                            for b in BAUD_RATES {
                                ui.selectable_value(&mut picked, b, b.to_string());
                            }
                        },
                    );
                    u.baud = typed.unwrap_or(picked);
                });
                ui_kit::line(ui, ui_pal, column, tr("Data bits"), |ui| {
                    let bits = [5, 6, 7, 8, 9].map(|b| (b, RichText::new(b.to_string())));
                    ui_kit::choose(ui, ui_pal, "declog data bits", &mut u.data_bits, &bits, &[]);
                });
                ui_kit::line(ui, ui_pal, column, tr("Parity"), |ui| {
                    let parities = [
                        (Parity::None, RichText::new(tr("None"))),
                        (Parity::Even, RichText::new(tr("Even"))),
                        (Parity::Odd, RichText::new(tr("Odd"))),
                    ];
                    ui_kit::choose(ui, ui_pal, "declog parity", &mut u.parity, &parities, &[]);
                });
                ui_kit::line(ui, ui_pal, column, tr("Stop bits"), |ui| {
                    let bits = [(1, RichText::new("1")), (2, RichText::new("2"))];
                    ui_kit::choose(ui, ui_pal, "declog stop bits", &mut u.stop_bits, &bits, &[]);
                });
                ui_kit::line(ui, ui_pal, column, tr("Idle level"), |ui| {
                    let levels = [(false, RichText::new(tr("High"))), (true, RichText::new(tr("Low")))];
                    let hints = [tr("Logic-level serial"), tr("RS-232 levels")];
                    ui_kit::choose(ui, ui_pal, "declog idle", &mut u.inverted, &levels, &hints);
                });
                ui_kit::line(ui, ui_pal, column, tr("Read as"), |ui| {
                    let mut kind = u.read_as;
                    let name = |k: &ReadAs| tr(k.label()).to_string();
                    ui_kit::pick(ui, "declog read as", 140.0, &mut kind, &ReadAs::ALL, name);
                    if kind != u.read_as {
                        u.read_as(kind);
                    }
                });
                ui_kit::line(ui, ui_pal, column, tr("File format"), |ui| {
                    let name = |f: &Format| tr(f.label()).to_string();
                    ui_kit::pick(ui, "declog format", 140.0, &mut setup.format, &Format::ALL, name);
                });
            });
            ui.horizontal_wrapped(|ui| {
                if running {
                    stop = ui.button(tr("■ Stop log")).clicked();
                } else {
                    let go = ui
                        .add_enabled(follows && self.s.settings.running, egui::Button::new(tr("▶ Log to a file…")))
                        .on_hover_text(tr("Each message is written as soon as it is complete"));
                    start = go.clicked();
                    if !streams {
                        ui.label(controls::no_stream());
                    } else if !self.s.settings.running {
                        ui.label(tr("The scope is stopped."));
                    } else if rate > stream::MOST_RATE {
                        ui.label(tr("Choose 5 ms/div or slower."));
                    } else if !follows {
                        ui.label(tr(
                            "The baud rate needs 4 samples a bit: choose a slower baud rate or a faster timebase.",
                        ));
                    }
                }
            });
        });
        (start, stop)
    }

    /// Decoding what the scrollback holds. Returns whether to start it or cancel it.
    fn declog_from_scrollback(&self, ui: &mut Ui, back: &mut f64, running: bool) -> (bool, bool) {
        let ui_pal = self.ui_pal();
        let deciding = self.declog.job.is_some();
        let (mut from_scrollback, mut cancel_job) = (false, false);
        ui_kit::group(ui, ui_pal, |ui| {
            ui.horizontal_wrapped(|ui| {
                    ui_kit::field(ui, ui_pal, "back", tr("Decode the scrollback"), |ui| {
                        ui.add_enabled_ui(!deciding, |ui| {
                            let name = |s: &f64| back_name(*s);
                            ui_kit::pick(ui, "declog back", 110.0, back, &BACK, name);
                        });
                    });
                    if deciding {
                        cancel_job = ui.button(tr("■ Cancel")).clicked();
                        ui.label(tr("Decoding…"));
                    } else {
                        from_scrollback = ui
                            .add_enabled(!running, egui::Button::new(tr("Decode to a file…")))
                            .on_hover_text(tr("Reads the signal kept on the timeline, with the settings above, and writes its messages like a log"))
                            .clicked();
                    }
                });
        });
        (from_scrollback, cancel_job)
    }

    /// The log's state and its messages.
    fn declog_messages(&mut self, ui: &mut Ui, sleeping: bool) {
        let pal = self.screen_pal();
        let core = self.core().clone();
        let guard = core.declog().read();
        let Some(log) = guard.as_ref() else {
            ui.label(
                RichText::new(tr("Follows one serial line without gaps (up to 100 kS/s) and writes each \
                         message to a file with its time. The computer is kept awake."))
                .weak()
                .small(),
            );
            return;
        };
        let state = if log.running { tr("Logging") } else { tr("Ended") };
        ui.label(fill(tr("{}: {} messages over {}"), &[&state, &log.count(), &span_text(log.elapsed())]));
        if let Some(path) = log.file() {
            ui.label(RichText::new(path.display().to_string()).weak().small());
        }
        if !log.note.is_empty() {
            ui.label(RichText::new(&log.note).color(pal.error));
        }
        if sleeping {
            ui.label(RichText::new(tr("The computer is not being kept awake.")).color(pal.overload));
        }
        ui.add(egui::TextEdit::singleline(&mut self.declog.filter).hint_text(tr("Filter the list")));
        let filter = self.declog.filter.trim().to_lowercase();
        let shown: Vec<&crate::declog::Entry> = log
            .entries()
            .filter(|e| {
                filter.is_empty()
                    || [&e.name, &e.content, &e.note, &e.raw].iter().any(|t| t.to_lowercase().contains(&filter))
            })
            .collect();
        let height = ui.text_style_height(&egui::TextStyle::Monospace);
        egui::ScrollArea::vertical().auto_shrink([false, false]).stick_to_bottom(true).show_rows(
            ui,
            height,
            shown.len(),
            |ui, rows| {
                for e in &shown[rows] {
                    let colour = if e.error { pal.error } else { ui.visuals().text_color() };
                    let partial = if e.partial { format!(" [{}]", tr("partial")) } else { String::new() };
                    let text = format!(
                        "{}  {:>9.3} s  {}  {}  {}{partial}",
                        crate::acquisition::clock_text(e.unix),
                        e.seconds,
                        e.name,
                        e.content,
                        e.note
                    );
                    ui.add(egui::Label::new(RichText::new(text).monospace().color(colour)).truncate());
                }
            },
        );
    }
}
