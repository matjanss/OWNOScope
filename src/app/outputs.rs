//! The signal sources the window drives, shared by whatever needs one (the Bode sweep
//! and the signal generator card): a thread per source, the rows that say which it is
//! and where, and the rule of one device, one user.

use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::JoinHandle;

use super::bode_window::parse_frequency;
use super::*;
use crate::lang::tr;
use crate::stimulus::{self, Kind};

/// Who drives a source.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum User {
    Bode,
    #[allow(dead_code)]
    Card,
}

/// A source: what it is and where.
#[derive(Clone, PartialEq, Debug)]
pub(super) struct Device {
    pub kind: Kind,
    pub port: String,
}

impl Device {
    /// Whether both may be one and the same: an empty port is "find it".
    pub fn same(&self, other: &Device) -> bool {
        let (a, b) = (self.port.trim(), other.port.trim());
        self.kind == other.kind && (a.is_empty() || b.is_empty() || a == b)
    }
}

/// What a source is asked to do.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Command {
    Set { hz: f64, sine: bool, level: f64 },
    Off,
}

/// A source spoken to from a thread of its own: opening it takes seconds.
struct Link {
    device: Device,
    commands: Sender<Command>,
    /// The frequency set.
    answers: Receiver<Result<f64, String>>,
    thread: JoinHandle<()>,
}

/// The sources in use.
#[derive(Default)]
pub(super) struct Outputs {
    held: Vec<(User, Link)>,
    /// Links on their way out: their ports are free once their threads end.
    closing: Vec<(Device, JoinHandle<()>)>,
}

impl Outputs {
    /// Who else drives this device.
    #[allow(dead_code)]
    pub fn other(&self, user: User, device: &Device) -> Option<User> {
        self.held.iter().find(|(u, l)| *u != user && l.device.same(device)).map(|(u, _)| *u)
    }

    /// A link of `user`'s own to the device. The caller has stopped any other user.
    pub fn open(&mut self, user: User, device: Device, both: bool, ctx: egui::Context) {
        self.close(user);
        self.closing.retain(|(_, t)| !t.is_finished());
        // The port is opened once whoever had it has let go.
        let (before, rest): (Vec<_>, Vec<_>) =
            std::mem::take(&mut self.closing).into_iter().partition(|(d, _)| d.same(&device));
        self.closing = rest;
        let (commands, inbox) = mpsc::channel::<Command>();
        let (reply, answers) = mpsc::channel();
        let Device { kind, port } = device.clone();
        let thread = std::thread::spawn(move || {
            for (_, t) in before {
                let _ = t.join();
            }
            let mut open = stimulus::open(kind, &port, both);
            // Ends when the link is dropped.
            while let Ok(mut command) = inbox.recv() {
                // Only the last of a run of settings matters.
                while matches!(command, Command::Set { .. }) {
                    let Ok(next) = inbox.try_recv() else { break };
                    command = next;
                }
                let answer = match (&mut open, command) {
                    (Ok(g), Command::Set { hz, sine, level }) => g.set(hz, sine, level),
                    (Ok(g), Command::Off) => g.off().map(|()| 0.0),
                    (Err(e), _) => Err(e.clone()),
                };
                // Nobody may be listening any more; what is queued is still carried out.
                let _ = reply.send(answer);
                ctx.request_repaint();
            }
        });
        self.held.push((user, Link { device, commands, answers, thread }));
    }

    fn link(&self, user: User) -> Option<&Link> {
        self.held.iter().find(|(u, _)| *u == user).map(|(_, l)| l)
    }

    pub fn send(&self, user: User, command: Command) {
        if let Some(link) = self.link(user) {
            let _ = link.commands.send(command);
        }
    }

    /// The next answer to what `user` sent.
    pub fn answer(&self, user: User) -> Option<Result<f64, String>> {
        self.link(user)?.answers.try_recv().ok()
    }

