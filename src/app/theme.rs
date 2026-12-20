//! Dark and light: the style of the window and the colours drawn by hand. The scope
//! screen follows the window unless it is to stay dark.

use egui::Theme;

use super::icons;
use super::tool_window::contents;
use super::ui_kit;
use super::*;
use crate::lang::{fill, tr};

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

/// "Graphite" (docs/history/ui-design.md): neutral greys in layers, a green accent from the logo.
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
    /// A graph that is its own panel: one rounded surface, edge to edge. Returns the
    /// plot inside its border; the graphs of the main window share those edges.
    pub fn graph_block(&self, painter: &egui::Painter, rect: egui::Rect) -> egui::Rect {
        let stroke = egui::Stroke::new(1.0, self.line);
        painter.rect(rect, RADIUS_CARD, self.background, stroke, egui::StrokeKind::Inside);
        rect.shrink(1.0)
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

/// Corner radii (docs/history/ui-design.md, Q8): controls, and cards, windows and the screen.
/// The colour that marks state: selected, on, focused.
#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
pub enum Accent {
    #[default]
    Lime,
    Blue,
    Orange,
    Mono,
}

impl Accent {
    pub(super) const ALL: [Accent; 4] = [Accent::Lime, Accent::Blue, Accent::Orange, Accent::Mono];

    pub(super) fn label(self) -> &'static str {
        match self {
            Accent::Lime => "Lime",
            Accent::Blue => "Blue",
            Accent::Orange => "Orange",
            Accent::Mono => "Grey",
        }
    }
}

/// How much room the controls take.
#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
pub enum Density {
    Compact,
    #[default]
    Comfortable,
}

impl Density {
    pub(super) const ALL: [Density; 2] = [Density::Compact, Density::Comfortable];

    pub(super) fn label(self) -> &'static str {
        match self {
            Density::Compact => "Compact",
            Density::Comfortable => "Comfortable",
        }
    }
}

/// How far a slider's knob moves for the pointer's movement.
#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
pub enum SliderFeel {
    /// The knob goes where the pointer is.
    #[default]
    Direct,
    /// Half as far as the pointer.
    Slower,
    /// A fifth as far as the pointer.
    Fine,
}

impl SliderFeel {
    pub(super) const ALL: [SliderFeel; 3] = [SliderFeel::Direct, SliderFeel::Slower, SliderFeel::Fine];

    pub(super) fn label(self) -> &'static str {
        match self {
            SliderFeel::Direct => "Follow the pointer",
            SliderFeel::Slower => "Half speed",
            SliderFeel::Fine => "Fine",
        }
    }

    pub(super) fn factor(self) -> f64 {
        match self {
            SliderFeel::Direct => 1.0,
            SliderFeel::Slower => 0.5,
            SliderFeel::Fine => 0.2,
        }
    }
}

macro_rules! with_accent {
    ($base:ident, $accent:expr, $soft:expr, $on:expr) => {
        Palette { accent: $accent, accent_soft: $soft, on_accent: $on, ..$base }
    };
}

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// Every palette: dark and light in each accent colour.
const DARK_BLUE: Palette = with_accent!(DARK, rgb(0x6a, 0xb0, 0xff), rgb(0x23, 0x35, 0x4d), rgb(0x08, 0x16, 0x2a));
const DARK_ORANGE: Palette = with_accent!(DARK, rgb(0xff, 0x9f, 0x57), rgb(0x45, 0x2f, 0x1e), rgb(0x2a, 0x14, 0x04));
const DARK_MONO: Palette = with_accent!(DARK, rgb(0xd5, 0xd9, 0xdf), rgb(0x38, 0x3d, 0x44), rgb(0x14, 0x16, 0x1a));
const LIGHT_BLUE: Palette = with_accent!(LIGHT, rgb(0x1d, 0x5f, 0xc4), rgb(0xd9, 0xe6, 0xf8), Color32::WHITE);
const LIGHT_ORANGE: Palette = with_accent!(LIGHT, rgb(0xa8, 0x4a, 0x00), rgb(0xf6, 0xe3, 0xd2), Color32::WHITE);
const LIGHT_MONO: Palette = with_accent!(LIGHT, rgb(0x3a, 0x40, 0x48), rgb(0xdf, 0xe2, 0xe6), Color32::WHITE);

