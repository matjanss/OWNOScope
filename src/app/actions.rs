//! Auto set, files, device log and screenshot mode.

use super::tool_window::contents;
use super::*;
use crate::autorange::Follow;
use crate::convert::{FORMATS, Format};
use crate::lang::{fill, tr};
use crate::settings::MAX_CHANNELS;

/// Auto ranging: what follows the signal and what the operator set.
pub(super) struct Following {
    pub(super) range: crate::autorange::AutoRange,
    /// How fast the captures it goes by come.
    pub(super) pace: crate::autorange::Pace,
    /// The settings as last seen, to tell what the operator has changed since.
    pub(super) ours: Option<Settings>,
    /// When the last capture came, or one was forced to have one to look at.
    pub(super) followed: Instant,
}

impl Default for Following {
    fn default() -> Self {
        Following { range: Default::default(), pace: Default::default(), ours: None, followed: Instant::now() }
    }
}

impl OscApp {
    pub(super) fn auto_set(&mut self) {
        self.stop_sweep(tr("Sweep stopped for auto set.").into());
        // Auto set works on the live signal.
        if self.opened.is_some() {
            self.close_capture();
            self.s.settings.running = true;
        }
        // The operator's choice of ranges: nothing follows the signal over it.
        (self.s.auto_range, self.s.auto_level) = ([false; MAX_CHANNELS], false);
        let mut auto = AutoSet::start(self.s.settings, self.started.elapsed());
        auto.ignore_crosstalk = self.s.ignore_crosstalk;
        self.s.settings = auto.wanted;
        self.auto = Some(auto);
        self.message = Some(tr("Auto set: looking for the signal…").into());
        self.reset_statistics();
    }

    pub(super) fn cancel_auto_set(&mut self) {
        if let Some(auto) = self.auto.take() {
            self.s.settings = auto.original;
            self.message = Some(tr("Auto set cancelled.").into());
        }
    }

    /// Touching a control, or stopping, takes over from auto set.
    pub(super) fn check_auto_set(&mut self) {
        let Some(auto) = &self.auto else { return };
        if self.s.settings != auto.wanted {
            self.auto = None;
            self.message = Some(tr("Auto set stopped: the settings were changed.").into());
        } else if self.started.elapsed() > auto.deadline() {
            self.cancel_auto_set();
            self.message = Some(tr("Auto set gave up: no captures arrived.").into());
        }
    }

    /// Whether something else sets the scope up or relies on how it is set, so that
    /// nothing is to follow the signal now.
    fn follow_paused(&self) -> bool {
        self.auto.is_some()
            || self.selftest.running.is_some()
            || self.bode.running.is_some()
            || self.hunt.running.is_some()
            || !self.st().running
            || self.st().trigger.mode == TrigMode::Single
            || self.core().mask().read().running
    }

    /// Your hand wins: volts/div, position or level set by anything but the following
    /// itself (a control, a key, remote control) switches that follower off.
    pub(super) fn give_way(&mut self) {
        // These put the settings back afterwards.
        if self.opened.is_some()
            || self.selftest.running.is_some()
            || self.bode.running.is_some()
            || self.hunt.running.is_some()
        {
            return;
        }
        let now = self.s.settings;
        let Some(was) = self.following.ours.replace(now) else { return };
        for c in 0..MAX_CHANNELS {
            let (a, b) = (was.ch[c], now.ch[c]);
            if a.volts_per_div != b.volts_per_div || a.offset_div != b.offset_div {
                self.s.auto_range[c] = false;
            }
        }
        let (a, b) = (was.trigger, now.trigger);
        // Not when it only moved along with the probe ratio.
        let same_scale = a.source == b.source && was.ch[a.source].scale() == now.ch[b.source].scale();
        if same_scale && (a.level != b.level || a.level2 != b.level2) {
            self.s.auto_level = false;
        }
    }

