//! Everything that can have a shortcut, in one table: the icon rail, the Tools menu,
//! the Open and Save menus and the settings of the rail all take their names, hints,
//! icons and actions from here.

use super::ui_kit;
use super::*;
use crate::lang::tr;

/// The manual.
pub(super) const DOCS: &str = "https://github.com/matjanss/OWNOScope/tree/main/docs";

/// The entry of the rail that is a line between two groups.
pub(super) const SEPARATOR: &str = "-";

/// What a shortcut does.
#[derive(Clone, Copy)]
pub(super) enum Act {
    /// Shows and hides something; lit while it is shown.
    Show(fn(&mut OscApp) -> &mut bool),
    /// Does something once.
    Do(fn(&mut OscApp, &egui::Context)),
    /// Opens the list of export formats.
    Export,
}

/// One thing that can have a shortcut.
pub(super) struct Shortcut {
    /// Its name in the saved settings.
    pub id: &'static str,
    pub icon: &'static str,
    pub label: &'static str,
    pub hint: &'static str,
    pub act: Act,
}

impl Shortcut {
    /// Its name without the dots of a menu item that asks for more.
    pub fn name(&self) -> &'static str {
        self.label.trim_end_matches('…')
    }

    fn tip(&self) -> String {
        if self.hint.is_empty() { self.name().to_string() } else { format!("{}\n{}", self.name(), self.hint) }
    }
}

/// The rail of a first start.
const STANDARD: &[&str] = &[
    "spectrum",
    "spectrogram",
    "xy",
    "zoom",
    "trend",
    SEPARATOR,
    "strip",
    "measurements",
    SEPARATOR,
    "eye",
    "jitter",
    "power",
    "bode",
    "audio",
    "counter",
    SEPARATOR,
    "mask",
    "logger",
    "declog",
    "hunt",
    "charge",
    "search",
    "probe",
];

pub(super) fn standard_rail() -> Vec<String> {
    STANDARD.iter().map(|id| id.to_string()).collect()
}

