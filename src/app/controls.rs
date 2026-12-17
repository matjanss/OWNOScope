//! Side panel with the instrument controls.

use super::screen::{math_label, trigger_text};
use super::ui_kit;
use super::*;
use crate::lang::{fill, tr};
use crate::limits::Limits;
use crate::measure::ChanMeas;
use crate::settings::MAX_CHANNELS;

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

/// The scope's channels as choices, in their colours.
pub(super) fn channel_options(settings: &Settings, colours: display::Colours) -> Vec<(usize, RichText)> {
    (0..settings.channels()).map(|c| (c, RichText::new(settings.channel_label(c)).color(colours.ch(c)))).collect()
}

/// The same for a setting that holds the channel chosen.
pub(super) fn stored_channel_options(settings: &Settings, colours: display::Colours) -> Vec<(Chan, RichText)> {
    channel_options(settings, colours).into_iter().map(|(c, name)| (Chan::of(c), name)).collect()
}

/// The channels and, while there is one (or it is chosen), the math trace, as sources
/// of a spectrum; with a hint for each.
pub(super) fn spectrum_sources(
    channels: Vec<(usize, RichText)>,
    colours: display::Colours,
    math: MathOp,
    chosen: usize,
) -> (Vec<(usize, RichText)>, [&'static str; 3]) {
    let mut options = channels;
    if math != MathOp::Off || chosen == MATH_CURSOR {
        options.push((MATH_CURSOR, RichText::new(tr("Math")).color(colours.math())));
    }
    let hint = tr("Products, quotients and logic give mixing products and edge harmonics, easy to mistake for noise");
    (options, ["", "", hint])
}

/// A label and its choices in a line that wraps where the words are long.
pub(super) fn line(ui: &mut Ui, label: impl Into<egui::WidgetText>, choices: impl FnOnce(&mut Ui)) {
    ui.horizontal_wrapped(|ui| {
        ui.label(label);
        choices(ui);
    });
}

/// Why a choice is greyed: the scope that is open has no such thing.
pub(super) fn not_here() -> &'static str {
    tr("Not on this scope.")
}

/// Why nothing that needs every sample can be done with this scope.
pub(super) fn no_stream() -> &'static str {
    tr("This scope does not hand out every sample without gaps.")
}

/// What a trigger can wait for, with a hint for each and whether the scope has it;
/// video only where `video` says that its channel can be had.
fn trigger_kinds(limits: &Limits, video: bool) -> Vec<(TrigKind, &'static str, &'static str, bool)> {
    let mut kinds = vec![
        (TrigKind::Edge, tr("Edge"), ""),
        (TrigKind::Pulse, tr("Pulse"), tr("A pulse of a certain width; triggers at its end")),
        (
            TrigKind::Slope,
            tr("Slope"),
            tr("An edge that takes a certain time between two levels; triggers at the second"),
        ),
    ];
    if video || !limits.offers(TrigKind::Video) {
        let hint = tr("The sync of an analog video signal on CH1. Not yet tried with one");
        kinds.push((TrigKind::Video, tr("Video"), hint));
    }
    let offered = |(kind, name, hint)| match limits.offers(kind) {
        true => (kind, name, hint, true),
        false => (kind, name, not_here(), false),
    };
    kinds.into_iter().map(offered).collect()
}

/// The trigger input that is not a channel: on the VDS1022 a port with other uses too.
fn external_label(limits: &Limits) -> &'static str {
    if limits.multi_port { tr("Ext/Multi") } else { tr("Ext") }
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
    if t.kind == TrigKind::Slope {
        if ui.small_button("20/80 %").on_hover_text(tr("20 % and 80 % of the signal")).clicked()
            && let Some(m) = meas
        {
            level_to_signal(t, m.states.0, m.states.1);
        }
        return;
    }
    // Each press goes on to the next step, as long as the level is still the one the
    // last press set; a level changed by hand starts again at the first.
    let id = ui.scope_id().with("level steps");
    let (last, level) = ui.data(|d| d.get_temp::<(usize, f64)>(id)).unwrap_or((LEVEL_STEPS.len() - 1, f64::NAN));
    let next = if t.level == level { (last + 1) % LEVEL_STEPS.len() } else { 0 };
    let (name, part) = LEVEL_STEPS[next];
    let hint = tr("Level on the signal, in per cent of its swing from the middle (±100 % at its two levels): \
                   50 %, then 0 % (the middle), then −50 %");
    // As wide as the widest name, so that the panel keeps its width from press to press.
    let button = egui::Button::new(name).small().min_size(vec2(level_button_width(ui, t.kind), 0.0));
    if ui.add(button).on_hover_text(hint).clicked()
        && let Some(m) = meas
    {
        let (low, high) = m.states;
        t.level = (high + low) / 2.0 + part * (high - low) / 2.0;
        ui.data_mut(|d| d.insert_temp(id, (next, t.level)));
    }
}

/// The width of the level's button: that of its widest name, padding included.
fn level_button_width(ui: &Ui, kind: TrigKind) -> f32 {
    let font = egui::TextStyle::Button.resolve(ui.style());
    let names: &[&str] = match kind {
        TrigKind::Slope => &["20/80 %"],
        _ => &LEVEL_STEPS.map(|(n, _)| n),
    };
    let widest = names
        .iter()
        .map(|n| ui.fonts_mut(|f| f.layout_no_wrap(n.to_string(), font.clone(), Color32::PLACEHOLDER).size().x))
        .fold(0.0, f32::max);
    widest + 2.0 * ui.spacing().button_padding.x
}

