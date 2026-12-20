//! What the program does about new releases (nothing, tell, or fetch and install with a
//! click on "Restart and update"), asking the user once, looking, saying when one is
//! out and, as chosen, fetching it in the background and putting it in place.

use super::ui_kit;
use super::*;
use crate::lang::{fill, tr};
use crate::updates::apply::{self, Route};
use crate::updates::{self, Api, Release, Version};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// How long after the start the question comes: by then it is known whether the scope
/// asks for its firmware first.
const ASK_AFTER: std::time::Duration = std::time::Duration::from_secs(2);

/// How long the new version must have run before the old files are deleted.
const CONFIRM_AFTER: std::time::Duration = std::time::Duration::from_secs(10);

/// What the user chose about new versions.
#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub(super) enum UpdateMode {
    /// Never ask GitHub.
    Off,
    /// Say when a release is out; fetch and install only when the notice's button is clicked.
    Tell,
    /// Fetch in the background, and ask once whether to restart and update.
    Automatic,
}

impl UpdateMode {
    /// From the two answers older versions kept: check, and may the notice update.
    pub(super) fn from_old(check: bool, fetch: bool) -> UpdateMode {
        match (check, fetch) {
            (false, _) => UpdateMode::Off,
            (true, false) => UpdateMode::Tell,
            (true, true) => UpdateMode::Automatic,
        }
    }

    fn name(self) -> &'static str {
        match self {
            UpdateMode::Off => "Do not check",
            UpdateMode::Tell => "Tell me only",
            UpdateMode::Automatic => "Install updates automatically",
        }
    }
}

#[derive(Default)]
pub(super) enum Check {
    #[default]
    NotYet,
    Running(mpsc::Receiver<Result<Release, String>>),
    Done(Result<Release, String>),
}

/// How a step of an update ended.
pub(super) enum Outcome {
    /// Fetched and checked (`None`: nothing to fetch, the install script does it).
    Fetched(Option<PathBuf>),
    /// Put in place; the program has to start again.
    Applied,
    /// Fetched, but not to be put in place from here (why is in the log); where the
    /// package is, shown in the file manager.
    Revealed(PathBuf, String),
    /// Needs a terminal: the command.
    Terminal(String),
    /// Nothing was changed; why.
    Failed(String),
}

/// A step running in a thread.
pub(super) struct Job {
    rx: mpsc::Receiver<Outcome>,
    /// Bytes done and in all (0 while not known).
    progress: Arc<Mutex<(u64, u64)>>,
    /// The program starts again when it is done (the click was on "Restart and update").
    restart: bool,
    /// Started on its own, in the background: no card in the way.
    quiet: bool,
}

#[derive(Default)]
pub(super) enum Work {
    #[default]
    Idle,
    Running(Job),
    /// Fetched and checked, waiting for the user's yes (the package, if there is one).
    Ready(Option<PathBuf>),
    Finished(Outcome),
}

#[derive(Default)]
pub(super) struct Updates {
    /// Only the real window asks and looks: not pictures or tests.
    pub enabled: bool,
    pub check: Check,
    pub work: Work,
    /// The question was closed without an answer: ask again at the next start.
    later: bool,
    /// The notice was closed.
    seen: bool,
    /// The old files were deleted after the new version ran.
    confirmed: bool,
}

impl Updates {
    /// The release that is newer than the running one, if one was found.
    pub fn newer(&self) -> Option<&Release> {
        match &self.check {
            Check::Done(Ok(r)) if r.version > Version::running() => Some(r),
            _ => None,
        }
    }

    /// A question of the update dialogs is open.
    pub fn asking(&self) -> bool {
        false
    }
}

fn updates_folder() -> PathBuf {
    ownoscope_core::data_folder::get().unwrap_or_else(std::env::temp_dir).join("updates")
}

impl OscApp {
    /// Once per frame.
    pub(super) fn update_notice(&mut self, ctx: &egui::Context) {
        self.confirm_new_version(ctx);
        match self.s.update_mode {
            None => self.update_question(ctx),
            Some(UpdateMode::Off) => {
                // Switched off and on again, a check that failed is tried again.
                if matches!(self.updates.check, Check::Done(Err(_))) {
                    self.updates.check = Check::NotYet;
                }
            }
            Some(mode) => {
                self.look_for_release(ctx);
                self.follow_work(ctx);
                if mode == UpdateMode::Automatic {
                    self.fetch_by_itself(ctx);
                }
                self.release_card(ctx, mode);
            }
        }
    }