    /// Switch the output off and let the device go.
    pub fn close(&mut self, user: User) {
        let Some(at) = self.held.iter().position(|(u, _)| *u == user) else { return };
        let (_, link) = self.held.remove(at);
        // The thread ends once it has carried this out.
        let _ = link.commands.send(Command::Off);
        self.closing.push((link.device, link.thread));
    }

    /// Switch everything off and wait for it: the program ends.
    pub fn finish(&mut self) {
        self.close(User::Bode);
        self.close(User::Card);
        for (_, thread) in self.closing.drain(..) {
            let _ = thread.join();
        }
    }
}

/// Which source, and where it is. True when another kind was chosen: its level has
/// another unit, and its port is emptied.
pub(super) fn source_rows(ui: &mut Ui, pal: &theme::Palette, column: f32, kind: &mut Kind, port: &mut String) -> bool {
    let mut changed = false;
    ui_kit::line(ui, pal, column, tr("Generator"), |ui| {
        let mut chosen = *kind;
        let name = |k: &Kind| tr(k.label()).to_string();
        let hint = |k: &Kind| tr(k.port_help().1);
        let width = ui.available_width().min(170.0);
        if ui_kit::pick_hints(ui, "generator", width, &mut chosen, &Kind::ALL, name, hint).changed() {
            (*kind, changed) = (chosen, true);
            port.clear();
        }
    });
    let (hint, help) = kind.port_help();
    let place = if *kind == Kind::Sound { tr("Device") } else { tr("Where") };
    ui_kit::line(ui, pal, column, place, |ui| {
        let width = (ui.available_width() - 8.0).min(170.0);
        let edit = egui::TextEdit::singleline(port).desired_width(width).hint_text(tr(hint));
        ui.add(edit).on_hover_text(tr(help));
    });
    changed
}

pub(super) fn level_field(value: &mut f64, kind: Kind) -> egui::DragValue<'_> {
    let (unit, range) = kind.level();
    let speed = (range.end() - range.start()) / 400.0;
    egui::DragValue::new(value).speed(speed).range(range).suffix(format!(" {unit}"))
}

pub(super) fn frequency_field(hz: &mut f64) -> egui::DragValue<'_> {
    let speed = (*hz / 200.0).max(0.5);
    egui::DragValue::new(hz)
        .speed(speed)
        .range(crate::sweep::LOWEST_HZ..=crate::sweep::HIGHEST_HZ)
        .custom_formatter(|v, _| fmt_si(v, "Hz"))
        .custom_parser(parse_frequency)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_has_one_user_and_is_let_go_with_its_link() {
        let at = |kind, port: &str| Device { kind, port: port.into() };
        let one = at(Kind::TestGenerator, "/nonexistent/one");
        assert!(one.same(&at(Kind::TestGenerator, "")));
        assert!(!one.same(&at(Kind::TestGenerator, "/nonexistent/two")));
        assert!(!one.same(&at(Kind::Jds6600, "/nonexistent/one")));

        let ctx = egui::Context::default();
        let mut outputs = Outputs::default();
        outputs.open(User::Bode, one.clone(), false, ctx.clone());
        assert_eq!(outputs.other(User::Card, &one), Some(User::Bode));
        assert_eq!(outputs.other(User::Bode, &one), None);
        assert_eq!(outputs.other(User::Card, &at(Kind::Jds6600, "")), None);
        outputs.close(User::Bode);
        assert_eq!(outputs.other(User::Card, &one), None);
        // The next user waits for the port, and hears why it cannot be had.
        outputs.open(User::Card, one, false, ctx);
        outputs.send(User::Card, Command::Off);
        let started = std::time::Instant::now();
        let answer = loop {
            if let Some(a) = outputs.answer(User::Card) {
                break a;
            }
            assert!(started.elapsed().as_secs() < 10);
            std::thread::sleep(std::time::Duration::from_millis(5));
        };
        assert!(answer.unwrap_err().contains("could not open"));
        outputs.finish();
    }
}
