//! The window: scope screen, controls and measurements.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::time::Instant;

use egui::{
    Align, Align2, Color32, CornerRadius, FontId, Layout, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2,
    vec2,
};
use serde::{Deserialize, Serialize};

use crate::acquisition::{self, Frame, Shared, SourceKind, Status};
use crate::firmware;
use crate::measure::{self, ChanMeas, DelayHit, DelaySettings, Stats};
use crate::settings::*;

const BG: Color32 = Color32::from_rgb(10, 13, 18);
const GRID: Color32 = Color32::from_rgb(40, 48, 60);
const GRID_AXIS: Color32 = Color32::from_rgb(70, 82, 100);
pub const CH_COLOR: [Color32; 2] = [Color32::from_rgb(245, 212, 66), Color32::from_rgb(62, 199, 240)];
const MATH_COLOR: Color32 = Color32::from_rgb(232, 106, 216);
const TRIG_COLOR: Color32 = Color32::from_rgb(255, 140, 58);
const CURSOR_COLOR: Color32 = Color32::from_rgb(140, 230, 140);
const DELAY_COLOR: Color32 = Color32::from_rgb(255, 255, 255);

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    settings: Settings,
    delay: DelaySettings,
    math: MathOp,
    cursor_mode: CursorMode,
    cursor_t: [f64; 2],
    cursor_v: [f64; 2],
    cursor_ch: usize,
    firmware_override: Option<PathBuf>,
    persistence: bool,
    show_reference: bool,
}