/// All of them, for the contrast test.
#[cfg(test)]
pub(super) const ALL_PALETTES: [&Palette; 8] =
    [&DARK, &LIGHT, &DARK_BLUE, &DARK_ORANGE, &DARK_MONO, &LIGHT_BLUE, &LIGHT_ORANGE, &LIGHT_MONO];

/// The palette for a theme and an accent colour.
pub(super) fn palette(dark: bool, accent: Accent) -> &'static Palette {
    match (dark, accent) {
        (true, Accent::Lime) => &DARK,
        (true, Accent::Blue) => &DARK_BLUE,
        (true, Accent::Orange) => &DARK_ORANGE,
        (true, Accent::Mono) => &DARK_MONO,
        (false, Accent::Lime) => &LIGHT,
        (false, Accent::Blue) => &LIGHT_BLUE,
        (false, Accent::Orange) => &LIGHT_ORANGE,
        (false, Accent::Mono) => &LIGHT_MONO,
    }
}

pub(super) const RADIUS: u8 = 7;
pub(super) const RADIUS_CARD: u8 = 12;

/// Style both of egui's themes, as it changes between them with the system.
pub(super) fn install_style(ctx: &egui::Context, accent: Accent, density: Density) {
    let (row, gap) = match density {
        Density::Compact => (22.0, 4.0),
        Density::Comfortable => (26.0, 6.0),
    };
    ctx.all_styles_mut(|style| {
        let sp = &mut style.spacing;
        sp.item_spacing = vec2(6.0, gap);
        sp.button_padding = vec2(8.0, 3.0);
        sp.interact_size.y = row;
        sp.window_margin = egui::Margin::same(12);
        sp.menu_margin = egui::Margin::same(6);
        sp.slider_rail_height = 4.0;
        sp.combo_height = 300.0;
        style.interaction.tooltip_delay = 0.4;
    });
    ctx.style_mut_of(Theme::Dark, |style| style.visuals = visuals(palette(true, accent)));
    ctx.style_mut_of(Theme::Light, |style| style.visuals = visuals(palette(false, accent)));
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

/// Where the Settings window is.
#[derive(Default)]
pub(super) struct State {
    pub(super) section: theme::Section,
    pub(super) search: String,
    /// The tab of the Appearance settings that is shown.
    pub(super) appearance_tab: theme::AppearanceTab,
    /// A size of the window picked on the slider that is still held.
    pub(super) scale_pending: Option<u32>,
}

impl OscApp {
    /// Colours for the panels and windows.
    pub(super) fn ui_pal(&self) -> &'static Palette {
        palette(self.dark, self.s.accent)
    }

    /// Colours for the scope screen and the other plots.
    pub(super) fn screen_pal(&self) -> &'static Palette {
        palette(self.dark || self.s.dark_screen, self.s.accent)
    }

    /// Trace colours on the panels.
    pub(super) fn ui_colours(&self) -> display::Colours {
        if self.ui_pal().dark { self.s.colours } else { self.s.light_colours }
    }

    /// Trace colours on the screen.
    pub(super) fn screen_colours(&self) -> display::Colours {
        if self.screen_pal().dark { self.s.colours } else { self.s.light_colours }
    }

    /// The switch for a dark scope screen in a light window, in Settings and in
    /// the screen's own settings.
    pub(super) fn dark_screen_row(&mut self, ui: &mut Ui) {
        let pal = self.ui_pal();
        ui_kit::toggle_row(ui, pal, &mut self.s.dark_screen, tr("Keep the scope screen dark when light"))
            .on_disabled_hover_text(tr("The screen is dark already"));
    }

    /// Choices about the program rather than the measurement.
    pub(super) fn settings_window(&mut self, ctx: &egui::Context) {
        tool_window("Settings").fixed([700.0, 520.0]).show(
            self,
            ctx,
            |app| &mut app.open.settings,
            Self::settings_body,
        );
    }

    /// Restyle the window when the accent, density or scale changed.
    pub(super) fn apply_look(&mut self, ctx: &egui::Context) {
        ui_kit::set_slider_feel(ctx, self.s.slider_feel.factor());
        let now = (self.s.accent, self.s.density, self.s.ui_scale);
        if self.looked == Some(now) {
            return;
        }
        self.looked = Some(now);
        install_style(ctx, now.0, now.1);
        ctx.set_zoom_factor(if now.2 == 0 { 1.0 } else { now.2 as f32 / 100.0 });
    }

    /// A file dialog that starts in the folder chosen in Settings.
    pub(super) fn dialog(&self) -> rfd::FileDialog {
        let dialog = rfd::FileDialog::new();
        match &self.s.folder {
            Some(f) if f.is_dir() => dialog.set_directory(f),
            _ => dialog,
        }
    }

    fn settings_body(&mut self, ui: &mut Ui) {
        let pal = self.ui_pal();
        // Inside the main window it would be only as tall as what it first held.
        ui.set_min_height(460.0);
        ui.horizontal(|ui| {
            ui.label(icons::text(icons::MAGNIFYING_GLASS, 15.0).color(pal.ink2));
            ui.add(
                egui::TextEdit::singleline(&mut self.prefs.search)
                    .hint_text(tr("Search the settings"))
                    .desired_width(f32::INFINITY),
            );
        });
        ui.add_space(4.0);
        let query = self.prefs.search.trim().to_lowercase();
        let sections = Section::ALL;
        let matching: Vec<Section> = sections.into_iter().filter(|s| s.matches(&query)).collect();
        ui.horizontal_top(|ui| {
            // Justified: the buttons fill the column, their words start at its left edge.
            ui.with_layout(egui::Layout::top_down_justified(egui::Align::LEFT), |ui| {
                ui.set_width(160.0);
                ui.spacing_mut().button_padding.x = 8.0;
                for s in sections {
                    let shown =
                        query.is_empty() && self.prefs.section == s || !query.is_empty() && matching.contains(&s);
                    let button = egui::Button::selectable(shown, tr(s.label()))
                        .frame_when_inactive(false)
                        .wrap()
                        .min_size(egui::vec2(160.0, 28.0));
                    if ui.add(button).clicked() {
                        self.prefs.section = s;
                        self.prefs.search.clear();
                    }
                }
            });
            ui.separator();
            ui.vertical(|ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    contents(ui, |ui| {
                        let shown = if query.is_empty() { vec![self.prefs.section] } else { matching.clone() };
                        if shown.is_empty() {
                            ui.label(RichText::new(tr("Nothing matches.")).weak());
                        }
                        for s in shown {
                            ui_kit::title(ui, tr(s.label()));
                            ui_kit::group(ui, pal, |ui| self.section_rows(ui, s));
                            ui.add_space(10.0);
                        }
                    });
                });
            });
        });
    }

    /// Any scope, or one of those found: the one open, the one asked for before, those
    /// that name one device (`devices::Found::unique`), the USBTMC instruments plugged
    /// in and those found on the LAN; or an address typed in (`devices::typed`).
    fn which_scope(&mut self, ui: &mut Ui) {
        let mut all: Vec<(SourcePref, String)> = vec![(SourcePref::Scope, tr("Any scope").to_string())];
        let add = |all: &mut Vec<(SourcePref, String)>, connection: &str, label: String| {
            if let Some(c) = SourcePref::parse(connection)
                && !all.iter().any(|(p, _)| *p == c)
            {
                all.push((c, label));
            }
        };
        let open = self.core().device();
        let found = self.core().devices();
        for connection in open.iter() {
            add(&mut all, connection, connection.clone());
        }
        for f in found.iter().filter(|f| f.unique) {
            add(&mut all, &f.connection, format!("{} · {}", f.label, f.connection));
        }
        let usb_and_open = all.len();
        let lan = self.core().lan();
        for f in self.core().usbtmc().iter().chain(&lan.found) {
            let label = match f.claimed {
                Some(false) => fill(tr("{} · no driver"), &[&f.label]),
                _ => f.label.clone(),
            };
            add(&mut all, &f.connection, format!("{label} · {}", f.connection));
        }
        let source = self.s.settings.source;
        if !all.iter().any(|(p, _)| *p == source) {
            all.push((source, source.text().to_string()));
        }
        let shown = match source.device() {
            Some(connection) => connection.to_string(),
            None => tr("Any scope").to_string(),
        };
        let width = ui.available_width().min(260.0);
        let (mut typed, mut picked) = (None, source);
        ui_kit::type_or_pick(
            ui,
            "which scope",
            width,
            &shown,
            |text| typed = Some(crate::devices::typed(text)),
            |ui| {
                for (i, (p, label)) in all.iter().enumerate() {
                    if i == usb_and_open {
                        ui.separator();
                    }
                    ui.selectable_value(&mut picked, *p, label);
                }
            },
        )
        .on_hover_text(tr(
            "Which scope to open. Type an address and press Enter: a host on the LAN (its transport is tried), \
             host:port for a raw socket, a VISA name or a connection string; or pick one from the list",
        ));
        match typed {
            Some(Ok(text)) => match SourcePref::parse(&text) {
                Some(p) => {
                    self.s.settings.source = p;
                    self.address_error = None;
                }
                None => self.address_error = Some(tr("That address is too long to keep.").into()),
            },
            Some(Err(e)) => self.address_error = Some(e),
            None if picked != source => {
                self.s.settings.source = picked;
                self.address_error = None;
            }
            None => {}
        }
        if let Some(e) = &self.address_error {
            ui.label(RichText::new(e).color(self.ui_pal().error).small());
        }
        ui.horizontal_wrapped(|ui| {
            if lan.searching {
                ui.spinner();
                ui.label(RichText::new(tr("Looking on the LAN…")).weak().small());
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
            } else {
                if ui
                    .button(tr("Search the LAN"))
                    .on_hover_text(tr("Look for instruments that announce themselves (mDNS, VXI-11, LXI)"))
                    .clicked()
                {
                    self.core().send(Command::SearchLan);
                }
                if lan.done {
                    let text = match lan.found.len() {
                        0 => tr("Nothing found: type its address").to_string(),
                        n => fill(tr("{} found, in the list"), &[&n]),
                    };
                    ui.label(RichText::new(text).weak().small());
                }
            }
        });
    }

    /// Where the signals come from, and what the scope needs.
    fn connection_rows(&mut self, ui: &mut Ui) {
        let pal = self.ui_pal();
        let sources = [
            (SourcePref::Auto, RichText::new(tr("Auto"))),
            (SourcePref::Scope, RichText::new(tr("Scope only"))),
            (SourcePref::Demo, RichText::new(tr("Demo"))),
            (SourcePref::Sound, RichText::new(tr("Sound input"))),
        ];
        let hints = [
            tr("Use the scope when plugged in, otherwise the demo signal"),
            "",
            "",
            tr("Record from the computer's sound input: left is CH1, right CH2"),
        ];
        // A scope picked from the list counts as "Scope only" here.
        let mut kind = if self.s.settings.source.scope_only() { SourcePref::Scope } else { self.s.settings.source };
        if ui_kit::choose(ui, pal, "source", &mut kind, &sources, &hints) {
            self.s.settings.source = kind;
        }
        if self.s.settings.source.scope_only() {
            self.which_scope(ui);
        }
        if self.s.settings.source == SourcePref::Sound {
            // Its device and rate are chosen in one place, the audio tests window.
            ui.horizontal_wrapped(|ui| {
                let device =
                    if self.s.sound_input.device.is_empty() { tr("default input") } else { &self.s.sound_input.device };
                ui.label(RichText::new(format!("{device} · {}", outputs::khz(self.s.sound_input.rate))).weak());
                if ui.button(tr("Choose in the audio tests")).clicked() {
                    self.open.audio = true;
                }
            });
        }
        if ui.button(tr("Reconnect")).on_hover_text(tr("Close the connection to the scope and open it again")).clicked()
        {
            self.core().send(Command::Reconnect);
            self.firmware_dismissed = false;
        }
        if self.st().limits.calibration
            && ui
                .button(tr("Calibration…"))
                .on_hover_text(tr("The zero line, and the amplification from a known voltage"))
                .clicked()
        {
            self.open_calibration();
        }
        if self.st().limits.firmware {
            self.firmware_rows(ui);
        }
        if self.st().limits.fetch_pause {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui_kit::name(ui, pal, tr("Pause between waveforms"));
                let pause = egui::DragValue::new(&mut self.s.fetch_pause)
                    .range(0.0..=5.0)
                    .speed(0.02)
                    .max_decimals(2)
                    .suffix(" s");
                ui_kit::value_box(ui, 64.0, pause);
            })
            .response
            .on_hover_text(tr("This scope can hang, until it is switched off, when its waveforms are read quickly \
                               one after another. Below 0.5 s it is at your own risk."));
        }
        if !self.st().limits.records().is_empty() {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui_kit::name(ui, pal, tr("Record length"));
                let choices: Vec<(usize, RichText)> = (self.st().limits.records().iter().rev())
                    .map(|&n| (n, RichText::new(format!("{}K", n / 1000))))
                    .collect();
                ui_kit::segmented(ui, pal, &mut self.s.record_length, &choices);
            })
            .response
            .on_hover_text(tr("Samples in one capture. Longer records show more detail when zoomed in. If the \
                               scope hangs, choose the shorter one."));
        }
        self.scpi_log_rows(ui);
    }

    /// Which firmware a scope that needs some is given.
    fn firmware_rows(&mut self, ui: &mut Ui) {
        ui.add_space(4.0);
        ui.label(tr("FPGA firmware"));
        match &self.s.firmware_override {
            None => {
                ui.label(
                    RichText::new(tr("OWON's image for your board, downloaded when first needed.")).weak().small(),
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
                self.core().send(Command::Firmware(None));
            }
        });
    }

    /// The switch for the log of what is said to network instruments.
    fn scpi_log_rows(&mut self, ui: &mut Ui) {
        let pal = self.ui_pal();
        ui.add_space(4.0);
        // On also for the command line's log (`--scpi-log`).
        let was = ownoscope_instruments::link::log::path().is_some();
        let mut on = was;
        ui_kit::toggle_row(ui, pal, &mut on, tr("Log what is said to network instruments"))
            .on_hover_text(tr("To report a scope that does not work: send the file with the report. \
                               It holds the scope's serial number and network address."));
        if was != on {
            self.s.scpi_log = on;
            match on {
                true => {
                    if let Err(e) = crate::scpi_log::start_in_data_folder() {
                        self.s.scpi_log = false;
                        self.message = Some(e);
                    }
                }
                false => ownoscope_instruments::link::log::stop(),
            }
        }
        if let Some(path) = ownoscope_instruments::link::log::path() {
            ui.label(RichText::new(path.display().to_string()).monospace().small());
        }
    }

    fn section_rows(&mut self, ui: &mut Ui, section: Section) {
        let pal = self.ui_pal();
        match section {
            Section::Appearance => {
                ui_kit::segmented(
                    ui,
                    pal,
                    &mut self.prefs.appearance_tab,
                    &[
                        (AppearanceTab::Look, RichText::new(tr("Look"))),
                        (AppearanceTab::Rail, RichText::new(tr("Icon rail"))),
                    ],
                );
                ui.add_space(6.0);
                if self.prefs.appearance_tab == AppearanceTab::Rail {
                    self.rail_rows(ui);
                    return;
                }
                self.parts_rows(ui);
                ui.add_space(6.0);
                ui.label(tr("Theme"));
                ui_kit::segmented(
                    ui,
                    pal,
                    &mut self.s.appearance,
                    &Appearance::ALL.map(|a| (a, RichText::new(tr(a.label())))),
                );
                ui.add_space(6.0);
                ui.add_enabled_ui(self.s.appearance != Appearance::Dark, |ui| self.dark_screen_row(ui));
                ui.add_space(6.0);
                ui.label(tr("Accent colour"));
                ui_kit::segmented(ui, pal, &mut self.s.accent, &Accent::ALL.map(|a| (a, RichText::new(tr(a.label())))));
                ui.add_space(6.0);
                ui.label(tr("Density"));
                ui_kit::segmented(
                    ui,
                    pal,
                    &mut self.s.density,
                    &Density::ALL.map(|d| (d, RichText::new(tr(d.label())))),
                );
                ui.add_space(6.0);
                ui.label(tr("Sliders"));
                ui_kit::segmented(
                    ui,
                    pal,
                    &mut self.s.slider_feel,
                    &SliderFeel::ALL.map(|f| (f, RichText::new(tr(f.label())))),
                );
                ui.add_space(6.0);
                ui.label(tr("Size of the window"));
                ui.horizontal(|ui| {
                    let mut auto = self.s.ui_scale == 0;
                    if ui_kit::toggle_row(ui, pal, &mut auto, tr("Automatic")).changed() {
                        self.s.ui_scale = if auto { 0 } else { 100 };
                    }
                    if self.s.ui_scale != 0 {
                        scale_slider(ui, pal, &mut self.s.ui_scale, &mut self.prefs.scale_pending);
                    } else {
                        self.prefs.scale_pending = None;
                    }
                });
            }
            Section::Language => {
                ui_kit::segmented(
                    ui,
                    pal,
                    &mut self.s.language,
                    &crate::lang::Language::ALL.map(|l| (l, RichText::new(l.label()))),
                );
                ui.label(
                    RichText::new(tr("Saved files, remote commands, reports and the log stay English.")).weak().small(),
                );
            }
            Section::Files => {
                ui.label(tr("Folder where file dialogs start"));
                ui.horizontal(|ui| {
                    let text = match &self.s.folder {
                        Some(f) => f.display().to_string(),
                        None => tr("The system's choice").to_string(),
                    };
                    ui.label(RichText::new(text).monospace().small());
                });
                ui.horizontal(|ui| {
                    if ui.button(tr("Choose…")).clicked()
                        && let Some(f) = rfd::FileDialog::new().pick_folder()
                    {
                        self.s.folder = Some(f);
                    }
                    if self.s.folder.is_some() && ui.button(tr("Use the system's choice")).clicked() {
                        self.s.folder = None;
                    }
                });
            }
            Section::AutoSet => {
                ui_kit::toggle_row(ui, pal, &mut self.s.run_in_auto, tr("Run starts in Auto"));
                ui.label(
                    RichText::new(tr("Run (its button or the space bar) sets the trigger mode to Auto, so that \
                                      it is seen that captures come. Switched off, Run keeps Normal or Single."))
                    .weak(),
                );
                ui.add_space(10.0);
                ui_kit::toggle_row(
                    ui,
                    pal,
                    &mut self.s.identify_with_auto_set,
                    tr("Auto set also identifies the signals"),
                );
                ui.label(
                    RichText::new(tr("When auto set is done, the Identify window opens with what is on the inputs \
                                      and the trigger and decoder that go with it. Nothing is changed until you \
                                      press Apply."))
                    .weak(),
                );
                ui.add_space(10.0);
                ui_kit::toggle_row(ui, pal, &mut self.s.ignore_crosstalk, tr("Ignore crosstalk on an idle channel"));
                ui.label(
                    RichText::new(tr("A trace that rests nearly all the time and is under a fifth of the other \
                                      channel's signal gets no range or trigger of its own. Switch this off if \
                                      you measure small, narrow pulses beside a large signal."))
                    .weak(),
                );
            }
            Section::Connection => self.connection_rows(ui),
            Section::Computer => {
                ui_kit::toggle_row(
                    ui,
                    pal,
                    &mut self.s.keep_screen_on,
                    tr("Keep the screen awake while the scope runs"),
                )
                .on_hover_text(tr("While the scope is connected and not stopped"));
                if let Some(held) = &mut self.screen_awake
                    && !held.as_mut().is_some_and(crate::awake::Awake::holds)
                {
                    ui.label(RichText::new(tr("The system would not: the screen may blank.")).color(pal.overload));
                }
                ui.add_space(10.0);
                self.remote_rows(ui);
            }
            Section::About => {
                self.wordmark.show(ui);
                ui.add_space(6.0);
                ui.label(format!("{} {}", tr("Version"), env!("CARGO_PKG_VERSION")));
                ui.label(RichText::new(tr("A native viewer for the OWON VDS1022 and VDS1022i oscilloscopes.")).weak());
                ui.hyperlink_to("github.com/matjanss/OWNOScope", crate::updates::REPOSITORY);
                ui.add_space(6.0);
                ui.label(RichText::new("Inter (OFL), Phosphor icons (MIT)").weak().small());
                ui.add_space(10.0);
                self.update_rows(ui);
                ui.add_space(10.0);
                if ui
                    .button(tr("Reset UI"))
                    .on_hover_text(tr("The look of the window and where things are, as at the first start. Not the \
                                       measurement, the scope, calibration, language or folder"))
                    .clicked()
                {
                    self.reset_ui(ui.ctx());
                    // The window this button is in stays.
                    self.open.settings = true;
                }
            }
        }
    }
}

