//! The window: scope screen, controls and measurements.

use crate::settings::MAX_CHANNELS;
use ownoscope_instruments::lock::Locked;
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

use crate::acquisition::api::{ChargeCommand, LoggerCommand, MaskCommand};
use crate::acquisition::{self, CalState, Command, Core, Corrections, Event, Frame, SourceKind, Status};
use crate::analysis::{self, Analysis};
use crate::autoset::{self, AutoSet};
use crate::correction::Correction;
use crate::decode::{
    self, Parity, Protocol, Threshold, UartSettings, can::CanSettings, i2c::I2cSettings, lin::LinSettings,
    onewire::OneWireSettings, spi::SpiSettings,
};
use crate::export;
use crate::firmware;
use crate::formula::Formula;
use crate::measure::{self, DelaySettings, Metric, Stats};
use crate::persistence::Persist;
use crate::settings::*;
use crate::spectrum::{self, Window};

mod actions;
mod bode_window;
mod brand;
mod calibration_dialog;
mod charge_window;
mod controls;
mod corner;
mod counter_window;
mod declog_window;
mod decoding;
mod demo_scene;
mod digital;
mod display;
mod editing;
mod eye_window;
mod files;
mod firmware_dialog;
mod hunt_window;
mod identify_window;
mod jitter_breakdown;
mod jitter_window;
mod keys;
mod layout;
mod log_question;
mod logger_window;
mod mask_window;
mod panes;
mod power_window;
mod probe_window;
mod rail_settings;
mod readouts;
mod references;
mod remote;
mod replay;
mod report_gather;
mod screen;
mod search_window;
mod selftest_dialog;
mod shortcuts;
mod softtrig_pane;
mod spectrogram_window;
mod spectrum_axes;
mod spectrum_cache;
mod spectrum_settings;
mod theme;
mod timeline_bar;
use theme::Semibold;
mod icons;
mod inspector;
mod text_boxes;
use text_boxes::Movable;
mod tool_window;
mod toolbar;
#[cfg(test)]
mod translations;
mod trend;
mod ui_kit;
mod update_notice;
mod views;
pub use brand::icon;
use tool_window::tool_window;

pub use actions::read_series;

/// `cursor_ch` value for voltage cursors on the math trace.
const MATH_CURSOR: usize = 2;
/// Where the settings are kept between runs. The program's earlier spelling, which
/// stays so that they are found.
const SETTINGS_KEY: &str = "owonscope";

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    settings: Settings,
    delay: DelaySettings,
    math: MathOp,
    /// The expression of the math trace, kept while another operation is chosen.
    formula: Formula,
    cursor_mode: CursorMode,
    cursor_t: [f64; 2],
    cursor_v: [f64; 2],
    cursor_ch: usize,
    /// Measure and transform only what lies between the time cursors.
    gate: bool,
    /// Lines that repeat at the distance of the time cursors, across the screen.
    raster: bool,
    firmware_override: Option<PathBuf>,
    /// Versions with only the afterglow kept it as a switch.
    #[serde(rename = "persistence", skip_serializing)]
    old_persistence: bool,
    persist: Persist,
    /// Colour the persistence by how often the signal passes.
    graded: bool,
    /// How traces are drawn from their samples.
    traces: display::TraceStyle,
    /// Mark the samples of a line with dots where they are far apart.
    sample_dots: bool,
    /// Versions before the linear traces kept only a switch for dots.
    #[serde(rename = "dots", skip_serializing)]
    old_dots: bool,
    /// The digital phosphor of the scope screen: on, how long it glows in seconds,
    /// how bright, and its colours.
    dpo: bool,
    dpo_decay: f64,
    dpo_bright: f32,
    dpo_scheme: digital::Scheme,
    /// Brightness of the grid, 1 as designed.
    grid: f32,
    /// The scope screen shared out between the traces, and where math then goes.
    split: panes::Split,
    math_pane: panes::MathPane,
    /// Trace colours on a dark screen, and on a light one.
    colours: display::Colours,
    light_colours: display::Colours,
    appearance: theme::Appearance,
    accent: theme::Accent,
    density: theme::Density,
    /// How far sliders move for the pointer's movement.
    slider_feel: theme::SliderFeel,
    /// Size of the window's text and controls in per cent; 0 follows the system.
    ui_scale: u32,
    /// Where file dialogs start.
    folder: Option<PathBuf>,
    /// Keep the scope screen dark when the window is light.
    dark_screen: bool,
    /// Keep the computer's screen on while the scope is connected and running.
    keep_screen_on: bool,
    /// Write what is said to network instruments to a file (`scpi_log`).
    scpi_log: bool,
    /// The question about that log, for an untried driver, has been answered.
    scpi_log_asked: bool,
    /// Auto set takes small spiky traces beside a much larger signal for crosstalk.
    ignore_crosstalk: bool,
    /// Run from Stop in the window sets the trigger mode to Auto.
    run_in_auto: bool,
    /// Auto set also names what it found on the inputs, in the Identify window.
    identify_with_auto_set: bool,
    /// Readings shown in the table.
    metrics: Vec<Metric>,
    statistics: bool,
    /// Show the delay measurement below the screen.
    delay_shown: bool,
    /// The parts of the window shown.
    parts: layout::Parts,
    panel: layout::PanelState,
    /// What is on the icon rail, in order: the ids of `shortcuts`, and `-` for a line.
    rail: Vec<String>,
    /// The windows of their own kept above the others, by title.
    on_top: std::collections::BTreeSet<String>,
    /// Plot CH1 against CH2 instead of against time.
    xy: bool,
    zoom: bool,
    /// Relative heights of the screen, the zoom window and the spectrum, once a border
    /// between them was dragged.
    graph_heights: Option<[f32; 3]>,
    /// How many times narrower than the screen the zoom window is.
    zoom_factor: f64,
    /// Middle of the zoom window, seconds from the trigger.
    zoom_centre: f64,
    /// How many times lower than the screen the zoom window is; 1 shows all of it.
    zoom_height: f64,
    /// Its middle, in divisions above the centre of the screen.
    zoom_middle: f64,
    /// The place in `ZOOMS`, as older versions saved the factor.
    #[serde(rename = "zoom_idx", skip_serializing)]
    old_zoom_idx: Option<usize>,
    fft: bool,
    fft_source: usize,
    fft_window: Window,
    /// Index into the list of frequency spans.
    fft_span: usize,
    /// Frequency at the left edge of the spectrum.
    fft_from: f64,
    /// The spectrogram's own span, an index into `views::SPANS`, and its left edge.
    spectrogram_span: usize,
    spectrogram_from: f64,
    /// What it is of and its window function. Missing in settings from before it had
    /// its own: `tidy` takes the spectrum's then.
    #[serde(default)]
    spectrogram_source: Option<usize>,
    #[serde(default)]
    spectrogram_window: Option<Window>,
    /// The spectrogram as a surface in three dimensions, seen from `spectrogram_view`.
    spectrogram_3d: bool,
    spectrogram_view: crate::surface::View,
    spectrogram_style: crate::surface::Style,
    spectrogram_colours: crate::spectrogram::Scheme,
    /// Spread the frequencies logarithmically.
    spectrogram_log: bool,
    /// Of the interface.
    language: crate::lang::Language,
    /// The XY view as a phosphor screen: how long it glows, how bright, and the speed
    /// of a replay against real time.
    xy_phosphor: bool,
    xy_glow: f64,
    xy_bright: f32,
    xy_speed: f64,
    /// Its traces, grid and colour. Missing in settings from before it had its own:
    /// `tidy` takes the screen's then.
    #[serde(default)]
    xy_look: Option<display::XyLook>,
    fft_mode: spectrum::TraceMode,
    /// The frequency marker, when set, and the one it is compared with.
    fft_marker: Option<f64>,
    fft_reference: Option<f64>,
    /// How far in dB a peak must rise to be listed and marked.
    fft_excursion: f32,
    /// Draw the line below which 8 bits cannot be believed.
    fft_limit_line: bool,
    /// Draw the level of the noise in the spectrum shown.
    fft_noise_floor: bool,
    /// Draw a narrow span in finer steps than the record's transform has.
    fft_zoom: bool,
    fft_channel: spectrum::ChannelSetup,
    /// The phases of the frequencies found, below the spectrum.
    fft_phase: bool,
    /// Show THD, SNR and the like on the spectrum.
    fft_quality: bool,
    /// Spectrum in RMS volts or amps instead of dB.
    fft_linear: bool,
    /// A logarithmic frequency axis.
    fft_log: bool,
    /// Where the box of quality readings was dragged to: its top left corner, in parts
    /// of the plot's width and height; `None` in its own place.
    fft_quality_at: Option<[f32; 2]>,
    /// Where boxes of text on the graphs were dragged to.
    text_at: text_boxes::TextPlaces,
    fft_db_unit: spectrum::DbUnit,
    /// The level at the top of the dB scale; `None` follows the signal.
    fft_ref: Option<f64>,
    fft_cursors: bool,
    /// Frequency cursors in hertz.
    fft_cursor: [f64; 2],
    /// Whether the chosen decoder runs.
    decode_on: bool,
    protocol: Protocol,
    uart: UartSettings,
    kline: decode::kline::KLineSettings,
    smartcard: decode::smartcard::SmartcardSettings,
    usb: decode::usb::UsbSettings,
    quadrature: decode::quadrature::QuadratureSettings,
    ps2: decode::ps2::Ps2Settings,
    wiegand: decode::wiegand::WiegandSettings,
    infrared: decode::infrared::InfraredSettings,
    magstripe: decode::magstripe::MagSettings,
    /// Read the bytes of UART, I2C or SPI as the frames of a PN532 chip.
    pn532: bool,
    i2c: I2cSettings,
    spi: SpiSettings,
    can: CanSettings,
    lin: LinSettings,
    onewire: OneWireSettings,
    /// Logic thresholds of the two channels, used by the decoders.
    logic: [Threshold; 2],
    /// Draw the logic levels and thresholds the decoder works from.
    logic_trace: bool,
    /// How the boxes on the trace show decoded values.
    decode_labels: decoding::LabelAs,
    /// The list of decoded results shows the bytes of a line read as messages.
    list_bytes: bool,
    /// What the trend window shows.
    trend: trend::TrendOf,
    /// Captures kept for looking back; 0 for none.
    /// Memory the scrollback may take, in megabytes.
    memory_mb: usize,
    /// Keep everything seen, to drag back through while the scope goes on.
    scrollback: bool,
    /// Keep the captures at least; off, the scrollback keeps nothing at all.
    keep_captures: bool,
    /// How much time the scrollback's strip shows.
    scroll_span: usize,
    search: crate::search::Query,
    /// Search the capture history, not only the capture on screen.
    search_place: crate::search::Place,
    log: crate::logger::Setup,
    declog: crate::declog::Setup,
    hunt: crate::hunt::Setup,
    mask: mask_window::MaskSetup,
    bode: bode_window::BodeSetup,
    /// Ranges that follow the signal, per channel, and a trigger level that does.
    #[serde(deserialize_with = "crate::settings::padded")]
    auto_range: [bool; MAX_CHANNELS],
    auto_level: bool,
    remote: remote::RemoteSetup,
    /// Look for a newer release at startup; `None` until the user has been asked.
    check_updates: Option<bool>,
    /// The probe or cable response taken out of each channel.
    #[serde(deserialize_with = "crate::settings::padded")]
    correction: Corrections,
    /// What the software trigger looks for. Whether it is on is not kept.
    soft: crate::softtrig::Condition,
}

impl Default for Saved {
    fn default() -> Self {
        Saved {
            settings: Settings::default(),
            delay: DelaySettings::default(),
            math: MathOp::Off,
            formula: Default::default(),
            cursor_mode: CursorMode::Off,
            cursor_t: [0.0, 2e-4],
            cursor_v: [0.0, 3.3],
            cursor_ch: 0,
            gate: false,
            raster: false,
            firmware_override: None,
            old_persistence: false,
            persist: Persist::Off,
            graded: false,
            traces: Default::default(),
            sample_dots: false,
            old_dots: false,
            dpo: false,
            dpo_decay: 0.5,
            dpo_bright: 1.0,
            dpo_scheme: Default::default(),
            grid: 1.0,
            split: Default::default(),
            math_pane: Default::default(),
            colours: Default::default(),
            light_colours: display::Colours::light(),
            appearance: Default::default(),
            accent: Default::default(),
            density: Default::default(),
            slider_feel: Default::default(),
            ui_scale: 0,
            folder: None,
            dark_screen: true,
            keep_screen_on: true,
            scpi_log: false,
            scpi_log_asked: false,
            ignore_crosstalk: true,
            run_in_auto: true,
            identify_with_auto_set: false,
            metrics: Metric::defaults(),
            statistics: false,
            delay_shown: true,
            parts: Default::default(),
            panel: Default::default(),
            rail: shortcuts::standard_rail(),
            on_top: Default::default(),
            xy: false,
            zoom: false,
            graph_heights: None,
            zoom_factor: 10.0,
            zoom_centre: 0.0,
            zoom_height: 1.0,
            zoom_middle: 0.0,
            old_zoom_idx: None,
            fft: false,
            fft_source: 0,
            fft_window: Window::Hann,
            fft_span: 0,
            fft_from: 0.0,
            spectrogram_span: 0,
            spectrogram_from: 0.0,
            spectrogram_source: Some(0),
            spectrogram_window: Some(Default::default()),
            spectrogram_3d: false,
            spectrogram_view: Default::default(),
            spectrogram_style: Default::default(),
            spectrogram_colours: Default::default(),
            spectrogram_log: false,
            language: Default::default(),
            xy_phosphor: false,
            xy_glow: 0.15,
            xy_bright: 1.0,
            xy_speed: 1.0,
            xy_look: Some(Default::default()),
            fft_mode: Default::default(),
            fft_marker: None,
            fft_reference: None,
            fft_excursion: 6.0,
            fft_limit_line: true,
            fft_noise_floor: false,
            fft_zoom: true,
            fft_channel: Default::default(),
            fft_phase: false,
            fft_quality: false,
            fft_linear: false,
            fft_log: false,
            fft_quality_at: None,
            text_at: Default::default(),
            fft_db_unit: Default::default(),
            fft_ref: None,
            fft_cursors: false,
            fft_cursor: [0.0; 2],
            decode_on: false,
            protocol: Protocol::default(),
            uart: UartSettings::default(),
            kline: Default::default(),
            smartcard: Default::default(),
            usb: Default::default(),
            quadrature: Default::default(),
            ps2: Default::default(),
            wiegand: Default::default(),
            infrared: Default::default(),
            magstripe: Default::default(),
            pn532: false,
            i2c: I2cSettings::default(),
            spi: SpiSettings::default(),
            can: Default::default(),
            lin: Default::default(),
            onewire: Default::default(),
            logic: Default::default(),
            logic_trace: true,
            decode_labels: Default::default(),
            list_bytes: false,
            trend: Default::default(),
            memory_mb: crate::timeline::USUAL_MEGABYTES,
            scrollback: true,
            keep_captures: true,
            scroll_span: 0,
            search: Default::default(),
            search_place: Default::default(),
            log: Default::default(),
            declog: Default::default(),
            hunt: Default::default(),
            mask: Default::default(),
            bode: Default::default(),
            correction: Default::default(),
            soft: Default::default(),
            auto_range: [false; MAX_CHANNELS],
            auto_level: false,
            remote: Default::default(),
            check_updates: None,
        }
    }
}

impl Saved {
    /// Read a setup file written by "Save setup". Missing entries get their defaults.
    pub fn read(path: &std::path::Path) -> Result<Saved, String> {
        let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        if text.contains("\"ownoscope_layout\"") {
            return Err("a layout file: load it with Load layout".into());
        }
        let mut s: Saved = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        // A file does not get to open this computer to remote control.
        s.remote = Default::default();
        // Nor to send it out on the network.
        s.check_updates = None;
        s.tidy();
        Ok(s)
    }

    /// What a capture without the window takes from a setup: the scope's settings,
    /// the readings chosen, the delay to measure and the probe corrections.
    pub fn for_capture(&self) -> (Settings, &[Metric], DelaySettings, &Corrections) {
        (self.settings, &self.metrics, self.delay, &self.correction)
    }