/// What the trigger level's button sets, press after press: part of the signal's half
/// swing above its middle.
const LEVEL_STEPS: [(&str, f64); 3] = [("50 %", 0.5), ("0 %", 0.0), ("−50 %", -0.5)];

/// One channel's trigger in a column of the Alternate tab.
fn condition_column(ui: &mut Ui, c: usize, t: &mut TriggerSettings, st: &Settings, meas: Option<ChanMeas>) {
    let (channel, limits) = (&st.ch[c], &st.limits);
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
        let kinds = trigger_kinds(limits, c == 0);
        let chosen = kinds.iter().find(|k| k.0 == t.kind).map_or("", |k| k.1);
        drop_down(ui, "type", chosen, |ui| {
            for (kind, name, hint, offered) in kinds {
                let r = ui.add_enabled_ui(offered, |ui| ui.selectable_value(&mut t.kind, kind, name)).inner;
                if !hint.is_empty() {
                    r.on_hover_text(hint).on_disabled_hover_text(hint);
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
                ui_kit::value_box(ui, COLUMN_BOX, time_value(&mut t.width, limits.width()));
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
        holdoff_field(ui, &mut t.holdoff, limits);
        ui.end_row();
    });
}

/// A button of a column's width with a list under it. A button of our own, not a
/// `ComboBox`: it keeps to its width.
fn drop_down(ui: &mut Ui, id: &str, chosen: &str, list: impl FnOnce(&mut Ui)) {
    ui.push_id(id, |ui| {
        let button = ui_kit::choice_button(ui, COLUMN_BOX, chosen);
        ui_kit::drop_menu(&button).show(list);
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

fn holdoff_field(ui: &mut Ui, holdoff: &mut f64, limits: &Limits) {
    ui_kit::value_box(ui, COLUMN_BOX, time_value(holdoff, limits.holdoff()))
        .on_hover_text(tr("After a trigger the scope ignores the next for this long: set it longer than a \
         burst to trigger on its first edge. Drag, or type such as 200 us"));
}

fn holdoff_row(ui: &mut Ui, holdoff: &mut f64, limits: &Limits) {
    line(ui, tr("Holdoff"), |ui| holdoff_field(ui, holdoff, limits));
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

/// A typed cut-off, such as "12k", "2.5 MHz" or "0" (off); `None` if it is not one.
fn parse_cutoff(text: &str) -> Option<f64> {
    if text.trim().eq_ignore_ascii_case(tr("Off")) {
        return Some(0.0);
    }
    let hz = bode_window::parse_frequency(&text.replace(',', "."))?;
    (hz.is_finite() && hz >= 0.0).then(|| hz.min(50e6))
}

/// A cut-off frequency: typed into its box or picked from the box's list.
fn cutoff_box(ui: &mut Ui, id: (&str, usize), width: f32, hz: &mut f64) {
    let name = |hz: f64| if hz > 0.0 { fmt_knob(hz, "Hz") } else { tr("Off").into() };
    let shown = name(*hz);
    let (mut typed, mut picked) = (None, *hz);
    ui_kit::type_or_pick(
        ui,
        id,
        width,
        &shown,
        |text| typed = parse_cutoff(text),
        |ui| {
            for preset in LOW_PASS {
                ui.selectable_value(&mut picked, preset, name(preset));
            }
        },
    )
    .on_hover_text(tr("Type a value and press Enter, or pick one from the list"));
    *hz = typed.unwrap_or(picked);
}

/// The two letters that stand for a filter where its name has no room, the same in every
/// language.
fn filter_letters(filter: Filter) -> &'static str {
    match filter {
        Filter::LowPass => "LP",
        Filter::HighPass => "HP",
        Filter::BandPass => "BP",
        Filter::BandStop => "BS",
    }
}

/// The software filter of a channel and its cut-off on one line; a band has its upper
/// one on a second. `rows` says how many lines to leave room for, so that the two cards
/// line up.
fn filter_rows(ui: &mut Ui, pal: &theme::Palette, c: usize, ch: &mut ChannelSettings, rows: usize) {
    const KIND: f32 = 36.0;
    let label = |ui: &mut Ui, text: &str| ui.label(RichText::new(text).size(12.5).color(pal.ink2));
    let mut width = 0.0;
    ui.horizontal(|ui| {
        label(ui, tr("Filter"));
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.push_id(("filter", c), |ui| {
            let button = ui_kit::choice_button(ui, KIND, filter_letters(ch.filter)).on_hover_text(format!(
                "{}\n{}",
                tr(ch.filter.label()),
                tr("Software filter, without phase shift: 3 dB down at its cut-off")
            ));
            ui_kit::drop_menu(&button).show(|ui| {
                for f in Filter::ALL {
                    ui.selectable_value(&mut ch.filter, f, tr(f.label()));
                }
            });
        });
        width = ui.available_width().floor();
        cutoff_box(ui, ("cutoff", c), width, &mut ch.low_pass);
    });
    if ch.filter.is_band() {
        // The upper end, under the lower one.
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                cutoff_box(ui, ("upper", c), width, &mut ch.upper);
                label(ui, tr("To"));
            });
        });
    } else if rows > 1 {
        ui.allocate_space(vec2(0.0, ui_kit::HEIGHT - 2.0));
    }
}

fn coupling_name(way: Coupling) -> &'static str {
    match way {
        Coupling::AC => tr("AC"),
        Coupling::DC => tr("DC"),
        Coupling::GND => tr("GND"),
    }
}

