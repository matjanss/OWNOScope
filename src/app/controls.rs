//! Side panel with the instrument controls.

use super::screen::{math_label, trigger_text};
use super::ui_kit;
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

/// A label and its choices in a line that wraps where the words are long.
pub(super) fn line(ui: &mut Ui, label: impl Into<egui::WidgetText>, choices: impl FnOnce(&mut Ui)) {
    ui.horizontal_wrapped(|ui| {
        ui.label(label);
        choices(ui);
    });
}

/// What a trigger can wait for, with a hint for each; video only where it is to be had.
fn trigger_kinds(video: bool) -> Vec<(TrigKind, &'static str, &'static str)> {
    let mut kinds = vec![
        (TrigKind::Edge, tr("Edge"), ""),
        (TrigKind::Pulse, tr("Pulse"), tr("A pulse of a certain width; triggers at its end")),
        (
            TrigKind::Slope,
            tr("Slope"),
            tr("An edge that takes a certain time between two levels; triggers at the second"),
        ),
    ];
    if video {
        let hint = tr("The sync of an analog video signal on CH1. Not yet tried with one");
        kinds.push((TrigKind::Video, tr("Video"), hint));
    }
    kinds
}

/// The names of the two edges, or of the two polarities of a pulse.
fn edge_names(kind: TrigKind) -> [&'static str; 2] {
    if kind == TrigKind::Pulse { [tr("Positive"), tr("Negative")] } else { [tr("↑ Rising"), tr("↓ Falling")] }
}

/// The comparison and the time of a pulse width or an edge time.
fn width_choices(ui: &mut Ui, t: &mut TriggerSettings) {
    for (is, hint) in
        [(WidthIs::Longer, tr("Longer than")), (WidthIs::Equal, tr("About")), (WidthIs::Shorter, tr("Shorter than"))]
    {
        ui.selectable_value(&mut t.width_is, is, is.symbol()).on_hover_text(hint);
    }
}

/// A trigger level: dragged, typed or turned with the wheel.
fn level_field(ui: &mut Ui, level: &mut f64, vd: f64, unit: &'static str) -> egui::Response {
    let value = egui::DragValue::new(level).speed(vd * 0.02).custom_formatter(move |v, _| fmt_si(v, unit));
    let field = ui_kit::value_box(ui, LEVEL_BOX, value);
    if let Some(steps) = wheel_steps(ui, field.rect) {
        *level += steps as f64 * vd * 0.1;
    }
    field
}

/// The button that puts the level (or the two of a slope) where the signal is.
fn level_button(ui: &mut Ui, t: &mut TriggerSettings, meas: Option<ChanMeas>) {
    let (name, hint) = if t.kind == TrigKind::Slope {
        ("20/80 %", tr("20 % and 80 % of the signal"))
    } else {
        ("50 %", tr("Middle of the signal"))
    };
    if ui.small_button(name).on_hover_text(hint).clicked()
        && let Some(m) = meas
    {
        level_to_signal(t, m.vmin, m.vmax);
    }
}

/// One channel's trigger in a column of the Alternate tab.
fn condition_column(ui: &mut Ui, c: usize, t: &mut TriggerSettings, channel: &ChannelSettings, meas: Option<ChanMeas>) {
    let pal_label = |ui: &mut Ui, text: &str| ui.label(RichText::new(text).size(12.5));
    // Smaller than elsewhere: two columns share the card.
    ui.style_mut().override_font_id = Some(egui::FontId::proportional(12.5));
    // More room between a word and its control where the words are short enough.
    let long =
        ui.painter().layout_no_wrap(tr("Holdoff").into(), egui::FontId::proportional(12.5), egui::Color32::WHITE);
    let gap = if long.size().x <= 50.0 { 10.0 } else { 6.0 };
    egui::Grid::new(("alt", c)).num_columns(2).spacing([gap, 6.0]).min_col_width(0.0).show(ui, |ui| {
        pal_label(ui, tr("Type"));
        // Only CH1 can wait for video.
        let kinds = trigger_kinds(c == 0);
        let chosen = kinds.iter().find(|k| k.0 == t.kind).map_or("", |k| k.1);
        drop_down(ui, "type", chosen, |ui| {
            for (kind, name, hint) in kinds {
                let r = ui.selectable_value(&mut t.kind, kind, name);
                if !hint.is_empty() {
                    r.on_hover_text(hint);
                }
            }
        });
        ui.end_row();

        if t.kind == TrigKind::Video {
            video_rows(ui, t);
        } else {
            let [up, down] = edge_names(t.kind);
            pal_label(ui, if t.kind == TrigKind::Pulse { tr("Pulse") } else { tr("Edge") });
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.selectable_value(&mut t.slope, Slope::Rising, up);
                ui.selectable_value(&mut t.slope, Slope::Falling, down);
            });
            ui.end_row();

            if t.kind != TrigKind::Edge {
                pal_label(ui, if t.kind == TrigKind::Pulse { tr("Width") } else { tr("Time") });
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    width_choices(ui, t);
                });
                ui.end_row();
                ui.label("");
                ui_kit::value_box(ui, COLUMN_BOX, time_value(&mut t.width, WIDTH_RANGE));
                ui.end_row();
            }

            let (vd, unit) = (channel.vdiv(), channel.unit());
            pal_label(ui, tr("Level"));
            level_field(ui, &mut t.level, vd, unit);
            ui.end_row();
            if t.kind == TrigKind::Slope {
                ui.label("");
                level_field(ui, &mut t.level2, vd, unit).on_hover_text(tr("The other level"));
                ui.end_row();
            }
            ui.label("");
            level_button(ui, t, meas);
            ui.end_row();
        }

        pal_label(ui, tr("Holdoff"));
        holdoff_field(ui, &mut t.holdoff);
        ui.end_row();
    });
}

