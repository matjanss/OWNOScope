//! Dark and light: the style of the window and the colours drawn by hand. The scope
//! screen follows the window unless it is to stay dark.

use egui::Theme;

use super::tool_window::contents;
use super::*;
use crate::lang::tr;

/// Whether the window is dark or light.
#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
pub enum Appearance {
    System,
    #[default]
    Dark,
    Light,
}

impl Appearance {
    pub(super) const ALL: [Appearance; 3] = [Appearance::System, Appearance::Dark, Appearance::Light];

    pub(super) fn label(self) -> &'static str {
        match self {
            Appearance::System => "Follow the system",
            Appearance::Dark => "Dark",
            Appearance::Light => "Light",
        }
    }

    pub(super) fn preference(self) -> egui::ThemePreference {
        match self {
            Appearance::System => egui::ThemePreference::System,
            Appearance::Dark => egui::ThemePreference::Dark,
            Appearance::Light => egui::ThemePreference::Light,
        }
    }
}

/// The colours that egui's own style does not give, and the ones it is built from.
pub(super) struct Palette {
    pub dark: bool,
    /// Surfaces of the window, darkest to lightest in the dark theme: the window
    /// behind everything, panels, cards on panels, raised controls on cards, and
    /// wells (fields, slider tracks) one step below the surface they sit on.
    pub win: Color32,
    pub panel: Color32,
    pub card: Color32,
    pub raised: Color32,
    pub well: Color32,
    /// Hairline borders, faint and stronger.
    pub line: Color32,
    pub line2: Color32,
    /// Text and quieter text.
    pub ink: Color32,
    pub ink2: Color32,
    /// For state only: selected, on, focused, the filled part of a slider.
    pub accent: Color32,
    /// Text or a knob on the accent (used by the toggles of `ui_kit`).
    #[allow(dead_code)]
    pub on_accent: Color32,
    pub accent_soft: Color32,
    /// The only two filled buttons.
    pub run: Color32,
    pub stop: Color32,
    /// Around a plot.
    pub surround: Color32,
    pub background: Color32,
    pub grid: Color32,
    pub grid_axis: Color32,
    pub trigger: Color32,
    pub cursor: Color32,
    pub delay: Color32,
    pub overload: Color32,
    /// The demo signal's name and status.
    pub demo: Color32,
    /// Readings that belong to no channel.
    pub text: Color32,
    /// Scale labels.
    pub label: Color32,
    /// Letters on a marker.
    pub marker_text: Color32,
    pub connected: Color32,
    pub error: Color32,
    /// One for each reference place, soft so that none passes for a live trace.
    pub references: [Color32; references::MAX],
}

/// "Graphite" (UI.md): neutral greys in layers, a green accent from the logo.
pub(super) const DARK: Palette = Palette {
    dark: true,
    win: Color32::from_rgb(0x14, 0x16, 0x1a),
    panel: Color32::from_rgb(0x1a, 0x1d, 0x21),
    card: Color32::from_rgb(0x20, 0x24, 0x29),
    raised: Color32::from_rgb(0x29, 0x2e, 0x34),
    well: Color32::from_rgb(0x12, 0x14, 0x17),
    line: Color32::from_rgb(0x2f, 0x32, 0x36),
    line2: Color32::from_rgb(0x45, 0x48, 0x4c),
    ink: Color32::from_rgb(0xe7, 0xe9, 0xec),
    ink2: Color32::from_rgb(0x9b, 0xa2, 0xad),
    accent: Color32::from_rgb(0x7b, 0xd9, 0x4a),
    on_accent: Color32::from_rgb(0x10, 0x21, 0x0a),
    accent_soft: Color32::from_rgb(0x2a, 0x3c, 0x26),
    run: Color32::from_rgb(0x23, 0x84, 0x4a),
    stop: Color32::from_rgb(0xc8, 0x45, 0x3f),
    surround: Color32::from_rgb(0x17, 0x1a, 0x1e),
    background: Color32::from_rgb(0x12, 0x14, 0x18),
    grid: Color32::from_rgb(0x26, 0x2b, 0x32),
    grid_axis: Color32::from_rgb(0x3a, 0x41, 0x4b),
    trigger: Color32::from_rgb(255, 140, 58),
    cursor: Color32::from_rgb(140, 230, 140),
    delay: Color32::WHITE,
    overload: Color32::from_rgb(255, 90, 80),
    demo: Color32::from_rgb(240, 180, 60),
    text: Color32::from_rgb(0xe7, 0xe9, 0xec),
    label: Color32::from_rgb(0xa3, 0xaa, 0xb5),
    marker_text: Color32::BLACK,
    connected: Color32::from_rgb(90, 210, 110),
    error: Color32::from_rgb(255, 115, 110),
    references: [
        Color32::from_rgb(215, 215, 215),
        Color32::from_rgb(190, 160, 235),
        Color32::from_rgb(150, 215, 160),
        Color32::from_rgb(235, 165, 165),
        Color32::from_rgb(160, 185, 240),
        Color32::from_rgb(220, 195, 135),
        Color32::from_rgb(135, 210, 205),
        Color32::from_rgb(225, 160, 205),
    ],
};

