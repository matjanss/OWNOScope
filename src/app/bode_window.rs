//! The Bode plot: gain and phase of CH2 against CH1, from broadband captures, from a
//! sweep of the signal generator, or from a generator set by hand.

use std::sync::mpsc::{self, Receiver, Sender};

use super::*;
use crate::bode::{self, Point, Steady, Tone, Transfer};
use crate::correction::Correction;
use crate::generator::{self, Generator};
use crate::sweep::{self, Step, Sweep};

/// Where the points come from.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub(super) enum Source {
    /// Any signal with many frequencies in it, over many captures.
    #[default]
    Captures,
    /// The signal generator, set by the program.
    Sweep,
    /// A generator set by hand.
    Manual,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct BodeSetup {
    pub source: Source,
    pub from: f64,
    pub to: f64,
    pub per_decade: u32,
    /// Sweep with the generator's sine instead of its square wave.
    pub sine: bool,
    /// Points with less coherence than this are not drawn.
    pub min_coherence: f64,
    /// The generator's serial port; empty to look for it.
    pub port: String,
}

impl Default for BodeSetup {
    fn default() -> Self {
        BodeSetup {
            source: Source::Captures,
            from: 100.0,
            to: 100e3,
            per_decade: 10,
            sine: false,
            min_coherence: 0.9,
            port: String::new(),
        }
    }
}

impl BodeSetup {
    pub fn sanitize(&mut self) {
        let within = |v: f64, d: f64| if v.is_finite() { v.clamp(sweep::LOWEST_HZ, sweep::HIGHEST_HZ) } else { d };
        self.from = within(self.from, 100.0);
        self.to = within(self.to, 100e3).max(self.from);
        self.per_decade = self.per_decade.clamp(1, 100);
        self.min_coherence = if self.min_coherence.is_finite() { self.min_coherence.clamp(0.0, 1.0) } else { 0.9 };
    }
}

/// The generator, spoken to from a thread of its own: opening it takes seconds.
struct Link {
    commands: Sender<String>,
    answers: Receiver<Result<String, String>>,
}

impl Link {
    fn open(port: String, ctx: egui::Context) -> Link {
        let (commands, inbox) = mpsc::channel::<String>();
        let (reply, answers) = mpsc::channel();
        std::thread::spawn(move || {
            let port = if port.trim().is_empty() { generator::find_port() } else { Ok(port.trim().to_string()) };
            let mut open = port.and_then(|p| Generator::open(&p));
            // Ends when the link is dropped.
            while let Ok(command) = inbox.recv() {
                let answer = match &mut open {
                    Ok(g) => g.command(&command),
                    Err(e) => Err(e.clone()),
                };
                if reply.send(answer).is_err() {
                    break;
                }
                ctx.request_repaint();
            }
        });
        Link { commands, answers }
    }
}

/// What the Bode window holds between frames.
pub(super) struct BodeState {
    pub(super) transfer: Transfer,
    /// The settings the captures collected belong to, and the number of the last one.
    collected: Option<analysis::Comparable>,
    held_up_to: u64,
    pub(super) running: Option<Sweep>,
    link: Option<Link>,
    /// Points of the last sweep, or of the sweep by hand.
    pub(super) swept: Vec<Point>,
    pub(super) by_hand: Vec<Point>,
    steady: Steady,
    /// The newest reading of a sweep by hand, and why there is none.
    reading: Result<Tone, &'static str>,
    pub(super) note: String,
}

impl Default for BodeState {
    fn default() -> Self {
        BodeState {
            transfer: Transfer::default(),
            collected: None,
            held_up_to: 0,
            running: None,
            link: None,
            swept: Vec::new(),
            by_hand: Vec::new(),
            steady: Steady::default(),
            reading: Err("Waiting for a capture."),
            note: String::new(),
        }
    }
}

impl OscApp {
    /// Whether the Bode plot takes captures at the moment.
    fn bode_collects(&self, source: Source) -> bool {
        self.show_bode && self.s.bode.source == source && self.bode.running.is_none()
    }