/// A button of a column's width with a list under it. A button of our own, not a
/// `ComboBox`: it keeps to its width.
fn drop_down(ui: &mut Ui, id: &str, chosen: &str, list: impl FnOnce(&mut Ui)) {
    ui.push_id(id, |ui| {
        let button = ui_kit::choice_button(ui, COLUMN_BOX, chosen);
        egui::Popup::menu(&button).show(list);
    });
}

/// What a video trigger waits for: two rows of a grid of two columns.
fn video_rows(ui: &mut Ui, t: &mut TriggerSettings) {
    ui.label(RichText::new(tr("Standard")).size(12.5));
    drop_down(ui, "standard", tr(t.standard.label()), |ui| {
        for standard in VideoStandard::ALL {
            ui.selectable_value(&mut t.standard, standard, tr(standard.label()));
        }
    });
    ui.end_row();
    ui.label(RichText::new(tr("Sync")).size(12.5));
    ui.vertical(|ui| {
        drop_down(ui, "vsync", tr(t.sync.label()), |ui| {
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

fn holdoff_field(ui: &mut Ui, holdoff: &mut f64) {
    ui_kit::value_box(ui, COLUMN_BOX, time_value(holdoff, HOLDOFF_RANGE))
        .on_hover_text(tr("After a trigger the scope ignores the next for this long: set it longer than a \
         burst to trigger on its first edge. Drag, or type such as 200 us"));
}

fn holdoff_row(ui: &mut Ui, holdoff: &mut f64) {
    line(ui, tr("Holdoff"), |ui| holdoff_field(ui, holdoff));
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

/// A cut-off frequency: typed, dragged or picked from the list. Fills the width left.
fn cutoff_field(ui: &mut Ui, id: (&str, usize), hz: &mut f64) {
    let name = |hz: f64| if hz > 0.0 { fmt_knob(hz, "Hz") } else { tr("Off").into() };
    const LIST: f32 = 14.0;
    ui.spacing_mut().item_spacing.x = 3.0;
    // Small enough that "12.35 kHz" fits beside its label on the narrow card.
    ui.style_mut().override_font_id = Some(egui::FontId::proportional(12.5));
    let width = (ui.available_width() - LIST - 3.0).max(40.0);
    let speed = (*hz * 0.01).max(1.0);
    let drag = egui::DragValue::new(hz)
        .speed(speed)
        .range(0.0..=50e6)
        .custom_formatter(|v, _| name(v))
        .custom_parser(bode_window::parse_frequency);
    ui_kit::value_box(ui, width, drag);
    ui.push_id(id, |ui| {
        let list = ui_kit::choice_button(ui, LIST, "");
        egui::Popup::menu(&list).show(|ui| {
            for preset in LOW_PASS {
                ui.selectable_value(hz, preset, name(preset));
            }
        });
    });
}

/// The software filter of a channel and its cut-off, or the two of a band. `rows` says
/// how many cut-off rows to leave room for, so that the two cards line up.
fn filter_rows(ui: &mut Ui, pal: &theme::Palette, c: usize, ch: &mut ChannelSettings, rows: usize) {
    let label = |ui: &mut Ui, text: &str| ui.label(RichText::new(text).size(12.5).color(pal.ink2));
    ui.horizontal(|ui| {
        label(ui, tr("Filter"));
        ui.push_id(("filter", c), |ui| {
            let width = ui.available_width().floor();
            let button = ui_kit::choice_button(ui, width, tr(ch.filter.label()))
                .on_hover_text(tr("Software filter, without phase shift: 3 dB down at its cut-off"));
            egui::Popup::menu(&button).show(|ui| {
                for f in Filter::ALL {
                    ui.selectable_value(&mut ch.filter, f, tr(f.label()));
                }
            });
        });
    });
    let band = ch.filter.is_band();
    ui.horizontal(|ui| {
        label(ui, if band { tr("From") } else { tr("Cut-off") });
        cutoff_field(ui, ("cutoff", c), &mut ch.low_pass);
    });
    if band {
        ui.horizontal(|ui| {
            label(ui, tr("To"));
            cutoff_field(ui, ("upper", c), &mut ch.upper);
        });
    } else if rows > 1 {
        ui.allocate_space(vec2(0.0, ui_kit::HEIGHT));
    }
}

/// A line of words with a switch at its right end.
fn toggle_line(ui: &mut Ui, pal: &theme::Palette, text: &str, on: &mut bool) -> egui::Response {
    ui.horizontal(|ui| {
        ui.label(text);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui_kit::toggle(ui, pal, on)).inner
    })
    .inner
}

/// Height of the two channel cards, so that they line up.
const CARD_HEIGHT: f32 = 240.0;
/// Widths of the boxes that hold a level and a position: fixed, so that no value moves
/// anything or makes the panel wider.
const LEVEL_BOX: f32 = 76.0;
const POS_BOX: f32 = 66.0;
/// Width of the boxes in the two columns of the Alternate tab.
const COLUMN_BOX: f32 = 62.0;
/// Width of the box that a probe ratio is typed into.
const PROBE_BOX: f32 = 40.0;

/// The three tabs of the Trigger card.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum TriggerTab {
    Regular,
    Alternate,
    Software,
}

/// Position of a channel's zero line, in divisions from the middle.
fn offset_value(div: &mut f64) -> egui::DragValue<'_> {
    egui::DragValue::new(div).range(-4.0..=4.0).speed(0.03).fixed_decimals(2).suffix(" div")
}

/// A typed probe ratio, such as "10", "×2,5" or "x100"; `None` if it is not one.
fn parse_ratio(text: &str) -> Option<f64> {
    let number = text.trim().trim_start_matches(['×', 'x', 'X']).trim().replace(',', ".");
    let ratio: f64 = number.parse().ok()?;
    (ratio.is_finite() && ratio > 0.0).then(|| ratio.clamp(*PROBE_RANGE.start(), *PROBE_RANGE.end()))
}

/// The probe's ratio: the usual ones from a list, any other typed into the box beside it.
fn probe_choice(ui: &mut Ui, c: usize, probe: &mut f64) {
    let number = |p: f64| format!("{}", (p * 1e4).round() / 1e4);
    let name = |p: f64| format!("×{}", number(p));
    ui.push_id(("probe", c), |ui| {
        let gap = ui.spacing().item_spacing.x;
        let width = (ui.available_width() - PROBE_BOX - gap).max(40.0);
        let button = ui_kit::choice_button(ui, width, &name(*probe));
        egui::Popup::menu(&button).show(|ui| {
            for p in PROBES {
                ui.selectable_value(probe, p, name(p));
            }
        });
        // What is typed is kept until the box is left: Enter or a click takes it,
        // Escape does not.
        let id = ui.scope_id().with("typed");
        let typed = ui.data(|d| d.get_temp::<String>(id));
        let mut text = typed.unwrap_or_else(|| number(*probe));
        let edit = egui::TextEdit::singleline(&mut text)
            .id(id)
            .desired_width(PROBE_BOX - 8.0)
            .margin(egui::Margin::symmetric(4, 3))
            .align(egui::Align2::CENTER_CENTER);
        let field = ui
            .add_sized(vec2(PROBE_BOX, ui_kit::HEIGHT - 4.0), edit)
            .on_hover_text(tr("Any ratio: type it and press Enter"));
        if field.has_focus() {
            ui.data_mut(|d| d.insert_temp(id, text));
        } else {
            if field.lost_focus()
                && !ui.input(|i| i.key_pressed(egui::Key::Escape))
                && let Some(ratio) = parse_ratio(&text)
                && text != number(*probe)
            {
                *probe = ratio;
            }
            ui.data_mut(|d| d.remove::<String>(id));
        }
    });
}

/// "Probe", its list and its box: on one line, or the word above where it is too long.
fn probe_row(ui: &mut Ui, pal: &theme::Palette, c: usize, probe: &mut f64) {
    let word = RichText::new(tr("Probe")).size(12.5).color(pal.ink2);
    let font = egui::FontId::proportional(12.5);
    let long = ui.painter().layout_no_wrap(tr("Probe").to_string(), font, pal.ink2).size().x;
    let gap = ui.spacing().item_spacing.x;
    // The list needs 46 points for "×1000".
    if long + 46.0 + PROBE_BOX + 2.0 * gap <= ui.available_width() {
        ui.horizontal(|ui| {
            ui.label(word);
            probe_choice(ui, c, probe);
        });
    } else {
        ui.label(word);
        ui.horizontal(|ui| probe_choice(ui, c, probe));
    }
}

impl OscApp {
    pub(super) fn channel_box(&mut self, ui: &mut Ui, c: usize) {
        let pal = self.ui_pal();
        let color = self.ui_colours().ch(c);
        let cut_rows = if self.st().ch.iter().any(|ch| ch.filter.is_band()) { 2 } else { 1 };
        let t = &self.st().trigger;
        let selected = !t.external && !t.alternate && t.source == c;
        let before = self.s.settings.ch[c];
        let mut load = false;
        ui_kit::plain_card(ui, pal, selected, CARD_HEIGHT, |ui| {
            let ch = &mut self.s.settings.ch[c];
            ui.horizontal(|ui| {
                ui_kit::badge(ui, &(c + 1).to_string(), if ch.on { color } else { pal.ink2 });
                let title = format!("CH{}", c + 1);
                ui.label(RichText::new(title).semibold().color(if ch.on { pal.ink } else { pal.ink2 }));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui_kit::toggle(ui, pal, &mut ch.on).on_hover_text(tr(
                        "Off: the scope stops sampling this channel and nothing of it is shown or measured",
                    ));
                    let dots = ui_kit::dots_button(ui, pal, tr("More settings"));
                    ui_kit::popup(&dots, |ui| {
                        Self::channel_more(ui, pal, c, ch, &mut load, &mut self.s.correction[c]);
                    });
                });
            });
            // Off: all stays in sight, greyed.
            ui.add_enabled_ui(ch.on, |ui| {
                let (scale, unit) = (ch.scale(), ch.unit());
                let auto = &mut self.s.auto_range[c];
                let rect = ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    ui.spacing_mut().button_padding.x = 4.0;
                    let word = tr("Auto");
                    let font = egui::FontId::proportional(13.0);
                    let chip = ui.painter().layout_no_wrap(word.into(), font, pal.ink).size().x + 8.0;
                    let width = ui.available_width() - chip - 3.0;
                    let rect = ui_kit::stepper(ui, pal, ("vdiv", c), width, &mut ch.vdiv_idx, VDIV.len(), |i| {
                        fmt_knob(VDIV[i] * scale, unit)
                    });
                    ui_kit::chip(ui, pal, auto, word).on_hover_text(tr(
                        "Auto range: while running, change volts/div and position when the signal outgrows the screen, \
                     leaves it, or stays much smaller",
                    ));
                    rect
                });
                if ch.on {
                    wheel_index(ui, rect.inner, &mut ch.vdiv_idx, VDIV.len());
                }
                ui_kit::segmented_wide(
                    ui,
                    pal,
                    &mut ch.coupling,
                    &[
                        (Coupling::DC, RichText::new(tr("DC"))),
                        (Coupling::AC, RichText::new(tr("AC"))),
                        (Coupling::GND, RichText::new(tr("GND"))),
                    ],
                );
                probe_row(ui, pal, c, &mut ch.probe);
                filter_rows(ui, pal, c, ch, cut_rows);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(tr("Pos")).size(12.5).color(pal.ink2));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let zero = egui::Button::new("0").min_size(vec2(22.0, 22.0));
                        if ui.add(zero).on_hover_text(tr("Centre the 0 V line")).clicked() {
                            ch.offset_div = 0.0;
                        }
                        ui_kit::value_box(ui, POS_BOX, offset_value(&mut ch.offset_div));
                    });
                });
                ui.spacing_mut().slider_width = ui.available_width();
                ui.add(egui::Slider::new(&mut ch.offset_div, -4.0..=4.0).show_value(false));
            });
        });
        self.follow_scale(c, before);
        if load {
            self.load_correction(c);
        }
    }

    /// The settings of a channel that are changed rarely, in its "..." menu.
    fn channel_more(
        ui: &mut Ui,
        pal: &theme::Palette,
        c: usize,
        ch: &mut ChannelSettings,
        load: &mut bool,
        correction: &mut Option<Arc<crate::correction::Correction>>,
    ) {
        egui::Grid::new(("chgrid", c)).num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
            ui.label(tr("Name"));
            let mut text = ch.name.as_str().to_string();
            let edit = egui::TextEdit::singleline(&mut text)
                .desired_width(150.0)
                .margin(egui::Margin::symmetric(6, 4))
                .align(egui::Align2::LEFT_CENTER)
                .hint_text(tr("for the screen"));
            if ui.add(edit).changed() {
                ch.name = Name::new(&text);
            }
            ui.end_row();

            ui.label(tr("Invert"));
            ui.horizontal(|ui| {
                let mut on = ch.invert;
                if ui_kit::toggle(ui, pal, &mut on).on_hover_text(tr("Turn the signal upside down")).changed() {
                    ch.invert = on;
                }
            });
            ui.end_row();

            ui.label(tr("Correction")).on_hover_text(tr(
                "Take a probe's or cable's frequency response out of the signal, from a curve the Bode plot \
                 saved or measured",
            ));
            ui.horizontal(|ui| {
                if let Some(curve) = correction.as_ref() {
                    let (from, to) = curve.range();
                    ui.label(format!("{} to {}", fmt_si(from, "Hz"), fmt_si(to, "Hz")));
                    if ui.small_button(tr("Off")).on_hover_text(tr("Forget the curve")).clicked() {
                        *correction = None;
                    }
                } else {
                    *load = ui.small_button(tr("Load…")).clicked();
                }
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
                    egui::ComboBox::from_id_salt(("sensitivity", c)).width(40.0).selected_text("").show_ui(ui, |ui| {
                        for v in SENSITIVITIES {
                            let text = format!("{}  ({} shunt)", name(v), fmt_knob(v, "Ω"));
                            ui.selectable_value(&mut ch.volts_per_amp, v, text);
                        }
                    });
                });
                ui.end_row();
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
        let pal = self.ui_pal();
        let rate = self.sample_rate();
        let roll = self.opened.is_none() && self.st().roll();
        let live = self.opened.is_none();
        ui_kit::plain_card(ui, pal, false, 0.0, |ui| {
            let st = &mut self.s.settings;
            ui.horizontal(|ui| {
                ui.label(icons::text(icons::CLOCK, 15.0).color(pal.ink2));
                ui.label(RichText::new(tr("Timebase")).semibold());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let mut how = fmt_si(rate, "S/s");
                    let mut about = None;
                    if st.acquire == Acquire::HighRes && live {
                        let width = st.smoothing();
                        // Where a mean of this many samples is 3 dB down.
                        let (short, long) = match width {
                            1 => (tr("1 (off here)").to_string(), tr("1 (off here)").to_string()),
                            _ => {
                                let to = fmt_si(0.443 * rate / width as f64, "Hz");
                                (width.to_string(), format!("{width}, to {to}"))
                            }
                        };
                        how = format!("{how} · {} {short}", tr("Mean of"));
                        let why =
                            tr("Samples per mean and the bandwidth left. A screen with few samples, at the fast \
                                      timebases, allows less.");
                        about = Some(format!("{} {long}\n{why}", tr("Mean of")));
                    }
                    let shown = ui.add(egui::Label::new(RichText::new(how).size(12.0).color(pal.ink2)).truncate());
                    if let Some(about) = about {
                        shown.on_hover_text(about);
                    }
                });
            });
            ui.horizontal(|ui| {
                let rect =
                    ui_kit::stepper(ui, pal, "tdiv", 136.0, &mut st.tdiv_idx, TDIV.len(), |i| fmt_knob(TDIV[i], "s"));
                wheel_index(ui, rect, &mut st.tdiv_idx, TDIV.len());
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.add_space(2.0);
                ui.label(RichText::new(tr("Pos")).size(12.5).color(pal.ink2));
                let mut pct = st.hpos * 100.0;
                ui.spacing_mut().slider_width = (ui.available_width() - 54.0).max(24.0);
                let mut changed = ui.add(egui::Slider::new(&mut pct, 0.0..=100.0).show_value(false)).changed();
                let value = egui::DragValue::new(&mut pct).range(0.0..=100.0).speed(0.4).fixed_decimals(0).suffix(" %");
                changed |= ui_kit::value_box(ui, 48.0, value).changed();
                if changed {
                    st.hpos = pct / 100.0;
                }
            });
            Self::acquire_line(ui, pal, st, roll);
        });
    }

    /// How the captures are taken and averaged: the timebase card's second line.
    fn acquire_line(ui: &mut Ui, pal: &theme::Palette, st: &mut Settings, roll: bool) {
        let label = |ui: &mut Ui, text: &str| ui.label(RichText::new(text).size(12.5).color(pal.ink2));
        // One line, or two where the words are too long for that.
        let words: f32 = [tr("Acquire"), tr("Average")]
            .iter()
            .map(|word| {
                let font = egui::FontId::proportional(12.5);
                ui.painter().layout_no_wrap(word.to_string(), font, pal.ink2).size().x
            })
            .sum();
        // The two boxes with their arrows, and the gaps.
        let one = words + 112.0 + 50.0 + 18.0 <= ui.available_width();
        let acquire = |ui: &mut Ui, st: &mut Settings| {
            label(ui, tr("Acquire"));
            ui.push_id("acquire", |ui| {
                let button = ui_kit::choice_button(ui, 112.0, tr(st.acquire.label()));
                egui::Popup::menu(&button).show(|ui| {
                    for a in Acquire::ALL {
                        let hint = match a {
                            Acquire::Sample => tr("One reading for each sample"),
                            Acquire::Peak => tr("The highest and lowest reading of every pair of samples, so that \
                                     short pulses show at slow timebases. Nothing changes at 5 µs/div \
                                     and faster, where no reading is left out."),
                            Acquire::HighRes => {
                                tr("Each sample is the mean of up to 16 neighbours: less noise and finer \
                                     steps, but fast changes are rounded off. Done by this program.")
                            }
                        };
                        ui.selectable_value(&mut st.acquire, a, tr(a.label())).on_hover_text(hint);
                    }
                });
            });
        };
        let average = |ui: &mut Ui, st: &mut Settings| {
            label(ui, tr("Average"));
            // The box says only the number; the list says what it counts.
            let short = |n: u16| if n > 1 { n.to_string() } else { tr("Off").into() };
            let name = |n: u16| if n > 1 { fill(tr("{} captures"), &[&n]) } else { tr("Off").into() };
            let peak = st.peak();
            ui.add_enabled_ui(!roll && !peak, |ui| {
                ui.push_id("average", |ui| {
                    let shown = if roll || peak { short(1) } else { short(st.average) };
                    let button = ui_kit::choice_button(ui, 50.0, &shown)
                        .on_hover_text(tr("Mean of the last triggered captures: less noise on a repeating signal"))
                        .on_disabled_hover_text(tr("Not in roll mode (500 ms/div and slower) or with peak detect"));
                    egui::Popup::menu(&button).show(|ui| {
                        for n in AVERAGES {
                            ui.selectable_value(&mut st.average, n, name(n));
                        }
                    });
                });
            });
        };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            acquire(ui, st);
            if one {
                average(ui, st);
            }
        });
        if !one {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                average(ui, st);
            });
        }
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

    pub(super) fn trigger_tab(&self) -> TriggerTab {
        if self.trigger_soft {
            TriggerTab::Software
        } else if self.st().trigger.alternate {
            TriggerTab::Alternate
        } else {
            TriggerTab::Regular
        }
    }

    /// The software tab picks from the captures of the scope's trigger: it leaves that
    /// one as it is.
    pub(super) fn choose_trigger_tab(&mut self, tab: TriggerTab) {
        self.trigger_soft = tab == TriggerTab::Software;
        let t = &mut self.s.settings.trigger;
        match tab {
            TriggerTab::Regular => t.alternate = false,
            TriggerTab::Alternate => (t.external, t.alternate) = (false, true),
            TriggerTab::Software => {}
        }
        if tab != TriggerTab::Software {
            self.drawing_trigger_zone = false;
        }
    }

    pub(super) fn trigger_box(&mut self, ui: &mut Ui) {
        let pal = self.ui_pal();
        ui_kit::plain_card(ui, pal, false, 0.0, |ui| {
            let meas = self.analysis.meas;
            ui.horizontal(|ui| {
                ui_kit::badge(ui, "T", pal.trigger);
                ui.label(RichText::new(tr("Trigger")).semibold());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let dots = ui_kit::dots_button(ui, pal, tr("More settings"));
                    ui_kit::popup(&dots, |ui| self.trigger_more(ui));
                    let (word, long) = self.trigger_state();
                    let (mut text, mut tip) = (word.to_string(), long.to_string());
                    if self.soft_on {
                        text.push_str(" · SW");
                        tip = format!("{tip} {}", tr("+ software"));
                    }
                    tip = format!("{tip}\n{}", trigger_text(self.st()));
                    ui_kit::state_chip(ui, pal, &text, pal.trigger).on_hover_text(tip);
                });
            });
            let mut tab = self.trigger_tab();
            let tabs = [
                (TriggerTab::Regular, RichText::new(tr("Regular"))),
                (TriggerTab::Alternate, RichText::new(tr("Alternate"))),
                (TriggerTab::Software, RichText::new(tr("Software"))),
            ];
            if ui_kit::segmented_wide(ui, pal, &mut tab, &tabs) {
                self.choose_trigger_tab(tab);
            }
            match tab {
                TriggerTab::Regular => self.regular_trigger(ui, meas),
                TriggerTab::Alternate => self.alternate_trigger(ui, meas),
                TriggerTab::Software => self.software_trigger(ui),
            }
        });
    }

    /// Source, type, edge, mode and level.
    fn regular_trigger(&mut self, ui: &mut Ui, meas: [Option<ChanMeas>; 2]) {
        let pal = self.ui_pal();
        let colours = self.ui_colours();
        let st = &mut self.s.settings;
        // Row 1: the source.
        let mut src = if st.trigger.external { 2 } else { st.trigger.source };
        let options = [
            (0, RichText::new("CH1").color(colours.ch(0))),
            (1, RichText::new("CH2").color(colours.ch(1))),
            (2, RichText::new(tr("Ext"))),
        ];
        if ui_kit::segmented_wide(ui, pal, &mut src, &options) {
            match src {
                2 => st.trigger.external = true,
                c => {
                    st.set_trigger_source(c);
                    st.trigger.external = false;
                }
            }
        }
        // Row 2: the type. The external input has only edges.
        let external = st.trigger.external;
        let kinds: Vec<_> = trigger_kinds(st.ch[0].on && !external)
            .into_iter()
            .map(|(kind, name, _)| (kind, RichText::new(name)))
            .collect();
        ui.add_enabled_ui(!external, |ui| {
            // Choosing video moves the source to CH1.
            ui_kit::segmented_wide(ui, pal, &mut st.trigger.kind, &kinds);
        });
        // Row 3: the edge (or the polarity of a pulse).
        let video = st.trigger.kind == TrigKind::Video;
        if !video {
            let [up, down] = edge_names(st.trigger.kind);
            ui.horizontal(|ui| {
                ui_kit::segmented_wide(
                    ui,
                    pal,
                    &mut st.trigger.slope,
                    &[(Slope::Rising, RichText::new(up)), (Slope::Falling, RichText::new(down))],
                );
            });
        }
        // Row 4: the mode.
        self.trigger_mode(ui);
        // Row 5: the level, and the other one of a slope.
        let st = &mut self.s.settings;
        if !video && !st.trigger.external {
            let source = st.trigger.source;
            let channel = st.ch[source];
            let (vd, unit) = (channel.vdiv(), channel.unit());
            let slope = st.trigger.kind == TrigKind::Slope;
            let button = if slope { 62.0 } else { 42.0 };
            for second in [false, true] {
                if second && !slope {
                    break;
                }
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.spacing_mut().button_padding.x = 3.0;
                    let word = RichText::new(tr("Level")).size(12.5);
                    // The second row keeps its sliders under the first.
                    ui.label(word.color(if second { egui::Color32::TRANSPARENT } else { pal.ink2 }));
                    let t = &mut st.trigger;
                    ui.spacing_mut().slider_width = (ui.available_width() - LEVEL_BOX - button - 12.0).max(30.0);
                    let level = if second { &mut t.level2 } else { &mut t.level };
                    ui.add(egui::Slider::new(level, -5.0 * vd..=5.0 * vd).show_value(false));
                    level_field(ui, level, vd, unit);
                    if !second {
                        level_button(ui, t, meas[source]);
                    }
                });
            }
        }
        // The widths and the video settings are behind the dots: say what is set.
        if st.trigger.kind != TrigKind::Edge && !st.trigger.external {
            ui.add(egui::Label::new(RichText::new(trigger_text(st)).size(11.5).color(pal.ink2)).truncate());
        }
    }

    pub(super) fn trigger_mode(&mut self, ui: &mut Ui) {
        ui_kit::segmented_wide(
            ui,
            self.ui_pal(),
            &mut self.s.settings.trigger.mode,
            &[
                (TrigMode::Auto, RichText::new(tr("Auto"))),
                (TrigMode::Normal, RichText::new(tr("Normal"))),
                (TrigMode::Single, RichText::new(tr("Single"))),
            ],
        );
    }

    /// The mode, and what each channel waits for.
    fn alternate_trigger(&mut self, ui: &mut Ui, meas: [Option<ChanMeas>; 2]) {
        let pal = self.ui_pal();
        let colours = self.ui_colours();
        let small = |text: &str| RichText::new(text).size(12.0).color(pal.ink2);
        ui.label(small(tr("Alternate: each channel has its trigger of its own.")));
        self.trigger_mode(ui);
        let st = &mut self.s.settings;
        if !st.alternating() {
            let why = tr("Needs both channels on, and a timebase faster than roll mode.");
            ui.label(RichText::new(why).size(12.0).color(pal.overload));
        }
        ui.columns(2, |columns| {
            for (c, ui) in columns.iter_mut().enumerate() {
                ui.label(RichText::new(format!("CH{}", c + 1)).color(colours.ch(c)).semibold());
                let channel = st.ch[c];
                st.edit_trigger_of(c, |t| ui.push_id(c, |ui| condition_column(ui, c, t, &channel, meas[c])));
            }
        });
        ui.label(small(tr("Each trace has its own trigger point: there is no timing between them.")));
    }

    /// Everything else about the trigger, in its card's "..." menu.
    fn trigger_more(&mut self, ui: &mut Ui) {
        let regular = self.trigger_tab() == TriggerTab::Regular;
        let st = &mut self.s.settings;
        ui.set_max_width(300.0);
        let auto_level = &mut self.s.auto_level;
        if regular && st.trigger.external {
            holdoff_row(ui, &mut st.trigger.holdoff);
            ui.label(
                RichText::new(tr("The multi port is the trigger input. Not tried with a signal on it.")).weak().small(),
            );
        } else if regular {
            let t = &mut st.trigger;
            if t.kind == TrigKind::Video {
                egui::Grid::new("video").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| video_rows(ui, t));
            } else if t.kind != TrigKind::Edge {
                line(ui, if t.kind == TrigKind::Pulse { tr("Width") } else { tr("Edge time") }, |ui| {
                    width_choices(ui, t);
                    ui_kit::value_box(ui, LEVEL_BOX, time_value(&mut t.width, WIDTH_RANGE));
                });
            }
            holdoff_row(ui, &mut t.holdoff);
            ui.checkbox(auto_level, tr("Keep on the signal")).on_hover_text(tr(
                "While running, move the level back to the middle of the signal when it has left it",
            ));
        }
        ui.label(RichText::new(tr("Tip: drag the orange marker on the right edge of the screen.")).weak().small());
        ui.separator();
        self.multi_row(ui);
    }

    /// Which readings to show, statistics, and the delay measurement: the menu of the
    /// measurements card.
    pub(super) fn measure_settings(&mut self, ui: &mut Ui) {
        let pal = self.ui_pal();
        let colours = self.ui_colours();
        ui.set_width(300.0);
        ui.label(RichText::new(tr("Show")).size(12.0).color(pal.ink2));
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            for m in Metric::ALL {
                let mut on = self.s.metrics.contains(&m);
                if ui_kit::chip(ui, pal, &mut on, tr(m.label())).changed() {
                    // Keep the table in the fixed order.
                    self.s.metrics = Metric::ALL
                        .into_iter()
                        .filter(|&x| if x == m { on } else { self.s.metrics.contains(&x) })
                        .collect();
                }
            }
        });
        if ui.small_button(tr("Standard set")).clicked() {
            self.s.metrics = Metric::defaults();
        }
        ui.separator();
        toggle_line(ui, pal, tr("Statistics"), &mut self.s.statistics)
            .on_hover_text(tr("Mean, extremes and spread of every reading over the triggered captures"));
        let d = self.s.delay;
        let name = fill(
            tr("Delay measurement CH{}{} → CH{}{}"),
            &[&(d.from_ch + 1), &d.from_slope.symbol(), &(d.to_ch + 1), &d.to_slope.symbol()],
        );
        toggle_line(ui, pal, &name, &mut self.s.delay_shown);
        if !self.s.delay_shown {
            return;
        }
        let before = self.s.delay;
        let d = &mut self.s.delay;
        egui::Grid::new("dgrid").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
            for (label, ch, slope) in
                [(tr("From"), &mut d.from_ch, &mut d.from_slope), (tr("To next"), &mut d.to_ch, &mut d.to_slope)]
            {
                ui.label(RichText::new(label).color(pal.ink2));
                ui.horizontal(|ui| {
                    ui_kit::segmented(
                        ui,
                        pal,
                        ch,
                        &[
                            (0, RichText::new(tr("CH1")).color(colours.ch(0))),
                            (1, RichText::new(tr("CH2")).color(colours.ch(1))),
                        ],
                    );
                    ui_kit::segmented(
                        ui,
                        pal,
                        slope,
                        &[(Slope::Rising, RichText::new("↑")), (Slope::Falling, RichText::new("↓"))],
                    );
                });
                ui.end_row();
            }
        });
        ui.label(
            RichText::new(tr("Edge nearest the trigger point → next edge, both at 50 % of the signal. Statistics collect over every triggered capture."))
                .weak()
                .small(),
        );
        if *d != before {
            self.reset_statistics();
        }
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
        ui_kit::card(ui, self.ui_pal(), "Math & cursors", RichText::new(tr("Math & cursors")).semibold(), true, |ui| {
            // Long words must still fit the panel.
            ui.spacing_mut().button_padding.x = 3.0;
            egui::Grid::new("mgrid").num_columns(2).spacing([6.0, 4.0]).show(ui, |ui| {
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
                        ui.selectable_value(&mut self.s.cursor_ch, 0, RichText::new(tr("CH1")).color(colours.ch(0)));
                        ui.selectable_value(&mut self.s.cursor_ch, 1, RichText::new(tr("CH2")).color(colours.ch(1)));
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
                ui.checkbox(&mut self.s.gate, tr("Measure between them"))
                    .on_hover_text(tr("Readings, statistics, delay and spectrum use only this stretch of the signal"));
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
        ui_kit::card(ui, self.ui_pal(), "Views", RichText::new(tr("Views")).semibold(), cfg!(test), |ui| {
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
        ui_kit::card(
            ui,
            self.ui_pal(),
            "Scope connection",
            RichText::new(tr("Scope connection")).semibold(),
            cfg!(test),
            |ui| {
                ui.horizontal_wrapped(|ui| {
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
                ui.horizontal_wrapped(|ui| {
                    if ui.button(tr("Use other file…")).clicked() {
                        self.pick_firmware();
                    }
                    if self.s.firmware_override.is_some() && ui.button(tr("Use the standard one")).clicked() {
                        self.s.firmware_override = None;
                        *self.shared.firmware.lock().unwrap() = None;
                    }
                });
            },
        );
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
            let mut out = ctx.run_ui(input, |ui| wheel_index(ui, area, &mut idx, 10));
            out.textures_delta.clear();
            assert_eq!(idx, want, "{pointer:?} {scroll}");
        }
    }
}