    /// Move ranges and trigger level after the signal on screen.
    pub(super) fn follow_signal(&mut self) {
        let follow = Follow { ranges: self.s.auto_range, level: self.s.auto_level };
        if self.follow_paused() || !follow.any() {
            self.following.range.rest(follow);
            self.following.pace = Default::default();
            return;
        }
        let now = self.started.elapsed();
        let Some(f) = &self.frame else { return };
        // The level alone may take its time.
        let slow = self.following.pace.frame(f, now).filter(|_| follow.ranges != [false; MAX_CHANNELS]);
        if let Some(rate) = slow {
            self.s.auto_range = [false; MAX_CHANNELS];
            self.following.pace = Default::default();
            let text = tr("Auto range switched off: this scope hands over only {} captures a second, too few to \
                           follow a signal.");
            self.message = Some(fill(text, &[&format!("{rate:.1}")]));
            return;
        }
        self.following.followed = Instant::now();
        // A level the user is holding stays where it is held.
        if self.drag.is_some() {
            return;
        }
        let next = self.following.range.frame(f, &self.s.settings, follow, now);
        // Why each change was made, for finding faults.
        let log = std::env::var_os("OWNOSCOPE_AUTORANGE_LOG").is_some();
        for note in self.following.range.take_notes() {
            if log {
                eprintln!("{note}");
            }
        }
        if let Some(s) = next {
            self.s.settings = s;
            self.following.ours = Some(s);
        }
    }

    /// In Normal mode a level beside the signal brings no captures to see that in:
    /// force one now and then.
    pub(super) fn force_for_level(&mut self) {
        if self.s.auto_level
            && !self.follow_paused()
            && self.can_force()
            && self.following.followed.elapsed().as_secs_f64() > 2.0
        {
            self.following.followed = Instant::now();
            self.force_trigger();
        }
    }

    pub(super) fn auto_set_frame(&mut self) {
        let now = self.started.elapsed();
        let (Some(auto), Some(f)) = (&mut self.auto, &self.frame) else { return };
        match auto.frame(f, now) {
            autoset::Step::Wait => {}
            autoset::Step::Apply(s) => self.s.settings = s,
            autoset::Step::Done(s, text) => {
                self.s.settings = s;
                self.message = Some(text);
                self.auto = None;
                self.identify_after_auto_set();
                self.reset_statistics();
            }
        }
    }

    pub(super) fn save_csv(&mut self) {
        let Some(f) = self.frame.clone() else {
            self.message = Some(tr("Nothing captured yet.").into());
            return;
        };
        let Some(path) = self.dialog().add_filter("CSV", &["csv"]).set_file_name("capture.csv").save_file() else {
            return;
        };
        let csv = export::to_csv(&f, self.st());
        self.report_saved(&path, std::fs::write(&path, csv));
    }

    /// Save the frame on screen in another program's format.
    pub(super) fn export_as(&mut self, format: Format) {
        let Some(f) = self.frame.clone() else {
            self.message = Some(tr("Nothing captured yet.").into());
            return;
        };
        let Some(&(_, ending, name)) = FORMATS.iter().find(|x| x.0 == format) else { return };
        let dialog = self.dialog().add_filter(name, &[ending]).set_file_name(format!("capture.{ending}"));
        let Some(path) = dialog.save_file() else { return };
        match crate::convert::convert(&f, self.st(), &self.s.logic, format) {
            Ok(bytes) => self.report_saved(&path, std::fs::write(&path, bytes)),
            Err(e) => self.message = Some(format!("Could not export: {e}")),
        }
    }

    pub(super) fn save_picture(&mut self) {
        let Some(f) = self.frame.clone() else {
            self.message = Some(tr("Nothing captured yet.").into());
            return;
        };
        let dialog = self.dialog().add_filter("SVG drawing", &["svg"]).set_file_name("capture.svg");
        let Some(path) = dialog.save_file() else { return };
        let drawing = crate::picture::svg(&f, self.st(), self.s.math);
        self.report_saved(&path, std::fs::write(&path, drawing));
    }

    /// Ask where to save a table, and write it there.
    pub(super) fn save_text(&mut self, text: String, name: &str) {
        if let Some(path) = self.dialog().add_filter("CSV", &["csv"]).set_file_name(name).save_file() {
            self.report_saved(&path, std::fs::write(&path, text));
        }
    }

    pub(super) fn load_references(&mut self) {
        if let Some(paths) = self.dialog().add_filter("CSV", &["csv"]).pick_files() {
            self.add_reference_files(&paths);
        }
    }

    /// Load saved captures as references, named after their files.
    pub(super) fn add_reference_files(&mut self, paths: &[PathBuf]) {
        let mut loaded = 0;
        let mut problems = Vec::new();
        for path in paths {
            let name = path.file_stem().unwrap_or(path.as_os_str()).to_string_lossy().into_owned();
            match read_capture(path, *self.st()) {
                Ok(c) => {
                    if self.add_reference(Some(name), Arc::new(c.frame)) {
                        loaded += 1;
                    } else {
                        problems.push(format!("all {} reference places are taken", references::MAX));
                    }
                }
                Err(e) => problems.push(format!("could not load {}: {e}", path.display())),
            }
        }
        problems.dedup();
        let mut text = format!("{loaded} reference{} loaded", if loaded == 1 { "" } else { "s" });
        for p in problems {
            text = format!("{text}; {p}");
        }
        self.message = Some(text);
    }