    /// The new version has run for a while: the old files go.
    fn confirm_new_version(&mut self, ctx: &egui::Context) {
        if !self.updates.enabled || self.updates.confirmed {
            return;
        }
        match CONFIRM_AFTER.checked_sub(self.started.elapsed()) {
            Some(wait) => ctx.request_repaint_after(wait),
            None => {
                self.updates.confirmed = true;
                apply::confirm(&updates_folder(), env!("CARGO_PKG_VERSION"));
            }
        }
    }

    fn look_for_release(&mut self, ctx: &egui::Context) {
        match &self.updates.check {
            Check::NotYet if self.updates.enabled => {
                let (tx, rx) = mpsc::channel();
                let ctx = ctx.clone();
                let prereleases = self.s.update_prereleases;
                std::thread::spawn(move || {
                    let _ = tx.send(updates::check(&Api::github(), prereleases));
                    ctx.request_repaint();
                });
                self.updates.check = Check::Running(rx);
            }
            Check::Running(rx) => {
                let result = match rx.try_recv() {
                    Ok(r) => r,
                    Err(mpsc::TryRecvError::Empty) => return,
                    Err(mpsc::TryRecvError::Disconnected) => Err("the check stopped unexpectedly".into()),
                };
                self.core().log(match &result {
                    Ok(r) => format!("latest release: {}", r.version),
                    Err(e) => format!("could not check for a new release: {e}"),
                });
                self.updates.check = Check::Done(result);
            }
            _ => {}
        }
    }

    /// Whether something runs that an update must not interrupt.
    fn busy_for_update(&self) -> bool {
        self.recording()
            || self.bode.running.is_some()
            || self.logger.logging
            || self.declog.job.is_some()
            || self.declog.awake.is_some()
    }

    /// Takes in the end of a step that was started.
    fn follow_work(&mut self, ctx: &egui::Context) {
        let Work::Running(job) = &self.updates.work else { return };
        let outcome = match job.rx.try_recv() {
            Ok(o) => o,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => Outcome::Failed("the update stopped unexpectedly".into()),
        };
        let restart = job.restart;
        self.core().log(match &outcome {
            Outcome::Fetched(Some(p)) => format!("update fetched and checked: {}", p.display()),
            Outcome::Fetched(None) => "update ready (the install script fetches it)".to_string(),
            Outcome::Applied => "update put in place".to_string(),
            Outcome::Revealed(p, why) => format!("update fetched, not applied ({why}): {}", p.display()),
            Outcome::Terminal(_) => "update needs a terminal".to_string(),
            Outcome::Failed(e) => format!("update failed, nothing changed: {}", e.lines().last().unwrap_or("")),
        });
        self.updates.work = match outcome {
            Outcome::Fetched(package) => Work::Ready(package),
            Outcome::Applied if restart => {
                self.restart_into_new(ctx);
                Work::Finished(Outcome::Applied)
            }
            // A failure of the background fetch is said on the card, which then shows.
            other => Work::Finished(other),
        };
    }