/// The size of the window in percent. What is picked applies once the mouse button is
/// up: rescaling during a drag moves the slider under the pointer, and the size runs away.
fn scale_slider(ui: &mut Ui, pal: &Palette, scale: &mut u32, pending: &mut Option<u32>) -> egui::Response {
    const BUTTON: f32 = 26.0;
    const BOX: f32 = 56.0;
    // What a click on − or + changes: to the next multiple of it.
    const STEP: u32 = 5;
    fn value(v: &mut f64) -> egui::DragValue<'_> {
        // Not while typing either: the "1" of "120" is a size of its own.
        egui::DragValue::new(v).range(80.0..=150.0).fixed_decimals(0).suffix(" %").update_while_editing(false)
    }
    let mut percent = pending.unwrap_or(*scale) as f64;
    let set = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let step = |ui: &mut Ui, icon, word| ui_kit::square_button(ui, pal, icon, word, false, BUTTON, 15.0);
        let now = percent.round() as u32;
        let less = step(ui, icons::MINUS, "−");
        if less.clicked() {
            *pending = Some((now.saturating_sub(1) / STEP * STEP).max(80));
        }
        ui.spacing_mut().slider_width = (ui.available_width() - BUTTON - BOX - 14.0).clamp(30.0, 220.0);
        let slider = ui_kit::slide(ui, &mut percent, 80.0..=150.0);
        let more = step(ui, icons::PLUS, "+");
        if more.clicked() {
            *pending = Some(((now / STEP + 1) * STEP).min(150));
        }
        let typed = ui_kit::value_box(ui, BOX, value(&mut percent));
        let set = slider.union(typed);
        if set.changed() {
            *pending = Some(percent.round() as _);
        }
        less.union(set).union(more)
    });
    let set = set.inner;
    if !ui.input(|i| i.pointer.any_down())
        && let Some(picked) = pending.take()
    {
        *scale = picked;
    }
    set
}