impl Default for Saved {
    fn default() -> Self {
        Saved {
            settings: Settings::default(),
            delay: DelaySettings::default(),
            math: MathOp::Off,
            cursor_mode: CursorMode::Off,
            cursor_t: [0.0, 2e-4],
            cursor_v: [0.0, 3.3],
            cursor_ch: 0,
            firmware_override: None,
            persistence: false,
            show_reference: true,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Drag {
    Offset(usize),
    TrigLevel,
    TrigPos,
    CursorT(usize),
    CursorV(usize),
}

pub struct ScreenshotJob {
    pub path: PathBuf,
    pub frames: u32,
    pub requested: bool,
    pub done: Arc<std::sync::atomic::AtomicBool>,
}

pub struct OscApp {
    s: Saved,
    shared: Arc<Shared>,
    frame: Option<Arc<Frame>>,
    meas: [Option<ChanMeas>; 2],
    delay_hit: Option<DelayHit>,
    stats: Stats,
    drag: Option<Drag>,
    scroll_acc: f32,
    show_log: bool,
    /// The user closed the firmware question without answering it.
    firmware_dismissed: bool,
    download: Option<mpsc::Receiver<Result<PathBuf, String>>>,
    download_error: Option<String>,
    fps: f64,
    fps_count: u32,
    fps_t: Instant,
    last_frames: u64,
    pushed: Option<Settings>,
    message: Option<String>,
    screenshot: Option<ScreenshotJob>,
    clipped: [bool; 2],
    reference: Option<Arc<Frame>>,
    history: std::collections::VecDeque<Arc<Frame>>,
}

impl OscApp {
    pub fn new(cc: &eframe::CreationContext<'_>, screenshot: Option<PathBuf>) -> Self {
        let mut s: Saved = if screenshot.is_none() {
            cc.storage.and_then(|st| eframe::get_value(st, "owonscope")).unwrap_or_default()
        } else {
            Saved::default()
        };
        if screenshot.is_some() && std::env::var_os("OWNOSCOPE_LIVE").is_none() {
            s.settings.source = SourcePref::Demo;
        }
        s.settings.running = true;
        sanitize(&mut s.settings);

        let mut style = (*cc.egui_ctx.global_style()).clone();
        style.visuals = egui::Visuals::dark();
        style.visuals.panel_fill = Color32::from_rgb(22, 26, 32);
        style.visuals.window_fill = Color32::from_rgb(26, 30, 37);
        style.spacing.item_spacing = vec2(6.0, 5.0);
        cc.egui_ctx.set_global_style(style);

        let shared = Shared::new(s.settings, s.firmware_override.clone());
        acquisition::spawn(shared.clone(), cc.egui_ctx.clone());
        OscApp {
            s,
            shared,
            frame: None,
            meas: [None, None],
            delay_hit: None,
            stats: Stats::default(),
            drag: None,
            scroll_acc: 0.0,
            show_log: false,
            firmware_dismissed: false,
            download: None,
            download_error: None,
            fps: 0.0,
            fps_count: 0,
            fps_t: Instant::now(),
            last_frames: 0,
            pushed: None,
            message: None,
            clipped: [false; 2],
            reference: None,
            history: Default::default(),
            screenshot: screenshot.map(|path| ScreenshotJob {
                path,
                frames: 0,
                requested: false,
                done: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            }),
        }
    }

    fn st(&self) -> &Settings {
        &self.s.settings
    }

    /// Send changed settings to the acquisition thread.
    fn push_settings(&mut self) {
        sanitize(&mut self.s.settings);
        if self.pushed != Some(self.s.settings) {
            *self.shared.settings.lock().unwrap() = self.s.settings;
            self.shared.generation.fetch_add(1, Ordering::Relaxed);
            // Timebase / channel changes invalidate the delay statistics only if the delay
            // setup changes; keep them across simple redraws.
            self.pushed = Some(self.s.settings);
        }
    }

    fn take_frame(&mut self) {
        if self.shared.single_done.swap(false, Ordering::Relaxed) {
            self.s.settings.running = false;
        }
        let latest = self.shared.latest.lock().unwrap().clone();
        let Some(f) = latest else { return };
        if self.frame.as_ref().is_some_and(|old| old.seq == f.seq && old.source == f.source) {
            return;
        }
        let st = *self.st();
        let (tl, tr) = (st.t_left(), st.t_right());
        for c in 0..2 {
            self.meas[c] = f.ch[c].as_ref().and_then(|d| {
                let r = f.range(tl, tr, d.len());
                let t0 = f.t0 + r.start as f64 * f.dt;
                measure::measure(&d[r], t0, f.dt)
            });
        }
        for c in 0..2 {
            let (lo, hi) = st.ch[c].adc_range();
            let step = st.ch[c].vdiv() / COUNTS_PER_DIV;
            self.clipped[c] = st.ch[c].on
                && st.ch[c].coupling != Coupling::GND
                && f.ch[c].as_ref().is_some_and(|d| {
                    let r = f.range(tl, tr, d.len());
                    d[r].iter().any(|&v| v as f64 >= hi - 1.5 * step || v as f64 <= lo + 1.5 * step)
                });
        }
        self.history.push_back(f.clone());
        while self.history.len() > 10 {
            self.history.pop_front();
        }
        self.delay_hit = measure::delay(&f, &self.s.delay, tl, tr);
        if let Some(h) = self.delay_hit {
            if f.triggered {
                self.stats.add(h.delay());
            }
        }
        self.frame = Some(f);
    }

    // ------------------------------------------------------------------ top bar

    fn top_bar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("OWNOScope").strong().size(16.0));
            ui.separator();
            let running = self.st().running;
            let (txt, col) = if running {
                ("■ Stop", Color32::from_rgb(170, 50, 50))
            } else {
                ("▶ Run", Color32::from_rgb(40, 140, 70))
            };
            if ui
                .add(
                    egui::Button::new(RichText::new(txt).strong().color(Color32::WHITE))
                        .fill(col)
                        .min_size(vec2(78.0, 26.0)),
                )
                .on_hover_text("Start or stop live capture (space bar)")
                .clicked()
            {
                self.toggle_run();
            }
            if ui
                .add(egui::Button::new("Single").min_size(vec2(60.0, 26.0)))
                .on_hover_text("Capture one triggered frame, then stop")
                .clicked()
            {
                self.s.settings.trigger.mode = TrigMode::Single;
                self.s.settings.running = true;
                self.shared.single_done.store(false, Ordering::Relaxed);
            }
            if ui
                .add(egui::Button::new("Auto set").min_size(vec2(70.0, 26.0)))
                .on_hover_text("Pick V/div, time/div and trigger level from the current signal")
                .clicked()
            {
                self.auto_set();
            }
            ui.separator();
            if ui.button("Save CSV…").on_hover_text("Save the frame on screen as a spreadsheet file").clicked() {
                self.save_csv();
            }
            if ui.button("Device log").clicked() {
                self.show_log = !self.show_log;
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(format!("{:.0} fps", self.fps)).weak().monospace());
                let status = self.shared.status.lock().unwrap().clone();
                let waiting = self.shared.waiting.load(Ordering::Relaxed);
                let source = self.frame.as_ref().map(|f| f.source);
                let (text, color) = match &status {
                    Status::Connected(info) => {
                        if waiting && self.st().running {
                            (format!("● Waiting for trigger · {info}"), TRIG_COLOR)
                        } else {
                            (format!("● Scope connected · {info}"), Color32::from_rgb(90, 210, 110))
                        }
                    }
                    Status::Error(e) => (format!("● {e}"), Color32::from_rgb(240, 90, 90)),
                    Status::Connecting => ("● Connecting to the scope…".into(), TRIG_COLOR),
                    Status::NeedFirmware(_) => {
                        let hint = if self.firmware_dismissed { " (Scope connection → Reconnect)" } else { "" };
                        (format!("● Scope found — it needs its firmware{hint}"), TRIG_COLOR)
                    }
                    Status::Searching | Status::Starting if self.st().source == SourcePref::Scope => {
                        ("● Looking for the scope… plug it in".into(), TRIG_COLOR)
                    }
                    _ => {
                        if source == Some(SourceKind::Demo) || self.st().source != SourcePref::Scope {
                            ("● DEMO SIGNAL — no scope connected".into(), Color32::from_rgb(240, 180, 60))
                        } else {
                            ("● Looking for the scope…".into(), TRIG_COLOR)
                        }
                    }
                };
                ui.add(egui::Label::new(RichText::new(text).color(color).strong()).truncate());
            });
        });
    }

    fn toggle_run(&mut self) {
        let r = !self.s.settings.running;
        self.s.settings.running = r;
        if r && self.s.settings.trigger.mode == TrigMode::Single {
            self.shared.single_done.store(false, Ordering::Relaxed);
        }
    }

    // ------------------------------------------------------------------ side panel

    fn side_panel(&mut self, ui: &mut Ui) {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for c in 0..2 {
                self.channel_box(ui, c);
            }
            self.horizontal_box(ui);
            self.trigger_box(ui);
            self.delay_box(ui);
            self.math_cursor_box(ui);
            self.connection_box(ui);
        });
    }

    fn channel_box(&mut self, ui: &mut Ui, c: usize) {
        let color = CH_COLOR[c];
        egui::CollapsingHeader::new(RichText::new(format!("Channel {}", c + 1)).color(color).strong())
            .id_salt(("chbox", c))
            .default_open(true)
            .show(ui, |ui| {
                let ch = &mut self.s.settings.ch[c];
                egui::Grid::new(("chgrid", c)).num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                    ui.label("Show");
                    ui.checkbox(&mut ch.on, "");
                    ui.end_row();

                    ui.label("Volts/div");
                    ui.horizontal(|ui| {
                        if ui.small_button("−").clicked() && ch.vdiv_idx > 0 {
                            ch.vdiv_idx -= 1;
                        }
                        let probe = ch.probe as f64;
                        egui::ComboBox::from_id_salt(("vdiv", c))
                            .width(86.0)
                            .selected_text(fmt_knob(VDIV[ch.vdiv_idx] * probe, "V"))
                            .show_ui(ui, |ui| {
                                for (i, v) in VDIV.iter().enumerate() {
                                    ui.selectable_value(&mut ch.vdiv_idx, i, fmt_knob(v * probe, "V"));
                                }
                            });
                        if ui.small_button("+").clicked() && ch.vdiv_idx + 1 < VDIV.len() {
                            ch.vdiv_idx += 1;
                        }
                    });
                    ui.end_row();

                    ui.label("Coupling");
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut ch.coupling, Coupling::DC, "DC");
                        ui.selectable_value(&mut ch.coupling, Coupling::AC, "AC");
                        ui.selectable_value(&mut ch.coupling, Coupling::GND, "GND");
                    });
                    ui.end_row();

                    ui.label("Probe");
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut ch.probe, 1, "×1");
                        ui.selectable_value(&mut ch.probe, 10, "×10");
                    });
                    ui.end_row();

                    ui.label("Position");
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::DragValue::new(&mut ch.offset_div)
                                .speed(0.02)
                                .range(-4.0..=4.0)
                                .suffix(" div")
                                .fixed_decimals(2),
                        );
                        if ui.small_button("0").on_hover_text("Centre the 0 V line").clicked() {
                            ch.offset_div = 0.0;
                        }
                    });
                    ui.end_row();
                });
            });
    }

    fn horizontal_box(&mut self, ui: &mut Ui) {
        egui::CollapsingHeader::new(RichText::new("Horizontal").strong()).default_open(true).show(ui, |ui| {
            let st = &mut self.s.settings;
            egui::Grid::new("hgrid").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                ui.label("Time/div");
                ui.horizontal(|ui| {
                    if ui.small_button("−").clicked() && st.tdiv_idx > 0 {
                        st.tdiv_idx -= 1;
                    }
                    egui::ComboBox::from_id_salt("tdiv")
                        .width(86.0)
                        .selected_text(fmt_knob(TDIV[st.tdiv_idx], "s"))
                        .show_ui(ui, |ui| {
                            for (i, t) in TDIV.iter().enumerate() {
                                ui.selectable_value(&mut st.tdiv_idx, i, fmt_knob(*t, "s"));
                            }
                        });
                    if ui.small_button("+").clicked() && st.tdiv_idx + 1 < TDIV.len() {
                        st.tdiv_idx += 1;
                    }
                });
                ui.end_row();

                ui.label("Trigger point");
                let mut pct = st.hpos * 100.0;
                if ui.add(egui::Slider::new(&mut pct, 0.0..=100.0).suffix(" %").fixed_decimals(0)).changed() {
                    st.hpos = pct / 100.0;
                }
                ui.end_row();

                ui.label("Sample rate");
                ui.label(RichText::new(fmt_si(st.sample_rate(), "S/s")).monospace());
                ui.end_row();
            });
        });
    }

    fn trigger_box(&mut self, ui: &mut Ui) {
        egui::CollapsingHeader::new(RichText::new("Trigger").color(TRIG_COLOR).strong()).default_open(true).show(
            ui,
            |ui| {
                let meas = self.meas;
                let st = &mut self.s.settings;
                egui::Grid::new("tgrid").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                    ui.label("Source");
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut st.trigger.source, 0, RichText::new("CH1").color(CH_COLOR[0]));
                        ui.selectable_value(&mut st.trigger.source, 1, RichText::new("CH2").color(CH_COLOR[1]));
                    });
                    ui.end_row();

                    ui.label("Edge");
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut st.trigger.slope, Slope::Rising, "↑ Rising");
                        ui.selectable_value(&mut st.trigger.slope, Slope::Falling, "↓ Falling");
                    });
                    ui.end_row();

                    ui.label("Mode");
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut st.trigger.mode, TrigMode::Auto, "Auto")
                            .on_hover_text("Always shows something, triggered when it can");
                        ui.selectable_value(&mut st.trigger.mode, TrigMode::Normal, "Normal")
                            .on_hover_text("Only updates when the trigger fires");
                        ui.selectable_value(&mut st.trigger.mode, TrigMode::Single, "Single")
                            .on_hover_text("One capture, then stop");
                    });
                    ui.end_row();

                    ui.label("Level");
                    ui.horizontal(|ui| {
                        let vd = st.ch[st.trigger.source].vdiv();
                        ui.add(
                            egui::DragValue::new(&mut st.trigger.level)
                                .speed(vd * 0.02)
                                .custom_formatter(|v, _| fmt_si(v, "V")),
                        );
                        if ui.small_button("50 %").on_hover_text("Middle of the signal").clicked() {
                            if let Some(m) = meas[st.trigger.source] {
                                st.trigger.level = (m.vmax + m.vmin) / 2.0;
                            }
                        }
                    });
                    ui.end_row();
                });
                ui.label(RichText::new("Tip: drag the orange marker on the right edge of the screen.").weak().small());
            },
        );
    }

    fn delay_box(&mut self, ui: &mut Ui) {
        egui::CollapsingHeader::new(RichText::new("Delay measurement").strong()).default_open(true).show(ui, |ui| {
            let before = self.s.delay;
            let d = &mut self.s.delay;
            egui::Grid::new("dgrid").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                ui.label("From");
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut d.from_ch, 0, RichText::new("CH1").color(CH_COLOR[0]));
                    ui.selectable_value(&mut d.from_ch, 1, RichText::new("CH2").color(CH_COLOR[1]));
                    ui.selectable_value(&mut d.from_slope, Slope::Rising, "↑");
                    ui.selectable_value(&mut d.from_slope, Slope::Falling, "↓");
                });
                ui.end_row();
                ui.label("To next");
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut d.to_ch, 0, RichText::new("CH1").color(CH_COLOR[0]));
                    ui.selectable_value(&mut d.to_ch, 1, RichText::new("CH2").color(CH_COLOR[1]));
                    ui.selectable_value(&mut d.to_slope, Slope::Rising, "↑");
                    ui.selectable_value(&mut d.to_slope, Slope::Falling, "↓");
                });
                ui.end_row();
            });
            ui.label(
                RichText::new("Edge nearest the trigger point → next edge, both at 50 % of the signal. Statistics collect over every triggered capture.")
                    .weak()
                    .small(),
            );
            if *d != before {
                self.stats = Stats::default();
            }
        });
    }

    fn math_cursor_box(&mut self, ui: &mut Ui) {
        egui::CollapsingHeader::new(RichText::new("Math & cursors").strong()).default_open(false).show(ui, |ui| {
            egui::Grid::new("mgrid").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                ui.label("Math trace");
                egui::ComboBox::from_id_salt("math").width(110.0).selected_text(math_label(self.s.math)).show_ui(
                    ui,
                    |ui| {
                        for m in [
                            MathOp::Off,
                            MathOp::Add,
                            MathOp::Sub,
                            MathOp::Mul,
                            MathOp::Div,
                            MathOp::Inv1,
                            MathOp::Inv2,
                        ] {
                            ui.selectable_value(&mut self.s.math, m, math_label(m));
                        }
                    },
                );
                ui.end_row();

                ui.label("Cursors");
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.s.cursor_mode, CursorMode::Off, "Off");
                    ui.selectable_value(&mut self.s.cursor_mode, CursorMode::Time, "Time");
                    ui.selectable_value(&mut self.s.cursor_mode, CursorMode::Volts, "Volts");
                });
                ui.end_row();

                if self.s.cursor_mode == CursorMode::Volts {
                    ui.label("Cursor channel");
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut self.s.cursor_ch, 0, RichText::new("CH1").color(CH_COLOR[0]));
                        ui.selectable_value(&mut self.s.cursor_ch, 1, RichText::new("CH2").color(CH_COLOR[1]));
                    });
                    ui.end_row();
                }
            });
            ui.separator();
            ui.checkbox(&mut self.s.persistence, "Persistence (afterglow of recent captures)");
            ui.horizontal(|ui| {
                if ui.button("Save reference").clicked() {
                    self.reference = self.frame.clone();
                    self.s.show_reference = true;
                }
                ui.add_enabled_ui(self.reference.is_some(), |ui| {
                    ui.checkbox(&mut self.s.show_reference, "Show");
                    if ui.button("Clear").clicked() {
                        self.reference = None;
                    }
                });
            });
            if self.s.cursor_mode != CursorMode::Off {
                if ui.button("Put cursors on screen").clicked() {
                    let st = *self.st();
                    let span = st.t_right() - st.t_left();
                    self.s.cursor_t = [st.t_left() + span * 0.3, st.t_left() + span * 0.7];
                    let vd = st.ch[self.s.cursor_ch].vdiv();
                    let off = st.ch[self.s.cursor_ch].offset_div;
                    self.s.cursor_v = [(-off - 1.5) * vd, (-off + 1.5) * vd];
                }
                ui.label(RichText::new("Drag the green lines on the screen.").weak().small());
            }
        });
    }

    fn connection_box(&mut self, ui: &mut Ui) {
        egui::CollapsingHeader::new(RichText::new("Scope connection").strong()).default_open(false).show(ui, |ui| {
            ui.horizontal(|ui| {
                let st = &mut self.s.settings;
                ui.selectable_value(&mut st.source, SourcePref::Auto, "Auto")
                    .on_hover_text("Use the scope when plugged in, otherwise the demo signal");
                ui.selectable_value(&mut st.source, SourcePref::Scope, "Scope only");
                ui.selectable_value(&mut st.source, SourcePref::Demo, "Demo");
            });
            if ui.button("Reconnect").on_hover_text("Close and reopen the USB connection").clicked() {
                self.shared.reconnect.store(true, Ordering::Relaxed);
                self.firmware_dismissed = false;
            }
            ui.add_space(4.0);
            ui.label("FPGA firmware");
            match &self.s.firmware_override {
                None => {
                    ui.label(
                        RichText::new("OWON's image for your board, downloaded when first needed.").weak().small(),
                    );
                }
                Some(p) => {
                    ui.label(RichText::new(p.display().to_string()).monospace().small());
                }
            }
            ui.horizontal(|ui| {
                if ui.button("Use other file…").clicked() {
                    self.pick_firmware();
                }
                if self.s.firmware_override.is_some() && ui.button("Use the standard one").clicked() {
                    self.s.firmware_override = None;
                    *self.shared.firmware.lock().unwrap() = None;
                }
            });
        });
    }

    // ------------------------------------------------------------------ firmware

    fn pick_firmware(&mut self) {
        if let Some(p) = rfd::FileDialog::new().add_filter("FPGA bitstream", &["bin"]).pick_file() {
            self.s.firmware_override = Some(p);
            *self.shared.firmware.lock().unwrap() = self.s.firmware_override.clone();
        }
    }

    fn start_download(&mut self, generation: u32, ctx: &egui::Context) {
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        self.shared.log(format!("downloading the firmware for board generation {generation}"));
        std::thread::spawn(move || {
            let _ = tx.send(firmware::download(generation));
            ctx.request_repaint();
        });
        self.download = Some(rx);
        self.download_error = None;
    }

    fn poll_download(&mut self) {
        let Some(rx) = &self.download else { return };
        let result = match rx.try_recv() {
            Ok(r) => r,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => Err("the download stopped unexpectedly".into()),
        };
        self.download = None;
        match result {
            // The acquisition thread notices the file and connects by itself.
            Ok(path) => self.shared.log(format!("firmware saved to {}", path.display())),
            Err(e) => {
                self.shared.log(e.clone());
                self.download_error = Some(e);
            }
        }
    }

    /// Ask before downloading anything.
    fn firmware_dialog(&mut self, ctx: &egui::Context) {
        self.poll_download();
        let Status::NeedFirmware(generation) = *self.shared.status.lock().unwrap() else {
            self.firmware_dismissed = false;
            self.download_error = None;
            return;
        };
        if self.firmware_dismissed {
            return;
        }
        let Some(img) = firmware::image(generation) else { return };
        let busy = self.download.is_some();
        let (mut download, mut choose, mut cancel) = (false, false, false);
        let modal = egui::Modal::new(egui::Id::unique("firmware")).show(ctx, |ui| {
            ui.set_width(520.0);
            ui.heading("Download the scope's firmware?");
            ui.add_space(6.0);
            ui.label(
                "The scope needs an FPGA firmware image each time it is powered on. The image is \
                 OWON's and is not included in OWNOScope. It can be downloaded once from \
                 FlorentBR's OWON-VDS1022 repository on GitHub and is then kept on this computer.",
            );
            ui.add_space(6.0);
            egui::Grid::new("fwinfo").num_columns(2).spacing([10.0, 4.0]).show(ui, |ui| {
                ui.label(RichText::new("File").weak());
                ui.label(format!("{} ({} kB)", img.name, img.size.div_ceil(1000)));
                ui.end_row();
                ui.label(RichText::new("From").weak());
                ui.hyperlink_to("github.com/florentbr/OWON-VDS1022", img.url()).on_hover_text(img.url());
                ui.end_row();
                if let Some(dir) = firmware::cache_dir() {
                    ui.label(RichText::new("Saved in").weak());
                    ui.add(egui::Label::new(RichText::new(dir.display().to_string()).monospace().small()).wrap());
                    ui.end_row();
                }
            });
            if let Some(e) = &self.download_error {
                ui.add_space(6.0);
                ui.colored_label(Color32::from_rgb(240, 90, 90), e);
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if busy {
                    ui.spinner();
                    ui.label("Downloading…");
                } else {
                    let label = if self.download_error.is_some() { "Try again" } else { "Download" };
                    download = ui.button(RichText::new(label).strong()).clicked();
                    choose = ui.button("Choose file…").on_hover_text("Use an image you already have").clicked();
                }
                cancel = ui.button(if busy { "Hide" } else { "Cancel" }).clicked();
            });
        });
        if download {
            self.start_download(generation, ctx);
        }
        if choose {
            self.pick_firmware();
        }
        if cancel || modal.should_close() {
            self.firmware_dismissed = true;
        }
    }

    // ------------------------------------------------------------------ bottom panel

    fn bottom_panel(&mut self, ui: &mut Ui) {
        ui.add_space(4.0);
        egui::Grid::new("meas").num_columns(10).striped(true).spacing([18.0, 3.0]).show(ui, |ui| {
            for h in ["", "Frequency", "Period", "Vpp", "Max", "Min", "Mean", "RMS", "Duty", "Rise"] {
                ui.label(RichText::new(h).weak());
            }
            ui.end_row();
            for c in 0..2 {
                ui.label(RichText::new(format!("CH{}", c + 1)).color(CH_COLOR[c]).strong());
                let hw = self.frame.as_ref().and_then(|f| f.hw_freq[c]);
                match (self.st().ch[c].on, self.meas[c]) {
                    (true, Some(m)) => {
                        let mono = |s: String| RichText::new(s).monospace();
                        let freq = m.freq.or(hw);
                        ui.label(mono(freq.map_or("--".into(), |f| fmt_si(f, "Hz"))));
                        ui.label(mono(m.period.or(freq.map(|f| 1.0 / f)).map_or("--".into(), |p| fmt_si(p, "s"))));
                        ui.label(mono(fmt_si(m.vpp, "V")));
                        ui.label(mono(fmt_si(m.vmax, "V")));
                        ui.label(mono(fmt_si(m.vmin, "V")));
                        ui.label(mono(fmt_si(m.mean, "V")));
                        ui.label(mono(fmt_si(m.rms, "V")));
                        ui.label(mono(m.duty.map_or("--".into(), |d| format!("{:.1} %", d * 100.0))));
                        ui.label(mono(m.rise.map_or("--".into(), |r| fmt_si(r, "s"))));
                    }
                    _ => {
                        for _ in 0..9 {
                            ui.label(RichText::new("--").weak());
                        }
                    }
                }
                ui.end_row();
            }
        });
        ui.separator();
        ui.horizontal(|ui| {
            let d = self.s.delay;
            ui.label(
                RichText::new(format!(
                    "Delay CH{}{} → CH{}{}",
                    d.from_ch + 1,
                    d.from_slope.symbol(),
                    d.to_ch + 1,
                    d.to_slope.symbol()
                ))
                .strong(),
            );
            let now = self.delay_hit.map_or("--".into(), |h| fmt_si(h.delay(), "s"));
            ui.label(RichText::new(now).monospace().size(18.0).color(Color32::WHITE));
            ui.separator();
            let s = &self.stats;
            if s.n > 0 {
                ui.label(
                    RichText::new(format!(
                        "mean {}   min {}   max {}   σ {}   n = {}",
                        fmt_si(s.mean(), "s"),
                        fmt_si(s.min, "s"),
                        fmt_si(s.max, "s"),
                        fmt_si(s.std(), "s"),
                        s.n
                    ))
                    .monospace(),
                );
            } else {
                ui.label(RichText::new("no edges found yet").weak());
            }
            if ui.small_button("Reset").on_hover_text("Clear the delay statistics").clicked() {
                self.stats = Stats::default();
            }
            sparkline(ui, &self.stats);
        });
        if let Some(m) = &self.message {
            ui.label(RichText::new(m).weak().small());
        }
    }

    // ------------------------------------------------------------------ scope screen

    fn scope(&mut self, ui: &mut Ui) {
        let (rect, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, Color32::from_rgb(16, 19, 25));
        let plot = Rect::from_min_max(rect.min + vec2(30.0, 22.0), rect.max - vec2(30.0, 10.0));
        if plot.width() < 50.0 || plot.height() < 50.0 {
            return;
        }
        painter.rect_filled(plot, 2.0, BG);
        let st = *self.st();
        let (tl, tr) = (st.t_left(), st.t_right());
        let t_to_x = |t: f64| plot.left() + ((t - tl) / (tr - tl)) as f32 * plot.width();
        let x_to_t = |x: f32| tl + ((x - plot.left()) / plot.width()) as f64 * (tr - tl);
        let div_h = plot.height() / VDIVS as f32;
        let v_to_y = |c: usize, v: f64| {
            let cs = &st.ch[c];
            plot.center().y - ((v / cs.vdiv() + cs.offset_div) as f32) * div_h
        };
        let y_to_v = |c: usize, y: f32| {
            let cs = &st.ch[c];
            (((plot.center().y - y) / div_h) as f64 - cs.offset_div) * cs.vdiv()
        };

        // Grid
        for i in 0..=HDIVS as usize {
            let x = plot.left() + plot.width() * i as f32 / HDIVS as f32;
            let col = if i == HDIVS as usize / 2 { GRID_AXIS } else { GRID };
            painter.line_segment([pos2(x, plot.top()), pos2(x, plot.bottom())], Stroke::new(1.0, col));
        }
        for i in 0..=VDIVS as usize {
            let y = plot.top() + plot.height() * i as f32 / VDIVS as f32;
            let col = if i == VDIVS as usize / 2 { GRID_AXIS } else { GRID };
            painter.line_segment([pos2(plot.left(), y), pos2(plot.right(), y)], Stroke::new(1.0, col));
        }
        // Minor ticks on the centre axes
        let cx = plot.center().x;
        let cy = plot.center().y;
        let div_w = plot.width() / HDIVS as f32;
        for i in 0..(HDIVS as usize * 5) {
            let x = plot.left() + div_w * i as f32 / 5.0;
            painter.line_segment([pos2(x, cy - 3.0), pos2(x, cy + 3.0)], Stroke::new(1.0, GRID_AXIS));
        }
        for i in 0..(VDIVS as usize * 5) {
            let y = plot.top() + div_h * i as f32 / 5.0;
            painter.line_segment([pos2(cx - 3.0, y), pos2(cx + 3.0, y)], Stroke::new(1.0, GRID_AXIS));
        }
        painter.rect_stroke(plot, 2.0, Stroke::new(1.0, GRID_AXIS), StrokeKind::Inside);

        let clip = ui.painter_at(plot);

        // Reference trace (saved earlier) and afterglow of recent captures
        if self.s.show_reference {
            if let Some(r) = self.reference.clone() {
                for c in 0..2 {
                    if let (true, Some(d)) = (st.ch[c].on, &r.ch[c]) {
                        let pts = trace_points(&r, d, tl, tr, plot, &t_to_x, |v| v_to_y(c, v));
                        if pts.len() >= 2 {
                            clip.line(pts, Stroke::new(1.2, Color32::from_gray(200).gamma_multiply(0.55)));
                        }
                    }
                }
            }
        }
        if self.s.persistence && self.history.len() > 1 {
            let n = self.history.len();
            for (k, old) in self.history.iter().take(n - 1).enumerate() {
                let fade = (k as f32 + 1.0) / n as f32;
                for c in 0..2 {
                    if let (true, Some(d)) = (st.ch[c].on, &old.ch[c]) {
                        let pts = trace_points(old, d, tl, tr, plot, &t_to_x, |v| v_to_y(c, v));
                        if pts.len() >= 2 {
                            clip.line(pts, Stroke::new(1.0, CH_COLOR[c].gamma_multiply(0.05 + 0.35 * fade)));
                        }
                    }
                }
            }
        }

        // Traces
        if let Some(f) = self.frame.clone() {
            for c in 0..2 {
                if !st.ch[c].on {
                    continue;
                }
                if let Some(d) = &f.ch[c] {
                    let pts = trace_points(&f, d, tl, tr, plot, &t_to_x, |v| v_to_y(c, v));
                    if pts.len() >= 2 {
                        clip.line(pts, Stroke::new(1.4, CH_COLOR[c]));
                    }
                }
            }
            if self.s.math != MathOp::Off {
                let op = self.s.math;
                let m: Option<(Vec<f32>, usize)> = match (op, &f.ch[0], &f.ch[1]) {
                    (MathOp::Inv1, Some(a), _) => Some((a.iter().map(|x| -x).collect(), 0)),
                    (MathOp::Inv2, _, Some(b)) => Some((b.iter().map(|x| -x).collect(), 1)),
                    (MathOp::Off | MathOp::Inv1 | MathOp::Inv2, _, _) => None,
                    (_, Some(a), Some(b)) => Some((
                        a.iter()
                            .zip(b.iter())
                            .map(|(x, y)| match op {
                                MathOp::Add => x + y,
                                MathOp::Sub => x - y,
                                MathOp::Mul => x * y,
                                MathOp::Div => {
                                    if y.abs() < 1e-6 {
                                        0.0
                                    } else {
                                        x / y
                                    }
                                }
                                _ => 0.0,
                            })
                            .collect(),
                        0,
                    )),
                    _ => None,
                };
                if let Some((m, scale_ch)) = m {
                    // Math uses the scale of its source channel with the 0 line at the centre.
                    let vd = if op == MathOp::Div { 1.0 } else { st.ch[scale_ch].vdiv() };
                    let pts = trace_points(&f, &m, tl, tr, plot, &t_to_x, |v| cy - (v / vd) as f32 * div_h);
                    if pts.len() >= 2 {
                        clip.line(pts, Stroke::new(1.2, MATH_COLOR));
                    }
                }
            }
        }

        // Delay markers
        if let Some(h) = self.delay_hit {
            let xa = t_to_x(h.t_from);
            let xb = t_to_x(h.t_to);
            let y = plot.top() + 104.0;
            let dash = Stroke::new(1.0, DELAY_COLOR.gamma_multiply(0.6));
            for x in [xa, xb] {
                clip.add(egui::Shape::dashed_line(&[pos2(x, plot.top()), pos2(x, plot.bottom())], dash, 4.0, 4.0));
            }
            let st_arrow = Stroke::new(1.3, DELAY_COLOR);
            clip.line_segment([pos2(xa, y), pos2(xb, y)], st_arrow);
            let dir = if xb >= xa { 1.0 } else { -1.0 };
            clip.line_segment([pos2(xb, y), pos2(xb - 7.0 * dir, y - 4.0)], st_arrow);
            clip.line_segment([pos2(xb, y), pos2(xb - 7.0 * dir, y + 4.0)], st_arrow);
            clip.text(
                pos2((xa + xb) / 2.0, y - 4.0),
                Align2::CENTER_BOTTOM,
                format!("Δ {}", fmt_si(h.delay(), "s")),
                FontId::monospace(13.0),
                DELAY_COLOR,
            );
        }

        // Cursors
        match self.s.cursor_mode {
            CursorMode::Time => {
                for (i, t) in self.s.cursor_t.iter().enumerate() {
                    let x = t_to_x(*t);
                    clip.line_segment([pos2(x, plot.top()), pos2(x, plot.bottom())], Stroke::new(1.2, CURSOR_COLOR));
                    clip.text(
                        pos2(x + 3.0, plot.bottom() - 4.0),
                        Align2::LEFT_BOTTOM,
                        format!("T{}", i + 1),
                        FontId::monospace(12.0),
                        CURSOR_COLOR,
                    );
                }
                let dt = self.s.cursor_t[1] - self.s.cursor_t[0];
                let txt = format!("ΔT {}   1/ΔT {}", fmt_si(dt, "s"), fmt_si(1.0 / dt.abs().max(1e-15), "Hz"));
                overlay_box(
                    &clip,
                    pos2(plot.right() - 8.0, plot.bottom() - 8.0),
                    Align2::RIGHT_BOTTOM,
                    &txt,
                    CURSOR_COLOR,
                );
            }
            CursorMode::Volts => {
                let c = self.s.cursor_ch;
                for (i, v) in self.s.cursor_v.iter().enumerate() {
                    let y = v_to_y(c, *v);
                    clip.line_segment([pos2(plot.left(), y), pos2(plot.right(), y)], Stroke::new(1.2, CURSOR_COLOR));
                    clip.text(
                        pos2(plot.left() + 4.0, y - 2.0),
                        Align2::LEFT_BOTTOM,
                        format!("V{} {}", i + 1, fmt_si(*v, "V")),
                        FontId::monospace(12.0),
                        CURSOR_COLOR,
                    );
                }
                let dv = self.s.cursor_v[1] - self.s.cursor_v[0];
                let txt = format!("CH{} ΔV {}", c + 1, fmt_si(dv, "V"));
                overlay_box(
                    &clip,
                    pos2(plot.right() - 8.0, plot.bottom() - 8.0),
                    Align2::RIGHT_BOTTOM,
                    &txt,
                    CURSOR_COLOR,
                );
            }
            CursorMode::Off => {}
        }

        // Channel 0 V markers on the left edge
        for c in 0..2 {
            if !st.ch[c].on {
                continue;
            }
            let y = v_to_y(c, 0.0).clamp(plot.top(), plot.bottom());
            marker_right(&painter, pos2(plot.left() - 2.0, y), CH_COLOR[c], &format!("{}", c + 1));
        }
        // Trigger level on the right edge
        let ts = st.trigger.source;
        let ty = v_to_y(ts, st.trigger.level).clamp(plot.top(), plot.bottom());
        marker_left(&painter, pos2(plot.right() + 2.0, ty), TRIG_COLOR, "T");
        if self.drag == Some(Drag::TrigLevel) {
            clip.add(egui::Shape::dashed_line(
                &[pos2(plot.left(), ty), pos2(plot.right(), ty)],
                Stroke::new(1.0, TRIG_COLOR),
                6.0,
                4.0,
            ));
        }
        // Trigger position on the top edge
        let tx = t_to_x(0.0);
        let tri =
            vec![pos2(tx - 7.0, plot.top() - 14.0), pos2(tx + 7.0, plot.top() - 14.0), pos2(tx, plot.top() - 2.0)];
        painter.add(egui::Shape::convex_polygon(tri, TRIG_COLOR, Stroke::NONE));

        // Readout in the top-left corner
        let mut info = Vec::new();
        for c in 0..2 {
            if st.ch[c].on {
                let cs = &st.ch[c];
                let cpl = match cs.coupling {
                    Coupling::DC => "DC",
                    Coupling::AC => "AC",
                    Coupling::GND => "GND",
                };
                info.push((
                    format!(
                        "CH{} {}/div {}{}",
                        c + 1,
                        fmt_knob(cs.vdiv(), "V"),
                        cpl,
                        if cs.probe == 10 { " ×10" } else { "" }
                    ),
                    CH_COLOR[c],
                ));
            }
        }
        info.push((
            format!("{}/div  {}", fmt_knob(st.tdiv(), "s"), fmt_si(st.sample_rate(), "S/s")),
            Color32::from_gray(220),
        ));
        let tstate = match &self.frame {
            Some(f) if f.triggered => "Trig'd",
            Some(_) => "Auto (no trigger)",
            None => "…",
        };
        let mode = match st.trigger.mode {
            TrigMode::Auto => "Auto",
            TrigMode::Normal => "Normal",
            TrigMode::Single => "Single",
        };
        info.push((
            format!(
                "Trig CH{} {} {}  {}  {}",
                ts + 1,
                st.trigger.slope.symbol(),
                fmt_si(st.trigger.level, "V"),
                mode,
                if st.running { tstate } else { "STOPPED" }
            ),
            TRIG_COLOR,
        ));
        let mut y = plot.top() + 6.0;
        for (txt, col) in info {
            let galley = clip.layout_no_wrap(txt, FontId::monospace(12.5), col);
            let r = Rect::from_min_size(pos2(plot.left() + 6.0, y), galley.size() + vec2(8.0, 2.0));
            clip.rect_filled(r, CornerRadius::same(3), Color32::from_black_alpha(170));
            clip.galley(r.min + vec2(4.0, 1.0), galley, col);
            y += r.height() + 2.0;
        }
        for c in 0..2 {
            if self.clipped[c] {
                clip.text(
                    pos2(plot.right() - 8.0, plot.top() + 28.0 + 16.0 * c as f32),
                    Align2::RIGHT_TOP,
                    format!("CH{} OVERLOAD – signal exceeds the screen range", c + 1),
                    FontId::proportional(13.0),
                    Color32::from_rgb(255, 90, 80),
                );
            }
        }
        if self.frame.as_ref().is_some_and(|f| f.source == SourceKind::Demo) {
            clip.text(
                pos2(plot.right() - 8.0, plot.top() + 8.0),
                Align2::RIGHT_TOP,
                "DEMO SIGNAL",
                FontId::proportional(14.0),
                Color32::from_rgb(240, 180, 60).gamma_multiply(0.8),
            );
        }

        // ---- Interaction
        let ptr = resp.interact_pointer_pos().or(resp.hover_pos());
        if resp.drag_started() {
            if let Some(p) = ptr {
                self.drag = self.pick_drag(p, plot, &t_to_x, &v_to_y);
            }
        }
        if resp.dragged() {
            if let (Some(d), Some(p)) = (self.drag, ptr) {
                let st = &mut self.s.settings;
                match d {
                    Drag::Offset(c) => {
                        st.ch[c].offset_div = (((cy - p.y) / div_h) as f64).clamp(-4.0, 4.0);
                    }
                    Drag::TrigLevel => {
                        st.trigger.level = y_to_v(ts, p.y.clamp(plot.top(), plot.bottom()));
                    }
                    Drag::TrigPos => {
                        st.hpos = (((p.x - plot.left()) / plot.width()) as f64).clamp(0.0, 1.0);
                    }
                    Drag::CursorT(i) => self.s.cursor_t[i] = x_to_t(p.x.clamp(plot.left(), plot.right())),
                    Drag::CursorV(i) => {
                        self.s.cursor_v[i] = y_to_v(self.s.cursor_ch, p.y.clamp(plot.top(), plot.bottom()))
                    }
                }
            }
        }
        if resp.drag_stopped() {
            self.drag = None;
        }
        if let Some(p) = resp.hover_pos() {
            let hovered = self.pick_drag(p, plot, &t_to_x, &v_to_y);
            if hovered.is_some() || self.drag.is_some() {
                ui.ctx().set_cursor_icon(match self.drag.or(hovered) {
                    Some(Drag::TrigPos) | Some(Drag::CursorT(_)) => egui::CursorIcon::ResizeHorizontal,
                    _ => egui::CursorIcon::ResizeVertical,
                });
            }
            // Mouse wheel over the screen changes time/div.
            let dy = ui.input(|i| i.smooth_scroll_delta().y);
            self.scroll_acc += dy;
            if self.scroll_acc.abs() > 40.0 {
                let st = &mut self.s.settings;
                if self.scroll_acc > 0.0 && st.tdiv_idx > 0 {
                    st.tdiv_idx -= 1;
                } else if self.scroll_acc < 0.0 && st.tdiv_idx + 1 < TDIV.len() {
                    st.tdiv_idx += 1;
                }
                self.scroll_acc = 0.0;
            }
        }
    }

    fn pick_drag(
        &self,
        p: Pos2,
        plot: Rect,
        t_to_x: &dyn Fn(f64) -> f32,
        v_to_y: &dyn Fn(usize, f64) -> f32,
    ) -> Option<Drag> {
        let st = self.st();
        if p.x > plot.right() - 4.0 {
            return Some(Drag::TrigLevel);
        }
        if p.y < plot.top() + 2.0 {
            return Some(Drag::TrigPos);
        }
        if p.x < plot.left() + 4.0 {
            // Nearest visible channel marker
            let mut best: Option<(usize, f32)> = None;
            for c in 0..2 {
                if st.ch[c].on {
                    let y = v_to_y(c, 0.0).clamp(plot.top(), plot.bottom());
                    let d = (y - p.y).abs();
                    if best.is_none_or(|(_, bd)| d < bd) {
                        best = Some((c, d));
                    }
                }
            }
            return best.map(|(c, _)| Drag::Offset(c));
        }
        match self.s.cursor_mode {
            CursorMode::Time => {
                for i in 0..2 {
                    if (t_to_x(self.s.cursor_t[i]) - p.x).abs() < 6.0 {
                        return Some(Drag::CursorT(i));
                    }
                }
            }
            CursorMode::Volts => {
                for i in 0..2 {
                    if (v_to_y(self.s.cursor_ch, self.s.cursor_v[i]) - p.y).abs() < 6.0 {
                        return Some(Drag::CursorV(i));
                    }
                }
            }
            CursorMode::Off => {}
        }
        None
    }

    // ------------------------------------------------------------------ actions

    fn auto_set(&mut self) {
        let meas = self.meas;
        let st = &mut self.s.settings;
        let mut lanes = Vec::new();
        for c in 0..2 {
            if st.ch[c].on {
                lanes.push(c);
            }
        }
        let n = lanes.len().max(1) as f64;
        for (k, &c) in lanes.iter().enumerate() {
            let Some(m) = meas[c] else { continue };
            let probe = st.ch[c].probe as f64;
            // Each visible channel gets its own band of the screen.
            let band = VDIVS / n * 0.75;
            let mut idx = VDIV.len() - 1;
            for (i, v) in VDIV.iter().enumerate() {
                if m.vpp / (v * probe) <= band {
                    idx = i;
                    break;
                }
            }
            st.ch[c].vdiv_idx = idx;
            let vd = VDIV[idx] * probe;
            let centre = VDIVS / 2.0 - (k as f64 + 0.5) * VDIVS / n;
            st.ch[c].offset_div = (centre - (m.vmax + m.vmin) / 2.0 / vd).clamp(-4.0, 4.0);
        }
        let src = st.trigger.source;
        if let Some(m) = meas[src].or(meas[0]).or(meas[1]) {
            st.trigger.level = (m.vmax + m.vmin) / 2.0;
            if let Some(p) = m.period {
                // About three periods across the screen.
                let want = 3.0 * p / HDIVS;
                let mut idx = TDIV.len() - 1;
                for (i, t) in TDIV.iter().enumerate() {
                    if *t >= want {
                        idx = i;
                        break;
                    }
                }
                st.tdiv_idx = idx;
            }
        }
        st.trigger.mode = TrigMode::Auto;
        st.running = true;
        self.stats = Stats::default();
    }

    fn save_csv(&mut self) {
        let Some(f) = self.frame.clone() else {
            self.message = Some("Nothing captured yet.".into());
            return;
        };
        let Some(path) = rfd::FileDialog::new().add_filter("CSV", &["csv"]).set_file_name("capture.csv").save_file()
        else {
            return;
        };
        let st = *self.st();
        let len = f.ch.iter().flatten().map(|d| d.len()).max().unwrap_or(0);
        let r = f.range(st.t_left(), st.t_right(), len);
        let mut out = String::from("time_s");
        for c in 0..2 {
            if f.ch[c].is_some() {
                out.push_str(&format!(",ch{}_V", c + 1));
            }
        }
        out.push('\n');
        for i in r {
            out.push_str(&format!("{:.9e}", f.t0 + i as f64 * f.dt));
            for c in 0..2 {
                if let Some(d) = &f.ch[c] {
                    out.push_str(&format!(",{:.5}", d.get(i).copied().unwrap_or(f32::NAN)));
                }
            }
            out.push('\n');
        }
        self.message = Some(match std::fs::write(&path, out) {
            Ok(()) => format!("Saved {}", path.display()),
            Err(e) => format!("Could not save: {e}"),
        });
    }

    fn log_window(&mut self, ctx: &egui::Context) {
        let mut open = self.show_log;
        egui::Window::new("Device log").open(&mut open).default_size([640.0, 360.0]).show(ctx, |ui| {
            let lines: Vec<String> = self.shared.log.lock().unwrap().iter().cloned().collect();
            ui.horizontal(|ui| {
                if ui.button("Copy all").clicked() {
                    ui.ctx().copy_text(lines.join("\n"));
                }
                if ui.button("Clear").clicked() {
                    self.shared.log.lock().unwrap().clear();
                }
                ui.label(
                    RichText::new("Send this text along when something with the scope doesn't work.").weak().small(),
                );
            });
            ui.separator();
            egui::ScrollArea::vertical().stick_to_bottom(true).auto_shrink([false, false]).show(ui, |ui| {
                for l in &lines {
                    ui.label(RichText::new(l).monospace().small());
                }
            });
        });
        self.show_log = open;
    }

    fn handle_screenshot(&mut self, ctx: &egui::Context) {
        let Some(job) = &mut self.screenshot else { return };
        ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaintWhileHidden);
        ctx.request_repaint();
        if job.done.load(Ordering::Relaxed) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        job.frames += 1;
        if job.frames >= 120 && !job.requested {
            job.requested = true;
            let path = job.path.clone();
            let done = job.done.clone();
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
                done.store(true, Ordering::Relaxed);
                ctx2.request_repaint();
            });
        }
    }
}