/// The arrow, mark and name of a card that folds to one line; a click turns it.
pub(super) fn fold_head(
    ui: &mut Ui,
    pal: &theme::Palette,
    folded: &mut bool,
    mark: impl FnOnce(&mut Ui),
    title: &str,
    ink: Option<egui::Color32>,
    // False where the mark says enough and the name takes room from what follows.
    named: bool,
) {
    let head = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let caret = if *folded { icons::CARET_RIGHT } else { icons::CARET_DOWN };
        ui.label(icons::text(caret, 12.0).color(pal.ink2));
        mark(ui);
        let text = RichText::new(title).semibold();
        let text = match ink {
            Some(ink) => text.color(ink),
            None => text,
        };
        if named {
            ui.add(egui::Label::new(text).selectable(false));
        }
    });
    let click = ui.interact(head.response.rect, ui.scope_id().with(("fold", title)), Sense::click());
    click.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, title));
    if click.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        *folded = !*folded;
    }
}

/// The arrow at the bottom of a channel's card; true when clicked.
fn fold_arrow(ui: &mut Ui, pal: &theme::Palette, folded: bool) -> bool {
    let (icon, words) = match folded {
        true => (icons::CARET_DOWN, tr("Show more of the channels")),
        false => (icons::CARET_UP, tr("Show less of the channels")),
    };
    // Drawn by hand: a button is as high as a control, which wastes room here.
    let width = ui.available_width();
    let arrow = ui.vertical_centered(|ui| ui.allocate_exact_size(vec2(width.min(40.0), 12.0), Sense::click()).1).inner;
    let ink = if arrow.hovered() || arrow.has_focus() { pal.ink } else { pal.ink2 };
    let font = egui::FontId::new(12.0, icons::family());
    ui.painter().text(arrow.rect.center(), egui::Align2::CENTER_CENTER, icon, font, ink);
    arrow.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, words));
    arrow.on_hover_text(words).clicked()
}

/// A line of words with a switch at its right end.
fn toggle_line(ui: &mut Ui, pal: &theme::Palette, text: &str, on: &mut bool) -> egui::Response {
    ui.horizontal(|ui| {
        ui.label(text);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui_kit::toggle(ui, pal, on)).inner
    })
    .inner
}

/// Widths of the boxes that hold a level and a position: fixed, so that no value moves
/// anything or makes the panel wider.
const LEVEL_BOX: f32 = 76.0;
const POS_BOX: f32 = 66.0;
/// Width of the boxes in the two columns of the Alternate tab.
const COLUMN_BOX: f32 = 62.0;

/// The three tabs of the Trigger card.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum TriggerTab {
    Regular,
    Alternate,
    Software,
}

/// Position of a channel's zero line, in divisions from the middle.
fn offset_value(div: &mut f64, reach: f64) -> egui::DragValue<'_> {
    egui::DragValue::new(div).range(-reach..=reach).speed(0.03).fixed_decimals(2).suffix(" div")
}

/// A typed probe ratio, such as "10", "×2,5" or "x100"; `None` if it is not one.
fn parse_ratio(text: &str) -> Option<f64> {
    let number = text.trim().trim_start_matches(['×', 'x', 'X']).trim().replace(',', ".");
    let ratio: f64 = number.parse().ok()?;
    (ratio.is_finite() && ratio > 0.0).then(|| ratio.clamp(*PROBE_RANGE.start(), *PROBE_RANGE.end()))
}

/// The probe's ratio: typed into its box or picked from the box's list.
fn probe_choice(ui: &mut Ui, c: usize, probe: &mut f64) {
    let name = |p: f64| format!("×{}", (p * 1e4).round() / 1e4);
    let shown = name(*probe);
    let (mut typed, mut picked) = (None, *probe);
    ui_kit::type_or_pick(
        ui,
        ("probe", c),
        ui.available_width().floor(),
        &shown,
        |text| typed = parse_ratio(text),
        |ui| {
            for p in PROBES {
                ui.selectable_value(&mut picked, p, name(p));
            }
        },
    )
    .on_hover_text(tr("Type a value and press Enter, or pick one from the list"));
    *probe = typed.unwrap_or(picked);
}

/// A typed sensitivity in mV/A, such as "100" or "2,5 mV/A", as volts per ampere.
fn parse_sensitivity(text: &str) -> Option<f64> {
    let number = text.trim().trim_end_matches("mV/A").trim().replace(',', ".");
    let millivolts: f64 = number.parse().ok()?;
    let range = SENSITIVITY_RANGE;
    (millivolts.is_finite() && millivolts > 0.0).then(|| (millivolts / 1000.0).clamp(*range.start(), *range.end()))
}

/// A current probe's or shunt's sensitivity: typed into its box or picked from the
/// box's list.
pub(super) fn sensitivity_box(ui: &mut Ui, c: usize, volts_per_amp: &mut f64) {
    let shown = format!("{} mV/A", (*volts_per_amp * 1e9).round() / 1e6);
    let (mut typed, mut picked) = (None, *volts_per_amp);
    ui_kit::type_or_pick(
        ui,
        ("sensitivity", c),
        130.0,
        &shown,
        |text| typed = parse_sensitivity(text),
        |ui| {
            for v in SENSITIVITIES {
                let text = format!("{}/A  ({} shunt)", fmt_knob(v, "V"), fmt_knob(v, "Ω"));
                ui.selectable_value(&mut picked, v, text);
            }
        },
    )
    .on_hover_text(tr("Current probe: the figure printed on it. Shunt: its resistance, 1 Ω = 1000 mV/A"));
    *volts_per_amp = typed.unwrap_or(picked);
}

