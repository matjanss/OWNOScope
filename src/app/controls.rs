//! Side panel with the instrument controls.

use super::screen::math_label;
use super::views::window_choice;
use super::views::{SPANS, ZOOMS, factor_text};
use super::*;
use crate::lang::{fill, tr};
use crate::measure::ChanMeas;

/// Put the trigger levels where they usually belong on a signal.
pub(super) fn level_to_signal(t: &mut TriggerSettings, low: f64, high: f64) {
    if t.kind == TrigKind::Slope {
        (t.level, t.level2) = (low + 0.8 * (high - low), low + 0.2 * (high - low));
    } else {
        t.level = (high + low) / 2.0;
    }
}

pub(super) fn multi_label(m: MultiOut) -> &'static str {
    match m {
        MultiOut::Trigger => tr("Trigger out"),
        MultiOut::PassFail => tr("Pass / fail"),
        MultiOut::Level => tr("Level"),
    }
}

/// Type, edge, width, level and holdoff of one channel's trigger, as rows of a grid.
fn condition_rows(
    ui: &mut Ui,
    t: &mut TriggerSettings,
    channel: &ChannelSettings,
    video: bool,
    meas: Option<ChanMeas>,
) {
    ui.label(tr("Type"));
    ui.horizontal(|ui| {
        ui.selectable_value(&mut t.kind, TrigKind::Edge, tr("Edge"));
        ui.selectable_value(&mut t.kind, TrigKind::Pulse, tr("Pulse"))
            .on_hover_text(tr("A pulse of a certain width; triggers at its end"));
        ui.selectable_value(&mut t.kind, TrigKind::Slope, tr("Slope"))
            .on_hover_text(tr("An edge that takes a certain time between two levels; triggers at the second"));
        if video {
            ui.selectable_value(&mut t.kind, TrigKind::Video, tr("Video"))
                .on_hover_text(tr("The sync of an analog video signal on CH1. Not yet tried with one"));
        }
    });
    ui.end_row();
    if t.kind == TrigKind::Video {
        video_rows(ui, t);
        holdoff_row(ui, &mut t.holdoff);
        return;
    }

    let pulse = t.kind == TrigKind::Pulse;
    ui.label(if pulse { tr("Pulse") } else { tr("Edge") });
    ui.horizontal(|ui| {
        let [up, down] = if pulse { [tr("Positive"), tr("Negative")] } else { [tr("↑ Rising"), tr("↓ Falling")] };
        ui.selectable_value(&mut t.slope, Slope::Rising, up);
        ui.selectable_value(&mut t.slope, Slope::Falling, down);
    });
    ui.end_row();

    if t.kind != TrigKind::Edge {
        ui.label(if pulse { tr("Width") } else { tr("Edge time") });
        ui.horizontal(|ui| {
            for (is, hint) in [
                (WidthIs::Longer, tr("Longer than")),
                (WidthIs::Equal, tr("About")),
                (WidthIs::Shorter, tr("Shorter than")),
            ] {
                ui.selectable_value(&mut t.width_is, is, is.symbol()).on_hover_text(hint);
            }
            ui.add(time_value(&mut t.width, WIDTH_RANGE));
        });
        ui.end_row();
    }

    ui.label(tr("Level"));
    ui.horizontal(|ui| {
        let (vd, unit) = (channel.vdiv(), channel.unit());
        fn level<'a>(v: &'a mut f64, vd: f64, unit: &'static str) -> egui::DragValue<'a> {
            egui::DragValue::new(v).speed(vd * 0.02).custom_formatter(move |v, _| fmt_si(v, unit))
        }
        let field = ui.add(level(&mut t.level, vd, unit));
        if let Some(steps) = wheel_steps(ui, field.rect) {
            t.level += steps as f64 * vd * 0.1;
        }
        let slope = t.kind == TrigKind::Slope;
        if slope {
            ui.add(level(&mut t.level2, vd, unit)).on_hover_text(tr("The other level"));
        }
        let (name, hint) =
            if slope { ("20/80 %", tr("20 % and 80 % of the signal")) } else { ("50 %", tr("Middle of the signal")) };
        if ui.small_button(name).on_hover_text(hint).clicked()
            && let Some(m) = meas
        {
            level_to_signal(t, m.vmin, m.vmax);
        }
    });
    ui.end_row();
    holdoff_row(ui, &mut t.holdoff);
}

/// What a video trigger waits for.
fn video_rows(ui: &mut Ui, t: &mut TriggerSettings) {
    ui.label(tr("Standard"));
    ui.horizontal(|ui| {
        for standard in VideoStandard::ALL {
            ui.selectable_value(&mut t.standard, standard, tr(standard.label()));
        }
    });
    ui.end_row();
    ui.label(tr("Sync"));
    ui.horizontal(|ui| {
        egui::ComboBox::from_id_salt("vsync").selected_text(tr(t.sync.label())).show_ui(ui, |ui| {
            for sync in VideoSync::ALL {
                ui.selectable_value(&mut t.sync, sync, tr(sync.label()));
            }
        });
        if t.sync == VideoSync::LineNumber {
            ui.add(egui::DragValue::new(&mut t.line).speed(0.2).range(1..=t.standard.lines()));
        }
    });
    ui.end_row();
}

fn holdoff_row(ui: &mut Ui, holdoff: &mut f64) {
    ui.label(tr("Holdoff"));
    ui.add(time_value(holdoff, HOLDOFF_RANGE))
        .on_hover_text(tr("After a trigger the scope ignores the next for this long: set it longer than a \
         burst to trigger on its first edge. Drag, or type such as 200 us"));
    ui.end_row();
}

/// A time that can be dragged or typed with its unit.
pub(super) fn time_value(seconds: &mut f64, range: std::ops::RangeInclusive<f64>) -> egui::DragValue<'_> {
    let (speed, now) = (*seconds * 0.01, *seconds);
    // A number typed without a unit means the unit now shown.
    let unit = if now < 1e-6 {
        1e-9
    } else if now < 1e-3 {
        1e-6
    } else if now < 1.0 {
        1e-3
    } else {
        1.0
    };
    egui::DragValue::new(seconds)
        .speed(speed)
        .range(range)
        .custom_formatter(|v, _| fmt_si(v, "s"))
        .custom_parser(move |text| parse_time(text, unit))
}