    /// A new capture for the Bode plot.
    pub(super) fn bode_frame(&mut self) {
        let Some(f) = self.frame.clone() else { return };
        if self.bode.running.is_some() {
            let now = self.started.elapsed();
            let Some(sweep) = &mut self.bode.running else { return };
            let step = sweep.frame(&f, now);
            self.bode.swept.clone_from(&sweep.points);
            self.take_step(step);
        } else if self.bode_collects(Source::Captures) {
            self.collect_transfer(&f);
        } else if self.bode_collects(Source::Manual) {
            let (from, to) = self.span();
            self.bode.reading = manual_reading(&f, from, to);
            match self.bode.reading {
                Ok(tone) => {
                    if let Some(p) = self.bode.steady.push(tone) {
                        bode::insert(&mut self.bode.by_hand, p);
                    }
                }
                Err(_) => self.bode.steady.clear(),
            }
        }
    }

    /// Add the captures not seen yet to the transfer function.
    fn collect_transfer(&mut self, newest: &Arc<Frame>) {
        let comparable = analysis::comparable(newest);
        if self.bode.collected != Some(comparable) {
            self.bode.transfer.clear();
            self.bode.collected = Some(comparable);
            self.bode.held_up_to = 0;
        }
        // Everything the history has, not only what reached the screen.
        let mut frames = self.shared.history.lock().unwrap().newer_than(self.bode.held_up_to);
        if self.bode.held_up_to == 0 || !frames.iter().any(|f| f.seq == newest.seq) {
            frames = vec![newest.clone()];
        }
        self.bode.held_up_to = newest.seq;
        let (from, to) = self.span();
        for f in frames {
            if analysis::comparable(&f) != comparable || (0..2).any(|c| analysis::overloaded(&f, c, from, to)) {
                continue;
            }
            if let [Some(x), Some(y)] = &f.ch {
                let r = f.range(from, to, x.len().min(y.len()));
                self.bode.transfer.add(&x[r.clone()], &y[r], f.dt);
            }
        }
    }

    pub(super) fn bode_reset(&mut self) {
        match self.s.bode.source {
            Source::Captures => {
                self.bode.transfer.clear();
                self.bode.held_up_to = self.frame.as_ref().map_or(0, |f| f.seq);
            }
            Source::Sweep => self.bode.swept.clear(),
            Source::Manual => {
                self.bode.by_hand.clear();
                self.bode.steady.clear();
            }
        }
    }

    /// All the points of the source chosen, believable or not.
    pub(super) fn bode_points(&self) -> Vec<Point> {
        match self.s.bode.source {
            Source::Captures => self.bode.transfer.points(self.s.bode.per_decade),
            Source::Sweep => self.bode.swept.clone(),
            Source::Manual => self.bode.by_hand.clone(),
        }
    }

    pub(super) fn start_sweep(&mut self, ctx: &egui::Context) {
        self.cancel_auto_set();
        self.close_capture();
        let b = &self.s.bode;
        let (mut from, mut to) = (b.from, b.to);
        if b.sine {
            // What the DAC's sine generator can do.
            (from, to) = (from.max(130.0), to.min(100e3));
        }
        let frequencies = bode::frequencies(from, to, b.per_decade);
        let sine = b.sine;
        let (mut sweep, step) = Sweep::start(self.s.settings, frequencies, self.started.elapsed());
        sweep.coarse = sine;
        self.s.settings = sweep.wanted;
        self.bode.running = Some(sweep);
        self.bode.link = Some(Link::open(self.s.bode.port.clone(), ctx.clone()));
        self.bode.swept.clear();
        self.bode.note = "Sweeping…".into();
        self.take_step(step);
    }

    /// End a sweep and put the scope's settings back.
    pub(super) fn stop_sweep(&mut self, note: String) {
        let Some(sweep) = self.bode.running.take() else { return };
        self.s.settings = sweep.original;
        // The link ends once it has carried this out.
        if let Some(link) = self.bode.link.take() {
            let _ = link.commands.send("off".into());
        }
        self.bode.note = note;
        self.reset_statistics();
    }

    fn take_step(&mut self, step: Step) {
        match step {
            Step::Wait => {}
            Step::Generate(hz) => {
                let wave = if self.s.bode.sine { "sine" } else { "square" };
                if let Some(link) = &self.bode.link {
                    let _ = link.commands.send(format!("{wave} 1 {hz:.0}"));
                }
            }
            Step::Apply(s) => self.s.settings = s,
            Step::Done(text) => self.stop_sweep(text),
        }
    }

