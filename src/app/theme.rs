//! Dark and light: the style of the window and the colours drawn by hand. The scope
//! screen follows the window unless it is to stay dark.

use egui::Theme;

use super::tool_window::contents;
use super::*;
use crate::lang::tr;

/// Whether the window is dark or light.
#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
pub enum Appearance {
    #[default]
    System,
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

/// The colours that egui's own style does not give.
pub(super) struct Palette {
    pub dark: bool,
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

pub(super) const DARK: Palette = Palette {
    dark: true,
    surround: Color32::from_rgb(16, 19, 25),
    background: Color32::from_rgb(10, 13, 18),
    grid: Color32::from_rgb(40, 48, 60),
    grid_axis: Color32::from_rgb(70, 82, 100),
    trigger: Color32::from_rgb(255, 140, 58),
    cursor: Color32::from_rgb(140, 230, 140),
    delay: Color32::WHITE,
    overload: Color32::from_rgb(255, 90, 80),
    demo: Color32::from_rgb(240, 180, 60),
    text: Color32::from_gray(225),
    label: Color32::from_gray(160),
    marker_text: Color32::BLACK,
    connected: Color32::from_rgb(90, 210, 110),
    error: Color32::from_rgb(240, 90, 90),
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
    surround: Color32::from_rgb(234, 237, 241),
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
    /// A see-through patch behind text, so that traces do not run through it.
    pub fn backdrop(&self, alpha: u8) -> Color32 {
        if self.dark { Color32::from_black_alpha(alpha) } else { Color32::from_white_alpha(alpha) }
    }

    /// A faint wash that stands out from the background.
    pub fn veil(&self, alpha: u8) -> Color32 {
        if self.dark { Color32::from_white_alpha(alpha) } else { Color32::from_black_alpha(alpha) }
    }
}

/// Style both of egui's themes, as it changes between them with the system.
pub(super) fn install_style(ctx: &egui::Context) {
    ctx.all_styles_mut(|style| style.spacing.item_spacing = vec2(6.0, 5.0));
    ctx.style_mut_of(Theme::Dark, |style| {
        style.visuals = egui::Visuals::dark();
        style.visuals.panel_fill = Color32::from_rgb(22, 26, 32);
        style.visuals.window_fill = Color32::from_rgb(26, 30, 37);
    });
    ctx.style_mut_of(Theme::Light, |style| {
        style.visuals = egui::Visuals::light();
        style.visuals.panel_fill = Color32::from_rgb(245, 246, 248);
        style.visuals.window_fill = Color32::from_rgb(250, 251, 252);
    });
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
            ui.label(RichText::new(tr("Appearance")).strong());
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
            ui.label(RichText::new(tr("Language")).strong());
            ui.horizontal(|ui| {
                for language in crate::lang::Language::ALL {
                    ui.selectable_value(&mut self.s.language, language, language.label());
                }
            });
            ui.label(
                RichText::new(tr("Saved files, remote commands, reports and the log stay English.")).weak().small(),
            );
            ui.add_space(10.0);
            ui.label(RichText::new(tr("Computer")).strong());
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