impl OscApp {
    /// The card of one channel. The arrow at its bottom leaves its number, switch,
    /// volts/div and coupling; the one in its head folds it to one line. The channel
    /// cards fold together, either way.
    pub(super) fn channel_box(&mut self, ui: &mut Ui, c: usize) {
        let pal = self.ui_pal();
        let color = self.ui_colours().ch(c);
        let cut_rows = if self.st().ch.iter().any(|ch| ch.filter.is_band()) { 2 } else { 1 };
        let t = &self.st().trigger;
        let selected = !t.external && !t.alternate && t.source.index() == c;
        let before = self.s.settings.ch[c];
        let (limits, place) = (self.s.settings.limits, self.s.settings.range(c));
        let mut load = false;
        let folded = self.s.panel.channels_folded;
        let mut fold = false;
        let mut closed = self.s.panel.channels_closed;
        ui_kit::plain_card(ui, pal, selected, 0.0, |ui| {
            let ch = &mut self.s.settings.ch[c];
            ui.horizontal(|ui| {
                if closed {
                    ui.spacing_mut().item_spacing.x = 3.0;
                }
                let named = !closed;
                let mark = |ui: &mut Ui| ui_kit::badge(ui, &(c + 1).to_string(), if ch.on { color } else { pal.ink2 });
                let ink = if ch.on { pal.ink } else { pal.ink2 };
                fold_head(ui, pal, &mut closed, mark, &format!("CH{}", c + 1), Some(ink), named);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui_kit::toggle(ui, pal, &mut ch.on).on_hover_text(tr(
                        "Off: the scope stops sampling this channel and nothing of it is shown or measured",
                    ));
                    if closed {
                        // One line, cut off where the card is too narrow (all of it on hover).
                        let summary = format!(
                            "{} {}",
                            fmt_knob(ch.volts_per_div * ch.scale(), ch.unit()),
                            coupling_name(ch.coupling)
                        );
                        let summary = RichText::new(summary).size(11.0).color(pal.ink2);
                        // From the left, beside the badge, in what the switch leaves.
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.add(egui::Label::new(summary).truncate());
                        });
                        return;
                    }
                    let dots = ui_kit::dots_button(ui, pal, tr("More settings"));
                    ui_kit::popup(&dots, |ui| {
                        Self::channel_more(
                            ui,
                            pal,
                            c,
                            ch,
                            limits.bandwidth_limit,
                            &mut load,
                            &mut self.s.correction[c],
                        );
                    });
                });
            });
            if closed {
                return;
            }
            // Off: all stays in sight, greyed.
            ui.add_enabled_ui(ch.on, |ui| {
                let (scale, unit) = (ch.scale(), ch.unit());
                let (volts, set, mut at) = (limits.volts(), ch.volts_per_div, place);
                let auto = &mut self.s.auto_range[c];
                let rect = ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    ui.spacing_mut().button_padding.x = 4.0;
                    let word = tr("Auto");
                    let font = egui::FontId::proportional(13.0);
                    let chip = ui.painter().layout_no_wrap(word.into(), font, pal.ink).size().x + 8.0;
                    let width = ui.available_width() - chip - 3.0;
                    let name = |i: usize| fmt_knob(if i == place { set } else { volts[i] } * scale, unit);
                    let rect = ui_kit::stepper(ui, pal, ("vdiv", c), width, &mut at, volts.len(), name);
                    ui_kit::chip(ui, pal, auto, word).on_hover_text(tr(
                        "Auto range: while running, change volts/div and position when the signal outgrows the screen, \
                     leaves it, or stays much smaller. Setting either yourself switches it off",
                    ));
                    rect
                });
                if ch.on {
                    wheel_index(ui, rect.inner, &mut at, volts.len());
                }
                if at != place {
                    ch.volts_per_div = volts[at];
                }
                let couplings = [Coupling::AC, Coupling::DC, Coupling::GND].map(|way| (way, coupling_name(way)));
                let offered = couplings.map(|(way, _)| limits.couples(way));
                let hints = offered.map(|there| if there { "" } else { not_here() });
                let options = couplings.map(|(way, name)| (way, RichText::new(name)));
                ui_kit::segmented_wide_offered(ui, pal, &mut ch.coupling, &options, &hints, &offered);
                let reach = limits.position(ch.volts_per_div);
                if !folded {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(tr("Probe")).size(12.5).color(pal.ink2));
                        probe_choice(ui, c, &mut ch.probe);
                    });
                    filter_rows(ui, pal, c, ch, cut_rows);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(tr("Pos")).size(12.5).color(pal.ink2));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let zero = egui::Button::new("0").min_size(vec2(22.0, 22.0));
                            if ui.add(zero).on_hover_text(tr("Centre the 0 V line")).clicked() {
                                ch.offset_div = 0.0;
                            }
                            ui_kit::value_box(ui, POS_BOX, offset_value(&mut ch.offset_div, reach));
                        });
                    });
                    ui.spacing_mut().slider_width = ui.available_width();
                    ui_kit::slide(ui, &mut ch.offset_div, -reach..=reach);
                }
            });
            fold = fold_arrow(ui, pal, folded);
        });
        self.s.panel.channels_folded ^= fold;
        self.s.panel.channels_closed = closed;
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
        limited: Option<f64>,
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

            if let Some(hz) = limited {
                ui.label(tr("Bandwidth limit"));
                ui.horizontal(|ui| {
                    ui_kit::toggle(ui, pal, &mut ch.bandwidth_limit)
                        .on_hover_text(fill(tr("The scope's own low-pass at {}, against noise"), &[&fmt_si(hz, "Hz")]));
                });
                ui.end_row();
            }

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
                sensitivity_box(ui, c, &mut ch.volts_per_amp);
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
        if self.s.settings.trigger.source.index() != c {
            self.s.settings.trigger.second.level *= factor;
            self.s.settings.trigger.second.level2 *= factor;
        }
        if self.s.settings.trigger.source.index() == c {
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
            let (times, place) = (st.limits.times(), st.timebase());
            let folded = &mut self.s.panel.timebase_folded;
            ui.horizontal(|ui| {
                let clock = |ui: &mut Ui| {
                    ui.label(icons::text(icons::CLOCK, 15.0).color(pal.ink2));
                };
                fold_head(ui, pal, folded, clock, tr("Timebase"), None, true);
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
                    if *folded {
                        how = format!("{} · {how}", fmt_knob(st.tdiv(), "s"));
                    }
                    let shown = ui.add(egui::Label::new(RichText::new(how).size(12.0).color(pal.ink2)).truncate());
                    if let Some(about) = about {
                        shown.on_hover_text(about);
                    }
                });
            });
            if *folded {
                return;
            }
            ui.horizontal(|ui| {
                let mut at = place;
                // The place it is at by what is set: a file's need not be in the list.
                let name = |i: usize| fmt_knob(if i == place { st.tdiv() } else { times[i] }, "s");
                let rect = ui_kit::stepper(ui, pal, "tdiv", 136.0, &mut at, times.len(), name);
                wheel_index(ui, rect, &mut at, times.len());
                if at != place {
                    st.time_per_div = times[at];
                }
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.add_space(2.0);
                ui.label(RichText::new(tr("Pos")).size(12.5).color(pal.ink2));
                let mut pct = st.hpos * 100.0;
                ui.spacing_mut().slider_width = (ui.available_width() - 54.0).max(24.0);
                let mut changed = ui_kit::slide(ui, &mut pct, 0.0..=100.0).changed();
                let value = egui::DragValue::new(&mut pct).range(0.0..=100.0).speed(0.4).fixed_decimals(0).suffix(" %");
                changed |= ui_kit::value_box(ui, 48.0, value).changed();
                if changed {
                    st.hpos = pct / 100.0;
                }
            });
            Self::acquire_line(ui, pal, st, roll);
            Self::hires_line(ui, pal, st, rate);
        });
    }

    /// How the captures are taken and averaged: the timebase card's second line.
    /// With High resolution: how many samples each mean takes, and what that gives.
    fn hires_line(ui: &mut Ui, pal: &theme::Palette, st: &mut Settings, rate: f64) {
        if st.acquire != Acquire::HighRes {
            return;
        }
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr("Mean of")).size(12.5).color(pal.ink2));
            let name = |n: u16| if n == 0 { tr("Auto").to_string() } else { n.to_string() };
            let (mut typed, mut picked) = (None, st.hires);
            let most = crate::settings::MOST_HIRES;
            let hint = tr("Samples in each mean. The noise falls with their square root: half a bit more for each \
                           doubling, if the noise is about one step. The bandwidth falls with it. Auto takes as \
                           many as the screen allows, up to 16.");
            ui_kit::type_or_pick(
                ui,
                "hires samples",
                70.0,
                &name(st.hires),
                |text| {
                    let text = text.trim();
                    typed = if text.eq_ignore_ascii_case("auto") || text == "0" {
                        Some(0)
                    } else {
                        text.parse::<u16>().ok().filter(|n| (2..=most).contains(n))
                    };
                },
                |ui| {
                    for n in [0, 2, 4, 8, 16, 32, 64, 100, most] {
                        ui.selectable_value(&mut picked, n, name(n));
                    }
                },
            )
            .on_hover_text(hint);
            st.hires = typed.unwrap_or(picked);
            let width = st.smoothing();
            let bits = format!("{:.1}", st.effective_bits());
            let text = fill(tr("≈ {} bits at {}"), &[&bits, &fmt_si(rate / width as f64, "S/s")]);
            ui.add(egui::Label::new(RichText::new(text).size(12.0).color(pal.ink2)).truncate());
        });
    }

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
                ui_kit::drop_menu(&button).show(|ui| {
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
                        let there = a != Acquire::Peak || st.limits.peak_detect;
                        ui.add_enabled_ui(there, |ui| ui.selectable_value(&mut st.acquire, a, tr(a.label())))
                            .inner
                            .on_hover_text(hint)
                            .on_disabled_hover_text(not_here());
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
                    ui_kit::drop_menu(&button).show(|ui| {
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
        let pal = self.ui_pal();
        ui.horizontal(|ui| {
            ui_kit::name(ui, pal, tr("Multi port"));
            if self.s.settings.trigger.external {
                ui.label(RichText::new(tr("trigger input")).weak());
                return;
            }
            let core = self.core.core().clone();
            let multi = &mut self.s.settings.multi;
            let before = *multi;
            let all = [MultiOut::Trigger, MultiOut::PassFail, MultiOut::Level];
            let name = |m: &MultiOut| multi_label(*m).to_string();
            let hint = |m: &MultiOut| match m {
                MultiOut::Trigger => tr("A pulse at every trigger"),
                MultiOut::PassFail => tr("High from a capture that fails the mask test to the next that passes"),
                MultiOut::Level => tr("High or low, as set here or by a remote command"),
            };
            ui_kit::pick_hints(ui, "multi port", 120.0, multi, &all, name, hint);
            if *multi != before {
                core.send(Command::MultiHigh(false));
            }
            if *multi == MultiOut::Level {
                let mut high = core.multi_high();
                if ui_kit::toggle_row(ui, pal, &mut high, tr("High")).changed() {
                    core.send(Command::MultiHigh(high));
                }
            }
        });
    }

    pub(super) fn trigger_tab(&self) -> TriggerTab {
        if self.soft.tab {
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
        self.soft.tab = tab == TriggerTab::Software;
        let t = &mut self.s.settings.trigger;
        match tab {
            TriggerTab::Regular => t.alternate = false,
            TriggerTab::Alternate => (t.external, t.alternate) = (false, true),
            TriggerTab::Software => {}
        }
        if tab != TriggerTab::Software {
            self.soft.drawing_zone = false;
        }
    }

    /// How the trigger stands, in a few words: for its folded card.
    fn trigger_summary(&self) -> String {
        let st = self.st();
        let t = &st.trigger;
        let mode = tr(match t.mode {
            TrigMode::Auto => "Auto",
            TrigMode::Normal => "Normal",
            TrigMode::Single => "Single",
        });
        let arrow = if t.slope == Slope::Rising { "↑" } else { "↓" };
        if self.trigger_tab() == TriggerTab::Alternate {
            return format!("{} · {mode}", tr("Alternate"));
        }
        if t.external {
            return format!("{} {arrow} · {mode}", external_label(&st.limits));
        }
        let channel = format!("CH{}", t.source.index() + 1);
        let level = fmt_si(t.level, st.ch[t.source].unit());
        match t.kind {
            TrigKind::Edge => format!("{channel} {arrow} {level} · {mode}"),
            TrigKind::Pulse => format!("{channel} {} {arrow} {level} · {mode}", tr("Pulse")),
            TrigKind::Slope => format!("{channel} {} {arrow} · {mode}", tr("Slope")),
            TrigKind::Video => format!("{channel} {} · {mode}", tr("Video")),
        }
    }

    pub(super) fn trigger_box(&mut self, ui: &mut Ui) {
        let pal = self.ui_pal();
        ui_kit::plain_card(ui, pal, false, 0.0, |ui| {
            let meas = self.analysis.meas;
            let mut folded = self.s.panel.trigger_folded;
            ui.horizontal(|ui| {
                let badge = |ui: &mut Ui| ui_kit::badge(ui, "T", pal.trigger);
                fold_head(ui, pal, &mut folded, badge, tr("Trigger"), None, true);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if !folded {
                        let dots = ui_kit::dots_button(ui, pal, tr("More settings"));
                        ui_kit::popup(&dots, |ui| self.trigger_more(ui));
                    }
                    let (word, long) = self.trigger_state();
                    let (mut text, mut tip) = (word.to_string(), long.to_string());
                    if self.soft.on {
                        text.push_str(" · SW");
                        tip = format!("{tip} {}", tr("+ software"));
                    }
                    tip = format!("{tip}\n{}", trigger_text(self.st()));
                    ui_kit::state_chip(ui, pal, &text, pal.trigger).on_hover_text(tip);
                    if folded {
                        let summary = RichText::new(self.trigger_summary()).size(12.0).color(pal.ink2);
                        ui.add(egui::Label::new(summary).truncate());
                    }
                });
            });
            self.s.panel.trigger_folded = folded;
            if folded {
                return;
            }
            let mut tab = self.trigger_tab();
            let tabs = [
                (TriggerTab::Regular, RichText::new(tr("Regular"))),
                (TriggerTab::Alternate, RichText::new(tr("Alternate"))),
                (TriggerTab::Software, RichText::new(tr("Software"))),
            ];
            // Set from a file it is there even so, until the scope runs.
            let offered = [true, self.st().limits.trigger.alternate || self.st().trigger.alternate, true];
            let hints = offered.map(|there| if there { "" } else { not_here() });
            if ui_kit::segmented_wide_offered(ui, pal, &mut tab, &tabs, &hints, &offered) {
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
    fn regular_trigger(&mut self, ui: &mut Ui, meas: [Option<ChanMeas>; MAX_CHANNELS]) {
        let pal = self.ui_pal();
        let colours = self.ui_colours();
        let st = &mut self.s.settings;
        // Row 1: the source. A channel that is off cannot trigger.
        const EXTERNAL: usize = MAX_CHANNELS;
        let mut src = if st.trigger.external { EXTERNAL } else { st.trigger.source.index() };
        let mut options: Vec<(usize, RichText)> =
            (0..st.channels()).map(|c| (c, RichText::new(format!("CH{}", c + 1)).color(colours.ch(c)))).collect();
        options.push((EXTERNAL, RichText::new(external_label(&st.limits))));
        let mut offered: Vec<bool> = (0..st.channels()).map(|c| st.ch[c].on).collect();
        offered.push(st.limits.trigger.external || st.trigger.external);
        let mut hints = vec![""; options.len()];
        if !offered[offered.len() - 1] {
            hints[options.len() - 1] = not_here();
        }
        if ui_kit::segmented_wide_offered(ui, pal, &mut src, &options, &hints, &offered) {
            match src {
                EXTERNAL => st.trigger.external = true,
                c => {
                    st.set_trigger_source(c);
                    st.trigger.external = false;
                }
            }
        }
        // Row 2: the type. The external input has only edges.
        let external = st.trigger.external;
        if external {
            // The input has edges only, whatever the channels are set to wait for.
            let mut kind = TrigKind::Edge;
            ui_kit::segmented_wide(ui, pal, &mut kind, &[(TrigKind::Edge, RichText::new(tr("Edge")))]);
        } else {
            let all = trigger_kinds(&st.limits, st.ch[0].on);
            let hints: Vec<_> = all.iter().map(|k| k.2).collect();
            let offered: Vec<_> = all.iter().map(|k| k.3).collect();
            let kinds: Vec<_> = all.into_iter().map(|k| (k.0, RichText::new(k.1))).collect();
            // Choosing video moves the source to CH1.
            ui_kit::segmented_wide_offered(ui, pal, &mut st.trigger.kind, &kinds, &hints, &offered);
        }
        // Row 3: the edge (or the polarity of a pulse).
        let video = st.trigger.kind == TrigKind::Video && !external;
        if !video {
            let [up, down] = edge_names(if external { TrigKind::Edge } else { st.trigger.kind });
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
                    let button = level_button_width(ui, t.kind);
                    ui.spacing_mut().slider_width = (ui.available_width() - LEVEL_BOX - button - 12.0).max(30.0);
                    let level = if second { &mut t.level2 } else { &mut t.level };
                    ui_kit::slide(ui, level, -5.0 * vd..=5.0 * vd);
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
    fn alternate_trigger(&mut self, ui: &mut Ui, meas: [Option<ChanMeas>; MAX_CHANNELS]) {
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
                let channel = st.ch[c];
                let colour = if channel.on { colours.ch(c) } else { pal.ink2 };
                ui.label(RichText::new(format!("CH{}", c + 1)).color(colour).semibold());
                ui.add_enabled_ui(channel.on, |ui| {
                    let now = *st;
                    st.edit_trigger_of(c, |t| ui.push_id(c, |ui| condition_column(ui, c, t, &now, meas[c])));
                });
            }
        });
        ui.label(small(tr("Each trace has its own trigger point: there is no timing between them.")));
    }

    /// Everything else about the trigger, in its card's "..." menu.
    fn trigger_more(&mut self, ui: &mut Ui) {
        let pal = self.ui_pal();
        let regular = self.trigger_tab() == TriggerTab::Regular;
        let st = &mut self.s.settings;
        ui.set_max_width(300.0);
        let auto_level = &mut self.s.auto_level;
        if regular && st.trigger.external {
            holdoff_row(ui, &mut st.trigger.holdoff, &st.limits);
            let what = match st.limits.multi_port {
                true => tr("The multi port is the trigger input. Not tried with a signal on it."),
                false => tr("The scope's own external trigger input."),
            };
            ui.label(RichText::new(what).weak().small());
        } else if regular {
            let t = &mut st.trigger;
            if t.kind == TrigKind::Video {
                egui::Grid::new("video").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| video_rows(ui, t));
            } else if t.kind != TrigKind::Edge {
                let what = if t.kind == TrigKind::Pulse {
                    tr("Trigger on a pulse whose width is")
                } else {
                    tr("Trigger on an edge whose time is")
                };
                ui.label(what);
                ui.horizontal(|ui| {
                    let is = [
                        (WidthIs::Longer, RichText::new(tr("Longer than"))),
                        (WidthIs::Equal, RichText::new(tr("About"))),
                        (WidthIs::Shorter, RichText::new(tr("Shorter than"))),
                    ];
                    ui_kit::segmented(ui, pal, &mut t.width_is, &is);
                });
                ui_kit::value_box(ui, LEVEL_BOX, time_value(&mut t.width, st.limits.width()));
                ui.separator();
            }
            holdoff_row(ui, &mut t.holdoff, &st.limits);
            ui_kit::toggle_row(ui, pal, auto_level, tr("Keep on the signal")).on_hover_text(tr(
                "While running, move the level back to the middle of the signal when it has left it. \
                 Setting the level yourself switches it off",
            ));
        }
        ui.label(RichText::new(tr("Tip: drag the orange marker on the right edge of the screen.")).weak().small());
        if self.st().limits.multi_port {
            ui.separator();
            self.multi_row(ui);
        }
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
            &[&(d.from_ch.index() + 1), &d.from_slope.symbol(), &(d.to_ch.index() + 1), &d.to_slope.symbol()],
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
                    ui_kit::segmented(ui, pal, ch, &stored_channel_options(&self.s.settings, colours));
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
    fn formula_rows(&mut self, ui: &mut Ui, column: f32) {
        // A setup may bring a formula of its own.
        if let MathOp::Formula(f) = self.s.math {
            self.s.formula = f;
        }
        let pal = self.ui_pal();
        let mut formula = self.s.formula;
        ui_kit::line(ui, pal, column, tr("Formula"), |ui| {
            let shown = formula.text().to_string();
            let (mut typed, mut picked) = (None, None);
            let help = tr("ch1 to ch4, t, + - * / ^ ( ), < >, and or xor not,\nabs sqrt exp ln log10 min max mean,\n\
                        diff(x), int(x) from the first sample, smooth(x, samples),\nlogic(x) or logic(x, level)");
            ui_kit::type_or_pick(
                ui,
                "formula",
                ui.available_width().floor(),
                &shown,
                |text| typed = Some(text.to_string()),
                |ui| {
                    for (name, text) in FORMULAS {
                        if ui.selectable_label(shown == text, tr(name)).on_hover_text(text).clicked() {
                            picked = Some(text.to_string());
                        }
                    }
                },
            )
            .on_hover_text(help);
            if let Some(text) = typed.or(picked) {
                let per_div = formula.per_div;
                formula = Formula::new(&text);
                formula.per_div = per_div;
            }
        });
        ui_kit::line(ui, pal, column, tr("Scale"), |ui| {
            let shown = self.frame.as_ref().and_then(|f| analysis::math_trace(MathOp::Formula(formula), f));
            let mut fixed = formula.per_div > 0.0;
            let switch = ui_kit::toggle_row(ui, pal, &mut fixed, tr("Fixed"));
            if switch.on_hover_text(tr("Otherwise the trace is fitted")).changed() {
                formula.per_div = if fixed { shown.as_ref().map_or(1.0, |m| m.per_div) } else { 0.0 };
            }
            if fixed {
                let speed = formula.per_div * 0.01;
                let drag = egui::DragValue::new(&mut formula.per_div).speed(speed).range(1e-12..=1e12);
                ui_kit::value_box(ui, 80.0, drag.suffix(" /div"));
            }
        });
        let problem = crate::formula::parse(formula.text()).err().or_else(|| {
            let used = formula.sources();
            let off = (0..MAX_CHANNELS).find(|&c| used[c] && !self.st().ch[c].on);
            off.map(|c| format!("CH{} is off", c + 1))
        });
        if let Some(problem) = problem {
            ui.label(RichText::new(problem).color(self.ui_pal().error));
        }
        self.s.formula = formula;
        self.s.math = MathOp::Formula(formula);
    }

    pub(super) fn math_cursor_rows(&mut self, ui: &mut Ui) {
        let mut editing = false;
        let colours = self.ui_colours();
        let pal = self.ui_pal();
        {
            // Long words must still fit the panel.
            ui.spacing_mut().button_padding.x = 3.0;
            let words = [
                tr("Math trace"),
                tr("Channel A"),
                tr("Channel B"),
                tr("Formula"),
                tr("Scale"),
                tr("Cursors"),
                tr("Cursor channel"),
            ];
            let column = ui_kit::column(ui, &words);
            ui_kit::line(ui, pal, column, tr("Math trace"), |ui| {
                let formula = MathOp::Formula(self.s.formula);
                // A setup may bring channels of its own.
                if let Some(p) = self.s.math.pair() {
                    self.s.math_pair = p;
                }
                let p = self.s.math_pair;
                let all = [
                    MathOp::Off,
                    MathOp::Add(p),
                    MathOp::Sub(p),
                    MathOp::Mul(p),
                    MathOp::Div(p),
                    MathOp::Inv1(p),
                    MathOp::Inv2(p),
                    formula,
                ];
                let width = ui.available_width().min(150.0);
                ui_kit::pick(ui, "math", width, &mut self.s.math, &all, |m| math_label(*m));
            });
            if self.s.math.pair().is_some() {
                let count = self.st().channels();
                let labels = [tr("Channel A"), tr("Channel B")];
                decoding::pair_lines(ui, pal, colours, (column, count), labels, &mut self.s.math_pair);
                self.s.math = self.s.math.with_pair(self.s.math_pair);
            }
            if matches!(self.s.math, MathOp::Formula(_)) {
                self.formula_rows(ui, column);
            }
            ui_kit::line(ui, pal, column, tr("Cursors"), |ui| {
                let modes = [
                    (CursorMode::Off, RichText::new(tr("Off"))),
                    (CursorMode::Time, RichText::new(tr("Time"))),
                    (CursorMode::Volts, RichText::new(tr("Level"))),
                ];
                let hints = ["", "", tr("Two horizontal lines: volts, amps or the math unit")];
                ui_kit::choose(ui, pal, "cursors", &mut self.s.cursor_mode, &modes, &hints);
            });
            if self.s.cursor_mode == CursorMode::Volts {
                ui_kit::line(ui, pal, column, tr("Cursor channel"), |ui| {
                    let shown = self.st().channels().max((self.s.cursor_ch + 1) % (MATH_CURSOR + 1));
                    let mut channels: Vec<(usize, RichText)> =
                        (0..shown).map(|c| (c, RichText::new(format!("CH{}", c + 1)).color(colours.ch(c)))).collect();
                    if self.s.math != MathOp::Off {
                        channels.push((MATH_CURSOR, RichText::new(tr("Math")).color(colours.math())));
                    }
                    ui_kit::choose(ui, pal, "cursor channel", &mut self.s.cursor_ch, &channels, &[]);
                });
            }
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
                ui_kit::toggle_row(ui, pal, &mut self.s.raster, tr("Repeat across the screen"))
                    .on_hover_text(tr("Lines at the cursors' distance, numbered: to count bit times"));
                ui_kit::toggle_row(ui, pal, &mut self.s.gate, tr("Measure between them"))
                    .on_hover_text(tr("Readings, statistics, delay and spectrum use only this stretch of the signal"));
                editing = true;
            }
            if editing {
                self.editing_rows(ui);
            }
        }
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
mod typed_tests {
    use super::*;

    #[test]
    fn a_sensitivity_is_typed_in_millivolts() {
        assert_eq!(parse_sensitivity("100"), Some(0.1));
        assert_eq!(parse_sensitivity(" 2,5 mV/A "), Some(0.0025));
        assert_eq!(parse_sensitivity("0"), None);
        assert_eq!(parse_sensitivity("a lot"), None);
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

#[cfg(test)]
mod level_button_tests {
    use super::*;

    /// "−50 %" is wider than "50 %": the button keeps one width, so the panel does too.
    #[test]
    fn the_level_button_keeps_its_width_from_step_to_step() {
        let ctx = egui::Context::default();
        let mut t = TriggerSettings::default();
        let mut widths = vec![];
        for last in 0..LEVEL_STEPS.len() {
            let mut width = 0.0;
            for _ in 0..2 {
                let mut out = ctx.run_ui(Default::default(), |ui| {
                    let inner = ui.horizontal(|ui| {
                        ui.data_mut(|d| d.insert_temp(ui.scope_id().with("level steps"), (last, t.level)));
                        level_button(ui, &mut t, None);
                    });
                    width = inner.response.rect.width();
                });
                out.textures_delta.clear();
            }
            widths.push(width);
        }
        assert!(widths.iter().all(|w| (w - widths[0]).abs() < 0.01 && *w > 0.0), "{widths:?}");
    }
}