/// Everything, in the order the settings offer it.
pub(super) fn all() -> Vec<Shortcut> {
    use super::icons as i;
    use Act::{Do, Export, Show};
    let s = |id, icon, label, hint, act| Shortcut { id, icon, label, hint, act };
    vec![
        // The views and tool windows.
        s("spectrum", i::BARS, tr("Spectrum (FFT)"), tr("The spectrum under the screen"), Show(|a| &mut a.s.fft)),
        s(
            "spectrogram",
            i::GRID,
            tr("Spectrogram"),
            tr("Spectra over time, as a waterfall picture"),
            Show(|a| &mut a.open.spectrogram),
        ),
        s("xy", i::INFINITY, tr("XY plot"), tr("One channel against another"), Show(|a| &mut a.s.xy)),
        s(
            "zoom",
            i::ZOOM,
            tr("Zoom window"),
            tr(
                "A part of the screen enlarged under it.\nOr drag over an area of the screen to zoom into it, double click to go back.",
            ),
            Show(|a| &mut a.s.zoom),
        ),
        s(
            "trend",
            i::TREND,
            tr("Trend"),
            tr("A chart and histogram of one reading over the triggered captures"),
            Show(|a| &mut a.open.trend),
        ),
        s(
            "eye",
            i::EYE,
            tr("Eye diagram"),
            tr("Lay the bits of a serial signal over each other"),
            Show(|a| &mut a.open.eye),
        ),
        s(
            "jitter",
            i::PULSE,
            tr("Jitter"),
            tr("How steady a signal's periods and edges are"),
            Show(|a| &mut a.open.jitter),
        ),
        s(
            "power",
            i::PLUG,
            tr("Power"),
            tr("Ripple, mains harmonics, real and apparent power"),
            Show(|a| &mut a.open.power),
        ),
        s(
            "bode",
            i::CHART_LINE,
            tr("Bode plot"),
            tr("Gain and phase of one channel against another over frequency"),
            Show(|a| &mut a.open.bode),
        ),
        s(
            "audio",
            i::FUNCTION,
            tr("Audio tests"),
            tr("Impedance and Thiele-Small parameters of a loudspeaker driver"),
            Show(|a| &mut a.open.audio),
        ),
        s(
            "counter",
            i::TIMER,
            tr("Counter"),
            tr("The frequency to more digits, from the times of many edges"),
            Show(|a| &mut a.open.counter),
        ),
        s(
            "mask",
            i::LIST_CHECKS,
            tr("Mask test"),
            tr("Count the captures that leave limits made from a good one"),
            Show(|a| &mut a.open.mask),
        ),
        s(
            "logger",
            i::FILE_TEXT,
            tr("Logger"),
            tr("Readings over hours or days, as a chart and a file"),
            Show(|a| &mut a.open.logger),
        ),
        s(
            "declog",
            i::SCROLL,
            tr("Decoded log"),
            tr("Follow a serial line and write its messages (NMEA, Modbus…) to a file"),
            Show(|a| &mut a.open.declog),
        ),
        s(
            "hunt",
            i::CROSSHAIR,
            tr("Trigger hunt"),
            tr("Step the trigger level and holdoff, unattended, until a rare glitch triggers the scope"),
            Show(|a| &mut a.open.hunt),
        ),
        s(
            "charge",
            i::BATTERY,
            tr("Charge"),
            tr("Count mAh and mWh through a shunt, with a discharge curve"),
            Show(|a| &mut a.open.charge),
        ),
        s(
            "search",
            i::LIST_MAGNIFYING_GLASS,
            tr("Search"),
            tr("Find edges, pulses, runts or unusual readings in the captures"),
            Show(|a| &mut a.open.search),
        ),
        s(
            "probe",
            i::WAVE_SQUARE,
            tr("Probe compensation"),
            tr("Judge a square wave while turning a probe's screw"),
            Show(|a| &mut a.open.probe),
        ),
        // The parts of the window that can be hidden.
        s(
            "inspector",
            i::SIDEBAR,
            tr("Settings panel"),
            tr("Channels, timebase and trigger at the right"),
            Show(|a| &mut a.s.parts.inspector),
        ),
        s(
            "rail",
            i::DOTS_VERTICAL,
            tr("Tool icons"),
            tr("The column of tools at the left; the Tools menu has them too"),
            Show(|a| &mut a.s.parts.rail),
        ),
        s(
            "measurements",
            i::TABLE,
            tr("Measurements"),
            tr("The readings and the delay below the screen"),
            Show(|a| &mut a.s.parts.measurements),
        ),
        s(
            "strip",
            i::FILM_STRIP,
            tr("Scrollback strip"),
            tr("Hidden, the scrollback still keeps what it is set to"),
            Show(|a| &mut a.s.parts.strip),
        ),
        s(
            "pointer",
            i::CURSOR,
            tr("Readout at the pointer"),
            tr("Time and levels beside the mouse pointer"),
            Show(|a| &mut a.s.parts.pointer),
        ),
        s("settings", i::GEAR, tr("Settings"), "", Show(|a| &mut a.open.settings)),
        // The top bar's actions.
        s("run", i::PLAY, tr("Run"), tr("Start or stop live capture (space bar)"), Do(|a, _| a.toggle_run())),
        s("single", i::CAMERA, tr("Single"), tr("Capture one triggered frame, then stop (S)"), Do(|a, _| a.single())),
        s(
            "force",
            i::LIGHTNING,
            tr("Force"),
            tr("Capture now without waiting for the trigger (F)"),
            Do(|a, _| a.force_trigger()),
        ),
        s(
            "auto-set",
            i::SPARKLE,
            tr("Auto set"),
            tr("Find V/div, time/div and trigger level for the signals on the inputs (A)"),
            Do(|a, _| a.toggle_auto_set()),
        ),
        s(
            "identify",
            i::MAGNIFYING_GLASS,
            tr("Identify"),
            tr("Name what is on the inputs and offer the trigger and decoder for it"),
            Do(|a, _| a.identify_now()),
        ),
        // The Open menu.
        s(
            "open-capture",
            i::FOLDER_OPEN,
            tr("Open capture…"),
            tr("Look at a saved capture (CSV, or a BIN or CAP file of OWON's software): zoom, cursors, \
                readings, spectrum, decoding"),
            Do(|a, _| a.open_capture()),
        ),
        s(
            "load-references",
            i::IMAGES,
            tr("Load references…"),
            tr("Show saved CSV captures behind the traces, up to eight"),
            Do(|a, _| a.load_references()),
        ),
        s(
            "load-setup",
            i::FILE_ARROW_UP,
            tr("Load setup…"),
            tr("The measurement's settings"),
            Do(|a, _| a.load_setup()),
        ),
        s(
            "reset-setup",
            i::ARROW_COUNTER_CLOCKWISE,
            tr("Reset setup…"),
            tr("The measurement's settings as at the first start; asks first"),
            Do(|a, _| a.confirm_reset_setup = true),
        ),
        s(
            "load-layout",
            i::LAYOUT,
            tr("Load layout…"),
            tr("How the window looks and where things are"),
            Do(|a, ctx| a.load_layout(ctx)),
        ),
        // The Save menu.
        s(
            "save-csv",
            i::FILE_CSV,
            tr("Save CSV…"),
            tr("Save the frame on screen as a spreadsheet file"),
            Do(|a, _| a.save_csv()),
        ),
        s("export", i::EXPORT, tr("Export"), tr("The frame on screen for other programs"), Export),
        s(
            "test-report",
            i::FILE_HTML,
            tr("Test report…"),
            tr("A web page with a picture of the window, the settings, readings and mask counts"),
            Do(|a, _| a.test_report(false)),
        ),
        s(
            "print-report",
            i::PRINTER,
            tr("Print report…"),
            tr("The same report, opened in the browser to print"),
            Do(|a, _| a.test_report(true)),
        ),
        s("save-image", i::IMAGE, tr("Save image…"), tr("Save a picture of the window"), Do(|a, _| a.save_image())),
        s(
            "save-picture",
            i::FILE_SVG,
            tr("Save whole capture as image…"),
            tr("Every sample of the record, also beside the screen, as an SVG drawing"),
            Do(|a, _| a.save_picture()),
        ),
        s("save-setup", i::FLOPPY, tr("Save setup…"), tr("The measurement's settings"), Do(|a, _| a.save_setup())),
        s(
            "save-layout",
            i::FLOPPY_BACK,
            tr("Save layout…"),
            tr("How the window looks and where things are"),
            Do(|a, ctx| a.save_layout(ctx)),
        ),
        // Looking after the scope.
        s(
            "scrollback-settings",
            i::CLOCK_BACK,
            tr("Scrollback settings"),
            tr("What is kept for looking back, and how much"),
            Do(|a, _| a.open_scrollback_settings()),
        ),
        s(
            "self-test",
            i::STETHOSCOPE,
            tr("Self-test"),
            tr("Zero line and noise of every range"),
            Do(|a, _| a.selftest.open = true),
        ),
        s(
            "calibration",
            i::RULER,
            tr("Calibration"),
            tr("The zero line, and the amplification from a known voltage"),
            Do(|a, _| a.open_calibration()),
        ),
        // The Help menu.
        s(
            "documentation",
            i::BOOK,
            tr("Documentation (GitHub)"),
            DOCS,
            Do(|_, ctx| ctx.open_url(egui::OpenUrl::new_tab(DOCS))),
        ),
        s(
            "shortcuts",
            i::KEYBOARD,
            tr("Keyboard shortcuts"),
            tr("Keyboard shortcuts (F1)"),
            Show(|a| &mut a.open.keys),
        ),
        s("device-log", i::TERMINAL, tr("Device log"), "", Show(|a| &mut a.open.log)),
        s(
            "about",
            i::INFO,
            tr("About OWNO Scope"),
            "",
            Do(|a, _| {
                a.open.settings = true;
                a.prefs.section = theme::Section::About;
            }),
        ),
    ]
}