    /// Answers of the generator, and what ends a sweep from outside.
    pub(super) fn check_sweep(&mut self) {
        let now = self.started.elapsed();
        let Some(sweep) = &self.bode.running else { return };
        if self.s.settings != sweep.wanted || self.auto.is_some() {
            // Touching a control takes over, as with auto set.
            let kept = self.s.settings;
            self.stop_sweep("Sweep stopped: the settings were changed.".into());
            // Stopping the scope must not start it again.
            self.s.settings.running = kept.running;
            return;
        }
        if sweep.stalled(now) {
            self.stop_sweep("Sweep gave up: no captures arrived.".into());
            return;
        }
        let Some(answer) = self.bode.link.as_ref().and_then(|l| l.answers.try_recv().ok()) else { return };
        match answer.and_then(|a| generator::field(&a, "hz")) {
            Ok(hz) => {
                let Some(sweep) = &mut self.bode.running else { return };
                let step = sweep.generated(hz, now);
                self.take_step(step);
            }
            Err(e) => self.stop_sweep(format!("Sweep stopped: {e}")),
        }
    }

    pub(super) fn bode_window(&mut self, ctx: &egui::Context) {
        if !self.show_bode {
            // Nothing sweeps behind a closed window.
            self.stop_sweep("Sweep stopped.".into());
            return;
        }
        if self.bode.running.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        let mut open = true;
        let mut setup = self.s.bode.clone();
        let pal = self.screen_pal();
        let colours = self.screen_colours();
        let points = self.bode_points();
        let (mut start, mut stop, mut reset, mut save) = (false, false, false, false);
        let mut correct = None;
        tool_window("Bode plot").open(&mut open).default_size([620.0, 560.0]).show(ctx, |ui| {
            let sweeping = self.bode.running.is_some();
            ui.add_enabled_ui(!sweeping, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.selectable_value(&mut setup.source, Source::Captures, "From captures")
                        .on_hover_text("Noise, a chirp or a square wave on CH1: many frequencies at once");
                    ui.selectable_value(&mut setup.source, Source::Sweep, "Sweep")
                        .on_hover_text("The program sets the signal generator to one frequency after another");
                    ui.selectable_value(&mut setup.source, Source::Manual, "By hand")
                        .on_hover_text("Set any generator by hand; each steady reading becomes a point");
                    ui.separator();
                    ui.label("Points per decade");
                    ui.add(egui::DragValue::new(&mut setup.per_decade).speed(0.2).range(1..=100));
                });
            });
            ui.label(
                RichText::new("CH1 is what goes into the thing under test, CH2 what comes out of it.").weak().small(),
            );
            match setup.source {
                Source::Captures => {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(format!("{} captures", self.bode.transfer.count));
                        reset = ui.button("Reset").clicked();
                        ui.label("Least coherence");
                        ui.add(egui::DragValue::new(&mut setup.min_coherence).speed(0.005).range(0.0..=1.0))
                            .on_hover_text(
                                "1 where CH2 follows from CH1 alone; points below this are hidden (needs two \
                                 captures)",
                            );
                    });
                }
                Source::Sweep => {
                    ui.add_enabled_ui(!sweeping, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label("From");
                            ui.add(frequency_field(&mut setup.from));
                            ui.label("to");
                            ui.add(frequency_field(&mut setup.to));
                            ui.selectable_value(&mut setup.sine, false, "Square")
                                .on_hover_text("Its fundamental is measured: any frequency, exactly");
                            ui.selectable_value(&mut setup.sine, true, "Sine")
                                .on_hover_text("The generator's own sine, 130 Hz to 100 kHz in coarse steps");
                        });
                        ui.horizontal(|ui| {
                            ui.label("Generator port");
                            ui.add(
                                egui::TextEdit::singleline(&mut setup.port).desired_width(220.0).hint_text("find it"),
                            );
                        });
                    });
                    ui.horizontal_wrapped(|ui| {
                        if let Some(sweep) = &self.bode.running {
                            stop = ui.button("■ Stop sweep").clicked();
                            let (done, all) = sweep.progress();
                            ui.add(
                                egui::ProgressBar::new(done as f32 / all.max(1) as f32)
                                    .desired_width(160.0)
                                    .text(format!("{done} of {all}")),
                            );
                        } else {
                            start = ui
                                .button("▶ Sweep")
                                .on_hover_text("Needs the signal generator of tools/siggen: GPIO25 to the input")
                                .clicked();
                            reset = ui.button("Clear").clicked();
                        }
                    });
                }
                Source::Manual => {
                    ui.horizontal_wrapped(|ui| {
                        match self.bode.reading {
                            Ok(t) => ui.label(
                                RichText::new(format!(
                                    "Now {}   {:+.2} dB   {:+.1}°",
                                    fmt_si(t.hz, "Hz"),
                                    t.point().gain_db,
                                    t.phase_deg
                                ))
                                .monospace(),
                            ),
                            Err(why) => ui.label(RichText::new(why).color(pal.overload)),
                        };
                        reset = ui.button("Clear").clicked();
                    });
                    ui.label(
                        RichText::new(
                            "Change the frequency, wait, and the point appears once the reading holds still.",
                        )
                        .weak()
                        .small(),
                    );
                }
            }
            if !self.bode.note.is_empty() && setup.source == Source::Sweep {
                ui.label(&self.bode.note);
            }
            for c in (0..2).filter(|&c| self.s.correction[c].is_some()) {
                let text = format!("CH{} is being corrected: this plot shows what that leaves.", c + 1);
                ui.label(RichText::new(text).color(pal.overload));
            }
            ui.separator();
            let believed: Vec<Point> =
                points.iter().copied().filter(|p| p.coherence.is_none_or(|c| c >= setup.min_coherence)).collect();
            if believed.is_empty() {
                ui.label(if points.is_empty() {
                    "No points yet."
                } else {
                    "No point reaches the least coherence asked for."
                });
            }
            let margins = bode::margins(&believed);
            ui.horizontal_wrapped(|ui| {
                if let Some((hz, deg)) = margins.phase {
                    ui.label(
                        RichText::new(format!("0 dB at {}: phase margin {deg:.1}°", fmt_si(hz, "Hz")))
                            .color(pal.cursor),
                    );
                }
                if let Some((hz, db)) = margins.gain {
                    ui.label(
                        RichText::new(format!("−180° at {}: gain margin {db:.1} dB", fmt_si(hz, "Hz")))
                            .color(pal.trigger),
                    );
                }
                if margins == bode::Margins::default() && !believed.is_empty() {
                    ui.label(RichText::new("No 0 dB or −180° crossing in these points.").weak().small());
                }
            });
            let height = ((ui.available_height() - 40.0) / 2.0).clamp(90.0, 1000.0);
            let size = vec2(ui.available_width(), height);
            // Both charts share the frequency scale.
            let range = match setup.source {
                Source::Sweep => Some((setup.from, setup.to)),
                _ => None,
            };
            let gains: Vec<(f64, f64)> = believed.iter().map(|p| (p.hz, p.gain_db)).collect();
            let phases: Vec<(f64, f64)> =
                believed.iter().zip(bode::unwrapped(&believed)).map(|(p, deg)| (p.hz, deg)).collect();
            let gain = Chart {
                name: "Gain",
                unit: "dB",
                steps: &[1.0, 2.0, 5.0, 10.0, 20.0, 40.0],
                level: margins.phase.map(|_| 0.0),
                mark: margins.gain.map(|(hz, _)| (hz, pal.trigger)),
            };
            gain.draw(ui, pal, size, &gains, range, colours.ch(1));
            let phase = Chart {
                name: "Phase",
                unit: "°",
                steps: &[5.0, 15.0, 45.0, 90.0, 180.0, 360.0],
                level: margins.gain.map(|(hz, _)| {
                    // The half turn that was crossed.
                    let near = interpolate(&phases, hz);
                    ((near - 180.0) / 360.0).round() * 360.0 + 180.0
                }),
                mark: margins.phase.map(|(hz, _)| (hz, pal.cursor)),
            };
            phase.draw(ui, pal, size, &phases, range, colours.ch(1));
            ui.horizontal_wrapped(|ui| {
                save = ui.add_enabled(!points.is_empty(), egui::Button::new("Save CSV…")).clicked();
                for c in 0..2 {
                    let name = format!("Correct CH{} by this", c + 1);
                    let button = ui.add_enabled(believed.len() >= 2, egui::Button::new(name)).on_hover_text(
                        "From now on take this response out of the channel: of a probe or cable that was between \
                         CH1's signal and CH2. The lowest frequency counts as right",
                    );
                    if button.clicked() {
                        correct = Some((c, Correction::new(&believed)));
                    }
                }
                if ui.add_enabled(!points.is_empty(), egui::Button::new("Copy")).clicked() {
                    ui.ctx().copy_text(bode::csv(&points));
                }
            });
        });
        if setup.source != self.s.bode.source {
            self.bode.steady.clear();
            self.bode.held_up_to = 0;
        }
        setup.sanitize();
        self.s.bode = setup;
        self.show_bode = open;
        if let Some((c, Some(curve))) = correct {
            self.s.correction[c] = Some(Arc::new(curve));
        }
        if reset {
            self.bode_reset();
        }
        if start {
            self.start_sweep(ctx);
        }
        if stop {
            self.stop_sweep("Sweep stopped.".into());
        }
        if save {
            self.save_text(bode::csv(&points), "bode.csv");
        }
    }
}