    pub(super) fn open_capture(&mut self) {
        let dialog = self
            .dialog()
            .add_filter("Captures", &["csv", "CSV", "bin", "BIN", "cap", "CAP", "oszi", "wav", "WAV"])
            .add_filter("All files", &["*"]);
        let Some(path) = dialog.pick_file() else {
            return;
        };
        self.open_file(&path);
    }

    /// Show the capture, or the series of captures, that a file holds.
    /// Choose a file of the Bode plot as the probe correction of a channel.
    pub(super) fn load_correction(&mut self, c: usize) {
        let Some(path) = self.dialog().add_filter("Bode plot", &["csv"]).pick_file() else { return };
        let read = std::fs::read_to_string(&path).map_err(|e| e.to_string());
        match read.and_then(|text| Correction::from_csv(&text)) {
            Ok(curve) => self.s.correction[c] = Some(Arc::new(curve)),
            Err(e) => self.message = Some(format!("could not use {}: {e}", path.display())),
        }
    }

    pub(super) fn open_file(&mut self, path: &std::path::Path) {
        match read_series(path, *self.st()) {
            Ok(mut captures) => {
                let count = captures.len();
                let frames: Vec<Arc<Frame>> = captures
                    .iter()
                    .enumerate()
                    .map(|(n, c)| {
                        let mut f = c.frame.clone();
                        // Numbered, so that each can be told from the next.
                        f.seq = n as u64 + 1;
                        Arc::new(f)
                    })
                    .collect();
                let Some(mut last) = captures.pop() else { return };
                last.frame.seq = count as u64;
                self.show_capture(last, path);
                if count > 1 {
                    self.core().send(Command::LoadTimeline(frames));
                    self.show_mark(count - 1);
                    self.message = Some(fill(
                        tr("Opened {} captures. Step through them below; Run goes back to the live signal."),
                        &[&count],
                    ));
                }
            }
            Err(e) => self.message = Some(format!("Could not open {}: {e}", path.display())),
        }
    }

    /// Put a saved capture in place of the live signal, stopped.
    pub(super) fn show_capture(&mut self, capture: export::Capture, path: &std::path::Path) {
        self.cancel_auto_set();
        self.past.scroll = None;
        self.forget_edits();
        let live = self.opened.take().map_or(*self.st(), |o| o.live);
        let name = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned();
        self.opened = Some(Opened { name: name.clone(), live });
        self.s.settings = Settings { running: false, source: live.source, ..capture.view };
        let triggered = capture.frame.triggered;
        self.frame = Some(Arc::new(capture.frame));
        self.past.history.clear();
        self.clear_looking_back();
        self.reset_statistics();
        self.analyzed = None;
        self.analyze();
        if triggered {
            self.collect_statistics();
        }
        self.message = Some(format!("Opened {name}. Run goes back to the live signal."));
    }

    /// Back from an opened capture to the live signal and the settings it had.
    pub(super) fn close_capture(&mut self) {
        let Some(opened) = self.opened.take() else { return };
        self.forget_edits();
        // The source can be changed while a file is open.
        self.s.settings = Settings { source: self.s.settings.source, ..opened.live };
        self.frame = None;
        // What was captured before the file was opened is old news.
        self.core().send(Command::ClearLatest);
        // A file's captures don't belong with the live ones.
        self.clear_looking_back();
        self.analysis = Analysis::default();
        self.analyzed = None;
        self.past.history.clear();
        self.reset_statistics();
        self.message = None;
    }

    pub(super) fn save_setup(&mut self) {
        let Some(path) = self.dialog().add_filter("Setup", &["json"]).set_file_name("setup.json").save_file() else {
            return;
        };
        let result = self.s.setup_text().map_err(std::io::Error::other).and_then(|t| std::fs::write(&path, t));
        self.report_saved(&path, result);
    }

    pub(super) fn load_setup(&mut self) {
        let Some(path) = self.dialog().add_filter("Setup", &["json"]).pick_file() else {
            return;
        };
        match Saved::read(&path) {
            Ok(setup) => {
                let mut s = self.s.with_setup(&setup);
                s.settings.running = true;
                self.take_setup(s);
                self.message = Some(format!("Setup loaded from {}", path.display()));
            }
            Err(e) => self.message = Some(format!("Could not load {}: {e}", path.display())),
        }
    }

