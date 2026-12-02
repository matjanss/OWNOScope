//! The right-hand inspector (channel, timebase and trigger cards, then tabs) and the
//! left rail with the analysis tools (UI.md, layout A').

use super::ui_kit;
use super::*;
use crate::lang::tr;

/// What the tabs under the cards show.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) enum Tab {
    #[default]
    Measure,
    Math,
    Decode,
    Display,
    Capture,
}

impl Tab {
    pub(super) const ALL: [Tab; 5] = [Tab::Measure, Tab::Math, Tab::Decode, Tab::Display, Tab::Capture];

    fn label(self) -> &'static str {
        match self {
            Tab::Measure => tr("Measure"),
            Tab::Math => tr("Cursors & Math"),
            Tab::Decode => tr("Decode"),
            Tab::Display => tr("Display"),
            Tab::Capture => tr("Capture"),
        }
    }
}

/// One tool window or view: its icon, name, hint and the switch that shows it.
pub(super) struct Tool {
    pub icon: &'static str,
    pub label: &'static str,
    pub hint: &'static str,
    pub shown: fn(&mut OscApp) -> &mut bool,
}

/// The tools of the rail, and of the Tools menu, in groups that a line separates: the
/// views of the screen, the analysis windows, and those that test or collect.
pub(super) fn tools() -> [Vec<Tool>; 3] {
    use super::icons as i;
    let views = vec![
        Tool {
            icon: i::BARS,
            label: tr("Spectrum (FFT)"),
            hint: tr("The spectrum under the screen"),
            shown: |a| &mut a.s.fft,
        },
        Tool {
            icon: i::GRID,
            label: tr("Spectrogram…"),
            hint: tr("Spectra over time, as a waterfall picture"),
            shown: |a| &mut a.show_spectrogram,
        },
        Tool { icon: i::INFINITY, label: tr("XY plot"), hint: tr("CH1 against CH2"), shown: |a| &mut a.s.xy },
        Tool {
            icon: i::ZOOM,
            label: tr("Zoom window"),
            hint: tr("A part of the screen enlarged under it"),
            shown: |a| &mut a.s.zoom,
        },
        Tool {
            icon: i::TREND,
            label: tr("Trend…"),
            hint: tr("A chart and histogram of one reading over the triggered captures"),
            shown: |a| &mut a.show_trend,
        },
    ];
    let analysis = vec![
        Tool {
            icon: i::EYE,
            label: tr("Eye diagram…"),
            hint: tr("Lay the bits of a serial signal over each other"),
            shown: |a| &mut a.show_eye,
        },
        Tool {
            icon: i::PULSE,
            label: tr("Jitter…"),
            hint: tr("How steady a signal's periods and edges are"),
            shown: |a| &mut a.show_jitter,
        },
        Tool {
            icon: i::LIGHTNING,
            label: tr("Power…"),
            hint: tr("Ripple, mains harmonics, real and apparent power"),
            shown: |a| &mut a.show_power,
        },
        Tool {
            icon: i::CHART_LINE,
            label: tr("Bode plot…"),
            hint: tr("Gain and phase of CH2 against CH1 over frequency"),
            shown: |a| &mut a.show_bode,
        },
        Tool {
            icon: i::TIMER,
            label: tr("Counter…"),
            hint: tr("The frequency to more digits, from the times of many edges"),
            shown: |a| &mut a.show_counter,
        },
    ];
    let tests = vec![
        Tool {
            icon: i::TARGET,
            label: tr("Mask test…"),
            hint: tr("Count the captures that leave limits made from a good one"),
            shown: |a| &mut a.show_mask,
        },
        Tool {
            icon: i::FILE_TEXT,
            label: tr("Logger…"),
            hint: tr("Readings over hours or days, as a chart and a file"),
            shown: |a| &mut a.show_logger,
        },
        Tool {
            icon: i::MAGNIFYING_GLASS,
            label: tr("Search…"),
            hint: tr("Find edges, pulses, runts or unusual readings in the captures"),
            shown: |a| &mut a.show_search,
        },
        Tool {
            icon: i::FUNCTION,
            label: tr("Software trigger…"),
            hint: tr("Runts, windows and more: keep only the captures that match"),
            shown: |a| &mut a.show_soft,
        },
        Tool {
            icon: i::WAVE_SQUARE,
            label: tr("Probe compensation…"),
            hint: tr("Judge a square wave while turning a probe's screw"),
            shown: |a| &mut a.show_probe,
        },
    ];
    [views, analysis, tests]
}

