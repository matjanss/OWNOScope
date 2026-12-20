//! The Bode plot: gain and phase of CH2 against CH1, from broadband captures, from a
//! sweep of the signal generator, or from a generator set by hand.

use super::controls::channel_options;
use super::corner::Corner;
use super::outputs::{self, Command, Device, User, frequency_field, level_field};
use super::tool_window::contents;
use super::*;
use crate::bode::{self, Point, Steady, Tone, Transfer};
use crate::correction::Correction;
use crate::lang::{fill, tr};
use crate::settings::MAX_CHANNELS;
use crate::stimulus::{self, Band, Kind};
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
    /// What the sweep sets: the program's one generator, copied in by `follow` (the
    /// Signal generator card owns the choice, so nothing of it is saved here).
    #[serde(skip)]
    pub generator: Kind,
    /// Its level, in the unit of the kind it was set for (`level_for`), and other levels
    /// from some frequencies on.
    pub level: f64,
    pub level_for: Kind,
    pub bands: Vec<Band>,
    /// What goes into the thing under test, then what comes out of it.
    pub pair: Pair,
    /// Capture on the generator's sync output, wired to the multi port.
    pub sync: bool,
    /// Self-test: the test generator drives its second output like the first.
    pub both: bool,
    /// Points with less coherence than this are not drawn.
    pub min_coherence: f64,
    /// Where the generator is, and the sound output's samples a second: copied in as
    /// `generator` is.
    #[serde(skip)]
    pub port: String,
    #[serde(skip)]
    pub rate: u32,
}

impl Default for BodeSetup {
    fn default() -> Self {
        BodeSetup {
            source: Source::Captures,
            from: 100.0,
            to: 100e3,
            per_decade: 10,
            sine: false,
            generator: Kind::default(),
            level: Kind::default().default_level(),
            level_for: Kind::default(),
            bands: Vec::new(),
            pair: Pair::default(),
            sync: false,
            both: false,
            min_coherence: 0.9,
            port: String::new(),
            rate: stimulus::SOUND_RATE,
        }
    }
}

impl BodeSetup {
    /// Take the program's generator. Another kind has another unit for the levels.
    pub fn follow(&mut self, kind: Kind, port: &str, rate: u32) {
        if self.level_for != kind {
            (self.level, self.level_for) = (kind.default_level(), kind);
            self.bands.clear();
        }
        (self.generator, self.rate) = (kind, rate);
        self.port = port.to_string();
    }

    pub fn sanitize(&mut self) {
        let within = |v: f64, d: f64| if v.is_finite() { v.clamp(sweep::LOWEST_HZ, sweep::HIGHEST_HZ) } else { d };
        self.from = within(self.from, 100.0);
        self.to = within(self.to, 100e3).max(self.from);
        self.per_decade = self.per_decade.clamp(1, 100);
        // Before `follow`, the levels are still those of the kind they were set for.
        let (_, levels) = self.level_for.level();
        let default = self.level_for.default_level();
        let fit = |v: f64| if v.is_finite() { v.clamp(*levels.start(), *levels.end()) } else { default };
        self.level = fit(self.level);
        self.bands.truncate(MOST_BANDS);
        for band in &mut self.bands {
            band.level = fit(band.level);
            band.from = within(band.from, 1000.0);
        }
        self.min_coherence = if self.min_coherence.is_finite() { self.min_coherence.clamp(0.0, 1.0) } else { 0.9 };
    }
}

/// Which window the running sweep belongs to: they share the machinery, one sweep at a time.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) enum Owner {
    #[default]
    Bode,
    /// The Impedance tab of the Audio tests window.
    Audio,
}

/// Most levels besides the first.
const MOST_BANDS: usize = 8;