pub(super) const LIGHT: Palette = Palette {
    dark: false,
    win: Color32::from_rgb(0xe9, 0xeb, 0xee),
    panel: Color32::from_rgb(0xf2, 0xf3, 0xf5),
    card: Color32::WHITE,
    raised: Color32::WHITE,
    well: Color32::from_rgb(0xe4, 0xe7, 0xeb),
    line: Color32::from_rgb(0xd9, 0xdb, 0xde),
    line2: Color32::from_rgb(0xb8, 0xbb, 0xc0),
    ink: Color32::from_rgb(0x1b, 0x1e, 0x22),
    ink2: Color32::from_rgb(0x5a, 0x61, 0x6b),
    accent: Color32::from_rgb(0x25, 0x72, 0x18),
    on_accent: Color32::WHITE,
    accent_soft: Color32::from_rgb(0xdc, 0xec, 0xd8),
    run: Color32::from_rgb(0x23, 0x84, 0x4a),
    stop: Color32::from_rgb(0xc0, 0x39, 0x2f),
    surround: Color32::from_rgb(0xf7, 0xf8, 0xf9),
    background: Color32::from_rgb(253, 253, 254),
    grid: Color32::from_rgb(214, 220, 228),
    grid_axis: Color32::from_rgb(160, 170, 184),
    trigger: Color32::from_rgb(190, 82, 0),
    cursor: Color32::from_rgb(20, 125, 40),
    delay: Color32::from_gray(30),
    overload: Color32::from_rgb(200, 30, 25),
    demo: Color32::from_rgb(155, 100, 0),
    text: Color32::from_gray(35),
    label: Color32::from_gray(90),
    marker_text: Color32::WHITE,
    connected: Color32::from_rgb(25, 125, 50),
    error: Color32::from_rgb(190, 30, 30),
    references: [
        Color32::from_rgb(80, 80, 80),
        Color32::from_rgb(105, 70, 170),
        Color32::from_rgb(40, 120, 70),
        Color32::from_rgb(165, 65, 65),
        Color32::from_rgb(55, 90, 175),
        Color32::from_rgb(135, 100, 20),
        Color32::from_rgb(20, 120, 115),
        Color32::from_rgb(160, 55, 120),
    ],
};

impl Palette {
    /// The rounded block a plot and its labels sit on.
    pub fn screen_block(&self, painter: &egui::Painter, rect: egui::Rect) {
        let stroke = egui::Stroke::new(1.0, self.line);
        painter.rect(rect, RADIUS_CARD, self.surround, stroke, egui::StrokeKind::Inside);
    }

    /// A see-through patch behind text, so that traces do not run through it.
    pub fn backdrop(&self, alpha: u8) -> Color32 {
        if self.dark { Color32::from_black_alpha(alpha) } else { Color32::from_white_alpha(alpha) }
    }

    /// A faint wash that stands out from the background.
    pub fn veil(&self, alpha: u8) -> Color32 {
        if self.dark { Color32::from_white_alpha(alpha) } else { Color32::from_black_alpha(alpha) }
    }
}

/// The family of the headings (see `install_font`).
pub(super) fn semibold_family() -> egui::FontFamily {
    egui::FontFamily::Name("semibold".into())
}

/// A real heavier weight where egui's `strong()` only changes the colour.
pub(super) trait Semibold {
    fn semibold(self) -> RichText;
}

impl Semibold for RichText {
    fn semibold(self) -> RichText {
        self.family(semibold_family())
    }
}

/// Corner radii (UI.md Q8): controls, and cards, windows and the screen.
pub(super) const RADIUS: u8 = 7;
pub(super) const RADIUS_CARD: u8 = 12;