impl eframe::App for OscApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.handle_screenshot(&ctx);
        if ctx.input(|i| i.key_pressed(egui::Key::Space)) && ctx.memory(|m| m.focused().is_none()) {
            self.toggle_run();
        }
        self.take_frame();

        // fps of acquired frames
        self.fps_count += 1;
        if self.fps_t.elapsed().as_secs_f64() > 0.5 {
            let frames = self.shared.frames.load(Ordering::Relaxed);
            self.fps = (frames - self.last_frames) as f64 / self.fps_t.elapsed().as_secs_f64();
            self.last_frames = frames;
            self.fps_t = Instant::now();
            self.fps_count = 0;
        }

        egui::Panel::top("top").show(ui, |ui| {
            ui.add_space(4.0);
            self.top_bar(ui);
            ui.add_space(2.0);
        });
        egui::Panel::right("side").resizable(true).default_size(300.0).min_size(260.0).show(ui, |ui| {
            ui.add_space(4.0);
            self.side_panel(ui);
        });
        egui::Panel::bottom("bottom").show(ui, |ui| {
            self.bottom_panel(ui);
            ui.add_space(4.0);
        });
        egui::CentralPanel::no_frame().show(ui, |ui| {
            self.scope(ui);
        });
        self.log_window(&ctx);
        self.firmware_dialog(&ctx);
        self.push_settings();
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        if self.screenshot.is_none() {
            eframe::set_value(storage, "owonscope", &self.s);
        }
    }

    fn on_exit(&mut self) {
        self.shared.quit.store(true, Ordering::Relaxed);
    }
}