/// Formulas to start from.
pub(super) const FORMULAS: [(&str, &str); 9] = [
    ("Scale and offset", "ch1 * 2 + 0.5"),
    ("Difference", "ch1 - ch2"),
    ("Power", "ch1 * ch2"),
    ("Derivative", "diff(smooth(ch1, 9))"),
    ("Integral", "int(ch1 - mean(ch1))"),
    ("Energy", "int(ch1 * ch2)"),
    ("Logic AND", "ch1 and ch2"),
    ("Logic OR", "ch1 or ch2"),
    ("Logic XOR", "ch1 xor ch2"),
];

/// A cut-off frequency: typed, dragged or picked from the list.
fn cutoff_field(ui: &mut Ui, id: (&str, usize), hz: &mut f64) {
    let name = |hz: f64| if hz > 0.0 { fmt_knob(hz, "Hz") } else { tr("Off").into() };
    ui.horizontal(|ui| {
        let speed = (*hz * 0.01).max(1.0);
        let drag = egui::DragValue::new(hz)
            .speed(speed)
            .range(0.0..=50e6)
            .custom_formatter(|v, _| name(v))
            .custom_parser(bode_window::parse_frequency);
        ui.add(drag);
        egui::ComboBox::from_id_salt(id).width(18.0).selected_text("").show_ui(ui, |ui| {
            for preset in LOW_PASS {
                ui.selectable_value(hz, preset, name(preset));
            }
        });
    });
}