/// Style both of egui's themes, as it changes between them with the system.
pub(super) fn install_style(ctx: &egui::Context) {
    ctx.all_styles_mut(|style| {
        let sp = &mut style.spacing;
        sp.item_spacing = vec2(6.0, 5.0);
        sp.button_padding = vec2(8.0, 3.0);
        sp.interact_size.y = 22.0;
        sp.window_margin = egui::Margin::same(12);
        sp.menu_margin = egui::Margin::same(6);
        sp.slider_rail_height = 4.0;
        sp.combo_height = 300.0;
        style.interaction.tooltip_delay = 0.4;
    });
    ctx.style_mut_of(Theme::Dark, |style| style.visuals = visuals(&DARK));
    ctx.style_mut_of(Theme::Light, |style| style.visuals = visuals(&LIGHT));
}

/// egui's style made from a palette: flat fills, hairline borders, the accent for
/// state only.
pub(super) fn visuals(p: &Palette) -> egui::Visuals {
    use egui::{CornerRadius, Shadow, Stroke, style::WidgetVisuals};
    let mut v = if p.dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    let r = CornerRadius::same(RADIUS);
    let widget = |fill: Color32, weak: Color32, border: Color32, text: Color32| WidgetVisuals {
        bg_fill: fill,
        weak_bg_fill: weak,
        bg_stroke: Stroke::new(1.0, border),
        corner_radius: r,
        fg_stroke: Stroke::new(1.0, text),
        expansion: 0.0,
    };
    // Hovered and pressed controls step towards the text colour.
    let (hover, press) = (p.raised.lerp_to_gamma(p.ink, 0.06), p.raised.lerp_to_gamma(p.ink, 0.12));
    v.widgets.noninteractive = widget(p.panel, p.panel, p.line, p.ink);
    v.widgets.inactive = widget(p.line2, p.raised, p.line, p.ink);
    v.widgets.hovered = widget(p.ink2, hover, p.line2, p.ink);
    v.widgets.active = widget(p.accent, press, p.accent, p.ink);
    v.widgets.open = widget(p.raised, press, p.line2, p.ink);
    v.weak_text_color = Some(p.ink2);
    v.selection.bg_fill = p.accent_soft;
    v.selection.stroke = Stroke::new(1.0, p.accent);
    v.hyperlink_color = p.accent;
    v.faint_bg_color = p.card;
    v.extreme_bg_color = p.well;
    v.code_bg_color = p.well;
    v.warn_fg_color = p.demo;
    v.error_fg_color = p.error;
    v.panel_fill = p.panel;
    v.window_fill = p.panel;
    v.window_stroke = Stroke::new(1.0, p.line);
    v.window_corner_radius = CornerRadius::same(RADIUS_CARD);
    v.menu_corner_radius = CornerRadius::same(RADIUS_CARD);
    let alpha = if p.dark { 100 } else { 40 };
    v.window_shadow = Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(alpha) };
    v.popup_shadow = Shadow { offset: [0, 6], blur: 16, spread: 0, color: Color32::from_black_alpha(alpha) };
    v.slider_trailing_fill = true;
    v.handle_shape = egui::style::HandleShape::Circle;
    v.indent_has_left_vline = false;
    v.window_highlight_topmost = false;
    v
}

impl OscApp {
    /// Colours for the panels and windows.
    pub(super) fn ui_pal(&self) -> &'static Palette {
        if self.dark { &DARK } else { &LIGHT }
    }

    /// Colours for the scope screen and the other plots.
    pub(super) fn screen_pal(&self) -> &'static Palette {
        if self.dark || self.s.dark_screen { &DARK } else { &LIGHT }
    }

    /// Trace colours on the panels.
    pub(super) fn ui_colours(&self) -> display::Colours {
        if self.ui_pal().dark { self.s.colours } else { self.s.light_colours }
    }

    /// Trace colours on the screen.
    pub(super) fn screen_colours(&self) -> display::Colours {
        if self.screen_pal().dark { self.s.colours } else { self.s.light_colours }
    }

    /// Choices about the program rather than the measurement.
    pub(super) fn settings_window(&mut self, ctx: &egui::Context) {
        tool_window("Settings").fixed([380.0, 520.0]).show(
            self,
            ctx,
            |app| &mut app.show_settings,
            Self::settings_body,
        );
    }

    fn settings_body(&mut self, ui: &mut Ui) {
        contents(ui, |ui| {
            ui.label(RichText::new(tr("Appearance")).semibold());
            for a in Appearance::ALL {
                ui.radio_value(&mut self.s.appearance, a, tr(a.label()));
            }
            ui.add_space(6.0);
            ui.add_enabled(
                self.s.appearance != Appearance::Dark,
                egui::Checkbox::new(&mut self.s.dark_screen, tr("Keep the scope screen dark when light")),
            )
            .on_disabled_hover_text(tr("The screen is dark already"));
            ui.add_space(10.0);
            ui.label(RichText::new(tr("Language")).semibold());
            ui.horizontal(|ui| {
                for language in crate::lang::Language::ALL {
                    ui.selectable_value(&mut self.s.language, language, language.label());
                }
            });
            ui.label(
                RichText::new(tr("Saved files, remote commands, reports and the log stay English.")).weak().small(),
            );
            ui.add_space(10.0);
            ui.label(RichText::new(tr("Computer")).semibold());
            ui.checkbox(&mut self.s.keep_screen_on, tr("Keep the screen awake while the scope runs"))
                .on_hover_text(tr("While the scope is connected and not stopped"));
            if let Some(held) = &mut self.screen_awake
                && !held.as_mut().is_some_and(crate::awake::Awake::holds)
            {
                ui.label(
                    RichText::new(tr("The system would not: the screen may blank.")).color(self.ui_pal().overload),
                );
            }
            ui.add_space(10.0);
            self.remote_rows(ui);
        });
    }
}

