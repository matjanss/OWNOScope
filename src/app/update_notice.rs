//! Asking whether to look for new releases, looking, saying when one is out and, if the
//! user allowed it, fetching and installing it when they click Update.

use super::ui_kit;
use super::*;
use crate::lang::{fill, tr};
use crate::updates::{self, Api, Release, Version};
use std::sync::{Arc, Mutex};

/// How long after the start the question comes: by then it is known whether the scope
/// asks for its firmware first.
const ASK_AFTER: std::time::Duration = std::time::Duration::from_secs(2);

#[derive(Default)]
pub(super) enum Check {
    #[default]
    NotYet,
    Running(mpsc::Receiver<Result<Release, String>>),
    Done(Result<Release, String>),
}

/// How an update ended.
pub(super) enum Outcome {
    /// Fetched and checked (macOS, Windows); where the package is.
    Downloaded(std::path::PathBuf),
    /// Installed by the script (Linux, FreeBSD).
    Installed,
    /// Needs a terminal: the command.
    Terminal(String),
    /// Nothing was changed; why.
    Failed(String),
}

#[derive(Default)]
pub(super) enum Work {
    #[default]
    Idle,
    /// Bytes done and in all (0 while not known), shared with the thread.
    Running(mpsc::Receiver<Outcome>, Arc<Mutex<(u64, u64)>>),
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
    /// The second question (may the notice update the program?) is open.
    fetch_question: bool,
    /// The notice was closed.
    seen: bool,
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
        self.fetch_question
    }
}