impl OscApp {
    pub(super) fn side_panel(&mut self, ui: &mut Ui) {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for c in 0..2 {
                self.channel_box(ui, c);
            }
            self.horizontal_box(ui);
            self.trigger_box(ui);
            self.delay_box(ui);
            self.math_cursor_box(ui);
            self.views_box(ui);
            self.display_box(ui);
            self.references_box(ui);
            self.decode_box(ui);
            self.history_box(ui);
            ui.horizontal(|ui| {
                ui.toggle_value(&mut self.show_mask, tr("Mask test…"))
                    .on_hover_text(tr("Count the captures that leave limits made from a good one"));
                if self.shared.mask.lock().unwrap().running {
                    ui.label(RichText::new(tr("● testing")).color(self.ui_pal().overload));
                }
                ui.toggle_value(&mut self.show_logger, tr("Logger…"))
                    .on_hover_text(tr("Readings over hours or days, as a chart and a file"));
                if self.logging {
                    ui.label(RichText::new(tr("● logging")).color(self.ui_pal().overload));
                }
                if self.recording() {
                    ui.label(RichText::new(tr("● recording")).color(self.ui_pal().overload));
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.toggle_value(&mut self.show_bode, tr("Bode plot…"))
                    .on_hover_text(tr("Gain and phase of CH2 against CH1 over frequency"));
                ui.toggle_value(&mut self.show_probe, tr("Probe compensation…"))
                    .on_hover_text(tr("Judge a square wave while turning a probe's screw"));
                ui.toggle_value(&mut self.show_spectrogram, tr("Spectrogram…"))
                    .on_hover_text(tr("Spectra over time, as a waterfall picture"));
                ui.toggle_value(&mut self.show_eye, tr("Eye diagram…"))
                    .on_hover_text(tr("Lay the bits of a serial signal over each other"));
                ui.toggle_value(&mut self.show_jitter, tr("Jitter…"))
                    .on_hover_text(tr("How steady a signal's periods and edges are"));
                ui.toggle_value(&mut self.show_counter, tr("Counter…"))
                    .on_hover_text(tr("The frequency to more digits, from the times of many edges"));
                ui.toggle_value(&mut self.show_power, tr("Power…"))
                    .on_hover_text(tr("Ripple, mains harmonics, real and apparent power"));
            });
            self.connection_box(ui);
        });
    }

    pub(super) fn channel_box(&mut self, ui: &mut Ui, c: usize) {
        let colours = self.ui_colours();
        let color = colours.ch(c);
        let on = self.st().ch[c].on;
        let name = self.st().ch[c].name;
        let mut title = fill(tr("Channel {}"), &[&(c + 1)]);
        if !name.is_empty() {
            title.push_str(&format!(" · {}", name.as_str()));
        }
        if !on {
            title.push_str(tr(" — off"));
        }
        // A channel that is off keeps its place, greyed out.
        let color = if on { color } else { ui.visuals().weak_text_color() };
        egui::CollapsingHeader::new(RichText::new(title).color(color).semibold())
            .id_salt(("chbox", c))
            .default_open(true)
            .show(ui, |ui| {
                let before = self.s.settings.ch[c];
                let mut load = false;
                let ch = &mut self.s.settings.ch[c];
                ui.checkbox(&mut ch.on, tr("Channel on")).on_hover_text(tr(
                    "Off: the scope stops sampling this channel and nothing of it is shown or measured",
                ));
                if !ch.on {
                    return;
                }
                egui::Grid::new(("chgrid", c)).num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                    ui.label(tr("Name"));
                    let mut text = ch.name.as_str().to_string();
                    let edit =
                        egui::TextEdit::singleline(&mut text).desired_width(150.0).hint_text(tr("for the screen"));
                    if ui.add(edit).changed() {
                        ch.name = Name::new(&text);
                    }
                    ui.end_row();

                    ui.label(if ch.current { tr("Amps/div") } else { tr("Volts/div") });
                    let knob = ui.horizontal(|ui| {
                        if ui.small_button("−").clicked() && ch.vdiv_idx > 0 {
                            ch.vdiv_idx -= 1;
                        }
                        let (scale, unit) = (ch.scale(), ch.unit());
                        egui::ComboBox::from_id_salt(("vdiv", c))
                            .width(86.0)
                            .selected_text(fmt_knob(VDIV[ch.vdiv_idx] * scale, unit))
                            .show_ui(ui, |ui| {
                                for (i, v) in VDIV.iter().enumerate() {
                                    ui.selectable_value(&mut ch.vdiv_idx, i, fmt_knob(v * scale, unit));
                                }
                            });
                        if ui.small_button("+").clicked() && ch.vdiv_idx + 1 < VDIV.len() {
                            ch.vdiv_idx += 1;
                        }
                    });
                    wheel_index(ui, knob.response.rect, &mut ch.vdiv_idx, VDIV.len());
                    ui.end_row();

                    ui.label("");
                    ui.checkbox(&mut self.s.auto_range[c], tr("Auto range")).on_hover_text(tr(
                        "While running, change volts/div and position when the signal outgrows the screen, leaves it, \
                         or stays much smaller",
                    ));
                    ui.end_row();

                    ui.label(tr("Coupling"));
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut ch.coupling, Coupling::DC, tr("DC"));
                        ui.selectable_value(&mut ch.coupling, Coupling::AC, tr("AC"));
                        ui.selectable_value(&mut ch.coupling, Coupling::GND, tr("GND"));
                    });
                    ui.end_row();

                    ui.label(tr("Invert"));
                    ui.checkbox(&mut ch.invert, "").on_hover_text(tr("Turn the signal upside down"));
                    ui.end_row();

                    ui.label(tr("Correction")).on_hover_text(tr(
                        "Take a probe's or cable's frequency response out of the signal, from a curve the Bode plot \
                         saved or measured",
                    ));
                    ui.horizontal(|ui| match &self.s.correction[c] {
                        Some(curve) => {
                            let (from, to) = curve.range();
                            ui.label(format!("{} to {}", fmt_si(from, "Hz"), fmt_si(to, "Hz")));
                            if ui.small_button(tr("Off")).on_hover_text(tr("Forget the curve")).clicked() {
                                self.s.correction[c] = None;
                            }
                        }
                        None => load = ui.small_button(tr("Load…")).clicked(),
                    });
                    ui.end_row();

                    ui.label(tr("Probe"));
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut ch.probe, 1.0, "×1");
                        ui.selectable_value(&mut ch.probe, 10.0, "×10");
                        let speed = ch.probe * 0.01;
                        ui.add(
                            egui::DragValue::new(&mut ch.probe)
                                .speed(speed)
                                .range(PROBE_RANGE)
                                // Only a typed or dragged value is changed.
                                .clamp_existing_to_range(false)
                                .custom_formatter(|v, _| format!("×{}", (v * 1e4).round() / 1e4))
                                .custom_parser(|text| {
                                    let number = text.trim().trim_start_matches(['×', 'x', 'X']);
                                    number.trim().parse().ok()
                                }),
                        )
                        .on_hover_text(tr("Any ratio: type it or drag"));
                        egui::ComboBox::from_id_salt(("probe", c)).width(30.0).selected_text("").show_ui(ui, |ui| {
                            for p in PROBES {
                                ui.selectable_value(&mut ch.probe, p, format!("×{p}"));
                            }
                        });
                    });
                    ui.end_row();

                    ui.label(tr("Shows"));
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut ch.current, false, tr("Volts"));
                        ui.selectable_value(&mut ch.current, true, tr("Amps"))
                            .on_hover_text(tr("The input measures a shunt resistor or a current probe"));
                    });
                    ui.end_row();

                    if ch.current {
                        ui.label(tr("Sensitivity"));
                        ui.horizontal(|ui| {
                            let name = |v: f64| format!("{}/A", fmt_knob(v, "V"));
                            let speed = ch.volts_per_amp * 0.01;
                            ui.add(
                                egui::DragValue::new(&mut ch.volts_per_amp)
                                    .speed(speed)
                                    .range(SENSITIVITY_RANGE)
                                    .custom_formatter(move |v, _| format!("{} mV/A", (v * 1e9).round() / 1e6))
                                    .custom_parser(|text| {
                                        let number = text.trim().trim_end_matches("mV/A").trim();
                                        number.parse::<f64>().ok().map(|mv| mv / 1000.0)
                                    }),
                            )
                            .on_hover_text(tr(
                                "Current probe: the figure printed on it. Shunt: its resistance, 1 Ω = 1000 mV/A",
                            ));
                            egui::ComboBox::from_id_salt(("sensitivity", c)).width(40.0).selected_text("").show_ui(
                                ui,
                                |ui| {
                                    for v in SENSITIVITIES {
                                        let text = format!("{}  ({} shunt)", name(v), fmt_knob(v, "Ω"));
                                        ui.selectable_value(&mut ch.volts_per_amp, v, text);
                                    }
                                },
                            );
                        });
                        ui.end_row();
                    }

                    ui.label(tr("Filter"));
                    egui::ComboBox::from_id_salt(("filter", c))
                        .width(86.0)
                        .selected_text(tr(ch.filter.label()))
                        .show_ui(ui, |ui| {
                            for f in Filter::ALL {
                                ui.selectable_value(&mut ch.filter, f, tr(f.label()));
                            }
                        })
                        .response
                        .on_hover_text(tr("Software filter, without phase shift: 3 dB down at its cut-off"));
                    ui.end_row();
                    let band = ch.filter.is_band();
                    ui.label(if band { tr("From") } else { tr("Cut-off") });
                    cutoff_field(ui, ("cutoff", c), &mut ch.low_pass);
                    ui.end_row();
                    if band {
                        ui.label(tr("To"));
                        cutoff_field(ui, (tr("upper"), c), &mut ch.upper);
                        ui.end_row();
                    }

                    ui.label(tr("Position"));
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::DragValue::new(&mut ch.offset_div)
                                .speed(0.02)
                                .range(-4.0..=4.0)
                                .suffix(" div")
                                .fixed_decimals(2),
                        );
                        if ui.small_button("0").on_hover_text(tr("Centre the 0 V line")).clicked() {
                            ch.offset_div = 0.0;
                        }
                    });
                    ui.end_row();
                });
                self.follow_scale(c, before);
                if load {
                    self.load_correction(c);
                }
            });
    }

    /// Keep the trigger level, cursors and logic thresholds on the same place of the signal when the
    /// probe ratio or the current display of a channel changes.
    pub(super) fn follow_scale(&mut self, c: usize, before: ChannelSettings) {
        let factor = self.st().ch[c].scale() / before.scale();
        if factor == 1.0 {
            return;
        }
        if self.s.settings.trigger.source != c {
            self.s.settings.trigger.second.level *= factor;
            self.s.settings.trigger.second.level2 *= factor;
        }
        if self.s.settings.trigger.source == c {
            self.s.settings.trigger.level *= factor;
            self.s.settings.trigger.level2 *= factor;
        }
        if self.s.cursor_ch == c {
            self.s.cursor_v = self.s.cursor_v.map(|v| v * factor);
        }
        self.s.logic[c].level *= factor;
        self.s.logic[c].hysteresis *= factor;
    }

    pub(super) fn horizontal_box(&mut self, ui: &mut Ui) {
        let rate = self.sample_rate();
        let roll = self.opened.is_none() && self.st().roll();
        egui::CollapsingHeader::new(RichText::new(tr("Horizontal")).semibold())
            .id_salt("Horizontal")
            .default_open(true)
            .show(ui, |ui| {
                let st = &mut self.s.settings;
                egui::Grid::new("hgrid").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                    ui.label(tr("Time/div"));
                    let knob = ui.horizontal(|ui| {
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
                    wheel_index(ui, knob.response.rect, &mut st.tdiv_idx, TDIV.len());
                    ui.end_row();

                    ui.label(tr("Trigger point"));
                    let mut pct = st.hpos * 100.0;
                    if ui.add(egui::Slider::new(&mut pct, 0.0..=100.0).suffix(" %").fixed_decimals(0)).changed() {
                        st.hpos = pct / 100.0;
                    }
                    ui.end_row();

                    ui.label(tr("Acquire"));
                    egui::ComboBox::from_id_salt("acquire").width(110.0).selected_text(tr(st.acquire.label())).show_ui(
                        ui,
                        |ui| {
                            for a in Acquire::ALL {
                                let hint = match a {
                                    Acquire::Sample => tr("One reading for each sample"),
                                    Acquire::Peak => {
                                        tr("The highest and lowest reading of every pair of samples, so that \
                                     short pulses show at slow timebases. Nothing changes at 5 µs/div \
                                     and faster, where no reading is left out.")
                                    }
                                    Acquire::HighRes => {
                                        tr("Each sample is the mean of up to 16 neighbours: less noise and finer \
                                     steps, but fast changes are rounded off. Done by this program.")
                                    }
                                };
                                ui.selectable_value(&mut st.acquire, a, tr(a.label())).on_hover_text(hint);
                            }
                        },
                    );
                    ui.end_row();

                    if st.acquire == Acquire::HighRes && self.opened.is_none() {
                        ui.label(tr("Mean of"));
                        let width = st.smoothing();
                        // Where a mean of this many samples is 3 dB down.
                        let text = match width {
                            1 => tr("1 (off here)").to_string(),
                            _ => format!("{width}, to {}", fmt_si(0.443 * rate / width as f64, "Hz")),
                        };
                        ui.label(RichText::new(text).monospace()).on_hover_text(tr(
                            "Samples per mean and the bandwidth left. A screen with few samples, at the fast \
                         timebases, allows less.",
                        ));
                        ui.end_row();
                    }

                    ui.label(tr("Average"));
                    let name = |n: u16| if n > 1 { fill(tr("{} captures"), &[&n]) } else { tr("Off").into() };
                    let peak = st.peak();
                    ui.add_enabled_ui(!roll && !peak, |ui| {
                        egui::ComboBox::from_id_salt("average")
                            .width(110.0)
                            .selected_text(if roll || peak { name(1) } else { name(st.average) })
                            .show_ui(ui, |ui| {
                                for n in AVERAGES {
                                    ui.selectable_value(&mut st.average, n, name(n));
                                }
                            })
                            .response
                            .on_hover_text(tr("Mean of the last triggered captures: less noise on a repeating signal"))
                            .on_disabled_hover_text(tr("Not in roll mode (500 ms/div and slower) or with peak detect"));
                    });
                    ui.end_row();

                    ui.label(tr("Sample rate"));
                    ui.label(RichText::new(fmt_si(rate, "S/s")).monospace());
                    ui.end_row();
                });
            });
    }

    /// What the multi port does.
    fn multi_row(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(tr("Multi port"));
            if self.s.settings.trigger.external {
                ui.label(RichText::new(tr("trigger input")).weak());
                return;
            }
            let multi = &mut self.s.settings.multi;
            let before = *multi;
            egui::ComboBox::from_id_salt("multi port").selected_text(tr(multi_label(*multi))).show_ui(ui, |ui| {
                for (m, hint) in [
                    (MultiOut::Trigger, tr("A pulse at every trigger")),
                    (MultiOut::PassFail, tr("High from a capture that fails the mask test to the next that passes")),
                    (MultiOut::Level, tr("High or low, as set here or by a remote command")),
                ] {
                    ui.selectable_value(multi, m, tr(multi_label(m))).on_hover_text(hint);
                }
            });
            if *multi != before {
                self.shared.multi_high.store(false, Ordering::Relaxed);
            }
            if *multi == MultiOut::Level {
                let mut high = self.shared.multi_high.load(Ordering::Relaxed);
                if ui.checkbox(&mut high, tr("High")).changed() {
                    self.shared.multi_high.store(high, Ordering::Relaxed);
                }
            }
        });
    }

    pub(super) fn trigger_box(&mut self, ui: &mut Ui) {
        let colours = self.ui_colours();
        egui::CollapsingHeader::new(RichText::new(tr("Trigger")).color(self.ui_pal().trigger).semibold())
            .id_salt("Trigger")
            .default_open(true)
            .show(ui, |ui| {
                let meas = self.analysis.meas;
                let st = &mut self.s.settings;
                ui.horizontal(|ui| {
                    ui.label(tr("Source"));
                    for c in 0..2 {
                        let name = RichText::new(format!("CH{}", c + 1)).color(colours.ch(c));
                        let chosen = !st.trigger.external && !st.trigger.alternate && st.trigger.source == c;
                        if ui.selectable_label(chosen, name).clicked() {
                            // Out of alternating, a channel keeps what it waited for.
                            st.set_trigger_source(c);
                            (st.trigger.external, st.trigger.alternate) = (false, false);
                        }
                    }
                    if ui
                        .selectable_label(st.trigger.external, tr("Ext"))
                        .on_hover_text(tr("A logic signal at the multi port: edges only"))
                        .clicked()
                    {
                        (st.trigger.external, st.trigger.alternate) = (true, false);
                    }
                    if ui
                        .selectable_label(st.trigger.alternate, tr("Alternate"))
                        .on_hover_text(tr(
                            "Each channel waits for a trigger of its own: for signals that are not related",
                        ))
                        .clicked()
                        && !st.trigger.alternate
                    {
                        (st.trigger.external, st.trigger.alternate) = (false, true);
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(tr("Mode"));
                    ui.selectable_value(&mut st.trigger.mode, TrigMode::Auto, tr("Auto"))
                        .on_hover_text(tr("Always shows something, triggered when it can"));
                    ui.selectable_value(&mut st.trigger.mode, TrigMode::Normal, tr("Normal"))
                        .on_hover_text(tr("Only updates when the trigger fires"));
                    ui.selectable_value(&mut st.trigger.mode, TrigMode::Single, tr("Single"))
                        .on_hover_text(tr("One capture, then stop"));
                });

                let auto_level = &mut self.s.auto_level;
                if st.trigger.external {
                    egui::Grid::new("tgrid ext").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                        ui.label(tr("Edge"));
                        ui.horizontal(|ui| {
                            ui.selectable_value(&mut st.trigger.slope, Slope::Rising, tr("↑ Rising"));
                            ui.selectable_value(&mut st.trigger.slope, Slope::Falling, tr("↓ Falling"));
                        });
                        ui.end_row();
                        holdoff_row(ui, &mut st.trigger.holdoff);
                    });
                    ui.label(
                        RichText::new(tr("The multi port is the trigger input. Not tried with a signal on it."))
                            .weak()
                            .small(),
                    );
                } else if st.trigger.alternate {
                    if !st.alternating() {
                        let why = tr("Needs both channels on, and a timebase faster than roll mode.");
                        ui.label(RichText::new(why).weak().small());
                    }
                    for c in 0..2 {
                        ui.label(RichText::new(format!("CH{}", c + 1)).color(colours.ch(c)).semibold());
                        let channel = st.ch[c];
                        st.edit_trigger_of(c, |t| {
                            egui::Grid::new(("tgrid", c)).num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                                // Only CH1 can wait for video.
                                condition_rows(ui, t, &channel, c == 0, meas[c]);
                            });
                        });
                    }
                    ui.label(
                        RichText::new(tr("Each trace has its own trigger point: there is no timing between them."))
                            .weak()
                            .small(),
                    );
                } else {
                    let channel = st.ch[st.trigger.source];
                    egui::Grid::new("tgrid").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                        let source = st.trigger.source;
                        // Choosing video moves the source to CH1.
                        let video = st.ch[0].on && !st.trigger.external;
                        condition_rows(ui, &mut st.trigger, &channel, video, meas[source]);
                        ui.label("");
                        ui.checkbox(auto_level, tr("Keep on the signal")).on_hover_text(tr(
                            "While running, move the level back to the middle of the signal when it has left it",
                        ));
                        ui.end_row();
                    });
                }
                self.multi_row(ui);
                ui.horizontal(|ui| {
                    ui.toggle_value(&mut self.show_soft, tr("Software trigger…"))
                        .on_hover_text(tr("Runts, windows and more: keep only the captures that match"));
                    if self.soft_on {
                        ui.label(RichText::new(tr("on")).color(self.ui_pal().trigger).semibold());
                    }
                });
                ui.label(
                    RichText::new(tr("Tip: drag the orange marker on the right edge of the screen.")).weak().small(),
                );
            });
    }

    pub(super) fn delay_box(&mut self, ui: &mut Ui) {
        let colours = self.ui_colours();
        egui::CollapsingHeader::new(RichText::new(tr("Delay measurement")).semibold()).id_salt("Delay measurement").default_open(true).show(ui, |ui| {
            let before = self.s.delay;
            let d = &mut self.s.delay;
            egui::Grid::new("dgrid").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                ui.label(tr("From"));
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut d.from_ch, 0, RichText::new(tr("CH1")).color(colours.ch(0)));
                    ui.selectable_value(&mut d.from_ch, 1, RichText::new(tr("CH2")).color(colours.ch(1)));
                    ui.selectable_value(&mut d.from_slope, Slope::Rising, "↑");
                    ui.selectable_value(&mut d.from_slope, Slope::Falling, "↓");
                });
                ui.end_row();
                ui.label(tr("To next"));
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut d.to_ch, 0, RichText::new(tr("CH1")).color(colours.ch(0)));
                    ui.selectable_value(&mut d.to_ch, 1, RichText::new(tr("CH2")).color(colours.ch(1)));
                    ui.selectable_value(&mut d.to_slope, Slope::Rising, "↑");
                    ui.selectable_value(&mut d.to_slope, Slope::Falling, "↓");
                });
                ui.end_row();
            });
            ui.label(
                RichText::new(tr("Edge nearest the trigger point → next edge, both at 50 % of the signal. Statistics collect over every triggered capture."))
                    .weak()
                    .small(),
            );
            if *d != before {
                self.reset_statistics();
            }
        });
    }

    /// The rows of the math grid that edit the formula.
    fn formula_rows(&mut self, ui: &mut Ui) {
        // A setup may bring a formula of its own.
        if let MathOp::Formula(f) = self.s.math {
            self.s.formula = f;
        }
        let mut formula = self.s.formula;
        ui.label(tr("Formula"));
        ui.horizontal(|ui| {
            let mut text = formula.text().to_string();
            let edit = egui::TextEdit::singleline(&mut text).desired_width(130.0);
            let help = tr("ch1, ch2, t, + - * / ^ ( ), < >, and or xor not,\nabs sqrt exp ln log10 min max mean,\n\
                        diff(x), int(x) from the first sample, smooth(x, samples),\nlogic(x) or logic(x, level)");
            if ui.add(edit).on_hover_text(help).changed() {
                let per_div = formula.per_div;
                formula = Formula::new(&text);
                formula.per_div = per_div;
            }
            ui.menu_button("▼", |ui| {
                for (name, text) in FORMULAS {
                    if ui.button(tr(name)).on_hover_text(text).clicked() {
                        formula = Formula::new(text);
                    }
                }
            });
        });
        ui.end_row();
        ui.label(tr("Scale"));
        ui.horizontal(|ui| {
            let shown = self.frame.as_ref().and_then(|f| analysis::math_trace(MathOp::Formula(formula), f));
            let mut fixed = formula.per_div > 0.0;
            if ui.checkbox(&mut fixed, tr("Fixed")).on_hover_text(tr("Otherwise the trace is fitted")).changed() {
                formula.per_div = if fixed { shown.as_ref().map_or(1.0, |m| m.per_div) } else { 0.0 };
            }
            if fixed {
                let speed = formula.per_div * 0.01;
                ui.add(egui::DragValue::new(&mut formula.per_div).speed(speed).range(1e-12..=1e12).suffix(" /div"));
            }
        });
        ui.end_row();
        let problem = crate::formula::parse(formula.text()).err().or_else(|| {
            let used = formula.sources();
            let off = (0..2).find(|&c| used[c] && !self.st().ch[c].on);
            off.map(|c| format!("CH{} is off", c + 1))
        });
        if let Some(problem) = problem {
            ui.label("");
            ui.label(RichText::new(problem).color(self.ui_pal().error));
            ui.end_row();
        }
        self.s.formula = formula;
        self.s.math = MathOp::Formula(formula);
    }

    pub(super) fn math_cursor_box(&mut self, ui: &mut Ui) {
        let mut editing = false;
        let colours = self.ui_colours();
        egui::CollapsingHeader::new(RichText::new(tr("Math & cursors")).semibold())
            .id_salt("Math & cursors")
            .default_open(cfg!(test))
            .show(ui, |ui| {
                egui::Grid::new("mgrid").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                    ui.label(tr("Math trace"));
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
                            let formula = MathOp::Formula(self.s.formula);
                            let chosen = matches!(self.s.math, MathOp::Formula(_));
                            if ui.selectable_label(chosen, math_label(formula)).clicked() {
                                self.s.math = formula;
                            }
                        },
                    );
                    ui.end_row();
                    if matches!(self.s.math, MathOp::Formula(_)) {
                        self.formula_rows(ui);
                    }

                    ui.label(tr("Cursors"));
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut self.s.cursor_mode, CursorMode::Off, tr("Off"));
                        ui.selectable_value(&mut self.s.cursor_mode, CursorMode::Time, tr("Time"));
                        ui.selectable_value(&mut self.s.cursor_mode, CursorMode::Volts, tr("Level"))
                            .on_hover_text(tr("Two horizontal lines: volts, amps or the math unit"));
                    });
                    ui.end_row();

                    if self.s.cursor_mode == CursorMode::Volts {
                        ui.label(tr("Cursor channel"));
                        ui.horizontal(|ui| {
                            ui.selectable_value(
                                &mut self.s.cursor_ch,
                                0,
                                RichText::new(tr("CH1")).color(colours.ch(0)),
                            );
                            ui.selectable_value(
                                &mut self.s.cursor_ch,
                                1,
                                RichText::new(tr("CH2")).color(colours.ch(1)),
                            );
                            if self.s.math != MathOp::Off {
                                ui.selectable_value(
                                    &mut self.s.cursor_ch,
                                    MATH_CURSOR,
                                    RichText::new(tr("Math")).color(colours.math()),
                                );
                            }
                        });
                        ui.end_row();
                    }
                });
                ui.separator();
                if self.s.cursor_mode != CursorMode::Off {
                    if ui.button(tr("Put cursors on screen")).clicked() {
                        let st = *self.st();
                        let span = st.t_right() - st.t_left();
                        self.s.cursor_t = [st.t_left() + span * 0.3, st.t_left() + span * 0.7];
                        let (vd, off, _) = self.cursor_scale(self.cursor_channel());
                        self.s.cursor_v = [(-off - 1.5) * vd, (-off + 1.5) * vd];
                    }
                    ui.label(
                        RichText::new(tr(
                            "Drag the green lines, or move them with Ctrl (first) or Alt (second) and the arrows.",
                        ))
                        .weak()
                        .small(),
                    );
                }
                if self.s.cursor_mode == CursorMode::Time {
                    ui.checkbox(&mut self.s.raster, tr("Repeat across the screen"))
                        .on_hover_text(tr("Lines at the cursors' distance, numbered: to count bit times"));
                    ui.checkbox(&mut self.s.gate, tr("Measure between them")).on_hover_text(tr(
                        "Readings, statistics, delay and spectrum use only this stretch of the signal",
                    ));
                    editing = true;
                }
                if editing {
                    self.editing_rows(ui);
                }
            });
    }

    pub(super) fn views_box(&mut self, ui: &mut Ui) {
        let colours = self.ui_colours();
        let mut marker = None;
        let mut centre = false;
        let source = self.s.fft_source;
        let rate = self.sample_rate();
        egui::CollapsingHeader::new(RichText::new(tr("Views")).semibold()).id_salt("Views").default_open(cfg!(test)).show(ui, |ui| {
            let s = &mut self.s;
            ui.checkbox(&mut s.xy, tr("XY: CH1 against CH2"));
            if s.xy {
                self.phosphor_rows(ui);
            }
            let s = &mut self.s;
            ui.add_enabled_ui(!s.xy, |ui| {
                ui.checkbox(&mut s.zoom, tr("Zoom window"));
                if s.zoom {
                    egui::Grid::new("zgrid").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                        ui.label(tr("Factor"));
                        egui::ComboBox::from_id_salt("zoomf")
                            .width(80.0)
                            .selected_text(factor_text(s.zoom_factor))
                            .show_ui(ui, |ui| {
                                for z in ZOOMS {
                                    ui.selectable_value(&mut s.zoom_factor, z, factor_text(z));
                                }
                            });
                        ui.end_row();
                        if s.zoom_height > 1.0 {
                            ui.label(tr("Height"));
                            ui.horizontal(|ui| {
                                ui.label(factor_text(s.zoom_height));
                                if ui.button(tr("Whole height")).clicked() {
                                    (s.zoom_height, s.zoom_middle) = (1.0, 0.0);
                                }
                            });
                            ui.end_row();
                        }
                    });
                    ui.label(
                        RichText::new(
                            tr("Move it by dragging the shaded part or the zoom screen; the wheel there changes the factor."),
                        )
                        .weak()
                        .small(),
                    );
                }
                ui.label(
                    RichText::new(tr("Drag over an area of the screen to zoom into it, double click to go back."))
                        .weak()
                        .small(),
                );
                ui.checkbox(&mut s.fft, tr("Spectrum (FFT)"));
                if s.fft {
                    egui::Grid::new("fgrid").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                        ui.label(tr("Source"));
                        ui.horizontal(|ui| {
                            ui.selectable_value(&mut s.fft_source, 0, RichText::new(tr("CH1")).color(colours.ch(0)));
                            ui.selectable_value(&mut s.fft_source, 1, RichText::new(tr("CH2")).color(colours.ch(1)));
                        });
                        ui.end_row();
                        ui.label(tr("Window"));
                        ui.horizontal(|ui| window_choice(ui, "fftw", &mut s.fft_window));
                        ui.end_row();
                        ui.label(tr("Scale"));
                        ui.horizontal(|ui| {
                            ui.selectable_value(&mut s.fft_linear, false, tr("dB"));
                            ui.selectable_value(&mut s.fft_linear, true, tr("Linear")).on_hover_text(tr("RMS volts or amps"));
                        });
                        ui.end_row();
                        if !s.fft_linear {
                            ui.label(tr("Unit"));
                            egui::ComboBox::from_id_salt("fftu")
                                .width(130.0)
                                .selected_text(tr(s.fft_db_unit.label()))
                                .show_ui(ui, |ui| {
                                    for u in crate::spectrum::DbUnit::ALL {
                                        ui.selectable_value(&mut s.fft_db_unit, u, tr(u.label()));
                                    }
                                })
                                .response
                                .on_hover_text(tr("dBm assumes a 50 Ω load; dBm and dBu are for voltages"));
                            ui.end_row();
                            ui.label(tr("Top of scale"));
                            ui.horizontal(|ui| {
                                let mut fixed = s.fft_ref.is_some();
                                if ui.checkbox(&mut fixed, tr("Fixed")).on_hover_text(tr("The reference level")).changed() {
                                    s.fft_ref = fixed.then_some(10.0);
                                }
                                if let Some(level) = &mut s.fft_ref {
                                    let drag = egui::DragValue::new(level).speed(1.0).range(-200.0..=200.0);
                                    ui.add(drag.suffix(" dB"));
                                }
                            });
                            ui.end_row();
                        }
                        ui.label(tr("Span"));
                        let full = rate / 2.0;
                        egui::ComboBox::from_id_salt("ffts")
                            .width(130.0)
                            .selected_text(fmt_si(full * SPANS[s.fft_span], "Hz"))
                            .show_ui(ui, |ui| {
                                for (i, part) in SPANS.iter().enumerate() {
                                    ui.selectable_value(&mut s.fft_span, i, fmt_si(full * part, "Hz"));
                                }
                            });
                        ui.end_row();
                    });
                    ui.horizontal_wrapped(|ui| {
                        use crate::spectrum::TraceMode;
                        ui.label(tr("Trace"));
                        egui::ComboBox::from_id_salt("fftm").width(110.0).selected_text(tr(s.fft_mode.label())).show_ui(
                            ui,
                            |ui| {
                                for m in TraceMode::ALL {
                                    ui.selectable_value(&mut s.fft_mode, m, tr(m.label()));
                                }
                            },
                        );
                        if s.fft_mode != TraceMode::Live {
                            ui.label(format!("{} captures", self.spectrum_hold.count));
                            if ui.small_button(tr("Reset")).clicked() {
                                self.spectrum_hold.clear();
                                self.held_up_to = 0;
                                self.spectra.forget_held();
                            }
                        }
                    });
                    let full = rate / 2.0;
                    let width = full * SPANS[s.fft_span.min(SPANS.len() - 1)];
                    if width < full {
                        ui.horizontal(|ui| {
                            ui.label(tr("Starts at"));
                            ui.add(
                                egui::DragValue::new(&mut s.fft_from)
                                    .speed(width / 200.0)
                                    .range(0.0..=full - width)
                                    .custom_formatter(|v, _| fmt_si(v, "Hz")),
                            )
                            .on_hover_text(tr("Or drag the spectrum sideways"));
                        });
                    }
                    ui.horizontal_wrapped(|ui| {
                        ui.label(tr("Marker"));
                        for (name, to, hint) in
                            [(tr("Peak"), 0, tr("The strongest")), (tr("◀ peak"), -1, tr("Next lower")), (tr("peak ▶"), 1, tr("Next higher"))]
                        {
                            if ui.small_button(name).on_hover_text(hint).clicked() {
                                marker = Some(to);
                            }
                        }
                        if s.fft_marker.is_some() {
                            if ui.small_button("Δ").on_hover_text(tr("Compare with this place")).clicked() {
                                s.fft_reference = s.fft_marker;
                            }
                            if ui.small_button(tr("Off")).clicked() {
                                (s.fft_marker, s.fft_reference) = (None, None);
                            }
                        }
                    });
                    ui.checkbox(&mut s.fft_zoom, tr("Finer steps in a narrow span")).on_hover_text(
                        tr("Zoom FFT (chirp-Z): the span is computed at every pixel, so a peak and its level \
                         read finely. Two frequencies must still be as far apart as before to show as two"),
                    );
                    ui.checkbox(&mut s.fft_channel.on, tr("Channel power and bandwidth")).on_hover_text(
                        tr("Power in a channel and in the one on either side, and the width that holds most of the \
                         power on screen"),
                    );
                    if s.fft_channel.on {
                        let ch = &mut s.fft_channel;
                        egui::Grid::new("chanp").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                            let step = (width / 500.0).max(0.1);
                            for (name, value) in
                                [(tr("Centre"), &mut ch.centre), (tr("Width"), &mut ch.width), (tr("Spacing"), &mut ch.spacing)]
                            {
                                ui.label(name);
                                let drag = egui::DragValue::new(value).speed(step).range(1e-3..=full);
                                ui.add(
                                    drag.custom_formatter(|v, _| fmt_si(v, "Hz"))
                                        .custom_parser(super::bode_window::parse_frequency),
                                );
                                ui.end_row();
                            }
                            ui.label(tr("Occupied"));
                            let drag = egui::DragValue::new(&mut ch.percent).speed(0.1).range(50.0..=99.99);
                            ui.add(drag.suffix(tr(" % of the power")));
                            ui.end_row();
                        });
                        if ui.button(tr("Centre on the marker or peak")).clicked() {
                            centre = true;
                        }
                    }
                    ui.checkbox(&mut s.fft_phase, tr("Phase of each frequency")).on_hover_text(
                        tr("Below the spectrum, for the capture on screen: 0° is a cosine at its peak at the trigger, \
                         a sine rising there reads −90°"),
                    );
                    ui.checkbox(&mut s.fft_limit_line, tr("8-bit limit line"))
                        .on_hover_text(tr("45 dB below the strongest: what lies lower may be the converter's own doing"));
                    ui.checkbox(&mut s.fft_quality, tr("Quality: THD, SNR, SINAD, SFDR, ENOB"))
                        .on_hover_text(tr("Of the strongest tone in the capture on screen"));
                    ui.horizontal(|ui| {
                        let toggled = ui.checkbox(&mut s.fft_cursors, tr("Cursors")).changed();
                        let from = s.fft_from.min(full - width);
                        let span = from + width;
                        let [a, b] = s.fft_cursor;
                        // Place them where they can be seen.
                        let hidden = a == b || a.max(b) > span;
                        if s.fft_cursors && (toggled && hidden || ui.button(tr("Put on screen")).clicked()) {
                            s.fft_cursor = [from + width * 0.25, from + width * 0.5];
                        }
                    });
                    ui.toggle_value(&mut self.show_components, tr("Frequency list"))
                        .on_hover_text(tr("The separate frequencies in the signal and their levels"));
                    ui.label(RichText::new(tr("A slower timebase gives finer frequency steps.")).weak().small());
                }
            });
        });
        if let Some(to) = marker {
            self.move_marker(to);
        }
        if centre {
            let peak = || self.spectrum().and_then(|(s, _)| s.peak()).map(|p| p.0);
            if let Some(hz) = self.s.fft_marker.or_else(peak) {
                self.s.fft_channel.centre = hz;
            }
        }
        // The other channel's captures must not join those of this one.
        if self.s.fft_source != source {
            self.clear_spectrum_hold();
        }
    }

    pub(super) fn connection_box(&mut self, ui: &mut Ui) {
        egui::CollapsingHeader::new(RichText::new(tr("Scope connection")).semibold())
            .id_salt("Scope connection")
            .default_open(cfg!(test))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let st = &mut self.s.settings;
                    ui.selectable_value(&mut st.source, SourcePref::Auto, tr("Auto"))
                        .on_hover_text(tr("Use the scope when plugged in, otherwise the demo signal"));
                    ui.selectable_value(&mut st.source, SourcePref::Scope, tr("Scope only"));
                    ui.selectable_value(&mut st.source, SourcePref::Demo, tr("Demo"));
                    ui.selectable_value(&mut st.source, SourcePref::Sound, tr("Sound input"))
                        .on_hover_text(tr("Record from the computer's sound input: left is CH1, right CH2"));
                });
                if ui.button(tr("Reconnect")).on_hover_text(tr("Close and reopen the USB connection")).clicked() {
                    self.shared.reconnect.store(true, Ordering::Relaxed);
                    self.firmware_dismissed = false;
                }
                if ui
                    .button(tr("Calibration…"))
                    .on_hover_text(tr("The zero line, and the amplification from a known voltage"))
                    .clicked()
                {
                    self.open_calibration();
                }
                ui.add_space(4.0);
                ui.label(tr("FPGA firmware"));
                match &self.s.firmware_override {
                    None => {
                        ui.label(
                            RichText::new(tr("OWON's image for your board, downloaded when first needed."))
                                .weak()
                                .small(),
                        );
                    }
                    Some(p) => {
                        ui.label(RichText::new(p.display().to_string()).monospace().small());
                    }
                }
                ui.horizontal(|ui| {
                    if ui.button(tr("Use other file…")).clicked() {
                        self.pick_firmware();
                    }
                    if self.s.firmware_override.is_some() && ui.button(tr("Use the standard one")).clicked() {
                        self.s.firmware_override = None;
                        *self.shared.firmware.lock().unwrap() = None;
                    }
                });
            });
    }
}

