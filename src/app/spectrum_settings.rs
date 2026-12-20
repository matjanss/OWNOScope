//! What the popup of the spectrum holds.

use super::bode_window::parse_frequency;
use super::controls::spectrum_sources;
use super::views::{SPANS, spectrum_width, window_choice};
use super::*;
use crate::lang::{fill, tr};

impl OscApp {
    pub(super) fn spectrum_settings(&mut self, ui: &mut Ui) {
        let colours = self.ui_colours();
        let (mut marker, mut centre) = (None, false);
        let rate = self.sample_rate();
        self.spectrum_rows(ui, colours, rate, &mut marker, &mut centre);
        if let Some(to) = marker {
            self.move_marker(to);
        }
        if centre {
            let peak = || self.spectrum().and_then(|(s, _)| s.peak()).map(|p| p.0);
            if let Some(hz) = self.s.fft_marker.or_else(peak) {
                self.s.fft_channel.centre = hz;
            }
        }
        ui.separator();
        self.text_back_row(ui, "spectrum");
    }

    /// The settings of the spectrum. `marker` and `centre` get what is to be done with
    /// the marker and the measured channel.
    fn spectrum_rows(
        &mut self,
        ui: &mut Ui,
        colours: display::Colours,
        rate: f64,
        marker: &mut Option<i32>,
        centre: &mut bool,
    ) {
        use crate::spectrum::{DbUnit, TraceMode};
        let pal = self.ui_pal();
        let channels = super::controls::channel_options(self.st(), colours);
        let s = &mut self.s;
        let words = [
            tr("Source"),
            tr("Window"),
            tr("Scale"),
            tr("Unit"),
            tr("Top of scale"),
            tr("Span"),
            tr("Trace"),
            tr("Starts at"),
        ];
        let column = ui_kit::column(ui, &words);
        let full = rate / 2.0;
        ui_kit::line(ui, pal, column, tr("Source"), |ui| {
            let (options, hints) = spectrum_sources(channels.clone(), colours, s.math, s.fft_source);
            ui_kit::segmented_hints(ui, pal, &mut s.fft_source, &options, &hints);
        });
        ui_kit::line(ui, pal, column, tr("Window"), |ui| window_choice(ui, "fftw", &mut s.fft_window));
        ui_kit::line(ui, pal, column, tr("Scale"), |ui| {
            let scales = [(false, RichText::new(tr("dB"))), (true, RichText::new(tr("Linear")))];
            ui_kit::choose(ui, pal, "fft scale", &mut s.fft_linear, &scales, &["", tr("RMS volts or amps")]);
        });
        if !s.fft_linear {
            ui_kit::line(ui, pal, column, tr("Unit"), |ui| {
                let width = ui.available_width().min(130.0);
                let name = |u: &DbUnit| tr(u.label()).to_string();
                ui_kit::pick(ui, "fftu", width, &mut s.fft_db_unit, &DbUnit::ALL, name)
                    .on_hover_text(tr("dBm assumes a 50 Ω load; dBm and dBu are for voltages"));
            });
            ui_kit::line(ui, pal, column, tr("Top of scale"), |ui| {
                let mut fixed = s.fft_ref.is_some();
                if ui_kit::toggle_row(ui, pal, &mut fixed, tr("Fixed"))
                    .on_hover_text(tr("The reference level"))
                    .changed()
                {
                    s.fft_ref = fixed.then_some(10.0);
                }
                if let Some(level) = &mut s.fft_ref {
                    let drag = egui::DragValue::new(level).speed(1.0).range(-200.0..=200.0);
                    ui_kit::value_box(ui, 64.0, drag.suffix(" dB"));
                }
            });
        }
        // A span is typed, picked from the usual ones or made with the wheel over the spectrum.
        let shown = spectrum_width(s.fft_width, s.fft_span, full);
        ui_kit::line(ui, pal, column, tr("Span"), |ui| {
            let (mut typed, mut picked) = (None, shown);
            ui_kit::type_or_pick(
                ui,
                "fft span",
                ui.available_width().min(130.0),
                &fmt_si(shown, "Hz"),
                |text| typed = parse_frequency(text),
                |ui| {
                    for part in SPANS {
                        ui.selectable_value(&mut picked, full * part, fmt_si(full * part, "Hz"));
                    }
                },
            )
            .on_hover_text(tr(
                "Type a value and press Enter, pick one from the list or turn the wheel over the spectrum",
            ));
            if let Some(hz) = typed.or((picked != shown).then_some(picked)).filter(|hz| hz.is_finite() && *hz > 0.0) {
                s.fft_width = hz.clamp(full * 1e-4, full);
            }
        });
        let width = spectrum_width(s.fft_width, s.fft_span, full);
        if width < full {
            ui_kit::line(ui, pal, column, tr("Starts at"), |ui| {
                let drag = egui::DragValue::new(&mut s.fft_from)
                    .speed(width / 200.0)
                    .range(0.0..=full - width)
                    .custom_formatter(|v, _| fmt_si(v, "Hz"));
                ui_kit::value_box(ui, 90.0, drag).on_hover_text(tr("Or drag the spectrum sideways"));
            });
        }
        ui_kit::line(ui, pal, column, tr("Trace"), |ui| {
            let name = |m: &TraceMode| tr(m.label()).to_string();
            ui_kit::pick(ui, "fftm", ui.available_width().min(130.0), &mut s.fft_mode, &TraceMode::ALL, name);
        });
        if s.fft_mode != TraceMode::Live {
            ui.horizontal(|ui| {
                ui.label(fill(tr("{} captures"), &[&self.spectrum_state.hold.count]));
                if ui.small_button(tr("Reset")).clicked() {
                    self.spectrum_state.hold.clear();
                    self.spectrum_state.held_up_to = 0;
                    self.spectrum_state.cache.forget_held();
                }
            });
        }
        ui.horizontal_wrapped(|ui| {
            ui_kit::name(ui, pal, tr("Marker"));
            for (name, to, hint) in [
                (tr("Peak"), 0, tr("The strongest")),
                (tr("◀ peak"), -1, tr("Next lower")),
                (tr("peak ▶"), 1, tr("Next higher")),
            ] {
                if ui.small_button(name).on_hover_text(hint).clicked() {
                    *marker = Some(to);
                }
            }
            if s.fft_marker.is_some() {
                // Lit while comparing; another click stops it.
                let mut comparing = s.fft_reference.is_some();
                if ui_kit::chip(ui, pal, &mut comparing, "Δ").on_hover_text(tr("Compare with this place")).clicked() {
                    s.fft_reference = s.fft_marker.filter(|_| comparing);
                }
                if ui.small_button(tr("Off")).clicked() {
                    (s.fft_marker, s.fft_reference) = (None, None);
                }
            }
        });
        ui_kit::toggle_row(ui, pal, &mut s.fft_zoom, tr("Finer steps in a narrow span"))
            .on_hover_text(tr("Zoom FFT (chirp-Z): the span is computed at every pixel, so a peak and its level \
             read finely. Two frequencies must still be as far apart as before to show as two"));
        ui_kit::toggle_row(ui, pal, &mut s.fft_channel.on, tr("Channel power and bandwidth")).on_hover_text(tr(
            "Power in a channel and in the one on either side, and the width that holds most of the \
             power on screen",
        ));
        if s.fft_channel.on {
            let ch = &mut s.fft_channel;
            let step = (width / 500.0).max(0.1);
            let column = ui_kit::column(ui, &[tr("Centre"), tr("Width"), tr("Spacing"), tr("Occupied")]);
            for (name, value) in
                [(tr("Centre"), &mut ch.centre), (tr("Width"), &mut ch.width), (tr("Spacing"), &mut ch.spacing)]
            {
                ui_kit::line(ui, pal, column, name, |ui| {
                    let drag = egui::DragValue::new(value).speed(step).range(1e-3..=full);
                    let drag = drag
                        .custom_formatter(|v, _| fmt_si(v, "Hz"))
                        .custom_parser(super::bode_window::parse_frequency);
                    ui_kit::value_box(ui, 90.0, drag);
                });
            }
            ui_kit::line(ui, pal, column, tr("Occupied"), |ui| {
                let drag = egui::DragValue::new(&mut ch.percent).speed(0.1).range(50.0..=99.99);
                ui_kit::value_box(ui, 130.0, drag.suffix(tr(" % of the power")));
            });
            if ui.button(tr("Centre on the marker or peak")).clicked() {
                *centre = true;
            }
        }
        ui_kit::toggle_row(ui, pal, &mut s.fft_phase, tr("Phase of each frequency")).on_hover_text(tr(
            "Below the spectrum, for the capture on screen: 0° is a cosine at its peak at the trigger, \
             a sine rising there reads −90°",
        ));
        let bits = s.settings.limits.bits();
        let db = format!("{:.0}", spectrum::reliable_db(bits));
        ui_kit::toggle_row(ui, pal, &mut s.fft_limit_line, &fill(tr("{}-bit limit line"), &[&bits.to_string()]))
            .on_hover_text(fill(
                tr("{} dB below the strongest: what lies lower may be the converter's own doing"),
                &[&db],
            ));
        ui_kit::toggle_row(ui, pal, &mut s.fft_noise_floor, tr("Noise floor line")).on_hover_text(tr(
            "The level of a frequency that holds only noise in the spectrum shown: the middle of all levels",
        ));
        ui_kit::toggle_row(ui, pal, &mut s.fft_quality, tr("Quality: THD, SNR, SINAD, SFDR, ENOB"))
            .on_hover_text(tr("Of the strongest tone in the capture on screen. Drag its box out of the way; \
                               a double click puts it back"));
        ui_kit::toggle_row(ui, pal, &mut s.fft_log, tr("Logarithmic frequency axis"))
            .on_hover_text(tr("Decades of equal width, from the first frequency above zero"));
        ui.horizontal(|ui| {
            let toggled = ui_kit::toggle_row(ui, pal, &mut s.fft_cursors, tr("Cursors")).changed();
            let from = s.fft_from.min(full - width);
            let span = from + width;
            let [a, b] = s.fft_cursor;
            // Place them where they can be seen.
            let hidden = a == b || a.max(b) > span;
            if s.fft_cursors && (toggled && hidden || ui.button(tr("Put on screen")).clicked()) {
                s.fft_cursor = [from + width * 0.25, from + width * 0.5];
            }
        });
        ui_kit::chip(ui, pal, &mut self.open.components, tr("Frequency list"))
            .on_hover_text(tr("The separate frequencies in the signal and their levels"));
        ui.separator();
        self.tracking_rows(ui);
        ui.label(RichText::new(tr("A slower timebase gives finer frequency steps.")).weak().small());
    }
}