pub(super) fn find(id: &str) -> Option<Shortcut> {
    all().into_iter().find(|s| s.id == id)
}

/// The Tools menu, in groups that a line separates: the views of the screen, the
/// analysis of a signal, what follows a serial line or looks for an event, what runs
/// for a long time, and what looks after the scope and its probes.
const TOOLS_MENU: &[&[&str]] = &[
    &["spectrum", "spectrogram", "xy", "zoom", "trend", "measurements", "strip"],
    &["eye", "jitter", "power", "bode", "audio", "counter"],
    &["declog", "search", "hunt"],
    &["mask", "logger", "charge"],
    &["scrollback-settings", "probe", "self-test", "calibration"],
];

impl OscApp {
    /// The slim strip of icons at the left.
    pub(super) fn tool_rail(&mut self, ui: &mut Ui) {
        let pal = self.ui_pal();
        // Scrolls without a bar where the window is too low for all of them.
        egui::ScrollArea::vertical().scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(
            ui,
            |ui| {
                ui.add_space(8.0);
                ui.vertical_centered(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    let table = all();
                    for id in self.s.rail.clone() {
                        if id == SEPARATOR {
                            ui_kit::rail_separator(ui, pal);
                        } else if let Some(s) = table.iter().find(|s| s.id == id) {
                            self.rail_entry(ui, s);
                        }
                    }
                });
            },
        );
    }

    /// Whether a shortcut does anything with the scope that is open.
    fn is_here(&self, s: &Shortcut) -> bool {
        s.id != "calibration" || self.st().limits.calibration
    }

    fn rail_entry(&mut self, ui: &mut Ui, s: &Shortcut) {
        if !self.is_here(s) {
            return;
        }
        let pal = self.ui_pal();
        let (mut icon, mut tip, mut lit, mut enabled) = (s.icon, s.tip(), false, true);
        match s.id {
            "run" if self.st().running => (icon, tip) = (icons::STOP, format!("{}\n{}", tr("Stop"), s.hint)),
            "force" => enabled = self.can_force(),
            "auto-set" if self.auto.is_some() => (tip, lit) = (tr("Cancel auto set").into(), true),
            _ => {}
        }
        if let Act::Show(shown) = s.act {
            lit = *shown(self);
        }
        let button = ui.add_enabled_ui(enabled, |ui| ui_kit::rail_button(ui, pal, icon, &tip, lit)).inner;
        match s.act {
            Act::Export => {
                ui_kit::drop_menu(&button).show(|ui| self.export_entries(ui));
            }
            Act::Show(_) if button.clicked() => self.run_shortcut(ui.ctx(), s, !lit),
            Act::Do(_) if button.clicked() => self.run_shortcut(ui.ctx(), s, true),
            _ => {}
        }
    }

    /// Show or hide what a shortcut stands for, or do what it does.
    fn run_shortcut(&mut self, ctx: &egui::Context, s: &Shortcut, on: bool) {
        match s.act {
            Act::Show(shown) => {
                let (xy, zoom) = (self.s.xy, self.s.zoom);
                *shown(self) = on;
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
            Act::Do(act) => act(self, ctx),
            Act::Export => {}
        }
    }

    /// A shortcut as a menu item: a switch for what is shown, a button for the rest.
    pub(super) fn menu_entry(&mut self, ui: &mut Ui, id: &str) {
        let Some(s) = find(id).filter(|s| self.is_here(s)) else { return };
        let (changed, on) = match s.act {
            // The Help menu's windows are asked for, not switched.
            Act::Show(shown) if matches!(s.id, "shortcuts" | "device-log") => {
                let on = !*shown(self);
                (ui.button(s.label).on_hover_text(s.hint).clicked(), on)
            }
            Act::Show(shown) => {
                let mut on = *shown(self);
                (ui.checkbox(&mut on, s.label).on_hover_text(s.hint).changed(), on)
            }
            Act::Do(_) => {
                let button = ui.button(s.label);
                let button = if s.hint.is_empty() { button } else { button.on_hover_text(s.hint) };
                (button.clicked(), true)
            }
            Act::Export => {
                ui_kit::roomy_submenus(ui);
                ui.menu_button(s.label, |ui| self.export_entries(ui)).response.on_hover_text(s.hint);
                return;
            }
        };
        if changed {
            self.run_shortcut(ui.ctx(), &s, on);
        }
    }

    /// The formats to export the frame on screen to.
    fn export_entries(&mut self, ui: &mut Ui) {
        for (format, ending, name) in crate::convert::FORMATS {
            if ui.button(format!("{name} (.{ending})…")).clicked() {
                self.export_as(format);
            }
        }
    }

    /// The Tools menu: every tool with its name, and the views of the screen.
    pub(super) fn tools_menu(&mut self, ui: &mut Ui) {
        for (i, group) in TOOLS_MENU.iter().enumerate() {
            if i > 0 {
                ui.separator();
            }
            for id in *group {
                self.menu_entry(ui, id);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn every_shortcut_has_its_own_name_and_icon_and_the_lists_name_only_them() {
        let all = all();
        let ids: BTreeSet<_> = all.iter().map(|s| s.id).collect();
        assert_eq!(ids.len(), all.len(), "a name twice");
        let icons: BTreeSet<_> = all.iter().map(|s| s.icon).collect();
        assert_eq!(icons.len(), all.len(), "an icon twice");
        for id in STANDARD.iter().chain(TOOLS_MENU.iter().flat_map(|g| g.iter())) {
            assert!(*id == SEPARATOR || ids.contains(id), "{id}");
        }
    }
}
