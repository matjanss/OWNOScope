//! The signal sources the window drives, shared by whatever needs one (the Bode sweep
//! and the signal generator card): a thread per source, the rows that say which it is
//! and where, and the rule of one device, one user.

use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use super::bode_window::parse_frequency;
use super::*;
use crate::lang::{fill, tr};
use crate::stimulus::{self, Kind, Signal, Step, Wave};

/// Who drives a source.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum User {
    Bode,
    Card,
    /// Measuring the source (`source_calibration.rs`).
    Calibrate,
    /// The Sweep tab of the Audio tests window (`ess_tab.rs`).
    Audio,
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
    /// The name its calibration is kept under.
    pub fn cal_key(&self) -> String {
        crate::source_cal::key(&format!("{:?}", self.kind), &self.port)
    }

    /// Whether both may be one and the same: an empty port is "find it".
    pub fn same(&self, other: &Device) -> bool {
        let (a, b) = (self.port.trim(), other.port.trim());
        self.kind == other.kind && (a.is_empty() || b.is_empty() || a == b)
    }
}

/// What a source is asked to do.
#[derive(Clone, PartialEq, Debug)]
pub(super) enum Command {
    Set(Signal),
    /// Play a wave over and over.
    Play(Signal, std::sync::Arc<Wave>),
    /// Put out a digital pattern.
    Pattern(Signal, stimulus::pattern::Pattern),
    /// Go through steps.
    Run(Program),
    /// Start the burst that waits, or make the edge.
    Fire,
    Off,
}

/// A sequence: the steps, what they have in common, and who times them.
#[derive(Clone, PartialEq, Debug)]
pub(super) struct Program {
    /// Shape, offset and the rest; each step gives frequency and level.
    pub signal: Signal,
    pub steps: Vec<Step>,
    /// Over and over; else the last step is held.
    pub repeat: bool,
    /// The generator keeps the time, not this program.
    pub by_generator: bool,
}

impl Program {
    fn step(&self, at: usize) -> Signal {
        let p = self.steps[at];
        Signal { hz: p.hz, level: p.level, ..self.signal }
    }
}

/// What a source says to a command.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Reply {
    /// The frequency set.
    pub hz: f64,
    /// The step of a sequence this program has just set.
    pub step: Option<usize>,
}

/// A source spoken to from a thread of its own: opening it takes seconds.
struct Link {
    device: Device,
    commands: Sender<Command>,
    answers: Receiver<Result<Reply, String>>,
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
    #[cfg(test)]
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
            serve(&mut open, &inbox, |answer| {
                // Nobody may be listening any more; what is queued is still carried out.
                let _ = reply.send(answer);
                ctx.request_repaint();
            });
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
    pub fn answer(&self, user: User) -> Option<Result<Reply, String>> {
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
        self.close(User::Calibrate);
        self.close(User::Audio);
        for (_, thread) in self.closing.drain(..) {
            let _ = thread.join();
        }
    }
}