/// Whole wheel notches over `rect` (up is positive), taking them from the scroll area
/// below so that the panel does not move as well.
fn wheel_steps(ui: &Ui, rect: Rect) -> Option<i32> {
    if !ui.rect_contains_pointer(rect) {
        return None;
    }
    let dy = ui.input_mut(|i| std::mem::take(&mut i.smooth_scroll_delta.y));
    let steps = (dy / 40.0).round() as i32;
    // A small nudge (a touchpad) still moves one step.
    (dy != 0.0).then_some(if steps == 0 { dy.signum() as i32 } else { steps })
}

/// The wheel over a stepper moves its index through a list (up is a larger value).
fn wheel_index(ui: &Ui, rect: Rect, idx: &mut usize, len: usize) {
    if let Some(steps) = wheel_steps(ui, rect) {
        *idx = (*idx as i64 + steps as i64).clamp(0, len as i64 - 1) as usize;
    }
}

#[cfg(test)]
mod wheel_tests {
    use super::*;

    /// One notch of the wheel over the knob moves the index, and only over it.
    #[test]
    fn the_wheel_steps_through_a_list_over_the_knob_only() {
        let ctx = egui::Context::default();
        let mut idx;
        let area = Rect::from_min_size(pos2(10.0, 10.0), vec2(100.0, 20.0));
        for (pointer, scroll, want) in
            [(pos2(50.0, 20.0), 40.0, 6), (pos2(50.0, 20.0), -40.0, 4), (pos2(300.0, 300.0), 40.0, 5)]
        {
            idx = 5;
            let mut events = vec![egui::Event::PointerMoved(pointer)];
            events.push(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0.0, scroll),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
                modifiers: Default::default(),
            });
            let input = egui::RawInput { events, ..Default::default() };
            let _ = ctx.run_ui(input, |ui| wheel_index(ui, area, &mut idx, 10));
            assert_eq!(idx, want, "{pointer:?} {scroll}");
        }
    }
}