/// The two tabs of the Appearance settings.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) enum AppearanceTab {
    #[default]
    Look,
    Rail,
}

/// The sections of the settings.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) enum Section {
    #[default]
    Appearance,
    Language,
    Files,
    Connection,
    AutoSet,
    Computer,
    About,
}

impl Section {
    pub(super) const ALL: [Section; 7] = [
        Section::Appearance,
        Section::Language,
        Section::Files,
        Section::Connection,
        Section::AutoSet,
        Section::Computer,
        Section::About,
    ];

    pub(super) fn label(self) -> &'static str {
        match self {
            Section::Appearance => "Appearance",
            Section::Language => "Language",
            Section::Files => "Files",
            Section::Connection => "Scope connection",
            Section::AutoSet => "Run and auto set",
            Section::Computer => "Computer & remote",
            Section::About => "About OWNO Scope",
        }
    }

    /// Words that find the section besides its name.
    fn words(self) -> &'static str {
        match self {
            Section::Appearance => {
                "theme dark light accent colour color density compact size scale zoom screen slider sensitive icon rail shortcut show hide panel inspector tools layout"
            }
            Section::Language => "language deutsch german français french english",
            Section::Files => "folder directory captures screenshots reports dialog",
            Section::Connection => {
                "usb source demo sound input reconnect calibration fpga firmware log network scpi pause waveforms"
            }
            Section::AutoSet => "run stop auto normal single mode set crosstalk cross-talk idle channel trigger pulses",
            Section::Computer => "awake sleep screen remote scpi tcp port network",
            Section::About => "version licence license credits reset update release new download github network",
        }
    }

    fn matches(self, query: &str) -> bool {
        query.is_empty() || self.label().to_lowercase().contains(query) || self.words().contains(query)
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
    #[test]
    fn the_size_of_the_window_changes_when_the_slider_is_let_go() {
        use eframe::egui::{self, Event, PointerButton, Pos2, pos2};
        let ctx = egui::Context::default();
        let pal = super::DARK;
        let (mut scale, mut pending, mut rect) = (100, None, egui::Rect::NOTHING);
        let mut frame = |events: Vec<Event>, scale: &mut u32, rect: &mut egui::Rect| {
            let screen = egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(400.0, 100.0));
            let input = egui::RawInput { screen_rect: Some(screen), events, ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| *rect = super::scale_slider(ui, &pal, scale, &mut pending).rect);
            out.textures_delta.clear();
        };
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        frame(Vec::new(), &mut scale, &mut rect);
        let at = pos2(rect.left() + 45.0, rect.center().y);
        frame(vec![Event::PointerMoved(at), button(at, true)], &mut scale, &mut rect);
        let to = at + egui::vec2(60.0, 0.0);
        frame(vec![Event::PointerMoved(to)], &mut scale, &mut rect);
        assert_eq!(scale, 100, "changed while held");
        frame(vec![button(to, false)], &mut scale, &mut rect);
        frame(Vec::new(), &mut scale, &mut rect);
        assert!(scale != 100 && (80..=150).contains(&scale), "{scale}");

        // − at the left end, then +: whole steps of 5 %.
        scale = 102;
        let minus = pos2(rect.left() + 13.0, rect.center().y);
        frame(vec![Event::PointerMoved(minus), button(minus, true)], &mut scale, &mut rect);
        frame(vec![button(minus, false)], &mut scale, &mut rect);
        assert_eq!(scale, 100);
        // + stands before the 56 wide box.
        let plus = pos2(rect.right() - 56.0 - 6.0 - 13.0, rect.center().y);
        frame(vec![Event::PointerMoved(plus), button(plus, true)], &mut scale, &mut rect);
        frame(vec![button(plus, false)], &mut scale, &mut rect);
        assert_eq!(scale, 105);
    }

    use super::*;

    /// docs/history/ui-design.md, Q15: text 4.5:1 (SC 1.4.3), controls and states 3:1 (SC 1.4.11), checked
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
        for (n, p) in ALL_PALETTES.into_iter().enumerate() {
            let colours = if p.dark { display::Colours::default() } else { display::Colours::light() };
            let name = &format!("{} {}", if p.dark { "dark" } else { "light" }, n);
            for (surface, bg) in
                [("win", p.win), ("panel", p.panel), ("card", p.card), ("raised", p.raised), ("well", p.well)]
            {
                need(&format!("{name} text on {surface}"), p.ink, bg, 7.0);
                need(&format!("{name} quiet text on {surface}"), p.ink2, bg, 4.5);
                need(&format!("{name} accent on {surface}"), p.accent, bg, 4.5);
                need(&format!("{name} error on {surface}"), p.error, bg, 4.5);
                for c in 0..crate::settings::MAX_CHANNELS {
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
                ("CH3", colours.ch(2), 4.5),
                ("CH4", colours.ch(3), 4.5),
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