/// Carry out what comes in until the link is dropped, timing a sequence in between.
fn serve(
    open: &mut Result<Box<dyn stimulus::Stimulus>, String>,
    inbox: &Receiver<Command>,
    mut reply: impl FnMut(Result<Reply, String>),
) {
    // The frequency last set, to answer a firing with.
    let mut hz = 0.0;
    // Taken from the queue while looking past a run of settings.
    let mut held = None;
    // The sequence this side times: the step it is at and when that one ends.
    let mut running: Option<(Program, usize, Instant)> = None;
    loop {
        let next = match (held.take(), &running) {
            (Some(command), _) => Some(command),
            (None, None) => match inbox.recv() {
                Ok(command) => Some(command),
                Err(_) => return,
            },
            (None, Some((_, _, ends))) => match inbox.recv_timeout(ends.saturating_duration_since(Instant::now())) {
                Ok(command) => Some(command),
                Err(mpsc::RecvTimeoutError::Timeout) => None,
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            },
        };
        let Some(mut command) = next else {
            // The step is over.
            let Some((program, at, ends)) = &mut running else { continue };
            *at = (*at + 1) % program.steps.len();
            if *at == 0 && !program.repeat {
                running = None;
                continue;
            }
            // From when it ended, so that the times do not add up to a drift.
            *ends = (*ends + Duration::from_secs_f64(program.steps[*at].dwell)).max(Instant::now());
            let (signal, step) = (program.step(*at), Some(*at));
            if let Ok(g) = open {
                let answer = g.set(&signal).map(|got| Reply { hz: got, step });
                if answer.is_err() {
                    running = None;
                }
                reply(answer);
            }
            continue;
        };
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
        // A firing leaves a sequence going; anything else ends it.
        if command != Command::Fire {
            running = None;
        }
        let answer = match (&mut *open, command) {
            (Err(e), _) => Err(e.clone()),
            (Ok(g), Command::Set(signal)) => g.set(&signal).map(|got| {
                hz = got;
                Reply { hz, step: None }
            }),
            (Ok(g), Command::Play(signal, wave)) => g.arbitrary(&signal, &wave).map(|got| {
                hz = got;
                Reply { hz, step: None }
            }),
            (Ok(g), Command::Pattern(signal, pattern)) => g.pattern(&signal, &pattern).map(|got| {
                hz = got;
                Reply { hz, step: None }
            }),
            (Ok(g), Command::Run(program)) if program.by_generator => {
                hz = program.steps.first().map_or(0.0, |p| p.hz);
                g.sequence(&program.signal, &program.steps, program.repeat).map(|()| Reply { hz, step: None })
            }
            (Ok(_), Command::Run(program)) if program.steps.is_empty() => Ok(Reply { hz, step: None }),
            (Ok(g), Command::Run(program)) => {
                let ends = Instant::now() + Duration::from_secs_f64(program.steps[0].dwell);
                let answer = g.set(&program.step(0)).map(|got| {
                    hz = got;
                    Reply { hz, step: Some(0) }
                });
                if answer.is_ok() {
                    running = Some((program, 0, ends));
                }
                answer
            }
            (Ok(g), Command::Fire) => g.fire().map(|()| Reply { hz, step: None }),
            (Ok(g), Command::Off) => g.off().map(|()| Reply { hz: 0.0, step: None }),
        };
        reply(answer);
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

impl OscApp {
    /// Copy the program's generator, which the Signal generator card holds, into the
    /// setups of the windows that use it.
    pub(super) fn follow_generator(&mut self) {
        let g = self.s.generator.chosen();
        self.s.bode.follow(g.kind, &g.port, g.rate);
        self.s.audio.follow(g.kind, &g.port, g.rate);
    }

    /// One generator, one user: whatever else runs on it ends, with a note saying why.
    pub(super) fn take_generator(&mut self, user: User, who: &str) {
        let note = |what: &str| fill(tr("{} stopped: the generator is now used by {}."), &[&what, &who]);
        if user != User::Card {
            self.generator_off(fill(tr("Switched off: the generator is now used by {}."), &[&who]));
        }
        if user != User::Bode {
            self.stop_sweep(note(tr("Sweep")));
        }
        if user != User::Calibrate {
            self.stop_calibration(note(tr("Calibration")));
        }
        if user != User::Audio {
            self.stop_ess(note(tr("Sweep")));
            self.stop_tones(note(tr("Test")));
        }
    }
}

/// The program's one generator, shown in a window that does not own the choice: its name
/// and place, and a button that opens the picker of the Signal generator card.
pub(super) fn source_line(ui: &mut Ui, pal: &theme::Palette, column: f32, c: &mut generator_card::Chosen) {
    ui_kit::line(ui, pal, column, tr("Generator"), |ui| {
        let place = if c.port.is_empty() { String::new() } else { format!(" · {}", c.port) };
        let text = format!("{}{place} ▾", tr(c.kind.label()));
        let width = ui.available_width().min(220.0);
        let button = ui.add_sized([width, 0.0], egui::Button::new(text).truncate());
        let button = button.on_hover_text(tr(
            "The one generator of the program: the Signal generator card, the Bode window and the audio \
             tests all use it",
        ));
        ui_kit::popup(&button, |ui| {
            ui.set_max_width(300.0);
            let column = ui_kit::column(ui, &[tr("Generator"), tr("Device"), tr("Where")]);
            source_rows(ui, pal, column, &mut c.kind, &mut c.port, &mut c.rate);
        });
    });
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
pub(super) fn recall<T: Clone + Send + Sync + 'static>(ui: &Ui, what: &str, ask: impl FnOnce() -> T) -> T {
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

pub(super) fn khz(rate: u32) -> String {
    format!("{} kHz", f64::from(rate) / 1000.0)
}

/// The sound output's device and sample rate.
pub(super) fn sound_rows(ui: &mut Ui, pal: &theme::Palette, column: f32, port: &mut String, rate: &mut u32) {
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

/// The sound input's device and sample rate: the program has one, shown wherever it is
/// chosen.
pub(super) fn input_rows(ui: &mut Ui, pal: &theme::Palette, column: f32, choice: &mut crate::sound::Choice) {
    let hint = tr("default input");
    ui_kit::line(ui, pal, column, tr("Device"), |ui| {
        let width = (ui.available_width() - 8.0).min(170.0);
        let shown = if choice.device.is_empty() { hint.to_string() } else { choice.device.clone() };
        let (mut typed, mut picked) = (None, None);
        ui_kit::type_or_pick(
            ui,
            "sound input",
            width,
            &shown,
            |text| typed = Some(text.trim().to_string()),
            |ui| {
                if ui.selectable_label(choice.device.is_empty(), hint).clicked() {
                    picked = Some(String::new());
                }
                egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                    for input in recall(ui, "inputs", crate::sound::inputs) {
                        let row = ui.selectable_label(input.key == choice.device, &input.key);
                        if row.on_hover_text(&input.name).clicked() {
                            picked = Some(input.key.clone());
                        }
                    }
                });
            },
        )
        .on_hover_text(tr(
            "The sound card to record from: pick it from the list, or type its name. A sound card's converter has \
             16 bits or more, against the scope's 8, and is the better one at low frequencies",
        ));
        // The hint left in the box is not a name.
        if let Some(name) = picked.or(typed.filter(|t| t != hint)) {
            choice.device = name;
        }
    });
    ui_kit::line(ui, pal, column, tr("Sample rate"), |ui| {
        let device = choice.device.clone();
        let mut rates = recall(ui, &format!("input rates {device}"), || crate::sound::rates(&device));
        // A device in use cannot be asked: offer the usual ones.
        if rates.is_empty() {
            rates = crate::stimulus::SOUND_RATES.to_vec();
        }
        if !rates.contains(&choice.rate) {
            rates.push(choice.rate);
        }
        let width = ui.available_width().min(170.0);
        ui_kit::pick(ui, "sound input rate", width, &mut choice.rate, &rates, |r| khz(*r))
            .on_hover_text(tr("Samples a second, of those the device says it takes; every sample is recorded at it"));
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
    fn a_sequence_is_timed_step_by_step() {
        struct Fake(Sender<f64>);
        impl stimulus::Stimulus for Fake {
            fn set(&mut self, s: &Signal) -> Result<f64, String> {
                let _ = self.0.send(s.hz);
                Ok(s.hz)
            }
            fn off(&mut self) -> Result<(), String> {
                Ok(())
            }
        }
        let (sent, seen) = mpsc::channel();
        let (commands, inbox) = mpsc::channel();
        let (answers, replies) = mpsc::channel();
        let thread = std::thread::spawn(move || {
            let mut open: Result<Box<dyn stimulus::Stimulus>, String> = Ok(Box::new(Fake(sent)));
            serve(&mut open, &inbox, |a| {
                let _ = answers.send(a);
            });
        });
        let step = |hz| Step { hz, level: 1.0, dwell: 0.02 };
        let program = Program {
            signal: Signal::default(),
            steps: vec![step(100.0), step(200.0), step(300.0)],
            repeat: false,
            by_generator: false,
        };
        commands.send(Command::Run(program.clone())).unwrap();
        let wait = Duration::from_secs(5);
        for (at, hz) in [100.0, 200.0, 300.0].into_iter().enumerate() {
            assert_eq!(replies.recv_timeout(wait).unwrap(), Ok(Reply { hz, step: Some(at) }));
            assert_eq!(seen.recv_timeout(wait).unwrap(), hz);
        }
        // Once: the last is held.
        assert!(replies.recv_timeout(Duration::from_millis(100)).is_err());
        // Repeating until something else is asked.
        commands.send(Command::Run(Program { repeat: true, ..program })).unwrap();
        let steps: Vec<_> = (0..4).map(|_| replies.recv_timeout(wait).unwrap().unwrap().step).collect();
        assert_eq!(steps, [Some(0), Some(1), Some(2), Some(0)]);
        commands.send(Command::Off).unwrap();
        while replies.recv_timeout(wait).unwrap() != Ok(Reply { hz: 0.0, step: None }) {}
        assert!(replies.recv_timeout(Duration::from_millis(100)).is_err());
        drop(commands);
        thread.join().unwrap();
    }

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