    fn restart_into_new(&mut self, ctx: &egui::Context) {
        if let Ok(exe) = std::env::current_exe() {
            apply::relaunch(&exe);
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    /// The level "automatic": fetch the release found, without a click.
    fn fetch_by_itself(&mut self, ctx: &egui::Context) {
        if !self.updates.enabled || !matches!(self.updates.work, Work::Idle) {
            return;
        }
        if let Some(release) = self.updates.newer().cloned() {
            self.start_update(ctx, release, None, false, true, false);
        }
    }

    /// Fetch `release` (unless `package` is already here) and, if `apply`, put it in
    /// place. `restart`: start the program again afterwards.
    fn start_update(
        &mut self,
        ctx: &egui::Context,
        release: Release,
        package: Option<PathBuf>,
        apply_it: bool,
        quiet: bool,
        restart: bool,
    ) {
        let folder = updates_folder();
        let progress = Arc::new(Mutex::new((0u64, 0u64)));
        let (tx, rx) = mpsc::channel();
        let (ctx, shared) = (ctx.clone(), progress.clone());
        std::thread::spawn(move || {
            let outcome = update_steps(&release, package, apply_it, &folder, &ctx, &shared);
            let _ = tx.send(outcome);
            ctx.request_repaint();
        });
        self.updates.work = Work::Running(Job { rx, progress, restart, quiet });
    }

    fn update_question(&mut self, ctx: &egui::Context) {
        if !self.updates.enabled || self.updates.later {
            return;
        }
        if let Some(wait) = ASK_AFTER.checked_sub(self.started.elapsed()) {
            ctx.request_repaint_after(wait);
            return;
        }
        // One question at a time.
        if matches!(self.status(), Status::NeedFirmware(_)) && !self.firmware_dismissed {
            return;
        }
        self.draw_update_question(ctx);
    }

    fn draw_update_question(&mut self, ctx: &egui::Context) {
        let mut answer = None;
        let modal =
            ui_kit::dialog(ctx, egui::Id::unique("update question"), 500.0, tr("New versions of OWNO Scope"), |ui| {
                ui.label(tr("OWNO Scope can ask GitHub each time it starts whether a newer version is out. \
                 Only the version number is asked for. What should it do when there is one?"));
                ui.add_space(6.0);
                ui.label(RichText::new(tr("Tell me only")).strong());
                ui.label(tr(
                    "Shows the release notes and a link; fetches and installs only when you click Update now.",
                ));
                ui.add_space(4.0);
                ui.label(RichText::new(tr("Install updates automatically")).strong());
                ui.label(tr("Fetches the new version in the background and asks once: restart and update now? \
                 It never restarts on its own."));
                ui.add_space(6.0);
                ui.label(tr("Packages come from the project's release page only and are checked against the \
                 release's SHA256SUMS; if anything fails, the version you have stays. A hacked release page \
                 would not be noticed by the check. To get a version yourself, visit:"));
                ui.hyperlink(updates::RELEASES);
                ui.add_space(6.0);
                ui.label(RichText::new(tr("You can change this later under Settings → About OWNO Scope.")).weak());
                ui.add_space(10.0);
                ui.horizontal_wrapped(|ui| {
                    if ui.button(RichText::new(tr("Install updates automatically")).semibold()).clicked() {
                        answer = Some(UpdateMode::Automatic);
                    }
                    if ui.button(tr("Tell me only")).clicked() {
                        answer = Some(UpdateMode::Tell);
                    }
                    if ui.button(tr("Do not check")).clicked() {
                        answer = Some(UpdateMode::Off);
                    }
                });
            });
        match answer {
            Some(a) => self.s.update_mode = Some(a),
            None => self.updates.later = modal.should_close(),
        }
    }

    /// The small line in a corner while the background fetch runs.
    fn fetch_line(&self, ctx: &egui::Context, release: &Release, job: &Job) {
        let (done, total) = job.progress.lock().map(|p| *p).unwrap_or_default();
        let text = if total > 0 {
            fill(
                tr("Fetching OWNO Scope {}… {} %"),
                &[&release.version, &(done.saturating_mul(100).checked_div(total).unwrap_or(0))],
            )
        } else {
            fill(tr("Fetching OWNO Scope {}…"), &[&release.version])
        };
        egui::Area::new(egui::Id::unique("update fetch line"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::RIGHT_BOTTOM, vec2(-12.0, -12.0))
            .show(ctx, |ui| {
                ui.label(RichText::new(text).weak().small());
            });
    }

    /// A card in the corner while a newer version is out and it has not been closed.
    fn release_card(&mut self, ctx: &egui::Context, mode: UpdateMode) {
        let Some(release) = self.updates.newer().filter(|_| !self.updates.seen).cloned() else { return };
        if let Work::Running(job) = &self.updates.work
            && job.quiet
        {
            self.fetch_line(ctx, &release, job);
            return;
        }
        let busy = matches!(self.updates.work, Work::Running(..));
        let waiting = self.busy_for_update();
        let (mut close, mut start, mut go) = (false, false, false);
        let pal = self.ui_pal();
        let ready = matches!(self.updates.work, Work::Ready(_));
        egui::Area::new(egui::Id::unique("new release"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::RIGHT_TOP, vec2(-12.0, 52.0))
            .show(ctx, |ui| {
                ui_kit::dialog_frame(ui.style()).show(ui, |ui| {
                    ui.set_width(340.0);
                    if ready {
                        ui_kit::title(ui, &fill(tr("OWNO Scope {} is ready"), &[&release.version]));
                        ui.label(tr("Restart and update now?"));
                    } else {
                        ui_kit::title(ui, &fill(tr("OWNO Scope {} is available"), &[&release.version]));
                    }
                    ui.label(fill(tr("You are running version {}."), &[&Version::running()]));
                    if release.prerelease {
                        ui.label(
                            RichText::new(tr("A pre-release: its new functions still need polishing."))
                                .color(pal.overload),
                        );
                    }
                    if !release.notes.is_empty() {
                        ui.add_space(6.0);
                        egui::ScrollArea::vertical().max_height(150.0).id_salt("release notes").show(ui, |ui| {
                            ui.label(RichText::new(&release.notes).weak());
                        });
                    }
                    ui.add_space(8.0);
                    match &self.updates.work {
                        Work::Idle | Work::Ready(_) => {}
                        Work::Running(job) => {
                            let (done, total) = job.progress.lock().map(|p| *p).unwrap_or_default();
                            if total > 0 {
                                let text = fill(tr("Downloading… {} of {} MB"), &[&(done >> 20), &(total >> 20)]);
                                ui.add(egui::ProgressBar::new(done as f32 / total as f32).text(text));
                            } else {
                                ui.label(tr("Updating… a password may be asked for in another window."));
                                ui.add(egui::ProgressBar::new(0.0).animate(true));
                            }
                        }
                        Work::Finished(Outcome::Revealed(path, why)) => {
                            ui.label(fill(tr("Not updated from here: {}"), &[why]));
                            ui.label(tr(
                                "Downloaded and checked against SHA256SUMS. It is in the folder that opened: \
                             quit OWNO Scope and open it there.",
                            ));
                            ui.label(RichText::new(path.display().to_string()).weak().small());
                        }
                        Work::Finished(Outcome::Applied | Outcome::Fetched(_)) => {
                            ui.label(tr("Updated. Restart OWNO Scope to use the new version."));
                        }
                        Work::Finished(Outcome::Terminal(command)) => {
                            ui.label(tr("This needs a password and a terminal. Run, and then restart:"));
                            let mut text = command.clone();
                            ui.add(
                                egui::TextEdit::singleline(&mut text)
                                    .font(egui::TextStyle::Monospace)
                                    .desired_width(f32::INFINITY),
                            );
                            if ui.small_button(tr("Copy command")).clicked() {
                                ui.ctx().copy_text(command.clone());
                            }
                        }
                        Work::Finished(Outcome::Failed(why)) => {
                            ui.label(
                                RichText::new(tr("The update failed; the version you have stays.")).color(pal.overload),
                            );
                            let tail: Vec<&str> = why.lines().rev().take(6).collect();
                            ui.label(
                                RichText::new(tail.into_iter().rev().collect::<Vec<_>>().join("\n")).weak().small(),
                            );
                        }
                    }
                    ui.add_space(6.0);
                    let applied = matches!(self.updates.work, Work::Finished(Outcome::Applied));
                    ui.horizontal_wrapped(|ui| {
                        if applied {
                            go = ui.button(RichText::new(tr("Restart now")).semibold()).clicked();
                        } else if ready {
                            let b = ui.add_enabled(
                                !waiting,
                                egui::Button::new(RichText::new(tr("Restart and update")).semibold()),
                            );
                            go = b.clicked();
                            if waiting {
                                b.on_disabled_hover_text(tr("Waits until the recording, sweep or log has ended."));
                            }
                        } else if mode == UpdateMode::Tell
                            && !busy
                            && !matches!(
                                self.updates.work,
                                Work::Finished(Outcome::Revealed(..) | Outcome::Terminal(_))
                            )
                        {
                            let label = if matches!(self.updates.work, Work::Finished(Outcome::Failed(_))) {
                                tr("Try again")
                            } else {
                                tr("Update now")
                            };
                            start = ui.button(RichText::new(label).semibold()).clicked();
                        } else if mode == UpdateMode::Automatic
                            && !busy
                            && matches!(self.updates.work, Work::Finished(Outcome::Failed(_)))
                        {
                            start = ui.button(RichText::new(tr("Try again")).semibold()).clicked();
                        }
                        ui.hyperlink_to(tr("Download page"), release.version.page())
                            .on_hover_text(release.version.page());
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add_enabled_ui(!busy, |ui| {
                                close = ui.button(if applied || ready { tr("Later") } else { tr("Close") }).clicked();
                            });
                        });
                    });
                });
            });
        self.updates.seen |= close;
        if start {
            // A click on Update now: fetch, put in place, and ask to restart.
            self.start_update(ctx, release, None, true, false, false);
        } else if go {
            match std::mem::take(&mut self.updates.work) {
                Work::Ready(package) => self.start_update(ctx, release, package, true, false, true),
                _ => self.restart_into_new(ctx),
            }
        }
    }

    /// The rows in Settings.
    pub(super) fn update_rows(&mut self, ui: &mut Ui) {
        let pal = self.ui_pal();
        let mut mode = self.s.update_mode.unwrap_or(UpdateMode::Off);
        let options =
            [UpdateMode::Off, UpdateMode::Tell, UpdateMode::Automatic].map(|m| (m, RichText::new(tr(m.name()))));
        ui.label(tr("New versions"));
        if ui_kit::segmented_hints(
            ui,
            pal,
            &mut mode,
            &options,
            &[
                tr("Nothing is asked from GitHub."),
                tr(
                    "Asks GitHub for the latest version at the start and says when there is one. Nothing is fetched before you click Update now.",
                ),
                tr(
                    "Fetches a new version in the background and asks once whether to restart and update. The package is checked against the release's SHA256SUMS.",
                ),
            ],
        ) {
            self.s.update_mode = Some(mode);
            // The main window does the looking.
            ui.ctx().request_repaint_of(egui::ViewportId::ROOT);
        }
        if mode != UpdateMode::Off {
            if ui_kit::toggle_row(ui, pal, &mut self.s.update_prereleases, tr("Include pre-releases"))
                .on_hover_text(tr("Releases marked as pre-releases (0.6.1 style) are unstable development versions."))
                .changed()
            {
                // Looked for again, with the new rule.
                self.updates.check = Check::NotYet;
                self.updates.seen = false;
                ui.ctx().request_repaint_of(egui::ViewportId::ROOT);
            }
            match &self.updates.check {
                Check::Done(Err(e)) => {
                    ui.label(RichText::new(fill(tr("Could not check: {}"), &[e])).color(pal.overload));
                }
                Check::Done(Ok(_)) => match self.updates.newer() {
                    Some(r) => {
                        ui.label(fill(tr("OWNO Scope {} is available"), &[&r.version]));
                    }
                    None => {
                        ui.label(RichText::new(tr("This is the latest version.")).weak());
                    }
                },
                Check::Running(_) => {
                    ui.label(RichText::new(tr("Checking…")).weak());
                }
                Check::NotYet => {}
            }
        }
        let page = self.updates.newer().map_or_else(|| updates::RELEASES.to_string(), |r| r.version.page());
        ui.hyperlink_to(tr("Download page"), &page).on_hover_text(&page);
    }
}

/// What the thread of an update does: fetch (unless `package` is there), and put in place
/// if asked to.
fn update_steps(
    release: &Release,
    package: Option<PathBuf>,
    apply_it: bool,
    folder: &std::path::Path,
    ctx: &egui::Context,
    shared: &Arc<Mutex<(u64, u64)>>,
) -> Outcome {
    let route = apply::route();
    if route == Route::Script {
        if !apply_it {
            return Outcome::Fetched(None);
        }
        return match updates::install(release.version, folder) {
            updates::Install::Done(_) => Outcome::Applied,
            updates::Install::Terminal(command) => Outcome::Terminal(command),
            updates::Install::Failed(said) => Outcome::Failed(said),
        };
    }
    let Some(platform) = updates::own_platform() else {
        return Outcome::Failed("there is no package for this system".into());
    };
    let package = match package {
        Some(p) => p,
        None => {
            let mut tell = |done, total| {
                if let Ok(mut p) = shared.lock() {
                    *p = (done, total);
                }
                ctx.request_repaint();
            };
            match updates::download(&Api::github(), release, platform, folder, &mut tell) {
                Ok(p) => p,
                Err(e) => return Outcome::Failed(e),
            }
        }
    };
    if let Route::Manual(why) = &route {
        if apply_it {
            let _ = updates::reveal(&package);
            return Outcome::Revealed(package, why.clone());
        }
        return Outcome::Fetched(Some(package));
    }
    if !apply_it {
        return Outcome::Fetched(Some(package));
    }
    match apply::apply(apply::Os::this(), &route, &package, &release.version.to_string(), folder) {
        Ok(()) => Outcome::Applied,
        Err(e) => Outcome::Failed(e),
    }
}

/// For a picture (`OWNOSCOPE_DIALOG=update`): a made-up newer release; with `ready`, the
/// card of a package fetched, waiting for the yes.
pub(super) fn picture(app: &mut OscApp, ready: bool) {
    app.s.update_mode = Some(UpdateMode::Automatic);
    if ready {
        app.updates.work = Work::Ready(None);
    }
    app.updates.check = Check::Done(Ok(Release {
        version: Version::parse("0.7.1").expect("a version"),
        prerelease: true,
        notes: "New in 0.7.1:\n- Updating from the notice\n- More audio tests\n\nThe new functions need polishing and the usability must improve.".into(),
        assets: vec![],
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Draw a few frames; a version made up for the check, which never runs here.
    #[test]
    fn question_card_and_preferences_draw_in_every_state() {
        let ctx = egui::Context::default();
        let mut s = Saved::default();
        s.settings.source = SourcePref::Demo;
        let mut app = OscApp::build(&ctx, s, None);
        app.open.settings = true;
        app.prefs.section = theme::Section::About;
        let draw = |app: &mut OscApp| {
            for _ in 0..3 {
                let input = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, [900.0, 560.0].into())),
                    ..Default::default()
                };
                let mut output = ctx.run_ui(input, |ui| {
                    app.draw(ui);
                    if app.s.update_mode.is_none() {
                        app.draw_update_question(ui.ctx());
                    }
                });
                assert!(!output.shapes.is_empty());
                output.textures_delta.clear();
            }
        };
        draw(&mut app);
        assert_eq!(app.s.update_mode, None, "no answer without a click");
        let release = |v: Version, prerelease| Release {
            version: v,
            prerelease,
            notes: "- a new thing\n- another".into(),
            assets: vec![],
        };
        for check in
            [Check::NotYet, Check::Done(Err("no network".into())), Check::Done(Ok(release(Version::running(), false)))]
        {
            app.s.update_mode = Some(UpdateMode::Tell);
            app.updates.check = check;
            draw(&mut app);
            assert_eq!(app.updates.newer(), None);
        }
        let newer = Version::parse("99.0.0").unwrap();
        for pre in [false, true] {
            app.updates.check = Check::Done(Ok(release(newer, pre)));
            for mode in [UpdateMode::Tell, UpdateMode::Automatic] {
                app.s.update_mode = Some(mode);
                for work in [
                    Work::Idle,
                    Work::Ready(None),
                    Work::Finished(Outcome::Revealed("/tmp/x.zip".into(), "why".into())),
                    Work::Finished(Outcome::Applied),
                    Work::Finished(Outcome::Terminal("sh 'x'".into())),
                    Work::Finished(Outcome::Failed("a\nb".into())),
                ] {
                    app.updates.work = work;
                    draw(&mut app);
                }
            }
            assert_eq!(app.updates.newer().map(|r| r.version), Some(newer));
        }
        app.updates.work = Work::Idle;
        app.s.update_mode = Some(UpdateMode::Off);
        app.updates.check = Check::Done(Err("no network".into()));
        draw(&mut app);
        assert!(matches!(app.updates.check, Check::NotYet));
        app.close();
    }

    #[test]
    fn the_old_two_answers_become_three_levels() {
        for (check, fetch, mode) in [
            (false, false, UpdateMode::Off),
            (false, true, UpdateMode::Off),
            (true, false, UpdateMode::Tell),
            (true, true, UpdateMode::Automatic),
        ] {
            let old = format!(r#"{{"version": 1, "check_updates": {check}, "update_fetch": {fetch}}}"#);
            let saved: Saved = serde_json::from_str(&old).unwrap();
            assert_eq!(saved.migrate().unwrap().update_mode, Some(mode));
        }
        let unasked: Saved = serde_json::from_str(r#"{"version": 1}"#).unwrap();
        assert_eq!(unasked.migrate().unwrap().update_mode, None);
        // Saved again, only the new choice is written.
        let text = serde_json::to_string(&Saved { update_mode: Some(UpdateMode::Tell), ..Saved::default() }).unwrap();
        assert!(text.contains("\"update_mode\":\"Tell\"") && !text.contains("check_updates"), "{text}");
    }

    #[test]
    fn a_setup_file_does_not_switch_the_check_on() {
        let s = Saved { update_mode: Some(UpdateMode::Automatic), ..Saved::default() };
        let text = serde_json::to_string(&s).unwrap();
        // The program's own storage keeps it.
        assert_eq!(serde_json::from_str::<Saved>(&text).unwrap().update_mode, Some(UpdateMode::Automatic));
        let path = std::env::temp_dir().join(format!("ownoscope-updates-{}.json", std::process::id()));
        std::fs::write(&path, text).unwrap();
        assert_eq!(Saved::read(&path).unwrap().update_mode, None);
        let _ = std::fs::remove_file(path);
    }
}