/// Gain and phase of the strongest frequency on CH1, if the capture can give them.
fn manual_reading(f: &Frame, from: f64, to: f64) -> Result<Tone, &'static str> {
    let [Some(x), Some(y)] = &f.ch else { return Err("Both channels must be on.") };
    if (0..2).any(|c| analysis::overloaded(f, c, from, to)) {
        return Err("A channel is overloaded: choose a wider range.");
    }
    let r = f.range(from, to, x.len().min(y.len()));
    let (x, y) = (&x[r.clone()], &y[r]);
    let (lo, hi) = x.iter().fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
    if ((hi - lo) as f64) < analysis::min_swing(&f.settings, 0) {
        return Err("No signal on CH1.");
    }
    bode::tone(x, y, f.dt, None).ok_or("Too few periods on screen: choose a slower timebase.")
}

/// A field for a frequency of a sweep.
fn frequency_field(hz: &mut f64) -> egui::DragValue<'_> {
    let speed = (*hz * 0.01).max(0.1);
    egui::DragValue::new(hz)
        .speed(speed)
        .range(sweep::LOWEST_HZ..=sweep::HIGHEST_HZ)
        .custom_formatter(|v, _| fmt_si(v, "Hz"))
        .custom_parser(parse_frequency)
}

/// A frequency typed by hand, with k or M.
pub(super) fn parse_frequency(text: &str) -> Option<f64> {
    let t = text.trim().trim_end_matches("Hz").trim_end_matches("hz").trim();
    let (number, factor) = match t.chars().last()? {
        'k' | 'K' => (&t[..t.len() - 1], 1e3),
        'M' => (&t[..t.len() - 1], 1e6),
        _ => (t, 1.0),
    };
    number.trim().parse::<f64>().ok().map(|v| v * factor)
}