fn sanitize(s: &mut Settings) {
    for c in &mut s.ch {
        c.vdiv_idx = c.vdiv_idx.min(VDIV.len() - 1);
        if c.probe != 1 && c.probe != 10 {
            c.probe = 1;
        }
        c.offset_div = c.offset_div.clamp(-4.0, 4.0);
    }
    s.tdiv_idx = s.tdiv_idx.min(TDIV.len() - 1);
    s.hpos = s.hpos.clamp(0.0, 1.0);
    s.trigger.source = s.trigger.source.min(1);
    if !s.trigger.level.is_finite() {
        s.trigger.level = 0.0;
    }
}

fn math_label(m: MathOp) -> &'static str {
    match m {
        MathOp::Off => "Off",
        MathOp::Add => "CH1 + CH2",
        MathOp::Sub => "CH1 − CH2",
        MathOp::Mul => "CH1 × CH2",
        MathOp::Div => "CH1 ÷ CH2",
        MathOp::Inv1 => "Invert CH1",
        MathOp::Inv2 => "Invert CH2",
    }
}

/// Screen points for one trace: decimated (min/max per pixel) when dense,
/// sin(x)/x interpolated when sparse.
fn trace_points(
    f: &Frame,
    d: &[f32],
    tl: f64,
    tr: f64,
    plot: Rect,
    t_to_x: &dyn Fn(f64) -> f32,
    v_to_y: impl Fn(f64) -> f32,
) -> Vec<Pos2> {
    let r = f.range(tl, tr, d.len());
    let a = r.start.saturating_sub(1);
    let b = (r.end + 1).min(d.len());
    if b <= a + 1 {
        return Vec::new();
    }
    let n = b - a;
    let w = plot.width().max(1.0) as usize;
    let mut pts = Vec::with_capacity(w * 2);
    if n > w * 3 {
        // min/max per pixel column
        let per = n as f64 / w as f64;
        for col in 0..w {
            let i0 = a + (col as f64 * per) as usize;
            let i1 = (a + ((col + 1) as f64 * per) as usize).min(b).max(i0 + 1);
            let (mut lo, mut hi) = (f32::MAX, f32::MIN);
            let (mut ilo, mut ihi) = (i0, i0);
            for (i, &v) in d[i0..i1].iter().enumerate() {
                if v < lo {
                    lo = v;
                    ilo = i0 + i;
                }
                if v > hi {
                    hi = v;
                    ihi = i0 + i;
                }
            }
            let x = t_to_x(f.t0 + (i0 as f64 + i1 as f64) * 0.5 * f.dt);
            let (first, second) = if ilo <= ihi { (lo, hi) } else { (hi, lo) };
            pts.push(pos2(x, v_to_y(first as f64)));
            if hi != lo {
                pts.push(pos2(x, v_to_y(second as f64)));
            }
        }
    } else if n * 4 < w {
        // sin(x)/x reconstruction for very few samples on screen
        let steps = (w / n.max(1)).clamp(4, 32);
        let half = 12i64;
        for i in a..b - 1 {
            for s in 0..steps {
                let x = i as f64 + s as f64 / steps as f64;
                let mut acc = 0.0f64;
                let k0 = (x.floor() as i64 - half).max(0);
                let k1 = (x.floor() as i64 + half).min(d.len() as i64 - 1);
                for k in k0..=k1 {
                    let u = x - k as f64;
                    let sinc = if u.abs() < 1e-9 {
                        1.0
                    } else {
                        (std::f64::consts::PI * u).sin() / (std::f64::consts::PI * u)
                    };
                    // Lanczos window keeps ringing down
                    let lu = u / half as f64;
                    let win = if lu.abs() < 1e-9 {
                        1.0
                    } else if lu.abs() >= 1.0 {
                        0.0
                    } else {
                        (std::f64::consts::PI * lu).sin() / (std::f64::consts::PI * lu)
                    };
                    acc += d[k as usize] as f64 * sinc * win;
                }
                pts.push(pos2(t_to_x(f.t0 + x * f.dt), v_to_y(acc)));
            }
        }
        pts.push(pos2(t_to_x(f.t0 + (b - 1) as f64 * f.dt), v_to_y(d[b - 1] as f64)));
    } else {
        for i in a..b {
            pts.push(pos2(t_to_x(f.t0 + i as f64 * f.dt), v_to_y(d[i] as f64)));
        }
    }
    pts
}