/// WCAG 2.2 contrast ratio of two opaque colours, 1 to 21.
#[cfg(test)]
fn contrast(a: Color32, b: Color32) -> f32 {
    let lum = |c: Color32| {
        let lin = |v: u8| {
            let v = v as f32 / 255.0;
            if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
    };
    let (x, y) = (lum(a), lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// UI.md Q15: text 4.5:1 (SC 1.4.3), controls and states 3:1 (SC 1.4.11), checked
    /// on every surface they sit on, in both themes.
    #[test]
    fn the_palettes_meet_the_contrast_targets() {
        let mut low = Vec::new();
        let mut need = |what: &str, fg: Color32, bg: Color32, min: f32| {
            let c = contrast(fg, bg);
            if c < min {
                low.push(format!("{what}: {c:.2} < {min}"));
            }
        };
        for (name, p, colours) in
            [("dark", &DARK, display::Colours::default()), ("light", &LIGHT, display::Colours::light())]
        {
            for (surface, bg) in
                [("win", p.win), ("panel", p.panel), ("card", p.card), ("raised", p.raised), ("well", p.well)]
            {
                need(&format!("{name} text on {surface}"), p.ink, bg, 7.0);
                need(&format!("{name} quiet text on {surface}"), p.ink2, bg, 4.5);
                need(&format!("{name} accent on {surface}"), p.accent, bg, 4.5);
                need(&format!("{name} error on {surface}"), p.error, bg, 4.5);
                for c in 0..2 {
                    need(&format!("{name} CH{} on {surface}", c + 1), colours.ch(c), bg, 4.5);
                }
            }
            need(&format!("{name} selected text"), p.accent, p.accent_soft, 4.5);
            need(&format!("{name} text on selection"), p.ink, p.accent_soft, 7.0);
            need(&format!("{name} on accent"), p.on_accent, p.accent, 4.5);
            need(&format!("{name} run"), Color32::WHITE, p.run, 4.5);
            need(&format!("{name} stop"), Color32::WHITE, p.stop, 4.5);
            // The screen as drawn in this palette.
            let bg = p.background;
            for (what, fg, min) in [
                ("text", p.text, 7.0),
                ("labels", p.label, 4.5),
                ("trigger", p.trigger, 4.5),
                ("cursors", p.cursor, 4.5),
                ("overload", p.overload, 4.5),
                ("demo", p.demo, 4.5),
                ("CH1", colours.ch(0), 4.5),
                ("CH2", colours.ch(1), 4.5),
                ("math", colours.math(), 4.5),
                ("axes", p.grid_axis, 1.5),
            ] {
                need(&format!("{name} screen {what}"), fg, bg, min);
            }
            for (i, r) in p.references.iter().enumerate() {
                need(&format!("{name} reference {i}"), *r, bg, 3.0);
            }
        }
        assert!(low.is_empty(), "too little contrast:\n{}", low.join("\n"));
    }

    #[test]
    fn contrast_matches_known_values() {
        assert!((contrast(Color32::BLACK, Color32::WHITE) - 21.0).abs() < 0.01);
        assert!((contrast(Color32::from_gray(0x77), Color32::WHITE) - 4.48).abs() < 0.01);
    }
}