/// What the Bode window holds between frames.
pub(super) struct BodeState {
    pub(super) transfer: Transfer,
    /// The settings the captures collected belong to, and the number of the last one.
    collected: Option<analysis::Comparable>,
    held_up_to: u64,
    pub(super) running: Option<Sweep>,
    /// Points of the last sweep, or of the sweep by hand.
    pub(super) swept: Vec<Point>,
    pub(super) by_hand: Vec<Point>,
    steady: Steady,
    /// The newest reading of a sweep by hand, and why there is none.
    reading: Result<Tone, String>,
    pub(super) note: String,
    /// What the source was measured to put out (`--calibrate-source`), for this sweep.
    cal: Option<crate::source_cal::SourceCal>,
    /// Whose sweep runs; the Bode plot's own points wait in `stash` while another's does.
    pub(super) owner: Owner,
    stash: Vec<Point>,
}

impl Default for BodeState {
    fn default() -> Self {
        BodeState {
            transfer: Transfer::default(),
            collected: None,
            held_up_to: 0,
            running: None,
            swept: Vec::new(),
            by_hand: Vec::new(),
            steady: Steady::default(),
            reading: Err(tr("Waiting for a capture.").into()),
            note: String::new(),
            cal: None,
            owner: Owner::Bode,
            stash: Vec::new(),
        }
    }
}

