//! Side panel with the instrument controls.

use super::screen::math_label;
use super::views::{SPANS, ZOOMS, factor_text};
use super::*;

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
            self.decode_box(ui);
            self.connection_box(ui);
        });
    }

    pub(super) fn channel_box(&mut self, ui: &mut Ui, c: usize) {
        let color = CH_COLOR[c];
        egui::CollapsingHeader::new(RichText::new(format!("Channel {}", c + 1)).color(color).strong())
            .id_salt(("chbox", c))
            .default_open(true)
            .show(ui, |ui| {
                let before = self.s.settings.ch[c];
                let ch = &mut self.s.settings.ch[c];
                egui::Grid::new(("chgrid", c)).num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                    ui.label("Show");
                    ui.checkbox(&mut ch.on, "");
                    ui.end_row();

                    ui.label(if ch.current { "Amps/div" } else { "Volts/div" });
                    ui.horizontal(|ui| {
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
                    ui.end_row();

                    ui.label("Coupling");
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut ch.coupling, Coupling::DC, "DC");
                        ui.selectable_value(&mut ch.coupling, Coupling::AC, "AC");
                        ui.selectable_value(&mut ch.coupling, Coupling::GND, "GND");
                    });
                    ui.end_row();

                    ui.label("Invert");
                    ui.checkbox(&mut ch.invert, "").on_hover_text("Turn the signal upside down");
                    ui.end_row();

                    ui.label("Probe");
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut ch.probe, 1, "×1");
                        ui.selectable_value(&mut ch.probe, 10, "×10");
                        let other = ch.probe > 10;
                        egui::ComboBox::from_id_salt(("probe", c))
                            .width(60.0)
                            .selected_text(if other { format!("×{}", ch.probe) } else { "more".into() })
                            .show_ui(ui, |ui| {
                                for p in PROBES.into_iter().filter(|&p| p > 10) {
                                    ui.selectable_value(&mut ch.probe, p, format!("×{p}"));
                                }
                            });
                    });
                    ui.end_row();

                    ui.label("Shows");
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut ch.current, false, "Volts");
                        ui.selectable_value(&mut ch.current, true, "Amps")
                            .on_hover_text("The input measures a shunt resistor or a current probe");
                    });
                    ui.end_row();

                    if ch.current {
                        ui.label("Sensitivity");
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
                            .on_hover_text(
                                "Current probe: the figure printed on it. Shunt: its resistance, 1 Ω = 1000 mV/A",
                            );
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

                    ui.label("Low-pass");
                    let name = |hz: f64| if hz > 0.0 { fmt_knob(hz, "Hz") } else { "Off".into() };
                    egui::ComboBox::from_id_salt(("lowpass", c))
                        .width(86.0)
                        .selected_text(name(ch.low_pass))
                        .show_ui(ui, |ui| {
                            for hz in LOW_PASS {
                                ui.selectable_value(&mut ch.low_pass, hz, name(hz));
                            }
                        })
                        .response
                        .on_hover_text("Software filter that removes noise above this frequency");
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
                self.follow_scale(c, before);
            });
    }

    /// Keep the trigger level and cursors on the same place of the signal when the
    /// probe ratio or the current display of a channel changes.
    pub(super) fn follow_scale(&mut self, c: usize, before: ChannelSettings) {
        let factor = self.st().ch[c].scale() / before.scale();
        if factor == 1.0 {
            return;
        }
        if self.s.settings.trigger.source == c {
            self.s.settings.trigger.level *= factor;
        }
        if self.s.cursor_ch == c {
            self.s.cursor_v = self.s.cursor_v.map(|v| v * factor);
        }
    }

    pub(super) fn horizontal_box(&mut self, ui: &mut Ui) {
        let rate = self.sample_rate();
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

                ui.label("Average");
                let name = |n: u16| if n > 1 { format!("{n} captures") } else { "Off".into() };
                egui::ComboBox::from_id_salt("average")
                    .width(110.0)
                    .selected_text(name(st.average))
                    .show_ui(ui, |ui| {
                        for n in AVERAGES {
                            ui.selectable_value(&mut st.average, n, name(n));
                        }
                    })
                    .response
                    .on_hover_text("Mean of the last triggered captures: less noise on a repeating signal");
                ui.end_row();

                ui.label("Sample rate");
                ui.label(RichText::new(fmt_si(rate, "S/s")).monospace());
                ui.end_row();
            });
        });
    }

    pub(super) fn trigger_box(&mut self, ui: &mut Ui) {
        egui::CollapsingHeader::new(RichText::new("Trigger").color(TRIG_COLOR).strong()).default_open(true).show(
            ui,
            |ui| {
                let meas = self.analysis.meas;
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
                        let source = st.ch[st.trigger.source];
                        let (vd, unit) = (source.vdiv(), source.unit());
                        ui.add(
                            egui::DragValue::new(&mut st.trigger.level)
                                .speed(vd * 0.02)
                                .custom_formatter(move |v, _| fmt_si(v, unit)),
                        );
                        if ui.small_button("50 %").on_hover_text("Middle of the signal").clicked()
                            && let Some(m) = meas[st.trigger.source]
                        {
                            st.trigger.level = (m.vmax + m.vmin) / 2.0;
                        }
                    });
                    ui.end_row();
                });
                ui.label(RichText::new("Tip: drag the orange marker on the right edge of the screen.").weak().small());
            },
        );
    }

    pub(super) fn delay_box(&mut self, ui: &mut Ui) {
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
                self.reset_statistics();
            }
        });
    }

    pub(super) fn math_cursor_box(&mut self, ui: &mut Ui) {
        egui::CollapsingHeader::new(RichText::new("Math & cursors").strong()).default_open(cfg!(test)).show(ui, |ui| {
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
                    ui.selectable_value(&mut self.s.cursor_mode, CursorMode::Volts, "Level")
                        .on_hover_text("Two horizontal lines: volts, amps or the math unit");
                });
                ui.end_row();

                if self.s.cursor_mode == CursorMode::Volts {
                    ui.label("Cursor channel");
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut self.s.cursor_ch, 0, RichText::new("CH1").color(CH_COLOR[0]));
                        ui.selectable_value(&mut self.s.cursor_ch, 1, RichText::new("CH2").color(CH_COLOR[1]));
                        if self.s.math != MathOp::Off {
                            ui.selectable_value(
                                &mut self.s.cursor_ch,
                                MATH_CURSOR,
                                RichText::new("Math").color(MATH_COLOR),
                            );
                        }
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
                    let (vd, off, _) = self.cursor_scale(self.cursor_channel());
                    self.s.cursor_v = [(-off - 1.5) * vd, (-off + 1.5) * vd];
                }
                ui.label(RichText::new("Drag the green lines on the screen.").weak().small());
            }
        });
    }

    pub(super) fn views_box(&mut self, ui: &mut Ui) {
        let rate = self.sample_rate();
        egui::CollapsingHeader::new(RichText::new("Views").strong()).default_open(cfg!(test)).show(ui, |ui| {
            let s = &mut self.s;
            ui.checkbox(&mut s.xy, "XY: CH1 against CH2");
            ui.add_enabled_ui(!s.xy, |ui| {
                ui.checkbox(&mut s.zoom, "Zoom window");
                if s.zoom {
                    egui::Grid::new("zgrid").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                        ui.label("Factor");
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
                            ui.label("Height");
                            ui.horizontal(|ui| {
                                ui.label(factor_text(s.zoom_height));
                                if ui.button("Whole height").clicked() {
                                    (s.zoom_height, s.zoom_middle) = (1.0, 0.0);
                                }
                            });
                            ui.end_row();
                        }
                    });
                    ui.label(
                        RichText::new(
                            "Move it by dragging the shaded part or the zoom screen; the wheel there changes the factor.",
                        )
                        .weak()
                        .small(),
                    );
                }
                ui.label(
                    RichText::new("Drag over an area of the screen to zoom into it, double click to go back.")
                        .weak()
                        .small(),
                );
                ui.checkbox(&mut s.fft, "Spectrum (FFT)");
                if s.fft {
                    egui::Grid::new("fgrid").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                        ui.label("Source");
                        ui.horizontal(|ui| {
                            ui.selectable_value(&mut s.fft_source, 0, RichText::new("CH1").color(CH_COLOR[0]));
                            ui.selectable_value(&mut s.fft_source, 1, RichText::new("CH2").color(CH_COLOR[1]));
                        });
                        ui.end_row();
                        ui.label("Window");
                        egui::ComboBox::from_id_salt("fftw")
                            .width(130.0)
                            .selected_text(s.fft_window.label())
                            .show_ui(ui, |ui| {
                                for w in Window::ALL {
                                    ui.selectable_value(&mut s.fft_window, w, w.label());
                                }
                            })
                            .response
                            .on_hover_text("Hann for general use, flat top for accurate levels");
                        ui.end_row();
                        ui.label("Scale");
                        ui.horizontal(|ui| {
                            ui.selectable_value(&mut s.fft_linear, false, "dB");
                            ui.selectable_value(&mut s.fft_linear, true, "Linear").on_hover_text("RMS volts or amps");
                        });
                        ui.end_row();
                        ui.label("Span");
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
                    ui.horizontal(|ui| {
                        let toggled = ui.checkbox(&mut s.fft_cursors, "Cursors").changed();
                        let span = rate / 2.0 * SPANS[s.fft_span.min(SPANS.len() - 1)];
                        let [a, b] = s.fft_cursor;
                        // Place them where they can be seen.
                        let hidden = a == b || a.max(b) > span;
                        if s.fft_cursors && (toggled && hidden || ui.button("Put on screen").clicked()) {
                            s.fft_cursor = [span * 0.25, span * 0.5];
                        }
                    });
                    ui.toggle_value(&mut self.show_components, "Frequency list")
                        .on_hover_text("The separate frequencies in the signal and their levels");
                    ui.label(RichText::new("A slower timebase gives finer frequency steps.").weak().small());
                }
            });
        });
    }

    pub(super) fn decode_box(&mut self, ui: &mut Ui) {
        egui::CollapsingHeader::new(RichText::new("Serial decode (UART)").strong()).default_open(cfg!(test)).show(
            ui,
            |ui| {
                ui.checkbox(&mut self.s.uart.on, "Decode");
                if !self.s.uart.on {
                    return;
                }
                let u = &mut self.s.uart;
                egui::Grid::new("ugrid").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                    ui.label("Channel");
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut u.channel, 0, RichText::new("CH1").color(CH_COLOR[0]));
                        ui.selectable_value(&mut u.channel, 1, RichText::new("CH2").color(CH_COLOR[1]));
                    });
                    ui.end_row();
                    ui.label("Baud rate");
                    let name = |b: u32| if b == 0 { "Automatic".into() } else { b.to_string() };
                    egui::ComboBox::from_id_salt("baud").width(110.0).selected_text(name(u.baud)).show_ui(ui, |ui| {
                        for b in std::iter::once(0).chain(decode::BAUD_RATES) {
                            ui.selectable_value(&mut u.baud, b, name(b));
                        }
                    });
                    ui.end_row();
                    ui.label("Data bits");
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut u.data_bits, 7, "7");
                        ui.selectable_value(&mut u.data_bits, 8, "8");
                    });
                    ui.end_row();
                    ui.label("Parity");
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut u.parity, Parity::None, "None");
                        ui.selectable_value(&mut u.parity, Parity::Even, "Even");
                        ui.selectable_value(&mut u.parity, Parity::Odd, "Odd");
                    });
                    ui.end_row();
                    ui.label("Idle level");
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut u.inverted, false, "High").on_hover_text("Logic-level serial");
                        ui.selectable_value(&mut u.inverted, true, "Low").on_hover_text("RS-232 levels");
                    });
                    ui.end_row();
                });
                if let Some(Ok(d)) = self.decoded() {
                    let text = decode::as_text(&d.characters);
                    if ui.add_enabled(!text.is_empty(), egui::Button::new("Copy text")).clicked() {
                        ui.ctx().copy_text(text.clone());
                    }
                    ui.add(egui::Label::new(RichText::new(text).monospace().small()).wrap());
                }
                ui.label(RichText::new("Decodes what is on screen. Stop to read it at leisure.").weak().small());
            },
        );
    }

    pub(super) fn connection_box(&mut self, ui: &mut Ui) {
        egui::CollapsingHeader::new(RichText::new("Scope connection").strong()).default_open(cfg!(test)).show(
            ui,
            |ui| {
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
            },
        );
    }
}