impl OscApp {
    /// Once per frame.
    pub(super) fn update_notice(&mut self, ctx: &egui::Context) {
        if self.updates.fetch_question {
            self.draw_fetch_question(ctx);
        }
        match self.s.check_updates {
            None => self.update_question(ctx),
            Some(true) => {
                self.look_for_release(ctx);
                self.follow_work();
                self.release_card(ctx);
            }
            // Switched off and on again, a check that failed is tried again.
            Some(false) => {
                if matches!(self.updates.check, Check::Done(Err(_))) {
                    self.updates.check = Check::NotYet;
                }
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

    /// Takes in the end of an update that was started.
    fn follow_work(&mut self) {
        let Work::Running(rx, _) = &self.updates.work else { return };
        let outcome = match rx.try_recv() {
            Ok(o) => o,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => Outcome::Failed("the update stopped unexpectedly".into()),
        };
        self.core().log(match &outcome {
            Outcome::Downloaded(p) => format!("update downloaded and checked: {}", p.display()),
            Outcome::Installed => "update installed".to_string(),
            Outcome::Terminal(_) => "update needs a terminal".to_string(),
            Outcome::Failed(e) => format!("update failed, nothing changed: {}", e.lines().last().unwrap_or("")),
        });
        self.updates.work = Work::Finished(outcome);
    }

    /// Fetch and install `release`; only from a click.
    fn start_update(&mut self, ctx: &egui::Context, release: Release) {
        let folder = ownoscope_core::data_folder::get().unwrap_or_else(std::env::temp_dir).join("updates");
        let progress = Arc::new(Mutex::new((0u64, 0u64)));
        let (tx, rx) = mpsc::channel();
        let (ctx, shared) = (ctx.clone(), progress.clone());
        std::thread::spawn(move || {
            let outcome = match updates::own_platform() {
                Some(platform) => {
                    let mut tell = |done, total| {
                        if let Ok(mut p) = shared.lock() {
                            *p = (done, total);
                        }
                        ctx.request_repaint();
                    };
                    match updates::download(&Api::github(), &release, platform, &folder, &mut tell) {
                        Ok(path) => {
                            let _ = updates::reveal(&path);
                            Outcome::Downloaded(path)
                        }
                        Err(e) => Outcome::Failed(e),
                    }
                }
                None => match updates::install(release.version, &folder) {
                    updates::Install::Done(_) => Outcome::Installed,
                    updates::Install::Terminal(command) => Outcome::Terminal(command),
                    updates::Install::Failed(said) => Outcome::Failed(said),
                },
            };
            let _ = tx.send(outcome);
            ctx.request_repaint();
        });
        self.updates.work = Work::Running(rx, progress);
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
        let modal = ui_kit::dialog(
            ctx,
            egui::Id::unique("update question"),
            480.0,
            tr("Check for new versions at startup?"),
            |ui| {
                ui.label(tr("OWNO Scope can ask GitHub each time it starts whether a newer version is out, \
                 and tell you if there is one."));
                ui.add_space(6.0);
                ui.label(tr("Only the version number is asked for; nothing is downloaded by the check. \
                 To get a new version yourself, visit:"));
                ui.hyperlink(updates::RELEASES);
                ui.add_space(6.0);
                ui.label(RichText::new(tr("You can change this later under Settings → About OWNO Scope.")).weak());
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.button(RichText::new(tr("Check at startup")).semibold()).clicked() {
                        answer = Some(true);
                    }
                    if ui.button(tr("Do not check")).clicked() {
                        answer = Some(false);
                    }
                });
            },
        );
        match answer {
            Some(a) => {
                self.s.check_updates = answer;
                self.updates.fetch_question = a;
            }
            None => self.updates.later = modal.should_close(),
        }
    }

    /// The second question, after "check at startup": may the notice also update?
    fn draw_fetch_question(&mut self, ctx: &egui::Context) {
        let mut answer = None;
        ui_kit::dialog(
            ctx,
            egui::Id::unique("update fetch question"),
            480.0,
            tr("Update from the notice too?"),
            |ui| {
                ui.label(tr("When a new version is out, the notice shows its release notes. It can also fetch and \
                 install it for you, but only when you click Update there."));
                ui.add_space(6.0);
                ui.label(tr("The package comes from the project's release page only and is checked against the \
                 release's SHA256SUMS; if anything fails, the version you have stays. Nothing restarts without \
                 asking."));
                ui.add_space(6.0);
                ui.label(
                    RichText::new(tr("Otherwise the notice only links to the download page. You can change \
                 this under Settings → About OWNO Scope."))
                    .weak(),
                );
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.button(RichText::new(tr("Allow updating from here")).semibold()).clicked() {
                        answer = Some(true);
                    }
                    if ui.button(tr("Tell me only")).clicked() {
                        answer = Some(false);
                    }
                });
            },
        );
        if let Some(a) = answer {
            self.s.update_fetch = a;
            self.updates.fetch_question = false;
        }
    }

    /// A card in the corner while a newer version is out and it has not been closed.
    fn release_card(&mut self, ctx: &egui::Context) {
        let Some(release) = self.updates.newer().filter(|_| !self.updates.seen).cloned() else { return };
        let busy = matches!(self.updates.work, Work::Running(..));
        let (mut close, mut start, mut restart) = (false, false, false);
        let can_update = self.s.update_fetch;
        let pal = self.ui_pal();
        egui::Area::new(egui::Id::unique("new release"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::RIGHT_TOP, vec2(-12.0, 52.0))
            .show(ctx, |ui| {
                ui_kit::dialog_frame(ui.style()).show(ui, |ui| {
                    ui.set_width(340.0);
                    ui_kit::title(ui, &fill(tr("OWNO Scope {} is available"), &[&release.version]));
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
                        Work::Idle => {}
                        Work::Running(_, progress) => {
                            let (done, total) = progress.lock().map(|p| *p).unwrap_or_default();
                            if updates::own_platform().is_none() {
                                ui.label(tr("Installing… a password may be asked for in another window."));
                                ui.add(egui::ProgressBar::new(0.0).animate(true));
                            } else if total > 0 {
                                let text = fill(tr("Downloading… {} of {} MB"), &[&(done >> 20), &(total >> 20)]);
                                ui.add(egui::ProgressBar::new(done as f32 / total as f32).text(text));
                            } else {
                                ui.label(tr("Downloading…"));
                            }
                        }
                        Work::Finished(Outcome::Downloaded(path)) => {
                            ui.label(tr(
                                "Downloaded and checked against SHA256SUMS. It is in the folder that opened: \
                             quit OWNO Scope and open it there.",
                            ));
                            ui.label(RichText::new(path.display().to_string()).weak().small());
                        }
                        Work::Finished(Outcome::Installed) => {
                            ui.label(tr("Installed. Restart OWNO Scope to use the new version."));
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
                    let installed = matches!(self.updates.work, Work::Finished(Outcome::Installed));
                    ui.horizontal_wrapped(|ui| {
                        if installed && cfg!(unix) {
                            restart = ui.button(RichText::new(tr("Restart now")).semibold()).clicked();
                        } else if can_update
                            && !busy
                            && !matches!(
                                self.updates.work,
                                Work::Finished(Outcome::Downloaded(_) | Outcome::Terminal(_) | Outcome::Installed)
                            )
                        {
                            let label = if matches!(self.updates.work, Work::Finished(Outcome::Failed(_))) {
                                tr("Try again")
                            } else {
                                tr("Update now")
                            };
                            start = ui.button(RichText::new(label).semibold()).clicked();
                        }
                        ui.hyperlink_to(tr("Download page"), release.version.page())
                            .on_hover_text(release.version.page());
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add_enabled_ui(!busy, |ui| {
                                close = ui.button(if installed { tr("Later") } else { tr("Close") }).clicked();
                            });
                        });
                    });
                });
            });
        self.updates.seen |= close;
        if start {
            self.start_update(ctx, release);
        }
        if restart {
            restart_program();
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    /// The rows in Settings.
    pub(super) fn update_rows(&mut self, ui: &mut Ui) {
        let pal = self.ui_pal();
        let mut on = self.s.check_updates == Some(true);
        if ui_kit::toggle_row(ui, pal, &mut on, tr("Check for new versions at startup"))
            .on_hover_text(tr("Asks GitHub for the latest version. Nothing is downloaded by the check."))
            .changed()
        {
            self.s.check_updates = Some(on);
            // The main window does the looking.
            ui.ctx().request_repaint_of(egui::ViewportId::ROOT);
        }
        if on {
            if ui_kit::toggle_row(ui, pal, &mut self.s.update_fetch, tr("Allow updating from the notice"))
                .on_hover_text(tr("The notice gets an Update button. It downloads only when you click it, checks the \
                 package against the release's SHA256SUMS and asks before restarting."))
                .changed()
            {
                ui.ctx().request_repaint_of(egui::ViewportId::ROOT);
            }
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

/// For a picture (`OWNOSCOPE_DIALOG=update`): a made-up newer release, or the second question.
pub(super) fn picture(app: &mut OscApp, question: bool) {
    app.s.check_updates = Some(true);
    app.s.update_fetch = true;
    app.updates.fetch_question = question;
    app.updates.check = Check::Done(Ok(Release {
        version: Version::parse("0.7.1").expect("a version"),
        prerelease: true,
        notes: "New in 0.7.1:\n- Updating from the notice\n- More audio tests\n\nThe new functions need polishing and the usability must improve.".into(),
        assets: vec![],
    }));
}

/// Start the program again once this one has closed, so that the scope is free: only
/// where a package was installed over the running one.
fn restart_program() {
    #[cfg(unix)]
    if let Ok(exe) = std::env::current_exe() {
        // Linux names a replaced file so.
        let exe = exe.to_string_lossy().trim_end_matches(" (deleted)").to_string();
        let _ = std::process::Command::new("sh")
            .args(["-c", "sleep 2; exec \"$0\"", &exe])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
    }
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
                    if app.s.check_updates.is_none() {
                        app.draw_update_question(ui.ctx());
                    }
                });
                assert!(!output.shapes.is_empty());
                output.textures_delta.clear();
            }
        };
        draw(&mut app);
        assert_eq!(app.s.check_updates, None, "no answer without a click");
        let release = |v: Version, prerelease| Release {
            version: v,
            prerelease,
            notes: "- a new thing\n- another".into(),
            assets: vec![],
        };
        for check in
            [Check::NotYet, Check::Done(Err("no network".into())), Check::Done(Ok(release(Version::running(), false)))]
        {
            app.s.check_updates = Some(true);
            app.updates.check = check;
            draw(&mut app);
            assert_eq!(app.updates.newer(), None);
        }
        let newer = Version::parse("99.0.0").unwrap();
        for pre in [false, true] {
            app.updates.check = Check::Done(Ok(release(newer, pre)));
            app.s.update_fetch = true;
            for work in [
                Work::Idle,
                Work::Finished(Outcome::Downloaded("/tmp/x.zip".into())),
                Work::Finished(Outcome::Installed),
                Work::Finished(Outcome::Terminal("sh 'x'".into())),
                Work::Finished(Outcome::Failed("a\nb".into())),
            ] {
                app.updates.work = work;
                draw(&mut app);
            }
            assert_eq!(app.updates.newer().map(|r| r.version), Some(newer));
        }
        app.updates.work = Work::Idle;
        app.updates.fetch_question = true;
        draw(&mut app);
        app.updates.fetch_question = false;
        app.s.check_updates = Some(false);
        app.updates.check = Check::Done(Err("no network".into()));
        draw(&mut app);
        assert!(matches!(app.updates.check, Check::NotYet));
        app.close();
    }

    #[test]
    fn a_setup_file_does_not_switch_the_check_on() {
        let s = Saved { check_updates: Some(true), ..Saved::default() };
        let text = serde_json::to_string(&s).unwrap();
        // The program's own storage keeps it.
        assert_eq!(serde_json::from_str::<Saved>(&text).unwrap().check_updates, Some(true));
        let path = std::env::temp_dir().join(format!("ownoscope-updates-{}.json", std::process::id()));
        std::fs::write(&path, text).unwrap();
        assert_eq!(Saved::read(&path).unwrap().check_updates, None);
        let _ = std::fs::remove_file(path);
    }
}
