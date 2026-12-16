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
    /// Seconds between one waveform and the next from a scope that needs it.
    fetch_pause: f64,
    /// Points of a record, from a scope that offers a choice.
    record_length: usize,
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
            fetch_pause: 0.5,
            record_length: ownoscope_instruments::sds1104xe::RECORD,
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
        let pause = std::time::Duration::from_secs_f64(self.s.fetch_pause.clamp(0.0, 5.0));
        if self.core().fetch_pause() != pause {
            self.core().send(Command::FetchPause(pause));
        }
        if self.core().record_length() != self.s.record_length {
            self.core().send(Command::RecordLength(self.s.record_length));
        }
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
mod tests;