    /// Go on with another measurement.
    pub(super) fn take_setup(&mut self, s: Saved) {
        self.close_capture();
        self.s = s;
        self.zoom_back.clear();
        self.reset_statistics();
    }

    pub(super) fn save_image(&mut self) {
        if let Some(path) = self.dialog().add_filter("PNG image", &["png"]).set_file_name("scope.png").save_file() {
            self.image_request = Some(path);
        }
    }

    pub(super) fn handle_image_request(&mut self, ctx: &egui::Context) {
        if let Some(path) = self.image_request.take() {
            self.message = Some(format!("Saving {}", path.display()));
            request_image(ctx, path, None);
        }
    }

    fn report_saved(&mut self, path: &std::path::Path, result: std::io::Result<()>) {
        self.message = Some(match result {
            Ok(()) => format!("Saved {}", path.display()),
            Err(e) => format!("Could not save {}: {e}", path.display()),
        });
    }

    pub(super) fn log_window(&mut self, ctx: &egui::Context) {
        tool_window("Device log").default_size([640.0, 360.0]).show(self, ctx, |app| &mut app.open.log, Self::log_body);
    }

    fn log_body(&mut self, ui: &mut Ui) {
        let pal = self.ui_pal();
        contents(ui, |ui| {
            let lines: Vec<String> = self.core().log_lines().read().iter().cloned().collect();
            ui_kit::group(ui, pal, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if ui.button(tr("Copy all")).clicked() {
                        ui.ctx().copy_text(lines.join("\n"));
                    }
                    if ui.button(tr("Clear")).clicked() {
                        self.core().send(Command::ClearLog);
                    }
                    ui.label(
                        RichText::new(tr("Send this text along when something with the scope doesn't work."))
                            .weak()
                            .small(),
                    );
                })
            });
            egui::ScrollArea::vertical().stick_to_bottom(true).auto_shrink([false, false]).show(ui, |ui| {
                for l in &lines {
                    ui.label(RichText::new(l).monospace().small());
                }
            });
        });
    }

    pub(super) fn handle_screenshot(&mut self, ctx: &egui::Context) {
        let Some(job) = &mut self.screenshot else { return };
        ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaintWhileHidden);
        ctx.request_repaint();
        if job.done.load(Ordering::Relaxed) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        job.frames += 1;
        // Later where asked: a slow instrument takes seconds for its first captures.
        let wait = std::env::var("OWNOSCOPE_SHOT_FRAMES").ok().and_then(|f| f.parse().ok()).unwrap_or(120);
        if job.frames >= wait && !job.requested {
            job.requested = true;
            request_image(ctx, job.path.clone(), Some(job.done.clone()));
        }
    }
}

/// All captures a file holds: this program's CSV, or a file of OWON's software.
/// `fallback` fills in what a file does not say.
pub fn read_series(path: &std::path::Path, fallback: Settings) -> Result<Vec<export::Capture>, String> {
    let data = std::fs::read(path).map_err(|e| e.to_string())?;
    if crate::vendor::recognises(&data) {
        return crate::vendor::read(&data, fallback);
    }
    if crate::signal_files::recognises(&data) {
        let signal = crate::signal_files::read(&data)?;
        return crate::signal_files::capture(signal, fallback).map(|c| vec![c]);
    }
    let text = String::from_utf8(data)
        .map_err(|_| "not a text file, nor an .oszi or WAV file, nor one of OWON's BIN or CAP files")?;
    export::from_series(&text, fallback)
}

/// The first capture of a file.
pub fn read_capture(path: &std::path::Path, fallback: Settings) -> Result<export::Capture, String> {
    read_series(path, fallback)?.into_iter().next().ok_or_else(|| "the file holds no capture".into())
}

/// Write the next frame of the window to a PNG file.
fn request_image(ctx: &egui::Context, path: PathBuf, done: Option<Arc<std::sync::atomic::AtomicBool>>) {
    let ctx2 = ctx.clone();
    ctx.request_screenshot(move |img| {
        let [w, h] = img.size;
        let mut rgba = Vec::with_capacity(w * h * 4);
        for p in &img.pixels {
            rgba.extend_from_slice(&p.to_array());
        }
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        match image::save_buffer(&path, &rgba, w as u32, h as u32, image::ColorType::Rgba8) {
            Ok(()) => eprintln!("screenshot saved to {}", path.display()),
            Err(e) => eprintln!("could not save screenshot: {e}"),
        }
        if let Some(done) = &done {
            done.store(true, Ordering::Relaxed);
        }
        ctx2.request_repaint();
    });
}