fn marker_right(p: &egui::Painter, tip: Pos2, color: Color32, label: &str) {
    let pts = vec![
        pos2(tip.x - 22.0, tip.y - 8.0),
        pos2(tip.x - 8.0, tip.y - 8.0),
        tip,
        pos2(tip.x - 8.0, tip.y + 8.0),
        pos2(tip.x - 22.0, tip.y + 8.0),
    ];
    p.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
    p.text(pos2(tip.x - 15.0, tip.y), Align2::CENTER_CENTER, label, FontId::monospace(12.0), Color32::BLACK);
}

fn marker_left(p: &egui::Painter, tip: Pos2, color: Color32, label: &str) {
    let pts = vec![
        tip,
        pos2(tip.x + 8.0, tip.y - 8.0),
        pos2(tip.x + 22.0, tip.y - 8.0),
        pos2(tip.x + 22.0, tip.y + 8.0),
        pos2(tip.x + 8.0, tip.y + 8.0),
    ];
    p.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
    p.text(pos2(tip.x + 15.0, tip.y), Align2::CENTER_CENTER, label, FontId::monospace(12.0), Color32::BLACK);
}

fn overlay_box(p: &egui::Painter, at: Pos2, align: Align2, text: &str, color: Color32) {
    let galley = p.layout_no_wrap(text.to_string(), FontId::monospace(13.0), color);
    let size = galley.size() + vec2(10.0, 4.0);
    let r = align.anchor_size(at, size);
    p.rect_filled(r, CornerRadius::same(3), Color32::from_black_alpha(190));
    p.galley(r.min + vec2(5.0, 2.0), galley, color);
}

fn sparkline(ui: &mut Ui, stats: &Stats) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width().clamp(60.0, 260.0), 30.0), Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 3.0, BG);
    if stats.history.len() < 2 {
        return;
    }
    let (lo, hi) = stats.history.iter().fold((f64::MAX, f64::MIN), |(a, b), &v| (a.min(v), b.max(v)));
    let span = (hi - lo).max(1e-15);
    let n = stats.history.len();
    let pts: Vec<Pos2> = stats
        .history
        .iter()
        .enumerate()
        .map(|(i, v)| {
            pos2(
                rect.left() + 2.0 + (rect.width() - 4.0) * i as f32 / (n - 1) as f32,
                rect.bottom() - 3.0 - (rect.height() - 6.0) * ((v - lo) / span) as f32,
            )
        })
        .collect();
    p.line(pts, Stroke::new(1.0, DELAY_COLOR.gamma_multiply(0.8)));
}
