//! Remote control while the window is open: the port, and taking over what comes in
//! through it.

use super::ui_kit;
use super::*;
use crate::lang::tr;
use crate::server::{PORT, Server};

/// Whether and where the program listens for remote control.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct RemoteSetup {
    pub on: bool,
    /// Let other computers connect, not only this one.
    pub network: bool,
    pub port: u16,
}

impl Default for RemoteSetup {
    fn default() -> Self {
        RemoteSetup { on: false, network: false, port: PORT }
    }
}

impl OscApp {
    /// Open, close or move the port as the settings ask.
    pub(super) fn sync_remote(&mut self, ctx: &egui::Context) {
        let wanted = self.s.remote;
        if !wanted.on || self.screenshot.is_some() {
            self.server = None;
            return;
        }
        // Not while the port number is still being typed or dragged.
        let held = ctx.input(|i| i.pointer.any_down()) || ctx.egui_wants_keyboard_input();
        if self.server.as_ref().is_some_and(|(open, _)| *open == wanted) || held {
            return;
        }
        // The old one first: it may hold the port.
        self.server = None;
        let server = Server::start(self.core().another(), wanted.port, wanted.network);
        match &server {
            Ok(s) => self.core().log(format!("remote control: listening on {}", s.address)),
            Err(e) => self.core().log(format!("remote control: {e}")),
        }
        self.server = Some((wanted, server));
    }

    /// What the core says: settings changed from outside become the window's, and
    /// a single shot that ended stops it.
    pub(super) fn take_events(&mut self) {
        let mut remote = false;
        for e in self.core.events() {
            match e {
                Event::Settings => remote = true,
                Event::SingleDone => {
                    // The core has stopped. Not taken over as a remote change: that
                    // would close what is open.
                    self.s.settings.running = false;
                    if let Some(p) = &mut self.pushed {
                        p.running = false;
                    }
                }
                _ => {}
            }
        }
        if !remote {
            self.take_limits();
            return;
        }
        // It is about the live signal, and takes over from auto set and self-test.
        self.close_capture();
        self.auto = None;
        if self.selftest.running.take().is_some() {
            self.selftest.message = Some(tr("Stopped: remote control changed the settings.").into());
        }
        let s = self.core().settings();
        self.s.settings = s;
        self.pushed = Some(s);
    }

    /// Another scope has been opened: the live settings become the nearest it has, as
    /// the core's have, without that counting as a change made by anyone.
    fn take_limits(&mut self) {
        let limits = self.core().limits();
        if self.s.settings.limits.same(&limits) {
            return;
        }
        let on = |s: &mut Settings| {
            s.limits = limits;
            s.fit();
        };
        match &mut self.opened {
            // A file's view stays as it was saved.
            Some(o) => {
                self.s.settings.limits = limits;
                on(&mut o.live);
            }
            None => on(&mut self.s.settings),
        }
        if let Some(p) = &mut self.pushed {
            p.limits = limits;
            if p.running {
                p.fit();
            }
        }
        if let Some(ours) = &mut self.following.ours {
            on(ours);
        }
    }

    /// The part of the settings window about remote control.
    pub(super) fn remote_rows(&mut self, ui: &mut Ui) {
        let pal = self.ui_pal();
        ui.label(RichText::new(tr("Remote control")).semibold());
        let r = &mut self.s.remote;
        ui_kit::toggle_row(ui, pal, &mut r.on, tr("Listen for SCPI commands over TCP"))
            .on_hover_text(tr("Programs and scripts can set the scope and read captures; see the manual"));
        ui.add_enabled_ui(r.on, |ui| {
            ui.horizontal(|ui| {
                ui_kit::name(ui, pal, tr("Port"));
                ui_kit::value_box(ui, 72.0, egui::DragValue::new(&mut r.port).range(1024..=u16::MAX));
            });
            ui_kit::toggle_row(ui, pal, &mut r.network, tr("Let other computers connect"));
        });
        if r.on && r.network {
            let warning = tr("No password: anyone on the network can set the scope and read its captures.");
            ui.label(RichText::new(warning).color(self.ui_pal().overload));
        }
        match &self.server {
            Some((_, Ok(s))) => {
                ui.label(RichText::new(format!("Listening on {}", s.address)).weak());
            }
            Some((_, Err(e))) => {
                ui.label(RichText::new(format!("Not listening: {e}")).color(self.ui_pal().overload));
            }
            None => {}
        }
    }
}
