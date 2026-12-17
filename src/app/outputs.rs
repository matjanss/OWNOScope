//! The signal sources the window drives, shared by whatever needs one (the Bode sweep
//! and the signal generator card): a thread per source, the rows that say which it is
//! and where, and the rule of one device, one user.

use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::JoinHandle;

use super::bode_window::parse_frequency;
use super::*;
use crate::lang::{fill, tr};
use crate::stimulus::{self, Kind, Signal};

/// Who drives a source.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum User {
    Bode,
    Card,
}

/// A source: what it is and where.
#[derive(Clone, PartialEq, Debug)]
pub(super) struct Device {
    pub kind: Kind,
    pub port: String,
    /// The sound output's samples a second.
    pub rate: u32,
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
    Set(Signal),
    /// Start the burst that waits, or make the edge.
    Fire,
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
        let Device { kind, port, rate } = device.clone();
        let thread = std::thread::spawn(move || {
            for (_, t) in before {
                let _ = t.join();
            }
            let mut open = stimulus::open(kind, &port, both, rate);
            // The frequency last set, to answer a firing with.
            let mut hz = 0.0;
            // Taken from the queue while looking past a run of settings.
            let mut held = None;
            // Ends when the link is dropped.
            while let Some(mut command) = held.take().or_else(|| inbox.recv().ok()) {
                // Only the last of a run of settings matters.
                while matches!(command, Command::Set(_)) {
                    match inbox.try_recv() {
                        Ok(next @ Command::Set(_)) => command = next,
                        Ok(other) => {
                            held = Some(other);
                            break;
                        }
                        Err(_) => break,
                    }
                }
                let answer = match (&mut open, command) {
                    (Ok(g), Command::Set(signal)) => g.set(&signal).inspect(|&got| hz = got),
                    (Ok(g), Command::Fire) => g.fire().map(|()| hz),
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
pub(super) fn source_rows(
    ui: &mut Ui,
    pal: &theme::Palette,
    column: f32,
    kind: &mut Kind,
    port: &mut String,
    rate: &mut u32,
) -> bool {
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
    if *kind == Kind::Sound {
        sound_rows(ui, pal, column, port, rate);
    } else {
        where_row(ui, pal, column, *kind, port, (hint, help));
    }
    changed
}

/// A search of the LAN for generators: under way, or what it found.
#[derive(Clone, Default)]
struct LanSearch(Option<std::sync::Arc<std::sync::Mutex<Option<Vec<stimulus::SoundOutput>>>>>);

impl LanSearch {
    fn start(ctx: egui::Context) -> Self {
        let found = std::sync::Arc::new(std::sync::Mutex::new(None));
        let slot = found.clone();
        std::thread::spawn(move || {
            let all = stimulus::search_siglents();
            if let Ok(mut slot) = slot.lock() {
                *slot = Some(all);
            }
            ctx.request_repaint();
        });
        LanSearch(Some(found))
    }

    fn found(&self) -> Option<Vec<stimulus::SoundOutput>> {
        self.0.as_ref()?.lock().ok()?.clone()
    }

    fn busy(&self) -> bool {
        self.0.is_some() && self.found().is_none()
    }
}

/// Where a generator is: typed, or picked from what there is.
fn where_row(
    ui: &mut Ui,
    pal: &theme::Palette,
    column: f32,
    kind: Kind,
    port: &mut String,
    help: (&'static str, &'static str),
) {
    let (hint, help) = help;
    let id = egui::Id::unique("generator lan search");
    let search = ui.data(|d| d.get_temp::<LanSearch>(id)).unwrap_or_default();
    ui_kit::line(ui, pal, column, tr("Where"), |ui| {
        let width = (ui.available_width() - 8.0).min(170.0);
        let shown = if port.is_empty() { tr(hint).to_string() } else { port.clone() };
        let (mut typed, mut picked, mut start) = (None, None, false);
        ui_kit::type_or_pick(
            ui,
            "generator where",
            width,
            &shown,
            |text| typed = Some(text.trim().to_string()),
            |ui| {
                // Empty: the test generator is then found by itself.
                if kind == Kind::TestGenerator && ui.selectable_label(port.is_empty(), tr(hint)).clicked() {
                    picked = Some(String::new());
                }
                let mut places = recall(ui, kind.label(), || stimulus::places(kind));
                if kind == Kind::Siglent {
                    places.extend(search.found().unwrap_or_default());
                }
                if places.is_empty() && kind != Kind::Siglent {
                    ui.label(RichText::new(tr("No serial ports found")).weak());
                }
                egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                    for place in places {
                        let text = if place.name.is_empty() {
                            place.key.clone()
                        } else {
                            format!("{} · {}", place.key, place.name)
                        };
                        if ui.selectable_label(place.key == *port, text).clicked() {
                            picked = Some(place.key);
                        }
                    }
                });
                if kind == Kind::Siglent {
                    start = ui.add_enabled(!search.busy(), egui::Button::new(tr("Search the network"))).clicked();
                }
            },
        )
        .on_hover_text(tr(help));
        // The hint left in the box is not an address.
        if let Some(name) = picked.or(typed.filter(|t| t != tr(hint))) {
            *port = name;
        }
        if start {
            ui.data_mut(|d| d.insert_temp(id, LanSearch::start(ui.ctx().clone())));
        }
    });
    if kind == Kind::Siglent {
        let note = match search.found() {
            _ if search.busy() => Some(tr("Searching the network…").to_string()),
            Some(found) if found.is_empty() => Some(tr("No generator answered").to_string()),
            Some(found) => Some(fill(tr("Found {}: see the list"), &[&found.len()])),
            None => None,
        };
        if let Some(note) = note {
            ui.label(RichText::new(note).weak().small());
        }
    }
}

/// What was asked of the sound system, kept for a few seconds: asking takes a moment.
fn recall<T: Clone + Send + Sync + 'static>(ui: &Ui, what: &str, ask: impl FnOnce() -> T) -> T {
    let id = egui::Id::unique(("sound", what));
    let now = ui.input(|i| i.time);
    if let Some((then, value)) = ui.data(|d| d.get_temp::<(f64, T)>(id))
        && now - then < 5.0
    {
        return value;
    }
    let value = ask();
    ui.data_mut(|d| d.insert_temp(id, (now, value.clone())));
    value
}

fn khz(rate: u32) -> String {
    format!("{} kHz", f64::from(rate) / 1000.0)
}

/// The sound output's device and sample rate.
fn sound_rows(ui: &mut Ui, pal: &theme::Palette, column: f32, port: &mut String, rate: &mut u32) {
    let (hint, help) = Kind::Sound.port_help();
    ui_kit::line(ui, pal, column, tr("Device"), |ui| {
        let width = (ui.available_width() - 8.0).min(170.0);
        let shown = if port.is_empty() { tr(hint).to_string() } else { port.clone() };
        let (mut typed, mut picked) = (None, None);
        ui_kit::type_or_pick(
            ui,
            "sound output",
            width,
            &shown,
            |text| typed = Some(text.trim().to_string()),
            |ui| {
                if ui.selectable_label(port.is_empty(), tr(hint)).clicked() {
                    picked = Some(String::new());
                }
                egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                    for output in recall(ui, "outputs", stimulus::sound_outputs) {
                        let row = ui.selectable_label(output.key == *port, &output.key);
                        if row.on_hover_text(&output.name).clicked() {
                            picked = Some(output.key.clone());
                        }
                    }
                });
            },
        )
        .on_hover_text(tr(help));
        // The hint left in the box is not a name.
        if let Some(name) = picked.or(typed.filter(|t| t != tr(hint))) {
            *port = name;
        }
    });
    ui_kit::line(ui, pal, column, tr("Sample rate"), |ui| {
        let mut rates = recall(ui, port, || stimulus::sound_rates(port));
        // A device in use cannot be asked: offer all, and playing says if one will not do.
        if rates.is_empty() {
            rates = stimulus::SOUND_RATES.to_vec();
        }
        if !rates.contains(rate) {
            rates.push(*rate);
        }
        let width = ui.available_width().min(170.0);
        ui_kit::pick(ui, "sound rate", width, rate, &rates, |r| khz(*r))
            .on_hover_text(tr("Samples a second, of those the device says it takes"));
    });
}

/// The rate the sound hardware really runs at, where that is not the one chosen.
pub(super) fn resampled_note(port: &str, rate: u32) -> Option<String> {
    let real = stimulus::hardware_rate(port).filter(|&r| r != rate)?;
    Some(fill(tr("The hardware runs at {}: the system resamples"), &[&khz(real)]))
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
        let at = |kind, port: &str| Device { kind, port: port.into(), rate: 48_000 };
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
