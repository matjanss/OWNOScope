//! Asking whether to look for new releases, looking, and saying when one is out.

use super::ui_kit;
use super::*;
use crate::lang::{fill, tr};
use crate::updates::{self, Version};

/// How long after the start the question comes: by then it is known whether the scope
/// asks for its firmware first.
const ASK_AFTER: std::time::Duration = std::time::Duration::from_secs(2);

#[derive(Default)]
pub(super) enum Check {
    #[default]
    NotYet,
    Running(mpsc::Receiver<Result<Version, String>>),
    Done(Result<Version, String>),
}

#[derive(Default)]
pub(super) struct Updates {
    /// Only the real window asks and looks: not pictures or tests.
    pub enabled: bool,
    pub check: Check,
    /// The question was closed without an answer: ask again at the next start.
    later: bool,
    /// The notice was closed.
    seen: bool,
}

impl Updates {
    /// The release that is newer than the running one, if one was found.
    pub fn newer(&self) -> Option<Version> {
        match &self.check {
            Check::Done(Ok(v)) if *v > Version::running() => Some(*v),
            _ => None,
        }
    }
}

impl OscApp {
    /// Once per frame.
    pub(super) fn update_notice(&mut self, ctx: &egui::Context) {
        match self.s.check_updates {
            None => self.update_question(ctx),
            Some(true) => {
                self.look_for_release(ctx);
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
                std::thread::spawn(move || {
                    let _ = tx.send(updates::latest());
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
                self.shared.log(match &result {
                    Ok(v) => format!("latest release: {v}"),
                    Err(e) => format!("could not check for a new release: {e}"),
                });
                self.updates.check = Check::Done(result);
            }
            _ => {}
        }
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
        if matches!(*self.shared.status.lock().unwrap(), Status::NeedFirmware(_)) && !self.firmware_dismissed {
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
                ui.label(tr("Nothing is downloaded or updated by the program. To get a new version, visit:"));
                ui.hyperlink(updates::RELEASES);
                ui.add_space(6.0);
                ui.label(RichText::new(tr("You can change this later under Preferences → About OWNO Scope.")).weak());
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
            Some(_) => self.s.check_updates = answer,
            None => self.updates.later = modal.should_close(),
        }
    }

    /// A card in the corner while a newer version is out and it has not been closed.
    fn release_card(&mut self, ctx: &egui::Context) {
        let Some(version) = self.updates.newer().filter(|_| !self.updates.seen) else { return };
        let mut close = false;
        egui::Area::new(egui::Id::unique("new release"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::RIGHT_TOP, vec2(-12.0, 52.0))
            .show(ctx, |ui| {
                ui_kit::dialog_frame(ui.style()).show(ui, |ui| {
                    ui.set_width(300.0);
                    ui_kit::title(ui, &fill(tr("OWNO Scope {} is available"), &[&version]));
                    ui.label(fill(tr("You are running version {}."), &[&Version::running()]));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.hyperlink_to(tr("Download page"), version.page()).on_hover_text(version.page());
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            close = ui.button(tr("Close")).clicked();
                        });
                    });
                });
            });
        self.updates.seen |= close;
    }

    /// The rows in Preferences.
    pub(super) fn update_rows(&mut self, ui: &mut Ui) {
        let pal = self.ui_pal();
        let mut on = self.s.check_updates == Some(true);
        if ui_kit::toggle_row(ui, pal, &mut on, tr("Check for new versions at startup"))
            .on_hover_text(tr("Asks GitHub for the latest version. Nothing is downloaded or updated."))
            .changed()
        {
            self.s.check_updates = Some(on);
            // The main window does the looking.
            ui.ctx().request_repaint_of(egui::ViewportId::ROOT);
        }
        if on {
            match &self.updates.check {
                Check::Done(Err(e)) => {
                    ui.label(RichText::new(fill(tr("Could not check: {}"), &[e])).color(pal.overload));
                }
                Check::Done(Ok(_)) => match self.updates.newer() {
                    Some(v) => {
                        ui.label(fill(tr("OWNO Scope {} is available"), &[&v]));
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
        let page = self.updates.newer().map_or_else(|| updates::RELEASES.to_string(), Version::page);
        ui.hyperlink_to(tr("Download page"), &page).on_hover_text(&page);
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
        app.show_settings = true;
        app.prefs_section = theme::Section::About;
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
        for check in [Check::NotYet, Check::Done(Err("no network".into())), Check::Done(Ok(Version::running()))] {
            app.s.check_updates = Some(true);
            app.updates.check = check;
            draw(&mut app);
            assert_eq!(app.updates.newer(), None);
        }
        let newer = Version::parse("99.0.0").unwrap();
        app.updates.check = Check::Done(Ok(newer));
        draw(&mut app);
        assert_eq!(app.updates.newer(), Some(newer));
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