impl OscApp {
    /// Whether the Bode plot takes captures at the moment.
    fn bode_collects(&self, source: Source) -> bool {
        self.open.bode && self.s.bode.source == source && self.bode.running.is_none()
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
            self.bode.reading = manual_reading(&f, from, to, self.s.bode.pair);
            match &self.bode.reading {
                Ok(tone) => {
                    if let Some(p) = self.bode.steady.push(*tone) {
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
        let mut frames = self.core().recent().read().newer_than(self.bode.held_up_to);
        if self.bode.held_up_to == 0 || !frames.iter().any(|f| f.seq == newest.seq) {
            frames = vec![newest.clone()];
        }
        self.bode.held_up_to = newest.seq;
        let (from, to) = self.span();
        let pair = self.s.bode.pair.indices();
        for f in frames {
            if analysis::comparable(&f) != comparable || pair.iter().any(|&c| analysis::overloaded(&f, c, from, to)) {
                continue;
            }
            if let (Some(x), Some(y)) = (&f.ch[pair[0]], &f.ch[pair[1]]) {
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

    /// What the running sweep, or the one about to start, is set up with.
    fn sweep_setup(&self, owner: Owner) -> BodeSetup {
        match owner {
            Owner::Bode => self.s.bode.clone(),
            Owner::Audio => self.s.audio.sweep.clone(),
        }
    }

    pub(super) fn start_sweep(&mut self, ctx: &egui::Context) {
        self.start_sweep_as(ctx, Owner::Bode);
    }

    pub(super) fn start_sweep_as(&mut self, ctx: &egui::Context, owner: Owner) {
        // Another's sweep ends first, giving back what it kept.
        self.stop_sweep(tr("Sweep stopped: another one started.").into());
        self.follow_generator();
        self.take_generator(User::Bode, tr("the Bode sweep"));
        self.bode.owner = owner;
        if owner == Owner::Audio {
            self.bode.stash = std::mem::take(&mut self.bode.swept);
        }
        self.cancel_auto_set();
        self.close_capture();
        let setup = self.sweep_setup(owner);
        let b = &setup;
        let sine = b.sine;
        // What the source can do.
        let point = b.generator.sweep_signal(b.from, sine, b.level);
        let (lowest, highest) = b.generator.range(&point, b.rate);
        let frequencies = bode::frequencies(b.from.max(lowest), b.to.min(highest), b.per_decade);
        let (mut sweep, step) = Sweep::start(self.s.settings, b.pair, frequencies, self.started.elapsed());
        // Only the DAC's cosine generator, above its waves, knows its frequency badly.
        // Measured, it is known better than the constants say.
        let key = crate::source_cal::key(&format!("{:?}", b.generator), &b.port);
        let cal = crate::source_cal::SourceCal::load(&key).filter(|c| !c.stale(crate::source_cal::now()));
        sweep.coarse =
            sine && b.generator == Kind::TestGenerator && b.to > crate::generator::FASTEST_WAVE && cal.is_none();
        sweep.settle = b.generator.settle();
        if b.sync {
            sweep.use_sync();
        }
        self.s.settings = sweep.wanted;
        self.bode.running = Some(sweep);
        let device = Device { kind: b.generator, port: b.port.clone(), rate: b.rate };
        let both = b.both;
        self.outputs.open(User::Bode, device, both, ctx.clone());
        self.bode.swept.clear();
        self.bode.note =
            if cal.is_some() { tr("Sweeping, with the source's calibration…") } else { tr("Sweeping…") }.into();
        self.bode.cal = cal;
        self.take_step(step);
    }

    /// End a sweep and put the scope's settings back.
    pub(super) fn stop_sweep(&mut self, note: String) {
        let Some(sweep) = self.bode.running.take() else { return };
        self.s.settings = sweep.original;
        self.outputs.close(User::Bode);
        if self.bode.owner == Owner::Audio {
            let points = std::mem::replace(&mut self.bode.swept, std::mem::take(&mut self.bode.stash));
            self.audio_sweep_ended(points);
        }
        self.bode.owner = Owner::Bode;
        self.bode.note = note;
        self.reset_statistics();
    }

    fn take_step(&mut self, step: Step) {
        match step {
            Step::Wait => {}
            Step::Generate(hz) => {
                let setup = self.sweep_setup(self.bode.owner);
                let b = &setup;
                let level = stimulus::level_at(b.level, &b.bands, hz);
                // What the source gives for the frequency asked for is not always that.
                let asked = self.bode.cal.as_ref().map_or(hz, |c| c.asked_for(hz));
                // Nor is the size: ask for more of a source that gives less.
                let level = match self.bode.cal.as_ref().and_then(|c| c.amplitude).filter(|a| (0.5..=2.0).contains(a)) {
                    Some(size) => (level / size).clamp(*b.generator.level().1.start(), *b.generator.level().1.end()),
                    None => level,
                };
                self.outputs.send(User::Bode, Command::Set(b.generator.sweep_signal(asked, b.sine, level)));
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
            self.stop_sweep(tr("Sweep stopped: the settings were changed.").into());
            // Stopping the scope must not start it again.
            self.s.settings.running = kept.running;
            return;
        }
        if sweep.stalled(now) {
            let why = sweep.stalled_text();
            self.stop_sweep(why.into());
            return;
        }
        let Some(answer) = self.outputs.answer(User::Bode) else { return };
        match answer {
            Ok(outputs::Reply { hz, .. }) => {
                let Some(sweep) = &mut self.bode.running else { return };
                let step = sweep.generated(hz, now);
                self.take_step(step);
            }
            Err(e) => {
                let setup = self.sweep_setup(self.bode.owner);
                let b = &setup;
                crate::source_cal::mark_lost(&crate::source_cal::key(&format!("{:?}", b.generator), &b.port));
                self.stop_sweep(format!("Sweep stopped: {e}"));
            }
        }
    }

    pub(super) fn bode_window(&mut self, ctx: &egui::Context) {
        if !self.open.bode {
            // Nothing sweeps behind a closed window.
            if self.bode.owner == Owner::Bode {
                self.stop_sweep(tr("Sweep stopped.").into());
            }
            return;
        }
        if self.bode.running.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        tool_window("Bode plot").default_size([620.0, 560.0]).show(
            self,
            ctx,
            |app| &mut app.open.bode,
            Self::bode_body,
        );
    }

    /// What the popup on the gain chart holds: how the points are made.
    pub(super) fn bode_rows(&mut self, ui: &mut Ui) {
        let pal = self.ui_pal();
        let column = ui_kit::column(ui, &popup_words());
        let sweeping = self.bode.running.is_some();
        let external = self.st().limits.trigger.external;
        let (colours, count) = (self.ui_colours(), self.st().channels());
        let was = self.s.bode.pair;
        let mut shared = self.s.generator.chosen();
        let setup = &mut self.s.bode;
        ui.add_enabled_ui(!sweeping, |ui| {
            let labels = [tr("Input"), tr("Output")];
            decoding::pair_lines(ui, pal, colours, (column, count), labels, &mut setup.pair);
            ui_kit::line(ui, pal, column, tr("Points per decade"), |ui| {
                let drag = egui::DragValue::new(&mut setup.per_decade).speed(0.2).range(1..=100);
                ui_kit::value_box(ui, 48.0, drag);
            });
            match setup.source {
                Source::Captures => {
                    ui_kit::line(ui, pal, column, tr("Least coherence"), |ui| {
                        let drag = egui::DragValue::new(&mut setup.min_coherence).speed(0.005).range(0.0..=1.0);
                        let [a, b] = setup.pair.indices().map(|c| c + 1);
                        let about = fill(
                            tr("1 where CH{} follows from CH{} alone; points below this are hidden (needs two \
                                captures)"),
                            &[&b, &a],
                        );
                        ui_kit::value_box(ui, 56.0, drag).on_hover_text(about);
                    });
                }
                Source::Sweep => {
                    generator_rows(ui, pal, column, setup, &mut shared, external);
                    ui_kit::line(ui, pal, column, tr("From"), |ui| {
                        ui_kit::value_box(ui, 80.0, frequency_field(&mut setup.from));
                    });
                    ui_kit::line(ui, pal, column, tr("To"), |ui| {
                        ui_kit::value_box(ui, 80.0, frequency_field(&mut setup.to));
                    });
                    let kinds = [(false, RichText::new(tr("Square"))), (true, RichText::new(tr("Sine")))];
                    let hints = [
                        tr("Its fundamental is measured: any frequency, exactly"),
                        tr("On the test generator: from its DAC up to 50 kHz, above that its coarse sine generator \
                            up to 100 kHz"),
                    ];
                    ui_kit::segmented_hints(ui, pal, &mut setup.sine, &kinds, &hints);
                    level_rows(ui, pal, column, setup);
                }
                Source::Manual => {}
            }
        });
        setup.sanitize();
        self.s.generator.choose(shared);
        // What was collected is of other channels.
        if setup.pair != was {
            self.bode.transfer.clear();
            self.bode.swept.clear();
            self.bode.by_hand.clear();
            self.bode.steady.clear();
            self.bode.held_up_to = 0;
        }
    }

    fn bode_body(&mut self, ui: &mut Ui) {
        let mut setup = self.s.bode.clone();
        let pal = self.screen_pal();
        let points = self.bode_points();
        let (mut start, mut stop, mut reset, mut save) = (false, false, false, false);
        let mut correct = None;
        let ui_pal = self.ui_pal();
        let pair = self.s.bode.pair.indices();
        let [a, b] = pair.map(|c| c + 1);
        let names = channel_options(&self.s.settings, self.ui_colours());
        contents(ui, |ui| {
            (start, stop, reset) = self.bode_source(ui, &mut setup, [a, b]);
            for c in (0..MAX_CHANNELS).filter(|&c| self.s.correction[c].is_some()) {
                // A correction kept for a channel the scope has not got has no name.
                let name = names.get(c).map_or_else(|| format!("CH{}", c + 1), |n| n.1.text().to_string());
                let text = format!("{name} is being corrected: this plot shows what that leaves.");
                ui.label(RichText::new(text).color(ui_pal.overload));
            }
            let believed: Vec<Point> =
                points.iter().copied().filter(|p| p.coherence.is_none_or(|c| c >= setup.min_coherence)).collect();
            if believed.is_empty() {
                ui.label(if points.is_empty() {
                    tr("No points yet.")
                } else {
                    tr("No point reaches the least coherence asked for.")
                });
            }
            let margins = bode::margins(&believed);
            bode_margins(ui, pal, &margins, !believed.is_empty());
            self.bode_charts(ui, &setup, &believed, margins);
            (save, correct) = bode_buttons(ui, &points, &believed, [a, b]);
        });
        // The rest of the setup is the popup's.
        if setup.source != self.s.bode.source {
            self.bode.steady.clear();
            self.bode.held_up_to = 0;
            self.s.bode.source = setup.source;
        }
        if let Some((c, Some(curve))) = correct {
            self.s.correction[c] = Some(Arc::new(curve));
        }
        if reset {
            self.bode_reset();
        }
        if start {
            self.start_sweep(ui.ctx());
        }
        if stop {
            self.stop_sweep(tr("Sweep stopped.").into());
        }
        if save {
            self.save_text(bode::csv(&points), "bode.csv");
        }
    }

    /// The card at the top: where the points come from, and that source's buttons.
    /// Returns whether to start, stop or reset.
    fn bode_source(&mut self, ui: &mut Ui, setup: &mut BodeSetup, [a, b]: [usize; 2]) -> (bool, bool, bool) {
        let pal = self.screen_pal();
        let ui_pal = self.ui_pal();
        let (mut start, mut stop, mut reset) = (false, false, false);
        let sweeping = self.bode.running.is_some();
        let controls = |ui: &mut Ui| {
            ui.add_enabled_ui(!sweeping, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui_kit::field(ui, ui_pal, "source", "", |ui| {
                        ui_kit::segmented_hints(
                            ui,
                            ui_pal,
                            &mut setup.source,
                            &[
                                (Source::Captures, RichText::new(tr("From captures"))),
                                (Source::Sweep, RichText::new(tr("Sweep"))),
                                (Source::Manual, RichText::new(tr("By hand"))),
                            ],
                            &[
                                &fill(tr("Noise, a chirp or a square wave on CH{}: many frequencies at once"), &[&a]),
                                tr("The program sets the signal generator to one frequency after another"),
                                tr("Set any generator by hand; each steady reading becomes a point"),
                            ],
                        );
                    });
                });
            });
            let about = fill(tr("CH{} is what goes into the thing under test, CH{} what comes out of it."), &[&a, &b]);
            ui.label(RichText::new(about).weak().small());
            match setup.source {
                Source::Captures => {
                    ui.horizontal_wrapped(|ui| {
                        reset = ui.button(tr("Reset")).clicked();
                        ui.monospace(fill(tr("{} captures"), &[&format!("{:>5}", self.bode.transfer.count)]));
                    });
                }
                Source::Sweep => {
                    ui.horizontal_wrapped(|ui| {
                        if let Some(sweep) = &self.bode.running {
                            stop = ui.button(tr("■ Stop sweep")).clicked();
                            let (done, all) = sweep.progress();
                            ui.add(
                                egui::ProgressBar::new(done as f32 / all.max(1) as f32)
                                    .desired_width(160.0)
                                    .text(format!("{done} of {all}")),
                            );
                        } else {
                            start = ui.button(tr("▶ Sweep")).on_hover_text(tr(setup.generator.port_help().1)).clicked();
                            reset = ui.button(tr("Clear")).clicked();
                        }
                    });
                }
                Source::Manual => {
                    ui.horizontal_wrapped(|ui| {
                        match &self.bode.reading {
                            Ok(t) => ui.label(
                                RichText::new(format!(
                                    "Now {}   {:>+7.2} dB   {:>+6.1}°",
                                    fmt_steady(t.hz, "Hz"),
                                    t.point().gain_db,
                                    t.phase_deg
                                ))
                                .monospace(),
                            ),
                            Err(why) => ui.label(RichText::new(why.as_str()).color(pal.overload)),
                        };
                        reset = ui.button(tr("Clear")).clicked();
                    });
                    ui.label(
                        RichText::new(tr(
                            "Change the frequency, wait, and the point appears once the reading holds still.",
                        ))
                        .weak()
                        .small(),
                    );
                }
            }
            if !self.bode.note.is_empty() && setup.source == Source::Sweep {
                ui.label(&self.bode.note);
            }
            if setup.source == Source::Sweep && self.bode.running.is_none() {
                let key = crate::source_cal::key(&format!("{:?}", setup.generator), &setup.port);
                let cal = crate::source_cal::SourceCal::load(&key);
                let text = super::source_calibration::describe(cal.as_ref(), crate::source_cal::now());
                ui.label(RichText::new(text).weak().small())
                    .on_hover_text(tr("Measured with the Calibrate button of the Signal generator card"));
            }
        };
        ui_kit::group(ui, ui_pal, controls);
        (start, stop, reset)
    }

    /// Gain and phase over frequency.
    fn bode_charts(&mut self, ui: &mut Ui, setup: &BodeSetup, believed: &[Point], margins: bode::Margins) {
        let pal = self.screen_pal();
        let colours = self.screen_colours();
        let height = ((ui.available_height() - 40.0) / 2.0).clamp(90.0, 1000.0);
        let size = vec2(ui.available_width(), height);
        // Both charts share the frequency scale.
        let range = match setup.source {
            Source::Sweep => Some((setup.from, setup.to)),
            _ => None,
        };
        let gains: Vec<(f64, f64)> = believed.iter().map(|p| (p.hz, p.gain_db)).collect();
        let phases: Vec<(f64, f64)> =
            believed.iter().zip(bode::unwrapped(believed)).map(|(p, deg)| (p.hz, deg)).collect();
        let gain = Chart {
            name: tr("Gain"),
            unit: tr("dB"),
            steps: &[1.0, 2.0, 5.0, 10.0, 20.0, 40.0],
            level: margins.phase.map(|_| 0.0),
            mark: margins.gain.map(|(hz, _)| (hz, pal.trigger)),
        };
        let chart = gain.draw(ui, pal, size, &gains, range, colours.ch(1));
        // Inside the plot, right of the scale's numbers.
        self.corner_button(ui, chart.min + vec2(50.0, 8.0), Corner::Bode);
        let phase = Chart {
            name: tr("Phase"),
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
    }
}

/// Phase and gain margins, or that the points give none.
fn bode_margins(ui: &mut Ui, pal: &theme::Palette, margins: &bode::Margins, any: bool) {
    ui.horizontal_wrapped(|ui| {
        if let Some((hz, deg)) = margins.phase {
            ui.label(
                RichText::new(fill(tr("0 dB at {}: phase margin {}°"), &[&fmt_si(hz, "Hz"), &format!("{:.1}", deg)]))
                    .color(pal.cursor),
            );
        }
        if let Some((hz, db)) = margins.gain {
            ui.label(
                RichText::new(fill(tr("−180° at {}: gain margin {} dB"), &[&fmt_si(hz, "Hz"), &format!("{:.1}", db)]))
                    .color(pal.trigger),
            );
        }
        if *margins == bode::Margins::default() && any {
            ui.label(RichText::new(tr("No 0 dB or −180° crossing in these points.")).weak().small());
        }
    });
}

/// Below the charts: save, copy, and take the response out of a channel.
/// Returns whether to save, and the correction asked for.
fn bode_buttons(
    ui: &mut Ui,
    points: &[Point],
    believed: &[Point],
    [a, b]: [usize; 2],
) -> (bool, Option<(usize, Option<Correction>)>) {
    let (mut save, mut correct) = (false, None);
    ui.horizontal_wrapped(|ui| {
        save = ui.add_enabled(!points.is_empty(), egui::Button::new(tr("Save CSV…"))).clicked();
        for c in [a - 1, b - 1] {
            let name = fill(tr("Correct CH{} by this"), &[&(c + 1)]);
            let about = fill(
                tr("From now on take this response out of the channel: of a probe or cable that was between \
                            CH{}'s signal and CH{}. The lowest frequency counts as right"),
                &[&a, &b],
            );
            let button = ui.add_enabled(believed.len() >= 2, egui::Button::new(name)).on_hover_text(about);
            if button.clicked() {
                correct = Some((c, Correction::new(believed)));
            }
        }
        if ui.add_enabled(!points.is_empty(), egui::Button::new(tr("Copy"))).clicked() {
            ui.ctx().copy_text(bode::csv(points));
        }
    });
    (save, correct)
}

/// A field for a level, in the unit of the generator.
/// The names of the popup's rows, for the width of their column.
pub(super) fn popup_words() -> [&'static str; 10] {
    [
        tr("Input"),
        tr("Output"),
        tr("Points per decade"),
        tr("Least coherence"),
        tr("Generator"),
        tr("Device"),
        tr("From"),
        tr("To"),
        tr("Level"),
        tr("Where"),
    ]
}

/// Which generator the sweep sets: the program's own, which can be changed from here.
pub(super) fn generator_rows(
    ui: &mut Ui,
    pal: &theme::Palette,
    column: f32,
    setup: &mut BodeSetup,
    shared: &mut generator_card::Chosen,
    external: bool,
) {
    outputs::source_line(ui, pal, column, shared);
    // What is picked here is in force at once, for the rows below.
    setup.follow(shared.kind, &shared.port, shared.rate);
    if external {
        ui_kit::toggle_row(ui, pal, &mut setup.sync, tr("Capture on its sync")).on_hover_text(tr(
            "Wire the generator's sync output (3.3 or 5 V logic) to the scope's multi port: each capture then \
             starts on it. Not yet tried with a sync signal",
        ));
    }
    if setup.generator == Kind::TestGenerator {
        let about = fill(
            tr("The test generator drives its second output like the first: with that one on CH{} the sweep \
                should read 0 dB and 0° at every frequency"),
            &[&(setup.pair.b().index() + 1)],
        );
        ui_kit::toggle_row(ui, pal, &mut setup.both, tr("Self-test on both outputs")).on_hover_text(about);
    }
}

/// The level of the sweep, and where it changes.
pub(super) fn level_rows(ui: &mut Ui, pal: &theme::Palette, column: f32, setup: &mut BodeSetup) {
    let kind = setup.generator;
    let tested = kind == Kind::TestGenerator;
    if tested && !setup.sine {
        // A square wave from it has one level.
        return;
    }
    let hint = match kind {
        Kind::TestGenerator => tr("Peak to peak; above 50 kHz the generator can only halve it, in three steps"),
        Kind::Sound => tr("Of the loudest the program can play; the system's volume comes on top"),
        _ => tr("Peak to peak, as the generator sets it into its load"),
    };
    ui_kit::line(ui, pal, column, tr("Level"), |ui| {
        ui_kit::value_box(ui, 80.0, level_field(&mut setup.level, kind)).on_hover_text(hint);
    });
    let mut gone = None;
    for (i, band) in setup.bands.iter_mut().enumerate() {
        ui_kit::line(ui, pal, column, tr("From"), |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui_kit::value_box(ui, 64.0, frequency_field(&mut band.from));
            ui_kit::value_box(ui, 54.0, level_field(&mut band.level, kind));
            if ui.small_button("×").on_hover_text(tr("Remove")).clicked() {
                gone = Some(i);
            }
        });
    }
    if let Some(i) = gone {
        setup.bands.remove(i);
    }
    let more = setup.bands.len() < MOST_BANDS;
    if ui
        .add_enabled(more, egui::Button::new(tr("Another from…")))
        .on_hover_text(tr("Another level higher up"))
        .clicked()
    {
        let from = setup.bands.last().map_or((setup.from * setup.to).sqrt(), |b| (b.from * 10.0).min(setup.to));
        setup.bands.push(Band { from, level: setup.level });
    }
}

/// Gain and phase of the strongest frequency on CH1, if the capture can give them.
fn manual_reading(f: &Frame, from: f64, to: f64, pair: Pair) -> Result<Tone, String> {
    let [a, b] = pair.indices();
    let (Some(x), Some(y)) = (&f.ch[a], &f.ch[b]) else { return Err(tr("Both channels must be on.").into()) };
    if pair.indices().iter().any(|&c| analysis::overloaded(f, c, from, to)) {
        return Err(tr("A channel is overloaded: choose a wider range.").into());
    }
    let r = f.range(from, to, x.len().min(y.len()));
    let (x, y) = (&x[r.clone()], &y[r]);
    let (lo, hi) = x.iter().fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
    if ((hi - lo) as f64) < analysis::min_swing(&f.settings, a) {
        return Err(fill(tr("No signal on CH{}."), &[&(a + 1)]));
    }
    bode::tone(x, y, f.dt, None).ok_or_else(|| tr("Too few periods on screen: choose a slower timebase.").into())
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
pub(super) fn interpolate(curve: &[(f64, f64)], hz: f64) -> f64 {
    let after = curve.partition_point(|p| p.0 < hz).clamp(1, curve.len().max(2) - 1);
    let (Some(a), Some(b)) = (curve.get(after - 1), curve.get(after)) else {
        return curve.first().map_or(0.0, |p| p.1);
    };
    let part = (hz.log10() - a.0.log10()) / (b.0.log10() - a.0.log10()).max(1e-12);
    a.1 + (b.1 - a.1) * part.clamp(0.0, 1.0)
}

/// One of the two charts.
pub(super) struct Chart<'a> {
    pub(super) name: &'a str,
    pub(super) unit: &'a str,
    /// Grid steps to choose from.
    pub(super) steps: &'a [f64],
    /// A level to mark, and a frequency with its colour.
    pub(super) level: Option<f64>,
    pub(super) mark: Option<(f64, Color32)>,
}

impl Chart<'_> {
    pub(super) fn draw(
        &self,
        ui: &mut Ui,
        pal: &theme::Palette,
        size: egui::Vec2,
        curve: &[(f64, f64)],
        range: Option<(f64, f64)>,
        color: Color32,
    ) -> Rect {
        self.draw_all(ui, pal, size, &[(curve, color)], range)
    }

    /// The same with several curves on the same axes.
    pub(super) fn draw_all(
        &self,
        ui: &mut Ui,
        pal: &theme::Palette,
        size: egui::Vec2,
        curves: &[(&[(f64, f64)], Color32)],
        range: Option<(f64, f64)>,
    ) -> Rect {
        let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 3.0, pal.background);
        let font = FontId::monospace(11.0);
        p.text(rect.right_top() + vec2(-6.0, 3.0), Align2::RIGHT_TOP, self.name, font.clone(), pal.label);
        let points = || curves.iter().flat_map(|(c, _)| c.iter());
        if points().next().is_none() {
            return rect;
        }
        // Frequencies: the sweep's range, or the points' with a little room.
        let first = points().fold(f64::MAX, |a, p| a.min(p.0));
        let last = points().fold(f64::MIN, |a, p| a.max(p.0));
        let (mut from, mut to) = range.unwrap_or((first, last));
        (from, to) = (from.min(first), to.max(last));
        if to / from < 1.5 {
            (from, to) = (from / 1.25, to * 1.25);
        }
        let (mut lo, mut hi) = points().fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p.1), b.max(p.1)));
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
            return rect;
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
        for &(curve, color) in curves {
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
        }
        if let Some(at) = resp.hover_pos().filter(|p| plot.contains(*p)) {
            let hz = from * 10f64.powf(((at.x - plot.left()) / plot.width()) as f64 * span);
            let nearest = curves
                .iter()
                .flat_map(|(c, _)| c.iter())
                .min_by(|a, b| (a.0 / hz).ln().abs().total_cmp(&(b.0 / hz).ln().abs()));
            if let Some(&(hz, v)) = nearest {
                clip.circle_stroke(pos2(x_of(hz), y_of(v)), 4.0, Stroke::new(1.5, pal.cursor));
                resp.on_hover_text_at_pointer(format!("{}\n{v:.2} {}", fmt_si(hz, "Hz"), self.unit));
            }
        }
        rect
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