/// The value of a curve at a frequency, straight between its points on the log scale.
fn interpolate(curve: &[(f64, f64)], hz: f64) -> f64 {
    let after = curve.partition_point(|p| p.0 < hz).clamp(1, curve.len().max(2) - 1);
    let (Some(a), Some(b)) = (curve.get(after - 1), curve.get(after)) else {
        return curve.first().map_or(0.0, |p| p.1);
    };
    let part = (hz.log10() - a.0.log10()) / (b.0.log10() - a.0.log10()).max(1e-12);
    a.1 + (b.1 - a.1) * part.clamp(0.0, 1.0)
}

/// One of the two charts.
struct Chart<'a> {
    name: &'a str,
    unit: &'a str,
    /// Grid steps to choose from.
    steps: &'a [f64],
    /// A level to mark, and a frequency with its colour.
    level: Option<f64>,
    mark: Option<(f64, Color32)>,
}

impl Chart<'_> {
    fn draw(
        &self,
        ui: &mut Ui,
        pal: &theme::Palette,
        size: egui::Vec2,
        curve: &[(f64, f64)],
        range: Option<(f64, f64)>,
        color: Color32,
    ) {
        let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 3.0, pal.background);
        let font = FontId::monospace(11.0);
        p.text(rect.right_top() + vec2(-6.0, 3.0), Align2::RIGHT_TOP, self.name, font.clone(), pal.label);
        if curve.is_empty() {
            return;
        }
        // Frequencies: the sweep's range, or the points' with a little room.
        let first = curve.first().map_or(1.0, |p| p.0);
        let last = curve.last().map_or(1.0, |p| p.0);
        let (mut from, mut to) = range.unwrap_or((first, last));
        (from, to) = (from.min(first), to.max(last));
        if to / from < 1.5 {
            (from, to) = (from / 1.25, to * 1.25);
        }
        let (mut lo, mut hi) = curve.iter().fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p.1), b.max(p.1)));
        if let Some(level) = self.level {
            (lo, hi) = (lo.min(level), hi.max(level));
        }
        // About four grid lines, with the curve inside.
        let step = *self.steps.iter().find(|&&s| (hi - lo) / s <= 5.0).unwrap_or(self.steps.last().unwrap_or(&1.0));
        let (bottom, mut top) = ((lo / step - 0.2).floor() * step, (hi / step + 0.2).ceil() * step);
        if top <= bottom {
            top = bottom + step;
        }
        let plot = Rect::from_min_max(rect.min + vec2(46.0, 6.0), rect.max - vec2(8.0, 16.0));
        if plot.width() < 40.0 || plot.height() < 30.0 {
            return;
        }
        let span = (to / from).log10();
        let x_of = |hz: f64| plot.left() + ((hz / from).log10() / span) as f32 * plot.width();
        let y_of = |v: f64| plot.bottom() - ((v - bottom) / (top - bottom)) as f32 * plot.height();
        let grid = Stroke::new(1.0, pal.grid);
        let mut v = bottom;
        while v <= top + step * 0.01 {
            let y = y_of(v);
            p.line_segment([pos2(plot.left(), y), pos2(plot.right(), y)], grid);
            p.text(
                pos2(plot.left() - 4.0, y),
                Align2::RIGHT_CENTER,
                format!("{v:.0}{}", self.unit),
                font.clone(),
                pal.label,
            );
            v += step;
        }
        let mut decade = 10f64.powf(from.log10().floor());
        while decade <= to {
            for part in 1..10 {
                let hz = decade * part as f64;
                if !(from..=to).contains(&hz) {
                    continue;
                }
                let x = x_of(hz);
                let strong = part == 1;
                let line = if strong { Stroke::new(1.0, pal.grid_axis) } else { grid };
                p.line_segment([pos2(x, plot.top()), pos2(x, plot.bottom())], line);
                // Labels where there is room for them.
                if strong || (span < 2.0 && (part == 2 || part == 5)) {
                    // The labels at the ends stay inside.
                    let align = if x > plot.right() - 24.0 { Align2::RIGHT_TOP } else { Align2::CENTER_TOP };
                    p.text(pos2(x, plot.bottom() + 2.0), align, fmt_knob(hz, "Hz"), font.clone(), pal.label);
                }
            }
            decade *= 10.0;
        }
        let clip = ui.painter_at(plot.expand(3.0));
        if let Some(level) = self.level {
            let y = y_of(level);
            clip.line_segment([pos2(plot.left(), y), pos2(plot.right(), y)], Stroke::new(1.0, pal.text));
        }
        if let Some((hz, color)) = self.mark {
            let x = x_of(hz);
            clip.line_segment([pos2(x, plot.top()), pos2(x, plot.bottom())], Stroke::new(1.2, color));
        }
        let line: Vec<Pos2> = curve.iter().map(|&(hz, v)| pos2(x_of(hz), y_of(v))).collect();
        // Dots while there are few enough to tell apart.
        if line.len() < plot.width() as usize / 8 {
            for &at in &line {
                clip.circle_filled(at, 2.5, color);
            }
        }
        if line.len() > 1 {
            clip.line(line, Stroke::new(1.4, color));
        }
        if let Some(at) = resp.hover_pos().filter(|p| plot.contains(*p)) {
            let hz = from * 10f64.powf(((at.x - plot.left()) / plot.width()) as f64 * span);
            let nearest = curve.iter().min_by(|a, b| (a.0 / hz).ln().abs().total_cmp(&(b.0 / hz).ln().abs()));
            if let Some(&(hz, v)) = nearest {
                clip.circle_stroke(pos2(x_of(hz), y_of(v)), 4.0, Stroke::new(1.5, pal.cursor));
                resp.on_hover_text_at_pointer(format!("{}\n{v:.2} {}", fmt_si(hz, "Hz"), self.unit));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_frequencies_and_values_between_points() {
        assert_eq!(parse_frequency("1.5k"), Some(1500.0));
        assert_eq!(parse_frequency(" 2 MHz"), Some(2e6));
        assert_eq!(parse_frequency("130"), Some(130.0));
        assert_eq!(parse_frequency("abc"), None);
        let curve = [(10.0, 0.0), (1000.0, 20.0)];
        assert!((interpolate(&curve, 100.0) - 10.0).abs() < 1e-9);
        assert_eq!(interpolate(&curve[..1], 100.0), 0.0);
        assert_eq!(interpolate(&[], 100.0), 0.0);
    }
}