    /// Pull saved values into the ranges the program supports.
    fn tidy(&mut self) {
        let s = self;
        // The spectrum's quality box could be moved before the other boxes.
        if let Some(at) = s.fft_quality_at.take() {
            s.text_at.set("spectrum/quality", at);
        }
        s.settings.sanitize();
        s.cursor_ch = s.cursor_ch.min(MATH_CURSOR);
        if std::mem::take(&mut s.old_persistence) && s.persist == Persist::Off {
            s.persist = Persist::Recent;
        }
        if std::mem::take(&mut s.old_dots) {
            s.traces = display::TraceStyle::Dots;
        }
        if let Persist::Seconds(t) = s.persist
            && !(t.is_finite() && t > 0.0)
        {
            s.persist = Persist::Off;
        }
        s.dpo_decay = if s.dpo_decay.is_finite() { s.dpo_decay.clamp(0.05, 30.0) } else { 0.5 };
        s.dpo_bright = if s.dpo_bright.is_finite() { s.dpo_bright.clamp(0.1, 10.0) } else { 1.0 };
        s.grid = if s.grid.is_finite() { s.grid.clamp(0.0, 2.0) } else { 1.0 };
        s.fft_source = s.fft_source.min(MATH_CURSOR);
        s.spectrogram_source = Some(s.spectrogram_source.unwrap_or(s.fft_source).min(MATH_CURSOR));
        s.spectrogram_window.get_or_insert(s.fft_window);
        s.graph_heights = s.graph_heights.filter(|h| h.iter().all(|v| v.is_finite() && *v > 0.0));
        s.uart.channel = s.uart.channel.min(decode::SPLIT);
        s.kline.channel = match s.kline.channel {
            decode::BOTH => decode::SPLIT,
            c => c.min(decode::SPLIT),
        };
        s.uart.data_bits = s.uart.data_bits.clamp(5, 9);
        s.smartcard.channel = s.smartcard.channel.min(1);
        s.usb.dp = s.usb.dp.min(1);
        s.ps2.clock = s.ps2.clock.min(1);
        s.wiegand.d0 = s.wiegand.d0.min(1);
        s.infrared.channel = s.infrared.channel.min(1);
        s.magstripe.channel = s.magstripe.channel.min(1);
        s.uart.stop_bits = s.uart.stop_bits.clamp(1, 2);
        s.decode_on |= std::mem::take(&mut s.uart.on);
        s.i2c.scl = s.i2c.scl.min(1);
        s.spi.clock = s.spi.clock.min(1);
        s.can.channel = s.can.channel.min(1);
        s.lin.channel = s.lin.channel.min(1);
        s.onewire.channel = s.onewire.channel.min(1);
        s.spi.bits = s.spi.bits.clamp(*decode::spi::BITS.start(), *decode::spi::BITS.end());
        if !(s.spi.pause.is_finite() && s.spi.pause >= 0.0) {
            s.spi.pause = 0.0;
        }
        for th in &mut s.logic {
            if !th.level.is_finite() {
                th.level = Threshold::default().level;
            }
            if !(th.hysteresis.is_finite() && th.hysteresis >= 0.0) {
                th.hysteresis = 0.0;
            }
        }
        if let Some(i) = s.old_zoom_idx.take() {
            s.zoom_factor = views::ZOOMS[i.min(views::ZOOMS.len() - 1)];
        }
        let within = |v: f64, lo: f64, hi: f64| if v.is_finite() { v.clamp(lo, hi) } else { lo };
        s.zoom_factor = within(s.zoom_factor, 1.0, views::MAX_ZOOM);
        s.zoom_height = within(s.zoom_height, 1.0, views::MAX_HEIGHT);
        if !s.zoom_middle.is_finite() {
            s.zoom_middle = 0.0;
        }
        s.fft_span = s.fft_span.min(views::SPANS.len() - 1);
        s.spectrogram_span = s.spectrogram_span.min(views::SPANS.len() - 1);
        s.spectrogram_view.sanitize();
        let within = |v: f64, lo: f64, hi: f64, usual: f64| if v.is_finite() { v.clamp(lo, hi) } else { usual };
        s.xy_glow = within(s.xy_glow, 0.01, 10.0, 0.15);
        s.xy_bright = within(s.xy_bright.into(), 0.1, 10.0, 1.0) as f32;
        s.xy_speed = within(s.xy_speed, 1e-4, 1.0, 1.0);
        let look = s.xy_look.get_or_insert_with(|| {
            let dots = s.traces == display::TraceStyle::Dots;
            display::XyLook::like(dots, s.grid, &s.colours, &s.light_colours, s.persist != Persist::Off)
        });
        look.grid = if look.grid.is_finite() { look.grid.clamp(0.0, 2.0) } else { 1.0 };
        let frequency = |hz: f64| (hz.is_finite() && hz >= 0.0).then_some(hz);
        s.fft_from = frequency(s.fft_from).unwrap_or(0.0);
        s.spectrogram_from = frequency(s.spectrogram_from).unwrap_or(0.0);
        for c in &mut s.correction {
            *c = c.take().filter(|c| c.is_sound());
        }
        s.fft_channel.sanitize();
        s.fft_marker = s.fft_marker.and_then(frequency);
        s.fft_reference = s.fft_reference.and_then(frequency);
        s.fft_ref = s.fft_ref.filter(|v| v.is_finite()).map(|v| v.clamp(-200.0, 200.0));
        s.fft_excursion = if s.fft_excursion.is_finite() { s.fft_excursion.clamp(0.0, 60.0) } else { 6.0 };
        if !s.zoom_centre.is_finite() {
            s.zoom_centre = 0.0;
        }
        s.fft_cursor = s.fft_cursor.map(|hz| if hz.is_finite() { hz.max(0.0) } else { 0.0 });
        s.delay.from_ch = s.delay.from_ch.min(MAX_CHANNELS - 1);
        s.delay.to_ch = s.delay.to_ch.min(MAX_CHANNELS - 1);
        s.search.channel = s.search.channel.min(MAX_CHANNELS - 1);
        s.mask.sanitize();
        s.bode.sanitize();
        s.soft.sanitize();
        if !(s.log.interval.is_finite() && s.log.interval >= 0.0) {
            s.log.interval = 1.0;
        }
        s.trend.trace = s.trend.trace.min(trend::DELAY);
        if !crate::timeline::MEGABYTES.contains(&s.memory_mb) {
            s.memory_mb = crate::timeline::USUAL_MEGABYTES;
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Drag {
    Offset(usize),
    TrigLevel,
    /// The other level of the slope trigger.
    TrigLevel2,
    /// The other channel's level when the channels alternate.
    TrigSecond,
    TrigPos,
    CursorT(usize),
    CursorV(usize),
    CursorF(usize),
    /// Moving the spectrum sideways; the frequency that was at its left edge.
    Spectrum(f64),
    /// Moving the zoom window; where it was taken hold of, from its middle.
    Zoom(egui::Vec2),
    /// Selecting an area to zoom into, from this corner.
    Area(Pos2),
    /// Drawing a zone of the mask test, from this corner.
    Zone(Pos2),
}

/// A saved capture shown in place of the live signal.
struct Opened {
    /// File name, for the status line.
    name: String,
    /// The settings to return to.
    live: Settings,
}

pub struct ScreenshotJob {
    pub path: PathBuf,
    pub frames: u32,
    pub requested: bool,
    pub done: Arc<std::sync::atomic::AtomicBool>,
}

pub struct OscApp {
    s: Saved,
    /// The core, and the events it has for the window.
    core: acquisition::Subscription,
    /// What the status is shown as, in place of the core's: for a picture.
    pretend_status: Option<Status>,
    frame: Option<Arc<Frame>>,
    analysis: Analysis,
    /// What `analysis` was calculated for: visible window, delay setup and math trace.
    analyzed: Option<(f64, f64, DelaySettings, MathOp)>,
    /// The stretch between the cursors the statistics were collected over.
    stats_gate: Option<(f64, f64)>,
    acquisition: Option<std::thread::JoinHandle<()>>,
    auto: Option<AutoSet>,
    /// Clock for `auto`.
    started: Instant,
    stats: Stats,
    /// Statistics per channel and reading, in the order of `Metric::ALL`.
    meas_stats: [[Stats; Metric::ALL.len()]; MAX_CHANNELS],
    math_stats: [Stats; Metric::ALL.len()],
    drag: Option<Drag>,
    /// The pane of the split screen the drag began in.
    drag_pane: usize,
    scroll_acc: f32,
    /// What the wheel over the screen turns, and the part of a notch turned so far.
    wheel: (screen::Wheel, f32),
    show_log: bool,
    /// The windows of cursors and math and of decoding, opened from the screen.
    show_math: bool,
    show_decode: bool,
    looked: Option<(theme::Accent, theme::Density, u32)>,
    scenes: demo_scene::Scenes,
    prefs_section: theme::Section,
    prefs_search: String,
    /// The tab of the Appearance settings that is shown.
    appearance_tab: theme::AppearanceTab,
    /// A size of the window picked on the slider that is still held.
    scale_pending: Option<u32>,
    show_trend: bool,
    /// The list of frequencies found by the spectrum.
    show_components: bool,
    /// The list of decoded characters.
    show_decoded: bool,
    show_keys: bool,
    show_settings: bool,
    /// The window that names the signals, and what it found.
    show_identify: bool,
    identified: identify_window::Identified,
    /// A popup of settings to open at the next frame, for pictures.
    open_popup: Option<corner::Corner>,
    /// The user closed the firmware question without answering it.
    firmware_dismissed: bool,
    /// Why the address typed into the source picker could not be taken.
    address_error: Option<String>,
    /// Whether "Reset setup" waits for a yes.
    /// Under which egui keeps the inspector's width.
    inspector_id: egui::Id,
    /// The decode settings are to be scrolled into view.
    confirm_reset_setup: bool,
    calibration_open: bool,
    /// What the calibration window's amplification part is set to.
    gain_channel: usize,
    gain_volts: f64,
    selftest: selftest_dialog::SelfTestState,
    download: Option<mpsc::Receiver<Result<PathBuf, String>>>,
    download_error: Option<String>,
    updates: update_notice::Updates,
    /// The log question was closed without an answer: ask again at the next start.
    log_question_later: bool,
    /// A picture of that question (`OWNOSCOPE_DIALOG=log`).
    dialog_log: bool,
    fps: f64,
    /// The status pill's text width, kept for the source it was measured for.
    pill_width: (String, f32),
    /// Seconds between the last two captures, and the count and time of the last.
    capture_every: f64,
    frame_seen: (u64, Option<Instant>),
    fps_count: u32,
    fps_t: Instant,
    last_frames: u64,
    pushed: Option<Settings>,
    message: Option<String>,
    screenshot: Option<ScreenshotJob>,
    /// "Save image" was chosen: take the picture on the next frame.
    image_request: Option<PathBuf>,
    /// A report asked for, and what went wrong with the last one.
    report_request: Option<report_gather::ReportRequest>,
    report_outcome: Arc<std::sync::Mutex<Option<String>>>,
    references: Vec<references::Reference>,
    /// The place of the reference compared with.
    compare: Option<usize>,
    opened: Option<Opened>,
    /// What to return to from each area zoomed into.
    zoom_back: Vec<views::Zoomed>,
    history: std::collections::VecDeque<Arc<Frame>>,
    /// Looking back along the scrollback, and the frames made for it so far.
    scroll: Option<timeline_bar::Scroll>,
    scrolled_frames: u64,
    /// The dialog that asks which captures to save is open: everything, or what the
    /// strip shows.
    save_series: Option<bool>,
    /// When the last step of playing the captures was taken.
    playing: Option<Instant>,
    /// A stretch being picked on the scrollback strip to zoom in on: where the drag
    /// began and where it is, in seconds.
    strip_select: Option<(f64, f64)>,
    /// Captures played per second.
    play_rate: f64,
    show_search: bool,
    /// The Software tab of the Trigger card is open.
    trigger_soft: bool,
    follow: crate::autorange::AutoRange,
    /// How fast the captures it goes by come.
    pace: crate::autorange::Pace,
    /// The settings as last seen, to tell what the operator has changed since.
    ours: Option<Settings>,
    /// The remote control port as asked for, and how opening it went.
    server: Option<(remote::RemoteSetup, Result<crate::server::Server, String>)>,
    /// When the last capture came, or one was forced to have one to look at.
    followed: Instant,
    /// Keep only the captures the software trigger matches.
    soft_on: bool,
    /// The next drag over the screen makes a zone of the software trigger, and
    /// what the trace is to do with it.
    drawing_trigger_zone: bool,
    zone_pass: bool,
    found: search_window::Found,
    show_logger: bool,
    show_declog: bool,
    /// Holds off sleep while a decoded log runs.
    declog_awake: Option<Option<crate::awake::Awake>>,
    declog_filter: String,
    /// Decoding the scrollback in a thread, and how far back it reaches.
    declog_job: Option<declog_window::Job>,
    declog_back: f64,
    show_charge: bool,
    /// Holds off sleep while charge is counted.
    charge_awake: Option<crate::awake::Awake>,
    logging: bool,
    /// Holds off sleep while every sample is recorded, where the system can.
    tape_awake: Option<Option<crate::awake::Awake>>,
    /// Holds off sleep while logging.
    awake: Option<crate::awake::Awake>,
    /// Holds the screen on; `Some(None)` where the system would not.
    screen_awake: Option<Option<crate::awake::Awake>>,
    /// The column of the log charted.
    log_shown: usize,
    show_mask: bool,
    show_bode: bool,
    show_hunt: bool,
    hunt: hunt_window::HuntState,
    show_probe: bool,
    show_eye: bool,
    eye: eye_window::EyeView,
    show_jitter: bool,
    jitter: jitter_window::JitterView,
    show_power: bool,
    power: power_window::PowerView,
    show_spectrogram: bool,
    spectrogram: spectrogram_window::Spectrogram,
    wordmark: brand::Wordmark,
    show_counter: bool,
    counter: counter_window::CounterView,
    /// The frequency counter line of the trend window.
    trend_counted: counter_window::Counted,
    probe_help: probe_window::ProbeHelp,
    bode: bode_window::BodeState,
    /// The spectrum over many captures, and the number of the last one in it.
    spectrum_hold: spectrum::Hold,
    spectra: spectrum_cache::SpectrumCache,
    held_up_to: u64,
    /// The channel the held spectrum is of.
    held_source: (usize, Option<MathOp>),
    /// The next drag over the screen makes a mask zone.
    drawing_zone: bool,
    screen: display::Screen,
    digital: digital::Digital,
    /// Whether the window is dark, as last drawn.
    dark: bool,
    windows: tool_window::Windows,
    editing: editing::Editing,
    replay: replay::Replay,
}

/// The program as the window system sees it. The views that have windows of their own
/// reach it through the lock.
pub struct Shell(Arc<std::sync::Mutex<OscApp>>);

impl Shell {
    pub fn new(app: OscApp) -> Self {
        let app = Arc::new(std::sync::Mutex::new(app));
        app.locked().windows.app = Arc::downgrade(&app);
        Shell(app)
    }
}

impl eframe::App for Shell {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        if let Ok(mut app) = self.0.try_lock() {
            app.draw(ui);
        }
    }

    /// Pictures ignore the mouse, which may rest over the window as it opens: no
    /// tooltip or readout belongs in them.
    fn raw_input_hook(&mut self, _ctx: &egui::Context, input: &mut egui::RawInput) {
        if self.0.try_lock().is_ok_and(|app| app.screenshot.is_some()) {
            input.events.retain(|e| !matches!(e, egui::Event::PointerMoved(_)));
        }
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        if let Ok(app) = self.0.try_lock() {
            app.save(storage);
        }
    }

    /// Pictures leave no trace of their own window sizes and open cards behind.
    fn persist_egui_memory(&self) -> bool {
        self.0.try_lock().map(|app| app.screenshot.is_none()).unwrap_or(true)
    }

    fn on_exit(&mut self) {
        if let Ok(mut app) = self.0.lock() {
            app.close();
        }
    }
}

/// Inter (Regular, Medium, SemiBold), compiled in so that the window looks the same
/// everywhere; Medium is the body weight, as egui's text looks thin without the
/// system's font smoothing. egui's own fonts stay behind for the symbols Inter lacks,
/// and Hack for the fixed-width text. The semibold family is for headings.
fn install_font(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    for (name, bytes) in [
        ("Inter-Regular", &include_bytes!("../../assets/fonts/Inter-Regular.ttf")[..]),
        ("Inter-Medium", &include_bytes!("../../assets/fonts/Inter-Medium.ttf")[..]),
        ("Inter-SemiBold", &include_bytes!("../../assets/fonts/Inter-SemiBold.ttf")[..]),
        ("Phosphor", &include_bytes!("../../assets/fonts/Phosphor.ttf")[..]),
    ] {
        fonts.font_data.insert(name.into(), Arc::new(egui::FontData::from_static(bytes)));
    }
    let proportional = fonts.families.entry(egui::FontFamily::Proportional).or_default();
    proportional.insert(0, "Inter-Medium".into());
    // The last resort, for shapes such as the square on the Stop button.
    proportional.push("Hack".into());
    let fallback = proportional[1..].to_vec();
    let mut semibold = vec!["Inter-SemiBold".to_string()];
    semibold.extend(fallback);
    fonts.families.insert(theme::semibold_family(), semibold);
    fonts.families.insert(icons::family(), vec!["Phosphor".into()]);
    ctx.set_fonts(fonts);
}

impl OscApp {
    /// The core, sending as the window.
    fn xy_look(&self) -> display::XyLook {
        self.s.xy_look.unwrap_or_default()
    }

    fn core(&self) -> &Core {
        self.core.core()
    }

    /// The core's status, or what a picture pretends it is.
    fn status(&self) -> Status {
        self.pretend_status.clone().unwrap_or_else(|| self.core().status())
    }

    pub fn new(
        cc: &eframe::CreationContext<'_>,
        screenshot: Option<PathBuf>,
        setup: Option<Saved>,
        open: Option<PathBuf>,
    ) -> Self {
        let stored = || -> Option<Saved> { cc.storage.and_then(|st| eframe::get_value(st, SETTINGS_KEY)) };
        let mut s: Saved = if let Some(setup) = setup {
            if screenshot.is_none() {
                // The measurement is the setup's; how the program looks and behaves
                // is this computer's.
                stored().unwrap_or_default().with_setup(&setup)
            } else {
                // A picture starts from a fresh window, and its file says everything
                // about it, the views and the look too (`tools/docshots.py`).
                setup
            }
        } else if screenshot.is_none() {
            stored().unwrap_or_default()
        } else {
            Saved::default()
        };
        if screenshot.is_some() && std::env::var_os("OWNOSCOPE_LIVE").is_none() {
            s.settings.source = SourcePref::Demo;
        }
        // A picture of the window on a source of its own (an address, `demo`).
        if screenshot.is_some()
            && let Ok(wanted) = std::env::var("OWNOSCOPE_SOURCE")
            && let Some(source) = crate::devices::typed(&wanted).ok().and_then(|t| SourcePref::parse(&t))
        {
            s.settings.source = source;
        }
        // A picture holds the main window only: the views open inside it.
        if screenshot.is_some() {
            cc.egui_ctx.set_embed_viewports(true);
            // Pictures of the light theme, with the screen as it would be by default.
            match std::env::var("OWNOSCOPE_THEME").as_deref() {
                Ok("light") => s.appearance = theme::Appearance::Light,
                Ok("light-screen") => (s.appearance, s.dark_screen) = (theme::Appearance::Light, false),
                _ => {}
            }
        }
        let screenshot_wanted = screenshot.is_some();
        let mut app = Self::build(&cc.egui_ctx, s, screenshot);
        app.scenes.enabled = true;
        app.updates.enabled = !screenshot_wanted;
        // For measuring the load and for pictures: views to open from the start.
        if let Ok(views) = std::env::var("OWNOSCOPE_VIEWS") {
            app.open_views(&views);
        }
        // For trying more inputs than the VDS1022 has: the demo scope has them (see
        // `OWNOSCOPE_DEMO_CHANNELS`), and they are switched on, one band of the screen each.
        if let Some(n) = std::env::var("OWNOSCOPE_DEMO_CHANNELS").ok().and_then(|n| n.parse::<usize>().ok()) {
            let st = &mut app.s.settings;
            for c in 0..n.min(MAX_CHANNELS) {
                st.ch[c].on = true;
                st.ch[c].volts_per_div = 1.0;
                st.ch[c].offset_div = [2.5, 0.5, -1.5, -3.5][c];
            }
        }
        // Pictures of the preferences and popups.
        if screenshot_wanted {
            let prefs = std::env::var("OWNOSCOPE_PREFS").ok();
            app.show_settings = prefs.is_some();
            if let Some(section) = theme::Section::ALL.into_iter().find(|s| Some(s.label()) == prefs.as_deref()) {
                app.prefs_section = section;
            }
            // The second tab of Appearance.
            if prefs.as_deref() == Some("Icon rail") {
                app.appearance_tab = theme::AppearanceTab::Rail;
            }
            match std::env::var("OWNOSCOPE_POPUP").ok().and_then(|n| corner::Corner::named(&n)) {
                Some(corner::Corner::Math) => app.show_math = true,
                Some(corner::Corner::Decode) => app.show_decode = true,
                which => app.open_popup = which,
            }
            // The firmware dialog as a scope of board generation 5 asks for it.
            if std::env::var("OWNOSCOPE_DIALOG").as_deref() == Ok("firmware")
                && let Some(img) = ownoscope_instruments::owon_vds::firmware::image(5)
            {
                let request = firmware::Request {
                    name: img.name.into(),
                    size: img.size,
                    sha256: img.sha256().into(),
                    url: img.url(),
                    why: String::new(),
                };
                app.pretend_status = Some(Status::NeedFirmware(request));
            }
            // The question about the log of an untried driver.
            app.dialog_log = std::env::var("OWNOSCOPE_DIALOG").as_deref() == Ok("log");
        }
        if let Some(path) = open {
            app.open_file(&path);
        }
        app
    }

    fn build(egui_ctx: &egui::Context, mut s: Saved, screenshot: Option<PathBuf>) -> Self {
        s.settings.running = true;
        s.tidy();
        install_font(egui_ctx);

        theme::install_style(egui_ctx, s.accent, s.density);
        egui_ctx.set_theme(s.appearance.preference());

        // Before the core connects, so that what it says first is in it.
        let log_failed = (s.scpi_log && screenshot.is_none()).then(crate::scpi_log::start_in_data_folder);
        let core = acquisition::Core::new(s.settings, s.firmware_override.clone());
        let acquisition = core.spawn();
        let ctx = egui_ctx.clone();
        let core = core.subscribe(move |e| match e {
            // Not drawn for: the log window looks when it is drawn.
            acquisition::Event::Log(_) => {}
            // The window shows how many have been looked at; not that often.
            acquisition::Event::Looked => {
                ctx.request_repaint_after_for(std::time::Duration::from_millis(200), egui::ViewportId::ROOT)
            }
            // Once: `request_repaint` would draw twice, and could be taken for a
            // request of the view being drawn just then.
            _ => ctx.request_repaint_after_for(std::time::Duration::from_millis(1), egui::ViewportId::ROOT),
        });
        OscApp {
            s,
            core,
            pretend_status: None,
            frame: None,
            analysis: Analysis::default(),
            analyzed: None,
            stats_gate: None,
            acquisition: Some(acquisition),
            auto: None,
            started: Instant::now(),
            stats: Stats::default(),
            meas_stats: Default::default(),
            math_stats: Default::default(),
            show_keys: false,
            show_settings: false,
            show_identify: false,
            identified: Default::default(),
            open_popup: None,
            drag: None,
            drag_pane: 0,
            scroll_acc: 0.0,
            wheel: Default::default(),
            show_log: false,
            show_math: false,
            show_decode: false,
            looked: None,
            scenes: Default::default(),
            prefs_section: Default::default(),
            prefs_search: String::new(),
            appearance_tab: Default::default(),
            scale_pending: None,
            show_trend: false,
            show_components: false,
            show_decoded: false,
            firmware_dismissed: false,
            address_error: None,
            inspector_id: egui::Id::NULL,
            confirm_reset_setup: false,
            calibration_open: false,
            gain_channel: 0,
            gain_volts: 3.3,
            selftest: Default::default(),
            download: None,
            download_error: None,
            updates: Default::default(),
            log_question_later: false,
            dialog_log: false,
            fps: 0.0,
            pill_width: (String::new(), 0.0),
            capture_every: 0.0,
            frame_seen: (0, None),
            fps_count: 0,
            fps_t: Instant::now(),
            last_frames: 0,
            pushed: None,
            message: log_failed.and_then(Result::err),
            references: Vec::new(),
            compare: None,
            opened: None,
            zoom_back: Vec::new(),
            history: Default::default(),
            scroll: None,
            scrolled_frames: 0,
            save_series: None,
            playing: None,
            strip_select: None,
            play_rate: 10.0,
            show_search: false,
            trigger_soft: false,
            follow: Default::default(),
            pace: Default::default(),
            ours: None,
            server: None,
            followed: Instant::now(),
            soft_on: false,
            drawing_trigger_zone: false,
            zone_pass: true,
            found: Default::default(),
            show_logger: false,
            show_declog: false,
            declog_awake: None,
            declog_filter: String::new(),
            declog_job: None,
            declog_back: 60.0,
            show_charge: false,
            charge_awake: None,
            logging: false,
            awake: None,
            tape_awake: None,
            screen_awake: None,
            log_shown: 0,
            show_mask: false,
            show_bode: false,
            show_hunt: false,
            hunt: Default::default(),
            show_probe: false,
            show_eye: false,
            eye: Default::default(),
            show_jitter: false,
            jitter: Default::default(),
            show_power: false,
            power: Default::default(),
            show_spectrogram: false,
            spectrogram: Default::default(),
            wordmark: Default::default(),
            show_counter: false,
            counter: Default::default(),
            trend_counted: Default::default(),
            probe_help: Default::default(),
            bode: Default::default(),
            spectrum_hold: Default::default(),
            spectra: Default::default(),
            held_up_to: 0,
            held_source: (0, None),
            drawing_zone: false,
            screen: Default::default(),
            digital: Default::default(),
            dark: true,
            windows: Default::default(),
            editing: Default::default(),
            replay: Default::default(),
            image_request: None,
            report_request: None,
            report_outcome: Default::default(),
            screenshot: screenshot.map(|path| ScreenshotJob {
                path,
                frames: 0,
                requested: false,
                done: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            }),
        }
    }

    /// Open the views named in a comma-separated list.
    fn open_views(&mut self, names: &str) {
        for name in names.split(',') {
            let view = match name.trim() {
                "fft" => &mut self.s.fft,
                "zoom" => &mut self.s.zoom,
                "xy" => &mut self.s.xy,
                "trend" => &mut self.show_trend,
                "components" => &mut self.show_components,
                "decoded" => &mut self.show_decoded,
                "log" => &mut self.show_log,
                "search" => &mut self.show_search,
                // Not a view: the Software tab of the Trigger card.
                "softtrig" => &mut self.trigger_soft,
                "logger" => &mut self.show_logger,
                "declog" => &mut self.show_declog,
                "charge" => &mut self.show_charge,
                // Not a view: a charge count running from the start.
                "count" => {
                    self.start_count();
                    continue;
                }
                "mask" => &mut self.show_mask,
                "bode" => &mut self.show_bode,
                "hunt" => &mut self.show_hunt,
                "probe" => &mut self.show_probe,
                "eye" => &mut self.show_eye,
                "jitter" => &mut self.show_jitter,
                // The jitter window on its "Breakdown" tab.
                "breakdown" => {
                    self.jitter.open_breakdown();
                    &mut self.show_jitter
                }
                "power" => &mut self.show_power,
                "spectrogram" => &mut self.show_spectrogram,
                "counter" => &mut self.show_counter,
                // Opens its window and names the first capture that comes.
                "identify" => {
                    self.show_identify = true;
                    self.identified.due = Some(std::time::Duration::ZERO);
                    continue;
                }
                "" => continue,
                other => {
                    eprintln!("OWNOSCOPE_VIEWS: no view called {other}");
                    continue;
                }
            };
            *view = true;
        }
    }

    fn st(&self) -> &Settings {
        &self.s.settings
    }

    /// Samples per second of the signal on screen.
    fn sample_rate(&self) -> f64 {
        match &self.frame {
            Some(f) if self.opened.is_some() => 1.0 / f.dt,
            _ => self.st().sample_rate(),
        }
    }

    /// Send changed settings to the acquisition thread.
    fn push_settings(&mut self) {
        self.s.settings.sanitize();
        if self.opened.is_none() {
            // What a loaded setup asks for and the scope has not got.
            self.s.settings.fit();
        }
        self.push_scrollback();
        self.core().send(Command::TimelineLimit(self.s.memory_mb << 20));
        let corrections_changed = self.core().corrections() != self.s.correction;
        if corrections_changed {
            self.core().send(Command::Corrections(self.s.correction.clone()));
        }
        // Another source's captures must not join those of this one, wherever it
        // was chosen: the spectrum's settings, the spectrogram or a remote command.
        let source = (self.spectrum_source(), self.spectrum_math());
        if self.held_source != source {
            self.held_source = source;
            self.clear_spectrum_hold();
        }
        if corrections_changed {
            // Readings with and without it don't belong together.
            self.reset_statistics();
            self.clear_spectrum_hold();
            self.bode.transfer.clear();
        }
        if self.pushed != Some(self.s.settings) {
            let before = self.pushed.unwrap_or_else(|| self.core().settings());
            for command in acquisition::api::diff(&before, &self.s.settings) {
                self.core().send(command);
            }
            self.pushed = Some(self.s.settings);
        }
    }

    fn take_frame(&mut self) {
        // An opened capture stays until Run.
        if self.opened.is_some() {
            return;
        }
        if self.keep_scroll() {
            return;
        }
        let latest = self.core().latest();
        let new = latest.filter(|f| self.frame.as_ref().is_none_or(|old| old.seq != f.seq || old.source != f.source));
        if let Some(f) = new {
            // Statistics and afterglow of different ranges or sources don't mix.
            if self.frame.as_ref().is_some_and(|old| analysis::comparable(old) != analysis::comparable(&f)) {
                self.reset_statistics();
                self.clear_spectrum_hold();
                self.history.clear();
            }
            // A moving trace would only smear.
            if f.rolling {
                self.history.clear();
            } else {
                self.history.push_back(f.clone());
            }
            while self.history.len() > 10 {
                self.history.pop_front();
            }
            self.frame = Some(f);
            self.collect_spectrum();
            // Analyse the new capture, but remember what the last one was analysed for.
            if let Some(old) = &mut self.analyzed {
                old.0 = f64::NAN;
            }
            self.analyze();
            self.auto_set_frame();
            self.identify_frame();
            self.follow_signal();
            self.selftest_frame();
            self.bode_frame();
            if self.frame.as_ref().is_some_and(|f| f.triggered) {
                self.collect_statistics();
            }
        }
    }

    /// Add the captures not seen yet to a spectrum that is held over many.
    fn collect_spectrum(&mut self) {
        let Some(newest) = self.frame.clone() else { return };
        if !self.s.fft || self.s.fft_mode == spectrum::TraceMode::Live {
            return;
        }
        // Everything the history has, so that a peak between two pictures counts too.
        let mut frames = self.core().recent().read().newer_than(self.held_up_to);
        if self.held_up_to == 0 || !frames.iter().any(|f| f.seq == newest.seq) {
            frames = vec![newest.clone()];
        }
        self.held_up_to = newest.seq;
        for f in frames {
            // Captures made with other ranges don't belong together.
            if analysis::comparable(&f) == analysis::comparable(&newest)
                && let Some((s, _)) = self.spectrum_of(&f)
            {
                self.spectrum_hold.add(self.s.fft_mode, s);
            }
        }
    }

    fn clear_spectrum_hold(&mut self) {
        self.spectrum_hold.clear();
        self.spectra.forget_held();
        self.held_up_to = 0;
    }

    /// A changed probe ratio or current display also applies to the capture on screen.
    fn rescale_frame(&mut self) {
        let Some(old) = self.frame.clone() else { return };
        let Some(f) = old.rescaled(&self.s.settings) else { return };
        // A new name changes nothing that was measured.
        let renamed_only = analysis::comparable(&old) == analysis::comparable(&f);
        self.frame = Some(Arc::new(f));
        if renamed_only {
            return;
        }
        self.analyzed = None;
        self.history.clear();
        self.reset_statistics();
    }

    fn collect_statistics(&mut self) {
        let time = self.frame.as_ref().map_or(0.0, |f| f.time);
        // Switched off, the delay is only counted for a Trend window that charts it.
        let wanted = self.s.delay_shown || self.show_trend && self.s.trend.trace == trend::DELAY;
        if wanted && self.analysis.delay_is_valid(&self.s.delay) {
            self.stats.add(self.analysis.delay.unwrap().delay(), time);
        }
        for c in 0..MAX_CHANNELS {
            let Some(mut m) = self.analysis.meas[c].filter(|_| !self.analysis.clipped[c]) else { continue };
            // Readings made from both channels are wrong if either one is overloaded.
            if self.analysis.clipped.contains(&true) {
                (m.phase, m.power_factor) = (None, None);
            }
            add_readings(&mut self.meas_stats[c], &m, time);
        }
        if let Some(m) = self.analysis.math.filter(|_| !self.analysis.math_clipped) {
            add_readings(&mut self.math_stats, &m, time);
        }
    }

    fn reset_statistics(&mut self) {
        self.stats = Stats::default();
        self.meas_stats = Default::default();
        self.math_stats = Default::default();
    }

    /// Hold off screen blanking while the scope is watched.
    fn keep_screen_on(&mut self) {
        let connected = matches!(self.status(), Status::Connected(_));
        let wanted = self.s.keep_screen_on && connected && self.st().running && self.screenshot.is_none();
        match (wanted, self.screen_awake.is_some()) {
            (true, false) => {
                let held = crate::awake::Awake::new(crate::awake::Keep::Screen);
                if let Err(e) = &held {
                    self.core().log(format!("the screen may blank: {e}"));
                }
                self.screen_awake = Some(held.ok());
            }
            (false, true) => self.screen_awake = None,
            _ => {}
        }
    }

    /// The stretch between the time cursors, when only that is to be measured.
    fn gate(&self) -> Option<(f64, f64)> {
        let [a, b] = self.s.cursor_t;
        (self.s.gate && self.s.cursor_mode == CursorMode::Time).then(|| (a.min(b), a.max(b)))
    }

    /// The part of the signal that readings and spectrum are about: what the screen
    /// shows, or the part of it between the cursors.
    fn span(&self) -> (f64, f64) {
        let (left, right) = (self.st().t_left(), self.st().t_right());
        match self.gate() {
            Some((a, b)) => {
                let from = a.clamp(left, right);
                (from, b.clamp(from, right))
            }
            None => (left, right),
        }
    }

    /// Recalculate when the capture, the visible window, the delay setup or the math
    /// trace changed (also while stopped).
    fn analyze(&mut self) {
        if self.frame.is_none() {
            return;
        }
        // Statistics of another stretch of the signal don't belong together.
        let gate = self.gate();
        if self.stats_gate != gate {
            self.stats_gate = gate;
            self.reset_statistics();
            self.clear_spectrum_hold();
        }
        let (from, to) = self.span();
        let view = (from, to, self.s.delay, self.s.math);
        let Some(f) = &self.frame else { return };
        if self.analyzed != Some(view) {
            // Readings of another math trace don't belong in the same statistics.
            if self.analyzed.is_some_and(|old| old.3 != view.3) {
                self.math_stats = Default::default();
            }
            self.analysis = analysis::analyze(f, view.0, view.1, &view.2, view.3);
            self.analyzed = Some(view);
        }
    }
}

impl OscApp {
    /// Keep the settings for the next start.
    fn save(&self, storage: &mut dyn eframe::Storage) {
        if self.screenshot.is_none() {
            let mut s = self.s.clone();
            // Remember the live settings, not those of an opened capture.
            if let Some(o) = &self.opened {
                s.settings = o.live;
            }
            self.scenes.undo_in(&mut s);
            eframe::set_value(storage, SETTINGS_KEY, &s);
        }
    }

    /// Stop the capture thread and the scope.
    fn close(&mut self) {
        self.server = None;
        self.core().send(Command::Quit);
        // Wait for the capture thread, so it can stop the scope before we leave.
        if let Some(t) = self.acquisition.take() {
            let _ = t.join();
        }
    }
}

impl OscApp {
    /// One frame of the whole window.
    fn draw(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        crate::lang::choose(self.s.language);
        // A change of appearance shows from the next frame on.
        ctx.set_theme(self.s.appearance.preference());
        self.apply_look(&ctx);
        self.dark = ui.visuals().dark_mode;
        self.handle_screenshot(&ctx);
        self.handle_image_request(&ctx);
        self.handle_report_request(&ctx);
        if let Some(problem) = self.report_outcome.locked().take() {
            self.message = Some(problem);
        }
        self.take_events();
        if self.core().ignore_crosstalk() != self.s.ignore_crosstalk {
            self.core().send(Command::IgnoreCrosstalk(self.s.ignore_crosstalk));
        }
        self.give_way();
        let before = self.s.settings;
        self.sync_demo_scene();
        // The demo scene's own settings are not the operator's.
        if self.s.settings != before {
            self.ours = Some(self.s.settings);
        }
        self.handle_keys(&ctx);
        self.check_auto_set();
        self.check_mask();
        self.check_selftest();
        self.keep_screen_on();
        self.keep_awake_for_recording();
        self.check_sweep();
        self.check_hunt();
        self.take_frame();
        self.force_for_level();
        self.rescale_frame();
        self.play_captures(&ctx);
        self.poll_search(&ctx);
        self.reset_setup_dialog(&ctx);
        self.save_series_dialog(&ctx);
        self.analyze();
        self.update_persistence(&ctx);
        self.update_digital(&ctx);

        // fps of acquired frames, and the time each takes where they come slowly.
        let frames = self.core().frames();
        if frames != self.frame_seen.0 {
            if let Some(t) = self.frame_seen.1 {
                self.capture_every = t.elapsed().as_secs_f64() / frames.saturating_sub(self.frame_seen.0).max(1) as f64;
            }
            self.frame_seen = (frames, Some(Instant::now()));
        }
        self.fps_count += 1;
        if self.fps_t.elapsed().as_secs_f64() > 0.5 {
            let frames = self.core().frames();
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
        if self.s.parts.rail {
            egui::Panel::left("rail").resizable(false).exact_size(52.0).show(ui, |ui| {
                self.tool_rail(ui);
            });
        }
        // Where the side panel starts, shown or not.
        let side_top = ui.available_rect_before_wrap().top();
        // The side panel's border is dragged with the same short handle as those
        // between the graphs, in place of egui's line along the whole height.
        let style = ui.style().clone();
        let widgets = &mut ui.style_mut().visuals.widgets;
        (widgets.hovered.fg_stroke, widgets.active.fg_stroke) = (Stroke::NONE, Stroke::NONE);
        // A new name, so that the width an older version saved does not keep it wide.
        let inspector = self.s.parts.inspector.then(|| {
            self.inspector_id = ui.scope_id().with_salt(egui::IdSalt::new(INSPECTOR));
            egui::Panel::right(INSPECTOR).resizable(true).default_size(336.0).min_size(320.0).max_size(700.0).show(
                ui,
                |content| {
                    content.set_style(style.clone());
                    content.add_space(4.0);
                    self.inspector(content);
                },
            )
        });
        ui.set_style(style);
        let side = ui.scope_id().with_salt(egui::IdSalt::new(INSPECTOR)).with("__resize");
        #[cfg(test)]
        ctx.data_mut(|d| d.insert_temp(egui::Id::unique("side handle"), side));
        let under = egui::Frame::NONE.fill(self.ui_pal().win).inner_margin(egui::Margin {
            left: 8,
            right: 8,
            top: 0,
            bottom: 8,
        });
        egui::Panel::bottom("bottom").frame(under).show_separator_line(false).show(ui, |ui| {
            if self.s.parts.strip {
                self.timeline_bar(ui);
            }
            self.bottom_panel(ui);
        });
        // The screen and the views under it are rounded blocks on the window.
        let behind = egui::Frame::NONE.fill(self.ui_pal().win).inner_margin(egui::Margin::same(8));
        egui::CentralPanel::default().frame(behind).show(ui, |ui| {
            self.central(ui);
        });
        // Drawn after the panels, so that the one next to it does not cover it.
        if let Some(inspector) = &inspector
            && ctx.read_response(side).is_some_and(|r| r.hovered() || r.dragged())
        {
            let edge = inspector.response.rect.left_center();
            views::drag_handle(ui.painter(), edge, true, self.ui_pal().accent);
        }
        let arrow_x = inspector
            .as_ref()
            .map_or(ctx.content_rect().right() - layout::ARROW.x, |i| i.response.rect.left() - layout::ARROW.x / 2.0);
        self.panel_arrow(ui, pos2(arrow_x, side_top + 12.0));
        self.log_window(&ctx);
        self.trend_window(&ctx);
        self.search_window(&ctx);
        self.soft_repaint(&ctx);
        self.logger_window(&ctx);
        self.declog_window(&ctx);
        self.hunt_window(&ctx);
        self.charge_window(&ctx);
        self.mask_window(&ctx);
        self.bode_window(&ctx);
        self.probe_window(&ctx);
        self.spectrogram_window(&ctx);
        self.counter_window(&ctx);
        self.eye_window(&ctx);
        self.jitter_window(&ctx);
        self.power_window(&ctx);
        self.floating_windows(&ctx);
        self.components_window(&ctx);
        self.decoded_window(&ctx);
        self.keys_window(&ctx);
        self.identify_window(&ctx);
        self.settings_window(&ctx);
        self.firmware_dialog(&ctx);
        self.update_notice(&ctx);
        self.log_question(&ctx);
        self.calibration_dialog(&ctx);
        self.selftest_dialog(&ctx);
        self.sync_soft();
        self.sync_remote(&ctx);
        self.push_settings();
    }
}

/// The side panel's name, which egui keeps its width under.
const INSPECTOR: &str = "inspector";

/// The captures like the one on screen that are newer than `seen`, which moves on to
/// it: for what collects over captures. The capture thread keeps them, so none is
/// missed while the window is not drawn. At first, only the one on screen.
fn new_captures(core: &Core, newest: &Arc<Frame>, seen: &mut u64) -> Vec<Arc<Frame>> {
    if *seen == newest.seq {
        return Vec::new();
    }
    let mut frames = core.recent().read().newer_than(*seen);
    if *seen == 0 || !frames.iter().any(|f| f.seq == newest.seq) {
        frames = vec![newest.clone()];
    }
    *seen = newest.seq;
    let like = analysis::comparable(newest);
    // Not those that came after the one on screen: they follow when it does.
    frames.retain(|f| f.seq <= newest.seq && analysis::comparable(f) == like);
    frames
}

fn add_readings(stats: &mut [Stats; Metric::ALL.len()], m: &measure::ChanMeas, time: f64) {
    for (metric, stats) in Metric::ALL.iter().zip(stats) {
        if let Some(v) = metric.value(m) {
            stats.add(v, time);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{Acquire, Filter};

    /// Draw the window without a display until captures have been processed.
    fn draw(setup: Saved, size: [f32; 2]) -> OscApp {
        let ctx = egui::Context::default();
        let mut setup = setup;
        setup.settings.source = SourcePref::Demo;
        let mut app = OscApp::build(&ctx, setup, None);
        let started = Instant::now();
        let mut passes = 0;
        while passes < 30 || app.history.len() < 3 {
            assert!(started.elapsed().as_secs() < 20, "no captures arrived");
            let screen = Rect::from_min_size(Pos2::ZERO, size.into());
            // Keep the pointer over the middle of the screen for the hover readouts.
            let input = egui::RawInput {
                screen_rect: Some(screen),
                events: vec![egui::Event::PointerMoved(pos2(size[0] * 0.35, size[1] * 0.6))],
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| app.draw(ui));
            assert!(!output.shapes.is_empty());
            // There is no renderer to hand the font texture to.
            output.textures_delta.clear();
            passes += 1;
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        app.close();
        app
    }

    /// Frames of an app on the demo signal; `each` may change it before every frame.
    fn run_frames(app: &mut OscApp, ctx: &egui::Context, size: [f32; 2], frames: usize) -> std::time::Duration {
        let started = Instant::now();
        for _ in 0..frames {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size.into())),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| app.draw(ui));
            assert!(!output.shapes.is_empty());
            output.textures_delta.clear();
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        started.elapsed()
    }

    #[test]
    fn every_popup_and_preference_section_draws_in_every_look() {
        use theme::{Accent, Density, Section};
        let ctx = egui::Context::default();
        let mut s = Saved::default();
        s.settings.source = SourcePref::Demo;
        let mut app = OscApp::build(&ctx, s, None);
        run_frames(&mut app, &ctx, [1360.0, 820.0], 5);
        for (accent, density, scale) in [
            (Accent::Lime, Density::Comfortable, 0),
            (Accent::Blue, Density::Compact, 80),
            (Accent::Mono, Density::Comfortable, 150),
        ] {
            (app.s.accent, app.s.density, app.s.ui_scale) = (accent, density, scale);
            app.show_settings = true;
            for size in [[1360.0, 820.0], [1366.0, 768.0], [900.0, 560.0]] {
                for open in [false, true] {
                    (app.show_math, app.show_decode) = (open, open);
                    for section in Section::ALL {
                        app.prefs_section = section;
                        run_frames(&mut app, &ctx, size, 2);
                    }
                }
                app.prefs_search = "colour".into();
                run_frames(&mut app, &ctx, size, 2);
                app.prefs_search = "no such thing".into();
                run_frames(&mut app, &ctx, size, 2);
                app.prefs_search.clear();
            }
        }
        assert_eq!(ctx.zoom_factor(), 1.5);
        app.close();
    }

    /// `cargo test --release frame_time -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn frame_time_of_the_window() {
        let ctx = egui::Context::default();
        let mut s = Saved::default();
        s.settings.source = SourcePref::Demo;
        let mut app = OscApp::build(&ctx, s, None);
        run_frames(&mut app, &ctx, [1360.0, 820.0], 30);
        let n = 200;
        let total = run_frames(&mut app, &ctx, [1360.0, 820.0], n);
        // Each frame also sleeps 2 ms.
        let per = total.as_secs_f64() * 1000.0 / n as f64 - 2.0;
        println!("{per:.2} ms per frame");
        app.close();
    }

    #[test]
    fn the_calibration_window_draws_in_every_state() {
        let ctx = egui::Context::default();
        let mut s = Saved::default();
        s.settings.source = SourcePref::Demo;
        let mut app = OscApp::build(&ctx, s, None);
        app.open_calibration();
        for state in [
            CalState::Idle,
            CalState::Running(0.4),
            CalState::Gain(1, 3.3),
            CalState::Done("done".into()),
            CalState::Failed("a signal".into()),
        ] {
            app.core().send(Command::Calibrate(state));
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| app.draw(ui));
            assert!(!output.shapes.is_empty());
            output.textures_delta.clear();
        }
        // Without a scope a request is turned down.
        app.core().send(Command::Calibrate(CalState::Start));
        let started = Instant::now();
        while !matches!(app.core().calibration(), CalState::Failed(_)) {
            assert!(started.elapsed().as_secs() < 5, "no answer to the request");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        app.close();
    }

    #[test]
    fn the_symbols_used_in_the_window_can_be_drawn() {
        let ctx = egui::Context::default();
        install_font(&ctx);
        let mut output = ctx.run_ui(Default::default(), |_| {});
        output.textures_delta.clear();
        ctx.fonts_mut(|f| {
            let definitions = f.definitions();
            assert_eq!(definitions.families[&egui::FontFamily::Proportional][0], "Inter-Medium");
            for font in [FontId::proportional(13.0), FontId::monospace(13.0)] {
                let missing: String =
                    "ΩµσΔ→←↑↓↗↘×÷−±≥≤≈·…—–°²■▶◀●".chars().filter(|&c| !f.has_glyph(&font, c)).collect();
                assert!(missing.is_empty(), "missing in {:?}: {missing}", font.family);
            }
        });
    }

    #[test]
    fn the_window_draws_and_measures_with_its_parts_hidden() {
        let parts = layout::Parts { measurements: false, pointer: false, strip: false, inspector: false, rail: false };
        let app = draw(Saved { parts, ..Default::default() }, [900.0, 560.0]);
        assert!((app.analysis.meas[0].unwrap().freq.unwrap() - 1000.0).abs() < 5.0);
    }

    #[test]
    fn roll_mode_with_captures_only_offers_to_keep_its_trace() {
        let mut s = Saved { scrollback: false, ..Default::default() };
        s.settings.time_per_div = 500e-3;
        let ctx = egui::Context::default();
        s.settings.source = SourcePref::Demo;
        let mut app = OscApp::build(&ctx, s, None);
        let started = Instant::now();
        while !app.frame.as_ref().is_some_and(|f| f.rolling) {
            assert!(started.elapsed().as_secs() < 20, "no moving trace");
            run_frames(&mut app, &ctx, [1360.0, 820.0], 1);
        }
        assert!(app.roll_not_kept());
        assert!(app.core().timeline().read().is_empty());
        app.set_keeping(timeline_bar::Keep::Everything);
        assert!(!app.roll_not_kept());
        let started = Instant::now();
        while app.core().timeline().read().is_empty() {
            assert!(started.elapsed().as_secs() < 20, "the trace is not kept");
            run_frames(&mut app, &ctx, [1360.0, 820.0], 1);
        }
        app.close();
    }

    #[test]
    fn the_wheel_over_the_screen_changes_time_volts_and_trigger_position() {
        let parts = layout::Parts { measurements: false, pointer: false, strip: false, inspector: false, rail: false };
        let mut app = draw(Saved { parts, ..Default::default() }, [1360.0, 820.0]);
        app.s.settings.running = false;
        let ctx = egui::Context::default();
        let wheel = |app: &mut OscApp, y: f32, modifiers: egui::Modifiers, notches: f32| {
            let at = pos2(680.0, y);
            let turn = egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: vec2(0.0, notches),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
                modifiers,
            };
            for events in [vec![egui::Event::PointerMoved(at)], vec![turn], vec![]] {
                let input = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1360.0, 820.0))),
                    events,
                    ..Default::default()
                };
                let mut output = ctx.run_ui(input, |ui| app.draw(ui));
                output.textures_delta.clear();
            }
        };
        let before = app.s.settings;
        wheel(&mut app, 400.0, egui::Modifiers::NONE, 1.0);
        assert_eq!(app.s.settings.timebase() + 1, before.timebase());
        // Half a notch at a time, as a touchpad gives them.
        wheel(&mut app, 400.0, egui::Modifiers::NONE, -0.5);
        wheel(&mut app, 400.0, egui::Modifiers::NONE, -0.5);
        assert_eq!(app.s.settings.timebase(), before.timebase());
        // CH1's trace is in the upper part of the screen, CH2's in the lower.
        wheel(&mut app, 790.0, egui::Modifiers::SHIFT, -1.0);
        assert_eq!((app.s.settings.range(0), app.s.settings.range(1)), (before.range(0), before.range(1) + 1));
        wheel(&mut app, 80.0, egui::Modifiers::SHIFT, 1.0);
        assert_eq!(app.s.settings.range(0) + 1, before.range(0));
        wheel(&mut app, 400.0, egui::Modifiers::COMMAND, 2.0);
        assert!((app.s.settings.hpos - before.hpos - 0.04).abs() < 1e-9, "{}", app.s.settings.hpos);
        assert_eq!(app.s.settings.timebase(), before.timebase());
        app.close();
    }

    #[test]
    fn the_standard_window_draws_and_measures() {
        for size in [[1360.0, 820.0], [900.0, 560.0]] {
            let app = draw(Saved::default(), size);
            assert!((app.analysis.meas[0].unwrap().freq.unwrap() - 1000.0).abs() < 5.0);
            assert!(app.stats.n > 0);
        }
    }

    #[test]
    fn every_view_and_panel_draws() {
        let mut s = Saved {
            zoom: true,
            fft: true,
            statistics: true,
            persist: Persist::Recent,
            metrics: Metric::ALL.to_vec(),
            math: MathOp::Div,
            cursor_mode: CursorMode::Time,
            ..Saved::default()
        };
        s.decode_on = true;
        s.raster = true;
        // 2 ms/div shows enough of the demo square wave to decode it as serial data.
        s.settings.time_per_div = 2e-3;
        s.settings.average = 4;
        s.settings.acquire = Acquire::HighRes;
        s.settings.ch[1].low_pass = 10e3;
        for size in [[1360.0, 820.0], [900.0, 560.0]] {
            let app = draw(s.clone(), size);
            assert!(!app.decoded_uart()[0].1.as_ref().unwrap().characters.is_empty());
        }
        // Voltage cursors on the math trace, and with the math trace switched off.
        for math in [MathOp::Mul, MathOp::Off] {
            let s =
                Saved { math, cursor_mode: CursorMode::Volts, cursor_ch: MATH_CURSOR, statistics: true, ..s.clone() };
            let app = draw(s, [1360.0, 820.0]);
            assert_eq!(app.analysis.math.is_some(), math != MathOp::Off);
            assert_eq!(app.math_stats[Metric::Vpp as usize].n > 0, math != MathOp::Off);
            assert_eq!(app.cursor_channel(), if math == MathOp::Off { 0 } else { MATH_CURSOR });
        }
        // Decoding with a threshold set by hand, and without the logic trace.
        for logic_trace in [true, false] {
            let mut s = Saved { logic_trace, ..s.clone() };
            s.logic[0] = Threshold { manual: true, level: 1.6, hysteresis: 0.6 };
            let app = draw(s, [1360.0, 820.0]);
            assert_eq!(app.logic(0).unwrap().level, 1.6);
            assert!(!app.decoded_uart()[0].1.as_ref().unwrap().characters.is_empty());
        }
        // Both channels at once, in a small window and with one of them off.
        let mut both = Saved { uart: UartSettings { channel: decode::BOTH, ..s.uart }, ..s.clone() };
        for size in [[1360.0, 820.0], [900.0, 560.0]] {
            let app = draw(both.clone(), size);
            let decoded = app.decoded_uart();
            assert_eq!(decoded.iter().map(|d| d.0).collect::<Vec<_>>(), [0, 1]);
            assert!(decoded.iter().all(|d| !d.1.as_ref().unwrap().characters.is_empty()));
        }
        both.settings.ch[0].on = false;
        let mut app = draw(both, [1360.0, 820.0]);
        assert!(app.decoded_uart()[0].1.is_err() && app.decoded_uart()[1].1.is_ok());
        // The list of results, next to the reason CH1 gives nothing.
        app.show_decoded = true;
        let ctx = egui::Context::default();
        for _ in 0..2 {
            let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
            output.textures_delta.clear();
        }
        app.close();
        let xy = Saved { xy: true, persist: Persist::Infinite, cursor_mode: CursorMode::Volts, ..Saved::default() };
        draw(xy, [1360.0, 820.0]);
    }

    #[test]
    fn the_bode_plot_collects_and_draws_in_every_mode() {
        use bode_window::Source;
        let ctx = egui::Context::default();
        let mut s = Saved::default();
        s.settings.source = SourcePref::Demo;
        // Several periods of the demo's 1 kHz on screen.
        s.settings.time_per_div = 1e-3;
        let mut app = OscApp::build(&ctx, s, None);
        app.show_bode = true;
        for source in [Source::Captures, Source::Manual, Source::Sweep] {
            app.s.bode.source = source;
            let started = Instant::now();
            loop {
                for size in [[1360.0, 820.0], [900.0, 560.0]] {
                    let input = egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size.into())),
                        ..Default::default()
                    };
                    let mut output = ctx.run_ui(input, |ui| app.draw(ui));
                    output.textures_delta.clear();
                }
                let enough = match source {
                    Source::Captures => app.bode.transfer.count >= 3,
                    Source::Manual => !app.bode.by_hand.is_empty(),
                    Source::Sweep => true,
                };
                if enough {
                    break;
                }
                assert!(started.elapsed().as_secs() < 20, "{source:?}: no points");
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        }
        // CH2 follows CH1 through a delay: the odd harmonics of the square wave.
        app.s.bode.source = Source::Captures;
        assert!(app.bode_points().len() > 3);
        // The controls of every generator, with a second level.
        app.s.bode.source = Source::Sweep;
        for kind in crate::stimulus::Kind::ALL {
            (app.s.bode.generator, app.s.bode.sine) = (kind, true);
            app.s.bode.bands = vec![crate::stimulus::Band { from: 10e3, level: 1.0 }];
            app.s.bode.sanitize();
            let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
            output.textures_delta.clear();
        }
        app.s.bode.generator = Default::default();
        // A sweep without a generator ends by itself and puts the settings back.
        let before = *app.st();
        app.s.bode.source = Source::Sweep;
        app.s.bode.port = "/nonexistent/port".into();
        app.start_sweep(&ctx);
        assert!(app.bode.running.is_some() && *app.st() != before);
        let started = Instant::now();
        while app.bode.running.is_some() {
            let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
            output.textures_delta.clear();
            assert!(started.elapsed().as_secs() < 10, "the sweep did not give up");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(app.bode.note.contains("could not open"), "{}", app.bode.note);
        assert_eq!(*app.st(), before);
        app.close();
    }

    #[test]
    fn the_spectrum_draws_in_other_db_units() {
        for (fft_db_unit, fft_ref) in [(spectrum::DbUnit::Dbm, Some(20.0)), (spectrum::DbUnit::Dbu, None)] {
            let s = Saved { fft: true, fft_db_unit, fft_ref, fft_marker: Some(1000.0), ..Saved::default() };
            let mut app = draw(s, [1360.0, 820.0]);
            app.show_components = true;
            let ctx = egui::Context::default();
            for _ in 0..2 {
                let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
                output.textures_delta.clear();
            }
        }
    }

    #[test]
    fn a_formula_draws_and_is_measured() {
        for text in ["ch1 xor ch2", "int(ch1 - mean(ch1))", "ch1 +"] {
            let formula = Formula::new(text);
            let s = Saved {
                math: MathOp::Formula(formula),
                formula,
                statistics: true,
                cursor_mode: CursorMode::Volts,
                cursor_ch: MATH_CURSOR,
                ..Saved::default()
            };
            let app = draw(s, [900.0, 560.0]);
            assert_eq!(app.analysis.math.is_some(), text != "ch1 +", "{text}");
        }
    }

    #[test]
    fn the_report_holds_settings_readings_and_mask_counts() {
        let s = Saved { statistics: true, math: MathOp::Sub, ..Saved::default() };
        let app = draw(s, [1360.0, 820.0]);
        {
            // Counts as a test would leave them.
            let mut mask = app.core().mask().locked();
            (mask.passed, mask.failed) = (99, 1);
        }
        let r = app.report();
        let headings: Vec<&str> = r.sections.iter().map(|s| s.heading.as_str()).collect();
        assert_eq!(headings, ["Channels", "Settings", "Readings", "Delay", "Mask test"]);
        let page = crate::report::html(&r, None);
        for part in ["demo signal", "<td>Math</td>", "1.000 kHz", "<td>FAIL</td>", "1 (1.00 %)"] {
            assert!(page.contains(part), "{part}\n{page}");
        }
    }

    #[test]
    fn the_probe_helper_judges_the_demo_square_wave() {
        let ctx = egui::Context::default();
        let mut s = Saved::default();
        s.settings.source = SourcePref::Demo;
        s.settings.time_per_div = 500e-6;
        let mut app = OscApp::build(&ctx, s, None);
        app.show_probe = true;
        for channel in [0, 1] {
            app.probe_help.channel = channel;
            let started = Instant::now();
            let mut passes = 0;
            while passes < 20 || app.frame.is_none() {
                assert!(started.elapsed().as_secs() < 20);
                let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
                output.textures_delta.clear();
                passes += 1;
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        }
        app.close();
    }

    #[test]
    fn clocked_buses_decode_and_draw_in_the_window() {
        let ctx = egui::Context::default();
        let mut s = Saved { decode_on: true, protocol: Protocol::I2c, ..Saved::default() };
        s.settings.source = SourcePref::Demo;
        s.settings.running = false;
        let mut app = OscApp::build(&ctx, s, None);
        app.s.settings.running = false;
        // One transfer on a 1 µs grid, starting at the trigger point.
        let mut bus = crate::decode::i2c::testing::Bus::new();
        bus.start().byte(0xA0, true).byte(0x5A, false).stop();
        let volts = |l: &[bool]| l.iter().map(|&h| if h { 3.3f32 } else { 0.0 }).collect::<Vec<f32>>();
        let settings = Settings { time_per_div: 50e-6, hpos: 0.0, ..*app.st() };
        app.s.settings = settings;
        let frame = crate::testutil::frame(settings, [Some(volts(&bus.scl)), Some(volts(&bus.sda))]);
        app.show_capture(export::Capture { frame, view: settings }, std::path::Path::new("bus.csv"));
        app.show_decoded = true;
        for protocol in [Protocol::I2c, Protocol::Spi] {
            app.s.protocol = protocol;
            // On I2C's clock and data, SPI reads the same bits and acknowledgements.
            app.s.spi.bits = 9;
            for size in [[1360.0, 820.0], [900.0, 560.0]] {
                let input = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size.into())),
                    ..Default::default()
                };
                let mut output = ctx.run_ui(input, |ui| app.draw(ui));
                output.textures_delta.clear();
            }
        }
        app.s.protocol = Protocol::I2c;
        assert_eq!(app.decoded_text(), ["S 50W+ 5A- P"]);
        app.s.protocol = Protocol::Spi;
        // The stop adds one more rising edge, in step with the bytes' nine.
        assert!(app.decoded_text()[0].starts_with("140 0B5"), "{:?}", app.decoded_text());
        // With a channel off there is nothing to read.
        app.s.settings.ch[1].on = false;
        app.s.protocol = Protocol::I2c;
        app.frame = None;
        assert!(app.decoded_text().is_empty());
        app.close();
    }

    #[test]
    fn the_window_and_screen_follow_the_system_between_light_and_dark() {
        let ctx = egui::Context::default();
        let mut s = Saved {
            zoom: true,
            fft: true,
            fft_cursors: true,
            cursor_mode: CursorMode::Volts,
            decode_on: true,
            persist: Persist::Infinite,
            graded: true,
            appearance: theme::Appearance::System,
            dark_screen: false,
            ..Saved::default()
        };
        s.settings.source = SourcePref::Demo;
        let mut app = OscApp::build(&ctx, s, None);
        // Starting dark, then switched by the system while running.
        for theme in [egui::Theme::Dark, egui::Theme::Light, egui::Theme::Dark] {
            for _ in 0..3 {
                let input = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1360.0, 820.0))),
                    system_theme: Some(theme),
                    ..Default::default()
                };
                let mut output = ctx.run_ui(input, |ui| app.draw(ui));
                output.textures_delta.clear();
                std::thread::sleep(std::time::Duration::from_millis(40));
            }
            let dark = theme == egui::Theme::Dark;
            assert_eq!(ctx.global_style().visuals.dark_mode, dark);
            assert_eq!(app.ui_pal().dark, dark);
            assert_eq!(app.screen_pal().dark, dark);
            // Our own style, not egui's, and a screen that goes with it.
            let panel = ctx.global_style().visuals.panel_fill;
            assert_eq!(panel.r() < 128, dark);
            assert_eq!(app.screen_pal().background.r() < 128, dark);
            assert_eq!(ctx.global_style().spacing.item_spacing, vec2(6.0, 6.0));
        }
        app.close();
    }

    #[test]
    fn the_chosen_appearance_overrides_the_system() {
        use theme::Appearance;
        let ctx = egui::Context::default();
        let mut s = Saved { appearance: Appearance::Light, ..Saved::default() };
        s.settings.source = SourcePref::Demo;
        let mut app = OscApp::build(&ctx, s, None);
        app.show_settings = true;
        for (appearance, dark_screen, window, screen) in [
            (Appearance::Light, false, false, false),
            (Appearance::Light, true, false, true),
            (Appearance::Dark, false, true, true),
            (Appearance::System, false, false, false),
        ] {
            (app.s.appearance, app.s.dark_screen) = (appearance, dark_screen);
            for _ in 0..3 {
                // A light system throughout.
                let input = egui::RawInput { system_theme: Some(egui::Theme::Light), ..Default::default() };
                let mut output = ctx.run_ui(input, |ui| app.draw(ui));
                output.textures_delta.clear();
            }
            assert_eq!((app.ui_pal().dark, app.screen_pal().dark), (window, screen), "{appearance:?}");
        }
        app.close();
    }

    #[test]
    fn persistence_and_dots_draw_and_collect_captures() {
        let size = [1360.0, 820.0];
        use display::TraceStyle::{Dots, Linear, Sinc};
        for (persist, graded, traces) in [
            (Persist::Recent, true, Sinc),
            (Persist::Seconds(5.0), false, Dots),
            (Persist::Seconds(0.5), true, Linear),
            (Persist::Infinite, true, Dots),
            (Persist::Recent, false, Dots),
        ] {
            let s = Saved { persist, graded, traces, grid: 2.0, zoom: true, ..Saved::default() };
            let app = draw(s, size);
            let raster = &app.screen.raster;
            if persist == Persist::Recent {
                assert!(raster.captures() <= crate::persistence::RECENT as u32, "{}", raster.captures());
            }
            assert!(raster.captures() >= 2, "{persist:?}");
            // The demo's high level is 3.8 divisions above the bottom on CH1 and some
            // capture went through it in the middle of a high stretch.
            let rows = (0..crate::persistence::ROWS).filter(|&r| raster.hits(0, 200, r) > 0).count();
            assert!(rows > 0, "{persist:?}");
        }
    }

    #[test]
    fn roll_mode_draws_a_plain_moving_trace_without_statistics() {
        let ctx = egui::Context::default();
        let mut s = Saved { persist: Persist::Infinite, graded: true, statistics: true, ..Saved::default() };
        (s.settings.source, s.settings.time_per_div) = (SourcePref::Demo, 0.5);
        let mut app = OscApp::build(&ctx, s, None);
        let started = Instant::now();
        // Long enough for several looks at the trace; a slow computer may need longer for
        // the first.
        while started.elapsed().as_secs_f64() < 0.6 || !app.frame.as_ref().is_some_and(|f| f.rolling) {
            assert!(started.elapsed().as_secs() < 20);
            let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
            output.textures_delta.clear();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        app.close();
        assert!(app.frame.as_ref().is_some_and(|f| f.rolling));
        assert!(!app.uses_raster() && app.history.is_empty());
        assert_eq!((app.screen.raster.captures(), app.meas_stats[0][0].n), (0, 0));
    }

    #[test]
    fn persistence_restarts_when_the_view_changes_and_stays_while_stopped() {
        let ctx = egui::Context::default();
        let mut s = Saved { persist: Persist::Seconds(0.5), ..Saved::default() };
        s.settings.source = SourcePref::Demo;
        let mut app = OscApp::build(&ctx, s, None);
        let pass = |app: &mut OscApp| {
            let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
            output.textures_delta.clear();
            std::thread::sleep(std::time::Duration::from_millis(40));
        };
        let started = Instant::now();
        while app.screen.raster.captures() < 3 {
            assert!(started.elapsed().as_secs() < 20);
            pass(&mut app);
        }
        // Stopped: nothing ages away.
        app.s.settings.running = false;
        // A capture on its way may still arrive.
        for _ in 0..3 {
            pass(&mut app);
        }
        let held = app.screen.raster.captures();
        std::thread::sleep(std::time::Duration::from_millis(700));
        pass(&mut app);
        assert_eq!(app.screen.raster.captures(), held);
        // Another range: only the capture on screen is left.
        app.s.settings.step_volts(0, -1);
        pass(&mut app);
        assert_eq!(app.screen.raster.captures(), 1);
        app.s.persist = Persist::Off;
        pass(&mut app);
        assert_eq!(app.screen.raster.captures(), 0);
        app.close();
    }

    #[test]
    fn the_digital_phosphor_lights_fades_and_holds() {
        use digital::Scheme;
        for scheme in Scheme::ALL {
            let ctx = egui::Context::default();
            // Persistence set as well: the phosphor takes its place.
            let mut s =
                Saved { dpo: true, dpo_decay: 0.1, dpo_scheme: scheme, persist: Persist::Infinite, ..Saved::default() };
            (s.graded, s.settings.source) = (true, SourcePref::Demo);
            let mut app = OscApp::build(&ctx, s, None);
            draw_until(&mut app, &ctx, "light", |a| a.digital.light() > 0.0);
            assert!(app.shows_digital() && !app.uses_raster());
            assert_eq!(app.screen.raster.captures(), 0);
            let pass = |app: &mut OscApp| {
                let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
                output.textures_delta.clear();
                std::thread::sleep(std::time::Duration::from_millis(40));
            };
            // Stopped, it holds.
            app.s.settings.running = false;
            for _ in 0..3 {
                pass(&mut app);
            }
            let held = app.digital.light();
            std::thread::sleep(std::time::Duration::from_millis(500));
            pass(&mut app);
            assert_eq!(app.digital.light(), held);
            // Another range starts it again, with the capture on screen alone.
            app.s.settings.step_volts(0, -1);
            pass(&mut app);
            assert!(app.digital.light() > 0.0 && app.digital.light() < held);
            app.s.traces = display::TraceStyle::Dots;
            pass(&mut app);
            assert!(app.digital.light() > 0.0);
            app.s.dpo = false;
            pass(&mut app);
            assert_eq!(app.digital.light(), 0.0);
            assert!(app.uses_raster());
            app.close();
        }
    }

    #[test]
    fn the_old_dots_switch_is_carried_over() {
        use display::TraceStyle;
        for (old, style) in [(r#"{"dots": true}"#, TraceStyle::Dots), (r#"{"dots": false}"#, TraceStyle::Sinc)] {
            let mut s: Saved = serde_json::from_str(old).unwrap();
            s.tidy();
            assert_eq!(s.traces, style);
        }
        let s = Saved { traces: TraceStyle::Linear, ..Saved::default() };
        let text = serde_json::to_string(&s).unwrap();
        assert!(!text.contains("\"dots\""));
        let mut back: Saved = serde_json::from_str(&text).unwrap();
        back.tidy();
        assert_eq!(back.traces, TraceStyle::Linear);
    }

    #[test]
    fn the_xy_view_starts_from_the_screens_look_and_then_keeps_its_own() {
        let old = r#"{"traces": "Dots", "grid": 0.5, "persistence": true}"#;
        let mut s: Saved = serde_json::from_str(old).unwrap();
        s.tidy();
        let look = s.xy_look.unwrap();
        assert!(look.samples_only && look.trail && look.grid == 0.5, "{look:?}");
        s.grid = 2.0;
        let mut back: Saved = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        back.tidy();
        assert_eq!(back.xy_look, Some(look));
    }

    #[test]
    fn the_old_persistence_switch_is_carried_over() {
        let mut s: Saved = serde_json::from_str(r#"{"persistence": true}"#).unwrap();
        s.tidy();
        assert_eq!(s.persist, Persist::Recent);
        s.persist = Persist::Seconds(2.0);
        s.colours = Default::default();
        let back: Saved = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back.persist, Persist::Seconds(2.0));
    }

    #[test]
    fn eight_named_references_draw_and_save() {
        let mut app = draw(Saved::default(), [1360.0, 820.0]);
        let frame = app.frame.clone().unwrap();
        // One from a file, then from the screen until no place is left.
        let text = export::to_csv(&frame, &frame.settings);
        let file = std::env::temp_dir().join(format!("ownoscope-ref-{}.csv", std::process::id()));
        std::fs::write(&file, text).unwrap();
        app.add_reference_files(&[file.clone(), file.with_extension("missing")]);
        assert_eq!(app.references.len(), 1);
        assert_eq!(app.references[0].name, file.file_stem().unwrap().to_string_lossy());
        assert!(app.message.as_ref().unwrap().contains("missing"), "{:?}", app.message);
        for _ in 1..references::MAX {
            assert!(app.add_reference(None, frame.clone()));
        }
        assert!(!app.add_reference(None, frame.clone()));
        app.add_reference_files(std::slice::from_ref(&file));
        assert!(app.message.as_ref().unwrap().contains("all 8"), "{:?}", app.message);
        let _ = std::fs::remove_file(&file);
        // A removed place is used again, with its number.
        app.references.remove(2);
        app.add_reference(None, frame);
        assert_eq!(app.references.last().unwrap().name, "Ref 3");
        app.references[1].shown = false;
        app.compare = Some(app.references[0].colour_place());
        let (r, differences) = app.differences().unwrap();
        assert!(!r.name.is_empty() && differences[0].is_some());
        let ctx = egui::Context::default();
        for size in [[1360.0, 820.0], [900.0, 560.0]] {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size.into())),
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| app.draw(ui));
            output.textures_delta.clear();
        }
        app.close();
    }

    #[test]
    fn a_capture_is_edited_between_the_cursors_and_run_goes_back() {
        let mut app = draw(Saved { cursor_mode: CursorMode::Time, ..Default::default() }, [1360.0, 820.0]);
        app.s.settings.running = false;
        let st = *app.st();
        let span = st.t_right() - st.t_left();
        app.s.cursor_t = [st.t_left() + span * 0.25, st.t_left() + span * 0.5];
        let len = |app: &OscApp| app.frame.as_ref().unwrap().ch[0].as_ref().unwrap().len();
        let whole = len(&app);
        app.edit_capture(editing::Edit::Cut);
        let cut = len(&app);
        assert!(cut < whole && app.opened.is_some(), "{cut} {whole}");
        app.edit_capture(editing::Edit::Paste);
        assert_eq!(len(&app), whole);
        app.undo_edit();
        assert_eq!(len(&app), cut);
        app.undo_edit();
        assert_eq!(len(&app), whole);
        app.edit_capture(editing::Edit::Keep);
        assert_eq!(len(&app), whole - cut);
        app.close_capture();
        assert!(app.opened.is_none());
        app.close();
    }

    #[test]
    fn the_xy_view_draws_on_a_phosphor_screen_and_replays() {
        let setup = Saved { xy: true, xy_phosphor: true, ..Default::default() };
        let mut app = draw(setup, [1360.0, 820.0]);
        app.replay.start();
        let ctx = egui::Context::default();
        for _ in 0..5 {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| app.draw(ui));
            output.textures_delta.clear();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(app.replay.reached().is_some_and(|at| at > 0.0));
        app.close();
    }

    #[test]
    fn every_decoder_draws_and_the_bytes_read_as_pn532_frames() {
        for protocol in Protocol::ALL {
            let setup = Saved { decode_on: true, protocol, pn532: true, ..Default::default() };
            let mut app = draw(setup, [1360.0, 820.0]);
            app.show_decoded = true;
            app.close();
        }
    }

    #[test]
    fn the_whole_window_draws_in_every_language() {
        for language in crate::lang::Language::ALL {
            let setup = Saved { language, fft: true, zoom: true, ..Default::default() };
            draw(setup, [1360.0, 820.0]).close();
        }
        crate::lang::choose(Default::default());
    }

    #[test]
    fn the_spectrogram_collects_captures_and_cuts_one_up() {
        let ctx = egui::Context::default();
        let mut s = Saved::default();
        s.settings.source = SourcePref::Demo;
        let mut app = OscApp::build(&ctx, s, None);
        app.show_spectrogram = true;
        let pass = |app: &mut OscApp| {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| app.draw(ui));
            output.textures_delta.clear();
            std::thread::sleep(std::time::Duration::from_millis(5));
        };
        let started = Instant::now();
        while app.spectrogram.rows() < 4 {
            assert!(started.elapsed().as_secs() < 20, "no rows arrived");
            pass(&mut app);
        }
        app.spectrogram.look_within();
        pass(&mut app);
        assert!(app.spectrogram.rows() > 20);
        // Its own span, which leaves the spectrum view's alone; a start beyond what the
        // span leaves room for is moved back.
        (app.s.spectrogram_span, app.s.spectrogram_from) = (2, 1e12);
        pass(&mut app);
        let edge = app.s.spectrogram_from;
        assert!(edge > 0.0 && edge < 1e12, "{edge}");
        assert_eq!((app.s.fft_span, app.s.fft_from), (0, 0.0));
        // As a surface, in every style, with a logarithmic axis and its settings open.
        (app.s.spectrogram_span, app.s.spectrogram_3d) = (0, true);
        for (style, log) in [
            (crate::surface::Style::Surface, false),
            (crate::surface::Style::Mesh, true),
            (crate::surface::Style::Lines, false),
        ] {
            (app.s.spectrogram_style, app.s.spectrogram_log) = (style, log);
            app.open_popup = Some(corner::Corner::Spectrogram);
            pass(&mut app);
            pass(&mut app);
            assert!(app.spectrogram.triangles() > 1000, "{style:?}");
        }
        app.close();
    }

    #[test]
    fn the_spectrogram_surface_turns_zooms_and_holds_a_cursor() {
        use egui::{Event, Modifiers, PointerButton};
        let ctx = egui::Context::default();
        let mut s = Saved::default();
        s.settings.source = SourcePref::Demo;
        (s.spectrogram_3d, s.settings.running) = (true, true);
        let mut app = OscApp::build(&ctx, s, None);
        app.show_spectrogram = true;
        let mut time = 0.0;
        let mut pass = |app: &mut OscApp, events: Vec<Event>| {
            time += 0.05;
            let screen_rect = Some(Rect::from_min_size(Pos2::ZERO, vec2(1360.0, 820.0)));
            let input = egui::RawInput { events, screen_rect, time: Some(time), ..Default::default() };
            let mut output = ctx.run_ui(input, |ui| app.draw(ui));
            output.textures_delta.clear();
            std::thread::sleep(std::time::Duration::from_millis(5));
        };
        let started = Instant::now();
        while app.spectrogram.rows() < 10 || app.spectrogram.picture_rect().is_none() {
            assert!(started.elapsed().as_secs() < 20, "no surface");
            pass(&mut app, Vec::new());
        }
        // Stopped, so that the rows stay as they are.
        app.s.settings.running = false;
        for _ in 0..5 {
            pass(&mut app, Vec::new());
        }
        let middle = app.spectrogram.picture_rect().unwrap().center();
        let button = |pos, pressed, button| Event::PointerButton { pos, button, pressed, modifiers: Modifiers::NONE };
        let drag = |pass: &mut dyn FnMut(&mut OscApp, Vec<Event>), app: &mut OscApp, which| {
            pass(app, vec![Event::PointerMoved(middle)]);
            pass(app, vec![button(middle, true, which)]);
            pass(app, vec![Event::PointerMoved(middle + vec2(50.0, 10.0))]);
            pass(app, vec![button(middle + vec2(50.0, 10.0), false, which)]);
        };
        let before = app.s.spectrogram_view;
        drag(&mut pass, &mut app, PointerButton::Primary);
        let turned = app.s.spectrogram_view;
        assert!(turned.yaw < before.yaw && turned.pitch > before.pitch && turned.pan == before.pan, "{turned:?}");
        drag(&mut pass, &mut app, PointerButton::Secondary);
        let moved = app.s.spectrogram_view;
        assert!(moved.pan[0] > 0.0 && moved.yaw == turned.yaw, "{moved:?}");
        let wheel = Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, 120.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            modifiers: Modifiers::NONE,
        };
        pass(&mut app, vec![Event::PointerMoved(middle), wheel]);
        for _ in 0..20 {
            pass(&mut app, Vec::new());
        }
        assert!(app.s.spectrogram_view.zoom > 1.2, "{:?}", app.s.spectrogram_view);
        // Twice in the same place: back to the usual view, but as high as chosen.
        app.s.spectrogram_view.height = 0.8;
        for _ in 0..2 {
            pass(&mut app, vec![button(middle, true, PointerButton::Primary)]);
            pass(&mut app, vec![button(middle, false, PointerButton::Primary)]);
        }
        assert_eq!(app.s.spectrogram_view, crate::surface::View { height: 0.8, ..Default::default() });
        // A click on the surface holds the cursor, the next one lets it go.
        for _ in 0..20 {
            pass(&mut app, Vec::new());
        }
        for held in [true, false] {
            pass(&mut app, vec![button(middle, true, PointerButton::Primary)]);
            pass(&mut app, vec![button(middle, false, PointerButton::Primary)]);
            assert_eq!(app.spectrogram.holds_cursor(), held);
            for _ in 0..20 {
                pass(&mut app, Vec::new());
            }
        }
        app.close();
    }

    #[test]
    fn the_eye_and_jitter_windows_collect_the_demo_signal() {
        let ctx = egui::Context::default();
        let mut s = Saved::default();
        s.settings.source = SourcePref::Demo;
        // Several periods of the demo's 1 kHz.
        s.settings.time_per_div = 500e-6;
        let mut app = OscApp::build(&ctx, s, None);
        (app.show_eye, app.show_jitter) = (true, true);
        let started = Instant::now();
        while app.eye.captures() < 3 || app.jitter.captures() < 3 {
            assert!(started.elapsed().as_secs() < 20, "nothing collected");
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| app.draw(ui));
            output.textures_delta.clear();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        // The breakdown, with each of its charts, as a clock and as data.
        use jitter_breakdown::Chart;
        for data in [false, true] {
            for chart in [Chart::Histogram, Chart::OverTime, Chart::Spectrum, Chart::ByEdge] {
                app.jitter.show_breakdown(data, chart);
                let started = Instant::now();
                // A few frames after the first capture, so that the chart has something.
                let mut drawn = 0;
                while drawn < 3 {
                    assert!(started.elapsed().as_secs() < 20, "nothing broken down");
                    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| app.draw(ui));
                    output.textures_delta.clear();
                    std::thread::sleep(std::time::Duration::from_millis(5));
                    // The demo's square wave keeps no bit clock worth the name.
                    drawn += u32::from(data || app.jitter.broken_down() > 0);
                }
            }
        }
        app.close();
    }

    #[test]
    fn the_power_window_draws_with_and_without_a_current() {
        for current in [false, true] {
            let ctx = egui::Context::default();
            let mut s = Saved::default();
            s.settings.source = SourcePref::Demo;
            s.settings.time_per_div = 500e-6;
            s.settings.ch[1].current = current;
            let mut app = OscApp::build(&ctx, s, None);
            app.show_power = true;
            app.power.use_typed(1000.0);
            let started = Instant::now();
            let mut passes = 0;
            while passes < 10 || app.frame.is_none() {
                assert!(started.elapsed().as_secs() < 20, "no captures arrived");
                let screen = Rect::from_min_size(Pos2::ZERO, [1360.0, 820.0].into());
                let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
                let mut output = ctx.run_ui(input, |ui| app.draw(ui));
                output.textures_delta.clear();
                passes += 1;
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            app.close();
        }
    }

    #[test]
    fn alternate_and_external_triggers_draw() {
        let mut s = Saved::default();
        s.settings.trigger.alternate = true;
        s.settings.multi = MultiOut::Level;
        let app = draw(s.clone(), [900.0, 560.0]);
        let f = app.frame.as_ref().unwrap();
        // Both demo channels are triggered, and phase between them means nothing.
        assert!(f.triggered && f.settings.alternating());
        assert!(app.analysis.meas[1].unwrap().phase.is_none() && app.analysis.delay.is_none());
        (s.settings.trigger.alternate, s.settings.trigger.external) = (false, true);
        let app = draw(s, [1360.0, 820.0]);
        // Nothing is wired to the demo signal's multi port.
        assert!(!app.frame.as_ref().unwrap().triggered);
    }

    #[test]
    fn pulse_and_slope_triggers_draw_and_find_the_demo_signal() {
        for kind in [TrigKind::Pulse, TrigKind::Slope] {
            let mut s = Saved::default();
            let t = &mut s.settings.trigger;
            (t.kind, t.level, t.level2) = (kind, 1.6, 0.5);
            // The demo's pulses are 500 µs wide and its edges take 40 ns.
            (t.width_is, t.width) = match kind {
                TrigKind::Pulse => (WidthIs::Equal, 500e-6),
                _ => (WidthIs::Shorter, 10e-6),
            };
            let app = draw(s, [1360.0, 820.0]);
            assert!(app.frame.as_ref().unwrap().triggered, "{kind:?}");
        }
        // Each of the two slope levels is dragged by its own marker.
        let ctx = egui::Context::default();
        let mut s = Saved::default();
        s.settings.source = SourcePref::Demo;
        (s.settings.trigger.kind, s.settings.trigger.level, s.settings.trigger.level2) = (TrigKind::Slope, 2.5, 0.5);
        let mut app = OscApp::build(&ctx, s, None);
        let mut mouse = Mouse { ctx, time: 0.0, at: Pos2::ZERO, views: false, icon: Default::default() };
        mouse.pass(&mut app, Vec::new());
        // CH1's zero is half a division up from the middle: 50 points a volt.
        let y = |volts: f32| 1.0 + 200.0 - (volts + 0.5) * 50.0;
        mouse.drag(&mut app, pos2(1.0 + 999.0, y(0.5)), pos2(1.0 + 999.0, y(1.0)));
        let t = app.st().trigger;
        assert!((t.level2 - 1.0).abs() < 0.03 && t.level == 2.5, "{t:?}");
        mouse.drag(&mut app, pos2(1.0 + 999.0, y(2.5)), pos2(1.0 + 999.0, y(2.0)));
        assert!((app.st().trigger.level - 2.0).abs() < 0.03);
        app.close();
    }

    #[test]
    fn graded_colours_run_from_blue_to_red() {
        let (rare, often) = (display::graded(1, 1000), display::graded(1000, 1000));
        assert!(rare.b() > rare.r() && often.r() > often.b());
        assert_eq!(display::graded(1, 1), often);
    }

    #[test]
    fn an_old_decoder_switch_is_carried_over() {
        let mut s: Saved = serde_json::from_str(r#"{"uart": {"on": true, "channel": 1}}"#).unwrap();
        s.tidy();
        assert!(s.decode_on && s.protocol == Protocol::Uart && s.uart.channel == 1);
        let text = serde_json::to_string(&s).unwrap();
        assert!(!text.contains("\"on\":true,\"channel\":1"), "{text}");
        let back: Saved = serde_json::from_str(&text).unwrap();
        assert!(back.decode_on);
    }

    #[test]
    fn the_spectrum_can_be_of_the_math_trace() {
        let mut s =
            Saved { fft: true, fft_source: MATH_CURSOR, math: MathOp::Mul, fft_quality: true, ..Saved::default() };
        let app = draw(s.clone(), [1360.0, 820.0]);
        let (spec, unit) = app.spectrum().expect("a spectrum of CH1 × CH2");
        assert_eq!(unit, "V²");
        assert!(spec.peak().is_some());
        assert_eq!(app.held_source, (MATH_CURSOR, Some(MathOp::Mul)));
        // A computed trace has no converter, so no bits of it are claimed.
        let text = app.quality_text().expect("quality readings");
        assert!(!text.contains("ENOB") && !text.contains("of range"), "{text}");
        // Without a math trace there is nothing to transform.
        s.math = MathOp::Off;
        assert!(draw(s, [1360.0, 820.0]).spectrum().is_none());
    }

    #[test]
    fn current_display_draws_and_measures_in_amps() {
        let mut s = Saved {
            math: MathOp::Mul,
            cursor_mode: CursorMode::Volts,
            cursor_ch: 1,
            fft: true,
            fft_source: 1,
            statistics: true,
            ..Saved::default()
        };
        s.settings.ch[1].current = true;
        s.settings.ch[1].volts_per_amp = 10.0;
        // 100 mA/div on screen, and a trigger level in volts on CH1.
        let app = draw(s.clone(), [1360.0, 820.0]);
        // The demo's 2.5 V across 10 ohms.
        assert!((app.analysis.meas[1].unwrap().vmax - 0.25).abs() < 0.02);
        assert_eq!(app.cursor_scale(1).2, "A");
        assert_eq!(app.cursor_scale(MATH_CURSOR).2, "W");
        s.xy = true;
        let mut app = draw(s, [900.0, 560.0]);
        // A new sensitivity takes the trigger level, cursors and capture with it.
        app.s.settings.trigger.source = 1;
        app.s.settings.trigger.level = 0.1;
        app.s.cursor_v = [0.05, 0.2];
        app.s.logic[1] = Threshold { manual: true, level: 0.1, hysteresis: 0.02 };
        let before = app.st().ch[1];
        app.s.settings.ch[1].volts_per_amp = 1.0;
        app.follow_scale(1, before);
        app.rescale_frame();
        assert!((app.st().trigger.level - 1.0).abs() < 1e-9 && (app.s.cursor_v[1] - 2.0).abs() < 1e-9);
        let th = app.s.logic[1];
        assert!((th.level - 1.0).abs() < 1e-9 && (th.hysteresis - 0.2).abs() < 1e-9);
        app.analyze();
        assert!((app.analysis.meas[1].unwrap().vmax - 2.5).abs() < 0.2);
    }

    #[test]
    fn linear_spectrum_with_cursors_and_list_draws() {
        let s = Saved {
            fft: true,
            fft_linear: true,
            fft_cursors: true,
            fft_cursor: [1000.0, 3000.0],
            fft_phase: true,
            fft_channel: spectrum::ChannelSetup { on: true, ..Default::default() },
            fft_marker: Some(1000.0),
            fft_window: Window::Hamming,
            // Enough periods on screen to separate the harmonics.
            settings: Settings { time_per_div: 2e-3, ..Settings::default() },
            ..Saved::default()
        };
        for size in [[1360.0, 820.0], [900.0, 560.0]] {
            let mut app = draw(s.clone(), size);
            let (spec, unit) = app.spectrum().unwrap();
            assert_eq!(unit, "V");
            // The demo's 1 kHz square wave.
            assert!((spec.components(5)[0].hz - 1000.0).abs() < 20.0);
            // The wave rises through its middle at the trigger.
            let deg = app.phase_of(spec.components(5)[0].hz).unwrap();
            assert!((deg + 90.0).abs() < 15.0, "{deg}");
            app.show_components = true;
            let ctx = egui::Context::default();
            let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
            output.textures_delta.clear();
        }
    }

    #[test]
    fn the_counter_counts_the_demo_signal() {
        let ctx = egui::Context::default();
        let mut s = Saved { settings: Settings { time_per_div: 2e-3, ..Settings::default() }, ..Saved::default() };
        s.settings.source = SourcePref::Demo;
        let mut app = OscApp::build(&ctx, s, None);
        app.show_counter = true;
        let started = Instant::now();
        while app.counter.counted.counter.total().is_none_or(|t| t.captures < 3) {
            assert!(started.elapsed().as_secs() < 20, "no reading");
            let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
            output.textures_delta.clear();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let t = app.counter.counted.counter.total().unwrap();
        assert!((t.hz - 1000.0).abs() < 1.0, "{t:?}");
        app.close();
    }

    #[test]
    fn a_probe_correction_reaches_the_captures_and_is_saved() {
        let ctx = egui::Context::default();
        let mut s = Saved::default();
        s.settings.source = SourcePref::Demo;
        let point = |hz, gain_db| crate::bode::Point { hz, gain_db, phase_deg: 0.0, coherence: None };
        s.correction[0] = Correction::new(&[point(10.0, 0.0), point(100.0, -6.0206)]).map(Arc::new);
        let saved: Saved = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(saved.correction, s.correction);
        let mut app = OscApp::build(&ctx, s, None);
        let started = Instant::now();
        // The demo's 1 kHz lies above the curve, where it has half the size: doubled.
        while app.analysis.meas[0].is_none_or(|m| m.top - m.base < 5.0) {
            assert!(started.elapsed().as_secs() < 20, "not corrected");
            let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
            output.textures_delta.clear();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let f = app.frame.as_ref().unwrap();
        assert!(f.unprocessed[0].is_some() && f.unprocessed[1].is_none());
        app.close();
    }

    #[test]
    fn every_sample_is_recorded_until_the_timebase_changes() {
        let ctx = egui::Context::default();
        // 50 ms/div, 10 kS/s: the samples held span half a second, so that a slow
        // machine does not leave gaps.
        let mut s = Saved { settings: Settings { time_per_div: 50e-3, ..Settings::default() }, ..Saved::default() };
        s.settings.source = SourcePref::Demo;
        let mut app = OscApp::build(&ctx, s, None);
        app.show_logger = true;
        let path = std::env::temp_dir().join(format!("ownoscope-record-{}.csv", std::process::id()));
        let pass = |app: &mut OscApp| {
            let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
            output.textures_delta.clear();
            std::thread::sleep(std::time::Duration::from_millis(5));
        };
        pass(&mut app);
        app.record_to(path.clone());
        let started = Instant::now();
        let samples = |app: &OscApp| match &app.core().record() {
            crate::acquisition::RecordState::Running(p) => p.samples,
            _ => 0,
        };
        while samples(&app) < 20_000 {
            assert!(started.elapsed().as_secs() < 20, "nothing recorded");
            pass(&mut app);
        }
        assert!(app.recording() && app.frame.as_ref().is_some_and(|f| f.rolling));
        app.s.settings.time_per_div = 100e-3;
        while app.recording() {
            assert!(started.elapsed().as_secs() < 20, "it went on");
            pass(&mut app);
        }
        let crate::acquisition::RecordState::Done(text) = app.core().record() else {
            panic!("no summary");
        };
        assert!(text.contains("timebase") && text.contains("no gaps"), "{text}");
        let file = std::fs::read_to_string(&path).unwrap();
        assert!(file.lines().count() > 20_000 && file.starts_with("time_s,ch1_V,ch2_V\n"));
        // Ordinary captures come again.
        let seq = app.frame.as_ref().unwrap().seq;
        while app.frame.as_ref().is_some_and(|f| f.seq <= seq || f.rolling) {
            assert!(started.elapsed().as_secs() < 20, "no capture after it");
            pass(&mut app);
        }
        app.close();
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn an_opened_capture_replaces_the_signal_until_run() {
        let live = Settings { time_per_div: 2e-3, ..Settings::default() };
        let mut app = draw(Saved { settings: live, ..Saved::default() }, [1360.0, 820.0]);
        // Save what is on screen, as if the scope had been on a slower timebase.
        let text = export::to_csv(app.frame.as_ref().unwrap(), app.st());
        app.s.settings.time_per_div = 50e-9;
        app.s.settings.ch[1].on = false;
        let capture = export::from_csv(&text, *app.st()).unwrap();
        let samples = capture.frame.ch[0].as_ref().unwrap().len();
        app.show_capture(capture, std::path::Path::new("/somewhere/saved.csv"));
        assert_eq!(app.opened.as_ref().unwrap().name, "saved.csv");
        assert!(!app.st().running && app.st().time_per_div == 2e-3 && app.st().ch[1].on);
        assert!((app.analysis.meas[0].unwrap().freq.unwrap() - 1000.0).abs() < 5.0);
        assert!(app.stats.n == 1);

        // Everything that works on a capture works on it, and live frames stay out.
        app.s.fft = true;
        app.s.zoom = true;
        app.s.decode_on = true;
        let ctx = egui::Context::default();
        for _ in 0..3 {
            let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
            output.textures_delta.clear();
            std::thread::sleep(std::time::Duration::from_millis(40));
        }
        let f = app.frame.clone().unwrap();
        assert!(f.source == SourceKind::File && f.ch[0].as_ref().unwrap().len() == samples);
        assert!(app.spectrum().is_some() && !app.decoded_uart().is_empty());
        assert!((app.sample_rate() - 1.0 / f.dt).abs() < 1.0);

        // Opening another file keeps the way back to the live settings.
        let again = export::from_csv(&text, *app.st()).unwrap();
        app.show_capture(again, std::path::Path::new("again.csv"));
        app.toggle_run();
        assert!(app.opened.is_none() && app.frame.is_none() && app.st().running);
        assert!(app.st().time_per_div == 50e-9 && !app.st().ch[1].on);

        // Single also leaves the file.
        let capture = export::from_csv(&text, *app.st()).unwrap();
        app.show_capture(capture, std::path::Path::new("saved.csv"));
        app.single();
        assert!(app.opened.is_none() && app.st().running && app.st().trigger.mode == TrigMode::Single);
        app.close();
    }

    #[test]
    fn readings_and_spectrum_can_be_limited_to_the_cursors() {
        // The demo's CH1 is high for the first half millisecond after the trigger.
        let s = Saved { cursor_mode: CursorMode::Time, cursor_t: [4e-4, 1e-4], gate: true, ..Saved::default() };
        let mut app = draw(s, [1360.0, 820.0]);
        assert_eq!(app.span(), (1e-4, 4e-4));
        let m = app.analysis.meas[0].unwrap();
        assert!(m.vmin > 2.0 && m.freq.is_none(), "{m:?}");
        let bins = app.spectrum().unwrap().0.db.len();
        // Cursors off screen leave nothing to read, and nothing breaks.
        app.s.cursor_t = [1.0, 2.0];
        app.analyze();
        assert!(app.analysis.meas[0].is_none() && app.spectrum().is_none());
        // Without the time cursors the gate does nothing.
        app.s.cursor_mode = CursorMode::Off;
        app.analyze();
        assert!(app.analysis.meas[0].unwrap().freq.is_some());
        assert!(app.spectrum().unwrap().0.db.len() > bins);
    }

    #[test]
    fn the_trend_of_any_reading_collects_with_its_times_and_draws() {
        let s = Saved { math: MathOp::Add, ..Saved::default() };
        let mut app = draw(s, [1360.0, 820.0]);
        let freq = &app.meas_stats[0][Metric::Frequency as usize];
        assert!(freq.history.len() > 1 && freq.history.len() == freq.times.len());
        assert!(freq.times.iter().zip(freq.times.iter().skip(1)).all(|(a, b)| b >= a && *a > 1e9));
        app.show_trend = true;
        let ctx = egui::Context::default();
        for trace in [0, 1, MATH_CURSOR, trend::DELAY] {
            app.s.trend = trend::TrendOf { trace, metric: Metric::Vpp };
            for _ in 0..2 {
                let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
                output.textures_delta.clear();
            }
        }
        // Nothing collected, and a value that never changes.
        app.reset_statistics();
        let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
        output.textures_delta.clear();
        app.stats.add(1e-6, 5.0);
        let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
        output.textures_delta.clear();
        app.close();
    }

    #[test]
    fn the_scrollback_is_looked_through_while_the_scope_goes_on() {
        let mut s = Saved::default();
        (s.settings.time_per_div, s.settings.source) = (5e-3, SourcePref::Demo);
        let ctx = egui::Context::default();
        let mut app = OscApp::build(&ctx, s, None);
        let pass = |app: &mut OscApp| {
            let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
            output.textures_delta.clear();
        };
        let kept = |app: &OscApp| app.core().timeline().read().span().map_or(0.0, |(a, b)| b - a);
        // Captures made before the first drawing switched the scrollback on may lie
        // before the stretch read without gaps: that is what is looked at.
        let stretch = |app: &OscApp| {
            let runs = app.core().timeline().read().runs(f64::MIN, f64::MAX);
            runs.iter().find(|r| !r.capture && r.len as f64 * r.dt > 0.15).map(|r| r.start + 0.075)
        };
        let started = Instant::now();
        while stretch(&app).is_none() || kept(&app) < 0.5 {
            assert!(started.elapsed().as_secs() < 20);
            std::thread::sleep(std::time::Duration::from_millis(10));
            pass(&mut app);
        }
        let (oldest, _) = app.core().timeline().read().span().unwrap();
        let at = stretch(&app).unwrap();
        app.scroll_to(at);
        pass(&mut app);
        let f = app.frame.clone().unwrap();
        assert_eq!(app.trigger_state().0, "Looking back");
        assert!(!f.rolling && f.ch[0].as_ref().unwrap().len() >= 4999);
        // It lies on the screen where it was in time: the place asked for is in the
        // middle of the screen.
        let middle = app.st().t_left() + HDIVS * app.st().tdiv() / 2.0;
        let end = f.t0 + f.ch[0].as_ref().unwrap().len() as f64 * f.dt;
        assert!((f.time - (end - middle) - at).abs() < 1e-3);
        // The scope goes on meanwhile, and the screen stays.
        let before = kept(&app);
        std::thread::sleep(std::time::Duration::from_millis(100));
        pass(&mut app);
        assert!(kept(&app) > before);
        assert_eq!(app.frame.as_ref().unwrap().seq, f.seq);
        // Another range does not change what was seen.
        app.s.settings.step_volts(0, 1);
        pass(&mut app);
        pass(&mut app);
        assert_ne!(app.frame.as_ref().unwrap().settings.range(0), app.st().range(0));
        app.step_scroll(-1.0);
        pass(&mut app);
        assert!(app.scrolled_back().unwrap() > 0.0);
        // Zoomed in on a stretch, the strip shows it and the screen its middle.
        app.zoom_strip(oldest + 0.1, oldest + 0.4);
        pass(&mut app);
        let (left, right) = app.strip_range().unwrap();
        assert!((right - 1e-3 - left - 0.3).abs() < 1e-6 && (left - (oldest + 0.1)).abs() < 1e-6, "{left} {right}");
        let at = app.scroll.as_ref().unwrap().at;
        assert!(at > left && at < right);
        // No less than a screen's worth.
        app.zoom_strip(at, at + 1e-4);
        let (left, right) = app.strip_range().unwrap();
        assert!((right - 1e-3 - left - HDIVS * app.st().tdiv()).abs() < 1e-6);
        app.back_to_live();
        pass(&mut app);
        app.scroll_to(at);
        // Back to live forgets the zoom.
        let (left, right) = app.strip_range().unwrap();
        assert!((right - 1e-3 - left - 10.0).abs() < 1e-6);
        app.back_to_live();
        pass(&mut app);
        assert!(app.scroll.is_none() && app.frame.as_ref().unwrap().seq < 1 << 62);
        // Stopped, it is looked through all the same; Run goes back to the live signal.
        app.s.settings.running = false;
        pass(&mut app);
        app.scroll_to(oldest + 0.1);
        pass(&mut app);
        assert!(app.scroll.is_some());
        app.toggle_run();
        pass(&mut app);
        assert!(app.scroll.is_none());
        // Captures only: there is still something to look at.
        app.set_keeping(timeline_bar::Keep::Captures);
        assert!(app.s.keep_captures && !app.s.scrollback);
        pass(&mut app);
        app.clear_looking_back();
        let started = Instant::now();
        while app.core().timeline().read().marks().len() < 3 {
            assert!(started.elapsed().as_secs() < 20);
            std::thread::sleep(std::time::Duration::from_millis(10));
            pass(&mut app);
        }
        app.step_capture(-1);
        pass(&mut app);
        assert!(app.mark_place().is_some());
        // Nothing: what there was is let go, and nothing more comes; the window goes on.
        app.set_keeping(timeline_bar::Keep::Nothing);
        assert!(app.scroll.is_none());
        let seen = app.core().frames();
        let started = Instant::now();
        while app.core().frames() < seen + 5 {
            assert!(started.elapsed().as_secs() < 20);
            std::thread::sleep(std::time::Duration::from_millis(10));
            pass(&mut app);
        }
        assert!(app.core().timeline().read().is_empty() && !app.core().keep_captures());
        app.step_capture(-1);
        pass(&mut app);
        assert!(app.scroll.is_none());
        // With no strip to say it, the status pill takes the share of the time seen:
        // from the rate where nothing is kept, else from what the scrollback has.
        app.fps = 20.0;
        let f = app.frame.clone().unwrap();
        let samples = f.ch.iter().flatten().map(Vec::len).max().unwrap();
        let share = (20.0 * samples as f64 * f.dt).min(1.0) * 100.0;
        let said: f64 = app.seen_unsaid().unwrap().parse().unwrap();
        assert!((said - share).abs() <= 0.5, "{said} {share}");
        app.set_keeping(timeline_bar::Keep::Captures);
        app.s.parts.strip = true;
        assert_eq!(app.seen_unsaid(), None);
        app.s.parts.strip = false;
        let started = Instant::now();
        while app.seen_unsaid().is_none() {
            assert!(started.elapsed().as_secs() < 20);
            std::thread::sleep(std::time::Duration::from_millis(50));
            pass(&mut app);
        }
        app.s.settings.running = false;
        assert_eq!(app.seen_unsaid(), None);
        app.close();
    }

    #[test]
    fn captures_are_stepped_through_played_saved_and_opened() {
        let mut app = draw(Saved { statistics: true, ..Saved::default() }, [1360.0, 820.0]);
        let ctx = egui::Context::default();
        let pass = |app: &mut OscApp| {
            let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
            output.textures_delta.clear();
        };
        app.s.settings.running = false;
        pass(&mut app);
        std::thread::sleep(std::time::Duration::from_millis(100));
        let n = app.core().timeline().read().marks().len();
        assert!(n >= 3, "{n}");
        let counted = app.stats.n;
        app.step_capture(-1);
        pass(&mut app);
        assert_eq!(app.mark_place(), Some((n - 2, n)));
        let seq = |app: &OscApp, i: usize| app.core().timeline().read().marks()[i].seq;
        assert_eq!(app.frame.as_ref().unwrap().seq, seq(&app, n - 2));
        app.step_capture(-1000);
        pass(&mut app);
        assert_eq!(app.mark_place(), Some((0, n)));
        // Looking back adds nothing to the statistics.
        assert_eq!(app.stats.n, counted);
        // Between two captures, one step goes to the next that way.
        let between = {
            let t = app.core().timeline().read();
            (t.marks()[1].trigger() + t.marks()[2].trigger()) / 2.0
        };
        app.look_at(between, None);
        app.step_capture(1);
        assert_eq!(app.mark_place(), Some((2, n)));
        app.look_at(between, None);
        app.step_capture(-1);
        assert_eq!(app.mark_place(), Some((1, n)));
        // Playing goes forth to the end and stops there.
        app.play_rate = 1000.0;
        app.playing = Some(Instant::now());
        let started = Instant::now();
        while app.playing.is_some() {
            assert!(started.elapsed().as_secs() < 10);
            std::thread::sleep(std::time::Duration::from_millis(2));
            pass(&mut app);
        }
        assert_eq!(app.mark_place(), Some((n - 1, n)));

        // All of it into a file and back.
        let (text, times) = {
            let t = app.core().timeline().read();
            let frames: Vec<Frame> = (0..n).filter_map(|i| t.capture(i)).collect();
            (export::to_series(frames.iter()), frames.iter().map(|f| f.time).collect::<Vec<_>>())
        };
        let file = std::env::temp_dir().join(format!("ownoscope-series-{}.csv", std::process::id()));
        std::fs::write(&file, text).unwrap();
        app.open_file(&file);
        let _ = std::fs::remove_file(&file);
        pass(&mut app);
        assert_eq!(app.mark_place(), Some((n - 1, n)));
        app.step_capture(-1);
        pass(&mut app);
        let f = app.frame.clone().unwrap();
        assert!(f.source == SourceKind::File && (f.time - times[n - 2]).abs() < 1e-3);
        // Less memory does not shorten a file's captures.
        app.s.memory_mb = 64;
        pass(&mut app);
        assert_eq!(app.core().timeline().read().marks().len(), n);
        // Run leaves the file and its captures behind.
        app.toggle_run();
        pass(&mut app);
        assert!(app.scroll.is_none() && app.core().timeline().read().loaded().is_none());
        assert!(app.core().timeline().read().marks().iter().all(|m| m.made.source == SourceKind::Demo));
        app.close();
    }

    #[test]
    fn a_search_steps_through_its_matches() {
        let mut app = draw(Saved::default(), [1360.0, 820.0]);
        let ctx = egui::Context::default();
        let pass = |app: &mut OscApp| {
            let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
            output.textures_delta.clear();
        };
        app.show_search = true;
        pass(&mut app);
        let search = |app: &mut OscApp| {
            app.run_search();
            let started = Instant::now();
            while app.searching() {
                assert!(started.elapsed().as_secs() < 20);
                std::thread::sleep(std::time::Duration::from_millis(2));
                pass(app);
            }
            pass(app);
        };
        app.s.settings.running = false;
        pass(&mut app);
        std::thread::sleep(std::time::Duration::from_millis(100));
        search(&mut app);
        let captures = app.core().timeline().read().marks().len();
        // The demo's 1 kHz square wave rises once or twice on a 2 ms screen.
        let n = app.found.hits.len();
        assert!(n >= captures, "{n} in {captures}");
        assert_eq!(app.found.at, Some(0));
        assert_eq!(app.mark_place().unwrap().0, 0);
        assert!(!app.matches_on_screen().is_empty());
        app.step_match(-1);
        pass(&mut app);
        assert_eq!((app.found.at, app.mark_place().unwrap().0), (Some(n - 1), captures - 1));
        app.step_match(1);
        assert_eq!(app.found.at, Some(0));
        // Readings, and the capture on screen alone.
        for what in [crate::search::What::Reading, crate::search::What::Rarest, crate::search::What::Runt] {
            app.s.search = crate::search::Query { what, max: Some(1.0), ..Default::default() };
            search(&mut app);
            assert_eq!(app.found.hits.is_empty(), app.found.at.is_none());
        }
        app.s.search_place = crate::search::Place::Screen;
        app.s.search = Default::default();
        search(&mut app);
        let seq = app.frame.as_ref().unwrap().seq;
        assert!(!app.found.hits.is_empty() && app.found.hits.iter().all(|h| h.seq == Some(seq)));
        // Decoded frames, with every decoder's rows drawn; changing it forgets them.
        app.s.search.what = crate::search::What::Frame;
        app.s.search.wanted = crate::search::Wanted::Address;
        for protocol in crate::decode::Protocol::ALL {
            app.s.protocol = protocol;
            for place in [crate::search::Place::Screen, crate::search::Place::All] {
                app.s.search_place = place;
                search(&mut app);
            }
        }
        assert!(app.s.decode_on);
        app.close();
    }

    #[test]
    fn the_logger_collects_rows_and_draws() {
        let ctx = egui::Context::default();
        let mut s = Saved::default();
        s.settings.source = SourcePref::Demo;
        s.log.interval = 0.0;
        let mut app = OscApp::build(&ctx, s, None);
        let pass = |app: &mut OscApp| {
            let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
            output.textures_delta.clear();
        };
        app.show_logger = true;
        pass(&mut app);
        app.start_log(None);
        let started = Instant::now();
        while app.core().logger().read().as_ref().unwrap().rows.len() < 3 {
            assert!(started.elapsed().as_secs() < 20);
            std::thread::sleep(std::time::Duration::from_millis(20));
            pass(&mut app);
        }
        app.stop_log();
        pass(&mut app);
        let rows = app.core().logger().read().as_ref().unwrap().rows.len();
        std::thread::sleep(std::time::Duration::from_millis(150));
        let guard = app.core().logger().read();
        let log = guard.as_ref().unwrap();
        // Ended: nothing more is added. CH1's frequency is the demo's.
        assert_eq!(log.rows.len(), rows);
        let freq = log.columns.iter().position(|c| c.metric == Metric::Frequency).unwrap();
        assert!((log.rows[0].cells[freq].unwrap().mean - 1000.0).abs() < 5.0);
        drop(guard);
        app.close();
    }

    #[test]
    fn the_decoded_log_follows_the_line_and_draws() {
        let ctx = egui::Context::default();
        let mut s = Saved::default();
        s.settings.source = SourcePref::Demo;
        s.settings.time_per_div = 5e-3;
        s.declog.uart.read_as(crate::decode::stack::ReadAs::Bytes);
        let mut app = OscApp::build(&ctx, s, None);
        let pass = |app: &mut OscApp| {
            let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
            output.textures_delta.clear();
        };
        app.show_declog = true;
        pass(&mut app);
        let path = std::env::temp_dir().join(format!("ownoscope-declog-window-{}.csv", std::process::id()));
        app.start_declog(path.clone());
        let started = Instant::now();
        while app.core().declog().read().as_ref().is_none_or(|l| l.elapsed() < 0.8) {
            assert!(started.elapsed().as_secs() < 20);
            std::thread::sleep(std::time::Duration::from_millis(20));
            pass(&mut app);
        }
        app.declog_filter = "bytes".into();
        pass(&mut app);
        app.core().send(Command::DecodedLog(crate::acquisition::api::DecodedLogCommand::Stop));
        std::thread::sleep(std::time::Duration::from_millis(100));
        pass(&mut app);
        assert!(!app.core().declog().read().as_ref().unwrap().running);
        assert!(std::fs::read_to_string(&path).unwrap().starts_with("time,elapsed_s,message"));
        std::fs::remove_file(&path).unwrap();
        app.close();
    }

    #[test]
    fn the_hunt_ends_on_a_trigger_or_at_the_end_of_its_list() {
        let ctx = egui::Context::default();
        let mut s = Saved::default();
        s.settings.source = SourcePref::Demo;
        s.hunt = crate::hunt::Setup { from: 3.8, to: 4.4, steps: 2, dwell: 0.2, passes: 1, ..Default::default() };
        let mut app = OscApp::build(&ctx, s, None);
        let pass = |app: &mut OscApp| {
            let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
            output.textures_delta.clear();
            std::thread::sleep(std::time::Duration::from_millis(10));
        };
        app.show_hunt = true;
        pass(&mut app);
        let original = app.s.settings;
        // Far above the demo signal: nothing triggers, and the settings come back.
        app.start_hunt();
        assert!(app.hunt.running.is_some() && app.s.settings.trigger.level == 3.8);
        let started = Instant::now();
        while app.hunt.running.is_some() {
            assert!(started.elapsed().as_secs() < 20, "the hunt did not end");
            pass(&mut app);
        }
        assert!(app.hunt.note.contains("Nothing triggered in 2 tries"), "{}", app.hunt.note);
        assert_eq!(app.s.settings.trigger, original.trigger);
        // Across the signal: the first level triggers, and the scope stops on the capture.
        app.s.hunt = crate::hunt::Setup { from: 1.0, to: 2.0, steps: 2, dwell: 5.0, passes: 1, ..Default::default() };
        app.start_hunt();
        let started = Instant::now();
        while app.hunt.running.is_some() {
            assert!(started.elapsed().as_secs() < 20, "nothing was caught");
            pass(&mut app);
        }
        assert!(app.hunt.note.starts_with("Caught at"), "{}", app.hunt.note);
        assert!(!app.s.settings.running);
        assert!(app.frame.as_ref().is_some_and(|f| f.triggered));
        app.close();
    }

    #[test]
    fn charge_is_counted_from_captures_and_from_every_sample() {
        // 200 us/div: captures. 100 ms/div with the scrollback: every sample.
        for (tdiv, every_sample) in [(2e-4, false), (0.1, true)] {
            let ctx = egui::Context::default();
            let mut s = Saved::default();
            s.settings.source = SourcePref::Demo;
            s.settings.time_per_div = tdiv;
            let mut app = OscApp::build(&ctx, s, None);
            let pass = |app: &mut OscApp| {
                let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
                output.textures_delta.clear();
                std::thread::sleep(std::time::Duration::from_millis(10));
            };
            app.core().send(Command::Scrollback(true));
            app.show_charge = true;
            pass(&mut app);
            app.start_count();
            let started = Instant::now();
            while app.core().charge().read().total().time < 1.5 {
                assert!(started.elapsed().as_secs() < 20, "nothing counted at {tdiv}");
                pass(&mut app);
            }
            app.core().send(Command::Charge(ChargeCommand::SetZero));
            assert!(app.core().charge().read().zero().is_some());
            pass(&mut app);
            // Counting goes on with the window closed.
            app.show_charge = false;
            let before = app.core().charge().read().total().time;
            let started = Instant::now();
            while app.core().charge().read().total().time <= before {
                assert!(started.elapsed().as_secs() < 20);
                pass(&mut app);
            }
            app.stop_count();
            pass(&mut app);
            let count = app.core().charge().read();
            let total = count.total();
            assert!(!count.running && !count.is_empty() && total.watt_hours.is_some(), "{total:?}");
            assert_eq!(total.is_estimate(), !every_sample, "{total:?}");
            drop(count);
            assert!(!app.core().charge_on());
            app.close();
        }
    }

    #[test]
    fn a_mask_test_counts_stops_and_shows_its_failures() {
        let ctx = egui::Context::default();
        let mut s = Saved::default();
        s.settings.source = SourcePref::Demo;
        let mut app = OscApp::build(&ctx, s, None);
        let pass = |app: &mut OscApp| {
            let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
            output.textures_delta.clear();
            std::thread::sleep(std::time::Duration::from_millis(10));
        };
        while app.frame.is_none() {
            pass(&mut app);
        }
        app.show_mask = true;
        pass(&mut app);
        app.make_mask();
        app.core().send(Command::Mask(MaskCommand::Running(true)));
        let tested = |app: &OscApp| {
            let t = app.core().mask().read();
            (t.passed, t.failed)
        };
        let started = Instant::now();
        while tested(&app).0 < 3 {
            assert!(started.elapsed().as_secs() < 20, "{:?}", tested(&app));
            pass(&mut app);
        }
        assert_eq!(tested(&app).1, 0);
        // A zone across the high level of CH1: the next capture fails and stops it all.
        app.core().send(Command::Mask(MaskCommand::StopOnFail(true)));
        app.s.mask.channel = 0;
        app.add_zone([1e-3, 0.0], [10.0, 2.0]);
        assert_eq!(app.core().mask().read().mask.zones[0].time, [0.0, 1e-3]);
        let started = Instant::now();
        while app.st().running {
            assert!(started.elapsed().as_secs() < 20);
            pass(&mut app);
        }
        for _ in 0..10 {
            pass(&mut app);
        }
        assert_eq!(tested(&app), (0, 1));
        let failures = app.failures();
        assert_eq!(failures.len(), 1);
        let failed = app.core().timeline().read().marks()[failures[0]].seq;
        assert_eq!(app.frame.as_ref().unwrap().seq, failed);
        assert_eq!(app.mark_place().unwrap().0, failures[0]);
        app.step_capture(-1);
        app.show_failure();
        pass(&mut app);
        assert_eq!(app.mark_place().unwrap().0, failures[0]);
        app.close();
    }

    /// Draw until something holds.
    fn draw_until(app: &mut OscApp, ctx: &egui::Context, what: &str, holds: impl Fn(&OscApp) -> bool) {
        let started = Instant::now();
        while !holds(app) {
            assert!(started.elapsed().as_secs() < 20, "{what}");
            let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
            output.textures_delta.clear();
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    /// Nothing in the inspector may make it wider than it is: no value, trigger kind
    /// or language.
    #[test]
    fn nothing_widens_the_inspector() {
        use crate::lang::Language;
        use crate::softtrig::{Kind, Lasts, Want};
        // The least width of the panel, less its margins.
        const ROOM: f32 = 320.0 - 16.0;
        let ctx = egui::Context::default();
        let mut s = Saved::default();
        s.settings.source = SourcePref::Demo;
        let mut app = OscApp::build(&ctx, s, None);
        draw_until(&mut app, &ctx, "a capture", |a| a.frame.is_some());
        let widest = |app: &mut OscApp, what: &str| {
            let mut width = 0.0;
            for _ in 0..3 {
                let screen = Rect::from_min_size(Pos2::ZERO, vec2(ROOM, 1600.0));
                let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
                let mut output = ctx.run_ui(input, |ui| width = app.inspector(ui).x);
                output.textures_delta.clear();
            }
            assert!(width <= ROOM + 0.5, "{what}: {width} points wide");
        };
        for language in [Language::English, Language::German, Language::French] {
            app.s.language = language;
            crate::lang::choose(language);
            // Values with long names, on both channels.
            for c in &mut app.s.settings.ch {
                (c.probe, c.volts_per_div, c.offset_div) = (1000.0, 0.1, -3.99);
            }
            app.s.settings.trigger.level = -123.456;
            app.s.settings.hpos = 1.0;
            for kind in [TrigKind::Edge, TrigKind::Pulse, TrigKind::Slope, TrigKind::Video] {
                app.s.settings.trigger.kind = kind;
                app.s.settings.trigger.second.kind = kind;
                for (soft, alternate) in [(false, false), (false, true), (true, false), (true, true)] {
                    (app.trigger_soft, app.s.settings.trigger.alternate) = (soft, alternate);
                    widest(&mut app, &format!("{language:?} {kind:?} soft {soft} alternate {alternate}"));
                }
            }
            (app.trigger_soft, app.s.settings.trigger.alternate) = (false, false);
            for filter in Filter::ALL {
                (app.s.settings.ch[0].filter, app.s.settings.ch[0].low_pass) = (filter, 12_345.0);
                (app.s.settings.ch[0].upper, app.s.settings.ch[1].on) = (1.2345e6, false);
                app.s.settings.acquire = Acquire::HighRes;
                app.s.settings.average = 128;
                {
                    widest(&mut app, &format!("{language:?} {filter:?}"));
                }
            }
            app.s.settings.ch[1].on = true;
            app.trigger_soft = true;
            app.soft_on = true;
            for kind in Kind::ALL {
                app.s.soft.kind = kind;
                (app.s.soft.pattern, app.s.soft.lasts) = ([Want::High; 2], Lasts::Longer);
                (app.s.soft.low, app.s.soft.high) = (-123.456, 123.456);
                app.s.soft.zones.clear();
                app.add_trigger_zone([-9.999e-3, 9.999e-3], [-123.456, 123.456]);
                widest(&mut app, &format!("{language:?} {kind:?}"));
            }
            app.s.soft.kind = Kind::Protocol;
            for protocol in Protocol::ALL {
                app.s.protocol = protocol;
                widest(&mut app, &format!("{language:?} {protocol:?}"));
            }
            app.s.protocol = Protocol::Uart;
            app.soft_on = false;
        }
        // The cards folded.
        for language in [Language::English, Language::German, Language::French] {
            app.s.language = language;
            crate::lang::choose(language);
            app.s.panel.channels_folded = true;
            widest(&mut app, &format!("{language:?} folded channels"));
            (app.s.panel.timebase_folded, app.s.panel.trigger_folded) = (true, true);
            for kind in [TrigKind::Edge, TrigKind::Pulse, TrigKind::Slope, TrigKind::Video] {
                app.s.settings.trigger.kind = kind;
                widest(&mut app, &format!("{language:?} folded {kind:?}"));
            }
            app.s.settings.trigger.kind = TrigKind::Edge;
            (app.s.panel.timebase_folded, app.s.panel.trigger_folded) = (false, false);
            app.s.panel.channels_folded = false;
        }
        crate::lang::choose(Language::English);
        app.close();
    }

    /// The panel needs no scrolling in a window of 1360 by 820, which leaves it some
    /// 770 points under the top bar.
    #[test]
    fn the_panel_fits_the_window() {
        use crate::lang::Language;
        const ROOM: egui::Vec2 = vec2(320.0, 770.0);
        let ctx = egui::Context::default();
        let mut s = Saved::default();
        s.settings.source = SourcePref::Demo;
        let mut app = OscApp::build(&ctx, s, None);
        draw_until(&mut app, &ctx, "a capture", |a| a.frame.is_some());
        for language in [Language::English, Language::German, Language::French] {
            app.s.language = language;
            crate::lang::choose(language);
            for kind in [TrigKind::Edge, TrigKind::Pulse, TrigKind::Slope] {
                app.s.settings.trigger.kind = kind;
                let mut height = 0.0;
                for _ in 0..3 {
                    let screen = Rect::from_min_size(Pos2::ZERO, ROOM);
                    let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
                    let mut output = ctx.run_ui(input, |ui| height = app.inspector(ui).y);
                    output.textures_delta.clear();
                }
                assert!(height <= ROOM.y, "{language:?} {kind:?}: {height} points high");
            }
        }
        crate::lang::choose(Language::English);
        app.close();
    }

    /// The arrow under either channel folds both cards, and unfolds them.
    #[test]
    fn a_channel_cards_arrow_folds_both_of_them() {
        let ctx = egui::Context::default();
        let mut s = Saved::default();
        s.settings.source = SourcePref::Demo;
        let mut app = OscApp::build(&ctx, s, None);
        draw_until(&mut app, &ctx, "a capture", |a| a.frame.is_some());
        let mut ui = Clicker::new(ctx);
        ui.frame(&mut app, Vec::new());
        ui.frame(&mut app, Vec::new());
        assert!(!ui.at("Probe").is_empty());
        ui.click_nth(&mut app, "Show less of the channels", 1);
        ui.frame(&mut app, Vec::new());
        assert!(app.s.panel.channels_folded);
        assert!(ui.at("Probe").is_empty());
        assert_eq!(ui.at("AC").len(), 2);
        ui.click_nth(&mut app, "Show more of the channels", 0);
        assert!(!app.s.panel.channels_folded);
        app.close();
    }

    /// The tabs of the Trigger card set the scope's trigger; the software one leaves
    /// it as it was.
    #[test]
    fn the_trigger_tabs_set_the_trigger() {
        use controls::TriggerTab;
        let ctx = egui::Context::default();
        let mut s = Saved::default();
        s.settings.source = SourcePref::Demo;
        let mut app = OscApp::build(&ctx, s, None);
        app.s.settings.trigger.external = true;
        app.choose_trigger_tab(TriggerTab::Alternate);
        assert!(app.st().trigger.alternate && !app.st().trigger.external);
        let before = app.st().trigger;
        app.choose_trigger_tab(TriggerTab::Software);
        assert_eq!(app.trigger_tab(), TriggerTab::Software);
        assert_eq!(app.st().trigger, before);
        app.choose_trigger_tab(TriggerTab::Regular);
        assert!(!app.st().trigger.alternate);
        assert_eq!(app.trigger_tab(), TriggerTab::Regular);
        // Alternate set from outside (a setup, a remote command) shows its tab.
        app.s.settings.trigger.alternate = true;
        assert_eq!(app.trigger_tab(), TriggerTab::Alternate);
        app.close();
    }

    /// The window as a screen reader sees it, to click its controls by their words.
    struct Clicker {
        ctx: egui::Context,
        /// The words of everything on screen and where it is.
        seen: Vec<(String, Rect)>,
    }

    impl Clicker {
        fn new(ctx: egui::Context) -> Self {
            ctx.enable_accesskit();
            Clicker { ctx, seen: Vec::new() }
        }

        fn frame(&mut self, app: &mut OscApp, events: Vec<egui::Event>) {
            let screen = Rect::from_min_size(Pos2::ZERO, vec2(1360.0, 1200.0));
            let input = egui::RawInput { screen_rect: Some(screen), events, ..Default::default() };
            let mut output = self.ctx.run_ui(input, |ui| app.draw(ui));
            output.textures_delta.clear();
            if let Some(tree) = output.platform_output.accesskit_update {
                self.seen = tree
                    .nodes
                    .iter()
                    .filter_map(|(_, node)| {
                        let words = node.label().filter(|l| !l.is_empty()).or_else(|| node.value())?.to_string();
                        let b = node.bounds()?;
                        let rect = Rect::from_min_max(pos2(b.x0 as f32, b.y0 as f32), pos2(b.x1 as f32, b.y1 as f32));
                        Some((words, rect))
                    })
                    .collect();
            }
        }

        fn at(&self, words: &str) -> Vec<Rect> {
            let mut found: Vec<Rect> = self.seen.iter().filter(|s| s.0 == words).map(|s| s.1).collect();
            found.sort_by(|a, b| (a.top(), a.left()).partial_cmp(&(b.top(), b.left())).unwrap());
            found
        }

        /// Click the `n`th thing from the top that says `words`.
        fn click_nth(&mut self, app: &mut OscApp, words: &str, n: usize) {
            let found = self.at(words);
            let Some(rect) = found.get(n) else {
                panic!("no {words:?} number {n} among {:?}", self.seen.iter().map(|s| &s.0).collect::<Vec<_>>())
            };
            self.click_at(app, rect.center());
        }

        fn click_at(&mut self, app: &mut OscApp, at: Pos2) {
            let button = |pressed| egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            };
            self.frame(app, vec![egui::Event::PointerMoved(at), button(true), button(false)]);
            for _ in 0..3 {
                self.frame(app, Vec::new());
            }
        }

        /// Click the lowest in the inspector that says `words`.
        fn click_lowest(&mut self, app: &mut OscApp, words: &str) {
            let n = self.at(words).iter().rposition(|r| r.center().x > 1000.0);
            self.click_nth(app, words, n.unwrap_or(0));
        }

        /// Click the one in the inspector, right of the screen.
        fn click(&mut self, app: &mut OscApp, words: &str) {
            let n = self.at(words).iter().position(|r| r.center().x > 1000.0);
            self.click_nth(app, words, n.unwrap_or(0));
        }
    }

    /// What a scope has not got is greyed, or not there at all; and one that is too slow
    /// for it has auto range switched off.
    #[test]
    fn controls_go_by_what_the_scope_has() {
        use ownoscope_instruments::mock_scpi::server;
        let options = server::Options { delay: std::time::Duration::from_millis(80), ..Default::default() };
        let mock = server::MockScpiScope::start(options).unwrap();
        let ctx = egui::Context::default();
        let mut s = Saved::default();
        s.settings.source = SourcePref::parse(&format!("scpi:tcp:127.0.0.1:{}", mock.tcp)).unwrap();
        (s.parts.inspector, s.auto_range) = (true, [true, true, false, false]);
        let mut app = OscApp::build(&ctx, s, None);
        draw_until(&mut app, &ctx, "a capture", |a| a.frame.is_some());
        let mut ui = Clicker::new(ctx.clone());
        for _ in 0..3 {
            ui.frame(&mut app, Vec::new());
        }
        // The mock has pulses, an external input called just that, and no more.
        for word in ["GND", "Slope", "Video", "Alternate", "Pulse", "Ext"] {
            ui.click_lowest(&mut app, word);
        }
        let st = *app.st();
        assert_eq!((st.ch[0].coupling, st.ch[1].coupling), (Coupling::DC, Coupling::DC));
        assert_eq!((st.trigger.kind, st.trigger.alternate, st.trigger.external), (TrigKind::Pulse, false, true));
        assert!(ui.at("Ext/Multi").is_empty());
        ui.click_nth(&mut app, "More settings", 2);
        assert!(!ui.at("Holdoff").is_empty() && ui.at("Multi port").is_empty());
        ui.click_nth(&mut app, "Timebase", 0);
        ui.click_nth(&mut app, "Tools\u{e136}", 0);
        assert!(!ui.at("Self-test").is_empty() && ui.at("Calibration").is_empty());
        draw_until(&mut app, &ctx, "auto range off", |a| a.s.auto_range == [false; MAX_CHANNELS]);
        assert!(app.message.as_ref().is_some_and(|m| m.contains("captures a second")), "{:?}", app.message);
        app.close();
    }

    #[test]
    fn the_windows_of_cursors_and_decoding_stay_open_until_closed() {
        let ctx = egui::Context::default();
        let mut s = Saved::default();
        s.settings.source = SourcePref::Demo;
        let mut app = OscApp::build(&ctx, s, None);
        let mut ui = Clicker::new(ctx);
        for _ in 0..4 {
            ui.frame(&mut app, Vec::new());
        }
        ui.click_nth(&mut app, "Math & cursors", 0);
        ui.click_nth(&mut app, "Serial decode", 0);
        assert!(app.show_math && app.show_decode);
        assert!(!ui.at("Math trace").is_empty() && !ui.at("Decode").is_empty());
        // A click on the graph away from them closes neither.
        ui.click_at(&mut app, pos2(900.0, 400.0));
        assert!(app.show_math && app.show_decode);
        ui.click_nth(&mut app, "Close", 0);
        ui.click_nth(&mut app, "Close", 0);
        assert!(!app.show_math && !app.show_decode);
        app.close();
    }

    /// With Decode switched off the button must still lead to the decoder's settings.
    #[test]
    fn decode_settings_opens_them_and_switches_decode_on() {
        let ctx = egui::Context::default();
        let mut s = Saved::default();
        s.settings.source = SourcePref::Demo;
        s.parts.inspector = true;
        let mut app = OscApp::build(&ctx, s, None);
        app.choose_trigger_tab(controls::TriggerTab::Software);
        app.soft_on = true;
        app.s.soft.kind = crate::softtrig::Kind::Protocol;
        let mut ui = Clicker::new(ctx);
        for _ in 0..4 {
            ui.frame(&mut app, Vec::new());
        }
        assert!(!app.s.decode_on && !app.show_decode);
        ui.click(&mut app, "Decode settings");
        assert!(app.s.decode_on && app.show_decode);
        assert!(!ui.at("Show logic trace").is_empty());
        app.close();
    }

    #[test]
    fn the_arrow_on_its_edge_hides_and_shows_the_panel() {
        let ctx = egui::Context::default();
        let mut s = Saved::default();
        s.settings.source = SourcePref::Demo;
        let mut app = OscApp::build(&ctx, s, None);
        let mut ui = Clicker::new(ctx);
        for _ in 0..4 {
            ui.frame(&mut app, Vec::new());
        }
        ui.click_nth(&mut app, "Hide the settings panel", 0);
        assert!(!app.s.parts.inspector);
        assert!(ui.at("Timebase").is_empty());
        ui.click_nth(&mut app, "Show the settings panel", 0);
        assert!(app.s.parts.inspector);
        assert!(!ui.at("Timebase").is_empty());
        app.close();
    }

    #[test]
    fn the_screens_settings_open_from_its_corner() {
        let ctx = egui::Context::default();
        let mut s = Saved { cursor_mode: CursorMode::Time, ..Saved::default() };
        s.settings.source = SourcePref::Demo;
        let mut app = OscApp::build(&ctx, s, None);
        let mut ui = Clicker::new(ctx);
        for _ in 0..4 {
            ui.frame(&mut app, Vec::new());
        }
        assert!(ui.at("Persistence").is_empty());
        let button = ui.at("Screen settings")[0];
        // A drag from the button takes hold of nothing on the screen.
        let before = (app.s.settings.hpos, app.s.zoom, app.s.cursor_t);
        let held = |at: Pos2, pressed| {
            let button = egui::PointerButton::Primary;
            vec![
                egui::Event::PointerMoved(at),
                egui::Event::PointerButton { pos: at, button, pressed, modifiers: Default::default() },
            ]
        };
        let to = button.center() + vec2(300.0, 200.0);
        ui.frame(&mut app, held(button.center(), true));
        ui.frame(&mut app, vec![egui::Event::PointerMoved(button.center() + vec2(100.0, 60.0))]);
        ui.frame(&mut app, vec![egui::Event::PointerMoved(to)]);
        assert!(app.drag.is_none());
        ui.frame(&mut app, held(to, false));
        assert_eq!((app.s.settings.hpos, app.s.zoom, app.s.cursor_t), before);

        ui.click_at(&mut app, button.center());
        assert!(!ui.at("Persistence").is_empty());
        // Four choices no longer fit side by side: the list opens first.
        ui.click_nth(&mut app, "Sin(x)/x", 0);
        ui.click_nth(&mut app, "Dots", 0);
        assert_eq!(app.s.traces, display::TraceStyle::Dots);
        // Settings alone has the switch for a dark screen in a light window.
        assert!(ui.at("Keep the scope screen dark when light").is_empty());
        // The button closes it again.
        ui.click_at(&mut app, button.center());
        assert!(ui.at("Persistence").is_empty());
        app.close();
    }

    /// The scrollback is set from its corner icon, also while there is no strip: with
    /// nothing kept, and from the Tools menu while it is hidden.
    #[test]
    fn the_scrollbacks_settings_open_from_the_strip_and_the_tools_menu() {
        let ctx = egui::Context::default();
        let mut s = Saved::default();
        s.settings.source = SourcePref::Demo;
        s.keep_captures = false;
        let mut app = OscApp::build(&ctx, s, None);
        let mut ui = Clicker::new(ctx);
        let settle = |ui: &mut Clicker, app: &mut OscApp| {
            for _ in 0..4 {
                ui.frame(app, Vec::new());
            }
        };
        settle(&mut ui, &mut app);
        assert!(!ui.at("Scrollback off").is_empty());
        let icon = ui.at("Scrollback settings")[0].center();
        ui.click_at(&mut app, icon);
        ui.click_nth(&mut app, "Captures only", 0);
        assert!(app.s.keep_captures && !app.s.scrollback);
        ui.click_at(&mut app, icon);
        app.s.parts.strip = false;
        settle(&mut ui, &mut app);
        assert!(ui.at("Scrollback settings").is_empty());
        // The menu's button has an arrow after its name.
        let tools = ui.seen.iter().find(|s| s.0.starts_with("Tools")).map(|s| s.1).unwrap();
        ui.click_at(&mut app, tools.center());
        ui.click_nth(&mut app, "Scrollback settings", 0);
        settle(&mut ui, &mut app);
        assert!(app.s.parts.strip);
        assert!(!ui.at("Everything").is_empty(), "its popup is open");
        app.close();
    }

    /// One look for the panels under the top bar: the graphs and the scrollback's strip
    /// have the same left and right edges, and all but the scope's screen close with
    /// an × in their corner.
    #[test]
    fn the_panels_line_up_and_close_from_their_corners() {
        let ctx = egui::Context::default();
        let mut s = Saved { fft: true, zoom: true, ..Saved::default() };
        s.settings.source = SourcePref::Demo;
        let mut app = OscApp::build(&ctx, s, None);
        let mut ui = Clicker::new(ctx);
        draw_until(&mut app, &ui.ctx.clone(), "a capture", |a| a.frame.is_some());
        settle(&mut ui, &mut app);

        // The icon of each graph is as far from the left as the others.
        let icons = ["Screen settings", "Zoom settings", "Spectrum settings"].map(|w| ui.at(w)[0]);
        assert!(icons.iter().all(|i| (i.left() - icons[0].left()).abs() < 0.1), "{icons:?}");
        // Every × is in one column on the graphs, and one on the cards.
        let at = |ui: &Clicker, name: &str| ui.at(&format!("Close the {name}"))[0];
        let graphs = [at(&ui, "zoom window"), at(&ui, "spectrum")];
        assert!((graphs[0].right() - graphs[1].right()).abs() < 0.1, "{graphs:?}");

        for name in ["zoom window", "spectrum", "measurements", "scrollback"] {
            let close = at(&ui, name);
            ui.click_at(&mut app, close.center());
            settle(&mut ui, &mut app);
        }
        assert!(!app.s.zoom && !app.s.fft && !app.s.parts.measurements && !app.s.parts.strip);
        assert!(ui.at("Scrollback settings").is_empty() && ui.at("Measurement settings").is_empty());
        app.close();
    }

    /// The readout at the pointer is switched in the screen's popup, not in the
    /// settings.
    #[test]
    fn the_pointer_readout_is_switched_in_the_screens_popup() {
        let ctx = egui::Context::default();
        let mut s = Saved::default();
        s.settings.source = SourcePref::Demo;
        let mut app = OscApp::build(&ctx, s, None);
        let mut ui = Clicker::new(ctx);
        (app.show_settings, app.prefs_section) = (true, theme::Section::Appearance);
        settle(&mut ui, &mut app);
        assert!(!ui.at("Tool icons").is_empty() && ui.at("Readout at the pointer").is_empty());
        app.show_settings = false;
        app.open_popup = Some(corner::Corner::Screen);
        settle(&mut ui, &mut app);
        ui.click_nth(&mut app, "Readout at the pointer", 0);
        assert!(!app.s.parts.pointer);
        app.close();
    }

    /// The settings' tab of the rail: entries come off it, go back on it, move with
    /// the arrows and by dragging, and the first rail comes back.
    #[test]
    fn the_rail_is_put_together_in_the_settings() {
        let ctx = egui::Context::default();
        let mut s = Saved { rail: ["spectrum", "xy", "zoom"].map(String::from).to_vec(), ..Saved::default() };
        s.settings.source = SourcePref::Demo;
        let mut app = OscApp::build(&ctx, s, None);
        let mut ui = Clicker::new(ctx);
        (app.show_settings, app.appearance_tab) = (true, theme::AppearanceTab::Rail);
        settle(&mut ui, &mut app);
        ui.click_nth(&mut app, "Remove", 0);
        assert_eq!(app.s.rail, ["xy", "zoom"]);
        ui.click_nth(&mut app, "Add Separator", 0);
        ui.click_nth(&mut app, "Add Spectrum (FFT)", 0);
        assert_eq!(app.s.rail, ["xy", "zoom", "-", "spectrum"]);
        ui.click_nth(&mut app, "Move up", 3);
        assert_eq!(app.s.rail, ["xy", "zoom", "spectrum", "-"]);
        // The rows of the list, not the rail's own tiles, are right of the rail.
        let row = |ui: &Clicker, words: &str| ui.at(words).into_iter().find(|r| r.center().x > 100.0).unwrap();
        let (from, to) = (row(&ui, "XY plot").center(), row(&ui, "Separator").center() + vec2(0.0, 6.0));
        drag_over(&mut ui, &mut app, from, to);
        settle(&mut ui, &mut app);
        assert_eq!(app.s.rail, ["zoom", "spectrum", "-", "xy"]);
        ui.click_nth(&mut app, "Standard rail", 0);
        assert_eq!(app.s.rail, shortcuts::standard_rail());
        app.close();
    }

    /// A button held down at one place, moved over the others and let go.
    fn drag_over(ui: &mut Clicker, app: &mut OscApp, from: Pos2, to: Pos2) {
        let held = |at: Pos2, pressed| {
            let button = egui::PointerButton::Primary;
            vec![
                egui::Event::PointerMoved(at),
                egui::Event::PointerButton { pos: at, button, pressed, modifiers: Default::default() },
            ]
        };
        ui.frame(app, held(from, true));
        ui.frame(app, vec![egui::Event::PointerMoved(from.lerp(to, 0.4))]);
        ui.frame(app, vec![egui::Event::PointerMoved(to)]);
        assert!(app.drag.is_none() || app.drag == Some(Drag::Spectrum(0.0)) && from != to);
        ui.frame(app, held(to, false));
    }

    fn settle(ui: &mut Clicker, app: &mut OscApp) {
        for _ in 0..4 {
            ui.frame(app, Vec::new());
        }
    }

    /// A box of text is dragged elsewhere without moving the cursor under it, and a
    /// double click puts it back; the scope screen's cursors also move in the zoom
    /// window.
    #[test]
    fn boxes_of_text_move_and_cursors_move_in_the_zoom_window_too() {
        let ctx = egui::Context::default();
        let mut s = Saved { zoom: true, cursor_mode: CursorMode::Time, ..Saved::default() };
        s.settings.source = SourcePref::Demo;
        let mut app = OscApp::build(&ctx, s, None);
        let mut ui = Clicker::new(ctx);
        draw_until(&mut app, &ui.ctx.clone(), "a capture", |a| a.frame.is_some());
        settle(&mut ui, &mut app);
        let find = |ui: &Clicker, start: &str| ui.seen.iter().find(|s| s.0.starts_with(start)).map(|s| s.1).unwrap();

        // A time cursor under the box of the cursors' figures.
        let home = find(&ui, "ΔT ");
        let st = *app.st();
        app.s.cursor_t = [st.t_left(), st.t_right()];
        let cursors = app.s.cursor_t;
        let to = home.center() - vec2(200.0, 100.0);
        drag_over(&mut ui, &mut app, home.center(), to);
        settle(&mut ui, &mut app);
        assert!(app.s.text_at.get("screen/cursor-t").is_some());
        assert_eq!((app.s.cursor_t, app.s.zoom), (cursors, true));
        let moved = find(&ui, "ΔT ");
        assert!((moved.center() - to).length() < 2.0, "{moved:?} {to:?}");

        // Far enough apart in time not to be a third click.
        for _ in 0..40 {
            ui.frame(&mut app, Vec::new());
        }
        ui.click_at(&mut app, moved.center());
        ui.click_at(&mut app, moved.center());
        settle(&mut ui, &mut app);
        assert_eq!(app.s.text_at.get("screen/cursor-t"), None);
        assert_eq!(find(&ui, "ΔT "), home);

        // The first cursor, taken in the zoom window.
        let (from, until) = app.zoom_range();
        app.s.cursor_t = [(from + until) / 2.0, until + 1.0];
        settle(&mut ui, &mut app);
        let title = find(&ui, "ZOOM ");
        let icon = find(&ui, "Zoom settings");
        // The grid starts left of the icon and ends right of the ×.
        let close = find(&ui, "Close the zoom window");
        let middle = (icon.left() - 28.0 + close.right() + 8.0) / 2.0;
        let at = pos2(middle, title.bottom() + 60.0);
        let to = at + vec2(100.0, 0.0);
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        ui.frame(&mut app, vec![egui::Event::PointerMoved(at), button(at, true)]);
        ui.frame(&mut app, vec![egui::Event::PointerMoved(to)]);
        assert_eq!(app.drag, Some(Drag::CursorT(0)));
        ui.frame(&mut app, vec![button(to, false)]);
        assert_eq!(app.drag, None);
        assert!(app.s.cursor_t[0] > (from + until) / 2.0, "{:?}", app.s.cursor_t);
        assert_eq!(app.zoom_range(), (from, until), "the window was not moved along");
        app.close();
    }

    #[test]
    fn the_spectrum_and_the_zoom_window_are_set_from_their_corners() {
        let ctx = egui::Context::default();
        let mut s = Saved { fft: true, zoom: true, fft_span: 3, ..Saved::default() };
        s.settings.source = SourcePref::Demo;
        let mut app = OscApp::build(&ctx, s, None);
        let mut ui = Clicker::new(ctx);
        draw_until(&mut app, &ui.ctx.clone(), "a capture", |a| a.frame.is_some());
        settle(&mut ui, &mut app);

        // A click or a drag on an icon leaves what is under it alone.
        let spectrum = ui.at("Spectrum settings")[0].center();
        let zoom = ui.at("Zoom settings")[0].center();
        app.s.fft_from = 1000.0;
        let before = (app.s.fft_from, app.s.fft_marker, app.zoomed());
        for icon in [spectrum, zoom] {
            drag_over(&mut ui, &mut app, icon, icon + vec2(200.0, 0.0));
        }
        assert_eq!((app.s.fft_from, app.s.fft_marker, app.zoomed()), before);

        assert!(ui.at("Linear").is_empty());
        ui.click_at(&mut app, spectrum);
        assert_eq!(app.s.fft_marker, None);
        ui.click_nth(&mut app, "Linear", 0);
        assert!(app.s.fft_linear);
        ui.click_nth(&mut app, "CH2", ui.at("CH2").iter().position(|r| r.center().x < 600.0).unwrap_or(0));
        ui.click_nth(&mut app, "Peak", 0);
        assert!(app.s.fft_marker.is_some(), "the marker");
        ui.click_nth(&mut app, "Δ", 0);
        assert_eq!(app.s.fft_reference, app.s.fft_marker);
        ui.click_nth(&mut app, "Δ", 0);
        assert_eq!(app.s.fft_reference, None);
        // The held spectrum starts again with another channel, wherever it is chosen.
        app.s.fft_mode = spectrum::TraceMode::PeakHold;
        draw_until(&mut app, &ui.ctx.clone(), "some held", |a| a.spectrum_hold.count >= 3);
        app.s.settings.running = false;
        settle(&mut ui, &mut app);
        app.s.fft_source = 1 - app.s.fft_source;
        settle(&mut ui, &mut app);
        assert!(app.spectrum_hold.count <= 1, "{}", app.spectrum_hold.count);
        app.s.settings.running = true;
        ui.click_nth(&mut app, "Phase of each frequency", 0);
        assert!(app.s.fft_phase);
        // The view closing takes the popup with it.
        app.s.fft = false;
        settle(&mut ui, &mut app);
        app.s.fft = true;
        settle(&mut ui, &mut app);
        assert!(ui.at("Linear").is_empty());

        let zoom = ui.at("Zoom settings")[0].center();
        (app.s.zoom_height, app.s.zoom_middle) = (4.0, 1.0);
        ui.click_at(&mut app, zoom);
        ui.click_nth(&mut app, "Whole height", 0);
        assert_eq!((app.s.zoom_height, app.s.zoom_middle), (1.0, 0.0));
        ui.click_at(&mut app, zoom);
        assert!(ui.at("Whole height").is_empty());
        app.close();
    }

    #[test]
    fn the_xy_view_and_the_references_are_set_from_their_corners() {
        let ctx = egui::Context::default();
        let mut s = Saved::default();
        s.settings.source = SourcePref::Demo;
        let mut app = OscApp::build(&ctx, s, None);
        let mut ui = Clicker::new(ctx);
        draw_until(&mut app, &ui.ctx.clone(), "a capture", |a| a.frame.is_some());
        settle(&mut ui, &mut app);

        let icon = ui.at("Reference traces")[0].center();
        drag_over(&mut ui, &mut app, icon, icon + vec2(300.0, 200.0));
        assert!(!app.s.zoom);
        ui.click_at(&mut app, icon);
        ui.click_nth(&mut app, "Keep screen", 0);
        assert_eq!(app.references.len(), 1);
        // Typing a name leaves the popup open.
        ui.click_nth(&mut app, "Ref 1", 0);
        ui.frame(&mut app, vec![egui::Event::Text(" old".into())]);
        settle(&mut ui, &mut app);
        assert!(app.references[0].name.contains("old"), "{}", app.references[0].name);
        assert!(!ui.at("Keep screen").is_empty());
        ui.click_at(&mut app, icon);
        assert!(ui.at("Keep screen").is_empty());

        app.s.xy = true;
        settle(&mut ui, &mut app);
        let icon = ui.at("XY settings")[0].center();
        ui.click_at(&mut app, icon);
        ui.click_nth(&mut app, "Phosphor screen", 0);
        assert!(app.s.xy_phosphor);
        assert!(!ui.at("Afterglow").is_empty());
        // Its traces are its own: the screen's stay.
        ui.click_nth(&mut app, "Dots", 0);
        assert!(app.xy_look().samples_only);
        assert_eq!(app.s.traces, display::TraceStyle::Sinc);
        app.close();
    }

    /// No popup of settings is wider than it is meant to be, in any language.
    #[test]
    fn nothing_widens_the_popups() {
        use crate::lang::Language;
        let ctx = egui::Context::default();
        let mut s = Saved::default();
        s.settings.source = SourcePref::Demo;
        let mut app = OscApp::build(&ctx, s, None);
        draw_until(&mut app, &ctx, "a capture", |a| a.frame.is_some());
        let frame = app.frame.clone().unwrap();
        for _ in 0..references::MAX {
            app.add_reference(Some("a rather long name of a reference".into()), frame.clone());
        }
        // Everything that can be filled out.
        (app.s.fft_span, app.s.fft_ref, app.s.fft_marker) = (3, Some(-123.0), Some(12_345.0));
        (app.s.fft_mode, app.s.fft_channel.on, app.s.fft_cursors) = (spectrum::TraceMode::PeakHold, true, true);
        (app.s.zoom_height, app.s.persist) = (12.5, crate::persistence::Persist::Infinite);
        (app.s.cursor_mode, app.s.math) = (CursorMode::Volts, MathOp::Formula(app.s.formula));
        app.s.decode_on = true;
        for language in Language::ALL {
            app.s.language = language;
            crate::lang::choose(language);
            for protocol in Protocol::ALL {
                app.s.protocol = protocol;
                let mut width = 0.0;
                for _ in 0..3 {
                    let screen = Rect::from_min_size(Pos2::ZERO, vec2(600.0, 2000.0));
                    let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
                    let mut output = ctx.run_ui(input, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(corner::WIDTH);
                            app.corner_body(ui, corner::Corner::Decode);
                            width = ui.min_rect().width();
                        });
                    });
                    output.textures_delta.clear();
                }
                assert!(width <= corner::WIDTH + 0.5, "{language:?} {protocol:?}: {width} points wide");
            }
            for which in corner::Corner::ALL {
                for on in [false, true] {
                    (app.s.dpo, app.s.xy_phosphor, app.s.fft_linear) = (on, on, on);
                    app.spectrogram.within = on;
                    // Bode's popup with the most rows: a sweep, a second level among them.
                    app.s.bode.source = if on { bode_window::Source::Sweep } else { bode_window::Source::Captures };
                    app.s.bode.sine = on;
                    app.s.bode.bands = vec![crate::stimulus::Band { from: 1000.0, level: 1.0 }];
                    let mut width = 0.0;
                    for _ in 0..3 {
                        let screen = Rect::from_min_size(Pos2::ZERO, vec2(600.0, 2000.0));
                        let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
                        let mut output = ctx.run_ui(input, |ui| {
                            ui.vertical(|ui| {
                                ui.set_width(corner::WIDTH);
                                app.corner_body(ui, which);
                                width = ui.min_rect().width();
                            });
                        });
                        output.textures_delta.clear();
                    }
                    assert!(width <= corner::WIDTH + 0.5, "{language:?} {which:?} {on}: {width} points wide");
                }
            }
        }
        crate::lang::choose(Language::English);
        app.close();
    }

    /// Every source, type, mode and edge of the Trigger card by clicking them, its
    /// three tabs, and the menus with their drop-downs.
    #[test]
    fn the_trigger_card_and_the_menus_work_by_clicking() {
        let ctx = egui::Context::default();
        let mut s = Saved::default();
        s.settings.source = SourcePref::Demo;
        let mut app = OscApp::build(&ctx, s, None);
        let mut ui = Clicker::new(ctx);
        for _ in 0..4 {
            ui.frame(&mut app, Vec::new());
        }
        let sources = ["CH1", "CH2", "Ext/Multi"];
        let modes = [("Auto", TrigMode::Auto), ("Normal", TrigMode::Normal), ("Single", TrigMode::Single)];
        let edges = [("↑ Rising", Slope::Rising), ("↓ Falling", Slope::Falling)];
        for (i, source) in sources.iter().enumerate() {
            // The cards' titles say CH1 too: the segment is the lowest.
            ui.click_lowest(&mut app, source);
            let t = app.st().trigger;
            assert_eq!((t.external, t.source), (i == 2, if i == 2 { t.source } else { i }), "{source}");
            for (word, mode) in modes {
                // "Auto" is also on the channel cards; "Single" in the top bar.
                ui.click_lowest(&mut app, word);
                assert_eq!(app.st().trigger.mode, mode, "{source} {word}");
                for (word, edge) in edges {
                    ui.click(&mut app, word);
                    assert_eq!(app.st().trigger.slope, edge, "{source} {mode:?} {word}");
                }
            }
        }
        ui.click_lowest(&mut app, "CH1");
        // The types are in the pane, over the edges.
        for (word, kind) in [
            ("Pulse", TrigKind::Pulse),
            ("Slope", TrigKind::Slope),
            ("Video", TrigKind::Video),
            ("Edge", TrigKind::Edge),
        ] {
            ui.click_lowest(&mut app, word);
            assert_eq!(app.st().trigger.kind, kind, "{word}");
        }
        // Behind the dots, the lowest of the three: the rest. A click beside it closes it.
        ui.click_nth(&mut app, "More settings", 2);
        assert!(!ui.at("Keep on the signal").is_empty());
        ui.click_nth(&mut app, "Timebase", 0);
        assert!(ui.at("Keep on the signal").is_empty());

        ui.click(&mut app, "Alternate");
        assert!(app.st().trigger.alternate);
        // Two columns: CH1's choices left of CH2's. The type is a drop-down.
        let side_by_side = |ui: &Clicker, word: &str, c: usize| {
            let mut found = ui.at(word);
            found.retain(|r| r.center().x > 1000.0);
            found.sort_by(|a, b| a.left().total_cmp(&b.left()));
            found[c * found.len() / 2].center()
        };
        for c in 0..2 {
            for (word, kind) in [("Pulse", TrigKind::Pulse), ("Slope", TrigKind::Slope), ("Edge", TrigKind::Edge)] {
                let now = app.st().triggering_on(c).trigger.kind;
                let shown = match now {
                    TrigKind::Pulse => "Pulse",
                    TrigKind::Slope => "Slope",
                    _ => "Edge",
                };
                // The drop-down is the first of its word in its column.
                let mut found = ui.at(shown);
                found.retain(|r| r.center().x > 1000.0);
                found.sort_by(|a, b| (a.top(), a.left()).partial_cmp(&(b.top(), b.left())).unwrap());
                let middle = side_by_side(&ui, "Holdoff", 1).x - 20.0;
                found.retain(|r| (r.center().x > middle) == (c == 1));
                let before = ui.at(word);
                ui.click_at(&mut app, found[0].center());
                // The entry of the open list: the word that was not there before.
                let entry = ui.at(word).into_iter().find(|r| !before.contains(r)).expect("the list is open");
                ui.click_at(&mut app, entry.center());
                assert_eq!(app.st().triggering_on(c).trigger.kind, kind, "CH{} {word}", c + 1);
            }
            for (word, edge) in [("↓ Falling", Slope::Falling), ("↑ Rising", Slope::Rising)] {
                let at = side_by_side(&ui, word, c);
                ui.click_at(&mut app, at);
                assert_eq!(app.st().triggering_on(c).trigger.slope, edge, "CH{} {word}", c + 1);
            }
        }
        ui.click(&mut app, "Software");
        assert!(app.st().trigger.alternate, "the scope's trigger is left as it was");
        assert!(!ui.at("Look for").is_empty());
        ui.click(&mut app, "Regular");
        assert!(!app.st().trigger.alternate);

        // A channel's menu holds the rare settings; the filter is on the card.
        let filters = ui.at("Filter").len();
        assert!(filters >= 2);
        assert!(ui.at("Correction").is_empty());
        ui.click_nth(&mut app, "More settings", 0);
        assert!(!ui.at("Correction").is_empty());
        assert_eq!(ui.at("Filter").len(), filters, "the menu has no filter of its own");
        app.close();
    }

    #[test]
    fn the_software_trigger_keeps_only_what_matches() {
        use crate::softtrig::Kind;
        let ctx = egui::Context::default();
        let mut s = Saved::default();
        s.settings.source = SourcePref::Demo;
        let mut app = OscApp::build(&ctx, s, None);
        draw_until(&mut app, &ctx, "a capture", |a| a.frame.is_some());
        app.trigger_soft = true;
        // The demo signal has no runt between these: nothing is kept.
        (app.s.soft.kind, app.s.soft.low, app.s.soft.high) = (Kind::Runt, 50.0, 60.0);
        app.soft_on = true;
        draw_until(&mut app, &ctx, "captures looked at", |a| a.core().soft_trigger().read().looked > 5);
        assert_eq!(app.core().soft_trigger().read().kept, 0);
        let shown = app.frame.as_ref().unwrap().seq;
        // Its edges pass through a band around 1.5 V: every capture is kept.
        (app.s.soft.kind, app.s.soft.low, app.s.soft.high) = (Kind::Window, 1.0, 2.0);
        draw_until(&mut app, &ctx, "captures kept", |a| a.frame.as_ref().is_some_and(|f| f.seq > shown + 20));
        assert!(!app.soft_spans().is_empty());
        // Every kind draws.
        for kind in Kind::ALL {
            app.s.soft.kind = kind;
            let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
            output.textures_delta.clear();
        }
        (app.s.soft.kind, app.s.soft.low, app.s.soft.high) = (Kind::Window, 1.0, 2.0);
        // The demo signal's serial line says "O" now and then.
        (app.s.soft.kind, app.s.soft.value) = (Kind::Protocol, 0x1FF);
        for protocol in Protocol::ALL {
            app.s.protocol = protocol;
            let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
            output.textures_delta.clear();
        }
        app.s.protocol = Protocol::Uart;
        // A zone drawn above the signal: staying clear of it keeps everything.
        app.s.soft.kind = Kind::Zone;
        app.zone_pass = false;
        app.add_trigger_zone([1e-3, 0.0], [60.0, 50.0]);
        assert_eq!(app.s.soft.zones[0].area.time, [0.0, 1e-3]);
        let shown = app.frame.as_ref().unwrap().seq;
        draw_until(&mut app, &ctx, "captures clear of the zone", |a| {
            a.frame.as_ref().is_some_and(|f| f.seq > shown + 20)
        });
        (app.s.soft.kind, app.s.soft.low, app.s.soft.high) = (Kind::Window, 1.0, 2.0);
        // Single stops on a match.
        app.single();
        draw_until(&mut app, &ctx, "the single shot", |a| !a.st().running);
        assert!(!app.soft_spans().is_empty());
        app.soft_on = false;
        app.toggle_run();
        draw_until(&mut app, &ctx, "the trigger off", |a| a.core().soft_trigger().read().condition.is_none());
        app.close();
    }

    #[test]
    fn ranges_and_level_follow_the_running_signal() {
        let ctx = egui::Context::default();
        let mut s = Saved::default();
        s.settings.source = SourcePref::Demo;
        // CH1 far too coarse, and the level above the signal.
        s.settings.ch[0].volts_per_div = 5.0;
        s.settings.trigger.level = 20.0;
        (s.auto_range, s.auto_level) = ([true, false, false, false], true);
        let mut app = OscApp::build(&ctx, s, None);
        draw_until(&mut app, &ctx, "a finer range and a level on the signal", |a| {
            a.st().ch[0].volts_per_div < 5.0 && a.st().trigger.level < 5.0
        });
        assert_eq!(app.st().range(1), Settings::default().range(1));
        app.close();
    }

    /// What was set for one scope becomes the nearest another has, without that counting
    /// as a change by hand, and a file's view stays what the file says.
    #[test]
    fn another_scope_brings_its_own_lists() {
        use ownoscope_instruments::mock_scpi::{self, server};
        let mock = server::MockScpiScope::start(server::Options::default()).unwrap();
        let ctx = egui::Context::default();
        let mut s = Saved::default();
        s.settings.source = SourcePref::parse(&format!("scpi:tcp:127.0.0.1:{}", mock.tcp)).unwrap();
        s.settings.time_per_div = 5.0;
        (s.settings.ch[0].volts_per_div, s.settings.ch[0].coupling) = (0.005, Coupling::GND);
        (s.settings.trigger.kind, s.settings.acquire) = (TrigKind::Slope, Acquire::Peak);
        s.auto_range = [true, false, false, false];
        let mut app = OscApp::build(&ctx, s, None);
        draw_until(&mut app, &ctx, "a capture", |a| a.frame.is_some());
        let st = *app.st();
        assert_eq!(st.limits.volts(), mock_scpi::capabilities().volts_per_div);
        assert_eq!((st.time_per_div, st.ch[0].coupling), (0.1, Coupling::DC));
        assert_eq!((st.trigger.kind, st.acquire), (TrigKind::Edge, Acquire::Sample));
        assert_eq!(app.core().settings().tdiv(), 0.1);
        assert!(app.s.auto_range[0]);
        // A capture of another scope, at what this one has not got.
        let mut f = (**app.frame.as_ref().unwrap()).clone();
        f.settings = Settings { time_per_div: 20.0, ..f.settings };
        let capture = export::from_csv(&export::to_csv(&f, &f.settings), st).unwrap();
        app.show_capture(capture, std::path::Path::new("other.csv"));
        for _ in 0..3 {
            ctx.run_ui(Default::default(), |ui| app.draw(ui)).textures_delta.clear();
        }
        assert_eq!((app.st().tdiv(), app.core().settings().tdiv()), (20.0, 20.0));
        app.toggle_run();
        assert_eq!(app.st().tdiv(), 0.1);
        app.close();
    }

    #[test]
    fn a_range_or_level_set_by_hand_stops_following_it() {
        let ctx = egui::Context::default();
        let mut s = Saved::default();
        s.settings.source = SourcePref::Demo;
        (s.auto_range, s.auto_level) = ([true, true, false, false], true);
        let mut app = OscApp::build(&ctx, s, None);
        draw_until(&mut app, &ctx, "a capture", |a| a.frame.is_some());
        app.s.settings.step_volts(0, 1);
        app.give_way();
        assert_eq!((app.s.auto_range, app.s.auto_level), ([false, true, false, false], true));
        app.s.settings.ch[1].offset_div += 0.5;
        app.s.settings.trigger.level += 0.3;
        app.give_way();
        assert_eq!((app.s.auto_range, app.s.auto_level), ([false, false, false, false], false));
        // Auto set takes all of them over.
        (app.s.auto_range, app.s.auto_level) = ([true, true, false, false], true);
        app.auto_set();
        assert_eq!((app.s.auto_range, app.s.auto_level), ([false, false, false, false], false));
        app.close();
    }

    #[test]
    fn remote_control_sets_the_window_and_a_setup_cannot_open_it() {
        use std::io::{BufRead, Write};
        let ctx = egui::Context::default();
        let mut s = Saved::default();
        s.settings.source = SourcePref::Demo;
        // A port nothing else has.
        let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        s.remote = remote::RemoteSetup { on: true, network: false, port: free };
        let text = serde_json::to_string(&s).unwrap();
        let mut app = OscApp::build(&ctx, s, None);
        app.show_settings = true;
        draw_until(&mut app, &ctx, "the port open", |a| matches!(a.server, Some((_, Ok(_)))));
        let mut client = std::net::TcpStream::connect(("127.0.0.1", free)).unwrap();
        client.write_all(b":TIM:SCAL 2ms;:SINGle\n").unwrap();
        draw_until(&mut app, &ctx, "the single shot", |a| !a.st().running && a.st().tdiv() == 2e-3);
        client.write_all(b":RUN;:TRIG:MODE AUTO;:TIM:SCAL?\n").unwrap();
        let mut answer = String::new();
        std::io::BufReader::new(&client).read_line(&mut answer).unwrap();
        assert_eq!(answer, "2e-3\n");
        draw_until(&mut app, &ctx, "running again", |a| a.st().running);
        app.s.remote.on = false;
        draw_until(&mut app, &ctx, "the port closed", |a| a.server.is_none());
        app.close();
        let path = std::env::temp_dir().join(format!("ownoscope-remote-{}.json", std::process::id()));
        std::fs::write(&path, text).unwrap();
        assert!(!Saved::read(&path).unwrap().remote.on);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn the_self_test_window_runs_reports_and_cancels() {
        let ctx = egui::Context::default();
        let mut s = Saved::default();
        s.settings.source = SourcePref::Demo;
        let mut app = OscApp::build(&ctx, s, None);
        draw_until(&mut app, &ctx, "a capture", |a| a.frame.is_some());
        let before = *app.st();
        app.selftest.open = true;
        app.start_selftest();
        draw_until(&mut app, &ctx, "the second range", |a| a.st().ch[0].volts_per_div == 0.01);
        app.selftest.open = false;
        draw_until(&mut app, &ctx, "cancelled", |a| a.selftest.running.is_none());
        assert_eq!(*app.st(), before);
        app.selftest.open = true;
        app.start_selftest();
        draw_until(&mut app, &ctx, "a report", |a| a.selftest.report.is_some());
        assert_eq!(*app.st(), before);
        // Drawn with the report.
        draw_until(&mut app, &ctx, "drawn", |_| true);
        app.close();
    }

    #[test]
    fn the_spectrum_holds_marks_and_rates_the_signal() {
        use spectrum::TraceMode;
        let s = Saved {
            fft: true,
            fft_mode: TraceMode::PeakHold,
            fft_quality: true,
            fft_span: 3,
            // 2 ms/div, for several periods in the record.
            settings: Settings { time_per_div: 2e-3, ..Settings::default() },
            ..Saved::default()
        };
        let mut app = draw(s, [1360.0, 820.0]);
        assert!(app.spectrum_hold.count >= 2, "{}", app.spectrum_hold.count);
        app.move_marker(0);
        let first = app.s.fft_marker.unwrap();
        assert!((first - 1000.0).abs() < 20.0, "{first}");
        // A square wave: the next peak up is the third harmonic.
        app.move_marker(1);
        assert!((app.s.fft_marker.unwrap() - 3000.0).abs() < 30.0);
        app.move_marker(-1);
        assert!((app.s.fft_marker.unwrap() - first).abs() < 1.0);
        app.s.fft_reference = Some(first);
        app.move_marker(1);
        // Stepping goes past the peaks the list holds.
        app.s.settings.running = false;
        for _ in 0..30 {
            app.move_marker(1);
        }
        let far = app.s.fft_marker.unwrap();
        assert!(far > 55_000.0, "{far}");
        // Without a marker, every button starts at the strongest.
        for to in [-1, 0, 1] {
            app.s.fft_marker = None;
            app.move_marker(to);
            assert!((app.s.fft_marker.unwrap() - first).abs() < 20.0);
        }
        let text = app.quality_text().unwrap();
        assert!(text.contains("THD") && text.contains("8-bit"), "{text}");
        let ctx = egui::Context::default();
        for (linear, from, size) in [(false, 2000.0, [1360.0, 820.0]), (true, 1e12, [900.0, 560.0])] {
            (app.s.fft_linear, app.s.fft_from, app.show_components) = (linear, from, true);
            for _ in 0..2 {
                let input = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size.into())),
                    ..Default::default()
                };
                let mut output = ctx.run_ui(input, |ui| app.draw(ui));
                output.textures_delta.clear();
            }
        }
        // A marker out of view brings the view with it.
        app.s.fft_from = 0.0;
        app.s.fft_marker = None;
        app.s.fft_span = views::SPANS.len() - 1;
        app.move_marker(0);
        app.close();
    }

    #[test]
    fn channel_names_show_and_are_saved_with_captures() {
        let mut app = draw(Saved { statistics: true, ..Saved::default() }, [1360.0, 820.0]);
        let before = app.stats.n;
        app.s.settings.running = false;
        app.s.settings.ch[0].name = Name::new("Clock");
        app.rescale_frame();
        // The capture on screen takes the name, and keeps its statistics.
        assert_eq!(app.stats.n, before);
        let f = app.frame.clone().unwrap();
        assert!(
            app.pointer_lines(3e-4, 1.5, &panes::Pane::whole(Rect::NOTHING))
                .iter()
                .any(|l| l.0.starts_with("CH1 Clock here"))
        );
        let text = export::to_csv(&f, app.st());
        // The column names stay as they are, for other programs.
        assert!(text.lines().nth(1).unwrap().starts_with("time_s,ch1_V"));
        let back = export::from_csv(&text, Settings::default()).unwrap();
        assert_eq!(back.view.ch[0].name.as_str(), "Clock");
        app.close();
    }

    #[test]
    fn messages_are_drawn_listed_and_replace_nothing() {
        for read_as in crate::decode::stack::ReadAs::ALL {
            let mut setup = Saved { decode_on: true, ..Default::default() };
            setup.uart.read_as(read_as);
            for list_bytes in [false, true] {
                let mut app = draw(Saved { list_bytes, ..setup.clone() }, [1360.0, 820.0]);
                app.show_decoded = true;
                let ctx = egui::Context::default();
                let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
                output.textures_delta.clear();
                app.close();
            }
        }
        let mut uart = UartSettings::default();
        uart.read_as(crate::decode::stack::ReadAs::Midi);
        assert_eq!((uart.baud, uart.character_bits()), (31_250, 10));
    }

    #[test]
    fn an_encoder_gives_its_count_in_the_status_line() {
        let mut setup = Saved { decode_on: true, protocol: Protocol::Quadrature, ..Saved::default() };
        setup.quadrature.per_turn = 100;
        let app = draw(setup, [1360.0, 820.0]);
        // The demo's two square waves are no encoder, but they have edges.
        let texts = app.decoded_text();
        assert!(
            texts.iter().any(|t| t.contains("forward") || t.contains("reverse") || t.contains("missed")),
            "{texts:?}"
        );
    }

    #[test]
    fn packet_protocols_draw_list_and_say_why_nothing_was_read() {
        let mut s = Saved { decode_on: true, ..Saved::default() };
        // 2 ms/div: several periods of the demo's square wave.
        s.settings.time_per_div = 2e-3;
        for protocol in Protocol::ALL.into_iter().skip(3) {
            s.protocol = protocol;
            let mut app = draw(s.clone(), [900.0, 560.0]);
            app.show_decoded = true;
            let ctx = egui::Context::default();
            let mut output = ctx.run_ui(Default::default(), |ui| app.draw(ui));
            output.textures_delta.clear();
            app.close();
        }
    }

    #[test]
    fn the_pointer_reads_levels_and_distances() {
        let s = Saved { math: MathOp::Add, cursor_mode: CursorMode::Time, cursor_t: [1e-4, 5e-4], ..Saved::default() };
        let mut app = draw(s, [1360.0, 820.0]);
        // The numbers are padded to hold their width: compared without that.
        let text = |app: &OscApp| {
            let words = |l: String| l.split_whitespace().collect::<Vec<_>>().join(" ");
            app.pointer_lines(3e-4, 1.5, &panes::Pane::whole(Rect::NOTHING))
                .into_iter()
                .map(|l| words(l.0))
                .collect::<Vec<_>>()
        };
        let widths = |t: f64, div: f64| -> Vec<usize> {
            app.pointer_lines(t, div, &panes::Pane::whole(Rect::NOTHING)).iter().map(|l| l.0.chars().count()).collect()
        };
        assert_eq!(widths(3e-4, 1.5), widths(-9e-4, -0.5000001));
        assert_eq!(widths(3e-4, 1.5), widths(0.0, 0.0));
        let lines = text(&app);
        assert_eq!(lines[0], "t 300.0 µs");
        assert_eq!(lines[1], "from T1 +200.0 µs T2 -200.0 µs");
        // CH1 has its zero half a division up, at 1 V/div; the demo is at 5 V here or at 0 V.
        assert!(lines[2].starts_with("CH1 here 1.000 V signal "), "{}", lines[2]);
        assert!(lines[3].starts_with("CH2 here 5.000 V signal "), "{}", lines[3]);
        assert!(lines[4].starts_with("Math here 1.500 V signal "), "{}", lines[4]);
        app.s.cursor_mode = CursorMode::Volts;
        app.s.cursor_v = [0.0, 3.0];
        app.s.settings.ch[1].on = false;
        let lines = text(&app);
        assert_eq!(lines.last().unwrap(), "from V1 +1.000 V V2 -2.000 V");
        assert!(!lines.iter().any(|l| l.starts_with("CH2")));
    }

    #[test]
    fn the_side_panel_border_is_found() {
        let ctx = egui::Context::default();
        let mut s = Saved::default();
        s.settings.source = SourcePref::Demo;
        let mut app = OscApp::build(&ctx, s, None);
        let size = vec2(1200.0, 700.0);
        let mut icon = egui::CursorIcon::Default;
        let found = (0..250).any(|step| {
            let at = pos2(size.x - 280.0 - step as f32 * 2.0, 350.0);
            let mut hovered = false;
            for _ in 0..2 {
                let input = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                    events: vec![egui::Event::PointerMoved(at)],
                    ..Default::default()
                };
                let mut output = ctx.run_ui(input, |ui| app.draw(ui));
                output.textures_delta.clear();
                icon = output.platform_output.cursor_icon;
                let id = ctx.data(|d| d.get_temp::<egui::Id>(egui::Id::unique("side handle")));
                hovered = id.and_then(|id| ctx.read_response(id)).is_some_and(|r| r.hovered());
            }
            hovered
        });
        assert!(found, "no handle at the side panel's border, pointer {icon:?}");
        app.close();
    }

    #[test]
    fn the_borders_between_the_graphs_drag() {
        let ctx = egui::Context::default();
        let mut s = Saved { zoom: true, fft: true, ..Saved::default() };
        s.settings.source = SourcePref::Demo;
        let mut app = OscApp::build(&ctx, s, None);
        draw_until(&mut app, &ctx, "a capture", |a| a.frame.is_some());
        app.s.settings.running = false;
        let mut mouse = Mouse { ctx, time: 0.0, at: Pos2::ZERO, views: true, icon: Default::default() };
        mouse.move_to(&mut app, pos2(500.0, 100.0));
        // Down the middle until the pointer says it has hold of a border.
        let mut borders: Vec<f32> = Vec::new();
        let mut y = 100.0;
        while y < Mouse::SIZE.y {
            mouse.move_to(&mut app, pos2(500.0, y));
            mouse.pass(&mut app, Vec::new());
            if mouse.icon == egui::CursorIcon::ResizeVertical && borders.last().is_none_or(|last| y - last > 20.0) {
                borders.push(y);
            }
            y += 2.0;
        }
        assert_eq!(borders.len(), 2, "{borders:?}");
        // The upper one dragged up: a lower screen and a higher zoom window.
        let drag = |app: &mut OscApp, mouse: &mut Mouse, from: f32, by: f32| {
            mouse.move_to(app, pos2(500.0, from + 2.0));
            mouse.button(app, true);
            for step in 1..=4 {
                mouse.move_to(app, pos2(500.0, from + 2.0 + by * step as f32 / 4.0));
            }
            mouse.button(app, false);
        };
        let cursors = (app.s.cursor_t, app.s.settings.trigger.level);
        drag(&mut app, &mut mouse, borders[0], -40.0);
        let w = app.s.graph_heights.expect("heights of the user's own");
        assert!(w[0] < w[1] * 0.46 / 0.27, "{w:?}");
        // The lower one: the spectrum gives way to the zoom window.
        drag(&mut app, &mut mouse, borders[1], 20.0);
        let lower = app.s.graph_heights.unwrap();
        assert!(lower[1] > w[1] && lower[2] < w[2] && lower[0] == w[0], "{w:?} {lower:?}");
        assert_eq!((app.s.cursor_t, app.s.settings.trigger.level), cursors);
        // A double click brings the usual heights back.
        let at = pos2(500.0, borders[1] + 22.0);
        mouse.move_to(&mut app, at);
        for _ in 0..2 {
            mouse.button(&mut app, true);
            mouse.button(&mut app, false);
        }
        assert_eq!(app.s.graph_heights, None);
        app.close();
    }

    /// Pointer input on the main screen alone.
    struct Mouse {
        ctx: egui::Context,
        time: f64,
        at: Pos2,
        /// With the views below the screen.
        views: bool,
        /// The pointer's shape after the last pass.
        icon: egui::CursorIcon,
    }

    impl Mouse {
        const SIZE: egui::Vec2 = vec2(1002.0, 402.0);

        fn pass(&mut self, app: &mut OscApp, events: Vec<egui::Event>) {
            self.time += 0.05;
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Self::SIZE)),
                time: Some(self.time),
                events,
                ..Default::default()
            };
            let views = self.views;
            let mut output = self.ctx.run_ui(input, |ui| if views { app.central(ui) } else { app.scope(ui) });
            output.textures_delta.clear();
            self.icon = output.platform_output.cursor_icon;
        }

        fn move_to(&mut self, app: &mut OscApp, at: Pos2) {
            self.at = at;
            self.pass(app, vec![egui::Event::PointerMoved(at)]);
        }

        fn button(&mut self, app: &mut OscApp, pressed: bool) {
            let (pos, button, modifiers) = (self.at, egui::PointerButton::Primary, egui::Modifiers::NONE);
            self.pass(app, vec![egui::Event::PointerButton { pos, button, pressed, modifiers }]);
        }

        fn drag(&mut self, app: &mut OscApp, from: Pos2, to: Pos2) {
            // Long enough since the last release not to count as a double click.
            self.time += 1.0;
            self.move_to(app, from);
            self.button(app, true);
            self.move_to(app, from + (to - from) * 0.5);
            self.move_to(app, to);
            self.button(app, false);
        }

        fn click(&mut self, app: &mut OscApp, at: Pos2) {
            self.time += 1.0;
            self.move_to(app, at);
            self.button(app, true);
            self.button(app, false);
        }

        fn double_click(&mut self, app: &mut OscApp, at: Pos2) {
            self.time += 1.0;
            self.move_to(app, at);
            for pressed in [true, false, true, false] {
                self.button(app, pressed);
            }
        }
    }

    #[test]
    fn a_split_screen_draws_with_everything_on_it() {
        use panes::{MathPane, Split};
        for (split, math_pane, math) in [
            (Split::Stacked, MathPane::Own, MathOp::Add),
            (Split::SideBySide, MathPane::Ch2, MathOp::Sub),
            (Split::Stacked, MathPane::Ch1, MathOp::Off),
        ] {
            for dpo in [false, true] {
                let mut s = Saved {
                    split,
                    math_pane,
                    math,
                    dpo,
                    persist: Persist::Recent,
                    graded: true,
                    zoom: true,
                    decode_on: true,
                    cursor_mode: CursorMode::Volts,
                    cursor_ch: 1,
                    ..Saved::default()
                };
                s.settings.ch[0].offset_div = 0.0;
                let mut app = draw(s, [1360.0, 820.0]);
                let panes = app.panes(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 400.0)));
                assert_eq!(panes.len(), 2 + usize::from(math != MathOp::Off && math_pane == MathPane::Own));
                app.close();
            }
        }
    }

    #[test]
    fn markers_of_a_split_screen_are_dragged_in_their_own_pane() {
        let ctx = egui::Context::default();
        let mut s = Saved { split: panes::Split::Stacked, cursor_mode: CursorMode::Volts, ..Saved::default() };
        s.settings.source = SourcePref::Demo;
        (s.cursor_ch, s.cursor_v) = (1, [1.0, -1.0]);
        for c in &mut s.settings.ch {
            c.offset_div = 0.0;
        }
        let mut app = OscApp::build(&ctx, s, None);
        let mut mouse = Mouse { ctx, time: 0.0, at: Pos2::ZERO, views: false, icon: Default::default() };
        mouse.pass(&mut app, Vec::new());
        // Two panes of 198 points, 4 apart; 24.75 points a division.
        let div = 198.0 / 8.0;
        let (upper, lower) = (1.0 + 99.0, 1.0 + 202.0 + 99.0);

        // CH2's zero marker, two divisions up within its pane.
        mouse.drag(&mut app, pos2(6.0, lower), pos2(6.0, lower - 2.0 * div));
        assert!((app.st().ch[1].offset_div - 2.0).abs() < 0.05, "{}", app.st().ch[1].offset_div);
        assert_eq!(app.st().ch[0].offset_div, 0.0);

        // The trigger level of CH1 is at the right of the upper pane only.
        let cs = app.st().ch[0];
        let at = |volts: f64| upper - (volts / cs.vdiv()) as f32 * div;
        let level = app.st().trigger.level;
        mouse.drag(&mut app, pos2(1000.0, at(level)), pos2(1000.0, at(level) - div));
        assert!((app.st().trigger.level - level - cs.vdiv()).abs() < 0.05 * cs.vdiv());

        // A voltage cursor of CH2 is in the lower pane, measured on its scale.
        let cs = app.st().ch[1];
        let at = |volts: f64| lower - (volts / cs.vdiv() + cs.offset_div) as f32 * div;
        let to = at(1.0) + div;
        mouse.drag(&mut app, pos2(500.0, at(1.0)), pos2(500.0, to));
        assert!((app.s.cursor_v[0] - (1.0 - cs.vdiv())).abs() < 0.05 * cs.vdiv(), "{:?}", app.s.cursor_v);

        // An area in one pane zooms to the divisions of that pane.
        mouse.drag(&mut app, pos2(600.0, lower), pos2(800.0, lower + 2.0 * div));
        assert!(app.s.zoom);
        assert!((app.s.zoom_height - 4.0).abs() < 0.1 && (app.s.zoom_middle + 1.0).abs() < 0.1);
        app.close();
    }

    #[test]
    fn dragging_over_an_area_zooms_into_it_and_a_double_click_goes_back() {
        let ctx = egui::Context::default();
        let mut s = Saved { cursor_mode: CursorMode::Time, cursor_t: [0.0, 1e-3], ..Saved::default() };
        s.settings.source = SourcePref::Demo;
        let mut app = OscApp::build(&ctx, s, None);
        let mut mouse = Mouse { ctx, time: 0.0, at: Pos2::ZERO, views: false, icon: Default::default() };
        mouse.pass(&mut app, Vec::new());
        // The plot is 1000 by 400 points: 100 per time division, 50 per volts division.
        let at = |x: f32, y: f32| pos2(1.0 + x, 1.0 + y);
        // 200 us/div with the trigger 15 % in.
        let t = |x: f64| -3e-4 + x * 2e-6;
        let near = |a: f64, b: f64| (a - b).abs() < 1e-6;

        // Too small to mean anything.
        mouse.drag(&mut app, at(600.0, 100.0), at(607.0, 200.0));
        assert!(!app.s.zoom);

        mouse.drag(&mut app, at(600.0, 100.0), at(800.0, 200.0));
        assert!(app.s.zoom);
        let (a, b) = app.zoom_range();
        assert!(near(a, t(600.0)) && near(b, t(800.0)), "{a} {b}");
        // Two of the eight divisions, from 2 above the centre to the centre.
        assert!((app.s.zoom_height - 4.0).abs() < 0.05 && (app.s.zoom_middle - 1.0).abs() < 0.05);
        let first = app.zoomed();

        // Inside the shaded part the zoom window moves; its size stays.
        mouse.drag(&mut app, at(700.0, 150.0), at(650.0, 200.0));
        let (a, b) = app.zoom_range();
        assert!(near(a, t(550.0)) && near(b, t(750.0)), "{a} {b}");
        assert!(app.s.zoom_height == first.height && app.s.zoom_middle.abs() < 0.05);
        assert_eq!(app.zoom_back.len(), 1);

        // A flat drag elsewhere zooms in time only.
        mouse.drag(&mut app, at(300.0, 300.0), at(200.0, 310.0));
        let (a, b) = app.zoom_range();
        assert!(near(a, t(200.0)) && near(b, t(300.0)), "{a} {b}");
        assert_eq!((app.s.zoom_height, app.s.zoom_middle), (1.0, 0.0));

        // Cursors and markers drag as before. T2 is at 1 ms.
        let before = app.zoomed();
        mouse.drag(&mut app, at(650.0, 350.0), at(900.0, 250.0));
        assert!((app.s.cursor_t[1] - t(900.0)).abs() < 3e-6, "{:?}", app.s.cursor_t);
        let level = app.st().trigger.level;
        mouse.drag(&mut app, at(999.0, 100.0), at(999.0, 60.0));
        assert!(app.st().trigger.level != level);
        assert_eq!(app.zoomed(), before);
        // Dragged past the bottom it stops five divisions below the centre. CH1's
        // zero is half a division up, at 1 V/div.
        mouse.drag(&mut app, at(999.0, 60.0), at(999.0, 700.0));
        assert!((app.st().trigger.level - -5.5).abs() < 0.03, "{}", app.st().trigger.level);

        mouse.double_click(&mut app, at(500.0, 200.0));
        assert!(app.s.zoom && app.s.zoom_height == first.height);
        mouse.double_click(&mut app, at(500.0, 200.0));
        assert!(!app.s.zoom);
        // Nothing left to go back from.
        mouse.double_click(&mut app, at(500.0, 200.0));
        assert!(!app.s.zoom && app.zoom_back.is_empty());
        app.close();
    }

    #[test]
    fn every_view_closes_with_its_own_button() {
        let ctx = egui::Context::default();
        let mut s = Saved { zoom: true, fft: true, ..Saved::default() };
        s.settings.source = SourcePref::Demo;
        let mut app = OscApp::build(&ctx, s, None);
        let mut mouse = Mouse { ctx, time: 0.0, at: Pos2::ZERO, views: true, icon: Default::default() };
        mouse.pass(&mut app, Vec::new());
        // In a window 402 points high the screen takes 184 and each view 104, with 5
        // between them. With one view left the screen takes 233.
        let corner = |top: f32| pos2(Mouse::SIZE.x - 18.0, top + 24.0);
        mouse.click(&mut app, corner(189.0));
        assert!(!app.s.zoom && app.s.fft);
        mouse.click(&mut app, corner(238.0));
        assert!(!app.s.fft);
        app.s.xy = true;
        mouse.pass(&mut app, Vec::new());
        mouse.click(&mut app, corner(0.0));
        assert!(!app.s.xy);
        app.close();
    }

    #[test]
    fn an_old_zoom_factor_is_carried_over() {
        let mut s: Saved = serde_json::from_str(r#"{"zoom": true, "zoom_idx": 4}"#).unwrap();
        s.tidy();
        assert_eq!(s.zoom_factor, 50.0);
        assert!(!serde_json::to_string(&s).unwrap().contains("zoom_idx"));
        let mut s: Saved = serde_json::from_str(r#"{"zoom_factor": 0.0, "zoom_height": 1e9}"#).unwrap();
        s.tidy();
        assert_eq!((s.zoom_factor, s.zoom_height), (1.0, views::MAX_HEIGHT));
    }

    #[test]
    fn partial_setup_files_get_defaults() {
        let s: Saved = serde_json::from_str(r#"{"settings": {"tdiv_idx": 3, "ch": [{"vdiv_idx": 2}, {}]}}"#).unwrap();
        // An old file's place in the shorter list, converted.
        let mut s = s;
        s.tidy();
        assert_eq!(s.settings.tdiv(), 200e-9);
        assert_eq!(s.settings.ch[0].volts_per_div, 0.02);
        assert_eq!(s.metrics, Metric::defaults());
    }

    /// The settings kept between runs are stored in another format than setup files.
    #[test]
    fn kept_settings_come_back() {
        #[derive(Default)]
        struct Store(std::collections::HashMap<String, String>);
        impl eframe::Storage for Store {
            fn get_string(&self, key: &str) -> Option<String> {
                self.0.get(key).cloned()
            }
            fn set_string(&mut self, key: &str, value: String) {
                self.0.insert(key.into(), value);
            }
            fn remove_string(&mut self, key: &str) {
                self.0.remove(key);
            }
            fn flush(&mut self) {}
        }
        let mut store = Store::default();
        let s = Saved {
            persist: Persist::Seconds(2.0),
            decode_on: true,
            settings: Settings { time_per_div: 10e-9, ..Settings::default() },
            ..Saved::default()
        };
        eframe::set_value(&mut store, "k", &s);
        let mut back: Saved = eframe::get_value(&store, "k").unwrap();
        back.tidy();
        assert!(back.settings == s.settings && back.persist == s.persist && back.decode_on);
        // A typed ratio, and a whole number as earlier versions stored it.
        let whole = store.0["k"].replace("probe:1.0,", "probe:20,");
        assert!(whole.contains("probe:20,"), "{whole}");
        store.0.insert("k".into(), whole);
        assert_eq!(eframe::get_value::<Saved>(&store, "k").unwrap().settings.ch[1].probe, 20.0);
        eframe::set_value(&mut store, "k", &s);
        // As the version before stored them.
        let old = store.0["k"].replace("tdiv:1e-8,", "tdiv_idx:12,").replace("volts_per_div:1.0,", "vdiv_idx:8,");
        assert!(old.contains("tdiv_idx:12") && old.contains("vdiv_idx:8"), "{old}");
        store.0.insert("k".into(), old);
        let mut back: Saved = eframe::get_value(&store, "k").unwrap();
        back.tidy();
        assert_eq!((back.settings.tdiv(), back.settings.ch[0].volts_per_div), (200e-6, 2.0));
    }

    #[test]
    fn setups_survive_a_round_trip() {
        let s = Saved { statistics: true, math: MathOp::Sub, ..Saved::default() };
        let back: Saved = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert!(back.statistics && back.math == MathOp::Sub && back.settings == s.settings);
    }

    #[test]
    fn out_of_range_values_are_pulled_back() {
        let mut s = Settings { time_per_div: f64::NAN, hpos: 7.0, ..Settings::default() };
        s.ch[0].probe = f64::NAN;
        s.ch[0].volts_per_amp = 0.0;
        s.ch[0].on = false;
        s.sanitize();
        assert_eq!((s.tdiv(), s.hpos, s.ch[0].probe), (200e-6, 1.0, 1.0));
        assert_eq!(s.trigger.source, 1);
        assert!(s.ch[0].volts_per_amp > 0.0);
    }
}