impl OscApp {
    /// The slim strip of icons for the tools.
    pub(super) fn tool_rail(&mut self, ui: &mut Ui) {
        let pal = self.ui_pal();
        // Scrolls without a bar where the window is too low for all of them.
        egui::ScrollArea::vertical().scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(
            ui,
            |ui| {
                ui.add_space(8.0);
                ui.vertical_centered(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    for (i, group) in tools().into_iter().enumerate() {
                        if i > 0 {
                            ui_kit::rail_separator(ui, pal);
                        }
                        for tool in group {
                            let lit = *(tool.shown)(self);
                            let tip = format!("{}\n{}", tool.label.trim_end_matches('…'), tool.hint);
                            if ui_kit::rail_button(ui, pal, tool.icon, &tip, lit).clicked() {
                                self.show_tool(&tool, !lit);
                            }
                        }
                    }
                });
            },
        );
    }

    fn show_tool(&mut self, tool: &Tool, on: bool) {
        let (xy, zoom) = (self.s.xy, self.s.zoom);
        *(tool.shown)(self) = on;
        // The zoom window belongs to the waveform, which the XY plot replaces.
        if self.s.xy && !xy {
            self.s.zoom = false;
        } else if self.s.zoom && !zoom {
            self.s.xy = false;
        }
        if zoom && !self.s.zoom {
            self.zoom_back.clear();
        }
    }

    /// The Tools menu: every tool with its name, and the views of the screen.
    pub(super) fn tools_menu(&mut self, ui: &mut Ui) {
        for (i, group) in tools().into_iter().enumerate() {
            if i > 0 {
                ui.separator();
            }
            for tool in group {
                let mut shown = *(tool.shown)(self);
                if ui.checkbox(&mut shown, tool.label).on_hover_text(tool.hint).changed() {
                    self.show_tool(&tool, shown);
                }
            }
        }
        ui.separator();
        if ui.button(tr("Self-test…")).on_hover_text(tr("Zero line and noise of every range")).clicked() {
            self.selftest.open = true;
        }
        if ui
            .button(tr("Calibration…"))
            .on_hover_text(tr("The zero line, and the amplification from a known voltage"))
            .clicked()
        {
            self.open_calibration();
        }
    }

    /// Cards for the channels, the timebase and the trigger, tabs under them.
    pub(super) fn inspector(&mut self, ui: &mut Ui) {
        let pal = self.ui_pal();
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            // Content wider than the panel overflows instead of widening the panel.
            ui.set_max_width(ui.available_width());
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            ui.columns(2, |c| {
                self.channel_box(&mut c[0], 0);
                self.channel_box(&mut c[1], 1);
            });
            ui.columns(2, |c| {
                self.horizontal_box(&mut c[0]);
                self.trigger_box(&mut c[1]);
            });
            let mut tab = self.tab;
            let options: Vec<_> = Tab::ALL.iter().map(|t| (*t, t.label().to_string())).collect();
            ui_kit::tabs(ui, pal, &mut tab, &options);
            self.tab = tab;
            match tab {
                Tab::Measure => self.delay_box(ui),
                Tab::Math => self.math_cursor_box(ui),
                Tab::Decode => self.decode_box(ui),
                Tab::Display => {
                    self.display_box(ui);
                    self.views_box(ui);
                    self.references_box(ui);
                }
                Tab::Capture => {
                    self.history_box(ui);
                    self.capture_status(ui);
                    self.connection_box(ui);
                }
            }
        });
    }

    /// What is being recorded or tested at the moment.
    fn capture_status(&mut self, ui: &mut Ui) {
        let red = self.ui_pal().overload;
        if self.shared.mask.lock().unwrap().running {
            ui.label(RichText::new(tr("● testing")).color(red));
        }
        if self.logging {
            ui.label(RichText::new(tr("● logging")).color(red));
        }
        if self.recording() {
            ui.label(RichText::new(tr("● recording")).color(red));
        }
    }
}
